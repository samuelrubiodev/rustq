use gpui::{Context, FontWeight, IntoElement, SharedString, div, prelude::*, px};
use rustq_core::{NetworkMode, NicModel, PortProtocol, VmSpec};

use crate::app::{LogFilter, RustQApp};
use crate::compat_ui::render_diagnosis_and_recovery_card;
use crate::components::{
    ButtonVariant, TagTone, compact_button, dropdown_option, dropdown_trigger, icon, inline_drawer,
    on_app, section_kicker, seg_inline, seg_inline_option, settings_list, settings_row, tag,
};
use crate::theme::{ThemePalette, Tokens};

fn nic_display_label(model: NicModel, t: &crate::i18n::Translator) -> String {
    match model.qemu_device() {
        "virtio-net-pci" => t.t("ui.net_nic_virtio").to_string(),
        "e1000" => t.t("ui.net_nic_e1000").to_string(),
        "rtl8139" => t.t("ui.net_nic_rtl8139").to_string(),
        _ => model.label().to_string(),
    }
}

fn nic_detail_label(model: NicModel) -> &'static str {
    match model.qemu_device() {
        "virtio-net-pci" => "virtio-net-pci",
        "e1000" => "e1000",
        "rtl8139" => "rtl8139",
        _ => "",
    }
}

fn log_line_matches_filter(line: &str, filter: LogFilter) -> bool {
    match filter {
        LogFilter::All => true,
        LogFilter::WarningsErrors => {
            let lower = line.to_ascii_lowercase();
            lower.contains("[stderr]")
                || lower.contains("error")
                || lower.contains("warn")
                || lower.contains("fail")
                || lower.contains("panic")
        }
        LogFilter::System => {
            let lower = line.to_ascii_lowercase();
            lower.starts_with("[rustq]") || lower.contains("[system]") || lower.contains("[compat]")
        }
    }
}

fn split_log_timestamp(line: &str) -> (Option<&str>, &str) {
    if line.starts_with('[')
        && let Some(end) = line.find(']')
        && end <= 12
    {
        let ts = &line[..=end];
        let rest = line[end + 1..].trim_start();
        if ts.contains(':') {
            return (Some(ts), rest);
        }
    }
    (None, line)
}

