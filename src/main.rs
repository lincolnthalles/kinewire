use anyhow::Result;
use std::time::{Duration, Instant};
use tokio::signal;
use tracing::info;

pub mod calibration;
pub mod parser;
pub mod protocol;
pub mod pw;
pub mod usb;

/// How long to wait before retrying after a disconnect (seconds).
const RECONNECT_DELAY_SECS: u64 = 3;
const IDLE_STANDBY_SECS: u64 = 10;
const CONTROL_TICK_MS: u64 = 100;

#[derive(Debug, Clone, Copy)]
enum SessionState {
    Standby,
    Active,
    IdlePending { since: Instant },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SessionAction {
    None,
    EnterIdlePending,
    CancelIdle,
    EnterStandby,
    Wake,
}

fn next_state(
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

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("kinewire=info")),
        )
        .init();

    info!("Kinect V2 Daemon Starting...");

    // Start the PipeWire color source — which exposes a Video/Source node
    // directly, removing the need for v4l2loopback or FFmpeg transcoding.
    let color_source = pw::ColorSource::start("Kinect V2 Color")?;
    info!("PipeWire 'Kinect V2 Color' node ready (MJPEG 1920×1080)");

    // Use a cancellation flag shared between the reconnect loop and the
    // SIGINT handler.
    let shutdown = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let shutdown_ctrl_c = shutdown.clone();

    // Spawn a task that sets the flag and sends a signal when Ctrl-C fires.
    tokio::spawn(async move {
        let _ = signal::ctrl_c().await;
        info!("Ctrl-C received — shutting down after current frame...");
        shutdown_ctrl_c.store(true, std::sync::atomic::Ordering::SeqCst);
    });

    loop {
        if shutdown.load(std::sync::atomic::Ordering::SeqCst) {
            break;
        }

        match run_device_session(&color_source, &shutdown).await {
            Ok(()) => {
                // Normal exit (shutdown requested).
                break;
            }
            Err(e) => {
                tracing::warn!(
                    "Device session ended: {}. Retrying in {}s...",
                    e,
                    RECONNECT_DELAY_SECS
                );
                // Drop session resources before waiting.
                tokio::time::sleep(std::time::Duration::from_secs(RECONNECT_DELAY_SECS)).await;
            }
        }
    }

    info!("Goodbye.");
    Ok(())
}

/// Connect to the device, stream until an error or shutdown is requested.
///
/// Returns `Ok(())` on clean shutdown, `Err` on device disconnect/error so the
/// caller can retry.
async fn run_device_session(
    color_source: &pw::ColorSource,
    shutdown: &std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> Result<()> {
    let mut kinect = usb::KinectDevice::connect().await?;
    info!("Connected to Kinect V2");

    // Read factory calibration.
    match kinect.read_calibration().await {
        Ok(cal) => info!(
            "Calibration: depth fx={:.1} color f={:.1}",
            cal.depth.fx, cal.color.f
        ),
        Err(e) => tracing::warn!("Could not read calibration: {}", e),
    }

    let mut state = SessionState::Standby;
    let mut color_loop: Option<usb::ColorLoop> = None;
    let mut frames_completed: u64 = 0;

    if color_source.has_active_clients() {
        color_loop = Some(start_streaming(&mut kinect).await?);
        state = SessionState::Active;
        info!("Client demand detected at startup: streaming active");
    } else {
        info!("No active PipeWire clients at startup: entering standby until demand appears");
    }

    info!("Running - Ctrl-C to stop");
    let mut control_tick = tokio::time::interval(Duration::from_millis(CONTROL_TICK_MS));
    control_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        if shutdown.load(std::sync::atomic::Ordering::SeqCst) {
            break;
        }

        let mut action = SessionAction::None;

        if let Some(color_rx) = color_loop.as_mut() {
            tokio::select! {
                _ = control_tick.tick() => {
                    let now = Instant::now();
                    let clients_active = color_source.has_active_clients();
                    let (next, next_action) = next_state(
                        state,
                        clients_active,
                        now,
                        Duration::from_secs(IDLE_STANDBY_SECS),
                    );
                    state = next;
                    action = next_action;
                }
                maybe_jpeg = color_rx.recv() => {
                    match maybe_jpeg {
                        Some(jpeg) => {
                            frames_completed += 1;
                            tracing::debug!("Frame {} - {} bytes", frames_completed, jpeg.len());

                            if frames_completed == 1 {
                                if let Err(e) = std::fs::write("/tmp/kinect2_first_frame.jpeg", &jpeg) {
                                    tracing::error!("Failed to save test frame: {}", e);
                                } else {
                                    tracing::info!("Saved test frame to /tmp/kinect2_first_frame.jpeg");
                                }
                            }

                            // Non-blocking: drop if PW is behind.
                            let _ = color_source.frame_tx.try_send(jpeg);
                        }
                        None => {
                            anyhow::bail!("Color frame channel closed (device disconnected)");
                        }
                    }
                }
            }
        } else {
            control_tick.tick().await;
            let now = Instant::now();
            let clients_active = color_source.has_active_clients();
            let (next, next_action) = next_state(
                state,
                clients_active,
                now,
                Duration::from_secs(IDLE_STANDBY_SECS),
            );
            state = next;
            action = next_action;
        }

        match action {
            SessionAction::None => {}
            SessionAction::EnterIdlePending => {
                info!(
                    "No active clients detected: starting {}s standby timer",
                    IDLE_STANDBY_SECS
                );
            }
            SessionAction::CancelIdle => {
                info!("Client activity resumed before idle timeout: staying active");
            }
            SessionAction::EnterStandby => {
                info!(
                    "No active clients for {}s: entering standby and stopping Kinect streams",
                    IDLE_STANDBY_SECS
                );
                stop_streaming(&mut kinect, &mut color_loop).await;
            }
            SessionAction::Wake => {
                info!("Client activity detected: waking Kinect streams");
                color_loop = Some(start_streaming(&mut kinect).await?);
            }
        }
    }

    info!("Session complete: {} JPEG frames.", frames_completed);

    stop_streaming(&mut kinect, &mut color_loop).await;
    info!("Streams stopped");

    Ok(())
}

