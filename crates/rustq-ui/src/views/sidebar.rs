use gpui::{Context, IntoElement, div, prelude::*, px};
use rustq_core::QemuDetectionReport;

use crate::app::{EngineScanState, RustQApp};
use crate::components::icon;
use crate::theme::{ThemePalette, Tokens};
use crate::views::NavRoute;

fn rail_button(
    id: &'static str,
    icon_path: &'static str,
    active: bool,
    theme: &ThemePalette,
    route: NavRoute,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let fg = if active {
        theme.text_primary
    } else {
        theme.text_muted
    };
    let hover_bg = theme.surface_hover;
    let hover_fg = theme.text_primary;
    let accent = theme.accent;

    div()
        .id(id)
        .relative()
        .w_full()
        .h(px(40.0))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
        .when(active, |el| {
            el.child(
                div()
                    .absolute()
                    .left_0()
                    .top(px(8.0))
                    .bottom(px(8.0))
                    .w(px(2.0))
                    .bg(accent),
            )
        })
        .child(icon(icon_path, px(17.0), fg))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.navigate(route, cx);
        }))
}

/// 44px slim vertical icon rail matching the reference layout.
pub fn render_sidebar(
    app: &RustQApp,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    div()
        .w(Tokens::RAIL_WIDTH)
        .h_full()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .justify_between()
        .bg(theme.sidebar_bg)
        .border_r_1()
        .border_color(theme.border)
        .py(px(6.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(rail_button(
                    "nav-dashboard",
                    "icons/monitor.svg",
                    app.route == NavRoute::Dashboard,
                    theme,
                    NavRoute::Dashboard,
                    cx,
                ))
                .child(rail_button(
                    "nav-create-vm",
                    "icons/plus-square.svg",
                    app.route == NavRoute::CreateVm,
                    theme,
                    NavRoute::CreateVm,
                    cx,
                ))
                .child(rail_button(
                    "nav-downloads",
                    "icons/download.svg",
                    app.route == NavRoute::Downloads,
                    theme,
                    NavRoute::Downloads,
                    cx,
                )),
        )
        .child(rail_button(
            "nav-settings",
            "icons/settings.svg",
            app.route == NavRoute::Settings,
            theme,
            NavRoute::Settings,
            cx,
        ))
}

/// 28px bottom status bar displaying live QEMU version, storage path, host specs, and app version.
pub fn render_statusbar(app: &RustQApp, theme: &ThemePalette) -> impl IntoElement {
    let t = &app.translator;

    let (dot_color, qemu_label) = match &app.engine_state {
        EngineScanState::Scanning => (theme.info, t.t("app.engine_scanning").to_string()),
        EngineScanState::Completed(QemuDetectionReport::Found(inst)) => (
            theme.success,
            format!("QEMU {}", inst.version.trim_start_matches("QEMU ")),
        ),
        EngineScanState::Completed(QemuDetectionReport::Missing { .. }) => {
            (theme.warning, t.t("app.engine_missing").to_string())
        }
    };

    let storage_path = app.saved_settings.vm_storage_dir.display().to_string();
    let host_text = format!(
        "Host: {} {} · {} vCPU",
        app.capabilities.os_name, app.capabilities.arch, app.capabilities.logical_cpus
    );

    div()
        .h(Tokens::STATUSBAR_HEIGHT)
        .w_full()
        .flex_shrink_0()
        .px(px(12.0))
        .bg(theme.statusbar_bg)
        .border_t_1()
        .border_color(theme.border)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.0))
        .text_size(px(11.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .min_w_0()
                .overflow_hidden()
                .child(div().size(px(6.0)).rounded(px(999.0)).bg(dot_color))
                .child(
                    div()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.text_secondary)
                        .flex_shrink_0()
                        .child(qemu_label),
                )
                .child(div().text_color(theme.border_strong).child("|"))
                .child(
                    div()
                        .text_color(theme.text_muted)
                        .min_w_0()
                        .overflow_hidden()
                        .child(storage_path),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .flex_shrink_0()
                .child(div().text_color(theme.text_muted).child(host_text))
                .child(div().text_color(theme.border_strong).child("|"))
                .child(
                    div()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.text_secondary)
                        .child("RustQ v0.1.0"),
                ),
        )
}
