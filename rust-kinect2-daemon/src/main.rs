use anyhow::Result;
use tokio::signal;
use tracing::info;

pub mod calibration;
pub mod parser;
pub mod protocol;
pub mod pw;
pub mod usb;

/// How long to wait before retrying after a disconnect (seconds).
const RECONNECT_DELAY_SECS: u64 = 3;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
                tracing_subscriber::EnvFilter::new("rust_kinect2_daemon=info")
            }),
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

    kinect.set_video_transfer_function_state(true).await?;
    info!("USB video transfer function enabled");
    if let Err(e) = kinect.set_status_led(true).await {
        tracing::warn!("Could not enable status LED: {}", e);
    }

    // Reset any residual streaming state from previous runs.
    let _ = kinect.stop_color().await;
    let _ = kinect.stop_depth().await;

    // Read factory calibration.
    match kinect.read_calibration().await {
        Ok(cal) => info!(
            "Calibration: depth fx={:.1} color f={:.1}",
            cal.depth.fx, cal.color.f
        ),
        Err(e) => tracing::warn!("Could not read calibration: {}", e),
    }

    // Start device streams.
    kinect.start_color().await?;
    info!("Color stream started");
    kinect.set_ir_interface_enabled(true).await?;
    info!("IR interface alt setting enabled (alt=1)");
    kinect.start_depth().await?;
    info!("Depth stream started");

    let mut color_rx = kinect.start_color_loop()?;
    let mut color_parser = parser::color::ColorParser::new();
    info!("Running — Ctrl-C to stop");

    loop {
        if shutdown.load(std::sync::atomic::Ordering::SeqCst) {
            break;
        }

        // Poll with a short timeout so we can check the shutdown flag regularly.
        match tokio::time::timeout(std::time::Duration::from_millis(100), color_rx.recv()).await
        {
            Ok(Some(pkt)) => {
                if let Some(jpeg) = color_parser.push(&pkt) {
                    tracing::debug!(
                        "Frame {} — {} bytes",
                        color_parser.frames_completed,
                        jpeg.len()
                    );

                    if color_parser.frames_completed == 1 {
                        if let Err(e) = std::fs::write("/tmp/kinect2_first_frame.jpeg", &jpeg) {
                            tracing::error!("Failed to save test frame: {}", e);
                        } else {
                            tracing::info!("Saved test frame to /tmp/kinect2_first_frame.jpeg");
                        }
                    }

                    // Non-blocking: drop if PW is behind.
                    let _ = color_source.frame_tx.try_send(jpeg);
                }
            }
            Ok(None) => {
                // Channel closed — camera disconnected.
                anyhow::bail!("Color frame channel closed (device disconnected)");
            }
            Err(_timeout) => {
                // No packet in 100 ms — loop to check shutdown flag.
            }
        }
    }

    info!(
        "Session complete: {} JPEG frames, {} dropped.",
        color_parser.frames_completed, color_parser.frames_dropped,
    );

    let _ = kinect.stop_color().await;
    let _ = kinect.stop_depth().await;
    let _ = kinect.set_status_led(false).await;
    let _ = kinect.set_ir_interface_enabled(false).await;
    let _ = kinect.set_video_transfer_function_state(false).await;
    info!("Streams stopped");

    Ok(())
}
