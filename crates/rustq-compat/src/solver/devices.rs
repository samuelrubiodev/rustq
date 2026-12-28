use rustq_core::{Architecture, NetworkMode, NicModel};

use crate::facts::{DeviceBits, DisplayBits, HostOsInfo};
use crate::guest::GuestRequirements;
use crate::kb::schema::ConfidenceTier;
use crate::plan::{
    CompatDiagnostic, CompatRequest, DecisionTrace, DevicePlan, DiagnosticSeverity, DisplayBackend,
    PolicyMode,
};
use crate::solver::candidates::record_axis_decision;
use crate::solver::constraints::aarch64_assist_missing_usb;
use crate::solver::rank::CandidateRank;

/// Axis 6: resolves GPU, NIC, display backend, and USB peripherals.
pub fn resolve_devices(
    req: &CompatRequest<'_>,
    guest: &GuestRequirements,
    has_win11_assist: bool,
    diagnostics: &mut Vec<CompatDiagnostic>,
    trace: &mut DecisionTrace,
) -> DevicePlan {
    let devices_probed =
        req.qemu.probe_succeeded("-device help") && req.qemu.devices != DeviceBits::EMPTY;
    let displays_probed =
        req.qemu.probe_succeeded("-display help") && req.qemu.displays != DisplayBits::EMPTY;

    let gpu_candidates: &[(&str, DeviceBits)] = match req.spec.architecture {
        Architecture::X86_64 => &[
            ("virtio-vga", DeviceBits::VIRTIO_VGA),
            ("bochs-display", DeviceBits::BOCHS_DISPLAY),
            ("VGA", DeviceBits::VGA),
        ],
        Architecture::Aarch64 => &[
            ("virtio-gpu-pci", DeviceBits::VIRTIO_GPU_PCI),
            ("ramfb", DeviceBits::RAMFB),
        ],
    };

    let gpu_device = if devices_probed {
        if let Some((idx, (name, _))) = gpu_candidates
            .iter()
            .enumerate()
            .find(|(_, (_, bit))| req.qemu.devices.contains(*bit))
        {
            if idx > 0 {
                diagnostics.push(CompatDiagnostic {
                    code: "COMPAT-DEV-GPU-FALLBACK".to_string(),
                    severity: DiagnosticSeverity::Adaptation,
                    confidence: ConfidenceTier::Confirmed,
                    summary_key: "compat.devices.gpu_fallback".to_string(),
                    detail: format!(
                        "Preferred GPU '{}' was not reported by QEMU -device help; falling back to '{name}'.",
                        gpu_candidates[0].0
                    ),
                    action: None,
                });
            }
            (*name).to_string()
        } else {
            let tried = gpu_candidates
                .iter()
                .map(|(n, _)| *n)
                .collect::<Vec<_>>()
                .join(", ");
            diagnostics.push(CompatDiagnostic {
                code: "COMPAT-DEV-GPU-MISSING".to_string(),
                severity: DiagnosticSeverity::Blocker,
                confidence: ConfidenceTier::Confirmed,
                summary_key: "compat.devices.gpu_missing".to_string(),
                detail: format!(
                    "None of the supported GPU devices ([{tried}]) were reported by QEMU -device help."
                ),
                action: None,
            });
            gpu_candidates[0].0.to_string()
        }
    } else {
        gpu_candidates[0].0.to_string()
    };

    let mut network = req.spec.network.clone();
    if devices_probed && network.mode == NetworkMode::UserNat {
        let requested_bit = nic_device_bit(network.model);
        if !req.qemu.devices.contains(requested_bit) {
            let fallback_nic = if req.policy == PolicyMode::Automatic {
                guest
                    .preferred_nic_order
                    .iter()
                    .copied()
                    .find(|cand| req.qemu.devices.contains(nic_device_bit(*cand)))
            } else {
                None
            };

            if let Some(chosen_nic) = fallback_nic {
                let prev_name = network.model.qemu_device();
                network.model = chosen_nic;
                diagnostics.push(CompatDiagnostic {
                    code: "COMPAT-DEV-NIC-FALLBACK".to_string(),
                    severity: DiagnosticSeverity::Adaptation,
                    confidence: ConfidenceTier::Confirmed,
                    summary_key: "compat.devices.nic_fallback".to_string(),
                    detail: format!(
                        "Requested NIC device '{prev_name}' was not reported by QEMU -device help; falling back to '{}'.",
                        chosen_nic.qemu_device()
                    ),
                    action: None,
                });
            } else {
                diagnostics.push(CompatDiagnostic {
                    code: "COMPAT-DEV-NIC-MISSING".to_string(),
                    severity: DiagnosticSeverity::Blocker,
                    confidence: ConfidenceTier::Confirmed,
                    summary_key: "compat.devices.nic_missing".to_string(),
                    detail: format!(
                        "Requested NIC device '{}' was not reported by QEMU -device help and no compatible fallback is available.",
                        network.model.qemu_device()
                    ),
                    action: None,
                });
            }
        }
    }

    let display_candidates: [(DisplayBackend, DisplayBits); 4] =
        if matches!(req.host.os, HostOsInfo::MacOs { .. }) {
            [
                (DisplayBackend::Cocoa, DisplayBits::COCOA),
                (DisplayBackend::Gtk, DisplayBits::GTK),
                (DisplayBackend::Sdl, DisplayBits::SDL),
                (DisplayBackend::None, DisplayBits::NONE),
            ]
        } else {
            [
                (DisplayBackend::Gtk, DisplayBits::GTK),
                (DisplayBackend::Sdl, DisplayBits::SDL),
                (DisplayBackend::Cocoa, DisplayBits::COCOA),
                (DisplayBackend::None, DisplayBits::NONE),
            ]
        };

    let display_backend = if displays_probed {
        if let Some((idx, (backend, _))) = display_candidates
            .iter()
            .enumerate()
            .find(|(_, (_, bit))| req.qemu.displays.contains(*bit))
        {
            if idx > 0 {
                diagnostics.push(CompatDiagnostic {
                    code: "COMPAT-DEV-DISPLAY-FALLBACK".to_string(),
                    severity: DiagnosticSeverity::Adaptation,
                    confidence: ConfidenceTier::Confirmed,
                    summary_key: "compat.devices.display_fallback".to_string(),
                    detail: format!(
                        "Preferred display backend '{}' is unavailable in QEMU; falling back to '{}'.",
                        display_candidates[0].0.qemu_arg(false),
                        backend.qemu_arg(false)
                    ),
                    action: None,
                });
            }
            *backend
        } else {
            diagnostics.push(CompatDiagnostic {
                code: "COMPAT-DEV-DISPLAY-MISSING".to_string(),
                severity: DiagnosticSeverity::Blocker,
                confidence: ConfidenceTier::Confirmed,
                summary_key: "compat.devices.display_missing".to_string(),
                detail: "QEMU -display help did not report any display backend supported by RustQ (cocoa, gtk, sdl, none)."
                    .to_string(),
                action: None,
            });
            display_candidates[0].0
        }
    } else {
        display_candidates[0].0
    };

    let (usb_controller, usb_tablet, usb_kbd) = if devices_probed {
        let controller = req.qemu.devices.contains(DeviceBits::QEMU_XHCI);
        let tablet = controller && req.qemu.devices.contains(DeviceBits::USB_TABLET);
        let kbd = controller && req.qemu.devices.contains(DeviceBits::USB_KBD);
        (controller, tablet, kbd)
    } else {
        (true, true, true)
    };

    if aarch64_assist_missing_usb(req.spec.architecture, has_win11_assist, usb_controller) {
        diagnostics.push(CompatDiagnostic {
            code: "COMPAT-DEV-USB-MISSING-FOR-ASSIST".to_string(),
            severity: DiagnosticSeverity::Blocker,
            confidence: ConfidenceTier::Confirmed,
            summary_key: "compat.devices.usb_missing_for_assist".to_string(),
            detail: "AArch64 Windows 11 assist media requires a USB controller (qemu-xhci) for usb-storage, which was not reported by QEMU."
                .to_string(),
            action: None,
        });
    }

    let zoom_to_fit = display_backend == DisplayBackend::Gtk;
    let virtio_serial_supported = if devices_probed {
        req.qemu.devices.contains(DeviceBits::VIRTIO_SERIAL_PCI)
    } else {
        true
    };
    let clipboard_vdagent =
        req.spec.clipboard_sharing && req.qemu.has_chardev_qemu_vdagent && virtio_serial_supported;

    record_axis_decision(
        trace,
        "devices",
        Some(format!(
            "gpu={gpu_device}, display={}, usb={usb_controller}, clipboard_vdagent={clipboard_vdagent}",
            display_backend.qemu_arg(zoom_to_fit)
        )),
        Some(CandidateRank::new(1, 0, 100, 1)),
        Vec::new(),
        Vec::new(),
    );

    DevicePlan {
        gpu_device,
        display_backend,
        zoom_to_fit,
        guest_resolution: req.spec.guest_resolution,
        network,
        rtc_base: guest.rtc_base,
        usb_controller,
        usb_tablet,
        usb_kbd,
        clipboard_vdagent,
    }
}

fn nic_device_bit(model: NicModel) -> DeviceBits {
    match model {
        NicModel::VirtioNet => DeviceBits::VIRTIO_NET_PCI,
        NicModel::E1000 => DeviceBits::E1000,
        NicModel::Rtl8139 => DeviceBits::RTL8139,
    }
}
