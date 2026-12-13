//! Color stream lifecycle.
//!
//! [`ColorStream`] owns a connected color device and its frame loop, and hides
//! the ordered start/stop sequence behind a small interface. Callers connect
//! devices through [`open_color_session`] and then only start, receive, and
//! stop the stream.

use crate::calibration::Calibration;
use crate::usb::{ColorLoop, KinectDevice};
use anyhow::{Context, Result};
use std::future::Future;

/// Device operations a color stream needs to start and stop streaming.
///
/// The production adapter wraps `KinectDevice`; tests use an in-memory fake
/// that records call order and injects failures.
pub trait ColorDevice: Send {
    fn set_video_transfer_function_state(
        &mut self,
        enabled: bool,
    ) -> impl Future<Output = Result<()>> + Send;
    fn set_status_led(&mut self, enabled: bool) -> impl Future<Output = Result<()>> + Send;
    fn stop_color(&mut self) -> impl Future<Output = Result<()>> + Send;
    fn stop_depth(&mut self) -> impl Future<Output = Result<()>> + Send;
    fn start_color(&mut self) -> impl Future<Output = Result<()>> + Send;
    fn set_ir_interface_enabled(
        &mut self,
        enabled: bool,
    ) -> impl Future<Output = Result<()>> + Send;
    fn start_depth(&mut self) -> impl Future<Output = Result<()>> + Send;
    fn start_color_loop(&self) -> Result<ColorLoop>;
    fn read_calibration(&mut self) -> impl Future<Output = Result<Calibration>> + Send;
}

/// Opens color devices for [`open_color_session`].
///
/// The production factory connects the real Kinect; tests use a fake factory.
pub trait ColorDeviceFactory: Send + Sync {
    type Device: ColorDevice;

    fn connect(&self) -> impl Future<Output = Result<Self::Device>> + Send;
}

/// A running color stream over a connected device.
///
/// Start runs the device bring-up sequence; stop attempts every teardown step
/// and returns the first failure. The `stop` future must not be cancelled once
/// started, because the frame loop handle is taken before teardown begins.
/// Dropping without stopping aborts the frame loop, but USB teardown cannot
/// run in `Drop`, so it is logged as skipped.
pub struct ColorStream<D: ColorDevice> {
    device: D,
    color_loop: Option<ColorLoop>,
}

impl<D: ColorDevice> ColorStream<D> {
    pub async fn start(mut device: D) -> Result<Self> {
        let mut started = Started::default();
        match Self::start_steps(&mut device, &mut started).await {
            Ok(color_loop) => Ok(Self {
                device,
                color_loop: Some(color_loop),
            }),
            Err(error) => {
                rollback(&mut device, started).await;
                Err(error)
            }
        }
    }

    async fn start_steps(device: &mut D, started: &mut Started) -> Result<ColorLoop> {
        device
            .set_video_transfer_function_state(true)
            .await
            .context("Failed to enable video transfer function")?;
        started.transfer_enabled = true;
        tracing::info!("USB video transfer function enabled");

        if let Err(error) = device.set_status_led(true).await {
            tracing::warn!("Could not enable status LED: {error}");
        }

        device.stop_color().await.ok();
        device.stop_depth().await.ok();

        device
            .start_color()
            .await
            .context("Failed to start color stream")?;
        started.color_started = true;
        tracing::info!("Color stream started");

        device
            .set_ir_interface_enabled(true)
            .await
            .context("Failed to enable IR interface")?;
        started.ir_enabled = true;
        tracing::info!("IR interface alt setting enabled (alt=1)");

        device
            .start_depth()
            .await
            .context("Failed to start depth stream")?;
        started.depth_started = true;
        tracing::info!("Depth stream started");

        device
            .start_color_loop()
            .context("Failed to start color frame loop")
    }

    pub async fn recv(&mut self) -> Option<Vec<u8>> {
        match self.color_loop.as_mut() {
            Some(color_loop) => color_loop.recv().await,
            None => None,
        }
    }

