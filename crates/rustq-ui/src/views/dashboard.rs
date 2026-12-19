use gpui::{Context, IntoElement, SharedString, div, prelude::*, px};
use rustq_compat::{AuxMediaPlan, DetectedIsoOs};
use rustq_core::{
    AcceleratorKind, Architecture, AssistMediaPolicy, BootOrder, FirmwareMode, GuestOsProfile,
    QemuDetectionReport, Resolution, TpmModel, VmSpec, format_bytes_human,
};

use crate::app::{EngineScanState, RustQApp, VmDetailTab};
use crate::compat_ui::{
    render_decision_trace_panel, render_diagnosis_and_recovery_card, render_os_summary_row,
    render_preflight_banner, short_os_label, tpm_probe_badge,
};
use crate::components::{
    ButtonVariant, Tone, badge, banner, button, command_preview_row, honest_bar, icon,
    numeric_stepper, on_app, preference_group, property_row, property_row_mono, section_header,
    segmented_control, segmented_option, status_dot, step_slider,
};
use crate::theme::{ThemePalette, Tokens, mono_font_family};
use crate::views::NavRoute;
use crate::views::advanced::render_advanced_tab;
use crate::views::network_logs::{render_logs_tab, render_network_tab};
use crate::views::storage_snapshots::{render_snapshots_tab, render_storage_tab};

fn arch_label(arch: Architecture) -> &'static str {
    match arch {
        Architecture::X86_64 => "x86_64",
        Architecture::Aarch64 => "aarch64",
    }
}

fn accelerator_display(accel: AcceleratorKind, host_accels: &[AcceleratorKind]) -> String {
    match accel {
        AcceleratorKind::Auto => {
            let resolved = accel.resolve(host_accels);
            format!(
                "{} (auto)",
                resolved.qemu_flag().unwrap_or("tcg").to_uppercase()
            )
        }
        other => other.qemu_flag().unwrap_or("tcg").to_uppercase(),
    }
}

fn boot_order_label(order: BootOrder, t: &crate::i18n::Translator) -> String {
    match order {
        BootOrder::DiskThenIso => t.t("dashboard.boot_disk_iso").to_string(),
        BootOrder::IsoThenDisk => t.t("dashboard.boot_iso_disk").to_string(),
        BootOrder::BootMenu => t.t("dashboard.boot_menu").to_string(),
    }
}

fn notice_icon(tone: Tone) -> &'static str {
    match tone {
        Tone::Danger => "icons/alert-circle.svg",
        Tone::Warning => "icons/alert-triangle.svg",
        Tone::Info | Tone::Neutral | Tone::Accent => "icons/info.svg",
        Tone::Success => "icons/check-circle.svg",
    }
}

/// Minimalist native empty state when no virtual machines exist or none is selected.
fn render_empty_workspace(
    app: &RustQApp,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let (qemu_tone, qemu_text, qemu_missing) = match &app.engine_state {
        EngineScanState::Scanning => (Tone::Info, t.t("app.engine_scanning").to_string(), false),
        EngineScanState::Completed(QemuDetectionReport::Found(inst)) => (
            Tone::Success,
            format!("QEMU {}", inst.version.trim_start_matches("QEMU ")),
            false,
        ),
        EngineScanState::Completed(QemuDetectionReport::Missing { .. }) => {
            (Tone::Warning, t.t("app.engine_missing").to_string(), true)
        }
    };

    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .p(px(32.0))
        .child(
            div()
                .max_w(px(420.0))
                .w_full()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(14.0))
                .child(
                    div()
                        .size(px(40.0))
                        .rounded(Tokens::RADIUS_LG)
                        .bg(theme.surface)
                        .border_1()
                        .border_color(theme.border)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon("icons/monitor.svg", px(18.0), theme.text_muted)),
                )
                .child(
                    div()
                        .text_base()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child(t.t("dashboard.empty_title").to_string()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .text_center()
                        .child(t.t("dashboard.empty_body").to_string()),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .px(px(10.0))
                        .py(px(5.0))
                        .rounded(Tokens::RADIUS_MD)
                        .bg(theme.surface)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .child(status_dot(qemu_tone, px(6.0), theme))
                        .child(
                            div()
                                .font_family(mono_font_family())
                                .text_size(px(11.0))
                                .text_color(theme.text_secondary)
                                .child(qemu_text),
                        )
                        .when(qemu_missing, |el| {
                            el.child(button(
                                "empty-open-downloads",
                                t.t("nav.downloads").to_string(),
                                None,
                                ButtonVariant::Ghost,
                                theme,
                                on_app(cx, |this, cx| this.navigate(NavRoute::Downloads, cx)),
                            ))
                        }),
                )
                .child(div().pt(px(4.0)).child(button(
                    "empty-create-vm",
                    t.t("dashboard.action_new_vm").to_string(),
                    Some("icons/plus.svg"),
                    ButtonVariant::Primary,
                    theme,
                    on_app(cx, |this, cx| this.navigate(NavRoute::CreateVm, cx)),
                ))),
        )
}

