use std::path::Path;

use rustq_compat::{AuxMediaPlan, FirmwarePlan, LaunchPlan, RtcBase, TpmPlan};
use rustq_core::{Architecture, BootOrder, DisplayWindowMode, NetworkMode};

/// Resolved per-VM firmware artifact paths supplied by the runtime launcher or previewer.
///
/// Keeping path resolution outside the emitter preserves 100% purity (zero filesystem I/O)
/// while guaranteeing `SplitPflash` never writes directly to global QEMU NVRAM templates and
/// `CombinedBios` points to the per-VM combined firmware image.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EmittedFirmwarePaths<'a> {
    pub combined_bios_path: Option<&'a Path>,
    pub nvram_path: Option<&'a Path>,
    pub assist_iso_path: Option<&'a Path>,
}

/// Pure emitter that translates a resolved [`LaunchPlan`] into deterministic `qemu-system-*` CLI args.
pub fn emit_launch_plan(
    plan: &LaunchPlan,
    qmp_port: Option<u16>,
    tpm_socket: Option<&Path>,
) -> Vec<String> {
    emit_launch_plan_with_paths(plan, qmp_port, tpm_socket, EmittedFirmwarePaths::default())
}

/// Pure emitter that translates a resolved [`LaunchPlan`] into deterministic `qemu-system-*` CLI args
/// using caller-resolved per-VM firmware paths.
///
/// Passes `vnc_port: None` so command previews stay free of ephemeral VNC flags.
pub fn emit_launch_plan_with_paths(
    plan: &LaunchPlan,
    qmp_port: Option<u16>,
    tpm_socket: Option<&Path>,
    firmware_paths: EmittedFirmwarePaths<'_>,
) -> Vec<String> {
    emit_launch_plan_with_display_mode(
        plan,
        qmp_port,
        None,
        tpm_socket,
        firmware_paths,
        DisplayWindowMode::ExternalQemu,
    )
}

/// Pure emitter that translates a resolved [`LaunchPlan`] into deterministic `qemu-system-*` CLI args
/// using caller-resolved per-VM firmware paths and an optional local loopback VNC port (`>= 5900`).
///
/// Preserves the plan's native `-display <backend>` flag. Use [`emit_launch_plan_with_display_mode`]
/// when launching in [`DisplayWindowMode::Embedded`] to force `-display none` whenever VNC is active.
pub fn emit_launch_plan_full(
    plan: &LaunchPlan,
    qmp_port: Option<u16>,
    vnc_port: Option<u16>,
    tpm_socket: Option<&Path>,
    firmware_paths: EmittedFirmwarePaths<'_>,
) -> Vec<String> {
    emit_launch_plan_with_display_mode(
        plan,
        qmp_port,
        vnc_port,
        tpm_socket,
        firmware_paths,
        DisplayWindowMode::ExternalQemu,
    )
}

