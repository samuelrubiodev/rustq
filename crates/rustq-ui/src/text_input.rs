use gpui::{
    App, Context, FocusHandle, Focusable, KeyDownEvent, MouseButton, Render, Window, div,
    prelude::*, px,
};

use crate::theme::{ThemePalette, Tokens};

/// Minimalist, focused single-line text input built directly on GPUI 0.3.0.
pub struct TextInput {
    focus_handle: FocusHandle,
    value: String,
    placeholder: String,
    theme: ThemePalette,
    max_len: usize,
}

impl TextInput {
    pub fn new(
        initial: impl Into<String>,
        placeholder: impl Into<String>,
        theme: ThemePalette,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            value: initial.into(),
            placeholder: placeholder.into(),
            theme,
            max_len: 80,
        }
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

        div()
            .id("rustq-text-input")
            .track_focus(&self.focus_handle)
            .w_full()
            .h(px(36.0))
            .px(px(12.0))
            .rounded(Tokens::RADIUS_SM)
            .bg(theme.control_bg)
            .border_1()
            .border_color(if focused { theme.accent } else { theme.border })
            .flex()
            .items_center()
            .text_sm()
            .text_color(if is_empty {
                theme.text_muted
            } else {
                theme.text_primary
            })
            .cursor_text()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    window.focus(&this.focus_handle, cx);
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(Self::handle_key_down))
            .child(display_text)
            .when(focused, |el| {
                el.child(div().ml(px(2.0)).w(px(1.5)).h(px(15.0)).bg(theme.accent))
            })
    }
}
