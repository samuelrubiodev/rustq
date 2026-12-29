use gpui::{
    Context, Entity, IntoElement, MouseButton, Render, SharedString, Task, WeakEntity, Window, div,
    prelude::*, px, rgb,
};

use crate::app::RustQApp;
use crate::display_view::{DisplayCaptureChanged, VmDisplayView};
use crate::theme::{ThemePalette, Tokens};
use crate::views::display_menu::{
    DisplayMenuCallbacks, DisplayMenuCategory, DisplayMenuLabels, DisplayMenuState,
    TOP_MENU_HIDE_DELAY, render_top_menu_overlay, render_top_menu_strip,
};
use crate::views::display_toolbar::{
    DisplayToolbarButtonStyle, display_toolbar_button, render_display_toolbar,
};

/// Parameters for opening an independent [`PopoutDisplayWindow`].
pub struct PopoutDisplayConfig {
    pub vm_id: String,
    pub vm_name: String,
    pub vnc_port: u16,
    pub auto_resize: bool,
    pub clipboard_sharing: bool,
}

/// Independent native GPUI window hosting a 60 FPS interactive [`VmDisplayView`]
/// for a VM running in `DisplayWindowMode::Embedded` (`-display none`).
pub struct PopoutDisplayWindow {
    vm_id: String,
    vm_name: String,
    display_view: Entity<VmDisplayView>,
    app: WeakEntity<RustQApp>,
    top_menu_expanded: bool,
    top_menu_hovered: bool,
    top_menu_hide_task: Option<Task<()>>,
    top_menu_anim_epoch: u64,
    active_display_menu: Option<DisplayMenuCategory>,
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
        } = config;
        let display_view = cx.new(|cx| {
            let mut view = VmDisplayView::new(cx);
            view.set_clipboard_sharing(clipboard_sharing);
            view.sync_target(Some((vm_id.clone(), vnc_port)), true, auto_resize, cx);
            view.request_capture_on_next_render(cx);
            view
        });
        cx.subscribe(&display_view, |_, _, _: &DisplayCaptureChanged, cx| {
            cx.notify();
        })
        .detach();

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

        cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                this.top_menu_hovered = false;
                this.close_display_menu(cx);
            }
        })
        .detach();

        Self {
            vm_id,
            vm_name,
            display_view,
            app,
            top_menu_expanded: false,
            top_menu_hovered: false,
            top_menu_hide_task: None,
            top_menu_anim_epoch: 0,
            active_display_menu: None,
        }
    }

    fn schedule_top_menu_hide(&mut self, cx: &mut Context<Self>) {
        if !self.top_menu_expanded || self.active_display_menu.is_some() {
            self.top_menu_hide_task = None;
            return;
        }
        self.top_menu_hide_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TOP_MENU_HIDE_DELAY).await;
            let _ = this.update(cx, |win, cx| {
                win.top_menu_hide_task = None;
                if win.top_menu_expanded
                    && !win.top_menu_hovered
                    && win.active_display_menu.is_none()
                {
                    win.top_menu_expanded = false;
                    cx.notify();
                }
            });
        }));
    }

    fn set_top_menu_hover(&mut self, hovered: bool, cx: &mut Context<Self>) {
        self.top_menu_hovered = hovered;
        if hovered {
            self.top_menu_hide_task = None;
            if !self.top_menu_expanded {
                self.top_menu_expanded = true;
                self.top_menu_anim_epoch = self.top_menu_anim_epoch.wrapping_add(1);
                cx.notify();
            }
        } else {
            self.schedule_top_menu_hide(cx);
        }
    }

    fn select_display_menu_category(
        &mut self,
        category: DisplayMenuCategory,
        cx: &mut Context<Self>,
    ) {
        if self.active_display_menu == Some(category) {
            self.active_display_menu = None;
            if !self.top_menu_hovered {
                self.schedule_top_menu_hide(cx);
            }
        } else {
            self.active_display_menu = Some(category);
            self.top_menu_hide_task = None;
            self.top_menu_expanded = true;
        }
        cx.notify();
    }

    fn close_display_menu(&mut self, cx: &mut Context<Self>) {
        if self.active_display_menu.is_some() {
            self.active_display_menu = None;
            if !self.top_menu_hovered {
                self.schedule_top_menu_hide(cx);
            }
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
            input_label,
            display_label,
            devices_label,
            clipboard_label,
            auto_resize_label,
            cad_label,
            pause_label,
            shutdown_label,
            reembed_label,
            control_active_hint,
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
                    t.t("dashboard.menu_input").to_string(),
                    t.t("dashboard.menu_display").to_string(),
                    t.t("dashboard.menu_devices").to_string(),
                    t.t("dashboard.toolbar_clipboard").to_string(),
                    t.t("dashboard.toolbar_auto_resize").to_string(),
                    t.t("dashboard.send_ctrl_alt_del").to_string(),
                    pause_label,
                    shutdown_label,
                    t.t("dashboard.reembed_display").to_string(),
                    t.t("dashboard.control_active_hint").to_string(),
                )
            })
            .unwrap_or_else(|_| {
                (
                    ThemePalette::dark(),
                    false,
                    false,
                    true,
                    false,
                    "Entrada".to_string(),
                    "Pantalla".to_string(),
                    "Dispositivos".to_string(),
                    "Portapapeles".to_string(),
                    "Auto-resolución 1:1".to_string(),
                    "Ctrl+Alt+Supr".to_string(),
                    "Pausar".to_string(),
                    "Apagar".to_string(),
                    "Volver a incrustar".to_string(),
                    "Control activo · Ctrl+Alt".to_string(),
                )
            });

        let dot_color = if is_paused {
            theme.warning
        } else {
            theme.success
        };
        let top_menu_open = self.active_display_menu.is_some();
        let top_menu_visible = self.top_menu_expanded || top_menu_open;
        let capture_hint = self
            .display_view
            .read(cx)
            .is_captured()
            .then(|| SharedString::from(control_active_hint));

        let app_for_clip = self.app.clone();
        let vm_id_clip = self.vm_id.clone();
        let app_for_resize = self.app.clone();
        let vm_id_resize = self.vm_id.clone();
        let display_for_cad = self.display_view.clone();
        let app_for_pause = self.app.clone();
        let vm_id_pause = self.vm_id.clone();
        let app_for_shutdown = self.app.clone();
        let vm_id_shutdown = self.vm_id.clone();
        let popout_for_strip = cx.entity().clone();
        let popout_for_hover = cx.entity().clone();
        let popout_for_cat = cx.entity().clone();
        let popout_for_cad = cx.entity().clone();
        let popout_for_dismiss = cx.entity().clone();
        let popout_for_bar = cx.entity().clone();
        let popout_entity = cx.entity().clone();

        let left = div()
            .flex()
            .items_center()
            .gap(Tokens::GAP_SM)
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
                    .text_size(Tokens::TEXT_SM)
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.text_primary)
                    .truncate()
                    .child(self.vm_name.clone()),
            );

        let right = div()
            .flex()
            .items_center()
            .gap(Tokens::GAP_XS)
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

        let top_overlay = top_menu_visible.then(|| {
            render_top_menu_overlay(
                DisplayMenuState {
                    id_prefix: "popout-top-menu",
                    anim_id: "popout-top-menu-pill-anim",
                    expanded: self.top_menu_expanded,
                    active_category: self.active_display_menu,
                    anim_epoch: self.top_menu_anim_epoch,
                    auto_resize,
                    clipboard_sharing,
                    theme: &theme,
                },
                DisplayMenuLabels {
                    input_category: input_label,
                    display_category: display_label,
                    devices_category: devices_label,
                    ctrl_alt_del: cad_label,
                    auto_resize: auto_resize_label,
                    clipboard: clipboard_label,
                },
                DisplayMenuCallbacks {
                    on_hover: Box::new(move |hovered, _, cx| {
                        popout_for_hover.update(cx, |this, cx| {
                            this.set_top_menu_hover(hovered, cx);
                        });
                    }),
                    on_select_category: Box::new(move |category, _, cx| {
                        popout_for_cat.update(cx, |this, cx| {
                            this.select_display_menu_category(category, cx);
                        });
                    }),
                    on_send_cad: Box::new(move |_, cx| {
                        display_for_cad.update(cx, |view, _| {
                            view.send_ctrl_alt_del();
                        });
                        popout_for_cad.update(cx, |this, cx| {
                            this.close_display_menu(cx);
                        });
                    }),
                    on_toggle_auto_resize: Box::new(move |_, cx| {
                        let _ = app_for_resize.update(cx, |app, cx| {
                            app.toggle_vm_auto_guest_resolution(vm_id_resize.clone(), cx);
                        });
                    }),
                    on_toggle_clipboard: Box::new(move |_, cx| {
                        let _ = app_for_clip.update(cx, |app, cx| {
                            app.toggle_vm_clipboard_sharing(vm_id_clip.clone(), cx);
                        });
                    }),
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
                    this.close_display_menu(cx);
                });
            })
            .child(render_display_toolbar(left, right, &theme))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(render_top_menu_strip(
                        "popout-top-menu",
                        top_menu_visible,
                        capture_hint,
                        &theme,
                        move |hovered, _, cx| {
                            popout_for_strip.update(cx, |this, cx| {
                                this.set_top_menu_hover(hovered, cx);
                            });
                        },
                    ))
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .child(self.display_view.clone())
                            .when(top_menu_open, |el| {
                                el.child(
                                    div()
                                        .id("popout-top-menu-dismiss")
                                        .absolute()
                                        .inset_0()
                                        .occlude()
                                        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                            popout_for_dismiss.update(cx, |this, cx| {
                                                this.close_display_menu(cx);
                                            });
                                        }),
                                )
                            }),
                    )
                    .when_some(top_overlay.flatten(), |el, ov| el.child(ov)),
            )
    }
}
