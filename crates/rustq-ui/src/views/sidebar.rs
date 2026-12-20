use gpui::{AnyElement, Context, IntoElement, SharedString, div, prelude::*, px};
use rustq_core::QemuDetectionReport;

use crate::app::{EngineScanState, RustQApp};
use crate::components::{icon, os_thumbnail};
use crate::theme::{ThemePalette, Tokens};
use crate::views::NavRoute;

#[allow(clippy::too_many_arguments)]
fn sidebar_nav_link(
    id: &'static str,
    icon_path: &'static str,
    label: String,
    active: bool,
    trailing: Option<AnyElement>,
    theme: &ThemePalette,
    route: NavRoute,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let fg = if active {
        theme.text_primary
    } else {
        theme.text_secondary
    };
    let icon_fg = if active {
        theme.text_primary
    } else {
        theme.text_muted
    };
    let bg = if active {
        theme.surface_elevated
    } else {
        gpui::transparent_black()
    };
    let border = if active {
        theme.border
    } else {
        gpui::transparent_black()
    };
    let hover_bg = if active {
        theme.surface_elevated
    } else {
        theme.surface_hover
    };
    let hover_fg = theme.text_primary;
    let shadow = if active {
        theme.shadow_elevated()
    } else {
        Vec::new()
    };

    div()
        .id(id)
        .w_full()
        .px(px(10.0))
        .py(px(7.0))
        .rounded(px(7.0))
        .bg(bg)
        .border_1()
        .border_color(border)
        .when(!shadow.is_empty(), |el| el.shadow(shadow))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .text_size(px(12.5))
        .font_weight(if active {
            gpui::FontWeight::MEDIUM
        } else {
            gpui::FontWeight::NORMAL
        })
        .text_color(fg)
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(9.0))
                .child(icon(icon_path, px(14.0), icon_fg))
                .child(div().flex_1().min_w_0().truncate().child(label)),
        )
        .when_some(trailing, |el, badge| el.child(badge))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.navigate(route, cx);
        }))
}

fn engine_status_indicator(app: &RustQApp, theme: &ThemePalette) -> AnyElement {
    let t = &app.translator;
    match &app.engine_state {
        EngineScanState::Completed(QemuDetectionReport::Found(inst)) => {
            let version = inst.version.trim_start_matches("QEMU ").trim().to_string();
            div()
                .flex()
                .items_center()
                .gap(px(5.0))
                .max_w(px(72.0))
                .min_w_0()
                .flex_shrink_0()
                .child(
                    div()
                        .size(px(6.0))
                        .rounded(Tokens::RADIUS_PILL)
                        .bg(theme.success)
                        .flex_shrink_0(),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(theme.text_muted)
                        .min_w_0()
                        .truncate()
                        .child(version),
                )
                .into_any_element()
        }
        EngineScanState::Completed(QemuDetectionReport::Missing { .. }) => div()
            .flex()
            .items_center()
            .gap(px(5.0))
            .flex_shrink_0()
            .child(
                div()
                    .size(px(6.0))
                    .rounded(Tokens::RADIUS_PILL)
                    .bg(theme.warning)
                    .flex_shrink_0(),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(theme.text_muted)
                    .child(t.t("ui.engine_missing_short").to_string()),
            )
            .into_any_element(),
        EngineScanState::Scanning => div()
            .flex_shrink_0()
            .text_size(px(11.0))
            .text_color(theme.text_muted)
            .child(t.t("ui.engine_scanning_short").to_string())
            .into_any_element(),
    }
}

