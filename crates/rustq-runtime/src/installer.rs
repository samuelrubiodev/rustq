use std::fs::{self, File};
use std::io::{self, Read, Write};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use rustq_core::{
    CoreError, CoreResult, PlatformProvider, RuntimeInstallPlan, RuntimeInstallStage,
    RuntimeManager,
};
use tracing::{info, warn};
use zip::ZipArchive;

use crate::manifest::{
    ManifestArtifact, REMOTE_MANIFEST_URL, RuntimeManifest, current_platform_id,
};
use crate::verify::{sha256_file, verify_sha256_file};

/// Detects if every entry inside a ZIP archive is nested under a single shared top-level folder.
fn detect_single_top_level_dir(archive: &mut ZipArchive<File>) -> CoreResult<Option<PathBuf>> {
    let mut common_root: Option<PathBuf> = None;

    for idx in 0..archive.len() {
        let entry = archive
            .by_index(idx)
            .map_err(|err| CoreError::Runtime(format!("failed to read ZIP entry {idx}: {err}")))?;
        let Some(enclosed) = entry.enclosed_name() else {
            return Err(CoreError::Runtime(format!(
                "archive contains unsafe path traversal entry '{}'",
                entry.name()
            )));
        };

        let mut components = enclosed.components();
        let Some(Component::Normal(first)) = components.next() else {
            return Ok(None);
        };
        let has_nested = components.next().is_some();
        if !entry.is_dir() && !has_nested {
            // File sits directly at the archive root; do not strip any prefix.
            return Ok(None);
        }

        let first_path = PathBuf::from(first);
        match &common_root {
            None => common_root = Some(first_path),
            Some(existing) if existing == &first_path => {}
            Some(_) => return Ok(None),
        }
    }

    Ok(common_root)
}

#[cfg(unix)]
fn is_unix_qemu_executable_candidate(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if !(name.starts_with("qemu-") || name.starts_with("swtpm")) {
        return false;
    }
    let has_non_exec_ext = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "dll"
                    | "so"
                    | "dylib"
                    | "fd"
                    | "rom"
                    | "bin"
                    | "img"
                    | "txt"
                    | "md"
                    | "toml"
                    | "json"
            )
        });
    !has_non_exec_ext
}

/// Extracts a verified ZIP archive into `destination_dir` while blocking zip-slip path traversal.
/// If all entries share a single top-level wrapper folder (e.g. `qemu-9.2.0/`), that wrapper
/// folder is stripped so binaries land directly inside `destination_dir`.
/// On Unix hosts, original executable mode bits are restored (and QEMU/swtpm binaries receive `+x`).
pub fn extract_zip_safely(archive_path: &Path, destination_dir: &Path) -> CoreResult<()> {
    let file = File::open(archive_path).map_err(|err| {
        CoreError::Runtime(format!(
            "failed to open archive '{}': {err}",
            archive_path.display()
        ))
    })?;

    let mut archive = ZipArchive::new(file)
        .map_err(|err| CoreError::Runtime(format!("invalid ZIP archive: {err}")))?;

    let strip_prefix = detect_single_top_level_dir(&mut archive)?;

    fs::create_dir_all(destination_dir).map_err(|err| {
        CoreError::Runtime(format!(
            "failed to create runtime destination '{}': {err}",
            destination_dir.display()
        ))
    })?;

    for idx in 0..archive.len() {
        let mut entry = archive
            .by_index(idx)
            .map_err(|err| CoreError::Runtime(format!("failed to read ZIP entry {idx}: {err}")))?;

        let Some(enclosed) = entry.enclosed_name() else {
            return Err(CoreError::Runtime(format!(
                "archive contains unsafe path traversal entry '{}'",
                entry.name()
            )));
        };

        let relative = match &strip_prefix {
            Some(prefix) => match enclosed.strip_prefix(prefix) {
                Ok(rest) if !rest.as_os_str().is_empty() => rest.to_path_buf(),
                Ok(_) => continue,
                Err(_) => enclosed,
            },
            None => enclosed,
        };

        let out_path = destination_dir.join(relative);

        if entry.is_dir() {
            fs::create_dir_all(&out_path).map_err(|err| {
                CoreError::Runtime(format!(
                    "failed to create directory '{}': {err}",
                    out_path.display()
                ))
            })?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).map_err(|err| {
                    CoreError::Runtime(format!(
                        "failed to create parent directory '{}': {err}",
                        parent.display()
                    ))
                })?;
            }
            let mut out_file = File::create(&out_path).map_err(|err| {
                CoreError::Runtime(format!("failed to extract '{}': {err}", out_path.display()))
            })?;
            io::copy(&mut entry, &mut out_file).map_err(|err| {
                CoreError::Runtime(format!(
                    "failed to write extracted file '{}': {err}",
                    out_path.display()
                ))
            })?;

            #[cfg(unix)]
            {
                let mut mode = entry.unix_mode().map(|m| m & 0o777).unwrap_or(0o644);
                if is_unix_qemu_executable_candidate(&out_path) && (mode & 0o111) == 0 {
                    mode |= 0o755;
                }
                if mode != 0 {
                    let _ = fs::set_permissions(&out_path, fs::Permissions::from_mode(mode));
                }
            }
        }
    }

    Ok(())
}

