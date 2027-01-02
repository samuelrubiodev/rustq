use gpui::{
    App, Div, Hsla, IntoElement, Pixels, SharedString, Window, div, prelude::*, px, relative, rgb,
    rgba,
};
use rustq_compat::LaunchReadiness;
use rustq_core::GuestOsProfile;

use super::{Tone, icon, tone_colors};
use crate::theme::{ThemePalette, Tokens};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagTone {
    Neutral,
    Success,
    Warning,
    Accent,
    Danger,
}

/// Compact pill/tag for inline metadata, status labels, or technical values.
pub fn tag(
    label: impl Into<SharedString>,
    tone: TagTone,
    theme: &ThemePalette,
) -> impl IntoElement {
    let (bg, border, fg) = match tone {
        TagTone::Neutral => (theme.control_bg, theme.border_subtle, theme.text_secondary),
        TagTone::Success => (
            theme.success_subtle,
            theme.success_border,
            theme.success_text,
        ),
        TagTone::Warning => (
            theme.warning_subtle,
            theme.warning_border,
            theme.warning_text,
        ),
        TagTone::Accent => (theme.accent_subtle, theme.accent_border, theme.accent),
        TagTone::Danger => (
            theme.danger_subtle,
            theme.danger.opacity(0.35),
            theme.danger,
        ),
    };
    div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .px(px(7.0))
        .py(px(2.0))
        .rounded(Tokens::RADIUS_SM)
        .bg(bg)
        .border_1()
        .border_color(border)
        .text_size(Tokens::TEXT_XS)
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(fg)
        .child(label.into())
}

struct CompatPillStyle {
    bg: Hsla,
    hover_bg: Hsla,
    border: Hsla,
    hover_border: Hsla,
    text_fg: Hsla,
    hover_text_fg: Hsla,
    dot_color: Hsla,
}

fn compat_pill_style(readiness: LaunchReadiness, theme: &ThemePalette) -> CompatPillStyle {
    match readiness {
        LaunchReadiness::Ready | LaunchReadiness::ReadyWithAdaptations => CompatPillStyle {
            bg: theme.surface,
            hover_bg: theme.surface_hover,
            border: theme.border_subtle,
            hover_border: theme.border_strong,
            text_fg: theme.text_secondary,
            hover_text_fg: theme.text_primary,
            dot_color: theme.success,
        },
        LaunchReadiness::ReadyWithWarnings => CompatPillStyle {
            bg: theme.warning_subtle,
            hover_bg: theme.warning_subtle,
            border: theme.warning_border,
            hover_border: theme.warning,
            text_fg: theme.warning_text,
            hover_text_fg: theme.warning_text,
            dot_color: theme.warning,
        },
        LaunchReadiness::Blocked => CompatPillStyle {
            bg: theme.danger_subtle,
            hover_bg: theme.danger_subtle,
            border: theme.danger.opacity(0.45),
            hover_border: theme.danger,
            text_fg: theme.danger,
            hover_text_fg: theme.danger,
            dot_color: theme.danger,
        },
    }
}

/// Clickable `rustq-compat` preflight readiness chip.
pub fn compat_pill(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    readiness: LaunchReadiness,
    theme: &ThemePalette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let style = compat_pill_style(readiness, theme);

    div()
        .id(id.into())
        .flex()
        .items_center()
        .flex_shrink_0()
        .gap(Tokens::GAP_SM)
        .px(px(8.0))
        .py(px(3.0))
        .rounded(Tokens::RADIUS_PILL)
        .bg(style.bg)
        .border_1()
        .border_color(style.border)
        .text_size(Tokens::TEXT_XS)
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(style.text_fg)
        .cursor_pointer()
        .hover(move |s| {
            s.bg(style.hover_bg)
                .border_color(style.hover_border)
                .text_color(style.hover_text_fg)
        })
        .child(
            div()
                .size(px(6.0))
                .rounded(Tokens::RADIUS_PILL)
                .bg(style.dot_color)
                .flex_shrink_0(),
        )
        .child(label.into())
        .child(icon("icons/chevron-down.svg", px(10.0), theme.text_muted))
        .on_click(move |_, window, cx| on_click(window, cx))
}

/// Non-interactive compact compat chip for secondary views (e.g. Settings/Downloads/Create VM).
pub fn compat_pill_static(
    label: impl Into<SharedString>,
    readiness: LaunchReadiness,
    theme: &ThemePalette,
) -> impl IntoElement {
    let style = compat_pill_style(readiness, theme);

    div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .gap(Tokens::GAP_SM)
        .px(px(8.0))
        .py(px(3.0))
        .rounded(Tokens::RADIUS_PILL)
        .bg(style.bg)
        .border_1()
        .border_color(style.border)
        .text_size(Tokens::TEXT_XS)
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(style.text_fg)
        .child(
            div()
                .size(px(6.0))
                .rounded(Tokens::RADIUS_PILL)
                .bg(style.dot_color)
                .flex_shrink_0(),
        )
        .child(label.into())
}