/// Rebuilt Overview tab: inline preflight/diagnostics, compact horizontal Boot & Media strip,
/// 2-column structured technical property sheet, honest disk usage bar, and Advanced CLI/trace.
fn render_general_tab(
    app: &RustQApp,
    vm: &VmSpec,
    is_running: bool,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let advanced_mode = app.saved_settings.advanced_mode;
    let resolution = app.resolve_compat(vm);
    let iso_facts = vm.iso_path.as_deref().and_then(|p| app.cached_iso_facts(p));
    let is_probing = app.is_probing_qemu(vm.architecture);
    let preflight_expanded = app.expanded_preflight_details.contains(&vm.id);
    let iso_expanded = app.expanded_iso_details.contains(&vm.id);
    let has_diagnostics = !resolution.diagnostics.is_empty() || is_probing;

    let iso_label = vm
        .iso_path
        .as_ref()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .map(str::to_string);

    let ram_gib = (vm.memory_mib / 1024).max(1);
    let accel_text = accelerator_display(vm.accelerator, &app.capabilities.available_accelerators);
    let display_text = format!(
        "{}×{}",
        vm.guest_resolution.width, vm.guest_resolution.height
    );
    let network_text = format!("{:?} / {}", vm.network.mode, vm.network.model.qemu_device());
    let firmware_text = match vm.firmware {
        FirmwareMode::Uefi => "UEFI (OVMF)",
        FirmwareMode::Bios => "BIOS",
    };

    let (virtual_text, actual_text, disk_ratio, disk_format_text) = if let Some(info) =
        &app.selected_disk_info
    {
        let ratio = if info.virtual_size_bytes > 0 {
            Some((info.actual_size_bytes as f32 / info.virtual_size_bytes as f32).clamp(0.0, 1.0))
        } else {
            None
        };
        (
            format_bytes_human(info.virtual_size_bytes),
            format_bytes_human(info.actual_size_bytes),
            ratio,
            info.format.clone(),
        )
    } else {
        (
            format!("{} GiB", vm.disk_size_gib),
            "—".to_string(),
            None,
            vm.disk_format.as_str().to_string(),
        )
    };

    let cmd_preview = if advanced_mode && app.show_vm_command {
        Some(app.preview_command(vm))
    } else {
        None
    };

    let vm_id_for_align = Some(vm.id.clone());

    div()
        .id("vm-general-scroll")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .px(px(28.0))
        .py(px(20.0))
        .child(
            div()
                .max_w(px(1080.0))
                .w_full()
                .flex()
                .flex_col()
                .gap(px(20.0))
                .when(has_diagnostics, |el| {
                    el.child(render_preflight_banner(
                        "dash-preflight",
                        &resolution,
                        iso_facts,
                        Some(vm.id.clone()),
                        is_probing,
                        preflight_expanded,
                        theme,
                        t,
                        cx,
                    ))
                })
                .when(
                    app.vm_diagnoses.contains_key(&vm.id)
                        || app.vm_recovery_sessions.contains_key(&vm.id)
                        || app
                            .active_recovery_trial
                            .as_ref()
                            .is_some_and(|trial| trial.vm_id == vm.id),
                    |el| {
                        el.child(render_diagnosis_and_recovery_card(
                            "dash-diag",
                            &vm.id,
                            app.vm_diagnoses.get(&vm.id),
                            app.vm_recovery_sessions.get(&vm.id),
                            app.active_recovery_trial.as_ref(),
                            advanced_mode,
                            theme,
                            t,
                            cx,
                        ))
                    },
                )
                .child(
                    // Compact horizontal Boot & Media strip (replaces hero card + nested box)
                    div()
                        .w_full()
                        .px(px(16.0))
                        .py(px(10.0))
                        .rounded(Tokens::RADIUS_LG)
                        .bg(theme.surface)
                        .border_1()
                        .border_color(theme.border)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(16.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(16.0))
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .flex_shrink_0()
                                        .child(
                                            div()
                                                .text_size(px(10.5))
                                                .text_color(theme.text_muted)
                                                .child(
                                                    t.t("dashboard.boot_order_label").to_string(),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                .text_color(theme.text_primary)
                                                .child(boot_order_label(vm.boot_order, t)),
                                        ),
                                )
                                .child(div().w(px(1.0)).h(px(24.0)).bg(theme.border_subtle))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .flex_1()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .text_size(px(10.5))
                                                .text_color(theme.text_muted)
                                                .child(t.t("dashboard.field_iso").to_string()),
                                        )
                                        .child(
                                            div()
                                                .font_family(mono_font_family())
                                                .text_size(px(11.5))
                                                .text_color(if iso_label.is_some() {
                                                    theme.text_primary
                                                } else {
                                                    theme.text_muted
                                                })
                                                .truncate()
                                                .child(iso_label.unwrap_or_else(|| {
                                                    t.t("dashboard.boot_media_none").to_string()
                                                })),
                                        ),
                                )
                                .child(div().w(px(1.0)).h(px(24.0)).bg(theme.border_subtle))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .flex_shrink_0()
                                        .child(
                                            div()
                                                .text_size(px(10.5))
                                                .text_color(theme.text_muted)
                                                .child(t.t("dashboard.field_accel").to_string()),
                                        )
                                        .child(
                                            div()
                                                .font_family(mono_font_family())
                                                .text_size(px(11.5))
                                                .text_color(theme.text_primary)
                                                .child(accel_text.clone()),
                                        ),
                                )
                                .child(div().w(px(1.0)).h(px(24.0)).bg(theme.border_subtle))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .flex_shrink_0()
                                        .child(
                                            div()
                                                .text_size(px(10.5))
                                                .text_color(theme.text_muted)
                                                .child(
                                                    t.t("dashboard.field_resolution").to_string(),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .font_family(mono_font_family())
                                                .text_size(px(11.5))
                                                .text_color(theme.text_primary)
                                                .child(display_text.clone()),
                                        ),
                                ),
                        )
                        .when(!is_running, |el| {
                            el.child(button(
                                "overview-attach-iso",
                                t.t("dashboard.action_attach_iso").to_string(),
                                Some("icons/disc.svg"),
                                ButtonVariant::Secondary,
                                theme,
                                on_app(cx, |this, cx| {
                                    this.set_vm_tab(VmDetailTab::Storage, cx);
                                }),
                            ))
                        }),
                )
                .child(
                    // 2-Column Structured Technical Property Sheet (zero fake KPI cards)
                    div()
                        .w_full()
                        .flex()
                        .gap(px(24.0))
                        .items_start()
                        .child(
                            // Left Column: Compute & System
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(section_header(
                                    t.t("dashboard.section_hardware").to_string(),
                                    Some(
                                        button(
                                            "overview-jump-hardware",
                                            t.t("dashboard.tab_hardware").to_string(),
                                            None,
                                            ButtonVariant::Ghost,
                                            theme,
                                            on_app(cx, |this, cx| {
                                                this.set_vm_tab(VmDetailTab::Hardware, cx);
                                            }),
                                        )
                                        .into_any_element(),
                                    ),
                                    theme,
                                ))
                                .child(preference_group(
                                    {
                                        let mut rows = vec![
                                            div()
                                                .py(px(6.0))
                                                .border_b_1()
                                                .border_color(theme.border_subtle)
                                                .child(render_os_summary_row(
                                                    "dash-os",
                                                    vm.guest_os,
                                                    iso_facts,
                                                    iso_expanded,
                                                    vm_id_for_align,
                                                    theme,
                                                    t,
                                                    cx,
                                                ))
                                                .into_any_element(),
                                            property_row_mono(
                                                t.t("dashboard.field_arch").to_string(),
                                                arch_label(vm.architecture),
                                                None,
                                                theme,
                                            )
                                            .into_any_element(),
                                            property_row_mono(
                                                t.t("dashboard.field_cpu").to_string(),
                                                format!(
                                                    "{} vCPU / {} host",
                                                    vm.cpu_cores, app.capabilities.logical_cpus
                                                ),
                                                None,
                                                theme,
                                            )
                                            .into_any_element(),
                                            property_row_mono(
                                                t.t("dashboard.field_ram").to_string(),
                                                format!("{ram_gib} GiB ({} MiB)", vm.memory_mib),
                                                None,
                                                theme,
                                            )
                                            .into_any_element(),
                                            property_row_mono(
                                                t.t("dashboard.field_accel").to_string(),
                                                accel_text,
                                                None,
                                                theme,
                                            )
                                            .into_any_element(),
                                            property_row_mono(
                                                t.t("dashboard.section_network").to_string(),
                                                network_text,
                                                None,
                                                theme,
                                            )
                                            .into_any_element(),
                                        ];
                                        if advanced_mode {
                                            rows.push(
                                                property_row(
                                                    t.t("dashboard.field_firmware").to_string(),
                                                    firmware_text,
                                                    None,
                                                    theme,
                                                )
                                                .into_any_element(),
                                            );
                                            rows.push(
                                                property_row(
                                                    "TPM 2.0",
                                                    if vm.security.tpm_enabled {
                                                        format!("{:?}", vm.security.tpm_model)
                                                    } else {
                                                        t.t("settings.toggle_disabled").to_string()
                                                    },
                                                    None,
                                                    theme,
                                                )
                                                .into_any_element(),
                                            );
                                        }
                                        rows
                                    },
                                    theme,
                                )),
                        )
                        .child(
                            // Right Column: Storage & Disk Footprint
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(section_header(
                                    t.t("dashboard.section_storage").to_string(),
                                    Some(
                                        button(
                                            "overview-jump-storage",
                                            t.t("dashboard.tab_storage").to_string(),
                                            None,
                                            ButtonVariant::Ghost,
                                            theme,
                                            on_app(cx, |this, cx| {
                                                this.set_vm_tab(VmDetailTab::Storage, cx);
                                            }),
                                        )
                                        .into_any_element(),
                                    ),
                                    theme,
                                ))
                                .child(preference_group(
                                    vec![
                                        div()
                                            .py(px(10.0))
                                            .border_b_1()
                                            .border_color(theme.border_subtle)
                                            .flex()
                                            .flex_col()
                                            .gap(px(6.0))
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .child(
                                                        div()
                                                            .text_xs()
                                                            .text_color(theme.text_muted)
                                                            .child(
                                                                t.t("dashboard.card_disk_label")
                                                                    .to_string(),
                                                            ),
                                                    )
                                                    .child(
                                                        div()
                                                            .font_family(mono_font_family())
                                                            .text_size(px(11.5))
                                                            .text_color(theme.text_primary)
                                                            .child(format!(
                                                                "{actual_text} / {virtual_text}"
                                                            )),
                                                    ),
                                            )
                                            .child(honest_bar(disk_ratio, Tone::Accent, theme))
                                            .into_any_element(),
                                        property_row_mono(
                                            t.t("dashboard.field_disk_format").to_string(),
                                            disk_format_text,
                                            None,
                                            theme,
                                        )
                                        .into_any_element(),
                                        property_row(
                                            t.t("dashboard.field_firmware").to_string(),
                                            firmware_text,
                                            None,
                                            theme,
                                        )
                                        .into_any_element(),
                                        property_row_mono(
                                            t.t("dashboard.section_extra_disks").to_string(),
                                            vm.extra_disks.len().to_string(),
                                            None,
                                            theme,
                                        )
                                        .into_any_element(),
                                        property_row_mono(
                                            t.t("dashboard.field_resolution").to_string(),
                                            display_text,
                                            None,
                                            theme,
                                        )
                                        .into_any_element(),
                                    ],
                                    theme,
                                )),
                        ),
                )
                .when(advanced_mode, |el| {
                    el.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(10.0))
                            .child(command_preview_row(
                                "dash-toggle-command",
                                t.t("dashboard.launch_cmd_title").to_string(),
                                if app.show_vm_command {
                                    t.t("dashboard.action_hide").to_string()
                                } else {
                                    t.t("dashboard.action_show").to_string()
                                },
                                theme,
                                on_app(cx, |this, cx| this.toggle_vm_command(cx)),
                            ))
                            .when_some(cmd_preview, |block, cmd| {
                                let cmd_copy = cmd.clone();
                                let copied_notice = t.t("dashboard.cmd_copied_notice").to_string();
                                block.child(
                                    div()
                                        .p(px(12.0))
                                        .rounded(Tokens::RADIUS_MD)
                                        .bg(theme.terminal_bg)
                                        .border_1()
                                        .border_color(theme.border)
                                        .flex()
                                        .flex_col()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .font_family(mono_font_family())
                                                .text_size(px(11.0))
                                                .text_color(theme.text_secondary)
                                                .child(cmd),
                                        )
                                        .child(div().flex().justify_end().child(button(
                                            "dash-copy-cmd",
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
                            })
                            .child(render_decision_trace_panel(
                                &resolution,
                                app.show_decision_trace,
                                theme,
                                t,
                                cx,
                            )),
                    )
                }),
        )
}

