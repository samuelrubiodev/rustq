use gpui::{Context, FontWeight, IntoElement, SharedString, div, prelude::*, px};
use rustq_compat::{CpuTopology, CpuVendor};
use rustq_core::{
    AcceleratorKind, Architecture, CpuModelPreset, GuestOsProfile, VmSpec, WhpxIrqchipMode,
};

use crate::app::RustQApp;
use crate::compat_ui::render_decision_trace_panel;
use crate::components::{
    ButtonVariant, TagTone, Tone, banner, compact_button, dropdown_option, dropdown_trigger, icon,
    on_app, section_kicker, seg_inline, seg_inline_option, settings_list, settings_row,
    settings_row_vertical, tactile_switch, tag,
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

fn is_windows_guest(vm: &VmSpec) -> bool {
    matches!(
        vm.guest_os,
        GuestOsProfile::Windows11 | GuestOsProfile::Windows10
    )
}

/// Renders the Advanced tab with a compact neutral host CPU strip, a unified SettingsList
/// (CPU dropdown, WHPX irqchip segmented control, Hyper-V tactile switch, extra QEMU args
/// with quick-fix chips), collapsible QEMU command preview, VM cloning, and danger zone.
pub fn render_advanced_tab(
    app: &RustQApp,
    vm: &VmSpec,
    is_running: bool,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let tuning = &vm.qemu_tuning;
    let is_windows = is_windows_guest(vm);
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

    let show_irqchip_row = cfg!(target_os = "windows")
        || plan.accelerator == AcceleratorKind::Whpx
        || tuning.whpx_irqchip != WhpxIrqchipMode::Auto;

    let has_manual_overrides = tuning.cpu_model != CpuModelPreset::Auto
        || tuning.whpx_irqchip != WhpxIrqchipMode::Auto
        || !tuning.extra_args.is_empty();

    let cpu_dropdown_label = if tuning.cpu_model == CpuModelPreset::Auto {
        format!("Auto ({})", plan.cpu.model)
    } else {
        tuning.cpu_model.label().to_string()
    };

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
        .w_full()
        .when(app.advanced_stage_collapsed, |el| {
            el.max_w(Tokens::CONTENT_MAX_W)
        })
        .p(Tokens::GAP_XS)
        .pb(Tokens::PAGE_PAD_Y)
        .flex()
        .flex_col()
        .gap(Tokens::GAP_LG)
        .when(is_running, |el| {
            el.child(banner(
                t.t("dashboard.adv_tuning_running_locked").to_string(),
                Tone::Warning,
                "icons/alert-triangle.svg",
                theme,
            ))
        })
        // 1. Neutral 1-line Host CPU Strip (no orange border)
        .child(
            div()
                .w_full()
                .px(px(14.0))
                .py(px(10.0))
                .rounded(Tokens::RADIUS_LG)
                .bg(theme.sidebar_bg)
                .border_1()
                .border_color(theme.border)
                .flex()
                .items_center()
                .justify_between()
                .gap(Tokens::GAP_MD)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(Tokens::GAP_SM)
                        .flex_1()
                        .min_w_0()
                        .child(icon("icons/cpu.svg", px(14.0), theme.text_secondary))
                        .child(
                            div()
                                .text_size(Tokens::TEXT_SM)
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.text_primary)
                                .min_w_0()
                                .truncate()
                                .child(host_cpu_name),
                        )
                        .child(if is_hybrid_host {
                            tag(
                                t.t("dashboard.adv_cpu_hybrid_badge").to_string(),
                                TagTone::Warning,
                                theme,
                            )
                        } else {
                            tag(host_badge.to_string(), TagTone::Neutral, theme)
                        })
                        .child(
                            div()
                                .text_size(Tokens::TEXT_XS)
                                .text_color(theme.text_muted)
                                .min_w_0()
                                .truncate()
                                .child(format!(
                                    "{}: {active_profile_summary}",
                                    t.t("ui.adv_host_auto_profile")
                                )),
                        ),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .when(!has_manual_overrides || is_running, |el| el.opacity(0.55))
                        .child(compact_button(
                            "adv-reset-tuning",
                            t.t("ui.adv_reset_recommended").to_string(),
                            Some("icons/refresh-cw.svg"),
                            if has_manual_overrides && !is_running {
                                ButtonVariant::SoftAccent
                            } else {
                                ButtonVariant::Secondary
                            },
                            theme,
                            on_app(cx, move |this, cx| {
                                if !is_running {
                                    this.reset_vm_qemu_tuning(cx);
                                }
                            }),
                        )),
                ),
        )
        // 2. Unified SettingsList (4 rows)
        .child(
            settings_list(theme)
                // Row 1: -cpu compact dropdown + inline option list
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(settings_row(
                            t.t("ui.adv_cpu_title").to_string(),
                            t.t("ui.adv_cpu_desc").to_string(),
                            dropdown_trigger(
                                "adv-cpu-dropdown",
                                cpu_dropdown_label,
                                app.adv_cpu_dropdown_open,
                                is_running,
                                theme,
                                on_app(cx, move |this, cx| {
                                    if !is_running {
                                        this.toggle_adv_cpu_dropdown(cx);
                                    }
                                }),
                            ),
                            false,
                            theme,
                        ))
                        .when(app.adv_cpu_dropdown_open && !is_running, |col| {
                            col.child(
                                div()
                                    .px(px(14.0))
                                    .py(px(8.0))
                                    .bg(theme.control_bg)
                                    .border_b_1()
                                    .border_color(theme.border_subtle)
                                    .flex()
                                    .flex_col()
                                    .gap(Tokens::GAP_2XS)
                                    .children(CpuModelPreset::ALL.into_iter().map(|preset| {
                                        let label = if preset == CpuModelPreset::Auto {
                                            format!("Auto ({})", plan.cpu.model)
                                        } else {
                                            preset.label().to_string()
                                        };
                                        let detail = match preset {
                                            CpuModelPreset::Auto => {
                                                t.t("ui.adv_host_auto_profile").to_string()
                                            }
                                            CpuModelPreset::Westmere => {
                                                "SSE4.2 · POPCNT · AES-NI".to_string()
                                            }
                                            CpuModelPreset::SkylakeClient => {
                                                "x86_64 modern".to_string()
                                            }
                                            CpuModelPreset::Haswell => {
                                                "WHPX / AMD / Intel".to_string()
                                            }
                                            CpuModelPreset::Nehalem => "Legacy".to_string(),
                                            CpuModelPreset::Max => "Accelerator max".to_string(),
                                            CpuModelPreset::Host => {
                                                "Passthrough (KVM/HVF)".to_string()
                                            }
                                            CpuModelPreset::Qemu64 => "Generic x86_64".to_string(),
                                        };
                                        dropdown_option(
                                            SharedString::from(format!(
                                                "adv-cpu-{}",
                                                preset.label()
                                            )),
                                            label,
                                            detail,
                                            tuning.cpu_model == preset,
                                            theme,
                                            on_app(cx, move |this, cx| {
                                                this.set_vm_cpu_model(preset, cx);
                                                this.toggle_adv_cpu_dropdown(cx);
                                            }),
                                        )
                                    })),
                            )
                        }),
                )
                // Row 2: WHPX kernel-irqchip segmented control
                .when(show_irqchip_row, |list| {
                    list.child(settings_row(
                        t.t("ui.adv_irqchip_title").to_string(),
                        t.t("ui.adv_irqchip_desc").to_string(),
                        seg_inline(theme).children(
                            [
                                (WhpxIrqchipMode::Auto, "ui.adv_irqchip_auto"),
                                (WhpxIrqchipMode::Off, "ui.adv_irqchip_off"),
                                (WhpxIrqchipMode::On, "ui.adv_irqchip_on"),
                            ]
                            .into_iter()
                            .map(|(mode, key)| {
                                seg_inline_option(
                                    SharedString::from(format!("adv-irqchip-{key}")),
                                    t.t(key).to_string(),
                                    tuning.whpx_irqchip == mode,
                                    theme,
                                    on_app(cx, move |this, cx| {
                                        if !is_running {
                                            this.set_vm_whpx_irqchip(mode, cx);
                                        }
                                    }),
                                )
                            }),
                        ),
                        false,
                        theme,
                    ))
                })
                // Row 3: Hyper-V enlightenments with contextual tag + standard tactile_switch
                .child(
                    div()
                        .when(!is_windows, |el| el.opacity(0.62))
                        .child(settings_row(
                            t.t("ui.adv_hyperv_title").to_string(),
                            t.t("ui.adv_hyperv_desc").to_string(),
                            div()
                                .flex()
                                .items_center()
                                .gap(Tokens::GAP_MD)
                                .child(if is_windows {
                                    tag(
                                        t.t("ui.adv_hyperv_recommended").to_string(),
                                        TagTone::Neutral,
                                        theme,
                                    )
                                } else {
                                    tag(
                                        t.t("ui.adv_hyperv_windows_only").to_string(),
                                        TagTone::Neutral,
                                        theme,
                                    )
                                })
                                .child(tactile_switch(
                                    "adv-toggle-hyperv",
                                    tuning.hyperv_enlightenments,
                                    is_running || !is_windows,
                                    theme,
                                    on_app(cx, move |this, cx| {
                                        if !is_running && is_windows {
                                            this.toggle_vm_hyperv(cx);
                                        }
                                    }),
                                )),
                            false,
                            theme,
                        )),
                )
                // Row 4: Extra QEMU arguments (vertical) + quick-fix chips
                .child(settings_row_vertical(
                    t.t("ui.adv_extra_args_title").to_string(),
                    t.t("ui.adv_extra_args_desc").to_string(),
                    None,
                    div()
                        .flex()
                        .flex_col()
                        .gap(Tokens::GAP_MD)
                        .when(!extra_args.is_empty(), |col| {
                            col.child(div().flex().flex_wrap().gap(Tokens::GAP_SM).children(
                                extra_args.iter().enumerate().map(|(idx, arg)| {
                                    let arg_text = arg.clone();
                                    div()
                                        .id(SharedString::from(format!("adv-extra-arg-{idx}")))
                                        .px(px(8.0))
                                        .py(px(3.0))
                                        .rounded(Tokens::RADIUS_SM)
                                        .bg(theme.surface)
                                        .border_1()
                                        .border_color(theme.border)
                                        .flex()
                                        .items_center()
                                        .gap(Tokens::GAP_XS)
                                        .text_size(Tokens::TEXT_XS)
                                        .text_color(theme.text_primary)
                                        .when(!is_running, |el| {
                                            el.cursor_pointer().hover(move |s| s.bg(hover_bg))
                                        })
                                        .child(arg_text)
                                        .when(!is_running, |el| {
                                            el.child(icon(
                                                "icons/x.svg",
                                                px(10.0),
                                                theme.text_muted,
                                            ))
                                            .on_click(
                                                cx.listener(move |this, _, _, cx| {
                                                    this.remove_vm_extra_qemu_arg(idx, cx);
                                                }),
                                            )
                                        })
                                }),
                            ))
                        })
                        .when(!is_running, |col| {
                            col.child(div().flex().flex_wrap().gap(Tokens::GAP_SM).children(
                                quick_fixes.into_iter().map(|(id_slug, key, tokens)| {
                                    let active = has_flag_sequence(&extra_args, tokens);
                                    let owned_tokens: Vec<String> =
                                        tokens.iter().map(|s| (*s).to_string()).collect();
                                    div()
                                        .id(SharedString::from(format!("adv-quick-{id_slug}")))
                                        .px(px(9.0))
                                        .py(px(4.0))
                                        .rounded(Tokens::RADIUS_SM)
                                        .bg(if active {
                                            theme.accent_subtle
                                        } else {
                                            theme.control_bg
                                        })
                                        .border_1()
                                        .border_color(if active {
                                            theme.accent_border
                                        } else {
                                            theme.border
                                        })
                                        .text_size(Tokens::TEXT_XS)
                                        .font_weight(if active {
                                            FontWeight::SEMIBOLD
                                        } else {
                                            FontWeight::MEDIUM
                                        })
                                        .text_color(if active {
                                            theme.accent
                                        } else {
                                            theme.text_secondary
                                        })
                                        .flex()
                                        .items_center()
                                        .gap(Tokens::GAP_XS)
                                        .cursor_pointer()
                                        .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
                                        .child(icon(
                                            if active {
                                                "icons/check.svg"
                                            } else {
                                                "icons/plus.svg"
                                            },
                                            px(11.0),
                                            if active {
                                                theme.accent
                                            } else {
                                                theme.text_secondary
                                            },
                                        ))
                                        .child(t.t(key).to_string())
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.toggle_quick_qemu_flag(owned_tokens.clone(), cx);
                                        }))
                                }),
                            ))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(Tokens::GAP_SM)
                                    .child(
                                        div().flex_1().min_w_0().child(app.qemu_arg_input.clone()),
                                    )
                                    .child(compact_button(
                                        "adv-add-qemu-arg",
                                        t.t("dashboard.adv_extra_args_add").to_string(),
                                        Some("icons/plus.svg"),
                                        ButtonVariant::Secondary,
                                        theme,
                                        on_app(cx, |this, cx| {
                                            this.add_vm_extra_qemu_args_from_input(cx);
                                        }),
                                    )),
                            )
                        }),
                    true,
                    theme,
                )),
        )
        // 3. Collapsible Resulting QEMU Command card (zero QMP jargon)
        .child(
            div()
                .w_full()
                .rounded(Tokens::RADIUS_LG)
                .bg(theme.sidebar_bg)
                .border_1()
                .border_color(theme.border)
                .flex()
                .flex_col()
                .child(
                    div()
                        .id("adv-toggle-cmd-row")
                        .px(px(14.0))
                        .py(px(10.0))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(Tokens::GAP_MD)
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover_bg))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(Tokens::GAP_SM)
                                .child(icon(
                                    if app.show_vm_command {
                                        "icons/chevron-down.svg"
                                    } else {
                                        "icons/chevron-right.svg"
                                    },
                                    px(13.0),
                                    theme.text_muted,
                                ))
                                .child(
                                    div()
                                        .text_size(Tokens::TEXT_SM)
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(theme.text_primary)
                                        .child(t.t("ui.adv_cmd_title").to_string()),
                                ),
                        )
                        .child(compact_button(
                            "adv-copy-cmd",
                            t.t("ui.adv_copy").to_string(),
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
                        ))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_vm_command(cx);
                        })),
                )
                .when(app.show_vm_command, |card| {
                    card.child(
                        div()
                            .px(px(14.0))
                            .py(px(12.0))
                            .bg(theme.terminal_bg)
                            .border_t_1()
                            .border_color(theme.border_subtle)
                            .text_size(Tokens::TEXT_XS)
                            .text_color(theme.terminal_fg)
                            .child(cmd),
                    )
                }),
        )
        .when(
            app.saved_settings.advanced_mode && app.show_decision_trace,
            |el| {
                el.child(render_decision_trace_panel(
                    &resolution,
                    app.show_decision_trace,
                    theme,
                    t,
                    cx,
                ))
            },
        )
        // 4. Clone VM & Danger Zone in clean SettingsList
        .child(
            div()
                .flex()
                .flex_col()
                .gap(Tokens::GAP_SM)
                .child(section_kicker(
                    t.t("ui.maintenance_kicker").to_string(),
                    theme,
                ))
                .child(
                    settings_list(theme)
                        .child(settings_row(
                            t.t("dashboard.clone_vm_title").to_string(),
                            t.t("dashboard.clone_vm_desc").to_string(),
                            if is_running {
                                tag(
                                    t.t("dashboard.status_running").to_string(),
                                    TagTone::Warning,
                                    theme,
                                )
                                .into_any_element()
                            } else {
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(Tokens::GAP_SM)
                                    .child(
                                        div().w(px(180.0)).child(app.clone_vm_name_input.clone()),
                                    )
                                    .child(compact_button(
                                        "adv-clone-vm",
                                        t.t("dashboard.action_clone_vm").to_string(),
                                        Some("icons/plus-square.svg"),
                                        ButtonVariant::Secondary,
                                        theme,
                                        on_app(cx, |this, cx| {
                                            this.clone_selected_vm(cx);
                                        }),
                                    ))
                                    .into_any_element()
                            },
                            false,
                            theme,
                        ))
                        .child(settings_row(
                            t.t("dashboard.delete_vm").to_string(),
                            t.t("dashboard.delete_vm_hint").to_string(),
                            if confirming {
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(Tokens::GAP_SM)
                                    .child(compact_button(
                                        "adv-del-confirm",
                                        t.t("dashboard.confirm_delete").to_string(),
                                        Some("icons/trash.svg"),
                                        ButtonVariant::Danger,
                                        theme,
                                        on_app(cx, move |this, cx| {
                                            this.confirm_delete_vm(vm_id_confirm.clone(), cx);
                                        }),
                                    ))
                                    .child(compact_button(
                                        "adv-del-cancel",
                                        t.t("ui.adv_cancel").to_string(),
                                        None,
                                        ButtonVariant::Ghost,
                                        theme,
                                        on_app(cx, |this, cx| this.cancel_delete_vm(cx)),
                                    ))
                                    .into_any_element()
                            } else {
                                compact_button(
                                    "adv-del-request",
                                    t.t("dashboard.delete_vm").to_string(),
                                    Some("icons/trash.svg"),
                                    ButtonVariant::DangerGhost,
                                    theme,
                                    on_app(cx, move |this, cx| {
                                        this.request_delete_vm(vm_id.clone(), cx);
                                    }),
                                )
                                .into_any_element()
                            },
                            true,
                            theme,
                        )),
                ),
        )
}
