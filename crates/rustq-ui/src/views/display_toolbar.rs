use gpui::{
    App, Div, Hsla, IntoElement, MouseButton, SharedString, Window, div, prelude::*, px,
    transparent_black,
};

use crate::components::icon;
use crate::theme::{ThemePalette, Tokens};

/// Height of the unified quick-action toolbar above embedded and pop-out VM displays.
pub const DISPLAY_TOOLBAR_HEIGHT: f32 = 34.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayToolbarButtonStyle {
    /// Neutral action button (e.g., Ctrl+Alt+Del, Snapshots, Pause, Shut down, Expand).
    Default,
    /// Enabled toggle button with soft accent highlight.
    ToggleActive,
    /// Disabled toggle button with muted text and icon.
    ToggleInactive,
    /// Highlighted primary action button (e.g., Re-embed).
    Primary,
    /// Destructive action button (e.g., Force stop).
    Danger,
}

/// Compact button shared by the embedded and pop-out display quick-action toolbars.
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
        DisplayToolbarButtonStyle::ToggleActive => (
            theme.accent_subtle,
            theme.accent_border,
            theme.accent_subtle.opacity(0.85),
            theme.accent,
            theme.accent,
        ),
        DisplayToolbarButtonStyle::ToggleInactive => (
            transparent_black(),
            transparent_black(),
            theme.surface_hover,
            theme.text_muted,
            theme.text_secondary,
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

/// Thin 1 px vertical separator between toolbar button groups.
pub fn display_toolbar_divider(theme: &ThemePalette) -> impl IntoElement {
    div()
        .w(px(1.0))
        .h(px(16.0))
        .mx(px(2.0))
        .bg(theme.border)
        .flex_shrink_0()
}

/// Localized labels for the shared quick-action buttons.
pub struct DisplayQuickActionLabels {
    pub clipboard: String,
    pub auto_resize: String,
    pub ctrl_alt_del: String,
    pub snapshots: Option<String>,
}

/// Toggle state for the shared quick-action buttons.
pub struct DisplayQuickActionState {
    pub id_prefix: &'static str,
    pub clipboard_sharing: bool,
    pub auto_resize: bool,
}

/// Type-erased click handler for optional toolbar actions.
pub type ToolbarClickHandler = Box<dyn Fn(&mut Window, &mut App) + 'static>;

/// Renders the shared quick-action button group (`Clipboard`, `Auto 1:1`, `Ctrl+Alt+Del`,
/// and optionally `Snapshots`).
pub fn render_display_quick_actions(
    state: DisplayQuickActionState,
    labels: DisplayQuickActionLabels,
    theme: &ThemePalette,
    on_toggle_clipboard: impl Fn(&mut Window, &mut App) + 'static,
    on_toggle_auto_resize: impl Fn(&mut Window, &mut App) + 'static,
    on_send_cad: impl Fn(&mut Window, &mut App) + 'static,
    on_open_snapshots: Option<ToolbarClickHandler>,
) -> Div {
    let clipboard_style = if state.clipboard_sharing {
        DisplayToolbarButtonStyle::ToggleActive
    } else {
        DisplayToolbarButtonStyle::ToggleInactive
    };
    let auto_resize_style = if state.auto_resize {
        DisplayToolbarButtonStyle::ToggleActive
    } else {
        DisplayToolbarButtonStyle::ToggleInactive
    };

    let row = div()
        .flex()
        .items_center()
        .gap(px(4.0))
        .child(display_toolbar_button(
            format!("{}-clipboard", state.id_prefix),
            "icons/clipboard.svg",
            labels.clipboard,
            clipboard_style,
            theme,
            on_toggle_clipboard,
        ))
        .child(display_toolbar_button(
            format!("{}-auto-resize", state.id_prefix),
            "icons/monitor.svg",
            labels.auto_resize,
            auto_resize_style,
            theme,
            on_toggle_auto_resize,
        ))
        .child(display_toolbar_button(
            format!("{}-cad", state.id_prefix),
            "icons/keyboard.svg",
            labels.ctrl_alt_del,
            DisplayToolbarButtonStyle::Default,
            theme,
            on_send_cad,
        ));

    if let (Some(snapshots_label), Some(on_snapshots)) = (labels.snapshots, on_open_snapshots) {
        row.child(display_toolbar_button(
            format!("{}-snapshots", state.id_prefix),
            "icons/camera.svg",
            snapshots_label,
            DisplayToolbarButtonStyle::Default,
            theme,
            move |window, cx| on_snapshots(window, cx),
        ))
    } else {
        row
    }
}

/// Top toolbar shell placed directly above the VNC canvas (0 px overlap).
pub fn render_display_toolbar(
    left: impl IntoElement,
    right: impl IntoElement,
    theme: &ThemePalette,
) -> impl IntoElement {
    div()
        .h(px(DISPLAY_TOOLBAR_HEIGHT))
        .w_full()
        .flex_shrink_0()
        .px(px(8.0))
        .bg(theme.surface)
        .border_b_1()
        .border_color(theme.border)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .overflow_hidden()
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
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
