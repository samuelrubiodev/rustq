use gpui::{
    App, Div, Hsla, IntoElement, MouseButton, SharedString, Window, div, prelude::*, px,
    transparent_black,
};

use crate::components::icon;
use crate::theme::{ThemePalette, Tokens};

/// Height of the top display header bar in the independent pop-out window.
pub const DISPLAY_TOOLBAR_HEIGHT: f32 = 34.0;

/// Type-erased click handler for popover rows.
pub type PopoverClickHandler = Box<dyn Fn(&mut Window, &mut App) + 'static>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayToolbarButtonStyle {
    /// Neutral action button (e.g., Pause, Shut down, Controls).
    Default,
    /// Active button state with soft accent highlight (e.g., Controls menu open).
    Active,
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
        DisplayToolbarButtonStyle::Active => (
            theme.accent_subtle,
            theme.accent_border,
            theme.accent_subtle.opacity(0.85),
            theme.accent,
            theme.accent,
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
        .gap(px(5.0))
        .flex_shrink_0()
        .text_size(px(11.5))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(fg)
        .cursor_pointer()
        .whitespace_nowrap()
        .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
        .child(icon(icon_path, px(13.0), fg))
        .child(label.into())
        .on_click(move |_, window, cx| on_click(window, cx))
}

/// Compact trigger button for the pop-out `Controls` popover with an optional active dot.
pub fn display_controls_trigger(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    open: bool,
    has_active_feature: bool,
    theme: &ThemePalette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let (bg, border, hover_bg, fg, hover_fg): (Hsla, Hsla, Hsla, Hsla, Hsla) = if open {
        (
            theme.accent_subtle,
            theme.accent_border,
            theme.accent_subtle.opacity(0.85),
            theme.accent,
            theme.accent,
        )
    } else {
        (
            transparent_black(),
            transparent_black(),
            theme.surface_hover,
            theme.text_secondary,
            theme.text_primary,
        )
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
        .gap(px(5.0))
        .flex_shrink_0()
        .text_size(px(11.5))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(fg)
        .cursor_pointer()
        .whitespace_nowrap()
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
        .child(icon("icons/sliders.svg", px(13.0), fg))
        .child(label.into())
        .when(has_active_feature, |el| {
            el.child(
                div()
                    .size(px(5.0))
                    .rounded(Tokens::RADIUS_PILL)
                    .bg(theme.accent)
                    .flex_shrink_0(),
            )
        })
        .child(icon("icons/chevron-down.svg", px(11.0), fg.opacity(0.75)))
        .on_click(move |_, window, cx| on_click(window, cx))
}

/// Thin 1 px vertical separator between header bar button groups.
pub fn display_toolbar_divider(theme: &ThemePalette) -> impl IntoElement {
    div()
        .w(px(1.0))
        .h(px(16.0))
        .mx(px(2.0))
        .bg(theme.border)
        .flex_shrink_0()
}

/// A single row inside the scalable `Controls` popover.
/// Future features (Audio, Shared folders, ISO, USB) append directly to this list.
pub enum ControlsPopoverItem {
    Toggle {
        id: String,
        icon_path: &'static str,
        label: String,
        active: bool,
        on_click: PopoverClickHandler,
    },
    Action {
        id: String,
        icon_path: &'static str,
        label: String,
        on_click: PopoverClickHandler,
    },
    Separator,
}

/// State for the default `Controls` popover items.
pub struct ControlsPopoverState {
    pub id_prefix: &'static str,
    pub clipboard_sharing: bool,
    pub auto_resize: bool,
}

/// Localized labels for the default `Controls` popover items.
pub struct ControlsPopoverLabels {
    pub clipboard: String,
    pub auto_resize: String,
    pub ctrl_alt_del: String,
}

/// Builds the default item list (`Clipboard`, `Auto-resize 1:1`, separator, `Ctrl+Alt+Del`).
pub fn render_default_controls_popover(
    state: ControlsPopoverState,
    labels: ControlsPopoverLabels,
    theme: &ThemePalette,
    on_toggle_clipboard: impl Fn(&mut Window, &mut App) + 'static,
    on_toggle_auto_resize: impl Fn(&mut Window, &mut App) + 'static,
    on_send_cad: impl Fn(&mut Window, &mut App) + 'static,
) -> Div {
    let items = vec![
        ControlsPopoverItem::Toggle {
            id: format!("{}-clipboard", state.id_prefix),
            icon_path: "icons/clipboard.svg",
            label: labels.clipboard,
            active: state.clipboard_sharing,
            on_click: Box::new(on_toggle_clipboard),
        },
        ControlsPopoverItem::Toggle {
            id: format!("{}-auto-resize", state.id_prefix),
            icon_path: "icons/monitor.svg",
            label: labels.auto_resize,
            active: state.auto_resize,
            on_click: Box::new(on_toggle_auto_resize),
        },
        ControlsPopoverItem::Separator,
        ControlsPopoverItem::Action {
            id: format!("{}-cad", state.id_prefix),
            icon_path: "icons/keyboard.svg",
            label: labels.ctrl_alt_del,
            on_click: Box::new(on_send_cad),
        },
    ];
    render_controls_popover(items, theme)
}

/// Renders the shared floating `Controls` popover container (`230 px` wide, `10 px` radius).
pub fn render_controls_popover(items: Vec<ControlsPopoverItem>, theme: &ThemePalette) -> Div {
    let mut panel = div()
        .w(px(230.0))
        .p(px(6.0))
        .rounded(px(10.0))
        .bg(theme.surface_elevated)
        .border_1()
        .border_color(theme.border_strong)
        .shadow(theme.shadow_popover())
        .flex()
        .flex_col()
        .gap(px(2.0))
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());

    for item in items {
        panel = panel.child(match item {
            ControlsPopoverItem::Toggle {
                id,
                icon_path,
                label,
                active,
                on_click,
            } => {
                let icon_color = if active {
                    theme.accent
                } else {
                    theme.text_muted
                };
                let label_color = if active {
                    theme.text_primary
                } else {
                    theme.text_secondary
                };
                let track_bg = if active {
                    theme.accent
                } else {
                    theme.slider_track
                };
                let knob_color = if active {
                    theme.switch_knob_on
                } else {
                    theme.switch_knob_off
                };
                let hover_bg = theme.surface_hover;

                div()
                    .id(SharedString::from(id))
                    .w_full()
                    .px(px(8.0))
                    .py(px(7.0))
                    .rounded(Tokens::RADIUS_SM)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .min_w_0()
                            .flex_1()
                            .child(icon(icon_path, px(14.0), icon_color))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(label_color)
                                    .truncate()
                                    .child(label),
                            ),
                    )
                    .child(
                        div()
                            .w(px(28.0))
                            .h(px(16.0))
                            .rounded(Tokens::RADIUS_PILL)
                            .bg(track_bg)
                            .p(px(2.0))
                            .flex()
                            .items_center()
                            .when(active, |el| el.justify_end())
                            .when(!active, |el| el.justify_start())
                            .flex_shrink_0()
                            .child(
                                div()
                                    .size(px(12.0))
                                    .rounded(Tokens::RADIUS_PILL)
                                    .bg(knob_color),
                            ),
                    )
                    .on_click(move |_, window, cx| on_click(window, cx))
                    .into_any_element()
            }
            ControlsPopoverItem::Action {
                id,
                icon_path,
                label,
                on_click,
            } => {
                let hover_bg = theme.surface_hover;
                div()
                    .id(SharedString::from(id))
                    .w_full()
                    .px(px(8.0))
                    .py(px(7.0))
                    .rounded(Tokens::RADIUS_SM)
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .child(icon(icon_path, px(14.0), theme.text_secondary))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.text_primary)
                            .truncate()
                            .child(label),
                    )
                    .on_click(move |_, window, cx| on_click(window, cx))
                    .into_any_element()
            }
            ControlsPopoverItem::Separator => div()
                .w_full()
                .h(px(1.0))
                .my(px(4.0))
                .bg(theme.border)
                .into_any_element(),
        });
    }

    panel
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
        .gap(px(8.0))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(left),
        )
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(right),
        )
}
