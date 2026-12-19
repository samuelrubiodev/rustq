use gpui::{Context, IntoElement, SharedString, div, prelude::*, px};
use rustq_core::{AcceleratorKind, Architecture, QemuDetectionReport, VmSpec, VmStatus};

use crate::app::{EngineScanState, InventoryStatusFilter, RustQApp};
use crate::components::{Tone, icon, segmented_control, status_dot};
use crate::theme::{ThemePalette, Tokens, mono_font_family};
use crate::views::NavRoute;

fn arch_label(arch: Architecture) -> &'static str {
    match arch {
        Architecture::X86_64 => "x86_64",
        Architecture::Aarch64 => "aarch64",
    }
}

fn short_tag(vm: &VmSpec, host_accels: &[AcceleratorKind]) -> &'static str {
    match vm.architecture {
        Architecture::Aarch64 => "virt",
        Architecture::X86_64 => match vm.accelerator.resolve(host_accels) {
            AcceleratorKind::Whpx => "WHPX",
            AcceleratorKind::Kvm => "KVM",
            AcceleratorKind::Hvf => "HVF",
            _ => "TCG",
        },
    }
}

fn status_tone(status: VmStatus) -> Tone {
    match status {
        VmStatus::Running => Tone::Success,
        VmStatus::Paused | VmStatus::Starting => Tone::Warning,
        VmStatus::Error => Tone::Danger,
        VmStatus::Stopped => Tone::Neutral,
    }
}

fn nav_footer_row(
    id: &'static str,
    icon_path: &'static str,
    label: SharedString,
    active: bool,
    theme: &ThemePalette,
    route: NavRoute,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let fg = if active {
        theme.text_primary
    } else {
        theme.text_secondary
    };
    let bg = if active {
        theme.surface_selected
    } else {
        gpui::transparent_black()
    };
    let hover_bg = if active {
        theme.surface_selected
    } else {
        theme.surface_hover
    };
    let hover_fg = theme.text_primary;
    let accent = theme.accent;

    div()
        .id(id)
        .relative()
        .w_full()
        .h(px(30.0))
        .px(px(10.0))
        .rounded(Tokens::RADIUS_MD)
        .bg(bg)
        .flex()
        .items_center()
        .gap(px(9.0))
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
        .when(active, |el| {
            el.child(
                div()
                    .absolute()
                    .left(px(0.0))
                    .top(px(6.0))
                    .bottom(px(6.0))
                    .w(px(2.0))
                    .rounded(Tokens::RADIUS_PILL)
                    .bg(accent),
            )
        })
        .child(icon(icon_path, px(14.0), fg))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_xs()
                .font_weight(if active {
                    gpui::FontWeight::SEMIBOLD
                } else {
                    gpui::FontWeight::MEDIUM
                })
                .text_color(fg)
                .child(label),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.navigate(route, cx);
        }))
}

