use gpui::{Context, Entity, IntoElement, div, prelude::*, px};
use rustq_core::{QemuDetectionReport, StorageMode, VmSpec};

use crate::app::{EngineScanState, RustQApp};
use crate::components::{
    ButtonVariant, Tone, badge, banner, button, card, icon, metric_card, page_header,
};
use crate::theme::{ThemePalette, Tokens};
use crate::views::NavRoute;

pub fn render_dashboard(
    app: &RustQApp,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let entity = cx.entity().clone();

    let (engine_value, engine_detail, engine_tone) = match &app.engine_state {
        EngineScanState::Scanning => (
            t.t("app.engine_scanning").to_string(),
            "...".to_string(),
            Tone::Info,
        ),
        EngineScanState::Completed(QemuDetectionReport::Found(inst)) => (
            format!("QEMU {}", inst.version),
            inst.root_dir.display().to_string(),
            Tone::Success,
        ),
        EngineScanState::Completed(QemuDetectionReport::Missing { searched_locations }) => (
            t.t("app.engine_missing").to_string(),
            format!("{} paths checked", searched_locations.len()),
            Tone::Warning,
        ),
    };

    let engine_missing = matches!(
        app.engine_state,
        EngineScanState::Completed(QemuDetectionReport::Missing { .. })
    );

    let storage_mode_label = match app.services.platform.directories().mode {
        StorageMode::Portable => t.t("app.mode_portable"),
        StorageMode::Standard => t.t("app.mode_standard"),
    };

    let host_value = format!("{} {}", app.capabilities.os_name, app.capabilities.arch);
    let host_detail = format!("{} logical CPUs", app.capabilities.logical_cpus);

    let defaults_value = format!(
        "{} vCPU · {} GiB",
        app.saved_settings.default_cpu_cores,
        app.saved_settings.default_memory_mib / 1024
    );
    let defaults_detail = format!(
        "{} GiB {} · {}",
        app.saved_settings.default_disk_size_gib,
        app.saved_settings.default_disk_format.as_str(),
        app.saved_settings.guest_resolution.label()
    );

    let e_new_top = entity.clone();
    let e_rescan = entity.clone();
    let has_machines = !app.machines.is_empty();

    div()
        .flex()
        .flex_col()
        .gap(px(24.0))
        .p(px(28.0))
        .max_w(px(1140.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(16.0))
                .child(page_header(
                    t.t("dashboard.title").to_string(),
                    t.t("dashboard.subtitle").to_string(),
                    theme,
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(button(
                            "dash-rescan",
                            t.t("dashboard.action_rescan").to_string(),
                            Some("icons/refresh-cw.svg"),
                            ButtonVariant::Secondary,
                            theme,
                            move |_, cx| {
                                e_rescan.update(cx, |this, cx| {
                                    this.trigger_qemu_scan(cx);
                                    this.refresh_machines(cx);
                                });
                            },
                        ))
                        .child(button(
                            "dash-new-vm",
                            t.t("dashboard.action_new_vm").to_string(),
                            Some("icons/plus-circle.svg"),
                            ButtonVariant::Primary,
                            theme,
                            move |_, cx| {
                                e_new_top
                                    .update(cx, |this, cx| this.navigate(NavRoute::CreateVm, cx));
                            },
                        )),
                ),
        )
        .when_some(app.dashboard_notice.as_ref(), |this, notice| {
            let icon_path = match notice.tone {
                Tone::Success => "icons/check-circle.svg",
                Tone::Danger | Tone::Warning => "icons/alert-triangle.svg",
                _ => "icons/shield-check.svg",
            };
            this.child(banner(
                notice.message.clone(),
                notice.tone,
                icon_path,
                theme,
            ))
        })
        .when(engine_missing, |this| {
            this.child(banner(
                t.t("dashboard.no_engine_banner").to_string(),
                Tone::Warning,
                "icons/alert-triangle.svg",
                theme,
            ))
        })
        .child(
            div()
                .flex()
                .gap(px(14.0))
                .child(metric_card(
                    t.t("dashboard.status_card_engine").to_string(),
                    engine_value,
                    engine_detail,
                    "icons/shield-check.svg",
                    engine_tone,
                    theme,
                ))
                .child(metric_card(
                    t.t("dashboard.status_card_storage").to_string(),
                    storage_mode_label.to_string(),
                    app.saved_settings.vm_storage_dir.display().to_string(),
                    "icons/folder.svg",
                    Tone::Accent,
                    theme,
                ))
                .child(metric_card(
                    t.t("dashboard.status_card_host").to_string(),
                    host_value,
                    host_detail,
                    "icons/cpu.svg",
                    Tone::Info,
                    theme,
                ))
                .child(metric_card(
                    t.t("dashboard.status_card_defaults").to_string(),
                    defaults_value,
                    defaults_detail,
                    "icons/hard-drive.svg",
                    Tone::Neutral,
                    theme,
                )),
        )
        .child(if has_machines {
            render_vm_list(app, theme, cx).into_any_element()
        } else {
            render_empty_state(app, theme, cx).into_any_element()
        })
}

fn render_vm_list(
    app: &RustQApp,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let entity = cx.entity().clone();

    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child(t.t("dashboard.machines_section_title").to_string()),
                )
                .child(badge(
                    format!("{}", app.machines.len()),
                    Tone::Neutral,
                    theme,
                )),
        )
        .children(
            app.machines
                .iter()
                .map(|vm| render_vm_card(app, vm, theme, &entity)),
        )
}

