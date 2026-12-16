use std::path::Path;

use rustq_core::{AcceleratorKind, Architecture, CoreResult, VmSpec};

/// Builds deterministic argument lists for `qemu-system-*` and `qemu-img` without executing them.
pub struct QemuCommandBuilder;

impl QemuCommandBuilder {
    /// Builds arguments for launching a VM with `qemu-system-x86_64` or `qemu-system-aarch64`
    /// without attaching a QMP endpoint (used for clean command previews).
    pub fn build_run_args(
        spec: &VmSpec,
        resolved_accelerator: AcceleratorKind,
    ) -> CoreResult<Vec<String>> {
        Self::build_run_args_with_qmp(spec, resolved_accelerator, None)
    }

    /// Builds arguments for launching a VM, optionally binding a local QMP TCP server on
    /// `127.0.0.1:<port>` for ACPI shutdown, reset, pause/resume, and status queries.
    pub fn build_run_args_with_qmp(
        spec: &VmSpec,
        resolved_accelerator: AcceleratorKind,
        qmp_port: Option<u16>,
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

        for extra in &spec.extra_disks {
            args.push("-drive".to_string());
            args.push(format!(
                "file={},format={},if=virtio",
                extra.path.display(),
                extra.format.as_str()
            ));
        }

        if let Some(ref iso) = spec.iso_path {
            args.push("-cdrom".to_string());
            args.push(iso.display().to_string());
            args.push("-boot".to_string());
            args.push("order=dc".to_string());
        }

        // Disable legacy default VGA and expose an explicit VirtIO display with EDID resolution.
        args.push("-vga".to_string());
        args.push("none".to_string());

        let gpu_device = match spec.architecture {
            Architecture::X86_64 => "virtio-vga",
            Architecture::Aarch64 => "virtio-gpu-pci",
        };
        args.push("-device".to_string());
        args.push(format!(
            "{gpu_device},edid=on,xres={},yres={}",
            spec.guest_resolution.width, spec.guest_resolution.height
        ));

        // Use zoom-to-fit so guest resolutions scale cleanly inside the host window without clipping.
        args.push("-display".to_string());
        #[cfg(target_os = "macos")]
        args.push("cocoa,zoom-to-fit=on".to_string());
        #[cfg(not(target_os = "macos"))]
        args.push("gtk,zoom-to-fit=on".to_string());

        // Attach a USB 3.0 controller with absolute pointer (usb-tablet) and USB keyboard
        // so the mouse never traps, drifts, or desyncs across resolutions and DPI scaling.
        args.extend([
            "-device".to_string(),
            "qemu-xhci".to_string(),
            "-device".to_string(),
            "usb-tablet".to_string(),
            "-device".to_string(),
            "usb-kbd".to_string(),
        ]);

        args.push("-nic".to_string());
        args.push("user,model=e1000".to_string());

        if let Some(port) = qmp_port {
            args.push("-qmp".to_string());
            args.push(format!("tcp:127.0.0.1:{port},server=on,wait=off"));
        }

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
