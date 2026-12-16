use gpui::{Context, IntoElement, SharedString, div, prelude::*, px};
use rustq_core::{DiskFormat, VmSpec, format_bytes_human};

use crate::app::RustQApp;
use crate::components::{
    ButtonVariant, Tone, banner, button, icon, inspector_row, inspector_section_header, on_app,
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
    let iso_label = draft
        .iso_path
        .as_ref()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| t.t("dashboard.no_iso").to_string());

    let virtual_size_str = app
        .selected_disk_info
        .as_ref()
        .map(|d| format_bytes_human(d.virtual_size_bytes))
        .unwrap_or_else(|| format!("{} GiB", vm.disk_size_gib));
    let actual_size_str = app
        .selected_disk_info
        .as_ref()
        .map(|d| format_bytes_human(d.actual_size_bytes))
        .unwrap_or_else(|| "—".to_string());
    let detected_fmt = app
        .selected_disk_info
        .as_ref()
        .map(|d| d.format.clone())
        .unwrap_or_else(|| vm.disk_format.as_str().to_string());
    let backing_file = app
        .selected_disk_info
        .as_ref()
        .and_then(|d| d.backing_filename.clone());

    div()
        .id("vm-storage-scroll")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .p(px(24.0))
        .child(
            div()
                .max_w(px(680.0))
                .flex()
                .flex_col()
                .gap(px(22.0))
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
                .child(
                    // 1. Primary Disk Inspection (qemu-img info)
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(inspector_section_header(
                                    t.t("dashboard.section_disk_inspect").to_string(),
                                    theme,
                                ))
                                .child(button(
                                    "storage-refresh-info",
                                    t.t("dashboard.action_refresh").to_string(),
                                    Some("icons/refresh-cw.svg"),
                                    ButtonVariant::Ghost,
                                    theme,
                                    on_app(cx, |this, cx| {
                                        this.refresh_selected_storage_metadata(cx);
                                    }),
                                )),
                        )
                        .child(inspector_row(
                            t.t("dashboard.field_disk_format").to_string(),
                            detected_fmt,
                            None,
                            theme,
                        ))
                        .child(inspector_row(
                            t.t("dashboard.field_virtual_size").to_string(),
                            virtual_size_str,
                            None,
                            theme,
                        ))
                        .child(inspector_row(
                            t.t("dashboard.field_actual_size").to_string(),
                            actual_size_str,
                            Some(theme.accent),
                            theme,
                        ))
                        .when_some(backing_file, |el, bf| {
                            el.child(inspector_row(
                                t.t("dashboard.field_backing_file").to_string(),
                                bf,
                                None,
                                theme,
                            ))
                        })
                        .child(inspector_row(
                            t.t("dashboard.field_disk_path").to_string(),
                            vm.disk_path.display().to_string(),
                            None,
                            theme,
                        )),
                )
                .child(
                    // 2. Primary Disk Resize
                    div()
                        .pt(px(12.0))
                        .border_t_1()
                        .border_color(theme.border)
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(inspector_section_header(
                            t.t("dashboard.section_disk_resize").to_string(),
                            theme,
                        ))
                        .child(banner(
                            t.t("dashboard.resize_guest_warning").to_string(),
                            Tone::Info,
                            "icons/alert-triangle.svg",
                            theme,
                        ))
                        .when(!is_running, |el| {
                            el.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(
                                        div().text_xs().text_color(theme.text_secondary).child(
                                            t.t("dashboard.resize_target_label").to_string(),
                                        ),
                                    )
                                    .child(div().w(px(110.0)).child(app.resize_disk_input.clone()))
                                    .child(button(
                                        "storage-resize-disk",
                                        t.t("dashboard.action_resize_disk").to_string(),
                                        Some("icons/hard-drive.svg"),
                                        ButtonVariant::Secondary,
                                        theme,
                                        on_app(cx, |this, cx| {
                                            this.resize_primary_disk(cx);
                                        }),
                                    )),
                            )
                        }),
                )
                .child(
                    // 3. Secondary Data Disks (extra_disks)
                    div()
                        .pt(px(12.0))
                        .border_t_1()
                        .border_color(theme.border)
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(inspector_section_header(
                            t.t("dashboard.section_extra_disks").to_string(),
                            theme,
                        ))
                        .child(if vm.extra_disks.is_empty() {
                            div()
                                .text_xs()
                                .text_color(theme.text_muted)
                                .child(t.t("dashboard.extra_disks_empty").to_string())
                                .into_any_element()
                        } else {
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(6.0))
                                .children(vm.extra_disks.iter().enumerate().map(|(idx, extra)| {
                                    let fname = extra
                                        .path
                                        .file_name()
                                        .and_then(|n| n.to_str())
                                        .unwrap_or("data.qcow2")
                                        .to_string();
                                    div()
                                        .px(px(12.0))
                                        .py(px(8.0))
                                        .rounded(Tokens::RADIUS_SM)
                                        .bg(theme.surface)
                                        .border_1()
                                        .border_color(theme.border)
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(10.0))
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(8.0))
                                                .min_w_0()
                                                .child(icon(
                                                    "icons/hard-drive.svg",
                                                    px(13.0),
                                                    theme.accent,
                                                ))
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .text_color(theme.text_primary)
                                                        .child(fname),
                                                )
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(theme.text_muted)
                                                        .child(format!(
                                                            "{} GiB · {}",
                                                            extra.size_gib,
                                                            extra.format.as_str()
                                                        )),
                                                ),
                                        )
                                        .when(!is_running, |row| {
                                            row.child(button(
                                                SharedString::from(format!(
                                                    "remove-extra-disk-{idx}"
                                                )),
                                                t.t("dashboard.action_remove_disk").to_string(),
                                                Some("icons/trash.svg"),
                                                ButtonVariant::Ghost,
                                                theme,
                                                on_app(cx, move |this, cx| {
                                                    this.remove_extra_disk(idx, cx);
                                                }),
                                            ))
                                        })
                                }))
                                .into_any_element()
                        })
                        .when(!is_running, |el| {
                            el.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(
                                        div().text_xs().text_color(theme.text_secondary).child(
                                            t.t("dashboard.extra_disk_size_label").to_string(),
                                        ),
                                    )
                                    .child(
                                        div().w(px(110.0)).child(app.extra_disk_size_input.clone()),
                                    )
                                    .child(button(
                                        "storage-add-extra-disk",
                                        t.t("dashboard.action_add_extra_disk").to_string(),
                                        Some("icons/plus-circle.svg"),
                                        ButtonVariant::Secondary,
                                        theme,
                                        on_app(cx, |this, cx| {
                                            this.add_extra_disk(cx);
                                        }),
                                    )),
                            )
                        }),
                )
                .child(
                    // 4. Installation ISO Media
                    div()
                        .pt(px(12.0))
                        .border_t_1()
                        .border_color(theme.border)
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(inspector_section_header(
                            t.t("dashboard.section_iso_media").to_string(),
                            theme,
                        ))
                        .child(inspector_row(
                            t.t("dashboard.field_iso").to_string(),
                            iso_label,
                            None,
                            theme,
                        ))
                        .when(!is_running, |el| {
                            el.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(button(
                                        "storage-pick-iso",
                                        t.t("dashboard.action_select_iso").to_string(),
                                        Some("icons/disc.svg"),
                                        ButtonVariant::Secondary,
                                        theme,
                                        on_app(cx, |this, cx| this.pick_edit_iso_file(cx)),
                                    ))
                                    .when(draft.iso_path.is_some(), |row| {
                                        row.child(button(
                                            "storage-eject-iso",
                                            t.t("dashboard.action_eject_iso").to_string(),
                                            Some("icons/x.svg"),
                                            ButtonVariant::Ghost,
                                            theme,
                                            on_app(cx, |this, cx| {
                                                this.update_editing_vm(|s| s.iso_path = None, cx);
                                            }),
                                        ))
                                    })
                                    .child(button(
                                        "storage-save",
                                        t.t("dashboard.action_save_vm").to_string(),
                                        Some("icons/check-circle.svg"),
                                        ButtonVariant::Primary,
                                        theme,
                                        on_app(cx, |this, cx| this.save_editing_vm(cx)),
                                    )),
                            )
                        }),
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

    div()
        .id("vm-snapshots-scroll")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .p(px(24.0))
        .child(
            div()
                .max_w(px(720.0))
                .flex()
                .flex_col()
                .gap(px(18.0))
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
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(inspector_section_header(
                            t.t("dashboard.section_snapshots").to_string(),
                            theme,
                        ))
                        .child(button(
                            "snapshots-refresh",
                            t.t("dashboard.action_refresh").to_string(),
                            Some("icons/refresh-cw.svg"),
                            ButtonVariant::Ghost,
                            theme,
                            on_app(cx, |this, cx| {
                                this.refresh_selected_storage_metadata(cx);
                            }),
                        )),
                )
                .when(can_mutate, |el| {
                    el.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(app.snapshot_name_input.clone()),
                            )
                            .child(button(
                                "snapshot-create-btn",
                                t.t("dashboard.action_create_snapshot").to_string(),
                                Some("icons/plus-circle.svg"),
                                ButtonVariant::Primary,
                                theme,
                                on_app(cx, |this, cx| {
                                    this.create_snapshot(cx);
                                }),
                            )),
                    )
                })
                .child(if app.selected_snapshots.is_empty() {
                    div()
                        .p(px(18.0))
                        .rounded(Tokens::RADIUS_MD)
                        .bg(theme.surface)
                        .border_1()
                        .border_color(theme.border)
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child(t.t("dashboard.snapshots_empty").to_string())
                        .into_any_element()
                } else {
                    div()
                        .rounded(Tokens::RADIUS_MD)
                        .bg(theme.surface)
                        .border_1()
                        .border_color(theme.border)
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .px(px(14.0))
                                .py(px(8.0))
                                .border_b_1()
                                .border_color(theme.border)
                                .bg(theme.control_bg)
                                .flex()
                                .items_center()
                                .justify_between()
                                .text_size(px(10.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_muted)
                                .child(t.t("dashboard.snapshots_col_name").to_string())
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(24.0))
                                        .child(t.t("dashboard.snapshots_col_date").to_string())
                                        .child(t.t("dashboard.snapshots_col_size").to_string()),
                                ),
                        )
                        .children(
                            app.selected_snapshots
                                .iter()
                                .enumerate()
                                .map(|(idx, snap)| {
                                    let tag_restore = snap.tag.clone();
                                    let tag_delete = snap.tag.clone();
                                    div()
                                        .px(px(14.0))
                                        .py(px(10.0))
                                        .border_t_1()
                                        .border_color(theme.border_subtle)
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(12.0))
                                        .child(
                                            div()
                                                .flex()
                                                .flex_col()
                                                .gap(px(2.0))
                                                .min_w_0()
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(theme.text_primary)
                                                        .child(snap.tag.clone()),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(11.0))
                                                        .text_color(theme.text_muted)
                                                        .child(format!(
                                                            "{} · {}",
                                                            snap.date, snap.vm_size
                                                        )),
                                                ),
                                        )
                                        .when(can_mutate, |row| {
                                            row.child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(6.0))
                                                    .flex_shrink_0()
                                                    .child(button(
                                                        SharedString::from(format!(
                                                            "snap-restore-{idx}"
                                                        )),
                                                        t.t("dashboard.action_restore_snapshot")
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
                                                    .child(button(
                                                        SharedString::from(format!(
                                                            "snap-delete-{idx}"
                                                        )),
                                                        t.t("dashboard.action_delete").to_string(),
                                                        Some("icons/trash.svg"),
                                                        ButtonVariant::Danger,
                                                        theme,
                                                        on_app(cx, move |this, cx| {
                                                            this.delete_snapshot(
                                                                tag_delete.clone(),
                                                                cx,
                                                            );
                                                        }),
                                                    )),
                                            )
                                        })
                                }),
                        )
                        .into_any_element()
                }),
        )
}
