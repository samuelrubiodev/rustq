//! Thread-local physical XT scancode capture for embedded VNC console input.
//!
//! Because `gpui 0.3.0` discards the Win32 `lParam` hardware scancode in
//! `KeyDownEvent`, on Windows this module installs a **thread-local**
//! `WH_KEYBOARD` hook (`SetWindowsHookExW(WH_KEYBOARD, proc, null, GetCurrentThreadId())`,
//! never a global `WH_KEYBOARD_LL` hook) while embedded VM input capture is active.
//!
//! On non-Windows platforms this module provides a clean no-op stub so callers
//! fall back seamlessly to GPUI's standard key event handling.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;

/// XT physical scancode for Left Control (`0x1D`).
pub const XT_KEYCODE_CONTROL_L: u32 = 0x1D;
/// XT physical scancode for Left Shift (`0x2A`).
pub const XT_KEYCODE_SHIFT_L: u32 = 0x2A;
/// XT physical scancode for Left Alt (`0x38`).
pub const XT_KEYCODE_ALT_L: u32 = 0x38;
/// XT physical scancode for Right Alt / AltGr (`0xB8` = `0x80 | 0x38`).
pub const XT_KEYCODE_ALT_GR: u32 = 0xB8;
/// XT physical scancode for Numpad `/` (`0xB5` = `0x80 | 0x35`).
pub const XT_KEYCODE_KP_DIVIDE: u32 = 0xB5;
/// XT physical scancode for Delete (`0xD3` = `0x80 | 0x53`).
pub const XT_KEYCODE_DELETE: u32 = 0xD3;
/// XT physical scancode for Left Super/Meta (`0xDB` = `0x80 | 0x5B`).
pub const XT_KEYCODE_SUPER_L: u32 = 0xDB;

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
const VK_CONTROL: usize = 0x11;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
const VK_MENU: usize = 0x12;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
const WM_KEYDOWN: u32 = 0x0100;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
const WM_KEYUP: u32 = 0x0101;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
const WM_SYSKEYDOWN: u32 = 0x0104;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
const WM_SYSKEYUP: u32 = 0x0105;

static CAPTURE_ACTIVE: AtomicBool = AtomicBool::new(false);

/// A physical XT scancode key event captured from the host OS.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawKeyEvent {
    /// QEMU RFB Extended Key Event (`-258`) XT keycode (`if extended { 0x80 | scancode } else { scancode }`).
    pub xt_keycode: u32,
    /// `true` on key press, `false` on key release.
    pub down: bool,
}

/// Decodes a Win32 `WH_KEYBOARD` `lParam` into `(xt_keycode, down)`.
///
/// Follows the exact QEMU RFB `-258` XT keycode convention:
/// - `scancode = ((lParam >> 16) & 0xFF) as u32`
/// - `extended = ((lParam >> 24) & 1) != 0`
/// - `is_up = ((lParam >> 31) & 1) != 0`
/// - `xt_keycode = if extended { 0x80 | scancode } else { scancode }`
#[must_use]
pub fn decode_win32_lparam_to_xt(lparam: isize) -> Option<(u32, bool)> {
    let bits = lparam as usize;
    let scancode = ((bits >> 16) & 0xFF) as u32;
    if scancode == 0 {
        return None;
    }
    let extended = ((bits >> 24) & 1) != 0;
    let is_up = ((bits >> 31) & 1) != 0;
    let xt_keycode = if extended { 0x80 | scancode } else { scancode };
    Some((xt_keycode, !is_up))
}

/// Returns `true` when a queued Win32 keyboard message is the `Right Alt` (`AltGr`)
/// companion to Windows' synthetic `Left Ctrl` event (same timestamp, `VK_MENU` + extended bit).
#[must_use]
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn is_altgr_followup_message(
    message: u32,
    wparam: usize,
    lparam: isize,
    msg_time: u32,
    current_time: i32,
) -> bool {
    let is_key_msg = matches!(message, WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP);
    let extended = (((lparam as usize) >> 24) & 1) != 0;
    is_key_msg && wparam == VK_MENU && extended && (msg_time as i32) == current_time
}

