use gpui::{App, Div, Hsla, IntoElement, SharedString, Window, div, prelude::*, px};

use super::icon;
use crate::theme::{ThemePalette, Tokens};

/// Standard full-width page root container without a max-width cap.
pub fn page_shell() -> Div {
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(Tokens::GAP_LG)
        .px(Tokens::PAGE_PAD_X)
        .py(Tokens::PAGE_PAD_Y)
}

pub fn page_header(
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
    theme: &ThemePalette,
) -> Div {
    div()
        .min_h(Tokens::HEADER_MIN_HEIGHT)
        .flex()
        .flex_col()
        .justify_center()
        .gap(Tokens::GAP_XS)
        .child(
            div()
                .text_size(Tokens::TEXT_LG)
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .child(title.into()),
        )
        .child(
            div()
                .text_size(Tokens::TEXT_SM)
                .text_color(theme.text_muted)
                .child(subtitle.into()),
        )
}

/// Standard page header row with `page_header` on the left and actions on the right.
pub fn page_header_bar(
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
    actions: impl IntoElement,
    theme: &ThemePalette,
) -> Div {
    div()
        .w_full()
        .min_w_0()
        .flex()
        .items_center()
        .justify_between()
        .gap(Tokens::GAP_LG)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(page_header(title, subtitle, theme)),
        )
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(Tokens::GAP_SM)
                .child(actions),
        )
}

/// Uppercase section kicker label (11px semibold muted) above a `settings_list`.
pub fn section_kicker(label: impl Into<SharedString>, theme: &ThemePalette) -> Div {
    div()
        .text_size(Tokens::TEXT_XS)
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(theme.text_muted)
        .child(label.into())
}

pub fn inspector_section_header(
    label: impl Into<SharedString>,
    theme: &ThemePalette,
) -> impl IntoElement {
    div()
        .text_size(Tokens::TEXT_XS)
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(theme.text_secondary)
        .pb(px(6.0))
        .child(label.into())
}

pub fn inspector_row(
    label: impl Into<SharedString>,
    value: impl Into<SharedString>,
    value_color: Option<Hsla>,
    theme: &ThemePalette,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(Tokens::GAP_MD)
        .py(px(7.0))
        .border_b_1()
        .border_color(theme.border_subtle)
        .child(
            div()
                .text_size(Tokens::TEXT_XS)
                .text_color(theme.text_muted)
                .flex_shrink_0()
                .child(label.into()),
        )
        .child(
            div()
                .text_size(Tokens::TEXT_XS)
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(value_color.unwrap_or(theme.text_primary))
                .min_w_0()
                .truncate()
                .child(value.into()),
        )
}

pub fn key_value_row(
    label: impl Into<SharedString>,
    value: impl Into<SharedString>,
    theme: &ThemePalette,
) -> impl IntoElement {
    inspector_row(label, value, None, theme)
}

pub fn command_preview_row(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    action_label: impl Into<SharedString>,
    theme: &ThemePalette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let hover_bg = theme.surface_hover;
    div()
        .id(id.into())
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .gap(Tokens::GAP_MD)
        .px(px(12.0))
        .py(px(9.0))
        .rounded(Tokens::RADIUS_MD)
        .bg(theme.sidebar_bg)
        .border_1()
        .border_color(theme.border)
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .child(
            div()
                .flex()
                .items_center()
                .gap(Tokens::GAP_SM)
                .child(icon("icons/terminal.svg", px(14.0), theme.text_secondary))
                .child(
                    div()
                        .text_size(Tokens::TEXT_SM)
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.text_primary)
                        .child(label.into()),
                ),
        )
        .child(
            div()
                .text_size(Tokens::TEXT_XS)
                .text_color(theme.text_muted)
                .child(action_label.into()),
        )
        .on_click(move |_, window, cx| on_click(window, cx))
}

pub fn setting_row(
    label: impl Into<SharedString>,
    description: impl Into<SharedString>,
    control: impl IntoElement,
    theme: &ThemePalette,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(Tokens::GAP_XL)
        .py(px(12.0))
        .border_b_1()
        .border_color(theme.border_subtle)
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
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.text_primary)
                        .child(label.into()),
                )
                .child(
                    div()
                        .text_size(Tokens::TEXT_XS)
                        .text_color(theme.text_muted)
                        .child(description.into()),
                ),
        )
        .child(div().flex_shrink_0().child(control))
}

