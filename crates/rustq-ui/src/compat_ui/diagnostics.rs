use gpui::{Context, IntoElement, SharedString, div, prelude::*, px};
use rustq_compat::{
    CauseCertainty, CompatResolution, DiagnosisReport, RecoverySession, sanitize_logs_for_issue,
};

use super::{describe_recovery_mutation, localize_diagnosed_cause};
use crate::app::{ActiveRecoveryTrial, RecoveryTrialState, RustQApp};
use crate::components::{ButtonVariant, button, icon, on_app};
use crate::i18n::Translator;
use crate::theme::{ThemePalette, Tokens};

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
