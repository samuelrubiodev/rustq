use std::time::Duration;

use gpui::{
    Animation, AnimationExt, Context, IntoElement, MouseButton, ObjectFit, SharedString, div,
    ease_out_quint, img, prelude::*, px, relative, rgb, rgba,
};
use rustq_compat::{
    CompatResolution, DisplayBackend, FirmwarePlan, LaunchReadiness, PolicyMode, TpmPlan,
};
use rustq_core::{
    AcceleratorKind, BootOrder, DisplayWindowMode, FirmwareMode, GuestOsProfile, NetworkMode,
    VmSpec,
};

use crate::app::{RustQApp, VmDetailTab};
use crate::compat_ui;
use crate::components::{
    ButtonVariant, SimpleTooltip, Tone, banner, button, compat_pill, dropdown_option,
    dropdown_trigger, icon, icon_button, on_app, seg_inline, seg_inline_option, segmented_option,
    settings_list, settings_row, tab_bar, tactile_slider, tactile_switch, toggle_card,
    toggle_card_with_state,
};
use crate::theme::{ThemePalette, Tokens};
use crate::views::display_menu::{
    DisplayMenuCallbacks, DisplayMenuLabels, DisplayMenuState, render_top_menu_overlay,
    render_top_menu_strip,
};
use crate::views::iso_picker::{
    IsoPickerTarget, render_iso_picker_drawer, render_iso_picker_floating,
};
use crate::views::{NavRoute, advanced, network_logs, storage_snapshots};

fn accel_display(accel: AcceleratorKind, t: &crate::i18n::Translator) -> String {
    match accel {
        AcceleratorKind::Auto => t.t("settings.accel_auto").to_string(),
        AcceleratorKind::Whpx => t.t("settings.accel_whpx").to_string(),
        AcceleratorKind::Kvm => t.t("settings.accel_kvm").to_string(),
        AcceleratorKind::Hvf => t.t("settings.accel_hvf").to_string(),
        AcceleratorKind::Tcg => t.t("settings.accel_tcg").to_string(),
    }
}

fn display_backend_label(backend: DisplayBackend, t: &crate::i18n::Translator) -> String {
    match backend {
        DisplayBackend::Cocoa => t.t("dashboard.display_backend_cocoa").to_string(),
        DisplayBackend::Gtk => t.t("dashboard.display_backend_gtk").to_string(),
        DisplayBackend::Sdl => t.t("dashboard.display_backend_sdl").to_string(),
        DisplayBackend::None => t.t("dashboard.display_backend_none").to_string(),
    }
}

fn build_compat_pill_label(
    vm: &VmSpec,
    resolution: &CompatResolution,
    t: &crate::i18n::Translator,
) -> String {
    let accel = resolution
        .plan
        .accelerator
        .qemu_flag()
        .unwrap_or("tcg")
        .to_uppercase();
    let mut parts = Vec::new();
    match resolution.readiness {
        LaunchReadiness::Ready | LaunchReadiness::ReadyWithAdaptations => {
            parts.push(accel);
        }
        LaunchReadiness::ReadyWithWarnings => {
            parts.push(format!("{} · {accel}", vm.architecture.label()));
        }
        LaunchReadiness::Blocked => {
            parts.push(format!("{accel} {}", t.t("ui.compat_pill_blocked")));
        }
    }
    match &resolution.plan.firmware {
        FirmwarePlan::SplitPflash { secure: true, .. }
        | FirmwarePlan::CombinedBios { secure: true, .. } => {
            parts.push("SecureBoot".to_string());
        }
        FirmwarePlan::SplitPflash { secure: false, .. }
        | FirmwarePlan::CombinedBios { secure: false, .. } => {
            parts.push("OVMF".to_string());
        }
        FirmwarePlan::LegacyBios => {
            parts.push("BIOS".to_string());
        }
    }
    if matches!(resolution.plan.tpm, TpmPlan::SwtpmEmulator { .. }) {
        parts.push("TPM 2.0".to_string());
    }
    parts.join(" · ")
}

fn firmware_short_label(vm: &VmSpec) -> String {
    match (vm.firmware, vm.security.tpm_enabled) {
        (FirmwareMode::Uefi, true) => "UEFI TPM 2.0".to_string(),
        (FirmwareMode::Uefi, false) => "UEFI OVMF".to_string(),
        (FirmwareMode::Bios, _) => "BIOS".to_string(),
    }
}

fn plan_firmware_short_label(plan: &rustq_compat::LaunchPlan) -> String {
    let has_tpm = matches!(plan.tpm, TpmPlan::SwtpmEmulator { .. });
    match (&plan.firmware, has_tpm) {
        (
            FirmwarePlan::SplitPflash { secure: true, .. }
            | FirmwarePlan::CombinedBios { secure: true, .. },
            true,
        ) => "UEFI SecureBoot · TPM 2.0".to_string(),
        (
            FirmwarePlan::SplitPflash { secure: true, .. }
            | FirmwarePlan::CombinedBios { secure: true, .. },
            false,
        ) => "UEFI SecureBoot".to_string(),
        (
            FirmwarePlan::SplitPflash { secure: false, .. }
            | FirmwarePlan::CombinedBios { secure: false, .. },
            true,
        ) => "UEFI OVMF · TPM 2.0".to_string(),
        (
            FirmwarePlan::SplitPflash { secure: false, .. }
            | FirmwarePlan::CombinedBios { secure: false, .. },
            false,
        ) => "UEFI OVMF".to_string(),
        (FirmwarePlan::LegacyBios, _) => "BIOS".to_string(),
    }
}

fn render_empty_workspace(
    app: &RustQApp,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    div()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(Tokens::GAP_MD)
        .p(px(32.0))
        .child(
            img(if theme.is_dark {
                "icons/rustq/icon-dark-256.png"
            } else {
                "icons/rustq/icon-light-256.png"
            })
            .size(px(52.0))
            .object_fit(ObjectFit::Contain)
            .flex_shrink_0(),
        )
        .child(
            div()
                .text_size(Tokens::TEXT_MD)
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .child(t.t("dashboard.empty_title").to_string()),
        )
        .child(
            div()
                .max_w(px(380.0))
                .text_center()
                .text_size(Tokens::TEXT_SM)
                .text_color(theme.text_muted)
                .child(t.t("dashboard.empty_body").to_string()),
        )
        .child(div().pt(px(4.0)).child(button(
            "empty-create-vm",
            t.t("nav.create_vm").to_string(),
            Some("icons/plus.svg"),
            ButtonVariant::Primary,
            theme,
            on_app(cx, |this, cx| this.navigate(NavRoute::CreateVm, cx)),
        )))
}