/// Renders the Network tab with NAT/Isolated mode, NIC model dropdown, and NAT port forwarding.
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
    let active_nic_label = nic_display_label(vm.network.model, t);
    let nic_open = app.net_nic_dropdown_open && is_nat && !is_running;
    let nic_disabled = is_running || !is_nat;

    div()
        .w_full()
        .max_w(px(760.0))
        .p(px(4.0))
        .pb(px(24.0))
        .flex()
        .flex_col()
        .gap(px(18.0))
        .when(is_running, |el| {
            el.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(Tokens::RADIUS_CONTROL)
                    .bg(theme.warning_subtle)
                    .border_1()
                    .border_color(theme.warning_border)
                    .child(icon("icons/info.svg", px(14.0), theme.warning_text))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_color(theme.warning_text)
                            .child(t.t("dashboard.net_running_locked").to_string()),
                    ),
            )
        })
        // 1. INTERFAZ DE RED
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(section_kicker(t.t("ui.net_kicker").to_string(), theme))
                .child(
                    settings_list(theme)
                        .child(settings_row(
                            t.t("ui.net_mode_title").to_string(),
                            if is_nat {
                                t.t("ui.net_mode_desc").to_string()
                            } else {
                                t.t("dashboard.net_isolated_hint").to_string()
                            },
                            seg_inline(theme)
                                .child(seg_inline_option(
                                    "net-mode-nat",
                                    t.t("ui.net_mode_nat").to_string(),
                                    is_nat,
                                    theme,
                                    on_app(cx, move |this, cx| {
                                        if !is_running {
                                            this.set_vm_network_mode(NetworkMode::UserNat, cx);
                                        }
                                    }),
                                ))
                                .child(seg_inline_option(
                                    "net-mode-isolated",
                                    t.t("ui.net_mode_isolated").to_string(),
                                    !is_nat,
                                    theme,
                                    on_app(cx, move |this, cx| {
                                        if !is_running {
                                            this.net_nic_dropdown_open = false;
                                            this.set_vm_network_mode(NetworkMode::Isolated, cx);
                                        }
                                    }),
                                )),
                            false,
                            theme,
                        ))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .when(!is_nat, |d| d.opacity(0.45))
                                .child(settings_row(
                                    t.t("ui.net_adapter_title").to_string(),
                                    t.t("ui.net_adapter_desc").to_string(),
                                    dropdown_trigger(
                                        "net-nic-dropdown",
                                        active_nic_label,
                                        nic_open,
                                        nic_disabled,
                                        theme,
                                        on_app(cx, move |this, cx| {
                                            if !nic_disabled {
                                                this.toggle_net_nic_dropdown(cx);
                                            }
                                        }),
                                    ),
                                    !nic_open,
                                    theme,
                                ))
                                .when(nic_open, |d| {
                                    d.child(
                                        div()
                                            .px(px(14.0))
                                            .py(px(8.0))
                                            .bg(theme.control_bg)
                                            .border_t_1()
                                            .border_color(theme.border_subtle)
                                            .flex()
                                            .flex_col()
                                            .gap(px(4.0))
                                            .children(NicModel::ALL.into_iter().map(|model| {
                                                let label = nic_display_label(model, t);
                                                let detail = nic_detail_label(model);
                                                let selected = vm.network.model == model;
                                                dropdown_option(
                                                    SharedString::from(format!(
                                                        "net-nic-{}",
                                                        model.qemu_device()
                                                    )),
                                                    label,
                                                    detail,
                                                    selected,
                                                    theme,
                                                    on_app(cx, move |this, cx| {
                                                        this.set_vm_nic_model(model, cx);
                                                        if this.net_nic_dropdown_open {
                                                            this.toggle_net_nic_dropdown(cx);
                                                        }
                                                    }),
                                                )
                                            })),
                                    )
                                }),
                        ),
                ),
        )
        // 2. REDIRECCIÓN DE PUERTOS (HOST → INVITADO), only when NAT
        .when(is_nat, |el| {
            let rule_count = rules.len();
            el.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(12.0))
                            .child(section_kicker(t.t("ui.net_fwd_kicker").to_string(), theme))
                            .when(!is_running, |hdr| {
                                hdr.child(compact_button(
                                    "net-toggle-add-rule",
                                    t.t("ui.net_add_rule").to_string(),
                                    Some("icons/plus.svg"),
                                    if app.net_add_rule_open {
                                        ButtonVariant::SoftAccent
                                    } else {
                                        ButtonVariant::Secondary
                                    },
                                    theme,
                                    on_app(cx, |this, cx| {
                                        this.toggle_net_add_rule(cx);
                                    }),
                                ))
                            }),
                    )
                    .child(
                        settings_list(theme)
                            .when(app.net_add_rule_open && !is_running, |list| {
                                list.child(
                                    inline_drawer(theme).child(
                                        div()
                                            .w_full()
                                            .flex()
                                            .flex_wrap()
                                            .items_center()
                                            .gap(px(8.0))
                                            .child(
                                                seg_inline(theme)
                                                    .child(seg_inline_option(
                                                        "fwd-proto-tcp",
                                                        t.t("ui.net_proto_tcp").to_string(),
                                                        app.fwd_protocol == PortProtocol::Tcp,
                                                        theme,
                                                        on_app(cx, |this, cx| {
                                                            this.set_fwd_protocol(
                                                                PortProtocol::Tcp,
                                                                cx,
                                                            );
                                                        }),
                                                    ))
                                                    .child(seg_inline_option(
                                                        "fwd-proto-udp",
                                                        t.t("ui.net_proto_udp").to_string(),
                                                        app.fwd_protocol == PortProtocol::Udp,
                                                        theme,
                                                        on_app(cx, |this, cx| {
                                                            this.set_fwd_protocol(
                                                                PortProtocol::Udp,
                                                                cx,
                                                            );
                                                        }),
                                                    )),
                                            )
                                            .child(
                                                div()
                                                    .w(px(82.0))
                                                    .child(app.fwd_host_port_input.clone()),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(theme.text_muted)
                                                    .child("→"),
                                            )
                                            .child(
                                                div()
                                                    .w(px(82.0))
                                                    .child(app.fwd_guest_port_input.clone()),
                                            )
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w(px(110.0))
                                                    .child(app.fwd_label_input.clone()),
                                            )
                                            .child(compact_button(
                                                "net-add-fwd",
                                                t.t("ui.net_add_confirm").to_string(),
                                                Some("icons/plus.svg"),
                                                ButtonVariant::SoftAccent,
                                                theme,
                                                on_app(cx, |this, cx| {
                                                    this.add_port_forward_rule(cx);
                                                }),
                                            ))
                                            .child(compact_button(
                                                "net-add-fwd-cancel",
                                                t.t("ui.adv_cancel").to_string(),
                                                None,
                                                ButtonVariant::Ghost,
                                                theme,
                                                on_app(cx, |this, cx| {
                                                    this.toggle_net_add_rule(cx);
                                                }),
                                            )),
                                    ),
                                )
                            })
                            .child(if rules.is_empty() {
                                div()
                                    .px(px(16.0))
                                    .py(px(12.0))
                                    .text_xs()
                                    .text_color(theme.text_muted)
                                    .child(t.t("ui.net_no_rules").to_string())
                                    .into_any_element()
                            } else {
                                div()
                                    .flex()
                                    .flex_col()
                                    .children(rules.into_iter().enumerate().map(|(idx, rule)| {
                                        let is_last = idx + 1 == rule_count;
                                        let proto = rule.protocol.as_str().to_uppercase();
                                        let mapping = format!(
                                            "127.0.0.1:{} → :{}",
                                            rule.host_port, rule.guest_port
                                        );
                                        let label_opt = (!rule.label.trim().is_empty())
                                            .then_some(rule.label.clone());
                                        div()
                                            .px(px(16.0))
                                            .py(px(10.0))
                                            .when(!is_last, |row| {
                                                row.border_b_1().border_color(theme.border_subtle)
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
                                                    .flex_1()
                                                    .min_w_0()
                                                    .child(tag(proto, TagTone::Accent, theme))
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_color(theme.text_primary)
                                                            .min_w_0()
                                                            .truncate()
                                                            .child(mapping),
                                                    )
                                                    .when_some(label_opt, |row, lbl| {
                                                        row.child(tag(lbl, TagTone::Neutral, theme))
                                                    }),
                                            )
                                            .when(!is_running, |row| {
                                                row.child(compact_button(
                                                    SharedString::from(format!("net-rm-fwd-{idx}")),
                                                    t.t("ui.net_remove").to_string(),
                                                    None,
                                                    ButtonVariant::DangerGhost,
                                                    theme,
                                                    on_app(cx, move |this, cx| {
                                                        this.remove_port_forward_rule(idx, cx);
                                                    }),
                                                ))
                                            })
                                    }))
                                    .into_any_element()
                            }),
                    ),
            )
        })
}

