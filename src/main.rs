use anyhow::{Context, Result};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tokio::signal;
use tracing::info;

pub mod calibration;
pub mod parser;
pub mod protocol;
pub mod pw;
pub mod usb;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const GIT_HASH: &str = match option_env!("GIT_HASH") {
    Some(h) => h,
    None => "unknown",
};

fn print_version() {
    println!("kinewire {} ({})", VERSION, GIT_HASH);
}

const CAPTURE_TIMEOUT_SECS: u64 = 10;

enum CliMode {
    Version,
    Capture {
        destination: PathBuf,
        overwrite: bool,
    },
    Daemon,
}

fn parse_cli_mode() -> Result<CliMode> {
    parse_cli_mode_from(std::env::args_os().skip(1).collect())
}

fn parse_cli_mode_from(args: Vec<OsString>) -> Result<CliMode> {
    let raw_args = args.clone();
    let mut args = pico_args::Arguments::from_vec(args);
    let show_version = args.contains(["-v", "--version"]);

    if show_version {
        return Ok(CliMode::Version);
    }

    let parsed_capture_path = args
        .opt_value_from_os_str("--capture", |s| {
            Ok::<PathBuf, std::convert::Infallible>(PathBuf::from(s))
        })
        .context("Failed to parse --capture value")?;
    let capture_path = parsed_capture_path.or_else(|| capture_path_from_raw(&raw_args));
    let overwrite = args.contains("--overwrite");

    if let Some(destination) = capture_path {
        return Ok(CliMode::Capture {
            destination,
            overwrite,
        });
    }

    Ok(CliMode::Daemon)
}

fn capture_path_from_raw(args: &[OsString]) -> Option<PathBuf> {
    for (index, arg) in args.iter().enumerate() {
        let arg_text = arg.to_string_lossy();
        if let Some(value) = arg_text.strip_prefix("--capture=") {
            return Some(PathBuf::from(value));
        }
        if arg_text == "--capture"
            && let Some(next) = args.get(index + 1)
        {
            return Some(PathBuf::from(next));
        }
    }
    None
}

fn validate_capture_destination(destination: &Path, overwrite: bool) -> Result<()> {
    if destination.exists() && !overwrite {
        anyhow::bail!(
            "Destination '{}' already exists; pass --overwrite to replace it",
            destination.display()
        );
    }
    Ok(())
}

/// How long to wait before retrying after a disconnect (seconds).
const RECONNECT_DELAY_SECS: u64 = 3;
const IDLE_STANDBY_SECS: u64 = 4;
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
    match parse_cli_mode()? {
        CliMode::Version => {
            print_version();
            std::process::exit(0);
        }
        CliMode::Capture {
            destination,
            overwrite,
        } => {
            if let Err(e) = run_capture_mode(&destination, overwrite).await {
                eprintln!("{}", e);
                std::process::exit(1);
            }
            std::process::exit(0);
        }
        CliMode::Daemon => {}
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("kinewire=info")),
        )
        .init();

    info!("Kinewire Starting…");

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
        info!("Ctrl-C received — shutting down after current frame…");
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
                    "Device session ended: {}. Retrying in {}s…",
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

async fn run_capture_mode(destination: &Path, overwrite: bool) -> Result<()> {
    validate_capture_destination(destination, overwrite)?;

    let mut kinect = usb::KinectDevice::connect().await?;
    let mut color_loop: Option<usb::ColorLoop> = None;

    let capture_result: Result<()> = async {
        color_loop = Some(start_streaming(&mut kinect).await?);
        let color_rx = color_loop
            .as_mut()
            .context("Color stream failed to initialize")?;
        let jpeg =
            tokio::time::timeout(Duration::from_secs(CAPTURE_TIMEOUT_SECS), color_rx.recv())
                .await
                .context("Timed out waiting for a valid frame")?
                .context("Color frame channel closed before capture completed")?;

        std::fs::write(destination, &jpeg)
            .with_context(|| format!("Failed to write frame to {}", destination.display()))?;

        println!("Frame saved to {}", destination.display());
        Ok(())
    }
    .await;

    stop_streaming(&mut kinect, &mut color_loop).await;
    capture_result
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
                    action = handle_tick(&mut state, color_source);
                }
                maybe_jpeg = color_rx.recv() => {
                    match maybe_jpeg {
                        Some(jpeg) => process_color_frame(jpeg, &mut frames_completed, color_source),
                        None => anyhow::bail!("Color frame channel closed (device disconnected)"),
                    }
                }
            }
        } else {
            control_tick.tick().await;
            action = handle_tick(&mut state, color_source);
        }

        execute_session_action(action, &mut kinect, &mut color_loop, color_source).await?;
    }

    info!("Session complete: {} JPEG frames.", frames_completed);

    stop_streaming(&mut kinect, &mut color_loop).await;
    info!("Streams stopped");

    Ok(())
}

fn handle_tick(state: &mut SessionState, color_source: &pw::ColorSource) -> SessionAction {
    let now = Instant::now();
    let clients_active = color_source.has_active_clients();
    let (next, next_action) = next_state(
        *state,
        clients_active,
        now,
        Duration::from_secs(IDLE_STANDBY_SECS),
    );
    *state = next;
    next_action
}

fn process_color_frame(
    jpeg: Vec<u8>,
    frames_completed: &mut u64,
    color_source: &pw::ColorSource,
) {
    *frames_completed += 1;
    tracing::debug!("Frame {} - {} bytes", frames_completed, jpeg.len());

    // Non-blocking: drop if PW is behind.
    let _ = color_source.frame_tx.try_send(jpeg);
}

async fn execute_session_action(
    action: SessionAction,
    kinect: &mut usb::KinectDevice,
    color_loop: &mut Option<usb::ColorLoop>,
    color_source: &pw::ColorSource,
) -> Result<()> {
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
            color_source.clear_frame_buffer();
            stop_streaming(kinect, color_loop).await;
        }
        SessionAction::Wake => {
            info!("Client activity detected: waking Kinect streams");
            *color_loop = Some(start_streaming(kinect).await?);
        }
    }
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
mod main_tests;

#[cfg(test)]
mod pw_tests;
