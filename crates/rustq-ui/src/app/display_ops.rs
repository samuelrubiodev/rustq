use std::time::Duration;

use gpui::{Bounds, Context, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size};
use rustq_core::DisplayWindowMode;
use tracing::error;

use crate::app::RustQApp;
use crate::components::Tone;
use crate::popout_display::{PopoutDisplayConfig, PopoutDisplayWindow};
use crate::views::NavRoute;
use crate::views::display_menu::{DisplayMenuCategory, TOP_MENU_BEZEL_HEIGHT, TOP_MENU_HIDE_DELAY};
use crate::views::display_toolbar::DISPLAY_TOOLBAR_HEIGHT;

impl RustQApp {
    /// Updates hover state for the embedded floating action dock with a 300 ms hide grace period.
    pub fn set_float_dock_hover(&mut self, hovered: bool, cx: &mut Context<Self>) {
        if hovered {
            self.float_dock_hide_task = None;
            if !self.float_dock_expanded {
                self.float_dock_expanded = true;
                self.float_dock_anim_epoch = self.float_dock_anim_epoch.wrapping_add(1);
                cx.notify();
            }
        } else {
            if !self.float_dock_expanded {
                self.float_dock_hide_task = None;
                return;
            }
            self.float_dock_hide_task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(300))
                    .await;
                let _ = this.update(cx, |app, cx| {
                    app.float_dock_hide_task = None;
                    if app.float_dock_expanded {
                        app.float_dock_expanded = false;
                        cx.notify();
                    }
                });
            }));
        }
    }

    /// Immediately collapses the embedded floating action dock and cancels any pending hide timer.
    pub(crate) fn reset_float_dock(&mut self) {
        self.float_dock_hide_task = None;
        self.float_dock_expanded = false;
    }

    pub(super) fn schedule_top_menu_hide(&mut self, cx: &mut Context<Self>) {
        if !self.top_menu_expanded || self.active_display_menu.is_some() {
            self.top_menu_hide_task = None;
            return;
        }
        self.top_menu_hide_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TOP_MENU_HIDE_DELAY).await;
            let _ = this.update(cx, |app, cx| {
                app.top_menu_hide_task = None;
                if app.top_menu_expanded
                    && !app.top_menu_hovered
                    && app.active_display_menu.is_none()
                {
                    app.top_menu_expanded = false;
                    cx.notify();
                }
            });
        }));
    }

    /// Updates hover state for the embedded top categorized display menu.
    /// Keeps the menu open while a category popover is active.
    pub fn set_top_menu_hover(&mut self, hovered: bool, cx: &mut Context<Self>) {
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

    /// Opens a category popover inside the embedded top display menu, switches directly
    /// to another category, or closes it when clicked again.
    pub fn select_display_menu_category(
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
            self.compat_popover_open = false;
            self.quick_specs_popover_open = false;
        }
        cx.notify();
    }

    /// Closes the active category popover in the embedded top display menu and
    /// schedules collapse after the grace period when the pointer is outside.
    pub fn close_display_menu(&mut self, cx: &mut Context<Self>) {
        if self.active_display_menu.is_some() {
            self.active_display_menu = None;
            if !self.top_menu_hovered {
                self.schedule_top_menu_hide(cx);
            }
            cx.notify();
        }
    }

    /// Immediately resets the embedded top display menu state and cancels any pending hide timer.
    pub(crate) fn reset_top_display_menu(&mut self) {
        self.top_menu_hide_task = None;
        self.top_menu_expanded = false;
        self.top_menu_hovered = false;
        self.active_display_menu = None;
    }

    pub fn toggle_advanced_stage_collapsed(&mut self, cx: &mut Context<Self>) {
        self.advanced_stage_collapsed = !self.advanced_stage_collapsed;
        let epoch = self.advanced_stage_anim_epoch.wrapping_add(1);
        self.advanced_stage_anim_epoch = epoch;
        self.advanced_stage_animating = true;
        self.advanced_stage_anim_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(230))
                .await;
            let _ = this.update(cx, |app, cx| {
                if app.advanced_stage_anim_epoch == epoch {
                    app.advanced_stage_anim_task = None;
                    app.advanced_stage_animating = false;
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    /// Returns `true` when the given VM currently has an open (or opening) pop-out display window.
    pub fn is_vm_popped_out(&self, vm_id: &str) -> bool {
        self.popout_windows.contains_key(vm_id) || self.popout_opening.contains(vm_id)
    }

    /// Called when a pop-out display window closes (via OS close button or "Re-embed")
    /// to drop its tracking handle and restore the embedded preview in the main window.
    pub fn on_popout_closed(&mut self, vm_id: &str, cx: &mut Context<Self>) {
        self.popout_opening.remove(vm_id);
        self.popout_windows.remove(vm_id);
        self.sync_display_preview(cx);
        cx.notify();
    }

    /// Programmatically closes a VM's pop-out display window, releasing its GPU texture
    /// and VNC session before restoring the embedded preview.
    pub fn close_popout_window(&mut self, vm_id: &str, cx: &mut Context<Self>) {
        self.popout_opening.remove(vm_id);
        if let Some(handle) = self.popout_windows.remove(vm_id) {
            let _ = handle.update(cx, |popout, window, cx| {
                popout.cleanup_and_close(window, cx);
            });
        }
        self.sync_display_preview(cx);
        cx.notify();
    }

    /// Toggles bidirectional clipboard sharing (`vm.clipboard_sharing`) immediately,
    /// persists it to `vm.toml`, and syncs active display viewers.
    pub fn toggle_vm_clipboard_sharing(&mut self, vm_id: String, cx: &mut Context<Self>) {
        let Some(index) = self.machines.iter().position(|vm| vm.id == vm_id) else {
            return;
        };
        let next = !self.machines[index].clipboard_sharing;
        self.machines[index].clipboard_sharing = next;
        let spec = self.machines[index].clone();
        if let Some(draft) = self.editing_vm.as_mut()
            && draft.id == vm_id
        {
            draft.clipboard_sharing = next;
        }
        self.sync_display_preview(cx);
        self.persist_vm_spec_async(spec, cx);
        cx.notify();
    }

    /// Toggles automatic 1:1 guest desktop resizing (`vm.auto_guest_resolution`) immediately,
    /// persists it to `vm.toml`, and syncs active display viewers.
    pub fn toggle_vm_auto_guest_resolution(&mut self, vm_id: String, cx: &mut Context<Self>) {
        let Some(index) = self.machines.iter().position(|vm| vm.id == vm_id) else {
            return;
        };
        let next = !self.machines[index].auto_guest_resolution;
        self.machines[index].auto_guest_resolution = next;
        let spec = self.machines[index].clone();
        if let Some(draft) = self.editing_vm.as_mut()
            && draft.id == vm_id
        {
            draft.auto_guest_resolution = next;
        }
        self.sync_display_preview(cx);
        self.persist_vm_spec_async(spec, cx);
        cx.notify();
    }

    pub fn sync_display_preview(&mut self, cx: &mut Context<Self>) {
        let (target, interactive_enabled, auto_resize, clipboard_sharing) =
            if self.route == NavRoute::Dashboard {
                self.selected_vm()
                    .and_then(|vm| {
                        let active = self.running_vm_ids.contains(&vm.id)
                            || self.paused_vm_ids.contains(&vm.id);
                        if active && !self.is_vm_popped_out(&vm.id) {
                            let interactive = self.services.vm_runner.display_mode(&vm.id)
                                == DisplayWindowMode::Embedded;
                            self.services.vm_runner.vnc_port(&vm.id).map(|port| {
                                (
                                    Some((vm.id.clone(), port)),
                                    interactive,
                                    vm.auto_guest_resolution,
                                    vm.clipboard_sharing,
                                )
                            })
                        } else {
                            None
                        }
                    })
                    .unwrap_or((None, false, false, false))
            } else {
                (None, false, false, false)
            };
        self.display_view.update(cx, |view, cx| {
            view.set_clipboard_sharing(clipboard_sharing);
            view.sync_target(target, interactive_enabled, auto_resize, cx);
        });
    }

    /// Opens or focuses an independent graphical window for a running VM:
    /// - In `DisplayWindowMode::Embedded`, opens (or focuses) a native GPUI pop-out window
    ///   running at 60 FPS against the VM's local VNC port, pausing the main embedded viewport.
    /// - In `DisplayWindowMode::ExternalQemu`, brings the native QEMU window to the foreground by PID.
    pub fn open_vm_display(&mut self, vm_id: String, cx: &mut Context<Self>) {
        let mode = self.services.vm_runner.display_mode(&vm_id);
        match mode {
            DisplayWindowMode::Embedded => {
                if let Some(handle) = self.popout_windows.get(&vm_id).copied() {
                    if handle
                        .update(cx, |_, window, _| {
                            window.activate_window();
                        })
                        .is_ok()
                    {
                        return;
                    }
                    self.popout_windows.remove(&vm_id);
                }
                if self.popout_opening.contains(&vm_id) {
                    return;
                }
                let Some(vnc_port) = self.services.vm_runner.vnc_port(&vm_id) else {
                    self.dashboard_notice = None;
                    self.push_toast(
                        self.translator
                            .t("dashboard.external_display_notice")
                            .to_string(),
                        Tone::Info,
                        cx,
                    );
                    return;
                };

                let (vm_name, auto_resize, clipboard_sharing, win_w, win_h) = self
                    .machines
                    .iter()
                    .find(|vm| vm.id == vm_id)
                    .map(|vm| {
                        if vm.auto_guest_resolution {
                            (
                                vm.name.clone(),
                                true,
                                vm.clipboard_sharing,
                                1280.0,
                                720.0 + DISPLAY_TOOLBAR_HEIGHT + TOP_MENU_BEZEL_HEIGHT,
                            )
                        } else {
                            let w = (vm.guest_resolution.width as f32).clamp(800.0, 1280.0);
                            let h = (vm.guest_resolution.height as f32
                                + DISPLAY_TOOLBAR_HEIGHT
                                + TOP_MENU_BEZEL_HEIGHT)
                                .clamp(540.0, 800.0);
                            (vm.name.clone(), false, vm.clipboard_sharing, w, h)
                        }
                    })
                    .unwrap_or_else(|| {
                        (
                            vm_id.clone(),
                            true,
                            true,
                            1280.0,
                            720.0 + DISPLAY_TOOLBAR_HEIGHT + TOP_MENU_BEZEL_HEIGHT,
                        )
                    });

                // Disconnect the main embedded VNC session before opening the pop-out
                // so we never hold two concurrent VNC clients for the same VM.
                self.popout_opening.insert(vm_id.clone());
                self.reset_float_dock();
                self.reset_top_display_menu();
                self.sync_display_preview(cx);
                cx.notify();

                let bounds = Bounds::centered(None, size(px(win_w), px(win_h)), cx);
                let title = format!("{vm_name} — RustQ");
                let weak_app = cx.weak_entity();
                let vm_id_for_view = vm_id.clone();
                let open_task = cx.open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(bounds)),
                        titlebar: Some(TitlebarOptions {
                            title: Some(title.into()),
                            appears_transparent: false,
                            traffic_light_position: None,
                        }),
                        app_id: Some("io.github.samuelrubiodev.rustq".to_string()),
                        window_min_size: Some(size(px(640.0), px(420.0))),
                        ..Default::default()
                    },
                    move |window, cx| {
                        cx.new(|cx| {
                            PopoutDisplayWindow::new(
                                PopoutDisplayConfig {
                                    vm_id: vm_id_for_view,
                                    vm_name,
                                    vnc_port,
                                    auto_resize,
                                    clipboard_sharing,
                                },
                                weak_app,
                                window,
                                cx,
                            )
                        })
                    },
                );

                cx.spawn(async move |this, cx| {
                    let result = open_task.await;
                    let _ = this.update(cx, |app, cx| {
                        app.popout_opening.remove(&vm_id);
                        match result {
                            Ok(handle) => {
                                let still_active = app.running_vm_ids.contains(&vm_id)
                                    || app.paused_vm_ids.contains(&vm_id);
                                if still_active {
                                    app.popout_windows.insert(vm_id.clone(), handle);
                                    let _ = handle.update(cx, |_, window, _| {
                                        window.activate_window();
                                    });
                                } else {
                                    let _ = handle.update(cx, |popout, window, cx| {
                                        popout.cleanup_and_close(window, cx);
                                    });
                                }
                            }
                            Err(err) => {
                                error!("failed to open pop-out display window for {vm_id}: {err}");
                                app.sync_display_preview(cx);
                            }
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            DisplayWindowMode::ExternalQemu => {
                let Some(pid) = self.services.vm_runner.pid(&vm_id) else {
                    self.dashboard_notice = None;
                    self.push_toast(
                        self.translator
                            .t("dashboard.external_display_notice")
                            .to_string(),
                        Tone::Info,
                        cx,
                    );
                    return;
                };
                let platform = self.services.platform.clone();
                let fallback_msg = self
                    .translator
                    .t("dashboard.focus_window_failed")
                    .to_string();
                cx.spawn(async move |this, cx| {
                    let result = cx
                        .background_executor()
                        .spawn(async move { platform.focus_window_by_pid(pid) })
                        .await;
                    if result.is_err() {
                        let _ = this.update(cx, |app, cx| {
                            app.dashboard_notice = None;
                            app.push_toast(fallback_msg, Tone::Info, cx);
                        });
                    }
                })
                .detach();
            }
        }
    }

    pub(super) fn close_stale_popout_windows(&mut self, cx: &mut Context<Self>) {
        let stale_popouts: Vec<String> = self
            .popout_windows
            .keys()
            .filter(|id| !self.running_vm_ids.contains(*id) && !self.paused_vm_ids.contains(*id))
            .cloned()
            .collect();
        for vm_id in stale_popouts {
            self.popout_opening.remove(&vm_id);
            if let Some(handle) = self.popout_windows.remove(&vm_id) {
                let _ = handle.update(cx, |popout, window, cx| {
                    popout.cleanup_and_close(window, cx);
                });
            }
        }
    }
}
