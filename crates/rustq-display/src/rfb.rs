//! Pure safe Rust RFC 6143 RFB 3.8 client and session worker loop.

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use tracing::{debug, info, warn};

use crate::{
    DisplayCommand, DisplayConnectionState, DisplayError, DisplayFrame, MAX_TARGET_FPS,
    NotifyCallback, lock_unpoisoned,
};

const RFB_CLIENT_VERSION: &[u8; 12] = b"RFB 003.008\n";
const SECURITY_TYPE_NONE: u8 = 1;
const CLIENT_INIT_SHARED: u8 = 1;

const MSG_SET_PIXEL_FORMAT: u8 = 0;
const MSG_SET_ENCODINGS: u8 = 2;
const MSG_FRAMEBUFFER_UPDATE_REQUEST: u8 = 3;
const MSG_KEY_EVENT: u8 = 4;
const MSG_POINTER_EVENT: u8 = 5;
const MSG_CLIENT_CUT_TEXT: u8 = 6;
const MSG_SET_DESKTOP_SIZE: u8 = 251;
const MSG_QEMU_CLIENT_MESSAGE: u8 = 255;
const QEMU_SUBMSG_EXTENDED_KEY_EVENT: u8 = 0;

const SERVER_MSG_FRAMEBUFFER_UPDATE: u8 = 0;
const SERVER_MSG_SET_COLOUR_MAP_ENTRIES: u8 = 1;
const SERVER_MSG_BELL: u8 = 2;
const SERVER_MSG_SERVER_CUT_TEXT: u8 = 3;

const ENCODING_RAW: i32 = 0;
const ENCODING_COPY_RECT: i32 = 1;
const ENCODING_DESKTOP_SIZE: i32 = -223;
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

const EXTENDED_CLIPBOARD_CAPS_FLAGS: u32 =
    CLIPBOARD_CAPS | CLIPBOARD_TEXT | CLIPBOARD_NOTIFY | CLIPBOARD_REQUEST | CLIPBOARD_PROVIDE;

/// Minimum width requested via RFB `SetDesktopSize` (multiple of 8).
pub const MIN_DESKTOP_WIDTH: u16 = 640;
/// Maximum width requested via RFB `SetDesktopSize` (multiple of 8).
pub const MAX_DESKTOP_WIDTH: u16 = 3840;
/// Minimum height requested via RFB `SetDesktopSize` (multiple of 8).
pub const MIN_DESKTOP_HEIGHT: u16 = 400;
/// Maximum height requested via RFB `SetDesktopSize` (multiple of 8).
pub const MAX_DESKTOP_HEIGHT: u16 = 2160;

/// Clamps requested desktop dimensions to `640..=3840` × `400..=2160` and rounds
/// both down to multiples of `8` for EDID/DRM compatibility.
#[must_use]
pub fn normalize_desktop_size(width: u16, height: u16) -> (u16, u16) {
    let w = (width.clamp(MIN_DESKTOP_WIDTH, MAX_DESKTOP_WIDTH) / 8) * 8;
    let h = (height.clamp(MIN_DESKTOP_HEIGHT, MAX_DESKTOP_HEIGHT) / 8) * 8;
    (w, h)
}

const MAX_DIMENSION: u32 = 4096;
const MAX_DESKTOP_NAME_LEN: u32 = 1024 * 1024;
/// Maximum clipboard text length accepted or transmitted via RFB CutText (1 MiB).
pub const MAX_CLIPBOARD_TEXT_LEN: usize = 1024 * 1024;
const MAX_CUT_TEXT_LEN: u32 = 16 * 1024 * 1024;
const READ_TIMEOUT: Duration = Duration::from_millis(250);
const FAST_READ_TIMEOUT: Duration = Duration::from_millis(50);
const FAST_READ_FPS_THRESHOLD: u32 = 30;
const POINTER_MOVE_THROTTLE: Duration = Duration::from_millis(8);
const CONNECT_TIMEOUT: Duration = Duration::from_millis(1000);
const CONNECT_RETRY_BUDGET: Duration = Duration::from_secs(10);
const CONNECT_BACKOFF_STEPS: [Duration; 3] = [
    Duration::from_millis(100),
    Duration::from_millis(250),
    Duration::from_millis(500),
];
const STOP_POLL_SLICE: Duration = Duration::from_millis(50);

#[derive(Default)]
struct PointerThrottleState {
    last_buttons: Option<u8>,
    last_move_sent: Option<Instant>,
}

/// Thread-safe handle to the cloned RFB TCP writer socket.
///
/// Allows UI threads to transmit `KeyEvent` and `PointerEvent` messages directly
/// with sub-millisecond latency without waiting for the reader's `read_timeout`.
pub(crate) struct SharedWriter {
    stream: Mutex<Option<Arc<Mutex<TcpStream>>>>,
    pointer_state: Mutex<PointerThrottleState>,
    supports_extended_key: AtomicBool,
    supports_extended_desktop_size: AtomicBool,
    supports_extended_clipboard: AtomicBool,
    host_clipboard_text: Mutex<Option<String>>,
    primary_screen_id: AtomicU32,
    primary_screen_flags: AtomicU32,
    last_requested_size: Mutex<Option<(u16, u16)>>,
}

impl SharedWriter {
    pub(crate) fn new() -> Self {
        Self {
            stream: Mutex::new(None),
            pointer_state: Mutex::new(PointerThrottleState::default()),
            supports_extended_key: AtomicBool::new(false),
            supports_extended_desktop_size: AtomicBool::new(false),
            supports_extended_clipboard: AtomicBool::new(false),
            host_clipboard_text: Mutex::new(None),
            primary_screen_id: AtomicU32::new(0),
            primary_screen_flags: AtomicU32::new(0),
            last_requested_size: Mutex::new(None),
        }
    }

