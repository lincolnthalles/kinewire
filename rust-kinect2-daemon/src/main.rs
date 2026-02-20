use anyhow::Result;
use tokio::signal;
use tracing::info;

pub mod calibration;
pub mod parser;
pub mod protocol;
pub mod pw;
pub mod usb;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::from_default_env()
                .add_directive("rust_kinect2_daemon=info".parse()?),
        )
        .init();

    info!("Kinect V2 Daemon Starting...");

    let mut kinect = match usb::KinectDevice::connect().await {
        Ok(d) => d,
        Err(e) => {
            tracing::error!("Could not connect to Kinect V2: {}", e);
            return Ok(());
        }
    };

    // Reset any residual streaming state from previous runs.
    let _ = kinect.stop_color().await;
    let _ = kinect.stop_depth().await;

    // Read factory calibration before streaming.
    match kinect.read_calibration().await {
        Ok(cal) => {
            let json = serde_json::to_string_pretty(&cal)?;
            info!("Calibration:\n{}", json);
        }
        Err(e) => tracing::warn!("Could not read calibration: {}", e),
    }

    // Start the PipeWire color source node.
    let color_source = pw::ColorSource::start("kinect2-color")?;
    info!("PipeWire color node 'kinect2-color' started");

    // Start device streams.
    kinect.start_color().await?;
    info!("Color stream started");
    kinect.start_depth().await?;
    info!("Depth stream started");

    // Spin up async color bulk-read loop.
    let mut color_rx = kinect.start_color_loop()?;
    let mut color_parser = parser::color::ColorParser::new();

    info!("Running — press Ctrl-C to stop");

    loop {
        tokio::select! {
            // Receive the next raw USB bulk packet.
            Some(pkt) = color_rx.recv() => {
                if let Some(jpeg) = color_parser.push(&pkt) {
                    tracing::debug!(
                        "Color JPEG frame {} — {} bytes",
                        color_parser.frames_completed,
                        jpeg.len(),
                    );
                    // Non-blocking: drop frame if the PW thread is behind.
                    let _ = color_source.frame_tx.try_send(jpeg);
                }
            }
            // Graceful shutdown on SIGINT / Ctrl-C.
            _ = signal::ctrl_c() => {
                info!("Shutting down...");
                break;
            }
        }
    }

    info!(
        "Captured {} JPEG frames ({} dropped).",
        color_parser.frames_completed,
        color_parser.frames_dropped,
    );

    kinect.stop_color().await?;
    kinect.stop_depth().await?;
    info!("Streams stopped. Goodbye.");

    Ok(())
}
