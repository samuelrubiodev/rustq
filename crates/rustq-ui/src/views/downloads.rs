use gpui::{Context, IntoElement, div, prelude::*, px};
use rustq_core::{QemuDetectionReport, QemuSource, RuntimeInstallStage};

use crate::app::{EngineScanState, RuntimeActionState, RustQApp};
use crate::components::{
    ButtonVariant, Tone, badge, banner, button, card, key_value_row, page_header, progress_bar,
};
use crate::theme::{ThemePalette, Tokens};
use crate::views::NavRoute;

pub fn render_downloads(
    app: &RustQApp,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let entity = cx.entity().clone();
    let e_rescan = entity.clone();
    let e_settings = entity.clone();
    let e_install = entity.clone();
    let e_import = entity;

    let (status_badge_label, status_tone) = match &app.engine_state {
        EngineScanState::Scanning => (t.t("downloads.status_scanning"), Tone::Info),
        EngineScanState::Completed(QemuDetectionReport::Found(_)) => {
            (t.t("downloads.status_detected"), Tone::Success)
        }
        EngineScanState::Completed(QemuDetectionReport::Missing { .. }) => {
            (t.t("downloads.status_missing"), Tone::Warning)
        }
    };

    let override_manifest_path = app
        .services
        .platform
        .directories()
        .config_dir
        .join("runtime-manifest.toml");

    div()
        .flex()
        .flex_col()
        .gap(px(22.0))
        .p(px(28.0))
        .max_w(px(1100.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(16.0))
                .child(page_header(
                    t.t("downloads.title").to_string(),
                    t.t("downloads.subtitle").to_string(),
                    theme,
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(button(
                            "dl-open-settings",
                            t.t("downloads.action_open_settings").to_string(),
                            Some("icons/settings.svg"),
                            ButtonVariant::Secondary,
                            theme,
                            move |_, cx| {
                                e_settings
                                    .update(cx, |this, cx| this.navigate(NavRoute::Settings, cx));
                            },
                        ))
                        .child(button(
                            "dl-rescan",
                            t.t("downloads.action_rescan").to_string(),
                            Some("icons/refresh-cw.svg"),
                            ButtonVariant::Primary,
                            theme,
                            move |_, cx| {
                                e_rescan.update(cx, |this, cx| this.trigger_qemu_scan(cx));
                            },
                        )),
                ),
        )
        .child(
            // Current QEMU engine status card
            card(theme)
                .p(px(22.0))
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
                                .child("QEMU"),
                        )
                        .child(badge(status_badge_label.to_string(), status_tone, theme)),
                )
                .child(match &app.engine_state {
                    EngineScanState::Scanning => div()
                        .text_sm()
                        .text_color(theme.text_secondary)
                        .child(t.t("downloads.status_scanning").to_string())
                        .into_any_element(),
                    EngineScanState::Completed(QemuDetectionReport::Found(inst)) => {
                        let source_text = match inst.source {
                            QemuSource::Manual => t.t("downloads.source_manual"),
                            QemuSource::Portable => t.t("downloads.source_portable"),
                            QemuSource::WellKnownLocation => t.t("downloads.source_well_known"),
                            QemuSource::SystemPath => t.t("downloads.source_path"),
                        };
                        div()
                            .flex()
                            .flex_col()
                            .child(key_value_row(
                                t.t("downloads.field_version").to_string(),
                                inst.version.clone(),
                                theme,
                            ))
                            .child(key_value_row(
                                t.t("downloads.field_source").to_string(),
                                source_text.to_string(),
                                theme,
                            ))
                            .child(key_value_row(
                                t.t("downloads.field_root").to_string(),
                                inst.root_dir.display().to_string(),
                                theme,
                            ))
                            .child(key_value_row(
                                t.t("downloads.field_system_bin").to_string(),
                                inst.system_x86_64.display().to_string(),
                                theme,
                            ))
                            .child(key_value_row(
                                t.t("downloads.field_img_bin").to_string(),
                                inst.qemu_img.display().to_string(),
                                theme,
                            ))
                            .into_any_element()
                    }
                    EngineScanState::Completed(QemuDetectionReport::Missing {
                        searched_locations,
                    }) => div()
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_muted)
                                .child(t.t("downloads.searched_title").to_string()),
                        )
                        .child(if searched_locations.is_empty() {
                            div()
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .child(t.t("downloads.searched_empty").to_string())
                                .into_any_element()
                        } else {
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .p(px(12.0))
                                .rounded(Tokens::RADIUS_MD)
                                .bg(theme.control_bg)
                                .border_1()
                                .border_color(theme.border_subtle)
                                .children(searched_locations.iter().take(8).map(|path| {
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_secondary)
                                        .child(path.display().to_string())
                                }))
                                .into_any_element()
                        })
                        .into_any_element(),
                }),
        )
        .child(
            // Transparent Runtime Manifest Card
            card(theme)
                .p(px(22.0))
                .flex()
                .flex_col()
                .gap(px(14.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .child(t.t("downloads.manifest_title").to_string()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .child(t.t("downloads.manifest_subtitle").to_string()),
                        ),
                )
                .when_some(app.install_plan.as_ref(), |this, plan| {
                    this.child(
                        div()
                            .flex()
                            .flex_col()
                            .child(key_value_row(
                                t.t("downloads.manifest_version").to_string(),
                                format!("{} ({})", plan.version, plan.platform_id),
                                theme,
                            ))
                            .child(key_value_row(
                                t.t("downloads.manifest_source").to_string(),
                                plan.source_name.clone(),
                                theme,
                            ))
                            .child(key_value_row(
                                t.t("downloads.manifest_destination").to_string(),
                                plan.destination_dir.display().to_string(),
                                theme,
                            ))
                            .child(key_value_row(
                                t.t("downloads.manifest_binaries").to_string(),
                                plan.expected_binaries.join(", "),
                                theme,
                            ))
                            .child(key_value_row(
                                t.t("downloads.manifest_hash").to_string(),
                                plan.sha256.clone(),
                                theme,
                            ))
                            .child(key_value_row(
                                t.t("downloads.manifest_override").to_string(),
                                override_manifest_path.display().to_string(),
                                theme,
                            )),
                    )
                })
                .child(match &app.runtime_state {
                    RuntimeActionState::Idle => div().into_any_element(),
                    RuntimeActionState::Running(stage) => {
                        let (label, fraction) = format_stage(stage, t);
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .p(px(14.0))
                            .rounded(Tokens::RADIUS_MD)
                            .bg(theme.info_subtle)
                            .border_1()
                            .border_color(theme.info.opacity(0.32))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(theme.text_primary)
                                    .child(label),
                            )
                            .child(progress_bar(fraction, theme))
                            .into_any_element()
                    }
                    RuntimeActionState::Succeeded(path) => banner(
                        format!("{} {}", t.t("downloads.stage_installed"), path.display()),
                        Tone::Success,
                        "icons/check-circle.svg",
                        theme,
                    )
                    .into_any_element(),
                    RuntimeActionState::Failed(err) => banner(
                        err.clone(),
                        Tone::Warning,
                        "icons/alert-triangle.svg",
                        theme,
                    )
                    .into_any_element(),
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(button(
                            "dl-install-runtime",
                            t.t("downloads.action_install").to_string(),
                            Some("icons/download.svg"),
                            ButtonVariant::Primary,
                            theme,
                            move |_, cx| {
                                e_install.update(cx, |this, cx| this.trigger_runtime_install(cx));
                            },
                        ))
                        .child(button(
                            "dl-import-zip",
                            t.t("downloads.action_import_zip").to_string(),
                            Some("icons/folder.svg"),
                            ButtonVariant::Secondary,
                            theme,
                            move |_, cx| {
                                e_import.update(cx, |this, cx| this.pick_local_runtime_archive(cx));
                            },
                        )),
                ),
        )
}

