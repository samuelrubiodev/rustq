use gpui::{
    App, Context, FocusHandle, Focusable, KeyDownEvent, MouseButton, Render, SharedString, Window,
    div, prelude::*, px,
};

use crate::theme::{ThemePalette, Tokens};

/// Minimalist, focused single-line text input built directly on GPUI 0.3.0.
pub struct TextInput {
    id: SharedString,
    focus_handle: FocusHandle,
    value: String,
    placeholder: String,
    right_suffix: Option<String>,
    compact: bool,
    theme: ThemePalette,
    max_len: usize,
}

impl TextInput {
    pub fn new(
        id: impl Into<SharedString>,
        initial: impl Into<String>,
        placeholder: impl Into<String>,
        theme: ThemePalette,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            id: id.into(),
            focus_handle: cx.focus_handle(),
            value: initial.into(),
            placeholder: placeholder.into(),
            right_suffix: None,
            compact: false,
            theme,
            max_len: 80,
        }
    }

    pub fn with_compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn set_value(&mut self, value: impl Into<String>, cx: &mut Context<Self>) {
        self.value = value.into();
        cx.notify();
    }

    pub fn set_placeholder(&mut self, placeholder: impl Into<String>, cx: &mut Context<Self>) {
        let next = placeholder.into();
        if self.placeholder != next {
            self.placeholder = next;
            cx.notify();
        }
    }

    pub fn set_right_suffix(&mut self, suffix: Option<String>) {
        self.right_suffix = suffix;
    }

    pub fn set_theme(&mut self, theme: ThemePalette) {
        self.theme = theme;
    }

    fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let mods = &event.keystroke.modifiers;

        if (mods.control || mods.platform) && key.eq_ignore_ascii_case("v") {
            if let Some(item) = cx.read_from_clipboard()
                && let Some(text) = item.text()
            {
                for ch in text.chars() {
                    if !ch.is_control() && self.value.chars().count() < self.max_len {
                        self.value.push(ch);
                    }
                }
                cx.notify();
            }
            return;
        }

        if (mods.control || mods.platform) && key.eq_ignore_ascii_case("a") {
            self.value.clear();
            cx.notify();
            return;
        }

        match key {
            "backspace" => {
                self.value.pop();
                cx.notify();
            }
            "escape" => {}
            _ => {
                if mods.control || mods.alt || mods.platform {
                    return;
                }
                if let Some(ref key_char) = event.keystroke.key_char {
                    for ch in key_char.chars() {
                        if !ch.is_control() && self.value.chars().count() < self.max_len {
                            self.value.push(ch);
                        }
                    }
                    cx.notify();
                } else if key == "space" && self.value.chars().count() < self.max_len {
                    self.value.push(' ');
                    cx.notify();
                }
            }
        }
    }
}

impl Focusable for TextInput {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus_handle.is_focused(window);
        let theme = &self.theme;
        let is_empty = self.value.is_empty();
        let display_text = if is_empty {
            self.placeholder.clone()
        } else {
            self.value.clone()
        };

        let height = if self.compact { px(30.0) } else { px(42.0) };
        let px_pad = if self.compact { px(8.0) } else { px(14.0) };
        let border_color = if focused {
            theme.accent
        } else if self.compact {
            gpui::transparent_black()
        } else {
            theme.border
        };
        let bg_color = if self.compact {
            gpui::transparent_black()
        } else {
            theme.control_bg
        };

        div()
            .id(self.id.clone())
            .track_focus(&self.focus_handle)
            .w_full()
            .min_w_0()
            .h(height)
            .px(px_pad)
            .rounded(Tokens::RADIUS_MD)
            .bg(bg_color)
            .border_1()
            .border_color(border_color)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(10.0))
            .overflow_hidden()
            .cursor_text()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    window.focus(&this.focus_handle, cx);
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(Self::handle_key_down))
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .when(self.compact, |el| el.text_xs())
                    .when(!self.compact, |el| el.text_sm())
                    .text_color(if is_empty {
                        theme.text_muted
                    } else {
                        theme.text_primary
                    })
                    .child(display_text)
                    .when(focused, |el| {
                        el.child(div().ml(px(2.0)).w(px(1.5)).h(px(15.0)).bg(theme.accent))
                    }),
            )
            .when_some(self.right_suffix.clone(), |el, suffix| {
                el.child(
                    div()
                        .flex_shrink_0()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child(suffix),
                )
            })
    }
}