/// Shared VM header (`min_h: 50px`) across Simple and Advanced modes so toggling modes
/// never causes vertical layout jump.
fn render_vm_header(
    app: &RustQApp,
    vm: &VmSpec,
    resolution: &CompatResolution,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let is_advanced = app.saved_settings.advanced_mode;
    let is_running = app.running_vm_ids.contains(&vm.id);
    let is_paused = app.paused_vm_ids.contains(&vm.id);
    let is_shutting_down = app.shutting_down_vm_ids.contains(&vm.id);
    let is_popped_out = app.is_vm_popped_out(&vm.id);
    let bezel_visible = !is_advanced || !app.advanced_stage_collapsed;
    let bezel_has_primary = bezel_visible && ((!is_running && !is_paused) || is_popped_out);
    let header_cta_variant = if bezel_has_primary {
        ButtonVariant::Secondary
    } else {
        ButtonVariant::Primary
    };
    let pill_label = build_compat_pill_label(vm, resolution, t);
    let has_error =
        !is_running && !is_paused && !is_shutting_down && app.vm_diagnoses.contains_key(&vm.id);

    let (dot_color, status_line) = if is_shutting_down {
        (
            Some(theme.warning),
            t.t("dashboard.status_shutting_down").to_string(),
        )
    } else if is_paused {
        (
            Some(theme.warning),
            t.t("dashboard.status_paused").to_string(),
        )
    } else if is_running {
        let uptime = app
            .format_vm_uptime(&vm.id)
            .unwrap_or_else(|| "00:00:00".to_string());
        (
            Some(theme.success),
            format!("{} · {uptime}", t.t("dashboard.status_running")),
        )
    } else if has_error {
        (
            Some(theme.danger),
            t.t("dashboard.status_stopped").to_string(),
        )
    } else {
        (None, t.t("dashboard.status_stopped").to_string())
    };

    let iso_count = vm.iso_path.as_ref().map(|_| 1usize);

    div()
        .min_h(Tokens::HEADER_MIN_HEIGHT)
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_between()
        .gap(Tokens::GAP_MD)
        // Left: VM name + CompatPill + status line
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(Tokens::GAP_XS)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(Tokens::GAP_MD)
                        .flex_wrap()
                        .child(
                            div()
                                .text_size(Tokens::TEXT_LG)
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .truncate()
                                .min_w_0()
                                .child(vm.name.clone()),
                        )
                        .child(compat_pill(
                            "vm-header-compat-pill",
                            pill_label,
                            resolution.readiness,
                            theme,
                            on_app(cx, |this, cx| this.toggle_compat_popover(cx)),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(Tokens::GAP_SM)
                        .text_size(Tokens::TEXT_SM)
                        .text_color(theme.text_muted)
                        .when_some(dot_color, |el, color| {
                            el.child(
                                div()
                                    .size(px(6.0))
                                    .rounded(Tokens::RADIUS_PILL)
                                    .bg(color)
                                    .flex_shrink_0(),
                            )
                        })
                        .child(status_line),
                ),
        )
        // Right: contextual action cluster
        .child(if !is_advanced {
            // Simple Mode: 3 quick icon buttons + 1 primary terracotta CTA (never "Console")
            div()
                .flex()
                .items_center()
                .gap(Tokens::GAP_SM)
                .flex_shrink_0()
                .child(icon_button(
                    "simple-hdr-iso",
                    "icons/disc.svg",
                    t.t("ui.simple_tooltip_iso").to_string(),
                    iso_count,
                    theme,
                    on_app(cx, |this, cx| this.toggle_edit_iso_picker(cx)),
                ))
                .child(icon_button(
                    "simple-hdr-net",
                    "icons/globe.svg",
                    t.t("ui.simple_tooltip_network").to_string(),
                    None,
                    theme,
                    on_app(cx, |this, cx| {
                        if !this.saved_settings.advanced_mode {
                            this.toggle_advanced_mode(cx);
                        }
                        this.set_vm_tab(VmDetailTab::Network, cx);
                    }),
                ))
                .child({
                    let disk_path = vm.disk_path.clone();
                    icon_button(
                        "simple-hdr-folder",
                        "icons/folder.svg",
                        t.t("ui.simple_tooltip_folder").to_string(),
                        None,
                        theme,
                        on_app(cx, move |this, cx| {
                            this.open_vm_folder(disk_path.clone(), cx)
                        }),
                    )
                })
                .child({
                    let vm_id = vm.id.clone();
                    let confirming = app.confirm_delete_vm_id.as_deref() == Some(vm.id.as_str());
                    let delete_tooltip = if confirming {
                        t.t("ui.simple_tooltip_cancel_delete")
                    } else {
                        t.t("ui.simple_tooltip_delete")
                    };
                    icon_button(
                        "simple-hdr-delete",
                        "icons/trash.svg",
                        delete_tooltip.to_string(),
                        None,
                        theme,
                        on_app(cx, move |this, cx| {
                            if confirming {
                                this.cancel_delete_vm(cx);
                            } else {
                                this.request_delete_vm(vm_id.clone(), cx);
                            }
                        }),
                    )
                })
                .child(if is_paused {
                    let vm_id = vm.id.clone();
                    button(
                        "simple-primary-resume",
                        t.t("dashboard.resume_vm").to_string(),
                        Some("icons/play-fill.svg"),
                        header_cta_variant,
                        theme,
                        on_app(cx, move |this, cx| {
                            this.pause_or_resume_vm(vm_id.clone(), cx)
                        }),
                    )
                    .into_any_element()
                } else if is_running {
                    let vm_id = vm.id.clone();
                    button(
                        "simple-primary-display",
                        t.t("dashboard.open_display").to_string(),
                        Some("icons/monitor.svg"),
                        header_cta_variant,
                        theme,
                        on_app(cx, move |this, cx| {
                            this.open_vm_display(vm_id.clone(), cx);
                        }),
                    )
                    .into_any_element()
                } else {
                    let vm_id = vm.id.clone();
                    button(
                        "simple-primary-start",
                        t.t("dashboard.start_vm").to_string(),
                        Some("icons/play-fill.svg"),
                        header_cta_variant,
                        theme,
                        on_app(cx, move |this, cx| this.start_vm(vm_id.clone(), cx)),
                    )
                    .into_any_element()
                })
                .into_any_element()
        } else {
            // Advanced Mode: Pausar + Apagar + Abrir pantalla when running; Iniciar when stopped
            div()
                .flex()
                .items_center()
                .gap(Tokens::GAP_SM)
                .flex_shrink_0()
                .when(is_running || is_paused, |el| {
                    let vm_id_pause = vm.id.clone();
                    let vm_id_shutdown = vm.id.clone();
                    el.child(button(
                        "adv-hdr-pause",
                        if is_paused {
                            t.t("dashboard.resume_vm").to_string()
                        } else {
                            t.t("dashboard.pause_vm").to_string()
                        },
                        Some(if is_paused {
                            "icons/play-fill.svg"
                        } else {
                            "icons/pause.svg"
                        }),
                        ButtonVariant::Secondary,
                        theme,
                        on_app(cx, move |this, cx| {
                            this.pause_or_resume_vm(vm_id_pause.clone(), cx);
                        }),
                    ))
                    .child(button(
                        "adv-hdr-shutdown",
                        if is_shutting_down {
                            t.t("dashboard.force_stop_vm").to_string()
                        } else {
                            t.t("dashboard.shutdown_acpi").to_string()
                        },
                        Some("icons/power.svg"),
                        if is_shutting_down {
                            ButtonVariant::Danger
                        } else {
                            ButtonVariant::Secondary
                        },
                        theme,
                        on_app(cx, move |this, cx| {
                            if is_shutting_down {
                                this.stop_vm(vm_id_shutdown.clone(), cx);
                            } else {
                                this.shutdown_vm_acpi(vm_id_shutdown.clone(), cx);
                            }
                        }),
                    ))
                    .child({
                        let vm_id_display = vm.id.clone();
                        button(
                            "adv-hdr-display",
                            t.t("dashboard.open_display").to_string(),
                            Some("icons/monitor.svg"),
                            header_cta_variant,
                            theme,
                            on_app(cx, move |this, cx| {
                                this.open_vm_display(vm_id_display.clone(), cx);
                            }),
                        )
                    })
                })
                .when(!is_running && !is_paused, |el| {
                    let vm_id = vm.id.clone();
                    el.child(button(
                        "adv-hdr-start",
                        t.t("dashboard.start_vm").to_string(),
                        Some("icons/play-fill.svg"),
                        header_cta_variant,
                        theme,
                        on_app(cx, move |this, cx| this.start_vm(vm_id.clone(), cx)),
                    ))
                })
                .into_any_element()
        })
}

