use std::fs;
use std::path::Path;
use std::process::Command;

use rustq_core::{CoreError, CoreResult, DiskFormat, DiskManager};

use crate::command::QemuCommandBuilder;

/// Creates virtual disk images via `qemu-img`.
#[derive(Debug, Default, Clone)]
pub struct QemuDiskManager;

impl QemuDiskManager {
    pub fn new() -> Self {
        Self
    }
}

impl DiskManager for QemuDiskManager {
    fn create_disk(
        &self,
        qemu_img: &Path,
        disk_path: &Path,
        format: DiskFormat,
        size_gib: u32,
    ) -> CoreResult<()> {
        if size_gib == 0 || size_gib > 16_384 {
            return Err(CoreError::Validation(format!(
                "disk size must be between 1 GiB and 16384 GiB, got {size_gib}"
            )));
        }

        if let Some(parent) = disk_path.parent() {
            fs::create_dir_all(parent).map_err(|err| {
                CoreError::Persistence(format!(
                    "failed to create disk directory '{}': {err}",
                    parent.display()
                ))
            })?;
        }

        let args = QemuCommandBuilder::build_create_disk_args(disk_path, format.as_str(), size_gib);
        let output = Command::new(qemu_img).args(&args).output().map_err(|err| {
            CoreError::Qemu(format!("failed to execute '{}': {err}", qemu_img.display()))
        })?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
            let detail = if !stderr.is_empty() { stderr } else { stdout };
            return Err(CoreError::Qemu(format!(
                "qemu-img exited with status {}: {}",
                output.status, detail
            )));
        }

        Ok(())
    }
}
