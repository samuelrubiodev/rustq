use gpui::{Context, IntoElement, div, prelude::*, px};
use rustq_compat::CompatResolution;
use rustq_core::VmSpec;

use crate::app::{RustQApp, VmDetailTab};
use crate::components::{ButtonVariant, button, compat_pill, icon_button, on_app};
use crate::theme::{ThemePalette, Tokens};

use super::build_compat_pill_label;

/// Shared VM header (`min_h: 50px`) across Simple and Advanced modes so toggling modes
/// never causes vertical layout jump.
pub(super) fn render_vm_header(
    app: &RustQApp,
    vm: &VmSpec,
    resolution: &CompatResolution,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let is_advanced = app.saved_settings.advanced_mode;
    let is_running = app.running_vm_ids.contains(&vm.id);
    let is_paused = app.paused_vm_ids.contains(&vm.id);
    let is_shutting_down = app.shutting_down_vm_ids.contains(&vm.id);
    let is_popped_out = app.is_vm_popped_out(&vm.id);
    let bezel_visible = !is_advanced || !app.advanced_stage_collapsed;
    let bezel_has_primary = bezel_visible && ((!is_running && !is_paused) || is_popped_out);
    let header_cta_variant = if bezel_has_primary {
        ButtonVariant::Secondary
    } else {
        ButtonVariant::Primary
    };
    let pill_label = build_compat_pill_label(vm, resolution, t);
    let has_error =
        !is_running && !is_paused && !is_shutting_down && app.vm_diagnoses.contains_key(&vm.id);

    let (dot_color, status_line) = if is_shutting_down {
        (
            Some(theme.warning),
            t.t("dashboard.status_shutting_down").to_string(),
        )
    } else if is_paused {
        (
            Some(theme.warning),
            t.t("dashboard.status_paused").to_string(),
        )
    } else if is_running {
        let uptime = app
            .format_vm_uptime(&vm.id)
            .unwrap_or_else(|| "00:00:00".to_string());
        (
            Some(theme.success),
            format!("{} · {uptime}", t.t("dashboard.status_running")),
        )
    } else if has_error {
        (
            Some(theme.danger),
            t.t("dashboard.status_stopped").to_string(),
        )
    } else {
        (None, t.t("dashboard.status_stopped").to_string())
    };

    let iso_count = vm.iso_path.as_ref().map(|_| 1usize);

    div()
        .min_h(Tokens::HEADER_MIN_HEIGHT)
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_between()
        .gap(Tokens::GAP_MD)
        // Left: VM name + CompatPill + status line
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(Tokens::GAP_XS)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(Tokens::GAP_MD)
                        .flex_wrap()
                        .child(
                            div()
                                .text_size(Tokens::TEXT_LG)
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .truncate()
                                .min_w_0()
                                .child(vm.name.clone()),
                        )
                        .child(compat_pill(
                            "vm-header-compat-pill",
                            pill_label,
                            resolution.readiness,
                            theme,
                            on_app(cx, |this, cx| this.toggle_compat_popover(cx)),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(Tokens::GAP_SM)
                        .text_size(Tokens::TEXT_SM)
                        .text_color(theme.text_muted)
                        .when_some(dot_color, |el, color| {
                            el.child(
                                div()
                                    .size(px(6.0))
                                    .rounded(Tokens::RADIUS_PILL)
                                    .bg(color)
                                    .flex_shrink_0(),
                            )
                        })
                        .child(status_line),
                ),
        )
        // Right: contextual action cluster
        .child(if !is_advanced {
            // Simple Mode: 3 quick icon buttons + 1 primary terracotta CTA (never "Console")
            div()
                .flex()
                .items_center()
                .gap(Tokens::GAP_SM)
                .flex_shrink_0()
                .child(icon_button(
                    "simple-hdr-iso",
                    "icons/disc.svg",
                    t.t("ui.simple_tooltip_iso").to_string(),
                    iso_count,
                    theme,
                    on_app(cx, |this, cx| this.toggle_edit_iso_picker(cx)),
                ))
                .child(icon_button(
                    "simple-hdr-net",
                    "icons/globe.svg",
                    t.t("ui.simple_tooltip_network").to_string(),
                    None,
                    theme,
                    on_app(cx, |this, cx| {
                        if !this.saved_settings.advanced_mode {
                            this.toggle_advanced_mode(cx);
                        }
                        this.set_vm_tab(VmDetailTab::Network, cx);
                    }),
                ))
                .child({
                    let disk_path = vm.disk_path.clone();
                    icon_button(
                        "simple-hdr-folder",
                        "icons/folder.svg",
                        t.t("ui.simple_tooltip_folder").to_string(),
                        None,
                        theme,
                        on_app(cx, move |this, cx| {
                            this.open_vm_folder(disk_path.clone(), cx)
                        }),
                    )
                })
                .child({
                    let vm_id = vm.id.clone();
                    let confirming = app.confirm_delete_vm_id.as_deref() == Some(vm.id.as_str());
                    let delete_tooltip = if confirming {
                        t.t("ui.simple_tooltip_cancel_delete")
                    } else {
                        t.t("ui.simple_tooltip_delete")
                    };
                    icon_button(
                        "simple-hdr-delete",
                        "icons/trash.svg",
                        delete_tooltip.to_string(),
                        None,
                        theme,
                        on_app(cx, move |this, cx| {
                            if confirming {
                                this.cancel_delete_vm(cx);
                            } else {
                                this.request_delete_vm(vm_id.clone(), cx);
                            }
                        }),
                    )
                })
                .child(if is_paused {
                    let vm_id = vm.id.clone();
                    button(
                        "simple-primary-resume",
                        t.t("dashboard.resume_vm").to_string(),
                        Some("icons/play-fill.svg"),
                        header_cta_variant,
                        theme,
                        on_app(cx, move |this, cx| {
                            this.pause_or_resume_vm(vm_id.clone(), cx)
                        }),
                    )
                    .into_any_element()
                } else if is_running {
                    let vm_id = vm.id.clone();
                    button(
                        "simple-primary-display",
                        t.t("dashboard.open_display").to_string(),
                        Some("icons/monitor.svg"),
                        header_cta_variant,
                        theme,
                        on_app(cx, move |this, cx| {
                            this.open_vm_display(vm_id.clone(), cx);
                        }),
                    )
                    .into_any_element()
                } else {
                    let vm_id = vm.id.clone();
                    button(
                        "simple-primary-start",
                        t.t("dashboard.start_vm").to_string(),
                        Some("icons/play-fill.svg"),
                        header_cta_variant,
                        theme,
                        on_app(cx, move |this, cx| this.start_vm(vm_id.clone(), cx)),
                    )
                    .into_any_element()
                })
                .into_any_element()
        } else {
            // Advanced Mode: Pausar + Apagar + Abrir pantalla when running; Iniciar when stopped
            div()
                .flex()
                .items_center()
                .gap(Tokens::GAP_SM)
                .flex_shrink_0()
                .when(is_running || is_paused, |el| {
                    let vm_id_pause = vm.id.clone();
                    let vm_id_shutdown = vm.id.clone();
                    el.child(button(
                        "adv-hdr-pause",
                        if is_paused {
                            t.t("dashboard.resume_vm").to_string()
                        } else {
                            t.t("dashboard.pause_vm").to_string()
                        },
                        Some(if is_paused {
                            "icons/play-fill.svg"
                        } else {
                            "icons/pause.svg"
                        }),
                        ButtonVariant::Secondary,
                        theme,
                        on_app(cx, move |this, cx| {
                            this.pause_or_resume_vm(vm_id_pause.clone(), cx);
                        }),
                    ))
                    .child(button(
                        "adv-hdr-shutdown",
                        if is_shutting_down {
                            t.t("dashboard.force_stop_vm").to_string()
                        } else {
                            t.t("dashboard.shutdown_acpi").to_string()
                        },
                        Some("icons/power.svg"),
                        if is_shutting_down {
                            ButtonVariant::Danger
                        } else {
                            ButtonVariant::Secondary
                        },
                        theme,
                        on_app(cx, move |this, cx| {
                            if is_shutting_down {
                                this.stop_vm(vm_id_shutdown.clone(), cx);
                            } else {
                                this.shutdown_vm_acpi(vm_id_shutdown.clone(), cx);
                            }
                        }),
                    ))
                    .child({
                        let vm_id_display = vm.id.clone();
                        button(
                            "adv-hdr-display",
                            t.t("dashboard.open_display").to_string(),
                            Some("icons/monitor.svg"),
                            header_cta_variant,
                            theme,
                            on_app(cx, move |this, cx| {
                                this.open_vm_display(vm_id_display.clone(), cx);
                            }),
                        )
                    })
                })
                .when(!is_running && !is_paused, |el| {
                    let vm_id = vm.id.clone();
                    el.child(button(
                        "adv-hdr-start",
                        t.t("dashboard.start_vm").to_string(),
                        Some("icons/play-fill.svg"),
                        header_cta_variant,
                        theme,
                        on_app(cx, move |this, cx| this.start_vm(vm_id.clone(), cx)),
                    ))
                })
                .into_any_element()
        })
}
