//! X11 KeySym mapping helpers for RFB `KeyEvent` input forwarding.

use crate::VncDisplaySession;

/// X11 KeySym for BackSpace (`0xFF08`).
pub const KEYSYM_BACKSPACE: u32 = 0xFF08;
/// X11 KeySym for Tab (`0xFF09`).
pub const KEYSYM_TAB: u32 = 0xFF09;
/// X11 KeySym for Return/Enter (`0xFF0D`).
pub const KEYSYM_RETURN: u32 = 0xFF0D;
/// X11 KeySym for Escape (`0xFF1B`).
pub const KEYSYM_ESCAPE: u32 = 0xFF1B;
/// X11 KeySym for Space (`0x0020`).
pub const KEYSYM_SPACE: u32 = 0x0020;

/// X11 KeySym for Home (`0xFF50`).
pub const KEYSYM_HOME: u32 = 0xFF50;
/// X11 KeySym for Left Arrow (`0xFF51`).
pub const KEYSYM_LEFT: u32 = 0xFF51;
/// X11 KeySym for Up Arrow (`0xFF52`).
pub const KEYSYM_UP: u32 = 0xFF52;
/// X11 KeySym for Right Arrow (`0xFF53`).
pub const KEYSYM_RIGHT: u32 = 0xFF53;
/// X11 KeySym for Down Arrow (`0xFF54`).
pub const KEYSYM_DOWN: u32 = 0xFF54;
/// X11 KeySym for Page Up (`0xFF55`).
pub const KEYSYM_PAGE_UP: u32 = 0xFF55;
/// X11 KeySym for Page Down (`0xFF56`).
pub const KEYSYM_PAGE_DOWN: u32 = 0xFF56;
/// X11 KeySym for End (`0xFF57`).
pub const KEYSYM_END: u32 = 0xFF57;
/// X11 KeySym for Insert (`0xFF63`).
pub const KEYSYM_INSERT: u32 = 0xFF63;
/// X11 KeySym for Delete (`0xFFFF`).
pub const KEYSYM_DELETE: u32 = 0xFFFF;

/// X11 KeySym for F1 (`0xFFBE`).
pub const KEYSYM_F1: u32 = 0xFFBE;
/// X11 KeySym for F2 (`0xFFBF`).
pub const KEYSYM_F2: u32 = 0xFFBF;
/// X11 KeySym for F3 (`0xFFC0`).
pub const KEYSYM_F3: u32 = 0xFFC0;
/// X11 KeySym for F4 (`0xFFC1`).
pub const KEYSYM_F4: u32 = 0xFFC1;
/// X11 KeySym for F5 (`0xFFC2`).
pub const KEYSYM_F5: u32 = 0xFFC2;
/// X11 KeySym for F6 (`0xFFC3`).
pub const KEYSYM_F6: u32 = 0xFFC3;
/// X11 KeySym for F7 (`0xFFC4`).
pub const KEYSYM_F7: u32 = 0xFFC4;
/// X11 KeySym for F8 (`0xFFC5`).
pub const KEYSYM_F8: u32 = 0xFFC5;
/// X11 KeySym for F9 (`0xFFC6`).
pub const KEYSYM_F9: u32 = 0xFFC6;
/// X11 KeySym for F10 (`0xFFC7`).
pub const KEYSYM_F10: u32 = 0xFFC7;
/// X11 KeySym for F11 (`0xFFC8`).
pub const KEYSYM_F11: u32 = 0xFFC8;
/// X11 KeySym for F12 (`0xFFC9`).
pub const KEYSYM_F12: u32 = 0xFFC9;

/// X11 KeySym for left Shift (`0xFFE1`).
pub const KEYSYM_SHIFT_L: u32 = 0xFFE1;
/// X11 KeySym for left Control (`0xFFE3`).
pub const KEYSYM_CONTROL_L: u32 = 0xFFE3;
/// X11 KeySym for Caps Lock (`0xFFE5`).
pub const KEYSYM_CAPS_LOCK: u32 = 0xFFE5;
/// X11 KeySym for left Meta (`0xFFE7`).
pub const KEYSYM_META_L: u32 = 0xFFE7;
/// X11 KeySym for left Alt (`0xFFE9`).
pub const KEYSYM_ALT_L: u32 = 0xFFE9;
/// X11 KeySym for left Super/Platform/Cmd (`0xFFEB`).
pub const KEYSYM_SUPER_L: u32 = 0xFFEB;

/// Offset used by X11 to encode Unicode code points above `U+00FF`.
const UNICODE_KEYSYM_OFFSET: u32 = 0x0100_0000;

