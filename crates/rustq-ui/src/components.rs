use gpui::{
    App, BoxShadow, Div, Entity, Hsla, IntoElement, MouseButton, MouseMoveEvent, Pixels,
    SharedString, Window, div, point, prelude::*, px, relative, rgb, rgba, svg,
};
use rustq_compat::LaunchReadiness;
use rustq_core::GuestOsProfile;

use crate::text_input::TextInput;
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
    DangerGhost,
    SoftAccent,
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
        .px(px(8.0))
        .py(px(2.0))
        .rounded(Tokens::RADIUS_SM)
        .bg(bg)
        .text_color(fg)
        .text_xs()
        .font_weight(gpui::FontWeight::MEDIUM)
        .child(div().size(px(6.0)).rounded(Tokens::RADIUS_PILL).bg(fg))
        .child(label.into())
}

/// Clickable `rustq-compat` preflight readiness pill matching `proto-design`.
pub fn compat_pill(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    readiness: LaunchReadiness,
    theme: &ThemePalette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let (bg, border, hover_border, text_fg, dot_bg, dot_fg, icon_path) = match readiness {
        LaunchReadiness::Ready | LaunchReadiness::ReadyWithAdaptations => (
            theme.success_subtle,
            theme.success_border,
            theme.success,
            theme.success_text,
            theme.success,
            theme.success_fg,
            "icons/check.svg",
        ),
        LaunchReadiness::ReadyWithWarnings => (
            theme.warning_subtle,
            theme.warning_border,
            theme.warning,
            theme.warning_text,
            theme.warning,
            theme.warning_fg,
            "icons/alert-mark.svg",
        ),
        LaunchReadiness::Blocked => (
            theme.danger_subtle,
            theme.danger,
            theme.danger,
            theme.danger,
            theme.danger,
            rgb(0xFFFFFF).into(),
            "icons/x.svg",
        ),
    };

    div()
        .id(id.into())
        .flex()
        .items_center()
        .gap(px(6.0))
        .pl(px(6.0))
        .pr(px(10.0))
        .py(px(3.0))
        .rounded(Tokens::RADIUS_PILL)
        .bg(bg)
        .border_1()
        .border_color(border)
        .text_size(px(11.5))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(text_fg)
        .cursor_pointer()
        .hover(move |s| s.border_color(hover_border))
        .child(
            div()
                .size(px(15.0))
                .rounded(Tokens::RADIUS_PILL)
                .bg(dot_bg)
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .child(icon(icon_path, px(9.0), dot_fg)),
        )
        .child(label.into())
        .on_click(move |_, window, cx| on_click(window, cx))
}

/// Non-interactive compact compat pill for secondary views (e.g. Settings/Downloads/Create VM).
pub fn compat_pill_static(
    label: impl Into<SharedString>,
    readiness: LaunchReadiness,
    theme: &ThemePalette,
) -> impl IntoElement {
    let (bg, border, text_fg, dot_bg, dot_fg, icon_path) = match readiness {
        LaunchReadiness::Ready | LaunchReadiness::ReadyWithAdaptations => (
            theme.success_subtle,
            theme.success_border,
            theme.success_text,
            theme.success,
            theme.success_fg,
            "icons/check.svg",
        ),
        LaunchReadiness::ReadyWithWarnings => (
            theme.warning_subtle,
            theme.warning_border,
            theme.warning_text,
            theme.warning,
            theme.warning_fg,
            "icons/alert-mark.svg",
        ),
        LaunchReadiness::Blocked => (
            theme.danger_subtle,
            theme.danger,
            theme.danger,
            theme.danger,
            rgb(0xFFFFFF).into(),
            "icons/x.svg",
        ),
    };

    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .pl(px(6.0))
        .pr(px(10.0))
        .py(px(3.0))
        .rounded(Tokens::RADIUS_PILL)
        .bg(bg)
        .border_1()
        .border_color(border)
        .text_size(px(11.5))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(text_fg)
        .flex_shrink_0()
        .child(
            div()
                .size(px(15.0))
                .rounded(Tokens::RADIUS_PILL)
                .bg(dot_bg)
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .child(icon(icon_path, px(9.0), dot_fg)),
        )
        .child(label.into())
}

