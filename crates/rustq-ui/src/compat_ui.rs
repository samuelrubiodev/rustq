use std::collections::HashSet;

use gpui::{Context, IntoElement, SharedString, div, prelude::*, px};
use rustq_compat::{
    AcceleratorContract, AuxMediaPlan, CauseCertainty, CompatActionKind, CompatDiagnostic,
    CompatResolution, DetectedIsoOs, DeviceBits, DiagnosedCause, DiagnosisReport,
    DiagnosticSeverity, FirmwareArtifact, FirmwareDeliveryBits, FirmwarePlan, IsoFacts,
    IsoInspectionConfidence, LaunchReadiness, PolicyMode, ProbeCompleteness, QemuFacts,
    RecoveryMutation, RecoverySession, TpmBackendBits, sanitize_logs_for_issue,
};
use rustq_core::{
    AcceleratorKind, AppSettings, Architecture, AssistMediaPolicy, GuestOsProfile, WhpxIrqchipMode,
};

use crate::app::{ActiveRecoveryTrial, RecoveryTrialState, RustQApp};
use crate::components::{ButtonVariant, Tone, button, icon, on_app};
use crate::i18n::Translator;
use crate::theme::{ThemePalette, Tokens};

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

/// Renders a clean, aligned `Operating System` inspector row with a discreet `(i)` toggle
/// that reveals ISO edition, build, verification, and EFI boot details without ever overflowing.
#[allow(clippy::too_many_arguments)]
pub fn render_os_summary_row(
    id_prefix: &'static str,
    guest_os: GuestOsProfile,
    iso_facts: Option<&IsoFacts>,
    expanded: bool,
    vm_id_for_align: Option<String>,
    theme: &ThemePalette,
    t: &Translator,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let os_name = short_os_label(guest_os, iso_facts, t);
    let active_facts = iso_facts.filter(|f| {
        f.detected_os != DetectedIsoOs::Unknown && f.confidence != IsoInspectionConfidence::Unknown
    });
    let has_info = active_facts.is_some();
    let toggle_key = id_prefix.to_string();
    let hover_bg = theme.surface_hover;
    let info_bg = if expanded {
        theme.surface_active
    } else {
        gpui::transparent_black()
    };
    let info_fg = if expanded {
        theme.accent
    } else {
        theme.text_muted
    };

    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .border_b_1()
        .border_color(theme.border_subtle)
        .child(
            div()
                .w_full()
                .min_w_0()
                .flex()
                .items_center()
                .justify_between()
                .gap(Tokens::GAP_MD)
                .px(px(16.0))
                .py(px(10.0))
                .child(
                    div()
                        .text_size(Tokens::TEXT_SM)
                        .text_color(theme.text_muted)
                        .flex_shrink_0()
                        .child(t.t("compat.os_label").to_string()),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(Tokens::GAP_SM)
                        .min_w_0()
                        .child(
                            div()
                                .text_size(Tokens::TEXT_SM)
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .min_w_0()
                                .overflow_hidden()
                                .child(os_name),
                        )
                        .when(has_info, |row| {
                            row.child(
                                div()
                                    .id(SharedString::from(format!("{id_prefix}-iso-info-toggle")))
                                    .size(px(20.0))
                                    .rounded(Tokens::RADIUS_SM)
                                    .bg(info_bg)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .flex_shrink_0()
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(hover_bg))
                                    .child(icon("icons/info.svg", px(12.0), info_fg))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.toggle_iso_details(&toggle_key, cx);
                                    })),
                            )
                        }),
                ),
        )
        .when(expanded && has_info, |col| {
            let Some(facts) = active_facts else {
                return col;
            };
            let (edition, build) = match &facts.detected_os {
                DetectedIsoOs::Windows11 { build, image_name }
                | DetectedIsoOs::Windows10 { build, image_name } => {
                    (image_name.clone(), build.or(facts.wim_build))
                }
                _ => (None, facts.wim_build),
            };
            let verification = match facts.confidence {
                IsoInspectionConfidence::Verified => t.t("compat.iso_verified").to_string(),
                IsoInspectionConfidence::Inferred | IsoInspectionConfidence::Unknown => {
                    t.t("compat.iso_inferred").to_string()
                }
            };
            let verification_color = if facts.confidence == IsoInspectionConfidence::Verified {
                theme.accent
            } else {
                theme.text_secondary
            };
            let suggested = facts.suggested_guest_os();
            let show_apply = suggested.is_some_and(|s| s != guest_os);

            col.child(
                div().w_full().min_w_0().px(px(16.0)).pb(px(12.0)).child(
                    div()
                        .w_full()
                        .min_w_0()
                        .p(px(10.0))
                        .rounded(Tokens::RADIUS_SM)
                        .bg(theme.control_bg)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .flex()
                        .flex_col()
                        .gap(Tokens::GAP_XS)
                        .when_some(edition, |card, ed| {
                            card.child(compact_detail_kv(
                                t.t("compat.iso_edition").to_string(),
                                ed,
                                theme.text_primary,
                                theme,
                            ))
                        })
                        .when_some(build, |card, b| {
                            card.child(compact_detail_kv(
                                t.t("compat.iso_build").to_string(),
                                b.to_string(),
                                theme.text_primary,
                                theme,
                            ))
                        })
                        .child(compact_detail_kv(
                            t.t("compat.iso_verification").to_string(),
                            verification,
                            verification_color,
                            theme,
                        ))
                        .when(facts.has_efi_boot, |card| {
                            card.child(compact_detail_kv(
                                t.t("compat.iso_efi_boot").to_string(),
                                t.t("compat.iso_yes").to_string(),
                                theme.text_primary,
                                theme,
                            ))
                        })
                        .when(show_apply, |card| {
                            let target_profile = suggested.unwrap_or(GuestOsProfile::Generic);
                            let cta_label = if vm_id_for_align.is_some() {
                                t.t("compat.iso_align_profile").to_string()
                            } else {
                                t.t("compat.iso_apply_profile").to_string()
                            };
                            let vm_id_opt = vm_id_for_align.clone();
                            card.child(div().pt(px(4.0)).flex().child(button(
                                SharedString::from(format!("{id_prefix}-apply-iso-profile")),
                                cta_label,
                                None,
                                ButtonVariant::Secondary,
                                theme,
                                on_app(cx, move |this, cx| {
                                    if let Some(ref vm_id) = vm_id_opt {
                                        this.align_vm_guest_os_from_iso(vm_id, target_profile, cx);
                                    } else {
                                        this.set_vm_draft_guest_os(target_profile, cx);
                                    }
                                }),
                            )))
                        }),
                ),
            )
        })
}

