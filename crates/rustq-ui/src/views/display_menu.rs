use std::time::Duration;

use gpui::{
    Animation, AnimationExt, Div, IntoElement, MouseButton, SharedString, Window, div,
    ease_out_quint, prelude::*, px, rgba,
};

use crate::components::icon;
use crate::theme::{ThemePalette, Tokens};

/// Height of the idle top bezel strip sitting outside the VNC framebuffer (0 px overlap).
pub const TOP_MENU_BEZEL_HEIGHT: f32 = 20.0;

/// Grace period before collapsing the top floating menu after the pointer leaves.
pub const TOP_MENU_HIDE_DELAY: Duration = Duration::from_millis(300);

/// Categories exposed in the collapsible top display menu.
/// Future controls (ISO, Audio, Shared folders, USB, Screenshots) register inside the
/// matching category in [`build_category_items`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayMenuCategory {
    Input,
    Display,
    Devices,
}

impl DisplayMenuCategory {
    pub const ALL: [Self; 3] = [Self::Input, Self::Display, Self::Devices];

    pub fn icon_path(self) -> &'static str {
        match self {
            Self::Input => "icons/keyboard.svg",
            Self::Display => "icons/monitor.svg",
            Self::Devices => "icons/cpu.svg",
        }
    }

    pub fn id_slug(self) -> &'static str {
        match self {
            Self::Input => "input",
            Self::Display => "display",
            Self::Devices => "devices",
        }
    }
}

/// Type-erased click handler for top display menu rows.
pub type DisplayMenuClickHandler = Box<dyn Fn(&mut Window, &mut gpui::App) + 'static>;

/// Type-erased hover handler for the top display menu strip and floating panel.
pub type DisplayMenuHoverHandler = Box<dyn Fn(bool, &mut Window, &mut gpui::App) + 'static>;

/// Type-erased handler invoked when a category pill button is clicked.
pub type DisplayMenuCategoryHandler =
    Box<dyn Fn(DisplayMenuCategory, &mut Window, &mut gpui::App) + 'static>;

/// Declarative item rendered inside a category popover.
pub enum DisplayMenuItem {
    Toggle {
        id: String,
        icon_path: &'static str,
        label: String,
        active: bool,
        on_click: DisplayMenuClickHandler,
    },
    Action {
        id: String,
        icon_path: &'static str,
        label: String,
        on_click: DisplayMenuClickHandler,
    },
}

/// Localized labels for the top display menu categories and their items.
pub struct DisplayMenuLabels {
    pub input_category: String,
    pub display_category: String,
    pub devices_category: String,
    pub ctrl_alt_del: String,
    pub auto_resize: String,
    pub clipboard: String,
}

impl DisplayMenuLabels {
    pub fn category_label(&self, category: DisplayMenuCategory) -> &str {
        match category {
            DisplayMenuCategory::Input => &self.input_category,
            DisplayMenuCategory::Display => &self.display_category,
            DisplayMenuCategory::Devices => &self.devices_category,
        }
    }
}

/// Runtime state needed to render the shared collapsible top display menu.
pub struct DisplayMenuState<'a> {
    pub id_prefix: &'static str,
    pub anim_id: &'static str,
    pub expanded: bool,
    pub active_category: Option<DisplayMenuCategory>,
    pub anim_epoch: u64,
    pub auto_resize: bool,
    pub clipboard_sharing: bool,
    pub theme: &'a ThemePalette,
}

/// Interaction callbacks for the collapsible top display menu.
pub struct DisplayMenuCallbacks {
    pub on_hover: DisplayMenuHoverHandler,
    pub on_select_category: DisplayMenuCategoryHandler,
    pub on_send_cad: DisplayMenuClickHandler,
    pub on_toggle_auto_resize: DisplayMenuClickHandler,
    pub on_toggle_clipboard: DisplayMenuClickHandler,
}

fn category_has_active_feature(
    category: DisplayMenuCategory,
    state: &DisplayMenuState<'_>,
) -> bool {
    match category {
        DisplayMenuCategory::Input => false,
        DisplayMenuCategory::Display => state.auto_resize,
        DisplayMenuCategory::Devices => state.clipboard_sharing,
    }
}

fn build_category_items(
    category: DisplayMenuCategory,
    state: &DisplayMenuState<'_>,
    labels: &DisplayMenuLabels,
    on_send_cad: DisplayMenuClickHandler,
    on_toggle_auto_resize: DisplayMenuClickHandler,
    on_toggle_clipboard: DisplayMenuClickHandler,
) -> Vec<DisplayMenuItem> {
    match category {
        DisplayMenuCategory::Input => vec![DisplayMenuItem::Action {
            id: format!("{}-cad", state.id_prefix),
            icon_path: "icons/keyboard.svg",
            label: labels.ctrl_alt_del.clone(),
            on_click: on_send_cad,
        }],
        DisplayMenuCategory::Display => vec![DisplayMenuItem::Toggle {
            id: format!("{}-auto-resize", state.id_prefix),
            icon_path: "icons/monitor.svg",
            label: labels.auto_resize.clone(),
            active: state.auto_resize,
            on_click: on_toggle_auto_resize,
        }],
        DisplayMenuCategory::Devices => vec![DisplayMenuItem::Toggle {
            id: format!("{}-clipboard", state.id_prefix),
            icon_path: "icons/clipboard.svg",
            label: labels.clipboard.clone(),
            active: state.clipboard_sharing,
            on_click: on_toggle_clipboard,
        }],
    }
}

