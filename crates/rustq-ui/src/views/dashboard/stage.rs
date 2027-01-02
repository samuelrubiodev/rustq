use std::time::Duration;

use gpui::{
    Animation, AnimationExt, Context, IntoElement, MouseButton, SharedString, div, ease_out_quint,
    prelude::*, px, relative, rgb, rgba,
};
use rustq_core::{DisplayWindowMode, GuestOsProfile, VmSpec};

use crate::app::{RustQApp, VmDetailTab};
use crate::components::{ButtonVariant, SimpleTooltip, button, icon, on_app};
use crate::theme::{ThemePalette, Tokens};
use crate::views::display_menu::{
    DisplayMenuCallbacks, DisplayMenuLabels, DisplayMenuState, render_top_menu_overlay,
    render_top_menu_strip,
};

/// VM display bezel hosting the live embedded VNC/RFB preview when active,
/// with graceful fallback to the OS status stage while connecting or stopped.
pub(super) fn render_stage_bezel(
    app: &RustQApp,
    vm: &VmSpec,
    compact: bool,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let is_running = app.running_vm_ids.contains(&vm.id);
    let is_paused = app.paused_vm_ids.contains(&vm.id);
    let is_shutting_down = app.shutting_down_vm_ids.contains(&vm.id);

    let lower = vm.name.to_ascii_lowercase();
    let is_ubuntu = lower.contains("ubuntu");
    let is_windows = matches!(
        vm.guest_os,
        GuestOsProfile::Windows11 | GuestOsProfile::Windows10
    ) || lower.contains("win");
    let is_bsd = matches!(vm.guest_os, GuestOsProfile::Bsd) || lower.contains("bsd");
    let is_linux = matches!(
        vm.guest_os,
        GuestOsProfile::LinuxModern | GuestOsProfile::LinuxLegacy
    ) || lower.contains("arch")
        || lower.contains("linux")
        || lower.contains("debian")
        || lower.contains("fedora");

    let screen_bg = if is_windows {
        rgb(0x070F26)
    } else if is_ubuntu {
        rgb(0x3D103B)
    } else if is_linux {
        rgb(0x0A101E)
    } else if is_bsd {
        rgb(0x1C0E17)
    } else {
        rgb(0x121319)
    };

    let os_icon = if is_windows {
        "icons/os-windows.svg"
    } else if is_ubuntu {
        "icons/os-ubuntu.svg"
    } else if is_bsd {
        "icons/os-bsd.svg"
    } else if is_linux {
        "icons/os-linux.svg"
    } else {
        "icons/monitor.svg"
    };

    let os_accent: gpui::Hsla = if is_windows {
        rgb(0x38BDF8).into()
    } else if is_ubuntu {
        rgb(0xE95420).into()
    } else if is_bsd {
        rgb(0xF87171).into()
    } else if is_linux {
        rgb(0x38BDF8).into()
    } else {
        rgb(0x9CA3AF).into()
    };

    let float_btn_hover: gpui::Hsla = rgba(0xFFFFFF1F).into();
    let pill_fg = theme.pill_float_fg;

    let bezel = div()
        .rounded(Tokens::RADIUS_LG)
        .bg(theme.bezel_bg)
        .border_1()
        .border_color(theme.border)
        .p(px(6.0))
        .shadow(theme.shadow_bezel())
        .flex()
        .flex_col();

    let bezel = if compact {
        bezel.flex_1().min_h(px(200.0))
    } else {
        bezel.flex_1().min_h_0()
    };

    let show_embedded_dock = (is_running || is_paused) && !compact && !app.is_vm_popped_out(&vm.id);
    let top_menu_open = app.active_display_menu.is_some();
    let top_menu_visible = app.top_menu_expanded || top_menu_open;
    let dock_visible = app.float_dock_expanded || is_paused || is_shutting_down;

    let screen = div()
        .flex_1()
        .min_h_0()
        .w_full()
        .bg(screen_bg)
        .overflow_hidden()
        .relative()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        // Subtle OS ambient geometry (non-embedded placeholder stage)
        .when(is_windows, |el| {
            el.child(
                div()
                    .absolute()
                    .left(relative(0.28))
                    .top(relative(0.18))
                    .w(relative(0.44))
                    .h(relative(0.64))
                    .rounded(Tokens::RADIUS_PILL)
                    .bg(rgba(0x1D4ED844)),
            )
            .child(
                div()
                    .absolute()
                    .left(relative(0.36))
                    .top(relative(0.26))
                    .w(relative(0.32))
                    .h(relative(0.46))
                    .rounded(Tokens::RADIUS_PILL)
                    .bg(rgba(0x38BDF838)),
            )
        })
        .when(is_ubuntu, |el| {
            el.child(
                div()
                    .absolute()
                    .right(px(-40.0))
                    .bottom(px(-40.0))
                    .w(relative(0.55))
                    .h(relative(0.75))
                    .rounded(Tokens::RADIUS_PILL)
                    .bg(rgba(0xE9542055)),
            )
        })
        // Center status content
        .child({
            let is_popped_out = app.is_vm_popped_out(&vm.id);
            if !is_running && !is_paused {
                div()
                    .absolute()
                    .inset_0()
                    .bg(rgba(0x0C0C10BD))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(Tokens::GAP_MD)
                    .child(
                        div()
                            .size(px(44.0))
                            .rounded(Tokens::RADIUS_LG)
                            .bg(rgba(0xFFFFFF0D))
                            .border_1()
                            .border_color(rgba(0xFFFFFF1A))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon(os_icon, px(22.0), os_accent)),
                    )
                    .child(
                        div()
                            .text_size(Tokens::TEXT_SM)
                            .text_color(rgb(0xA1A1AA))
                            .child(t.t("dashboard.stage_stopped_label").to_string()),
                    )
                    .child({
                        let vm_id = vm.id.clone();
                        button(
                            if compact {
                                "stage-compact-start"
                            } else {
                                "stage-simple-start"
                            },
                            format!("{} {}", t.t("dashboard.start_vm"), vm.name),
                            Some("icons/play-fill.svg"),
                            ButtonVariant::Primary,
                            theme,
                            on_app(cx, move |this, cx| this.start_vm(vm_id.clone(), cx)),
                        )
                    })
                    .into_any_element()
            } else if is_popped_out {
                let vm_id_focus = vm.id.clone();
                let vm_id_reembed = vm.id.clone();
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(Tokens::GAP_MD)
                    .px(px(24.0))
                    .child(
                        div()
                            .size(px(52.0))
                            .rounded(Tokens::RADIUS_LG)
                            .bg(rgba(0xFFFFFF12))
                            .border_1()
                            .border_color(rgba(0xFFFFFF22))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon(os_icon, px(26.0), os_accent)),
                    )
                    .child(
                        div()
                            .text_size(Tokens::TEXT_MD)
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(rgb(0xF4F4F5))
                            .child(vm.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(Tokens::TEXT_SM)
                            .text_color(rgb(0xA1A1AA))
                            .child(t.t("dashboard.popout_active_hint").to_string()),
                    )
                    .child(
                        div()
                            .mt(px(4.0))
                            .flex()
                            .items_center()
                            .gap(Tokens::GAP_SM)
                            .child(button(
                                if compact {
                                    "stage-compact-focus-popout"
                                } else {
                                    "stage-simple-focus-popout"
                                },
                                t.t("dashboard.focus_popout_window").to_string(),
                                Some("icons/monitor.svg"),
                                ButtonVariant::Primary,
                                theme,
                                on_app(cx, move |this, cx| {
                                    this.open_vm_display(vm_id_focus.clone(), cx);
                                }),
                            ))
                            .child(button(
                                if compact {
                                    "stage-compact-reembed"
                                } else {
                                    "stage-simple-reembed"
                                },
                                t.t("dashboard.reembed_display").to_string(),
                                None,
                                ButtonVariant::Secondary,
                                theme,
                                on_app(cx, move |this, cx| {
                                    this.close_popout_window(&vm_id_reembed, cx);
                                }),
                            )),
                    )
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(Tokens::GAP_MD)
                    .px(px(24.0))
                    .child(
                        div()
                            .size(px(52.0))
                            .rounded(Tokens::RADIUS_LG)
                            .bg(rgba(0xFFFFFF12))
                            .border_1()
                            .border_color(rgba(0xFFFFFF22))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon(os_icon, px(26.0), os_accent)),
                    )
                    .child(
                        div()
                            .text_size(Tokens::TEXT_MD)
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(rgb(0xF4F4F5))
                            .child(vm.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(Tokens::TEXT_SM)
                            .text_color(rgb(0xA1A1AA))
                            .child(if is_shutting_down {
                                t.t("dashboard.status_shutting_down").to_string()
                            } else if is_paused {
                                t.t("dashboard.stage_paused_hint").to_string()
                            } else if app.services.vm_runner.display_mode(&vm.id)
                                == DisplayWindowMode::Embedded
                            {
                                t.t("dashboard.stage_connecting_hint").to_string()
                            } else {
                                t.t("dashboard.stage_running_hint").to_string()
                            }),
                    )
                    .into_any_element()
            }
        })
        // Live embedded VNC/RFB framebuffer layer (paused while popped out into its own window)
        .when(
            (is_running || is_paused) && !app.is_vm_popped_out(&vm.id),
            |el| el.child(div().absolute().inset_0().child(app.display_view.clone())),
        )
        // Transparent click-outside layer to dismiss the active top menu category popover
        .when(show_embedded_dock && top_menu_open, |el| {
            let app_for_dismiss = cx.entity().clone();
            el.child(
                div()
                    .id("embedded-top-menu-dismiss")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                        app_for_dismiss.update(cx, |this, cx| {
                            this.close_display_menu(cx);
                        });
                    }),
            )
        });

    bezel.child(
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .rounded(Tokens::RADIUS_SM)
            .overflow_hidden()
            .relative()
            .flex()
            .flex_col()
            // Dedicated 20 px top bezel strip outside the VNC framebuffer (0 px overlap)
            .when(show_embedded_dock, |el| {
                let app_for_top_strip = cx.entity().clone();
                let capture_hint =
                    app.display_view.read(cx).is_captured().then(|| {
                        SharedString::from(t.t("dashboard.control_active_hint").to_string())
                    });
                el.child(render_top_menu_strip(
                    "embedded-top-menu",
                    top_menu_visible,
                    capture_hint,
                    theme,
                    move |hovered, _, cx| {
                        app_for_top_strip.update(cx, |this, cx| {
                            this.set_top_menu_hover(hovered, cx);
                        });
                    },
                ))
            })
            .child(screen)
            // Dedicated 16 px bottom bezel strip outside the VNC framebuffer (0 px overlap)
            .when(show_embedded_dock, |el| {
                let app_for_strip = cx.entity().clone();
                let strip = if dock_visible {
                    div()
                        .id("float-dock-trigger")
                        .w_full()
                        .h(px(16.0))
                        .flex_shrink_0()
                        .bg(theme.bezel_bg)
                        .border_t_1()
                        .border_color(theme.pill_float_border.opacity(0.45))
                        .flex()
                        .items_center()
                        .justify_center()
                        .occlude()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_hover(move |hovered, _, cx| {
                            let hovered = *hovered;
                            app_for_strip.update(cx, |this, cx| {
                                this.set_float_dock_hover(hovered, cx);
                            });
                        })
                        .child(
                            div()
                                .w(px(44.0))
                                .h(px(3.0))
                                .rounded(Tokens::RADIUS_PILL)
                                .bg(pill_fg.opacity(0.45)),
                        )
                        .into_any_element()
                } else {
                    let hint_text: SharedString =
                        t.t("dashboard.vm_controls_hint").to_string().into();
                    let tooltip_bg = theme.pill_float_bg;
                    let tooltip_border = theme.pill_float_border;
                    let tooltip_fg = pill_fg;
                    div()
                        .id("float-dock-trigger")
                        .group("float-dock-trigger-group")
                        .w_full()
                        .h(px(16.0))
                        .flex_shrink_0()
                        .bg(theme.bezel_bg)
                        .border_t_1()
                        .border_color(theme.pill_float_border.opacity(0.45))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(rgba(0xFFFFFF0A)))
                        .occlude()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_hover(move |hovered, _, cx| {
                            if *hovered {
                                app_for_strip.update(cx, |this, cx| {
                                    this.set_float_dock_hover(true, cx);
                                });
                            }
                        })
                        .tooltip(move |_, cx| {
                            let text = hint_text.clone();
                            cx.new(move |_| {
                                SimpleTooltip::new(text, tooltip_bg, tooltip_border, tooltip_fg)
                            })
                            .into()
                        })
                        .child(
                            div()
                                .w(px(44.0))
                                .h(px(3.0))
                                .rounded(Tokens::RADIUS_PILL)
                                .bg(pill_fg.opacity(0.32))
                                .group_hover("float-dock-trigger-group", |s| {
                                    s.bg(pill_fg.opacity(0.72))
                                }),
                        )
                        .into_any_element()
                };

                el.child(strip)
                    .when(top_menu_visible, |el| {
                        let app_for_hover = cx.entity().clone();
                        let app_for_cat = cx.entity().clone();
                        let vm_id_clip = vm.id.clone();
                        let vm_id_resize = vm.id.clone();
                        let overlay = render_top_menu_overlay(
                            DisplayMenuState {
                                id_prefix: "embedded-top-menu",
                                anim_id: "embedded-top-menu-pill-anim",
                                expanded: app.top_menu_expanded,
                                active_category: app.active_display_menu,
                                anim_epoch: app.top_menu_anim_epoch,
                                auto_resize: vm.auto_guest_resolution,
                                clipboard_sharing: vm.clipboard_sharing,
                                theme,
                            },
                            DisplayMenuLabels {
                                input_category: t.t("dashboard.menu_input").to_string(),
                                display_category: t.t("dashboard.menu_display").to_string(),
                                devices_category: t.t("dashboard.menu_devices").to_string(),
                                ctrl_alt_del: t.t("dashboard.send_ctrl_alt_del").to_string(),
                                auto_resize: t.t("dashboard.toolbar_auto_resize").to_string(),
                                clipboard: t.t("dashboard.toolbar_clipboard").to_string(),
                            },
                            DisplayMenuCallbacks {
                                on_hover: Box::new(move |hovered, _, cx| {
                                    app_for_hover.update(cx, |this, cx| {
                                        this.set_top_menu_hover(hovered, cx);
                                    });
                                }),
                                on_select_category: Box::new(move |category, _, cx| {
                                    app_for_cat.update(cx, |this, cx| {
                                        this.select_display_menu_category(category, cx);
                                    });
                                }),
                                on_send_cad: Box::new(on_app(cx, |this, cx| {
                                    this.display_view.update(cx, |view, _| {
                                        view.send_ctrl_alt_del();
                                    });
                                    this.close_display_menu(cx);
                                })),
                                on_toggle_auto_resize: Box::new(on_app(cx, move |this, cx| {
                                    this.toggle_vm_auto_guest_resolution(vm_id_resize.clone(), cx);
                                })),
                                on_toggle_clipboard: Box::new(on_app(cx, move |this, cx| {
                                    this.toggle_vm_clipboard_sharing(vm_id_clip.clone(), cx);
                                })),
                            },
                        );
                        el.when_some(overlay, |el, ov| el.child(ov))
                    })
                    .when(dock_visible, |el| {
                        let anim_epoch = app.float_dock_anim_epoch;
                        let app_for_panel = cx.entity().clone();
                        let pill = div()
                            .flex()
                            .items_center()
                            .gap(Tokens::GAP_2XS)
                            .px(px(5.0))
                            .py(px(4.0))
                            .rounded(Tokens::RADIUS_PILL)
                            .bg(theme.pill_float_bg)
                            .border_1()
                            .border_color(theme.pill_float_border)
                            .shadow(theme.shadow_float_pill())
                            .child(float_pill_btn(
                                "float-pause",
                                if is_paused {
                                    "icons/play-fill.svg"
                                } else {
                                    "icons/pause.svg"
                                },
                                if is_paused {
                                    t.t("dashboard.resume_vm").to_string()
                                } else {
                                    t.t("dashboard.pause_vm").to_string()
                                },
                                pill_fg,
                                float_btn_hover,
                                {
                                    let vm_id = vm.id.clone();
                                    on_app(cx, move |this, cx| {
                                        this.pause_or_resume_vm(vm_id.clone(), cx);
                                    })
                                },
                            ))
                            .child(float_pill_btn(
                                "float-shutdown",
                                "icons/power.svg",
                                if is_shutting_down {
                                    t.t("dashboard.force_stop_vm").to_string()
                                } else {
                                    t.t("dashboard.shutdown_acpi").to_string()
                                },
                                if is_shutting_down {
                                    theme.danger
                                } else {
                                    pill_fg
                                },
                                float_btn_hover,
                                {
                                    let vm_id = vm.id.clone();
                                    on_app(cx, move |this, cx| {
                                        if is_shutting_down {
                                            this.stop_vm(vm_id.clone(), cx);
                                        } else {
                                            this.shutdown_vm_acpi(vm_id.clone(), cx);
                                        }
                                    })
                                },
                            ))
                            .child(float_pill_btn(
                                "float-force-stop",
                                "icons/refresh-cw.svg",
                                t.t("dashboard.reset_qmp").to_string(),
                                pill_fg,
                                float_btn_hover,
                                {
                                    let vm_id = vm.id.clone();
                                    on_app(cx, move |this, cx| {
                                        this.reset_vm_qmp(vm_id.clone(), cx);
                                    })
                                },
                            ))
                            .child(
                                div()
                                    .w(px(1.0))
                                    .h(px(16.0))
                                    .mx(px(3.0))
                                    .bg(theme.pill_float_border)
                                    .flex_shrink_0(),
                            )
                            .child(float_pill_btn(
                                "float-snapshot",
                                "icons/camera.svg",
                                t.t("dashboard.tab_snapshots").to_string(),
                                pill_fg,
                                float_btn_hover,
                                on_app(cx, |this, cx| {
                                    this.close_display_menu(cx);
                                    if !this.saved_settings.advanced_mode {
                                        this.toggle_advanced_mode(cx);
                                    }
                                    this.set_vm_tab(VmDetailTab::Snapshots, cx);
                                }),
                            ))
                            .with_animation(
                                ("float-dock-pill-anim", anim_epoch),
                                Animation::new(Duration::from_millis(160))
                                    .with_easing(ease_out_quint()),
                                |el, delta| {
                                    el.opacity(delta).relative().top(px(10.0 * (1.0 - delta)))
                                },
                            );

                        // Hover bridge covers down to the bottom strip so moving up never drops hover.
                        el.child(
                            div()
                                .absolute()
                                .bottom(px(0.0))
                                .left_0()
                                .right_0()
                                .flex()
                                .justify_center()
                                .child(
                                    div()
                                        .id("float-dock-panel")
                                        .occlude()
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                            cx.stop_propagation()
                                        })
                                        .on_hover(move |hovered, _, cx| {
                                            let hovered = *hovered;
                                            app_for_panel.update(cx, |this, cx| {
                                                this.set_float_dock_hover(hovered, cx);
                                            });
                                        })
                                        .pb(px(8.0))
                                        .flex()
                                        .flex_col()
                                        .child(pill),
                                ),
                        )
                    })
            }),
    )
}