fn compact_detail_kv(
    label: String,
    value: String,
    value_color: gpui::Hsla,
    theme: &ThemePalette,
) -> impl IntoElement {
    div()
        .w_full()
        .min_w_0()
        .flex()
        .items_center()
        .justify_between()
        .gap(Tokens::GAP_SM)
        .child(
            div()
                .text_size(Tokens::TEXT_XS)
                .text_color(theme.text_muted)
                .flex_shrink_0()
                .child(label),
        )
        .child(
            div()
                .text_size(Tokens::TEXT_XS)
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(value_color)
                .min_w_0()
                .overflow_hidden()
                .child(value),
        )
}

/// Renders the compact pre-flight compatibility banner for all 4 [`LaunchReadiness`] states:
/// - `Ready`: hidden (unless actively probing).
/// - `ReadyWithAdaptations`: subtle 1-line bar + discreet `(i)` toggle for localized, deduplicated bullets.
/// - `ReadyWithWarnings`: subtle 1-line warning bar + `(i)` toggle + pending user actions only.
/// - `Blocked`: `Danger` banner expanded by default with localized reasons and 1-click fixes.
#[allow(clippy::too_many_arguments)]
pub fn render_preflight_banner(
    id_prefix: &'static str,
    resolution: &CompatResolution,
    iso_facts: Option<&IsoFacts>,
    vm_id: Option<String>,
    is_probing: bool,
    expanded: bool,
    theme: &ThemePalette,
    t: &Translator,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let show_card = is_probing || resolution.readiness != LaunchReadiness::Ready;
    if !show_card {
        return div();
    }

    let (title, tone, icon_path) = match resolution.readiness {
        LaunchReadiness::Ready => (
            t.t("compat.probing_qemu").to_string(),
            Tone::Neutral,
            "icons/info.svg",
        ),
        LaunchReadiness::ReadyWithAdaptations => (
            t.t("compat.readiness_adaptations_short").to_string(),
            Tone::Info,
            "icons/info.svg",
        ),
        LaunchReadiness::ReadyWithWarnings => (
            t.t("compat.readiness_warnings").to_string(),
            Tone::Warning,
            "icons/alert-triangle.svg",
        ),
        LaunchReadiness::Blocked => (
            t.t("compat.readiness_blocked").to_string(),
            Tone::Danger,
            "icons/alert-triangle.svg",
        ),
    };

    let (bg, border, accent_fg) = match tone {
        Tone::Success => (theme.success_subtle, theme.success, theme.success),
        Tone::Info | Tone::Accent => (theme.control_bg, theme.border, theme.accent),
        Tone::Warning => (
            theme.warning_subtle,
            theme.warning.opacity(0.45),
            theme.warning,
        ),
        Tone::Danger => (theme.danger_subtle, theme.danger, theme.danger),
        Tone::Neutral => (theme.control_bg, theme.border, theme.text_secondary),
    };

    let has_mismatch = resolution
        .diagnostics
        .iter()
        .any(|d| d.code == "COMPAT-ISO-PROFILE-MISMATCH");
    let suggested_profile = iso_facts.and_then(IsoFacts::suggested_guest_os);
    let actions = filter_pending_actions(resolution);
    let visible_diags = deduplicated_diagnostic_messages(&resolution.diagnostics, t);

    let is_blocked = resolution.readiness == LaunchReadiness::Blocked;
    let details_open = is_blocked || expanded;
    let has_toggle = !is_blocked && !visible_diags.is_empty();
    let toggle_key = id_prefix.to_string();
    let hover_bg = theme.surface_hover;
    let info_btn_bg = if expanded {
        theme.surface_active
    } else {
        gpui::transparent_black()
    };
    let info_btn_fg = if expanded {
        theme.accent
    } else {
        theme.text_muted
    };

    let show_actions = !actions.is_empty() || (has_mismatch && suggested_profile.is_some());

    div().w_full().min_w_0().child(
        div()
            .w_full()
            .min_w_0()
            .px(px(11.0))
            .py(px(8.0))
            .rounded(Tokens::RADIUS_MD)
            .bg(bg)
            .border_1()
            .border_color(border)
            .flex()
            .flex_col()
            .gap(Tokens::GAP_SM)
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(Tokens::GAP_SM)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(Tokens::GAP_SM)
                            .flex_1()
                            .min_w_0()
                            .child(icon(icon_path, px(13.0), accent_fg))
                            .child(
                                div()
                                    .text_size(Tokens::TEXT_SM)
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(theme.text_primary)
                                    .min_w_0()
                                    .child(title),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(Tokens::GAP_SM)
                            .flex_shrink_0()
                            .when(
                                is_probing && resolution.readiness != LaunchReadiness::Ready,
                                |row| {
                                    row.child(
                                        div()
                                            .text_size(Tokens::TEXT_XS)
                                            .text_color(theme.text_muted)
                                            .child(t.t("compat.probing_qemu").to_string()),
                                    )
                                },
                            )
                            .when(has_toggle, |row| {
                                row.child(
                                    div()
                                        .id(SharedString::from(format!(
                                            "{id_prefix}-preflight-toggle"
                                        )))
                                        .size(px(22.0))
                                        .rounded(Tokens::RADIUS_SM)
                                        .bg(info_btn_bg)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .hover(move |s| s.bg(hover_bg))
                                        .child(icon("icons/info.svg", px(13.0), info_btn_fg))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.toggle_preflight_details(&toggle_key, cx);
                                        })),
                                )
                            }),
                    ),
            )
            .when(details_open && !visible_diags.is_empty(), |col| {
                col.child(
                    div()
                        .w_full()
                        .min_w_0()
                        .pt(px(6.0))
                        .border_t_1()
                        .border_color(theme.border_subtle)
                        .flex()
                        .flex_col()
                        .gap(Tokens::GAP_XS)
                        .children(visible_diags.into_iter().map(|(sev, msg)| {
                            let bullet_color = match sev {
                                DiagnosticSeverity::Blocker => theme.danger,
                                DiagnosticSeverity::Warning => theme.warning,
                                DiagnosticSeverity::Info | DiagnosticSeverity::Adaptation => {
                                    theme.accent
                                }
                            };
                            div()
                                .w_full()
                                .min_w_0()
                                .flex()
                                .items_start()
                                .gap(Tokens::GAP_SM)
                                .child(
                                    div()
                                        .mt(px(5.0))
                                        .size(px(4.0))
                                        .rounded(Tokens::RADIUS_PILL)
                                        .bg(bullet_color)
                                        .flex_shrink_0(),
                                )
                                .child(
                                    div()
                                        .text_size(Tokens::TEXT_SM)
                                        .text_color(theme.text_secondary)
                                        .flex_1()
                                        .min_w_0()
                                        .child(msg),
                                )
                        })),
                )
            })
            .when(show_actions, |col| {
                let vm_id_align = vm_id.clone();
                col.child(
                    div()
                        .pt(px(2.0))
                        .flex()
                        .flex_wrap()
                        .gap(Tokens::GAP_SM)
                        .children(actions.into_iter().enumerate().map(|(idx, action)| {
                            let label = compat_action_label(action, t);
                            let vm_id_for_btn = vm_id.clone();
                            button(
                                SharedString::from(format!("{id_prefix}-act-{idx}")),
                                label,
                                None,
                                ButtonVariant::Secondary,
                                theme,
                                on_app(cx, move |this, cx| {
                                    if let Some(ref id) = vm_id_for_btn {
                                        this.apply_compat_action(id, action, cx);
                                    } else {
                                        this.apply_draft_compat_action(action, cx);
                                    }
                                }),
                            )
                        }))
                        .when(has_mismatch && suggested_profile.is_some(), |row| {
                            let target = suggested_profile.unwrap_or(GuestOsProfile::Generic);
                            row.child(button(
                                SharedString::from(format!("{id_prefix}-align-iso")),
                                t.t("compat.iso_align_profile").to_string(),
                                None,
                                ButtonVariant::Secondary,
                                theme,
                                on_app(cx, move |this, cx| {
                                    if let Some(ref id) = vm_id_align {
                                        this.align_vm_guest_os_from_iso(id, target, cx);
                                    } else {
                                        this.set_vm_draft_guest_os(target, cx);
                                    }
                                }),
                            ))
                        }),
                )
            }),
    )
}

