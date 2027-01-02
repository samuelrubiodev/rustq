//! RFB 3.8 wire encoding, decoding, handshake, and stream I/O helpers.

use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use tracing::warn;

use crate::{DisplayError, lock_unpoisoned};

use super::{
    CLIENT_INIT_SHARED, CLIPBOARD_NOTIFY, CLIPBOARD_PROVIDE, CLIPBOARD_REQUEST, CLIPBOARD_TEXT,
    ENCODING_COPY_RECT, ENCODING_DESKTOP_SIZE, ENCODING_EXTENDED_CLIPBOARD,
    ENCODING_EXTENDED_DESKTOP_SIZE, ENCODING_QEMU_EXTENDED_KEY, ENCODING_RAW,
    EXTENDED_CLIPBOARD_CAPS_FLAGS, MAX_CLIPBOARD_TEXT_LEN, MAX_DESKTOP_HEIGHT,
    MAX_DESKTOP_NAME_LEN, MAX_DESKTOP_WIDTH, MAX_DIMENSION, MIN_DESKTOP_HEIGHT, MIN_DESKTOP_WIDTH,
    MSG_CLIENT_CUT_TEXT, MSG_KEY_EVENT, MSG_POINTER_EVENT, MSG_QEMU_CLIENT_MESSAGE,
    MSG_SET_DESKTOP_SIZE, MSG_SET_ENCODINGS, MSG_SET_PIXEL_FORMAT, QEMU_SUBMSG_EXTENDED_KEY_EVENT,
    RFB_CLIENT_VERSION, SECURITY_TYPE_NONE,
};

/// Clamps requested desktop dimensions to `640..=3840` × `400..=2160` and rounds
/// both down to multiples of `8` for EDID/DRM compatibility.
#[must_use]
pub fn normalize_desktop_size(width: u16, height: u16) -> (u16, u16) {
    let w = (width.clamp(MIN_DESKTOP_WIDTH, MAX_DESKTOP_WIDTH) / 8) * 8;
    let h = (height.clamp(MIN_DESKTOP_HEIGHT, MAX_DESKTOP_HEIGHT) / 8) * 8;
    (w, h)
}

pub(super) fn write_key_event(
    writer: &Arc<Mutex<TcpStream>>,
    keysym: u32,
    down: bool,
) -> Result<(), DisplayError> {
    let mut msg = [0u8; 8];
    msg[0] = MSG_KEY_EVENT;
    msg[1] = u8::from(down);
    msg[4..8].copy_from_slice(&keysym.to_be_bytes());
    let mut guard = lock_unpoisoned(writer);
    guard.write_all(&msg)?;
    guard.flush()?;
    Ok(())
}

/// Encodes a 12-byte QEMU Extended Key Event message (type 255, subtype 0).
#[must_use]
pub(crate) fn encode_extended_key_event(keysym: u32, keycode: u32, down: bool) -> [u8; 12] {
    let mut msg = [0u8; 12];
    msg[0] = MSG_QEMU_CLIENT_MESSAGE;
    msg[1] = QEMU_SUBMSG_EXTENDED_KEY_EVENT;
    msg[2..4].copy_from_slice(&u16::from(down).to_be_bytes());
    msg[4..8].copy_from_slice(&keysym.to_be_bytes());
    msg[8..12].copy_from_slice(&keycode.to_be_bytes());
    msg
}

pub(super) fn write_extended_key_event(
    writer: &Arc<Mutex<TcpStream>>,
    keysym: u32,
    keycode: u32,
    down: bool,
) -> Result<(), DisplayError> {
    let msg = encode_extended_key_event(keysym, keycode, down);
    let mut guard = lock_unpoisoned(writer);
    guard.write_all(&msg)?;
    guard.flush()?;
    Ok(())
}

pub(super) fn write_pointer_event(
    writer: &Arc<Mutex<TcpStream>>,
    x: u16,
    y: u16,
    buttons: u8,
) -> Result<(), DisplayError> {
    let mut msg = [0u8; 6];
    msg[0] = MSG_POINTER_EVENT;
    msg[1] = buttons;
    msg[2..4].copy_from_slice(&x.to_be_bytes());
    msg[4..6].copy_from_slice(&y.to_be_bytes());
    let mut guard = lock_unpoisoned(writer);
    guard.write_all(&msg)?;
    guard.flush()?;
    Ok(())
}

