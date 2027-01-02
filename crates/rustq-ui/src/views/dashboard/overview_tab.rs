use gpui::{Context, IntoElement, SharedString, div, prelude::*, px};
use rustq_compat::CompatResolution;
use rustq_core::{AcceleratorKind, BootOrder, VmSpec};

use crate::app::RustQApp;
use crate::compat_ui;
use crate::components::{
    ButtonVariant, button, dropdown_option, dropdown_trigger, on_app, seg_inline,
    seg_inline_option, settings_list, settings_row, tactile_switch,
};
use crate::theme::{ThemePalette, Tokens};
use crate::views::iso_picker::{IsoPickerTarget, render_iso_picker_drawer};

use super::accel_display;
use super::popovers::render_cold_edit_bar;

/// Advanced `Resumen` tab: OS summary + ISO attach/eject + Boot order + Accelerator + Clone/Delete.
pub(super) fn render_overview_tab(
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