    pub(crate) fn set(&self, writer: Arc<Mutex<TcpStream>>) {
        *lock_unpoisoned(&self.stream) = Some(writer);
        *lock_unpoisoned(&self.pointer_state) = PointerThrottleState::default();
        self.supports_extended_key.store(false, Ordering::Release);
        self.supports_extended_desktop_size
            .store(false, Ordering::Release);
        self.supports_extended_clipboard
            .store(false, Ordering::Release);
        *lock_unpoisoned(&self.host_clipboard_text) = None;
        self.primary_screen_id.store(0, Ordering::Release);
        self.primary_screen_flags.store(0, Ordering::Release);
        *lock_unpoisoned(&self.last_requested_size) = None;
    }

    pub(crate) fn clear(&self) {
        *lock_unpoisoned(&self.stream) = None;
        *lock_unpoisoned(&self.pointer_state) = PointerThrottleState::default();
        self.supports_extended_key.store(false, Ordering::Release);
        self.supports_extended_desktop_size
            .store(false, Ordering::Release);
        self.supports_extended_clipboard
            .store(false, Ordering::Release);
        *lock_unpoisoned(&self.host_clipboard_text) = None;
        self.primary_screen_id.store(0, Ordering::Release);
        self.primary_screen_flags.store(0, Ordering::Release);
        *lock_unpoisoned(&self.last_requested_size) = None;
    }

    pub(crate) fn set_supports_extended_clipboard(&self, supported: bool) {
        self.supports_extended_clipboard
            .store(supported, Ordering::Release);
    }

    pub(crate) fn supports_extended_clipboard(&self) -> bool {
        self.supports_extended_clipboard.load(Ordering::Acquire)
    }

    pub(crate) fn host_clipboard_text(&self) -> Option<String> {
        lock_unpoisoned(&self.host_clipboard_text).clone()
    }

    pub(crate) fn set_supports_extended_key(&self, supported: bool) {
        self.supports_extended_key
            .store(supported, Ordering::Release);
    }

    pub(crate) fn supports_extended_key(&self) -> bool {
        self.supports_extended_key.load(Ordering::Acquire)
    }

    pub(crate) fn set_extended_desktop_size_info(
        &self,
        supported: bool,
        screen_id: u32,
        screen_flags: u32,
    ) {
        self.primary_screen_id.store(screen_id, Ordering::Release);
        self.primary_screen_flags
            .store(screen_flags, Ordering::Release);
        self.supports_extended_desktop_size
            .store(supported, Ordering::Release);
    }

    pub(crate) fn supports_extended_desktop_size(&self) -> bool {
        self.supports_extended_desktop_size.load(Ordering::Acquire)
    }

    pub(crate) fn send_set_desktop_size(
        &self,
        width: u16,
        height: u16,
    ) -> Result<bool, DisplayError> {
        if !self.supports_extended_desktop_size() {
            return Ok(false);
        }
        let Some(writer) = self.get() else {
            return Ok(false);
        };
        let normalized = normalize_desktop_size(width, height);
        let mut last = lock_unpoisoned(&self.last_requested_size);
        if *last == Some(normalized) {
            return Ok(false);
        }
        let screen_id = self.primary_screen_id.load(Ordering::Acquire);
        let screen_flags = self.primary_screen_flags.load(Ordering::Acquire);
        write_set_desktop_size(&writer, normalized.0, normalized.1, screen_id, screen_flags)?;
        *last = Some(normalized);
        Ok(true)
    }

    pub(crate) fn get(&self) -> Option<Arc<Mutex<TcpStream>>> {
        lock_unpoisoned(&self.stream).clone()
    }

    pub(crate) fn send_key_event(&self, down: bool, keysym: u32) -> Result<bool, DisplayError> {
        let Some(writer) = self.get() else {
            return Ok(false);
        };
        write_key_event(&writer, keysym, down)?;
        Ok(true)
    }

    pub(crate) fn send_extended_key_event(
        &self,
        down: bool,
        keysym: u32,
        keycode: u32,
    ) -> Result<bool, DisplayError> {
        let Some(writer) = self.get() else {
            return Ok(false);
        };
        if self.supports_extended_key() && keycode != 0 {
            write_extended_key_event(&writer, keysym, keycode, down)?;
            Ok(true)
        } else if keysym != 0 {
            write_key_event(&writer, keysym, down)?;
            Ok(true)
        } else {
            Ok(true)
        }
    }

    pub(crate) fn send_pointer_event(
        &self,
        button_mask: u8,
        x: u16,
        y: u16,
    ) -> Result<bool, DisplayError> {
        let Some(writer) = self.get() else {
            return Ok(false);
        };

        let now = Instant::now();
        {
            let mut state = lock_unpoisoned(&self.pointer_state);
            let is_pure_move = state.last_buttons == Some(button_mask);
            if is_pure_move
                && state
                    .last_move_sent
                    .is_some_and(|prev| now.duration_since(prev) < POINTER_MOVE_THROTTLE)
            {
                return Ok(true);
            }
            state.last_buttons = Some(button_mask);
            state.last_move_sent = Some(now);
        }

        write_pointer_event(&writer, x, y, button_mask)?;
        Ok(true)
    }

    pub(crate) fn send_client_cut_text(&self, text: &str) -> Result<bool, DisplayError> {
        *lock_unpoisoned(&self.host_clipboard_text) = Some(text.to_owned());
        let Some(writer) = self.get() else {
            return Ok(false);
        };
        if self.supports_extended_clipboard() {
            write_extended_clipboard_notify(&writer)?;
        } else {
            write_client_cut_text(&writer, text)?;
        }
        Ok(true)
    }
}

