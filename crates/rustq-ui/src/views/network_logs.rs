use gpui::{Context, IntoElement, SharedString, div, prelude::*, px};
use rustq_core::{NetworkMode, NicModel, PortProtocol, VmSpec};

use crate::app::RustQApp;
use crate::compat_ui::render_diagnosis_and_recovery_card;
use crate::components::{
    ButtonVariant, Tone, banner, button, inspector_row, inspector_section_header, on_app,
    segmented_option,
};
use crate::theme::{ThemePalette, Tokens};

/// Renders the Network tab with NAT/Isolated mode, NIC model selector, and NAT port forwarding rules.
pub fn render_network_tab(
    app: &RustQApp,
    vm: &VmSpec,
    is_running: bool,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let is_nat = vm.network.mode == NetworkMode::UserNat;
    let rules = vm.network.port_forwards.clone();

    div()
        .id("vm-network-scroll")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .p(px(24.0))
        .child(
            div()
                .max_w(px(720.0))
                .flex()
                .flex_col()
                .gap(px(18.0))
                .when(is_running, |el| {
                    el.child(banner(
                        t.t("dashboard.net_running_locked").to_string(),
                        Tone::Warning,
                        "icons/alert-triangle.svg",
                        theme,
                    ))
                })
                .child(inspector_section_header(
                    t.t("dashboard.section_network").to_string(),
                    theme,
                ))
                .child(
                    // Network Mode selector: NAT vs Isolated
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .child(t.t("dashboard.net_mode_label").to_string()),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap(px(8.0))
                                .child(segmented_option(
                                    "net-mode-nat",
                                    t.t("dashboard.net_mode_nat").to_string(),
                                    vm.network.mode == NetworkMode::UserNat,
                                    theme,
                                    on_app(cx, move |this, cx| {
                                        if !is_running {
                                            this.set_vm_network_mode(NetworkMode::UserNat, cx);
                                        }
                                    }),
                                ))
                                .child(segmented_option(
                                    "net-mode-isolated",
                                    t.t("dashboard.net_mode_isolated").to_string(),
                                    vm.network.mode == NetworkMode::Isolated,
                                    theme,
                                    on_app(cx, move |this, cx| {
                                        if !is_running {
                                            this.set_vm_network_mode(NetworkMode::Isolated, cx);
                                        }
                                    }),
                                )),
                        ),
                )
                .when(!is_nat, |el| {
                    el.child(banner(
                        t.t("dashboard.net_isolated_hint").to_string(),
                        Tone::Info,
                        "icons/info.svg",
                        theme,
                    ))
                })
                .when(is_nat, |el| {
                    el.child(
                        // NIC Model selector
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_secondary)
                                    .child(t.t("dashboard.net_model_label").to_string()),
                            )
                            .child(div().flex().flex_wrap().gap(px(8.0)).children(
                                NicModel::ALL.into_iter().map(|model| {
                                    segmented_option(
                                        SharedString::from(format!(
                                            "net-nic-{}",
                                            model.qemu_device()
                                        )),
                                        model.label().to_string(),
                                        vm.network.model == model,
                                        theme,
                                        on_app(cx, move |this, cx| {
                                            if !is_running {
                                                this.set_vm_nic_model(model, cx);
                                            }
                                        }),
                                    )
                                }),
                            )),
                    )
                    .child(
                        // Port forwarding section
                        div()
                            .pt(px(8.0))
                            .flex()
                            .flex_col()
                            .gap(px(12.0))
                            .child(inspector_section_header(
                                t.t("dashboard.net_forwards_title").to_string(),
                                theme,
                            ))
                            .when(!is_running, |el| {
                                el.child(
                                    div()
                                        .p(px(14.0))
                                        .rounded(Tokens::RADIUS_MD)
                                        .bg(theme.surface)
                                        .border_1()
                                        .border_color(theme.border)
                                        .flex()
                                        .flex_col()
                                        .gap(px(10.0))
                                        .child(
                                            div()
                                                .flex()
                                                .flex_wrap()
                                                .items_center()
                                                .gap(px(8.0))
                                                .child(segmented_option(
                                                    "fwd-proto-tcp",
                                                    "TCP",
                                                    app.fwd_protocol == PortProtocol::Tcp,
                                                    theme,
                                                    on_app(cx, |this, cx| {
                                                        this.set_fwd_protocol(
                                                            PortProtocol::Tcp,
                                                            cx,
                                                        );
                                                    }),
                                                ))
                                                .child(segmented_option(
                                                    "fwd-proto-udp",
                                                    "UDP",
                                                    app.fwd_protocol == PortProtocol::Udp,
                                                    theme,
                                                    on_app(cx, |this, cx| {
                                                        this.set_fwd_protocol(
                                                            PortProtocol::Udp,
                                                            cx,
                                                        );
                                                    }),
                                                ))
                                                .child(
                                                    div()
                                                        .w(px(120.0))
                                                        .child(app.fwd_host_port_input.clone()),
                                                )
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(theme.text_muted)
                                                        .child("->"),
                                                )
                                                .child(
                                                    div()
                                                        .w(px(120.0))
                                                        .child(app.fwd_guest_port_input.clone()),
                                                )
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w(px(120.0))
                                                        .child(app.fwd_label_input.clone()),
                                                )
                                                .child(button(
                                                    "net-add-fwd",
                                                    t.t("dashboard.net_add_rule").to_string(),
                                                    Some("icons/plus.svg"),
                                                    ButtonVariant::Primary,
                                                    theme,
                                                    on_app(cx, |this, cx| {
                                                        this.add_port_forward_rule(cx);
                                                    }),
                                                )),
                                        ),
                                )
                            })
                            .when(rules.is_empty(), |el| {
                                el.child(
                                    div()
                                        .p(px(14.0))
                                        .rounded(Tokens::RADIUS_MD)
                                        .bg(theme.surface)
                                        .border_1()
                                        .border_color(theme.border_subtle)
                                        .text_xs()
                                        .text_color(theme.text_muted)
                                        .child(t.t("dashboard.net_forwards_empty").to_string()),
                                )
                            })
                            .when(!rules.is_empty(), |el| {
                                el.child(
                                    div()
                                        .rounded(Tokens::RADIUS_MD)
                                        .bg(theme.surface)
                                        .border_1()
                                        .border_color(theme.border)
                                        .flex()
                                        .flex_col()
                                        .children(rules.into_iter().enumerate().map(
                                            |(idx, rule)| {
                                                let proto_label =
                                                    rule.protocol.as_str().to_uppercase();
                                                let mapping = format!(
                                                    "{proto_label}  localhost:{}  ->  guest:{}",
                                                    rule.host_port, rule.guest_port
                                                );
                                                let rule_label = if rule.label.trim().is_empty() {
                                                    "hostfwd".to_string()
                                                } else {
                                                    rule.label.clone()
                                                };
                                                div()
                                                    .px(px(14.0))
                                                    .py(px(10.0))
                                                    .when(idx > 0, |d| {
                                                        d.border_t_1()
                                                            .border_color(theme.border_subtle)
                                                    })
                                                    .flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap(px(12.0))
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .items_center()
                                                            .gap(px(10.0))
                                                            .child(
                                                                div()
                                                                    .px(px(6.0))
                                                                    .py(px(2.0))
                                                                    .rounded(Tokens::RADIUS_SM)
                                                                    .bg(theme.control_bg)
                                                                    .border_1()
                                                                    .border_color(theme.border)
                                                                    .text_size(px(10.0))
                                                                    .font_weight(
                                                                        gpui::FontWeight::SEMIBOLD,
                                                                    )
                                                                    .text_color(theme.accent)
                                                                    .child(rule_label),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_xs()
                                                                    .text_color(theme.text_primary)
                                                                    .child(mapping),
                                                            ),
                                                    )
                                                    .when(!is_running, |d| {
                                                        d.child(button(
                                                            SharedString::from(format!(
                                                                "net-rm-fwd-{idx}"
                                                            )),
                                                            t.t("dashboard.net_remove_rule")
                                                                .to_string(),
                                                            None,
                                                            ButtonVariant::Ghost,
                                                            theme,
                                                            on_app(cx, move |this, cx| {
                                                                this.remove_port_forward_rule(
                                                                    idx, cx,
                                                                );
                                                            }),
                                                        ))
                                                    })
                                            },
                                        )),
                                )
                            }),
                    )
                })
                .child(
                    div()
                        .pt(px(6.0))
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(inspector_row(
                            t.t("dashboard.field_resolution").to_string(),
                            format!(
                                "{} × {} ({})",
                                vm.guest_resolution.width,
                                vm.guest_resolution.height,
                                if vm.architecture == rustq_core::Architecture::Aarch64 {
                                    "virtio-gpu-pci"
                                } else {
                                    "virtio-vga"
                                }
                            ),
                            None,
                            theme,
                        )),
                ),
        )
}

