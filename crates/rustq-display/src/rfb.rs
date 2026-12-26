//! Pure safe Rust RFC 6143 RFB 3.8 client and session worker loop.

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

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

const MAX_DIMENSION: u32 = 4096;
const MAX_DESKTOP_NAME_LEN: u32 = 1024 * 1024;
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
}

impl SharedWriter {
    pub(crate) fn new() -> Self {
        Self {
            stream: Mutex::new(None),
            pointer_state: Mutex::new(PointerThrottleState::default()),
            supports_extended_key: AtomicBool::new(false),
        }
    }

    pub(crate) fn set(&self, writer: Arc<Mutex<TcpStream>>) {
        *lock_unpoisoned(&self.stream) = Some(writer);
        *lock_unpoisoned(&self.pointer_state) = PointerThrottleState::default();
        self.supports_extended_key.store(false, Ordering::Release);
    }

    pub(crate) fn clear(&self) {
        *lock_unpoisoned(&self.stream) = None;
        *lock_unpoisoned(&self.pointer_state) = PointerThrottleState::default();
        self.supports_extended_key.store(false, Ordering::Release);
    }

    pub(crate) fn set_supports_extended_key(&self, supported: bool) {
        self.supports_extended_key
            .store(supported, Ordering::Release);
    }

    pub(crate) fn supports_extended_key(&self) -> bool {
        self.supports_extended_key.load(Ordering::Acquire)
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
}

/// Shared state between [`crate::VncDisplaySession`] and the RFB worker thread.
pub(crate) struct SharedSessionState {
    pub(crate) latest_frame: Arc<Mutex<Option<DisplayFrame>>>,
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
}

impl RfbClient {
    /// Connects to `addr`, configures TCP options, completes the RFB 3.8
    /// handshake (`None` auth, shared), requests BGRA8 little-endian pixels,
    /// and advertises `CopyRect`, `Raw`, and `DesktopSize` encodings.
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
        })
    }

    /// Returns `true` if the server has advertised support for the QEMU Extended
    /// Key Event pseudo-encoding (`-258`).
    #[must_use]
    pub fn supports_extended_key(&self) -> bool {
        self.supports_extended_key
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

    /// Attempts to read and process a single server message.
    ///
    /// Returns:
    /// - `Ok(ServerEvent::Timeout)` if reading the message type byte timed out.
    /// - `Ok(ServerEvent::FramebufferUpdated)` if a `FramebufferUpdate` was applied.
    /// - `Ok(ServerEvent::DesktopResized)` if a `DesktopSize` pseudo-encoding resized the buffer.
    /// - `Ok(ServerEvent::Ignored)` for `SetColourMapEntries`, `Bell`, or `ServerCutText`.
    pub fn poll_server_message(&mut self, stop: &AtomicBool) -> Result<ServerEvent, DisplayError> {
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
                self.consume_server_cut_text(stop)?;
                Ok(ServerEvent::Ignored)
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

    fn consume_colour_map_entries(&mut self, stop: &AtomicBool) -> Result<(), DisplayError> {
        let mut hdr = [0u8; 5];
        read_exact_interruptible(&mut self.stream, &mut hdr, stop)?;
        let num_colours = u16::from_be_bytes([hdr[3], hdr[4]]) as usize;
        discard_bytes(&mut self.stream, num_colours * 6, stop)
    }

    fn consume_server_cut_text(&mut self, stop: &AtomicBool) -> Result<(), DisplayError> {
        let mut hdr = [0u8; 7];
        read_exact_interruptible(&mut self.stream, &mut hdr, stop)?;
        let length = u32::from_be_bytes([hdr[3], hdr[4], hdr[5], hdr[6]]);
        if length > MAX_CUT_TEXT_LEN {
            return Err(DisplayError::InvalidCutTextLength(length));
        }
        discard_bytes(&mut self.stream, length as usize, stop)
    }
}

/// Outcome of a single [`RfbClient::poll_server_message`] call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerEvent {
    Timeout,
    FramebufferUpdated,
    DesktopResized,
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

        match client.poll_server_message(&shared.stop) {
            Ok(ServerEvent::Timeout) => {
                // Normal read timeout: loop back to check stop and commands.
            }
            Ok(ServerEvent::FramebufferUpdated) => {
                if client.supports_extended_key() {
                    shared.writer.set_supports_extended_key(true);
                }
                awaiting_update = false;
                shared.publish_frame(client.width(), client.height(), client.framebuffer());
            }
            Ok(ServerEvent::DesktopResized) => {
                if client.supports_extended_key() {
                    shared.writer.set_supports_extended_key(true);
                }
                awaiting_update = false;
                // Request a full non-incremental update on the very next iteration.
                next_request_at = Instant::now();
            }
            Ok(ServerEvent::Ignored) => {
                if client.supports_extended_key() {
                    shared.writer.set_supports_extended_key(true);
                }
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
        ENCODING_DESKTOP_SIZE,
        ENCODING_QEMU_EXTENDED_KEY,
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
}
