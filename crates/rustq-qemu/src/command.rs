use std::path::Path;

use rustq_core::{AcceleratorKind, CoreResult, VmSpec};

/// Builds deterministic argument lists for `qemu-system-*` and `qemu-img` without executing them.
pub struct QemuCommandBuilder;

impl QemuCommandBuilder {
    /// Builds arguments for launching a VM with `qemu-system-x86_64` or `qemu-system-aarch64`.
    pub fn build_run_args(
        spec: &VmSpec,
        resolved_accelerator: AcceleratorKind,
    ) -> CoreResult<Vec<String>> {
        spec.validate()?;

        let mut args = vec![
            "-name".to_string(),
            spec.name.clone(),
            "-smp".to_string(),
            spec.cpu_cores.to_string(),
            "-m".to_string(),
            format!("{}M", spec.memory_mib),
        ];

        if let Some(accel_flag) = resolved_accelerator.qemu_flag() {
            args.push("-accel".to_string());
            args.push(accel_flag.to_string());
        }

        args.push("-drive".to_string());
        args.push(format!(
            "file={},format={},if=virtio",
            spec.disk_path.display(),
            spec.disk_format.as_str()
        ));

        if let Some(ref iso) = spec.iso_path {
            args.push("-cdrom".to_string());
            args.push(iso.display().to_string());
            args.push("-boot".to_string());
            args.push("order=dc".to_string());
        }

        args.push("-device".to_string());
        args.push(format!(
            "virtio-vga,xres={},yres={}",
            spec.guest_resolution.width, spec.guest_resolution.height
        ));

        Ok(args)
    }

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
}
