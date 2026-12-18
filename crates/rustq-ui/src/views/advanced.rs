use gpui::{Context, IntoElement, SharedString, div, prelude::*, px};
use rustq_compat::{CpuTopology, CpuVendor};
use rustq_core::{AcceleratorKind, Architecture, CpuModelPreset, VmSpec, WhpxIrqchipMode};

use crate::app::RustQApp;
use crate::compat_ui::render_decision_trace_panel;
use crate::components::{
    ButtonVariant, Tone, banner, button, icon, inspector_section_header, on_app, segmented_option,
};
use crate::theme::{ThemePalette, Tokens};

fn build_qemu_preview(app: &RustQApp, vm: &VmSpec) -> String {
    app.preview_command(vm)
}

fn host_cpu_badge_label(arch: Architecture, vendor: CpuVendor) -> &'static str {
    if arch == Architecture::Aarch64 {
        return "ARM64";
    }
    match vendor {
        CpuVendor::Intel => "Intel x86_64",
        CpuVendor::Amd => "AMD x86_64",
        CpuVendor::Apple => "Apple Silicon",
        CpuVendor::Arm => "ARM",
        CpuVendor::Unknown => "Generic CPU",
    }
}

fn has_flag_sequence(args: &[String], tokens: &[&str]) -> bool {
    !tokens.is_empty()
        && args
            .windows(tokens.len())
            .any(|w| w.iter().map(String::as_str).eq(tokens.iter().copied()))
}

