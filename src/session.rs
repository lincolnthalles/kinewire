//! Session lifecycle management, including state machine and main session loop.

use crate::color_stream::{ColorDeviceFactory, open_color_session};
use crate::pipewire;
use anyhow::Result;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy)]
pub enum SessionState {
    Standby,
    Active,
    IdlePending { since: Instant },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionAction {
    None,
    EnterIdlePending,
    CancelIdle,
    EnterStandby,
    Wake,
}

#[derive(Debug, Clone, Copy)]
pub struct SessionConfig {
    pub idle_timeout: Duration,
    pub control_tick: Duration,
    pub reconnect_delay: Duration,
}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            idle_timeout: Duration::from_secs(4),
            control_tick: Duration::from_millis(100),
            reconnect_delay: Duration::from_secs(3),
        }
    }
}

pub fn next_state(
    state: SessionState,
    clients_active: bool,
    now: Instant,
    idle_timeout: Duration,
) -> (SessionState, SessionAction) {
    match state {
        SessionState::Standby => {
            if clients_active {
                (SessionState::Active, SessionAction::Wake)
            } else {
                (SessionState::Standby, SessionAction::None)
            }
        }
        SessionState::Active => {
            if clients_active {
                (SessionState::Active, SessionAction::None)
            } else {
                (
                    SessionState::IdlePending { since: now },
                    SessionAction::EnterIdlePending,
                )
            }
        }
        SessionState::IdlePending { since } => {
            if clients_active {
                (SessionState::Active, SessionAction::CancelIdle)
            } else if now.duration_since(since) >= idle_timeout {
                (SessionState::Standby, SessionAction::EnterStandby)
            } else {
                (SessionState::IdlePending { since }, SessionAction::None)
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SessionEnd {
    Standby,
    Shutdown,
}

#[derive(Default)]
pub(crate) struct FrameForwarder {
    frames_completed: u64,
}

impl FrameForwarder {
    pub(crate) fn process_color_frame(
        &mut self,
        jpeg: Vec<u8>,
        color_source: &pipewire::ColorSource,
    ) {
        self.frames_completed += 1;
        tracing::debug!("Frame {} - {} bytes", self.frames_completed, jpeg.len());

        // Non-blocking: drop if PipeWire is behind to keep fresh frames flowing.
        color_source.frame_tx.try_send(jpeg).ok();
    }

    pub(crate) fn frames_completed(&self) -> u64 {
        self.frames_completed
    }
}

pub async fn run_daemon<F: ColorDeviceFactory>(
    color_source: &pipewire::ColorSource,
    shutdown: &Arc<AtomicBool>,
    config: SessionConfig,
    factory: &F,
) -> Result<()> {
    // Instrumentation hooks are intentionally emitted at this boundary so
    // startup/reconnect/shutdown spans remain consistent with previous logs.
    if !color_source.has_active_clients() {
        tracing::info!(
            "No active PipeWire clients at startup: entering standby until demand appears"
        );
    }
    let mut state = SessionState::Standby;
    let mut control_tick = tokio::time::interval(config.control_tick);
    control_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        if shutdown.load(Ordering::SeqCst) {
            break;
        }

        if matches!(state, SessionState::Standby) {
            control_tick.tick().await;
            let (next, action) = next_state(
                state,
                color_source.has_active_clients(),
                Instant::now(),
                config.idle_timeout,
            );
            state = next;
            if action == SessionAction::Wake {
                tracing::info!("Client activity detected: waking Kinect streams");
            }
            continue;
        }

        match run_color_session(color_source, shutdown, config, factory).await {
            Ok(SessionEnd::Standby) => state = SessionState::Standby,
            Ok(SessionEnd::Shutdown) => break,
            Err(error) => {
                if shutdown.load(Ordering::SeqCst) {
                    tracing::warn!("Device session ended: {error}");
                    break;
                }
                tracing::warn!(
                    "Device session ended: {error}. Retrying in {}s…",
                    config.reconnect_delay.as_secs()
                );
                state = SessionState::Standby;
                tokio::time::sleep(config.reconnect_delay).await;
            }
        }
    }

    Ok(())
}

async fn run_color_session<F: ColorDeviceFactory>(
    color_source: &pipewire::ColorSource,
    shutdown: &Arc<AtomicBool>,
    config: SessionConfig,
    factory: &F,
) -> Result<SessionEnd> {
    let mut stream = open_color_session(factory).await?;
    tracing::info!("Running - Ctrl-C to stop");

    let mut state = SessionState::Active;
    let mut frame_forwarder = FrameForwarder::default();
    let mut control_tick = tokio::time::interval(config.control_tick);
    control_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        if shutdown.load(Ordering::SeqCst) {
            tracing::info!(
                "Session complete: {} JPEG frames.",
                frame_forwarder.frames_completed()
            );
            match stream.stop().await {
                Ok(()) => tracing::info!("Streams stopped"),
                Err(error) => {
                    tracing::warn!("Failed to stop color stream during shutdown: {error}")
                }
            }
            return Ok(SessionEnd::Shutdown);
        }

        let mut action = SessionAction::None;
        tokio::select! {
            _ = control_tick.tick() => {
                action = handle_tick(&mut state, color_source, config.idle_timeout);
            }
            maybe_jpeg = stream.recv() => {
                match maybe_jpeg {
                    Some(jpeg) => frame_forwarder.process_color_frame(jpeg, color_source),
                    None => {
                        color_source.clear_frame_buffer();
                        if let Err(error) = stream.stop().await {
                            tracing::warn!(
                                "Failed to stop color stream after disconnect: {error}"
                            );
                        }
                        if shutdown.load(Ordering::SeqCst) {
                            return Ok(SessionEnd::Shutdown);
                        }
                        anyhow::bail!("Color frame channel closed (device disconnected)");
                    }
                }
            }
        }

        match action {
            SessionAction::None | SessionAction::Wake => {}
            SessionAction::EnterIdlePending => {
                tracing::info!(
                    "No active clients detected: starting {}s standby timer",
                    config.idle_timeout.as_secs()
                );
            }
            SessionAction::CancelIdle => {
                tracing::info!("Client activity resumed before idle timeout: staying active");
            }
            SessionAction::EnterStandby => {
                tracing::info!(
                    "No active clients for {}s: entering standby and stopping Kinect streams",
                    config.idle_timeout.as_secs()
                );
                tracing::info!(
                    "Session complete: {} JPEG frames.",
                    frame_forwarder.frames_completed()
                );
                color_source.clear_frame_buffer();
                match stream.stop().await {
                    Ok(()) => tracing::info!("Streams stopped"),
                    Err(error) => {
                        tracing::warn!("Failed to stop color stream on standby: {error}")
                    }
                }
                return Ok(SessionEnd::Standby);
            }
        }
    }
}

fn handle_tick(
    state: &mut SessionState,
    color_source: &pipewire::ColorSource,
    idle_timeout: Duration,
) -> SessionAction {
    let now = Instant::now();
    let clients_active = color_source.has_active_clients();
    let (next, next_action) = next_state(*state, clients_active, now, idle_timeout);
    *state = next;
    next_action
}
