use std::fs;
use std::path::Path;
use std::process::Command;

use rustq_core::{CoreError, CoreResult, DiskFormat, DiskInfo, DiskManager, VmSnapshot};

use crate::command::QemuCommandBuilder;

/// Manages virtual disk images and internal snapshots via `qemu-img`.
#[derive(Debug, Default, Clone)]
pub struct QemuDiskManager;

impl QemuDiskManager {
    pub fn new() -> Self {
        Self
    }

    fn run_qemu_img(qemu_img: &Path, args: &[String]) -> CoreResult<String> {
        let mut cmd = Command::new(qemu_img);
        cmd.args(args);

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let output = cmd.output().map_err(|err| {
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

        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }
}

/// Validates a `qcow2` snapshot name (1..=64 safe ASCII characters).
pub fn validate_snapshot_name(name: &str) -> CoreResult<&str> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(CoreError::Validation(
            "snapshot name cannot be empty".into(),
        ));
    }
    if trimmed.len() > 64 {
        return Err(CoreError::Validation(
            "snapshot name must be 64 characters or fewer".into(),
        ));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return Err(CoreError::Validation(
            "snapshot name may only contain letters, digits, '-', '_' and '.'".into(),
        ));
    }
    Ok(trimmed)
}

/// Parses `qemu-img info --output=json` output into a `DiskInfo` struct.
///
/// Uses `serde_json` to read strictly top-level object keys so nested `"children"`
/// protocol blocks emitted by QEMU 9.x (which carry `"format": "file"` and the raw
/// file size as `"virtual-size"`) are never confused with the guest virtual disk.
pub fn parse_qemu_img_info_json(raw: &str) -> CoreResult<DiskInfo> {
    let value: serde_json::Value = serde_json::from_str(raw)
        .map_err(|err| CoreError::Qemu(format!("invalid JSON from qemu-img info: {err}")))?;
    let obj = value.as_object().ok_or_else(|| {
        CoreError::Qemu("expected top-level JSON object from qemu-img info".into())
    })?;

    let format = obj
        .get("format")
        .and_then(serde_json::Value::as_str)
        .map(ToString::to_string)
        .ok_or_else(|| CoreError::Qemu("missing 'format' field in qemu-img info output".into()))?;
    let virtual_size_bytes = obj
        .get("virtual-size")
        .and_then(serde_json::Value::as_u64)
        .ok_or_else(|| {
            CoreError::Qemu("missing 'virtual-size' field in qemu-img info output".into())
        })?;
    let actual_size_bytes = obj
        .get("actual-size")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    let backing_filename = obj
        .get("backing-filename")
        .and_then(serde_json::Value::as_str)
        .map(ToString::to_string);
    let dirty_flag = obj
        .get("dirty-flag")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);

    Ok(DiskInfo {
        format,
        virtual_size_bytes,
        actual_size_bytes,
        backing_filename,
        dirty_flag,
    })
}

