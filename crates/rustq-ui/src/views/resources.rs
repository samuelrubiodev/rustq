use std::sync::atomic::Ordering;

use gpui::{Context, IntoElement, SharedString, div, prelude::*, px};
use rustq_core::{IsoCatalogEntry, IsoDownloadStage, IsoImageEntry, IsoImageOrigin};

use crate::app::{IsoViewMode, ResourcesTab, RustQApp};
use crate::components::{
    ButtonVariant, TagTone, compact_button, icon, on_app, page_header_bar, page_shell,
    progress_bar, seg_inline, seg_inline_option, segmented_option, settings_list, tab_bar, tag,
};
use crate::theme::{ThemePalette, Tokens};
use crate::views::iso_picker::{format_bytes_human, iso_os_icon_path};

/// Returns a short label for sidebar download progress indicators.
pub fn format_iso_download_badge(stage: &IsoDownloadStage) -> String {
    match stage {
        IsoDownloadStage::Starting => "…".to_string(),
        IsoDownloadStage::Downloading {
            downloaded_bytes,
            total_bytes: Some(total),
        } if *total > 0 => {
            let pct = ((*downloaded_bytes as f64 / *total as f64) * 100.0).clamp(0.0, 100.0);
            format!("{pct:.0}%")
        }
        IsoDownloadStage::Downloading {
            downloaded_bytes, ..
        } => {
            let mib = *downloaded_bytes as f64 / (1024.0 * 1024.0);
            format!("{mib:.0}M")
        }
        IsoDownloadStage::Verifying => "SHA".to_string(),
        IsoDownloadStage::Completed(_) => "100%".to_string(),
        IsoDownloadStage::Cancelled | IsoDownloadStage::Failed(_) => "!".to_string(),
    }
}

fn format_iso_download_stage(
    stage: &IsoDownloadStage,
    cancelling: bool,
    t: &crate::i18n::Translator,
) -> (String, Option<f32>) {
    if cancelling {
        return (t.t("resources.stage_cancelling").to_string(), None);
    }
    match stage {
        IsoDownloadStage::Starting => (t.t("resources.stage_starting").to_string(), None),
        IsoDownloadStage::Downloading {
            downloaded_bytes,
            total_bytes,
        } => {
            let dl_mib = *downloaded_bytes as f64 / (1024.0 * 1024.0);
            match total_bytes {
                Some(total) if *total > 0 => {
                    let total_mib = *total as f64 / (1024.0 * 1024.0);
                    let frac = (*downloaded_bytes as f32 / *total as f32).clamp(0.0, 1.0);
                    (
                        format!("{dl_mib:.1} / {total_mib:.1} MB · {:.0}%", frac * 100.0),
                        Some(frac),
                    )
                }
                _ => (format!("{dl_mib:.1} MB"), None),
            }
        }
        IsoDownloadStage::Verifying => (t.t("resources.stage_verifying").to_string(), Some(0.95)),
        IsoDownloadStage::Completed(_) => {
            (t.t("resources.badge_downloaded").to_string(), Some(1.0))
        }
        IsoDownloadStage::Cancelled => {
            (t.t("resources.toast_download_cancelled").to_string(), None)
        }
        IsoDownloadStage::Failed(err) => (err.clone(), None),
    }
}

fn origin_badge(entry: &IsoImageEntry, t: &crate::i18n::Translator) -> (String, TagTone) {
    if !entry.exists {
        return (
            t.t("resources.origin_missing").to_string(),
            TagTone::Warning,
        );
    }
    match entry.origin {
        IsoImageOrigin::ManagedDownload => (
            t.t("resources.origin_downloaded").to_string(),
            TagTone::Success,
        ),
        IsoImageOrigin::ManagedFolder => (
            t.t("resources.origin_managed").to_string(),
            TagTone::Neutral,
        ),
        IsoImageOrigin::LocalReference => (
            t.t("resources.origin_local_ref").to_string(),
            TagTone::Accent,
        ),
    }
}

