use gpui::{Hsla, Pixels, WindowAppearance, px, rgb, rgba};
use rustq_core::ThemeMode;

/// Centralized layout and geometry tokens for consistent spacing and proportions.
pub struct Tokens;

impl Tokens {
    pub const TITLEBAR_HEIGHT: Pixels = px(40.0);
    pub const SIDEBAR_WIDTH: Pixels = px(236.0);
    pub const RADIUS_SM: Pixels = px(6.0);
    pub const RADIUS_MD: Pixels = px(10.0);
    pub const RADIUS_LG: Pixels = px(14.0);
}

/// Complete color palette for a single visual theme.
/// Light and Dark themes are independently designed rather than color-inverted.
#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub is_dark: bool,

    // Surfaces
    pub app_bg: Hsla,
    pub titlebar_bg: Hsla,
    pub sidebar_bg: Hsla,
    pub surface: Hsla,
    pub surface_elevated: Hsla,
    pub surface_hover: Hsla,
    pub surface_active: Hsla,
    pub control_bg: Hsla,

    // Borders
    pub border: Hsla,
    pub border_subtle: Hsla,
    pub border_strong: Hsla,

    // Typography
    pub text_primary: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,
    pub text_on_accent: Hsla,

    // Brand Accent (Crisp Slate-Indigo)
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

    /// Carefully balanced dark theme inspired by Linear, Zed, and Raycast.
    pub fn dark() -> Self {
        Self {
            is_dark: true,
            app_bg: rgb(0x0D0F12).into(),
            titlebar_bg: rgb(0x101318).into(),
            sidebar_bg: rgb(0x111419).into(),
            surface: rgb(0x161A20).into(),
            surface_elevated: rgb(0x1B2028).into(),
            surface_hover: rgb(0x212731).into(),
            surface_active: rgb(0x272E3A).into(),
            control_bg: rgb(0x12151B).into(),

            border: rgb(0x262C36).into(),
            border_subtle: rgb(0x1D222B).into(),
            border_strong: rgb(0x363F4D).into(),

            text_primary: rgb(0xF3F5F8).into(),
            text_secondary: rgb(0xA4AEBC).into(),
            text_muted: rgb(0x6E7887).into(),
            text_on_accent: rgb(0xFFFFFF).into(),

            accent: rgb(0x6366F1).into(),
            accent_hover: rgb(0x7477F5).into(),
            accent_subtle: rgba(0x6366F124).into(),
            accent_border: rgba(0x6366F155).into(),

            success: rgb(0x22C55E).into(),
            success_subtle: rgba(0x22C55E1F).into(),
            warning: rgb(0xF59E0B).into(),
            warning_subtle: rgba(0xF59E0B1F).into(),
            danger: rgb(0xF43F5E).into(),
            danger_subtle: rgba(0xF43F5E1F).into(),
            info: rgb(0x38BDF8).into(),
            info_subtle: rgba(0x38BDF81F).into(),
        }
    }

    /// Independently crafted light theme with crisp porcelain surfaces and refined slate contrast.
    pub fn light() -> Self {
        Self {
            is_dark: false,
            app_bg: rgb(0xF7F8FA).into(),
            titlebar_bg: rgb(0xF1F3F6).into(),
            sidebar_bg: rgb(0xF2F4F7).into(),
            surface: rgb(0xFFFFFF).into(),
            surface_elevated: rgb(0xFFFFFF).into(),
            surface_hover: rgb(0xEAECEF).into(),
            surface_active: rgb(0xE1E5EB).into(),
            control_bg: rgb(0xF4F6F9).into(),

            border: rgb(0xE2E6EC).into(),
            border_subtle: rgb(0xECEFF4).into(),
            border_strong: rgb(0xCBD2DC).into(),

            text_primary: rgb(0x111318).into(),
            text_secondary: rgb(0x4B5565).into(),
            text_muted: rgb(0x7B8494).into(),
            text_on_accent: rgb(0xFFFFFF).into(),

            accent: rgb(0x4F46E5).into(),
            accent_hover: rgb(0x4338CA).into(),
            accent_subtle: rgba(0x4F46E518).into(),
            accent_border: rgba(0x4F46E548).into(),

            success: rgb(0x15803D).into(),
            success_subtle: rgba(0x15803D16).into(),
            warning: rgb(0xB45309).into(),
            warning_subtle: rgba(0xB4530916).into(),
            danger: rgb(0xBE123C).into(),
            danger_subtle: rgba(0xBE123C16).into(),
            info: rgb(0x0369A1).into(),
            info_subtle: rgba(0x0369A116).into(),
        }
    }
}
