//! Pure safe Rust VNC/RFB 3.8 live display preview crate for `rustq`.
//!
//! Uses a dedicated background worker thread over `std::net::TcpStream` and
//! publishes the latest BGRA8 frame into a latest-wins shared slot so UI
//! consumers never queue stale frames.

#![forbid(unsafe_code)]

pub mod keysym;
pub mod rfb;

pub use keysym::{gpui_key_to_x11_keysym, send_ctrl_alt_del};

use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};

use thiserror::Error;

/// Default preview frame rate (8 FPS = 125 ms interval).
pub const DEFAULT_TARGET_FPS: u32 = 8;
/// Minimum active target frame rate for [`VncDisplaySession::set_target_fps`].
pub const MIN_TARGET_FPS: u32 = 1;
/// Maximum interactive target frame rate (60 FPS).
pub const MAX_TARGET_FPS: u32 = 60;

/// Optional callback invoked when a new frame or connection state is published.
pub type NotifyCallback = Box<dyn Fn() + Send + 'static>;

/// A decoded BGRA8 little-endian framebuffer snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayFrame {
    pub width: u32,
    pub height: u32,
    pub generation: u64,
    pub bgra: Vec<u8>,
}

/// Lifecycle state of the RFB session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DisplayConnectionState {
    #[default]
    Disconnected,
    Connecting,
    Connected,
    Failed,
}

/// Control and input commands sent from the UI to the RFB worker thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayCommand {
    /// Change the polling target frame rate (`0` pauses update requests).
    SetTargetFps(u32),
    /// Send an RFB `KeyEvent` (message type 4).
    KeyEvent { keysym: u32, down: bool },
    /// Send a QEMU Extended Key Event (message type 255, subtype 0) using an XT
    /// physical keycode, falling back to standard `KeyEvent` if unsupported.
    ExtendedKeyEvent {
        keysym: u32,
        keycode: u32,
        down: bool,
    },
    /// Send an RFB `PointerEvent` (message type 5).
    PointerEvent { x: u16, y: u16, buttons: u8 },
    /// Request a dynamic desktop resize via RFB `SetDesktopSize` (message type 251).
    SetDesktopSize { width: u16, height: u16 },
    /// Gracefully stop and disconnect the session.
    Disconnect,
}

/// Errors produced by the RFB client and session handle.
#[derive(Debug, Error)]
pub enum DisplayError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid RFB protocol header: {0:?}")]
    InvalidProtocolHeader([u8; 12]),
    #[error("server rejected connection: {reason}")]
    ServerRejected { reason: String },
    #[error("server does not support RFB security type None (1)")]
    UnsupportedSecurityType,
    #[error("security handshake rejected (code {code}): {reason}")]
    SecurityRejected { code: u32, reason: String },
    #[error("invalid framebuffer dimensions {width}x{height} (must be 1..=4096)")]
    InvalidDimensions { width: u32, height: u32 },
    #[error("invalid desktop name length: {0}")]
    InvalidNameLength(u32),
    #[error("rectangle ({x}, {y}) {width}x{height} out of bounds for {fb_width}x{fb_height}")]
    InvalidRect {
        x: u16,
        y: u16,
        width: u16,
        height: u16,
        fb_width: u32,
        fb_height: u32,
    },
    #[error(
        "CopyRect source ({src_x}, {src_y}) {width}x{height} out of bounds for {fb_width}x{fb_height}"
    )]
    InvalidCopySource {
        src_x: u16,
        src_y: u16,
        width: u16,
        height: u16,
        fb_width: u32,
        fb_height: u32,
    },
    #[error("unsupported RFB encoding: {0}")]
    UnsupportedEncoding(i32),
    #[error("unexpected RFB server message type: {0}")]
    UnexpectedMessageType(u8),
    #[error("invalid ServerCutText length: {0}")]
    InvalidCutTextLength(u32),
    #[error("timed out connecting to {addr}: {last_error}")]
    ConnectTimeout {
        addr: SocketAddr,
        last_error: String,
    },
    #[error("display session is disconnected")]
    Disconnected,
}

/// Cheaply clonable, thread-safe fast-path handle for sending RFB input events
/// directly over the active VNC TCP socket.
#[derive(Clone)]
pub struct VncInputHandle {
    writer: Arc<rfb::SharedWriter>,
}

impl VncInputHandle {
    /// Returns `true` if the VNC server advertised QEMU Extended Key Event (`-258`).
    #[must_use]
    pub fn supports_extended_key(&self) -> bool {
        self.writer.supports_extended_key()
    }

    /// Sends a standard RFB `KeyEvent` (message type 4) on the fast path.
    pub fn send_key_event(&self, down: bool, keysym: u32) {
        if let Err(err) = self.writer.send_key_event(down, keysym) {
            tracing::warn!(error = %err, "Failed to write RFB KeyEvent on fast path");
        }
    }

    /// Sends a QEMU Extended Key Event (message type 255, subtype 0) on the fast path
    /// when `-258` is supported and `keycode != 0`, falling back to standard `KeyEvent`.
    pub fn send_extended_key_event(&self, down: bool, keysym: u32, keycode: u32) {
        if let Err(err) = self.writer.send_extended_key_event(down, keysym, keycode) {
            tracing::warn!(error = %err, "Failed to write RFB ExtendedKeyEvent on fast path");
        }
    }
}