/// Soft surface panel (`bg: sidebar_bg`, `1px` hairline border, `10px` radius) matching `proto-design`.
pub fn soft_panel(theme: &ThemePalette) -> Div {
    div()
        .bg(theme.sidebar_bg)
        .border_1()
        .border_color(theme.border)
        .rounded(Tokens::RADIUS_PANEL)
        .px(px(16.0))
        .py(px(14.0))
        .flex()
        .flex_col()
}

/// Flat 2-column property row inside a `soft_panel` (zero card-in-card nesting).
pub fn field_row(
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
    right: impl IntoElement,
    is_last: bool,
    theme: &ThemePalette,
) -> impl IntoElement {
    let subtitle_str: SharedString = subtitle.into();
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.0))
        .py(px(9.0))
        .when(!is_last, |el| {
            el.border_b_1().border_color(theme.border_subtle)
        })
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.text_primary)
                        .truncate()
                        .min_w_0()
                        .child(title.into()),
                )
                .when(!subtitle_str.is_empty(), |el| {
                    el.child(
                        div()
                            .text_size(px(11.5))
                            .text_color(theme.text_muted)
                            .truncate()
                            .min_w_0()
                            .child(subtitle_str),
                    )
                }),
        )
        .child(div().flex_shrink_0().child(right))
}

/// 32x32 ghost header icon button with optional terracotta notification count badge.
pub fn icon_button(
    id: impl Into<SharedString>,
    icon_path: &'static str,
    badge_count: Option<usize>,
    theme: &ThemePalette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let hover_bg = theme.surface_hover;
    let hover_border = theme.border;
    let hover_fg = theme.text_primary;
    let accent = theme.accent;
    let text_on_accent = theme.text_on_accent;

    div()
        .id(id.into())
        .relative()
        .size(px(32.0))
        .rounded(Tokens::RADIUS_CONTROL)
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
                    .text_size(px(9.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(count.to_string()),
            )
        })
        .on_click(move |_, window, cx| on_click(window, cx))
}

/// Visual OS thumbnail artwork (`56×36` in sidebar) faithfully matching `proto-design`.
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

    let base = div()
        .w(width)
        .h(height)
        .rounded(radius)
        .overflow_hidden()
        .relative()
        .flex_shrink_0()
        .border_1()
        .border_color(rgba(0xFFFFFF24))
        .shadow(vec![BoxShadow {
            inset: false,
            color: rgba(0x00000047).into(),
            offset: point(px(0.0), px(2.0)),
            blur_radius: px(6.0),
            spread_radius: px(0.0),
        }]);

    if is_windows {
        // Windows 11 Bloom layered sapphire/cyan petals on deep midnight navy
        base.bg(rgb(0x071330))
            .child(
                div()
                    .absolute()
                    .left(relative(0.20))
                    .top(relative(0.14))
                    .w(relative(0.58))
                    .h(relative(0.72))
                    .rounded(Tokens::RADIUS_PILL)
                    .bg(rgba(0x1D4ED8DD)),
            )
            .child(
                div()
                    .absolute()
                    .left(relative(0.30))
                    .top(relative(0.20))
                    .w(relative(0.46))
                    .h(relative(0.58))
                    .rounded(Tokens::RADIUS_PILL)
                    .bg(rgba(0x38BDF8CC)),
            )
            .child(
                div()
                    .absolute()
                    .left(relative(0.42))
                    .top(relative(0.28))
                    .w(relative(0.26))
                    .h(relative(0.34))
                    .rounded(Tokens::RADIUS_PILL)
                    .bg(rgba(0xBFDBFE66)),
            )
    } else if is_ubuntu {
        // Ubuntu aubergine-to-orange glow with left dock bar and circle-of-friends emblem
        base.bg(rgb(0x4C164A))
            .child(
                div()
                    .absolute()
                    .right(px(-6.0))
                    .bottom(px(-6.0))
                    .w(relative(0.75))
                    .h(relative(0.85))
                    .rounded(Tokens::RADIUS_PILL)
                    .bg(rgba(0xE95420C8)),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .w(px(4.0))
                    .bg(rgba(0x100A1088)),
            )
            .child(
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(
                        "icons/os-ubuntu.svg",
                        px(18.0),
                        rgba(0xFFFFFFD9).into(),
                    )),
            )
    } else if is_linux {
        // Arch / Linux dark terminal workstation thumbnail
        base.bg(rgb(0x0B1324))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .w(relative(0.74))
                    .h(relative(0.68))
                    .rounded(px(3.0))
                    .bg(rgb(0x0D1117))
                    .border_1()
                    .border_color(rgba(0x94A3B838))
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .child(div().h(px(4.0)).w_full().bg(rgb(0x161B22)))
                    .child(div().flex_1().px(px(4.0)).flex().items_center().child(icon(
                        "icons/os-linux.svg",
                        px(12.0),
                        rgb(0x38BDF8).into(),
                    ))),
            )
    } else if is_bsd {
        base.bg(rgb(0x1F1019))
            .flex()
            .items_center()
            .justify_center()
            .child(icon("icons/os-bsd.svg", px(16.0), rgb(0xF87171).into()))
    } else {
        base.bg(rgb(0x171820))
            .flex()
            .items_center()
            .justify_center()
            .child(icon("icons/monitor.svg", px(15.0), rgb(0x9CA3AF).into()))
    }
}

