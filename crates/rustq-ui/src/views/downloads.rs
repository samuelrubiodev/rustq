use gpui::{Context, IntoElement, div, prelude::*, px};
use rustq_core::{QemuDetectionReport, QemuSource, RuntimeInstallStage};

use crate::app::{EngineScanState, RuntimeActionState, RustQApp};
use crate::components::{
    ButtonVariant, Tone, badge, banner, button, card, honest_bar, page_header, property_row,
    property_row_mono,
};
use crate::theme::{ThemePalette, Tokens, mono_font_family};
use crate::views::NavRoute;

struct NativeInstallOption {
    id: &'static str,
    label: &'static str,
    command: &'static str,
}

fn native_install_options_for_host() -> Vec<NativeInstallOption> {
    #[cfg(target_os = "windows")]
    {
        vec![
            NativeInstallOption {
                id: "native-cmd-winget",
                label: "WinGet",
                command: "winget install SoftwareFreedomConservancy.QEMU",
            },
            NativeInstallOption {
                id: "native-cmd-scoop",
                label: "Scoop",
                command: "scoop install qemu",
            },
        ]
    }
    #[cfg(target_os = "macos")]
    {
        vec![
            NativeInstallOption {
                id: "native-cmd-brew",
                label: "Homebrew",
                command: "brew install qemu",
            },
            NativeInstallOption {
                id: "native-cmd-macports",
                label: "MacPorts",
                command: "sudo port install qemu",
            },
        ]
    }
    #[cfg(target_os = "linux")]
    {
        vec![
            NativeInstallOption {
                id: "native-cmd-apt",
                label: "Debian / Ubuntu",
                command: "sudo apt install qemu-system-x86 qemu-utils ovmf swtpm",
            },
            NativeInstallOption {
                id: "native-cmd-dnf",
                label: "Fedora / RHEL",
                command: "sudo dnf install qemu-system-x86 qemu-img edk2-ovmf swtpm",
            },
            NativeInstallOption {
                id: "native-cmd-pacman",
                label: "Arch Linux",
                command: "sudo pacman -S qemu-full edk2-ovmf swtpm",
            },
        ]
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        Vec::new()
    }
}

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
    let e_refresh = entity.clone();
    let e_import = entity.clone();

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

    let (manifest_badge_label, manifest_badge_tone) = match app.install_plan.as_ref() {
        Some(plan) if plan.published => (t.t("downloads.manifest_status_ready"), Tone::Success),
        _ => (t.t("downloads.manifest_status_pending"), Tone::Warning),
    };

    let refresh_label = if app.manifest_refresh_busy {
        t.t("downloads.action_refreshing_manifest").to_string()
    } else {
        t.t("downloads.action_refresh_manifest").to_string()
    };

    let native_options = native_install_options_for_host();

    div()
        .flex()
        .flex_col()
        .gap(px(18.0))
        .p(px(24.0))
        .max_w(Tokens::PREFS_CANVAS_MAX_W)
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
        .when_some(app.capabilities.hypervisor_note.as_ref(), |this, note| {
            this.child(banner(
                note.clone(),
                Tone::Warning,
                "icons/alert-triangle.svg",
                theme,
            ))
        })
        .child(
            // Current QEMU engine status card
            card(theme)
                .p(px(18.0))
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
                            .child(property_row_mono(
                                t.t("downloads.field_version").to_string(),
                                inst.version.clone(),
                                None,
                                theme,
                            ))
                            .child(property_row(
                                t.t("downloads.field_source").to_string(),
                                source_text.to_string(),
                                None,
                                theme,
                            ))
                            .child(property_row_mono(
                                t.t("downloads.field_root").to_string(),
                                inst.root_dir.display().to_string(),
                                None,
                                theme,
                            ))
                            .child(property_row_mono(
                                t.t("downloads.field_system_bin").to_string(),
                                inst.system_x86_64.display().to_string(),
                                None,
                                theme,
                            ))
                            .child(property_row_mono(
                                t.t("downloads.field_img_bin").to_string(),
                                inst.qemu_img.display().to_string(),
                                None,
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
                                        .font_family(mono_font_family())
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
                .p(px(18.0))
                .flex()
                .flex_col()
                .gap(px(14.0))
                .child(
                    div()
                        .flex()
                        .items_start()
                        .justify_between()
                        .gap(px(12.0))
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
                        .child(badge(
                            manifest_badge_label.to_string(),
                            manifest_badge_tone,
                            theme,
                        )),
                )
                .when_some(app.install_plan.as_ref(), |this, plan| {
                    this.child(
                        div()
                            .flex()
                            .flex_col()
                            .child(property_row_mono(
                                t.t("downloads.manifest_version").to_string(),
                                format!("{} ({})", plan.version, plan.platform_id),
                                None,
                                theme,
                            ))
                            .child(property_row(
                                t.t("downloads.manifest_source").to_string(),
                                plan.source_name.clone(),
                                None,
                                theme,
                            ))
                            .child(property_row_mono(
                                t.t("downloads.manifest_destination").to_string(),
                                plan.destination_dir.display().to_string(),
                                None,
                                theme,
                            ))
                            .child(property_row_mono(
                                t.t("downloads.manifest_binaries").to_string(),
                                plan.expected_binaries.join(", "),
                                None,
                                theme,
                            ))
                            .child(property_row_mono(
                                t.t("downloads.manifest_hash").to_string(),
                                plan.sha256.clone(),
                                None,
                                theme,
                            ))
                            .child(property_row_mono(
                                t.t("downloads.manifest_override").to_string(),
                                override_manifest_path.display().to_string(),
                                None,
                                theme,
                            )),
                    )
                })
                .when_some(app.manifest_notice.as_ref(), |this, notice| {
                    let icon = match notice.tone {
                        Tone::Success => "icons/check-circle.svg",
                        Tone::Warning | Tone::Danger => "icons/alert-triangle.svg",
                        _ => "icons/info.svg",
                    };
                    this.child(banner(notice.message.clone(), notice.tone, icon, theme))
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
                            .child(honest_bar(fraction, Tone::Accent, theme))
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
                        .flex_wrap()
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
                            "dl-refresh-manifest",
                            refresh_label,
                            Some("icons/refresh-cw.svg"),
                            ButtonVariant::Secondary,
                            theme,
                            move |_, cx| {
                                e_refresh.update(cx, |this, cx| {
                                    this.trigger_refresh_runtime_manifest(cx)
                                });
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
        .when(!native_options.is_empty(), |this| {
            this.child(
                card(theme)
                    .p(px(18.0))
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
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
                                    .child(t.t("downloads.native_install_title").to_string()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_secondary)
                                    .child(t.t("downloads.native_install_subtitle").to_string()),
                            ),
                    )
                    .children(native_options.into_iter().map(|opt| {
                        let e_copy = entity.clone();
                        let cmd_owned = opt.command.to_string();
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(12.0))
                            .p(px(12.0))
                            .rounded(Tokens::RADIUS_MD)
                            .bg(theme.control_bg)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(3.0))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(theme.text_muted)
                                            .child(opt.label),
                                    )
                                    .child(
                                        div()
                                            .font_family(mono_font_family())
                                            .text_xs()
                                            .text_color(theme.text_primary)
                                            .child(opt.command),
                                    ),
                            )
                            .child(button(
                                opt.id,
                                t.t("downloads.action_copy_cmd").to_string(),
                                None,
                                ButtonVariant::Secondary,
                                theme,
                                move |_, cx| {
                                    let cmd = cmd_owned.clone();
                                    e_copy.update(cx, |this, cx| {
                                        this.copy_downloads_command(cmd, cx);
                                    });
                                },
                            ))
                    })),
            )
        })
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
