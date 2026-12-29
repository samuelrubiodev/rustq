use gpui::{BoxShadow, Hsla, Pixels, WindowAppearance, point, px, rgb, rgba};
use rustq_core::ThemeMode;

/// Centralized layout and geometry tokens matching RustQ's v2 spatial workstation design.
pub struct Tokens;

impl Tokens {
    pub const CHROME_HEIGHT: Pixels = px(30.0);
    pub const SIDEBAR_WIDTH: Pixels = px(252.0);
    pub const WINDOW_PADDING: Pixels = px(10.0);
    pub const WORKSPACE_GAP: Pixels = px(14.0);
    pub const HEADER_MIN_HEIGHT: Pixels = px(50.0);

    // Typography scale
    pub const TEXT_XS: Pixels = px(11.0);
    pub const TEXT_SM: Pixels = px(12.5);
    pub const TEXT_MD: Pixels = px(14.0);
    pub const TEXT_LG: Pixels = px(20.0);

    // Spacing scale
    pub const GAP_2XS: Pixels = px(2.0);
    pub const GAP_XS: Pixels = px(4.0);
    pub const GAP_SM: Pixels = px(8.0);
    pub const GAP_MD: Pixels = px(12.0);
    pub const GAP_LG: Pixels = px(16.0);
    pub const GAP_XL: Pixels = px(24.0);

    // Page geometry
    pub const PAGE_PAD_X: Pixels = px(24.0);
    pub const PAGE_PAD_Y: Pixels = px(20.0);
    pub const CONTENT_MAX_W: Pixels = px(880.0);

    // Border radii
    pub const RADIUS_SM: Pixels = px(6.0);
    pub const RADIUS_MD: Pixels = px(8.0);
    pub const RADIUS_LG: Pixels = px(10.0);
    pub const RADIUS_PILL: Pixels = px(999.0);

    pub const THUMB_W: Pixels = px(56.0);
    pub const THUMB_H: Pixels = px(36.0);
}

