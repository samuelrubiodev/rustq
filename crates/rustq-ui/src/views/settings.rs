use gpui::{Context, IntoElement, SharedString, div, prelude::*, px};
use rustq_core::{
    AcceleratorKind, AppLanguage, DiskFormat, DisplayWindowMode, GUEST_RESOLUTION_PRESETS,
    IsoStorageLocation, ThemeMode, WINDOW_RESOLUTION_PRESETS,
};

use crate::app::{RustQApp, SettingsTab};
use crate::components::{
    ButtonVariant, Tone, banner, compact_button, dropdown_option, dropdown_trigger,
    numeric_stepper, on_app, page_header_bar, page_shell, seg_inline, seg_inline_option,
    segmented_option, settings_list, settings_row, tab_bar, tactile_switch,
};
use crate::theme::{ThemePalette, Tokens};

fn accel_label(accel: AcceleratorKind, t: &crate::i18n::Translator) -> String {
    match accel {
        AcceleratorKind::Auto => t.t("settings.accel_auto").to_string(),
        AcceleratorKind::Whpx => t.t("settings.accel_whpx").to_string(),
        AcceleratorKind::Kvm => t.t("settings.accel_kvm").to_string(),
        AcceleratorKind::Hvf => t.t("settings.accel_hvf").to_string(),
        AcceleratorKind::Tcg => t.t("settings.accel_tcg").to_string(),
    }
}

pub fn render_settings(
    app: &RustQApp,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let entity = cx.entity().clone();
    let unsaved = app.has_unsaved_settings();
    let active_tab = app.settings_tab;

    let e_save = entity.clone();
    let e_reset = entity.clone();

    page_shell()
        .child(page_header_bar(
            t.t("settings.title").to_string(),
            t.t("settings.subtitle").to_string(),
            div()
                .flex()
                .items_center()
                .gap(Tokens::GAP_SM)
                .when(unsaved, |row| {
                    row.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(Tokens::GAP_XS)
                            .mr(Tokens::GAP_XS)
                            .child(
                                div()
                                    .size(px(6.0))
                                    .rounded(Tokens::RADIUS_PILL)
                                    .bg(theme.accent)
                                    .flex_shrink_0(),
                            )
                            .child(
                                div()
                                    .text_size(Tokens::TEXT_XS)
                                    .text_color(theme.text_muted)
                                    .child(t.t("ui.settings_unsaved").to_string()),
                            ),
                    )
                })
                .child(compact_button(
                    "settings-reset",
                    t.t("ui.settings_reset").to_string(),
                    Some("icons/refresh-cw.svg"),
                    ButtonVariant::Secondary,
                    theme,
                    move |_, cx| {
                        e_reset.update(cx, |this, cx| this.reset_draft_settings(cx));
                    },
                ))
                .child(
                    div()
                        .when(!unsaved, |d| d.opacity(0.55))
                        .child(compact_button(
                            "settings-save",
                            t.t("ui.settings_save").to_string(),
                            Some("icons/check-circle.svg"),
                            ButtonVariant::Primary,
                            theme,
                            move |_, cx| {
                                e_save.update(cx, |this, cx| this.save_settings(cx));
                            },
                        )),
                ),
            theme,
        ))
        .when_some(
            app.settings_notice
                .as_ref()
                .filter(|n| matches!(n.tone, Tone::Danger | Tone::Warning)),
            |this, notice| {
                this.child(banner(
                    notice.message.clone(),
                    notice.tone,
                    "icons/alert-triangle.svg",
                    theme,
                ))
            },
        )
        .child(
            div()
                .id("settings-tab-bar-scroll")
                .w_full()
                .min_w_0()
                .flex_shrink_0()
                .overflow_x_scroll()
                .flex()
                .items_center()
                .child(
                    tab_bar(theme)
                        .flex_shrink_0()
                        .child(segmented_option(
                            "settings-tab-general",
                            t.t("ui.settings_tab_general").to_string(),
                            active_tab == SettingsTab::General,
                            theme,
                            on_app(cx, |this, cx| {
                                this.set_settings_tab(SettingsTab::General, cx);
                            }),
                        ))
                        .child(segmented_option(
                            "settings-tab-engine",
                            t.t("ui.settings_tab_engine").to_string(),
                            active_tab == SettingsTab::EnginePaths,
                            theme,
                            on_app(cx, |this, cx| {
                                this.set_settings_tab(SettingsTab::EnginePaths, cx);
                            }),
                        ))
                        .child(segmented_option(
                            "settings-tab-compat",
                            t.t("ui.settings_tab_compat").to_string(),
                            active_tab == SettingsTab::Compatibility,
                            theme,
                            on_app(cx, |this, cx| {
                                this.set_settings_tab(SettingsTab::Compatibility, cx);
                            }),
                        ))
                        .child(segmented_option(
                            "settings-tab-defaults",
                            t.t("ui.settings_tab_defaults").to_string(),
                            active_tab == SettingsTab::Defaults,
                            theme,
                            on_app(cx, |this, cx| {
                                this.set_settings_tab(SettingsTab::Defaults, cx);
                            }),
                        )),
                ),
        )
        .child(match active_tab {
            SettingsTab::General => render_general_tab(app, theme, cx).into_any_element(),
            SettingsTab::EnginePaths => render_engine_paths_tab(app, theme, cx).into_any_element(),
            SettingsTab::Compatibility => {
                render_compatibility_tab(app, theme, cx).into_any_element()
            }
            SettingsTab::Defaults => render_defaults_tab(app, theme, cx).into_any_element(),
        })
}

