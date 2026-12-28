use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use gpui::{
    Bounds, ClipboardItem, Context, EventEmitter, FocusHandle, Focusable, KeyDownEvent, KeyUpEvent,
    Modifiers, ModifiersChangedEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ObjectFit, Pixels, Point, Render, RenderImage, ScrollDelta, ScrollEvent, Subscription, Task,
    Window, canvas, div, img, prelude::*, px, rgb, rgba,
};
use rustq_display::keysym::{KEYSYM_ALT_L, KEYSYM_CONTROL_L, KEYSYM_SHIFT_L, KEYSYM_SUPER_L};
use rustq_display::{
    DEFAULT_TARGET_FPS, DisplayConnectionState, MAX_TARGET_FPS, VncDisplaySession, VncInputHandle,
    gpui_key_to_x11_keysym, send_ctrl_alt_del,
};
use rustq_platform::linux_xkb::{self, XtKeySequence};
use rustq_platform::raw_keyboard::{
    self, RawKeyEvent, RawKeyboardCapture, XT_KEYCODE_ALT_GR, XT_KEYCODE_ALT_L,
    XT_KEYCODE_CONTROL_L, XT_KEYCODE_SHIFT_L, XT_KEYCODE_SUPER_L,
};

const PREVIEW_POLL_MS: u64 = 100;
const INTERACTIVE_POLL_MS: u64 = 16;
const RESIZE_DEBOUNCE_MS: u64 = 250;
const CLIPBOARD_POLL_MS: u64 = 500;

/// Converts logical viewport bounds into a clamped, multiple-of-8 guest desktop size.
fn compute_target_guest_size(bounds: Bounds<Pixels>) -> Option<(u16, u16)> {
    let bw = f32::from(bounds.size.width);
    let bh = f32::from(bounds.size.height);
    if !bw.is_finite() || !bh.is_finite() || bw <= 0.0 || bh <= 0.0 {
        return None;
    }
    let raw_w = bw.round().clamp(0.0, f32::from(u16::MAX)) as u16;
    let raw_h = bh.round().clamp(0.0, f32::from(u16::MAX)) as u16;
    Some(rustq_display::rfb::normalize_desktop_size(raw_w, raw_h))
}

const RFB_BTN_LEFT: u8 = 1 << 0;
const RFB_BTN_MIDDLE: u8 = 1 << 1;
const RFB_BTN_RIGHT: u8 = 1 << 2;
const RFB_WHEEL_UP: u8 = 1 << 3;
const RFB_WHEEL_DOWN: u8 = 1 << 4;
const RFB_WHEEL_LEFT: u8 = 1 << 5;
const RFB_WHEEL_RIGHT: u8 = 1 << 6;

/// Events emitted by [`VmDisplayView`] to the parent `RustQApp`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayViewEvent {
    /// Emitted when the user double-clicks the embedded preview to expand it.
    RequestExpand,
}

/// Projects a window-space pointer position into guest framebuffer coordinates
/// accounting for `ObjectFit::Contain` letterboxing/pillarboxing.
#[must_use]
pub fn map_window_point_to_guest(
    pos: Point<Pixels>,
    bounds: Bounds<Pixels>,
    guest_w: u32,
    guest_h: u32,
) -> Option<(u16, u16)> {
    if guest_w == 0 || guest_h == 0 {
        return None;
    }
    let bw = f32::from(bounds.size.width);
    let bh = f32::from(bounds.size.height);
    if bw <= 0.0 || bh <= 0.0 {
        return None;
    }
    let gw = guest_w as f32;
    let gh = guest_h as f32;
    let scale = (bw / gw).min(bh / gh);
    if scale <= 0.0 {
        return None;
    }
    let draw_w = gw * scale;
    let draw_h = gh * scale;
    let offset_x = f32::from(bounds.origin.x) + (bw - draw_w) * 0.5;
    let offset_y = f32::from(bounds.origin.y) + (bh - draw_h) * 0.5;

    let max_x = (gw - 1.0).max(0.0);
    let max_y = (gh - 1.0).max(0.0);
    let gx = ((f32::from(pos.x) - offset_x) / draw_w * gw).clamp(0.0, max_x);
    let gy = ((f32::from(pos.y) - offset_y) / draw_h * gh).clamp(0.0, max_y);

    Some((gx.round() as u16, gy.round() as u16))
}

fn mouse_button_bit(button: MouseButton) -> Option<u8> {
    match button {
        MouseButton::Left => Some(RFB_BTN_LEFT),
        MouseButton::Middle => Some(RFB_BTN_MIDDLE),
        MouseButton::Right => Some(RFB_BTN_RIGHT),
        _ => None,
    }
}

/// Updates `pressed_xt_keys` for a physical XT scancode event and returns `true`
/// if `Left Ctrl` (`0x1D`) + `Left Alt` (`0x38`) are both held to release capture.
///
/// Right Alt / `AltGr` (`0xB8`) never triggers capture release.
fn apply_raw_xt_key_event(pressed_xt_keys: &mut HashSet<u32>, ev: RawKeyEvent) -> bool {
    if ev.down {
        pressed_xt_keys.insert(ev.xt_keycode);
        pressed_xt_keys.contains(&XT_KEYCODE_CONTROL_L)
            && pressed_xt_keys.contains(&XT_KEYCODE_ALT_L)
    } else {
        pressed_xt_keys.remove(&ev.xt_keycode);
        false
    }
}