/// Unified `Resources` view hosting `ISO Images` today and prepared for future resource tabs.
pub fn render_resources(
    app: &RustQApp,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let isos_dir_display = app.effective_isos_dir().display().to_string();
    let mode = app.iso_view_mode;

    let header_actions = match mode {
        IsoViewMode::Local => div()
            .flex()
            .items_center()
            .gap(Tokens::GAP_SM)
            .child(compact_button(
                "resources-add-iso",
                t.t("resources.action_add_iso").to_string(),
                Some("icons/plus.svg"),
                ButtonVariant::Primary,
                theme,
                on_app(cx, |this, cx| this.add_local_iso_reference(cx)),
            ))
            .child(compact_button(
                "resources-open-folder",
                t.t("resources.action_open_folder").to_string(),
                Some("icons/folder.svg"),
                ButtonVariant::Secondary,
                theme,
                on_app(cx, |this, cx| this.open_isos_folder(cx)),
            ))
            .child(compact_button(
                "resources-refresh-local",
                t.t("resources.action_refresh").to_string(),
                Some("icons/refresh-cw.svg"),
                ButtonVariant::Secondary,
                theme,
                on_app(cx, |this, cx| this.refresh_iso_images(cx)),
            ))
            .into_any_element(),
        IsoViewMode::Catalog => {
            let loading = app.iso_catalog_loading;
            let label = if loading {
                t.t("resources.action_refreshing_catalog").to_string()
            } else {
                t.t("resources.action_refresh_catalog").to_string()
            };
            div()
                .when(loading, |el| el.opacity(0.6))
                .child(compact_button(
                    "resources-refresh-catalog",
                    label,
                    Some("icons/refresh-cw.svg"),
                    ButtonVariant::Secondary,
                    theme,
                    on_app(cx, |this, cx| this.refresh_iso_catalog(cx)),
                ))
                .into_any_element()
        }
    };

    page_shell()
        .child(page_header_bar(
            t.t("resources.title").to_string(),
            t.t("resources.subtitle").to_string(),
            header_actions,
            theme,
        ))
        // Primary resource tabs (ready for future Disks / Networks tabs)
        .child(
            div()
                .w_full()
                .min_w_0()
                .flex_shrink_0()
                .flex()
                .items_center()
                .child(tab_bar(theme).flex_shrink_0().child(segmented_option(
                    "resources-tab-isos",
                    t.t("resources.tab_iso_images").to_string(),
                    app.resources_tab == ResourcesTab::IsoImages,
                    theme,
                    on_app(cx, |this, cx| {
                        this.set_resources_tab(ResourcesTab::IsoImages, cx);
                    }),
                ))),
        )
        // Secondary inline mode switch + managed directory path
        .child(
            div()
                .w_full()
                .min_w_0()
                .flex()
                .items_center()
                .justify_between()
                .gap(Tokens::GAP_MD)
                .child(
                    seg_inline(theme)
                        .child(seg_inline_option(
                            "iso-mode-local",
                            t.t("resources.mode_local").to_string(),
                            mode == IsoViewMode::Local,
                            theme,
                            on_app(cx, |this, cx| {
                                this.set_iso_view_mode(IsoViewMode::Local, cx);
                            }),
                        ))
                        .child(seg_inline_option(
                            "iso-mode-catalog",
                            t.t("resources.mode_catalog").to_string(),
                            mode == IsoViewMode::Catalog,
                            theme,
                            on_app(cx, |this, cx| {
                                this.set_iso_view_mode(IsoViewMode::Catalog, cx);
                            }),
                        )),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap(Tokens::GAP_XS)
                        .child(icon("icons/folder.svg", px(12.0), theme.text_muted))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_size(Tokens::TEXT_XS)
                                .text_color(theme.text_muted)
                                .child(isos_dir_display),
                        ),
                ),
        )
        .child(match mode {
            IsoViewMode::Local => render_local_images(app, theme, cx).into_any_element(),
            IsoViewMode::Catalog => render_catalog_list(app, theme, cx).into_any_element(),
        })
}

