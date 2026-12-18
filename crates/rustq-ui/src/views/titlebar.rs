use gpui::{Context, IntoElement, Window, WindowControlArea, div, prelude::*, px};

use crate::app::RustQApp;
use crate::components::icon;
use crate::theme::{ThemePalette, Tokens};
use crate::views::NavRoute;

pub fn render_titlebar(
    app: &RustQApp,
    theme: &ThemePalette,
    _window: &mut Window,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let route_label = match app.route {
        NavRoute::Dashboard => t.t("nav.dashboard"),
        NavRoute::CreateVm => t.t("nav.create_vm"),
        NavRoute::Downloads => t.t("nav.downloads"),
        NavRoute::Settings => t.t("nav.settings"),
    };

    let hover_bg = theme.surface_hover;
    let danger_bg = theme.danger;
    let text_secondary = theme.text_secondary;
    let text_on_accent = theme.text_on_accent;

    div()
        .h(Tokens::TITLEBAR_HEIGHT)
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .bg(theme.titlebar_bg)
        .border_b_1()
        .border_color(theme.border)
        .child(
            // Draggable left + center titlebar area
            div()
                .flex_1()
                .h_full()
                .flex()
                .items_center()
                .window_control_area(WindowControlArea::Drag)
                .child(
                    // Rust orange R mark aligned with the 44px left icon rail
                    div()
                        .w(Tokens::RAIL_WIDTH)
                        .h_full()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_base()
                        .font_weight(gpui::FontWeight::EXTRA_BOLD)
                        .text_color(theme.accent)
                        .child("R"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .pl(px(8.0))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(theme.text_primary)
                                .child(t.t("app.name").to_string()),
                        )
                        .child(div().text_xs().text_color(theme.border_strong).child("/"))
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_muted)
                                .child(route_label.to_string()),
                        ),
                ),
        )
        .child(
            // Quick Simple / Advanced Mode toggle pill
            div().pr(px(10.0)).flex().items_center().child(
                div()
                    .id("titlebar-mode-toggle")
                    .px(px(8.0))
                    .py(px(3.0))
                    .rounded(px(999.0))
                    .bg(if app.saved_settings.advanced_mode {
                        theme.accent_subtle
                    } else {
                        theme.control_bg
                    })
                    .border_1()
                    .border_color(if app.saved_settings.advanced_mode {
                        theme.accent
                    } else {
                        theme.border
                    })
                    .text_size(px(10.5))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(if app.saved_settings.advanced_mode {
                        theme.accent
                    } else {
                        theme.text_secondary
                    })
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .child(if app.saved_settings.advanced_mode {
                        t.t("mode.advanced").to_string()
                    } else {
                        t.t("mode.simple").to_string()
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.toggle_advanced_mode(cx);
                    })),
            ),
        )
        .child(
            // Custom frameless window controls (Windows / Linux friendly)
            div()
                .flex()
                .items_center()
                .h_full()
                .child(
                    div()
                        .id("win-minimize")
                        .w(px(40.0))
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover_bg))
                        .child(icon("icons/minus.svg", px(13.0), text_secondary))
                        .on_click(|_, window, _| window.minimize_window()),
                )
                .child(
                    div()
                        .id("win-maximize")
                        .w(px(40.0))
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover_bg))
                        .child(icon("icons/square.svg", px(11.0), text_secondary))
                        .on_click(|_, window, _| window.zoom_window()),
                )
                .child(
                    div()
                        .id("win-close")
                        .w(px(42.0))
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |s| s.bg(danger_bg).text_color(text_on_accent))
                        .child(icon("icons/x.svg", px(13.0), text_secondary))
                        .on_click(|_, window, _| window.remove_window()),
                ),
        )
}