fn render_hardware_tab(
    app: &RustQApp,
    vm: &VmSpec,
    is_running: bool,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let draft = app
        .editing_vm
        .as_ref()
        .filter(|e| e.id == vm.id)
        .unwrap_or(vm);
    let ram_gib = (draft.memory_mib / 1024).max(1);
    let cpu_stops = app.capabilities.cpu_presets();
    let ram_stops = app.capabilities.ram_presets_gib();

    div()
        .id("vm-hardware-scroll")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .p(px(24.0))
        .child(
            div()
                .max_w(px(640.0))
                .flex()
                .flex_col()
                .gap(px(22.0))
                .when(is_running, |el| {
                    el.child(banner(
                        t.t("dashboard.edit_running_warning").to_string(),
                        Tone::Warning,
                        "icons/alert-triangle.svg",
                        theme,
                    ))
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(theme.text_secondary)
                                        .child(t.t("dashboard.field_cpu").to_string()),
                                )
                                .child(if is_running {
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(theme.text_primary)
                                        .child(format!("{} vCPU", draft.cpu_cores))
                                        .into_any_element()
                                } else {
                                    numeric_stepper(
                                        "edit-cpu-step",
                                        app.edit_cpu_input.clone(),
                                        px(92.0),
                                        theme,
                                        on_app(cx, |this, cx| {
                                            let cur = this
                                                .editing_vm
                                                .as_ref()
                                                .or_else(|| this.selected_vm())
                                                .map(|v| v.cpu_cores)
                                                .unwrap_or(2);
                                            this.set_edit_vm_cpu(cur.saturating_sub(1), cx);
                                        }),
                                        on_app(cx, |this, cx| {
                                            let cur = this
                                                .editing_vm
                                                .as_ref()
                                                .or_else(|| this.selected_vm())
                                                .map(|v| v.cpu_cores)
                                                .unwrap_or(2);
                                            this.set_edit_vm_cpu(cur.saturating_add(1), cx);
                                        }),
                                    )
                                    .into_any_element()
                                }),
                        )
                        .child(step_slider(
                            "edit-cpu",
                            &cpu_stops,
                            u32::from(draft.cpu_cores),
                            theme,
                            {
                                let entity = cx.entity().clone();
                                move |val, _, cx| {
                                    if !is_running {
                                        entity.update(cx, |this, cx| {
                                            this.set_edit_vm_cpu(val as u16, cx);
                                        });
                                    }
                                }
                            },
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(theme.text_secondary)
                                        .child(t.t("dashboard.field_ram").to_string()),
                                )
                                .child(if is_running {
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(theme.text_primary)
                                        .child(format!("{ram_gib} GiB"))
                                        .into_any_element()
                                } else {
                                    numeric_stepper(
                                        "edit-ram-step",
                                        app.edit_ram_input.clone(),
                                        px(92.0),
                                        theme,
                                        on_app(cx, |this, cx| {
                                            let cur = this
                                                .editing_vm
                                                .as_ref()
                                                .or_else(|| this.selected_vm())
                                                .map(|v| (v.memory_mib / 1024).max(1))
                                                .unwrap_or(4);
                                            this.set_edit_vm_ram_gib(cur.saturating_sub(1), cx);
                                        }),
                                        on_app(cx, |this, cx| {
                                            let cur = this
                                                .editing_vm
                                                .as_ref()
                                                .or_else(|| this.selected_vm())
                                                .map(|v| (v.memory_mib / 1024).max(1))
                                                .unwrap_or(4);
                                            this.set_edit_vm_ram_gib(cur.saturating_add(1), cx);
                                        }),
                                    )
                                    .into_any_element()
                                }),
                        )
                        .child(step_slider("edit-ram", &ram_stops, ram_gib, theme, {
                            let entity = cx.entity().clone();
                            move |val, _, cx| {
                                if !is_running {
                                    entity.update(cx, |this, cx| {
                                        this.set_edit_vm_ram_gib(val, cx);
                                    });
                                }
                            }
                        })),
                )
                .when(app.saved_settings.advanced_mode, |el| {
                    el.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(theme.text_secondary)
                                    .child(t.t("dashboard.field_accel").to_string()),
                            )
                            .child(
                                div().flex().flex_wrap().gap(px(6.0)).children(
                                    [
                                        (AcceleratorKind::Auto, "Auto"),
                                        (AcceleratorKind::Whpx, "WHPX"),
                                        (AcceleratorKind::Kvm, "KVM"),
                                        (AcceleratorKind::Hvf, "HVF"),
                                        (AcceleratorKind::Tcg, "TCG"),
                                    ]
                                    .into_iter()
                                    .map(|(accel, label)| {
                                        segmented_option(
                                            SharedString::from(format!("edit-accel-{label}")),
                                            label,
                                            draft.accelerator == accel,
                                            theme,
                                            on_app(cx, move |this, cx| {
                                                if !is_running {
                                                    this.update_editing_vm(
                                                        |s| s.accelerator = accel,
                                                        cx,
                                                    );
                                                }
                                            }),
                                        )
                                    }),
                                ),
                            ),
                    )
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.text_secondary)
                                .child(t.t("dashboard.field_resolution").to_string()),
                        )
                        .child(
                            div().flex().flex_wrap().gap(px(6.0)).children(
                                [
                                    Resolution::new(1280, 720),
                                    Resolution::new(1600, 900),
                                    Resolution::new(1920, 1080),
                                    Resolution::new(2560, 1440),
                                ]
                                .into_iter()
                                .map(|res| {
                                    let label = format!("{}×{}", res.width, res.height);
                                    segmented_option(
                                        SharedString::from(format!("edit-res-{label}")),
                                        label,
                                        draft.guest_resolution == res,
                                        theme,
                                        on_app(cx, move |this, cx| {
                                            if !is_running {
                                                this.update_editing_vm(
                                                    |s| s.guest_resolution = res,
                                                    cx,
                                                );
                                            }
                                        }),
                                    )
                                }),
                            ),
                        ),
                )
                .when(app.saved_settings.advanced_mode, |el| {
                    el.child(
                        // Firmware selector (BIOS / UEFI OVMF)
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_secondary)
                                    .child(t.t("dashboard.field_firmware").to_string()),
                            )
                            .child(div().flex().flex_wrap().gap(px(6.0)).children(
                                FirmwareMode::ALL.into_iter().map(|fw| {
                                    segmented_option(
                                        SharedString::from(format!("edit-fw-{}", fw.label())),
                                        fw.label().to_string(),
                                        draft.firmware == fw,
                                        theme,
                                        on_app(cx, move |this, cx| {
                                            if !is_running {
                                                this.update_editing_vm(
                                                    |s| {
                                                        s.firmware = fw;
                                                        if fw != FirmwareMode::Uefi {
                                                            s.security.secure_boot = false;
                                                        }
                                                    },
                                                    cx,
                                                );
                                            }
                                        }),
                                    )
                                }),
                            )),
                    )
                    .child(
                        // Security: Secure Boot & TPM 2.0
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .p(px(14.0))
                            .rounded(Tokens::RADIUS_MD)
                            .bg(theme.surface)
                            .border_1()
                            .border_color(theme.border)
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child(t.t("dashboard.field_security").to_string()),
                            )
                            .when(!app.saved_settings.advanced_mode, |el| {
                                el.child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(theme.text_muted)
                                        .child(t.t("compat.simple_security_auto").to_string()),
                                )
                            })
                            .when(app.saved_settings.advanced_mode, |el| {
                                let qemu_facts = app.qemu_facts_for(draft.architecture);
                                let (tpm_badge_text, tpm_badge_tone) =
                                    tpm_probe_badge(&qemu_facts, t);
                                let tpm_badge_fg = match tpm_badge_tone {
                                    Tone::Success => theme.success,
                                    Tone::Warning => theme.warning,
                                    _ => theme.text_secondary,
                                };
                                el.child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(segmented_option(
                                            "edit-secboot-toggle",
                                            t.t("dashboard.secure_boot_label").to_string(),
                                            draft.security.secure_boot,
                                            theme,
                                            on_app(cx, move |this, cx| {
                                                if !is_running {
                                                    this.update_editing_vm(
                                                        |s| {
                                                            s.security.secure_boot =
                                                                !s.security.secure_boot;
                                                            if s.security.secure_boot {
                                                                s.firmware = FirmwareMode::Uefi;
                                                            }
                                                        },
                                                        cx,
                                                    );
                                                }
                                            }),
                                        ))
                                        .child(segmented_option(
                                            "edit-tpm-toggle",
                                            t.t("dashboard.tpm_label").to_string(),
                                            draft.security.tpm_enabled,
                                            theme,
                                            on_app(cx, move |this, cx| {
                                                if !is_running {
                                                    this.update_editing_vm(
                                                        |s| {
                                                            s.security.tpm_enabled =
                                                                !s.security.tpm_enabled;
                                                        },
                                                        cx,
                                                    );
                                                }
                                            }),
                                        ))
                                        .child(
                                            div()
                                                .px(px(7.0))
                                                .py(px(2.0))
                                                .rounded(px(999.0))
                                                .bg(theme.control_bg)
                                                .border_1()
                                                .border_color(theme.border_subtle)
                                                .text_size(px(10.0))
                                                .text_color(tpm_badge_fg)
                                                .child(tpm_badge_text),
                                        ),
                                )
                                .when(
                                    draft.security.tpm_enabled,
                                    |el2| {
                                        el2.child(
                                            div()
                                                .flex()
                                                .flex_wrap()
                                                .items_center()
                                                .gap(px(6.0))
                                                .child(
                                                    div()
                                                        .text_size(px(11.0))
                                                        .text_color(theme.text_secondary)
                                                        .child(
                                                            t.t("dashboard.tpm_model_label")
                                                                .to_string(),
                                                        ),
                                                )
                                                .children(TpmModel::ALL.into_iter().map(|model| {
                                                    segmented_option(
                                                        SharedString::from(format!(
                                                            "edit-tpm-model-{}",
                                                            model.label()
                                                        )),
                                                        model.label().to_string(),
                                                        draft.security.tpm_model == model,
                                                        theme,
                                                        on_app(cx, move |this, cx| {
                                                            if !is_running {
                                                                this.update_editing_vm(
                                                                    |s| {
                                                                        s.security.tpm_model = model
                                                                    },
                                                                    cx,
                                                                );
                                                            }
                                                        }),
                                                    )
                                                })),
                                        )
                                    },
                                )
                            })
                            .when(
                                app.saved_settings.advanced_mode
                                    || draft.guest_os == GuestOsProfile::Windows11
                                    || draft
                                        .iso_path
                                        .as_deref()
                                        .and_then(|p| app.cached_iso_facts(p))
                                        .is_some_and(|f| {
                                            matches!(f.detected_os, DetectedIsoOs::Windows11 { .. })
                                        })
                                    || app.resolve_compat(draft).plan.auxiliary_media.iter().any(
                                        |m| matches!(m, AuxMediaPlan::Win11UnattendIso { .. }),
                                    ),
                                |el| {
                                    el.child(
                                        div()
                                            .pt(px(4.0))
                                            .flex()
                                            .flex_col()
                                            .gap(px(5.0))
                                            .child(
                                                div()
                                                    .text_size(px(11.0))
                                                    .text_color(theme.text_secondary)
                                                    .child(
                                                        t.t("compat.assist_media_label")
                                                            .to_string(),
                                                    ),
                                            )
                                            .child(
                                                div().flex().flex_wrap().gap(px(6.0)).children(
                                                    [
                                                        (
                                                            AssistMediaPolicy::Auto,
                                                            "compat.assist_auto",
                                                        ),
                                                        (
                                                            AssistMediaPolicy::ForceEnable,
                                                            "compat.assist_force_enable",
                                                        ),
                                                        (
                                                            AssistMediaPolicy::Disable,
                                                            "compat.assist_force_disable",
                                                        ),
                                                    ]
                                                    .into_iter()
                                                    .map(|(pol, key)| {
                                                        segmented_option(
                                                            SharedString::from(format!(
                                                                "edit-assist-{key}"
                                                            )),
                                                            t.t(key).to_string(),
                                                            draft.security.win11_assist == pol,
                                                            theme,
                                                            on_app(cx, move |this, cx| {
                                                                if !is_running {
                                                                    this.update_editing_vm(
                                                                        |s| {
                                                                            s.security
                                                                                .win11_assist = pol
                                                                        },
                                                                        cx,
                                                                    );
                                                                }
                                                            }),
                                                        )
                                                    }),
                                                ),
                                            ),
                                    )
                                },
                            ),
                    )
                    .child(
                        // Boot order selector
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_secondary)
                                    .child(t.t("dashboard.field_boot_order").to_string()),
                            )
                            .child(
                                div().flex().flex_wrap().gap(px(6.0)).children(
                                    [
                                        (BootOrder::DiskThenIso, "dashboard.boot_disk_iso"),
                                        (BootOrder::IsoThenDisk, "dashboard.boot_iso_disk"),
                                        (BootOrder::BootMenu, "dashboard.boot_menu"),
                                    ]
                                    .into_iter()
                                    .map(|(order, key)| {
                                        segmented_option(
                                            SharedString::from(format!("edit-boot-{key}")),
                                            t.t(key).to_string(),
                                            draft.boot_order == order,
                                            theme,
                                            on_app(cx, move |this, cx| {
                                                if !is_running {
                                                    this.update_editing_vm(
                                                        |s| s.boot_order = order,
                                                        cx,
                                                    );
                                                }
                                            }),
                                        )
                                    }),
                                ),
                            ),
                    )
                })
                .when(!is_running, |el| {
                    el.child(
                        div()
                            .pt(px(8.0))
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(button(
                                "hw-save",
                                t.t("dashboard.action_save_vm").to_string(),
                                Some("icons/check-circle.svg"),
                                ButtonVariant::Primary,
                                theme,
                                on_app(cx, |this, cx| this.save_editing_vm(cx)),
                            ))
                            .child(button(
                                "hw-reset",
                                t.t("dashboard.action_cancel").to_string(),
                                None,
                                ButtonVariant::Secondary,
                                theme,
                                on_app(cx, |this, cx| this.cancel_edit_vm(cx)),
                            )),
                    )
                }),
        )
}