fn render_local_images(
    app: &RustQApp,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;

    if app.iso_images.is_empty() {
        return settings_list(theme).child(
            div()
                .w_full()
                .px(px(24.0))
                .py(px(36.0))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(Tokens::GAP_MD)
                .child(icon("icons/disc.svg", px(28.0), theme.text_muted))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(Tokens::GAP_2XS)
                        .child(
                            div()
                                .text_size(Tokens::TEXT_MD)
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.text_primary)
                                .child(t.t("resources.empty_title").to_string()),
                        )
                        .child(
                            div()
                                .text_size(Tokens::TEXT_SM)
                                .text_color(theme.text_muted)
                                .child(t.t("resources.empty_subtitle").to_string()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(Tokens::GAP_SM)
                        .child(compact_button(
                            "resources-empty-add",
                            t.t("resources.empty_action_add").to_string(),
                            Some("icons/plus.svg"),
                            ButtonVariant::Secondary,
                            theme,
                            on_app(cx, |this, cx| this.add_local_iso_reference(cx)),
                        ))
                        .child(compact_button(
                            "resources-empty-catalog",
                            t.t("resources.empty_action_catalog").to_string(),
                            Some("icons/download.svg"),
                            ButtonVariant::Primary,
                            theme,
                            on_app(cx, |this, cx| {
                                this.set_iso_view_mode(IsoViewMode::Catalog, cx);
                            }),
                        )),
                ),
        );
    }

    let total = app.iso_images.len();
    let images = app.iso_images.clone();
    let mut list = settings_list(theme);
    for (idx, entry) in images.iter().enumerate() {
        list = list.child(render_local_image_row(
            app,
            entry,
            idx + 1 == total,
            theme,
            cx,
        ));
    }
    list
}

fn render_local_image_row(
    app: &RustQApp,
    entry: &IsoImageEntry,
    is_last: bool,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let detected = app
        .cached_iso_facts(&entry.path)
        .map(|facts| &facts.detected_os);
    let icon_path = iso_os_icon_path(&entry.name, entry.catalog_id.as_deref(), None, detected);
    let (badge_label, badge_tone) = origin_badge(entry, t);
    let size_text = if entry.exists {
        format_bytes_human(entry.size_bytes)
    } else {
        "—".to_string()
    };
    let path_text = entry.path.display().to_string();
    let is_local_ref = entry.origin == IsoImageOrigin::LocalReference;
    let needs_confirm = !is_local_ref && entry.exists;
    let delete_file = !is_local_ref && entry.exists;
    let confirming = app.confirm_delete_iso_id.as_deref() == Some(entry.id.as_str());

    let create_path = entry.path.clone();
    let remove_id = entry.id.clone();
    let confirm_id = entry.id.clone();

    div()
        .w_full()
        .px(px(16.0))
        .py(px(12.0))
        .flex()
        .items_center()
        .justify_between()
        .gap(Tokens::GAP_LG)
        .when(!is_last, |el| {
            el.border_b_1().border_color(theme.border_subtle)
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(Tokens::GAP_MD)
                .child(icon(icon_path, px(18.0), theme.text_secondary))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(Tokens::GAP_2XS)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(Tokens::GAP_SM)
                                .min_w_0()
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(Tokens::TEXT_SM)
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(theme.text_primary)
                                        .child(entry.name.clone()),
                                )
                                .child(tag(badge_label, badge_tone, theme)),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(Tokens::GAP_SM)
                                .min_w_0()
                                .text_size(Tokens::TEXT_XS)
                                .text_color(theme.text_muted)
                                .child(div().flex_shrink_0().child(size_text))
                                .child(div().flex_shrink_0().child("·"))
                                .child(div().flex_1().min_w_0().truncate().child(path_text)),
                        ),
                ),
        )
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(Tokens::GAP_SM)
                .when(confirming, |row| {
                    row.child(compact_button(
                        SharedString::from(format!("iso-confirm-del-{}", entry.id)),
                        t.t("resources.action_confirm_delete").to_string(),
                        Some("icons/trash.svg"),
                        ButtonVariant::Danger,
                        theme,
                        on_app(cx, move |this, cx| {
                            this.remove_iso_image(confirm_id.clone(), delete_file, cx);
                        }),
                    ))
                    .child(compact_button(
                        SharedString::from(format!("iso-cancel-del-{}", entry.id)),
                        t.t("resources.action_cancel").to_string(),
                        None,
                        ButtonVariant::Ghost,
                        theme,
                        on_app(cx, |this, cx| this.cancel_remove_iso_image(cx)),
                    ))
                })
                .when(!confirming, |row| {
                    row.when(entry.exists, |r| {
                        r.child(compact_button(
                            SharedString::from(format!("iso-create-vm-{}", entry.id)),
                            t.t("resources.action_create_vm").to_string(),
                            Some("icons/plus.svg"),
                            ButtonVariant::Secondary,
                            theme,
                            on_app(cx, move |this, cx| {
                                this.start_create_vm_with_iso(create_path.clone(), cx);
                            }),
                        ))
                    })
                    .child(compact_button(
                        SharedString::from(format!("iso-remove-{}", entry.id)),
                        t.t("resources.action_remove").to_string(),
                        Some("icons/trash.svg"),
                        ButtonVariant::DangerGhost,
                        theme,
                        on_app(cx, move |this, cx| {
                            this.request_remove_iso_image(
                                remove_id.clone(),
                                delete_file,
                                needs_confirm,
                                cx,
                            );
                        }),
                    ))
                }),
        )
}

