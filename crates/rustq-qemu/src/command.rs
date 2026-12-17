use std::path::Path;

/// Builds deterministic argument lists for `qemu-img` without executing them.
///
/// VM launch arguments are produced exclusively by `rustq-compat` (`LaunchPlan`) and serialized
/// by [`crate::emit::emit_launch_plan_with_paths`].
pub struct QemuCommandBuilder;

impl QemuCommandBuilder {
    /// Builds arguments for creating a virtual disk with `qemu-img create`.
    pub fn build_create_disk_args(disk_path: &Path, format: &str, size_gib: u32) -> Vec<String> {
        vec![
            "create".to_string(),
            "-f".to_string(),
            format.to_string(),
            disk_path.display().to_string(),
            format!("{size_gib}G"),
        ]
    }

    /// Builds arguments for inspecting disk metadata with `qemu-img info --output=json`.
    pub fn build_info_args(disk_path: &Path) -> Vec<String> {
        vec![
            "info".to_string(),
            "--output=json".to_string(),
            disk_path.display().to_string(),
        ]
    }

    /// Builds arguments for resizing a virtual disk with `qemu-img resize`.
    pub fn build_resize_args(disk_path: &Path, new_size_gib: u32) -> Vec<String> {
        vec![
            "resize".to_string(),
            disk_path.display().to_string(),
            format!("{new_size_gib}G"),
        ]
    }

    /// Builds arguments for listing internal snapshots with `qemu-img snapshot -l`.
    pub fn build_snapshot_list_args(disk_path: &Path) -> Vec<String> {
        vec![
            "snapshot".to_string(),
            "-l".to_string(),
            disk_path.display().to_string(),
        ]
    }

    /// Builds arguments for creating an internal snapshot with `qemu-img snapshot -c`.
    pub fn build_snapshot_create_args(disk_path: &Path, name: &str) -> Vec<String> {
        vec![
            "snapshot".to_string(),
            "-c".to_string(),
            name.to_string(),
            disk_path.display().to_string(),
        ]
    }

    /// Builds arguments for restoring an internal snapshot with `qemu-img snapshot -a`.
    pub fn build_snapshot_apply_args(disk_path: &Path, name: &str) -> Vec<String> {
        vec![
            "snapshot".to_string(),
            "-a".to_string(),
            name.to_string(),
            disk_path.display().to_string(),
        ]
    }

    /// Builds arguments for deleting an internal snapshot with `qemu-img snapshot -d`.
    pub fn build_snapshot_delete_args(disk_path: &Path, name: &str) -> Vec<String> {
        vec![
            "snapshot".to_string(),
            "-d".to_string(),
            name.to_string(),
            disk_path.display().to_string(),
        ]
    }
}
