use gpui::{App, Div, IntoElement, SharedString, Window, div, prelude::*, px};

use super::{SimpleTooltip, icon};
use crate::theme::{ThemePalette, Tokens};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonVariant {
    Primary,
    Secondary,
    Ghost,
    Danger,
    DangerGhost,
    SoftAccent,
}

pub fn button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    icon_path: Option<&'static str>,
    variant: ButtonVariant,
    theme: &ThemePalette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let (bg, hover_bg, fg, border, shadow) = match variant {
        ButtonVariant::Primary => (
            theme.accent,
            theme.accent_hover,
            theme.text_on_accent,
            theme.accent,
            Vec::new(),
        ),
        ButtonVariant::Secondary => (
            theme.surface,
            theme.surface_hover,
            theme.text_primary,
            theme.border,
            theme.shadow_elevated(),
        ),
        ButtonVariant::Ghost => (
            gpui::transparent_black(),
            theme.surface_hover,
            theme.text_secondary,
            gpui::transparent_black(),
            Vec::new(),
        ),
        ButtonVariant::Danger => (
            theme.surface,
            theme.danger_subtle,
            theme.text_primary,
            theme.border,
            Vec::new(),
        ),
        ButtonVariant::DangerGhost => (
            gpui::transparent_black(),
            theme.danger_subtle,
            theme.danger,
            gpui::transparent_black(),
            Vec::new(),
        ),
        ButtonVariant::SoftAccent => (
            theme.accent_subtle,
            theme.accent_subtle.opacity(0.85),
            theme.accent,
            theme.accent_border,
            Vec::new(),
        ),
    };
    let icon_color = match variant {
        ButtonVariant::Danger | ButtonVariant::DangerGhost => theme.danger,
        _ => fg,
    };

    div()
        .id(id.into())
        .h(px(34.0))
        .flex()
        .items_center()
        .justify_center()
        .gap(Tokens::GAP_SM)
        .px(px(13.0))
        .rounded(Tokens::RADIUS_MD)
        .bg(bg)
        .border_1()
        .border_color(border)
        .when(!shadow.is_empty(), |el| el.shadow(shadow))
        .text_size(Tokens::TEXT_SM)
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(fg)
        .cursor_pointer()
        .hover(move |style| style.bg(hover_bg))
        .active(|style| style.opacity(0.88))
        .when_some(icon_path, |this, path| {
            this.child(icon(path, px(13.5), icon_color))
        })
        .child(label.into())
        .on_click(move |_, window, cx| on_click(window, cx))
}

/// Compact 28px button for secondary actions, toolbar controls, inline drawers, and table rows.
pub fn compact_button(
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
            theme.surface,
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
            theme.surface,
            theme.danger_subtle,
            theme.text_primary,
            theme.border,
        ),
        ButtonVariant::DangerGhost => (
            gpui::transparent_black(),
            theme.danger_subtle,
            theme.danger,
            gpui::transparent_black(),
        ),
        ButtonVariant::SoftAccent => (
            theme.accent_subtle,
            theme.accent_subtle.opacity(0.85),
            theme.accent,
            theme.accent_border,
        ),
    };
    let icon_color = match variant {
        ButtonVariant::Danger | ButtonVariant::DangerGhost => theme.danger,
        _ => fg,
    };

    div()
        .id(id.into())
        .h(px(28.0))
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .gap(Tokens::GAP_XS)
        .px(px(10.0))
        .rounded(Tokens::RADIUS_SM)
        .bg(bg)
        .border_1()
        .border_color(border)
        .text_size(Tokens::TEXT_SM)
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(fg)
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .active(|s| s.opacity(0.88))
        .when_some(icon_path, |this, path| {
            this.child(icon(path, px(12.5), icon_color))
        })
        .child(label.into())
        .on_click(move |_, window, cx| on_click(window, cx))
}