fn render_vm_card(
    app: &RustQApp,
    vm: &VmSpec,
    theme: &ThemePalette,
    entity: &Entity<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let is_running = app.running_vm_ids.contains(&vm.id);
    let confirming_delete = app.confirm_delete_vm_id.as_deref() == Some(vm.id.as_str());

    let status_label = if is_running {
        t.t("dashboard.status_running")
    } else {
        t.t("dashboard.status_stopped")
    };
    let status_tone = if is_running {
        Tone::Success
    } else {
        Tone::Neutral
    };

    let spec_line = format!(
        "{} vCPU · {} GiB RAM · {} GiB {} · {}",
        vm.cpu_cores,
        vm.memory_mib / 1024,
        vm.disk_size_gib,
        vm.disk_format.as_str(),
        vm.guest_resolution.label()
    );

    let vm_id_toggle = vm.id.clone();
    let vm_id_delete = vm.id.clone();
    let vm_id_confirm = vm.id.clone();
    let e_toggle = entity.clone();
    let e_delete = entity.clone();
    let e_confirm = entity.clone();
    let e_cancel = entity.clone();

    card(theme)
        .p(px(18.0))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(14.0))
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .size(px(40.0))
                        .rounded(Tokens::RADIUS_MD)
                        .bg(if is_running {
                            theme.success_subtle
                        } else {
                            theme.accent_subtle
                        })
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .child(icon(
                            "icons/monitor.svg",
                            px(18.0),
                            if is_running {
                                theme.success
                            } else {
                                theme.accent
                            },
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .min_w_0()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme.text_primary)
                                        .child(vm.name.clone()),
                                )
                                .child(badge(status_label.to_string(), status_tone, theme))
                                .child(badge(
                                    vm.architecture.label().to_string(),
                                    Tone::Info,
                                    theme,
                                ))
                                .when(vm.iso_path.is_some(), |el| {
                                    el.child(badge(
                                        t.t("dashboard.iso_attached").to_string(),
                                        Tone::Accent,
                                        theme,
                                    ))
                                }),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .child(spec_line),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .flex_shrink_0()
                .child(if is_running {
                    button(
                        format!("vm-stop-{}", vm.id),
                        t.t("dashboard.action_stop").to_string(),
                        Some("icons/square.svg"),
                        ButtonVariant::Danger,
                        theme,
                        move |_, cx| {
                            e_toggle.update(cx, |this, cx| this.stop_vm(vm_id_toggle.clone(), cx));
                        },
                    )
                    .into_any_element()
                } else {
                    button(
                        format!("vm-start-{}", vm.id),
                        t.t("dashboard.action_start").to_string(),
                        Some("icons/play.svg"),
                        ButtonVariant::Primary,
                        theme,
                        move |_, cx| {
                            e_toggle.update(cx, |this, cx| this.start_vm(vm_id_toggle.clone(), cx));
                        },
                    )
                    .into_any_element()
                })
                .child(if confirming_delete {
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(button(
                            format!("vm-confirm-del-{}", vm.id),
                            t.t("dashboard.action_confirm_delete").to_string(),
                            Some("icons/trash.svg"),
                            ButtonVariant::Danger,
                            theme,
                            move |_, cx| {
                                e_confirm.update(cx, |this, cx| {
                                    this.confirm_delete_vm(vm_id_confirm.clone(), cx)
                                });
                            },
                        ))
                        .child(button(
                            format!("vm-cancel-del-{}", vm.id),
                            t.t("dashboard.action_cancel").to_string(),
                            None,
                            ButtonVariant::Ghost,
                            theme,
                            move |_, cx| {
                                e_cancel.update(cx, |this, cx| this.cancel_delete_vm(cx));
                            },
                        ))
                        .into_any_element()
                } else {
                    button(
                        format!("vm-del-{}", vm.id),
                        t.t("dashboard.action_delete").to_string(),
                        Some("icons/trash.svg"),
                        ButtonVariant::Ghost,
                        theme,
                        move |_, cx| {
                            e_delete.update(cx, |this, cx| {
                                this.request_delete_vm(vm_id_delete.clone(), cx)
                            });
                        },
                    )
                    .into_any_element()
                }),
        )
}

