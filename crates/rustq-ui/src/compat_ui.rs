use gpui::{Context, IntoElement, SharedString, div, prelude::*, px};
use rustq_compat::{
    CauseCertainty, CompatActionKind, CompatResolution, DetectedIsoOs, DiagnosisReport,
    DiagnosticSeverity, IsoFacts, IsoInspectionConfidence, LaunchReadiness, PolicyMode, QemuFacts,
    RecoveryMutation, RecoverySession, TpmBackendBits, sanitize_logs_for_issue,
};
use rustq_core::{AppSettings, GuestOsProfile, WhpxIrqchipMode};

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

/// Formats a compact human-readable label and confidence tag for an inspected ISO.
pub fn iso_badge_parts(facts: &IsoFacts, t: &Translator) -> Option<(String, String)> {
    let os_label = match &facts.detected_os {
        DetectedIsoOs::Windows11 { build, image_name } => {
            let mut label = "Windows 11".to_string();
            if let Some(name) = image_name {
                label.push_str(&format!(" ({name})"));
            }
            if let Some(b) = build {
                label.push_str(&format!(" · build {b}"));
            }
            label
        }
        DetectedIsoOs::Windows10 { build, image_name } => {
            let mut label = "Windows 10".to_string();
            if let Some(name) = image_name {
                label.push_str(&format!(" ({name})"));
            }
            if let Some(b) = build {
                label.push_str(&format!(" · build {b}"));
            }
            label
        }
        DetectedIsoOs::WindowsUnknown => "Windows".to_string(),
        DetectedIsoOs::Linux => "Linux".to_string(),
        DetectedIsoOs::Bsd => "BSD".to_string(),
        DetectedIsoOs::Unknown => return None,
    };

    let conf = match facts.confidence {
        IsoInspectionConfidence::Verified => t.t("compat.iso_verified").to_string(),
        IsoInspectionConfidence::Inferred => t.t("compat.iso_inferred").to_string(),
        IsoInspectionConfidence::Unknown => return None,
    };

    Some((os_label, conf))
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

/// Renders a compact ISO detection badge with optional 1-click profile suggestion/alignment.
pub fn render_iso_detection_badge(
    id_prefix: &'static str,
    facts: &IsoFacts,
    show_apply_profile: bool,
    vm_id_for_align: Option<String>,
    theme: &ThemePalette,
    t: &Translator,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let parts = iso_badge_parts(facts, t);
    let suggested = facts.suggested_guest_os();
    let show_cta = show_apply_profile && suggested.is_some();

    div().when_some(parts, |el, (os_label, conf)| {
        let is_verified = facts.confidence == IsoInspectionConfidence::Verified;
        let badge_fg = if is_verified {
            theme.accent
        } else {
            theme.text_secondary
        };
        el.child(
            div()
                .px(px(10.0))
                .py(px(6.0))
                .rounded(Tokens::RADIUS_SM)
                .bg(theme.control_bg)
                .border_1()
                .border_color(theme.border)
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(icon("icons/disc.svg", px(12.0), badge_fg))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.text_primary)
                                .child(format!("{}: {os_label}", t.t("compat.iso_detected"))),
                        )
                        .child(
                            div()
                                .px(px(6.0))
                                .py(px(1.5))
                                .rounded(px(999.0))
                                .bg(theme.surface_elevated)
                                .border_1()
                                .border_color(theme.border_subtle)
                                .text_size(px(10.0))
                                .text_color(badge_fg)
                                .child(conf),
                        ),
                )
                .when(show_cta, |row| {
                    let target_profile = suggested.unwrap_or(GuestOsProfile::Generic);
                    let cta_label = if vm_id_for_align.is_some() {
                        t.t("compat.iso_align_profile").to_string()
                    } else {
                        t.t("compat.iso_apply_profile").to_string()
                    };
                    let vm_id_opt = vm_id_for_align.clone();
                    row.child(button(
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
                    ))
                }),
        )
    })
}

