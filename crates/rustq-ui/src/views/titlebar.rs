use gpui::{
    Context, IntoElement, MouseButton, SharedString, Window, WindowControlArea, div, prelude::*, px,
};

use crate::app::RustQApp;
use crate::components::{icon, segmented_control};
use crate::theme::{ThemePalette, Tokens};
use crate::views::NavRoute;

/// Integrated 38px frameless top workstation chrome aligned with the 252px unified sidebar.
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
    let active_vm_name = if app.route == NavRoute::Dashboard {
        app.selected_vm().map(|vm| vm.name.clone())
    } else {
        None
    };

    let hover_bg = theme.surface_hover;
    let danger_bg = theme.danger;
    let text_secondary = theme.text_secondary;
    let text_on_accent = theme.text_on_accent;
    let mode_options = [
        (false, SharedString::from(t.t("mode.simple").to_string())),
        (true, SharedString::from(t.t("mode.advanced").to_string())),
    ];

    div()
        .h(Tokens::TITLEBAR_HEIGHT)
        .w_full()
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_between()
        .bg(theme.titlebar_bg)
        .border_b_1()
        .border_color(theme.border)
        .child(
            // Left brand header snapped to the 252px unified sidebar width
            div()
                .w(Tokens::INVENTORY_WIDTH)
                .h_full()
                .flex_shrink_0()
                .px(px(14.0))
                .border_r_1()
                .border_color(theme.border)
                .flex()
                .items_center()
                .gap(px(8.0))
                .window_control_area(WindowControlArea::Drag)
                .child(
                    div()
                        .size(px(20.0))
                        .rounded(Tokens::RADIUS_SM)
                        .bg(theme.surface_elevated)
                        .border_1()
                        .border_color(theme.border_strong)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(11.0))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(theme.text_primary)
                        .child("Q"),
                )
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child(t.t("app.name").to_string()),
                ),
        )
        .child(
            // Center draggable breadcrumb strip
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .px(px(16.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .window_control_area(WindowControlArea::Drag)
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .flex_shrink_0()
                        .child(route_label.to_string()),
                )
                .when_some(active_vm_name, |el, name| {
                    el.child(
                        div()
                            .text_xs()
                            .text_color(theme.border_strong)
                            .flex_shrink_0()
                            .child("/"),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.text_primary)
                            .child(name),
                    )
                }),
        )
        .child(
            // Right cluster: Simple | Advanced segmented switch + native window controls
            div()
                .flex()
                .items_center()
                .h_full()
                .flex_shrink_0()
                .child(
                    div()
                        .pr(px(12.0))
                        .flex()
                        .items_center()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(segmented_control(
                            "titlebar-mode",
                            &mode_options,
                            app.saved_settings.advanced_mode,
                            theme,
                            {
                                let current = app.saved_settings.advanced_mode;
                                let ent = cx.entity().clone();
                                move |next, _window, cx| {
                                    if next != current {
                                        ent.update(cx, |this, cx| this.toggle_advanced_mode(cx));
                                    }
                                }
                            },
                        )),
                )
                .child(
                    div()
                        .id("win-minimize")
                        .w(px(38.0))
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .window_control_area(WindowControlArea::Min)
                        .hover(move |s| s.bg(hover_bg))
                        .child(icon("icons/minus.svg", px(13.0), text_secondary))
                        .on_click(|_, window, _| window.minimize_window()),
                )
                .child(
                    div()
                        .id("win-maximize")
                        .w(px(38.0))
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .window_control_area(WindowControlArea::Max)
                        .hover(move |s| s.bg(hover_bg))
                        .child(icon("icons/square.svg", px(11.0), text_secondary))
                        .on_click(|_, window, _| window.zoom_window()),
                )
                .child(
                    div()
                        .id("win-close")
                        .w(px(40.0))
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .window_control_area(WindowControlArea::Close)
                        .hover(move |s| s.bg(danger_bg).text_color(text_on_accent))
                        .child(icon("icons/x.svg", px(13.0), text_secondary))
                        .on_click(|_, window, _| window.remove_window()),
                ),
        )
}
