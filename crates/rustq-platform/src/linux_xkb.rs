//! Safe Linux XKB reverse-lookup table mapping X11 KeySyms to physical XT scancodes
//! for QEMU Extended Key Event (`-258`) on both Wayland and X11.
//!
//! On Linux, this module detects the active XKB layout/variant/model, compiles the
//! `xkbcommon` keymap once, and builds an inverse table `keysym -> XtKeyChord`
//! using QEMU's standard Linux evdev→XT scancode mapping. On non-Linux platforms,
//! clean no-op stubs are provided.

/// A physical XT key press chord (base scancode + Shift/AltGr state) for QEMU `-258`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct XtKeyChord {
    /// QEMU RFB Extended Key Event (`-258`) XT keycode (`0x80 | sc` for extended keys).
    pub xt_keycode: u32,
    /// Whether `Left Shift` (`0x2A`) must be held for this key level.
    pub shift: bool,
    /// Whether `Right Alt / AltGr` (`0xB8`) must be held for this key level.
    pub altgr: bool,
}

/// Resolved physical XT key sequence for a given X11 KeySym.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XtKeySequence {
    /// Direct single key chord (e.g. `ñ`, `~`, `:`, `@`, `/`, Enter, arrows).
    Single(XtKeyChord),
    /// Two-step dead-key + base-vowel sequence (e.g. `á` -> `dead_acute` + `a`)
    /// for precomposed accented vowels that have no direct level in the active keymap.
    DeadThenBase { dead: XtKeyChord, base: XtKeyChord },
}

/// Resolves an X11 KeySym to a direct physical XT key chord using the active Linux
/// XKB keymap. Returns `None` on non-Linux hosts or if the KeySym is not mapped directly.
#[must_use]
pub fn resolve_linux_xt_chord(keysym: u32) -> Option<XtKeyChord> {
    #[cfg(target_os = "linux")]
    {
        linux_impl::resolve_chord(keysym)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = keysym;
        None
    }
}

/// Resolves an X11 KeySym to either a direct XT key chord or a two-chord dead-key
/// sequence (for precomposed accented vowels such as `á`, `é`, `ü`, `à`, `ê` when
/// not present as a direct level in the active XKB keymap).
///
/// Returns `None` on non-Linux hosts or if the KeySym cannot be mapped.
#[must_use]
pub fn resolve_linux_xt_sequence(keysym: u32) -> Option<XtKeySequence> {
    #[cfg(target_os = "linux")]
    {
        linux_impl::resolve_sequence(keysym)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = keysym;
        None
    }
}

#[cfg(target_os = "linux")]
mod linux_impl {
    use std::collections::HashMap;
    use std::process::Command;
    use std::sync::OnceLock;

    use xkbcommon::xkb;

    use super::{XtKeyChord, XtKeySequence};

    const KEYSYM_EURO_SIGN: u32 = 0x20AC;
    const UNICODE_EURO_SIGN: u32 = 0x0100_20AC;
    const KEYSYM_DEAD_GRAVE: u32 = 0xFE50;
    const KEYSYM_DEAD_ACUTE: u32 = 0xFE51;
    const KEYSYM_DEAD_CIRCUMFLEX: u32 = 0xFE52;
    const KEYSYM_DEAD_DIAERESIS: u32 = 0xFE57;

    #[derive(Debug, Clone, Default, PartialEq, Eq)]
    struct XkbConfig {
        model: String,
        layout: String,
        variant: String,
    }

    static ACTIVE_TABLE: OnceLock<HashMap<u32, XtKeyChord>> = OnceLock::new();