/// Renders the differentiated pre-flight compatibility banner for all 4 [`LaunchReadiness`] states,
/// including 1-click actionable buttons and ISO profile mismatch alignment.
#[allow(clippy::too_many_arguments)]
pub fn render_preflight_banner(
    id_prefix: &'static str,
    resolution: &CompatResolution,
    iso_facts: Option<&IsoFacts>,
    vm_id: Option<String>,
    is_probing: bool,
    theme: &ThemePalette,
    t: &Translator,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let (title, tone, icon_path) = match resolution.readiness {
        LaunchReadiness::Ready => (
            t.t("compat.readiness_ready").to_string(),
            Tone::Success,
            "icons/check-circle.svg",
        ),
        LaunchReadiness::ReadyWithAdaptations => (
            t.t("compat.readiness_adaptations").to_string(),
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
        Tone::Info | Tone::Accent => (theme.accent_subtle, theme.accent, theme.accent),
        Tone::Warning => (theme.warning_subtle, theme.warning, theme.warning),
        Tone::Danger => (theme.danger_subtle, theme.danger, theme.danger),
        Tone::Neutral => (theme.control_bg, theme.border, theme.text_secondary),
    };

    let has_mismatch = resolution
        .diagnostics
        .iter()
        .any(|d| d.code == "COMPAT-ISO-PROFILE-MISMATCH");
    let suggested_profile = iso_facts.and_then(IsoFacts::suggested_guest_os);

    let mut actions: Vec<CompatActionKind> = Vec::new();
    for diag in &resolution.diagnostics {
        if let Some(act) = diag.action
            && !actions.contains(&act)
        {
            actions.push(act);
        }
    }

    let visible_diags: Vec<(DiagnosticSeverity, String)> = resolution
        .diagnostics
        .iter()
        .take(4)
        .map(|d| (d.severity, d.detail.clone()))
        .collect();

    let show_card =
        is_probing || resolution.readiness != LaunchReadiness::Ready || !visible_diags.is_empty();

    div().when(show_card, |outer| {
        outer.child(
            div()
                .w_full()
                .p(px(12.0))
                .rounded(Tokens::RADIUS_MD)
                .bg(bg)
                .border_1()
                .border_color(border)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(7.0))
                                .child(icon(icon_path, px(14.0), accent_fg))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme.text_primary)
                                        .child(title),
                                ),
                        )
                        .when(is_probing, |row| {
                            row.child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(theme.text_muted)
                                    .child(t.t("compat.probing_qemu").to_string()),
                            )
                        }),
                )
                .when(!visible_diags.is_empty(), |col| {
                    col.child(div().flex().flex_col().gap(px(4.0)).children(
                        visible_diags.into_iter().map(|(sev, msg)| {
                            let bullet_color = match sev {
                                DiagnosticSeverity::Blocker => theme.danger,
                                DiagnosticSeverity::Warning => theme.warning,
                                DiagnosticSeverity::Info | DiagnosticSeverity::Adaptation => {
                                    theme.accent
                                }
                            };
                            div()
                                .flex()
                                .items_start()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .mt(px(5.0))
                                        .size(px(4.0))
                                        .rounded(px(999.0))
                                        .bg(bullet_color)
                                        .flex_shrink_0(),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_secondary)
                                        .flex_1()
                                        .min_w_0()
                                        .child(msg),
                                )
                        }),
                    ))
                })
                .when(
                    !actions.is_empty() || (has_mismatch && suggested_profile.is_some()),
                    |col| {
                        let vm_id_align = vm_id.clone();
                        col.child(
                            div()
                                .pt(px(2.0))
                                .flex()
                                .flex_wrap()
                                .gap(px(6.0))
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
                                    let target =
                                        suggested_profile.unwrap_or(GuestOsProfile::Generic);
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
                    },
                ),
        )
    })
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
            .gap(px(10.0));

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
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(icon("icons/alert-triangle.svg", px(14.0), cert_fg))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child(t.t("compat.diag_title").to_string()),
                            )
                            .child(
                                div()
                                    .px(px(7.0))
                                    .py(px(2.0))
                                    .rounded(px(999.0))
                                    .bg(cert_bg)
                                    .border_1()
                                    .border_color(cert_border)
                                    .text_size(px(10.0))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(cert_fg)
                                    .child(cert_label),
                            ),
                    )
                    .child(button(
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
                    )),
            );

            if report.causes.is_empty() {
                inner = inner.child(
                    div()
                        .text_xs()
                        .text_color(theme.text_secondary)
                        .child(t.t("compat.diag_unknown_summary").to_string()),
                );
            } else {
                inner = inner.child(div().flex().flex_col().gap(px(6.0)).children(
                    report.causes.iter().take(3).map(|cause| {
                        div()
                            .p(px(8.0))
                            .rounded(Tokens::RADIUS_SM)
                            .bg(theme.control_bg)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(theme.text_primary)
                                    .child(format!("[{}] {}", cause.rule_id, cause.detail)),
                            )
                    }),
                ));
            }

            if let Some(last_line) = &report.last_error_line {
                inner = inner.child(
                    div()
                        .p(px(8.0))
                        .rounded(Tokens::RADIUS_SM)
                        .bg(theme.terminal_bg)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .text_size(px(10.5))
                        .text_color(theme.text_secondary)
                        .child(last_line.clone()),
                );
            }

            if advanced_mode && !report.investigative_notes.is_empty() {
                inner = inner.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(3.0))
                        .child(
                            div()
                                .text_size(px(10.5))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_muted)
                                .child(t.t("compat.diag_notes_title").to_string()),
                        )
                        .children(report.investigative_notes.iter().map(|note| {
                            div()
                                .text_size(px(10.5))
                                .text_color(theme.text_muted)
                                .child(format!("• {note}"))
                        })),
                );
            }

            if recovery_session.is_none() && !has_trial_for_vm {
                inner = inner.child(div().flex().child(button(
                    SharedString::from(format!("{id_prefix}-start-recovery")),
                    t.t("compat.recovery_start_btn").to_string(),
                    Some("icons/refresh.svg"),
                    ButtonVariant::Primary,
                    theme,
                    on_app(cx, move |this, cx| {
                        this.start_guided_recovery(&vm_id_start_rec, cx);
                    }),
                )));
            }
        }

        // 2. Guided Recovery section
        if let Some(trial) = active_trial.filter(|tr| tr.vm_id == vm_id) {
            let (banner_bg, banner_border, banner_prefix) = match trial.state {
                RecoveryTrialState::Starting => (
                    theme.control_bg,
                    theme.border_strong,
                    t.t("compat.recovery_trial_starting"),
                ),
                RecoveryTrialState::Running => (
                    theme.accent_subtle,
                    theme.accent,
                    t.t("compat.recovery_trial_banner"),
                ),
                RecoveryTrialState::Failed => (
                    theme.danger_subtle,
                    theme.danger,
                    t.t("compat.recovery_trial_failed"),
                ),
            };
            let show_commit = trial.can_commit();
            let show_next = trial.state != RecoveryTrialState::Starting;

            inner = inner.child(
                div()
                    .p(px(10.0))
                    .rounded(Tokens::RADIUS_SM)
                    .bg(banner_bg)
                    .border_1()
                    .border_color(banner_border)
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child(format!("{banner_prefix} — {}", trial.candidate_label)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(6.0))
                            .when(show_commit, |row| {
                                row.child(button(
                                    SharedString::from(format!("{id_prefix}-rec-commit")),
                                    t.t("compat.recovery_commit_btn").to_string(),
                                    Some("icons/check-circle.svg"),
                                    ButtonVariant::Primary,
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
                                        ButtonVariant::Primary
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
                    .p(px(10.0))
                    .rounded(Tokens::RADIUS_SM)
                    .bg(theme.control_bg)
                    .border_1()
                    .border_color(theme.border)
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child(t.t("compat.recovery_title").to_string()),
                    )
                    .child(if let Some(cand) = next_candidate {
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_secondary)
                                    .child(describe_recovery_mutation(&cand.mutation, t)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap(px(6.0))
                                    .child(button(
                                        SharedString::from(format!("{id_prefix}-rec-try")),
                                        t.t("compat.recovery_try_btn").to_string(),
                                        Some("icons/play.svg"),
                                        ButtonVariant::Primary,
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
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_xs()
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
        .gap(px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .text_xs()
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
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(px(10.5))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text_muted)
                            .child(t.t("compat.trace_matched_rules").to_string()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.text_primary)
                            .child(matched),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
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
                            .gap(px(4.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(theme.accent)
                                            .child(axis.axis.to_string()),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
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
                                        .text_size(px(10.5))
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
                                        .text_size(px(10.5))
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
    use std::collections::BTreeSet;

    use rustq_compat::PolicyMode;
    use rustq_core::AppSettings;

    use super::policy_mode_for_settings;

    fn collect_toml_keys(
        table: &toml::map::Map<String, toml::Value>,
        prefix: &str,
        out: &mut BTreeSet<String>,
    ) {
        for (k, v) in table {
            let full = if prefix.is_empty() {
                k.clone()
            } else {
                format!("{prefix}.{k}")
            };
            match v {
                toml::Value::Table(inner) => collect_toml_keys(inner, &full, out),
                _ => {
                    out.insert(full);
                }
            }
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

        let mut es_keys = BTreeSet::new();
        let mut en_keys = BTreeSet::new();
        collect_toml_keys(es_val.as_table().unwrap(), "", &mut es_keys);
        collect_toml_keys(en_val.as_table().unwrap(), "", &mut en_keys);

        let missing_in_en: Vec<_> = es_keys.difference(&en_keys).collect();
        let missing_in_es: Vec<_> = en_keys.difference(&es_keys).collect();
        assert!(
            missing_in_en.is_empty() && missing_in_es.is_empty(),
            "Locale key mismatch! missing in en: {missing_in_en:?}, missing in es: {missing_in_es:?}"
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
}
