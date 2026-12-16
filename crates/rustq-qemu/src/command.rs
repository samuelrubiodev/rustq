use std::path::Path;

use rustq_core::{
    AcceleratorKind, Architecture, BootOrder, CoreResult, FirmwareMode, HostCpuProfile,
    NetworkMode, VmSpec,
};

/// Builds deterministic argument lists for `qemu-system-*` and `qemu-img` without executing them.
pub struct QemuCommandBuilder;

impl QemuCommandBuilder {
    /// Builds arguments for launching a VM with `qemu-system-x86_64` or `qemu-system-aarch64`
    /// without attaching a QMP endpoint (used for clean command previews).
    pub fn build_run_args(
        spec: &VmSpec,
        resolved_accelerator: AcceleratorKind,
    ) -> CoreResult<Vec<String>> {
        Self::build_run_args_full(spec, resolved_accelerator, None, None)
    }

    /// Builds arguments for launching a VM, optionally binding a local QMP TCP server on
    /// `127.0.0.1:<port>` for ACPI shutdown, reset, pause/resume, and status queries.
    pub fn build_run_args_with_qmp(
        spec: &VmSpec,
        resolved_accelerator: AcceleratorKind,
        qmp_port: Option<u16>,
    ) -> CoreResult<Vec<String>> {
        Self::build_run_args_full(spec, resolved_accelerator, qmp_port, None)
    }

    /// Builds complete QEMU launch arguments using a generic host CPU profile.
    pub fn build_run_args_full(
        spec: &VmSpec,
        resolved_accelerator: AcceleratorKind,
        qmp_port: Option<u16>,
        ovmf: Option<(&Path, Option<&Path>)>,
    ) -> CoreResult<Vec<String>> {
        Self::build_run_args_for_host(
            spec,
            resolved_accelerator,
            HostCpuProfile::Generic,
            qmp_port,
            ovmf,
        )
    }

    /// Builds complete QEMU launch arguments tailored to the detected `host_cpu_profile`,
    /// including `-cpu`, WHPX `kernel-irqchip`, Hyper-V enlightenments, UEFI/OVMF pflash,
    /// custom user `extra_args`, and optional QMP endpoint.
    pub fn build_run_args_for_host(
        spec: &VmSpec,
        resolved_accelerator: AcceleratorKind,
        host_cpu_profile: HostCpuProfile,
        qmp_port: Option<u16>,
        ovmf: Option<(&Path, Option<&Path>)>,
    ) -> CoreResult<Vec<String>> {
        Self::build_run_args_with_options(
            spec,
            resolved_accelerator,
            host_cpu_profile,
            qmp_port,
            ovmf,
            None,
        )
    }