/// Shared state between [`crate::VncDisplaySession`] and the RFB worker thread.
pub(crate) struct SharedSessionState {
    pub(crate) latest_frame: Arc<Mutex<Option<DisplayFrame>>>,
    pub(crate) latest_clipboard: Arc<Mutex<Option<String>>>,
    pub(crate) generation: Arc<AtomicU64>,
    pub(crate) connection_state: Arc<Mutex<DisplayConnectionState>>,
    pub(crate) stop: Arc<AtomicBool>,
    pub(crate) target_fps: Arc<AtomicU32>,
    pub(crate) writer: Arc<SharedWriter>,
    pub(crate) on_notify: Option<NotifyCallback>,
}

impl SharedSessionState {
    fn set_state(&self, state: DisplayConnectionState) {
        *lock_unpoisoned(&self.connection_state) = state;
        self.notify();
    }

    fn publish_frame(&self, width: u32, height: u32, bgra: &[u8]) {
        let next_gen = self.generation.fetch_add(1, Ordering::AcqRel) + 1;
        let frame = DisplayFrame {
            width,
            height,
            generation: next_gen,
            bgra: bgra.to_vec(),
        };
        *lock_unpoisoned(&self.latest_frame) = Some(frame);
        self.notify();
    }

    fn publish_clipboard(&self, text: String) {
        *lock_unpoisoned(&self.latest_clipboard) = Some(text);
        self.notify();
    }

    fn notify(&self) {
        if let Some(cb) = &self.on_notify {
            cb();
        }
    }

