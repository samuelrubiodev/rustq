mod buttons;
mod controls;
mod feedback;
mod layout;

pub use buttons::*;
pub use controls::*;
pub use feedback::*;
pub use layout::*;

use gpui::{
    App, Context, Hsla, IntoElement, Pixels, SharedString, Window, div, prelude::*, px, svg,
};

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

/// Lightweight single-line tooltip surface reused across icon buttons and hint triggers.
pub struct SimpleTooltip {
    text: SharedString,
    bg: Hsla,
    border: Hsla,
    fg: Hsla,
}

impl SimpleTooltip {
    pub fn new(text: impl Into<SharedString>, bg: Hsla, border: Hsla, fg: Hsla) -> Self {
        Self {
            text: text.into(),
            bg,
            border,
            fg,
        }
    }
}

impl gpui::Render for SimpleTooltip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(8.0))
            .py(px(4.0))
            .rounded(Tokens::RADIUS_SM)
            .bg(self.bg)
            .border_1()
            .border_color(self.border)
            .text_size(Tokens::TEXT_XS)
            .text_color(self.fg)
            .child(self.text.clone())
    }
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
