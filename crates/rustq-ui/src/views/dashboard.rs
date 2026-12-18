use gpui::{Context, IntoElement, SharedString, div, prelude::*, px};
use rustq_compat::{AuxMediaPlan, DetectedIsoOs};
use rustq_core::{
    AcceleratorKind, Architecture, AssistMediaPolicy, BootOrder, FirmwareMode, GuestOsProfile,
    Resolution, TpmModel, VmSpec, format_bytes_human,
};

use crate::app::{InventoryStatusFilter, RustQApp, VmDetailTab};
use crate::compat_ui::{
    render_diagnosis_and_recovery_card, render_os_summary_row, render_preflight_banner,
    tpm_probe_badge,
};
use crate::components::{
    ButtonVariant, Tone, banner, button, command_preview_row, icon, inspector_row,
    inspector_section_header, numeric_stepper, on_app, segmented_option, step_slider,
};
use crate::theme::{ThemePalette, Tokens};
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

fn short_tag(vm: &VmSpec, host_accels: &[AcceleratorKind]) -> String {
    match vm.architecture {
        Architecture::Aarch64 => "virt".to_string(),
        Architecture::X86_64 => {
            let resolved = vm.accelerator.resolve(host_accels);
            match resolved {
                AcceleratorKind::Whpx => "WHPX".to_string(),
                AcceleratorKind::Kvm => "KVM".to_string(),
                AcceleratorKind::Hvf => "HVF".to_string(),
                _ => "q35".to_string(),
            }
        }
    }
}

fn build_qemu_preview(app: &RustQApp, vm: &VmSpec) -> String {
    app.preview_command(vm)
}

fn render_inventory_pane(
    app: &RustQApp,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let filter_query = app
        .inventory_filter_input
        .read(cx)
        .value()
        .trim()
        .to_lowercase();
    let selected_id = app.selected_vm().map(|m| m.id.clone());

    let status_filter = app.inventory_status_filter;
    let filtered: Vec<&VmSpec> = app
        .machines
        .iter()
        .filter(|vm| {
            let is_running = app.running_vm_ids.contains(&vm.id);
            let status_ok = match status_filter {
                InventoryStatusFilter::All => true,
                InventoryStatusFilter::Running => is_running,
                InventoryStatusFilter::Stopped => !is_running,
            };
            if !status_ok {
                return false;
            }
            if filter_query.is_empty() {
                return true;
            }
            vm.name.to_lowercase().contains(&filter_query)
                || vm.id.to_lowercase().contains(&filter_query)
                || arch_label(vm.architecture)
                    .to_lowercase()
                    .contains(&filter_query)
        })
        .collect();

    let accent = theme.accent;
    let accent_hover = theme.accent_hover;
    let text_on_accent = theme.text_on_accent;
    let hover_bg = theme.surface_hover;

    div()
        .w(Tokens::INVENTORY_WIDTH)
        .h_full()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .bg(theme.app_bg)
        .border_r_1()
        .border_color(theme.border)
        .child(
            // Inventory Header: "MÁQUINAS 3" + "+ Nueva"
            div()
                .px(px(14.0))
                .py(px(12.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_muted)
                                .child(t.t("dashboard.inventory_title").to_string()),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(theme.text_muted)
                                .child(app.machines.len().to_string()),
                        ),
                )
                .child(
                    div()
                        .id("inventory-new-vm")
                        .px(px(10.0))
                        .py(px(5.0))
                        .rounded(Tokens::RADIUS_SM)
                        .bg(accent)
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(text_on_accent)
                        .cursor_pointer()
                        .hover(move |s| s.bg(accent_hover))
                        .child(format!("+ {}", t.t("dashboard.action_new_short")))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.navigate(NavRoute::CreateVm, cx);
                        })),
                ),
        )
        .child(
            // Search filter input
            div()
                .px(px(12.0))
                .pb(px(10.0))
                .border_b_1()
                .border_color(theme.border_subtle)
                .child(
                    div()
                        .w_full()
                        .px(px(8.0))
                        .rounded(Tokens::RADIUS_SM)
                        .bg(theme.control_bg)
                        .border_1()
                        .border_color(theme.border)
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .child(icon("icons/search.svg", px(13.0), theme.text_muted))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(app.inventory_filter_input.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(10.0))
                                .text_color(theme.text_muted)
                                .px(px(4.0))
                                .child("/"),
                        ),
                )
                .child(
                    div()
                        .pt(px(8.0))
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .children(
                            [
                                (InventoryStatusFilter::All, "dashboard.filter_all"),
                                (InventoryStatusFilter::Running, "dashboard.filter_running"),
                                (InventoryStatusFilter::Stopped, "dashboard.filter_stopped"),
                            ]
                            .into_iter()
                            .map(|(f, key)| {
                                let active = app.inventory_status_filter == f;
                                div()
                                    .id(SharedString::from(format!("inv-filter-{key}")))
                                    .flex_1()
                                    .py(px(4.0))
                                    .rounded(Tokens::RADIUS_SM)
                                    .bg(if active {
                                        theme.surface_elevated
                                    } else {
                                        theme.control_bg
                                    })
                                    .border_1()
                                    .border_color(if active {
                                        theme.border_strong
                                    } else {
                                        theme.border_subtle
                                    })
                                    .text_size(px(10.5))
                                    .font_weight(if active {
                                        gpui::FontWeight::SEMIBOLD
                                    } else {
                                        gpui::FontWeight::NORMAL
                                    })
                                    .text_color(if active {
                                        theme.text_primary
                                    } else {
                                        theme.text_muted
                                    })
                                    .flex()
                                    .justify_center()
                                    .cursor_pointer()
                                    .child(t.t(key).to_string())
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.set_inventory_status_filter(f, cx);
                                    }))
                            }),
                        ),
                ),
        )
        .child(
            // Scrollable VM list
            div()
                .id("vm-inventory-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .py(px(4.0))
                .children(filtered.into_iter().map(|vm| {
                    let is_selected = selected_id.as_deref() == Some(vm.id.as_str());
                    let is_running = app.running_vm_ids.contains(&vm.id);
                    let is_paused = is_running && app.paused_vm_ids.contains(&vm.id);
                    let vm_id = vm.id.clone();
                    let tag = short_tag(vm, &app.capabilities.available_accelerators);
                    let ram_gib = vm.memory_mib / 1024;
                    let specs = format!(
                        "{} vCPU · {} GiB · {}",
                        vm.cpu_cores,
                        ram_gib.max(1),
                        arch_label(vm.architecture)
                    );

                    div()
                        .id(SharedString::from(format!("inv-vm-{}", vm.id)))
                        .relative()
                        .px(px(14.0))
                        .py(px(10.0))
                        .cursor_pointer()
                        .bg(if is_selected {
                            theme.surface_elevated
                        } else {
                            gpui::transparent_black()
                        })
                        .hover(move |s| if is_selected { s } else { s.bg(hover_bg) })
                        .when(is_selected, |el| {
                            el.child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .top_0()
                                    .bottom_0()
                                    .w(px(2.0))
                                    .bg(accent),
                            )
                        })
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
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .min_w_0()
                                        .child(if is_running {
                                            div()
                                                .size(px(6.0))
                                                .rounded(px(1.5))
                                                .bg(if is_paused {
                                                    theme.warning
                                                } else {
                                                    theme.success
                                                })
                                                .flex_shrink_0()
                                        } else {
                                            div()
                                                .size(px(6.0))
                                                .rounded(px(1.5))
                                                .border_1()
                                                .border_color(theme.text_muted)
                                                .flex_shrink_0()
                                        })
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(if is_selected {
                                                    gpui::FontWeight::SEMIBOLD
                                                } else {
                                                    gpui::FontWeight::MEDIUM
                                                })
                                                .text_color(if is_selected {
                                                    theme.text_primary
                                                } else {
                                                    theme.text_secondary
                                                })
                                                .min_w_0()
                                                .overflow_hidden()
                                                .child(vm.name.clone()),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(theme.text_muted)
                                        .flex_shrink_0()
                                        .child(tag),
                                ),
                        )
                        .child(
                            div()
                                .pl(px(14.0))
                                .text_size(px(11.0))
                                .text_color(theme.text_muted)
                                .child(specs),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.select_vm(vm_id.clone(), cx);
                        }))
                })),
        )
}

