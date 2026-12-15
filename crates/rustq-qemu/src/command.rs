use std::path::Path;

use rustq_core::{AcceleratorKind, Architecture, CoreResult, VmSpec};

/// Builds deterministic argument lists for `qemu-system-*` and `qemu-img` without executing them.
pub struct QemuCommandBuilder;

impl QemuCommandBuilder {
    /// Builds arguments for launching a VM with `qemu-system-x86_64` or `qemu-system-aarch64`.
    pub fn build_run_args(
        spec: &VmSpec,
        resolved_accelerator: AcceleratorKind,
    ) -> CoreResult<Vec<String>> {
        spec.validate()?;

        let mut args = vec!["-name".to_string(), spec.name.clone()];

        if spec.architecture == Architecture::X86_64 {
            args.push("-machine".to_string());
            args.push("q35".to_string());
        } else {
            args.push("-machine".to_string());
            args.push("virt".to_string());
        }

        if let Some(accel_flag) = resolved_accelerator.qemu_flag() {
            args.push("-accel".to_string());
            args.push(accel_flag.to_string());
        }

        args.extend([
            "-smp".to_string(),
            spec.cpu_cores.to_string(),
            "-m".to_string(),
            format!("{}M", spec.memory_mib),
        ]);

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

        args.push("-nic".to_string());
        args.push("user,model=e1000".to_string());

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