    /// Standard Linux `evdev` keycode to QEMU RFB `-258` XT scancode conversion.
    ///
    /// Extended keys use `0x80 | scancode` (e.g. `AltGr` = `0xB8`, Numpad `/` = `0xB5`,
    /// arrows `0xC8/0xD0/0xCB/0xCD`, `Delete` = `0xD3`, `Super_L` = `0xDB`).
    pub(super) fn evdev_to_xt_keycode(evdev: u32) -> Option<u32> {
        match evdev {
            // Standard Set-1 block: ESC (1) .. KP_DOT (83), plus 102nd (< / > = 86), F11 (87), F12 (88)
            1..=83 | 86..=88 => Some(evdev),
            84 => Some(0x54),  // KEY_SYSRQ (Alt+Print)
            85 => Some(0x76),  // KEY_ZENKAKUHANKAKU
            89 => Some(0x73),  // KEY_RO
            92 => Some(0x79),  // KEY_HENKAN
            94 => Some(0x7B),  // KEY_MUHENKAN
            96 => Some(0x9C),  // KEY_KPENTER (0x80 | 0x1C)
            97 => Some(0x9D),  // KEY_RIGHTCTRL (0x80 | 0x1D)
            98 => Some(0xB5),  // KEY_KPSLASH / Numpad `/` (0x80 | 0x35)
            99 => Some(0xB7),  // KEY_SYSRQ / Print (0x80 | 0x37)
            100 => Some(0xB8), // KEY_RIGHTALT / AltGr (0x80 | 0x38)
            102 => Some(0xC7), // KEY_HOME (0x80 | 0x47)
            103 => Some(0xC8), // KEY_UP (0x80 | 0x48)
            104 => Some(0xC9), // KEY_PAGEUP (0x80 | 0x49)
            105 => Some(0xCB), // KEY_LEFT (0x80 | 0x4B)
            106 => Some(0xCD), // KEY_RIGHT (0x80 | 0x4D)
            107 => Some(0xCF), // KEY_END (0x80 | 0x4F)
            108 => Some(0xD0), // KEY_DOWN (0x80 | 0x50)
            109 => Some(0xD1), // KEY_PAGEDOWN (0x80 | 0x51)
            110 => Some(0xD2), // KEY_INSERT (0x80 | 0x52)
            111 => Some(0xD3), // KEY_DELETE (0x80 | 0x53)
            117 => Some(0x59), // KEY_KPEQUAL
            119 => Some(0xC5), // KEY_PAUSE (0x80 | 0x45)
            121 => Some(0x7E), // KEY_KPCOMMA
            124 => Some(0x7D), // KEY_YEN
            125 => Some(0xDB), // KEY_LEFTMETA / Super_L (0x80 | 0x5B)
            126 => Some(0xDC), // KEY_RIGHTMETA / Super_R (0x80 | 0x5C)
            127 => Some(0xDD), // KEY_COMPOSE / Menu (0x80 | 0x5D)
            _ => None,
        }
    }

    fn normalize_keysym(keysym: u32) -> u32 {
        if keysym == UNICODE_EURO_SIGN {
            KEYSYM_EURO_SIGN
        } else {
            keysym
        }
    }

