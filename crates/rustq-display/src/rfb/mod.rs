//! Pure safe Rust RFC 6143 RFB 3.8 client and session worker loop.

mod client;
mod protocol;
mod session;
mod writer;

#[cfg(test)]
mod tests;

use std::time::Duration;

pub use self::client::{RfbClient, ServerEvent};
pub use self::protocol::normalize_desktop_size;
#[cfg(test)]
pub(crate) use self::protocol::{encode_client_cut_text, encode_set_desktop_size};
pub(crate) use self::session::run_session;
pub(crate) use self::writer::{SharedSessionState, SharedWriter};

pub(super) const RFB_CLIENT_VERSION: &[u8; 12] = b"RFB 003.008\n";
pub(super) const SECURITY_TYPE_NONE: u8 = 1;
pub(super) const CLIENT_INIT_SHARED: u8 = 1;

pub(super) const MSG_SET_PIXEL_FORMAT: u8 = 0;
pub(super) const MSG_SET_ENCODINGS: u8 = 2;
pub(super) const MSG_FRAMEBUFFER_UPDATE_REQUEST: u8 = 3;
pub(super) const MSG_KEY_EVENT: u8 = 4;
pub(super) const MSG_POINTER_EVENT: u8 = 5;
pub(super) const MSG_CLIENT_CUT_TEXT: u8 = 6;
pub(super) const MSG_SET_DESKTOP_SIZE: u8 = 251;
pub(super) const MSG_QEMU_CLIENT_MESSAGE: u8 = 255;
pub(super) const QEMU_SUBMSG_EXTENDED_KEY_EVENT: u8 = 0;

pub(super) const SERVER_MSG_FRAMEBUFFER_UPDATE: u8 = 0;
pub(super) const SERVER_MSG_SET_COLOUR_MAP_ENTRIES: u8 = 1;
pub(super) const SERVER_MSG_BELL: u8 = 2;
pub(super) const SERVER_MSG_SERVER_CUT_TEXT: u8 = 3;

pub(super) const ENCODING_RAW: i32 = 0;
pub(super) const ENCODING_COPY_RECT: i32 = 1;
pub(super) const ENCODING_DESKTOP_SIZE: i32 = -223;
/// QEMU Extended Key Event pseudo-encoding (`-258` / `0xFFFFFEFE`).
pub const ENCODING_QEMU_EXTENDED_KEY: i32 = 0xFFFF_FEFEu32 as i32;
/// `ExtendedDesktopSize` pseudo-encoding (`-308` / `0xFFFFFECC`).
pub const ENCODING_EXTENDED_DESKTOP_SIZE: i32 = -308;
/// Extended Clipboard pseudo-encoding (`0xC0A1E5CE`).
pub const ENCODING_EXTENDED_CLIPBOARD: i32 = 0xC0A1_E5CEu32 as i32;

/// Extended Clipboard format flag: UTF-8 plain text.
pub const CLIPBOARD_TEXT: u32 = 1 << 0;
/// Extended Clipboard action flag: advertise supported formats and size limits.
pub const CLIPBOARD_CAPS: u32 = 1 << 24;
/// Extended Clipboard action flag: request clipboard contents from peer.
pub const CLIPBOARD_REQUEST: u32 = 1 << 25;
/// Extended Clipboard action flag: peek clipboard contents (unused by client).
pub const CLIPBOARD_PEEK: u32 = 1 << 26;
/// Extended Clipboard action flag: notify peer that clipboard ownership changed.
pub const CLIPBOARD_NOTIFY: u32 = 1 << 27;
/// Extended Clipboard action flag: provide compressed clipboard payload.
pub const CLIPBOARD_PROVIDE: u32 = 1 << 28;

pub(super) const EXTENDED_CLIPBOARD_CAPS_FLAGS: u32 =
    CLIPBOARD_CAPS | CLIPBOARD_TEXT | CLIPBOARD_NOTIFY | CLIPBOARD_REQUEST | CLIPBOARD_PROVIDE;

/// Minimum width requested via RFB `SetDesktopSize` (multiple of 8).
pub const MIN_DESKTOP_WIDTH: u16 = 640;
/// Maximum width requested via RFB `SetDesktopSize` (multiple of 8).
pub const MAX_DESKTOP_WIDTH: u16 = 3840;
/// Minimum height requested via RFB `SetDesktopSize` (multiple of 8).
pub const MIN_DESKTOP_HEIGHT: u16 = 400;
/// Maximum height requested via RFB `SetDesktopSize` (multiple of 8).
pub const MAX_DESKTOP_HEIGHT: u16 = 2160;

pub(super) const MAX_DIMENSION: u32 = 4096;
pub(super) const MAX_DESKTOP_NAME_LEN: u32 = 1024 * 1024;
/// Maximum clipboard text length accepted or transmitted via RFB CutText (1 MiB).
pub const MAX_CLIPBOARD_TEXT_LEN: usize = 1024 * 1024;
pub(super) const MAX_CUT_TEXT_LEN: u32 = 16 * 1024 * 1024;
pub(super) const READ_TIMEOUT: Duration = Duration::from_millis(250);
pub(super) const FAST_READ_TIMEOUT: Duration = Duration::from_millis(50);
pub(super) const FAST_READ_FPS_THRESHOLD: u32 = 30;
pub(super) const POINTER_MOVE_THROTTLE: Duration = Duration::from_millis(8);
pub(super) const CONNECT_TIMEOUT: Duration = Duration::from_millis(1000);
pub(super) const CONNECT_RETRY_BUDGET: Duration = Duration::from_secs(10);
pub(super) const CONNECT_BACKOFF_STEPS: [Duration; 3] = [
    Duration::from_millis(100),
    Duration::from_millis(250),
    Duration::from_millis(500),
];
pub(super) const STOP_POLL_SLICE: Duration = Duration::from_millis(50);