/// 42px tactile toggle card (`VirtIO / UEFI / TPM 2.0 / SecureBoot / Red`) with pill switch.
pub fn toggle_card(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    checked: bool,
    theme: &ThemePalette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    toggle_card_with_state(id, label, None, checked, false, theme, on_click)
}

/// Tactile toggle card with optional muted subtitle and `disabled` state for capability-gated controls.
pub fn toggle_card_with_state(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    subtitle: Option<SharedString>,
    checked: bool,
    disabled: bool,
    theme: &ThemePalette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let hover_border = theme.border_strong;
    let effective_checked = checked && !disabled;
    let track_bg = if effective_checked {
        theme.accent
    } else {
        theme.slider_track
    };
    let knob_bg = if effective_checked {
        theme.switch_knob_on
    } else {
        theme.switch_knob_off
    };

    let card = div()
        .id(id.into())
        .flex_1()
        .min_w_0()
        .min_h(px(42.0))
        .px(px(12.0))
        .py(px(6.0))
        .rounded(px(9.0))
        .bg(theme.sidebar_bg)
        .border_1()
        .border_color(theme.border)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(10.0))
        .when(disabled, |el| el.opacity(0.55))
        .when(!disabled, |el| {
            el.cursor_pointer()
                .hover(move |s| s.border_color(hover_border))
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(1.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(if disabled {
                            theme.text_secondary
                        } else {
                            theme.text_primary
                        })
                        .truncate()
                        .min_w_0()
                        .child(label.into()),
                )
                .when_some(subtitle, |col, sub| {
                    col.child(
                        div()
                            .text_size(px(10.5))
                            .text_color(theme.text_muted)
                            .truncate()
                            .min_w_0()
                            .child(sub),
                    )
                }),
        )
        .child(
            div()
                .w(px(30.0))
                .h(px(17.0))
                .rounded(Tokens::RADIUS_PILL)
                .p(px(2.0))
                .bg(track_bg)
                .flex()
                .items_center()
                .flex_shrink_0()
                .when(effective_checked, |el| el.justify_end())
                .when(!effective_checked, |el| el.justify_start())
                .child(
                    div()
                        .size(px(13.0))
                        .rounded(Tokens::RADIUS_PILL)
                        .bg(knob_bg)
                        .shadow(vec![BoxShadow {
                            inset: false,
                            color: rgba(0x00000047).into(),
                            offset: point(px(0.0), px(1.0)),
                            blur_radius: px(3.0),
                            spread_radius: px(0.0),
                        }]),
                ),
        );

    if disabled {
        card
    } else {
        card.on_click(move |_, window, cx| on_click(window, cx))
    }
}