/// VM display bezel hosting the live embedded VNC/RFB preview when active,
/// with graceful fallback to the OS status stage while connecting or stopped.
fn render_stage_bezel(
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

/// Floating `CompatPreflightPopover` anchored under the VM header pill.
fn render_compat_popover(
    app: &RustQApp,
    vm: &VmSpec,
    resolution: &CompatResolution,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let plan = &resolution.plan;
    let diagnostics = compat_ui::deduplicated_diagnostic_messages(&resolution.diagnostics, t);
    let pending_actions = compat_ui::filter_pending_actions(resolution);
    let hover_bg = theme.surface_hover;
    let border_strong = theme.border_strong;

    let checks = vec![
        (
            t.t("dashboard.field_accelerator").to_string(),
            format!(
                "{} ({})",
                plan.accelerator.qemu_flag().unwrap_or("tcg").to_uppercase(),
                plan.machine.name
            ),
        ),
        (
            t.t("dashboard.field_firmware").to_string(),
            plan_firmware_short_label(plan),
        ),
        (
            t.t("dashboard.field_cpu_model").to_string(),
            plan.cpu.model.clone(),
        ),
        (
            t.t("dashboard.field_graphics_display").to_string(),
            format!(
                "{} · {}",
                plan.devices.gpu_device,
                display_backend_label(plan.devices.display_backend, t)
            ),
        ),
    ];

    div()
        .id("compat-preflight-popover")
        .absolute()
        .top(px(56.0))
        .left(px(2.0))
        .w(px(400.0))
        .max_h(px(460.0))
        .overflow_hidden()
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .rounded(Tokens::RADIUS_LG)
        .bg(theme.surface_elevated)
        .border_1()
        .border_color(border_strong)
        .shadow(theme.shadow_popover())
        .px(px(14.0))
        .py(px(12.0))
        .flex()
        .flex_col()
        .gap(Tokens::GAP_MD)
        // Header (pinned, never clipped)
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(Tokens::TEXT_SM)
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child(t.t("dashboard.compat_popover_title").to_string()),
                )
                .child(
                    div()
                        .id("compat-popover-close-x")
                        .size(px(24.0))
                        .rounded(Tokens::RADIUS_SM)
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover_bg))
                        .child(icon("icons/x.svg", px(12.0), theme.text_muted))
                        .on_click(cx.listener(|this, _, _, cx| this.close_popovers(cx))),
                ),
        )
        // Scrollable middle body (checks, strict hint, diagnostics, actions, recovery card)
        .child(
            div()
                .id("compat-popover-scroll-body")
                .flex_1()
                .min_h_0()
                .max_h(px(330.0))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(Tokens::GAP_MD)
                // Check rows
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .children(checks.into_iter().map(|(k, v)| {
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(Tokens::GAP_MD)
                                .py(px(4.0))
                                .text_size(Tokens::TEXT_SM)
                                .child(div().text_color(theme.text_muted).child(k))
                                .child(
                                    div()
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(theme.text_primary)
                                        .truncate()
                                        .min_w_0()
                                        .child(v),
                                )
                        })),
                )
                // Strict-policy block explanation when auto-apply recommendations is disabled
                .when(
                    resolution.readiness == LaunchReadiness::Blocked
                        && app.active_policy_mode() == PolicyMode::Strict,
                    |el| {
                        el.child(banner(
                            t.t("ui.compat_popover_strict_blocked_hint").to_string(),
                            Tone::Warning,
                            "icons/alert-triangle.svg",
                            theme,
                        ))
                    },
                )
                // Diagnostics list (if any)
                .when(!diagnostics.is_empty(), |el| {
                    el.child(
                        div()
                            .pt(px(6.0))
                            .border_t_1()
                            .border_color(theme.border_subtle)
                            .flex()
                            .flex_col()
                            .gap(Tokens::GAP_XS)
                            .children(diagnostics.into_iter().map(|(_severity, msg)| {
                                div()
                                    .text_size(Tokens::TEXT_XS)
                                    .text_color(theme.text_secondary)
                                    .child(format!("• {msg}"))
                            })),
                    )
                })
                // 1-click rustq-compat recovery actions
                .when(!pending_actions.is_empty(), |el| {
                    el.child(
                        div()
                            .pt(px(6.0))
                            .border_t_1()
                            .border_color(theme.border_subtle)
                            .flex()
                            .flex_wrap()
                            .gap(Tokens::GAP_SM)
                            .children(pending_actions.into_iter().enumerate().map(
                                |(idx, action)| {
                                    let label = compat_ui::compat_action_label(action, t);
                                    let vm_id = vm.id.clone();
                                    button(
                                        SharedString::from(format!("popover-compat-act-{idx}")),
                                        label,
                                        None,
                                        ButtonVariant::Secondary,
                                        theme,
                                        on_app(cx, move |this, cx| {
                                            this.apply_compat_action(&vm_id, action, cx);
                                        }),
                                    )
                                },
                            )),
                    )
                })
                // Post-exit Diagnosis & Guided Recovery (when present)
                .when(
                    app.vm_diagnoses.contains_key(&vm.id)
                        || app.vm_recovery_sessions.contains_key(&vm.id),
                    |el| {
                        el.child(
                            div()
                                .pt(px(6.0))
                                .border_t_1()
                                .border_color(theme.border_subtle)
                                .child(compat_ui::render_diagnosis_and_recovery_card(
                                    "popover-diag",
                                    &vm.id,
                                    app.vm_diagnoses.get(&vm.id),
                                    app.vm_recovery_sessions.get(&vm.id),
                                    app.active_recovery_trial.as_ref(),
                                    app.saved_settings.advanced_mode,
                                    theme,
                                    t,
                                    cx,
                                )),
                        )
                    },
                ),
        )
}