async fn start_streaming(kinect: &mut usb::KinectDevice) -> Result<usb::ColorLoop> {
    kinect.set_video_transfer_function_state(true).await?;
    info!("USB video transfer function enabled");

    if let Err(e) = kinect.set_status_led(true).await {
        tracing::warn!("Could not enable status LED: {}", e);
    }

    let _ = kinect.stop_color().await;
    let _ = kinect.stop_depth().await;

    kinect.start_color().await?;
    info!("Color stream started");
    kinect.set_ir_interface_enabled(true).await?;
    info!("IR interface alt setting enabled (alt=1)");
    kinect.start_depth().await?;
    info!("Depth stream started");

    kinect.start_color_loop()
}

async fn stop_streaming(
    kinect: &mut usb::KinectDevice,
    color_loop: &mut Option<usb::ColorLoop>,
) {
    if let Some(mut loop_handle) = color_loop.take() {
        loop_handle.stop();
    }

    let _ = kinect.stop_color().await;
    let _ = kinect.stop_depth().await;
    let _ = kinect.set_status_led(false).await;
    let _ = kinect.set_ir_interface_enabled(false).await;
    let _ = kinect.set_video_transfer_function_state(false).await;
}

#[cfg(test)]
mod tests {
    use super::{SessionAction, SessionState, next_state};
    use std::time::{Duration, Instant};

    #[test]
    fn idle_debounce_waits_full_timeout() {
        let now = Instant::now();
        let (state, action) =
            next_state(SessionState::Active, false, now, Duration::from_secs(10));
        assert!(matches!(state, SessionState::IdlePending { .. }));
        assert_eq!(action, SessionAction::EnterIdlePending);

        let (state, action) = next_state(
            state,
            false,
            now + Duration::from_secs(9),
            Duration::from_secs(10),
        );
        assert!(matches!(state, SessionState::IdlePending { .. }));
        assert_eq!(action, SessionAction::None);

        let (state, action) = next_state(
            state,
            false,
            now + Duration::from_secs(10),
            Duration::from_secs(10),
        );
        assert!(matches!(state, SessionState::Standby));
        assert_eq!(action, SessionAction::EnterStandby);
    }

    #[test]
    fn wake_and_cancel_idle_transitions() {
        let now = Instant::now();

        let (state, action) =
            next_state(SessionState::Standby, true, now, Duration::from_secs(10));
        assert!(matches!(state, SessionState::Active));
        assert_eq!(action, SessionAction::Wake);

        let (state, action) = next_state(
            SessionState::IdlePending { since: now },
            true,
            now + Duration::from_secs(1),
            Duration::from_secs(10),
        );
        assert!(matches!(state, SessionState::Active));
        assert_eq!(action, SessionAction::CancelIdle);
    }
}