/// Renders the live QEMU diagnostic Logs tab with filter bar, SoftAccent diagnostic button,
/// and full-height terminal container (`flex_1().min_h_0()`).
pub fn render_logs_tab(
    app: &RustQApp,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let active_filter = app.log_filter;
    let selected_vm_id = app.selected_vm().map(|m| m.id.clone());
    let selected_vm_id_btn = selected_vm_id.clone();

    let filtered_lines: Vec<String> = app
        .vm_logs_cache
        .iter()
        .filter(|line| log_line_matches_filter(line, active_filter))
        .cloned()
        .collect();

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .gap(px(10.0))
        // Compact top toolbar
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    seg_inline(theme)
                        .child(seg_inline_option(
                            "logs-filter-all",
                            t.t("ui.logs_filter_all").to_string(),
                            active_filter == LogFilter::All,
                            theme,
                            on_app(cx, |this, cx| this.set_log_filter(LogFilter::All, cx)),
                        ))
                        .child(seg_inline_option(
                            "logs-filter-warn",
                            t.t("ui.logs_filter_warn_err").to_string(),
                            active_filter == LogFilter::WarningsErrors,
                            theme,
                            on_app(cx, |this, cx| {
                                this.set_log_filter(LogFilter::WarningsErrors, cx);
                            }),
                        ))
                        .child(seg_inline_option(
                            "logs-filter-sys",
                            t.t("ui.logs_filter_system").to_string(),
                            active_filter == LogFilter::System,
                            theme,
                            on_app(cx, |this, cx| {
                                this.set_log_filter(LogFilter::System, cx);
                            }),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .flex_shrink_0()
                        .when_some(selected_vm_id_btn, |row, vm_id| {
                            row.child(compact_button(
                                "logs-diagnose",
                                t.t("ui.logs_analyze").to_string(),
                                Some("icons/alert-triangle.svg"),
                                ButtonVariant::SoftAccent,
                                theme,
                                on_app(cx, move |this, cx| {
                                    this.diagnose_vm(&vm_id, cx);
                                }),
                            ))
                        })
                        .child(compact_button(
                            "logs-copy",
                            t.t("ui.logs_copy").to_string(),
                            Some("icons/copy.svg"),
                            ButtonVariant::Secondary,
                            theme,
                            on_app(cx, |this, cx| this.copy_selected_vm_logs(cx)),
                        ))
                        .child(compact_button(
                            "logs-export",
                            t.t("ui.logs_export").to_string(),
                            Some("icons/download.svg"),
                            ButtonVariant::Secondary,
                            theme,
                            on_app(cx, |this, cx| this.export_selected_vm_logs(cx)),
                        ))
                        .child(compact_button(
                            "logs-clear",
                            t.t("ui.logs_clear").to_string(),
                            None,
                            ButtonVariant::Ghost,
                            theme,
                            on_app(cx, |this, cx| this.clear_selected_vm_logs(cx)),
                        )),
                ),
        )
        .when_some(selected_vm_id, |el, vm_id| {
            let has_diag = app.vm_diagnoses.contains_key(&vm_id)
                || app.vm_recovery_sessions.contains_key(&vm_id)
                || app
                    .active_recovery_trial
                    .as_ref()
                    .is_some_and(|tr| tr.vm_id == vm_id);
            el.when(has_diag, |inner| {
                inner.child(
                    div()
                        .flex_shrink_0()
                        .child(render_diagnosis_and_recovery_card(
                            "logs-diag",
                            &vm_id,
                            app.vm_diagnoses.get(&vm_id),
                            app.vm_recovery_sessions.get(&vm_id),
                            app.active_recovery_trial.as_ref(),
                            app.saved_settings.advanced_mode,
                            theme,
                            t,
                            cx,
                        )),
                )
            })
        })
        // Full-height terminal container
        .child(
            div()
                .id("vm-logs-terminal")
                .flex_1()
                .min_w_0()
                .min_h_0()
                .w_full()
                .rounded(px(10.0))
                .bg(theme.terminal_bg)
                .border_1()
                .border_color(theme.border)
                .p(px(12.0))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .when(filtered_lines.is_empty(), |el| {
                    el.child(
                        div()
                            .text_xs()
                            .text_color(theme.terminal_muted)
                            .child(t.t("ui.logs_empty").to_string()),
                    )
                })
                .when(!filtered_lines.is_empty(), |el| {
                    el.children(filtered_lines.into_iter().map(|line| {
                        let lower = line.to_ascii_lowercase();
                        let msg_color = if lower.contains("[stderr]")
                            || lower.contains("error")
                            || lower.contains("fail")
                            || lower.contains("panic")
                        {
                            theme.danger
                        } else if lower.contains("warn") {
                            theme.warning
                        } else if lower.starts_with("[rustq]") || lower.contains("[compat]") {
                            theme.info
                        } else {
                            theme.terminal_fg
                        };
                        let (ts_opt, rest) = split_log_timestamp(&line);
                        let ts_owned = ts_opt.map(ToString::to_string);
                        let rest_owned = rest.to_string();
                        div()
                            .w_full()
                            .min_w_0()
                            .flex()
                            .items_start()
                            .gap(px(8.0))
                            .text_size(px(11.5))
                            .when_some(ts_owned, |row, ts| {
                                row.child(
                                    div()
                                        .flex_shrink_0()
                                        .text_color(theme.terminal_muted)
                                        .child(ts),
                                )
                            })
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_color(msg_color)
                                    .child(rest_owned),
                            )
                    }))
                }),
        )
}
