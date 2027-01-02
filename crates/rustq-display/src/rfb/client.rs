//! Low-level RFC 6143 RFB 3.8 client implementation and server event model.

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tracing::{debug, info, warn};

use crate::{DisplayError, lock_unpoisoned};

use super::protocol::{
    alloc_framebuffer, decode_extended_clipboard_text, decode_latin1, discard_bytes, is_timeout,
    normalize_desktop_size, perform_handshake, read_exact_interruptible, rect_fits,
    send_set_encodings, send_set_pixel_format_bgra32, validate_dimensions, validate_rect_bounds,
    write_client_cut_text, write_extended_clipboard_caps, write_extended_clipboard_notify,
    write_extended_clipboard_provide, write_extended_clipboard_request, write_extended_key_event,
    write_key_event, write_pointer_event, write_set_desktop_size,
};
use super::writer::SharedWriter;
use super::{
    CLIPBOARD_CAPS, CLIPBOARD_NOTIFY, CLIPBOARD_PROVIDE, CLIPBOARD_REQUEST, CLIPBOARD_TEXT,
    CONNECT_TIMEOUT, ENCODING_COPY_RECT, ENCODING_DESKTOP_SIZE, ENCODING_EXTENDED_DESKTOP_SIZE,
    ENCODING_QEMU_EXTENDED_KEY, ENCODING_RAW, FAST_READ_FPS_THRESHOLD, FAST_READ_TIMEOUT,
    MAX_CLIPBOARD_TEXT_LEN, MAX_CUT_TEXT_LEN, MSG_FRAMEBUFFER_UPDATE_REQUEST, READ_TIMEOUT,
    SERVER_MSG_BELL, SERVER_MSG_FRAMEBUFFER_UPDATE, SERVER_MSG_SERVER_CUT_TEXT,
    SERVER_MSG_SET_COLOUR_MAP_ENTRIES,
};

/// Low-level RFC 6143 RFB 3.8 client operating over a split blocking [`TcpStream`].
pub struct RfbClient {
    stream: TcpStream,
    writer: Arc<Mutex<TcpStream>>,
    current_read_timeout: Duration,
    fb_width: u32,
    fb_height: u32,
    framebuffer: Vec<u8>,
    needs_full_update: bool,
    supports_extended_key: bool,
    supports_extended_desktop_size: bool,
    supports_extended_clipboard: bool,
    host_clipboard_text: Option<String>,
    primary_screen_id: u32,
    primary_screen_flags: u32,
    last_requested_size: Option<(u16, u16)>,
}

