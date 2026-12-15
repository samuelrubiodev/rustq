use gpui::{Context, IntoElement, div, prelude::*, px};
use rustq_core::{QemuDetectionReport, StorageMode};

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
    let e_new_empty = entity.clone();
    let e_downloads = entity.clone();

    div()
        .flex()
        .flex_col()
        .gap(px(24.0))
        .p(px(28.0))
        .max_w(px(1140.0))
        .child(
            // Header row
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
                                e_rescan.update(cx, |this, cx| this.trigger_qemu_scan(cx));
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
        .when(engine_missing, |this| {
            this.child(banner(
                t.t("dashboard.no_engine_banner").to_string(),
                Tone::Warning,
                "icons/alert-triangle.svg",
                theme,
            ))
        })
        .child(
            // 4 concise summary cards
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
        .child(
            // Crafted Empty State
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
                                e_new_empty
                                    .update(cx, |this, cx| this.navigate(NavRoute::CreateVm, cx));
                            },
                        ))
                        .child(button(
                            "empty-configure-qemu",
                            t.t("dashboard.action_configure_qemu").to_string(),
                            Some("icons/download.svg"),
                            ButtonVariant::Secondary,
                            theme,
                            move |_, cx| {
                                e_downloads
                                    .update(cx, |this, cx| this.navigate(NavRoute::Downloads, cx));
                            },
                        )),
                ),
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
