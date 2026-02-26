//! USB streaming management.
//!
//! start/stop streams and forward frames to PipeWire.

use crate::{pipewire, usb};
use anyhow::Result;

#[derive(Default)]
pub struct FrameForwarder {
    frames_completed: u64,
}

impl FrameForwarder {
    pub fn process_color_frame(&mut self, jpeg: Vec<u8>, color_source: &pipewire::ColorSource) {
        self.frames_completed += 1;
        tracing::debug!("Frame {} - {} bytes", self.frames_completed, jpeg.len());

        // Non-blocking: drop if PipeWire is behind to keep fresh frames flowing.
        color_source.frame_tx.try_send(jpeg).ok();
    }

    pub fn frames_completed(&self) -> u64 {
        self.frames_completed
    }
}

pub async fn start_streaming(kinect: &mut usb::KinectDevice) -> Result<usb::ColorLoop> {
    kinect.set_video_transfer_function_state(true).await?;
    tracing::info!("USB video transfer function enabled");

    if let Err(e) = kinect.set_status_led(true).await {
        tracing::warn!("Could not enable status LED: {}", e);
    }

    kinect.stop_color().await.ok();
    kinect.stop_depth().await.ok();

    kinect.start_color().await?;
    tracing::info!("Color stream started");
    kinect.set_ir_interface_enabled(true).await?;
    tracing::info!("IR interface alt setting enabled (alt=1)");
    kinect.start_depth().await?;
    tracing::info!("Depth stream started");

    kinect.start_color_loop()
}

pub async fn stop_streaming(
    kinect: &mut usb::KinectDevice,
    color_loop: &mut Option<usb::ColorLoop>,
) {
    if let Some(mut loop_handle) = color_loop.take() {
        loop_handle.stop();
    }

    kinect.stop_color().await.ok();
    kinect.stop_depth().await.ok();
    kinect.set_status_led(false).await.ok();
    kinect.set_ir_interface_enabled(false).await.ok();
    kinect.set_video_transfer_function_state(false).await.ok();
}