/// Parses the tabular output of `qemu-img snapshot -l <disk>` into structured `VmSnapshot` rows.
pub fn parse_qemu_img_snapshots(raw: &str) -> Vec<VmSnapshot> {
    let mut snapshots = Vec::new();
    let mut in_table = false;

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with("ID") && trimmed.contains("TAG") {
            in_table = true;
            continue;
        }
        if !in_table {
            continue;
        }

        // Standard columns: ID  TAG  VM_SIZE  DATE(YYYY-MM-DD HH:MM:SS)  VM_CLOCK  [ICOUNT]
        let tokens: Vec<&str> = trimmed.split_whitespace().collect();
        if tokens.len() < 6 {
            continue;
        }
        let id = tokens[0].to_string();
        let tag = tokens[1].to_string();
        // VM_SIZE may be "0 B" (2 tokens) or "128M" / "0" (1 token).
        let (vm_size, date_start) = if tokens.len() >= 7
            && matches!(
                tokens[3],
                "B" | "KiB" | "MiB" | "GiB" | "TiB" | "KB" | "MB" | "GB"
            ) {
            (format!("{} {}", tokens[2], tokens[3]), 4)
        } else {
            (tokens[2].to_string(), 3)
        };

        if tokens.len() < date_start + 3 {
            continue;
        }
        let date = format!("{} {}", tokens[date_start], tokens[date_start + 1]);
        let vm_clock = tokens[date_start + 2].to_string();

        snapshots.push(VmSnapshot {
            id,
            tag,
            vm_size,
            date,
            vm_clock,
        });
    }

    snapshots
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
        Self::run_qemu_img(qemu_img, &args)?;
        Ok(())
    }

    fn inspect_disk(&self, qemu_img: &Path, disk_path: &Path) -> CoreResult<DiskInfo> {
        let args = QemuCommandBuilder::build_info_args(disk_path);
        let stdout = Self::run_qemu_img(qemu_img, &args)?;
        parse_qemu_img_info_json(&stdout)
    }

    fn resize_disk(&self, qemu_img: &Path, disk_path: &Path, new_size_gib: u32) -> CoreResult<()> {
        if new_size_gib == 0 || new_size_gib > 16_384 {
            return Err(CoreError::Validation(format!(
                "disk size must be between 1 GiB and 16384 GiB, got {new_size_gib}"
            )));
        }
        let args = QemuCommandBuilder::build_resize_args(disk_path, new_size_gib);
        Self::run_qemu_img(qemu_img, &args)?;
        Ok(())
    }

    fn list_snapshots(&self, qemu_img: &Path, disk_path: &Path) -> CoreResult<Vec<VmSnapshot>> {
        let args = QemuCommandBuilder::build_snapshot_list_args(disk_path);
        let stdout = Self::run_qemu_img(qemu_img, &args)?;
        Ok(parse_qemu_img_snapshots(&stdout))
    }

    fn create_snapshot(&self, qemu_img: &Path, disk_path: &Path, name: &str) -> CoreResult<()> {
        let safe_name = validate_snapshot_name(name)?;
        let args = QemuCommandBuilder::build_snapshot_create_args(disk_path, safe_name);
        Self::run_qemu_img(qemu_img, &args)?;
        Ok(())
    }

    fn restore_snapshot(&self, qemu_img: &Path, disk_path: &Path, name: &str) -> CoreResult<()> {
        let safe_name = validate_snapshot_name(name)?;
        let args = QemuCommandBuilder::build_snapshot_apply_args(disk_path, safe_name);
        Self::run_qemu_img(qemu_img, &args)?;
        Ok(())
    }

    fn delete_snapshot(&self, qemu_img: &Path, disk_path: &Path, name: &str) -> CoreResult<()> {
        let safe_name = validate_snapshot_name(name)?;
        let args = QemuCommandBuilder::build_snapshot_delete_args(disk_path, safe_name);
        Self::run_qemu_img(qemu_img, &args)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_qemu_img_info_json_accurately() {
        let sample = r#"{
            "virtual-size": 42949672960,
            "filename": "C:\\Users\\samuel\\Desktop\\RustQ\\data\\machines\\lab\\disk.qcow2",
            "cluster-size": 65536,
            "format": "qcow2",
            "actual-size": 3891200,
            "dirty-flag": false
        }"#;

        let info = parse_qemu_img_info_json(sample).expect("parse json");
        assert_eq!(info.format, "qcow2");
        assert_eq!(info.virtual_size_bytes, 42_949_672_960);
        assert_eq!(info.actual_size_bytes, 3_891_200);
        assert_eq!(info.backing_filename, None);
        assert!(!info.dirty_flag);
    }

    #[test]
    fn parses_qemu_9_img_info_json_ignoring_children_metadata() {
        let sample = r#"{
            "children": [
                {
                    "name": "file",
                    "info": {
                        "children": [],
                        "virtual-size": 196608,
                        "filename": "C:\\Users\\samuel\\AppData\\Local\\RustQ\\machines\\windows\\disk.qcow2",
                        "format": "file",
                        "actual-size": 200704
                    }
                }
            ],
            "virtual-size": 42949672960,
            "filename": "C:\\Users\\samuel\\AppData\\Local\\RustQ\\machines\\windows\\disk.qcow2",
            "cluster-size": 65536,
            "format": "qcow2",
            "actual-size": 200704,
            "dirty-flag": false
        }"#;

        let info = parse_qemu_img_info_json(sample).expect("parse qemu 9 json");
        assert_eq!(info.format, "qcow2");
        assert_eq!(info.virtual_size_bytes, 42_949_672_960);
        assert_eq!(info.actual_size_bytes, 200_704);
        assert_eq!(info.backing_filename, None);
        assert!(!info.dirty_flag);
    }

    #[test]
    fn parses_qemu_img_snapshot_table() {
        let sample = r#"Snapshot list:
ID        TAG                     VM SIZE                DATE       VM CLOCK     ICOUNT
1         clean-install               0 B 2026-12-16 14:22:10   00:00:00.000
2         before-upgrade          128 MiB 2026-12-16 15:05:44   00:12:04.210
"#;

        let snaps = parse_qemu_img_snapshots(sample);
        assert_eq!(snaps.len(), 2);
        assert_eq!(snaps[0].id, "1");
        assert_eq!(snaps[0].tag, "clean-install");
        assert_eq!(snaps[0].vm_size, "0 B");
        assert_eq!(snaps[0].date, "2026-12-16 14:22:10");
        assert_eq!(snaps[1].tag, "before-upgrade");
        assert_eq!(snaps[1].vm_size, "128 MiB");
    }

    #[test]
    fn validates_snapshot_names() {
        assert!(validate_snapshot_name("clean-install_v1.0").is_ok());
        assert!(validate_snapshot_name("   ").is_err());
        assert!(validate_snapshot_name("bad name with spaces").is_err());
        assert!(validate_snapshot_name("../escape").is_err());
    }
}