fn render_general_tab(
    app: &RustQApp,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let draft = &app.draft_settings;
    let entity = cx.entity().clone();
    let res_open = app.settings_res_dropdown_open;
    let active_res_label = if draft.auto_guest_resolution {
        t.t("settings.guest_res_auto_short").to_string()
    } else {
        draft.guest_resolution.label()
    };

    settings_list(theme)
        .child(settings_row(
            t.t("settings.language_label").to_string(),
            String::new(),
            seg_inline(theme).children(AppLanguage::ALL.into_iter().map(|lang| {
                let ent = entity.clone();
                let label = match lang {
                    AppLanguage::Es => t.t("ui.settings_lang_es").to_string(),
                    AppLanguage::En => t.t("ui.settings_lang_en").to_string(),
                };
                seg_inline_option(
                    SharedString::from(format!("lang-{}", lang.code())),
                    label,
                    draft.language == lang,
                    theme,
                    move |_, cx| {
                        ent.update(cx, |this, cx| {
                            this.update_draft(|s| s.language = lang, cx);
                        });
                    },
                )
            })),
            false,
            theme,
        ))
        .child(settings_row(
            t.t("settings.theme_label").to_string(),
            String::new(),
            seg_inline(theme).children(ThemeMode::ALL.into_iter().map(|mode| {
                let ent = entity.clone();
                let label = match mode {
                    ThemeMode::Auto => t.t("ui.settings_theme_system").to_string(),
                    ThemeMode::Dark => t.t("ui.settings_theme_dark").to_string(),
                    ThemeMode::Light => t.t("ui.settings_theme_light").to_string(),
                };
                seg_inline_option(
                    SharedString::from(format!("theme-{mode:?}")),
                    label,
                    draft.theme == mode,
                    theme,
                    move |_, cx| {
                        ent.update(cx, |this, cx| {
                            this.update_draft(|s| s.theme = mode, cx);
                        });
                    },
                )
            })),
            false,
            theme,
        ))
        .child(settings_row(
            t.t("settings.advanced_mode_label").to_string(),
            t.t("settings.advanced_mode_desc").to_string(),
            tactile_switch(
                "settings-mode-switch",
                draft.advanced_mode,
                false,
                theme,
                on_app(cx, |this, cx| {
                    this.update_draft(|s| s.advanced_mode = !s.advanced_mode, cx);
                }),
            ),
            false,
            theme,
        ))
        .child(settings_row(
            t.t("settings.display_mode_label").to_string(),
            t.t("settings.display_mode_desc").to_string(),
            seg_inline(theme).children(
                [DisplayWindowMode::Embedded, DisplayWindowMode::ExternalQemu]
                    .into_iter()
                    .map(|mode| {
                        let ent = entity.clone();
                        let (id, label) = match mode {
                            DisplayWindowMode::Embedded => (
                                "display-mode-embedded",
                                t.t("settings.display_mode_embedded").to_string(),
                            ),
                            DisplayWindowMode::ExternalQemu => (
                                "display-mode-external",
                                t.t("settings.display_mode_external").to_string(),
                            ),
                        };
                        seg_inline_option(
                            SharedString::from(id),
                            label,
                            draft.display_window_mode == mode,
                            theme,
                            move |_, cx| {
                                ent.update(cx, |this, cx| {
                                    this.update_draft(|s| s.display_window_mode = mode, cx);
                                });
                            },
                        )
                    }),
            ),
            false,
            theme,
        ))
        .child(
            div()
                .w_full()
                .min_w_0()
                .flex()
                .flex_col()
                .child(settings_row(
                    t.t("settings.guest_res_label").to_string(),
                    t.t("settings.guest_res_desc").to_string(),
                    dropdown_trigger(
                        "settings-res-dropdown",
                        active_res_label,
                        res_open,
                        false,
                        theme,
                        on_app(cx, |this, cx| {
                            this.toggle_settings_res_dropdown(cx);
                        }),
                    ),
                    !res_open && !draft.advanced_mode,
                    theme,
                ))
                .when(res_open, |d| {
                    d.child(
                        div()
                            .px(px(14.0))
                            .py(px(8.0))
                            .bg(theme.control_bg)
                            .border_t_1()
                            .border_color(theme.border_subtle)
                            .flex()
                            .flex_col()
                            .gap(Tokens::GAP_XS)
                            .child({
                                let ent_auto = entity.clone();
                                dropdown_option(
                                    "guest-res-auto",
                                    t.t("settings.guest_res_auto").to_string(),
                                    "",
                                    draft.auto_guest_resolution,
                                    theme,
                                    move |_, cx| {
                                        ent_auto.update(cx, |this, cx| {
                                            this.update_draft(
                                                |s| s.auto_guest_resolution = true,
                                                cx,
                                            );
                                            if this.settings_res_dropdown_open {
                                                this.toggle_settings_res_dropdown(cx);
                                            }
                                        });
                                    },
                                )
                            })
                            .children(GUEST_RESOLUTION_PRESETS.into_iter().map(|res| {
                                let ent = entity.clone();
                                dropdown_option(
                                    SharedString::from(format!(
                                        "guest-res-{}x{}",
                                        res.width, res.height
                                    )),
                                    res.label(),
                                    "",
                                    !draft.auto_guest_resolution && draft.guest_resolution == res,
                                    theme,
                                    move |_, cx| {
                                        ent.update(cx, |this, cx| {
                                            this.update_draft(
                                                |s| {
                                                    s.auto_guest_resolution = false;
                                                    s.guest_resolution = res;
                                                },
                                                cx,
                                            );
                                            if this.settings_res_dropdown_open {
                                                this.toggle_settings_res_dropdown(cx);
                                            }
                                        });
                                    },
                                )
                            })),
                    )
                }),
        )
        .when(draft.advanced_mode, |list| {
            list.child(settings_row(
                t.t("settings.window_res_label").to_string(),
                t.t("settings.window_res_desc").to_string(),
                seg_inline(theme).children(WINDOW_RESOLUTION_PRESETS.into_iter().map(|res| {
                    let ent = entity.clone();
                    seg_inline_option(
                        SharedString::from(format!("win-res-{}x{}", res.width, res.height)),
                        res.label(),
                        draft.window_resolution == res,
                        theme,
                        move |_, cx| {
                            ent.update(cx, |this, cx| {
                                this.update_draft(|s| s.window_resolution = res, cx);
                            });
                        },
                    )
                })),
                true,
                theme,
            ))
        })
}

