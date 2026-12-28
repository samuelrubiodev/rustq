use gpui::{
    Context, Entity, IntoElement, MouseButton, Render, WeakEntity, Window, div, prelude::*, px, rgb,
};

use crate::app::RustQApp;
use crate::display_view::VmDisplayView;
use crate::theme::{ThemePalette, Tokens};
use crate::views::display_toolbar::{
    ControlsPopoverLabels, ControlsPopoverState, DISPLAY_TOOLBAR_HEIGHT, DisplayToolbarButtonStyle,
    display_controls_trigger, display_toolbar_button, display_toolbar_divider,
    render_default_controls_popover, render_display_toolbar,
};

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
    controls_menu_open: bool,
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
            let display_view_for_obs = display_view.clone();
            let vm_id_for_obs = vm_id.clone();
            cx.observe(&app_entity, move |_, app, cx| {
                let live = app
                    .read(cx)
                    .machines
                    .iter()
                    .find(|vm| vm.id == vm_id_for_obs)
                    .map(|vm| (vm.clipboard_sharing, vm.auto_guest_resolution));
                if let Some((clipboard_sharing, auto_resize)) = live {
                    display_view_for_obs.update(cx, |view, cx| {
                        view.set_clipboard_sharing(clipboard_sharing);
                        view.set_auto_resize(auto_resize, cx);
                    });
                }
                cx.notify();
            })
            .detach();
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
            controls_menu_open: false,
        }
    }

    fn toggle_controls_menu(&mut self, cx: &mut Context<Self>) {
        self.controls_menu_open = !self.controls_menu_open;
        cx.notify();
    }

    fn close_controls_menu(&mut self, cx: &mut Context<Self>) {
        if self.controls_menu_open {
            self.controls_menu_open = false;
            cx.notify();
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
            clipboard_sharing,
            auto_resize,
            controls_label,
            clipboard_label,
            auto_resize_label,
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
                let (clipboard_sharing, auto_resize) = app
                    .machines
                    .iter()
                    .find(|vm| vm.id == self.vm_id)
                    .map(|vm| (vm.clipboard_sharing, vm.auto_guest_resolution))
                    .unwrap_or((true, false));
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
                    clipboard_sharing,
                    auto_resize,
                    t.t("dashboard.toolbar_controls").to_string(),
                    t.t("dashboard.toolbar_clipboard").to_string(),
                    t.t("dashboard.toolbar_auto_resize").to_string(),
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
                    true,
                    false,
                    "Controles".to_string(),
                    "Portapapeles".to_string(),
                    "Auto-resolución 1:1".to_string(),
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
        let controls_open = self.controls_menu_open;
        let has_active_control = clipboard_sharing || auto_resize;

        let app_for_clip = self.app.clone();
        let vm_id_clip = self.vm_id.clone();
        let app_for_resize = self.app.clone();
        let vm_id_resize = self.vm_id.clone();
        let display_for_cad = self.display_view.clone();
        let app_for_pause = self.app.clone();
        let vm_id_pause = self.vm_id.clone();
        let app_for_shutdown = self.app.clone();
        let vm_id_shutdown = self.vm_id.clone();
        let popout_for_toggle = cx.entity().clone();
        let popout_for_cad = cx.entity().clone();
        let popout_for_dismiss = cx.entity().clone();
        let popout_for_bar = cx.entity().clone();
        let popout_entity = cx.entity().clone();

        let left = div()
            .flex()
            .items_center()
            .gap(px(6.0))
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
                    .text_size(px(12.5))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.text_primary)
                    .truncate()
                    .child(self.vm_name.clone()),
            );

        let right = div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(display_controls_trigger(
                "popout-display-controls",
                controls_label,
                controls_open,
                has_active_control,
                &theme,
                move |_, cx| {
                    popout_for_toggle.update(cx, |this, cx| {
                        this.toggle_controls_menu(cx);
                    });
                },
            ))
            .child(display_toolbar_divider(&theme))
            .child(display_toolbar_button(
                "popout-display-pause",
                if is_paused {
                    "icons/play-fill.svg"
                } else {
                    "icons/pause.svg"
                },
                pause_label,
                DisplayToolbarButtonStyle::Default,
                &theme,
                move |_, cx| {
                    let _ = app_for_pause.update(cx, |app, cx| {
                        app.pause_or_resume_vm(vm_id_pause.clone(), cx);
                    });
                },
            ))
            .child(display_toolbar_button(
                "popout-display-shutdown",
                "icons/power.svg",
                shutdown_label,
                if is_shutting_down {
                    DisplayToolbarButtonStyle::Danger
                } else {
                    DisplayToolbarButtonStyle::Default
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
            .child(display_toolbar_button(
                "popout-display-reembed",
                "icons/monitor.svg",
                reembed_label,
                DisplayToolbarButtonStyle::Primary,
                &theme,
                move |window, cx| {
                    popout_entity.update(cx, |this, cx| {
                        this.reembed(window, cx);
                    });
                },
            ));

        let popover = controls_open.then(|| {
            render_default_controls_popover(
                ControlsPopoverState {
                    id_prefix: "popout-controls",
                    clipboard_sharing,
                    auto_resize,
                },
                ControlsPopoverLabels {
                    clipboard: clipboard_label,
                    auto_resize: auto_resize_label,
                    ctrl_alt_del: cad_label,
                },
                &theme,
                move |_, cx| {
                    let _ = app_for_clip.update(cx, |app, cx| {
                        app.toggle_vm_clipboard_sharing(vm_id_clip.clone(), cx);
                    });
                },
                move |_, cx| {
                    let _ = app_for_resize.update(cx, |app, cx| {
                        app.toggle_vm_auto_guest_resolution(vm_id_resize.clone(), cx);
                    });
                },
                move |_, cx| {
                    display_for_cad.update(cx, |view, _| {
                        view.send_ctrl_alt_del();
                    });
                    popout_for_cad.update(cx, |this, cx| {
                        this.close_controls_menu(cx);
                    });
                },
            )
        });

        div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(0x090A0E))
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                popout_for_bar.update(cx, |this, cx| {
                    this.close_controls_menu(cx);
                });
            })
            .child(render_display_toolbar(left, right, &theme))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(self.display_view.clone())
                    .when(controls_open, |el| {
                        el.child(
                            div()
                                .id("popout-controls-dismiss")
                                .absolute()
                                .inset_0()
                                .occlude()
                                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                    popout_for_dismiss.update(cx, |this, cx| {
                                        this.close_controls_menu(cx);
                                    });
                                }),
                        )
                    }),
            )
            .when_some(popover, |el, p| {
                el.child(
                    div()
                        .absolute()
                        .top(px(DISPLAY_TOOLBAR_HEIGHT + 4.0))
                        .right(px(12.0))
                        .child(p),
                )
            })
    }
}
