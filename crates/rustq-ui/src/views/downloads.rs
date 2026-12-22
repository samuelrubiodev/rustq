use gpui::{Context, IntoElement, div, prelude::*, px};
use rustq_core::{
    AcceleratorKind, QemuDetectionReport, QemuSource, RuntimeInstallLocation, RuntimeInstallStage,
};

use crate::app::{EngineScanState, RuntimeActionState, RustQApp};
use crate::components::{
    ButtonVariant, TagTone, Tone, banner, compact_button, disclosure_row, icon, inline_drawer,
    page_header, progress_bar, seg_inline, seg_inline_option, settings_list, settings_row, tag,
};
use crate::theme::{ThemePalette, Tokens};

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

fn source_label(source: QemuSource, t: &crate::i18n::Translator) -> String {
    match source {
        QemuSource::Manual => t.t("ui.engine_source_manual").to_string(),
        QemuSource::Portable => t.t("ui.engine_source_managed").to_string(),
        QemuSource::WellKnownLocation => t.t("ui.engine_source_system").to_string(),
        QemuSource::SystemPath => t.t("ui.engine_source_path").to_string(),
    }
}

fn kv_line(
    label: impl Into<gpui::SharedString>,
    value: impl Into<gpui::SharedString>,
    theme: &ThemePalette,
) -> impl IntoElement {
    div()
        .w_full()
        .min_w_0()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .py(px(4.0))
        .child(
            div()
                .flex_shrink_0()
                .text_xs()
                .text_color(theme.text_muted)
                .child(label.into()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_xs()
                .text_color(theme.text_primary)
                .text_right()
                .truncate()
                .child(value.into()),
        )
}

fn status_tile(
    title: String,
    subtitle: String,
    dot_color: gpui::Hsla,
    theme: &ThemePalette,
) -> impl IntoElement {
    div()
        .flex_1()
        .min_w_0()
        .px(px(14.0))
        .py(px(12.0))
        .rounded(px(9.0))
        .bg(theme.sidebar_bg)
        .border_1()
        .border_color(theme.border)
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(
            div()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    div()
                        .size(px(6.0))
                        .rounded(Tokens::RADIUS_PILL)
                        .bg(dot_color)
                        .flex_shrink_0(),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_xs()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.text_primary)
                        .truncate()
                        .child(title),
                ),
        )
        .child(
            div()
                .min_w_0()
                .text_size(px(11.0))
                .text_color(theme.text_muted)
                .truncate()
                .child(subtitle),
        )
}