/// Decodes RFC 6143 ISO-8859-1 (Latin-1) bytes directly into a UTF-8 `String`.
#[must_use]
pub(crate) fn decode_latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| char::from(b)).collect()
}

/// Encodes an RFB `ClientCutText` (message type 6) message in ISO-8859-1.
///
/// Normalizes `\r\n` to `\n`, maps code points outside `U+0000..=U+00FF` to `'?'`,
/// and truncates payloads exceeding [`MAX_CLIPBOARD_TEXT_LEN`].
#[must_use]
pub(crate) fn encode_client_cut_text(text: &str) -> Vec<u8> {
    let mut payload = Vec::with_capacity(text.len().min(MAX_CLIPBOARD_TEXT_LEN));
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if payload.len() >= MAX_CLIPBOARD_TEXT_LEN {
            break;
        }
        let normalized = if ch == '\r' && chars.peek() == Some(&'\n') {
            chars.next();
            '\n'
        } else {
            ch
        };
        let byte = u8::try_from(u32::from(normalized)).unwrap_or(b'?');
        payload.push(byte);
    }
    let len = payload.len() as u32;
    let mut msg = Vec::with_capacity(8 + payload.len());
    msg.push(MSG_CLIENT_CUT_TEXT);
    msg.extend_from_slice(&[0, 0, 0]);
    msg.extend_from_slice(&len.to_be_bytes());
    msg.extend_from_slice(&payload);
    msg
}

pub(super) fn write_client_cut_text(
    writer: &Arc<Mutex<TcpStream>>,
    text: &str,
) -> Result<(), DisplayError> {
    let msg = encode_client_cut_text(text);
    let mut guard = lock_unpoisoned(writer);
    guard.write_all(&msg)?;
    guard.flush()?;
    Ok(())
}

fn truncate_utf8(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

fn encode_extended_clipboard_msg(flags: u32, payload: &[u8]) -> Result<Vec<u8>, DisplayError> {
    let ext_len = 4usize
        .checked_add(payload.len())
        .and_then(|n| u32::try_from(n).ok())
        .filter(|&n| n <= i32::MAX as u32)
        .ok_or(DisplayError::InvalidCutTextLength(u32::MAX))?;
    let neg_len = -(ext_len as i32);
    let mut msg = Vec::with_capacity(8 + ext_len as usize);
    msg.push(MSG_CLIENT_CUT_TEXT);
    msg.extend_from_slice(&[0, 0, 0]);
    msg.extend_from_slice(&neg_len.to_be_bytes());
    msg.extend_from_slice(&flags.to_be_bytes());
    msg.extend_from_slice(payload);
    Ok(msg)
}

fn encode_extended_clipboard_caps() -> Result<Vec<u8>, DisplayError> {
    encode_extended_clipboard_msg(
        EXTENDED_CLIPBOARD_CAPS_FLAGS,
        &(MAX_CLIPBOARD_TEXT_LEN as u32).to_be_bytes(),
    )
}

fn encode_extended_clipboard_provide(text: &str) -> Result<Vec<u8>, DisplayError> {
    let bytes = truncate_utf8(text, MAX_CLIPBOARD_TEXT_LEN).as_bytes();
    let mut raw = Vec::with_capacity(4 + bytes.len());
    raw.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
    raw.extend_from_slice(bytes);
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&raw)?;
    let compressed = encoder.finish()?;
    encode_extended_clipboard_msg(CLIPBOARD_PROVIDE | CLIPBOARD_TEXT, &compressed)
}