impl RfbClient {
    /// Connects to `addr`, configures TCP options, completes the RFB 3.8
    /// handshake (`None` auth, shared), requests BGRA8 little-endian pixels,
    /// and advertises `CopyRect`, `Raw`, `ExtendedDesktopSize`, `DesktopSize`,
    /// and `QEMU Extended Key` encodings.
    pub fn connect(addr: SocketAddr, stop: &AtomicBool) -> Result<Self, DisplayError> {
        let stream = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT)?;
        let _ = stream.set_nodelay(true);
        stream.set_read_timeout(Some(READ_TIMEOUT))?;
        Self::from_stream(stream, stop)
    }

    /// Performs the RFB 3.8 handshake on an already-connected stream and splits it
    /// into a reader socket and a cloned shared writer socket.
    pub fn from_stream(mut stream: TcpStream, stop: &AtomicBool) -> Result<Self, DisplayError> {
        let _ = stream.set_nodelay(true);
        stream.set_read_timeout(Some(READ_TIMEOUT))?;

        let (fb_width, fb_height, desktop_name) = perform_handshake(&mut stream, stop)?;
        info!(
            width = fb_width,
            height = fb_height,
            desktop = %desktop_name,
            "RFB 3.8 handshake completed"
        );

        send_set_pixel_format_bgra32(&mut stream)?;
        send_set_encodings(&mut stream)?;

        let writer = Arc::new(Mutex::new(stream.try_clone()?));
        let framebuffer = alloc_framebuffer(fb_width, fb_height)?;
        Ok(Self {
            stream,
            writer,
            current_read_timeout: READ_TIMEOUT,
            fb_width,
            fb_height,
            framebuffer,
            needs_full_update: true,
            supports_extended_key: false,
            supports_extended_desktop_size: false,
            supports_extended_clipboard: false,
            host_clipboard_text: None,
            primary_screen_id: 0,
            primary_screen_flags: 0,
            last_requested_size: None,
        })
    }

    /// Returns `true` if the server has advertised support for the QEMU Extended
    /// Key Event pseudo-encoding (`-258`).
    #[must_use]
    pub fn supports_extended_key(&self) -> bool {
        self.supports_extended_key
    }

    /// Returns `true` if the server has advertised support for `ExtendedDesktopSize` (`-308`).
    #[must_use]
    pub fn supports_extended_desktop_size(&self) -> bool {
        self.supports_extended_desktop_size
    }

    /// Returns `true` if the server has advertised support for Extended Clipboard (`0xC0A1E5CE`).
    #[must_use]
    pub fn supports_extended_clipboard(&self) -> bool {
        self.supports_extended_clipboard
    }

    /// Returns the primary screen ID reported by `ExtendedDesktopSize` (`-308`).
    #[must_use]
    pub fn primary_screen_id(&self) -> u32 {
        self.primary_screen_id
    }

    /// Returns the primary screen flags reported by `ExtendedDesktopSize` (`-308`).
    #[must_use]
    pub fn primary_screen_flags(&self) -> u32 {
        self.primary_screen_flags
    }

    /// Returns a clone of the shared writer handle for low-latency UI writes.
    #[must_use]
    pub fn shared_writer(&self) -> Arc<Mutex<TcpStream>> {
        Arc::clone(&self.writer)
    }

    pub(super) fn sync_read_timeout(&mut self, target_fps: u32) {
        let desired = if target_fps >= FAST_READ_FPS_THRESHOLD {
            FAST_READ_TIMEOUT
        } else {
            READ_TIMEOUT
        };
        if desired != self.current_read_timeout
            && self.stream.set_read_timeout(Some(desired)).is_ok()
        {
            self.current_read_timeout = desired;
        }
    }

    /// Current framebuffer width in pixels.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.fb_width
    }

    /// Current framebuffer height in pixels.
    #[must_use]
    pub fn height(&self) -> u32 {
        self.fb_height
    }

    /// Read-only view of the reusable BGRA8 framebuffer.
    #[must_use]
    pub fn framebuffer(&self) -> &[u8] {
        &self.framebuffer
    }

    /// Sends a `FramebufferUpdateRequest` for the full current framebuffer.
    ///
    /// Uses `incremental = 0` on the initial request and immediately after a
    /// `DesktopSize` resize; subsequent requests use `incremental = 1`.
    pub fn send_update_request(&mut self) -> Result<(), DisplayError> {
        let incremental = u8::from(!self.needs_full_update);
        let w = u16::try_from(self.fb_width).map_err(|_| DisplayError::InvalidDimensions {
            width: self.fb_width,
            height: self.fb_height,
        })?;
        let h = u16::try_from(self.fb_height).map_err(|_| DisplayError::InvalidDimensions {
            width: self.fb_width,
            height: self.fb_height,
        })?;
        let mut msg = [0u8; 10];
        msg[0] = MSG_FRAMEBUFFER_UPDATE_REQUEST;
        msg[1] = incremental;
        msg[2..4].copy_from_slice(&0u16.to_be_bytes());
        msg[4..6].copy_from_slice(&0u16.to_be_bytes());
        msg[6..8].copy_from_slice(&w.to_be_bytes());
        msg[8..10].copy_from_slice(&h.to_be_bytes());
        let mut guard = lock_unpoisoned(&self.writer);
        guard.write_all(&msg)?;
        guard.flush()?;
        self.needs_full_update = false;
        Ok(())
    }

    /// Sends an RFB `KeyEvent` (message type 4).
    pub fn send_key_event(&mut self, keysym: u32, down: bool) -> Result<(), DisplayError> {
        write_key_event(&self.writer, keysym, down)
    }

    /// Sends a QEMU Extended Key Event (message type 255, subtype 0) when supported
    /// by the server and `keycode != 0`; otherwise falls back to standard `KeyEvent`
    /// (message type 4) using `keysym`.
    pub fn send_extended_key_event(
        &mut self,
        keysym: u32,
        keycode: u32,
        down: bool,
    ) -> Result<(), DisplayError> {
        if self.supports_extended_key && keycode != 0 {
            write_extended_key_event(&self.writer, keysym, keycode, down)
        } else if keysym != 0 {
            write_key_event(&self.writer, keysym, down)
        } else {
            Ok(())
        }
    }

    /// Sends an RFB `PointerEvent` (message type 5).
    pub fn send_pointer_event(&mut self, x: u16, y: u16, buttons: u8) -> Result<(), DisplayError> {
        write_pointer_event(&self.writer, x, y, buttons)
    }

    /// Sends an RFB `ClientCutText` (message type 6). Uses Extended Clipboard
    /// (`NOTIFY | TEXT`) when negotiated with the server, or ISO-8859-1 otherwise.
    pub fn send_client_cut_text(&mut self, text: &str) -> Result<(), DisplayError> {
        self.host_clipboard_text = Some(text.to_owned());
        if self.supports_extended_clipboard {
            write_extended_clipboard_notify(&self.writer)
        } else {
            write_client_cut_text(&self.writer, text)
        }
    }

    /// Sends an RFB `SetDesktopSize` request (message type 251) when supported by
    /// the server. Clamps dimensions to `640..=3840` × `400..=2160`, rounds down to
    /// multiples of `8`, and discards duplicate consecutive requests.
    pub fn send_set_desktop_size(&mut self, width: u16, height: u16) -> Result<bool, DisplayError> {
        if !self.supports_extended_desktop_size {
            return Ok(false);
        }
        let normalized = normalize_desktop_size(width, height);
        if self.last_requested_size == Some(normalized) {
            return Ok(false);
        }
        write_set_desktop_size(
            &self.writer,
            normalized.0,
            normalized.1,
            self.primary_screen_id,
            self.primary_screen_flags,
        )?;
        self.last_requested_size = Some(normalized);
        Ok(true)
    }

    /// Attempts to read and process a single server message.
    ///
    /// Returns:
    /// - `Ok(ServerEvent::Timeout)` if reading the message type byte timed out.
    /// - `Ok(ServerEvent::FramebufferUpdated)` if a `FramebufferUpdate` was applied.
    /// - `Ok(ServerEvent::DesktopResized)` if a `DesktopSize` pseudo-encoding resized the buffer.
    /// - `Ok(ServerEvent::ServerCutText(text))` if a `ServerCutText` payload was received.
    /// - `Ok(ServerEvent::Ignored)` for `SetColourMapEntries`, `Bell`, or oversized/empty `ServerCutText`.
    pub fn poll_server_message(&mut self, stop: &AtomicBool) -> Result<ServerEvent, DisplayError> {
        self.poll_server_message_with_writer(stop, None)
    }

    pub(super) fn poll_server_message_with_writer(
        &mut self,
        stop: &AtomicBool,
        shared_writer: Option<&SharedWriter>,
    ) -> Result<ServerEvent, DisplayError> {
        let mut msg_type = [0u8; 1];
        match self.stream.read(&mut msg_type) {
            Ok(0) => {
                return Err(DisplayError::Io(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "RFB server closed connection",
                )));
            }
            Ok(_) => {}
            Err(e) if is_timeout(&e) => return Ok(ServerEvent::Timeout),
            Err(e) => return Err(DisplayError::Io(e)),
        }

        match msg_type[0] {
            SERVER_MSG_FRAMEBUFFER_UPDATE => self.handle_framebuffer_update(stop),
            SERVER_MSG_SET_COLOUR_MAP_ENTRIES => {
                self.consume_colour_map_entries(stop)?;
                Ok(ServerEvent::Ignored)
            }
            SERVER_MSG_BELL => Ok(ServerEvent::Ignored),
            SERVER_MSG_SERVER_CUT_TEXT => {
                match self.consume_server_cut_text(stop, shared_writer)? {
                    Some(text) => Ok(ServerEvent::ServerCutText(text)),
                    None => Ok(ServerEvent::Ignored),
                }
            }
            other => Err(DisplayError::UnexpectedMessageType(other)),
        }
    }

    fn handle_framebuffer_update(
        &mut self,
        stop: &AtomicBool,
    ) -> Result<ServerEvent, DisplayError> {
        let mut header = [0u8; 3];
        read_exact_interruptible(&mut self.stream, &mut header, stop)?;
        let num_rects = u16::from_be_bytes([header[1], header[2]]);

        let mut resized = false;
        let mut has_pixels = false;
        for _ in 0..num_rects {
            let mut rect_hdr = [0u8; 12];
            read_exact_interruptible(&mut self.stream, &mut rect_hdr, stop)?;

            let x = u16::from_be_bytes([rect_hdr[0], rect_hdr[1]]);
            let y = u16::from_be_bytes([rect_hdr[2], rect_hdr[3]]);
            let w = u16::from_be_bytes([rect_hdr[4], rect_hdr[5]]);
            let h = u16::from_be_bytes([rect_hdr[6], rect_hdr[7]]);
            let encoding =
                i32::from_be_bytes([rect_hdr[8], rect_hdr[9], rect_hdr[10], rect_hdr[11]]);

            match encoding {
                ENCODING_RAW => {
                    self.apply_raw_rect(x, y, w, h, stop)?;
                    has_pixels = true;
                }
                ENCODING_COPY_RECT => {
                    self.apply_copy_rect(x, y, w, h, stop)?;
                    has_pixels = true;
                }
                ENCODING_DESKTOP_SIZE => {
                    self.apply_desktop_size(w, h)?;
                    resized = true;
                }
                ENCODING_EXTENDED_DESKTOP_SIZE => {
                    if self.apply_extended_desktop_size(x, y, w, h, stop)? {
                        resized = true;
                    }
                }
                ENCODING_QEMU_EXTENDED_KEY => {
                    // Pseudo-encoding with 0 payload bytes announcing QEMU Extended Key Event support.
                    self.supports_extended_key = true;
                    debug!("RFB server advertised QEMU Extended Key Event (-258)");
                }
                other => return Err(DisplayError::UnsupportedEncoding(other)),
            }
        }

        if resized {
            Ok(ServerEvent::DesktopResized)
        } else if has_pixels {
            Ok(ServerEvent::FramebufferUpdated)
        } else {
            Ok(ServerEvent::Ignored)
        }
    }

    fn apply_raw_rect(
        &mut self,
        x: u16,
        y: u16,
        w: u16,
        h: u16,
        stop: &AtomicBool,
    ) -> Result<(), DisplayError> {
        validate_rect_bounds(x, y, w, h, self.fb_width, self.fb_height)?;
        if w == 0 || h == 0 {
            return Ok(());
        }

        let fb_stride = self.fb_width as usize * 4;
        let row_bytes = w as usize * 4;
        let start_x = x as usize * 4;

        for row in 0..(h as usize) {
            let dst_y = y as usize + row;
            let dst_start = dst_y * fb_stride + start_x;
            let dst_slice = &mut self.framebuffer[dst_start..dst_start + row_bytes];
            read_exact_interruptible(&mut self.stream, dst_slice, stop)?;
            for pixel in dst_slice.as_chunks_mut::<4>().0 {
                pixel[3] = 255;
            }
        }
        Ok(())
    }

    fn apply_copy_rect(
        &mut self,
        dst_x: u16,
        dst_y: u16,
        w: u16,
        h: u16,
        stop: &AtomicBool,
    ) -> Result<(), DisplayError> {
        let mut src_buf = [0u8; 4];
        read_exact_interruptible(&mut self.stream, &mut src_buf, stop)?;
        let src_x = u16::from_be_bytes([src_buf[0], src_buf[1]]);
        let src_y = u16::from_be_bytes([src_buf[2], src_buf[3]]);

        validate_rect_bounds(dst_x, dst_y, w, h, self.fb_width, self.fb_height)?;
        if !rect_fits(src_x, src_y, w, h, self.fb_width, self.fb_height) {
            return Err(DisplayError::InvalidCopySource {
                src_x,
                src_y,
                width: w,
                height: h,
                fb_width: self.fb_width,
                fb_height: self.fb_height,
            });
        }
        if w == 0 || h == 0 || (src_x == dst_x && src_y == dst_y) {
            return Ok(());
        }

        let fb_stride = self.fb_width as usize * 4;
        let row_bytes = w as usize * 4;
        let src_x_bytes = src_x as usize * 4;
        let dst_x_bytes = dst_x as usize * 4;
        let height = h as usize;

        // Direction-aware row copy plus `copy_within` handles all vertical and
        // horizontal overlap cases without allocating a temporary rect buffer.
        if dst_y > src_y {
            for row in (0..height).rev() {
                let src_start = (src_y as usize + row) * fb_stride + src_x_bytes;
                let dst_start = (dst_y as usize + row) * fb_stride + dst_x_bytes;
                self.framebuffer
                    .copy_within(src_start..src_start + row_bytes, dst_start);
            }
        } else {
            for row in 0..height {
                let src_start = (src_y as usize + row) * fb_stride + src_x_bytes;
                let dst_start = (dst_y as usize + row) * fb_stride + dst_x_bytes;
                self.framebuffer
                    .copy_within(src_start..src_start + row_bytes, dst_start);
            }
        }
        Ok(())
    }

    fn apply_desktop_size(&mut self, width: u16, height: u16) -> Result<(), DisplayError> {
        let new_w = u32::from(width);
        let new_h = u32::from(height);
        validate_dimensions(new_w, new_h)?;

        let new_len = (new_w as usize)
            .checked_mul(new_h as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or(DisplayError::InvalidDimensions {
                width: new_w,
                height: new_h,
            })?;

        self.framebuffer.clear();
        self.framebuffer.resize(new_len, 0);
        self.fb_width = new_w;
        self.fb_height = new_h;
        self.needs_full_update = true;
        debug!(width = new_w, height = new_h, "RFB desktop resized");
        Ok(())
    }

    fn apply_extended_desktop_size(
        &mut self,
        reason: u16,
        status: u16,
        width: u16,
        height: u16,
        stop: &AtomicBool,
    ) -> Result<bool, DisplayError> {
        let mut hdr = [0u8; 4];
        read_exact_interruptible(&mut self.stream, &mut hdr, stop)?;
        let num_screens = usize::from(hdr[0]);
        for idx in 0..num_screens {
            let mut screen = [0u8; 16];
            read_exact_interruptible(&mut self.stream, &mut screen, stop)?;
            if idx == 0 {
                self.primary_screen_id =
                    u32::from_be_bytes([screen[0], screen[1], screen[2], screen[3]]);
                self.primary_screen_flags =
                    u32::from_be_bytes([screen[12], screen[13], screen[14], screen[15]]);
            }
        }
        self.supports_extended_desktop_size = true;
        if status != 0 {
            debug!(
                reason,
                status, width, height, "RFB ExtendedDesktopSize reported non-zero status"
            );
        } else {
            debug!(
                reason,
                width,
                height,
                screen_id = self.primary_screen_id,
                flags = self.primary_screen_flags,
                "RFB server advertised ExtendedDesktopSize (-308)"
            );
        }
        if u32::from(width) != self.fb_width || u32::from(height) != self.fb_height {
            self.apply_desktop_size(width, height)?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    fn consume_colour_map_entries(&mut self, stop: &AtomicBool) -> Result<(), DisplayError> {
        let mut hdr = [0u8; 5];
        read_exact_interruptible(&mut self.stream, &mut hdr, stop)?;
        let num_colours = u16::from_be_bytes([hdr[3], hdr[4]]) as usize;
        discard_bytes(&mut self.stream, num_colours * 6, stop)
    }

    fn consume_server_cut_text(
        &mut self,
        stop: &AtomicBool,
        shared_writer: Option<&SharedWriter>,
    ) -> Result<Option<String>, DisplayError> {
        let mut hdr = [0u8; 7];
        read_exact_interruptible(&mut self.stream, &mut hdr, stop)?;
        let raw_len = i32::from_be_bytes([hdr[3], hdr[4], hdr[5], hdr[6]]);
        if raw_len < 0 {
            return self.consume_extended_clipboard(raw_len.unsigned_abs(), stop, shared_writer);
        }
        let length = raw_len as u32;
        if length > MAX_CUT_TEXT_LEN {
            return Err(DisplayError::InvalidCutTextLength(length));
        }
        let len = length as usize;
        if len == 0 {
            return Ok(None);
        }
        if len > MAX_CLIPBOARD_TEXT_LEN {
            warn!(
                length,
                limit = MAX_CLIPBOARD_TEXT_LEN,
                "Draining oversized RFB ServerCutText payload"
            );
            discard_bytes(&mut self.stream, len, stop)?;
            return Ok(None);
        }
        let mut buf = vec![0u8; len];
        read_exact_interruptible(&mut self.stream, &mut buf, stop)?;
        Ok(Some(decode_latin1(&buf)))
    }

    fn consume_extended_clipboard(
        &mut self,
        ext_len: u32,
        stop: &AtomicBool,
        shared_writer: Option<&SharedWriter>,
    ) -> Result<Option<String>, DisplayError> {
        if !(4..=MAX_CUT_TEXT_LEN).contains(&ext_len) {
            return Err(DisplayError::InvalidCutTextLength(ext_len));
        }
        let mut flags_buf = [0u8; 4];
        read_exact_interruptible(&mut self.stream, &mut flags_buf, stop)?;
        let flags = u32::from_be_bytes(flags_buf);
        let payload_len = (ext_len - 4) as usize;
        let mut payload = vec![0u8; payload_len];
        read_exact_interruptible(&mut self.stream, &mut payload, stop)?;

        if flags & CLIPBOARD_CAPS != 0 {
            self.supports_extended_clipboard = true;
            if let Some(sw) = shared_writer {
                sw.set_supports_extended_clipboard(true);
            }
            debug!(flags, "RFB server advertised Extended Clipboard CAPS");
            write_extended_clipboard_caps(&self.writer)?;
            return Ok(None);
        }

        if flags & CLIPBOARD_NOTIFY != 0 {
            if flags & CLIPBOARD_TEXT != 0 {
                write_extended_clipboard_request(&self.writer)?;
            }
            return Ok(None);
        }

        if flags & CLIPBOARD_PROVIDE != 0 {
            if flags & CLIPBOARD_TEXT != 0 {
                return Ok(decode_extended_clipboard_text(&payload));
            }
            return Ok(None);
        }

        if flags & CLIPBOARD_REQUEST != 0 {
            if flags & CLIPBOARD_TEXT != 0 {
                let host_text = match shared_writer {
                    Some(sw) => sw.host_clipboard_text(),
                    None => self.host_clipboard_text.clone(),
                };
                if let Some(text) = host_text {
                    write_extended_clipboard_provide(&self.writer, &text)?;
                }
            }
            return Ok(None);
        }

        Ok(None)
    }
}

/// Outcome of a single [`RfbClient::poll_server_message`] call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerEvent {
    Timeout,
    FramebufferUpdated,
    DesktopResized,
    ServerCutText(String),
    Ignored,
}
