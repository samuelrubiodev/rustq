use gpui::{Context, Entity, IntoElement, Render, WeakEntity, Window, div, prelude::*, px, rgb};

use crate::app::RustQApp;
use crate::components::{ButtonVariant, compact_button};
use crate::display_view::VmDisplayView;
use crate::theme::{ThemePalette, Tokens};

/// Parameters for opening an independent [`PopoutDisplayWindow`].
pub struct PopoutDisplayConfig {
    pub vm_id: String,
    pub vm_name: String,
    pub vnc_port: u16,
    pub auto_resize: bool,
    pub clipboard_sharing: bool,
    pub hud_active: String,
    pub hud_cad: String,
}

/// Independent native GPUI window hosting a 60 FPS interactive [`VmDisplayView`]
/// for a VM running in `DisplayWindowMode::Embedded` (`-display none`).
pub struct PopoutDisplayWindow {
    vm_id: String,
    vm_name: String,
    display_view: Entity<VmDisplayView>,
    app: WeakEntity<RustQApp>,
}

impl PopoutDisplayWindow {
    pub fn new(
        config: PopoutDisplayConfig,
        app: WeakEntity<RustQApp>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let PopoutDisplayConfig {
            vm_id,
            vm_name,
            vnc_port,
            auto_resize,
            clipboard_sharing,
            hud_active,
            hud_cad,
        } = config;
        let display_view = cx.new(|cx| {
            let mut view = VmDisplayView::new(cx);
            view.set_hud_labels(hud_active, hud_cad);
            view.set_clipboard_sharing(clipboard_sharing);
            view.sync_target(Some((vm_id.clone(), vnc_port)), true, auto_resize, cx);
            view.request_capture_on_next_render(cx);
            view
        });

        if let Some(app_entity) = app.upgrade() {
            cx.observe(&app_entity, |_, _, cx| cx.notify()).detach();
        }

        let close_display = display_view.clone();
        let close_app = app.clone();
        let close_vm_id = vm_id.clone();
        window.on_window_should_close(cx, move |window, cx| {
            close_display.update(cx, |view, cx| {
                view.disconnect_in_window(window, cx);
            });
            let _ = close_app.update(cx, |app, cx| {
                app.on_popout_closed(&close_vm_id, cx);
            });
            true
        });

        Self {
            vm_id,
            vm_name,
            display_view,
            app,
        }
    }

    /// Releases the VNC session and GPU texture against this window and closes it.
    pub fn cleanup_and_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.display_view
            .update(cx, |view, cx| view.disconnect_in_window(window, cx));
        window.remove_window();
    }

    fn reembed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let vm_id = self.vm_id.clone();
        self.display_view
            .update(cx, |view, cx| view.disconnect_in_window(window, cx));
        let _ = self.app.update(cx, |app, cx| {
            app.on_popout_closed(&vm_id, cx);
        });
        window.remove_window();
    }
}

impl Render for PopoutDisplayWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (
            theme,
            is_paused,
            is_shutting_down,
            cad_label,
            pause_label,
            shutdown_label,
            reembed_label,
        ) = self
            .app
            .read_with(cx, |app, _| {
                let t = &app.translator;
                let is_paused = app.paused_vm_ids.contains(&self.vm_id);
                let is_shutting_down = app.shutting_down_vm_ids.contains(&self.vm_id);
                let pause_label = if is_paused {
                    t.t("dashboard.resume_vm").to_string()
                } else {
                    t.t("dashboard.pause_vm").to_string()
                };
                let shutdown_label = if is_shutting_down {
                    t.t("dashboard.force_stop_vm").to_string()
                } else {
                    t.t("dashboard.shutdown_acpi").to_string()
                };
                (
                    app.active_theme(window),
                    is_paused,
                    is_shutting_down,
                    t.t("dashboard.send_ctrl_alt_del").to_string(),
                    pause_label,
                    shutdown_label,
                    t.t("dashboard.reembed_display").to_string(),
                )
            })
            .unwrap_or_else(|_| {
                (
                    ThemePalette::dark(),
                    false,
                    false,
                    "Ctrl+Alt+Supr".to_string(),
                    "Pausar".to_string(),
                    "Apagar".to_string(),
                    "Volver a incrustar".to_string(),
                )
            });

        let dot_color = if is_paused {
            theme.warning
        } else {
            theme.success
        };

        let display_for_cad = self.display_view.clone();
        let app_for_pause = self.app.clone();
        let vm_id_pause = self.vm_id.clone();
        let app_for_shutdown = self.app.clone();
        let vm_id_shutdown = self.vm_id.clone();
        let popout_entity = cx.entity().clone();

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(0x090A0E))
            .child(
                div()
                    .h(px(36.0))
                    .flex_shrink_0()
                    .px(px(12.0))
                    .bg(theme.surface)
                    .border_b_1()
                    .border_color(theme.border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(7.0))
                            .min_w_0()
                            .child(
                                div()
                                    .size(px(6.0))
                                    .rounded(Tokens::RADIUS_PILL)
                                    .bg(dot_color)
                                    .flex_shrink_0(),
                            )
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .truncate()
                                    .child(self.vm_name.clone()),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .flex_shrink_0()
                            .child(compact_button(
                                "popout-display-cad",
                                cad_label,
                                None,
                                ButtonVariant::Secondary,
                                &theme,
                                move |_, cx| {
                                    display_for_cad.update(cx, |view, _| {
                                        view.send_ctrl_alt_del();
                                    });
                                },
                            ))
                            .child(compact_button(
                                "popout-display-pause",
                                pause_label,
                                Some(if is_paused {
                                    "icons/play-fill.svg"
                                } else {
                                    "icons/pause.svg"
                                }),
                                ButtonVariant::Secondary,
                                &theme,
                                move |_, cx| {
                                    let _ = app_for_pause.update(cx, |app, cx| {
                                        app.pause_or_resume_vm(vm_id_pause.clone(), cx);
                                    });
                                },
                            ))
                            .child(compact_button(
                                "popout-display-shutdown",
                                shutdown_label,
                                Some("icons/power.svg"),
                                if is_shutting_down {
                                    ButtonVariant::Danger
                                } else {
                                    ButtonVariant::Secondary
                                },
                                &theme,
                                move |_, cx| {
                                    let _ = app_for_shutdown.update(cx, |app, cx| {
                                        if is_shutting_down {
                                            app.stop_vm(vm_id_shutdown.clone(), cx);
                                        } else {
                                            app.shutdown_vm_acpi(vm_id_shutdown.clone(), cx);
                                        }
                                    });
                                },
                            ))
                            .child(compact_button(
                                "popout-display-reembed",
                                reembed_label,
                                None,
                                ButtonVariant::Primary,
                                &theme,
                                move |window, cx| {
                                    popout_entity.update(cx, |this, cx| {
                                        this.reembed(window, cx);
                                    });
                                },
                            )),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(self.display_view.clone()),
            )
    }
}
