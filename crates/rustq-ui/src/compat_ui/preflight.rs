use gpui::{Context, IntoElement, SharedString, div, prelude::*, px};
use rustq_compat::{
    CompatResolution, DetectedIsoOs, DiagnosticSeverity, IsoFacts, IsoInspectionConfidence,
    LaunchReadiness,
};
use rustq_core::GuestOsProfile;

use super::{
    compat_action_label, deduplicated_diagnostic_messages, filter_pending_actions, short_os_label,
};
use crate::app::RustQApp;
use crate::components::{ButtonVariant, Tone, button, icon, on_app};
use crate::i18n::Translator;
use crate::theme::{ThemePalette, Tokens};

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
