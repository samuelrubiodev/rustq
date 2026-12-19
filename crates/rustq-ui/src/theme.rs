use gpui::{Hsla, Pixels, WindowAppearance, px, rgb, rgba};
use rustq_core::ThemeMode;

/// Centralized layout and geometry tokens for RustQ's native workstation shell.
pub struct Tokens;

impl Tokens {
    pub const TITLEBAR_HEIGHT: Pixels = px(38.0);
    pub const INVENTORY_WIDTH: Pixels = px(252.0);
    pub const CONFIG_CANVAS_MAX_W: Pixels = px(760.0);
    pub const PREFS_CANVAS_MAX_W: Pixels = px(860.0);
    pub const ACTION_DOCK_HEIGHT: Pixels = px(56.0);
    pub const RADIUS_SM: Pixels = px(4.0);
    pub const RADIUS_MD: Pixels = px(6.0);
    pub const RADIUS_LG: Pixels = px(8.0);
    pub const RADIUS_PILL: Pixels = px(999.0);
}

/// Returns the platform-appropriate monospace font family for technical values, paths, and CLI previews.
pub fn mono_font_family() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "Consolas"
    }
    #[cfg(target_os = "macos")]
    {
        "Menlo"
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        "monospace"
    }
}

/// Complete color palette for a single visual theme.
/// Light and Dark themes are independently engineered using stepped graphite/cool-stone surfaces
/// and a surgical Precision Steel-Cobalt accent with verified WCAG contrast.
#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub is_dark: bool,

    // Surfaces (3-tier stepped workstation ramp)
    pub app_bg: Hsla,
    pub titlebar_bg: Hsla,
    pub sidebar_bg: Hsla,
    pub statusbar_bg: Hsla,
    pub terminal_bg: Hsla,
    pub surface: Hsla,
    pub surface_elevated: Hsla,
    pub surface_hover: Hsla,
    pub surface_active: Hsla,
    pub surface_selected: Hsla,
    pub control_bg: Hsla,

    // Hairline & control borders
    pub border: Hsla,
    pub border_subtle: Hsla,
    pub border_strong: Hsla,

    // Typography
    pub text_primary: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,
    pub text_on_accent: Hsla,

    // Surgical Accent (Precision Steel-Cobalt)
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub accent_subtle: Hsla,
    pub accent_border: Hsla,

    // Semantic colors (reserved strictly for live state & diagnostics)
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

    /// Obsidian-slate industrial dark theme with stepped neutral surfaces and Steel-Cobalt accent.
    pub fn dark() -> Self {
        Self {
            is_dark: true,
            app_bg: rgb(0x111318).into(),
            titlebar_bg: rgb(0x14171D).into(),
            sidebar_bg: rgb(0x161920).into(),
            statusbar_bg: rgb(0x14171D).into(),
            terminal_bg: rgb(0x0B0D11).into(),
            surface: rgb(0x1C2029).into(),
            surface_elevated: rgb(0x232834).into(),
            surface_hover: rgb(0x202530).into(),
            surface_active: rgb(0x272D3B).into(),
            surface_selected: rgb(0x1E2A3B).into(),
            control_bg: rgb(0x161920).into(),

            border: rgb(0x2A3140).into(),
            border_subtle: rgb(0x222733).into(),
            border_strong: rgb(0x465166).into(),

            text_primary: rgb(0xE6EAF0).into(),
            text_secondary: rgb(0xB0B8C7).into(),
            text_muted: rgb(0x8893A7).into(),
            text_on_accent: rgb(0x0B1220).into(),

            accent: rgb(0x66A3F0).into(),
            accent_hover: rgb(0x7FB3F5).into(),
            accent_subtle: rgba(0x66A3F022).into(),
            accent_border: rgba(0x66A3F066).into(),

            success: rgb(0x4AC285).into(),
            success_subtle: rgba(0x4AC2851E).into(),
            warning: rgb(0xE0B354).into(),
            warning_subtle: rgba(0xE0B3541E).into(),
            danger: rgb(0xF07178).into(),
            danger_subtle: rgba(0xF071781E).into(),
            info: rgb(0x66A3F0).into(),
            info_subtle: rgba(0x66A3F01E).into(),
        }
    }

    /// Crisp cool-stone light theme with high-contrast ink and Precision Steel-Cobalt accent.
    pub fn light() -> Self {
        Self {
            is_dark: false,
            app_bg: rgb(0xF6F7F9).into(),
            titlebar_bg: rgb(0xEEF0F4).into(),
            sidebar_bg: rgb(0xECEEF2).into(),
            statusbar_bg: rgb(0xEEF0F4).into(),
            terminal_bg: rgb(0x141820).into(),
            surface: rgb(0xFFFFFF).into(),
            surface_elevated: rgb(0xFFFFFF).into(),
            surface_hover: rgb(0xE4E7ED).into(),
            surface_active: rgb(0xDCE1EA).into(),
            surface_selected: rgb(0xDFE9F6).into(),
            control_bg: rgb(0xF1F3F7).into(),

            border: rgb(0xD8DDE6).into(),
            border_subtle: rgb(0xE5E8EE).into(),
            border_strong: rgb(0x768094).into(),

            text_primary: rgb(0x141820).into(),
            text_secondary: rgb(0x434C5E).into(),
            text_muted: rgb(0x5A6478).into(),
            text_on_accent: rgb(0xFFFFFF).into(),

            accent: rgb(0x1C5FAD).into(),
            accent_hover: rgb(0x164F91).into(),
            accent_subtle: rgba(0x1C5FAD18).into(),
            accent_border: rgba(0x1C5FAD55).into(),

            success: rgb(0x1B7A4B).into(),
            success_subtle: rgba(0x1B7A4B16).into(),
            warning: rgb(0x966308).into(),
            warning_subtle: rgba(0x96630816).into(),
            danger: rgb(0xB82C35).into(),
            danger_subtle: rgba(0xB82C3516).into(),
            info: rgb(0x1C5FAD).into(),
            info_subtle: rgba(0x1C5FAD16).into(),
        }
    }
}
