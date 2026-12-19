use gpui::{
    AnyElement, App, Div, Hsla, IntoElement, Pixels, SharedString, Window, div, prelude::*, px,
    relative, svg,
};

use crate::theme::{ThemePalette, Tokens, mono_font_family};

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

pub fn status_dot(tone: Tone, size: Pixels, theme: &ThemePalette) -> impl IntoElement {
    let (fg, _) = tone_colors(tone, theme);
    div()
        .size(size)
        .rounded(Tokens::RADIUS_PILL)
        .bg(fg)
        .flex_shrink_0()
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

pub fn card(theme: &ThemePalette) -> Div {
    div()
        .bg(theme.surface)
        .border_1()
        .border_color(theme.border)
        .rounded(Tokens::RADIUS_LG)
}

/// Quiet single-border container for native preference and property groups (zero nested cards).
pub fn preference_group(rows: Vec<AnyElement>, theme: &ThemePalette) -> impl IntoElement {
    div()
        .w_full()
        .bg(theme.surface)
        .border_1()
        .border_color(theme.border)
        .rounded(Tokens::RADIUS_LG)
        .px(px(16.0))
        .flex()
        .flex_col()
        .children(rows)
}

/// Sentence-case section header with optional right-aligned action or metadata.
pub fn section_header(
    title: impl Into<SharedString>,
    action: Option<AnyElement>,
    theme: &ThemePalette,
) -> impl IntoElement {
    div()
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .pb(px(8.0))
        .child(
            div()
                .text_sm()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .child(title.into()),
        )
        .when_some(action, |el, right| el.child(right))
}

/// Honest proportional bar: renders exact `0.0..=1.0` fill when known, or an empty neutral track
/// when indeterminate (never draws a misleading synthetic fill).
pub fn honest_bar(fraction: Option<f32>, tone: Tone, theme: &ThemePalette) -> impl IntoElement {
    let (fg, _) = tone_colors(tone, theme);
    div()
        .w_full()
        .h(px(4.0))
        .rounded(Tokens::RADIUS_PILL)
        .bg(theme.border)
        .overflow_hidden()
        .when_some(fraction, |el, f| {
            let clamped = f.clamp(0.0, 1.0);
            el.when(clamped > 0.0, |track| {
                track.child(
                    div()
                        .h_full()
                        .w(relative(clamped))
                        .rounded(Tokens::RADIUS_PILL)
                        .bg(fg),
                )
            })
        })
}

pub fn progress_bar(fraction: Option<f32>, theme: &ThemePalette) -> impl IntoElement {
    honest_bar(fraction, Tone::Accent, theme)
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
            theme.surface_elevated,
            theme.danger_subtle,
            theme.danger,
            theme.border,
        ),
    };
    let icon_color = match variant {
        ButtonVariant::Danger => theme.danger,
        _ => fg,
    };

    div()
        .id(id.into())
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .px(px(12.0))
        .py(px(6.0))
        .rounded(Tokens::RADIUS_MD)
        .bg(bg)
        .border_1()
        .border_color(border)
        .text_xs()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(fg)
        .cursor_pointer()
        .hover(move |style| style.bg(hover_bg))
        .active(|style| style.opacity(0.88))
        .when_some(icon_path, |this, path| {
            this.child(icon(path, px(13.0), icon_color))
        })
        .child(label.into())
        .on_click(move |_, window, cx| on_click(window, cx))
}

/// Unified native segmented control for mode switches, filters, tabs, and discrete presets.
pub fn segmented_control<T: Copy + PartialEq + 'static>(
    id_prefix: &'static str,
    options: &[(T, SharedString)],
    selected: T,
    theme: &ThemePalette,
    on_change: impl Fn(T, &mut Window, &mut App) + Clone + 'static,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .p(px(2.0))
        .gap(px(2.0))
        .rounded(Tokens::RADIUS_MD)
        .bg(theme.control_bg)
        .border_1()
        .border_color(theme.border)
        .children(options.iter().enumerate().map(|(idx, (value, label))| {
            let value = *value;
            let is_selected = value == selected;
            let on_change = on_change.clone();
            let hover_bg = if is_selected {
                theme.surface_active
            } else {
                theme.surface_hover
            };
            let hover_fg = theme.text_primary;

            div()
                .id(SharedString::from(format!("{id_prefix}-{idx}")))
                .px(px(10.0))
                .py(px(4.0))
                .rounded(Tokens::RADIUS_SM)
                .bg(if is_selected {
                    theme.surface_active
                } else {
                    gpui::transparent_black()
                })
                .text_xs()
                .font_weight(if is_selected {
                    gpui::FontWeight::SEMIBOLD
                } else {
                    gpui::FontWeight::MEDIUM
                })
                .text_color(if is_selected {
                    theme.text_primary
                } else {
                    theme.text_muted
                })
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
                .child(label.clone())
                .on_click(move |_, window, cx| on_change(value, window, cx))
        }))
}