fn format_stage(stage: &RuntimeInstallStage, t: &crate::i18n::Translator) -> (String, Option<f32>) {
    match stage {
        RuntimeInstallStage::Downloading {
            downloaded_bytes,
            total_bytes,
        } => {
            let dl_mib = *downloaded_bytes as f64 / (1024.0 * 1024.0);
            match total_bytes {
                Some(total) if *total > 0 => {
                    let total_mib = *total as f64 / (1024.0 * 1024.0);
                    let frac = (*downloaded_bytes as f32 / *total as f32).clamp(0.0, 1.0);
                    (
                        format!(
                            "{} ({:.1} / {:.1} MiB · {:.0}%)",
                            t.t("downloads.stage_downloading"),
                            dl_mib,
                            total_mib,
                            frac * 100.0
                        ),
                        Some(frac),
                    )
                }
                _ => (
                    format!("{} ({:.1} MiB)", t.t("downloads.stage_downloading"), dl_mib),
                    None,
                ),
            }
        }
        RuntimeInstallStage::VerifyingIntegrity => {
            (t.t("downloads.stage_verifying").to_string(), Some(0.85))
        }
        RuntimeInstallStage::Extracting => {
            (t.t("downloads.stage_extracting").to_string(), Some(0.95))
        }
        RuntimeInstallStage::Completed(path) => (
            format!("{} {}", t.t("downloads.stage_installed"), path.display()),
            Some(1.0),
        ),
    }
}
