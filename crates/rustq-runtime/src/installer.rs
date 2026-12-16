use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use rustq_core::{
    CoreError, CoreResult, PlatformProvider, RuntimeInstallPlan, RuntimeInstallStage,
    RuntimeManager,
};
use tracing::{info, warn};
use zip::ZipArchive;

use crate::manifest::{ManifestArtifact, RuntimeManifest, current_platform_id};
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

/// Extracts a verified ZIP archive into `destination_dir` while blocking zip-slip path traversal.
/// If all entries share a single top-level wrapper folder (e.g. `qemu-9.2.0/`), that wrapper
/// folder is stripped so binaries land directly inside `destination_dir`.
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
        }
    }

    Ok(())
}

/// Manages pinned QEMU runtime plans, cryptographic verification, and portable extraction.
pub struct DefaultRuntimeManager {
    platform: Arc<dyn PlatformProvider>,
    manifest: RuntimeManifest,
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
            manifest,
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
            manifest,
            platform_id,
        }
    }

    fn resolve_artifact(&self) -> CoreResult<&ManifestArtifact> {
        self.manifest
            .for_platform(&self.platform_id)
            .ok_or_else(|| {
                CoreError::Runtime(format!(
                    "no portable QEMU runtime manifest entry available for platform '{}'",
                    self.platform_id
                ))
            })
    }

    fn verify_required_binaries(&self, destination_dir: &Path) -> CoreResult<()> {
        let required = [
            self.platform.executable_name("qemu-system-x86_64"),
            self.platform.executable_name("qemu-img"),
        ];
        for bin in required {
            let candidate = destination_dir.join(&bin);
            let nested_bin = destination_dir.join("bin").join(&bin);
            if !candidate.is_file() && !nested_bin.is_file() {
                return Err(CoreError::Runtime(format!(
                    "extracted archive is missing required QEMU executable '{bin}'"
                )));
            }
        }
        Ok(())
    }
}

impl RuntimeManager for DefaultRuntimeManager {
    fn current_install_plan(&self) -> CoreResult<RuntimeInstallPlan> {
        let artifact = self.resolve_artifact()?;
        Ok(RuntimeInstallPlan {
            version: artifact.version.clone(),
            platform_id: artifact.platform_id.clone(),
            source_name: artifact.source_name.clone(),
            download_url: artifact.download_url.clone(),
            sha256: artifact.sha256.clone(),
            archive_size_bytes: artifact.archive_size_bytes,
            destination_dir: self.platform.directories().runtime_dir.clone(),
            expected_binaries: artifact.expected_binaries.clone(),
        })
    }

    fn install_runtime(
        &self,
        on_progress: &(dyn Fn(RuntimeInstallStage) + Send + Sync),
    ) -> CoreResult<PathBuf> {
        let artifact = self.resolve_artifact()?;

        if !artifact.published {
            return Err(CoreError::Runtime(format!(
                "Portable QEMU {} archive for {} is not yet published in the release channel. \
                 Import a local portable QEMU ZIP archive below, or point RustQ to an existing QEMU folder in Settings.",
                artifact.version, artifact.platform_id
            )));
        }

        let destination_dir = self.platform.directories().runtime_dir.clone();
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
            .user_agent("RustQ-Runtime-Manager/0.1")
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

        let destination_dir = self.platform.directories().runtime_dir.clone();
        on_progress(RuntimeInstallStage::Extracting);
        extract_zip_safely(archive_path, &destination_dir)?;
        self.verify_required_binaries(&destination_dir)?;

        on_progress(RuntimeInstallStage::Completed(destination_dir.clone()));
        Ok(destination_dir)
    }
}
