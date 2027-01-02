//! Background RFB worker session loop, connection retries, and command draining.

use std::net::SocketAddr;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use tracing::{debug, warn};

use crate::{DisplayCommand, DisplayConnectionState, DisplayError, MAX_TARGET_FPS};

use super::client::{RfbClient, ServerEvent};
use super::writer::SharedSessionState;
use super::{CONNECT_BACKOFF_STEPS, CONNECT_RETRY_BUDGET, STOP_POLL_SLICE};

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

fn fps_interval(fps: u32) -> Option<Duration> {
    if fps == 0 {
        None
    } else {
        Some(Duration::from_nanos(1_000_000_000 / u64::from(fps)))
    }
}