/// Unified 252px floating inset sidebar matching `proto-design`:
/// Brand header + theme toggle, VM search, scrollable VM list with 56×36 OS thumbnails,
/// hairline divider, secondary navigation (`+ Nueva máquina`, `Descargas e ISOs`, `Ajustes`),
/// and bottom `Simple | Avanzado` segmented mode switch.
pub fn render_sidebar(
    app: &RustQApp,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let query = app
        .inventory_filter_input
        .read(cx)
        .value()
        .trim()
        .to_ascii_lowercase();

    let filtered_vms: Vec<_> = app
        .machines
        .iter()
        .filter(|vm| {
            query.is_empty()
                || vm.name.to_ascii_lowercase().contains(&query)
                || vm.id.to_ascii_lowercase().contains(&query)
        })
        .collect();

    let theme_icon = if theme.is_dark {
        "icons/sun.svg"
    } else {
        "icons/moon.svg"
    };
    let search_bg = if theme.is_dark {
        theme.control_bg
    } else {
        theme.surface
    };
    let hover_bg = theme.surface_hover;
    let text_primary = theme.text_primary;
    let is_advanced = app.saved_settings.advanced_mode;

    div()
        .w(Tokens::SIDEBAR_WIDTH)
        .h_full()
        .flex_shrink_0()
        .relative()
        .overflow_hidden()
        .rounded(Tokens::RADIUS_SIDEBAR)
        .bg(theme.sidebar_bg)
        .border_1()
        .border_color(theme.border)
        .pt(px(14.0))
        .pb(px(12.0))
        .px(px(12.0))
        .flex()
        .flex_col()
        .gap(px(12.0))
        // 1px top specular highlight
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(px(1.0))
                .bg(theme.top_specular),
        )
        // Brand row: chip logo + RustQ + theme toggle
        .child(
            div()
                .px(px(4.0))
                .flex()
                .items_center()
                .justify_between()
                .flex_shrink_0()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(9.0))
                        .child(icon("icons/logo.svg", px(20.0), theme.text_primary))
                        .child(
                            div()
                                .text_size(px(15.5))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .child(t.t("app.name").to_string()),
                        ),
                )
                .child(
                    div()
                        .id("sidebar-theme-toggle")
                        .size(px(26.0))
                        .rounded(Tokens::RADIUS_SM)
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover_bg).text_color(text_primary))
                        .child(icon(theme_icon, px(15.0), theme.text_secondary))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.toggle_theme_quick(window, cx);
                        })),
                ),
        )
        // Search box
        .child(
            div()
                .h(px(32.0))
                .flex_shrink_0()
                .px(px(10.0))
                .rounded(Tokens::RADIUS_CONTROL)
                .bg(search_bg)
                .border_1()
                .border_color(theme.border)
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(icon("icons/search.svg", px(13.5), theme.text_muted))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(app.inventory_filter_input.clone()),
                ),
        )
        // Scrollable VM list
        .child(
            div()
                .id("sidebar-vm-list")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .when(filtered_vms.is_empty(), |el| {
                    el.child(
                        div()
                            .px(px(8.0))
                            .py(px(14.0))
                            .text_size(px(12.0))
                            .text_color(theme.text_muted)
                            .child(if app.machines.is_empty() {
                                t.t("dashboard.empty_title").to_string()
                            } else {
                                t.t("dashboard.no_matching_vms").to_string()
                            }),
                    )
                })
                .children(filtered_vms.into_iter().map(|vm| {
                    let vm_id = vm.id.clone();
                    let is_selected = app.route == NavRoute::Dashboard
                        && app.selected_vm_id.as_deref() == Some(vm.id.as_str());
                    let is_running = app.running_vm_ids.contains(&vm.id);
                    let is_paused = app.paused_vm_ids.contains(&vm.id);

                    let (dot_color, status_text) = if is_paused {
                        (theme.warning, t.t("dashboard.status_paused").to_string())
                    } else if is_running {
                        (theme.success, t.t("dashboard.status_running").to_string())
                    } else {
                        (
                            theme.text_muted.opacity(0.6),
                            t.t("dashboard.status_stopped").to_string(),
                        )
                    };

                    let row_bg = if is_selected {
                        theme.surface_elevated
                    } else {
                        gpui::transparent_black()
                    };
                    let row_border = if is_selected {
                        theme.border
                    } else {
                        gpui::transparent_black()
                    };
                    let row_hover = if is_selected {
                        theme.surface_elevated
                    } else {
                        theme.surface_hover
                    };
                    let row_shadow = if is_selected {
                        theme.shadow_elevated()
                    } else {
                        Vec::new()
                    };

                    div()
                        .id(SharedString::from(format!("sidebar-vm-{}", vm.id)))
                        .w_full()
                        .px(px(10.0))
                        .py(px(9.0))
                        .rounded(Tokens::RADIUS_PANEL)
                        .bg(row_bg)
                        .border_1()
                        .border_color(row_border)
                        .when(!row_shadow.is_empty(), |el| el.shadow(row_shadow))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
                        .cursor_pointer()
                        .hover(move |s| s.bg(row_hover))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(3.0))
                                .child(
                                    div()
                                        .text_size(px(13.5))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(theme.text_primary)
                                        .truncate()
                                        .min_w_0()
                                        .child(vm.name.clone()),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(
                                            div()
                                                .size(px(6.0))
                                                .rounded(Tokens::RADIUS_PILL)
                                                .bg(dot_color)
                                                .flex_shrink_0(),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.5))
                                                .text_color(theme.text_muted)
                                                .truncate()
                                                .min_w_0()
                                                .child(status_text),
                                        ),
                                ),
                        )
                        .child(os_thumbnail(
                            vm.guest_os,
                            &vm.name,
                            Tokens::THUMB_W,
                            Tokens::THUMB_H,
                            Tokens::RADIUS_SM,
                        ))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.route = NavRoute::Dashboard;
                            this.select_vm(vm_id.clone(), cx);
                        }))
                })),
        )
        // Hairline divider
        .child(
            div()
                .h(px(1.0))
                .mx(px(2.0))
                .flex_shrink_0()
                .bg(theme.border_subtle),
        )
        // Secondary navigation links
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .flex_shrink_0()
                .child(sidebar_nav_link(
                    "sb-nav-create",
                    "icons/plus.svg",
                    t.t("nav.create_vm").to_string(),
                    app.route == NavRoute::CreateVm,
                    None,
                    theme,
                    NavRoute::CreateVm,
                    cx,
                ))
                .child(sidebar_nav_link(
                    "sb-nav-downloads",
                    "icons/cpu.svg",
                    t.t("nav.downloads").to_string(),
                    app.route == NavRoute::Downloads,
                    Some(engine_status_indicator(app, theme)),
                    theme,
                    NavRoute::Downloads,
                    cx,
                ))
                .child(sidebar_nav_link(
                    "sb-nav-settings",
                    "icons/settings.svg",
                    t.t("nav.settings").to_string(),
                    app.route == NavRoute::Settings,
                    None,
                    theme,
                    NavRoute::Settings,
                    cx,
                )),
        )
        // Bottom segmented Simple | Avanzado control
        .child(
            div()
                .flex_shrink_0()
                .p(px(3.0))
                .rounded(px(9.0))
                .bg(theme.control_bg)
                .border_1()
                .border_color(theme.border_subtle)
                .flex()
                .items_center()
                .gap(px(2.0))
                .child(mode_seg_button(
                    "mode-seg-simple",
                    t.t("mode.simple").to_string(),
                    !is_advanced,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        if this.saved_settings.advanced_mode {
                            this.toggle_advanced_mode(cx);
                        }
                    }),
                ))
                .child(mode_seg_button(
                    "mode-seg-advanced",
                    t.t("mode.advanced").to_string(),
                    is_advanced,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        if !this.saved_settings.advanced_mode {
                            this.toggle_advanced_mode(cx);
                        }
                    }),
                )),
        )
}

fn mode_seg_button(
    id: &'static str,
    label: String,
    active: bool,
    theme: &ThemePalette,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let bg = if active {
        theme.surface_elevated
    } else {
        gpui::transparent_black()
    };
    let border = if active {
        theme.border
    } else {
        gpui::transparent_black()
    };
    let fg = if active {
        theme.text_primary
    } else {
        theme.text_secondary
    };
    let hover_bg = if active {
        theme.surface_elevated
    } else {
        theme.surface_hover
    };
    let shadow = if active {
        theme.shadow_elevated()
    } else {
        Vec::new()
    };

    div()
        .id(id)
        .flex_1()
        .h(px(27.0))
        .rounded(Tokens::RADIUS_SM)
        .bg(bg)
        .border_1()
        .border_color(border)
        .when(!shadow.is_empty(), |el| el.shadow(shadow))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(12.0))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(fg)
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .child(label)
        .on_click(on_click)
}