fn float_pill_btn(
    id: &'static str,
    icon_path: &'static str,
    label: String,
    fg: gpui::Hsla,
    hover_bg: gpui::Hsla,
    on_click: impl Fn(&mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .px(px(11.0))
        .py(px(6.0))
        .rounded(Tokens::RADIUS_PILL)
        .flex()
        .items_center()
        .gap(Tokens::GAP_SM)
        .text_size(Tokens::TEXT_SM)
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(fg)
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .child(icon(icon_path, px(13.0), fg))
        .child(label)
        .on_click(move |_, window, cx| on_click(window, cx))
}

pub(super) fn spec_strip_item(
    icon_path: &'static str,
    text: String,
    theme: &ThemePalette,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap(Tokens::GAP_SM)
        .text_size(Tokens::TEXT_SM)
        .text_color(theme.text_secondary)
        .child(icon(icon_path, px(13.0), theme.text_muted))
        .child(text)
}

/// Collapsible QEMU command card.
pub(super) fn render_launch_plan_cmd_card(
    app: &RustQApp,
    vm: &VmSpec,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let command = app.preview_command(vm);
    let copy_cmd = command.clone();
    let copy_notice = t.t("dashboard.command_copied").to_string();
    let expanded = app.show_vm_command;
    let copy_bg: gpui::Hsla = rgb(0x27272E).into();
    let copy_hover: gpui::Hsla = rgb(0x32323B).into();
    let toggle_hover_bg = theme.surface_hover;
    let toggle_hover_fg = theme.text_primary;

    div()
        .rounded(Tokens::RADIUS_LG)
        .bg(theme.sidebar_bg)
        .border_1()
        .border_color(theme.border)
        .px(px(12.0))
        .py(px(10.0))
        .flex()
        .flex_col()
        .gap(Tokens::GAP_SM)
        .child(
            div()
                .id("cmd-card-toggle")
                .px(px(4.0))
                .py(px(2.0))
                .rounded(Tokens::RADIUS_SM)
                .flex()
                .items_center()
                .justify_between()
                .gap(Tokens::GAP_SM)
                .cursor_pointer()
                .hover(move |s| s.bg(toggle_hover_bg).text_color(toggle_hover_fg))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(Tokens::GAP_SM)
                        .text_size(Tokens::TEXT_SM)
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.text_secondary)
                        .child(icon(
                            if expanded {
                                "icons/chevron-down.svg"
                            } else {
                                "icons/chevron-right.svg"
                            },
                            px(13.0),
                            theme.text_muted,
                        ))
                        .child(t.t("dashboard.launch_plan_cmd_title").to_string()),
                )
                .on_click(cx.listener(|this, _, _, cx| this.toggle_vm_command(cx))),
        )
        .child(
            div()
                .rounded(Tokens::RADIUS_SM)
                .bg(theme.terminal_bg)
                .px(px(10.0))
                .py(px(8.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(Tokens::GAP_SM)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(Tokens::TEXT_XS)
                        .text_color(theme.terminal_fg)
                        .when(!expanded, |el| el.truncate())
                        .child(command),
                )
                .child(
                    div()
                        .id("cmd-card-copy-btn")
                        .flex_shrink_0()
                        .px(px(10.0))
                        .py(px(4.0))
                        .rounded(Tokens::RADIUS_SM)
                        .bg(copy_bg)
                        .border_1()
                        .border_color(rgba(0xFFFFFF1F))
                        .text_size(Tokens::TEXT_XS)
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(rgb(0xF4F4F5))
                        .cursor_pointer()
                        .hover(move |s| s.bg(copy_hover))
                        .child(t.t("dashboard.copy_command").to_string())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.copy_to_clipboard(
                                copy_cmd.clone(),
                                copy_notice.clone(),
                                false,
                                cx,
                            );
                        })),
                ),
        )
}
