use gpui::{Context, IntoElement, Window, WindowControlArea, div, prelude::*, px};
use rustq_core::{QemuDetectionReport, StorageMode};

use crate::app::{EngineScanState, RustQApp};
use crate::components::{Tone, badge, icon};
use crate::theme::{ThemePalette, Tokens};

pub fn render_titlebar(
    app: &RustQApp,
    theme: &ThemePalette,
    _window: &mut Window,
    _cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;

    let mode_label = match app.services.platform.directories().mode {
        StorageMode::Portable => t.t("app.mode_portable"),
        StorageMode::Standard => t.t("app.mode_standard"),
    };

    let (engine_label, engine_tone) = match &app.engine_state {
        EngineScanState::Scanning => (t.t("app.engine_scanning"), Tone::Info),
        EngineScanState::Completed(QemuDetectionReport::Found(_)) => {
            (t.t("app.engine_ready"), Tone::Success)
        }
        EngineScanState::Completed(QemuDetectionReport::Missing { .. }) => {
            (t.t("app.engine_missing"), Tone::Warning)
        }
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
        .border_color(theme.border_subtle)
        .child(
            // Draggable left + center titlebar area
            div()
                .flex_1()
                .h_full()
                .flex()
                .items_center()
                .gap(px(10.0))
                .px(px(14.0))
                .window_control_area(WindowControlArea::Drag)
                .child(
                    div()
                        .size(px(24.0))
                        .rounded(Tokens::RADIUS_SM)
                        .bg(theme.accent_subtle)
                        .border_1()
                        .border_color(theme.accent_border)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon("icons/logo.svg", px(14.0), theme.accent)),
                )
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child(t.t("app.name").to_string()),
                )
                .child(badge(mode_label.to_string(), Tone::Neutral, theme))
                .child(badge(engine_label.to_string(), engine_tone, theme)),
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
                        .w(px(42.0))
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover_bg))
                        .child(icon("icons/minus.svg", px(14.0), text_secondary))
                        .on_click(|_, window, _| window.minimize_window()),
                )
                .child(
                    div()
                        .id("win-maximize")
                        .w(px(42.0))
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover_bg))
                        .child(icon("icons/square.svg", px(12.0), text_secondary))
                        .on_click(|_, window, _| window.zoom_window()),
                )
                .child(
                    div()
                        .id("win-close")
                        .w(px(44.0))
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |s| s.bg(danger_bg).text_color(text_on_accent))
                        .child(icon("icons/x.svg", px(14.0), text_secondary))
                        .on_click(|_, window, _| window.remove_window()),
                ),
        )
}
