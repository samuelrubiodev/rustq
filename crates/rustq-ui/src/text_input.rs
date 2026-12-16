use gpui::{
    App, Context, FocusHandle, Focusable, KeyDownEvent, MouseButton, Render, SharedString, Window,
    div, prelude::*, px,
};

use crate::theme::{ThemePalette, Tokens};

type ChangeCallback = Box<dyn Fn(&str, &mut Window, &mut App)>;

/// Minimalist, focused single-line text input built directly on GPUI 0.3.0.
pub struct TextInput {
    id: SharedString,
    focus_handle: FocusHandle,
    value: String,
    placeholder: String,
    right_suffix: Option<String>,
    compact: bool,
    numeric_only: bool,
    numeric_pill: bool,
    theme: ThemePalette,
    max_len: usize,
    on_change: Option<ChangeCallback>,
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
            numeric_only: false,
            numeric_pill: false,
            theme,
            max_len: 80,
            on_change: None,
        }
    }

    pub fn with_compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }

    pub fn with_numeric_pill(mut self, unit: impl Into<String>) -> Self {
        self.numeric_only = true;
        self.numeric_pill = true;
        self.max_len = 5;
        self.right_suffix = Some(unit.into());
        self
    }

    pub fn with_on_change(mut self, cb: impl Fn(&str, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Box::new(cb));
        self
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn set_value(&mut self, value: impl Into<String>, cx: &mut Context<Self>) {
        let next = value.into();
        if self.value != next {
            self.value = next;
            cx.notify();
        }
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

    fn accepts_char(&self, ch: char) -> bool {
        if ch.is_control() {
            return false;
        }
        if self.numeric_only {
            ch.is_ascii_digit()
        } else {
            true
        }
    }

    fn emit_change(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(cb) = &self.on_change {
            cb(&self.value, window, cx);
        }
    }

    fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let mods = &event.keystroke.modifiers;

        if (mods.control || mods.platform) && key.eq_ignore_ascii_case("v") {
            if let Some(item) = cx.read_from_clipboard()
                && let Some(text) = item.text()
            {
                let mut changed = false;
                for ch in text.chars() {
                    if self.accepts_char(ch) && self.value.chars().count() < self.max_len {
                        self.value.push(ch);
                        changed = true;
                    }
                }
                if changed {
                    self.emit_change(window, cx);
                    cx.notify();
                }
            }
            return;
        }

        if (mods.control || mods.platform) && key.eq_ignore_ascii_case("a") {
            if !self.value.is_empty() {
                self.value.clear();
                self.emit_change(window, cx);
                cx.notify();
            }
            return;
        }

        match key {
            "backspace" => {
                if self.value.pop().is_some() {
                    self.emit_change(window, cx);
                    cx.notify();
                }
            }
            "escape" => {}
            _ => {
                if mods.control || mods.alt || mods.platform {
                    return;
                }
                if let Some(ref key_char) = event.keystroke.key_char {
                    let mut changed = false;
                    for ch in key_char.chars() {
                        if self.accepts_char(ch) && self.value.chars().count() < self.max_len {
                            self.value.push(ch);
                            changed = true;
                        }
                    }
                    if changed {
                        self.emit_change(window, cx);
                        cx.notify();
                    }
                } else if !self.numeric_only
                    && key == "space"
                    && self.value.chars().count() < self.max_len
                {
                    self.value.push(' ');
                    self.emit_change(window, cx);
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

        let height = if self.numeric_pill || self.compact {
            px(30.0)
        } else {
            px(42.0)
        };
        let px_pad = if self.numeric_pill {
            px(9.0)
        } else if self.compact {
            px(8.0)
        } else {
            px(14.0)
        };
        let border_color = if focused {
            theme.accent
        } else if self.compact && !self.numeric_pill {
            gpui::transparent_black()
        } else {
            theme.border
        };
        let bg_color = if self.compact && !self.numeric_pill {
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
            .rounded(if self.numeric_pill {
                Tokens::RADIUS_SM
            } else {
                Tokens::RADIUS_MD
            })
            .bg(bg_color)
            .border_1()
            .border_color(border_color)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(6.0))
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
                    .when(self.compact || self.numeric_pill, |el| el.text_xs())
                    .when(!self.compact && !self.numeric_pill, |el| el.text_sm())
                    .when(self.numeric_pill && !is_empty, |el| {
                        el.font_weight(gpui::FontWeight::BOLD)
                    })
                    .text_color(if is_empty {
                        theme.text_muted
                    } else {
                        theme.text_primary
                    })
                    .child(display_text)
                    .when(focused, |el| {
                        el.child(div().ml(px(1.5)).w(px(1.5)).h(px(13.0)).bg(theme.accent))
                    }),
            )
            .when_some(self.right_suffix.clone(), |el, suffix| {
                el.child(
                    div()
                        .flex_shrink_0()
                        .text_size(px(11.0))
                        .text_color(theme.text_muted)
                        .child(suffix),
                )
            })
    }
}