pub fn render_downloads(
    app: &RustQApp,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let entity = cx.entity().clone();
    let e_rescan = entity.clone();
    let e_install = entity.clone();
    let e_refresh = entity.clone();
    let e_import = entity.clone();
    let e_set_manual = entity.clone();
    let e_clear_manual = entity.clone();
    let e_toggle_alt = entity.clone();
    let e_toggle_tech = entity.clone();
    let e_open_dir = entity.clone();
    let e_reinstall = entity.clone();
    let e_loc_persistent = entity.clone();
    let e_loc_portable = entity.clone();
    let install_location = app.saved_settings.runtime_install_location;
    let target_runtime_display = app.target_runtime_dir().display().to_string();

    let override_manifest_path = app
        .services
        .platform
        .directories()
        .config_dir
        .join("runtime-manifest.toml");

    let resolved_accel = AcceleratorKind::Auto.resolve(&app.capabilities.available_accelerators);
    let accel_label = resolved_accel.qemu_flag().unwrap_or("tcg").to_uppercase();
    let accel_is_native = resolved_accel.qemu_flag().is_some();

    let is_installing = matches!(app.runtime_state, RuntimeActionState::Running(_));
    let plan_version = app
        .install_plan
        .as_ref()
        .filter(|p| p.published)
        .map(|p| p.version.clone())
        .unwrap_or_default();
    let refresh_label = if app.manifest_refresh_busy {
        t.t("downloads.action_refreshing_manifest").to_string()
    } else {
        t.t("ui.engine_check_updates").to_string()
    };

    let found_inst = match &app.engine_state {
        EngineScanState::Completed(QemuDetectionReport::Found(inst)) => Some(inst.clone()),
        _ => None,
    };

    let (hero_icon_color, hero_title, hero_tag_label, hero_tag_tone, hero_subtitle) =
        match &app.engine_state {
            EngineScanState::Completed(QemuDetectionReport::Found(inst)) => {
                let version = inst.version.trim_start_matches("QEMU ").trim();
                let src = source_label(inst.source, t);
                (
                    theme.success,
                    format!("QEMU {version}"),
                    t.t("ui.engine_verified").to_string(),
                    TagTone::Success,
                    format!("{src} · {}", inst.root_dir.display()),
                )
            }
            EngineScanState::Completed(QemuDetectionReport::Missing { .. }) => (
                theme.warning,
                t.t("ui.engine_not_found_title").to_string(),
                t.t("ui.engine_required").to_string(),
                TagTone::Warning,
                t.t("ui.engine_not_found_desc").to_string(),
            ),
            EngineScanState::Scanning => (
                theme.text_muted,
                t.t("downloads.status_scanning").to_string(),
                t.t("ui.engine_scanning_short").to_string(),
                TagTone::Neutral,
                t.t("downloads.subtitle").to_string(),
            ),
        };

    let hero_cta = if is_installing {
        compact_button(
            "dl-hero-installing",
            t.t("ui.engine_install_in_progress").to_string(),
            Some("icons/refresh-cw.svg"),
            ButtonVariant::Secondary,
            theme,
            |_, _| {},
        )
        .into_any_element()
    } else if found_inst.is_some() {
        compact_button(
            "dl-refresh-manifest",
            refresh_label,
            Some("icons/refresh-cw.svg"),
            ButtonVariant::Secondary,
            theme,
            move |_, cx| {
                e_refresh.update(cx, |this, cx| {
                    this.trigger_refresh_runtime_manifest(cx);
                });
            },
        )
        .into_any_element()
    } else if matches!(
        app.engine_state,
        EngineScanState::Completed(QemuDetectionReport::Missing { .. })
    ) {
        let dl_label = if plan_version.is_empty() {
            t.t("ui.engine_download_qemu").to_string()
        } else {
            format!("{} {plan_version}", t.t("ui.engine_download_qemu"))
        };
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(compact_button(
                "dl-refresh-manifest",
                refresh_label,
                Some("icons/refresh-cw.svg"),
                ButtonVariant::Secondary,
                theme,
                move |_, cx| {
                    e_refresh.update(cx, |this, cx| {
                        this.trigger_refresh_runtime_manifest(cx);
                    });
                },
            ))
            .child(compact_button(
                "dl-install-runtime",
                dl_label,
                Some("icons/download.svg"),
                ButtonVariant::Primary,
                theme,
                move |_, cx| {
                    e_install.update(cx, |this, cx| this.trigger_runtime_install(cx));
                },
            ))
            .into_any_element()
    } else {
        compact_button(
            "dl-hero-scanning",
            t.t("ui.engine_scanning_short").to_string(),
            None,
            ButtonVariant::Secondary,
            theme,
            |_, _| {},
        )
        .into_any_element()
    };

    let (detected_source_label, detected_source_tone) = match found_inst.as_ref() {
        Some(inst) => (source_label(inst.source, t), TagTone::Neutral),
        None => (t.t("ui.engine_source_none").to_string(), TagTone::Warning),
    };

    let has_manual_path = app.draft_settings.manual_qemu_path.is_some();
    let native_options = native_install_options_for_host();

    div()
        .flex()
        .flex_col()
        .gap(px(18.0))
        .p(px(28.0))
        .max_w(px(1040.0))
        .w_full()
        .min_w_0()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(16.0))
                .child(div().flex_1().min_w_0().child(page_header(
                    t.t("ui.engine_title").to_string(),
                    t.t("downloads.subtitle").to_string(),
                    theme,
                )))
                .child(div().flex_shrink_0().child(compact_button(
                    "dl-rescan",
                    t.t("ui.engine_rescan").to_string(),
                    Some("icons/refresh-cw.svg"),
                    ButtonVariant::Secondary,
                    theme,
                    move |_, cx| {
                        e_rescan.update(cx, |this, cx| this.trigger_qemu_scan(cx));
                    },
                ))),
        )
        .when_some(app.capabilities.hypervisor_note.as_ref(), |this, note| {
            this.child(banner(
                note.clone(),
                Tone::Warning,
                "icons/alert-triangle.svg",
                theme,
            ))
        })
        .when_some(app.manifest_notice.as_ref(), |this, notice| {
            let notice_icon = match notice.tone {
                Tone::Success => "icons/check-circle.svg",
                Tone::Warning | Tone::Danger => "icons/alert-triangle.svg",
                _ => "icons/info.svg",
            };
            this.child(banner(
                notice.message.clone(),
                notice.tone,
                notice_icon,
                theme,
            ))
        })
        .when_some(
            match &app.runtime_state {
                RuntimeActionState::Succeeded(path) => Some((
                    format!("{} {}", t.t("downloads.stage_installed"), path.display()),
                    Tone::Success,
                    "icons/check-circle.svg",
                )),
                RuntimeActionState::Failed(err) => {
                    Some((err.clone(), Tone::Warning, "icons/alert-triangle.svg"))
                }
                _ => None,
            },
            |this, (msg, tone, icon_path)| this.child(banner(msg, tone, icon_path, theme)),
        )
        .child(
            div()
                .w_full()
                .min_w_0()
                .p(px(16.0))
                .rounded(px(10.0))
                .bg(theme.sidebar_bg)
                .border_1()
                .border_color(theme.border)
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(16.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .items_center()
                                .gap(px(12.0))
                                .child(
                                    div()
                                        .size(px(40.0))
                                        .rounded(px(9.0))
                                        .bg(theme.surface)
                                        .border_1()
                                        .border_color(theme.border)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .flex_shrink_0()
                                        .child(icon("icons/cpu.svg", px(18.0), hero_icon_color)),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .gap(px(3.0))
                                        .child(
                                            div()
                                                .min_w_0()
                                                .flex()
                                                .items_center()
                                                .gap(px(8.0))
                                                .child(
                                                    div()
                                                        .text_sm()
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(theme.text_primary)
                                                        .min_w_0()
                                                        .truncate()
                                                        .child(hero_title),
                                                )
                                                .child(tag(hero_tag_label, hero_tag_tone, theme)),
                                        )
                                        .child(
                                            div()
                                                .min_w_0()
                                                .text_xs()
                                                .text_color(theme.text_secondary)
                                                .truncate()
                                                .child(hero_subtitle),
                                        ),
                                ),
                        )
                        .child(div().flex_shrink_0().child(hero_cta)),
                )
                .when_some(
                    match &app.runtime_state {
                        RuntimeActionState::Running(stage) => Some(format_stage(stage, t)),
                        _ => None,
                    },
                    |this, (stage_label, fraction)| {
                        this.child(
                            div()
                                .w_full()
                                .flex()
                                .flex_col()
                                .gap(px(6.0))
                                .pt(px(10.0))
                                .border_t_1()
                                .border_color(theme.border_subtle)
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(theme.text_primary)
                                        .child(stage_label),
                                )
                                .child(progress_bar(fraction, theme)),
                        )
                    },
                ),
        )
        .when(found_inst.is_some(), |this| {
            let accel_dot = if accel_is_native {
                theme.success
            } else {
                theme.warning
            };
            this.child(
                div()
                    .w_full()
                    .flex()
                    .gap(px(10.0))
                    .child(status_tile(
                        "qemu-system-x86_64".to_string(),
                        t.t("ui.engine_tile_emulator").to_string(),
                        theme.success,
                        theme,
                    ))
                    .child(status_tile(
                        "qemu-img".to_string(),
                        t.t("ui.engine_tile_disk_tool").to_string(),
                        theme.success,
                        theme,
                    ))
                    .child(status_tile(
                        format!("{} {accel_label}", t.t("ui.engine_tile_accel")),
                        format!(
                            "{} · {} vCPU",
                            t.t("ui.engine_ready"),
                            app.capabilities.logical_cpus
                        ),
                        accel_dot,
                        theme,
                    )),
            )
        })
        .child(
            settings_list(theme)
                .child(settings_row(
                    t.t("ui.engine_source_title").to_string(),
                    t.t("ui.engine_source_desc").to_string(),
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .flex_shrink_0()
                        .child(tag(detected_source_label, detected_source_tone, theme))
                        .when(has_manual_path, |el| {
                            el.child(compact_button(
                                "dl-clear-manual-path",
                                t.t("ui.engine_clear_manual_path").to_string(),
                                None,
                                ButtonVariant::Ghost,
                                theme,
                                move |_, cx| {
                                    e_clear_manual.update(cx, |this, cx| {
                                        this.update_draft(|s| s.manual_qemu_path = None, cx);
                                        this.save_settings(cx);
                                    });
                                },
                            ))
                        })
                        .child(compact_button(
                            "dl-set-manual-path",
                            t.t("ui.engine_set_manual_path").to_string(),
                            Some("icons/folder.svg"),
                            ButtonVariant::Secondary,
                            theme,
                            move |_, cx| {
                                e_set_manual.update(cx, |this, cx| this.pick_manual_qemu_dir(cx));
                            },
                        )),
                    false,
                    theme,
                ))
                .child(settings_row(
                    t.t("ui.engine_storage_title").to_string(),
                    target_runtime_display,
                    seg_inline(theme)
                        .child(seg_inline_option(
                            "dl-storage-persistent",
                            t.t("ui.engine_storage_persistent").to_string(),
                            install_location == RuntimeInstallLocation::Persistent,
                            theme,
                            move |_, cx| {
                                e_loc_persistent.update(cx, |this, cx| {
                                    this.set_runtime_install_location(
                                        RuntimeInstallLocation::Persistent,
                                        cx,
                                    );
                                });
                            },
                        ))
                        .child(seg_inline_option(
                            "dl-storage-portable",
                            t.t("ui.engine_storage_portable").to_string(),
                            install_location == RuntimeInstallLocation::Portable,
                            theme,
                            move |_, cx| {
                                e_loc_portable.update(cx, |this, cx| {
                                    this.set_runtime_install_location(
                                        RuntimeInstallLocation::Portable,
                                        cx,
                                    );
                                });
                            },
                        )),
                    false,
                    theme,
                ))
                .child(settings_row(
                    t.t("ui.engine_import_zip_title").to_string(),
                    t.t("ui.engine_import_zip_desc").to_string(),
                    compact_button(
                        "dl-import-zip",
                        t.t("ui.engine_import_zip_btn").to_string(),
                        Some("icons/folder.svg"),
                        ButtonVariant::Secondary,
                        theme,
                        move |_, cx| {
                            e_import.update(cx, |this, cx| this.pick_local_runtime_archive(cx));
                        },
                    ),
                    false,
                    theme,
                ))
                .child(disclosure_row(
                    "dl-alt-install",
                    t.t("ui.engine_alt_install_title").to_string(),
                    t.t("ui.engine_alt_install_sub").to_string(),
                    app.engine_alt_install_open,
                    false,
                    theme,
                    move |_, cx| {
                        e_toggle_alt.update(cx, |this, cx| this.toggle_engine_alt_install(cx));
                    },
                    inline_drawer(theme)
                        .gap(px(8.0))
                        .children(native_options.into_iter().map(|opt| {
                            let e_copy = entity.clone();
                            let cmd_owned = opt.command.to_string();
                            div()
                                .w_full()
                                .min_w_0()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(10.0))
                                .px(px(12.0))
                                .py(px(8.0))
                                .rounded(Tokens::RADIUS_SM)
                                .bg(theme.terminal_bg)
                                .border_1()
                                .border_color(theme.border_subtle)
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .text_size(px(10.5))
                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                .text_color(theme.terminal_muted)
                                                .child(opt.label),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.terminal_fg)
                                                .min_w_0()
                                                .truncate()
                                                .child(opt.command),
                                        ),
                                )
                                .child(div().flex_shrink_0().child(compact_button(
                                    opt.id,
                                    t.t("ui.adv_copy").to_string(),
                                    None,
                                    ButtonVariant::Secondary,
                                    theme,
                                    move |_, cx| {
                                        let cmd = cmd_owned.clone();
                                        e_copy.update(cx, |this, cx| {
                                            this.copy_downloads_command(cmd, cx);
                                        });
                                    },
                                )))
                        })),
                ))
                .child(disclosure_row(
                    "dl-tech-details",
                    t.t("ui.engine_tech_details_title").to_string(),
                    t.t("ui.engine_tech_details_sub").to_string(),
                    app.engine_tech_details_open,
                    true,
                    theme,
                    move |_, cx| {
                        e_toggle_tech.update(cx, |this, cx| this.toggle_engine_tech_details(cx));
                    },
                    inline_drawer(theme)
                        .gap(px(4.0))
                        .when_some(found_inst.clone(), |el, inst| {
                            el.child(kv_line(
                                t.t("ui.engine_path_root").to_string(),
                                inst.root_dir.display().to_string(),
                                theme,
                            ))
                            .child(kv_line(
                                t.t("ui.engine_path_system").to_string(),
                                inst.system_x86_64.display().to_string(),
                                theme,
                            ))
                            .child(kv_line(
                                t.t("ui.engine_path_img").to_string(),
                                inst.qemu_img.display().to_string(),
                                theme,
                            ))
                        })
                        .child(kv_line(
                            t.t("ui.engine_path_manifest").to_string(),
                            override_manifest_path.display().to_string(),
                            theme,
                        ))
                        .when_some(app.install_plan.as_ref(), |el, plan| {
                            let status = if plan.published {
                                format!("{} ({})", plan.version, plan.platform_id)
                            } else {
                                format!(
                                    "{} ({})",
                                    t.t("downloads.manifest_status_pending"),
                                    plan.platform_id
                                )
                            };
                            el.child(kv_line(
                                t.t("downloads.manifest_version").to_string(),
                                status,
                                theme,
                            ))
                            .child(kv_line(
                                t.t("downloads.manifest_destination").to_string(),
                                plan.destination_dir.display().to_string(),
                                theme,
                            ))
                            .when(plan.published, |el| {
                                el.child(kv_line(
                                    format!("{} ({})", t.t("ui.engine_path_sha256"), plan.version),
                                    plan.sha256.clone(),
                                    theme,
                                ))
                            })
                        })
                        .when_some(
                            match &app.engine_state {
                                EngineScanState::Completed(QemuDetectionReport::Missing {
                                    searched_locations,
                                }) => Some(searched_locations.clone()),
                                _ => None,
                            },
                            |el, locs| {
                                let summary = if locs.is_empty() {
                                    t.t("downloads.searched_empty").to_string()
                                } else {
                                    locs.iter()
                                        .take(8)
                                        .map(|p| p.display().to_string())
                                        .collect::<Vec<_>>()
                                        .join(" · ")
                                };
                                el.child(kv_line(
                                    t.t("downloads.searched_title").to_string(),
                                    summary,
                                    theme,
                                ))
                            },
                        )
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .items_center()
                                .justify_end()
                                .gap(px(8.0))
                                .pt(px(8.0))
                                .mt(px(4.0))
                                .border_t_1()
                                .border_color(theme.border_subtle)
                                .when_some(found_inst, |el, inst| {
                                    let bin_path = inst.system_x86_64;
                                    el.child(compact_button(
                                        "dl-open-runtime-dir",
                                        t.t("ui.engine_open_runtime_dir").to_string(),
                                        Some("icons/folder.svg"),
                                        ButtonVariant::Secondary,
                                        theme,
                                        move |_, cx| {
                                            let path = bin_path.clone();
                                            e_open_dir.update(cx, |this, cx| {
                                                this.open_vm_folder(path, cx);
                                            });
                                        },
                                    ))
                                })
                                .when(app.install_plan.is_some() && !is_installing, |el| {
                                    let label = if plan_version.is_empty() {
                                        t.t("ui.engine_reinstall").to_string()
                                    } else {
                                        format!("{} {plan_version}", t.t("ui.engine_reinstall"))
                                    };
                                    el.child(compact_button(
                                        "dl-reinstall",
                                        label,
                                        Some("icons/download.svg"),
                                        ButtonVariant::Secondary,
                                        theme,
                                        move |_, cx| {
                                            e_reinstall.update(cx, |this, cx| {
                                                this.trigger_runtime_install(cx);
                                            });
                                        },
                                    ))
                                }),
                        ),
                )),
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