/// Continuous integer tactile slider (`5px` terracotta track, `15×15` ringed thumb,
/// click/drag across every integer in `min..=max`, aligned quick-jump preset ticks,
/// and an inline editable numeric pill input on the right).
#[allow(clippy::too_many_arguments)]
pub fn tactile_slider(
    id_prefix: &'static str,
    label: impl Into<SharedString>,
    value_input: Entity<TextInput>,
    stops: &[u32],
    selected_value: u32,
    last_tick_suffix: &'static str,
    theme: &ThemePalette,
    on_select: impl Fn(u32, &mut Window, &mut App) + Clone + 'static,
) -> impl IntoElement {
    let min_val = stops.first().copied().unwrap_or(1);
    let max_val = stops.last().copied().unwrap_or(min_val).max(min_val);
    let span = max_val.saturating_sub(min_val);
    let fraction = if span == 0 || selected_value <= min_val {
        0.0
    } else if selected_value >= max_val {
        1.0
    } else {
        (selected_value - min_val) as f32 / span as f32
    };

    let hit_values: Vec<u32> = if span == 0 {
        vec![min_val]
    } else if span <= 64 {
        (min_val..=max_val).collect()
    } else {
        (0..=64)
            .map(|i| min_val + ((i as u64 * span as u64 + 32) / 64) as u32)
            .collect()
    };

    // Keep first and last preset ticks always visible; skip crowded intermediate labels.
    let mut visible_ticks: Vec<(usize, u32, f32)> = Vec::new();
    let mut last_frac = -1.0f32;
    let last_idx = stops.len().saturating_sub(1);
    for (idx, &stop) in stops.iter().enumerate() {
        let frac = if span == 0 {
            0.0
        } else {
            (stop.saturating_sub(min_val) as f32 / span as f32).clamp(0.0, 1.0)
        };
        let is_edge = idx == 0 || idx == last_idx;
        if is_edge || (frac - last_frac >= 0.08 && 1.0 - frac >= 0.08) {
            visible_ticks.push((idx, stop, frac));
            last_frac = frac;
        }
    }

    div()
        .flex()
        .flex_col()
        .gap(px(9.0))
        .w_full()
        .pb(px(14.0))
        .border_b_1()
        .border_color(theme.border_subtle)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(theme.text_secondary)
                        .child(label.into()),
                )
                .child(div().w(px(96.0)).flex_shrink_0().child(value_input)),
        )
        .child(
            // Track with terracotta active fill, ringed thumb, and per-integer click/drag zones
            div()
                .relative()
                .w_full()
                .h(px(22.0))
                .flex()
                .items_center()
                .child(
                    div()
                        .w_full()
                        .h(px(5.0))
                        .rounded(Tokens::RADIUS_PILL)
                        .bg(theme.slider_track)
                        .overflow_hidden()
                        .child(
                            div()
                                .h_full()
                                .w(relative(fraction))
                                .rounded(Tokens::RADIUS_PILL)
                                .bg(theme.accent),
                        ),
                )
                // Invisible hit segments covering every integer value for click & drag
                .child(div().absolute().inset_0().flex().items_center().children(
                    hit_values.into_iter().enumerate().map(|(i, val)| {
                        let on_down = on_select.clone();
                        let on_drag = on_select.clone();
                        div()
                            .id(SharedString::from(format!("{id_prefix}-hit-{i}-{val}")))
                            .flex_1()
                            .h_full()
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                on_down(val, window, cx);
                            })
                            .on_mouse_move(move |ev: &MouseMoveEvent, window, cx| {
                                if ev.dragging() {
                                    on_drag(val, window, cx);
                                }
                            })
                    }),
                ))
                .child(
                    div()
                        .absolute()
                        .left(relative(fraction))
                        .ml(px(-7.5))
                        .size(px(15.0))
                        .rounded(Tokens::RADIUS_PILL)
                        .bg(theme.slider_thumb_bg)
                        .border_2()
                        .border_color(theme.slider_thumb_ring)
                        .shadow(vec![BoxShadow {
                            inset: false,
                            color: rgba(0x0000006B).into(),
                            offset: point(px(0.0), px(2.0)),
                            blur_radius: px(6.0),
                            spread_radius: px(0.0),
                        }]),
                ),
        )
        .child(
            div()
                .relative()
                .w_full()
                .h(px(16.0))
                .children(visible_ticks.into_iter().map(|(idx, stop, frac)| {
                    let is_active = stop == selected_value;
                    let on_select = on_select.clone();
                    let hover_fg = theme.text_primary;
                    let tick_text = if idx == last_idx && !last_tick_suffix.is_empty() {
                        format!("{stop}{last_tick_suffix}")
                    } else {
                        stop.to_string()
                    };
                    let tick = div()
                        .id(SharedString::from(format!("{id_prefix}-tick-{stop}")))
                        .absolute()
                        .top(px(0.0))
                        .px(px(2.0))
                        .cursor_pointer()
                        .text_size(px(11.0))
                        .font_weight(if is_active {
                            gpui::FontWeight::SEMIBOLD
                        } else {
                            gpui::FontWeight::NORMAL
                        })
                        .text_color(if is_active {
                            theme.text_primary
                        } else {
                            theme.text_muted
                        })
                        .hover(move |s| s.text_color(hover_fg))
                        .child(tick_text)
                        .on_click(move |_, window, cx| on_select(stop, window, cx));

                    if idx == 0 {
                        tick.left(px(0.0))
                    } else if idx == last_idx {
                        tick.right(px(0.0))
                    } else {
                        tick.left(relative(frac)).ml(px(-8.0))
                    }
                })),
        )
}