/// Pure emitter that translates a resolved [`LaunchPlan`] into deterministic `qemu-system-*` CLI args
/// using caller-resolved per-VM firmware paths, an optional local loopback VNC port (`>= 5900`),
/// and the requested [`DisplayWindowMode`].
///
/// When `display_mode == DisplayWindowMode::Embedded` and `vnc_port` is `Some(port)` with
/// `port >= 5900`, emits `-display none` instead of the plan's native display backend so no
/// redundant external QEMU window opens. When `vnc_port` is absent (or `< 5900`), the plan's
/// native `-display <backend>` is preserved so the VM is never left blind.
pub fn emit_launch_plan_with_display_mode(
    plan: &LaunchPlan,
    qmp_port: Option<u16>,
    vnc_port: Option<u16>,
    tpm_socket: Option<&Path>,
    firmware_paths: EmittedFirmwarePaths<'_>,
    display_mode: DisplayWindowMode,
) -> Vec<String> {
    let mut args = vec!["-name".to_string(), plan.vm_name.clone()];

    args.push("-machine".to_string());
    if plan.machine.smm {
        args.push(format!("{},smm=on", plan.machine.name));
    } else {
        args.push(plan.machine.name.clone());
    }

    if plan.machine.smm {
        args.extend([
            "-global".to_string(),
            "driver=cfi.pflash01,property=secure,value=on".to_string(),
        ]);
    }
    if plan.machine.disable_s3 {
        args.extend(["-global".to_string(), "ICH9-LPC.disable_s3=1".to_string()]);
    }

    if let Some(accel_flag) = plan.accelerator.qemu_flag() {
        args.push("-accel".to_string());
        if plan.whpx_irqchip_off {
            args.push(format!("{accel_flag},kernel-irqchip=off"));
        } else {
            args.push(accel_flag.to_string());
        }
    }

    args.push("-cpu".to_string());
    args.push(plan.cpu.to_qemu_arg());

    match &plan.firmware {
        FirmwarePlan::LegacyBios => {}
        FirmwarePlan::CombinedBios { code_path, .. } => {
            let bios_path = firmware_paths
                .combined_bios_path
                .unwrap_or(code_path.as_path());
            args.push("-bios".to_string());
            args.push(bios_path.display().to_string());
        }
        FirmwarePlan::SplitPflash {
            code_path,
            vars_template_path,
            ..
        } => {
            args.push("-drive".to_string());
            args.push(format!(
                "if=pflash,format=raw,readonly=on,file={}",
                code_path.display()
            ));
            if let Some(vars) = firmware_paths.nvram_path.or(vars_template_path.as_deref()) {
                args.push("-drive".to_string());
                args.push(format!("if=pflash,format=raw,file={}", vars.display()));
            }
        }
    }

    args.extend([
        "-smp".to_string(),
        plan.cpu_cores.to_string(),
        "-m".to_string(),
        format!("{}M", plan.memory_mib),
    ]);

    args.push("-drive".to_string());
    args.push(format!(
        "file={},format={},if=virtio",
        plan.disk_path.display(),
        plan.disk_format.as_str()
    ));

    for extra in &plan.extra_disks {
        args.push("-drive".to_string());
        args.push(format!(
            "file={},format={},if=virtio",
            extra.path.display(),
            extra.format.as_str()
        ));
    }

    if let Some(ref iso) = plan.iso_path {
        args.push("-cdrom".to_string());
        args.push(iso.display().to_string());
    }

    let has_win11_assist = plan
        .auxiliary_media
        .iter()
        .any(|m| matches!(m, AuxMediaPlan::Win11UnattendIso { .. }));
    if has_win11_assist && let Some(assist_path) = firmware_paths.assist_iso_path {
        match plan.architecture {
            Architecture::X86_64 => {
                args.push("-drive".to_string());
                args.push(format!(
                    "file={},if=none,id=rustq_assist,media=cdrom,readonly=on",
                    assist_path.display()
                ));
                args.push("-device".to_string());
                args.push("ide-cd,drive=rustq_assist".to_string());
            }
            Architecture::Aarch64 => {
                if plan.devices.usb_controller {
                    args.push("-drive".to_string());
                    args.push(format!(
                        "file={},if=none,id=rustq_assist,format=raw,readonly=on",
                        assist_path.display()
                    ));
                    args.push("-device".to_string());
                    args.push("usb-storage,drive=rustq_assist,removable=on".to_string());
                }
            }
        }
    }

    if plan.iso_path.is_some() || plan.boot_order != BootOrder::DiskThenIso {
        args.push("-boot".to_string());
        args.push(plan.boot_order.qemu_arg().to_string());
    }

    args.push("-vga".to_string());
    args.push("none".to_string());

    args.push("-device".to_string());
    if matches!(
        plan.devices.gpu_device.as_str(),
        "virtio-vga" | "virtio-gpu-pci"
    ) {
        args.push(format!(
            "{},edid=on,xres={},yres={}",
            plan.devices.gpu_device,
            plan.devices.guest_resolution.width,
            plan.devices.guest_resolution.height
        ));
    } else {
        args.push(plan.devices.gpu_device.clone());
    }

    let display_arg = if display_mode == DisplayWindowMode::Embedded
        && vnc_port.is_some_and(|port| port >= 5900)
    {
        "none".to_string()
    } else {
        plan.devices
            .display_backend
            .qemu_arg(plan.devices.zoom_to_fit)
    };
    args.push("-display".to_string());
    args.push(display_arg);

    if plan.devices.rtc_base == RtcBase::Localtime {
        args.push("-rtc".to_string());
        args.push("base=localtime".to_string());
    }

    if plan.devices.usb_controller {
        args.push("-device".to_string());
        args.push("qemu-xhci".to_string());
    }
    if plan.devices.usb_tablet {
        args.push("-device".to_string());
        args.push("usb-tablet".to_string());
    }
    if plan.devices.usb_kbd {
        args.push("-device".to_string());
        args.push("usb-kbd".to_string());
    }

    match plan.devices.network.mode {
        NetworkMode::Isolated => {
            args.push("-nic".to_string());
            args.push("none".to_string());
        }
        NetworkMode::UserNat => {
            let mut netdev = String::from("user,id=net0");
            for rule in &plan.devices.network.port_forwards {
                netdev.push(',');
                netdev.push_str(&rule.qemu_hostfwd_arg());
            }
            args.push("-netdev".to_string());
            args.push(netdev);
            args.push("-device".to_string());
            args.push(format!(
                "{},netdev=net0",
                plan.devices.network.model.qemu_device()
            ));
        }
    }

    if let TpmPlan::SwtpmEmulator { device, .. } = &plan.tpm
        && let Some(socket_path) = tpm_socket
    {
        args.extend([
            "-chardev".to_string(),
            format!("socket,id=chrtpm,path={}", socket_path.display()),
            "-tpmdev".to_string(),
            "emulator,id=tpm0,chardev=chrtpm".to_string(),
            "-device".to_string(),
            format!("{device},tpmdev=tpm0"),
        ]);
    }

    if plan.devices.clipboard_vdagent {
        args.extend([
            "-chardev".to_string(),
            "qemu-vdagent,id=rustq_vdagent,name=vdagent,clipboard=on".to_string(),
            "-device".to_string(),
            "virtio-serial-pci".to_string(),
            "-device".to_string(),
            "virtserialport,chardev=rustq_vdagent,id=rustq_vdagent_port,name=com.redhat.spice.0"
                .to_string(),
        ]);
    }

    for extra in &plan.extra_args {
        let trimmed = extra.trim();
        if !trimmed.is_empty() {
            args.push(trimmed.to_string());
        }
    }

    if let Some(port) = qmp_port {
        args.push("-qmp".to_string());
        args.push(format!("tcp:127.0.0.1:{port},server=on,wait=off"));
    }

    if let Some(port) = vnc_port
        && port >= 5900
    {
        let display_num = port - 5900;
        args.push("-vnc".to_string());
        args.push(format!("127.0.0.1:{display_num},share=force-shared"));
    }

    args
}