/// Unified settings/property list container (`bg: sidebar_bg`, `1px border`, `10px radius`, zero nested cards).
pub fn settings_list(theme: &ThemePalette) -> Div {
    div()
        .w_full()
        .bg(theme.sidebar_bg)
        .border_1()
        .border_color(theme.border)
        .rounded(Tokens::RADIUS_LG)
        .flex()
        .flex_col()
}

/// Standard horizontal row inside a `settings_list` with `border_subtle` separator.
pub fn settings_row(
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    right_control: impl IntoElement,
    is_last: bool,
    theme: &ThemePalette,
) -> impl IntoElement {
    let desc: SharedString = description.into();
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
                .flex_col()
                .gap(Tokens::GAP_2XS)
                .child(
                    div()
                        .text_size(Tokens::TEXT_SM)
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.text_primary)
                        .min_w_0()
                        .truncate()
                        .child(title.into()),
                )
                .when(!desc.is_empty(), |el| {
                    el.child(
                        div()
                            .text_size(Tokens::TEXT_XS)
                            .text_color(theme.text_muted)
                            .min_w_0()
                            .child(desc),
                    )
                }),
        )
        .child(div().flex_shrink_0().child(right_control))
}

/// Vertical row inside a `settings_list` (e.g., sliders, extra args + chips, or inline dropdowns).
pub fn settings_row_vertical(
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    header_right: Option<gpui::AnyElement>,
    body: impl IntoElement,
    is_last: bool,
    theme: &ThemePalette,
) -> impl IntoElement {
    let desc: SharedString = description.into();
    div()
        .w_full()
        .px(px(16.0))
        .py(px(12.0))
        .flex()
        .flex_col()
        .gap(Tokens::GAP_SM)
        .when(!is_last, |el| {
            el.border_b_1().border_color(theme.border_subtle)
        })
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .gap(Tokens::GAP_MD)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(Tokens::GAP_2XS)
                        .child(
                            div()
                                .text_size(Tokens::TEXT_SM)
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.text_primary)
                                .min_w_0()
                                .truncate()
                                .child(title.into()),
                        )
                        .when(!desc.is_empty(), |el| {
                            el.child(
                                div()
                                    .text_size(Tokens::TEXT_XS)
                                    .text_color(theme.text_muted)
                                    .min_w_0()
                                    .child(desc),
                            )
                        }),
                )
                .when_some(header_right, |el, right| {
                    el.child(div().flex_shrink_0().child(right))
                }),
        )
        .child(body)
}

/// Collapsible disclosure/accordion row inside a `settings_list`.
#[allow(clippy::too_many_arguments)]
pub fn disclosure_row(
    id: impl Into<SharedString>,
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
    is_open: bool,
    is_last: bool,
    theme: &ThemePalette,
    on_toggle: impl Fn(&mut Window, &mut App) + 'static,
    content: impl IntoElement,
) -> impl IntoElement {
    let sub: SharedString = subtitle.into();
    let hover_bg = theme.surface_hover;
    let chevron = if is_open {
        "icons/chevron-down.svg"
    } else {
        "icons/chevron-right.svg"
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .when(!is_last, |el| {
            el.border_b_1().border_color(theme.border_subtle)
        })
        .child(
            div()
                .id(id.into())
                .w_full()
                .px(px(16.0))
                .py(px(12.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(Tokens::GAP_MD)
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(Tokens::GAP_2XS)
                        .child(
                            div()
                                .text_size(Tokens::TEXT_SM)
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.text_primary)
                                .min_w_0()
                                .truncate()
                                .child(title.into()),
                        )
                        .when(!sub.is_empty(), |el| {
                            el.child(
                                div()
                                    .text_size(Tokens::TEXT_XS)
                                    .text_color(theme.text_muted)
                                    .min_w_0()
                                    .truncate()
                                    .child(sub),
                            )
                        }),
                )
                .child(icon(chevron, px(14.0), theme.text_muted))
                .on_click(move |_, window, cx| on_toggle(window, cx)),
        )
        .when(is_open, |el| {
            el.child(
                div()
                    .w_full()
                    .bg(theme.control_bg)
                    .border_t_1()
                    .border_color(theme.border_subtle)
                    .px(px(16.0))
                    .py(px(12.0))
                    .child(content),
            )
        })
}

/// Subtle inset drawer (`bg: control_bg`, top hairline border) for inline creation/edit forms.
pub fn inline_drawer(theme: &ThemePalette) -> Div {
    div()
        .w_full()
        .bg(theme.control_bg)
        .border_t_1()
        .border_color(theme.border_subtle)
        .px(px(16.0))
        .py(px(12.0))
        .flex()
        .flex_col()
        .gap(Tokens::GAP_MD)
}