/// Returns `true` on platforms that support thread-local physical XT scancode capture.
#[must_use]
pub const fn is_supported() -> bool {
    cfg!(target_os = "windows")
}

/// Returns `true` while physical XT scancode capture is currently active.
#[must_use]
pub fn is_capture_active() -> bool {
    CAPTURE_ACTIVE.load(Ordering::Acquire)
}

/// Immediately toggles `CAPTURE_ACTIVE` (e.g. from the input consumer thread when
/// `Left Ctrl + Left Alt` is detected so subsequent keys pass through without delay).
pub fn set_capture_active(active: bool) {
    CAPTURE_ACTIVE.store(active, Ordering::Release);
}

/// RAII guard for an active thread-local raw keyboard capture session.
///
/// Dropping the guard disables `CAPTURE_ACTIVE`, closes the event channel, and
/// uninstalls the thread-local Windows hook cleanly.
pub struct RawKeyboardCapture {
    #[cfg(target_os = "windows")]
    hook_handle: isize,
}

impl Drop for RawKeyboardCapture {
    fn drop(&mut self) {
        CAPTURE_ACTIVE.store(false, Ordering::Release);
        #[cfg(target_os = "windows")]
        win32::stop_capture(self.hook_handle);
    }
}

/// Starts thread-local physical XT scancode capture on Windows, returning an RAII
/// guard and the receiver channel for [`RawKeyEvent`]s.
///
/// Must be called from the UI thread that owns the RustQ window.
/// Returns `None` on non-Windows platforms or if installing the hook fails.
#[must_use]
pub fn start_capture() -> Option<(RawKeyboardCapture, mpsc::Receiver<RawKeyEvent>)> {
    #[cfg(target_os = "windows")]
    {
        win32::start_capture()
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
mod win32 {
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::Mutex;
    use std::sync::atomic::Ordering;
    use std::sync::mpsc::{self, Sender};

    use super::{
        CAPTURE_ACTIVE, RawKeyEvent, RawKeyboardCapture, VK_CONTROL, XT_KEYCODE_CONTROL_L,
        decode_win32_lparam_to_xt, is_altgr_followup_message,
    };

    const WH_KEYBOARD: i32 = 2;
    const HC_ACTION: i32 = 0;
    const WM_KEYFIRST: u32 = 0x0100;
    const WM_KEYLAST: u32 = 0x0108;
    const PM_NOREMOVE: u32 = 0x0000;

    type HookProc = unsafe extern "system" fn(i32, usize, isize) -> isize;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Msg {
        hwnd: *mut c_void,
        message: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        pt: Point,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThreadId() -> u32;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn SetWindowsHookExW(
            id_hook: i32,
            lpfn: HookProc,
            hmod: *mut c_void,
            dw_thread_id: u32,
        ) -> *mut c_void;
        fn UnhookWindowsHookEx(hhk: *mut c_void) -> i32;
        fn CallNextHookEx(hhk: *mut c_void, n_code: i32, wparam: usize, lparam: isize) -> isize;
        fn PeekMessageW(
            lp_msg: *mut Msg,
            hwnd: *mut c_void,
            w_msg_filter_min: u32,
            w_msg_filter_max: u32,
            w_remove_msg: u32,
        ) -> i32;
        fn GetMessageTime() -> i32;
    }

    static EVENT_TX: Mutex<Option<Sender<RawKeyEvent>>> = Mutex::new(None);

    pub(super) fn start_capture() -> Option<(RawKeyboardCapture, mpsc::Receiver<RawKeyEvent>)> {
        let (tx, rx) = mpsc::channel();
        {
            let mut slot = EVENT_TX
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *slot = Some(tx);
        }

        // SAFETY: GetCurrentThreadId has no preconditions and returns the calling UI thread ID.
        let thread_id = unsafe { GetCurrentThreadId() };
        // SAFETY: Installing a thread-local WH_KEYBOARD hook (hmod = null, dwThreadId = current
        // UI thread) invokes `keyboard_hook_proc` only for messages on this thread.
        let hhk = unsafe {
            SetWindowsHookExW(WH_KEYBOARD, keyboard_hook_proc, ptr::null_mut(), thread_id)
        };
        if hhk.is_null() {
            let mut slot = EVENT_TX
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *slot = None;
            return None;
        }

        CAPTURE_ACTIVE.store(true, Ordering::Release);
        Some((
            RawKeyboardCapture {
                hook_handle: hhk as isize,
            },
            rx,
        ))
    }

    pub(super) fn stop_capture(hook_handle: isize) {
        {
            let mut slot = EVENT_TX
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *slot = None;
        }
        if hook_handle != 0 {
            // SAFETY: `hook_handle` was returned by `SetWindowsHookExW` and is unhooked exactly
            // once in `RawKeyboardCapture::drop`.
            let _ = unsafe { UnhookWindowsHookEx(hook_handle as *mut c_void) };
        }
    }

    fn is_synthetic_altgr_left_ctrl(wparam: usize, xt_keycode: u32) -> bool {
        if wparam != VK_CONTROL || xt_keycode != XT_KEYCODE_CONTROL_L {
            return false;
        }
        // SAFETY: `GetMessageTime` retrieves the timestamp of the message currently being
        // processed on this thread with no preconditions.
        let current_time = unsafe { GetMessageTime() };
        let mut next_msg = Msg {
            hwnd: ptr::null_mut(),
            message: 0,
            wparam: 0,
            lparam: 0,
            time: 0,
            pt: Point { x: 0, y: 0 },
        };
        // SAFETY: `next_msg` is a valid mutable `Msg` struct; `PM_NOREMOVE` only peeks the
        // current thread's message queue without mutating or removing messages.
        let has_next = unsafe {
            PeekMessageW(
                &mut next_msg,
                ptr::null_mut(),
                WM_KEYFIRST,
                WM_KEYLAST,
                PM_NOREMOVE,
            )
        };
        has_next != 0
            && is_altgr_followup_message(
                next_msg.message,
                next_msg.wparam,
                next_msg.lparam,
                next_msg.time,
                current_time,
            )
    }

    unsafe extern "system" fn keyboard_hook_proc(
        n_code: i32,
        wparam: usize,
        lparam: isize,
    ) -> isize {
        // Fast-path: when capture is inactive or message is not an actionable removal
        // (nCode < 0 or HC_NOREMOVE), delegate immediately to the next hook.
        if n_code != HC_ACTION || !CAPTURE_ACTIVE.load(Ordering::Acquire) {
            // SAFETY: Standard Win32 hook chain pass-through with the original arguments.
            return unsafe { CallNextHookEx(ptr::null_mut(), n_code, wparam, lparam) };
        }

        let Some((xt_keycode, down)) = decode_win32_lparam_to_xt(lparam) else {
            // SAFETY: Standard Win32 hook chain pass-through for zero-scancode messages.
            return unsafe { CallNextHookEx(ptr::null_mut(), n_code, wparam, lparam) };
        };

        // Drop Windows' synthetic Left Ctrl that precedes Right Alt (AltGr) on both
        // press and release so AltGr arrives as pure 0xB8 instead of Ctrl+AltGr.
        if is_synthetic_altgr_left_ctrl(wparam, xt_keycode) {
            return 1;
        }

        let sent = {
            let guard = EVENT_TX
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard
                .as_ref()
                .is_some_and(|tx| tx.send(RawKeyEvent { xt_keycode, down }).is_ok())
        };

        if sent {
            // Consume the event so GPUI does not duplicate it or trigger app shortcuts.
            1
        } else {
            // SAFETY: Channel closed; pass the event through to the next hook.
            unsafe { CallNextHookEx(ptr::null_mut(), n_code, wparam, lparam) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_lparam(scancode: u32, extended: bool, is_up: bool) -> isize {
        let mut bits: usize = ((scancode & 0xFF) as usize) << 16;
        if extended {
            bits |= 1usize << 24;
        }
        if is_up {
            bits |= 1usize << 31;
        }
        bits as isize
    }

    #[test]
    fn decodes_standard_and_extended_xt_scancodes_from_win32_lparam() {
        // Left Ctrl (0x1D) down / up
        assert_eq!(
            decode_win32_lparam_to_xt(make_lparam(0x1D, false, false)),
            Some((XT_KEYCODE_CONTROL_L, true))
        );
        assert_eq!(
            decode_win32_lparam_to_xt(make_lparam(0x1D, false, true)),
            Some((XT_KEYCODE_CONTROL_L, false))
        );

        // Left Alt (0x38) vs Right Alt / AltGr (0x80 | 0x38 = 0xB8)
        assert_eq!(
            decode_win32_lparam_to_xt(make_lparam(0x38, false, false)),
            Some((XT_KEYCODE_ALT_L, true))
        );
        assert_eq!(
            decode_win32_lparam_to_xt(make_lparam(0x38, true, false)),
            Some((XT_KEYCODE_ALT_GR, true))
        );

        // Numpad `/` (0x80 | 0x35 = 0xB5), Delete (0x80 | 0x53 = 0xD3), Arrows
        assert_eq!(
            decode_win32_lparam_to_xt(make_lparam(0x35, true, false)),
            Some((XT_KEYCODE_KP_DIVIDE, true))
        );
        assert_eq!(
            decode_win32_lparam_to_xt(make_lparam(0x53, true, false)),
            Some((XT_KEYCODE_DELETE, true))
        );
        assert_eq!(
            decode_win32_lparam_to_xt(make_lparam(0x48, true, false)),
            Some((0xC8, true))
        );
        assert_eq!(
            decode_win32_lparam_to_xt(make_lparam(0x50, true, false)),
            Some((0xD0, true))
        );
        assert_eq!(
            decode_win32_lparam_to_xt(make_lparam(0x4B, true, false)),
            Some((0xCB, true))
        );
        assert_eq!(
            decode_win32_lparam_to_xt(make_lparam(0x4D, true, false)),
            Some((0xCD, true))
        );

        // Zero scancode is ignored
        assert_eq!(
            decode_win32_lparam_to_xt(make_lparam(0x00, false, false)),
            None
        );
    }

    #[test]
    fn detects_synthetic_altgr_followup_message_accurately() {
        let altgr_lparam = make_lparam(0x38, true, false);
        let left_alt_lparam = make_lparam(0x38, false, false);

        // Same timestamp + VK_MENU + extended => synthetic AltGr companion
        assert!(is_altgr_followup_message(
            WM_KEYDOWN,
            VK_MENU,
            altgr_lparam,
            12345,
            12345
        ));
        assert!(is_altgr_followup_message(
            WM_KEYUP,
            VK_MENU,
            make_lparam(0x38, true, true),
            12345,
            12345
        ));

        // Left Alt (non-extended) or different timestamp => genuine Left Ctrl
        assert!(!is_altgr_followup_message(
            WM_KEYDOWN,
            VK_MENU,
            left_alt_lparam,
            12345,
            12345
        ));
        assert!(!is_altgr_followup_message(
            WM_KEYDOWN,
            VK_MENU,
            altgr_lparam,
            12346,
            12345
        ));
        assert!(!is_altgr_followup_message(
            WM_KEYDOWN,
            VK_CONTROL,
            altgr_lparam,
            12345,
            12345
        ));
    }
}