/// Complete color palette for a single visual theme.
/// Dark (`Obsidian Spatial v2`) and Light (`Warm Ceramic Tactile v2`) are independently
/// calibrated for AA contrast (`text_muted` > 4.6:1) and tactile depth.
#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub is_dark: bool,

    // Primary surfaces
    pub app_bg: Hsla,
    pub sidebar_bg: Hsla,
    pub surface: Hsla,
    pub surface_elevated: Hsla,
    pub surface_hover: Hsla,
    pub surface_active: Hsla,
    pub control_bg: Hsla,
    pub bezel_bg: Hsla,

    // Always-dark terminal / LaunchPlan / floating control pill
    pub terminal_bg: Hsla,
    pub terminal_fg: Hsla,
    pub terminal_muted: Hsla,
    pub pill_float_bg: Hsla,
    pub pill_float_fg: Hsla,
    pub pill_float_border: Hsla,

    // Hairline borders and 1px top specular highlight
    pub border: Hsla,
    pub border_subtle: Hsla,
    pub border_strong: Hsla,
    pub top_specular: Hsla,

    // Typography
    pub text_primary: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,
    pub text_on_accent: Hsla,

    // Primary Accent (Terracotta / Copper)
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub accent_subtle: Hsla,
    pub accent_border: Hsla,

    // Semantic colors
    pub success: Hsla,
    pub success_fg: Hsla,
    pub success_text: Hsla,
    pub success_subtle: Hsla,
    pub success_border: Hsla,

    pub warning: Hsla,
    pub warning_fg: Hsla,
    pub warning_text: Hsla,
    pub warning_subtle: Hsla,
    pub warning_border: Hsla,

    pub danger: Hsla,
    pub danger_subtle: Hsla,
    pub info: Hsla,
    pub info_subtle: Hsla,

    // Tactile controls and keyboard focus
    pub slider_track: Hsla,
    pub slider_thumb_bg: Hsla,
    pub slider_thumb_ring: Hsla,
    pub switch_knob_off: Hsla,
    pub switch_knob_on: Hsla,
    pub focus_ring: Hsla,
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

    /// Obsidian Spatial v2 dark theme with warm terracotta accents and hairline alpha borders.
    pub fn dark() -> Self {
        Self {
            is_dark: true,
            app_bg: rgb(0x151518).into(),
            sidebar_bg: rgb(0x1D1D21).into(),
            surface: rgb(0x232328).into(),
            surface_elevated: rgb(0x2C2C33).into(),
            surface_hover: rgb(0x26262D).into(),
            surface_active: rgb(0x34343D).into(),
            control_bg: rgb(0x17171B).into(),
            bezel_bg: rgb(0x1B1B1F).into(),

            terminal_bg: rgb(0x111114).into(),
            terminal_fg: rgb(0xD4D4D8).into(),
            terminal_muted: rgb(0x86868F).into(),
            pill_float_bg: rgba(0x141418D6).into(),
            pill_float_fg: rgb(0xF4F4F5).into(),
            pill_float_border: rgba(0xFFFFFF24).into(),

            border: rgba(0xFFFFFF14).into(),
            border_subtle: rgba(0xFFFFFF0C).into(),
            border_strong: rgba(0xFFFFFF24).into(),
            top_specular: rgba(0xFFFFFF0F).into(),

            text_primary: rgb(0xF4F4F5).into(),
            text_secondary: rgb(0xA6A6B0).into(),
            text_muted: rgb(0x888893).into(),
            text_on_accent: rgb(0xFFFFFF).into(),

            accent: rgb(0xCC6334).into(),
            accent_hover: rgb(0xDA6F3E).into(),
            accent_subtle: rgba(0xCC633426).into(),
            accent_border: rgba(0xCC633457).into(),

            success: rgb(0x34D399).into(),
            success_fg: rgb(0x0A1F14).into(),
            success_text: rgb(0x86EFAC).into(),
            success_subtle: rgba(0x22C55E1F).into(),
            success_border: rgba(0x4ADE802E).into(),

            warning: rgb(0xFBBF24).into(),
            warning_fg: rgb(0x261904).into(),
            warning_text: rgb(0xFDE68A).into(),
            warning_subtle: rgba(0xF59E0B1F).into(),
            warning_border: rgba(0xFBBF2438).into(),

            danger: rgb(0xF87171).into(),
            danger_subtle: rgba(0xEF444424).into(),
            info: rgb(0x60A5FA).into(),
            info_subtle: rgba(0x60A5FA20).into(),

            slider_track: rgb(0x313139).into(),
            slider_thumb_bg: rgb(0x27272D).into(),
            slider_thumb_ring: rgb(0xE4E4E7).into(),
            switch_knob_off: rgb(0x9E9EA8).into(),
            switch_knob_on: rgb(0xFFFFFF).into(),
            focus_ring: rgba(0xCC63348C).into(),
        }
    }

    /// Warm Ceramic Tactile v2 light theme with recessed tracks and elevated pure white surfaces.
    pub fn light() -> Self {
        Self {
            is_dark: false,
            app_bg: rgb(0xFAF9F6).into(),
            sidebar_bg: rgb(0xF1EFEA).into(),
            surface: rgb(0xFFFFFF).into(),
            surface_elevated: rgb(0xFFFFFF).into(),
            surface_hover: rgb(0xE8E5DE).into(),
            surface_active: rgb(0xE2DED5).into(),
            control_bg: rgb(0xE7E4DC).into(),
            bezel_bg: rgb(0x18181B).into(),

            terminal_bg: rgb(0x17171A).into(),
            terminal_fg: rgb(0xE4E4E7).into(),
            terminal_muted: rgb(0x9A9AA6).into(),
            pill_float_bg: rgba(0x141418D6).into(),
            pill_float_fg: rgb(0xF4F4F5).into(),
            pill_float_border: rgba(0xFFFFFF26).into(),

            border: rgba(0x18181B17).into(),
            border_subtle: rgba(0x18181B0E).into(),
            border_strong: rgba(0x18181B29).into(),
            top_specular: rgba(0xFFFFFFE6).into(),

            text_primary: rgb(0x18181B).into(),
            text_secondary: rgb(0x524E49).into(),
            text_muted: rgb(0x706B63).into(),
            text_on_accent: rgb(0xFFFDFB).into(),

            accent: rgb(0xC05626).into(),
            accent_hover: rgb(0xAA4A1F).into(),
            accent_subtle: rgba(0xC056261C).into(),
            accent_border: rgba(0xC0562647).into(),

            success: rgb(0x16A34A).into(),
            success_fg: rgb(0xFFFFFF).into(),
            success_text: rgb(0x166534).into(),
            success_subtle: rgba(0x16A34A1A).into(),
            success_border: rgba(0x16A34A33).into(),

            warning: rgb(0xD97706).into(),
            warning_fg: rgb(0xFFFFFF).into(),
            warning_text: rgb(0x92400E).into(),
            warning_subtle: rgba(0xD977061C).into(),
            warning_border: rgba(0xD9770638).into(),

            danger: rgb(0xDC2626).into(),
            danger_subtle: rgba(0xDC26261A).into(),
            info: rgb(0x2563EB).into(),
            info_subtle: rgba(0x2563EB18).into(),

            slider_track: rgb(0xDDD9D0).into(),
            slider_thumb_bg: rgb(0xFFFFFF).into(),
            slider_thumb_ring: rgb(0x18181B).into(),
            switch_knob_off: rgb(0xFFFFFF).into(),
            switch_knob_on: rgb(0xFFFFFF).into(),
            focus_ring: rgba(0xC0562673).into(),
        }
    }

    /// Subtle elevation shadow for selected VM rows, active segmented options, and secondary buttons.
    pub fn shadow_elevated(&self) -> Vec<BoxShadow> {
        if self.is_dark {
            vec![BoxShadow {
                inset: false,
                color: rgba(0x00000047).into(),
                offset: point(px(0.0), px(2.0)),
                blur_radius: px(8.0),
                spread_radius: px(0.0),
            }]
        } else {
            vec![
                BoxShadow {
                    inset: false,
                    color: rgba(0x18181B12).into(),
                    offset: point(px(0.0), px(1.0)),
                    blur_radius: px(2.0),
                    spread_radius: px(0.0),
                },
                BoxShadow {
                    inset: false,
                    color: rgba(0x18181B0C).into(),
                    offset: point(px(0.0), px(3.0)),
                    blur_radius: px(10.0),
                    spread_radius: px(0.0),
                },
            ]
        }
    }

    /// Floating popover shadow.
    pub fn shadow_popover(&self) -> Vec<BoxShadow> {
        vec![BoxShadow {
            inset: false,
            color: rgba(0x0000007A).into(),
            offset: point(px(0.0), px(18.0)),
            blur_radius: px(48.0),
            spread_radius: px(0.0),
        }]
    }

    /// Outer physical bezel shadow around the VM display stage.
    pub fn shadow_bezel(&self) -> Vec<BoxShadow> {
        vec![BoxShadow {
            inset: false,
            color: rgba(0x00000038).into(),
            offset: point(px(0.0), px(12.0)),
            blur_radius: px(32.0),
            spread_radius: px(0.0),
        }]
    }

    /// Floating control pill shadow.
    pub fn shadow_float_pill(&self) -> Vec<BoxShadow> {
        vec![BoxShadow {
            inset: false,
            color: rgba(0x00000080).into(),
            offset: point(px(0.0), px(12.0)),
            blur_radius: px(32.0),
            spread_radius: px(0.0),
        }]
    }
}