/// Manages pinned QEMU runtime plans, cryptographic verification, remote manifest refresh,
/// and portable extraction.
pub struct DefaultRuntimeManager {
    platform: Arc<dyn PlatformProvider>,
    manifest: RwLock<RuntimeManifest>,
    platform_id: String,
}

impl DefaultRuntimeManager {
    pub fn new(platform: Arc<dyn PlatformProvider>) -> CoreResult<Self> {
        let override_path = platform
            .directories()
            .config_dir
            .join("runtime-manifest.toml");
        let manifest = if override_path.is_file() {
            match fs::read_to_string(&override_path)
                .map_err(|err| CoreError::Runtime(err.to_string()))
                .and_then(|raw| RuntimeManifest::from_toml(&raw))
            {
                Ok(custom) => {
                    info!(path = %override_path.display(), "loaded custom runtime-manifest.toml");
                    custom
                }
                Err(err) => {
                    warn!(
                        path = %override_path.display(),
                        "failed to load custom runtime-manifest.toml, falling back to bundled manifest: {err}"
                    );
                    RuntimeManifest::bundled()?
                }
            }
        } else {
            RuntimeManifest::bundled()?
        };

        Ok(Self {
            platform,
            manifest: RwLock::new(manifest),
            platform_id: current_platform_id(),
        })
    }

    pub fn with_manifest(
        platform: Arc<dyn PlatformProvider>,
        manifest: RuntimeManifest,
        platform_id: String,
    ) -> Self {
        Self {
            platform,
            manifest: RwLock::new(manifest),
            platform_id,
        }
    }

    fn resolve_artifact(&self) -> CoreResult<ManifestArtifact> {
        let guard = self
            .manifest
            .read()
            .map_err(|_| CoreError::Runtime("runtime manifest lock poisoned".into()))?;
        guard
            .for_platform(&self.platform_id)
            .cloned()
            .ok_or_else(|| {
                CoreError::Runtime(format!(
                    "no portable QEMU runtime manifest entry available for platform '{}'",
                    self.platform_id
                ))
            })
    }

    fn verify_required_binaries(&self, destination_dir: &Path) -> CoreResult<()> {
        let primary_emulator = if self.platform_id.ends_with("aarch64") {
            self.platform.executable_name("qemu-system-aarch64")
        } else {
            self.platform.executable_name("qemu-system-x86_64")
        };
        let fallback_emulator = if self.platform_id.ends_with("aarch64") {
            self.platform.executable_name("qemu-system-x86_64")
        } else {
            self.platform.executable_name("qemu-system-aarch64")
        };
        let qemu_img = self.platform.executable_name("qemu-img");

        let has_bin = |name: &str| {
            destination_dir.join(name).is_file() || destination_dir.join("bin").join(name).is_file()
        };

        if !has_bin(&primary_emulator) && !has_bin(&fallback_emulator) {
            return Err(CoreError::Runtime(format!(
                "extracted archive is missing required QEMU executable '{primary_emulator}'"
            )));
        }
        if !has_bin(&qemu_img) {
            return Err(CoreError::Runtime(format!(
                "extracted archive is missing required QEMU executable '{qemu_img}'"
            )));
        }
        Ok(())
    }
}