pub fn card(theme: &ThemePalette) -> Div {
    div()
        .bg(theme.sidebar_bg)
        .border_1()
        .border_color(theme.border)
        .rounded(Tokens::RADIUS_PANEL)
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
        .gap(px(7.0))
        .px(px(13.0))
        .rounded(Tokens::RADIUS_CONTROL)
        .bg(bg)
        .border_1()
        .border_color(border)
        .when(!shadow.is_empty(), |el| el.shadow(shadow))
        .text_size(px(12.5))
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
        .text_size(px(12.5))
        .font_weight(gpui::FontWeight::MEDIUM)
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
) -> Div {
    let (fg, bg) = tone_colors(tone, theme);
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .px(px(12.0))
        .py(px(8.0))
        .rounded(Tokens::RADIUS_CONTROL)
        .bg(bg)
        .border_1()
        .border_color(fg.opacity(0.22))
        .child(icon(icon_path, px(14.0), fg))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(12.0))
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
        .gap(px(8.0))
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
                .text_size(px(12.0))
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
        .gap(px(4.0))
        .child(
            div()
                .text_size(px(20.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .child(title.into()),
        )
        .child(
            div()
                .text_size(px(12.0))
                .text_color(theme.text_muted)
                .child(subtitle.into()),
        )
}

pub fn inspector_section_header(
    label: impl Into<SharedString>,
    theme: &ThemePalette,
) -> impl IntoElement {
    div()
        .text_size(px(11.5))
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
        .gap(px(12.0))
        .py(px(7.0))
        .border_b_1()
        .border_color(theme.border_subtle)
        .child(
            div()
                .text_xs()
                .text_color(theme.text_muted)
                .flex_shrink_0()
                .child(label.into()),
        )
        .child(
            div()
                .text_xs()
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
        .gap(px(10.0))
        .px(px(12.0))
        .py(px(9.0))
        .rounded(Tokens::RADIUS_CONTROL)
        .bg(theme.sidebar_bg)
        .border_1()
        .border_color(theme.border)
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(icon("icons/terminal.svg", px(14.0), theme.text_secondary))
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.text_primary)
                        .child(label.into()),
                ),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme.text_muted)
                .child(action_label.into()),
        )
        .on_click(move |_, window, cx| on_click(window, cx))
}