    pub async fn stop(mut self) -> Result<()> {
        if let Some(mut color_loop) = self.color_loop.take() {
            color_loop.stop();
        }

        let mut first_error: Option<anyhow::Error> = None;
        note_error(
            &mut first_error,
            self.device
                .stop_color()
                .await
                .context("Failed to stop color stream"),
        );
        note_error(
            &mut first_error,
            self.device
                .stop_depth()
                .await
                .context("Failed to stop depth stream"),
        );
        note_error(
            &mut first_error,
            self.device
                .set_status_led(false)
                .await
                .context("Failed to disable status LED"),
        );
        note_error(
            &mut first_error,
            self.device
                .set_ir_interface_enabled(false)
                .await
                .context("Failed to disable IR interface"),
        );
        note_error(
            &mut first_error,
            self.device
                .set_video_transfer_function_state(false)
                .await
                .context("Failed to disable video transfer function"),
        );

        match first_error {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }
}

impl<D: ColorDevice> Drop for ColorStream<D> {
    fn drop(&mut self) {
        if let Some(color_loop) = self.color_loop.as_mut() {
            tracing::warn!(
                "Color stream dropped without stop: aborting capture task; USB teardown skipped…"
            );
            color_loop.stop();
        }
    }
}

#[derive(Default)]
struct Started {
    transfer_enabled: bool,
    color_started: bool,
    ir_enabled: bool,
    depth_started: bool,
}

async fn rollback<D: ColorDevice>(device: &mut D, started: Started) {
    if started.depth_started
        && let Err(error) = device.stop_depth().await
    {
        tracing::warn!("Rollback stop depth failed: {error}");
    }
    if started.ir_enabled
        && let Err(error) = device.set_ir_interface_enabled(false).await
    {
        tracing::warn!("Rollback disable IR interface failed: {error}");
    }
    if started.color_started
        && let Err(error) = device.stop_color().await
    {
        tracing::warn!("Rollback stop color failed: {error}");
    }
    if let Err(error) = device.set_status_led(false).await {
        tracing::warn!("Rollback disable status LED failed: {error}");
    }
    if started.transfer_enabled
        && let Err(error) = device.set_video_transfer_function_state(false).await
    {
        tracing::warn!("Rollback disable video transfer function failed: {error}");
    }
}

fn note_error(first_error: &mut Option<anyhow::Error>, result: Result<()>) {
    if let Err(error) = result {
        match first_error {
            None => *first_error = Some(error),
            Some(_) => tracing::warn!("Additional color stream stop error: {error}"),
        }
    }
}

/// Connect a device, read its calibration, and start its color stream.
///
/// Calibration failures are logged and do not prevent startup. A failed start
/// rolls back the completed steps inside [`ColorStream::start`].
pub async fn open_color_session<F: ColorDeviceFactory>(
    factory: &F,
) -> Result<ColorStream<F::Device>> {
    let mut device = factory
        .connect()
        .await
        .context("Failed to connect to Kinect V2")?;
    tracing::info!("Connected to Kinect V2");

    match device.read_calibration().await {
        Ok(calibration) => tracing::info!(
            "Calibration: depth fx={:.1} color f={:.1}",
            calibration.depth.fx,
            calibration.color.f
        ),
        Err(error) => tracing::warn!("Could not read calibration: {error}"),
    }

    ColorStream::start(device).await
}

/// Factory that connects the real Kinect V2 over USB.
pub struct KinectDeviceFactory;

impl ColorDeviceFactory for KinectDeviceFactory {
    type Device = KinectDevice;

    async fn connect(&self) -> Result<KinectDevice> {
        KinectDevice::connect().await
    }
}

impl ColorDevice for KinectDevice {
    async fn set_video_transfer_function_state(&mut self, enabled: bool) -> Result<()> {
        KinectDevice::set_video_transfer_function_state(self, enabled).await
    }

    async fn set_status_led(&mut self, enabled: bool) -> Result<()> {
        KinectDevice::set_status_led(self, enabled).await
    }

    async fn stop_color(&mut self) -> Result<()> {
        KinectDevice::stop_color(self).await
    }

    async fn stop_depth(&mut self) -> Result<()> {
        KinectDevice::stop_depth(self).await
    }

    async fn start_color(&mut self) -> Result<()> {
        KinectDevice::start_color(self).await
    }

    async fn set_ir_interface_enabled(&mut self, enabled: bool) -> Result<()> {
        KinectDevice::set_ir_interface_enabled(self, enabled).await
    }

    async fn start_depth(&mut self) -> Result<()> {
        KinectDevice::start_depth(self).await
    }

    fn start_color_loop(&self) -> Result<ColorLoop> {
        KinectDevice::start_color_loop(self)
    }

    async fn read_calibration(&mut self) -> Result<Calibration> {
        KinectDevice::read_calibration(self).await
    }
}

#[cfg(test)]
mod tests;