pub fn segmented_option(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    selected: bool,
    theme: &ThemePalette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let bg = if selected {
        theme.surface_selected
    } else {
        theme.control_bg
    };
    let border = if selected {
        theme.accent_border
    } else {
        theme.border
    };
    let fg = if selected {
        theme.text_primary
    } else {
        theme.text_muted
    };
    let hover_bg = if selected {
        theme.surface_selected
    } else {
        theme.surface_hover
    };

    div()
        .id(id.into())
        .px(px(11.0))
        .py(px(5.0))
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
        .px(px(12.0))
        .py(px(8.0))
        .rounded(Tokens::RADIUS_MD)
        .bg(bg)
        .border_1()
        .border_color(fg.opacity(0.32))
        .child(icon(icon_path, px(14.0), fg))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_xs()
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
        .gap(px(3.0))
        .child(
            div()
                .text_xl()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .child(title.into()),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme.text_muted)
                .child(subtitle.into()),
        )
}

pub fn inspector_section_header(
    label: impl Into<SharedString>,
    theme: &ThemePalette,
) -> impl IntoElement {
    div()
        .text_xs()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(theme.text_secondary)
        .pb(px(6.0))
        .child(label.into())
}

pub fn property_row(
    label: impl Into<SharedString>,
    value: impl Into<SharedString>,
    value_color: Option<Hsla>,
    theme: &ThemePalette,
) -> impl IntoElement {
    div()
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.0))
        .py(px(8.0))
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
                .flex_1()
                .min_w_0()
                .text_right()
                .truncate()
                .text_xs()
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(value_color.unwrap_or(theme.text_primary))
                .child(value.into()),
        )
}

pub fn property_row_mono(
    label: impl Into<SharedString>,
    value: impl Into<SharedString>,
    value_color: Option<Hsla>,
    theme: &ThemePalette,
) -> impl IntoElement {
    div()
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.0))
        .py(px(8.0))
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
                .flex_1()
                .min_w_0()
                .text_right()
                .truncate()
                .font_family(mono_font_family())
                .text_size(px(11.5))
                .text_color(value_color.unwrap_or(theme.text_primary))
                .child(value.into()),
        )
}

pub fn inspector_row(
    label: impl Into<SharedString>,
    value: impl Into<SharedString>,
    value_color: Option<Hsla>,
    theme: &ThemePalette,
) -> impl IntoElement {
    property_row(label, value, value_color, theme)
}

pub fn key_value_row(
    label: impl Into<SharedString>,
    value: impl Into<SharedString>,
    theme: &ThemePalette,
) -> impl IntoElement {
    property_row(label, value, None, theme)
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
        .py(px(8.0))
        .rounded(Tokens::RADIUS_MD)
        .bg(theme.control_bg)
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

/// Interactive step slider with calm neutral track, crisp accent progress, and monospace stops.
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
        .gap(px(6.0))
        .w_full()
        .child(
            div()
                .relative()
                .w_full()
                .h(px(16.0))
                .flex()
                .items_center()
                .child(
                    div()
                        .w_full()
                        .h(px(2.5))
                        .rounded(Tokens::RADIUS_PILL)
                        .bg(theme.border_strong)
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
                        .left(relative(fraction))
                        .ml(px(-6.0))
                        .size(px(12.0))
                        .rounded(Tokens::RADIUS_PILL)
                        .bg(theme.surface)
                        .border_2()
                        .border_color(theme.accent),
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
                        .font_family(mono_font_family())
                        .text_size(px(10.5))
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
        .w_full()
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
                        .text_sm()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.text_primary)
                        .child(label.into()),
                )
                .child(
                    div()
                        .text_xs()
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