/// Renders the thin `20 px` top bezel handle placed directly above the VNC framebuffer.
/// When `capture_hint` is `Some`, a discreet active-input indicator sits in the right corner.
pub fn render_top_menu_strip(
    id_prefix: &'static str,
    menu_visible: bool,
    capture_hint: Option<SharedString>,
    theme: &ThemePalette,
    on_hover: impl Fn(bool, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let pill_fg = theme.pill_float_fg;
    let success = theme.success;
    let strip_id = SharedString::from(format!("{id_prefix}-strip"));
    let group_name = SharedString::from(format!("{id_prefix}-strip-group"));

    let capture_indicator = capture_hint.map(|hint| {
        div()
            .absolute()
            .right(px(10.0))
            .top_0()
            .bottom_0()
            .flex()
            .items_center()
            .gap(Tokens::GAP_XS)
            .child(
                div()
                    .size(px(5.0))
                    .rounded(Tokens::RADIUS_PILL)
                    .bg(success)
                    .flex_shrink_0(),
            )
            .child(
                div()
                    .text_size(Tokens::TEXT_XS)
                    .text_color(pill_fg.opacity(0.68))
                    .child(hint),
            )
    });

    if menu_visible {
        div()
            .id(strip_id)
            .relative()
            .w_full()
            .h(px(TOP_MENU_BEZEL_HEIGHT))
            .flex_shrink_0()
            .bg(theme.bezel_bg)
            .border_b_1()
            .border_color(theme.pill_float_border.opacity(0.45))
            .flex()
            .items_center()
            .justify_center()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_hover(move |hovered, window, cx| on_hover(*hovered, window, cx))
            .child(
                div()
                    .w(px(44.0))
                    .h(px(3.0))
                    .rounded(Tokens::RADIUS_PILL)
                    .bg(pill_fg.opacity(0.45)),
            )
            .when_some(capture_indicator, |el, indicator| el.child(indicator))
            .into_any_element()
    } else {
        div()
            .id(strip_id)
            .group(group_name.clone())
            .relative()
            .w_full()
            .h(px(TOP_MENU_BEZEL_HEIGHT))
            .flex_shrink_0()
            .bg(theme.bezel_bg)
            .border_b_1()
            .border_color(theme.pill_float_border.opacity(0.45))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.bg(rgba(0xFFFFFF0A)))
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_hover(move |hovered, window, cx| {
                if *hovered {
                    on_hover(true, window, cx);
                }
            })
            .child(
                div()
                    .w(px(44.0))
                    .h(px(3.0))
                    .rounded(Tokens::RADIUS_PILL)
                    .bg(pill_fg.opacity(0.32))
                    .group_hover(group_name, |s| s.bg(pill_fg.opacity(0.72))),
            )
            .when_some(capture_indicator, |el, indicator| el.child(indicator))
            .into_any_element()
    }
}