/// Unified 252px workstation sidebar merging VM inventory, quick creation, workspace navigation,
/// and live QEMU/host footer telemetry (replacing the old 44px icon rail + separate inventory + bottom bar).
pub fn render_sidebar(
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

    let filtered_vms: Vec<&VmSpec> = app
        .machines
        .iter()
        .filter(|vm| {
            let status = app.vm_status(&vm.id);
            let status_match = match app.inventory_status_filter {
                InventoryStatusFilter::All => true,
                InventoryStatusFilter::Running => {
                    matches!(
                        status,
                        VmStatus::Running | VmStatus::Paused | VmStatus::Starting
                    )
                }
                InventoryStatusFilter::Stopped => {
                    matches!(status, VmStatus::Stopped | VmStatus::Error)
                }
            };
            if !status_match {
                return false;
            }
            if filter_query.is_empty() {
                return true;
            }
            vm.name.to_lowercase().contains(&filter_query)
                || vm.id.to_lowercase().contains(&filter_query)
                || arch_label(vm.architecture).contains(&filter_query)
        })
        .collect();

    let filter_options = [
        (
            InventoryStatusFilter::All,
            SharedString::from(t.t("dashboard.filter_all").to_string()),
        ),
        (
            InventoryStatusFilter::Running,
            SharedString::from(t.t("dashboard.filter_running").to_string()),
        ),
        (
            InventoryStatusFilter::Stopped,
            SharedString::from(t.t("dashboard.filter_stopped").to_string()),
        ),
    ];

    let (qemu_tone, qemu_label) = match &app.engine_state {
        EngineScanState::Scanning => (Tone::Info, t.t("app.engine_scanning").to_string()),
        EngineScanState::Completed(QemuDetectionReport::Found(inst)) => (
            Tone::Success,
            format!("QEMU {}", inst.version.trim_start_matches("QEMU ")),
        ),
        EngineScanState::Completed(QemuDetectionReport::Missing { .. }) => {
            (Tone::Warning, t.t("app.engine_missing").to_string())
        }
    };

    let host_summary = match app.capabilities.total_memory_gib() {
        Some(gib) => format!("{}c · {}G", app.capabilities.logical_cpus, gib),
        None => format!("{}c", app.capabilities.logical_cpus),
    };

    let accent = theme.accent;
    let accent_hover = theme.accent_hover;
    let text_on_accent = theme.text_on_accent;
    let hover_bg = theme.surface_hover;
    let is_create_active = app.route == NavRoute::CreateVm;

    div()
        .w(Tokens::INVENTORY_WIDTH)
        .h_full()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .bg(theme.sidebar_bg)
        .border_r_1()
        .border_color(theme.border)
        .child(
            // Zone A: Header + global "+ New" primary CTA
            div()
                .px(px(12.0))
                .pt(px(12.0))
                .pb(px(10.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .min_w_0()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_secondary)
                                .child(t.t("dashboard.inventory_title").to_string()),
                        )
                        .child(
                            div()
                                .px(px(5.0))
                                .py(px(1.0))
                                .rounded(Tokens::RADIUS_SM)
                                .bg(theme.surface)
                                .font_family(mono_font_family())
                                .text_size(px(10.0))
                                .text_color(theme.text_muted)
                                .child(app.machines.len().to_string()),
                        ),
                )
                .child(
                    div()
                        .id("sidebar-new-vm")
                        .px(px(9.0))
                        .py(px(4.0))
                        .rounded(Tokens::RADIUS_SM)
                        .bg(if is_create_active {
                            accent_hover
                        } else {
                            accent
                        })
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .text_size(px(11.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(text_on_accent)
                        .cursor_pointer()
                        .hover(move |s| s.bg(accent_hover))
                        .child(icon("icons/plus.svg", px(11.0), text_on_accent))
                        .child(t.t("dashboard.action_new_short").to_string())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.navigate(NavRoute::CreateVm, cx);
                        })),
                ),
        )
        .child(
            // Zone B: Search input + segmented status filter
            div()
                .px(px(10.0))
                .pb(px(10.0))
                .border_b_1()
                .border_color(theme.border_subtle)
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .px(px(8.0))
                        .py(px(2.0))
                        .rounded(Tokens::RADIUS_MD)
                        .bg(theme.control_bg)
                        .border_1()
                        .border_color(theme.border)
                        .child(icon("icons/search.svg", px(12.0), theme.text_muted))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(app.inventory_filter_input.clone()),
                        ),
                )
                .child(segmented_control(
                    "sidebar-filter",
                    &filter_options,
                    app.inventory_status_filter,
                    theme,
                    {
                        let entity = cx.entity().clone();
                        move |next, _, cx| {
                            entity.update(cx, |this, cx| {
                                this.set_inventory_status_filter(next, cx);
                            });
                        }
                    },
                )),
        )
        .child(
            // Zone C: Scrollable dense VM inventory list
            div()
                .id("vm-inventory-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .px(px(6.0))
                .py(px(6.0))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .when(filtered_vms.is_empty(), |el| {
                    el.child(
                        div()
                            .px(px(10.0))
                            .py(px(16.0))
                            .text_xs()
                            .text_color(theme.text_muted)
                            .child(t.t("dashboard.empty_badge").to_string()),
                    )
                })
                .children(filtered_vms.into_iter().map(|vm| {
                    let vm_id = vm.id.clone();
                    let is_selected = app.route == NavRoute::Dashboard
                        && app.selected_vm_id.as_deref() == Some(vm.id.as_str());
                    let status = app.vm_status(&vm.id);
                    let row_bg = if is_selected {
                        theme.surface_selected
                    } else {
                        gpui::transparent_black()
                    };
                    let row_hover = if is_selected {
                        theme.surface_selected
                    } else {
                        hover_bg
                    };
                    let spec_summary = format!(
                        "{}c · {}G · {}",
                        vm.cpu_cores,
                        (vm.memory_mib / 1024).max(1),
                        short_tag(vm, &app.capabilities.available_accelerators),
                    );

                    div()
                        .id(SharedString::from(format!("inv-vm-{}", vm.id)))
                        .relative()
                        .w_full()
                        .px(px(10.0))
                        .py(px(7.0))
                        .rounded(Tokens::RADIUS_MD)
                        .bg(row_bg)
                        .cursor_pointer()
                        .hover(move |s| s.bg(row_hover))
                        .when(is_selected, |el| {
                            el.child(
                                div()
                                    .absolute()
                                    .left(px(0.0))
                                    .top(px(7.0))
                                    .bottom(px(7.0))
                                    .w(px(2.0))
                                    .rounded(Tokens::RADIUS_PILL)
                                    .bg(accent),
                            )
                        })
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .min_w_0()
                                        .child(status_dot(status_tone(status), px(7.0), theme))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .truncate()
                                                .text_xs()
                                                .font_weight(if is_selected {
                                                    gpui::FontWeight::SEMIBOLD
                                                } else {
                                                    gpui::FontWeight::MEDIUM
                                                })
                                                .text_color(theme.text_primary)
                                                .child(vm.name.clone()),
                                        ),
                                )
                                .child(
                                    div()
                                        .pl(px(15.0))
                                        .font_family(mono_font_family())
                                        .text_size(px(10.5))
                                        .text_color(theme.text_muted)
                                        .truncate()
                                        .child(spec_summary),
                                ),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.select_vm(vm_id.clone(), cx);
                        }))
                })),
        )
        .child(
            // Zone D: Pinned bottom workspace nav + compact QEMU/host footer
            div()
                .flex_shrink_0()
                .border_t_1()
                .border_color(theme.border)
                .p(px(6.0))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(nav_footer_row(
                    "nav-downloads",
                    "icons/download.svg",
                    SharedString::from(t.t("nav.downloads").to_string()),
                    app.route == NavRoute::Downloads,
                    theme,
                    NavRoute::Downloads,
                    cx,
                ))
                .child(nav_footer_row(
                    "nav-settings",
                    "icons/settings.svg",
                    SharedString::from(t.t("nav.settings").to_string()),
                    app.route == NavRoute::Settings,
                    theme,
                    NavRoute::Settings,
                    cx,
                ))
                .child(
                    div()
                        .id("sidebar-qemu-footer")
                        .mt(px(4.0))
                        .pt(px(8.0))
                        .pb(px(4.0))
                        .px(px(10.0))
                        .border_t_1()
                        .border_color(theme.border_subtle)
                        .rounded(Tokens::RADIUS_SM)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover_bg))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .min_w_0()
                                .child(status_dot(qemu_tone, px(6.0), theme))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .font_family(mono_font_family())
                                        .text_size(px(10.5))
                                        .text_color(theme.text_secondary)
                                        .child(qemu_label),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .font_family(mono_font_family())
                                .text_size(px(10.0))
                                .text_color(theme.text_muted)
                                .child(host_summary),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.navigate(NavRoute::Downloads, cx);
                        })),
                ),
        )
}
