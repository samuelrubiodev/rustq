use std::collections::HashSet;

use rustq_compat::{
    AcceleratorContract, AuxMediaPlan, CompatActionKind, CompatDiagnostic, CompatResolution,
    DetectedIsoOs, DeviceBits, DiagnosedCause, DiagnosticSeverity, FirmwareArtifact,
    FirmwareDeliveryBits, FirmwarePlan, IsoFacts, LaunchReadiness, PolicyMode, ProbeCompleteness,
    QemuFacts, RecoveryMutation, TpmBackendBits,
};
use rustq_core::{
    AcceleratorKind, AppSettings, Architecture, AssistMediaPolicy, GuestOsProfile, WhpxIrqchipMode,
};

use crate::components::Tone;
use crate::i18n::Translator;

/// Computes the active `rustq-compat` policy mode from persisted settings.
///
/// Only `advanced_mode && strict_compat_policy` activates `PolicyMode::Strict`;
/// Simple Mode always resolves with `PolicyMode::Automatic`.
pub fn policy_mode_for_settings(settings: &AppSettings) -> PolicyMode {
    if settings.advanced_mode && settings.strict_compat_policy {
        PolicyMode::Strict
    } else {
        PolicyMode::Automatic
    }
}

/// Translates a [`CompatDiagnostic`] purely via its `summary_key` using the active [`Translator`].
///
/// Never leaks raw English `diag.detail` or Rust `Debug` strings into the primary UI.
pub fn localize_diagnostic(diag: &CompatDiagnostic, t: &Translator) -> String {
    let translated = t.t(&diag.summary_key);
    if translated != diag.summary_key {
        translated.to_string()
    } else {
        t.t("compat.readiness_adaptations_short").to_string()
    }
}

/// Translates a [`DiagnosedCause`] via its `summary_key` using the active [`Translator`].
pub fn localize_diagnosed_cause(cause: &DiagnosedCause, t: &Translator) -> String {
    let translated = t.t(&cause.summary_key);
    if translated != cause.summary_key {
        translated.to_string()
    } else {
        t.t("compat.diag_unknown_summary").to_string()
    }
}

fn diagnostic_dedup_group(summary_key: &str) -> &str {
    match summary_key {
        "compat.kb001.summary" | "compat.firmware.secboot_degraded" => "group.secboot_degraded",
        "compat.kb002.summary" | "compat.tpm.degraded" | "compat.win11_assist.attached" => {
            "group.tpm_and_assist"
        }
        other => other,
    }
}

/// Localizes and deduplicates diagnostics so redundant KB + solver entries collapse into
/// at most 3 concise, human-friendly bullet points.
pub fn deduplicated_diagnostic_messages(
    diagnostics: &[CompatDiagnostic],
    t: &Translator,
) -> Vec<(DiagnosticSeverity, String)> {
    let mut seen_groups: HashSet<&str> = HashSet::new();
    let mut seen_texts: HashSet<String> = HashSet::new();
    let mut out = Vec::new();

    for diag in diagnostics {
        let group = diagnostic_dedup_group(&diag.summary_key);
        if !seen_groups.insert(group) {
            continue;
        }
        let text = localize_diagnostic(diag, t);
        if !seen_texts.insert(text.clone()) {
            continue;
        }
        out.push((diag.severity, text));
        if out.len() >= 3 {
            break;
        }
    }
    out
}

/// Returns only pending 1-click [`CompatActionKind`] buttons that have not already been
/// applied automatically in `resolution.plan`.
pub fn filter_pending_actions(resolution: &CompatResolution) -> Vec<CompatActionKind> {
    let plan = &resolution.plan;
    let has_win11_assist = plan
        .auxiliary_media
        .iter()
        .any(|m| matches!(m, AuxMediaPlan::Win11UnattendIso { .. }));
    let uses_standard_uefi = matches!(
        plan.firmware,
        FirmwarePlan::CombinedBios { secure: false, .. }
            | FirmwarePlan::SplitPflash { secure: false, .. }
    );
    let uses_tcg = plan.accelerator == AcceleratorKind::Tcg;

    let mut actions = Vec::new();
    for diag in &resolution.diagnostics {
        let Some(act) = diag.action else {
            continue;
        };
        let already_applied = match act {
            CompatActionKind::AttachWin11Assist => has_win11_assist,
            CompatActionKind::FallbackStandardUefi => uses_standard_uefi,
            CompatActionKind::SwitchToTcg => uses_tcg,
            _ => false,
        };
        if already_applied && resolution.readiness != LaunchReadiness::Blocked {
            continue;
        }
        if !actions.contains(&act) {
            actions.push(act);
        }
    }
    actions
}