/// Maps a GPUI key name (and optional produced `key_char`) to an X11 KeySym.
///
/// Key names are matched case-insensitively. When `key` is not a recognized
/// named control, navigation, function, or modifier key, `key_char` takes
/// priority if it contains a single non-control Unicode scalar value;
/// otherwise `key` itself is inspected in the same way.
#[must_use]
pub fn gpui_key_to_x11_keysym(key: &str, key_char: Option<&str>) -> Option<u32> {
    let lower = key.to_ascii_lowercase();
    let named = match lower.as_str() {
        // Control & navigation
        "enter" | "return" => Some(KEYSYM_RETURN),
        "backspace" => Some(KEYSYM_BACKSPACE),
        "tab" => Some(KEYSYM_TAB),
        "escape" | "esc" => Some(KEYSYM_ESCAPE),
        "space" => Some(KEYSYM_SPACE),
        "left" => Some(KEYSYM_LEFT),
        "up" => Some(KEYSYM_UP),
        "right" => Some(KEYSYM_RIGHT),
        "down" => Some(KEYSYM_DOWN),
        "home" => Some(KEYSYM_HOME),
        "end" => Some(KEYSYM_END),
        "pageup" | "page_up" => Some(KEYSYM_PAGE_UP),
        "pagedown" | "page_down" => Some(KEYSYM_PAGE_DOWN),
        "insert" => Some(KEYSYM_INSERT),
        "delete" => Some(KEYSYM_DELETE),

        // Function keys
        "f1" => Some(KEYSYM_F1),
        "f2" => Some(KEYSYM_F2),
        "f3" => Some(KEYSYM_F3),
        "f4" => Some(KEYSYM_F4),
        "f5" => Some(KEYSYM_F5),
        "f6" => Some(KEYSYM_F6),
        "f7" => Some(KEYSYM_F7),
        "f8" => Some(KEYSYM_F8),
        "f9" => Some(KEYSYM_F9),
        "f10" => Some(KEYSYM_F10),
        "f11" => Some(KEYSYM_F11),
        "f12" => Some(KEYSYM_F12),

        // Modifiers
        "shift" => Some(KEYSYM_SHIFT_L),
        "control" | "ctrl" => Some(KEYSYM_CONTROL_L),
        "alt" => Some(KEYSYM_ALT_L),
        "platform" | "super" | "meta" | "cmd" => Some(KEYSYM_SUPER_L),
        "capslock" | "caps_lock" => Some(KEYSYM_CAPS_LOCK),

        _ => None,
    };

    if named.is_some() {
        return named;
    }

    if let Some(ch) = key_char.and_then(single_printable_char) {
        return char_to_x11_keysym(ch);
    }

    single_printable_char(key).and_then(char_to_x11_keysym)
}

/// XT physical scancode for Left Control (`0x1D`).
pub const XT_KEYCODE_CONTROL_L: u32 = 0x1D;
/// XT physical scancode for Left Alt (`0x38`).
pub const XT_KEYCODE_ALT_L: u32 = 0x38;
/// XT physical scancode for Right Alt / AltGr (`0xB8` = `0x80 | 0x38`).
pub const XT_KEYCODE_ALT_GR: u32 = 0xB8;
/// XT physical scancode for Delete (`0xD3` = `0x80 | 0x53`).
pub const XT_KEYCODE_DELETE: u32 = 0xD3;

/// Sends the standard `Ctrl+Alt+Delete` key sequence to the guest VM:
/// `Ctrl down`, `Alt down`, `Delete down`, `Delete up`, `Alt up`, `Ctrl up`.
///
/// Uses QEMU Extended Key Event (`-258`) physical XT scancodes (`0x1D`, `0x38`, `0xD3`)
/// when supported by the server, falling back to standard RFB `KeyEvent` otherwise.
pub fn send_ctrl_alt_del(session: &VncDisplaySession) {
    if session.supports_extended_key() {
        session.send_extended_key_event(true, KEYSYM_CONTROL_L, XT_KEYCODE_CONTROL_L);
        session.send_extended_key_event(true, KEYSYM_ALT_L, XT_KEYCODE_ALT_L);
        session.send_extended_key_event(true, KEYSYM_DELETE, XT_KEYCODE_DELETE);
        session.send_extended_key_event(false, KEYSYM_DELETE, XT_KEYCODE_DELETE);
        session.send_extended_key_event(false, KEYSYM_ALT_L, XT_KEYCODE_ALT_L);
        session.send_extended_key_event(false, KEYSYM_CONTROL_L, XT_KEYCODE_CONTROL_L);
    } else {
        session.send_key_event(true, KEYSYM_CONTROL_L);
        session.send_key_event(true, KEYSYM_ALT_L);
        session.send_key_event(true, KEYSYM_DELETE);
        session.send_key_event(false, KEYSYM_DELETE);
        session.send_key_event(false, KEYSYM_ALT_L);
        session.send_key_event(false, KEYSYM_CONTROL_L);
    }
}

fn single_printable_char(s: &str) -> Option<char> {
    let mut chars = s.chars();
    let ch = chars.next()?;
    if chars.next().is_some() || ch.is_control() {
        return None;
    }
    Some(ch)
}