/// Interactive step slider with terracotta progress fill and ring thumb.
pub fn step_slider(
    id_prefix: &'static str,
    stops: &[u32],
    selected_value: u32,
    theme: &ThemePalette,
    on_select: impl Fn(u32, &mut Window, &mut App) + Clone + 'static,
) -> impl IntoElement {
    let count = stops.len().max(2);
    let fraction = if selected_value <= stops[0] {
        0.0
    } else if selected_value >= stops[stops.len() - 1] {
        1.0
    } else {
        let mut frac = 0.0f32;
        for i in 0..stops.len() - 1 {
            let a = stops[i];
            let b = stops[i + 1];
            if selected_value >= a && selected_value <= b {
                let local = if b > a {
                    (selected_value - a) as f32 / (b - a) as f32
                } else {
                    0.0
                };
                frac = (i as f32 + local) / (count - 1) as f32;
                break;
            }
        }
        frac.clamp(0.0, 1.0)
    };

    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .w_full()
        .child(
            div()
                .relative()
                .w_full()
                .h(px(20.0))
                .flex()
                .items_center()
                .child(
                    div()
                        .w_full()
                        .h(px(5.0))
                        .rounded(Tokens::RADIUS_PILL)
                        .bg(theme.slider_track)
                        .overflow_hidden()
                        .child(
                            div()
                                .h_full()
                                .w(relative(fraction))
                                .rounded(Tokens::RADIUS_PILL)
                                .bg(theme.accent),
                        ),
                )
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .children(stops.iter().map(|&stop| {
                            let on_select = on_select.clone();
                            div()
                                .id(SharedString::from(format!("{id_prefix}-hit-{stop}")))
                                .flex_1()
                                .h_full()
                                .cursor_pointer()
                                .on_click(move |_, window, cx| on_select(stop, window, cx))
                        })),
                )
                .child(
                    div()
                        .absolute()
                        .left(relative(fraction))
                        .ml(px(-7.5))
                        .size(px(15.0))
                        .rounded(Tokens::RADIUS_PILL)
                        .bg(theme.slider_thumb_bg)
                        .border_2()
                        .border_color(theme.slider_thumb_ring),
                ),
        )
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .children(stops.iter().map(|&stop| {
                    let is_active = stop == selected_value;
                    let on_select = on_select.clone();
                    let hover_fg = theme.text_primary;
                    div()
                        .id(SharedString::from(format!("{id_prefix}-{stop}")))
                        .px(px(4.0))
                        .py(px(2.0))
                        .rounded(Tokens::RADIUS_SM)
                        .cursor_pointer()
                        .text_size(px(11.0))
                        .font_weight(if is_active {
                            gpui::FontWeight::SEMIBOLD
                        } else {
                            gpui::FontWeight::NORMAL
                        })
                        .text_color(if is_active {
                            theme.text_primary
                        } else {
                            theme.text_muted
                        })
                        .hover(move |s| s.text_color(hover_fg))
                        .child(stop.to_string())
                        .on_click(move |_, window, cx| on_select(stop, window, cx))
                })),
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
        .py(px(12.0))
        .border_b_1()
        .border_color(theme.border_subtle)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.text_primary)
                        .child(label.into()),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(theme.text_muted)
                        .child(description.into()),
                ),
        )
        .child(div().flex_shrink_0().child(control))
}

pub fn on_app<T: 'static>(
    cx: &gpui::Context<T>,
    f: impl Fn(&mut T, &mut gpui::Context<T>) + 'static,
) -> impl Fn(&mut Window, &mut App) + 'static {
    let entity = cx.entity().clone();
    move |_, cx| {
        entity.update(cx, |this, cx| f(this, cx));
    }
}

