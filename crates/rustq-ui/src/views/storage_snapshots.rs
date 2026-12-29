use gpui::{Context, FontWeight, IntoElement, SharedString, div, prelude::*, px, relative};
use rustq_core::{DiskFormat, VmSpec};

use crate::app::RustQApp;
use crate::components::{
    ButtonVariant, TagTone, Tone, banner, compact_button, compact_icon_button, icon, inline_drawer,
    on_app, section_kicker, settings_list, tag,
};
use crate::theme::{ThemePalette, Tokens};

pub fn render_storage_tab(
    app: &RustQApp,
    vm: &VmSpec,
    is_running: bool,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let draft = app
        .editing_vm
        .as_ref()
        .filter(|e| e.id == vm.id)
        .unwrap_or(vm);

    let iso_file_name = draft.iso_path.as_ref().map(|p| {
        p.file_name()
            .and_then(|n| n.to_str())
            .map(ToString::to_string)
            .unwrap_or_else(|| p.display().to_string())
    });
    let iso_mounted = iso_file_name.is_some();
    let iso_dirty = draft.iso_path != vm.iso_path;

    let detected_fmt = app
        .selected_disk_info
        .as_ref()
        .map(|d| d.format.clone())
        .unwrap_or_else(|| vm.disk_format.as_str().to_string());
    let backing_file = app
        .selected_disk_info
        .as_ref()
        .and_then(|d| d.backing_filename.clone());

    let (usage_summary, bar_ratio) = if let Some(info) = app.selected_disk_info.as_ref() {
        let virtual_gib = (info.virtual_size_bytes as f64 / (1024.0 * 1024.0 * 1024.0)).max(1.0);
        let ratio = (info.actual_size_bytes as f64 / info.virtual_size_bytes.max(1) as f64)
            .clamp(0.0, 1.0) as f32;
        let pct = (ratio * 100.0).round() as u32;
        let actual_label = if info.actual_size_bytes < 100 * 1024 * 1024 {
            let actual_mib = info.actual_size_bytes as f64 / (1024.0 * 1024.0);
            format!("{actual_mib:.1} MB")
        } else {
            let actual_gib = info.actual_size_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
            format!("{actual_gib:.2} GB")
        };
        let fill = if info.actual_size_bytes == 0 {
            0.0
        } else {
            ratio.max(0.015)
        };
        (
            format!("{actual_label} / {:.0} GB ({pct}%)", virtual_gib.round()),
            fill,
        )
    } else {
        (format!("— / {} GB", vm.disk_size_gib), 0.0)
    };

    let disk_path_str = vm.disk_path.display().to_string();
    let disk_path_copy = disk_path_str.clone();
    let disk_path_open = vm.disk_path.clone();
    let path_copied_notice = t.t("dashboard.folder_copied_notice").to_string();

    div()
        .w_full()
        .when(app.advanced_stage_collapsed, |el| {
            el.max_w(Tokens::CONTENT_MAX_W)
        })
        .p(Tokens::GAP_XS)
        .pb(Tokens::PAGE_PAD_Y)
        .flex()
        .flex_col()
        .gap(Tokens::GAP_LG)
        .when(is_running, |el| {
            el.child(banner(
                t.t("dashboard.edit_running_warning").to_string(),
                Tone::Warning,
                "icons/alert-triangle.svg",
                theme,
            ))
        })
        .when(app.disk_op_busy, |el| {
            el.child(banner(
                t.t("dashboard.disk_op_busy_label").to_string(),
                Tone::Info,
                "icons/refresh-cw.svg",
                theme,
            ))
        })
        // 1. Hero Primary Disk Card
        .child(
            div()
                .w_full()
                .rounded(Tokens::RADIUS_LG)
                .bg(theme.sidebar_bg)
                .border_1()
                .border_color(theme.border)
                .flex()
                .flex_col()
                .child(
                    div()
                        .p(px(16.0))
                        .flex()
                        .flex_col()
                        .gap(Tokens::GAP_MD)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(Tokens::GAP_MD)
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(Tokens::GAP_MD)
                                        .flex_1()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .size(px(34.0))
                                                .rounded(Tokens::RADIUS_MD)
                                                .bg(theme.control_bg)
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .flex_shrink_0()
                                                .child(icon(
                                                    "icons/hard-drive.svg",
                                                    px(16.0),
                                                    theme.text_secondary,
                                                )),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .flex_col()
                                                .gap(Tokens::GAP_2XS)
                                                .flex_1()
                                                .min_w_0()
                                                .child(
                                                    div()
                                                        .flex()
                                                        .items_center()
                                                        .gap(Tokens::GAP_SM)
                                                        .min_w_0()
                                                        .child(
                                                            div()
                                                                .text_size(Tokens::TEXT_SM)
                                                                .font_weight(FontWeight::SEMIBOLD)
                                                                .text_color(theme.text_primary)
                                                                .child(
                                                                    t.t("ui.storage_primary_disk")
                                                                        .to_string(),
                                                                ),
                                                        )
                                                        .child(tag(
                                                            format!("{detected_fmt} · VirtIO"),
                                                            TagTone::Neutral,
                                                            theme,
                                                        )),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(Tokens::TEXT_XS)
                                                        .text_color(theme.text_secondary)
                                                        .min_w_0()
                                                        .truncate()
                                                        .child(usage_summary),
                                                ),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(Tokens::GAP_SM)
                                        .flex_shrink_0()
                                        .when(!is_running, |row| {
                                            row.child(compact_button(
                                                "storage-toggle-expand",
                                                t.t("ui.storage_expand_capacity").to_string(),
                                                None,
                                                if app.storage_expand_open {
                                                    ButtonVariant::SoftAccent
                                                } else {
                                                    ButtonVariant::Secondary
                                                },
                                                theme,
                                                on_app(cx, |this, cx| {
                                                    this.toggle_storage_expand(cx);
                                                }),
                                            ))
                                        })
                                        .child(compact_icon_button(
                                            "storage-refresh-info",
                                            "icons/refresh-cw.svg",
                                            theme,
                                            on_app(cx, |this, cx| {
                                                this.refresh_selected_storage_metadata(cx);
                                            }),
                                        )),
                                ),
                        )
                        // 8px proportional bar
                        .child(
                            div()
                                .w_full()
                                .h(px(8.0))
                                .rounded(Tokens::RADIUS_PILL)
                                .bg(theme.slider_track)
                                .overflow_hidden()
                                .child(
                                    div()
                                        .h_full()
                                        .w(relative(bar_ratio))
                                        .rounded(Tokens::RADIUS_PILL)
                                        .bg(theme.accent),
                                ),
                        )
                        .when_some(backing_file, |card, bf| {
                            card.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(Tokens::GAP_SM)
                                    .min_w_0()
                                    .text_size(Tokens::TEXT_XS)
                                    .text_color(theme.text_muted)
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .child(t.t("dashboard.field_backing_file").to_string()),
                                    )
                                    .child(div().min_w_0().truncate().child(bf)),
                            )
                        })
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(Tokens::GAP_MD)
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(Tokens::TEXT_XS)
                                        .text_color(theme.text_muted)
                                        .truncate()
                                        .child(disk_path_str),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(Tokens::GAP_XS)
                                        .flex_shrink_0()
                                        .child(compact_button(
                                            "storage-open-folder",
                                            t.t("ui.storage_open_folder").to_string(),
                                            Some("icons/folder.svg"),
                                            ButtonVariant::Ghost,
                                            theme,
                                            on_app(cx, move |this, cx| {
                                                this.open_vm_folder(disk_path_open.clone(), cx);
                                            }),
                                        ))
                                        .child(compact_button(
                                            "storage-copy-path",
                                            t.t("ui.storage_copy_path").to_string(),
                                            Some("icons/copy.svg"),
                                            ButtonVariant::Ghost,
                                            theme,
                                            on_app(cx, move |this, cx| {
                                                this.copy_to_clipboard(
                                                    disk_path_copy.clone(),
                                                    path_copied_notice.clone(),
                                                    false,
                                                    cx,
                                                );
                                            }),
                                        )),
                                ),
                        ),
                )
                // Inline expand drawer
                .when(app.storage_expand_open && !is_running, |card| {
                    card.child(
                        inline_drawer(theme).child(
                            div()
                                .w_full()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(Tokens::GAP_MD)
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(Tokens::GAP_2XS)
                                        .flex_1()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .text_size(Tokens::TEXT_SM)
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(theme.text_primary)
                                                .child(t.t("ui.storage_expand_label").to_string()),
                                        )
                                        .child(
                                            div()
                                                .text_size(Tokens::TEXT_XS)
                                                .text_color(theme.text_muted)
                                                .child(
                                                    t.t("dashboard.resize_guest_warning")
                                                        .to_string(),
                                                ),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(Tokens::GAP_SM)
                                        .flex_shrink_0()
                                        .child(
                                            div().w(px(96.0)).child(app.resize_disk_input.clone()),
                                        )
                                        .child(compact_button(
                                            "storage-resize-disk",
                                            t.t("ui.storage_expand_confirm").to_string(),
                                            None,
                                            ButtonVariant::SoftAccent,
                                            theme,
                                            on_app(cx, |this, cx| {
                                                this.resize_primary_disk(cx);
                                            }),
                                        ))
                                        .child(compact_button(
                                            "storage-resize-cancel",
                                            t.t("ui.adv_cancel").to_string(),
                                            None,
                                            ButtonVariant::Ghost,
                                            theme,
                                            on_app(cx, |this, cx| {
                                                this.toggle_storage_expand(cx);
                                            }),
                                        )),
                                ),
                        ),
                    )
                }),
        )
        // 2. Secondary Disks
        .child(
            div()
                .flex()
                .flex_col()
                .gap(Tokens::GAP_SM)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(Tokens::GAP_MD)
                        .child(section_kicker(
                            t.t("ui.storage_secondary_kicker").to_string(),
                            theme,
                        ))
                        .when(!is_running, |row| {
                            row.child(compact_button(
                                "storage-toggle-add-disk",
                                t.t("ui.storage_add_disk").to_string(),
                                Some("icons/plus.svg"),
                                if app.storage_add_disk_open {
                                    ButtonVariant::SoftAccent
                                } else {
                                    ButtonVariant::Secondary
                                },
                                theme,
                                on_app(cx, |this, cx| {
                                    this.toggle_storage_add_disk(cx);
                                }),
                            ))
                        }),
                )
                .child(
                    settings_list(theme)
                        .when(app.storage_add_disk_open && !is_running, |list| {
                            list.child(
                                inline_drawer(theme).child(
                                    div()
                                        .w_full()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(Tokens::GAP_MD)
                                        .child(
                                            div()
                                                .text_size(Tokens::TEXT_SM)
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(theme.text_primary)
                                                .child(t.t("ui.storage_add_disk_size").to_string()),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(Tokens::GAP_SM)
                                                .flex_shrink_0()
                                                .child(
                                                    div()
                                                        .w(px(76.0))
                                                        .child(app.extra_disk_size_input.clone()),
                                                )
                                                .child(compact_button(
                                                    "storage-add-extra-disk",
                                                    t.t("ui.storage_create_attach").to_string(),
                                                    None,
                                                    ButtonVariant::SoftAccent,
                                                    theme,
                                                    on_app(cx, |this, cx| {
                                                        this.add_extra_disk(cx);
                                                    }),
                                                ))
                                                .child(compact_button(
                                                    "storage-add-disk-cancel",
                                                    t.t("ui.adv_cancel").to_string(),
                                                    None,
                                                    ButtonVariant::Ghost,
                                                    theme,
                                                    on_app(cx, |this, cx| {
                                                        this.toggle_storage_add_disk(cx);
                                                    }),
                                                )),
                                        ),
                                ),
                            )
                        })
                        .child(if vm.extra_disks.is_empty() {
                            div()
                                .px(px(16.0))
                                .py(px(12.0))
                                .text_size(Tokens::TEXT_SM)
                                .text_color(theme.text_muted)
                                .child(t.t("ui.storage_no_secondary").to_string())
                                .into_any_element()
                        } else {
                            let count = vm.extra_disks.len();
                            let row_hover = theme.surface_hover;
                            div()
                                .flex()
                                .flex_col()
                                .children(vm.extra_disks.iter().enumerate().map(|(idx, extra)| {
                                    let fname = extra
                                        .path
                                        .file_name()
                                        .and_then(|n| n.to_str())
                                        .unwrap_or("data.qcow2")
                                        .to_string();
                                    let is_last = idx + 1 == count;
                                    div()
                                        .px(px(16.0))
                                        .py(px(10.0))
                                        .hover(move |s| s.bg(row_hover))
                                        .when(!is_last, |row| {
                                            row.border_b_1().border_color(theme.border_subtle)
                                        })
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
                                                .child(icon(
                                                    "icons/hard-drive.svg",
                                                    px(13.5),
                                                    theme.text_secondary,
                                                ))
                                                .child(
                                                    div()
                                                        .text_size(Tokens::TEXT_SM)
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .text_color(theme.text_primary)
                                                        .min_w_0()
                                                        .truncate()
                                                        .child(fname),
                                                )
                                                .child(tag(
                                                    format!(
                                                        "{} GB · {}",
                                                        extra.size_gib,
                                                        extra.format.as_str()
                                                    ),
                                                    TagTone::Neutral,
                                                    theme,
                                                )),
                                        )
                                        .when(!is_running, |row| {
                                            row.child(compact_button(
                                                SharedString::from(format!(
                                                    "remove-extra-disk-{idx}"
                                                )),
                                                t.t("ui.storage_detach").to_string(),
                                                None,
                                                ButtonVariant::DangerGhost,
                                                theme,
                                                on_app(cx, move |this, cx| {
                                                    this.remove_extra_disk(idx, cx);
                                                }),
                                            ))
                                        })
                                }))
                                .into_any_element()
                        }),
                ),
        )
        // 3. Optical Drive (ISO)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(Tokens::GAP_SM)
                .child(section_kicker(
                    t.t("ui.storage_optical_kicker").to_string(),
                    theme,
                ))
                .child(
                    settings_list(theme).child(
                        div()
                            .px(px(16.0))
                            .py(px(12.0))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(Tokens::GAP_MD)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(Tokens::GAP_MD)
                                    .flex_1()
                                    .min_w_0()
                                    .child(icon(
                                        "icons/disc.svg",
                                        px(15.0),
                                        if iso_mounted {
                                            theme.text_secondary
                                        } else {
                                            theme.text_muted
                                        },
                                    ))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(Tokens::GAP_2XS)
                                            .flex_1()
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .text_size(Tokens::TEXT_SM)
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(theme.text_primary)
                                                    .min_w_0()
                                                    .truncate()
                                                    .child(iso_file_name.unwrap_or_else(|| {
                                                        t.t("ui.storage_iso_empty").to_string()
                                                    })),
                                            ),
                                    ),
                            )
                            .when(!is_running, |row| {
                                row.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(Tokens::GAP_SM)
                                        .flex_shrink_0()
                                        .when(iso_mounted, |btns| {
                                            btns.child(compact_button(
                                                "storage-eject-iso",
                                                t.t("ui.storage_iso_eject").to_string(),
                                                None,
                                                ButtonVariant::Ghost,
                                                theme,
                                                on_app(cx, |this, cx| {
                                                    this.update_editing_vm(
                                                        |s| s.iso_path = None,
                                                        cx,
                                                    );
                                                }),
                                            ))
                                        })
                                        .child(compact_button(
                                            "storage-pick-iso",
                                            if iso_mounted {
                                                t.t("ui.storage_iso_change").to_string()
                                            } else {
                                                t.t("ui.storage_iso_select").to_string()
                                            },
                                            Some("icons/disc.svg"),
                                            ButtonVariant::Secondary,
                                            theme,
                                            on_app(cx, |this, cx| this.pick_edit_iso_file(cx)),
                                        ))
                                        .when(iso_dirty, |btns| {
                                            btns.child(compact_button(
                                                "storage-save-iso",
                                                t.t("ui.storage_save_iso").to_string(),
                                                Some("icons/check.svg"),
                                                ButtonVariant::SoftAccent,
                                                theme,
                                                on_app(cx, |this, cx| this.save_editing_vm(cx)),
                                            ))
                                        }),
                                )
                            }),
                    ),
                ),
        )
}