/// 32x32 ghost header icon button with optional terracotta notification count badge and tooltip.
pub fn icon_button(
    id: impl Into<SharedString>,
    icon_path: &'static str,
    tooltip_text: impl Into<SharedString>,
    badge_count: Option<usize>,
    theme: &ThemePalette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let hover_bg = theme.surface_hover;
    let hover_border = theme.border;
    let hover_fg = theme.text_primary;
    let accent = theme.accent;
    let text_on_accent = theme.text_on_accent;
    let tooltip_text: SharedString = tooltip_text.into();
    let tooltip_bg = theme.surface_elevated;
    let tooltip_border = theme.border;
    let tooltip_fg = theme.text_primary;

    div()
        .id(id.into())
        .relative()
        .size(px(32.0))
        .rounded(Tokens::RADIUS_MD)
        .border_1()
        .border_color(gpui::transparent_black())
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |s| {
            s.bg(hover_bg)
                .border_color(hover_border)
                .text_color(hover_fg)
        })
        .tooltip(move |_, cx| {
            let text = tooltip_text.clone();
            cx.new(move |_| SimpleTooltip::new(text, tooltip_bg, tooltip_border, tooltip_fg))
                .into()
        })
        .child(icon(icon_path, px(15.0), theme.text_secondary))
        .when_some(badge_count.filter(|&c| c > 0), |el, count| {
            el.child(
                div()
                    .absolute()
                    .top(px(2.0))
                    .right(px(2.0))
                    .min_w(px(13.0))
                    .h(px(13.0))
                    .px(px(3.0))
                    .rounded(Tokens::RADIUS_PILL)
                    .bg(accent)
                    .text_color(text_on_accent)
                    .text_size(Tokens::TEXT_XS)
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(count.to_string()),
            )
        })
        .on_click(move |_, window, cx| on_click(window, cx))
}

/// Square 28x28 secondary icon button (e.g., refresh buttons in Storage / Snapshots).
pub fn compact_icon_button(
    id: impl Into<SharedString>,
    icon_path: &'static str,
    theme: &ThemePalette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let hover_bg = theme.surface_hover;
    div()
        .id(id.into())
        .size(px(28.0))
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .rounded(Tokens::RADIUS_SM)
        .bg(theme.surface)
        .border_1()
        .border_color(theme.border)
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .active(|s| s.opacity(0.88))
        .child(icon(icon_path, px(13.0), theme.text_secondary))
        .on_click(move |_, window, cx| on_click(window, cx))
}

/// Shared segmented tab bar container for top-level view and VM tabs.
pub fn tab_bar(theme: &ThemePalette) -> Div {
    div()
        .flex()
        .items_center()
        .gap(Tokens::GAP_XS)
        .p(px(3.0))
        .rounded(Tokens::RADIUS_MD)
        .bg(theme.control_bg)
        .border_1()
        .border_color(theme.border)
}

pub fn segmented_option(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    selected: bool,
    theme: &ThemePalette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let bg = if selected {
        theme.surface_elevated
    } else {
        gpui::transparent_black()
    };
    let border = if selected {
        theme.border
    } else {
        gpui::transparent_black()
    };
    let fg = if selected {
        theme.text_primary
    } else {
        theme.text_secondary
    };
    let hover_bg = if selected {
        theme.surface_elevated
    } else {
        theme.surface_hover
    };
    let shadow = if selected {
        theme.shadow_elevated()
    } else {
        Vec::new()
    };

    div()
        .id(id.into())
        .px(px(13.0))
        .py(px(6.0))
        .rounded(Tokens::RADIUS_SM)
        .bg(bg)
        .border_1()
        .border_color(border)
        .when(!shadow.is_empty(), |el| el.shadow(shadow))
        .text_size(Tokens::TEXT_SM)
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(fg)
        .cursor_pointer()
        .hover(move |style| style.bg(hover_bg))
        .child(label.into())
        .on_click(move |_, window, cx| on_click(window, cx))
}

/// Compact inline segmented control container (`NAT | Aislada`, `Auto | Off | On`, `Todos | Avisos | Sistema`).
pub fn seg_inline(theme: &ThemePalette) -> Div {
    div()
        .p(px(2.0))
        .rounded(Tokens::RADIUS_MD)
        .bg(theme.control_bg)
        .border_1()
        .border_color(theme.border_subtle)
        .flex()
        .items_center()
        .flex_shrink_0()
        .gap(Tokens::GAP_2XS)
}

/// Option inside a `seg_inline` segmented control.
pub fn seg_inline_option(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    selected: bool,
    theme: &ThemePalette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let bg = if selected {
        theme.surface_active
    } else {
        gpui::transparent_black()
    };
    let border = if selected {
        theme.border
    } else {
        gpui::transparent_black()
    };
    let fg = if selected {
        theme.text_primary
    } else {
        theme.text_muted
    };
    let hover_bg = if selected {
        theme.surface_active
    } else {
        theme.surface_hover
    };
    let hover_fg = theme.text_primary;

    div()
        .id(id.into())
        .h(px(24.0))
        .px(px(10.0))
        .rounded(Tokens::RADIUS_SM)
        .bg(bg)
        .border_1()
        .border_color(border)
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .text_size(Tokens::TEXT_XS)
        .font_weight(if selected {
            gpui::FontWeight::MEDIUM
        } else {
            gpui::FontWeight::NORMAL
        })
        .text_color(fg)
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
        .child(label.into())
        .on_click(move |_, window, cx| on_click(window, cx))
}