/// Compact editable numeric stepper (`−` | typed TextInput | `+`) for exact custom quantities.
pub fn numeric_stepper(
    id_prefix: &'static str,
    input: gpui::Entity<crate::text_input::TextInput>,
    input_width: Pixels,
    theme: &ThemePalette,
    on_dec: impl Fn(&mut Window, &mut App) + 'static,
    on_inc: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let hover_bg = theme.surface_hover;
    let hover_fg = theme.text_primary;
    div()
        .flex()
        .items_center()
        .gap(px(4.0))
        .child(
            div()
                .id(SharedString::from(format!("{id_prefix}-dec")))
                .size(px(28.0))
                .rounded(Tokens::RADIUS_SM)
                .bg(theme.control_bg)
                .border_1()
                .border_color(theme.border)
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(theme.text_muted)
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
                .child("−")
                .on_click(move |_, window, cx| on_dec(window, cx)),
        )
        .child(div().w(input_width).child(input))
        .child(
            div()
                .id(SharedString::from(format!("{id_prefix}-inc")))
                .size(px(28.0))
                .rounded(Tokens::RADIUS_SM)
                .bg(theme.control_bg)
                .border_1()
                .border_color(theme.border)
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(theme.text_muted)
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
                .child("+")
                .on_click(move |_, window, cx| on_inc(window, cx)),
        )
}

// ---------------------------------------------------------------------------
// Tanda 1 & Tanda 2 Reusable Primitives (100% GPUI Taffy Flexbox)
// ---------------------------------------------------------------------------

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
        .rounded(px(5.0))
        .bg(bg)
        .border_1()
        .border_color(border)
        .text_size(px(11.0))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(fg)
        .child(label.into())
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
        .gap(px(5.0))
        .px(px(10.0))
        .rounded(px(7.0))
        .bg(bg)
        .border_1()
        .border_color(border)
        .text_size(px(12.0))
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
        .rounded(px(7.0))
        .bg(theme.surface)
        .border_1()
        .border_color(theme.border)
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .active(|s| s.opacity(0.88))
        .child(icon(icon_path, px(13.0), theme.text_secondary))
        .on_click(move |_, window, cx| on_click(window, cx))
}

/// Standard tactile pill switch (30x17px) using `justify_start`/`justify_end` (zero `translateX`).
pub fn tactile_switch(
    id: impl Into<SharedString>,
    checked: bool,
    disabled: bool,
    theme: &ThemePalette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let track_bg = if checked {
        theme.accent
    } else {
        theme.slider_track
    };
    let knob_bg = if checked {
        theme.switch_knob_on
    } else {
        theme.switch_knob_off
    };

    div()
        .id(id.into())
        .w(px(30.0))
        .h(px(17.0))
        .rounded(Tokens::RADIUS_PILL)
        .p(px(2.0))
        .bg(track_bg)
        .flex()
        .items_center()
        .flex_shrink_0()
        .when(checked, |el| el.justify_end())
        .when(!checked, |el| el.justify_start())
        .when(disabled, |el| el.opacity(0.45))
        .when(!disabled, |el| el.cursor_pointer())
        .child(
            div()
                .size(px(13.0))
                .rounded(Tokens::RADIUS_PILL)
                .bg(knob_bg)
                .shadow(vec![BoxShadow {
                    inset: false,
                    color: rgba(0x00000040).into(),
                    offset: point(px(0.0), px(1.0)),
                    blur_radius: px(2.0),
                    spread_radius: px(0.0),
                }]),
        )
        .on_click(move |_, window, cx| {
            if !disabled {
                on_click(window, cx);
            }
        })
}

/// Uppercase section kicker label (11px semibold muted) above a `settings_list`.
pub fn section_kicker(label: impl Into<SharedString>, theme: &ThemePalette) -> Div {
    div()
        .text_size(px(11.0))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(theme.text_muted)
        .child(label.into())
}

