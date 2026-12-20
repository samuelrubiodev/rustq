use gpui::{Context, IntoElement, Window, WindowControlArea, div, prelude::*, px, rgb};
use rustq_core::{AcceleratorKind, QemuDetectionReport};

use crate::app::{EngineScanState, RustQApp};
use crate::components::icon;
use crate::theme::{ThemePalette, Tokens};

fn build_chrome_telemetry(app: &RustQApp) -> String {
    let t = &app.translator;
    let qemu_part = match &app.engine_state {
        EngineScanState::Scanning => t.t("app.engine_scanning").to_string(),
        EngineScanState::Completed(QemuDetectionReport::Found(inst)) => {
            format!("QEMU {}", inst.version.trim_start_matches("QEMU ").trim())
        }
        EngineScanState::Completed(QemuDetectionReport::Missing { .. }) => {
            t.t("app.engine_missing").to_string()
        }
    };

    let accel = AcceleratorKind::Auto
        .resolve(&app.capabilities.available_accelerators)
        .qemu_flag()
        .unwrap_or("tcg")
        .to_uppercase();

    format!("{qemu_part} · Host {} ({accel})", app.capabilities.os_name)
}

/// 30px frameless adaptive window chrome matching `proto-design`.
/// Absorbs QEMU/host telemetry from the removed bottom statusbar and uses
/// native `WindowControlArea` regions for Windows 11 Snap Layouts and drag.
pub fn render_titlebar(
    app: &RustQApp,
    theme: &ThemePalette,
    _window: &mut Window,
    _cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let telemetry = build_chrome_telemetry(app);
    let hover_bg = theme.surface_hover;
    let text_secondary = theme.text_secondary;
    let text_primary = theme.text_primary;
    let close_hover_bg: gpui::Hsla = rgb(0xDC2626).into();
    let white: gpui::Hsla = rgb(0xFFFFFF).into();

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
                        .text_size(px(10.5))
                        .text_color(theme.text_muted)
                        .truncate()
                        .min_w_0()
                        .child(telemetry),
                ),
        )
        .when(!cfg!(target_os = "macos"), |el| {
            el.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(2.0))
                    .flex_shrink_0()
                    .child(
                        div()
                            .id("win-minimize")
                            .w(px(34.0))
                            .h(px(24.0))
                            .rounded(px(5.0))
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
                            .rounded(px(5.0))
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
                            .rounded(px(5.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .window_control_area(WindowControlArea::Close)
                            .hover(move |s| s.bg(close_hover_bg).text_color(white))
                            .child(icon("icons/x.svg", px(12.0), text_secondary))
                            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                                cx.stop_propagation();
                            })
                            .on_click(|_, window, _| window.remove_window()),
                    ),
            )
        })
}