impl RuntimeManager for DefaultRuntimeManager {
    fn current_install_plan(&self) -> CoreResult<RuntimeInstallPlan> {
        let artifact = self.resolve_artifact()?;
        Ok(RuntimeInstallPlan {
            version: artifact.version,
            platform_id: artifact.platform_id,
            source_name: artifact.source_name,
            download_url: artifact.download_url,
            sha256: artifact.sha256,
            archive_size_bytes: artifact.archive_size_bytes,
            destination_dir: self.platform.directories().runtime_dir.clone(),
            expected_binaries: artifact.expected_binaries,
            published: artifact.published,
        })
    }

    fn refresh_remote_manifest(&self) -> CoreResult<RuntimeInstallPlan> {
        info!(
            url = REMOTE_MANIFEST_URL,
            "checking remote QEMU runtime manifest"
        );

        let client = reqwest::blocking::Client::builder()
            .user_agent("RustQ-Runtime-Manager/0.3")
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|err| CoreError::Runtime(format!("failed to build HTTP client: {err}")))?;

        let raw = client
            .get(REMOTE_MANIFEST_URL)
            .send()
            .and_then(|resp| resp.error_for_status())
            .and_then(|resp| resp.text())
            .map_err(|err| {
                CoreError::Runtime(format!(
                    "could not fetch remote runtime manifest from {REMOTE_MANIFEST_URL}: {err}"
                ))
            })?;

        let parsed = RuntimeManifest::from_toml(&raw)?;

        let config_dir = &self.platform.directories().config_dir;
        fs::create_dir_all(config_dir).map_err(|err| {
            CoreError::Runtime(format!(
                "failed to create config directory '{}': {err}",
                config_dir.display()
            ))
        })?;
        let override_path = config_dir.join("runtime-manifest.toml");
        fs::write(&override_path, &raw).map_err(|err| {
            CoreError::Runtime(format!(
                "failed to save refreshed manifest to '{}': {err}",
                override_path.display()
            ))
        })?;

        {
            let mut guard = self
                .manifest
                .write()
                .map_err(|_| CoreError::Runtime("runtime manifest lock poisoned".into()))?;
            *guard = parsed;
        }