/// Renders the floating top pill (`Input ▾ | Display ▾ | Devices ▾`) and its active downward popover.
/// Returns `None` when the menu is collapsed and no category is open.
pub fn render_top_menu_overlay(
    state: DisplayMenuState<'_>,
    labels: DisplayMenuLabels,
    callbacks: DisplayMenuCallbacks,
) -> Option<Div> {
    let menu_visible = state.expanded || state.active_category.is_some();
    if !menu_visible {
        return None;
    }

    let theme = state.theme;
    let pill_fg = theme.pill_float_fg;
    let hover_bg: gpui::Hsla = rgba(0xFFFFFF1A).into();
    let active_bg: gpui::Hsla = rgba(0xFFFFFF29).into();
    let on_select = std::rc::Rc::new(callbacks.on_select_category);

    let mut pill = div()
        .flex()
        .items_center()
        .gap(Tokens::GAP_2XS)
        .px(px(5.0))
        .py(px(3.0))
        .rounded(Tokens::RADIUS_PILL)
        .bg(theme.pill_float_bg)
        .border_1()
        .border_color(theme.pill_float_border)
        .shadow(theme.shadow_float_pill());

    for (idx, category) in DisplayMenuCategory::ALL.into_iter().enumerate() {
        if idx > 0 {
            pill = pill.child(
                div()
                    .w(px(1.0))
                    .h(px(14.0))
                    .mx(px(2.0))
                    .bg(theme.pill_float_border)
                    .flex_shrink_0(),
            );
        }

        let is_open = state.active_category == Some(category);
        let has_active = category_has_active_feature(category, &state);
        let btn_bg = if is_open {
            active_bg
        } else {
            gpui::transparent_black()
        };
        let fg = if is_open {
            pill_fg
        } else {
            pill_fg.opacity(0.92)
        };
        let on_select_btn = on_select.clone();
        let cat_label = labels.category_label(category).to_string();
        let cat_id = SharedString::from(format!("{}-cat-{}", state.id_prefix, category.id_slug()));

        pill = pill.child(
            div()
                .id(cat_id)
                .px(px(10.0))
                .py(px(5.0))
                .rounded(Tokens::RADIUS_PILL)
                .bg(btn_bg)
                .flex()
                .items_center()
                .gap(Tokens::GAP_XS)
                .text_size(Tokens::TEXT_XS)
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(fg)
                .cursor_pointer()
                .whitespace_nowrap()
                .hover(move |s| s.bg(if is_open { active_bg } else { hover_bg }))
                .child(icon(category.icon_path(), px(12.5), fg))
                .child(cat_label)
                .when(has_active, |el| {
                    el.child(
                        div()
                            .size(px(4.5))
                            .rounded(Tokens::RADIUS_PILL)
                            .bg(theme.accent)
                            .flex_shrink_0(),
                    )
                })
                .child(icon(
                    if is_open {
                        "icons/chevron-up.svg"
                    } else {
                        "icons/chevron-down.svg"
                    },
                    px(10.5),
                    fg.opacity(0.75),
                ))
                .on_click(move |_, window, cx| on_select_btn(category, window, cx)),
        );
    }

    let animated_pill = pill.with_animation(
        (state.anim_id, state.anim_epoch),
        Animation::new(Duration::from_millis(160)).with_easing(ease_out_quint()),
        |el, delta| el.opacity(delta).relative().top(px(-10.0 * (1.0 - delta))),
    );

    let popover = state.active_category.map(|category| {
        let items = build_category_items(
            category,
            &state,
            &labels,
            callbacks.on_send_cad,
            callbacks.on_toggle_auto_resize,
            callbacks.on_toggle_clipboard,
        );
        div()
            .mt(px(6.0))
            .child(render_category_popover(items, theme))
    });

    let on_hover = callbacks.on_hover;
    let panel_id = SharedString::from(format!("{}-panel", state.id_prefix));

    // Transparent 6 px top padding bridges the pointer path from the bezel strip down to the pill.
    Some(
        div()
            .absolute()
            .top(px(0.0))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(
                div()
                    .id(panel_id)
                    .pt(px(6.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .occlude()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_hover(move |hovered, window, cx| on_hover(*hovered, window, cx))
                    .child(animated_pill)
                    .when_some(popover, |el, p| el.child(p)),
            ),
    )
}

fn render_category_popover(items: Vec<DisplayMenuItem>, theme: &ThemePalette) -> Div {
    let mut panel = div()
        .w(px(236.0))
        .p(px(6.0))
        .rounded(Tokens::RADIUS_LG)
        .bg(theme.surface_elevated)
        .border_1()
        .border_color(theme.border_strong)
        .shadow(theme.shadow_popover())
        .flex()
        .flex_col()
        .gap(Tokens::GAP_2XS)
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());

    for item in items {
        panel = panel.child(match item {
            DisplayMenuItem::Toggle {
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
                let row_hover = theme.surface_hover;

                div()
                    .id(SharedString::from(id))
                    .w_full()
                    .px(px(8.0))
                    .py(px(7.0))
                    .rounded(Tokens::RADIUS_SM)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(Tokens::GAP_SM)
                    .cursor_pointer()
                    .hover(move |s| s.bg(row_hover))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(Tokens::GAP_SM)
                            .min_w_0()
                            .flex_1()
                            .child(icon(icon_path, px(14.0), icon_color))
                            .child(
                                div()
                                    .text_size(Tokens::TEXT_SM)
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
            DisplayMenuItem::Action {
                id,
                icon_path,
                label,
                on_click,
            } => {
                let row_hover = theme.surface_hover;
                div()
                    .id(SharedString::from(id))
                    .w_full()
                    .px(px(8.0))
                    .py(px(7.0))
                    .rounded(Tokens::RADIUS_SM)
                    .flex()
                    .items_center()
                    .gap(Tokens::GAP_SM)
                    .cursor_pointer()
                    .hover(move |s| s.bg(row_hover))
                    .child(icon(icon_path, px(14.0), theme.text_secondary))
                    .child(
                        div()
                            .text_size(Tokens::TEXT_SM)
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.text_primary)
                            .truncate()
                            .child(label),
                    )
                    .on_click(move |_, window, cx| on_click(window, cx))
                    .into_any_element()
            }
        });
    }

    panel
}