fn render_catalog_list(
    app: &RustQApp,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    if app.iso_catalog.is_empty() {
        return settings_list(theme).child(
            div()
                .w_full()
                .px(px(24.0))
                .py(px(28.0))
                .flex()
                .items_center()
                .justify_center()
                .text_size(Tokens::TEXT_SM)
                .text_color(theme.text_muted)
                .child(t.t("resources.catalog_empty").to_string()),
        );
    }

    let total = app.iso_catalog.len();
    let catalog = app.iso_catalog.clone();
    let mut list = settings_list(theme);
    for (idx, entry) in catalog.iter().enumerate() {
        list = list.child(render_catalog_row(app, entry, idx + 1 == total, theme, cx));
    }
    list
}

fn render_catalog_row(
    app: &RustQApp,
    entry: &IsoCatalogEntry,
    is_last: bool,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let icon_path = iso_os_icon_path(&entry.name, Some(&entry.id), Some(&entry.os_family), None);
    let version_label = entry
        .version
        .clone()
        .unwrap_or_else(|| t.t("resources.catalog_latest_stable").to_string());
    let arch_label = entry.architecture.label().to_string();
    let size_label = entry.expected_size_bytes.map(format_bytes_human);

    let downloaded_entry = app
        .iso_images
        .iter()
        .find(|img| img.exists && img.catalog_id.as_deref() == Some(entry.id.as_str()));
    let active_dl = app
        .iso_active_download
        .as_ref()
        .filter(|dl| dl.catalog_id == entry.id);
    let another_dl_active = app
        .iso_active_download
        .as_ref()
        .is_some_and(|dl| dl.catalog_id != entry.id);

    let right_control = if let Some(existing) = downloaded_entry {
        let existing_path = existing.path.clone();
        div()
            .flex()
            .items_center()
            .gap(Tokens::GAP_SM)
            .child(tag(
                t.t("resources.badge_downloaded").to_string(),
                TagTone::Success,
                theme,
            ))
            .child(compact_button(
                SharedString::from(format!("cat-create-vm-{}", entry.id)),
                t.t("resources.action_create_vm").to_string(),
                Some("icons/plus.svg"),
                ButtonVariant::Secondary,
                theme,
                on_app(cx, move |this, cx| {
                    this.start_create_vm_with_iso(existing_path.clone(), cx);
                }),
            ))
            .into_any_element()
    } else if let Some(dl) = active_dl {
        let cancelling = dl.cancel.load(Ordering::SeqCst);
        let (stage_text, frac) = format_iso_download_stage(&dl.stage, cancelling, t);
        div()
            .flex()
            .items_center()
            .gap(Tokens::GAP_MD)
            .child(
                div()
                    .w(px(190.0))
                    .flex()
                    .flex_col()
                    .gap(Tokens::GAP_2XS)
                    .child(progress_bar(frac, theme))
                    .child(
                        div()
                            .text_size(Tokens::TEXT_XS)
                            .text_color(theme.text_muted)
                            .truncate()
                            .child(stage_text),
                    ),
            )
            .child(compact_button(
                SharedString::from(format!("cat-cancel-{}", entry.id)),
                t.t("resources.action_cancel").to_string(),
                Some("icons/x.svg"),
                ButtonVariant::Ghost,
                theme,
                on_app(cx, |this, cx| this.cancel_iso_download(cx)),
            ))
            .into_any_element()
    } else if entry.direct_download {
        let can_download = entry.download_url.is_some() && !another_dl_active;
        let dl_id = entry.id.clone();
        div()
            .when(!can_download, |el| el.opacity(0.5))
            .child(compact_button(
                SharedString::from(format!("cat-download-{}", entry.id)),
                if entry.download_url.is_none() && app.iso_catalog_loading {
                    t.t("resources.action_resolving").to_string()
                } else {
                    t.t("resources.action_download").to_string()
                },
                Some("icons/download.svg"),
                ButtonVariant::Primary,
                theme,
                on_app(cx, move |this, cx| {
                    if can_download {
                        this.start_iso_download(dl_id.clone(), cx);
                    }
                }),
            ))
            .into_any_element()
    } else {
        let official_url = entry.official_page_url.clone();
        div()
            .flex()
            .items_center()
            .gap(Tokens::GAP_SM)
            .child(compact_button(
                SharedString::from(format!("cat-official-{}", entry.id)),
                t.t("resources.action_official_site").to_string(),
                Some("icons/globe.svg"),
                ButtonVariant::Secondary,
                theme,
                on_app(cx, move |this, cx| {
                    this.open_iso_official_page(official_url.clone(), cx);
                }),
            ))
            .child(compact_button(
                SharedString::from(format!("cat-add-local-{}", entry.id)),
                t.t("resources.action_add_iso").to_string(),
                Some("icons/plus.svg"),
                ButtonVariant::Ghost,
                theme,
                on_app(cx, |this, cx| this.add_local_iso_reference(cx)),
            ))
            .into_any_element()
    };

    div()
        .w_full()
        .px(px(16.0))
        .py(px(12.0))
        .flex()
        .items_center()
        .justify_between()
        .gap(Tokens::GAP_LG)
        .when(!is_last, |el| {
            el.border_b_1().border_color(theme.border_subtle)
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(Tokens::GAP_MD)
                .child(icon(icon_path, px(18.0), theme.text_secondary))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(Tokens::GAP_2XS)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(Tokens::GAP_SM)
                                .min_w_0()
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(Tokens::TEXT_SM)
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(theme.text_primary)
                                        .child(entry.name.clone()),
                                )
                                .child(tag(version_label, TagTone::Neutral, theme))
                                .child(tag(arch_label, TagTone::Neutral, theme))
                                .when_some(size_label, |row, sz| {
                                    row.child(
                                        div()
                                            .flex_shrink_0()
                                            .text_size(Tokens::TEXT_XS)
                                            .text_color(theme.text_muted)
                                            .child(sz),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_size(Tokens::TEXT_XS)
                                .text_color(theme.text_muted)
                                .child(entry.summary.clone()),
                        ),
                ),
        )
        .child(div().flex_shrink_0().child(right_control))
}