pub fn render_dashboard(
    app: &RustQApp,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;

    if let Some(vm) = app.selected_vm().cloned() {
        let is_running = app.running_vm_ids.contains(&vm.id);
        let is_paused = is_running && app.paused_vm_ids.contains(&vm.id);
        let is_confirming_delete = app.confirm_delete_vm_id.as_deref() == Some(vm.id.as_str());

        let vm_id_start = vm.id.clone();
        let vm_id_pause = vm.id.clone();
        let vm_id_acpi = vm.id.clone();
        let vm_id_restart = vm.id.clone();
        let vm_id_stop = vm.id.clone();
        let vm_id_delete_req = vm.id.clone();
        let vm_id_delete_confirm = vm.id.clone();
        let disk_path_open = vm.disk_path.clone();
        let disk_path_str = vm.disk_path.display().to_string();
        let disk_path_copy = disk_path_str.clone();
        let copied_msg = t.t("dashboard.cmd_copied_notice").to_string();

        let (status_tone, status_label) = if is_paused {
            (Tone::Warning, t.t("dashboard.status_paused"))
        } else if is_running {
            (Tone::Success, t.t("dashboard.status_running"))
        } else {
            (Tone::Neutral, t.t("dashboard.status_stopped"))
        };

        let iso_facts = vm.iso_path.as_deref().and_then(|p| app.cached_iso_facts(p));
        let os_arch_tag = format!(
            "{} · {}",
            short_os_label(vm.guest_os, iso_facts, t),
            arch_label(vm.architecture)
        );

        let mut tab_options: Vec<(VmDetailTab, SharedString)> = vec![
            (
                VmDetailTab::General,
                SharedString::from(t.t("dashboard.tab_general").to_string()),
            ),
            (
                VmDetailTab::Hardware,
                SharedString::from(t.t("dashboard.tab_hardware").to_string()),
            ),
            (
                VmDetailTab::Storage,
                SharedString::from(t.t("dashboard.tab_storage").to_string()),
            ),
        ];
        if app.saved_settings.advanced_mode {
            tab_options.extend([
                (
                    VmDetailTab::Snapshots,
                    SharedString::from(t.t("dashboard.tab_snapshots").to_string()),
                ),
                (
                    VmDetailTab::Network,
                    SharedString::from(t.t("dashboard.tab_network").to_string()),
                ),
                (
                    VmDetailTab::Logs,
                    SharedString::from(t.t("dashboard.tab_logs").to_string()),
                ),
                (
                    VmDetailTab::Advanced,
                    SharedString::from(t.t("dashboard.tab_advanced").to_string()),
                ),
            ]);
        }

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.app_bg)
            .when_some(app.dashboard_notice.clone(), |el, notice| {
                let icon_path = notice_icon(notice.tone);
                el.child(div().px(px(28.0)).pt(px(12.0)).child(banner(
                    notice.message,
                    notice.tone,
                    icon_path,
                    theme,
                )))
            })
            .child(
                // VM Header Band
                div()
                    .px(px(28.0))
                    .py(px(16.0))
                    .border_b_1()
                    .border_color(theme.border)
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(16.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.0))
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(10.0))
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .text_xl()
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(theme.text_primary)
                                                    .truncate()
                                                    .child(vm.name.clone()),
                                            )
                                            .child(badge(
                                                status_label.to_string(),
                                                status_tone,
                                                theme,
                                            ))
                                            .child(
                                                div()
                                                    .px(px(7.0))
                                                    .py(px(2.0))
                                                    .rounded(Tokens::RADIUS_SM)
                                                    .bg(theme.surface)
                                                    .border_1()
                                                    .border_color(theme.border_subtle)
                                                    .font_family(mono_font_family())
                                                    .text_size(px(10.5))
                                                    .text_color(theme.text_muted)
                                                    .flex_shrink_0()
                                                    .child(os_arch_tag),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .id("vm-header-copy-path")
                                            .font_family(mono_font_family())
                                            .text_size(px(11.0))
                                            .text_color(theme.text_muted)
                                            .truncate()
                                            .cursor_pointer()
                                            .hover(|s| s.underline())
                                            .child(disk_path_str)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.copy_to_clipboard(
                                                    disk_path_copy.clone(),
                                                    copied_msg.clone(),
                                                    false,
                                                    cx,
                                                );
                                            })),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .flex_shrink_0()
                                    .when(is_running, |row| {
                                        row.child(button(
                                            "vm-header-pause",
                                            if is_paused {
                                                t.t("dashboard.action_resume").to_string()
                                            } else {
                                                t.t("dashboard.action_pause").to_string()
                                            },
                                            Some(if is_paused {
                                                "icons/play.svg"
                                            } else {
                                                "icons/minus.svg"
                                            }),
                                            ButtonVariant::Secondary,
                                            theme,
                                            on_app(cx, move |this, cx| {
                                                this.pause_or_resume_vm(vm_id_pause.clone(), cx);
                                            }),
                                        ))
                                        .child(button(
                                            "vm-header-acpi",
                                            t.t("dashboard.action_shutdown_acpi").to_string(),
                                            Some("icons/square.svg"),
                                            ButtonVariant::Secondary,
                                            theme,
                                            on_app(cx, move |this, cx| {
                                                this.shutdown_vm_acpi(vm_id_acpi.clone(), cx);
                                            }),
                                        ))
                                        .child(button(
                                            "vm-header-restart",
                                            t.t("dashboard.action_reset_qmp").to_string(),
                                            Some("icons/refresh-cw.svg"),
                                            ButtonVariant::Secondary,
                                            theme,
                                            on_app(cx, move |this, cx| {
                                                this.reset_vm_qmp(vm_id_restart.clone(), cx);
                                            }),
                                        ))
                                        .child(button(
                                            "vm-header-stop",
                                            t.t("dashboard.action_force_stop").to_string(),
                                            Some("icons/square.svg"),
                                            ButtonVariant::Danger,
                                            theme,
                                            on_app(cx, move |this, cx| {
                                                this.stop_vm(vm_id_stop.clone(), cx);
                                            }),
                                        ))
                                    })
                                    .when(!is_running, |row| {
                                        row.child(button(
                                            "vm-header-folder",
                                            t.t("dashboard.open_folder").to_string(),
                                            Some("icons/folder-open.svg"),
                                            ButtonVariant::Secondary,
                                            theme,
                                            on_app(cx, move |this, cx| {
                                                this.open_vm_folder(disk_path_open.clone(), cx);
                                            }),
                                        ))
                                        .when(!is_confirming_delete, |r| {
                                            r.child(button(
                                                "vm-header-delete",
                                                t.t("dashboard.action_delete_vm").to_string(),
                                                Some("icons/trash.svg"),
                                                ButtonVariant::Danger,
                                                theme,
                                                on_app(cx, move |this, cx| {
                                                    this.request_delete_vm(
                                                        vm_id_delete_req.clone(),
                                                        cx,
                                                    );
                                                }),
                                            ))
                                        })
                                        .when(is_confirming_delete, |r| {
                                            r.child(button(
                                                "vm-header-delete-cancel",
                                                t.t("dashboard.action_cancel").to_string(),
                                                None,
                                                ButtonVariant::Secondary,
                                                theme,
                                                on_app(cx, |this, cx| this.cancel_delete_vm(cx)),
                                            ))
                                            .child(
                                                button(
                                                    "vm-header-delete-confirm",
                                                    t.t("dashboard.action_confirm_delete")
                                                        .to_string(),
                                                    Some("icons/trash.svg"),
                                                    ButtonVariant::Danger,
                                                    theme,
                                                    on_app(cx, move |this, cx| {
                                                        this.confirm_delete_vm(
                                                            vm_id_delete_confirm.clone(),
                                                            cx,
                                                        );
                                                    }),
                                                ),
                                            )
                                        })
                                        .child(button(
                                            "vm-header-start",
                                            t.t("dashboard.action_start").to_string(),
                                            Some("icons/play.svg"),
                                            ButtonVariant::Primary,
                                            theme,
                                            on_app(cx, move |this, cx| {
                                                this.start_vm(vm_id_start.clone(), cx);
                                            }),
                                        ))
                                    }),
                            ),
                    )
                    .child(
                        // Segmented View Switcher
                        div().flex().items_center().child(segmented_control(
                            "vm-detail-tabs",
                            &tab_options,
                            app.active_vm_tab,
                            theme,
                            {
                                let entity = cx.entity().clone();
                                move |tab, _, cx| {
                                    entity.update(cx, |this, cx| {
                                        this.set_vm_tab(tab, cx);
                                    });
                                }
                            },
                        )),
                    ),
            )
            .child(match app.active_vm_tab {
                VmDetailTab::General => {
                    render_general_tab(app, &vm, is_running, theme, cx).into_any_element()
                }
                VmDetailTab::Hardware => {
                    render_hardware_tab(app, &vm, is_running, theme, cx).into_any_element()
                }
                VmDetailTab::Storage => {
                    render_storage_tab(app, &vm, is_running, theme, cx).into_any_element()
                }
                VmDetailTab::Snapshots => {
                    render_snapshots_tab(app, &vm, is_running, theme, cx).into_any_element()
                }
                VmDetailTab::Network => {
                    render_network_tab(app, &vm, is_running, theme, cx).into_any_element()
                }
                VmDetailTab::Logs => render_logs_tab(app, theme, cx).into_any_element(),
                VmDetailTab::Advanced => {
                    render_advanced_tab(app, &vm, is_running, theme, cx).into_any_element()
                }
            })
            .into_any_element()
    } else {
        render_empty_workspace(app, theme, cx).into_any_element()
    }
}
