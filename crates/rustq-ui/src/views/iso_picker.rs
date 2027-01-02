use std::path::Path;

use gpui::{Context, IntoElement, MouseButton, SharedString, div, prelude::*, px};
use rustq_compat::DetectedIsoOs;

use crate::app::RustQApp;
use crate::components::{icon, inline_drawer};
use crate::theme::{ThemePalette, Tokens};

/// Target form affected when choosing an ISO from the reusable in-place picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IsoPickerTarget {
    CreateVm,
    EditVm,
}

/// Formats a byte count using concise decimal-friendly MiB/GiB units.
pub fn format_bytes_human(bytes: u64) -> String {
    const MIB: f64 = 1024.0 * 1024.0;
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    if bytes == 0 {
        "—".to_string()
    } else if bytes as f64 >= GIB {
        format!("{:.2} GB", bytes as f64 / GIB)
    } else if bytes as f64 >= MIB {
        format!("{:.0} MB", bytes as f64 / MIB)
    } else {
        format!("{} KB", (bytes / 1024).max(1))
    }
}

/// Resolves the most appropriate embedded OS SVG icon for an ISO image or catalog entry.
pub fn iso_os_icon_path(
    name: &str,
    catalog_id: Option<&str>,
    os_family: Option<&str>,
    detected: Option<&DetectedIsoOs>,
) -> &'static str {
    if let Some(det) = detected {
        match det {
            DetectedIsoOs::Windows11 { .. }
            | DetectedIsoOs::Windows10 { .. }
            | DetectedIsoOs::WindowsUnknown => return "icons/os-windows.svg",
            DetectedIsoOs::Bsd => return "icons/os-bsd.svg",
            DetectedIsoOs::Linux => {
                let hint = [catalog_id.unwrap_or(""), os_family.unwrap_or(""), name]
                    .join(" ")
                    .to_ascii_lowercase();
                if hint.contains("ubuntu") {
                    return "icons/os-ubuntu.svg";
                }
                return "icons/os-linux.svg";
            }
            DetectedIsoOs::Unknown => {}
        }
    }

    let hint = [catalog_id.unwrap_or(""), os_family.unwrap_or(""), name]
        .join(" ")
        .to_ascii_lowercase();

    if hint.contains("windows") || hint.contains("win11") || hint.contains("win10") {
        "icons/os-windows.svg"
    } else if hint.contains("ubuntu") {
        "icons/os-ubuntu.svg"
    } else if hint.contains("bsd") {
        "icons/os-bsd.svg"
    } else if hint.contains("linux")
        || hint.contains("debian")
        || hint.contains("fedora")
        || hint.contains("arch")
        || hint.contains("alpine")
        || hint.contains("mint")
        || hint.contains("opensuse")
    {
        "icons/os-linux.svg"
    } else {
        "icons/disc.svg"
    }
}