/// Renders the Evidence Diagnosis card + Reversible Guided Recovery bar (used in Dashboard and Logs tab).
#[allow(clippy::too_many_arguments)]
pub fn render_diagnosis_and_recovery_card(
    id_prefix: &'static str,
    vm_id: &str,
    diagnosis: Option<&DiagnosisReport>,
    recovery_session: Option<&RecoverySession>,
    active_trial: Option<&ActiveRecoveryTrial>,
    advanced_mode: bool,
    theme: &ThemePalette,
    t: &Translator,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let has_trial_for_vm = active_trial.is_some_and(|tr| tr.vm_id == vm_id);
    let show_anything = diagnosis.is_some() || recovery_session.is_some() || has_trial_for_vm;

    let vm_id_copy_logs = vm_id.to_string();
    let vm_id_start_rec = vm_id.to_string();
    let vm_id_try_rec = vm_id.to_string();
    let vm_id_commit = vm_id.to_string();
    let vm_id_next = vm_id.to_string();
    let vm_id_revert = vm_id.to_string();
    let copied_notice = t.t("compat.diag_copied_notice").to_string();

    div().when(show_anything, |outer| {
        let mut inner = div()
            .w_full()
            .p(px(14.0))
            .rounded(Tokens::RADIUS_MD)
            .bg(theme.surface)
            .border_1()
            .border_color(theme.border_strong)
            .flex()
            .flex_col()
            .gap(Tokens::GAP_MD);

        // 1. Diagnosis section
        if let Some(report) = diagnosis {
            let (cert_label, cert_bg, cert_border, cert_fg) = match report.overall_certainty {
                CauseCertainty::Confirmed => (
                    t.t("compat.diag_certainty_confirmed").to_string(),
                    theme.danger_subtle,
                    theme.danger,
                    theme.danger,
                ),
                CauseCertainty::Possible => (
                    t.t("compat.diag_certainty_possible").to_string(),
                    theme.warning_subtle,
                    theme.warning,
                    theme.warning,
                ),
                CauseCertainty::Unknown => (
                    t.t("compat.diag_certainty_unknown").to_string(),
                    theme.control_bg,
                    theme.border,
                    theme.text_secondary,
                ),
            };

            let sanitized_text = if !report.sanitized_log_excerpt.is_empty() {
                report.sanitized_log_excerpt.join("\n")
            } else {
                String::new()
            };

            inner = inner.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(Tokens::GAP_SM)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(Tokens::GAP_SM)
                            .child(icon("icons/alert-triangle.svg", px(14.0), cert_fg))
                            .child(
                                div()
                                    .text_size(Tokens::TEXT_SM)
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child(t.t("compat.diag_title").to_string()),
                            )
                            .child(
                                div()
                                    .px(px(7.0))
                                    .py(px(2.0))
                                    .rounded(Tokens::RADIUS_PILL)
                                    .bg(cert_bg)
                                    .border_1()
                                    .border_color(cert_border)
                                    .text_size(Tokens::TEXT_XS)
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(cert_fg)
                                    .child(cert_label),
                            ),
                    )
                    .when(advanced_mode, |row| {
                        row.child(button(
                            SharedString::from(format!("{id_prefix}-copy-sanitized")),
                            t.t("compat.diag_copy_sanitized").to_string(),
                            Some("icons/copy.svg"),
                            ButtonVariant::Secondary,
                            theme,
                            on_app(cx, move |this, cx| {
                                let text = if !sanitized_text.is_empty() {
                                    sanitized_text.clone()
                                } else {
                                    let raw = this.services.vm_runner.vm_logs(&vm_id_copy_logs);
                                    sanitize_logs_for_issue(&raw, 40).join("\n")
                                };
                                this.copy_to_clipboard(text, copied_notice.clone(), false, cx);
                            }),
                        ))
                    }),
            );

            if report.causes.is_empty() {
                inner = inner.child(
                    div()
                        .text_size(Tokens::TEXT_SM)
                        .text_color(theme.text_secondary)
                        .child(t.t("compat.diag_unknown_summary").to_string()),
                );
            } else {
                inner = inner.child(
                    div()
                        .pt(px(8.0))
                        .border_t_1()
                        .border_color(theme.border_subtle)
                        .flex()
                        .flex_col()
                        .gap(Tokens::GAP_XS)
                        .children(report.causes.iter().take(3).map(|cause| {
                            let localized = localize_diagnosed_cause(cause, t);
                            let line = if advanced_mode {
                                format!("[{}] {localized}", cause.rule_id)
                            } else {
                                localized
                            };
                            div()
                                .text_size(Tokens::TEXT_SM)
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.text_primary)
                                .child(line)
                        })),
                );
            }

            if advanced_mode && let Some(last_line) = &report.last_error_line {
                inner = inner.child(
                    div()
                        .px(px(8.0))
                        .py(px(6.0))
                        .rounded(Tokens::RADIUS_SM)
                        .bg(theme.terminal_bg)
                        .text_size(Tokens::TEXT_XS)
                        .text_color(theme.text_secondary)
                        .child(last_line.clone()),
                );
            }

            if advanced_mode && !report.investigative_notes.is_empty() {
                inner = inner.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(Tokens::GAP_XS)
                        .child(
                            div()
                                .text_size(Tokens::TEXT_XS)
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_muted)
                                .child(t.t("compat.diag_notes_title").to_string()),
                        )
                        .children(report.investigative_notes.iter().map(|note| {
                            div()
                                .text_size(Tokens::TEXT_XS)
                                .text_color(theme.text_muted)
                                .child(format!("• {note}"))
                        })),
                );
            }

            let can_offer_recovery = !(report.overall_certainty == CauseCertainty::Confirmed
                && report
                    .causes
                    .iter()
                    .all(|c| c.suggested_mutations.is_empty()));

            if recovery_session.is_none() && !has_trial_for_vm && can_offer_recovery {
                inner = inner.child(div().flex().child(button(
                    SharedString::from(format!("{id_prefix}-start-recovery")),
                    t.t("compat.recovery_start_btn").to_string(),
                    Some("icons/refresh.svg"),
                    ButtonVariant::SoftAccent,
                    theme,
                    on_app(cx, move |this, cx| {
                        this.start_guided_recovery(&vm_id_start_rec, cx);
                    }),
                )));
            }
        }

        // 2. Guided Recovery section
        if let Some(trial) = active_trial.filter(|tr| tr.vm_id == vm_id) {
            let (trial_fg, banner_prefix) = match trial.state {
                RecoveryTrialState::Starting => {
                    (theme.text_primary, t.t("compat.recovery_trial_starting"))
                }
                RecoveryTrialState::Running => (theme.accent, t.t("compat.recovery_trial_banner")),
                RecoveryTrialState::Failed => (theme.danger, t.t("compat.recovery_trial_failed")),
            };
            let show_commit = trial.can_commit();
            let show_next = trial.state != RecoveryTrialState::Starting;

            inner = inner.child(
                div()
                    .pt(px(10.0))
                    .border_t_1()
                    .border_color(theme.border_subtle)
                    .flex()
                    .flex_col()
                    .gap(Tokens::GAP_SM)
                    .child(
                        div()
                            .text_size(Tokens::TEXT_SM)
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(trial_fg)
                            .child(format!("{banner_prefix} — {}", trial.candidate_label)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(Tokens::GAP_SM)
                            .when(show_commit, |row| {
                                row.child(button(
                                    SharedString::from(format!("{id_prefix}-rec-commit")),
                                    t.t("compat.recovery_commit_btn").to_string(),
                                    Some("icons/check-circle.svg"),
                                    ButtonVariant::SoftAccent,
                                    theme,
                                    on_app(cx, move |this, cx| {
                                        this.commit_active_recovery(&vm_id_commit, cx);
                                    }),
                                ))
                            })
                            .when(show_next, |row| {
                                row.child(button(
                                    SharedString::from(format!("{id_prefix}-rec-next")),
                                    t.t("compat.recovery_next_btn").to_string(),
                                    Some("icons/refresh.svg"),
                                    if show_commit {
                                        ButtonVariant::Secondary
                                    } else {
                                        ButtonVariant::SoftAccent
                                    },
                                    theme,
                                    on_app(cx, move |this, cx| {
                                        this.reject_and_try_next_recovery(&vm_id_next, cx);
                                    }),
                                ))
                            })
                            .child(button(
                                SharedString::from(format!("{id_prefix}-rec-revert")),
                                t.t("compat.recovery_revert_btn").to_string(),
                                None,
                                ButtonVariant::Danger,
                                theme,
                                on_app(cx, move |this, cx| {
                                    this.revert_recovery(&vm_id_revert, cx);
                                }),
                            )),
                    ),
            );
        } else if let Some(session) = recovery_session {
            let next_candidate = session.remaining_candidates().first().cloned();
            let vm_id_revert_idle = vm_id.to_string();
            inner = inner.child(
                div()
                    .pt(px(10.0))
                    .border_t_1()
                    .border_color(theme.border_subtle)
                    .flex()
                    .flex_col()
                    .gap(Tokens::GAP_SM)
                    .child(
                        div()
                            .text_size(Tokens::TEXT_SM)
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child(t.t("compat.recovery_title").to_string()),
                    )
                    .child(if let Some(cand) = next_candidate {
                        div()
                            .flex()
                            .flex_col()
                            .gap(Tokens::GAP_SM)
                            .child(
                                div()
                                    .text_size(Tokens::TEXT_SM)
                                    .text_color(theme.text_secondary)
                                    .child(describe_recovery_mutation(&cand.mutation, t)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap(Tokens::GAP_SM)
                                    .child(button(
                                        SharedString::from(format!("{id_prefix}-rec-try")),
                                        t.t("compat.recovery_try_btn").to_string(),
                                        Some("icons/play.svg"),
                                        ButtonVariant::SoftAccent,
                                        theme,
                                        on_app(cx, move |this, cx| {
                                            this.try_next_recovery_candidate(&vm_id_try_rec, cx);
                                        }),
                                    ))
                                    .child(button(
                                        SharedString::from(format!("{id_prefix}-rec-revert-idle")),
                                        t.t("compat.recovery_revert_btn").to_string(),
                                        None,
                                        ButtonVariant::Secondary,
                                        theme,
                                        on_app(cx, move |this, cx| {
                                            this.revert_recovery(&vm_id_revert_idle, cx);
                                        }),
                                    )),
                            )
                    } else {
                        div()
                            .flex()
                            .flex_col()
                            .gap(Tokens::GAP_SM)
                            .child(
                                div()
                                    .text_size(Tokens::TEXT_SM)
                                    .text_color(theme.text_muted)
                                    .child(t.t("compat.recovery_exhausted").to_string()),
                            )
                            .child(div().flex().child(button(
                                SharedString::from(format!("{id_prefix}-rec-revert-exh")),
                                t.t("compat.recovery_revert_btn").to_string(),
                                None,
                                ButtonVariant::Secondary,
                                theme,
                                on_app(cx, move |this, cx| {
                                    this.revert_recovery(&vm_id_revert_idle, cx);
                                }),
                            )))
                    }),
            );
        }

        outer.child(inner)
    })
}