    fn should_stop(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }
}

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

    fn sync_read_timeout(&mut self, target_fps: u32) {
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

    fn poll_server_message_with_writer(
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

/// Main background worker thread loop.
pub(crate) fn run_session(
    addr: SocketAddr,
    shared: SharedSessionState,
    cmd_rx: Receiver<DisplayCommand>,
) {
    shared.set_state(DisplayConnectionState::Connecting);

    let mut client = match connect_with_retry(addr, &shared, &cmd_rx) {
        Ok(Some(c)) => c,
        Ok(None) => {
            shared.writer.clear();
            shared.set_state(DisplayConnectionState::Disconnected);
            return;
        }
        Err(err) => {
            warn!(%addr, error = %err, "Failed to connect to RFB server");
            shared.writer.clear();
            shared.set_state(DisplayConnectionState::Failed);
            return;
        }
    };

    shared.writer.set(client.shared_writer());
    shared.set_state(DisplayConnectionState::Connected);

    let mut awaiting_update = false;
    let mut next_request_at = Instant::now();
    let mut last_seen_fps = shared.target_fps.load(Ordering::Acquire);
    client.sync_read_timeout(last_seen_fps);

    while !shared.should_stop() {
        // Drain pending control and fallback input commands.
        if !drain_commands(&cmd_rx, &mut client, &shared) {
            break;
        }

        if shared.should_stop() {
            break;
        }

        let target_fps = shared
            .target_fps
            .load(Ordering::Acquire)
            .min(MAX_TARGET_FPS);
        if target_fps != last_seen_fps {
            client.sync_read_timeout(target_fps);
            if target_fps > last_seen_fps {
                // Speed up immediately when transitioning from 8 FPS preview to 60 FPS interactive.
                next_request_at = Instant::now();
            }
            last_seen_fps = target_fps;
        }

        if !awaiting_update {
            if target_fps == 0 {
                // Paused: sleep lightly while remaining responsive to commands/stop.
                std::thread::sleep(STOP_POLL_SLICE);
                continue;
            }

            let now = Instant::now();
            if now < next_request_at {
                let sleep_for = (next_request_at - now).min(Duration::from_millis(16));
                std::thread::sleep(sleep_for);
                continue;
            }

            if let Err(err) = client.send_update_request() {
                warn!(%addr, error = %err, "Failed to send FramebufferUpdateRequest");
                shared.writer.clear();
                shared.set_state(DisplayConnectionState::Failed);
                return;
            }

            awaiting_update = true;
            if let Some(interval) = fps_interval(target_fps) {
                next_request_at = now + interval;
            }
        }

        match client.poll_server_message_with_writer(&shared.stop, Some(&shared.writer)) {
            Ok(ServerEvent::Timeout) => {
                // Normal read timeout: loop back to check stop and commands.
            }
            Ok(ServerEvent::FramebufferUpdated) => {
                sync_capabilities(&client, &shared);
                awaiting_update = false;
                shared.publish_frame(client.width(), client.height(), client.framebuffer());
            }
            Ok(ServerEvent::DesktopResized) => {
                sync_capabilities(&client, &shared);
                awaiting_update = false;
                // Request a full non-incremental update on the very next iteration.
                next_request_at = Instant::now();
            }
            Ok(ServerEvent::ServerCutText(text)) => {
                sync_capabilities(&client, &shared);
                shared.publish_clipboard(text);
            }
            Ok(ServerEvent::Ignored) => {
                sync_capabilities(&client, &shared);
                // Colour map, bell, cut text, or pseudo-encoding consumed; keep waiting if needed.
            }
            Err(err) => {
                if shared.should_stop() {
                    break;
                }
                warn!(%addr, error = %err, "RFB session error");
                shared.writer.clear();
                shared.set_state(DisplayConnectionState::Failed);
                return;
            }
        }
    }

    shared.writer.clear();
    shared.set_state(DisplayConnectionState::Disconnected);
}

fn connect_with_retry(
    addr: SocketAddr,
    shared: &SharedSessionState,
    cmd_rx: &Receiver<DisplayCommand>,
) -> Result<Option<RfbClient>, DisplayError> {
    let deadline = Instant::now() + CONNECT_RETRY_BUDGET;
    let mut attempt = 0usize;

    loop {
        if shared.should_stop() || check_disconnect_command(cmd_rx) {
            return Ok(None);
        }

        match RfbClient::connect(addr, &shared.stop) {
            Ok(client) => return Ok(Some(client)),
            Err(err) => {
                if shared.should_stop() {
                    return Ok(None);
                }
                let last_error = err.to_string();
                let now = Instant::now();
                if now >= deadline {
                    return Err(DisplayError::ConnectTimeout { addr, last_error });
                }

                let backoff = CONNECT_BACKOFF_STEPS[attempt.min(CONNECT_BACKOFF_STEPS.len() - 1)];
                attempt = attempt.saturating_add(1);
                let sleep_until = (now + backoff).min(deadline);
                debug!(%addr, error = %last_error, ?backoff, "Retrying RFB connection");

                while Instant::now() < sleep_until {
                    if shared.should_stop() || check_disconnect_command(cmd_rx) {
                        return Ok(None);
                    }
                    let remaining = sleep_until.saturating_duration_since(Instant::now());
                    std::thread::sleep(remaining.min(STOP_POLL_SLICE));
                }
            }
        }
    }
}

fn check_disconnect_command(cmd_rx: &Receiver<DisplayCommand>) -> bool {
    while let Ok(cmd) = cmd_rx.try_recv() {
        if matches!(cmd, DisplayCommand::Disconnect) {
            return true;
        }
    }
    false
}

fn sync_capabilities(client: &RfbClient, shared: &SharedSessionState) {
    if client.supports_extended_key() {
        shared.writer.set_supports_extended_key(true);
    }
    if client.supports_extended_desktop_size() {
        shared.writer.set_extended_desktop_size_info(
            true,
            client.primary_screen_id(),
            client.primary_screen_flags(),
        );
    }
    if client.supports_extended_clipboard() {
        shared.writer.set_supports_extended_clipboard(true);
    }
}

/// Returns `false` if the worker should disconnect and exit.
fn drain_commands(
    cmd_rx: &Receiver<DisplayCommand>,
    client: &mut RfbClient,
    shared: &SharedSessionState,
) -> bool {
    while let Ok(cmd) = cmd_rx.try_recv() {
        match cmd {
            DisplayCommand::SetTargetFps(fps) => {
                shared
                    .target_fps
                    .store(fps.min(MAX_TARGET_FPS), Ordering::Release);
            }
            DisplayCommand::KeyEvent { keysym, down } => {
                if let Err(err) = client.send_key_event(keysym, down) {
                    warn!(error = %err, "Failed to send KeyEvent");
                    shared.writer.clear();
                    shared.set_state(DisplayConnectionState::Failed);
                    return false;
                }
            }
            DisplayCommand::ExtendedKeyEvent {
                keysym,
                keycode,
                down,
            } => {
                if let Err(err) = client.send_extended_key_event(keysym, keycode, down) {
                    warn!(error = %err, "Failed to send ExtendedKeyEvent");
                    shared.writer.clear();
                    shared.set_state(DisplayConnectionState::Failed);
                    return false;
                }
            }
            DisplayCommand::PointerEvent { x, y, buttons } => {
                if let Err(err) = client.send_pointer_event(x, y, buttons) {
                    warn!(error = %err, "Failed to send PointerEvent");
                    shared.writer.clear();
                    shared.set_state(DisplayConnectionState::Failed);
                    return false;
                }
            }
            DisplayCommand::SetDesktopSize { width, height } => {
                sync_capabilities(client, shared);
                if let Err(err) = shared.writer.send_set_desktop_size(width, height) {
                    warn!(error = %err, "Failed to send SetDesktopSize");
                    shared.writer.clear();
                    shared.set_state(DisplayConnectionState::Failed);
                    return false;
                }
            }
            DisplayCommand::Disconnect => {
                return false;
            }
        }
    }
    true
}

fn write_key_event(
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

fn write_extended_key_event(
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

fn write_pointer_event(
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

fn write_client_cut_text(writer: &Arc<Mutex<TcpStream>>, text: &str) -> Result<(), DisplayError> {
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

fn decode_extended_clipboard_text(payload: &[u8]) -> Option<String> {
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

fn write_extended_clipboard_caps(writer: &Arc<Mutex<TcpStream>>) -> Result<(), DisplayError> {
    let msg = encode_extended_clipboard_caps()?;
    let mut guard = lock_unpoisoned(writer);
    guard.write_all(&msg)?;
    guard.flush()?;
    Ok(())
}

fn write_extended_clipboard_request(writer: &Arc<Mutex<TcpStream>>) -> Result<(), DisplayError> {
    let msg = encode_extended_clipboard_msg(CLIPBOARD_REQUEST | CLIPBOARD_TEXT, &[])?;
    let mut guard = lock_unpoisoned(writer);
    guard.write_all(&msg)?;
    guard.flush()?;
    Ok(())
}

fn write_extended_clipboard_notify(writer: &Arc<Mutex<TcpStream>>) -> Result<(), DisplayError> {
    let msg = encode_extended_clipboard_msg(CLIPBOARD_NOTIFY | CLIPBOARD_TEXT, &[])?;
    let mut guard = lock_unpoisoned(writer);
    guard.write_all(&msg)?;
    guard.flush()?;
    Ok(())
}

fn write_extended_clipboard_provide(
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

fn write_set_desktop_size(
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

fn perform_handshake(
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

fn send_set_pixel_format_bgra32(stream: &mut TcpStream) -> Result<(), DisplayError> {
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

fn send_set_encodings(stream: &mut TcpStream) -> Result<(), DisplayError> {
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

fn read_exact_interruptible(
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

fn discard_bytes(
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

fn validate_dimensions(width: u32, height: u32) -> Result<(), DisplayError> {
    if width == 0 || height == 0 || width > MAX_DIMENSION || height > MAX_DIMENSION {
        return Err(DisplayError::InvalidDimensions { width, height });
    }
    Ok(())
}

fn alloc_framebuffer(width: u32, height: u32) -> Result<Vec<u8>, DisplayError> {
    validate_dimensions(width, height)?;
    let len = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(4))
        .ok_or(DisplayError::InvalidDimensions { width, height })?;
    Ok(vec![0u8; len])
}

fn rect_fits(x: u16, y: u16, w: u16, h: u16, fb_width: u32, fb_height: u32) -> bool {
    let right = u32::from(x).checked_add(u32::from(w));
    let bottom = u32::from(y).checked_add(u32::from(h));
    matches!((right, bottom), (Some(r), Some(b)) if r <= fb_width && b <= fb_height)
}

fn validate_rect_bounds(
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

fn fps_interval(fps: u32) -> Option<Duration> {
    if fps == 0 {
        None
    } else {
        Some(Duration::from_nanos(1_000_000_000 / u64::from(fps)))
    }
}

fn is_timeout(err: &io::Error) -> bool {
    matches!(
        err.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn qemu_extended_key_event_negotiates_and_sends_exact_12_byte_wire_format() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();

            // RFB 3.8 handshake (Security None, shared).
            stream.write_all(b"RFB 003.008\n").unwrap();
            let mut client_ver = [0u8; 12];
            stream.read_exact(&mut client_ver).unwrap();
            stream.write_all(&[1, 1]).unwrap();
            let mut chosen = [0u8; 1];
            stream.read_exact(&mut chosen).unwrap();
            stream.write_all(&0u32.to_be_bytes()).unwrap();
            let mut client_init = [0u8; 1];
            stream.read_exact(&mut client_init).unwrap();

            let mut init = Vec::new();
            init.extend_from_slice(&4u16.to_be_bytes());
            init.extend_from_slice(&4u16.to_be_bytes());
            init.extend_from_slice(&[0u8; 16]);
            init.extend_from_slice(&4u32.to_be_bytes());
            init.extend_from_slice(b"qemu");
            stream.write_all(&init).unwrap();

            let mut pf = [0u8; 20];
            stream.read_exact(&mut pf).unwrap();

            let mut enc_hdr = [0u8; 4];
            stream.read_exact(&mut enc_hdr).unwrap();
            assert_eq!(enc_hdr[0], MSG_SET_ENCODINGS);
            let count = u16::from_be_bytes([enc_hdr[2], enc_hdr[3]]) as usize;
            let mut encodings = Vec::with_capacity(count);
            for _ in 0..count {
                let mut e = [0u8; 4];
                stream.read_exact(&mut e).unwrap();
                encodings.push(i32::from_be_bytes(e));
            }
            assert!(
                encodings.contains(&ENCODING_QEMU_EXTENDED_KEY),
                "client must advertise -258"
            );

            // Announce QEMU Extended Key Event (-258) with 0 payload bytes.
            let mut announce = vec![SERVER_MSG_FRAMEBUFFER_UPDATE, 0];
            announce.extend_from_slice(&1u16.to_be_bytes()); // 1 rect
            announce.extend_from_slice(&0u16.to_be_bytes()); // x
            announce.extend_from_slice(&0u16.to_be_bytes()); // y
            announce.extend_from_slice(&0u16.to_be_bytes()); // w
            announce.extend_from_slice(&0u16.to_be_bytes()); // h
            announce.extend_from_slice(&ENCODING_QEMU_EXTENDED_KEY.to_be_bytes());
            stream.write_all(&announce).unwrap();
            stream.flush().unwrap();

            // Expect AltGr (0xB8) down, Numpad `/` (0xB5) down, Numpad `/` up, AltGr up.
            let expected: [(u16, u32, u32); 4] =
                [(1, 0, 0xB8), (1, 0, 0xB5), (0, 0, 0xB5), (0, 0, 0xB8)];
            for (exp_down, exp_sym, exp_code) in expected {
                let mut msg = [0u8; 12];
                stream.read_exact(&mut msg).unwrap();
                assert_eq!(msg[0], 255);
                assert_eq!(msg[1], 0);
                assert_eq!(u16::from_be_bytes([msg[2], msg[3]]), exp_down);
                assert_eq!(
                    u32::from_be_bytes([msg[4], msg[5], msg[6], msg[7]]),
                    exp_sym
                );
                assert_eq!(
                    u32::from_be_bytes([msg[8], msg[9], msg[10], msg[11]]),
                    exp_code
                );
            }
        });

        let stop = AtomicBool::new(false);
        let mut client = RfbClient::connect(addr, &stop).unwrap();
        assert!(!client.supports_extended_key());

        let ev = client.poll_server_message(&stop).unwrap();
        assert_eq!(ev, ServerEvent::Ignored);
        assert!(client.supports_extended_key());

        client.send_extended_key_event(0, 0xB8, true).unwrap();
        client.send_extended_key_event(0, 0xB5, true).unwrap();
        client.send_extended_key_event(0, 0xB5, false).unwrap();
        client.send_extended_key_event(0, 0xB8, false).unwrap();

        server.join().unwrap();
    }

    #[test]
    fn extended_desktop_size_parses_screen_metadata_and_resizes_framebuffer() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();

            // RFB 3.8 handshake (Security None, shared).
            stream.write_all(b"RFB 003.008\n").unwrap();
            let mut client_ver = [0u8; 12];
            stream.read_exact(&mut client_ver).unwrap();
            stream.write_all(&[1, 1]).unwrap();
            let mut chosen = [0u8; 1];
            stream.read_exact(&mut chosen).unwrap();
            stream.write_all(&0u32.to_be_bytes()).unwrap();
            let mut client_init = [0u8; 1];
            stream.read_exact(&mut client_init).unwrap();

            let mut init = Vec::new();
            init.extend_from_slice(&800u16.to_be_bytes());
            init.extend_from_slice(&600u16.to_be_bytes());
            init.extend_from_slice(&[0u8; 16]);
            init.extend_from_slice(&4u32.to_be_bytes());
            init.extend_from_slice(b"qemu");
            stream.write_all(&init).unwrap();

            let mut pf = [0u8; 20];
            stream.read_exact(&mut pf).unwrap();

            let mut enc_hdr = [0u8; 4];
            stream.read_exact(&mut enc_hdr).unwrap();
            let count = u16::from_be_bytes([enc_hdr[2], enc_hdr[3]]) as usize;
            let mut encodings = Vec::with_capacity(count);
            for _ in 0..count {
                let mut e = [0u8; 4];
                stream.read_exact(&mut e).unwrap();
                encodings.push(i32::from_be_bytes(e));
            }
            assert!(
                encodings.contains(&ENCODING_EXTENDED_DESKTOP_SIZE),
                "client must advertise -308"
            );

            // 1) Initial announcement with unchanged size (800x600) and 2 screens.
            let mut announce = vec![SERVER_MSG_FRAMEBUFFER_UPDATE, 0];
            announce.extend_from_slice(&1u16.to_be_bytes());
            announce.extend_from_slice(&0u16.to_be_bytes()); // reason = server
            announce.extend_from_slice(&0u16.to_be_bytes()); // status = OK
            announce.extend_from_slice(&800u16.to_be_bytes());
            announce.extend_from_slice(&600u16.to_be_bytes());
            announce.extend_from_slice(&ENCODING_EXTENDED_DESKTOP_SIZE.to_be_bytes());
            announce.extend_from_slice(&[2, 0, 0, 0]); // 2 screens + padding
            // Primary screen id = 0x12345678, flags = 0x00000001.
            announce.extend_from_slice(&0x1234_5678u32.to_be_bytes());
            announce.extend_from_slice(&0u16.to_be_bytes());
            announce.extend_from_slice(&0u16.to_be_bytes());
            announce.extend_from_slice(&800u16.to_be_bytes());
            announce.extend_from_slice(&600u16.to_be_bytes());
            announce.extend_from_slice(&0x0000_0001u32.to_be_bytes());
            // Secondary screen (must be drained cleanly).
            announce.extend_from_slice(&0x0000_0002u32.to_be_bytes());
            announce.extend_from_slice(&800u16.to_be_bytes());
            announce.extend_from_slice(&0u16.to_be_bytes());
            announce.extend_from_slice(&640u16.to_be_bytes());
            announce.extend_from_slice(&480u16.to_be_bytes());
            announce.extend_from_slice(&0x0000_0000u32.to_be_bytes());
            stream.write_all(&announce).unwrap();
            stream.flush().unwrap();

            // Expect one SetDesktopSize message with rounded/clamped dimensions (1280x720)
            // and the primary screen's id and flags.
            let mut req = [0u8; 24];
            stream.read_exact(&mut req).unwrap();
            assert_eq!(
                req,
                encode_set_desktop_size(1280, 720, 0x1234_5678, 0x0000_0001)
            );

            // 2) Confirm resize to 1280x720 with 1 screen.
            let mut resized = vec![SERVER_MSG_FRAMEBUFFER_UPDATE, 0];
            resized.extend_from_slice(&1u16.to_be_bytes());
            resized.extend_from_slice(&1u16.to_be_bytes()); // reason = client
            resized.extend_from_slice(&0u16.to_be_bytes()); // status = OK
            resized.extend_from_slice(&1280u16.to_be_bytes());
            resized.extend_from_slice(&720u16.to_be_bytes());
            resized.extend_from_slice(&ENCODING_EXTENDED_DESKTOP_SIZE.to_be_bytes());
            resized.extend_from_slice(&[1, 0, 0, 0]);
            resized.extend_from_slice(&0x1234_5678u32.to_be_bytes());
            resized.extend_from_slice(&0u16.to_be_bytes());
            resized.extend_from_slice(&0u16.to_be_bytes());
            resized.extend_from_slice(&1280u16.to_be_bytes());
            resized.extend_from_slice(&720u16.to_be_bytes());
            resized.extend_from_slice(&0x0000_0001u32.to_be_bytes());
            stream.write_all(&resized).unwrap();
            stream.flush().unwrap();
        });

        let stop = AtomicBool::new(false);
        let mut client = RfbClient::connect(addr, &stop).unwrap();
        assert!(!client.supports_extended_desktop_size());

        // Before -308 announcement, SetDesktopSize is suppressed.
        assert!(!client.send_set_desktop_size(1280, 720).unwrap());

        let ev = client.poll_server_message(&stop).unwrap();
        assert_eq!(ev, ServerEvent::Ignored);
        assert!(client.supports_extended_desktop_size());
        assert_eq!(client.primary_screen_id(), 0x1234_5678);
        assert_eq!(client.primary_screen_flags(), 0x0000_0001);
        assert_eq!((client.width(), client.height()), (800, 600));

        // 1285x723 rounds down to 1280x720; duplicate 1280x720 is dropped.
        assert!(client.send_set_desktop_size(1285, 723).unwrap());
        assert!(!client.send_set_desktop_size(1280, 720).unwrap());

        let ev2 = client.poll_server_message(&stop).unwrap();
        assert_eq!(ev2, ServerEvent::DesktopResized);
        assert_eq!((client.width(), client.height()), (1280, 720));
        assert_eq!(client.framebuffer().len(), 1280 * 720 * 4);

        server.join().unwrap();
    }

    #[test]
    fn set_desktop_size_wire_format_and_normalization() {
        assert_eq!(normalize_desktop_size(320, 200), (640, 400));
        assert_eq!(normalize_desktop_size(5000, 3000), (3840, 2160));
        assert_eq!(normalize_desktop_size(1366, 768), (1360, 768));

        let msg = encode_set_desktop_size(1280, 720, 0x0102_0304, 0x0A0B_0C0D);
        assert_eq!(
            msg,
            [
                251, 0, // msg type + padding
                0x05, 0x00, // width 1280
                0x02, 0xD0, // height 720
                1, 0, // 1 screen + padding
                0x01, 0x02, 0x03, 0x04, // screen id
                0, 0, 0, 0, // x = 0, y = 0
                0x05, 0x00, // width 1280
                0x02, 0xD0, // height 720
                0x0A, 0x0B, 0x0C, 0x0D, // screen flags
            ]
        );
    }

    #[test]
    fn cut_text_encoding_normalizes_crlf_maps_non_latin1_and_truncates() {
        let encoded = encode_client_cut_text("hola\r\ncafé ñ € 😀");
        assert_eq!(&encoded[0..4], &[MSG_CLIENT_CUT_TEXT, 0, 0, 0]);
        let expected: &[u8] = b"hola\ncaf\xE9 \xF1 ? ?";
        assert_eq!(
            u32::from_be_bytes([encoded[4], encoded[5], encoded[6], encoded[7]]) as usize,
            expected.len()
        );
        assert_eq!(&encoded[8..], expected);

        let huge = "a".repeat(MAX_CLIPBOARD_TEXT_LEN + 128);
        let truncated = encode_client_cut_text(&huge);
        let len = u32::from_be_bytes([truncated[4], truncated[5], truncated[6], truncated[7]]);
        assert_eq!(len as usize, MAX_CLIPBOARD_TEXT_LEN);
        assert_eq!(truncated.len(), 8 + MAX_CLIPBOARD_TEXT_LEN);
    }

    #[test]
    fn server_cut_text_drains_oversized_payload_and_rejects_invalid_length() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();

            stream.write_all(b"RFB 003.008\n").unwrap();
            let mut buf = [0u8; 12];
            stream.read_exact(&mut buf).unwrap();
            stream.write_all(&[1, 1]).unwrap();
            let mut chosen = [0u8; 1];
            stream.read_exact(&mut chosen).unwrap();
            stream.write_all(&0u32.to_be_bytes()).unwrap();
            let mut init_c = [0u8; 1];
            stream.read_exact(&mut init_c).unwrap();

            let mut init = Vec::new();
            init.extend_from_slice(&4u16.to_be_bytes());
            init.extend_from_slice(&4u16.to_be_bytes());
            init.extend_from_slice(&[0u8; 16]);
            init.extend_from_slice(&4u32.to_be_bytes());
            init.extend_from_slice(b"qemu");
            stream.write_all(&init).unwrap();

            let mut pf = [0u8; 20];
            stream.read_exact(&mut pf).unwrap();
            let mut enc_hdr = [0u8; 4];
            stream.read_exact(&mut enc_hdr).unwrap();
            let count = u16::from_be_bytes([enc_hdr[2], enc_hdr[3]]) as usize;
            let mut encs = vec![0u8; count * 4];
            stream.read_exact(&mut encs).unwrap();

            // 1) Oversized (MAX_CLIPBOARD_TEXT_LEN + 64) must be drained without desync.
            let oversized_len = MAX_CLIPBOARD_TEXT_LEN + 64;
            let mut hdr = vec![SERVER_MSG_SERVER_CUT_TEXT, 0, 0, 0];
            hdr.extend_from_slice(&(oversized_len as u32).to_be_bytes());
            stream.write_all(&hdr).unwrap();
            let chunk = [b'x'; 8192];
            let mut rem = oversized_len;
            while rem > 0 {
                let n = rem.min(chunk.len());
                stream.write_all(&chunk[..n]).unwrap();
                rem -= n;
            }

            // 2) Immediately follow with valid Latin-1 ServerCutText to prove stream stayed synced.
            let ok_bytes: &[u8] = b"ok \xF1";
            let mut ok_msg = vec![SERVER_MSG_SERVER_CUT_TEXT, 0, 0, 0];
            ok_msg.extend_from_slice(&(ok_bytes.len() as u32).to_be_bytes());
            ok_msg.extend_from_slice(ok_bytes);
            stream.write_all(&ok_msg).unwrap();

            // 3) Invalid length (> MAX_CUT_TEXT_LEN) must return InvalidCutTextLength.
            let mut bad_msg = vec![SERVER_MSG_SERVER_CUT_TEXT, 0, 0, 0];
            bad_msg.extend_from_slice(&(MAX_CUT_TEXT_LEN + 1).to_be_bytes());
            stream.write_all(&bad_msg).unwrap();
            stream.flush().unwrap();
        });

        let stop = AtomicBool::new(false);
        let mut client = RfbClient::connect(addr, &stop).unwrap();

        assert_eq!(
            client.poll_server_message(&stop).unwrap(),
            ServerEvent::Ignored
        );
        assert_eq!(
            client.poll_server_message(&stop).unwrap(),
            ServerEvent::ServerCutText("ok ñ".to_string())
        );
        let err = client.poll_server_message(&stop).unwrap_err();
        assert!(matches!(
            err,
            DisplayError::InvalidCutTextLength(len) if len == MAX_CUT_TEXT_LEN + 1
        ));

        server.join().unwrap();
    }

    #[test]
    fn extended_clipboard_rejects_corrupt_payload_zip_bomb_and_keeps_stream_synced() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();

            stream.write_all(b"RFB 003.008\n").unwrap();
            let mut buf = [0u8; 12];
            stream.read_exact(&mut buf).unwrap();
            stream.write_all(&[1, 1]).unwrap();
            let mut chosen = [0u8; 1];
            stream.read_exact(&mut chosen).unwrap();
            stream.write_all(&0u32.to_be_bytes()).unwrap();
            let mut init_c = [0u8; 1];
            stream.read_exact(&mut init_c).unwrap();

            let mut init = Vec::new();
            init.extend_from_slice(&4u16.to_be_bytes());
            init.extend_from_slice(&4u16.to_be_bytes());
            init.extend_from_slice(&[0u8; 16]);
            init.extend_from_slice(&4u32.to_be_bytes());
            init.extend_from_slice(b"qemu");
            stream.write_all(&init).unwrap();

            let mut pf = [0u8; 20];
            stream.read_exact(&mut pf).unwrap();
            let mut enc_hdr = [0u8; 4];
            stream.read_exact(&mut enc_hdr).unwrap();
            let count = u16::from_be_bytes([enc_hdr[2], enc_hdr[3]]) as usize;
            let mut encs = Vec::with_capacity(count);
            for _ in 0..count {
                let mut e = [0u8; 4];
                stream.read_exact(&mut e).unwrap();
                encs.push(i32::from_be_bytes(e));
            }
            assert!(
                encs.contains(&ENCODING_EXTENDED_CLIPBOARD),
                "client must advertise 0xC0A1E5CE"
            );

            let send_ext = |s: &mut TcpStream, flags: u32, payload: &[u8]| {
                let ext_len = (4 + payload.len()) as i32;
                let mut msg = Vec::with_capacity(8 + 4 + payload.len());
                msg.extend_from_slice(&[SERVER_MSG_SERVER_CUT_TEXT, 0, 0, 0]);
                msg.extend_from_slice(&(-ext_len).to_be_bytes());
                msg.extend_from_slice(&flags.to_be_bytes());
                msg.extend_from_slice(payload);
                s.write_all(&msg).unwrap();
            };

            // 1) Corrupt zlib payload must be ignored without closing stream.
            send_ext(
                &mut stream,
                CLIPBOARD_PROVIDE | CLIPBOARD_TEXT,
                b"not-zlib!",
            );

            // 2) Zip bomb (> MAX_CLIPBOARD_TEXT_LEN decompressed) must be rejected cleanly.
            let bomb_len = MAX_CLIPBOARD_TEXT_LEN + 65_536;
            let mut bomb_raw = Vec::with_capacity(4 + bomb_len);
            bomb_raw.extend_from_slice(&(bomb_len as u32).to_be_bytes());
            bomb_raw.resize(4 + bomb_len, b'A');
            let mut bomb_enc = ZlibEncoder::new(Vec::new(), Compression::best());
            bomb_enc.write_all(&bomb_raw).unwrap();
            let bomb_compressed = bomb_enc.finish().unwrap();
            send_ext(
                &mut stream,
                CLIPBOARD_PROVIDE | CLIPBOARD_TEXT,
                &bomb_compressed,
            );

            // 3) Valid UTF-8 PROVIDE message right after proves stream stayed synced.
            let ok_text = "sync ok €";
            let mut ok_raw = Vec::with_capacity(4 + ok_text.len());
            ok_raw.extend_from_slice(&(ok_text.len() as u32).to_be_bytes());
            ok_raw.extend_from_slice(ok_text.as_bytes());
            let mut ok_enc = ZlibEncoder::new(Vec::new(), Compression::default());
            ok_enc.write_all(&ok_raw).unwrap();
            let ok_compressed = ok_enc.finish().unwrap();
            send_ext(
                &mut stream,
                CLIPBOARD_PROVIDE | CLIPBOARD_TEXT,
                &ok_compressed,
            );

            // 4) Invalid negative extended length (< 4) must return InvalidCutTextLength.
            let mut bad_msg = vec![SERVER_MSG_SERVER_CUT_TEXT, 0, 0, 0];
            bad_msg.extend_from_slice(&(-2i32).to_be_bytes());
            stream.write_all(&bad_msg).unwrap();
            stream.flush().unwrap();
        });

        let stop = AtomicBool::new(false);
        let mut client = RfbClient::connect(addr, &stop).unwrap();

        assert_eq!(
            client.poll_server_message(&stop).unwrap(),
            ServerEvent::Ignored
        );
        assert_eq!(
            client.poll_server_message(&stop).unwrap(),
            ServerEvent::Ignored
        );
        assert_eq!(
            client.poll_server_message(&stop).unwrap(),
            ServerEvent::ServerCutText("sync ok €".to_string())
        );
        let err = client.poll_server_message(&stop).unwrap_err();
        assert!(matches!(err, DisplayError::InvalidCutTextLength(2)));

        server.join().unwrap();
    }
}