fn render_empty_workspace(
    app: &RustQApp,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;

    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .p(px(32.0))
        .child(
            div()
                .max_w(px(560.0))
                .w_full()
                .flex()
                .flex_col()
                .gap(px(20.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.accent)
                                .child(t.t("dashboard.empty_badge").to_string()),
                        )
                        .child(
                            div()
                                .text_xl()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(theme.text_primary)
                                .child(t.t("dashboard.empty_title").to_string()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_muted)
                                .child(t.t("dashboard.empty_body").to_string()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .border_t_1()
                        .border_color(theme.border)
                        .child(
                            div()
                                .py(px(12.0))
                                .border_b_1()
                                .border_color(theme.border_subtle)
                                .flex()
                                .items_start()
                                .gap(px(12.0))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(theme.accent)
                                        .child("1"),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .flex_1()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(theme.text_primary)
                                                .child(
                                                    t.t("dashboard.empty_step1_title").to_string(),
                                                ),
                                        )
                                        .child(
                                            div().text_xs().text_color(theme.text_muted).child(
                                                t.t("dashboard.empty_step1_body").to_string(),
                                            ),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .py(px(12.0))
                                .border_b_1()
                                .border_color(theme.border_subtle)
                                .flex()
                                .items_start()
                                .gap(px(12.0))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(theme.accent)
                                        .child("2"),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .flex_1()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(theme.text_primary)
                                                .child(
                                                    t.t("dashboard.empty_step2_title").to_string(),
                                                ),
                                        )
                                        .child(
                                            div().text_xs().text_color(theme.text_muted).child(
                                                t.t("dashboard.empty_step2_body").to_string(),
                                            ),
                                        ),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(button(
                            "empty-create-vm",
                            t.t("dashboard.action_create_vm").to_string(),
                            Some("icons/plus-square.svg"),
                            ButtonVariant::Primary,
                            theme,
                            on_app(cx, |this, cx| {
                                this.navigate(NavRoute::CreateVm, cx);
                            }),
                        ))
                        .child(button(
                            "empty-setup-qemu",
                            t.t("dashboard.action_setup_qemu").to_string(),
                            Some("icons/download.svg"),
                            ButtonVariant::Secondary,
                            theme,
                            on_app(cx, |this, cx| {
                                this.navigate(NavRoute::Downloads, cx);
                            }),
                        )),
                ),
        )
}

fn tab_button(
    id: &'static str,
    label: SharedString,
    active: bool,
    theme: &ThemePalette,
    tab: VmDetailTab,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let hover_fg = theme.text_primary;
    div()
        .id(id)
        .py(px(10.0))
        .cursor_pointer()
        .text_xs()
        .font_weight(if active {
            gpui::FontWeight::SEMIBOLD
        } else {
            gpui::FontWeight::MEDIUM
        })
        .text_color(if active {
            theme.text_primary
        } else {
            theme.text_muted
        })
        .border_b_2()
        .border_color(if active {
            theme.accent
        } else {
            gpui::transparent_black()
        })
        .hover(move |s| s.text_color(hover_fg))
        .child(label)
        .on_click(cx.listener(move |this, _, _, cx| {
            this.set_vm_tab(tab, cx);
        }))
}

fn render_general_tab(
    app: &RustQApp,
    vm: &VmSpec,
    is_running: bool,
    is_paused: bool,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let accel_text = accelerator_display(vm.accelerator, &app.capabilities.available_accelerators);
    let machine_type = if vm.architecture == Architecture::Aarch64 {
        "virt"
    } else {
        "q35"
    };
    let has_iso = vm.iso_path.is_some();
    let iso_display = vm
        .iso_path
        .as_ref()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .map(str::to_string)
        .unwrap_or_else(|| t.t("dashboard.no_iso").to_string());
    let iso_overview_text = if has_iso {
        iso_display.clone()
    } else {
        t.t("dashboard.boot_media_none").to_string()
    };
    let iso_action_label = if has_iso {
        t.t("dashboard.action_change_iso").to_string()
    } else {
        t.t("dashboard.action_attach_iso").to_string()
    };
    let boot_order_text = if has_iso {
        t.t("dashboard.boot_order_iso_first").to_string()
    } else {
        t.t("dashboard.boot_order_disk_only").to_string()
    };
    let res_display = format!(
        "{} × {} (virtio-vga)",
        vm.guest_resolution.width, vm.guest_resolution.height
    );
    let resolution = app.resolve_compat(vm);
    let iso_facts = vm.iso_path.as_deref().and_then(|p| app.cached_iso_facts(p));
    let is_probing = app.is_probing_qemu(vm.architecture);
    let preview_provisional = app.is_preview_provisional(vm.architecture);
    let cmd_preview = build_qemu_preview(app, vm);
    let cmd_for_copy = cmd_preview.clone();
    let cmd_for_overview_copy = cmd_preview.clone();
    let copied_notice = t.t("dashboard.cmd_copied_notice").to_string();
    let copied_notice_overview = copied_notice.clone();
    let disk_path_for_folder = vm.disk_path.clone();
    let disk_filename = vm
        .disk_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("disk.qcow2")
        .to_string();
    let hover_bg = theme.surface_hover;
    let qemu_ver = app
        .detected_qemu()
        .map(|i| i.version.clone())
        .unwrap_or_else(|| t.t("app.engine_missing").to_string());

    let host_cpus = u32::from(app.capabilities.logical_cpus).max(1);
    let cpu_ratio = (vm.cpu_cores as f32 / host_cpus as f32).clamp(0.06, 1.0);
    let cpu_pct = ((vm.cpu_cores as f32 / host_cpus as f32) * 100.0)
        .round()
        .clamp(1.0, 100.0) as u32;

    let ram_gib = vm.memory_mib as f32 / 1024.0;
    let ram_value_text = if vm.memory_mib.is_multiple_of(1024) {
        format!("{} GiB", vm.memory_mib / 1024)
    } else {
        format!("{ram_gib:.1} GiB")
    };
    let host_ram_gib = app.capabilities.total_memory_gib();
    let ram_ratio = host_ram_gib
        .map(|total| (ram_gib / total.max(1) as f32).clamp(0.06, 1.0))
        .unwrap_or(0.28);
    let ram_caption = host_ram_gib
        .map(|total| {
            format!(
                "{} {} GiB {}",
                t.t("create_vm.of_host"),
                total,
                t.t("create_vm.on_host")
            )
        })
        .unwrap_or_else(|| {
            format!(
                "{} MiB {}",
                vm.memory_mib,
                t.t("dashboard.card_ram_assigned")
            )
        });

    let vm_id_start = vm.id.clone();
    let vm_id_pause = vm.id.clone();
    let vm_id_acpi = vm.id.clone();
    let vm_id_restart = vm.id.clone();
    let vm_id_stop = vm.id.clone();

    let (disk_usage_ratio, disk_usage_caption, inspector_disk_usage) =
        if let Some(info) = &app.selected_disk_info {
            let ratio = if info.virtual_size_bytes > 0 {
                (info.actual_size_bytes as f32 / info.virtual_size_bytes as f32).clamp(0.05, 1.0)
            } else {
                0.15
            };
            let actual = format_bytes_human(info.actual_size_bytes);
            (
                ratio,
                format!("{} · {disk_filename}", actual),
                format!("{} · {}", actual, info.format),
            )
        } else {
            (
                0.18,
                format!("virtio · {disk_filename}"),
                format!("{} GiB · {}", vm.disk_size_gib, vm.disk_format.as_str()),
            )
        };
    let status_dot_color = if is_paused {
        theme.warning
    } else if is_running {
        theme.success
    } else {
        theme.text_muted
    };
    let status_badge_bg = if is_paused {
        theme.warning_subtle
    } else if is_running {
        theme.success_subtle
    } else {
        theme.control_bg
    };
    let status_badge_border = if is_paused {
        theme.warning
    } else if is_running {
        theme.success
    } else {
        theme.border
    };
    let status_badge_fg = if is_paused {
        theme.warning
    } else if is_running {
        theme.success
    } else {
        theme.text_secondary
    };
    let status_badge_text = if is_paused {
        t.t("dashboard.status_paused").to_string()
    } else if is_running {
        t.t("dashboard.status_running").to_string()
    } else {
        t.t("dashboard.status_stopped").to_string()
    };

    div()
        .flex_1()
        .min_h_0()
        .flex()
        .child(
            // Left: Coherent VM Overview (Graphical Session, Resource Allocation, Launch Command)
            div()
                .id("vm-overview-scroll")
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_y_scroll()
                .p(px(22.0))
                .flex()
                .flex_col()
                .gap(px(16.0))
                .child(render_preflight_banner(
                    "dash-preflight",
                    &resolution,
                    iso_facts,
                    Some(vm.id.clone()),
                    is_probing,
                    app.expanded_preflight_details.contains("dash-preflight"),
                    theme,
                    t,
                    cx,
                ))
                .child(render_diagnosis_and_recovery_card(
                    "dash-diag",
                    &vm.id,
                    app.vm_diagnoses.get(&vm.id),
                    app.vm_recovery_sessions.get(&vm.id),
                    app.active_recovery_trial.as_ref(),
                    app.saved_settings.advanced_mode,
                    theme,
                    t,
                    cx,
                ))
                .child(
                    // 1. Graphical Session & Boot Card
                    div()
                        .w_full()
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
                                .py(px(11.0))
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
                                        .gap(px(9.0))
                                        .child(icon(
                                            "icons/monitor.svg",
                                            px(14.0),
                                            if is_running {
                                                theme.success
                                            } else {
                                                theme.accent
                                            },
                                        ))
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(theme.text_primary)
                                                .child(t.t("dashboard.session_title").to_string()),
                                        )
                                        .child(
                                            div()
                                                .px(px(7.0))
                                                .py(px(2.0))
                                                .rounded(px(999.0))
                                                .bg(status_badge_bg)
                                                .border_1()
                                                .border_color(status_badge_border)
                                                .flex()
                                                .items_center()
                                                .gap(px(5.0))
                                                .child(
                                                    div()
                                                        .size(px(5.0))
                                                        .rounded(px(999.0))
                                                        .bg(status_dot_color),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(10.0))
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .text_color(status_badge_fg)
                                                        .child(status_badge_text),
                                                ),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(theme.text_muted)
                                        .child(if app.saved_settings.advanced_mode {
                                            format!(
                                                "{}×{} · virtio-vga",
                                                vm.guest_resolution.width,
                                                vm.guest_resolution.height
                                            )
                                        } else {
                                            format!(
                                                "{}×{}",
                                                vm.guest_resolution.width,
                                                vm.guest_resolution.height
                                            )
                                        }),
                                ),
                        )
                        .child(
                            // Card body
                            div()
                                .p(px(16.0))
                                .flex()
                                .flex_col()
                                .gap(px(14.0))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(4.0))
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(theme.text_primary)
                                                .child(if is_paused {
                                                    t.t("dashboard.session_paused_title")
                                                        .to_string()
                                                } else if is_running {
                                                    t.t("dashboard.session_running_title")
                                                        .to_string()
                                                } else {
                                                    t.t("dashboard.session_stopped_title")
                                                        .to_string()
                                                }),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.text_secondary)
                                                .child(if is_paused {
                                                    t.t("dashboard.session_paused_desc")
                                                        .to_string()
                                                } else if is_running {
                                                    t.t("dashboard.session_running_desc")
                                                        .to_string()
                                                } else {
                                                    t.t("dashboard.session_stopped_desc")
                                                        .to_string()
                                                }),
                                        ),
                                )
                                .child(
                                    // Boot order & installation media strip
                                    div()
                                        .w_full()
                                        .rounded(Tokens::RADIUS_SM)
                                        .bg(theme.control_bg)
                                        .border_1()
                                        .border_color(theme.border_subtle)
                                        .px(px(14.0))
                                        .py(px(10.0))
                                        .flex()
                                        .flex_col()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .gap(px(12.0))
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(theme.text_muted)
                                                        .child(
                                                            t.t("dashboard.boot_order_label")
                                                                .to_string(),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .text_color(if has_iso {
                                                            theme.accent
                                                        } else {
                                                            theme.text_primary
                                                        })
                                                        .child(boot_order_text),
                                                ),
                                        )
                                        .child(div().w_full().h(px(1.0)).bg(theme.border_subtle))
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
                                                        .gap(px(7.0))
                                                        .min_w_0()
                                                        .child(icon(
                                                            "icons/disc.svg",
                                                            px(13.0),
                                                            if has_iso {
                                                                theme.text_secondary
                                                            } else {
                                                                theme.text_muted
                                                            },
                                                        ))
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .text_color(theme.text_muted)
                                                                .child(
                                                                    t.t("dashboard.boot_media_label")
                                                                        .to_string(),
                                                                ),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .font_weight(
                                                                    gpui::FontWeight::MEDIUM,
                                                                )
                                                                .text_color(if has_iso {
                                                                    theme.text_primary
                                                                } else {
                                                                    theme.text_secondary
                                                                })
                                                                .child(iso_overview_text),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .id("overview-manage-iso")
                                                        .text_xs()
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .text_color(theme.accent)
                                                        .cursor_pointer()
                                                        .hover(|s| s.opacity(0.85))
                                                        .child(iso_action_label)
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.set_vm_tab(
                                                                VmDetailTab::Storage,
                                                                cx,
                                                            );
                                                        })),
                                                ),
                                        ),
                                )
                                .child(
                                    // Action row
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .items_center()
                                        .gap(px(8.0))
                                        .when(!is_running, |row| {
                                            row.child(button(
                                                "overview-start-vm",
                                                t.t("dashboard.action_start").to_string(),
                                                Some("icons/play.svg"),
                                                ButtonVariant::Primary,
                                                theme,
                                                on_app(cx, move |this, cx| {
                                                    this.start_vm(vm_id_start.clone(), cx);
                                                }),
                                            ))
                                        })
                                        .when(is_running, |row| {
                                            row.child(button(
                                                "overview-pause-vm",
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
                                                "overview-acpi-vm",
                                                t.t("dashboard.action_shutdown_acpi").to_string(),
                                                Some("icons/square.svg"),
                                                ButtonVariant::Secondary,
                                                theme,
                                                on_app(cx, move |this, cx| {
                                                    this.shutdown_vm_acpi(vm_id_acpi.clone(), cx);
                                                }),
                                            ))
                                            .child(button(
                                                "overview-restart-vm",
                                                t.t("dashboard.action_reset_qmp").to_string(),
                                                Some("icons/refresh-cw.svg"),
                                                ButtonVariant::Secondary,
                                                theme,
                                                on_app(cx, move |this, cx| {
                                                    this.reset_vm_qmp(vm_id_restart.clone(), cx);
                                                }),
                                            ))
                                            .child(button(
                                                "overview-stop-vm",
                                                t.t("dashboard.action_force_stop").to_string(),
                                                Some("icons/square.svg"),
                                                ButtonVariant::Danger,
                                                theme,
                                                on_app(cx, move |this, cx| {
                                                    this.stop_vm(vm_id_stop.clone(), cx);
                                                }),
                                            ))
                                        })
                                        .child(button(
                                            "overview-edit-hardware",
                                            t.t("dashboard.action_edit_hardware").to_string(),
                                            Some("icons/cpu.svg"),
                                            ButtonVariant::Secondary,
                                            theme,
                                            on_app(cx, |this, cx| {
                                                this.set_vm_tab(VmDetailTab::Hardware, cx);
                                            }),
                                        ))
                                        .child(button(
                                            "overview-open-storage",
                                            t.t("dashboard.action_manage_storage").to_string(),
                                            Some("icons/hard-drive.svg"),
                                            ButtonVariant::Secondary,
                                            theme,
                                            on_app(cx, |this, cx| {
                                                this.set_vm_tab(VmDetailTab::Storage, cx);
                                            }),
                                        )),
                                ),
                        ),
                )
                .child(
                    // 2. Resource Allocation Strip (3 industrial cards)
                    div()
                        .w_full()
                        .flex()
                        .gap(px(12.0))
                        .child(
                            // CPU Card
                            div()
                                .flex_1()
                                .min_w_0()
                                .p(px(14.0))
                                .rounded(Tokens::RADIUS_MD)
                                .bg(theme.surface)
                                .border_1()
                                .border_color(theme.border)
                                .flex()
                                .flex_col()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .text_size(px(10.0))
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(theme.text_muted)
                                                .child(t.t("dashboard.card_cpu_label").to_string()),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(10.0))
                                                .text_color(theme.text_muted)
                                                .child(format!("{cpu_pct}%")),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_lg()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(theme.text_primary)
                                        .child(format!("{} vCPU", vm.cpu_cores)),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .h(px(4.0))
                                        .rounded(px(999.0))
                                        .bg(theme.border)
                                        .overflow_hidden()
                                        .child(
                                            div()
                                                .h_full()
                                                .w(gpui::relative(cpu_ratio))
                                                .rounded(px(999.0))
                                                .bg(theme.accent),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(theme.text_muted)
                                        .child(format!(
                                            "{} {} {}",
                                            t.t("create_vm.of_host"),
                                            host_cpus,
                                            t.t("create_vm.on_host")
                                        )),
                                ),
                        )
                        .child(
                            // RAM Card
                            div()
                                .flex_1()
                                .min_w_0()
                                .p(px(14.0))
                                .rounded(Tokens::RADIUS_MD)
                                .bg(theme.surface)
                                .border_1()
                                .border_color(theme.border)
                                .flex()
                                .flex_col()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .text_size(px(10.0))
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(theme.text_muted)
                                                .child(t.t("dashboard.card_ram_label").to_string()),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(10.0))
                                                .text_color(theme.text_muted)
                                                .child(format!("{} MiB", vm.memory_mib)),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_lg()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(theme.text_primary)
                                        .child(ram_value_text),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .h(px(4.0))
                                        .rounded(px(999.0))
                                        .bg(theme.border)
                                        .overflow_hidden()
                                        .child(
                                            div()
                                                .h_full()
                                                .w(gpui::relative(ram_ratio))
                                                .rounded(px(999.0))
                                                .bg(theme.accent),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(theme.text_muted)
                                        .child(ram_caption),
                                ),
                        )
                        .child(
                            // Disk Card
                            div()
                                .flex_1()
                                .min_w_0()
                                .p(px(14.0))
                                .rounded(Tokens::RADIUS_MD)
                                .bg(theme.surface)
                                .border_1()
                                .border_color(theme.border)
                                .flex()
                                .flex_col()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .text_size(px(10.0))
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(theme.text_muted)
                                                .child(
                                                    t.t("dashboard.card_disk_label").to_string(),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(10.0))
                                                .text_color(theme.text_muted)
                                                .child(vm.disk_format.as_str().to_string()),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_lg()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(theme.text_primary)
                                        .child(format!("{} GiB", vm.disk_size_gib)),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .h(px(4.0))
                                        .rounded(px(999.0))
                                        .bg(theme.border)
                                        .overflow_hidden()
                                        .child(
                                            div()
                                                .h_full()
                                                .w(gpui::relative(disk_usage_ratio))
                                                .rounded(px(999.0))
                                                .bg(theme.accent),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(theme.text_muted)
                                        .child(disk_usage_caption),
                                ),
                        ),
                )
                .when(app.saved_settings.advanced_mode, |el| {
                    el.child(
                    // 3. QEMU Launch Command Card (honest, collapsible, no fake terminal)
                    div()
                        .w_full()
                        .rounded(Tokens::RADIUS_MD)
                        .bg(theme.surface)
                        .border_1()
                        .border_color(theme.border)
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .px(px(16.0))
                                .py(px(11.0))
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
                                        .child(icon("icons/terminal.svg", px(13.0), theme.accent))
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(theme.text_primary)
                                                .child(
                                                    t.t("dashboard.launch_cmd_title").to_string(),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.0))
                                                .text_color(theme.text_muted)
                                                .child(format!(
                                                    "QEMU {qemu_ver} · {machine_type} · {accel_text}"
                                                )),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(12.0))
                                        .child(
                                            div()
                                                .id("display-toggle-cmd")
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                .text_color(theme.text_secondary)
                                                .cursor_pointer()
                                                .hover(|s| s.text_color(theme.text_primary))
                                                .child(if app.show_vm_command {
                                                    t.t("dashboard.action_hide").to_string()
                                                } else {
                                                    t.t("dashboard.action_show").to_string()
                                                })
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.toggle_vm_command(cx);
                                                })),
                                        )
                                        .child(
                                            div()
                                                .id("overview-copy-qemu-cmd")
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                .text_color(theme.accent)
                                                .cursor_pointer()
                                                .hover(|s| s.opacity(0.85))
                                                .child(t.t("dashboard.action_copy").to_string())
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.copy_to_clipboard(
                                                        cmd_for_overview_copy.clone(),
                                                        copied_notice_overview.clone(),
                                                        false,
                                                        cx,
                                                    );
                                                })),
                                        ),
                                ),
                        )
                        .child(if app.show_vm_command {
                            div()
                                .p(px(14.0))
                                .bg(theme.control_bg)
                                .text_size(px(11.0))
                                .text_color(theme.text_secondary)
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(6.0))
                                        .child(cmd_preview)
                                        .when(preview_provisional, |el| {
                                            el.child(
                                                div()
                                                    .text_size(px(10.0))
                                                    .text_color(theme.warning)
                                                    .child(
                                                        t.t("compat.provisional_preview_note")
                                                            .to_string(),
                                                    ),
                                            )
                                        })
                                        .child(
                                            div()
                                                .text_size(px(10.0))
                                                .text_color(theme.text_muted)
                                                .child(t.t("compat.qmp_dynamic_note").to_string()),
                                        ),
                                )
                                .into_any_element()
                        } else {
                            div()
                                .px(px(16.0))
                                .py(px(11.0))
                                .text_xs()
                                .text_color(theme.text_muted)
                                .child(t.t("dashboard.launch_cmd_collapsed_hint").to_string())
                                .into_any_element()
                        }),
                    )
                }),
        )
        .child(
            // Right: Technical Inspector Column
            div()
                .id("vm-inspector-scroll")
                .w(Tokens::INSPECTOR_WIDTH)
                .flex_shrink_0()
                .h_full()
                .overflow_y_scroll()
                .border_l_1()
                .border_color(theme.border)
                .p(px(20.0))
                .flex()
                .flex_col()
                .gap(px(18.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(inspector_section_header(
                            t.t("dashboard.section_hardware").to_string(),
                            theme,
                        ))
                        .child(render_os_summary_row(
                            "dash-iso",
                            vm.guest_os,
                            iso_facts,
                            app.expanded_iso_details.contains("dash-iso"),
                            Some(vm.id.clone()),
                            theme,
                            t,
                            cx,
                        ))
                        .when(app.saved_settings.advanced_mode, |el| {
                            el.child(inspector_row(
                                t.t("dashboard.field_arch").to_string(),
                                arch_label(vm.architecture).to_string(),
                                None,
                                theme,
                            ))
                            .child(inspector_row(
                                t.t("dashboard.field_machine").to_string(),
                                machine_type.to_string(),
                                None,
                                theme,
                            ))
                            .child(inspector_row(
                                t.t("dashboard.field_accel").to_string(),
                                accel_text,
                                Some(theme.success),
                                theme,
                            ))
                        })
                        .child(inspector_row(
                            t.t("dashboard.field_cpu").to_string(),
                            format!("{} vCPU", vm.cpu_cores),
                            None,
                            theme,
                        ))
                        .child(inspector_row(
                            t.t("dashboard.field_ram").to_string(),
                            if app.saved_settings.advanced_mode {
                                format!("{} MiB", vm.memory_mib)
                            } else {
                                format!("{} GiB", (vm.memory_mib / 1024).max(1))
                            },
                            None,
                            theme,
                        ))
                        .when(app.saved_settings.advanced_mode, |el| {
                            el.child(inspector_row(
                                t.t("dashboard.field_security").to_string(),
                                {
                                    let mut tags = vec![vm.firmware.label().to_string()];
                                    if vm.security.secure_boot {
                                        tags.push("Secure Boot".into());
                                    }
                                    if vm.security.tpm_enabled {
                                        tags.push("TPM 2.0".into());
                                    }
                                    tags.join(" · ")
                                },
                                None,
                                theme,
                            ))
                        }),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(inspector_section_header(
                            t.t("dashboard.section_storage").to_string(),
                            theme,
                        ))
                        .child(inspector_row(
                            t.t("dashboard.field_disk").to_string(),
                            if app.saved_settings.advanced_mode {
                                format!("{} GiB · {}", vm.disk_size_gib, vm.disk_format.as_str())
                            } else {
                                format!("{} GiB", vm.disk_size_gib)
                            },
                            None,
                            theme,
                        ))
                        .when(app.saved_settings.advanced_mode, |el| {
                            el.child(inspector_row(
                                t.t("dashboard.field_actual_size").to_string(),
                                inspector_disk_usage,
                                None,
                                theme,
                            ))
                        })
                        .when(!vm.extra_disks.is_empty(), |el| {
                            el.child(inspector_row(
                                t.t("dashboard.field_extra_disks").to_string(),
                                vm.extra_disks.len().to_string(),
                                None,
                                theme,
                            ))
                        })
                        .child(inspector_row(
                            t.t("dashboard.field_iso").to_string(),
                            iso_display,
                            None,
                            theme,
                        )),
                )
                .when(app.saved_settings.advanced_mode, |el| {
                    el.child(
                        div()
                            .flex()
                            .flex_col()
                            .child(inspector_section_header(
                                t.t("dashboard.section_network").to_string(),
                                theme,
                            ))
                            .child(inspector_row(
                                t.t("dashboard.field_nic").to_string(),
                                "user · e1000".to_string(),
                                None,
                                theme,
                            ))
                            .child(inspector_row(
                                t.t("dashboard.field_resolution").to_string(),
                                res_display,
                                None,
                                theme,
                            )),
                    )
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(inspector_section_header(
                            t.t("dashboard.section_utilities").to_string(),
                            theme,
                        ))
                        .when(app.saved_settings.advanced_mode, |el| {
                            el.child(command_preview_row(
                                "inspector-copy-qemu-cmd",
                                t.t("dashboard.view_command").to_string(),
                                t.t("dashboard.action_copy").to_string(),
                                theme,
                                on_app(cx, move |this, cx| {
                                    this.show_vm_command = true;
                                    this.copy_to_clipboard(
                                        cmd_for_copy.clone(),
                                        copied_notice.clone(),
                                        false,
                                        cx,
                                    );
                                }),
                            ))
                        })
                        .child(
                            div()
                                .id("inspector-open-folder")
                                .w_full()
                                .flex()
                                .items_center()
                                .justify_between()
                                .px(px(12.0))
                                .py(px(9.0))
                                .rounded(Tokens::RADIUS_MD)
                                .bg(theme.control_bg)
                                .border_1()
                                .border_color(theme.border)
                                .cursor_pointer()
                                .hover(move |s| s.bg(hover_bg))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(icon(
                                            "icons/folder.svg",
                                            px(14.0),
                                            theme.text_secondary,
                                        ))
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                .text_color(theme.text_primary)
                                                .child(t.t("dashboard.open_folder").to_string()),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_muted)
                                        .child(t.t("dashboard.action_open").to_string()),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_vm_folder(disk_path_for_folder.clone(), cx);
                                })),
                        )
                        .child({
                            let confirming_delete =
                                app.confirm_delete_vm_id.as_deref() == Some(vm.id.as_str());
                            let vm_id_request = vm.id.clone();
                            let vm_id_confirm = vm.id.clone();
                            let danger_hover = theme.danger_subtle;
                            if confirming_delete {
                                div()
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(button(
                                        "inspector-confirm-delete",
                                        t.t("dashboard.action_confirm_delete").to_string(),
                                        Some("icons/trash.svg"),
                                        ButtonVariant::Danger,
                                        theme,
                                        on_app(cx, move |this, cx| {
                                            this.confirm_delete_vm(vm_id_confirm.clone(), cx);
                                        }),
                                    ))
                                    .child(button(
                                        "inspector-cancel-delete",
                                        t.t("dashboard.action_cancel").to_string(),
                                        None,
                                        ButtonVariant::Secondary,
                                        theme,
                                        on_app(cx, |this, cx| this.cancel_delete_vm(cx)),
                                    ))
                                    .into_any_element()
                            } else {
                                div()
                                    .id("inspector-request-delete")
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .px(px(12.0))
                                    .py(px(9.0))
                                    .rounded(Tokens::RADIUS_MD)
                                    .bg(theme.control_bg)
                                    .border_1()
                                    .border_color(theme.border)
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(danger_hover))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(8.0))
                                            .child(icon(
                                                "icons/trash.svg",
                                                px(14.0),
                                                theme.danger,
                                            ))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(theme.danger)
                                                    .child(
                                                        t.t("dashboard.action_delete_vm")
                                                            .to_string(),
                                                    ),
                                            ),
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.request_delete_vm(vm_id_request.clone(), cx);
                                    }))
                                    .into_any_element()
                            }
                        }),
                ),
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

    div()
        .size_full()
        .flex()
        .child(render_inventory_pane(app, theme, cx))
        .child(if let Some(vm) = app.selected_vm().cloned() {
            let is_running = app.running_vm_ids.contains(&vm.id);
            let is_paused = is_running && app.paused_vm_ids.contains(&vm.id);
            let vm_id_start = vm.id.clone();
            let vm_id_pause = vm.id.clone();
            let vm_id_acpi = vm.id.clone();
            let vm_id_stop = vm.id.clone();
            let vm_id_restart = vm.id.clone();
            let status_label = if is_paused {
                t.t("dashboard.status_paused")
            } else if is_running {
                t.t("dashboard.status_running")
            } else {
                t.t("dashboard.status_stopped")
            };

            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .flex_col()
                .when_some(app.dashboard_notice.clone(), |el, notice| {
                    el.child(div().px(px(20.0)).pt(px(12.0)).child(banner(
                        notice.message,
                        notice.tone,
                        "icons/check-circle.svg",
                        theme,
                    )))
                })
                .child(
                    // VM Detail Header
                    div()
                        .px(px(24.0))
                        .py(px(14.0))
                        .border_b_1()
                        .border_color(theme.border)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(16.0))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(3.0))
                                .min_w_0()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(10.0))
                                        .child(
                                            div()
                                                .text_lg()
                                                .font_weight(gpui::FontWeight::BOLD)
                                                .text_color(theme.text_primary)
                                                .child(vm.name.clone()),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(6.0))
                                                .child(div().size(px(7.0)).rounded(px(999.0)).bg(
                                                    if is_paused {
                                                        theme.warning
                                                    } else if is_running {
                                                        theme.success
                                                    } else {
                                                        theme.text_muted
                                                    },
                                                ))
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(theme.text_secondary)
                                                        .child(status_label.to_string()),
                                                ),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(theme.text_muted)
                                        .child(vm.disk_path.display().to_string()),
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
                    // Horizontal tab bar matching 1.jpg
                    div()
                        .px(px(24.0))
                        .border_b_1()
                        .border_color(theme.border)
                        .flex()
                        .items_center()
                        .gap(px(22.0))
                        .child(tab_button(
                            "tab-general",
                            t.t("dashboard.tab_general").to_string().into(),
                            app.active_vm_tab == VmDetailTab::General,
                            theme,
                            VmDetailTab::General,
                            cx,
                        ))
                        .child(tab_button(
                            "tab-hardware",
                            t.t("dashboard.tab_hardware").to_string().into(),
                            app.active_vm_tab == VmDetailTab::Hardware,
                            theme,
                            VmDetailTab::Hardware,
                            cx,
                        ))
                        .child(tab_button(
                            "tab-storage",
                            t.t("dashboard.tab_storage").to_string().into(),
                            app.active_vm_tab == VmDetailTab::Storage,
                            theme,
                            VmDetailTab::Storage,
                            cx,
                        ))
                        .when(app.saved_settings.advanced_mode, |bar| {
                            bar.child(tab_button(
                                "tab-snapshots",
                                t.t("dashboard.tab_snapshots").to_string().into(),
                                app.active_vm_tab == VmDetailTab::Snapshots,
                                theme,
                                VmDetailTab::Snapshots,
                                cx,
                            ))
                            .child(tab_button(
                                "tab-network",
                                t.t("dashboard.tab_network").to_string().into(),
                                app.active_vm_tab == VmDetailTab::Network,
                                theme,
                                VmDetailTab::Network,
                                cx,
                            ))
                            .child(tab_button(
                                "tab-logs",
                                t.t("dashboard.tab_logs").to_string().into(),
                                app.active_vm_tab == VmDetailTab::Logs,
                                theme,
                                VmDetailTab::Logs,
                                cx,
                            ))
                            .child(tab_button(
                                "tab-advanced",
                                t.t("dashboard.tab_advanced").to_string().into(),
                                app.active_vm_tab == VmDetailTab::Advanced,
                                theme,
                                VmDetailTab::Advanced,
                                cx,
                            ))
                        }),
                )
                .child(match app.active_vm_tab {
                    VmDetailTab::General => {
                        render_general_tab(app, &vm, is_running, is_paused, theme, cx)
                            .into_any_element()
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
        })
}
