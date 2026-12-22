use std::sync::Arc;
use std::time::Duration;

use gpui::{Context, ObjectFit, Render, RenderImage, Task, Window, div, img, prelude::*, rgb};
use rustq_display::{DEFAULT_TARGET_FPS, DisplayConnectionState, VncDisplaySession};

/// Dedicated GPUI entity that owns the live VNC/RFB preview session and its latest GPU texture.
///
/// Keeping this isolated from `RustQApp` ensures 8 FPS frame updates repaint only the display
/// rectangle instead of rebuilding the entire workstation layout. Every replaced or discarded
/// `Arc<RenderImage>` is explicitly freed via `window.drop_image(...)` / `cx.drop_image(...)`
/// to prevent GPU texture leaks.
pub struct VmDisplayView {
    target: Option<(String, u16)>,
    session: Option<VncDisplaySession>,
    current_image: Option<Arc<RenderImage>>,
    last_generation: u64,
    last_state: DisplayConnectionState,
    _poll_task: Option<Task<()>>,
}

impl VmDisplayView {
    pub fn new() -> Self {
        Self {
            target: None,
            session: None,
            current_image: None,
            last_generation: 0,
            last_state: DisplayConnectionState::Disconnected,
            _poll_task: None,
        }
    }

    /// Synchronizes the active preview target `(vm_id, local_vnc_port)`.
    ///
    /// Passing `None` immediately disconnects the RFB worker thread, stops polling,
    /// and releases any cached GPU texture.
    pub fn sync_target(&mut self, target: Option<(String, u16)>, cx: &mut Context<Self>) {
        if self.target == target {
            return;
        }

        // Stop previous session and polling loop immediately.
        self._poll_task = None;
        self.session = None;
        self.last_generation = 0;
        self.last_state = DisplayConnectionState::Disconnected;

        if let Some(old_img) = self.current_image.take() {
            cx.drop_image(old_img, None);
        }

        self.target = target.clone();

        if let Some((_vm_id, port)) = target {
            self.session = Some(VncDisplaySession::connect(port, DEFAULT_TARGET_FPS));
            self.last_state = DisplayConnectionState::Connecting;

            let task = cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(100))
                        .await;
                    let keep_going = this
                        .update(cx, |view, cx| {
                            let Some(session) = &view.session else {
                                return false;
                            };
                            let generation = session.latest_generation();
                            let state = session.state();
                            if generation != view.last_generation || state != view.last_state {
                                view.last_state = state;
                                cx.notify();
                            }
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

    /// Returns `true` when at least one live frame is ready to be displayed.
    pub fn has_frame(&self) -> bool {
        self.current_image.is_some()
    }
}

impl Default for VmDisplayView {
    fn default() -> Self {
        Self::new()
    }
}

impl Render for VmDisplayView {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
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
                self.last_generation = frame.generation;
            }
        } else if let Some(prev) = self.current_image.take() {
            let _ = window.drop_image(prev);
        }

        if let Some(frame) = self.current_image.clone() {
            div()
                .size_full()
                .bg(rgb(0x090A0E))
                .flex()
                .items_center()
                .justify_center()
                .child(img(frame).size_full().object_fit(ObjectFit::Contain))
                .into_any_element()
        } else {
            // Transparent pass-through while connecting or when disconnected so the
            // existing stage placeholder remains visible underneath.
            div().size_full().into_any_element()
        }
    }
}