pub(super) fn decode_extended_clipboard_text(payload: &[u8]) -> Option<String> {
    let max_decompressed = MAX_CLIPBOARD_TEXT_LEN + 4;
    let mut decompressed = Vec::new();
    let mut decoder = ZlibDecoder::new(payload).take((max_decompressed + 1) as u64);
    if let Err(err) = decoder.read_to_end(&mut decompressed) {
        warn!(error = %err, "Failed to decompress RFB Extended Clipboard payload");
        return None;
    }
    if decompressed.len() > max_decompressed {
        warn!(
            limit = MAX_CLIPBOARD_TEXT_LEN,
            "Rejected oversized decompressed RFB Extended Clipboard payload"
        );
        return None;
    }
    if decompressed.len() < 4 {
        warn!("Rejected truncated RFB Extended Clipboard PROVIDE payload");
        return None;
    }
    let text_len = u32::from_be_bytes([
        decompressed[0],
        decompressed[1],
        decompressed[2],
        decompressed[3],
    ]) as usize;
    if text_len > MAX_CLIPBOARD_TEXT_LEN {
        warn!(
            text_len,
            limit = MAX_CLIPBOARD_TEXT_LEN,
            "Rejected RFB Extended Clipboard text exceeding maximum length"
        );
        return None;
    }
    let end = 4usize.checked_add(text_len)?;
    if decompressed.len() < end {
        warn!(
            text_len,
            available = decompressed.len() - 4,
            "Rejected RFB Extended Clipboard payload shorter than declared length"
        );
        return None;
    }
    let decoded = String::from_utf8_lossy(&decompressed[4..end]);
    let trimmed = decoded.trim_end_matches('\0');
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.to_owned())
}

pub(super) fn write_extended_clipboard_caps(
    writer: &Arc<Mutex<TcpStream>>,
) -> Result<(), DisplayError> {
    let msg = encode_extended_clipboard_caps()?;
    let mut guard = lock_unpoisoned(writer);
    guard.write_all(&msg)?;
    guard.flush()?;
    Ok(())
}

pub(super) fn write_extended_clipboard_request(
    writer: &Arc<Mutex<TcpStream>>,
) -> Result<(), DisplayError> {
    let msg = encode_extended_clipboard_msg(CLIPBOARD_REQUEST | CLIPBOARD_TEXT, &[])?;
    let mut guard = lock_unpoisoned(writer);
    guard.write_all(&msg)?;
    guard.flush()?;
    Ok(())
}

pub(super) fn write_extended_clipboard_notify(
    writer: &Arc<Mutex<TcpStream>>,
) -> Result<(), DisplayError> {
    let msg = encode_extended_clipboard_msg(CLIPBOARD_NOTIFY | CLIPBOARD_TEXT, &[])?;
    let mut guard = lock_unpoisoned(writer);
    guard.write_all(&msg)?;
    guard.flush()?;
    Ok(())
}

pub(super) fn write_extended_clipboard_provide(
    writer: &Arc<Mutex<TcpStream>>,
    text: &str,
) -> Result<(), DisplayError> {
    let msg = encode_extended_clipboard_provide(text)?;
    let mut guard = lock_unpoisoned(writer);
    guard.write_all(&msg)?;
    guard.flush()?;
    Ok(())
}

/// Encodes a 24-byte RFB `SetDesktopSize` message (type 251) with a single screen entry.
#[must_use]
pub(crate) fn encode_set_desktop_size(
    width: u16,
    height: u16,
    screen_id: u32,
    screen_flags: u32,
) -> [u8; 24] {
    let mut msg = [0u8; 24];
    let w = width.to_be_bytes();
    let h = height.to_be_bytes();
    msg[0] = MSG_SET_DESKTOP_SIZE;
    msg[1] = 0; // padding
    msg[2..4].copy_from_slice(&w);
    msg[4..6].copy_from_slice(&h);
    msg[6] = 1; // number of screens
    msg[7] = 0; // padding
    msg[8..12].copy_from_slice(&screen_id.to_be_bytes());
    // bytes 12..16: x = 0, y = 0
    msg[16..18].copy_from_slice(&w);
    msg[18..20].copy_from_slice(&h);
    msg[20..24].copy_from_slice(&screen_flags.to_be_bytes());
    msg
}