fn render_iso_picker_menu(
    id_prefix: &'static str,
    app: &RustQApp,
    selected_path: Option<&Path>,
    target: IsoPickerTarget,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let available: Vec<_> = app.iso_images.iter().filter(|e| e.exists).collect();
    let hover_bg = theme.surface_hover;
    let selected_bg = theme.accent_subtle;

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(Tokens::GAP_XS)
        .child(if available.is_empty() {
            div()
                .px(px(10.0))
                .py(px(8.0))
                .text_size(Tokens::TEXT_XS)
                .text_color(theme.text_muted)
                .child(t.t("resources.picker_empty").to_string())
                .into_any_element()
        } else {
            div()
                .id(SharedString::from(format!("{id_prefix}-list")))
                .max_h(px(220.0))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(Tokens::GAP_2XS)
                .children(available.into_iter().map(|entry| {
                    let is_selected = selected_path.is_some_and(|p| p == entry.path.as_path());
                    let detected = app
                        .cached_iso_facts(&entry.path)
                        .map(|facts| &facts.detected_os);
                    let icon_path =
                        iso_os_icon_path(&entry.name, entry.catalog_id.as_deref(), None, detected);
                    let size_label = format_bytes_human(entry.size_bytes);
                    let row_bg = if is_selected {
                        selected_bg
                    } else {
                        gpui::transparent_black()
                    };
                    let row_hover = if is_selected { selected_bg } else { hover_bg };
                    let name_color = if is_selected {
                        theme.accent
                    } else {
                        theme.text_primary
                    };
                    let path_clone = entry.path.clone();

                    div()
                        .id(SharedString::from(format!("{id_prefix}-item-{}", entry.id)))
                        .w_full()
                        .px(px(10.0))
                        .py(px(7.0))
                        .rounded(Tokens::RADIUS_SM)
                        .bg(row_bg)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(Tokens::GAP_SM)
                        .cursor_pointer()
                        .hover(move |s| s.bg(row_hover))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .items_center()
                                .gap(Tokens::GAP_SM)
                                .child(icon(icon_path, px(14.0), name_color))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(Tokens::TEXT_SM)
                                        .font_weight(if is_selected {
                                            gpui::FontWeight::SEMIBOLD
                                        } else {
                                            gpui::FontWeight::NORMAL
                                        })
                                        .text_color(name_color)
                                        .child(entry.name.clone()),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap(Tokens::GAP_SM)
                                .child(
                                    div()
                                        .text_size(Tokens::TEXT_XS)
                                        .text_color(theme.text_muted)
                                        .child(size_label),
                                )
                                .when(is_selected, |el| {
                                    el.child(icon("icons/check.svg", px(12.0), theme.accent))
                                }),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| match target {
                            IsoPickerTarget::CreateVm => {
                                this.apply_selected_iso_for_create(path_clone.clone(), cx);
                            }
                            IsoPickerTarget::EditVm => {
                                this.apply_selected_iso_for_edit(path_clone.clone(), cx);
                            }
                        }))
                }))
                .into_any_element()
        })
        // Hairline separator
        .child(div().h(px(1.0)).my(px(2.0)).bg(theme.border_subtle))
        // Fixed action 1: Browse local filesystem
        .child(
            div()
                .id(SharedString::from(format!("{id_prefix}-browse")))
                .w_full()
                .px(px(10.0))
                .py(px(7.0))
                .rounded(Tokens::RADIUS_SM)
                .flex()
                .items_center()
                .gap(Tokens::GAP_SM)
                .text_size(Tokens::TEXT_SM)
                .text_color(theme.text_primary)
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .child(icon("icons/folder.svg", px(13.5), theme.text_secondary))
                .child(t.t("resources.picker_browse_local").to_string())
                .on_click(cx.listener(move |this, _, _, cx| match target {
                    IsoPickerTarget::CreateVm => {
                        this.create_iso_picker_open = false;
                        this.pick_iso_file(cx);
                    }
                    IsoPickerTarget::EditVm => {
                        this.edit_iso_picker_open = false;
                        this.pick_edit_iso_file(cx);
                    }
                })),
        )
        // Fixed action 2: Open Resources catalog
        .child(
            div()
                .id(SharedString::from(format!("{id_prefix}-catalog")))
                .w_full()
                .px(px(10.0))
                .py(px(7.0))
                .rounded(Tokens::RADIUS_SM)
                .flex()
                .items_center()
                .gap(Tokens::GAP_SM)
                .text_size(Tokens::TEXT_SM)
                .text_color(theme.accent)
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .child(icon("icons/download.svg", px(13.5), theme.accent))
                .child(t.t("resources.picker_download_catalog").to_string())
                .on_click(cx.listener(|this, _, _, cx| {
                    this.open_iso_catalog_in_resources(cx);
                })),
        )
}

/// Inline expandable ISO picker used inside `settings_list` rows (Create VM and Advanced Summary).
pub fn render_iso_picker_drawer(
    id_prefix: &'static str,
    app: &RustQApp,
    selected_path: Option<&Path>,
    target: IsoPickerTarget,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    inline_drawer(theme)
        .py(px(8.0))
        .px(px(12.0))
        .border_b_1()
        .border_color(theme.border_subtle)
        .child(render_iso_picker_menu(
            id_prefix,
            app,
            selected_path,
            target,
            theme,
            cx,
        ))
}

/// Floating popover ISO picker anchored under the Simple Mode header ISO button.
pub fn render_iso_picker_floating(
    id_prefix: &'static str,
    app: &RustQApp,
    selected_path: Option<&Path>,
    target: IsoPickerTarget,
    theme: &ThemePalette,
    cx: &mut Context<RustQApp>,
) -> impl IntoElement {
    let t = &app.translator;
    let hover_bg = theme.surface_hover;

    div()
        .id(SharedString::from(format!("{id_prefix}-floating")))
        .absolute()
        .top(px(56.0))
        .right(px(120.0))
        .w(px(340.0))
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .rounded(Tokens::RADIUS_LG)
        .bg(theme.surface_elevated)
        .border_1()
        .border_color(theme.border_strong)
        .shadow(theme.shadow_popover())
        .px(px(10.0))
        .py(px(10.0))
        .flex()
        .flex_col()
        .gap(Tokens::GAP_SM)
        .child(
            div()
                .px(px(6.0))
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(Tokens::TEXT_SM)
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child(t.t("resources.picker_title").to_string()),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("{id_prefix}-close")))
                        .size(px(22.0))
                        .rounded(Tokens::RADIUS_SM)
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover_bg))
                        .child(icon("icons/x.svg", px(12.0), theme.text_muted))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.edit_iso_picker_open = false;
                            this.create_iso_picker_open = false;
                            cx.notify();
                        })),
                ),
        )
        .child(render_iso_picker_menu(
            id_prefix,
            app,
            selected_path,
            target,
            theme,
            cx,
        ))
}