/// Unified settings/property list container (`bg: sidebar_bg`, `1px border`, `10px radius`, zero nested cards).
pub fn settings_list(theme: &ThemePalette) -> Div {
    div()
        .w_full()
        .bg(theme.sidebar_bg)
        .border_1()
        .border_color(theme.border)
        .rounded(px(10.0))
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
        .gap(px(16.0))
        .when(!is_last, |el| {
            el.border_b_1().border_color(theme.border_subtle)
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.text_primary)
                        .min_w_0()
                        .truncate()
                        .child(title.into()),
                )
                .when(!desc.is_empty(), |el| {
                    el.child(
                        div()
                            .text_size(px(11.5))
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
        .gap(px(8.0))
        .when(!is_last, |el| {
            el.border_b_1().border_color(theme.border_subtle)
        })
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.text_primary)
                                .min_w_0()
                                .truncate()
                                .child(title.into()),
                        )
                        .when(!desc.is_empty(), |el| {
                            el.child(
                                div()
                                    .text_size(px(11.5))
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
                .gap(px(12.0))
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.text_primary)
                                .min_w_0()
                                .truncate()
                                .child(title.into()),
                        )
                        .when(!sub.is_empty(), |el| {
                            el.child(
                                div()
                                    .text_size(px(11.5))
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
        .gap(px(10.0))
}

/// Compact inline segmented control container (`NAT | Aislada`, `Auto | Off | On`, `Todos | Avisos | Sistema`).
pub fn seg_inline(theme: &ThemePalette) -> Div {
    div()
        .p(px(2.0))
        .rounded(px(7.0))
        .bg(theme.control_bg)
        .border_1()
        .border_color(theme.border_subtle)
        .flex()
        .items_center()
        .flex_shrink_0()
        .gap(px(2.0))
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
        .rounded(px(5.0))
        .bg(bg)
        .border_1()
        .border_color(border)
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .text_size(px(11.5))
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

/// Compact native-style dropdown trigger button (100% GPUI Flexbox).
pub fn dropdown_trigger(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    is_open: bool,
    disabled: bool,
    theme: &ThemePalette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let hover_bg = theme.surface_hover;
    let border = if is_open {
        theme.accent_border
    } else {
        theme.border
    };
    let chevron = if is_open {
        "icons/chevron-down.svg"
    } else {
        "icons/chevron-right.svg"
    };

    div()
        .id(id.into())
        .h(px(30.0))
        .min_w(px(160.0))
        .max_w(px(260.0))
        .px(px(10.0))
        .rounded(px(7.0))
        .bg(theme.surface)
        .border_1()
        .border_color(border)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .when(disabled, |el| el.opacity(0.45))
        .when(!disabled, |el| {
            el.cursor_pointer().hover(move |s| s.bg(hover_bg))
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(12.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(theme.text_primary)
                .child(label.into()),
        )
        .child(icon(chevron, px(12.0), theme.text_muted))
        .on_click(move |_, window, cx| {
            if !disabled {
                on_click(window, cx);
            }
        })
}

/// Option item inside an expanded inline dropdown list.
pub fn dropdown_option(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    selected: bool,
    theme: &ThemePalette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let detail_str: SharedString = detail.into();
    let bg = if selected {
        theme.accent_subtle
    } else {
        gpui::transparent_black()
    };
    let hover_bg = if selected {
        theme.accent_subtle
    } else {
        theme.surface_hover
    };
    let fg = if selected {
        theme.accent
    } else {
        theme.text_primary
    };

    div()
        .id(id.into())
        .w_full()
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(6.0))
        .bg(bg)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(10.0))
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(if selected {
                            gpui::FontWeight::SEMIBOLD
                        } else {
                            gpui::FontWeight::NORMAL
                        })
                        .text_color(fg)
                        .min_w_0()
                        .truncate()
                        .child(label.into()),
                )
                .when(!detail_str.is_empty(), |el| {
                    el.child(
                        div()
                            .text_size(px(11.0))
                            .text_color(theme.text_muted)
                            .min_w_0()
                            .truncate()
                            .child(detail_str),
                    )
                }),
        )
        .when(selected, |el| {
            el.child(icon("icons/check.svg", px(12.0), theme.accent))
        })
        .on_click(move |_, window, cx| on_click(window, cx))
}
