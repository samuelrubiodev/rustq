use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rustq_core::{
    CoreError, CoreResult, PlatformProvider, RuntimeInstallPlan, RuntimeInstallStage,
    RuntimeManager,
};
use tracing::info;
use zip::ZipArchive;

use crate::manifest::{ManifestArtifact, RuntimeManifest, current_platform_id};
use crate::verify::verify_sha256_file;

/// Extracts a verified ZIP archive into `destination_dir` while blocking zip-slip path traversal.
pub fn extract_zip_safely(archive_path: &Path, destination_dir: &Path) -> CoreResult<()> {
    let file = File::open(archive_path).map_err(|err| {
        CoreError::Runtime(format!(
            "failed to open archive '{}': {err}",
            archive_path.display()
        ))
    })?;

    let mut archive = ZipArchive::new(file)
        .map_err(|err| CoreError::Runtime(format!("invalid ZIP archive: {err}")))?;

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

        let out_path = destination_dir.join(enclosed);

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
        Ok(Self {
            platform,
            manifest: RuntimeManifest::bundled()?,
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
                 Install QEMU manually or point RustQ to an existing QEMU folder in Settings.",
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

        on_progress(RuntimeInstallStage::Completed(destination_dir.clone()));
        Ok(destination_dir)
    }
}
