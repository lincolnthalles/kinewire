//! Session lifecycle management, including state machine and main session loop.

use crate::{pipewire, usb, usb_streaming};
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

pub async fn run_daemon(
    color_source: &pipewire::ColorSource,
    shutdown: &Arc<AtomicBool>,
    config: SessionConfig,
) -> Result<()> {
    // Instrumentation hooks are intentionally emitted at this boundary so
    // startup/reconnect/shutdown spans remain consistent with previous logs.
    loop {
        if shutdown.load(Ordering::SeqCst) {
            break;
        }

        let session_result = run_device_session(color_source, shutdown, config).await;
        if reconnect_needed(shutdown.load(Ordering::SeqCst), &session_result) {
            if let Err(e) = session_result {
                tracing::warn!(
                    "Device session ended: {}. Retrying in {}s…",
                    e,
                    config.reconnect_delay.as_secs()
                );
                tokio::time::sleep(config.reconnect_delay).await;
            }
        } else {
            session_result?;
            break;
        }
    }

    Ok(())
}

pub(crate) fn reconnect_needed(shutdown_requested: bool, session_result: &Result<()>) -> bool {
    !shutdown_requested && session_result.is_err()
}

pub async fn run_device_session(
    color_source: &pipewire::ColorSource,
    shutdown: &Arc<AtomicBool>,
    config: SessionConfig,
) -> Result<()> {
    let mut kinect = usb::KinectDevice::connect().await?;
    tracing::info!("Connected to Kinect V2");

    match kinect.read_calibration().await {
        Ok(cal) => tracing::info!(
            "Calibration: depth fx={:.1} color f={:.1}",
            cal.depth.fx,
            cal.color.f
        ),
        Err(e) => tracing::warn!("Could not read calibration: {}", e),
    }

    let mut state = SessionState::Standby;
    let mut color_loop: Option<usb::ColorLoop> = None;
    let mut frame_forwarder = usb_streaming::FrameForwarder::default();

    if color_source.has_active_clients() {
        color_loop = Some(usb_streaming::start_streaming(&mut kinect).await?);
        state = SessionState::Active;
        tracing::info!("Client demand detected at startup: streaming active");
    } else {
        tracing::info!(
            "No active PipeWire clients at startup: entering standby until demand appears"
        );
    }

    tracing::info!("Running - Ctrl-C to stop");
    let mut control_tick = tokio::time::interval(config.control_tick);
    control_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        if shutdown.load(Ordering::SeqCst) {
            break;
        }

        let mut action = SessionAction::None;

        if let Some(color_rx) = color_loop.as_mut() {
            tokio::select! {
                _ = control_tick.tick() => {
                    action = handle_tick(&mut state, color_source, config.idle_timeout);
                }
                maybe_jpeg = color_rx.recv() => {
                    match maybe_jpeg {
                        Some(jpeg) => frame_forwarder.process_color_frame(jpeg, color_source),
                        None => anyhow::bail!("Color frame channel closed (device disconnected)"),
                    }
                }
            }
        } else {
            control_tick.tick().await;
            action = handle_tick(&mut state, color_source, config.idle_timeout);
        }

        execute_session_action(
            action,
            &mut kinect,
            &mut color_loop,
            color_source,
            config.idle_timeout,
        )
        .await?;
    }

    tracing::info!(
        "Session complete: {} JPEG frames.",
        frame_forwarder.frames_completed()
    );

    usb_streaming::stop_streaming(&mut kinect, &mut color_loop).await;
    tracing::info!("Streams stopped");

    Ok(())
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

async fn execute_session_action(
    action: SessionAction,
    kinect: &mut usb::KinectDevice,
    color_loop: &mut Option<usb::ColorLoop>,
    color_source: &pipewire::ColorSource,
    idle_timeout: Duration,
) -> Result<()> {
    match action {
        SessionAction::None => {}
        SessionAction::EnterIdlePending => {
            tracing::info!(
                "No active clients detected: starting {}s standby timer",
                idle_timeout.as_secs()
            );
        }
        SessionAction::CancelIdle => {
            tracing::info!("Client activity resumed before idle timeout: staying active");
        }
        SessionAction::EnterStandby => {
            tracing::info!(
                "No active clients for {}s: entering standby and stopping Kinect streams",
                idle_timeout.as_secs()
            );
            color_source.clear_frame_buffer();
            usb_streaming::stop_streaming(kinect, color_loop).await;
        }
        SessionAction::Wake => {
            tracing::info!("Client activity detected: waking Kinect streams");
            *color_loop = Some(usb_streaming::start_streaming(kinect).await?);
        }
    }

    Ok(())
}