/// Tracks physical XT modifier state synthesized for Linux XKB -> `-258` forwarding.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct LinuxXtModifiers {
    control_l: bool,
    alt_l: bool,
    altgr: bool,
    shift_l: bool,
    super_l: bool,
}

impl LinuxXtModifiers {
    fn sync_to(
        &mut self,
        control_l: bool,
        alt_l: bool,
        super_l: bool,
        shift_l: bool,
        altgr: bool,
        session: &VncDisplaySession,
    ) {
        if self.control_l != control_l {
            session.send_extended_key_event(control_l, 0, XT_KEYCODE_CONTROL_L);
            self.control_l = control_l;
        }
        if self.alt_l != alt_l {
            session.send_extended_key_event(alt_l, 0, XT_KEYCODE_ALT_L);
            self.alt_l = alt_l;
        }
        if self.super_l != super_l {
            session.send_extended_key_event(super_l, 0, XT_KEYCODE_SUPER_L);
            self.super_l = super_l;
        }
        if self.shift_l != shift_l {
            session.send_extended_key_event(shift_l, 0, XT_KEYCODE_SHIFT_L);
            self.shift_l = shift_l;
        }
        if self.altgr != altgr {
            session.send_extended_key_event(altgr, 0, XT_KEYCODE_ALT_GR);
            self.altgr = altgr;
        }
    }
}

/// Dedicated GPUI entity that owns the live VNC/RFB session, its latest GPU texture,
/// and interactive keyboard/pointer forwarding when running in embedded mode.
///
/// Keeping this isolated from `RustQApp` ensures 8/60 FPS frame updates repaint only the
/// display rectangle instead of rebuilding the entire workstation layout. Every replaced
/// or discarded `Arc<RenderImage>` is explicitly freed via `window.drop_image(...)` /
/// `cx.drop_image(...)` to prevent GPU texture leaks.
pub struct VmDisplayView {
    focus_handle: FocusHandle,
    target: Option<(String, u16)>,
    session: Option<VncDisplaySession>,
    current_image: Option<Arc<RenderImage>>,
    last_generation: u64,
    last_state: DisplayConnectionState,
    guest_size: (u32, u32),
    viewport_bounds: Arc<Mutex<Option<Bounds<Pixels>>>>,
    interactive_enabled: bool,
    auto_resize: bool,
    clipboard_sharing_enabled: bool,
    last_synced_clipboard: Option<String>,
    last_clipboard_poll: Option<Instant>,
    last_requested_viewport: Option<(u16, u16)>,
    pending_resize_viewport: Option<(u16, u16)>,
    captured: bool,
    pending_capture: bool,
    buttons_mask: u8,
    held_modifiers: Modifiers,
    linux_xt_modifiers: LinuxXtModifiers,
    active_linux_xt_keys: HashMap<String, u32>,
    raw_capture: Option<RawKeyboardCapture>,
    pressed_xt_keys: Arc<Mutex<HashSet<u32>>>,
    raw_release_requested: Arc<AtomicBool>,
    raw_reader_thread: Option<JoinHandle<()>>,
    poll_interval_ms: Arc<AtomicU64>,
    hud_active_label: String,
    hud_cad_label: String,
    focus_sub: Option<Subscription>,
    blur_sub: Option<Subscription>,
    _poll_task: Option<Task<()>>,
    _resize_task: Option<Task<()>>,
}

impl EventEmitter<DisplayViewEvent> for VmDisplayView {}

