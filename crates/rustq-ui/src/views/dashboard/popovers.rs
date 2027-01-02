use gpui::{Context, IntoElement, MouseButton, SharedString, div, prelude::*, px};
use rustq_compat::{CompatResolution, LaunchReadiness, PolicyMode};
use rustq_core::VmSpec;

use crate::app::{RustQApp, VmDetailTab};
use crate::compat_ui;
use crate::components::{ButtonVariant, Tone, banner, button, icon, on_app, tactile_slider};
use crate::theme::{ThemePalette, Tokens};

use super::{display_backend_label, plan_firmware_short_label};

/// Floating `CompatPreflightPopover` anchored under the VM header pill.
pub(super) fn render_compat_popover(
    app: &RustQApp,
    vm: &VmSpec,
    resolution: &CompatResolution,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let plan = &resolution.plan;
    let diagnostics = compat_ui::deduplicated_diagnostic_messages(&resolution.diagnostics, t);
    let pending_actions = compat_ui::filter_pending_actions(resolution);
    let hover_bg = theme.surface_hover;
    let border_strong = theme.border_strong;

    let checks = vec![
        (
            t.t("dashboard.field_accelerator").to_string(),
            format!(
                "{} ({})",
                plan.accelerator.qemu_flag().unwrap_or("tcg").to_uppercase(),
                plan.machine.name
            ),
        ),
        (
            t.t("dashboard.field_firmware").to_string(),
            plan_firmware_short_label(plan),
        ),
        (
            t.t("dashboard.field_cpu_model").to_string(),
            plan.cpu.model.clone(),
        ),
        (
            t.t("dashboard.field_graphics_display").to_string(),
            format!(
                "{} · {}",
                plan.devices.gpu_device,
                display_backend_label(plan.devices.display_backend, t)
            ),
        ),
    ];

    div()
        .id("compat-preflight-popover")
        .absolute()
        .top(px(56.0))
        .left(px(2.0))
        .w(px(400.0))
        .max_h(px(460.0))
        .overflow_hidden()
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .rounded(Tokens::RADIUS_LG)
        .bg(theme.surface_elevated)
        .border_1()
        .border_color(border_strong)
        .shadow(theme.shadow_popover())
        .px(px(14.0))
        .py(px(12.0))
        .flex()
        .flex_col()
        .gap(Tokens::GAP_MD)
        // Header (pinned, never clipped)
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(Tokens::TEXT_SM)
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child(t.t("dashboard.compat_popover_title").to_string()),
                )
                .child(
                    div()
                        .id("compat-popover-close-x")
                        .size(px(24.0))
                        .rounded(Tokens::RADIUS_SM)
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover_bg))
                        .child(icon("icons/x.svg", px(12.0), theme.text_muted))
                        .on_click(cx.listener(|this, _, _, cx| this.close_popovers(cx))),
                ),
        )
        // Scrollable middle body (checks, strict hint, diagnostics, actions, recovery card)
        .child(
            div()
                .id("compat-popover-scroll-body")
                .flex_1()
                .min_h_0()
                .max_h(px(330.0))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(Tokens::GAP_MD)
                // Check rows
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .children(checks.into_iter().map(|(k, v)| {
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(Tokens::GAP_MD)
                                .py(px(4.0))
                                .text_size(Tokens::TEXT_SM)
                                .child(div().text_color(theme.text_muted).child(k))
                                .child(
                                    div()
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(theme.text_primary)
                                        .truncate()
                                        .min_w_0()
                                        .child(v),
                                )
                        })),
                )
                // Strict-policy block explanation when auto-apply recommendations is disabled
                .when(
                    resolution.readiness == LaunchReadiness::Blocked
                        && app.active_policy_mode() == PolicyMode::Strict,
                    |el| {
                        el.child(banner(
                            t.t("ui.compat_popover_strict_blocked_hint").to_string(),
                            Tone::Warning,
                            "icons/alert-triangle.svg",
                            theme,
                        ))
                    },
                )
                // Diagnostics list (if any)
                .when(!diagnostics.is_empty(), |el| {
                    el.child(
                        div()
                            .pt(px(6.0))
                            .border_t_1()
                            .border_color(theme.border_subtle)
                            .flex()
                            .flex_col()
                            .gap(Tokens::GAP_XS)
                            .children(diagnostics.into_iter().map(|(_severity, msg)| {
                                div()
                                    .text_size(Tokens::TEXT_XS)
                                    .text_color(theme.text_secondary)
                                    .child(format!("• {msg}"))
                            })),
                    )
                })
                // 1-click rustq-compat recovery actions
                .when(!pending_actions.is_empty(), |el| {
                    el.child(
                        div()
                            .pt(px(6.0))
                            .border_t_1()
                            .border_color(theme.border_subtle)
                            .flex()
                            .flex_wrap()
                            .gap(Tokens::GAP_SM)
                            .children(pending_actions.into_iter().enumerate().map(
                                |(idx, action)| {
                                    let label = compat_ui::compat_action_label(action, t);
                                    let vm_id = vm.id.clone();
                                    button(
                                        SharedString::from(format!("popover-compat-act-{idx}")),
                                        label,
                                        None,
                                        ButtonVariant::Secondary,
                                        theme,
                                        on_app(cx, move |this, cx| {
                                            this.apply_compat_action(&vm_id, action, cx);
                                        }),
                                    )
                                },
                            )),
                    )
                })
                // Post-exit Diagnosis & Guided Recovery (when present)
                .when(
                    app.vm_diagnoses.contains_key(&vm.id)
                        || app.vm_recovery_sessions.contains_key(&vm.id),
                    |el| {
                        el.child(
                            div()
                                .pt(px(6.0))
                                .border_t_1()
                                .border_color(theme.border_subtle)
                                .child(compat_ui::render_diagnosis_and_recovery_card(
                                    "popover-diag",
                                    &vm.id,
                                    app.vm_diagnoses.get(&vm.id),
                                    app.vm_recovery_sessions.get(&vm.id),
                                    app.active_recovery_trial.as_ref(),
                                    app.saved_settings.advanced_mode,
                                    theme,
                                    t,
                                    cx,
                                )),
                        )
                    },
                ),
        )
}