pub(super) fn write_set_desktop_size(
    writer: &Arc<Mutex<TcpStream>>,
    width: u16,
    height: u16,
    screen_id: u32,
    screen_flags: u32,
) -> Result<(), DisplayError> {
    let msg = encode_set_desktop_size(width, height, screen_id, screen_flags);
    let mut guard = lock_unpoisoned(writer);
    guard.write_all(&msg)?;
    guard.flush()?;
    Ok(())
}

pub(super) fn perform_handshake(
    stream: &mut TcpStream,
    stop: &AtomicBool,
) -> Result<(u32, u32, String), DisplayError> {
    // 1. ProtocolVersion handshake.
    let mut server_version = [0u8; 12];
    read_exact_interruptible(stream, &mut server_version, stop)?;
    if !server_version.starts_with(b"RFB ") || server_version[11] != b'\n' {
        return Err(DisplayError::InvalidProtocolHeader(server_version));
    }
    stream.write_all(RFB_CLIENT_VERSION)?;
    stream.flush()?;

    // 2. Security negotiation (RFB 3.8).
    let mut count_buf = [0u8; 1];
    read_exact_interruptible(stream, &mut count_buf, stop)?;
    let num_types = count_buf[0];
    if num_types == 0 {
        let reason = read_reason_string(stream, stop)?;
        return Err(DisplayError::ServerRejected { reason });
    }

    let mut sec_types = vec![0u8; num_types as usize];
    read_exact_interruptible(stream, &mut sec_types, stop)?;
    if !sec_types.contains(&SECURITY_TYPE_NONE) {
        return Err(DisplayError::UnsupportedSecurityType);
    }

    stream.write_all(&[SECURITY_TYPE_NONE])?;
    stream.flush()?;

    // 3. SecurityResult.
    let mut sec_result = [0u8; 4];
    read_exact_interruptible(stream, &mut sec_result, stop)?;
    let code = u32::from_be_bytes(sec_result);
    if code != 0 {
        let reason = read_reason_string(stream, stop).unwrap_or_default();
        return Err(DisplayError::SecurityRejected { code, reason });
    }

    // 4. ClientInit (shared = 1).
    stream.write_all(&[CLIENT_INIT_SHARED])?;
    stream.flush()?;

    // 5. ServerInit.
    let mut server_init = [0u8; 24];
    read_exact_interruptible(stream, &mut server_init, stop)?;
    let width = u32::from(u16::from_be_bytes([server_init[0], server_init[1]]));
    let height = u32::from(u16::from_be_bytes([server_init[2], server_init[3]]));
    validate_dimensions(width, height)?;

    // Bytes 4..20 are server pixel_format (ignored since we immediately send SetPixelFormat).
    let name_len = u32::from_be_bytes([
        server_init[20],
        server_init[21],
        server_init[22],
        server_init[23],
    ]);
    if name_len > MAX_DESKTOP_NAME_LEN {
        return Err(DisplayError::InvalidNameLength(name_len));
    }
    let mut name_bytes = vec![0u8; name_len as usize];
    read_exact_interruptible(stream, &mut name_bytes, stop)?;
    let name = String::from_utf8_lossy(&name_bytes).into_owned();

    Ok((width, height, name))
}

pub(super) fn send_set_pixel_format_bgra32(stream: &mut TcpStream) -> Result<(), DisplayError> {
    let mut msg = [0u8; 20];
    msg[0] = MSG_SET_PIXEL_FORMAT;
    // bytes 1..4: padding (0)
    msg[4] = 32; // bits-per-pixel
    msg[5] = 24; // depth
    msg[6] = 0; // big-endian-flag = false (little-endian)
    msg[7] = 1; // true-colour-flag = true
    msg[8..10].copy_from_slice(&255u16.to_be_bytes()); // red-max
    msg[10..12].copy_from_slice(&255u16.to_be_bytes()); // green-max
    msg[12..14].copy_from_slice(&255u16.to_be_bytes()); // blue-max
    msg[14] = 16; // red-shift
    msg[15] = 8; // green-shift
    msg[16] = 0; // blue-shift
    // bytes 17..20: padding (0)
    stream.write_all(&msg)?;
    stream.flush()?;
    Ok(())
}

