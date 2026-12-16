use gpui::{Hsla, Pixels, WindowAppearance, px, rgb, rgba};
use rustq_core::ThemeMode;

/// Centralized layout and geometry tokens matching RustQ's precision desktop layout.
pub struct Tokens;

impl Tokens {
    pub const TITLEBAR_HEIGHT: Pixels = px(38.0);
    pub const RAIL_WIDTH: Pixels = px(44.0);
    pub const STATUSBAR_HEIGHT: Pixels = px(28.0);
    pub const INVENTORY_WIDTH: Pixels = px(252.0);
    pub const INSPECTOR_WIDTH: Pixels = px(336.0);
    pub const RADIUS_SM: Pixels = px(5.0);
    pub const RADIUS_MD: Pixels = px(7.0);
    pub const RADIUS_LG: Pixels = px(9.0);
}

/// Complete color palette for a single visual theme.
/// Light and Dark themes are independently designed with neutral carbon/porcelain surfaces
/// and disciplined Rust-orange accents.
#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub is_dark: bool,

    // Surfaces
    pub app_bg: Hsla,
    pub titlebar_bg: Hsla,
    pub sidebar_bg: Hsla,
    pub statusbar_bg: Hsla,
    pub terminal_bg: Hsla,
    pub surface: Hsla,
    pub surface_elevated: Hsla,
    pub surface_hover: Hsla,
    pub surface_active: Hsla,
    pub control_bg: Hsla,

    // Hairline borders
    pub border: Hsla,
    pub border_subtle: Hsla,
    pub border_strong: Hsla,

    // Typography
    pub text_primary: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,
    pub text_on_accent: Hsla,

    // Brand Accent (Rust Orange)
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub accent_subtle: Hsla,
    pub accent_border: Hsla,

    // Semantic colors
    pub success: Hsla,
    pub success_subtle: Hsla,
    pub warning: Hsla,
    pub warning_subtle: Hsla,
    pub danger: Hsla,
    pub danger_subtle: Hsla,
    pub info: Hsla,
    pub info_subtle: Hsla,
}

impl ThemePalette {
    /// Resolves the active palette based on user preference and OS window appearance.
    pub fn resolve(mode: ThemeMode, appearance: WindowAppearance) -> Self {
        match mode {
            ThemeMode::Light => Self::light(),
            ThemeMode::Dark => Self::dark(),
            ThemeMode::Auto => match appearance {
                WindowAppearance::Dark | WindowAppearance::VibrantDark => Self::dark(),
                WindowAppearance::Light | WindowAppearance::VibrantLight => Self::light(),
            },
        }
    }

    /// Carbon-black industrial dark theme with Rust orange accents and 1px hairline structure.
    pub fn dark() -> Self {
        Self {
            is_dark: true,
            app_bg: rgb(0x0E0E0E).into(),
            titlebar_bg: rgb(0x0C0C0C).into(),
            sidebar_bg: rgb(0x0E0E0E).into(),
            statusbar_bg: rgb(0x0A0A0A).into(),
            terminal_bg: rgb(0x070707).into(),
            surface: rgb(0x131313).into(),
            surface_elevated: rgb(0x181818).into(),
            surface_hover: rgb(0x1F1F1F).into(),
            surface_active: rgb(0x252525).into(),
            control_bg: rgb(0x111111).into(),

            border: rgb(0x242424).into(),
            border_subtle: rgb(0x1C1C1C).into(),
            border_strong: rgb(0x333333).into(),

            text_primary: rgb(0xF4F4F5).into(),
            text_secondary: rgb(0xA1A1AA).into(),
            text_muted: rgb(0x71717A).into(),
            text_on_accent: rgb(0xFFFFFF).into(),

            accent: rgb(0xE85D04).into(),
            accent_hover: rgb(0xF96B14).into(),
            accent_subtle: rgba(0xE85D0424).into(),
            accent_border: rgba(0xE85D0466).into(),

            success: rgb(0x4ADE80).into(),
            success_subtle: rgba(0x22C55E1C).into(),
            warning: rgb(0xF59E0B).into(),
            warning_subtle: rgba(0xF59E0B1C).into(),
            danger: rgb(0xEF4444).into(),
            danger_subtle: rgba(0xEF44441C).into(),
            info: rgb(0x60A5FA).into(),
            info_subtle: rgba(0x60A5FA1C).into(),
        }
    }

    /// Independently crafted light theme with neutral porcelain surfaces and Rust orange accents.
    pub fn light() -> Self {
        Self {
            is_dark: false,
            app_bg: rgb(0xFAFAFA).into(),
            titlebar_bg: rgb(0xF4F4F5).into(),
            sidebar_bg: rgb(0xF4F4F5).into(),
            statusbar_bg: rgb(0xEFEFF1).into(),
            terminal_bg: rgb(0x111113).into(),
            surface: rgb(0xFFFFFF).into(),
            surface_elevated: rgb(0xF8F8F9).into(),
            surface_hover: rgb(0xECECEE).into(),
            surface_active: rgb(0xE4E4E7).into(),
            control_bg: rgb(0xFFFFFF).into(),

            border: rgb(0xE4E4E7).into(),
            border_subtle: rgb(0xECECEF).into(),
            border_strong: rgb(0xD4D4D8).into(),

            text_primary: rgb(0x09090B).into(),
            text_secondary: rgb(0x52525B).into(),
            text_muted: rgb(0x71717A).into(),
            text_on_accent: rgb(0xFFFFFF).into(),

            accent: rgb(0xEA580C).into(),
            accent_hover: rgb(0xC2410C).into(),
            accent_subtle: rgba(0xEA580C18).into(),
            accent_border: rgba(0xEA580C55).into(),

            success: rgb(0x16A34A).into(),
            success_subtle: rgba(0x16A34A16).into(),
            warning: rgb(0xB45309).into(),
            warning_subtle: rgba(0xB4530916).into(),
            danger: rgb(0xDC2626).into(),
            danger_subtle: rgba(0xDC262616).into(),
            info: rgb(0x0284C7).into(),
            info_subtle: rgba(0x0284C716).into(),
        }
    }
}