fn render_engine_paths_tab(
    app: &RustQApp,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let draft = &app.draft_settings;
    let entity = cx.entity().clone();
    let e_pick_qemu = entity.clone();
    let e_clear_qemu = entity.clone();
    let e_pick_storage = entity.clone();
    let e_pick_iso_storage = entity.clone();

    let manual_path = draft
        .manual_qemu_path
        .as_ref()
        .map(|p| p.display().to_string());
    let storage_path = draft.vm_storage_dir.display().to_string();
    let iso_storage_path = app
        .services
        .platform
        .isos_dir_for(draft)
        .display()
        .to_string();
    let settings_file_path = app
        .services
        .platform
        .directories()
        .settings_file
        .display()
        .to_string();

    settings_list(theme)
        .child(settings_row(
            t.t("settings.auto_detect_label").to_string(),
            t.t("settings.auto_detect_desc").to_string(),
            tactile_switch(
                "settings-auto-detect-switch",
                draft.auto_detect_qemu,
                false,
                theme,
                on_app(cx, |this, cx| {
                    this.update_draft(|s| s.auto_detect_qemu = !s.auto_detect_qemu, cx);
                }),
            ),
            false,
            theme,
        ))
        .child(settings_row(
            t.t("settings.manual_qemu_label").to_string(),
            manual_path
                .clone()
                .unwrap_or_else(|| t.t("settings.manual_qemu_desc").to_string()),
            div()
                .flex()
                .items_center()
                .gap(Tokens::GAP_SM)
                .child(compact_button(
                    "settings-pick-qemu",
                    t.t("ui.settings_select_dir").to_string(),
                    Some("icons/folder.svg"),
                    ButtonVariant::Secondary,
                    theme,
                    move |_, cx| {
                        e_pick_qemu.update(cx, |this, cx| this.pick_manual_qemu_dir(cx));
                    },
                ))
                .when(manual_path.is_some(), |el| {
                    el.child(compact_button(
                        "settings-clear-qemu",
                        t.t("ui.settings_clear").to_string(),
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
            false,
            theme,
        ))
        .child(settings_row(
            t.t("settings.vm_storage_label").to_string(),
            storage_path,
            compact_button(
                "settings-pick-storage",
                t.t("ui.settings_select_dir").to_string(),
                Some("icons/folder.svg"),
                ButtonVariant::Secondary,
                theme,
                move |_, cx| {
                    e_pick_storage.update(cx, |this, cx| this.pick_vm_storage_dir(cx));
                },
            ),
            false,
            theme,
        ))
        .child(settings_row(
            t.t("settings.iso_storage_label").to_string(),
            iso_storage_path,
            div()
                .flex()
                .items_center()
                .gap(Tokens::GAP_SM)
                .child(
                    seg_inline(theme).children(IsoStorageLocation::ALL.into_iter().map(|loc| {
                        let ent = entity.clone();
                        let (id, label) = match loc {
                            IsoStorageLocation::Persistent => (
                                "iso-storage-persistent",
                                t.t("settings.iso_storage_persistent").to_string(),
                            ),
                            IsoStorageLocation::Portable => (
                                "iso-storage-portable",
                                t.t("settings.iso_storage_portable").to_string(),
                            ),
                            IsoStorageLocation::Custom => (
                                "iso-storage-custom",
                                t.t("settings.iso_storage_custom").to_string(),
                            ),
                        };
                        seg_inline_option(
                            SharedString::from(id),
                            label,
                            draft.iso_storage_location == loc,
                            theme,
                            move |_, cx| {
                                ent.update(cx, |this, cx| {
                                    this.update_draft(|s| s.iso_storage_location = loc, cx);
                                });
                            },
                        )
                    })),
                )
                .when(
                    draft.iso_storage_location == IsoStorageLocation::Custom,
                    |el| {
                        el.child(compact_button(
                            "settings-pick-iso-storage",
                            t.t("ui.settings_select_dir").to_string(),
                            Some("icons/folder.svg"),
                            ButtonVariant::Secondary,
                            theme,
                            move |_, cx| {
                                e_pick_iso_storage
                                    .update(cx, |this, cx| this.pick_iso_storage_dir(cx));
                            },
                        ))
                    },
                ),
            false,
            theme,
        ))
        .child(settings_row(
            t.t("settings.settings_file_label").to_string(),
            settings_file_path,
            div(),
            true,
            theme,
        ))
}

fn render_compatibility_tab(
    app: &RustQApp,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let draft = &app.draft_settings;

    settings_list(theme)
        .child(settings_row(
            t.t("ui.settings_auto_apply_title").to_string(),
            t.t("ui.settings_auto_apply_desc").to_string(),
            tactile_switch(
                "settings-strict-policy-switch",
                !draft.strict_compat_policy,
                false,
                theme,
                on_app(cx, |this, cx| {
                    this.update_draft(|s| s.strict_compat_policy = !s.strict_compat_policy, cx);
                }),
            ),
            false,
            theme,
        ))
        .child(settings_row(
            t.t("ui.settings_kb_sync_title").to_string(),
            format!(
                "{} {}",
                app.kb_status.rule_count,
                t.t("settings.kb_rules_label").to_lowercase()
            ),
            compact_button(
                "settings-kb-sync",
                if app.kb_sync_busy {
                    t.t("settings.kb_syncing").to_string()
                } else {
                    t.t("ui.settings_kb_sync_now").to_string()
                },
                Some("icons/refresh-cw.svg"),
                ButtonVariant::Secondary,
                theme,
                on_app(cx, |this, cx| {
                    this.trigger_kb_sync(false, cx);
                }),
            ),
            false,
            theme,
        ))
        .child(settings_row(
            t.t("ui.settings_trace_title").to_string(),
            t.t("ui.settings_trace_desc").to_string(),
            tactile_switch(
                "settings-decision-trace-switch",
                app.show_decision_trace,
                false,
                theme,
                on_app(cx, |this, cx| {
                    this.show_decision_trace = !this.show_decision_trace;
                    cx.notify();
                }),
            ),
            true,
            theme,
        ))
}

fn render_defaults_tab(
    app: &RustQApp,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let draft = &app.draft_settings;
    let entity = cx.entity().clone();
    let accel_open = app.settings_accel_dropdown_open;
    let active_accel = accel_label(draft.preferred_accelerator, t);

    settings_list(theme)
        .child(settings_row(
            t.t("settings.cpu_label").to_string(),
            String::new(),
            numeric_stepper(
                "settings-cpu",
                app.settings_cpu_input.clone(),
                px(76.0),
                theme,
                on_app(cx, |this, cx| {
                    let next = this.draft_settings.default_cpu_cores.saturating_sub(1);
                    this.set_settings_cpu(next, cx);
                }),
                on_app(cx, |this, cx| {
                    let next = this.draft_settings.default_cpu_cores.saturating_add(1);
                    this.set_settings_cpu(next, cx);
                }),
            ),
            false,
            theme,
        ))
        .child(settings_row(
            t.t("settings.memory_label").to_string(),
            String::new(),
            numeric_stepper(
                "settings-ram",
                app.settings_ram_input.clone(),
                px(76.0),
                theme,
                on_app(cx, |this, cx| {
                    let cur = (this.draft_settings.default_memory_mib / 1024).max(1);
                    this.set_settings_ram_gib(cur.saturating_sub(1), cx);
                }),
                on_app(cx, |this, cx| {
                    let cur = (this.draft_settings.default_memory_mib / 1024).max(1);
                    this.set_settings_ram_gib(cur.saturating_add(1), cx);
                }),
            ),
            false,
            theme,
        ))
        .child(settings_row(
            t.t("settings.disk_size_label").to_string(),
            String::new(),
            numeric_stepper(
                "settings-disk",
                app.settings_disk_input.clone(),
                px(84.0),
                theme,
                on_app(cx, |this, cx| {
                    let next = this.draft_settings.default_disk_size_gib.saturating_sub(1);
                    this.set_settings_disk_gib(next, cx);
                }),
                on_app(cx, |this, cx| {
                    let next = this.draft_settings.default_disk_size_gib.saturating_add(1);
                    this.set_settings_disk_gib(next, cx);
                }),
            ),
            false,
            theme,
        ))
        .child(settings_row(
            t.t("settings.disk_format_label").to_string(),
            t.t("settings.disk_format_desc").to_string(),
            seg_inline(theme).children(DiskFormat::ALL.into_iter().map(|fmt| {
                let ent = entity.clone();
                seg_inline_option(
                    SharedString::from(format!("fmt-{}", fmt.as_str())),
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
            false,
            theme,
        ))
        .child(
            div()
                .w_full()
                .min_w_0()
                .flex()
                .flex_col()
                .child(settings_row(
                    t.t("settings.accel_label").to_string(),
                    t.t("settings.accel_desc").to_string(),
                    dropdown_trigger(
                        "settings-accel-dropdown",
                        active_accel,
                        accel_open,
                        false,
                        theme,
                        on_app(cx, |this, cx| {
                            this.toggle_settings_accel_dropdown(cx);
                        }),
                    ),
                    !accel_open,
                    theme,
                ))
                .when(accel_open, |d| {
                    d.child(
                        div()
                            .px(px(14.0))
                            .py(px(8.0))
                            .bg(theme.control_bg)
                            .border_t_1()
                            .border_color(theme.border_subtle)
                            .flex()
                            .flex_col()
                            .gap(Tokens::GAP_XS)
                            .children(AcceleratorKind::ALL.into_iter().map(|accel| {
                                let ent = entity.clone();
                                dropdown_option(
                                    SharedString::from(format!("accel-{accel:?}")),
                                    accel_label(accel, t),
                                    "",
                                    draft.preferred_accelerator == accel,
                                    theme,
                                    move |_, cx| {
                                        ent.update(cx, |this, cx| {
                                            this.update_draft(
                                                |s| s.preferred_accelerator = accel,
                                                cx,
                                            );
                                            if this.settings_accel_dropdown_open {
                                                this.toggle_settings_accel_dropdown(cx);
                                            }
                                        });
                                    },
                                )
                            })),
                    )
                }),
        )
}