pub(super) fn send_set_encodings(stream: &mut TcpStream) -> Result<(), DisplayError> {
    let encodings = [
        ENCODING_COPY_RECT,
        ENCODING_RAW,
        ENCODING_EXTENDED_DESKTOP_SIZE,
        ENCODING_DESKTOP_SIZE,
        ENCODING_QEMU_EXTENDED_KEY,
        ENCODING_EXTENDED_CLIPBOARD,
    ];
    let mut msg = Vec::with_capacity(4 + encodings.len() * 4);
    msg.push(MSG_SET_ENCODINGS);
    msg.push(0); // padding
    msg.extend_from_slice(&(encodings.len() as u16).to_be_bytes());
    for enc in encodings {
        msg.extend_from_slice(&enc.to_be_bytes());
    }
    stream.write_all(&msg)?;
    stream.flush()?;
    Ok(())
}

fn read_reason_string(stream: &mut TcpStream, stop: &AtomicBool) -> Result<String, DisplayError> {
    let mut len_buf = [0u8; 4];
    read_exact_interruptible(stream, &mut len_buf, stop)?;
    let len = u32::from_be_bytes(len_buf).min(MAX_DESKTOP_NAME_LEN);
    let mut buf = vec![0u8; len as usize];
    read_exact_interruptible(stream, &mut buf, stop)?;
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

pub(super) fn read_exact_interruptible(
    stream: &mut TcpStream,
    buf: &mut [u8],
    stop: &AtomicBool,
) -> Result<(), DisplayError> {
    let mut filled = 0;
    while filled < buf.len() {
        match stream.read(&mut buf[filled..]) {
            Ok(0) => {
                return Err(DisplayError::Io(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "unexpected EOF reading RFB stream",
                )));
            }
            Ok(n) => filled += n,
            Err(e) if is_timeout(&e) => {
                if stop.load(Ordering::Acquire) {
                    return Err(DisplayError::Disconnected);
                }
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(DisplayError::Io(e)),
        }
    }
    Ok(())
}

pub(super) fn discard_bytes(
    stream: &mut TcpStream,
    mut remaining: usize,
    stop: &AtomicBool,
) -> Result<(), DisplayError> {
    let mut scratch = [0u8; 4096];
    while remaining > 0 {
        let to_read = remaining.min(scratch.len());
        read_exact_interruptible(stream, &mut scratch[..to_read], stop)?;
        remaining -= to_read;
    }
    Ok(())
}

pub(super) fn validate_dimensions(width: u32, height: u32) -> Result<(), DisplayError> {
    if width == 0 || height == 0 || width > MAX_DIMENSION || height > MAX_DIMENSION {
        return Err(DisplayError::InvalidDimensions { width, height });
    }
    Ok(())
}

pub(super) fn alloc_framebuffer(width: u32, height: u32) -> Result<Vec<u8>, DisplayError> {
    validate_dimensions(width, height)?;
    let len = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(4))
        .ok_or(DisplayError::InvalidDimensions { width, height })?;
    Ok(vec![0u8; len])
}

pub(super) fn rect_fits(x: u16, y: u16, w: u16, h: u16, fb_width: u32, fb_height: u32) -> bool {
    let right = u32::from(x).checked_add(u32::from(w));
    let bottom = u32::from(y).checked_add(u32::from(h));
    matches!((right, bottom), (Some(r), Some(b)) if r <= fb_width && b <= fb_height)
}

pub(super) fn validate_rect_bounds(
    x: u16,
    y: u16,
    w: u16,
    h: u16,
    fb_width: u32,
    fb_height: u32,
) -> Result<(), DisplayError> {
    if !rect_fits(x, y, w, h, fb_width, fb_height) {
        return Err(DisplayError::InvalidRect {
            x,
            y,
            width: w,
            height: h,
            fb_width,
            fb_height,
        });
    }
    Ok(())
}

pub(super) fn is_timeout(err: &io::Error) -> bool {
    matches!(
        err.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
    )
}