/// Renders the collapsible `DecisionTrace` viewer for `views/advanced.rs` (only when `advanced_mode == true`).
pub fn render_decision_trace_panel(
    resolution: &CompatResolution,
    expanded: bool,
    theme: &ThemePalette,
    t: &Translator,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let trace = &resolution.trace;
    let toggle_label = if expanded {
        t.t("compat.trace_hide").to_string()
    } else {
        t.t("compat.trace_show").to_string()
    };

    div()
        .pt(px(12.0))
        .border_t_1()
        .border_color(theme.border)
        .flex()
        .flex_col()
        .gap(Tokens::GAP_MD)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(Tokens::GAP_SM)
                .child(
                    div()
                        .text_size(Tokens::TEXT_SM)
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child(t.t("compat.trace_title").to_string()),
                )
                .child(button(
                    "adv-toggle-decision-trace",
                    toggle_label,
                    None,
                    ButtonVariant::Secondary,
                    theme,
                    on_app(cx, |this, cx| {
                        this.show_decision_trace = !this.show_decision_trace;
                        cx.notify();
                    }),
                )),
        )
        .when(expanded, |col| {
            let matched = if trace.matched_rules.is_empty() {
                t.t("compat.trace_no_rules").to_string()
            } else {
                trace.matched_rules.join(", ")
            };

            col.child(
                div()
                    .p(px(10.0))
                    .rounded(Tokens::RADIUS_SM)
                    .bg(theme.control_bg)
                    .border_1()
                    .border_color(theme.border_subtle)
                    .flex()
                    .flex_col()
                    .gap(Tokens::GAP_XS)
                    .child(
                        div()
                            .text_size(Tokens::TEXT_XS)
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text_muted)
                            .child(t.t("compat.trace_matched_rules").to_string()),
                    )
                    .child(
                        div()
                            .text_size(Tokens::TEXT_SM)
                            .text_color(theme.text_primary)
                            .child(matched),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(Tokens::GAP_SM)
                    .children(trace.axes.iter().map(|axis| {
                        let runner_ups_text = axis
                            .runner_ups
                            .iter()
                            .map(|r| format!("{} ({:?})", r.id, r.rank.fidelity_tier))
                            .collect::<Vec<_>>()
                            .join(", ");
                        let rejected_text = axis
                            .rejected
                            .iter()
                            .map(|r| format!("{}: {:?}", r.id, r.reasons))
                            .collect::<Vec<_>>()
                            .join(" · ");

                        div()
                            .p(px(10.0))
                            .rounded(Tokens::RADIUS_SM)
                            .bg(theme.terminal_bg)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .flex()
                            .flex_col()
                            .gap(Tokens::GAP_XS)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(Tokens::GAP_SM)
                                    .child(
                                        div()
                                            .text_size(Tokens::TEXT_SM)
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(theme.accent)
                                            .child(axis.axis.to_string()),
                                    )
                                    .child(
                                        div()
                                            .text_size(Tokens::TEXT_SM)
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(theme.text_primary)
                                            .child(format!(
                                                "{}: {}",
                                                t.t("compat.trace_selected"),
                                                axis.selected.as_deref().unwrap_or("-")
                                            )),
                                    ),
                            )
                            .when(!runner_ups_text.is_empty(), |el| {
                                el.child(
                                    div()
                                        .text_size(Tokens::TEXT_XS)
                                        .text_color(theme.text_secondary)
                                        .child(format!(
                                            "{}: {runner_ups_text}",
                                            t.t("compat.trace_runner_ups")
                                        )),
                                )
                            })
                            .when(!rejected_text.is_empty(), |el| {
                                el.child(
                                    div()
                                        .text_size(Tokens::TEXT_XS)
                                        .text_color(theme.text_muted)
                                        .child(format!(
                                            "{}: {rejected_text}",
                                            t.t("compat.trace_rejected")
                                        )),
                                )
                            })
                    })),
            )
        })
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use rustq_compat::kb::schema::ConfidenceTier;
    use rustq_compat::{CompatDiagnostic, DiagnosticSeverity, PolicyMode};
    use rustq_core::{AppLanguage, AppSettings};

    use super::{deduplicated_diagnostic_messages, localize_diagnostic, policy_mode_for_settings};
    use crate::i18n::Translator;

    fn collect_toml_entries(
        table: &toml::map::Map<String, toml::Value>,
        prefix: &str,
        out: &mut BTreeMap<String, String>,
    ) {
        for (k, v) in table {
            let full = if prefix.is_empty() {
                k.clone()
            } else {
                format!("{prefix}.{k}")
            };
            match v {
                toml::Value::Table(inner) => collect_toml_entries(inner, &full, out),
                toml::Value::String(s) => {
                    out.insert(full, s.clone());
                }
                _ => {}
            }
        }
    }

    fn collect_kb_summary_keys(value: &toml::Value, out: &mut BTreeSet<String>) {
        match value {
            toml::Value::Table(tbl) => {
                for (k, v) in tbl {
                    if k == "summary_key"
                        && let Some(s) = v.as_str()
                    {
                        out.insert(s.to_string());
                    } else {
                        collect_kb_summary_keys(v, out);
                    }
                }
            }
            toml::Value::Array(items) => {
                for item in items {
                    collect_kb_summary_keys(item, out);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn active_policy_mode_is_strict_only_when_advanced_and_strict_enabled() {
        let mut s = AppSettings::default();
        assert_eq!(policy_mode_for_settings(&s), PolicyMode::Automatic);

        s.strict_compat_policy = true;
        assert_eq!(
            policy_mode_for_settings(&s),
            PolicyMode::Automatic,
            "Simple Mode must always remain Automatic even if strict_compat_policy is true"
        );

        s.advanced_mode = true;
        s.strict_compat_policy = false;
        assert_eq!(policy_mode_for_settings(&s), PolicyMode::Automatic);

        s.strict_compat_policy = true;
        assert_eq!(policy_mode_for_settings(&s), PolicyMode::Strict);
    }

    #[test]
    fn es_and_en_locale_files_have_exact_key_parity_and_no_legacy_hints() {
        let es_raw = include_str!("../../../resources/locales/es.toml");
        let en_raw = include_str!("../../../resources/locales/en.toml");

        assert!(!es_raw.contains("secure_boot_hint"));
        assert!(!es_raw.contains("tpm_hint"));
        assert!(!en_raw.contains("secure_boot_hint"));
        assert!(!en_raw.contains("tpm_hint"));

        let es_val: toml::Value = toml::from_str(es_raw).expect("valid es.toml");
        let en_val: toml::Value = toml::from_str(en_raw).expect("valid en.toml");

        let mut es_entries = BTreeMap::new();
        let mut en_entries = BTreeMap::new();
        collect_toml_entries(es_val.as_table().unwrap(), "", &mut es_entries);
        collect_toml_entries(en_val.as_table().unwrap(), "", &mut en_entries);

        let es_keys: BTreeSet<_> = es_entries.keys().cloned().collect();
        let en_keys: BTreeSet<_> = en_entries.keys().cloned().collect();

        let missing_in_en: Vec<_> = es_keys.difference(&en_keys).collect();
        let missing_in_es: Vec<_> = en_keys.difference(&es_keys).collect();
        assert!(
            missing_in_en.is_empty() && missing_in_es.is_empty(),
            "Locale key mismatch! missing in en: {missing_in_en:?}, missing in es: {missing_in_es:?}"
        );

        let forbidden = [
            "{:?}",
            "AcceleratorLacksSmm",
            "QemuMissingTpmDevice",
            "SwtpmBinaryMissing",
        ];
        for (lang, entries) in [("es", &es_entries), ("en", &en_entries)] {
            for (key, text) in entries {
                for pat in forbidden {
                    assert!(
                        !text.contains(pat),
                        "Locale {lang} key '{key}' contains forbidden internal token '{pat}': {text}"
                    );
                }
            }
        }
    }

    #[test]
    fn all_kb_and_solver_summary_keys_are_translated_in_es_and_en() {
        let kb_raw = include_str!("../../rustq-compat/data/default-kb.toml");
        let kb_val: toml::Value = toml::from_str(kb_raw).expect("valid default-kb.toml");

        let mut required_keys = BTreeSet::new();
        collect_kb_summary_keys(&kb_val, &mut required_keys);

        for solver_key in [
            "compat.firmware.secboot_degraded",
            "compat.firmware.uefi_required",
            "compat.firmware.uefi_upgraded",
            "compat.firmware.none_found",
            "compat.tpm.degraded",
            "compat.win11_assist.attached",
            "compat.win11_assist.forced",
            "compat.iso.profile_mismatch",
            "compat.iso.win11_detected",
            "compat.accel.pinned_unavailable",
            "compat.accel.none_available",
            "compat.accel.availability_unverified",
            "compat.accel.cross_arch_tcg",
            "compat.machine.none_available",
            "compat.cpu.pinned_rejected",
            "compat.cpu.none_available",
            "compat.devices.gpu_fallback",
            "compat.devices.gpu_missing",
            "compat.devices.nic_fallback",
            "compat.devices.nic_missing",
            "compat.devices.display_fallback",
            "compat.devices.display_missing",
            "compat.devices.usb_missing_for_assist",
            "compat.preflight.memory_exceeds_total",
            "compat.preflight.memory_pressure",
            "compat.preflight.memory_below_guest_min",
            "compat.preflight.vcpu_below_guest_min",
            "compat.preflight.vcpu_overcommit",
            "compat.preflight.kvm_permission_denied",
            "compat.preflight.whpx_disabled",
        ] {
            required_keys.insert(solver_key.to_string());
        }

        let t_es = Translator::new(AppLanguage::Es);
        let t_en = Translator::new(AppLanguage::En);

        for key in &required_keys {
            let es = t_es.t(key);
            let en = t_en.t(key);
            assert_ne!(es, key.as_str(), "Missing Spanish translation for '{key}'");
            assert_ne!(en, key.as_str(), "Missing English translation for '{key}'");
            assert!(!es.trim().is_empty());
            assert!(!en.trim().is_empty());
        }
    }

    #[test]
    fn localize_and_deduplicate_diagnostics_collapses_redundant_kb_and_solver_entries() {
        let t_es = Translator::new(AppLanguage::Es);
        let diags = vec![
            CompatDiagnostic {
                code: "KB-001".into(),
                severity: DiagnosticSeverity::Adaptation,
                confidence: ConfidenceTier::Confirmed,
                summary_key: "compat.kb001.summary".into(),
                detail: "RAW ENGLISH AcceleratorLacksSmm { rule_id: Some(\"KB-001\") }".into(),
                action: None,
            },
            CompatDiagnostic {
                code: "COMPAT-FW-SECBOOT-DEGRADED".into(),
                severity: DiagnosticSeverity::Adaptation,
                confidence: ConfidenceTier::Confirmed,
                summary_key: "compat.firmware.secboot_degraded".into(),
                detail: "RAW ENGLISH secboot degraded".into(),
                action: None,
            },
            CompatDiagnostic {
                code: "KB-002".into(),
                severity: DiagnosticSeverity::Adaptation,
                confidence: ConfidenceTier::Confirmed,
                summary_key: "compat.kb002.summary".into(),
                detail: "RAW ENGLISH QemuMissingTpmDevice".into(),
                action: None,
            },
            CompatDiagnostic {
                code: "COMPAT-TPM-DEGRADED".into(),
                severity: DiagnosticSeverity::Adaptation,
                confidence: ConfidenceTier::Confirmed,
                summary_key: "compat.tpm.degraded".into(),
                detail: "RAW ENGLISH SwtpmBinaryMissing".into(),
                action: None,
            },
        ];

        assert!(
            !localize_diagnostic(&diags[0], &t_es).contains("AcceleratorLacksSmm"),
            "Localized diagnostic must never expose raw Rust Debug output"
        );

        let deduped = deduplicated_diagnostic_messages(&diags, &t_es);
        assert_eq!(
            deduped.len(),
            2,
            "Redundant KB-001/secboot and KB-002/tpm pairs must collapse to 2 concise bullets"
        );
    }

    #[test]
    fn recovery_trial_can_commit_only_when_running() {
        use std::path::PathBuf;

        use rustq_core::{
            AcceleratorKind, Architecture, BootOrder, DiskFormat, FirmwareMode, GuestOsProfile,
            NetworkConfig, QemuTuningConfig, Resolution, SecurityConfig, VmSpec,
        };

        use crate::app::{ActiveRecoveryTrial, RecoveryTrialState};

        let spec = VmSpec {
            id: "test-vm".into(),
            name: "Test VM".into(),
            architecture: Architecture::X86_64,
            cpu_cores: 2,
            memory_mib: 2048,
            disk_path: PathBuf::from("disk.qcow2"),
            disk_format: DiskFormat::Qcow2,
            disk_size_gib: 20,
            iso_path: None,
            accelerator: AcceleratorKind::Auto,
            guest_resolution: Resolution::new(1280, 720),
            auto_guest_resolution: true,
            clipboard_sharing: true,
            extra_disks: Vec::new(),
            firmware: FirmwareMode::Uefi,
            boot_order: BootOrder::DiskThenIso,
            network: NetworkConfig::default(),
            qemu_tuning: QemuTuningConfig::default(),
            security: SecurityConfig::default(),
            guest_os: GuestOsProfile::Generic,
        };

        let mut trial = ActiveRecoveryTrial {
            vm_id: "test-vm".into(),
            candidate_label: "Switch CPU model: Westmere".into(),
            candidate_spec: spec,
            state: RecoveryTrialState::Starting,
        };
        assert!(
            !trial.can_commit(),
            "Starting trial must not be committable"
        );

        trial.state = RecoveryTrialState::Running;
        assert!(trial.can_commit(), "Running trial must be committable");

        trial.state = RecoveryTrialState::Failed;
        assert!(!trial.can_commit(), "Failed trial must not be committable");
    }

    #[test]
    fn short_os_label_translates_generic_and_avoids_assuming_win11_without_iso() {
        use rustq_compat::{DetectedIsoOs, IsoFacts, IsoInspectionConfidence};
        use rustq_core::GuestOsProfile;

        use super::short_os_label;

        let t_es = Translator::new(AppLanguage::Es);
        let t_en = Translator::new(AppLanguage::En);

        assert_eq!(
            short_os_label(GuestOsProfile::Generic, None, &t_es),
            "Personalizado"
        );
        assert_eq!(
            short_os_label(GuestOsProfile::Generic, None, &t_en),
            "Custom"
        );
        assert_eq!(
            short_os_label(GuestOsProfile::Windows11, None, &t_es),
            "Windows"
        );
        assert_eq!(
            short_os_label(GuestOsProfile::Windows10, None, &t_es),
            "Windows"
        );

        let win11_iso = IsoFacts {
            detected_os: DetectedIsoOs::Windows11 {
                build: Some(26200),
                image_name: Some("Windows 11 Home".to_string()),
            },
            confidence: IsoInspectionConfidence::Verified,
            ..IsoFacts::default()
        };
        assert_eq!(
            short_os_label(GuestOsProfile::Windows11, Some(&win11_iso), &t_es),
            "Windows 11"
        );
    }

    #[test]
    fn hardware_security_capabilities_gates_tpm_and_secboot_by_host_and_qemu() {
        use std::collections::BTreeSet;
        use std::path::PathBuf;

        use rustq_compat::{
            AccelBits, BinaryFingerprint, DeviceBits, DisplayBits, FirmwareArtifact,
            FirmwareDeliveryBits, FirmwareMetaSource, ProbeCompleteness, QemuFacts, SemVer,
            SwtpmFacts, TpmBackendBits,
        };
        use rustq_core::{AcceleratorKind, Architecture, AssistMediaPolicy, GuestOsProfile};

        use super::hardware_security_capabilities;

        let t_es = Translator::new(AppLanguage::Es);

        let std_ovmf = FirmwareArtifact {
            id: "ovmf-std".to_string(),
            arch: Architecture::X86_64,
            code_path: PathBuf::from("/usr/share/OVMF/OVMF_CODE.fd"),
            vars_template_path: Some(PathBuf::from("/usr/share/OVMF/OVMF_VARS.fd")),
            secure_boot: false,
            requires_smm: false,
            enrolled_ms_keys: false,
            delivery_modes: FirmwareDeliveryBits::COMBINED_BIOS
                .union(FirmwareDeliveryBits::SPLIT_PFLASH),
            metadata_source: FirmwareMetaSource::QemuJsonDescriptor,
        };
        let sec_ovmf = FirmwareArtifact {
            id: "ovmf-secboot".to_string(),
            arch: Architecture::X86_64,
            code_path: PathBuf::from("/usr/share/OVMF/OVMF_CODE.secboot.fd"),
            vars_template_path: Some(PathBuf::from("/usr/share/OVMF/OVMF_VARS.ms.fd")),
            secure_boot: true,
            requires_smm: true,
            enrolled_ms_keys: true,
            delivery_modes: FirmwareDeliveryBits::SPLIT_PFLASH,
            metadata_source: FirmwareMetaSource::QemuJsonDescriptor,
        };

        // 1. Windows + WHPX without swtpm -> UEFI enabled, TPM & SecureBoot disabled
        let whpx_qemu = QemuFacts {
            fingerprint: BinaryFingerprint {
                path: PathBuf::from("qemu-system-x86_64.exe"),
                size_bytes: 1,
                mtime_unix_secs: 1,
            },
            version: SemVer::new(9, 2, 0),
            target_arch: Architecture::X86_64,
            completeness: ProbeCompleteness::Complete,
            accelerators: AccelBits::WHPX.union(AccelBits::TCG),
            machines: BTreeSet::new(),
            cpu_models: BTreeSet::new(),
            devices: DeviceBits::VIRTIO_VGA,
            tpm_backends: TpmBackendBits::EMPTY,
            displays: DisplayBits::GTK,
            firmwares: vec![std_ovmf.clone(), sec_ovmf.clone()],
            swtpm: None,
            has_chardev_qemu_vdagent: false,
        };
        let whpx_win11 = hardware_security_capabilities(
            &whpx_qemu,
            Architecture::X86_64,
            AcceleratorKind::Whpx,
            GuestOsProfile::Windows11,
            AssistMediaPolicy::Auto,
            &t_es,
        );
        assert!(whpx_win11.uefi_available);
        assert!(!whpx_win11.tpm_available);
        assert_eq!(whpx_win11.tpm_reason.as_deref(), Some("Asistencia Win11"));
        assert!(!whpx_win11.secure_boot_available);
        assert_eq!(
            whpx_win11.secure_boot_reason.as_deref(),
            Some("No soportado en WHPX")
        );

        let whpx_linux = hardware_security_capabilities(
            &whpx_qemu,
            Architecture::X86_64,
            AcceleratorKind::Whpx,
            GuestOsProfile::LinuxModern,
            AssistMediaPolicy::Auto,
            &t_es,
        );
        assert!(!whpx_linux.tpm_available);
        assert_eq!(
            whpx_linux.tpm_reason.as_deref(),
            Some("No disponible (sin swtpm)")
        );

        // 2. Linux + KVM with swtpm + SecureBoot OVMF -> UEFI, TPM, and SecureBoot all enabled
        let kvm_qemu = QemuFacts {
            devices: DeviceBits::VIRTIO_VGA.union(DeviceBits::TPM_CRB),
            tpm_backends: TpmBackendBits::EMULATOR,
            swtpm: Some(SwtpmFacts {
                binary_path: PathBuf::from("/usr/bin/swtpm"),
                version: Some(SemVer::new(0, 8, 0)),
            }),
            ..whpx_qemu
        };
        let kvm_caps = hardware_security_capabilities(
            &kvm_qemu,
            Architecture::X86_64,
            AcceleratorKind::Kvm,
            GuestOsProfile::Windows11,
            AssistMediaPolicy::Auto,
            &t_es,
        );
        assert!(kvm_caps.uefi_available);
        assert!(kvm_caps.tpm_available);
        assert!(kvm_caps.tpm_reason.is_none());
        assert!(kvm_caps.secure_boot_available);
        assert!(kvm_caps.secure_boot_reason.is_none());
    }
}