/// Returns a clean, short operating system display name (e.g., `"Windows 11"`, `"Linux"`, `"BSD"`).
pub fn short_os_label(
    guest_os: GuestOsProfile,
    iso_facts: Option<&IsoFacts>,
    t: &Translator,
) -> String {
    if let Some(facts) = iso_facts {
        match &facts.detected_os {
            DetectedIsoOs::Windows11 { .. } => return "Windows 11".to_string(),
            DetectedIsoOs::Windows10 { .. } => return "Windows 10".to_string(),
            DetectedIsoOs::WindowsUnknown => return "Windows".to_string(),
            DetectedIsoOs::Linux => return "Linux".to_string(),
            DetectedIsoOs::Bsd => return "BSD".to_string(),
            DetectedIsoOs::Unknown => {}
        }
    }
    match guest_os {
        GuestOsProfile::Windows11 | GuestOsProfile::Windows10 => "Windows".to_string(),
        GuestOsProfile::LinuxModern | GuestOsProfile::LinuxLegacy => "Linux".to_string(),
        GuestOsProfile::Bsd => "BSD".to_string(),
        GuestOsProfile::Generic => t.t("create_vm.custom_profile").to_string(),
    }
}

/// Returns a compact probed TPM availability badge for Advanced Mode.
pub fn tpm_probe_badge(qemu: &QemuFacts, t: &Translator) -> (String, Tone) {
    if qemu.tpm_backends.contains(TpmBackendBits::EMULATOR) {
        if qemu.swtpm.is_some() {
            (t.t("compat.tpm_swtpm_available").to_string(), Tone::Success)
        } else {
            (
                t.t("compat.tpm_native_available").to_string(),
                Tone::Success,
            )
        }
    } else {
        (t.t("compat.tpm_unavailable").to_string(), Tone::Warning)
    }
}

/// Probed host/QEMU availability for the Hardware security switches (`UEFI`, `TPM 2.0`, `SecureBoot`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HardwareSecurityCapabilities {
    pub uefi_available: bool,
    pub uefi_reason: Option<String>,
    pub tpm_available: bool,
    pub tpm_reason: Option<String>,
    pub secure_boot_available: bool,
    pub secure_boot_reason: Option<String>,
}

