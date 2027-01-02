use gpui::{
    App, BoxShadow, Entity, IntoElement, MouseButton, MouseMoveEvent, Pixels, SharedString, Window,
    div, point, prelude::*, px, relative, rgba,
};

use super::icon;
use crate::text_input::TextInput;
use crate::theme::{ThemePalette, Tokens};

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
        .gap(Tokens::GAP_SM)
        .w_full()
        .pb(px(14.0))
        .border_b_1()
        .border_color(theme.border_subtle)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(Tokens::GAP_MD)
                .child(
                    div()
                        .text_size(Tokens::TEXT_SM)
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
                        .text_size(Tokens::TEXT_XS)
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
        .gap(Tokens::GAP_SM)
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
                        .text_size(Tokens::TEXT_XS)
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

/// Compact editable numeric stepper (minus | typed TextInput | plus) for exact custom quantities.
pub fn numeric_stepper(
    id_prefix: &'static str,
    input: gpui::Entity<crate::text_input::TextInput>,
    input_width: Pixels,
    theme: &ThemePalette,
    on_dec: impl Fn(&mut Window, &mut App) + 'static,
    on_inc: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let hover_bg = theme.surface_hover;
    div()
        .flex()
        .items_center()
        .gap(Tokens::GAP_XS)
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
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .child(icon("icons/minus.svg", px(12.0), theme.text_secondary))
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
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .child(icon("icons/plus.svg", px(12.0), theme.text_secondary))
                .on_click(move |_, window, cx| on_inc(window, cx)),
        )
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
        .rounded(Tokens::RADIUS_MD)
        .bg(theme.sidebar_bg)
        .border_1()
        .border_color(theme.border)
        .flex()
        .items_center()
        .justify_between()
        .gap(Tokens::GAP_MD)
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
                .gap(Tokens::GAP_2XS)
                .child(
                    div()
                        .text_size(Tokens::TEXT_SM)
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
                            .text_size(Tokens::TEXT_XS)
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
        .rounded(Tokens::RADIUS_SM)
        .bg(theme.surface)
        .border_1()
        .border_color(border)
        .flex()
        .items_center()
        .justify_between()
        .gap(Tokens::GAP_SM)
        .when(disabled, |el| el.opacity(0.45))
        .when(!disabled, |el| {
            el.cursor_pointer().hover(move |s| s.bg(hover_bg))
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(Tokens::TEXT_SM)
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
        .rounded(Tokens::RADIUS_SM)
        .bg(bg)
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
                .items_center()
                .gap(Tokens::GAP_SM)
                .child(
                    div()
                        .text_size(Tokens::TEXT_SM)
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
                            .text_size(Tokens::TEXT_XS)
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
