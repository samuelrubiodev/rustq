use gpui::{Context, IntoElement, div, prelude::*, px};
use rustq_core::{
    AcceleratorKind, AppLanguage, DiskFormat, GUEST_RESOLUTION_PRESETS, ThemeMode,
    WINDOW_RESOLUTION_PRESETS,
};

use crate::app::RustQApp;
use crate::components::{
    ButtonVariant, Tone, banner, button, card, numeric_stepper, on_app, page_header,
    segmented_option, setting_row,
};
use crate::theme::{ThemePalette, Tokens, mono_font_family};

pub fn render_settings(
    app: &RustQApp,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let entity = cx.entity().clone();
    let draft = &app.draft_settings;
    let unsaved = app.has_unsaved_settings();

    let e_save = entity.clone();
    let e_reset = entity.clone();
    let e_pick_qemu = entity.clone();
    let e_clear_qemu = entity.clone();
    let e_pick_storage = entity.clone();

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
                    t.t("settings.title").to_string(),
                    t.t("settings.subtitle").to_string(),
                    theme,
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(button(
                            "settings-reset",
                            t.t("settings.action_reset").to_string(),
                            Some("icons/refresh-cw.svg"),
                            ButtonVariant::Secondary,
                            theme,
                            move |_, cx| {
                                e_reset.update(cx, |this, cx| this.reset_draft_settings(cx));
                            },
                        ))
                        .child(button(
                            "settings-save",
                            t.t("settings.action_save").to_string(),
                            Some("icons/check-circle.svg"),
                            ButtonVariant::Primary,
                            theme,
                            move |_, cx| {
                                e_save.update(cx, |this, cx| this.save_settings(cx));
                            },
                        )),
                ),
        )
        .when_some(app.settings_notice.as_ref(), |this, notice| {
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
        .when(unsaved && app.settings_notice.is_none(), |this| {
            this.child(banner(
                t.t("settings.dirty_notice").to_string(),
                Tone::Warning,
                "icons/alert-triangle.svg",
                theme,
            ))
        })
        .child(
            // 1. Appearance & Language
            card(theme)
                .p(px(18.0))
                .flex()
                .flex_col()
                .child(section_title(t.t("settings.section_appearance"), theme))
                .child(setting_row(
                    t.t("settings.language_label").to_string(),
                    t.t("settings.language_desc").to_string(),
                    div()
                        .flex()
                        .gap(px(6.0))
                        .children(AppLanguage::ALL.into_iter().map(|lang| {
                            let ent = entity.clone();
                            segmented_option(
                                format!("lang-{}", lang.code()),
                                lang.native_name().to_string(),
                                draft.language == lang,
                                theme,
                                move |_, cx| {
                                    ent.update(cx, |this, cx| {
                                        this.update_draft(|s| s.language = lang, cx);
                                    });
                                },
                            )
                        })),
                    theme,
                ))
                .child(setting_row(
                    t.t("settings.theme_label").to_string(),
                    t.t("settings.theme_desc").to_string(),
                    div()
                        .flex()
                        .gap(px(6.0))
                        .children(ThemeMode::ALL.into_iter().map(|mode| {
                            let ent = entity.clone();
                            let label = match mode {
                                ThemeMode::Light => t.t("settings.theme_light"),
                                ThemeMode::Dark => t.t("settings.theme_dark"),
                                ThemeMode::Auto => t.t("settings.theme_auto"),
                            };
                            segmented_option(
                                format!("theme-{mode:?}"),
                                label.to_string(),
                                draft.theme == mode,
                                theme,
                                move |_, cx| {
                                    ent.update(cx, |this, cx| {
                                        this.update_draft(|s| s.theme = mode, cx);
                                    });
                                },
                            )
                        })),
                    theme,
                )),
        )
        .when(draft.advanced_mode, |el| {
            el.child(
                // 2. Resolutions (Window vs Guest kept explicitly separate)
                card(theme)
                    .p(px(18.0))
                    .flex()
                    .flex_col()
                    .child(section_title(t.t("settings.section_display"), theme))
                    .child(setting_row(
                        t.t("settings.window_res_label").to_string(),
                        t.t("settings.window_res_desc").to_string(),
                        div().flex().gap(px(6.0)).children(
                            WINDOW_RESOLUTION_PRESETS.into_iter().map(|res| {
                                let ent = entity.clone();
                                segmented_option(
                                    format!("win-res-{}x{}", res.width, res.height),
                                    res.label(),
                                    draft.window_resolution == res,
                                    theme,
                                    move |_, cx| {
                                        ent.update(cx, |this, cx| {
                                            this.update_draft(|s| s.window_resolution = res, cx);
                                        });
                                    },
                                )
                            }),
                        ),
                        theme,
                    ))
                    .child(setting_row(
                        t.t("settings.guest_res_label").to_string(),
                        t.t("settings.guest_res_desc").to_string(),
                        div().flex().gap(px(6.0)).children(
                            GUEST_RESOLUTION_PRESETS.into_iter().map(|res| {
                                let ent = entity.clone();
                                segmented_option(
                                    format!("guest-res-{}x{}", res.width, res.height),
                                    res.label(),
                                    draft.guest_resolution == res,
                                    theme,
                                    move |_, cx| {
                                        ent.update(cx, |this, cx| {
                                            this.update_draft(|s| s.guest_resolution = res, cx);
                                        });
                                    },
                                )
                            }),
                        ),
                        theme,
                    )),
            )
        })
        .child(
            // 3. Engine & Storage
            card(theme)
                .p(px(18.0))
                .flex()
                .flex_col()
                .child(section_title(t.t("settings.section_engine"), theme))
                .when(draft.advanced_mode, |el| {
                    el.child(setting_row(
                        t.t("settings.auto_detect_label").to_string(),
                        t.t("settings.auto_detect_desc").to_string(),
                        {
                            let e_on = entity.clone();
                            let e_off = entity.clone();
                            div()
                                .flex()
                                .gap(px(6.0))
                                .child(segmented_option(
                                    "auto-detect-on",
                                    t.t("settings.toggle_enabled").to_string(),
                                    draft.auto_detect_qemu,
                                    theme,
                                    move |_, cx| {
                                        e_on.update(cx, |this, cx| {
                                            this.update_draft(|s| s.auto_detect_qemu = true, cx);
                                        });
                                    },
                                ))
                                .child(segmented_option(
                                    "auto-detect-off",
                                    t.t("settings.toggle_disabled").to_string(),
                                    !draft.auto_detect_qemu,
                                    theme,
                                    move |_, cx| {
                                        e_off.update(cx, |this, cx| {
                                            this.update_draft(|s| s.auto_detect_qemu = false, cx);
                                        });
                                    },
                                ))
                        },
                        theme,
                    ))
                    .child(setting_row(
                        t.t("settings.manual_qemu_label").to_string(),
                        t.t("settings.manual_qemu_desc").to_string(),
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(path_chip(
                                draft
                                    .manual_qemu_path
                                    .as_ref()
                                    .map(|p| p.display().to_string())
                                    .unwrap_or_else(|| "—".to_string()),
                                theme,
                            ))
                            .child(button(
                                "settings-pick-qemu",
                                t.t("settings.action_choose_folder").to_string(),
                                Some("icons/folder.svg"),
                                ButtonVariant::Secondary,
                                theme,
                                move |_, cx| {
                                    e_pick_qemu
                                        .update(cx, |this, cx| this.pick_manual_qemu_dir(cx));
                                },
                            ))
                            .when(draft.manual_qemu_path.is_some(), |el| {
                                el.child(button(
                                    "settings-clear-qemu",
                                    t.t("settings.action_clear").to_string(),
                                    None,
                                    ButtonVariant::Ghost,
                                    theme,
                                    move |_, cx| {
                                        e_clear_qemu.update(cx, |this, cx| {
                                            this.update_draft(|s| s.manual_qemu_path = None, cx);
                                        });
                                    },
                                ))
                            }),
                        theme,
                    ))
                })
                .child(setting_row(
                    t.t("settings.vm_storage_label").to_string(),
                    t.t("settings.vm_storage_desc").to_string(),
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(path_chip(draft.vm_storage_dir.display().to_string(), theme))
                        .child(button(
                            "settings-pick-storage",
                            t.t("settings.action_choose_folder").to_string(),
                            Some("icons/folder.svg"),
                            ButtonVariant::Secondary,
                            theme,
                            move |_, cx| {
                                e_pick_storage.update(cx, |this, cx| this.pick_vm_storage_dir(cx));
                            },
                        )),
                    theme,
                ))
                .when(draft.advanced_mode, |el| {
                    el.child(setting_row(
                        t.t("settings.settings_file_label").to_string(),
                        app.services
                            .platform
                            .directories()
                            .settings_file
                            .display()
                            .to_string(),
                        path_chip("TOML".to_string(), theme),
                        theme,
                    ))
                }),
        )
        .child(
            // 3b. Experience Mode, Strict Policy & compat-kb Sync
            card(theme)
                .p(px(18.0))
                .flex()
                .flex_col()
                .child(section_title(t.t("settings.section_experience"), theme))
                .child(setting_row(
                    t.t("settings.advanced_mode_label").to_string(),
                    t.t("settings.advanced_mode_desc").to_string(),
                    div()
                        .flex()
                        .gap(px(6.0))
                        .child(segmented_option(
                            "settings-mode-simple",
                            t.t("mode.simple").to_string(),
                            !draft.advanced_mode,
                            theme,
                            on_app(cx, |this, cx| {
                                this.update_draft(|s| s.advanced_mode = false, cx);
                            }),
                        ))
                        .child(segmented_option(
                            "settings-mode-advanced",
                            t.t("mode.advanced").to_string(),
                            draft.advanced_mode,
                            theme,
                            on_app(cx, |this, cx| {
                                this.update_draft(|s| s.advanced_mode = true, cx);
                            }),
                        )),
                    theme,
                ))
                .when(draft.advanced_mode, |el| {
                    el.child(setting_row(
                        t.t("settings.strict_policy_label").to_string(),
                        t.t("settings.strict_policy_desc").to_string(),
                        div()
                            .flex()
                            .gap(px(6.0))
                            .child(segmented_option(
                                "settings-policy-auto",
                                t.t("settings.strict_policy_off").to_string(),
                                !draft.strict_compat_policy,
                                theme,
                                on_app(cx, |this, cx| {
                                    this.update_draft(|s| s.strict_compat_policy = false, cx);
                                }),
                            ))
                            .child(segmented_option(
                                "settings-policy-strict",
                                t.t("settings.strict_policy_on").to_string(),
                                draft.strict_compat_policy,
                                theme,
                                on_app(cx, |this, cx| {
                                    this.update_draft(|s| s.strict_compat_policy = true, cx);
                                }),
                            )),
                        theme,
                    ))
                })
                .when(draft.advanced_mode, |el| {
                    el.child(setting_row(
                        t.t("settings.kb_section_title").to_string(),
                        format!(
                            "{}: {} · {}: v{} · {}: {}",
                            t.t("settings.kb_rules_label"),
                            app.kb_status.rule_count,
                            t.t("settings.kb_schema_label"),
                            app.kb_status.schema_version,
                            t.t("settings.kb_layers_label"),
                            if app.kb_status.loaded_layers.is_empty() {
                                "embedded".to_string()
                            } else {
                                app.kb_status.loaded_layers.join(", ")
                            }
                        ),
                        button(
                            "settings-kb-sync",
                            if app.kb_sync_busy {
                                t.t("settings.kb_syncing").to_string()
                            } else {
                                t.t("settings.kb_sync_action").to_string()
                            },
                            Some("icons/refresh-cw.svg"),
                            ButtonVariant::Secondary,
                            theme,
                            on_app(cx, |this, cx| {
                                this.trigger_kb_sync(false, cx);
                            }),
                        ),
                        theme,
                    ))
                }),
        )
        .when(draft.advanced_mode, |el| {
            el.child(
                // 4. Default Hardware & Acceleration Resources
                card(theme)
                    .p(px(18.0))
                    .flex()
                    .flex_col()
                    .child(section_title(t.t("settings.section_defaults"), theme))
                    .child(setting_row(
                        t.t("settings.cpu_label").to_string(),
                        t.t("settings.cpu_desc").to_string(),
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_end()
                            .gap(px(6.0))
                            .children(app.capabilities.cpu_presets().into_iter().map(|cores| {
                                let cores_u16 = cores as u16;
                                segmented_option(
                                    format!("cpu-{cores}"),
                                    format!("{cores}"),
                                    draft.default_cpu_cores == cores_u16,
                                    theme,
                                    on_app(cx, move |this, cx| {
                                        this.set_settings_cpu(cores_u16, cx);
                                    }),
                                )
                            }))
                            .child(numeric_stepper(
                                "settings-cpu",
                                app.settings_cpu_input.clone(),
                                px(92.0),
                                theme,
                                on_app(cx, |this, cx| {
                                    let next =
                                        this.draft_settings.default_cpu_cores.saturating_sub(1);
                                    this.set_settings_cpu(next, cx);
                                }),
                                on_app(cx, |this, cx| {
                                    let next =
                                        this.draft_settings.default_cpu_cores.saturating_add(1);
                                    this.set_settings_cpu(next, cx);
                                }),
                            )),
                        theme,
                    ))
                    .child(setting_row(
                        t.t("settings.memory_label").to_string(),
                        t.t("settings.memory_desc").to_string(),
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_end()
                            .gap(px(6.0))
                            .children(app.capabilities.ram_presets_gib().into_iter().map(|gib| {
                                let mib = gib * 1024;
                                segmented_option(
                                    format!("ram-{gib}"),
                                    format!("{gib}G"),
                                    draft.default_memory_mib == mib,
                                    theme,
                                    on_app(cx, move |this, cx| {
                                        this.set_settings_ram_gib(gib, cx);
                                    }),
                                )
                            }))
                            .child(numeric_stepper(
                                "settings-ram",
                                app.settings_ram_input.clone(),
                                px(92.0),
                                theme,
                                on_app(cx, |this, cx| {
                                    let cur =
                                        (this.draft_settings.default_memory_mib / 1024).max(1);
                                    this.set_settings_ram_gib(cur.saturating_sub(1), cx);
                                }),
                                on_app(cx, |this, cx| {
                                    let cur =
                                        (this.draft_settings.default_memory_mib / 1024).max(1);
                                    this.set_settings_ram_gib(cur.saturating_add(1), cx);
                                }),
                            )),
                        theme,
                    ))
                    .child(setting_row(
                        t.t("settings.disk_size_label").to_string(),
                        t.t("settings.disk_size_desc").to_string(),
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_end()
                            .gap(px(6.0))
                            .children([20u32, 40, 64, 128, 256].into_iter().map(|gib| {
                                segmented_option(
                                    format!("disk-{gib}"),
                                    format!("{gib}G"),
                                    draft.default_disk_size_gib == gib,
                                    theme,
                                    on_app(cx, move |this, cx| {
                                        this.set_settings_disk_gib(gib, cx);
                                    }),
                                )
                            }))
                            .child(numeric_stepper(
                                "settings-disk",
                                app.settings_disk_input.clone(),
                                px(96.0),
                                theme,
                                on_app(cx, |this, cx| {
                                    let next =
                                        this.draft_settings.default_disk_size_gib.saturating_sub(1);
                                    this.set_settings_disk_gib(next, cx);
                                }),
                                on_app(cx, |this, cx| {
                                    let next =
                                        this.draft_settings.default_disk_size_gib.saturating_add(1);
                                    this.set_settings_disk_gib(next, cx);
                                }),
                            )),
                        theme,
                    ))
                    .child(setting_row(
                        t.t("settings.disk_format_label").to_string(),
                        t.t("settings.disk_format_desc").to_string(),
                        div()
                            .flex()
                            .gap(px(6.0))
                            .children(DiskFormat::ALL.into_iter().map(|fmt| {
                                let ent = entity.clone();
                                segmented_option(
                                    format!("fmt-{}", fmt.as_str()),
                                    fmt.as_str().to_string(),
                                    draft.default_disk_format == fmt,
                                    theme,
                                    move |_, cx| {
                                        ent.update(cx, |this, cx| {
                                            this.update_draft(|s| s.default_disk_format = fmt, cx);
                                        });
                                    },
                                )
                            })),
                        theme,
                    ))
                    .child(setting_row(
                        t.t("settings.accel_label").to_string(),
                        t.t("settings.accel_desc").to_string(),
                        div()
                            .flex()
                            .gap(px(6.0))
                            .children(AcceleratorKind::ALL.into_iter().map(|accel| {
                                let ent = entity.clone();
                                let label = match accel {
                                    AcceleratorKind::Auto => t.t("settings.accel_auto"),
                                    AcceleratorKind::Whpx => t.t("settings.accel_whpx"),
                                    AcceleratorKind::Kvm => t.t("settings.accel_kvm"),
                                    AcceleratorKind::Hvf => t.t("settings.accel_hvf"),
                                    AcceleratorKind::Tcg => t.t("settings.accel_tcg"),
                                };
                                segmented_option(
                                    format!("accel-{accel:?}"),
                                    label.to_string(),
                                    draft.preferred_accelerator == accel,
                                    theme,
                                    move |_, cx| {
                                        ent.update(cx, |this, cx| {
                                            this.update_draft(
                                                |s| s.preferred_accelerator = accel,
                                                cx,
                                            );
                                        });
                                    },
                                )
                            })),
                        theme,
                    )),
            )
        })
}

fn section_title(title: &str, theme: &ThemePalette) -> impl IntoElement {
    div()
        .pb(px(10.0))
        .text_sm()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(theme.text_primary)
        .child(title.to_string())
}

fn path_chip(value: String, theme: &ThemePalette) -> impl IntoElement {
    div()
        .px(px(10.0))
        .py(px(6.0))
        .rounded(Tokens::RADIUS_SM)
        .bg(theme.control_bg)
        .border_1()
        .border_color(theme.border)
        .font_family(mono_font_family())
        .text_xs()
        .text_color(theme.text_secondary)
        .child(value)
}
