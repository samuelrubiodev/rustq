//! Shared writer handle and session state exchanged between the UI and RFB worker.

use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use crate::{DisplayConnectionState, DisplayError, DisplayFrame, NotifyCallback, lock_unpoisoned};

use super::POINTER_MOVE_THROTTLE;
use super::protocol::{
    normalize_desktop_size, write_client_cut_text, write_extended_clipboard_notify,
    write_extended_key_event, write_key_event, write_pointer_event, write_set_desktop_size,
};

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
    pub(super) fn set_state(&self, state: DisplayConnectionState) {
        *lock_unpoisoned(&self.connection_state) = state;
        self.notify();
    }

    pub(super) fn publish_frame(&self, width: u32, height: u32, bgra: &[u8]) {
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

    pub(super) fn publish_clipboard(&self, text: String) {
        *lock_unpoisoned(&self.latest_clipboard) = Some(text);
        self.notify();
    }

    pub(super) fn notify(&self) {
        if let Some(cb) = &self.on_notify {
            cb();
        }
    }

    pub(super) fn should_stop(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }
}