/// Quick specs popover for Simple Mode (`Editar specs`) so users can tune vCPU/RAM/ISO
/// without being kicked out of Simple Mode.
pub(super) fn render_quick_specs_popover(
    app: &RustQApp,
    vm: &VmSpec,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let effective = app
        .editing_vm
        .as_ref()
        .filter(|e| e.id == vm.id)
        .unwrap_or(vm);
    let cpu_val = u32::from(effective.cpu_cores);
    let ram_gib = (effective.memory_mib / 1024).max(1);
    let cpu_stops = app.capabilities.cpu_presets();
    let ram_stops = app.capabilities.ram_presets_gib();
    let hover_bg = theme.surface_hover;
    let is_running = app.running_vm_ids.contains(&vm.id);
    let dirty = app.hardware_has_pending_changes(vm);

    div()
        .id("quick-specs-popover")
        .absolute()
        .bottom(px(36.0))
        .right(px(2.0))
        .w(px(360.0))
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .rounded(Tokens::RADIUS_LG)
        .bg(theme.surface_elevated)
        .border_1()
        .border_color(theme.border_strong)
        .shadow(theme.shadow_popover())
        .px(px(14.0))
        .py(px(12.0))
        .flex()
        .flex_col()
        .gap(Tokens::GAP_MD)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(Tokens::TEXT_SM)
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child(t.t("dashboard.edit_specs").to_string()),
                )
                .child(
                    div()
                        .id("quick-specs-close")
                        .size(px(24.0))
                        .rounded(Tokens::RADIUS_SM)
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover_bg))
                        .child(icon("icons/x.svg", px(12.0), theme.text_muted))
                        .on_click(cx.listener(|this, _, _, cx| this.close_popovers(cx))),
                ),
        )
        .when(is_running, |el| {
            el.child(render_cold_edit_bar(dirty, theme, t, cx))
        })
        .child(tactile_slider(
            "quick-cpu",
            t.t("dashboard.cpu_cores_label").to_string(),
            app.edit_cpu_input.clone(),
            &cpu_stops,
            cpu_val,
            "",
            theme,
            {
                let entity = cx.entity().clone();
                move |stop, _, cx| {
                    entity.update(cx, |this, cx| {
                        this.apply_tactile_hardware_edit(|d| d.cpu_cores = stop as u16, cx);
                    });
                }
            },
        ))
        .child(tactile_slider(
            "quick-ram",
            t.t("dashboard.ram_memory_label").to_string(),
            app.edit_ram_input.clone(),
            &ram_stops,
            ram_gib,
            " GB",
            theme,
            {
                let entity = cx.entity().clone();
                move |stop, _, cx| {
                    entity.update(cx, |this, cx| {
                        this.apply_tactile_hardware_edit(|d| d.memory_mib = stop * 1024, cx);
                    });
                }
            },
        ))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .pt(px(2.0))
                .child({
                    let accent_hover = theme.accent_hover;
                    div()
                        .id("quick-specs-open-adv")
                        .text_size(Tokens::TEXT_XS)
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.accent)
                        .cursor_pointer()
                        .hover(move |s| s.text_color(accent_hover))
                        .child(t.t("dashboard.more_options_advanced").to_string())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.quick_specs_popover_open = false;
                            if !this.saved_settings.advanced_mode {
                                this.toggle_advanced_mode(cx);
                            }
                            this.set_vm_tab(VmDetailTab::Hardware, cx);
                        }))
                })
                .child(
                    div()
                        .id("quick-specs-done")
                        .px(px(10.0))
                        .py(px(4.0))
                        .rounded(Tokens::RADIUS_SM)
                        .bg(theme.surface)
                        .border_1()
                        .border_color(theme.border)
                        .text_size(Tokens::TEXT_XS)
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.text_primary)
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover_bg))
                        .child(t.t("dashboard.close").to_string())
                        .on_click(cx.listener(|this, _, _, cx| this.close_popovers(cx))),
                ),
        )
}