/// Renders the live QEMU diagnostic Logs tab (`stdout` / `stderr` ring buffer).
pub fn render_logs_tab(
    app: &RustQApp,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let lines = &app.vm_logs_cache;
    let selected_vm_id = app.selected_vm().map(|m| m.id.clone());
    let selected_vm_id_btn = selected_vm_id.clone();

    div()
        .id("vm-logs-scroll")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .p(px(24.0))
        .child(
            div()
                .max_w(px(880.0))
                .flex()
                .flex_col()
                .gap(px(14.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
                        .child(inspector_section_header(
                            t.t("dashboard.logs_title").to_string(),
                            theme,
                        ))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .when_some(selected_vm_id_btn, |row, vm_id| {
                                    row.child(button(
                                        "logs-diagnose",
                                        t.t("compat.diag_analyze_btn").to_string(),
                                        Some("icons/alert-triangle.svg"),
                                        ButtonVariant::Primary,
                                        theme,
                                        on_app(cx, move |this, cx| {
                                            this.diagnose_vm(&vm_id, cx);
                                        }),
                                    ))
                                })
                                .child(button(
                                    "logs-copy",
                                    t.t("dashboard.logs_copy").to_string(),
                                    Some("icons/copy.svg"),
                                    ButtonVariant::Secondary,
                                    theme,
                                    on_app(cx, |this, cx| this.copy_selected_vm_logs(cx)),
                                ))
                                .child(button(
                                    "logs-export",
                                    t.t("dashboard.logs_export").to_string(),
                                    Some("icons/download.svg"),
                                    ButtonVariant::Secondary,
                                    theme,
                                    on_app(cx, |this, cx| this.export_selected_vm_logs(cx)),
                                ))
                                .child(button(
                                    "logs-clear",
                                    t.t("dashboard.logs_clear").to_string(),
                                    None,
                                    ButtonVariant::Ghost,
                                    theme,
                                    on_app(cx, |this, cx| this.clear_selected_vm_logs(cx)),
                                )),
                        ),
                )
                .when_some(selected_vm_id, |el, vm_id| {
                    el.child(render_diagnosis_and_recovery_card(
                        "logs-diag",
                        &vm_id,
                        app.vm_diagnoses.get(&vm_id),
                        app.vm_recovery_sessions.get(&vm_id),
                        app.active_recovery_trial.as_ref(),
                        app.saved_settings.advanced_mode,
                        theme,
                        t,
                        cx,
                    ))
                })
                .child(
                    div()
                        .w_full()
                        .min_h(px(320.0))
                        .p(px(14.0))
                        .rounded(Tokens::RADIUS_MD)
                        .bg(theme.surface)
                        .border_1()
                        .border_color(theme.border)
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .when(lines.is_empty(), |el| {
                            el.child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_muted)
                                    .child(t.t("dashboard.logs_empty").to_string()),
                            )
                        })
                        .when(!lines.is_empty(), |el| {
                            el.children(lines.iter().map(|line| {
                                let color =
                                    if line.starts_with("[stderr]") || line.contains("error:") {
                                        theme.danger
                                    } else if line.starts_with("[rustq]") {
                                        theme.accent
                                    } else {
                                        theme.text_secondary
                                    };
                                div()
                                    .text_size(px(11.5))
                                    .text_color(color)
                                    .child(line.clone())
                            }))
                        }),
                ),
        )
}
