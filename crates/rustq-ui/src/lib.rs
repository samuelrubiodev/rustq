#![forbid(unsafe_code)]

pub mod app;
mod app_compat_ops;
mod app_iso_ops;
mod app_presets_and_network;
mod app_vm_ops;
pub mod assets;
pub mod compat_ui;
pub mod components;
pub mod display_view;
pub mod i18n;
pub mod popout_display;
pub mod text_input;
pub mod theme;
pub mod views;

use gpui::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size};
use gpui_platform::application;
use rustq_compat::CompatServices;
use rustq_core::AppServices;

use crate::app::RustQApp;
use crate::assets::EmbeddedAssets;

/// Boots the GPUI desktop application using the injected services container.
pub fn run_app(services: AppServices, compat: CompatServices) {
    let initial_size = services
        .settings_repo
        .load()
        .map(|s| s.window_resolution)
        .unwrap_or_else(|_| rustq_core::AppSettings::default().window_resolution);

    application()
        .with_assets(EmbeddedAssets)
        .run(move |cx: &mut App| {
            let bounds = Bounds::centered(
                None,
                size(
                    px(initial_size.width as f32),
                    px(initial_size.height as f32),
                ),
                cx,
            );

            #[cfg(target_os = "macos")]
            let traffic_light_position = Some(gpui::point(px(22.0), px(18.0)));
            #[cfg(not(target_os = "macos"))]
            let traffic_light_position = None;

            let services_for_window = services.clone();
            let compat_for_window = compat.clone();
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: Some("RustQ".into()),
                        appears_transparent: true,
                        traffic_light_position,
                    }),
                    app_id: Some("io.github.samuelrubiodev.rustq".to_string()),
                    window_min_size: Some(size(px(960.0), px(640.0))),
                    ..Default::default()
                },
                move |window, cx| {
                    let app =
                        cx.new(|cx| RustQApp::new(services_for_window, compat_for_window, cx));
                    app.update(cx, |this, cx| {
                        this.observe_main_window_activation(window, cx);
                    });
                    app
                },
            )
            .detach_and_log_err(cx);

            cx.activate(true);
        });
}