/// Quick specs popover for Simple Mode (`Editar specs`) so users can tune vCPU/RAM/ISO
/// without being kicked out of Simple Mode.
fn render_quick_specs_popover(
    app: &RustQApp,
    vm: &VmSpec,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let effective = app
        .editing_vm
        .as_ref()
        .filter(|e| e.id == vm.id)
        .unwrap_or(vm);
    let cpu_val = u32::from(effective.cpu_cores);
    let ram_gib = (effective.memory_mib / 1024).max(1);
    let cpu_stops = app.capabilities.cpu_presets();
    let ram_stops = app.capabilities.ram_presets_gib();
    let hover_bg = theme.surface_hover;
    let is_running = app.running_vm_ids.contains(&vm.id);
    let dirty = app.hardware_has_pending_changes(vm);

    div()
        .id("quick-specs-popover")
        .absolute()
        .bottom(px(36.0))
        .right(px(2.0))
        .w(px(360.0))
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .rounded(Tokens::RADIUS_LG)
        .bg(theme.surface_elevated)
        .border_1()
        .border_color(theme.border_strong)
        .shadow(theme.shadow_popover())
        .px(px(14.0))
        .py(px(12.0))
        .flex()
        .flex_col()
        .gap(Tokens::GAP_MD)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(Tokens::TEXT_SM)
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child(t.t("dashboard.edit_specs").to_string()),
                )
                .child(
                    div()
                        .id("quick-specs-close")
                        .size(px(24.0))
                        .rounded(Tokens::RADIUS_SM)
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover_bg))
                        .child(icon("icons/x.svg", px(12.0), theme.text_muted))
                        .on_click(cx.listener(|this, _, _, cx| this.close_popovers(cx))),
                ),
        )
        .when(is_running, |el| {
            el.child(render_cold_edit_bar(dirty, theme, t, cx))
        })
        .child(tactile_slider(
            "quick-cpu",
            t.t("dashboard.cpu_cores_label").to_string(),
            app.edit_cpu_input.clone(),
            &cpu_stops,
            cpu_val,
            "",
            theme,
            {
                let entity = cx.entity().clone();
                move |stop, _, cx| {
                    entity.update(cx, |this, cx| {
                        this.apply_tactile_hardware_edit(|d| d.cpu_cores = stop as u16, cx);
                    });
                }
            },
        ))
        .child(tactile_slider(
            "quick-ram",
            t.t("dashboard.ram_memory_label").to_string(),
            app.edit_ram_input.clone(),
            &ram_stops,
            ram_gib,
            " GB",
            theme,
            {
                let entity = cx.entity().clone();
                move |stop, _, cx| {
                    entity.update(cx, |this, cx| {
                        this.apply_tactile_hardware_edit(|d| d.memory_mib = stop * 1024, cx);
                    });
                }
            },
        ))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .pt(px(2.0))
                .child({
                    let accent_hover = theme.accent_hover;
                    div()
                        .id("quick-specs-open-adv")
                        .text_size(Tokens::TEXT_XS)
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.accent)
                        .cursor_pointer()
                        .hover(move |s| s.text_color(accent_hover))
                        .child(t.t("dashboard.more_options_advanced").to_string())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.quick_specs_popover_open = false;
                            if !this.saved_settings.advanced_mode {
                                this.toggle_advanced_mode(cx);
                            }
                            this.set_vm_tab(VmDetailTab::Hardware, cx);
                        }))
                })
                .child(
                    div()
                        .id("quick-specs-done")
                        .px(px(10.0))
                        .py(px(4.0))
                        .rounded(Tokens::RADIUS_SM)
                        .bg(theme.surface)
                        .border_1()
                        .border_color(theme.border)
                        .text_size(Tokens::TEXT_XS)
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.text_primary)
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover_bg))
                        .child(t.t("dashboard.close").to_string())
                        .on_click(cx.listener(|this, _, _, cx| this.close_popovers(cx))),
                ),
        )
}

fn render_cold_edit_bar(
    dirty: bool,
    theme: &ThemePalette,
    t: &crate::i18n::Translator,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let hover_bg = theme.surface_hover;
    let accent_hover = theme.accent_hover;
    div()
        .px(px(10.0))
        .py(px(7.0))
        .rounded(Tokens::RADIUS_MD)
        .bg(if dirty {
            theme.accent_subtle
        } else {
            theme.sidebar_bg
        })
        .border_1()
        .border_color(if dirty {
            theme.accent_border
        } else {
            theme.border
        })
        .flex()
        .items_center()
        .justify_between()
        .gap(Tokens::GAP_SM)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(Tokens::TEXT_XS)
                .text_color(if dirty {
                    theme.text_primary
                } else {
                    theme.text_secondary
                })
                .child(if dirty {
                    t.t("dashboard.cold_edit_pending").to_string()
                } else {
                    t.t("dashboard.cold_edit_running_hint").to_string()
                }),
        )
        .when(dirty, |el| {
            el.child(
                div()
                    .flex()
                    .items_center()
                    .gap(Tokens::GAP_SM)
                    .flex_shrink_0()
                    .child(
                        div()
                            .id("cold-edit-apply")
                            .px(px(9.0))
                            .py(px(3.0))
                            .rounded(Tokens::RADIUS_SM)
                            .bg(theme.accent)
                            .text_size(Tokens::TEXT_XS)
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.text_on_accent)
                            .cursor_pointer()
                            .hover(move |s| s.bg(accent_hover))
                            .child(t.t("dashboard.apply").to_string())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.apply_hardware_and_restart(cx);
                            })),
                    )
                    .child(
                        div()
                            .id("cold-edit-discard")
                            .px(px(9.0))
                            .py(px(3.0))
                            .rounded(Tokens::RADIUS_SM)
                            .bg(theme.surface)
                            .border_1()
                            .border_color(theme.border)
                            .text_size(Tokens::TEXT_XS)
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.text_primary)
                            .cursor_pointer()
                            .hover(move |s| s.bg(hover_bg))
                            .child(t.t("dashboard.discard").to_string())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.discard_hardware_changes(cx);
                            })),
                    ),
            )
        })
}

fn spec_strip_item(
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

fn render_simple_stage(
    app: &RustQApp,
    vm: &VmSpec,
    resolution: &CompatResolution,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let ram_gib = (vm.memory_mib / 1024).max(1);
    let accel = resolution
        .plan
        .accelerator
        .qemu_flag()
        .unwrap_or("tcg")
        .to_uppercase();
    let fw = firmware_short_label(vm);
    let hover_fg = theme.text_primary;

    div()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .flex()
        .flex_col()
        .gap(Tokens::GAP_MD)
        .child(render_stage_bezel(app, vm, false, theme, cx))
        // Bottom unboxed spec strip
        .child(
            div()
                .flex_shrink_0()
                .px(px(4.0))
                .py(px(2.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(Tokens::GAP_MD)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(Tokens::GAP_MD)
                        .flex_wrap()
                        .child(spec_strip_item(
                            "icons/cpu.svg",
                            format!("{} vCPU", vm.cpu_cores),
                            theme,
                        ))
                        .child(
                            div()
                                .text_size(Tokens::TEXT_SM)
                                .text_color(theme.text_muted.opacity(0.6))
                                .child("·"),
                        )
                        .child(spec_strip_item(
                            "icons/memory-stick.svg",
                            format!("{ram_gib} GB RAM"),
                            theme,
                        ))
                        .child(
                            div()
                                .text_size(Tokens::TEXT_SM)
                                .text_color(theme.text_muted.opacity(0.6))
                                .child("·"),
                        )
                        .child(spec_strip_item(
                            "icons/database.svg",
                            format!("{} GB {}", vm.disk_size_gib, vm.disk_format.as_str()),
                            theme,
                        ))
                        .child(
                            div()
                                .text_size(Tokens::TEXT_SM)
                                .text_color(theme.text_muted.opacity(0.6))
                                .child("·"),
                        )
                        .child(spec_strip_item("icons/zap.svg", accel, theme))
                        .child(
                            div()
                                .text_size(Tokens::TEXT_SM)
                                .text_color(theme.text_muted.opacity(0.6))
                                .child("·"),
                        )
                        .child(spec_strip_item("icons/shield.svg", fw, theme)),
                )
                .child(
                    div()
                        .id("simple-edit-specs-link")
                        .flex()
                        .items_center()
                        .gap(Tokens::GAP_XS)
                        .flex_shrink_0()
                        .text_size(Tokens::TEXT_SM)
                        .text_color(theme.text_secondary)
                        .cursor_pointer()
                        .hover(move |s| s.text_color(hover_fg))
                        .child(icon("icons/edit-2.svg", px(12.5), theme.text_muted))
                        .child(t.t("dashboard.edit_specs").to_string())
                        .child(icon("icons/chevron-right.svg", px(12.0), theme.text_muted))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_quick_specs_popover(cx);
                        })),
                ),
        )
}