/// Renders the Advanced tab with Host CPU compatibility detection, visual QEMU parameter controls,
/// interactive removable flag chips, one-click diagnostic quick fixes, live command preview,
/// VM cloning, and danger zone.
pub fn render_advanced_tab(
    app: &RustQApp,
    vm: &VmSpec,
    is_running: bool,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let tuning = &vm.qemu_tuning;
    let is_hybrid_host = matches!(app.host_facts.cpu.topology, CpuTopology::Hybrid { .. });
    let host_badge = host_cpu_badge_label(app.host_facts.arch, app.host_facts.cpu.vendor);
    let host_cpu_name = app
        .host_facts
        .cpu
        .brand_string
        .clone()
        .or_else(|| app.capabilities.cpu_model.clone())
        .unwrap_or_else(|| t.t("dashboard.adv_cpu_unknown").to_string());
    let resolution = app.resolve_compat(vm);
    let plan = &resolution.plan;
    let accel_flag = plan.accelerator.qemu_flag().unwrap_or("tcg");
    let accel_summary = if plan.accelerator == AcceleratorKind::Whpx && plan.whpx_irqchip_off {
        "whpx,kernel-irqchip=off".to_string()
    } else {
        accel_flag.to_string()
    };
    let active_profile_summary = format!("-cpu {} · -accel {accel_summary}", plan.cpu.model);

    let cmd = build_qemu_preview(app, vm);
    let cmd_copy = cmd.clone();
    let copied_notice = t.t("dashboard.cmd_copied_notice").to_string();
    let vm_id = vm.id.clone();
    let vm_id_confirm = vm.id.clone();
    let confirming = app.confirm_delete_vm_id.as_deref() == Some(vm.id.as_str());
    let extra_args = tuning.extra_args.clone();
    let hover_bg = theme.surface_hover;
    let hover_fg = theme.text_primary;

    let quick_fixes: [(&str, &str, &[&str]); 4] = [
        (
            "rtc",
            "dashboard.adv_quick_rtc",
            &["-rtc", "base=localtime"],
        ),
        (
            "no-reboot",
            "dashboard.adv_quick_no_reboot",
            &["-no-reboot"],
        ),
        (
            "no-s3",
            "dashboard.adv_quick_no_s3",
            &["-global", "ICH9-LPC.disable_s3=1"],
        ),
        ("no-hpet", "dashboard.adv_quick_no_hpet", &["-no-hpet"]),
    ];

    div()
        .id("vm-advanced-scroll")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .p(px(24.0))
        .child(
            div()
                .max_w(px(760.0))
                .flex()
                .flex_col()
                .gap(px(20.0))
                .when(is_running, |el| {
                    el.child(banner(
                        t.t("dashboard.adv_tuning_running_locked").to_string(),
                        Tone::Warning,
                        "icons/alert-triangle.svg",
                        theme,
                    ))
                })
                .child(
                    // 1. Host CPU Detection & Compatibility Card
                    div()
                        .rounded(Tokens::RADIUS_MD)
                        .bg(theme.surface)
                        .border_1()
                        .border_color(if is_hybrid_host {
                            theme.accent
                        } else {
                            theme.border
                        })
                        .p(px(16.0))
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(12.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(icon("icons/cpu.svg", px(15.0), theme.accent))
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(theme.text_primary)
                                                .child(
                                                    t.t("dashboard.adv_cpu_card_title").to_string(),
                                                ),
                                        ),
                                )
                                .child(
                                    div()
                                        .px(px(8.0))
                                        .py(px(3.0))
                                        .rounded(px(999.0))
                                        .bg(if is_hybrid_host {
                                            theme.warning_subtle
                                        } else {
                                            theme.control_bg
                                        })
                                        .border_1()
                                        .border_color(if is_hybrid_host {
                                            theme.warning
                                        } else {
                                            theme.border
                                        })
                                        .text_size(px(10.5))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(if is_hybrid_host {
                                            theme.warning
                                        } else {
                                            theme.text_secondary
                                        })
                                        .child(if is_hybrid_host {
                                            t.t("dashboard.adv_cpu_hybrid_badge").to_string()
                                        } else {
                                            format!(
                                                "{}: {}",
                                                t.t("dashboard.adv_cpu_standard_badge"),
                                                host_badge
                                            )
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .child(host_cpu_name),
                        )
                        .child(
                            div()
                                .px(px(10.0))
                                .py(px(7.0))
                                .rounded(Tokens::RADIUS_SM)
                                .bg(theme.control_bg)
                                .border_1()
                                .border_color(theme.border_subtle)
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(theme.text_muted)
                                        .child(t.t("dashboard.adv_cpu_auto_summary").to_string()),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme.accent)
                                        .child(active_profile_summary),
                                ),
                        ),
                )
                .child(
                    // 2. Visual QEMU Parameters Studio Card
                    div()
                        .rounded(Tokens::RADIUS_MD)
                        .bg(theme.surface)
                        .border_1()
                        .border_color(theme.border)
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .child(
                            // Card header
                            div()
                                .px(px(16.0))
                                .py(px(12.0))
                                .border_b_1()
                                .border_color(theme.border_subtle)
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(12.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(icon("icons/sliders.svg", px(14.0), theme.accent))
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(theme.text_primary)
                                                .child(
                                                    t.t("dashboard.adv_tuning_title").to_string(),
                                                ),
                                        ),
                                )
                                .when(!is_running, |row| {
                                    row.child(button(
                                        "adv-reset-tuning",
                                        t.t("dashboard.adv_reset_tuning").to_string(),
                                        Some("icons/refresh-cw.svg"),
                                        ButtonVariant::Ghost,
                                        theme,
                                        on_app(cx, |this, cx| this.reset_vm_qemu_tuning(cx)),
                                    ))
                                }),
                        )
                        .child(
                            div()
                                .p(px(16.0))
                                .flex()
                                .flex_col()
                                .gap(px(16.0))
                                .child(
                                    // CPU Model selector
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(7.0))
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                .text_color(theme.text_secondary)
                                                .child(
                                                    t.t("dashboard.adv_cpu_model_label")
                                                        .to_string(),
                                                ),
                                        )
                                        .child(div().flex().flex_wrap().gap(px(6.0)).children(
                                            CpuModelPreset::ALL.into_iter().map(|preset| {
                                                segmented_option(
                                                    SharedString::from(format!(
                                                        "adv-cpu-{}",
                                                        preset.label()
                                                    )),
                                                    preset.label().to_string(),
                                                    tuning.cpu_model == preset,
                                                    theme,
                                                    on_app(cx, move |this, cx| {
                                                        if !is_running {
                                                            this.set_vm_cpu_model(preset, cx);
                                                        }
                                                    }),
                                                )
                                            }),
                                        ))
                                        .child(
                                            div()
                                                .text_size(px(11.0))
                                                .text_color(theme.text_muted)
                                                .child(
                                                    t.t("dashboard.adv_cpu_model_hint").to_string(),
                                                ),
                                        ),
                                )
                                .child(div().w_full().h(px(1.0)).bg(theme.border_subtle))
                                .child(
                                    // WHPX kernel-irqchip & Hyper-V enlightenments
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(12.0))
                                        .child(
                                            div()
                                                .flex()
                                                .flex_col()
                                                .gap(px(6.0))
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .text_color(theme.text_secondary)
                                                        .child(
                                                            t.t("dashboard.adv_whpx_irqchip_label")
                                                                .to_string(),
                                                        ),
                                                )
                                                .child(
                                                    div().flex().flex_wrap().gap(px(6.0)).children(
                                                        [
                                                            (
                                                                WhpxIrqchipMode::Auto,
                                                                "dashboard.adv_whpx_auto",
                                                            ),
                                                            (
                                                                WhpxIrqchipMode::Off,
                                                                "dashboard.adv_whpx_off",
                                                            ),
                                                            (
                                                                WhpxIrqchipMode::On,
                                                                "dashboard.adv_whpx_on",
                                                            ),
                                                        ]
                                                        .into_iter()
                                                        .map(|(mode, key)| {
                                                            segmented_option(
                                                                SharedString::from(format!(
                                                                    "adv-irqchip-{key}"
                                                                )),
                                                                t.t(key).to_string(),
                                                                tuning.whpx_irqchip == mode,
                                                                theme,
                                                                on_app(cx, move |this, cx| {
                                                                    if !is_running {
                                                                        this.set_vm_whpx_irqchip(
                                                                            mode, cx,
                                                                        );
                                                                    }
                                                                }),
                                                            )
                                                        }),
                                                    ),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .gap(px(12.0))
                                                .px(px(12.0))
                                                .py(px(10.0))
                                                .rounded(Tokens::RADIUS_SM)
                                                .bg(theme.control_bg)
                                                .border_1()
                                                .border_color(if tuning.hyperv_enlightenments {
                                                    theme.accent
                                                } else {
                                                    theme.border_subtle
                                                })
                                                .child(
                                                    div()
                                                        .flex()
                                                        .flex_col()
                                                        .gap(px(2.0))
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .font_weight(
                                                                    gpui::FontWeight::MEDIUM,
                                                                )
                                                                .text_color(theme.text_primary)
                                                                .child(
                                                                    t.t("dashboard.adv_hyperv_label")
                                                                        .to_string(),
                                                                ),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_size(px(11.0))
                                                                .text_color(
                                                                    if tuning.hyperv_enlightenments
                                                                    {
                                                                        theme.accent
                                                                    } else {
                                                                        theme.text_muted
                                                                    },
                                                                )
                                                                .child(
                                                                    if tuning.hyperv_enlightenments
                                                                    {
                                                                        t.t("dashboard.adv_hyperv_on")
                                                                            .to_string()
                                                                    } else {
                                                                        t.t("dashboard.adv_hyperv_off")
                                                                            .to_string()
                                                                    },
                                                                ),
                                                        ),
                                                )
                                                .child(segmented_option(
                                                    "adv-toggle-hyperv",
                                                    if tuning.hyperv_enlightenments {
                                                        "ON"
                                                    } else {
                                                        "OFF"
                                                    },
                                                    tuning.hyperv_enlightenments,
                                                    theme,
                                                    on_app(cx, move |this, cx| {
                                                        if !is_running {
                                                            this.toggle_vm_hyperv(cx);
                                                        }
                                                    }),
                                                )),
                                        ),
                                )
                                .child(div().w_full().h(px(1.0)).bg(theme.border_subtle))
                                .child(
                                    // Extra QEMU arguments: visual chips + 1-click quick fixes + input
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(10.0))
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                .text_color(theme.text_secondary)
                                                .child(
                                                    t.t("dashboard.adv_extra_args_label")
                                                        .to_string(),
                                                ),
                                        )
                                        .child(if extra_args.is_empty() {
                                            div()
                                                .px(px(12.0))
                                                .py(px(10.0))
                                                .rounded(Tokens::RADIUS_SM)
                                                .bg(theme.control_bg)
                                                .border_1()
                                                .border_color(theme.border_subtle)
                                                .text_xs()
                                                .text_color(theme.text_muted)
                                                .child(
                                                    t.t("dashboard.adv_extra_args_empty")
                                                        .to_string(),
                                                )
                                                .into_any_element()
                                        } else {
                                            div()
                                                .p(px(10.0))
                                                .rounded(Tokens::RADIUS_SM)
                                                .bg(theme.control_bg)
                                                .border_1()
                                                .border_color(theme.border_subtle)
                                                .flex()
                                                .flex_wrap()
                                                .gap(px(6.0))
                                                .children(extra_args.iter().enumerate().map(
                                                    |(idx, arg)| {
                                                        let is_flag = arg.starts_with('-');
                                                        div()
                                                            .id(SharedString::from(format!(
                                                                "adv-arg-chip-{idx}"
                                                            )))
                                                            .px(px(9.0))
                                                            .py(px(4.0))
                                                            .rounded(px(999.0))
                                                            .bg(theme.surface_elevated)
                                                            .border_1()
                                                            .border_color(if is_flag {
                                                                theme.accent
                                                            } else {
                                                                theme.border_strong
                                                            })
                                                            .flex()
                                                            .items_center()
                                                            .gap(px(6.0))
                                                            .child(
                                                                div()
                                                                    .text_size(px(11.0))
                                                                    .font_weight(if is_flag {
                                                                        gpui::FontWeight::SEMIBOLD
                                                                    } else {
                                                                        gpui::FontWeight::NORMAL
                                                                    })
                                                                    .text_color(if is_flag {
                                                                        theme.accent
                                                                    } else {
                                                                        theme.text_primary
                                                                    })
                                                                    .child(arg.clone()),
                                                            )
                                                            .when(!is_running, |chip| {
                                                                chip.cursor_pointer()
                                                                    .hover(move |s| s.bg(hover_bg))
                                                                    .child(
                                                                        div()
                                                                            .text_size(px(11.0))
                                                                            .text_color(
                                                                                theme.text_muted,
                                                                            )
                                                                            .child("×"),
                                                                    )
                                                                    .on_click(cx.listener(
                                                                        move |this, _, _, cx| {
                                                                            this.remove_vm_extra_qemu_arg(
                                                                                idx, cx,
                                                                            );
                                                                        },
                                                                    ))
                                                            })
                                                    },
                                                ))
                                                .into_any_element()
                                        })
                                        .when(!is_running, |col| {
                                            col.child(
                                                // Quick-fix diagnostic chips
                                                div()
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(6.0))
                                                    .child(
                                                        div()
                                                            .text_size(px(11.0))
                                                            .text_color(theme.text_muted)
                                                            .child(
                                                                t.t("dashboard.adv_quick_fixes_label")
                                                                    .to_string(),
                                                            ),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .flex_wrap()
                                                            .gap(px(6.0))
                                                            .children(quick_fixes.into_iter().map(
                                                                |(id_slug, key, tokens)| {
                                                                    let active = has_flag_sequence(
                                                                        &extra_args,
                                                                        tokens,
                                                                    );
                                                                    let owned_tokens: Vec<String> =
                                                                        tokens
                                                                            .iter()
                                                                            .map(|s| {
                                                                                (*s).to_string()
                                                                            })
                                                                            .collect();
                                                                    div()
                                                                        .id(SharedString::from(
                                                                            format!(
                                                                                "adv-quick-{id_slug}"
                                                                            ),
                                                                        ))
                                                                        .px(px(10.0))
                                                                        .py(px(5.0))
                                                                        .rounded(Tokens::RADIUS_SM)
                                                                        .bg(if active {
                                                                            theme.accent_subtle
                                                                        } else {
                                                                            theme.control_bg
                                                                        })
                                                                        .border_1()
                                                                        .border_color(if active {
                                                                            theme.accent
                                                                        } else {
                                                                            theme.border
                                                                        })
                                                                        .text_size(px(11.0))
                                                                        .font_weight(if active {
                                                                            gpui::FontWeight::SEMIBOLD
                                                                        } else {
                                                                            gpui::FontWeight::MEDIUM
                                                                        })
                                                                        .text_color(if active {
                                                                            theme.accent
                                                                        } else {
                                                                            theme.text_secondary
                                                                        })
                                                                        .cursor_pointer()
                                                                        .hover(move |s| {
                                                                            s.bg(hover_bg)
                                                                                .text_color(
                                                                                    hover_fg,
                                                                                )
                                                                        })
                                                                        .child(format!(
                                                                            "{} {}",
                                                                            if active {
                                                                                "✓"
                                                                            } else {
                                                                                "+"
                                                                            },
                                                                            t.t(key)
                                                                        ))
                                                                        .on_click(cx.listener(
                                                                            move |this, _, _, cx| {
                                                                                this.toggle_quick_qemu_flag(
                                                                                    owned_tokens
                                                                                        .clone(),
                                                                                    cx,
                                                                                );
                                                                            },
                                                                        ))
                                                                },
                                                            )),
                                                    ),
                                            )
                                            .child(
                                                // Inline add custom argument bar
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(8.0))
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .child(app.qemu_arg_input.clone()),
                                                    )
                                                    .child(button(
                                                        "adv-add-qemu-arg",
                                                        t.t("dashboard.adv_extra_args_add")
                                                            .to_string(),
                                                        Some("icons/plus.svg"),
                                                        ButtonVariant::Primary,
                                                        theme,
                                                        on_app(cx, |this, cx| {
                                                            this.add_vm_extra_qemu_args_from_input(
                                                                cx,
                                                            );
                                                        }),
                                                    )),
                                            )
                                        }),
                                ),
                        ),
                )
                .child(
                    // 3. Resulting QEMU Command Preview
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(inspector_section_header(
                            t.t("dashboard.view_command").to_string(),
                            theme,
                        ))
                        .child(
                            div()
                                .p(px(14.0))
                                .rounded(Tokens::RADIUS_MD)
                                .bg(theme.terminal_bg)
                                .border_1()
                                .border_color(theme.border)
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .child(cmd),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(theme.text_muted)
                                .child(t.t("compat.qmp_dynamic_note").to_string()),
                        )
                        .child(div().flex().child(button(
                            "adv-copy-cmd",
                            t.t("dashboard.action_copy").to_string(),
                            Some("icons/copy.svg"),
                            ButtonVariant::Secondary,
                            theme,
                            on_app(cx, move |this, cx| {
                                this.copy_to_clipboard(
                                    cmd_copy.clone(),
                                    copied_notice.clone(),
                                    false,
                                    cx,
                                );
                            }),
                        ))),
                )
                .when(app.saved_settings.advanced_mode, |el| {
                    el.child(render_decision_trace_panel(
                        &resolution,
                        app.show_decision_trace,
                        theme,
                        t,
                        cx,
                    ))
                })
                .child(
                    // 4. Clone VM
                    div()
                        .pt(px(12.0))
                        .border_t_1()
                        .border_color(theme.border)
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(inspector_section_header(
                            t.t("dashboard.section_clone_vm").to_string(),
                            theme,
                        ))
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .child(t.t("dashboard.clone_vm_desc").to_string()),
                        )
                        .when(is_running, |el| {
                            el.child(banner(
                                t.t("dashboard.clone_vm_running_warning").to_string(),
                                Tone::Warning,
                                "icons/alert-triangle.svg",
                                theme,
                            ))
                        })
                        .when(!is_running, |el| {
                            el.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .child(app.clone_vm_name_input.clone()),
                                    )
                                    .child(button(
                                        "adv-clone-vm",
                                        t.t("dashboard.action_clone_vm").to_string(),
                                        Some("icons/plus-square.svg"),
                                        ButtonVariant::Secondary,
                                        theme,
                                        on_app(cx, |this, cx| {
                                            this.clone_selected_vm(cx);
                                        }),
                                    )),
                            )
                        }),
                )
                .child(
                    // 5. Danger Zone
                    div()
                        .pt(px(12.0))
                        .border_t_1()
                        .border_color(theme.border)
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(inspector_section_header(
                            t.t("dashboard.danger_zone").to_string(),
                            theme,
                        ))
                        .child(if confirming {
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(button(
                                    "adv-confirm-delete",
                                    t.t("dashboard.action_confirm_delete").to_string(),
                                    Some("icons/trash.svg"),
                                    ButtonVariant::Danger,
                                    theme,
                                    on_app(cx, move |this, cx| {
                                        this.confirm_delete_vm(vm_id_confirm.clone(), cx);
                                    }),
                                ))
                                .child(button(
                                    "adv-cancel-delete",
                                    t.t("dashboard.action_cancel").to_string(),
                                    None,
                                    ButtonVariant::Secondary,
                                    theme,
                                    on_app(cx, |this, cx| this.cancel_delete_vm(cx)),
                                ))
                        } else {
                            div().flex().child(button(
                                "adv-request-delete",
                                t.t("dashboard.action_delete_vm").to_string(),
                                Some("icons/trash.svg"),
                                ButtonVariant::Danger,
                                theme,
                                on_app(cx, move |this, cx| {
                                    this.request_delete_vm(vm_id.clone(), cx);
                                }),
                            ))
                        }),
                ),
        )
}
