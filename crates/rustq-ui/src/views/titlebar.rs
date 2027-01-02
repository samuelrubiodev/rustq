use gpui::{Context, IntoElement, Window, WindowControlArea, div, prelude::*, px};

use crate::app::RustQApp;
use crate::components::icon;
use crate::theme::{ThemePalette, Tokens};

/// 30px frameless adaptive window chrome matching `proto-design`.
/// Displays only the clean application name (`RustQ`) while preserving native
/// `WindowControlArea` drag and window control regions for Windows/Linux CSD.
pub fn render_titlebar(
    _app: &RustQApp,
    theme: &ThemePalette,
    _window: &mut Window,
    _cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let hover_bg = theme.surface_hover;
    let text_secondary = theme.text_secondary;
    let text_primary = theme.text_primary;
    let close_hover_bg = theme.danger;
    let close_hover_fg = theme.text_on_accent;

    div()
        .h(Tokens::CHROME_HEIGHT)
        .w_full()
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_between()
        .pl(px(14.0))
        .pr(px(6.0))
        .bg(theme.app_bg)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .items_center()
                .window_control_area(WindowControlArea::Drag)
                .when(cfg!(target_os = "macos"), |el| el.pl(px(72.0)))
                .child(
                    div()
                        .text_size(Tokens::TEXT_SM)
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.text_secondary)
                        .truncate()
                        .min_w_0()
                        .child("RustQ"),
                ),
        )
        .when(!cfg!(target_os = "macos"), |el| {
            el.child(
                div()
                    .flex()
                    .items_center()
                    .gap(Tokens::GAP_2XS)
                    .flex_shrink_0()
                    .child(
                        div()
                            .id("win-minimize")
                            .w(px(34.0))
                            .h(px(24.0))
                            .rounded(Tokens::RADIUS_SM)
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .window_control_area(WindowControlArea::Min)
                            .hover(move |s| s.bg(hover_bg).text_color(text_primary))
                            .child(icon("icons/minus.svg", px(12.0), text_secondary))
                            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                                cx.stop_propagation();
                            })
                            .on_click(|_, window, _| window.minimize_window()),
                    )
                    .child(
                        div()
                            .id("win-maximize")
                            .w(px(34.0))
                            .h(px(24.0))
                            .rounded(Tokens::RADIUS_SM)
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .window_control_area(WindowControlArea::Max)
                            .hover(move |s| s.bg(hover_bg).text_color(text_primary))
                            .child(icon("icons/square.svg", px(10.5), text_secondary))
                            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                                cx.stop_propagation();
                            })
                            .on_click(|_, window, _| window.zoom_window()),
                    )
                    .child(
                        div()
                            .id("win-close")
                            .w(px(34.0))
                            .h(px(24.0))
                            .rounded(Tokens::RADIUS_SM)
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .window_control_area(WindowControlArea::Close)
                            .hover(move |s| s.bg(close_hover_bg).text_color(close_hover_fg))
                            .child(icon("icons/x.svg", px(12.0), text_secondary))
                            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                                cx.stop_propagation();
                            })
                            .on_click(|_, window, _| window.remove_window()),
                    ),
            )
        })
}