    /// Decomposes precomposed accented vowels into `(dead_keysym, base_keysym)`.
    /// Does NOT decompose `ñ`/`Ñ` or `ç`/`Ç`.
    fn decompose_accented_vowel_keysym(keysym: u32) -> Option<(u32, u32)> {
        let ch = char::from_u32(keysym)?;
        let (dead, base) = match ch {
            'á' => (KEYSYM_DEAD_ACUTE, 'a'),
            'é' => (KEYSYM_DEAD_ACUTE, 'e'),
            'í' => (KEYSYM_DEAD_ACUTE, 'i'),
            'ó' => (KEYSYM_DEAD_ACUTE, 'o'),
            'ú' => (KEYSYM_DEAD_ACUTE, 'u'),
            'Á' => (KEYSYM_DEAD_ACUTE, 'A'),
            'É' => (KEYSYM_DEAD_ACUTE, 'E'),
            'Í' => (KEYSYM_DEAD_ACUTE, 'I'),
            'Ó' => (KEYSYM_DEAD_ACUTE, 'O'),
            'Ú' => (KEYSYM_DEAD_ACUTE, 'U'),
            'à' => (KEYSYM_DEAD_GRAVE, 'a'),
            'è' => (KEYSYM_DEAD_GRAVE, 'e'),
            'ì' => (KEYSYM_DEAD_GRAVE, 'i'),
            'ò' => (KEYSYM_DEAD_GRAVE, 'o'),
            'ù' => (KEYSYM_DEAD_GRAVE, 'u'),
            'À' => (KEYSYM_DEAD_GRAVE, 'A'),
            'È' => (KEYSYM_DEAD_GRAVE, 'E'),
            'Ì' => (KEYSYM_DEAD_GRAVE, 'I'),
            'Ò' => (KEYSYM_DEAD_GRAVE, 'O'),
            'Ù' => (KEYSYM_DEAD_GRAVE, 'U'),
            'ü' => (KEYSYM_DEAD_DIAERESIS, 'u'),
            'ï' => (KEYSYM_DEAD_DIAERESIS, 'i'),
            'ë' => (KEYSYM_DEAD_DIAERESIS, 'e'),
            'ä' => (KEYSYM_DEAD_DIAERESIS, 'a'),
            'ö' => (KEYSYM_DEAD_DIAERESIS, 'o'),
            'Ü' => (KEYSYM_DEAD_DIAERESIS, 'U'),
            'Ï' => (KEYSYM_DEAD_DIAERESIS, 'I'),
            'Ë' => (KEYSYM_DEAD_DIAERESIS, 'E'),
            'Ä' => (KEYSYM_DEAD_DIAERESIS, 'A'),
            'Ö' => (KEYSYM_DEAD_DIAERESIS, 'O'),
            'â' => (KEYSYM_DEAD_CIRCUMFLEX, 'a'),
            'ê' => (KEYSYM_DEAD_CIRCUMFLEX, 'e'),
            'î' => (KEYSYM_DEAD_CIRCUMFLEX, 'i'),
            'ô' => (KEYSYM_DEAD_CIRCUMFLEX, 'o'),
            'û' => (KEYSYM_DEAD_CIRCUMFLEX, 'u'),
            'Â' => (KEYSYM_DEAD_CIRCUMFLEX, 'A'),
            'Ê' => (KEYSYM_DEAD_CIRCUMFLEX, 'E'),
            'Î' => (KEYSYM_DEAD_CIRCUMFLEX, 'I'),
            'Ô' => (KEYSYM_DEAD_CIRCUMFLEX, 'O'),
            'Û' => (KEYSYM_DEAD_CIRCUMFLEX, 'U'),
            _ => return None,
        };
        Some((dead, base as u32))
    }

    /// Compiles an `xkbcommon` keymap for `(model, layout, variant)` and builds the
    /// inverse table `keysym -> XtKeyChord`, preferring simpler shift levels
    /// (level 0 < level 1 < level 2 < level 3) and lower evdev keycodes first.
    pub(super) fn build_table_for(
        model: &str,
        layout: &str,
        variant: &str,
    ) -> HashMap<u32, XtKeyChord> {
        let mut table = HashMap::new();
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let effective_model = if model.is_empty() { "pc105" } else { model };
        let effective_layout = if layout.is_empty() { "us" } else { layout };

        let keymap = xkb::Keymap::new_from_names(
            &context,
            "evdev",
            effective_model,
            effective_layout,
            variant,
            None,
            xkb::KEYMAP_COMPILE_NO_FLAGS,
        )
        .or_else(|| {
            xkb::Keymap::new_from_names(
                &context,
                "evdev",
                "pc105",
                "us",
                "",
                None,
                xkb::KEYMAP_COMPILE_NO_FLAGS,
            )
        });

        let Some(keymap) = keymap else {
            return table;
        };

        // Iterate level 0..4 outer so simpler levels always win over Shift/AltGr levels.
        for level in 0u32..4 {
            let (shift, altgr) = match level {
                0 => (false, false),
                1 => (true, false),
                2 => (false, true),
                _ => (true, true),
            };
            for xkb_keycode in 8u32..=255 {
                let evdev = xkb_keycode - 8;
                let Some(xt_keycode) = evdev_to_xt_keycode(evdev) else {
                    continue;
                };
                let kc = xkb::Keycode::new(xkb_keycode);
                if level >= keymap.num_levels_for_key(kc, 0) {
                    continue;
                }
                let syms = keymap.key_get_syms_by_level(kc, 0, level);
                if syms.len() != 1 {
                    continue;
                }
                let sym = syms[0].raw();
                if sym == 0 {
                    continue;
                }
                table.entry(sym).or_insert(XtKeyChord {
                    xt_keycode,
                    shift,
                    altgr,
                });
            }
        }

        table
    }

