use anyhow::Result;

pub mod calibration;
pub mod protocol;
pub mod usb;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::from_default_env()
                .add_directive("rust_kinect2_daemon=debug".parse()?),
        )
        .init();

    tracing::info!("Kinect V2 Daemon Starting...");

    let mut kinect = match usb::KinectDevice::connect().await {
        Ok(d) => d,
        Err(e) => {
            tracing::error!("Could not connect to Kinect V2: {}", e);
            if let Ok(devs) = nusb::list_devices().await {
                for dev in devs {
                    tracing::info!("  {:04x}:{:04x}", dev.vendor_id(), dev.product_id());
                }
            }
            return Ok(());
        }
    };

    // Read calibration parameters before starting streams.
    match kinect.read_calibration().await {
        Ok(cal) => {
            let json = serde_json::to_string_pretty(&cal)?;
            tracing::info!("Calibration:\n{}", json);
        }
        Err(e) => tracing::warn!("Could not read calibration: {}", e),
    }

    // Start device streams.
    kinect.start_color().await?;
    tracing::info!("Color stream started");

    kinect.start_depth().await?;
    tracing::info!("Depth stream started");

    // Spin up async color frame loop with a bounded queue.
    let mut color_rx = kinect.start_color_loop()?;

    // Read a handful of color frames to validate the loop, then stop.
    let mut frame_count = 0_usize;
    while let Some(frame) = color_rx.recv().await {
        frame_count += 1;
        tracing::info!("Color frame {} — {} bytes", frame_count, frame.len());
        if frame_count >= 5 {
            break;
        }
    }

    tracing::info!("Got {} frames. Stopping streams.", frame_count);
    kinect.stop_color().await?;
    kinect.stop_depth().await?;

    Ok(())
}