/// Collapsible QEMU command card.
fn render_launch_plan_cmd_card(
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

/// Renders the Hardware controls tab (CPU, RAM, disk usage, firmware and security toggles).
fn render_hardware_tab(
    app: &RustQApp,
    vm: &VmSpec,
    resolution: &CompatResolution,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let is_running = app.running_vm_ids.contains(&vm.id);
    let dirty = app.hardware_has_pending_changes(vm);
    let effective = app
        .editing_vm
        .as_ref()
        .filter(|e| e.id == vm.id)
        .unwrap_or(vm);

    let cpu_val = u32::from(effective.cpu_cores);
    let ram_gib = (effective.memory_mib / 1024).max(1);
    let cpu_stops = app.capabilities.cpu_presets();
    let ram_stops = app.capabilities.ram_presets_gib();

    // Honest disk usage ratio when `selected_disk_info` is loaded
    let (disk_readout, disk_fraction) = if let Some(info) = &app.selected_disk_info {
        let used_gib = (info.actual_size_bytes as f64) / (1024.0 * 1024.0 * 1024.0);
        let total_gib = (info.virtual_size_bytes as f64 / (1024.0 * 1024.0 * 1024.0))
            .max(vm.disk_size_gib as f64)
            .max(1.0);
        let pct = (used_gib / total_gib).clamp(0.03, 1.0) as f32;
        let used_label = if info.actual_size_bytes < 1024 * 1024 * 1024 {
            format!(
                "{:.1} MB",
                (info.actual_size_bytes as f64) / (1024.0 * 1024.0)
            )
        } else {
            format!("{used_gib:.2} GB")
        };
        (format!("{used_label} / {total_gib:.0} GB"), pct)
    } else {
        (format!("— / {} GB", vm.disk_size_gib), 0.0)
    };

    let uefi_on = effective.firmware == FirmwareMode::Uefi;
    let tpm_on = effective.security.tpm_enabled;
    let secboot_on = effective.security.secure_boot;
    let nat_on = effective.network.mode == NetworkMode::UserNat;
    let qemu_facts = app.qemu_facts_for(effective.architecture);
    let sec_caps = compat_ui::hardware_security_capabilities(
        &qemu_facts,
        effective.architecture,
        resolution.plan.accelerator,
        effective.guest_os,
        effective.security.win11_assist,
        t,
    );

    div()
        .id("adv-hardware-right-scroll")
        .flex_1()
        .w_full()
        .min_w_0()
        .min_h_0()
        .pb(Tokens::PAGE_PAD_Y)
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(Tokens::GAP_LG)
        .when(is_running, |el| {
            el.child(render_cold_edit_bar(dirty, theme, t, cx))
        })
        .child(tactile_slider(
            "hw-cpu",
            t.t("dashboard.cpu_cores_label").to_string(),
            app.edit_cpu_input.clone(),
            &cpu_stops,
            cpu_val,
            "",
            theme,
            {
                let entity = cx.entity().clone();
                move |stop, _, cx| {
                    entity.update(cx, |this, cx| {
                        this.apply_tactile_hardware_edit(|d| d.cpu_cores = stop as u16, cx);
                    });
                }
            },
        ))
        .child(tactile_slider(
            "hw-ram",
            t.t("dashboard.ram_memory_label").to_string(),
            app.edit_ram_input.clone(),
            &ram_stops,
            ram_gib,
            " GB",
            theme,
            {
                let entity = cx.entity().clone();
                move |stop, _, cx| {
                    entity.update(cx, |this, cx| {
                        this.apply_tactile_hardware_edit(|d| d.memory_mib = stop * 1024, cx);
                    });
                }
            },
        ))
        // Storage honest bar block
        .child(
            div()
                .flex()
                .flex_col()
                .gap(Tokens::GAP_SM)
                .pb(px(14.0))
                .border_b_1()
                .border_color(theme.border_subtle)
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .justify_between()
                        .child(
                            div()
                                .text_size(Tokens::TEXT_SM)
                                .text_color(theme.text_secondary)
                                .child(t.t("dashboard.tab_storage").to_string()),
                        )
                        .child(
                            div()
                                .text_size(Tokens::TEXT_MD)
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .child(disk_readout),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .h(px(7.0))
                        .rounded(Tokens::RADIUS_PILL)
                        .bg(theme.slider_track)
                        .overflow_hidden()
                        .when(disk_fraction > 0.0, |bar| {
                            bar.child(
                                div()
                                    .h_full()
                                    .w(relative(disk_fraction))
                                    .rounded(Tokens::RADIUS_PILL)
                                    .bg(theme.text_secondary),
                            )
                        }),
                )
                .child(
                    div()
                        .text_size(Tokens::TEXT_XS)
                        .text_color(theme.text_muted)
                        .child({
                            let disk_fmt = app
                                .selected_disk_info
                                .as_ref()
                                .map(|d| d.format.as_str())
                                .unwrap_or_else(|| vm.disk_format.as_str());
                            format!("VirtIO ({disk_fmt})")
                        }),
                ),
        )
        // 2x2 Tactile Toggle Cards (100% Flexbox)
        .child(
            div()
                .mt_auto()
                .flex()
                .flex_col()
                .gap(Tokens::GAP_SM)
                .child(
                    div()
                        .flex()
                        .gap(Tokens::GAP_SM)
                        .child(toggle_card_with_state(
                            "toggle-hw-uefi",
                            "UEFI (OVMF)",
                            sec_caps.uefi_reason.map(SharedString::from),
                            uefi_on,
                            !sec_caps.uefi_available,
                            theme,
                            on_app(cx, move |this, cx| {
                                this.apply_tactile_hardware_edit(
                                    |d| {
                                        if d.firmware == FirmwareMode::Uefi {
                                            d.firmware = FirmwareMode::Bios;
                                            d.security.secure_boot = false;
                                        } else {
                                            d.firmware = FirmwareMode::Uefi;
                                        }
                                    },
                                    cx,
                                );
                            }),
                        ))
                        .child(toggle_card_with_state(
                            "toggle-hw-tpm",
                            "TPM 2.0",
                            sec_caps.tpm_reason.map(SharedString::from),
                            tpm_on,
                            !sec_caps.tpm_available,
                            theme,
                            on_app(cx, move |this, cx| {
                                this.apply_tactile_hardware_edit(
                                    |d| d.security.tpm_enabled = !d.security.tpm_enabled,
                                    cx,
                                );
                            }),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .gap(Tokens::GAP_SM)
                        .child(toggle_card_with_state(
                            "toggle-hw-secboot",
                            "SecureBoot",
                            sec_caps.secure_boot_reason.map(SharedString::from),
                            secboot_on,
                            !sec_caps.secure_boot_available,
                            theme,
                            on_app(cx, move |this, cx| {
                                this.apply_tactile_hardware_edit(
                                    |d| {
                                        d.security.secure_boot = !d.security.secure_boot;
                                        if d.security.secure_boot {
                                            d.firmware = FirmwareMode::Uefi;
                                        }
                                    },
                                    cx,
                                );
                            }),
                        ))
                        .child(toggle_card(
                            "toggle-hw-nat",
                            t.t("dashboard.toggle_network_nat").to_string(),
                            nat_on,
                            theme,
                            on_app(cx, move |this, cx| {
                                this.apply_tactile_hardware_edit(
                                    |d| {
                                        d.network.mode = if d.network.mode == NetworkMode::UserNat {
                                            NetworkMode::Isolated
                                        } else {
                                            NetworkMode::UserNat
                                        };
                                    },
                                    cx,
                                );
                            }),
                        )),
                ),
        )
}

/// Advanced `Resumen` tab: OS summary + ISO attach/eject + Boot order + Accelerator + Clone/Delete.
fn render_overview_tab(
    app: &RustQApp,
    vm: &VmSpec,
    resolution: &CompatResolution,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let is_running = app.running_vm_ids.contains(&vm.id);
    let dirty = app.hardware_has_pending_changes(vm);
    let effective = app
        .editing_vm
        .as_ref()
        .filter(|e| e.id == vm.id)
        .unwrap_or(vm);
    let confirming_delete = app.confirm_delete_vm_id.as_deref() == Some(vm.id.as_str());
    let iso_display = effective
        .iso_path
        .as_ref()
        .and_then(|p| p.file_name())
        .map(|f| f.to_string_lossy().to_string())
        .unwrap_or_else(|| t.t("dashboard.no_iso").to_string());

    div()
        .id("adv-overview-scroll")
        .flex_1()
        .w_full()
        .min_w_0()
        .min_h_0()
        .pb(Tokens::PAGE_PAD_Y)
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(Tokens::GAP_MD)
        .when(is_running, |el| {
            el.child(render_cold_edit_bar(dirty, theme, t, cx))
        })
        // Diagnosis & Guided Recovery (if present)
        .when(
            app.vm_diagnoses.contains_key(&vm.id) || app.vm_recovery_sessions.contains_key(&vm.id),
            |el| {
                el.child(compat_ui::render_diagnosis_and_recovery_card(
                    "ov-diag",
                    &vm.id,
                    app.vm_diagnoses.get(&vm.id),
                    app.vm_recovery_sessions.get(&vm.id),
                    app.active_recovery_trial.as_ref(),
                    app.saved_settings.advanced_mode,
                    theme,
                    t,
                    cx,
                ))
            },
        )
        // OS summary, core spec & boot SettingsList
        .child(
            settings_list(theme)
                .child(compat_ui::render_os_summary_row(
                    "ov-iso",
                    vm.guest_os,
                    vm.iso_path.as_deref().and_then(|p| app.cached_iso_facts(p)),
                    app.expanded_iso_details.contains("ov-iso"),
                    Some(vm.id.clone()),
                    theme,
                    t,
                    cx,
                ))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .child(settings_row(
                            t.t("dashboard.field_iso_media").to_string(),
                            iso_display,
                            div()
                                .flex()
                                .items_center()
                                .gap(Tokens::GAP_SM)
                                .child(button(
                                    "ov-pick-iso",
                                    t.t("dashboard.select_iso").to_string(),
                                    Some("icons/disc.svg"),
                                    ButtonVariant::Secondary,
                                    theme,
                                    on_app(cx, |this, cx| this.toggle_edit_iso_picker(cx)),
                                ))
                                .when(effective.iso_path.is_some(), |el| {
                                    el.child(button(
                                        "ov-eject-iso",
                                        t.t("dashboard.eject_iso").to_string(),
                                        None,
                                        ButtonVariant::Ghost,
                                        theme,
                                        on_app(cx, |this, cx| {
                                            this.apply_tactile_hardware_edit(
                                                |d| d.iso_path = None,
                                                cx,
                                            );
                                        }),
                                    ))
                                }),
                            false,
                            theme,
                        ))
                        .when(app.edit_iso_picker_open, |el| {
                            el.child(render_iso_picker_drawer(
                                "ov-iso-picker",
                                app,
                                effective.iso_path.as_deref(),
                                IsoPickerTarget::EditVm,
                                theme,
                                cx,
                            ))
                        }),
                )
                .child(settings_row(
                    t.t("dashboard.field_boot_order").to_string(),
                    String::new(),
                    seg_inline(theme)
                        .child(seg_inline_option(
                            "boot-disk-iso",
                            t.t("dashboard.boot_disk_first").to_string(),
                            effective.boot_order == BootOrder::DiskThenIso,
                            theme,
                            on_app(cx, |this, cx| {
                                this.apply_tactile_hardware_edit(
                                    |d| d.boot_order = BootOrder::DiskThenIso,
                                    cx,
                                );
                            }),
                        ))
                        .child(seg_inline_option(
                            "boot-iso-disk",
                            t.t("dashboard.boot_iso_first").to_string(),
                            effective.boot_order == BootOrder::IsoThenDisk,
                            theme,
                            on_app(cx, |this, cx| {
                                this.apply_tactile_hardware_edit(
                                    |d| d.boot_order = BootOrder::IsoThenDisk,
                                    cx,
                                );
                            }),
                        ))
                        .child(seg_inline_option(
                            "boot-menu",
                            t.t("dashboard.boot_menu").to_string(),
                            effective.boot_order == BootOrder::BootMenu,
                            theme,
                            on_app(cx, |this, cx| {
                                this.apply_tactile_hardware_edit(
                                    |d| d.boot_order = BootOrder::BootMenu,
                                    cx,
                                );
                            }),
                        )),
                    false,
                    theme,
                ))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(settings_row(
                            t.t("dashboard.field_accelerator").to_string(),
                            format!(
                                "{} · {}",
                                resolution
                                    .plan
                                    .accelerator
                                    .qemu_flag()
                                    .unwrap_or("tcg")
                                    .to_uppercase(),
                                vm.architecture.label(),
                            ),
                            dropdown_trigger(
                                "ov-accel-dropdown",
                                accel_display(effective.accelerator, t),
                                app.overview_accel_dropdown_open,
                                false,
                                theme,
                                on_app(cx, |this, cx| this.toggle_overview_accel_dropdown(cx)),
                            ),
                            false,
                            theme,
                        ))
                        .when(app.overview_accel_dropdown_open, |d| {
                            d.child(
                                div()
                                    .px(px(14.0))
                                    .py(px(8.0))
                                    .bg(theme.control_bg)
                                    .border_t_1()
                                    .border_b_1()
                                    .border_color(theme.border_subtle)
                                    .flex()
                                    .flex_col()
                                    .gap(Tokens::GAP_XS)
                                    .children(AcceleratorKind::ALL.into_iter().map(|acc| {
                                        dropdown_option(
                                            SharedString::from(format!("ov-acc-{acc:?}")),
                                            accel_display(acc, t),
                                            "",
                                            effective.accelerator == acc,
                                            theme,
                                            on_app(cx, move |this, cx| {
                                                this.apply_tactile_hardware_edit(
                                                    move |d| d.accelerator = acc,
                                                    cx,
                                                );
                                                if this.overview_accel_dropdown_open {
                                                    this.toggle_overview_accel_dropdown(cx);
                                                }
                                            }),
                                        )
                                    })),
                            )
                        }),
                )
                .child(settings_row(
                    t.t("dashboard.clipboard_sharing_label").to_string(),
                    t.t("dashboard.clipboard_sharing_desc").to_string(),
                    tactile_switch(
                        "ov-toggle-clipboard-sharing",
                        effective.clipboard_sharing,
                        false,
                        theme,
                        on_app(cx, |this, cx| {
                            this.apply_tactile_hardware_edit(
                                |d| d.clipboard_sharing = !d.clipboard_sharing,
                                cx,
                            );
                        }),
                    ),
                    false,
                    theme,
                ))
                .child(settings_row(
                    t.t("dashboard.vm_directory").to_string(),
                    vm.disk_path
                        .parent()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| vm.disk_path.display().to_string()),
                    button(
                        "ov-open-folder",
                        t.t("dashboard.open_folder").to_string(),
                        Some("icons/folder.svg"),
                        ButtonVariant::Secondary,
                        theme,
                        {
                            let disk_path = vm.disk_path.clone();
                            on_app(cx, move |this, cx| {
                                this.open_vm_folder(disk_path.clone(), cx);
                            })
                        },
                    ),
                    true,
                    theme,
                )),
        )
        // Lifecycle & danger actions (Force Stop, Delete VM)
        .child(
            settings_list(theme)
                .when(is_running, |el| {
                    el.child(settings_row(
                        t.t("dashboard.force_stop_vm").to_string(),
                        t.t("dashboard.force_stop_hint").to_string(),
                        button(
                            "ov-force-stop",
                            t.t("dashboard.stop_vm").to_string(),
                            Some("icons/power.svg"),
                            ButtonVariant::Danger,
                            theme,
                            {
                                let vm_id = vm.id.clone();
                                on_app(cx, move |this, cx| this.stop_vm(vm_id.clone(), cx))
                            },
                        ),
                        false,
                        theme,
                    ))
                })
                .child(settings_row(
                    t.t("dashboard.delete_vm").to_string(),
                    t.t("dashboard.delete_vm_hint").to_string(),
                    if confirming_delete {
                        div()
                            .flex()
                            .items_center()
                            .gap(Tokens::GAP_SM)
                            .child(button(
                                "ov-del-confirm",
                                t.t("dashboard.confirm_delete").to_string(),
                                Some("icons/trash.svg"),
                                ButtonVariant::Danger,
                                theme,
                                {
                                    let vm_id = vm.id.clone();
                                    on_app(cx, move |this, cx| {
                                        this.confirm_delete_vm(vm_id.clone(), cx);
                                    })
                                },
                            ))
                            .child(button(
                                "ov-del-cancel",
                                t.t("dashboard.cancel").to_string(),
                                None,
                                ButtonVariant::Ghost,
                                theme,
                                on_app(cx, |this, cx| this.cancel_delete_vm(cx)),
                            ))
                            .into_any_element()
                    } else {
                        button(
                            "ov-del-request",
                            t.t("dashboard.delete_vm").to_string(),
                            Some("icons/trash.svg"),
                            ButtonVariant::Danger,
                            theme,
                            {
                                let vm_id = vm.id.clone();
                                on_app(cx, move |this, cx| {
                                    this.request_delete_vm(vm_id.clone(), cx);
                                })
                            },
                        )
                        .into_any_element()
                    },
                    true,
                    theme,
                )),
        )
}