impl Focusable for VmDisplayView {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl VmDisplayView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            target: None,
            session: None,
            current_image: None,
            last_generation: 0,
            last_state: DisplayConnectionState::Disconnected,
            guest_size: (0, 0),
            viewport_bounds: Arc::new(Mutex::new(None)),
            interactive_enabled: true,
            auto_resize: false,
            clipboard_sharing_enabled: true,
            last_synced_clipboard: None,
            last_clipboard_poll: None,
            last_requested_viewport: None,
            pending_resize_viewport: None,
            captured: false,
            pending_capture: false,
            buttons_mask: 0,
            held_modifiers: Modifiers::default(),
            linux_xt_modifiers: LinuxXtModifiers::default(),
            active_linux_xt_keys: HashMap::new(),
            raw_capture: None,
            pressed_xt_keys: Arc::new(Mutex::new(HashSet::new())),
            raw_release_requested: Arc::new(AtomicBool::new(false)),
            raw_reader_thread: None,
            poll_interval_ms: Arc::new(AtomicU64::new(PREVIEW_POLL_MS)),
            hud_active_label: "Control activo · Ctrl+Alt para soltar".to_string(),
            hud_cad_label: "Ctrl+Alt+Supr".to_string(),
            focus_sub: None,
            blur_sub: None,
            _poll_task: None,
            _resize_task: None,
        }
    }

    /// Updates localized HUD strings displayed while input capture is active.
    pub fn set_hud_labels(&mut self, active_label: String, cad_label: String) {
        self.hud_active_label = active_label;
        self.hud_cad_label = cad_label;
    }

    /// Enables or disables bidirectional RFB CutText clipboard synchronization.
    pub fn set_clipboard_sharing(&mut self, enabled: bool) {
        if self.clipboard_sharing_enabled != enabled {
            self.clipboard_sharing_enabled = enabled;
            if !enabled {
                self.last_synced_clipboard = None;
                self.last_clipboard_poll = None;
            }
        }
    }

    /// Enables or disables automatic 1:1 guest desktop resizing via RFB `SetDesktopSize`.
    pub fn set_auto_resize(&mut self, auto_resize: bool, cx: &mut Context<Self>) {
        if self.auto_resize == auto_resize {
            return;
        }
        self.auto_resize = auto_resize;
        if !auto_resize {
            self.pending_resize_viewport = None;
            self._resize_task = None;
        } else {
            self.last_requested_viewport = None;
            self.maybe_schedule_auto_resize(cx);
        }
        cx.notify();
    }

    fn sync_clipboard_from_guest(&mut self, cx: &mut Context<Self>) {
        if !self.clipboard_sharing_enabled {
            return;
        }
        let Some(session) = &self.session else {
            return;
        };
        if let Some(text) = session.take_latest_clipboard()
            && self.last_synced_clipboard.as_deref() != Some(text.as_str())
        {
            self.last_synced_clipboard = Some(text.clone());
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn sync_clipboard_to_guest(&mut self, cx: &mut Context<Self>) {
        if !self.clipboard_sharing_enabled {
            return;
        }
        let Some(session) = &self.session else {
            return;
        };
        if session.state() != DisplayConnectionState::Connected {
            return;
        }
        if let Some(item) = cx.read_from_clipboard()
            && let Some(text) = item.text()
            && !text.is_empty()
            && self.last_synced_clipboard.as_deref() != Some(text.as_str())
        {
            self.last_synced_clipboard = Some(text.clone());
            session.send_client_cut_text(&text);
        }
    }

    /// Synchronizes the active display target `(vm_id, local_vnc_port)`, whether
    /// interactive embedded control is enabled (`true` for `Embedded`, `false` for `ExternalQemu`),
    /// and whether the guest desktop should auto-resize 1:1 to the viewport via RFB `SetDesktopSize`.
    ///
    /// Passing `None` immediately disconnects the RFB worker thread, releases capture,
    /// stops polling, and frees any cached GPU texture.
    pub fn sync_target(
        &mut self,
        target: Option<(String, u16)>,
        interactive_enabled: bool,
        auto_resize: bool,
        cx: &mut Context<Self>,
    ) {
        self.interactive_enabled = interactive_enabled;
        if !interactive_enabled && self.captured {
            self.release_capture(cx);
        }

        if self.auto_resize != auto_resize {
            self.auto_resize = auto_resize;
            if !auto_resize {
                self.pending_resize_viewport = None;
                self._resize_task = None;
            } else {
                self.last_requested_viewport = None;
                if self.target == target {
                    self.maybe_schedule_auto_resize(cx);
                }
            }
        }

        if self.target == target {
            return;
        }

        // Release capture and stop previous session + polling loop immediately.
        self.release_capture(cx);
        self.pending_capture = false;
        self._poll_task = None;
        self._resize_task = None;
        self.last_requested_viewport = None;
        self.pending_resize_viewport = None;
        self.last_synced_clipboard = None;
        self.last_clipboard_poll = None;
        *self
            .viewport_bounds
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        self.session = None;
        self.last_generation = 0;
        self.last_state = DisplayConnectionState::Disconnected;
        self.guest_size = (0, 0);
        self.buttons_mask = 0;
        self.held_modifiers = Modifiers::default();
        self.linux_xt_modifiers = LinuxXtModifiers::default();
        self.active_linux_xt_keys.clear();
        self.poll_interval_ms
            .store(PREVIEW_POLL_MS, Ordering::Release);

        if let Some(old_img) = self.current_image.take() {
            cx.drop_image(old_img, None);
        }

        self.target = target.clone();

        if let Some((_vm_id, port)) = target {
            self.session = Some(VncDisplaySession::connect(port, DEFAULT_TARGET_FPS));
            self.last_state = DisplayConnectionState::Connecting;
            let poll_ms = Arc::clone(&self.poll_interval_ms);

            let task = cx.spawn(async move |this, cx| {
                loop {
                    let delay = poll_ms.load(Ordering::Acquire).max(INTERACTIVE_POLL_MS);
                    cx.background_executor()
                        .timer(Duration::from_millis(delay))
                        .await;
                    let keep_going = this
                        .update(cx, |view, cx| {
                            if view.raw_release_requested.swap(false, Ordering::AcqRel) {
                                view.release_capture(cx);
                            }
                            let Some(session) = &view.session else {
                                return false;
                            };
                            let generation = session.latest_generation();
                            let state = session.state();
                            if generation != view.last_generation || state != view.last_state {
                                view.last_state = state;
                                cx.notify();
                            }
                            view.sync_clipboard_from_guest(cx);
                            if view.captured {
                                let should_poll_host = view.last_clipboard_poll.is_none_or(|t| {
                                    t.elapsed() >= Duration::from_millis(CLIPBOARD_POLL_MS)
                                });
                                if should_poll_host {
                                    view.last_clipboard_poll = Some(Instant::now());
                                    view.sync_clipboard_to_guest(cx);
                                }
                            }
                            view.maybe_schedule_auto_resize(cx);
                            !matches!(
                                state,
                                DisplayConnectionState::Failed
                                    | DisplayConnectionState::Disconnected
                            )
                        })
                        .unwrap_or(false);
                    if !keep_going {
                        break;
                    }
                }
            });
            self._poll_task = Some(task);
        }

        cx.notify();
    }

    fn maybe_schedule_auto_resize(&mut self, cx: &mut Context<Self>) {
        if !self.auto_resize {
            return;
        }
        let Some(session) = &self.session else {
            return;
        };
        if session.state() != DisplayConnectionState::Connected
            || !session.supports_desktop_resize()
        {
            return;
        }
        let bounds = *self
            .viewport_bounds
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(bounds) = bounds else {
            return;
        };
        let Some(desired) = compute_target_guest_size(bounds) else {
            return;
        };
        if self.last_requested_viewport.is_none()
            && self.guest_size == (u32::from(desired.0), u32::from(desired.1))
        {
            self.last_requested_viewport = Some(desired);
            return;
        }
        if self.last_requested_viewport == Some(desired)
            || self.pending_resize_viewport == Some(desired)
        {
            return;
        }

        // Replacing `_resize_task` cancels any previous debounce timer.
        self.pending_resize_viewport = Some(desired);
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(RESIZE_DEBOUNCE_MS))
                .await;
            let _ = this.update(cx, |view, _cx| {
                if view.pending_resize_viewport != Some(desired) {
                    return;
                }
                view.pending_resize_viewport = None;
                if !view.auto_resize {
                    return;
                }
                let Some(session) = &view.session else {
                    return;
                };
                if session.state() != DisplayConnectionState::Connected
                    || !session.supports_desktop_resize()
                {
                    return;
                }
                // Record before sending to prevent loops if QEMU adjusts the returned size.
                view.last_requested_viewport = Some(desired);
                session.send_set_desktop_size(desired.0, desired.1);
            });
        });
        self._resize_task = Some(task);
    }

    /// Immediately disconnects the VNC session, releases capture, stops polling, and drops
    /// any cached GPU texture directly against `window` (used when tearing down a pop-out window).
    pub fn disconnect_in_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.release_capture(cx);
        self.pending_capture = false;
        self._poll_task = None;
        self._resize_task = None;
        self.last_requested_viewport = None;
        self.pending_resize_viewport = None;
        self.last_synced_clipboard = None;
        self.last_clipboard_poll = None;
        *self
            .viewport_bounds
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        self.session = None;
        self.target = None;
        self.last_generation = 0;
        self.last_state = DisplayConnectionState::Disconnected;
        self.guest_size = (0, 0);
        self.buttons_mask = 0;
        self.held_modifiers = Modifiers::default();
        self.linux_xt_modifiers = LinuxXtModifiers::default();
        self.active_linux_xt_keys.clear();
        self.poll_interval_ms
            .store(PREVIEW_POLL_MS, Ordering::Release);
        if let Some(old_img) = self.current_image.take() {
            let _ = window.drop_image(old_img);
        }
        cx.notify();
    }

    /// Returns `true` when at least one live frame is ready to be displayed.
    #[must_use]
    pub fn has_frame(&self) -> bool {
        self.current_image.is_some()
    }

    /// Returns `true` while keyboard and mouse input are actively captured for the guest VM.
    #[must_use]
    pub fn is_captured(&self) -> bool {
        self.captured
    }

    /// Schedules interactive 60 FPS input capture to activate on the next render pass
    /// (used when expanding the console from a toolbar button without direct `&mut Window` access).
    pub fn request_capture_on_next_render(&mut self, cx: &mut Context<Self>) {
        if self.interactive_enabled && self.session.is_some() {
            self.pending_capture = true;
            cx.notify();
        }
    }

    /// Activates 60 FPS interactive input capture and focuses the display viewport.
    pub fn activate_capture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.interactive_enabled || self.session.is_none() {
            return;
        }
        self.pending_capture = false;
        window.focus(&self.focus_handle, cx);
        if !self.captured {
            self.captured = true;
            self.buttons_mask = 0;
            self.held_modifiers = Modifiers::default();
            self.linux_xt_modifiers = LinuxXtModifiers::default();
            self.active_linux_xt_keys.clear();
            self.poll_interval_ms
                .store(INTERACTIVE_POLL_MS, Ordering::Release);
            let input_handle = self.session.as_ref().map(|session| {
                session.set_target_fps(MAX_TARGET_FPS);
                session.input_handle()
            });
            if let Some(input) = input_handle {
                self.start_raw_keyboard_capture(input);
            }
            self.last_clipboard_poll = Some(Instant::now());
            self.sync_clipboard_to_guest(cx);
            cx.notify();
        }
    }

    fn start_raw_keyboard_capture(&mut self, input: VncInputHandle) {
        if !raw_keyboard::is_supported() {
            return;
        }
        self.stop_raw_keyboard_capture(None);
        if let Some((guard, rx)) = raw_keyboard::start_capture() {
            let pressed = Arc::clone(&self.pressed_xt_keys);
            let release_flag = Arc::clone(&self.raw_release_requested);
            release_flag.store(false, Ordering::Release);
            if let Ok(mut set) = pressed.lock() {
                set.clear();
            }

            let handle = std::thread::Builder::new()
                .name("rustq-raw-kbd".to_owned())
                .spawn(move || {
                    while let Ok(ev) = rx.recv() {
                        let should_release = {
                            let mut set = pressed
                                .lock()
                                .unwrap_or_else(std::sync::PoisonError::into_inner);
                            apply_raw_xt_key_event(&mut set, ev)
                        };
                        if should_release {
                            raw_keyboard::set_capture_active(false);
                            release_flag.store(true, Ordering::Release);
                            break;
                        }
                        input.send_extended_key_event(ev.down, 0, ev.xt_keycode);
                    }
                })
                .ok();

            self.raw_capture = Some(guard);
            self.raw_reader_thread = handle;
        }
    }

    fn stop_raw_keyboard_capture(&mut self, input: Option<VncInputHandle>) {
        // Dropping the RAII guard disables CAPTURE_ACTIVE, unhooks WH_KEYBOARD, and
        // closes the channel so the reader thread exits promptly.
        self.raw_capture = None;
        if let Some(handle) = self.raw_reader_thread.take() {
            let _ = handle.join();
        }
        self.raw_release_requested.store(false, Ordering::Release);

        let pending_keys: Vec<u32> = {
            let mut set = self
                .pressed_xt_keys
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            set.drain().collect()
        };
        if let Some(input) = input {
            for xt_keycode in pending_keys {
                input.send_extended_key_event(false, 0, xt_keycode);
            }
        }
    }

    /// Releases input capture, drops back to 8 FPS preview polling, and sends key-up
    /// events for all modifier keys so nothing stays stuck in the guest OS.
    pub fn release_capture(&mut self, cx: &mut Context<Self>) {
        self.pending_capture = false;
        if !self.captured {
            self.stop_raw_keyboard_capture(None);
            return;
        }
        // Stop raw hook first and release any pending physical XT scancodes.
        let pending_input = self.session.as_ref().map(VncDisplaySession::input_handle);
        self.stop_raw_keyboard_capture(pending_input);

        if let Some(session) = &self.session {
            if !raw_keyboard::is_supported() && session.supports_extended_key() {
                for xt_keycode in self.active_linux_xt_keys.drain().map(|(_, code)| code) {
                    session.send_extended_key_event(false, 0, xt_keycode);
                }
                for xt_keycode in [
                    XT_KEYCODE_CONTROL_L,
                    XT_KEYCODE_ALT_L,
                    XT_KEYCODE_ALT_GR,
                    XT_KEYCODE_SHIFT_L,
                    XT_KEYCODE_SUPER_L,
                ] {
                    session.send_extended_key_event(false, 0, xt_keycode);
                }
            } else {
                self.active_linux_xt_keys.clear();
            }
            // Release all modifier keys cleanly to prevent stuck keys in the guest.
            for keysym in [
                KEYSYM_CONTROL_L,
                KEYSYM_ALT_L,
                KEYSYM_SHIFT_L,
                KEYSYM_SUPER_L,
            ] {
                session.send_key_event(false, keysym);
            }
            session.set_target_fps(DEFAULT_TARGET_FPS);
        } else {
            self.active_linux_xt_keys.clear();
        }
        self.captured = false;
        self.buttons_mask = 0;
        self.held_modifiers = Modifiers::default();
        self.linux_xt_modifiers = LinuxXtModifiers::default();
        self.poll_interval_ms
            .store(PREVIEW_POLL_MS, Ordering::Release);
        cx.notify();
    }

    /// Sends a `Ctrl+Alt+Delete` sequence to the active guest VM.
    pub fn send_ctrl_alt_del(&self) {
        if let Some(session) = &self.session {
            send_ctrl_alt_del(session);
        }
    }

    fn project_point(&self, pos: Point<Pixels>) -> Option<(u16, u16)> {
        let bounds = *self
            .viewport_bounds
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let bounds = bounds?;
        map_window_point_to_guest(pos, bounds, self.guest_size.0, self.guest_size.1)
    }

    fn handle_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.interactive_enabled || self.session.is_none() {
            return;
        }
        cx.stop_propagation();

        // Double-click on the uncaptured preview expands into full-window interactive mode.
        if !self.captured && event.button == MouseButton::Left && event.click_count >= 2 {
            self.activate_capture(window, cx);
            cx.emit(DisplayViewEvent::RequestExpand);
            return;
        }

        if !self.captured {
            self.activate_capture(window, cx);
        } else {
            window.focus(&self.focus_handle, cx);
        }

        if let Some(bit) = mouse_button_bit(event.button) {
            self.buttons_mask |= bit;
            if let (Some(session), Some((gx, gy))) =
                (&self.session, self.project_point(event.position))
            {
                session.send_pointer_event(self.buttons_mask, gx, gy);
            }
        }
    }

    fn handle_mouse_up(&mut self, event: &MouseUpEvent, cx: &mut Context<Self>) {
        if !self.captured {
            return;
        }
        cx.stop_propagation();
        if let Some(bit) = mouse_button_bit(event.button) {
            self.buttons_mask &= !bit;
            if let (Some(session), Some((gx, gy))) =
                (&self.session, self.project_point(event.position))
            {
                session.send_pointer_event(self.buttons_mask, gx, gy);
            }
        }
    }

    fn handle_mouse_move(&mut self, event: &MouseMoveEvent) {
        if !self.captured {
            return;
        }
        if let (Some(session), Some((gx, gy))) = (&self.session, self.project_point(event.position))
        {
            session.send_pointer_event(self.buttons_mask, gx, gy);
        }
    }

    fn handle_scroll_wheel(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        if !self.captured {
            return;
        }
        cx.stop_propagation();
        let (dx, dy) = match event.delta {
            ScrollDelta::Lines(pt) => (pt.x, pt.y),
            ScrollDelta::Pixels(pt) => (f32::from(pt.x), f32::from(pt.y)),
        };
        let Some((gx, gy)) = self.project_point(event.position) else {
            return;
        };
        let Some(session) = &self.session else {
            return;
        };

        let mut wheel_bit = 0u8;
        if dy > 0.0 {
            wheel_bit |= RFB_WHEEL_UP;
        } else if dy < 0.0 {
            wheel_bit |= RFB_WHEEL_DOWN;
        }
        if dx > 0.0 {
            wheel_bit |= RFB_WHEEL_LEFT;
        } else if dx < 0.0 {
            wheel_bit |= RFB_WHEEL_RIGHT;
        }

        if wheel_bit != 0 {
            session.send_pointer_event(self.buttons_mask | wheel_bit, gx, gy);
            session.send_pointer_event(self.buttons_mask, gx, gy);
        }
    }

    fn handle_modifiers_changed(&mut self, event: &ModifiersChangedEvent, cx: &mut Context<Self>) {
        if !self.captured {
            return;
        }
        cx.stop_propagation();
        if self.raw_capture.is_some() {
            return;
        }

        // Ctrl+Alt releases input capture cleanly without leaving modifiers stuck.
        if event.modifiers.control && event.modifiers.alt {
            self.release_capture(cx);
            return;
        }

        let prev = self.held_modifiers;
        let next = event.modifiers;
        self.held_modifiers = next;

        if let Some(session) = &self.session {
            if !raw_keyboard::is_supported() && session.supports_extended_key() {
                self.linux_xt_modifiers.sync_to(
                    next.control,
                    next.alt,
                    next.platform,
                    next.shift,
                    false,
                    session,
                );
            } else {
                if prev.control != next.control {
                    session.send_key_event(next.control, KEYSYM_CONTROL_L);
                }
                if prev.alt != next.alt {
                    session.send_key_event(next.alt, KEYSYM_ALT_L);
                }
                if prev.shift != next.shift {
                    session.send_key_event(next.shift, KEYSYM_SHIFT_L);
                }
                if prev.platform != next.platform {
                    session.send_key_event(next.platform, KEYSYM_SUPER_L);
                }
            }
        }
    }

    fn handle_key_down(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        if !self.captured {
            return;
        }
        cx.stop_propagation();
        if self.raw_capture.is_some() {
            return;
        }

        let mods = event.keystroke.modifiers;
        if mods.control
            && mods.alt
            && matches!(
                event.keystroke.key.as_str(),
                "escape" | "control" | "alt" | "ctrl"
            )
        {
            self.release_capture(cx);
            return;
        }

        if (mods.control || mods.platform) && event.keystroke.key.eq_ignore_ascii_case("v") {
            self.sync_clipboard_to_guest(cx);
        }

        if let (Some(session), Some(keysym)) = (
            &self.session,
            gpui_key_to_x11_keysym(
                event.keystroke.key.as_str(),
                event.keystroke.key_char.as_deref(),
            ),
        ) {
            if !raw_keyboard::is_supported()
                && session.supports_extended_key()
                && let Some(seq) = linux_xkb::resolve_linux_xt_sequence(keysym)
            {
                let key_id = event.keystroke.key.to_ascii_lowercase();
                match seq {
                    XtKeySequence::Single(chord) => {
                        self.linux_xt_modifiers.sync_to(
                            mods.control,
                            mods.alt,
                            mods.platform,
                            chord.shift,
                            chord.altgr,
                            session,
                        );
                        session.send_extended_key_event(true, 0, chord.xt_keycode);
                        self.active_linux_xt_keys.insert(key_id, chord.xt_keycode);
                    }
                    XtKeySequence::DeadThenBase { dead, base } => {
                        self.linux_xt_modifiers
                            .sync_to(false, false, false, dead.shift, dead.altgr, session);
                        session.send_extended_key_event(true, 0, dead.xt_keycode);
                        session.send_extended_key_event(false, 0, dead.xt_keycode);
                        self.linux_xt_modifiers
                            .sync_to(false, false, false, base.shift, base.altgr, session);
                        session.send_extended_key_event(true, 0, base.xt_keycode);
                        self.active_linux_xt_keys.insert(key_id, base.xt_keycode);
                    }
                }
                return;
            }
            session.send_key_event(true, keysym);
        }
    }

    fn handle_key_up(&mut self, event: &KeyUpEvent, cx: &mut Context<Self>) {
        if !self.captured {
            return;
        }
        cx.stop_propagation();
        if self.raw_capture.is_some() {
            return;
        }

        if let Some(session) = &self.session {
            if !raw_keyboard::is_supported() && session.supports_extended_key() {
                let key_id = event.keystroke.key.to_ascii_lowercase();
                let xt_keycode = self
                    .active_linux_xt_keys
                    .remove(&key_id)
                    .or_else(|| {
                        if self.active_linux_xt_keys.len() == 1 {
                            self.active_linux_xt_keys
                                .drain()
                                .next()
                                .map(|(_, code)| code)
                        } else {
                            None
                        }
                    })
                    .or_else(|| {
                        gpui_key_to_x11_keysym(
                            event.keystroke.key.as_str(),
                            event.keystroke.key_char.as_deref(),
                        )
                        .and_then(linux_xkb::resolve_linux_xt_chord)
                        .map(|c| c.xt_keycode)
                    });

                if let Some(code) = xt_keycode {
                    session.send_extended_key_event(false, 0, code);
                    // Release any synthesized AltGr and restore Shift to host modifier state.
                    self.linux_xt_modifiers.sync_to(
                        self.held_modifiers.control,
                        self.held_modifiers.alt,
                        self.held_modifiers.platform,
                        self.held_modifiers.shift,
                        false,
                        session,
                    );
                    return;
                }
            }

            if let Some(keysym) = gpui_key_to_x11_keysym(
                event.keystroke.key.as_str(),
                event.keystroke.key_char.as_deref(),
            ) {
                session.send_key_event(false, keysym);
            }
        }
    }
}

