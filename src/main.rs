use anyhow::Result;
use tokio::signal;
use tracing::info;

pub mod calibration;
pub mod cli;
pub mod color_stream;
pub mod frame_delivery;
pub mod parser;
pub mod pipewire;
pub mod protocol;
pub mod session;
pub mod usb;

#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;

#[tokio::main]
async fn main() -> Result<()> {
    cli::init().await?;

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("kinewire=info")),
        )
        .init();

    info!("Kinewire Starting…");

    // Start the PipeWire color source — which exposes a Video/Source node
    // directly, removing the need for v4l2loopback or FFmpeg transcoding.
    let color_source = pipewire::ColorSource::start("Kinect V2 Color")?;
    info!("PipeWire 'Kinect V2 Color' node ready (raw BGRx 1920×1080)");

    // Use a cancellation flag shared between the reconnect loop and the
    // SIGINT handler.
    let shutdown = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let shutdown_ctrl_c = shutdown.clone();

    // Spawn a task that sets the flag and sends a signal when Ctrl-C fires.
    tokio::spawn(async move {
        signal::ctrl_c().await.ok();
        info!("Ctrl-C received — shutting down after current frame…");
        shutdown_ctrl_c.store(true, std::sync::atomic::Ordering::SeqCst);
    });

    let factory = color_stream::KinectDeviceFactory;
    session::run_daemon(
        &color_source,
        &shutdown,
        session::SessionConfig::default(),
        &factory,
    )
    .await?;

    info!("Kinewire Stopped.");
    Ok(())
}
