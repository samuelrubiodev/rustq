use gpui::{App, Hsla, IntoElement, SharedString, Window, div, prelude::*, px, transparent_black};

use crate::components::icon;
use crate::theme::{ThemePalette, Tokens};

/// Height of the top display header bar in the independent pop-out window.
pub const DISPLAY_TOOLBAR_HEIGHT: f32 = 34.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayToolbarButtonStyle {
    /// Neutral action button (e.g., Pause, Shut down).
    Default,
    /// Highlighted primary action button (e.g., Re-embed).
    Primary,
    /// Destructive action button (e.g., Force stop).
    Danger,
}

/// Compact button used in the pop-out display window header bar.
pub fn display_toolbar_button(
    id: impl Into<SharedString>,
    icon_path: &'static str,
    label: impl Into<SharedString>,
    style: DisplayToolbarButtonStyle,
    theme: &ThemePalette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let (bg, border, hover_bg, fg, hover_fg): (Hsla, Hsla, Hsla, Hsla, Hsla) = match style {
        DisplayToolbarButtonStyle::Default => (
            transparent_black(),
            transparent_black(),
            theme.surface_hover,
            theme.text_secondary,
            theme.text_primary,
        ),
        DisplayToolbarButtonStyle::Primary => (
            theme.accent,
            theme.accent,
            theme.accent_hover,
            theme.text_on_accent,
            theme.text_on_accent,
        ),
        DisplayToolbarButtonStyle::Danger => (
            theme.danger_subtle,
            theme.danger.opacity(0.45),
            theme.danger_subtle,
            theme.danger,
            theme.danger,
        ),
    };

    div()
        .id(id.into())
        .px(px(8.0))
        .py(px(4.0))
        .rounded(Tokens::RADIUS_SM)
        .bg(bg)
        .border_1()
        .border_color(border)
        .flex()
        .items_center()
        .gap(Tokens::GAP_XS)
        .flex_shrink_0()
        .text_size(Tokens::TEXT_XS)
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(fg)
        .cursor_pointer()
        .whitespace_nowrap()
        .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
        .child(icon(icon_path, px(13.0), fg))
        .child(label.into())
        .on_click(move |_, window, cx| on_click(window, cx))
}

/// Top header bar shell used by the independent pop-out display window.
pub fn render_display_toolbar(
    left: impl IntoElement,
    right: impl IntoElement,
    theme: &ThemePalette,
) -> impl IntoElement {
    div()
        .h(px(DISPLAY_TOOLBAR_HEIGHT))
        .w_full()
        .flex_shrink_0()
        .px(px(10.0))
        .bg(theme.surface)
        .border_b_1()
        .border_color(theme.border)
        .flex()
        .items_center()
        .justify_between()
        .gap(Tokens::GAP_SM)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(Tokens::GAP_SM)
                .child(left),
        )
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(Tokens::GAP_XS)
                .child(right),
        )
}