    /// Builds complete QEMU launch arguments including optional Secure Boot SMM protection
    /// and a virtual TPM 2.0 `swtpm` emulator socket.
    pub fn build_run_args_with_options(
        spec: &VmSpec,
        resolved_accelerator: AcceleratorKind,
        host_cpu_profile: HostCpuProfile,
        qmp_port: Option<u16>,
        ovmf: Option<(&Path, Option<&Path>)>,
        tpm_socket: Option<&Path>,
    ) -> CoreResult<Vec<String>> {
        spec.validate()?;

        let mut args = vec!["-name".to_string(), spec.name.clone()];
        let enable_smm_secboot = spec.architecture == Architecture::X86_64
            && spec.firmware == FirmwareMode::Uefi
            && spec.security.secure_boot
            && resolved_accelerator != AcceleratorKind::Whpx;

        if spec.architecture == Architecture::X86_64 {
            args.push("-machine".to_string());
            if enable_smm_secboot {
                args.push("q35,smm=on".to_string());
            } else {
                args.push("q35".to_string());
            }
        } else {
            args.push("-machine".to_string());
            args.push("virt".to_string());
        }

        if enable_smm_secboot {
            args.extend([
                "-global".to_string(),
                "driver=cfi.pflash01,property=secure,value=on".to_string(),
                "-global".to_string(),
                "ICH9-LPC.disable_s3=1".to_string(),
            ]);
        }

        if let Some(accel_flag) = resolved_accelerator.qemu_flag() {
            args.push("-accel".to_string());
            if resolved_accelerator == AcceleratorKind::Whpx
                && spec
                    .qemu_tuning
                    .whpx_irqchip
                    .should_disable_irqchip(host_cpu_profile)
            {
                args.push(format!("{accel_flag},kernel-irqchip=off"));
            } else {
                args.push(accel_flag.to_string());
            }
        }

        // Emit an explicit, host-compatible `-cpu` model so hybrid Intel CPUs (12th–14th Gen /
        // Core Ultra) and AMD Ryzen under WHPX avoid `svm` warnings and VP exit code 4 faults.
        let mut cpu_arg = match spec.architecture {
            Architecture::X86_64 => spec
                .qemu_tuning
                .cpu_model
                .resolve_x86_64(resolved_accelerator, host_cpu_profile)
                .to_string(),
            Architecture::Aarch64 => match resolved_accelerator {
                AcceleratorKind::Kvm | AcceleratorKind::Hvf => "host".to_string(),
                _ => "cortex-a72".to_string(),
            },
        };
        if spec.architecture == Architecture::X86_64 && spec.qemu_tuning.hyperv_enlightenments {
            cpu_arg.push_str(",hv_relaxed,hv_vapic,hv_spinlocks=0x1fff");
        }
        args.push("-cpu".to_string());
        args.push(cpu_arg);

        if spec.firmware == FirmwareMode::Uefi
            && let Some((code_path, vars_path)) = ovmf
        {
            if resolved_accelerator == AcceleratorKind::Whpx {
                // WHPX on Windows hangs at TianoCore with split `if=pflash` MMIO drives;
                // pass the combined UEFI firmware image via `-bios` instead.
                args.push("-bios".to_string());
                args.push(code_path.display().to_string());
            } else {
                args.push("-drive".to_string());
                args.push(format!(
                    "if=pflash,format=raw,readonly=on,file={}",
                    code_path.display()
                ));
                if let Some(vars) = vars_path {
                    args.push("-drive".to_string());
                    args.push(format!("if=pflash,format=raw,file={}", vars.display()));
                }
            }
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
        }

        if spec.iso_path.is_some() || spec.boot_order != BootOrder::DiskThenIso {
            args.push("-boot".to_string());
            args.push(spec.boot_order.qemu_arg().to_string());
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

        match spec.network.mode {
            NetworkMode::Isolated => {
                args.push("-nic".to_string());
                args.push("none".to_string());
            }
            NetworkMode::UserNat => {
                let mut netdev = String::from("user,id=net0");
                for rule in &spec.network.port_forwards {
                    netdev.push(',');
                    netdev.push_str(&rule.qemu_hostfwd_arg());
                }
                args.push("-netdev".to_string());
                args.push(netdev);
                args.push("-device".to_string());
                args.push(format!("{},netdev=net0", spec.network.model.qemu_device()));
            }
        }

        if spec.security.tpm_enabled
            && let Some(socket_path) = tpm_socket
        {
            args.extend([
                "-chardev".to_string(),
                format!("socket,id=chrtpm,path={}", socket_path.display()),
                "-tpmdev".to_string(),
                "emulator,id=tpm0,chardev=chrtpm".to_string(),
                "-device".to_string(),
                format!(
                    "{},tpmdev=tpm0",
                    spec.security.tpm_model.qemu_device(spec.architecture)
                ),
            ]);
        }

        for extra_arg in &spec.qemu_tuning.extra_args {
            let trimmed = extra_arg.trim();
            if !trimmed.is_empty() {
                args.push(trimmed.to_string());
            }
        }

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