fn char_to_x11_keysym(ch: char) -> Option<u32> {
    let code = ch as u32;
    if (0x0020..=0x00FF).contains(&code) {
        Some(code)
    } else if code > 0x00FF {
        Some(UNICODE_KEYSYM_OFFSET | code)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_control_and_navigation_keys_case_insensitively() {
        assert_eq!(gpui_key_to_x11_keysym("enter", None), Some(0xFF0D));
        assert_eq!(gpui_key_to_x11_keysym("Enter", None), Some(0xFF0D));
        assert_eq!(gpui_key_to_x11_keysym("RETURN", None), Some(0xFF0D));
        assert_eq!(gpui_key_to_x11_keysym("enter", Some("\r")), Some(0xFF0D));
        assert_eq!(gpui_key_to_x11_keysym("backspace", None), Some(0xFF08));
        assert_eq!(gpui_key_to_x11_keysym("tab", None), Some(0xFF09));
        assert_eq!(gpui_key_to_x11_keysym("escape", None), Some(0xFF1B));
        assert_eq!(gpui_key_to_x11_keysym("ESC", None), Some(0xFF1B));
        assert_eq!(gpui_key_to_x11_keysym("space", None), Some(0x0020));
        assert_eq!(gpui_key_to_x11_keysym("left", None), Some(0xFF51));
        assert_eq!(gpui_key_to_x11_keysym("up", None), Some(0xFF52));
        assert_eq!(gpui_key_to_x11_keysym("right", None), Some(0xFF53));
        assert_eq!(gpui_key_to_x11_keysym("down", None), Some(0xFF54));
        assert_eq!(gpui_key_to_x11_keysym("home", None), Some(0xFF50));
        assert_eq!(gpui_key_to_x11_keysym("end", None), Some(0xFF57));
        assert_eq!(gpui_key_to_x11_keysym("pageup", None), Some(0xFF55));
        assert_eq!(gpui_key_to_x11_keysym("PageDown", None), Some(0xFF56));
        assert_eq!(gpui_key_to_x11_keysym("insert", None), Some(0xFF63));
        assert_eq!(gpui_key_to_x11_keysym("delete", None), Some(0xFFFF));
    }

    #[test]
    fn maps_function_keys_f1_to_f12() {
        for n in 1u32..=12 {
            let expected = 0xFFBE + (n - 1);
            let lower = format!("f{n}");
            let upper = format!("F{n}");
            assert_eq!(gpui_key_to_x11_keysym(&lower, None), Some(expected));
            assert_eq!(gpui_key_to_x11_keysym(&upper, None), Some(expected));
        }
        assert_eq!(gpui_key_to_x11_keysym("f13", None), None);
    }

    #[test]
    fn maps_modifiers() {
        assert_eq!(gpui_key_to_x11_keysym("shift", None), Some(KEYSYM_SHIFT_L));
        assert_eq!(
            gpui_key_to_x11_keysym("control", None),
            Some(KEYSYM_CONTROL_L)
        );
        assert_eq!(gpui_key_to_x11_keysym("ctrl", None), Some(KEYSYM_CONTROL_L));
        assert_eq!(gpui_key_to_x11_keysym("alt", None), Some(KEYSYM_ALT_L));
        assert_eq!(
            gpui_key_to_x11_keysym("platform", None),
            Some(KEYSYM_SUPER_L)
        );
        assert_eq!(gpui_key_to_x11_keysym("super", None), Some(KEYSYM_SUPER_L));
        assert_eq!(gpui_key_to_x11_keysym("meta", None), Some(KEYSYM_SUPER_L));
        assert_eq!(gpui_key_to_x11_keysym("cmd", None), Some(KEYSYM_SUPER_L));
        assert_eq!(
            gpui_key_to_x11_keysym("capslock", None),
            Some(KEYSYM_CAPS_LOCK)
        );
    }

    #[test]
    fn maps_ascii_latin1_and_unicode_characters() {
        // ASCII via key and key_char priority
        assert_eq!(gpui_key_to_x11_keysym("a", None), Some(u32::from(b'a')));
        assert_eq!(
            gpui_key_to_x11_keysym("a", Some("A")),
            Some(u32::from(b'A'))
        );
        assert_eq!(
            gpui_key_to_x11_keysym("2", Some("@")),
            Some(u32::from(b'@'))
        );

        // Latin-1 direct mapping (0x0020..=0x00FF)
        assert_eq!(gpui_key_to_x11_keysym("ñ", None), Some('ñ' as u32));
        assert_eq!(gpui_key_to_x11_keysym("a", Some("á")), Some('á' as u32));
        assert_eq!(gpui_key_to_x11_keysym("?", Some("¿")), Some('¿' as u32));

        // Unicode above 0x00FF uses X11 0x0100_0000 | codepoint
        assert_eq!(gpui_key_to_x11_keysym("e", Some("€")), Some(0x0100_20AC));
        assert_eq!(gpui_key_to_x11_keysym("€", None), Some(0x0100_20AC));

        // Control chars and unknown multi-char strings are ignored
        assert_eq!(gpui_key_to_x11_keysym("unknownkey", None), None);
        assert_eq!(gpui_key_to_x11_keysym("unknownkey", Some("\x03")), None);
        assert_eq!(
            gpui_key_to_x11_keysym("x", Some("ab")),
            Some(u32::from(b'x'))
        );
    }
}