    fn first_comma_item(raw: &str) -> String {
        raw.split(',')
            .next()
            .unwrap_or("")
            .trim()
            .trim_matches(|c| c == '"' || c == '\'')
            .to_string()
    }

    fn parse_setxkbmap_query(output: &str) -> Option<XkbConfig> {
        let mut cfg = XkbConfig::default();
        for line in output.lines() {
            let trimmed = line.trim();
            if let Some(val) = trimmed.strip_prefix("model:") {
                cfg.model = val.trim().to_string();
            } else if let Some(val) = trimmed.strip_prefix("layout:") {
                cfg.layout = first_comma_item(val);
            } else if let Some(val) = trimmed.strip_prefix("variant:") {
                cfg.variant = first_comma_item(val);
            }
        }
        if cfg.layout.is_empty() {
            None
        } else {
            Some(cfg)
        }
    }

    fn parse_localectl_status(output: &str) -> Option<XkbConfig> {
        let mut cfg = XkbConfig::default();
        let mut vc_keymap = String::new();
        for line in output.lines() {
            let trimmed = line.trim();
            if let Some(val) = trimmed.strip_prefix("X11 Layout:") {
                cfg.layout = first_comma_item(val);
            } else if let Some(val) = trimmed.strip_prefix("X11 Variant:") {
                cfg.variant = first_comma_item(val);
            } else if let Some(val) = trimmed.strip_prefix("X11 Model:") {
                cfg.model = val.trim().to_string();
            } else if let Some(val) = trimmed.strip_prefix("VC Keymap:") {
                vc_keymap = first_comma_item(val);
            }
        }
        if cfg.layout.is_empty() && !vc_keymap.is_empty() && vc_keymap != "(unset)" {
            cfg.layout = vc_keymap;
        }
        if cfg.layout.is_empty() || cfg.layout == "(unset)" {
            None
        } else {
            Some(cfg)
        }
    }