        info!(path = %override_path.display(), "refreshed and cached remote runtime-manifest.toml");
        self.current_install_plan()
    }

    fn install_runtime(
        &self,
        on_progress: &(dyn Fn(RuntimeInstallStage) + Send + Sync),
    ) -> CoreResult<PathBuf> {
        let destination_dir = self.platform.directories().runtime_dir.clone();
        self.install_runtime_to(&destination_dir, on_progress)
    }

    fn install_runtime_to(
        &self,
        destination_dir: &Path,
        on_progress: &(dyn Fn(RuntimeInstallStage) + Send + Sync),
    ) -> CoreResult<PathBuf> {
        let mut artifact = self.resolve_artifact()?;

        if !artifact.published {
            info!(
                platform = %self.platform_id,
                "local runtime manifest is unpublished; fetching remote manifest before install"
            );
            if let Err(err) = self.refresh_remote_manifest() {
                warn!("auto-refresh of remote runtime manifest failed: {err}");
            } else {
                artifact = self.resolve_artifact()?;
            }
        }

        if !artifact.published {
            return Err(CoreError::Runtime(format!(
                "Portable QEMU {} archive for {} is not yet published in the release channel. \
                 Click 'Check for updates' once published, import a local portable QEMU ZIP below, \
                 or install QEMU via your OS package manager.",
                artifact.version, artifact.platform_id
            )));
        }

        let destination_dir = destination_dir.to_path_buf();
        fs::create_dir_all(&destination_dir).map_err(|err| {
            CoreError::Runtime(format!(
                "failed to create runtime directory '{}': {err}",
                destination_dir.display()
            ))
        })?;

        let temp_archive = destination_dir.join(format!("qemu-{}.zip.part", artifact.version));

        info!(
            url = %artifact.download_url,
            dest = %destination_dir.display(),
            "downloading portable QEMU archive"
        );

        let client = reqwest::blocking::Client::builder()
            .user_agent("RustQ-Runtime-Manager/0.3")
            .build()
            .map_err(|err| CoreError::Runtime(format!("failed to build HTTP client: {err}")))?;

        let mut response = client
            .get(&artifact.download_url)
            .send()
            .and_then(|resp| resp.error_for_status())
            .map_err(|err| CoreError::Runtime(format!("download failed: {err}")))?;

        let total_bytes = response.content_length();
        let mut out = File::create(&temp_archive).map_err(|err| {
            CoreError::Runtime(format!(
                "failed to create temporary archive '{}': {err}",
                temp_archive.display()
            ))
        })?;

        let mut downloaded_bytes: u64 = 0;
        let mut buffer = [0u8; 64 * 1024];
        loop {
            let read_len = response
                .read(&mut buffer)
                .map_err(|err| CoreError::Runtime(format!("network read error: {err}")))?;
            if read_len == 0 {
                break;
            }
            out.write_all(&buffer[..read_len])
                .map_err(|err| CoreError::Runtime(format!("disk write error: {err}")))?;
            downloaded_bytes += read_len as u64;
            on_progress(RuntimeInstallStage::Downloading {
                downloaded_bytes,
                total_bytes,
            });
        }
        drop(out);

        on_progress(RuntimeInstallStage::VerifyingIntegrity);
        if let Err(err) = verify_sha256_file(&temp_archive, &artifact.sha256) {
            let _ = fs::remove_file(&temp_archive);
            return Err(err);
        }

        on_progress(RuntimeInstallStage::Extracting);
        let extract_result = extract_zip_safely(&temp_archive, &destination_dir);
        let _ = fs::remove_file(&temp_archive);
        extract_result?;

        self.verify_required_binaries(&destination_dir)?;

        on_progress(RuntimeInstallStage::Completed(destination_dir.clone()));
        Ok(destination_dir)
    }

    fn install_from_local_archive(
        &self,
        archive_path: &Path,
        expected_sha256: Option<&str>,
        on_progress: &(dyn Fn(RuntimeInstallStage) + Send + Sync),
    ) -> CoreResult<PathBuf> {
        let destination_dir = self.platform.directories().runtime_dir.clone();
        self.install_from_local_archive_to(
            archive_path,
            &destination_dir,
            expected_sha256,
            on_progress,
        )
    }

    fn install_from_local_archive_to(
        &self,
        archive_path: &Path,
        destination_dir: &Path,
        expected_sha256: Option<&str>,
        on_progress: &(dyn Fn(RuntimeInstallStage) + Send + Sync),
    ) -> CoreResult<PathBuf> {
        if !archive_path.is_file() {
            return Err(CoreError::Runtime(format!(
                "archive file '{}' does not exist",
                archive_path.display()
            )));
        }

        on_progress(RuntimeInstallStage::VerifyingIntegrity);
        if let Some(expected) = expected_sha256 {
            verify_sha256_file(archive_path, expected)?;
        } else {
            let computed = sha256_file(archive_path)?;
            info!(
                archive = %archive_path.display(),
                sha256 = %computed,
                "computed SHA-256 digest for local portable QEMU archive"
            );
        }

        let destination_dir = destination_dir.to_path_buf();
        on_progress(RuntimeInstallStage::Extracting);
        extract_zip_safely(archive_path, &destination_dir)?;
        self.verify_required_binaries(&destination_dir)?;

        on_progress(RuntimeInstallStage::Completed(destination_dir.clone()));
        Ok(destination_dir)
    }
}