impl Render for VmDisplayView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.focus_sub.is_none() {
            let sub = cx.on_focus(&self.focus_handle, window, |this, _window, cx| {
                this.last_clipboard_poll = Some(Instant::now());
                this.sync_clipboard_to_guest(cx);
            });
            self.focus_sub = Some(sub);
        }
        if self.blur_sub.is_none() {
            let sub = cx.on_blur(&self.focus_handle, window, |this, _window, cx| {
                this.release_capture(cx);
            });
            self.blur_sub = Some(sub);
        }

        if self.pending_capture {
            self.activate_capture(window, cx);
        }

        if let Some(session) = &self.session {
            let state = session.state();
            if matches!(
                state,
                DisplayConnectionState::Failed | DisplayConnectionState::Disconnected
            ) {
                if let Some(prev) = self.current_image.take() {
                    let _ = window.drop_image(prev);
                }
            } else if let Some(frame) = session.take_latest_frame()
                && let Some(rgba_buf) =
                    image::RgbaImage::from_raw(frame.width, frame.height, frame.bgra)
            {
                let render_img = Arc::new(RenderImage::new(vec![image::Frame::new(rgba_buf)]));
                if let Some(prev) = self.current_image.replace(render_img) {
                    let _ = window.drop_image(prev);
                }
                self.guest_size = (frame.width, frame.height);
                self.last_generation = frame.generation;
            }
        } else if let Some(prev) = self.current_image.take() {
            let _ = window.drop_image(prev);
        }

        if let Some(frame) = self.current_image.clone() {
            let bounds_slot = Arc::clone(&self.viewport_bounds);
            let captured = self.captured;
            let hud_active = self.hud_active_label.clone();
            let hud_cad = self.hud_cad_label.clone();

            div()
                .id("vm-display-viewport")
                .relative()
                .size_full()
                .bg(rgb(0x090A0E))
                .flex()
                .items_center()
                .justify_center()
                .track_focus(&self.focus_handle)
                .on_any_mouse_down(cx.listener(Self::handle_mouse_down))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseUpEvent, _w, cx| {
                        this.handle_mouse_up(event, cx);
                    }),
                )
                .on_mouse_up(
                    MouseButton::Middle,
                    cx.listener(|this, event: &MouseUpEvent, _w, cx| {
                        this.handle_mouse_up(event, cx);
                    }),
                )
                .on_mouse_up(
                    MouseButton::Right,
                    cx.listener(|this, event: &MouseUpEvent, _w, cx| {
                        this.handle_mouse_up(event, cx);
                    }),
                )
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseUpEvent, _w, cx| {
                        this.handle_mouse_up(event, cx);
                    }),
                )
                .on_mouse_up_out(
                    MouseButton::Right,
                    cx.listener(|this, event: &MouseUpEvent, _w, cx| {
                        this.handle_mouse_up(event, cx);
                    }),
                )
                .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _w, _cx| {
                    this.handle_mouse_move(event);
                }))
                .on_scroll(cx.listener(|this, event: &ScrollEvent, _w, cx| {
                    this.handle_scroll_wheel(event, cx);
                }))
                .on_modifiers_changed(cx.listener(|this, event: &ModifiersChangedEvent, _w, cx| {
                    this.handle_modifiers_changed(event, cx);
                }))
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, _w, cx| {
                    this.handle_key_down(event, cx);
                }))
                .on_key_up(cx.listener(|this, event: &KeyUpEvent, _w, cx| {
                    this.handle_key_up(event, cx);
                }))
                // Hidden full-bleed canvas to capture exact window-space Bounds<Pixels>
                // for pixel-accurate ObjectFit::Contain pointer projection.
                .child(
                    div().absolute().inset_0().child(
                        canvas(
                            move |bounds, _window, _cx| {
                                *bounds_slot
                                    .lock()
                                    .unwrap_or_else(std::sync::PoisonError::into_inner) =
                                    Some(bounds);
                            },
                            |_bounds, (), _window, _cx| {},
                        )
                        .size_full(),
                    ),
                )
                .child(img(frame).size_full().object_fit(ObjectFit::Contain))
                // Subtle translucent HUD pill when interactive input is captured
                .when(captured, |el| {
                    el.child(
                        div()
                            .absolute()
                            .top(px(10.0))
                            .left_0()
                            .right_0()
                            .flex()
                            .justify_center()
                            .child(
                                div()
                                    .occlude()
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation();
                                    })
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .px(px(10.0))
                                    .py(px(4.0))
                                    .rounded(px(999.0))
                                    .bg(rgba(0x0D0F14CC))
                                    .border_1()
                                    .border_color(rgba(0xFFFFFF24))
                                    .child(
                                        div()
                                            .size(px(6.0))
                                            .rounded(px(999.0))
                                            .bg(rgb(0x22C55E))
                                            .flex_shrink_0(),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(rgb(0xE4E4E7))
                                            .child(hud_active),
                                    )
                                    .child(
                                        div()
                                            .id("display-hud-cad")
                                            .cursor_pointer()
                                            .px(px(7.0))
                                            .py(px(2.0))
                                            .rounded(px(999.0))
                                            .bg(rgba(0xFFFFFF18))
                                            .hover(|s| s.bg(rgba(0xFFFFFF2E)))
                                            .text_size(px(11.0))
                                            .text_color(rgb(0xF4F4F5))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|this, _, _w, cx| {
                                                    cx.stop_propagation();
                                                    this.send_ctrl_alt_del();
                                                }),
                                            )
                                            .child(hud_cad),
                                    ),
                            ),
                    )
                })
                .into_any_element()
        } else {
            // Transparent pass-through while connecting or when disconnected so the
            // existing stage placeholder remains visible underneath.
            div().size_full().into_any_element()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::map_window_point_to_guest;
    use gpui::{Bounds, point, px, size};

    #[test]
    fn maps_letterboxed_16_9_guest_in_4_3_viewport() {
        // Viewport 800x600 at origin (100, 50), guest 1600x900 -> scale 0.5 -> draw 800x450
        // Vertical letterbox offset = (600 - 450) / 2 = 75 -> draw y in [125, 575]
        let bounds = Bounds::new(point(px(100.0), px(50.0)), size(px(800.0), px(600.0)));

        // Top-left of drawn guest area -> (0, 0)
        assert_eq!(
            map_window_point_to_guest(point(px(100.0), px(125.0)), bounds, 1600, 900),
            Some((0, 0))
        );
        // Center of viewport -> center of guest (800, 450)
        assert_eq!(
            map_window_point_to_guest(point(px(500.0), px(350.0)), bounds, 1600, 900),
            Some((800, 450))
        );
        // Above letterbox clamps to y = 0
        assert_eq!(
            map_window_point_to_guest(point(px(500.0), px(60.0)), bounds, 1600, 900),
            Some((800, 0))
        );
        // Bottom-right clamps to (1599, 899)
        assert_eq!(
            map_window_point_to_guest(point(px(900.0), px(650.0)), bounds, 1600, 900),
            Some((1599, 899))
        );
    }

    #[test]
    fn maps_pillarboxed_4_3_guest_in_16_9_viewport() {
        // Viewport 1600x900 at (0, 0), guest 800x600 -> scale 1.5 -> draw 1200x900
        // Horizontal pillarbox offset = (1600 - 1200) / 2 = 200 -> draw x in [200, 1400]
        let bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(1600.0), px(900.0)));

        assert_eq!(
            map_window_point_to_guest(point(px(200.0), px(0.0)), bounds, 800, 600),
            Some((0, 0))
        );
        assert_eq!(
            map_window_point_to_guest(point(px(800.0), px(450.0)), bounds, 800, 600),
            Some((400, 300))
        );
    }

    #[test]
    fn raw_xt_capture_releases_on_left_ctrl_plus_left_alt_but_never_on_altgr() {
        use rustq_platform::raw_keyboard::{
            RawKeyEvent, XT_KEYCODE_ALT_GR, XT_KEYCODE_ALT_L, XT_KEYCODE_CONTROL_L,
        };
        use std::collections::HashSet;

        let mut pressed = HashSet::new();

        // AltGr (0xB8) + `2` (0x03) must NEVER trigger capture release.
        assert!(!super::apply_raw_xt_key_event(
            &mut pressed,
            RawKeyEvent {
                xt_keycode: XT_KEYCODE_ALT_GR,
                down: true,
            }
        ));
        assert!(!super::apply_raw_xt_key_event(
            &mut pressed,
            RawKeyEvent {
                xt_keycode: 0x03,
                down: true,
            }
        ));
        assert!(!super::apply_raw_xt_key_event(
            &mut pressed,
            RawKeyEvent {
                xt_keycode: 0x03,
                down: false,
            }
        ));
        assert!(!super::apply_raw_xt_key_event(
            &mut pressed,
            RawKeyEvent {
                xt_keycode: XT_KEYCODE_ALT_GR,
                down: false,
            }
        ));
        assert!(pressed.is_empty());

        // Left Ctrl (0x1D) + Left Alt (0x38) MUST trigger capture release.
        assert!(!super::apply_raw_xt_key_event(
            &mut pressed,
            RawKeyEvent {
                xt_keycode: XT_KEYCODE_CONTROL_L,
                down: true,
            }
        ));
        assert!(super::apply_raw_xt_key_event(
            &mut pressed,
            RawKeyEvent {
                xt_keycode: XT_KEYCODE_ALT_L,
                down: true,
            }
        ));
        assert!(pressed.contains(&XT_KEYCODE_CONTROL_L));
        assert!(pressed.contains(&XT_KEYCODE_ALT_L));
    }

    #[test]
    fn computes_clamped_multiple_of_eight_guest_size_from_viewport() {
        let small = Bounds::new(point(px(0.0), px(0.0)), size(px(400.0), px(300.0)));
        assert_eq!(super::compute_target_guest_size(small), Some((640, 400)));

        let typical = Bounds::new(point(px(0.0), px(0.0)), size(px(1285.4), px(723.2)));
        assert_eq!(super::compute_target_guest_size(typical), Some((1280, 720)));

        let huge = Bounds::new(point(px(0.0), px(0.0)), size(px(5120.0), px(2880.0)));
        assert_eq!(super::compute_target_guest_size(huge), Some((3840, 2160)));

        let empty = Bounds::new(point(px(0.0), px(0.0)), size(px(0.0), px(720.0)));
        assert_eq!(super::compute_target_guest_size(empty), None);
    }
}