pub fn render_snapshots_tab(
    app: &RustQApp,
    vm: &VmSpec,
    is_running: bool,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let is_qcow2 = vm.disk_format == DiskFormat::Qcow2;
    let can_mutate = is_qcow2 && !is_running && !app.disk_op_busy;
    let snap_count = app.selected_snapshots.len();

    div()
        .w_full()
        .when(app.advanced_stage_collapsed, |el| {
            el.max_w(Tokens::CONTENT_MAX_W)
        })
        .p(Tokens::GAP_XS)
        .pb(Tokens::PAGE_PAD_Y)
        .flex()
        .flex_col()
        .gap(Tokens::GAP_MD)
        .when(!is_qcow2, |el| {
            el.child(banner(
                t.t("dashboard.snapshots_raw_warning").to_string(),
                Tone::Info,
                "icons/alert-triangle.svg",
                theme,
            ))
        })
        .when(is_qcow2 && is_running, |el| {
            el.child(banner(
                t.t("dashboard.snapshots_running_warning").to_string(),
                Tone::Warning,
                "icons/alert-triangle.svg",
                theme,
            ))
        })
        .when(app.disk_op_busy, |el| {
            el.child(banner(
                t.t("dashboard.disk_op_busy_label").to_string(),
                Tone::Info,
                "icons/refresh-cw.svg",
                theme,
            ))
        })
        // Header row: kicker + count tag on left, + Nuevo snapshot + 28x28 refresh on right
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(Tokens::GAP_MD)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(Tokens::GAP_SM)
                        .child(section_kicker(
                            t.t("ui.snapshots_kicker").to_string(),
                            theme,
                        ))
                        .child(tag(snap_count.to_string(), TagTone::Neutral, theme)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(Tokens::GAP_SM)
                        .flex_shrink_0()
                        .when(can_mutate, |row| {
                            row.child(compact_button(
                                "snapshots-toggle-new",
                                t.t("ui.snapshots_new").to_string(),
                                Some("icons/plus.svg"),
                                if app.snapshots_new_open {
                                    ButtonVariant::SoftAccent
                                } else {
                                    ButtonVariant::Secondary
                                },
                                theme,
                                on_app(cx, |this, cx| {
                                    this.toggle_snapshots_new(cx);
                                }),
                            ))
                        })
                        .child(compact_icon_button(
                            "snapshots-refresh",
                            "icons/refresh-cw.svg",
                            theme,
                            on_app(cx, |this, cx| {
                                this.refresh_selected_storage_metadata(cx);
                            }),
                        )),
                ),
        )
        // Single SettingsList with inline drawer + timeline rows
        .child(
            settings_list(theme)
                .when(app.snapshots_new_open && can_mutate, |list| {
                    list.child(
                        inline_drawer(theme).child(
                            div()
                                .w_full()
                                .flex()
                                .items_center()
                                .gap(Tokens::GAP_SM)
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .child(app.snapshot_name_input.clone()),
                                )
                                .child(compact_button(
                                    "snapshot-create-btn",
                                    t.t("ui.snapshots_create_now").to_string(),
                                    Some("icons/plus.svg"),
                                    ButtonVariant::SoftAccent,
                                    theme,
                                    on_app(cx, |this, cx| {
                                        this.create_snapshot(cx);
                                    }),
                                ))
                                .child(compact_button(
                                    "snapshot-cancel-btn",
                                    t.t("ui.adv_cancel").to_string(),
                                    None,
                                    ButtonVariant::Ghost,
                                    theme,
                                    on_app(cx, |this, cx| {
                                        this.toggle_snapshots_new(cx);
                                    }),
                                )),
                        ),
                    )
                })
                .child(
                    if app.selected_snapshots.is_empty() && app.storage_inspect_busy {
                        div()
                            .px(px(16.0))
                            .py(px(16.0))
                            .text_size(Tokens::TEXT_SM)
                            .text_color(theme.text_muted)
                            .child(t.t("ui.snapshots_loading").to_string())
                            .into_any_element()
                    } else if app.selected_snapshots.is_empty() {
                        div()
                            .px(px(16.0))
                            .py(px(16.0))
                            .text_size(Tokens::TEXT_SM)
                            .text_color(theme.text_muted)
                            .child(t.t("ui.snapshots_empty").to_string())
                            .into_any_element()
                    } else {
                        let row_hover = theme.surface_hover;
                        div()
                            .flex()
                            .flex_col()
                            .children(app.selected_snapshots.iter().enumerate().map(
                                |(idx, snap)| {
                                    let tag_restore = snap.tag.clone();
                                    let tag_delete = snap.tag.clone();
                                    let is_latest = idx + 1 == snap_count;
                                    let is_last = idx + 1 == snap_count;
                                    div()
                                        .px(px(16.0))
                                        .py(px(11.0))
                                        .hover(move |s| s.bg(row_hover))
                                        .when(!is_last, |row| {
                                            row.border_b_1().border_color(theme.border_subtle)
                                        })
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(Tokens::GAP_MD)
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(Tokens::GAP_MD)
                                                .flex_1()
                                                .min_w_0()
                                                // 8x8 timeline dot (filled accent for latest, hollow for older)
                                                .child(if is_latest {
                                                    div()
                                                        .size(px(8.0))
                                                        .rounded(Tokens::RADIUS_PILL)
                                                        .bg(theme.accent)
                                                        .flex_shrink_0()
                                                } else {
                                                    div()
                                                        .size(px(8.0))
                                                        .rounded(Tokens::RADIUS_PILL)
                                                        .border_2()
                                                        .border_color(theme.border_strong)
                                                        .flex_shrink_0()
                                                })
                                                .child(
                                                    div()
                                                        .flex()
                                                        .flex_col()
                                                        .gap(Tokens::GAP_2XS)
                                                        .flex_1()
                                                        .min_w_0()
                                                        .child(
                                                            div()
                                                                .flex()
                                                                .items_center()
                                                                .gap(Tokens::GAP_SM)
                                                                .min_w_0()
                                                                .child(
                                                                    div()
                                                                        .text_size(Tokens::TEXT_SM)
                                                                        .font_weight(
                                                                            FontWeight::SEMIBOLD,
                                                                        )
                                                                        .text_color(
                                                                            theme.text_primary,
                                                                        )
                                                                        .min_w_0()
                                                                        .truncate()
                                                                        .child(snap.tag.clone()),
                                                                )
                                                                .when(is_latest, |el| {
                                                                    el.child(tag(
                                                                        t.t("ui.snapshots_latest")
                                                                            .to_string(),
                                                                        TagTone::Accent,
                                                                        theme,
                                                                    ))
                                                                }),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_size(Tokens::TEXT_XS)
                                                                .text_color(theme.text_muted)
                                                                .min_w_0()
                                                                .truncate()
                                                                .child(snap.date.clone()),
                                                        ),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(Tokens::GAP_MD)
                                                .flex_shrink_0()
                                                .child(
                                                    div()
                                                        .text_size(Tokens::TEXT_XS)
                                                        .text_color(theme.text_muted)
                                                        .text_right()
                                                        .min_w(px(56.0))
                                                        .child(snap.vm_size.clone()),
                                                )
                                                .when(can_mutate, |row| {
                                                    row.child(
                                                        div()
                                                            .flex()
                                                            .items_center()
                                                            .gap(Tokens::GAP_SM)
                                                            .flex_shrink_0()
                                                            .child(compact_button(
                                                                SharedString::from(format!(
                                                                    "snap-restore-{idx}"
                                                                )),
                                                                t.t("ui.snapshots_restore")
                                                                    .to_string(),
                                                                Some("icons/refresh-cw.svg"),
                                                                ButtonVariant::Secondary,
                                                                theme,
                                                                on_app(cx, move |this, cx| {
                                                                    this.restore_snapshot(
                                                                        tag_restore.clone(),
                                                                        cx,
                                                                    );
                                                                }),
                                                            ))
                                                            .child(compact_button(
                                                                SharedString::from(format!(
                                                                    "snap-delete-{idx}"
                                                                )),
                                                                t.t("ui.snapshots_delete")
                                                                    .to_string(),
                                                                Some("icons/trash.svg"),
                                                                ButtonVariant::DangerGhost,
                                                                theme,
                                                                on_app(cx, move |this, cx| {
                                                                    this.delete_snapshot(
                                                                        tag_delete.clone(),
                                                                        cx,
                                                                    );
                                                                }),
                                                            )),
                                                    )
                                                }),
                                        )
                                },
                            ))
                            .into_any_element()
                    },
                ),
        )
}
