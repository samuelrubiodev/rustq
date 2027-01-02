mod hardware_tab;
mod header;
mod overview_tab;
mod popovers;
mod stage;

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, Context, IntoElement, ObjectFit, SharedString, div, ease_out_quint,
    img, prelude::*, px, relative,
};
use rustq_compat::{CompatResolution, DisplayBackend, FirmwarePlan, LaunchReadiness, TpmPlan};
use rustq_core::{AcceleratorKind, FirmwareMode, VmSpec};

use crate::app::{RustQApp, VmDetailTab};
use crate::components::{
    ButtonVariant, Tone, banner, button, icon, icon_button, on_app, segmented_option, tab_bar,
};
use crate::theme::{ThemePalette, Tokens};
use crate::views::iso_picker::{IsoPickerTarget, render_iso_picker_floating};
use crate::views::{NavRoute, advanced, network_logs, storage_snapshots};

use hardware_tab::render_hardware_tab;
use header::render_vm_header;
use overview_tab::render_overview_tab;
use popovers::{render_compat_popover, render_quick_specs_popover};
use stage::{render_launch_plan_cmd_card, render_stage_bezel, spec_strip_item};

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