/// Compact OS thumbnail with a clean solid surface and centered OS icon.
pub fn os_thumbnail(
    profile: GuestOsProfile,
    vm_name: &str,
    width: Pixels,
    height: Pixels,
    radius: Pixels,
) -> impl IntoElement {
    let lower = vm_name.to_ascii_lowercase();
    let is_ubuntu = lower.contains("ubuntu");
    let is_windows = matches!(
        profile,
        GuestOsProfile::Windows11 | GuestOsProfile::Windows10
    ) || lower.contains("win");
    let is_bsd = matches!(profile, GuestOsProfile::Bsd)
        || lower.contains("bsd")
        || lower.contains("freebsd");
    let is_linux = matches!(
        profile,
        GuestOsProfile::LinuxModern | GuestOsProfile::LinuxLegacy
    ) || lower.contains("arch")
        || lower.contains("debian")
        || lower.contains("fedora")
        || lower.contains("linux");

    let (bg, icon_path, icon_color) = if is_windows {
        (rgb(0x0E1B36), "icons/os-windows.svg", rgb(0x60A5FA))
    } else if is_ubuntu {
        (rgb(0x2D142C), "icons/os-ubuntu.svg", rgb(0xF97316))
    } else if is_linux {
        (rgb(0x111827), "icons/os-linux.svg", rgb(0x38BDF8))
    } else if is_bsd {
        (rgb(0x1F1019), "icons/os-bsd.svg", rgb(0xF87171))
    } else {
        (rgb(0x171820), "icons/monitor.svg", rgb(0x9CA3AF))
    };

    div()
        .w(width)
        .h(height)
        .rounded(radius)
        .overflow_hidden()
        .flex_shrink_0()
        .bg(bg)
        .border_1()
        .border_color(rgba(0xFFFFFF1A))
        .flex()
        .items_center()
        .justify_center()
        .child(icon(icon_path, px(16.0), icon_color.into()))
}

pub fn progress_bar(fraction: Option<f32>, theme: &ThemePalette) -> impl IntoElement {
    let fill = fraction.map(|f| f.clamp(0.04, 1.0)).unwrap_or(0.35);
    div()
        .w_full()
        .h(px(6.0))
        .rounded(Tokens::RADIUS_PILL)
        .bg(theme.slider_track)
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .w(relative(fill))
                .rounded(Tokens::RADIUS_PILL)
                .bg(theme.accent),
        )
}

pub fn banner(
    message: impl Into<SharedString>,
    tone: Tone,
    icon_path: &'static str,
    theme: &ThemePalette,
) -> Div {
    let (fg, bg) = tone_colors(tone, theme);
    div()
        .flex()
        .items_center()
        .gap(Tokens::GAP_SM)
        .px(px(12.0))
        .py(px(8.0))
        .rounded(Tokens::RADIUS_MD)
        .bg(bg)
        .border_1()
        .border_color(fg.opacity(0.22))
        .child(icon(icon_path, px(14.0), fg))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(Tokens::TEXT_SM)
                .text_color(theme.text_primary)
                .child(message.into()),
        )
}

/// Compact floating notification toast anchored to the bottom-right corner with zero layout shift.
pub fn toast_overlay(
    message: impl Into<SharedString>,
    tone: Tone,
    theme: &ThemePalette,
    on_dismiss: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let (tone_fg, _) = tone_colors(tone, theme);
    let hover_bg = theme.surface_hover;
    let muted = theme.text_muted;
    div()
        .absolute()
        .bottom(px(16.0))
        .right(px(16.0))
        .max_w(px(340.0))
        .flex()
        .items_center()
        .gap(Tokens::GAP_SM)
        .px(px(12.0))
        .py(px(8.0))
        .rounded(Tokens::RADIUS_MD)
        .bg(theme.surface_elevated)
        .border_1()
        .border_color(theme.border_subtle)
        .shadow(theme.shadow_elevated())
        .child(
            div()
                .size(px(6.0))
                .rounded(Tokens::RADIUS_PILL)
                .bg(tone_fg)
                .flex_shrink_0(),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(Tokens::TEXT_SM)
                .text_color(theme.text_primary)
                .child(message.into()),
        )
        .child(
            div()
                .id("toast-dismiss")
                .flex_shrink_0()
                .cursor_pointer()
                .rounded(Tokens::RADIUS_SM)
                .p(px(2.0))
                .hover(move |style| style.bg(hover_bg))
                .child(icon("icons/x.svg", px(12.0), muted))
                .on_click(move |_, window, cx| on_dismiss(window, cx)),
        )
}