fn render_advanced_stage(
    app: &RustQApp,
    vm: &VmSpec,
    resolution: &CompatResolution,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let is_running = app.running_vm_ids.contains(&vm.id);
    let collapsed = app.advanced_stage_collapsed;
    let effective = app
        .editing_vm
        .as_ref()
        .filter(|e| e.id == vm.id)
        .unwrap_or(vm);
    let tabs = [
        (VmDetailTab::General, t.t("dashboard.tab_general")),
        (VmDetailTab::Hardware, t.t("dashboard.tab_hardware")),
        (VmDetailTab::Storage, t.t("dashboard.tab_storage")),
        (VmDetailTab::Snapshots, t.t("dashboard.tab_snapshots")),
        (VmDetailTab::Network, t.t("dashboard.tab_network")),
        (VmDetailTab::Logs, t.t("dashboard.tab_logs")),
        (VmDetailTab::Advanced, t.t("dashboard.tab_advanced")),
    ];
    let pane_toggle_icon = if collapsed {
        "icons/panel-left-open.svg"
    } else {
        "icons/panel-left-close.svg"
    };
    let pane_toggle_tooltip = if collapsed {
        t.t("dashboard.show_display_pane").to_string()
    } else {
        t.t("dashboard.hide_display_pane").to_string()
    };

    let pane_toggle_btn = div().flex_shrink_0().child(icon_button(
        "adv-toggle-display-pane",
        pane_toggle_icon,
        pane_toggle_tooltip,
        None,
        theme,
        on_app(cx, |this, cx| {
            this.toggle_advanced_stage_collapsed(cx);
        }),
    ));
    let pane_toggle_btn = if app.advanced_stage_anim_epoch > 0 {
        let anim_epoch = app.advanced_stage_anim_epoch;
        pane_toggle_btn
            .with_animation(
                ("adv-toggle-pane-btn-anim", anim_epoch),
                Animation::new(Duration::from_millis(150)).with_easing(ease_out_quint()),
                move |el, delta| {
                    let nudge = if collapsed { -3.0 } else { 3.0 } * (1.0 - delta);
                    el.relative().left(px(nudge)).opacity(0.65 + 0.35 * delta)
                },
            )
            .into_any_element()
    } else {
        pane_toggle_btn.into_any_element()
    };

    div()
        .flex()
        .flex_row()
        .flex_1()
        .min_w_0()
        .min_h_0()
        // Persistent left column: display bezel + collapsible QEMU command card
        .when(!collapsed || app.advanced_stage_animating, |el| {
            let pane_inner = div()
                .w_full()
                .min_w(px(360.0))
                .h_full()
                .min_h_0()
                .flex()
                .flex_col()
                .gap(Tokens::GAP_MD)
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .flex_col()
                        .child(render_stage_bezel(app, vm, true, theme, cx)),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .child(render_launch_plan_cmd_card(app, effective, theme, cx)),
                );

            let pane_col = if app.advanced_stage_animating && app.advanced_stage_anim_epoch > 0 {
                let anim_epoch = app.advanced_stage_anim_epoch;
                div()
                    .overflow_hidden()
                    .h_full()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(pane_inner)
                    .with_animation(
                        ("adv-display-pane-anim", anim_epoch),
                        Animation::new(Duration::from_millis(210)).with_easing(ease_out_quint()),
                        move |el, delta| {
                            let progress = if collapsed { 1.0 - delta } else { delta };
                            el.w(relative(0.46 * progress))
                                .min_w(px(360.0 * progress))
                                .mr(Tokens::GAP_LG * progress)
                                .opacity(progress)
                                .relative()
                                .left(px(-14.0 * (1.0 - progress)))
                        },
                    )
                    .into_any_element()
            } else {
                div()
                    .w(relative(0.46))
                    .min_w(px(360.0))
                    .mr(Tokens::GAP_LG)
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(pane_inner)
                    .into_any_element()
            };

            el.child(pane_col)
        })
        // Right column: tabbed inspector filling the remaining width
        .child(
            div()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .flex()
                .flex_col()
                .gap(Tokens::GAP_MD)
                // Display pane visibility toggle + segmented tab bar
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(Tokens::GAP_SM)
                        .child(pane_toggle_btn)
                        .child(
                            div()
                                .id("adv-tab-bar-scroll")
                                .flex_1()
                                .min_w_0()
                                .overflow_x_scroll()
                                .flex()
                                .items_center()
                                .child(tab_bar(theme).flex_shrink_0().children(
                                    tabs.into_iter().map(|(tab, label)| {
                                        let active = app.active_vm_tab == tab;
                                        segmented_option(
                                            SharedString::from(format!("adv-tab-{tab:?}")),
                                            label.to_string(),
                                            active,
                                            theme,
                                            on_app(cx, move |this, cx| this.set_vm_tab(tab, cx)),
                                        )
                                    }),
                                )),
                        ),
                )
                // Active tab body
                .child(match app.active_vm_tab {
                    VmDetailTab::General => {
                        render_overview_tab(app, vm, resolution, theme, cx).into_any_element()
                    }
                    VmDetailTab::Hardware => {
                        render_hardware_tab(app, vm, resolution, theme, cx).into_any_element()
                    }
                    VmDetailTab::Storage => div()
                        .id("adv-storage-scroll")
                        .flex_1()
                        .w_full()
                        .min_w_0()
                        .min_h_0()
                        .overflow_y_scroll()
                        .child(storage_snapshots::render_storage_tab(
                            app, vm, is_running, theme, cx,
                        ))
                        .into_any_element(),
                    VmDetailTab::Snapshots => div()
                        .id("adv-snapshots-scroll")
                        .flex_1()
                        .w_full()
                        .min_w_0()
                        .min_h_0()
                        .overflow_y_scroll()
                        .child(storage_snapshots::render_snapshots_tab(
                            app, vm, is_running, theme, cx,
                        ))
                        .into_any_element(),
                    VmDetailTab::Network => div()
                        .id("adv-network-scroll")
                        .flex_1()
                        .w_full()
                        .min_w_0()
                        .min_h_0()
                        .overflow_y_scroll()
                        .child(network_logs::render_network_tab(
                            app, vm, is_running, theme, cx,
                        ))
                        .into_any_element(),
                    VmDetailTab::Logs => div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .w_full()
                        .min_w_0()
                        .min_h_0()
                        .child(network_logs::render_logs_tab(app, theme, cx))
                        .into_any_element(),
                    VmDetailTab::Advanced => div()
                        .id("adv-tuning-scroll")
                        .flex_1()
                        .w_full()
                        .min_w_0()
                        .min_h_0()
                        .overflow_y_scroll()
                        .child(advanced::render_advanced_tab(
                            app, vm, is_running, theme, cx,
                        ))
                        .into_any_element(),
                }),
        )
}