pub(super) fn render_cold_edit_bar(
    dirty: bool,
    theme: &ThemePalette,
    t: &crate::i18n::Translator,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let hover_bg = theme.surface_hover;
    let accent_hover = theme.accent_hover;
    div()
        .px(px(10.0))
        .py(px(7.0))
        .rounded(Tokens::RADIUS_MD)
        .bg(if dirty {
            theme.accent_subtle
        } else {
            theme.sidebar_bg
        })
        .border_1()
        .border_color(if dirty {
            theme.accent_border
        } else {
            theme.border
        })
        .flex()
        .items_center()
        .justify_between()
        .gap(Tokens::GAP_SM)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(Tokens::TEXT_XS)
                .text_color(if dirty {
                    theme.text_primary
                } else {
                    theme.text_secondary
                })
                .child(if dirty {
                    t.t("dashboard.cold_edit_pending").to_string()
                } else {
                    t.t("dashboard.cold_edit_running_hint").to_string()
                }),
        )
        .when(dirty, |el| {
            el.child(
                div()
                    .flex()
                    .items_center()
                    .gap(Tokens::GAP_SM)
                    .flex_shrink_0()
                    .child(
                        div()
                            .id("cold-edit-apply")
                            .px(px(9.0))
                            .py(px(3.0))
                            .rounded(Tokens::RADIUS_SM)
                            .bg(theme.accent)
                            .text_size(Tokens::TEXT_XS)
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.text_on_accent)
                            .cursor_pointer()
                            .hover(move |s| s.bg(accent_hover))
                            .child(t.t("dashboard.apply").to_string())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.apply_hardware_and_restart(cx);
                            })),
                    )
                    .child(
                        div()
                            .id("cold-edit-discard")
                            .px(px(9.0))
                            .py(px(3.0))
                            .rounded(Tokens::RADIUS_SM)
                            .bg(theme.surface)
                            .border_1()
                            .border_color(theme.border)
                            .text_size(Tokens::TEXT_XS)
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.text_primary)
                            .cursor_pointer()
                            .hover(move |s| s.bg(hover_bg))
                            .child(t.t("dashboard.discard").to_string())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.discard_hardware_changes(cx);
                            })),
                    ),
            )
        })
}
