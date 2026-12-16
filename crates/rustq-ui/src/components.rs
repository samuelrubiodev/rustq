use gpui::{
    App, Div, Hsla, IntoElement, Pixels, SharedString, Window, div, prelude::*, px, relative, svg,
};

use crate::theme::{ThemePalette, Tokens};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    Accent,
    Success,
    Warning,
    Danger,
    Info,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonVariant {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

pub fn icon(path: &'static str, size: Pixels, color: Hsla) -> impl IntoElement {
    svg()
        .path(path)
        .size(size)
        .text_color(color)
        .flex_shrink_0()
}

pub fn tone_colors(tone: Tone, theme: &ThemePalette) -> (Hsla, Hsla) {
    match tone {
        Tone::Neutral => (theme.text_secondary, theme.surface_hover),
        Tone::Accent => (theme.accent, theme.accent_subtle),
        Tone::Success => (theme.success, theme.success_subtle),
        Tone::Warning => (theme.warning, theme.warning_subtle),
        Tone::Danger => (theme.danger, theme.danger_subtle),
        Tone::Info => (theme.info, theme.info_subtle),
    }
}

pub fn badge(label: impl Into<SharedString>, tone: Tone, theme: &ThemePalette) -> impl IntoElement {
    let (fg, bg) = tone_colors(tone, theme);
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .px(px(9.0))
        .py(px(3.0))
        .rounded(px(999.0))
        .bg(bg)
        .text_color(fg)
        .text_xs()
        .font_weight(gpui::FontWeight::MEDIUM)
        .child(div().size(px(6.0)).rounded(px(999.0)).bg(fg))
        .child(label.into())
}

pub fn card(theme: &ThemePalette) -> Div {
    div()
        .bg(theme.surface)
        .border_1()
        .border_color(theme.border)
        .rounded(Tokens::RADIUS_LG)
}

pub fn progress_bar(fraction: Option<f32>, theme: &ThemePalette) -> impl IntoElement {
    let fill = fraction.map(|f| f.clamp(0.04, 1.0)).unwrap_or(0.35);
    div()
        .w_full()
        .h(px(6.0))
        .rounded(px(999.0))
        .bg(theme.control_bg)
        .border_1()
        .border_color(theme.border_subtle)
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .w(relative(fill))
                .rounded(px(999.0))
                .bg(theme.accent),
        )
}

pub fn button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    icon_path: Option<&'static str>,
    variant: ButtonVariant,
    theme: &ThemePalette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let (bg, hover_bg, fg, border) = match variant {
        ButtonVariant::Primary => (
            theme.accent,
            theme.accent_hover,
            theme.text_on_accent,
            theme.accent,
        ),
        ButtonVariant::Secondary => (
            theme.surface_elevated,
            theme.surface_hover,
            theme.text_primary,
            theme.border,
        ),
        ButtonVariant::Ghost => (
            gpui::transparent_black(),
            theme.surface_hover,
            theme.text_secondary,
            gpui::transparent_black(),
        ),
        ButtonVariant::Danger => (
            theme.danger_subtle,
            theme.danger.opacity(0.24),
            theme.danger,
            theme.danger.opacity(0.4),
        ),
    };

    div()
        .id(id.into())
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .px(px(14.0))
        .py(px(8.0))
        .rounded(Tokens::RADIUS_SM)
        .bg(bg)
        .border_1()
        .border_color(border)
        .text_sm()
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(fg)
        .cursor_pointer()
        .hover(move |style| style.bg(hover_bg))
        .active(|style| style.opacity(0.88))
        .when_some(icon_path, |this, path| this.child(icon(path, px(15.0), fg)))
        .child(label.into())
        .on_click(move |_, window, cx| on_click(window, cx))
}

pub fn segmented_option(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    selected: bool,
    theme: &ThemePalette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let bg = if selected {
        theme.accent_subtle
    } else {
        theme.control_bg
    };
    let border = if selected {
        theme.accent_border
    } else {
        theme.border
    };
    let fg = if selected {
        theme.accent
    } else {
        theme.text_secondary
    };
    let hover_bg = if selected {
        theme.accent_subtle
    } else {
        theme.surface_hover
    };

    div()
        .id(id.into())
        .px(px(12.0))
        .py(px(6.0))
        .rounded(Tokens::RADIUS_SM)
        .bg(bg)
        .border_1()
        .border_color(border)
        .text_xs()
        .font_weight(if selected {
            gpui::FontWeight::SEMIBOLD
        } else {
            gpui::FontWeight::MEDIUM
        })
        .text_color(fg)
        .cursor_pointer()
        .hover(move |style| style.bg(hover_bg))
        .child(label.into())
        .on_click(move |_, window, cx| on_click(window, cx))
}

pub fn banner(
    message: impl Into<SharedString>,
    tone: Tone,
    icon_path: &'static str,
    theme: &ThemePalette,
) -> impl IntoElement {
    let (fg, bg) = tone_colors(tone, theme);
    div()
        .flex()
        .items_center()
        .gap(px(10.0))
        .px(px(14.0))
        .py(px(11.0))
        .rounded(Tokens::RADIUS_MD)
        .bg(bg)
        .border_1()
        .border_color(fg.opacity(0.32))
        .child(icon(icon_path, px(16.0), fg))
        .child(
            div()
                .flex_1()
                .text_sm()
                .text_color(theme.text_primary)
                .child(message.into()),
        )
}

pub fn page_header(
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
    theme: &ThemePalette,
) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(
            div()
                .text_xl()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .child(title.into()),
        )
        .child(
            div()
                .text_sm()
                .text_color(theme.text_secondary)
                .child(subtitle.into()),
        )
}

pub fn metric_card(
    label: impl Into<SharedString>,
    value: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    icon_path: &'static str,
    tone: Tone,
    theme: &ThemePalette,
) -> impl IntoElement {
    let (fg, bg) = tone_colors(tone, theme);
    card(theme)
        .flex()
        .flex_col()
        .gap(px(10.0))
        .p(px(16.0))
        .flex_1()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.text_muted)
                        .child(label.into()),
                )
                .child(
                    div()
                        .size(px(28.0))
                        .rounded(Tokens::RADIUS_SM)
                        .bg(bg)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(icon_path, px(14.0), fg)),
                ),
        )
        .child(
            div()
                .text_base()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .child(value.into()),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme.text_secondary)
                .child(detail.into()),
        )
}

pub fn key_value_row(
    label: impl Into<SharedString>,
    value: impl Into<SharedString>,
    theme: &ThemePalette,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.0))
        .py(px(10.0))
        .border_b_1()
        .border_color(theme.border_subtle)
        .child(
            div()
                .text_xs()
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(theme.text_muted)
                .child(label.into()),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme.text_primary)
                .child(value.into()),
        )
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
        .gap(px(24.0))
        .py(px(14.0))
        .border_b_1()
        .border_color(theme.border_subtle)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .flex_1()
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.text_primary)
                        .child(label.into()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_secondary)
                        .child(description.into()),
                ),
        )
        .child(div().flex_shrink_0().child(control))
}