    fn parse_vconsole_conf(content: &str) -> Option<XkbConfig> {
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if let Some(val) = trimmed.strip_prefix("KEYMAP=") {
                let layout = first_comma_item(val);
                if !layout.is_empty() {
                    return Some(XkbConfig {
                        model: String::new(),
                        layout,
                        variant: String::new(),
                    });
                }
            }
        }
        None
    }

    /// Parses GNOME `gsettings get org.gnome.desktop.input-sources mru-sources|sources`
    /// output such as `[('xkb', 'es')]` or `[('xkb', 'es+deadtilde'), ('xkb', 'us')]`.
    fn parse_gsettings_input_sources(output: &str) -> Option<XkbConfig> {
        let mut rest = output;
        while let Some(open) = rest.find('(') {
            rest = &rest[open + 1..];
            let Some(close) = rest.find(')') else {
                break;
            };
            let tuple = &rest[..close];
            rest = &rest[close + 1..];

            let mut parts = tuple.splitn(2, ',');
            let kind = parts.next()?.trim().trim_matches(|c| c == '\'' || c == '"');
            if kind != "xkb" {
                continue;
            }
            let spec = parts.next()?.trim().trim_matches(|c| c == '\'' || c == '"');
            if spec.is_empty() {
                continue;
            }
            let (layout, variant) = match spec.split_once('+') {
                Some((l, v)) => (l.trim().to_string(), v.trim().to_string()),
                None => (spec.to_string(), String::new()),
            };
            if !layout.is_empty() {
                return Some(XkbConfig {
                    model: String::new(),
                    layout,
                    variant,
                });
            }
        }
        None
    }

    /// Parses KDE Plasma `~/.config/kxkbrc` for `LayoutList=`, `VariantList=`, and `Model=`.
    fn parse_kxkbrc(content: &str) -> Option<XkbConfig> {
        let mut cfg = XkbConfig::default();
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('[') {
                continue;
            }
            if let Some(val) = trimmed.strip_prefix("LayoutList=") {
                cfg.layout = first_comma_item(val);
            } else if let Some(val) = trimmed.strip_prefix("VariantList=") {
                cfg.variant = first_comma_item(val);
            } else if let Some(val) = trimmed.strip_prefix("Model=") {
                cfg.model = val.trim().to_string();
            }
        }
        if cfg.layout.is_empty() {
            None
        } else {
            Some(cfg)
        }
    }

    /// Maps a POSIX locale (`LANG` / `LC_ALL`, e.g. `es_ES.UTF-8`, `pt_BR.UTF-8`) to an XKB layout.
    fn parse_locale_to_xkb_layout(locale: &str) -> Option<&'static str> {
        let base = locale
            .trim()
            .split('.')
            .next()
            .unwrap_or("")
            .split('@')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
            .replace('_', "-");
        if base.is_empty() || base == "c" || base == "posix" {
            return None;
        }
        match base.as_str() {
            "pt-br" => Some("br"),
            "en-gb" => Some("gb"),
            "de-ch" | "fr-ch" => Some("ch"),
            "fr-be" | "nl-be" => Some("be"),
            "fr-ca" => Some("ca"),
            _ => match base.split('-').next()? {
                "es" => Some("es"),
                "fr" => Some("fr"),
                "de" => Some("de"),
                "it" => Some("it"),
                "pt" => Some("pt"),
                "en" => Some("us"),
                "nl" => Some("nl"),
                "pl" => Some("pl"),
                "cs" => Some("cz"),
                "da" => Some("dk"),
                "fi" => Some("fi"),
                "sv" => Some("se"),
                "nb" | "nn" | "no" => Some("no"),
                "hu" => Some("hu"),
                "ru" => Some("ru"),
                "tr" => Some("tr"),
                "ja" => Some("jp"),
                _ => None,
            },
        }
    }

    fn detect_active_xkb_config() -> XkbConfig {
        // 1. Explicit XKB environment variables (standard on Wayland compositors).
        if let Ok(layout) = std::env::var("XKB_DEFAULT_LAYOUT") {
            let primary = first_comma_item(&layout);
            if !primary.is_empty() {
                let model = std::env::var("XKB_DEFAULT_MODEL")
                    .ok()
                    .map(|v| v.trim().to_string())
                    .unwrap_or_default();
                let variant = std::env::var("XKB_DEFAULT_VARIANT")
                    .ok()
                    .map(|v| first_comma_item(&v))
                    .unwrap_or_default();
                return XkbConfig {
                    model,
                    layout: primary,
                    variant,
                };
            }
        }

        // 2. GNOME active input sources (mru-sources first, fallback to sources).
        for key in ["mru-sources", "sources"] {
            if let Ok(out) = Command::new("gsettings")
                .args(["get", "org.gnome.desktop.input-sources", key])
                .output()
                && out.status.success()
            {
                let stdout = String::from_utf8_lossy(&out.stdout);
                if let Some(cfg) = parse_gsettings_input_sources(&stdout) {
                    return cfg;
                }
            }
        }

        // 3. KDE Plasma (~/.config/kxkbrc).
        if let Some(config_dir) = dirs::config_dir() {
            let kxkbrc = config_dir.join("kxkbrc");
            if let Ok(content) = std::fs::read_to_string(kxkbrc)
                && let Some(cfg) = parse_kxkbrc(&content)
            {
                return cfg;
            }
        }

        // 4. Pure X11 only: under Wayland, XWayland's `setxkbmap -query` reports a dummy `us` layout.
        if std::env::var_os("WAYLAND_DISPLAY").is_none()
            && let Ok(out) = Command::new("setxkbmap").arg("-query").output()
            && out.status.success()
        {
            let stdout = String::from_utf8_lossy(&out.stdout);
            if let Some(cfg) = parse_setxkbmap_query(&stdout) {
                return cfg;
            }
        }

        // 5. systemd `localectl status`.
        if let Ok(out) = Command::new("localectl").arg("status").output()
            && out.status.success()
        {
            let stdout = String::from_utf8_lossy(&out.stdout);
            if let Some(cfg) = parse_localectl_status(&stdout) {
                return cfg;
            }
        }

        // 6. `/etc/vconsole.conf`.
        if let Ok(content) = std::fs::read_to_string("/etc/vconsole.conf")
            && let Some(cfg) = parse_vconsole_conf(&content)
        {
            return cfg;
        }

        // 7. Locale fallback (`LC_ALL` / `LANG`) before falling back to `"us"`.
        for var in ["LC_ALL", "LANG"] {
            if let Ok(val) = std::env::var(var)
                && let Some(layout) = parse_locale_to_xkb_layout(&val)
            {
                return XkbConfig {
                    model: "pc105".to_string(),
                    layout: layout.to_string(),
                    variant: String::new(),
                };
            }
        }

        XkbConfig {
            model: "pc105".to_string(),
            layout: "us".to_string(),
            variant: String::new(),
        }
    }

    fn active_table() -> &'static HashMap<u32, XtKeyChord> {
        ACTIVE_TABLE.get_or_init(|| {
            let cfg = detect_active_xkb_config();
            tracing::info!(
                layout = %cfg.layout,
                variant = %cfg.variant,
                model = %cfg.model,
                "Initialized Linux XKB XT keymap table"
            );
            build_table_for(&cfg.model, &cfg.layout, &cfg.variant)
        })
    }

    pub(super) fn resolve_chord(keysym: u32) -> Option<XtKeyChord> {
        let sym = normalize_keysym(keysym);
        active_table().get(&sym).copied()
    }

    pub(super) fn resolve_sequence_in_table(
        table: &HashMap<u32, XtKeyChord>,
        keysym: u32,
    ) -> Option<XtKeySequence> {
        let sym = normalize_keysym(keysym);
        if let Some(&chord) = table.get(&sym) {
            return Some(XtKeySequence::Single(chord));
        }
        let (dead_sym, base_sym) = decompose_accented_vowel_keysym(sym)?;
        let dead = *table.get(&dead_sym)?;
        let base = *table.get(&base_sym)?;
        Some(XtKeySequence::DeadThenBase { dead, base })
    }

    pub(super) fn resolve_sequence(keysym: u32) -> Option<XtKeySequence> {
        resolve_sequence_in_table(active_table(), keysym)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn spanish_xkb_keymap_resolves_real_xt_scancodes() {
            let table = build_table_for("pc105", "es", "");

            // `~` (0x007E) -> `4` (0x05) with AltGr (0xB8)
            assert_eq!(
                table.get(&0x007E),
                Some(&XtKeyChord {
                    xt_keycode: 0x05,
                    shift: false,
                    altgr: true,
                })
            );

            // `/` (0x002F) -> `7` (0x08) with Shift
            assert_eq!(
                table.get(&0x002F),
                Some(&XtKeyChord {
                    xt_keycode: 0x08,
                    shift: true,
                    altgr: false,
                })
            );

            // `:` (0x003A) -> `.` (0x34) with Shift
            assert_eq!(
                table.get(&0x003A),
                Some(&XtKeyChord {
                    xt_keycode: 0x34,
                    shift: true,
                    altgr: false,
                })
            );

            // `ñ` (0x00F1) -> 0x27 with no modifiers
            assert_eq!(
                table.get(&0x00F1),
                Some(&XtKeyChord {
                    xt_keycode: 0x27,
                    shift: false,
                    altgr: false,
                })
            );

            // `@` (0x0040) -> `2` (0x03) with AltGr
            assert_eq!(
                table.get(&0x0040),
                Some(&XtKeyChord {
                    xt_keycode: 0x03,
                    shift: false,
                    altgr: true,
                })
            );

            // Precomposed `á` (0x00E1) resolves to dead_acute (0x28) + `a` (0x1E)
            assert_eq!(
                resolve_sequence_in_table(&table, 'á' as u32),
                Some(XtKeySequence::DeadThenBase {
                    dead: XtKeyChord {
                        xt_keycode: 0x28,
                        shift: false,
                        altgr: false,
                    },
                    base: XtKeyChord {
                        xt_keycode: 0x1E,
                        shift: false,
                        altgr: false,
                    },
                })
            );

            // `ñ` and `ç` resolve directly as Single (never decomposed)
            assert_eq!(
                resolve_sequence_in_table(&table, 'ñ' as u32),
                Some(XtKeySequence::Single(XtKeyChord {
                    xt_keycode: 0x27,
                    shift: false,
                    altgr: false,
                }))
            );
            assert_eq!(
                resolve_sequence_in_table(&table, 'ç' as u32),
                Some(XtKeySequence::Single(XtKeyChord {
                    xt_keycode: 0x2B,
                    shift: false,
                    altgr: false,
                }))
            );

            // Extended keys: Numpad `/` (0xFFAF -> 0xB5), Delete (0xFFFF -> 0xD3), Up (0xFF52 -> 0xC8)
            assert_eq!(table.get(&0xFFAF).map(|c| c.xt_keycode), Some(0xB5));
            assert_eq!(table.get(&0xFFFF).map(|c| c.xt_keycode), Some(0xD3));
            assert_eq!(table.get(&0xFF52).map(|c| c.xt_keycode), Some(0xC8));
        }

        #[test]
        fn parses_setxkbmap_localectl_and_vconsole() {
            let setxkb = "rules:      evdev\nmodel:      pc105\nlayout:     es,us\nvariant:    ,\n";
            let cfg = parse_setxkbmap_query(setxkb).unwrap();
            assert_eq!(cfg.model, "pc105");
            assert_eq!(cfg.layout, "es");
            assert_eq!(cfg.variant, "");

            let localectl =
                "System Locale: LANG=es_ES.UTF-8\n    VC Keymap: es\n   X11 Layout: es\n";
            let cfg2 = parse_localectl_status(localectl).unwrap();
            assert_eq!(cfg2.layout, "es");

            let vconsole = "KEYMAP=es\n";
            let cfg3 = parse_vconsole_conf(vconsole).unwrap();
            assert_eq!(cfg3.layout, "es");
        }

        #[test]
        fn parses_gnome_gsettings_kde_kxkbrc_and_locale_fallback() {
            // GNOME gsettings
            let g_simple = "[('xkb', 'es')]\n";
            assert_eq!(
                parse_gsettings_input_sources(g_simple),
                Some(XkbConfig {
                    model: String::new(),
                    layout: "es".to_string(),
                    variant: String::new(),
                })
            );

            let g_variant = "[('xkb', 'es+deadtilde'), ('xkb', 'us')]\n";
            assert_eq!(
                parse_gsettings_input_sources(g_variant),
                Some(XkbConfig {
                    model: String::new(),
                    layout: "es".to_string(),
                    variant: "deadtilde".to_string(),
                })
            );

            let g_empty = "@a(ss) []\n";
            assert_eq!(parse_gsettings_input_sources(g_empty), None);

            // KDE Plasma kxkbrc
            let kxkbrc = "[Layout]\nLayoutList=es,us\nModel=pc105\nVariantList=nodeadkeys,\n";
            assert_eq!(
                parse_kxkbrc(kxkbrc),
                Some(XkbConfig {
                    model: "pc105".to_string(),
                    layout: "es".to_string(),
                    variant: "nodeadkeys".to_string(),
                })
            );

            // Locale fallback
            assert_eq!(parse_locale_to_xkb_layout("es_ES.UTF-8"), Some("es"));
            assert_eq!(parse_locale_to_xkb_layout("fr_FR.UTF-8"), Some("fr"));
            assert_eq!(parse_locale_to_xkb_layout("de_DE.UTF-8"), Some("de"));
            assert_eq!(parse_locale_to_xkb_layout("it_IT.UTF-8"), Some("it"));
            assert_eq!(parse_locale_to_xkb_layout("pt_BR.UTF-8"), Some("br"));
            assert_eq!(parse_locale_to_xkb_layout("pt_PT.UTF-8"), Some("pt"));
            assert_eq!(parse_locale_to_xkb_layout("C.UTF-8"), None);
            assert_eq!(parse_locale_to_xkb_layout("POSIX"), None);
        }
    }
}