/// Evaluates whether `UEFI (OVMF)`, `TPM 2.0`, and `SecureBoot` can actually be enabled on the
/// active host/QEMU/accelerator combination, returning concise localized reasons when unavailable.
pub fn hardware_security_capabilities(
    qemu: &QemuFacts,
    arch: Architecture,
    effective_accel: AcceleratorKind,
    guest_os: GuestOsProfile,
    win11_assist: AssistMediaPolicy,
    t: &Translator,
) -> HardwareSecurityCapabilities {
    let contract = AcceleratorContract::for_kind(effective_accel);
    let is_fallback = qemu.completeness == ProbeCompleteness::FallbackOnly;

    let fw_compatible_delivery = |fw: &FirmwareArtifact| {
        (contract.supports_split_pflash
            && fw
                .delivery_modes
                .contains(FirmwareDeliveryBits::SPLIT_PFLASH))
            || fw
                .delivery_modes
                .contains(FirmwareDeliveryBits::COMBINED_BIOS)
    };

    let uefi_available = is_fallback
        || qemu.firmwares.iter().any(|fw| {
            fw.arch == arch
                && (!fw.requires_smm || contract.supports_smm)
                && fw_compatible_delivery(fw)
        });
    let uefi_reason = (!uefi_available).then(|| t.t("dashboard.hw_unavailable").to_string());

    let tpm_available = if is_fallback {
        false
    } else {
        let tpmdev_ok = !qemu.probe_succeeded("-tpmdev help")
            || qemu.tpm_backends.contains(TpmBackendBits::EMULATOR);
        let devices_probed =
            qemu.probe_succeeded("-device help") && qemu.devices != DeviceBits::EMPTY;
        let has_tpm_device = match arch {
            Architecture::X86_64 => {
                qemu.devices.contains(DeviceBits::TPM_CRB)
                    || qemu.devices.contains(DeviceBits::TPM_TIS)
            }
            Architecture::Aarch64 => qemu.devices.contains(DeviceBits::TPM_TIS_DEVICE),
        };
        qemu.swtpm.is_some() && tpmdev_ok && (!devices_probed || has_tpm_device)
    };
    let tpm_reason = (!tpm_available).then(|| {
        if guest_os == GuestOsProfile::Windows11 && win11_assist != AssistMediaPolicy::Disable {
            t.t("dashboard.hw_tpm_win11_assist").to_string()
        } else {
            t.t("dashboard.hw_tpm_unavailable").to_string()
        }
    });

    let secure_boot_available = if effective_accel == AcceleratorKind::Whpx {
        false
    } else if is_fallback {
        true
    } else {
        qemu.firmwares.iter().any(|fw| {
            fw.arch == arch
                && fw.secure_boot
                && (!fw.requires_smm || contract.supports_smm)
                && fw_compatible_delivery(fw)
        })
    };
    let secure_boot_reason = (!secure_boot_available).then(|| {
        if effective_accel == AcceleratorKind::Whpx {
            t.t("dashboard.hw_secboot_whpx_unsupported").to_string()
        } else {
            t.t("dashboard.hw_unavailable").to_string()
        }
    });

    HardwareSecurityCapabilities {
        uefi_available,
        uefi_reason,
        tpm_available,
        tpm_reason,
        secure_boot_available,
        secure_boot_reason,
    }
}

/// Formats a [`RecoveryMutation`] into a concise, human-readable label (never raw `Debug`).
pub fn describe_recovery_mutation(mutation: &RecoveryMutation, t: &Translator) -> String {
    match mutation {
        RecoveryMutation::SetCpuModel(model) => {
            format!("{}: {}", t.t("compat.mut_cpu_model"), model.label())
        }
        RecoveryMutation::SetWhpxIrqchip(mode) => {
            let mode_str = match mode {
                WhpxIrqchipMode::Auto => t.t("dashboard.adv_whpx_auto"),
                WhpxIrqchipMode::Off => t.t("dashboard.adv_whpx_off"),
                WhpxIrqchipMode::On => t.t("dashboard.adv_whpx_on"),
            };
            format!("{}: {}", t.t("compat.mut_whpx_irqchip"), mode_str)
        }
        RecoveryMutation::DisableHyperVEnlightenments => {
            t.t("compat.mut_disable_hyperv").to_string()
        }
        RecoveryMutation::FallbackStandardUefi => t.t("compat.mut_fallback_uefi").to_string(),
        RecoveryMutation::SwitchAccelerator(accel) => format!(
            "{}: {}",
            t.t("compat.mut_switch_accel"),
            accel.qemu_flag().unwrap_or("tcg").to_uppercase()
        ),
        RecoveryMutation::AttachWin11AssistMedia => {
            t.t("compat.mut_attach_win11_assist").to_string()
        }
        RecoveryMutation::ToggleSafeFlag(flag) => format!(
            "{}: {}",
            t.t("compat.mut_safe_flag"),
            flag.qemu_args().join(" ")
        ),
    }
}

/// Localized label for a 1-click [`CompatActionKind`] CTA.
pub fn compat_action_label(action: CompatActionKind, t: &Translator) -> String {
    match action {
        CompatActionKind::AttachWin11Assist => t.t("compat.action_attach_win11_assist").to_string(),
        CompatActionKind::FallbackStandardUefi => t.t("compat.action_fallback_uefi").to_string(),
        CompatActionKind::SwitchToTcg => t.t("compat.action_switch_tcg").to_string(),
        CompatActionKind::SwitchToWestmere => t.t("compat.action_switch_westmere").to_string(),
        CompatActionKind::DisableHyperV => t.t("compat.action_disable_hyperv").to_string(),
        CompatActionKind::EnableWhpxGuide => t.t("compat.action_whpx_guide").to_string(),
        CompatActionKind::FixKvmPermissionsGuide => t.t("compat.action_kvm_guide").to_string(),
    }
}