/// Main Dashboard workspace: renders either the serene empty state or the selected VM
/// in Simple Mode or Advanced Mode with shared header and anchored popovers.
pub fn render_dashboard(
    app: &RustQApp,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let Some(vm) = app.selected_vm().cloned() else {
        return render_empty_workspace(app, theme, cx).into_any_element();
    };

    let resolution = app.resolve_compat(&vm);
    let is_advanced = app.saved_settings.advanced_mode;

    div()
        .relative()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .pt(px(4.0))
        .pb(px(4.0))
        .pl(px(2.0))
        .pr(px(10.0))
        .flex()
        .flex_col()
        .gap(Tokens::GAP_MD)
        // Shared constant-height VM header
        .child(render_vm_header(app, &vm, &resolution, theme, cx))
        // Inline delete confirmation bar in Simple Mode
        .when(
            !is_advanced && app.confirm_delete_vm_id.as_deref() == Some(vm.id.as_str()),
            |el| {
                let t = &app.translator;
                let vm_id = vm.id.clone();
                el.child(
                    div()
                        .flex_shrink_0()
                        .px(px(12.0))
                        .py(px(9.0))
                        .rounded(Tokens::RADIUS_MD)
                        .bg(theme.danger_subtle)
                        .border_1()
                        .border_color(theme.danger.opacity(0.35))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(Tokens::GAP_MD)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(Tokens::GAP_SM)
                                .flex_1()
                                .min_w_0()
                                .child(icon("icons/trash.svg", px(14.0), theme.danger))
                                .child(
                                    div()
                                        .text_size(Tokens::TEXT_SM)
                                        .text_color(theme.text_primary)
                                        .truncate()
                                        .min_w_0()
                                        .child(t.t("dashboard.delete_vm_hint").to_string()),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(Tokens::GAP_SM)
                                .flex_shrink_0()
                                .child(button(
                                    "simple-del-confirm",
                                    t.t("dashboard.confirm_delete").to_string(),
                                    Some("icons/trash.svg"),
                                    ButtonVariant::Danger,
                                    theme,
                                    on_app(cx, move |this, cx| {
                                        this.confirm_delete_vm(vm_id.clone(), cx);
                                    }),
                                ))
                                .child(button(
                                    "simple-del-cancel",
                                    t.t("dashboard.cancel").to_string(),
                                    None,
                                    ButtonVariant::Ghost,
                                    theme,
                                    on_app(cx, |this, cx| this.cancel_delete_vm(cx)),
                                )),
                        ),
                )
            },
        )
        // Optional inline feedback banner (reserved exclusively for errors and persistent warnings)
        .when_some(
            app.dashboard_notice
                .as_ref()
                .filter(|n| matches!(n.tone, Tone::Danger | Tone::Warning)),
            |el, notice| {
                let hover_bg = theme.surface_hover;
                let muted = theme.text_muted;
                let dismiss_entity = cx.entity().clone();
                el.child(
                    banner(
                        notice.message.clone(),
                        notice.tone,
                        "icons/alert-triangle.svg",
                        theme,
                    )
                    .child(
                        div()
                            .id("dashboard-notice-dismiss")
                            .flex_shrink_0()
                            .cursor_pointer()
                            .rounded(Tokens::RADIUS_SM)
                            .p(px(2.0))
                            .hover(move |s| s.bg(hover_bg))
                            .child(icon("icons/x.svg", px(12.0), muted))
                            .on_click(move |_, _, cx| {
                                dismiss_entity.update(cx, |this, cx| {
                                    this.dashboard_notice = None;
                                    cx.notify();
                                });
                            }),
                    ),
                )
            },
        )
        // Main stage body (Simple vs Advanced)
        .child(if is_advanced {
            render_advanced_stage(app, &vm, &resolution, theme, cx).into_any_element()
        } else {
            render_simple_stage(app, &vm, &resolution, theme, cx).into_any_element()
        })
        // Floating CompatPreflightPopover
        .when(app.compat_popover_open, |el| {
            el.child(render_compat_popover(app, &vm, &resolution, theme, cx))
        })
        // Floating Quick Specs Popover (Simple Mode)
        .when(app.quick_specs_popover_open && !is_advanced, |el| {
            el.child(render_quick_specs_popover(app, &vm, theme, cx))
        })
        // Floating in-place ISO Picker Popover (Simple Mode header action)
        .when(app.edit_iso_picker_open && !is_advanced, |el| {
            let effective_iso = app
                .editing_vm
                .as_ref()
                .filter(|e| e.id == vm.id)
                .unwrap_or(&vm)
                .iso_path
                .as_deref();
            el.child(render_iso_picker_floating(
                "simple-iso-picker",
                app,
                effective_iso,
                IsoPickerTarget::EditVm,
                theme,
                cx,
            ))
        })
        .into_any_element()
}