/// Managed background VNC/RFB live preview session.
///
/// Dropping this value signals the worker thread to stop, sends
/// [`DisplayCommand::Disconnect`], and joins the thread cleanly.
pub struct VncDisplaySession {
    latest_frame: Arc<Mutex<Option<DisplayFrame>>>,
    latest_clipboard: Arc<Mutex<Option<String>>>,
    generation: Arc<AtomicU64>,
    connection_state: Arc<Mutex<DisplayConnectionState>>,
    stop: Arc<AtomicBool>,
    target_fps: Arc<AtomicU32>,
    writer: Arc<rfb::SharedWriter>,
    cmd_tx: Sender<DisplayCommand>,
    worker: Option<JoinHandle<()>>,
}

impl VncDisplaySession {
    /// Connects to a local VNC server on `127.0.0.1:port`.
    #[must_use]
    pub fn connect(port: u16, target_fps: u32) -> Self {
        let addr = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port));
        Self::connect_addr(addr, target_fps, None)
    }

    /// Connects to a custom `SocketAddr` with an optional notification callback.
    #[must_use]
    pub fn connect_addr(
        addr: SocketAddr,
        target_fps: u32,
        on_notify: Option<NotifyCallback>,
    ) -> Self {
        let latest_frame = Arc::new(Mutex::new(None));
        let latest_clipboard = Arc::new(Mutex::new(None));
        let generation = Arc::new(AtomicU64::new(0));
        let connection_state = Arc::new(Mutex::new(DisplayConnectionState::Connecting));
        let stop = Arc::new(AtomicBool::new(false));
        let target_fps = Arc::new(AtomicU32::new(target_fps.min(MAX_TARGET_FPS)));
        let writer = Arc::new(rfb::SharedWriter::new());
        let (cmd_tx, cmd_rx) = mpsc::channel();

        let shared = rfb::SharedSessionState {
            latest_frame: Arc::clone(&latest_frame),
            latest_clipboard: Arc::clone(&latest_clipboard),
            generation: Arc::clone(&generation),
            connection_state: Arc::clone(&connection_state),
            stop: Arc::clone(&stop),
            target_fps: Arc::clone(&target_fps),
            writer: Arc::clone(&writer),
            on_notify,
        };

        let worker = thread::Builder::new()
            .name("rustq-display-rfb".to_owned())
            .spawn(move || {
                rfb::run_session(addr, shared, cmd_rx);
            })
            .expect("failed to spawn rustq-display RFB worker thread");

        Self {
            latest_frame,
            latest_clipboard,
            generation,
            connection_state,
            stop,
            target_fps,
            writer,
            cmd_tx,
            worker: Some(worker),
        }
    }

    /// Returns the monotonically increasing generation of the newest published frame.
    #[must_use]
    pub fn latest_generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }

    /// Takes and removes the newest frame from the latest-wins slot, if any.
    #[must_use]
    pub fn take_latest_frame(&self) -> Option<DisplayFrame> {
        lock_unpoisoned(&self.latest_frame).take()
    }

    /// Takes and removes the newest guest clipboard text from the latest-wins slot, if any.
    #[must_use]
    pub fn take_latest_clipboard(&self) -> Option<String> {
        lock_unpoisoned(&self.latest_clipboard).take()
    }

    /// Returns the current connection state.
    #[must_use]
    pub fn state(&self) -> DisplayConnectionState {
        *lock_unpoisoned(&self.connection_state)
    }

    /// Returns the currently configured target frame rate.
    #[must_use]
    pub fn target_fps(&self) -> u32 {
        self.target_fps.load(Ordering::Acquire)
    }

    /// Dynamically updates the target frame rate (clamped to `1..=60` FPS).
    pub fn set_target_fps(&self, fps: u32) {
        let clamped = fps.clamp(MIN_TARGET_FPS, MAX_TARGET_FPS);
        self.target_fps.store(clamped, Ordering::Release);
    }

    /// Returns a cheaply clonable fast-path input handle for sending keyboard events
    /// from a dedicated input listener thread.
    #[must_use]
    pub fn input_handle(&self) -> VncInputHandle {
        VncInputHandle {
            writer: Arc::clone(&self.writer),
        }
    }

    /// Returns `true` if the VNC server has advertised QEMU Extended Key Event (`-258`).
    #[must_use]
    pub fn supports_extended_key(&self) -> bool {
        self.writer.supports_extended_key()
    }

    /// Returns `true` if the VNC server has advertised `ExtendedDesktopSize` (`-308`).
    #[must_use]
    pub fn supports_desktop_resize(&self) -> bool {
        self.writer.supports_extended_desktop_size()
    }

    /// Returns `true` if the VNC server has advertised RFB Extended Clipboard (`0xC0A1E5CE`).
    #[must_use]
    pub fn supports_extended_clipboard(&self) -> bool {
        self.writer.supports_extended_clipboard()
    }

    /// Sends an RFB `SetDesktopSize` request (message type 251) on the fast path when
    /// `ExtendedDesktopSize` (`-308`) is supported. Dimensions are clamped to
    /// `640..=3840` × `400..=2160`, rounded down to multiples of `8`, and deduplicated.
    pub fn send_set_desktop_size(&self, width: u16, height: u16) {
        if let Err(err) = self.writer.send_set_desktop_size(width, height) {
            tracing::warn!(error = %err, "Failed to write RFB SetDesktopSize on fast path");
        }
    }

    /// Sends an RFB `KeyEvent` directly over the cloned writer socket (< 1 ms latency).
    pub fn send_key_event(&self, down: bool, keysym: u32) {
        if let Err(err) = self.writer.send_key_event(down, keysym) {
            tracing::warn!(error = %err, "Failed to write RFB KeyEvent on fast path");
        }
    }

    /// Sends a QEMU Extended Key Event (type 255, subtype 0) directly over the cloned
    /// writer socket when `-258` is supported and `keycode != 0`; otherwise falls back
    /// to standard `KeyEvent` (type 4) using `keysym`.
    pub fn send_extended_key_event(&self, down: bool, keysym: u32, keycode: u32) {
        if let Err(err) = self.writer.send_extended_key_event(down, keysym, keycode) {
            tracing::warn!(error = %err, "Failed to write RFB ExtendedKeyEvent on fast path");
        }
    }

    /// Sends an RFB `PointerEvent` directly over the cloned writer socket (< 1 ms latency).
    ///
    /// Pure mouse moves (unchanged `button_mask`) are coalesced to ~120 Hz, while button
    /// presses, releases, and wheel pulses are transmitted immediately.
    pub fn send_pointer_event(&self, button_mask: u8, x: u16, y: u16) {
        if let Err(err) = self.writer.send_pointer_event(button_mask, x, y) {
            tracing::warn!(error = %err, "Failed to write RFB PointerEvent on fast path");
        }
    }

    /// Sends an RFB `ClientCutText` message (type 6) directly over the cloned writer
    /// socket on the fast path. Uses Extended Clipboard (`NOTIFY | TEXT`) when
    /// negotiated with the server, or falls back to classic ISO-8859-1.
    pub fn send_client_cut_text(&self, text: &str) {
        if let Err(err) = self.writer.send_client_cut_text(text) {
            tracing::warn!(error = %err, "Failed to write RFB ClientCutText on fast path");
        }
    }

    /// Sends a command to the RFB session.
    ///
    /// `KeyEvent`, `PointerEvent`, and `SetTargetFps` execute on the low-latency fast path
    /// without waiting for the reader thread's `read_timeout`.
    pub fn send_command(&self, cmd: DisplayCommand) -> Result<(), DisplayError> {
        match cmd {
            DisplayCommand::SetTargetFps(fps) => {
                self.target_fps
                    .store(fps.min(MAX_TARGET_FPS), Ordering::Release);
                Ok(())
            }
            DisplayCommand::KeyEvent { keysym, down } => {
                if self.writer.send_key_event(down, keysym)? {
                    Ok(())
                } else {
                    self.cmd_tx
                        .send(cmd)
                        .map_err(|_| DisplayError::Disconnected)
                }
            }
            DisplayCommand::ExtendedKeyEvent {
                keysym,
                keycode,
                down,
            } => {
                if self.writer.send_extended_key_event(down, keysym, keycode)? {
                    Ok(())
                } else {
                    self.cmd_tx
                        .send(cmd)
                        .map_err(|_| DisplayError::Disconnected)
                }
            }
            DisplayCommand::PointerEvent { x, y, buttons } => {
                if self.writer.send_pointer_event(buttons, x, y)? {
                    Ok(())
                } else {
                    self.cmd_tx
                        .send(cmd)
                        .map_err(|_| DisplayError::Disconnected)
                }
            }
            DisplayCommand::SetDesktopSize { width, height } => {
                if self.writer.get().is_some() {
                    let _ = self.writer.send_set_desktop_size(width, height)?;
                    Ok(())
                } else {
                    self.cmd_tx
                        .send(cmd)
                        .map_err(|_| DisplayError::Disconnected)
                }
            }
            DisplayCommand::Disconnect => self
                .cmd_tx
                .send(cmd)
                .map_err(|_| DisplayError::Disconnected),
        }
    }

    /// Signals the worker to stop and disconnects cleanly without waiting for `Drop`.
    pub fn disconnect(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = self.cmd_tx.send(DisplayCommand::Disconnect);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for VncDisplaySession {
    fn drop(&mut self) {
        self.disconnect();
    }
}

pub(crate) fn lock_unpoisoned<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::time::{Duration, Instant};

    struct RecordedHandshake {
        client_version: [u8; 12],
        chosen_security: u8,
        client_init: u8,
        pixel_format_msg: [u8; 20],
        encodings: Vec<i32>,
    }

    fn server_handshake(
        stream: &mut std::net::TcpStream,
        width: u16,
        height: u16,
        desktop_name: &str,
    ) -> RecordedHandshake {
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        stream.write_all(b"RFB 003.008\n").unwrap();
        stream.flush().unwrap();

        let mut client_version = [0u8; 12];
        stream.read_exact(&mut client_version).unwrap();

        // Offer security type None (1).
        stream.write_all(&[1u8, 1u8]).unwrap();
        stream.flush().unwrap();

        let mut chosen = [0u8; 1];
        stream.read_exact(&mut chosen).unwrap();

        // SecurityResult = OK (0).
        stream.write_all(&0u32.to_be_bytes()).unwrap();
        stream.flush().unwrap();

        // ClientInit.
        let mut client_init = [0u8; 1];
        stream.read_exact(&mut client_init).unwrap();

        // ServerInit.
        let mut init = Vec::new();
        init.extend_from_slice(&width.to_be_bytes());
        init.extend_from_slice(&height.to_be_bytes());
        init.extend_from_slice(&[0u8; 16]); // dummy initial server pixel format
        init.extend_from_slice(&(desktop_name.len() as u32).to_be_bytes());
        init.extend_from_slice(desktop_name.as_bytes());
        stream.write_all(&init).unwrap();
        stream.flush().unwrap();

        // Expect SetPixelFormat (20 bytes).
        let mut pixel_format_msg = [0u8; 20];
        stream.read_exact(&mut pixel_format_msg).unwrap();

        // Expect SetEncodings.
        let mut enc_hdr = [0u8; 4];
        stream.read_exact(&mut enc_hdr).unwrap();
        assert_eq!(enc_hdr[0], 2, "expected SetEncodings message");
        let count = u16::from_be_bytes([enc_hdr[2], enc_hdr[3]]) as usize;
        let mut encodings = Vec::with_capacity(count);
        for _ in 0..count {
            let mut e = [0u8; 4];
            stream.read_exact(&mut e).unwrap();
            encodings.push(i32::from_be_bytes(e));
        }

        RecordedHandshake {
            client_version,
            chosen_security: chosen[0],
            client_init: client_init[0],
            pixel_format_msg,
            encodings,
        }
    }

    fn read_update_request(stream: &mut std::net::TcpStream) -> (u8, u16, u16, u16, u16) {
        let mut buf = [0u8; 10];
        stream.read_exact(&mut buf).unwrap();
        assert_eq!(buf[0], 3, "expected FramebufferUpdateRequest");
        (
            buf[1],
            u16::from_be_bytes([buf[2], buf[3]]),
            u16::from_be_bytes([buf[4], buf[5]]),
            u16::from_be_bytes([buf[6], buf[7]]),
            u16::from_be_bytes([buf[8], buf[9]]),
        )
    }

    fn write_rect_header(out: &mut Vec<u8>, x: u16, y: u16, w: u16, h: u16, encoding: i32) {
        out.extend_from_slice(&x.to_be_bytes());
        out.extend_from_slice(&y.to_be_bytes());
        out.extend_from_slice(&w.to_be_bytes());
        out.extend_from_slice(&h.to_be_bytes());
        out.extend_from_slice(&encoding.to_be_bytes());
    }

    fn wait_for_frame(session: &VncDisplaySession, min_gen: u64) -> DisplayFrame {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if session.latest_generation() >= min_gen
                && let Some(frame) = session.take_latest_frame()
            {
                return frame;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!(
            "timed out waiting for frame generation >= {min_gen}; state={:?}",
            session.state()
        );
    }

    #[test]
    fn handshake_bgra32_and_encodings() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let hs = server_handshake(&mut stream, 4, 4, "mock-vm");

            assert_eq!(&hs.client_version, b"RFB 003.008\n");
            assert_eq!(hs.chosen_security, 1);
            assert_eq!(hs.client_init, 1);

            // Verify SetPixelFormat requests BGRA8 LE.
            assert_eq!(hs.pixel_format_msg[0], 0);
            assert_eq!(hs.pixel_format_msg[4], 32); // bpp
            assert_eq!(hs.pixel_format_msg[5], 24); // depth
            assert_eq!(hs.pixel_format_msg[6], 0); // little-endian
            assert_eq!(hs.pixel_format_msg[7], 1); // true-colour
            assert_eq!(
                u16::from_be_bytes([hs.pixel_format_msg[8], hs.pixel_format_msg[9]]),
                255
            );
            assert_eq!(
                u16::from_be_bytes([hs.pixel_format_msg[10], hs.pixel_format_msg[11]]),
                255
            );
            assert_eq!(
                u16::from_be_bytes([hs.pixel_format_msg[12], hs.pixel_format_msg[13]]),
                255
            );
            assert_eq!(hs.pixel_format_msg[14], 16); // r_shift
            assert_eq!(hs.pixel_format_msg[15], 8); // g_shift
            assert_eq!(hs.pixel_format_msg[16], 0); // b_shift

            // Verify encoding order: CopyRect (1), Raw (0), ExtendedDesktopSize (-308),
            // DesktopSize (-223), QEMU Extended Key (-258), Extended Clipboard (0xC0A1E5CE).
            assert_eq!(
                hs.encodings,
                vec![1, 0, -308, -223, -258, rfb::ENCODING_EXTENDED_CLIPBOARD]
            );

            let (inc, x, y, w, h) = read_update_request(&mut stream);
            assert_eq!((inc, x, y, w, h), (0, 0, 0, 4, 4));

            // Wait for client disconnect before closing so state transitions cleanly.
            let mut eof = [0u8; 1];
            let _ = stream.read(&mut eof);
        });

        let mut session = VncDisplaySession::connect_addr(addr, 30, None);
        let deadline = Instant::now() + Duration::from_secs(2);
        while session.state() != DisplayConnectionState::Connected && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(session.state(), DisplayConnectionState::Connected);
        session.disconnect();
        assert_eq!(session.state(), DisplayConnectionState::Disconnected);
        server.join().unwrap();
    }

    #[test]
    fn raw_rect_forces_alpha_and_preserves_bgra() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _hs = server_handshake(&mut stream, 4, 4, "raw-test");

            let (inc, _, _, w, h) = read_update_request(&mut stream);
            assert_eq!((inc, w, h), (0, 4, 4));

            let mut msg = vec![0u8, 0u8]; // FramebufferUpdate + padding
            msg.extend_from_slice(&1u16.to_be_bytes()); // 1 rect
            write_rect_header(&mut msg, 0, 0, 4, 4, 0); // Raw
            for i in 0u8..16 {
                // Deliberately send alpha = 0 (and varying values) to ensure it is forced to 255.
                msg.extend_from_slice(&[i * 10, i * 11, i * 12, i]);
            }
            stream.write_all(&msg).unwrap();
            stream.flush().unwrap();

            // Next request should be incremental.
            let (inc2, _, _, w2, h2) = read_update_request(&mut stream);
            assert_eq!((inc2, w2, h2), (1, 4, 4));
        });

        let mut session = VncDisplaySession::connect_addr(addr, 60, None);
        let frame = wait_for_frame(&session, 1);
        assert_eq!(frame.width, 4);
        assert_eq!(frame.height, 4);
        assert_eq!(frame.bgra.len(), 4 * 4 * 4);

        for i in 0u8..16 {
            let base = i as usize * 4;
            assert_eq!(
                &frame.bgra[base..base + 4],
                &[i * 10, i * 11, i * 12, 255],
                "pixel {i} mismatch"
            );
        }

        server.join().unwrap();
        session.disconnect();
    }

    #[test]
    fn copy_rect_non_overlapping_and_overlapping() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (send_frame2_tx, send_frame2_rx) = mpsc::channel();
        let (send_frame3_tx, send_frame3_rx) = mpsc::channel();

        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _hs = server_handshake(&mut stream, 4, 4, "copy-test");

            // Frame 1: seed 4x4 with distinct pixel IDs.
            let (inc, _, _, _, _) = read_update_request(&mut stream);
            assert_eq!(inc, 0);
            let mut msg1 = vec![0u8, 0u8];
            msg1.extend_from_slice(&1u16.to_be_bytes());
            write_rect_header(&mut msg1, 0, 0, 4, 4, 0); // Raw
            for idx in 0u8..16 {
                msg1.extend_from_slice(&[idx, idx + 100, idx + 200, 0]);
            }
            stream.write_all(&msg1).unwrap();
            stream.flush().unwrap();

            // Wait until the test has consumed Frame 1 so Frame 2 cannot overwrite it
            // in the latest-wins slot under slow thread scheduling.
            send_frame2_rx.recv_timeout(Duration::from_secs(5)).unwrap();

            // Frame 2: non-overlapping CopyRect (2x2 from (0,0) to (2,2)).
            let (inc2, _, _, _, _) = read_update_request(&mut stream);
            assert_eq!(inc2, 1);
            let mut msg2 = vec![0u8, 0u8];
            msg2.extend_from_slice(&1u16.to_be_bytes());
            write_rect_header(&mut msg2, 2, 2, 2, 2, 1); // CopyRect
            msg2.extend_from_slice(&0u16.to_be_bytes()); // src_x
            msg2.extend_from_slice(&0u16.to_be_bytes()); // src_y
            stream.write_all(&msg2).unwrap();
            stream.flush().unwrap();

            // Wait until the test has consumed Frame 2 before sending Frame 3.
            send_frame3_rx.recv_timeout(Duration::from_secs(5)).unwrap();

            // Frame 3: overlapping CopyRect down-right (3x3 from (0,0) to (1,1)).
            let (inc3, _, _, _, _) = read_update_request(&mut stream);
            assert_eq!(inc3, 1);
            let mut msg3 = vec![0u8, 0u8];
            msg3.extend_from_slice(&1u16.to_be_bytes());
            write_rect_header(&mut msg3, 1, 1, 3, 3, 1); // CopyRect
            msg3.extend_from_slice(&0u16.to_be_bytes()); // src_x
            msg3.extend_from_slice(&0u16.to_be_bytes()); // src_y
            stream.write_all(&msg3).unwrap();
            stream.flush().unwrap();
        });

        let mut session = VncDisplaySession::connect_addr(addr, 60, None);
        let frame1 = wait_for_frame(&session, 1);
        assert_eq!(frame1.generation, 1);
        let px = |f: &DisplayFrame, x: usize, y: usize| -> [u8; 4] {
            let i = (y * f.width as usize + x) * 4;
            f.bgra[i..i + 4].try_into().unwrap()
        };
        assert_eq!(px(&frame1, 0, 0), [0, 100, 200, 255]);
        send_frame2_tx.send(()).unwrap();

        let frame2 = wait_for_frame(&session, 2);
        assert_eq!(frame2.generation, 2);
        // (2,2) and (3,3) should now match original (0,0) and (1,1).
        assert_eq!(px(&frame2, 2, 2), px(&frame1, 0, 0));
        assert_eq!(px(&frame2, 3, 2), px(&frame1, 1, 0));
        assert_eq!(px(&frame2, 2, 3), px(&frame1, 0, 1));
        assert_eq!(px(&frame2, 3, 3), px(&frame1, 1, 1));
        send_frame3_tx.send(()).unwrap();

        let frame3 = wait_for_frame(&session, 3);
        assert_eq!(frame3.generation, 3);
        // Overlapping 3x3 copy from (0,0) to (1,1) must match frame2's (0..3, 0..3).
        for y in 0..3 {
            for x in 0..3 {
                assert_eq!(
                    px(&frame3, x + 1, y + 1),
                    px(&frame2, x, y),
                    "overlapping copy mismatch at dst ({}, {})",
                    x + 1,
                    y + 1
                );
            }
        }

        server.join().unwrap();
        session.disconnect();
    }

    #[test]
    fn desktop_size_resizes_and_requests_full_update() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _hs = server_handshake(&mut stream, 4, 4, "resize-test");

            let (inc0, _, _, w0, h0) = read_update_request(&mut stream);
            assert_eq!((inc0, w0, h0), (0, 4, 4));

            // Send ignored server messages plus DesktopSize(8, 6).
            let mut msg = vec![2u8]; // Bell (ignored)
            msg.extend_from_slice(&[0u8, 0u8]); // FramebufferUpdate + padding
            msg.extend_from_slice(&1u16.to_be_bytes());
            write_rect_header(&mut msg, 0, 0, 8, 6, -223); // DesktopSize
            stream.write_all(&msg).unwrap();
            stream.flush().unwrap();

            // After resize, client must send non-incremental request for 8x6.
            let (inc1, _, _, w1, h1) = read_update_request(&mut stream);
            assert_eq!((inc1, w1, h1), (0, 8, 6));

            let mut msg2 = vec![0u8, 0u8];
            msg2.extend_from_slice(&1u16.to_be_bytes());
            write_rect_header(&mut msg2, 0, 0, 8, 6, 0); // Raw
            for i in 0u8..48 {
                msg2.extend_from_slice(&[i, 1, 2, 0]);
            }
            stream.write_all(&msg2).unwrap();
            stream.flush().unwrap();
        });

        let mut session = VncDisplaySession::connect_addr(addr, 60, None);
        let frame = wait_for_frame(&session, 1);
        assert_eq!(frame.width, 8);
        assert_eq!(frame.height, 6);
        assert_eq!(frame.bgra.len(), 8 * 6 * 4);
        assert_eq!(&frame.bgra[0..4], &[0, 1, 2, 255]);
        assert_eq!(&frame.bgra[47 * 4..48 * 4], &[47, 1, 2, 255]);

        server.join().unwrap();
        session.disconnect();
    }

    #[test]
    fn drop_shuts_down_cleanly() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _hs = server_handshake(&mut stream, 4, 4, "drop-test");
            // Keep connection idle (client is paused at 0 FPS) so drop interrupts cleanly.
            let mut buf = [0u8; 16];
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let _ = stream.read(&mut buf);
        });

        let start = Instant::now();
        {
            let session = VncDisplaySession::connect_addr(addr, 0, None);
            let deadline = Instant::now() + Duration::from_secs(2);
            while session.state() != DisplayConnectionState::Connected && Instant::now() < deadline
            {
                thread::sleep(Duration::from_millis(10));
            }
            assert_eq!(session.state(), DisplayConnectionState::Connected);
        } // Drop runs here and must join cleanly.

        assert!(start.elapsed() < Duration::from_secs(2));
        server.join().unwrap();
    }

    #[test]
    fn fast_path_input_arrives_without_waiting_for_reader_timeout() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let (ready_tx, ready_rx) = mpsc::channel();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _hs = server_handshake(&mut stream, 800, 600, "fast-input");
            // Read initial FramebufferUpdateRequest and intentionally do NOT reply,
            // so the client reader thread stays blocked in `read_timeout` (250 ms).
            let _ = read_update_request(&mut stream);
            ready_tx.send(()).unwrap();

            // Expect KeyEvent (8 bytes) + PointerEvent (6 bytes) immediately.
            let mut key_msg = [0u8; 8];
            stream.read_exact(&mut key_msg).unwrap();
            assert_eq!(key_msg[0], 4);
            assert_eq!(key_msg[1], 1);
            assert_eq!(
                u32::from_be_bytes([key_msg[4], key_msg[5], key_msg[6], key_msg[7]]),
                u32::from(b'a')
            );

            let mut ptr_msg = [0u8; 6];
            stream.read_exact(&mut ptr_msg).unwrap();
            assert_eq!(ptr_msg[0], 5);
            assert_eq!(ptr_msg[1], 1);
            assert_eq!(u16::from_be_bytes([ptr_msg[2], ptr_msg[3]]), 320);
            assert_eq!(u16::from_be_bytes([ptr_msg[4], ptr_msg[5]]), 240);
        });

        let mut session = VncDisplaySession::connect_addr(addr, DEFAULT_TARGET_FPS, None);
        ready_rx.recv_timeout(Duration::from_secs(2)).unwrap();

        let start = Instant::now();
        session.send_key_event(true, u32::from(b'a'));
        session.send_pointer_event(1, 320, 240);
        server.join().unwrap();
        assert!(
            start.elapsed() < Duration::from_millis(150),
            "fast path input took too long: {:?}",
            start.elapsed()
        );
        session.disconnect();
    }

    #[test]
    fn send_ctrl_alt_del_sends_exact_six_key_events_in_order() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let (ready_tx, ready_rx) = mpsc::channel();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _hs = server_handshake(&mut stream, 640, 480, "cad-test");
            let _ = read_update_request(&mut stream);
            ready_tx.send(()).unwrap();

            let expected = [
                (1u8, keysym::KEYSYM_CONTROL_L),
                (1u8, keysym::KEYSYM_ALT_L),
                (1u8, keysym::KEYSYM_DELETE),
                (0u8, keysym::KEYSYM_DELETE),
                (0u8, keysym::KEYSYM_ALT_L),
                (0u8, keysym::KEYSYM_CONTROL_L),
            ];
            for (exp_down, exp_sym) in expected {
                let mut msg = [0u8; 8];
                stream.read_exact(&mut msg).unwrap();
                assert_eq!(msg[0], 4);
                assert_eq!(msg[1], exp_down);
                assert_eq!(
                    u32::from_be_bytes([msg[4], msg[5], msg[6], msg[7]]),
                    exp_sym
                );
            }
        });

        let mut session = VncDisplaySession::connect_addr(addr, DEFAULT_TARGET_FPS, None);
        ready_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        send_ctrl_alt_del(&session);
        server.join().unwrap();
        session.disconnect();
    }

    #[test]
    fn set_target_fps_updates_dynamically_and_clamps() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _hs = server_handshake(&mut stream, 4, 4, "fps-test");
            let mut buf = [0u8; 16];
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let _ = stream.read(&mut buf);
        });

        let mut session = VncDisplaySession::connect_addr(addr, 0, None);
        let deadline = Instant::now() + Duration::from_secs(2);
        while session.state() != DisplayConnectionState::Connected && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(session.state(), DisplayConnectionState::Connected);
        assert_eq!(session.target_fps(), 0);
        session.set_target_fps(60);
        assert_eq!(session.target_fps(), 60);
        session.set_target_fps(240);
        assert_eq!(session.target_fps(), MAX_TARGET_FPS);
        session.set_target_fps(0);
        assert_eq!(session.target_fps(), MIN_TARGET_FPS);
        session
            .send_command(DisplayCommand::SetTargetFps(8))
            .unwrap();
        assert_eq!(session.target_fps(), 8);
        session.disconnect();
        server.join().unwrap();
    }

    #[test]
    fn session_exposes_desktop_resize_capability_and_sends_set_desktop_size() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let hs = server_handshake(&mut stream, 800, 600, "ext-resize-session");
            assert!(hs.encodings.contains(&rfb::ENCODING_EXTENDED_DESKTOP_SIZE));
            let _ = read_update_request(&mut stream);

            // Announce -308 with primary screen id 7 and flags 3.
            let mut msg = vec![0u8, 0u8];
            msg.extend_from_slice(&1u16.to_be_bytes());
            write_rect_header(
                &mut msg,
                0,
                0,
                800,
                600,
                rfb::ENCODING_EXTENDED_DESKTOP_SIZE,
            );
            msg.extend_from_slice(&[1, 0, 0, 0]);
            msg.extend_from_slice(&7u32.to_be_bytes());
            msg.extend_from_slice(&0u16.to_be_bytes());
            msg.extend_from_slice(&0u16.to_be_bytes());
            msg.extend_from_slice(&800u16.to_be_bytes());
            msg.extend_from_slice(&600u16.to_be_bytes());
            msg.extend_from_slice(&3u32.to_be_bytes());
            stream.write_all(&msg).unwrap();
            stream.flush().unwrap();

            let mut resize_req = [0u8; 24];
            stream.read_exact(&mut resize_req).unwrap();
            assert_eq!(resize_req, rfb::encode_set_desktop_size(1440, 904, 7, 3));
        });

        let mut session = VncDisplaySession::connect_addr(addr, 60, None);
        let deadline = Instant::now() + Duration::from_secs(2);
        while !session.supports_desktop_resize() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        assert!(session.supports_desktop_resize());
        session.send_set_desktop_size(1445, 907);
        // Duplicate normalized size must be suppressed.
        session.send_set_desktop_size(1440, 904);

        server.join().unwrap();
        session.disconnect();
    }

    #[test]
    fn session_receives_latin1_server_cut_text_and_sends_exact_client_cut_text() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _hs = server_handshake(&mut stream, 320, 240, "clipboard-test");
            let _ = read_update_request(&mut stream);

            // Send RFC 6143 ServerCutText (type 3) containing Latin-1 "café ñandú".
            let latin1_bytes: &[u8] = b"caf\xE9 \xF1and\xFA";
            let mut cut_msg = Vec::with_capacity(8 + latin1_bytes.len());
            cut_msg.extend_from_slice(&[3u8, 0, 0, 0]);
            cut_msg.extend_from_slice(&(latin1_bytes.len() as u32).to_be_bytes());
            cut_msg.extend_from_slice(latin1_bytes);
            stream.write_all(&cut_msg).unwrap();
            stream.flush().unwrap();

            // Expect RFC 6143 ClientCutText (type 6) with \r\n -> \n and non-Latin-1 -> '?'.
            let expected_payload: &[u8] = b"caf\xE9\n\xF1and\xFA ?";
            let mut hdr = [0u8; 8];
            stream.read_exact(&mut hdr).unwrap();
            assert_eq!(&hdr[0..4], &[6u8, 0, 0, 0]);
            let len = u32::from_be_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]) as usize;
            assert_eq!(len, expected_payload.len());
            let mut payload = vec![0u8; len];
            stream.read_exact(&mut payload).unwrap();
            assert_eq!(payload, expected_payload);
        });

        let notified = Arc::new(AtomicU64::new(0));
        let notified_cb = Arc::clone(&notified);
        let mut session = VncDisplaySession::connect_addr(
            addr,
            60,
            Some(Box::new(move || {
                notified_cb.fetch_add(1, Ordering::AcqRel);
            })),
        );

        let deadline = Instant::now() + Duration::from_secs(2);
        let received = loop {
            if let Some(text) = session.take_latest_clipboard() {
                break text;
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for ServerCutText"
            );
            thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(received, "café ñandú");
        assert!(notified.load(Ordering::Acquire) > 0);
        assert_eq!(session.take_latest_clipboard(), None);

        session.send_client_cut_text("café\r\nñandú €");
        server.join().unwrap();
        session.disconnect();
    }

    #[test]
    fn session_negotiates_extended_clipboard_and_exchanges_utf8_both_directions() {
        use flate2::Compression;
        use flate2::read::ZlibDecoder;
        use flate2::write::ZlibEncoder;

        fn read_extended_client_cut_text(stream: &mut std::net::TcpStream) -> (u32, Vec<u8>) {
            let mut hdr = [0u8; 8];
            stream.read_exact(&mut hdr).unwrap();
            assert_eq!(&hdr[0..4], &[6u8, 0, 0, 0]);
            let raw_len = i32::from_be_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]);
            assert!(raw_len < -3, "expected negative extended clipboard length");
            let ext_len = raw_len.unsigned_abs() as usize;
            let mut flags_buf = [0u8; 4];
            stream.read_exact(&mut flags_buf).unwrap();
            let flags = u32::from_be_bytes(flags_buf);
            let mut payload = vec![0u8; ext_len - 4];
            stream.read_exact(&mut payload).unwrap();
            (flags, payload)
        }

        fn send_extended_server_cut_text(
            stream: &mut std::net::TcpStream,
            flags: u32,
            payload: &[u8],
        ) {
            let ext_len = (4 + payload.len()) as i32;
            let mut msg = Vec::with_capacity(8 + 4 + payload.len());
            msg.extend_from_slice(&[3u8, 0, 0, 0]);
            msg.extend_from_slice(&(-ext_len).to_be_bytes());
            msg.extend_from_slice(&flags.to_be_bytes());
            msg.extend_from_slice(payload);
            stream.write_all(&msg).unwrap();
            stream.flush().unwrap();
        }

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let hs = server_handshake(&mut stream, 320, 240, "ext-clipboard-test");
            assert!(hs.encodings.contains(&rfb::ENCODING_EXTENDED_CLIPBOARD));
            let _ = read_update_request(&mut stream);

            // 1) Server advertises Extended Clipboard CAPS.
            let server_caps = rfb::CLIPBOARD_CAPS
                | rfb::CLIPBOARD_TEXT
                | rfb::CLIPBOARD_NOTIFY
                | rfb::CLIPBOARD_REQUEST
                | rfb::CLIPBOARD_PROVIDE;
            send_extended_server_cut_text(
                &mut stream,
                server_caps,
                &(rfb::MAX_CLIPBOARD_TEXT_LEN as u32).to_be_bytes(),
            );

            // Expect client CAPS reply with length -8 (2 dwords).
            let (caps_flags, caps_payload) = read_extended_client_cut_text(&mut stream);
            assert_eq!(caps_flags, server_caps);
            assert_eq!(
                caps_payload,
                (rfb::MAX_CLIPBOARD_TEXT_LEN as u32).to_be_bytes()
            );

            // 2) Guest -> Host: NOTIFY | TEXT -> expect REQUEST | TEXT -> send PROVIDE | TEXT (zlib UTF-8).
            send_extended_server_cut_text(
                &mut stream,
                rfb::CLIPBOARD_NOTIFY | rfb::CLIPBOARD_TEXT,
                &[],
            );
            let (req_flags, req_payload) = read_extended_client_cut_text(&mut stream);
            assert_eq!(req_flags, rfb::CLIPBOARD_REQUEST | rfb::CLIPBOARD_TEXT);
            assert!(req_payload.is_empty());

            let guest_text = "Hola € 🚀 ñ";
            let mut raw_guest = Vec::with_capacity(4 + guest_text.len() + 1);
            raw_guest.extend_from_slice(&((guest_text.len() + 1) as u32).to_be_bytes());
            raw_guest.extend_from_slice(guest_text.as_bytes());
            raw_guest.push(0); // trailing NUL as QEMU/vdagent may emit
            let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
            enc.write_all(&raw_guest).unwrap();
            let compressed_guest = enc.finish().unwrap();
            send_extended_server_cut_text(
                &mut stream,
                rfb::CLIPBOARD_PROVIDE | rfb::CLIPBOARD_TEXT,
                &compressed_guest,
            );

            // 3) Host -> Guest: expect NOTIFY | TEXT -> reply REQUEST | TEXT -> expect PROVIDE | TEXT.
            let (notify_flags, notify_payload) = read_extended_client_cut_text(&mut stream);
            assert_eq!(notify_flags, rfb::CLIPBOARD_NOTIFY | rfb::CLIPBOARD_TEXT);
            assert!(notify_payload.is_empty());

            send_extended_server_cut_text(
                &mut stream,
                rfb::CLIPBOARD_REQUEST | rfb::CLIPBOARD_TEXT,
                &[],
            );
            let (prov_flags, prov_payload) = read_extended_client_cut_text(&mut stream);
            assert_eq!(prov_flags, rfb::CLIPBOARD_PROVIDE | rfb::CLIPBOARD_TEXT);

            let mut decompressed = Vec::new();
            ZlibDecoder::new(prov_payload.as_slice())
                .read_to_end(&mut decompressed)
                .unwrap();
            let text_len = u32::from_be_bytes([
                decompressed[0],
                decompressed[1],
                decompressed[2],
                decompressed[3],
            ]) as usize;
            let host_received =
                std::str::from_utf8(&decompressed[4..4 + text_len]).expect("valid UTF-8");
            assert_eq!(host_received, "Texto € ñ");
        });

        let mut session = VncDisplaySession::connect_addr(addr, 60, None);

        let deadline = Instant::now() + Duration::from_secs(2);
        while !session.supports_extended_clipboard() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        assert!(session.supports_extended_clipboard());

        let received = loop {
            if let Some(text) = session.take_latest_clipboard() {
                break text;
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for Extended Clipboard PROVIDE"
            );
            thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(received, "Hola € 🚀 ñ");

        session.send_client_cut_text("Texto € ñ");
        server.join().unwrap();
        session.disconnect();
    }
}