fn render_empty_state(
    app: &RustQApp,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let entity = cx.entity().clone();
    let e_new_empty = entity.clone();
    let e_downloads = entity;

    card(theme)
        .flex()
        .flex_col()
        .gap(px(24.0))
        .p(px(32.0))
        .child(
            div()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(12.0))
                .child(badge(
                    t.t("dashboard.empty_badge").to_string(),
                    Tone::Accent,
                    theme,
                ))
                .child(
                    div()
                        .text_lg()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child(t.t("dashboard.empty_title").to_string()),
                )
                .child(
                    div()
                        .max_w(px(640.0))
                        .text_sm()
                        .text_color(theme.text_secondary)
                        .child(t.t("dashboard.empty_description").to_string()),
                ),
        )
        .child(
            div()
                .flex()
                .gap(px(14.0))
                .child(onboarding_step(
                    "icons/shield-check.svg",
                    t.t("dashboard.empty_step_1_title"),
                    t.t("dashboard.empty_step_1_desc"),
                    theme,
                ))
                .child(onboarding_step(
                    "icons/settings.svg",
                    t.t("dashboard.empty_step_2_title"),
                    t.t("dashboard.empty_step_2_desc"),
                    theme,
                ))
                .child(onboarding_step(
                    "icons/monitor.svg",
                    t.t("dashboard.empty_step_3_title"),
                    t.t("dashboard.empty_step_3_desc"),
                    theme,
                )),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(button(
                    "empty-create-vm",
                    t.t("dashboard.action_new_vm").to_string(),
                    Some("icons/plus-circle.svg"),
                    ButtonVariant::Primary,
                    theme,
                    move |_, cx| {
                        e_new_empty.update(cx, |this, cx| this.navigate(NavRoute::CreateVm, cx));
                    },
                ))
                .child(button(
                    "empty-configure-qemu",
                    t.t("dashboard.action_configure_qemu").to_string(),
                    Some("icons/download.svg"),
                    ButtonVariant::Secondary,
                    theme,
                    move |_, cx| {
                        e_downloads.update(cx, |this, cx| this.navigate(NavRoute::Downloads, cx));
                    },
                )),
        )
}

fn onboarding_step(
    icon_path: &'static str,
    title: &str,
    description: &str,
    theme: &ThemePalette,
) -> impl IntoElement {
    div()
        .flex_1()
        .p(px(16.0))
        .rounded(Tokens::RADIUS_MD)
        .bg(theme.control_bg)
        .border_1()
        .border_color(theme.border_subtle)
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .size(px(30.0))
                .rounded(Tokens::RADIUS_SM)
                .bg(theme.accent_subtle)
                .flex()
                .items_center()
                .justify_center()
                .child(icon(icon_path, px(15.0), theme.accent)),
        )
        .child(
            div()
                .text_sm()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .child(title.to_string()),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme.text_secondary)
                .child(description.to_string()),
        )
}
