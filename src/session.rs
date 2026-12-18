//! Session lifecycle management, including state machine and main session loop.

use crate::color_stream::{ColorDevice, ColorDeviceFactory, ColorStream, open_color_session};
use anyhow::{Result, bail};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Frame provider the session lifecycle drives.
///
/// The production adapter wraps the PipeWire color source; tests use an
/// in-memory fake that records call order.
pub trait FrameProvider {
    /// Whether any PipeWire client is actively consuming frames.
    fn has_active_clients(&self) -> bool;

    /// Discard queued frames and reset retained presentation state, recording
    /// a clear point at the current time. When this returns, no frame queued
    /// before the call remains deliverable; a frame already being presented by
    /// the consumer may finish. The presenter applies the reset before its
    /// next presentation, and the inactivity window restarts at the clear time.
    fn clear_frame_buffer(&self);

    /// Offer a completed JPEG frame. Non-blocking; when the consumer is
    /// behind, implementations keep the newest frame and discard older ones.
    fn publish_frame(&self, jpeg: Vec<u8>);
}

#[derive(Debug, Clone, Copy)]
enum SessionState {
    Standby,
    Active,
    IdlePending { since: Instant },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SessionEnd {
    Standby,
    Shutdown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TickOutcome {
    Continue,
    Wake,
    EnterStandby,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FailureOutcome {
    Shutdown,
    Reconnect(Duration),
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

/// Sole owner of session event interpretation and exit sequencing.
///
/// Both daemon loops keep their ADR-0002 shape (one polling client demand
/// in standby, one owning a connected color session), but every tick,
/// failure, and exit decision is made here so the loops only drive timers,
/// frame receipt, and sleeps.
pub(crate) struct SessionLifecycle {
    state: SessionState,
    idle_timeout: Duration,
    reconnect_delay: Duration,
}

impl SessionLifecycle {
    pub(crate) fn new(config: SessionConfig) -> Self {
        Self {
            state: SessionState::Standby,
            idle_timeout: config.idle_timeout,
            reconnect_delay: config.reconnect_delay,
        }
    }

    pub(crate) fn in_standby(&self) -> bool {
        matches!(self.state, SessionState::Standby)
    }

    pub(crate) fn tick(&mut self, clients_active: bool, now: Instant) -> TickOutcome {
        match self.state {
            SessionState::Standby => {
                if clients_active {
                    self.state = SessionState::Active;
                    tracing::info!("Client activity detected: waking Kinect streams");
                    TickOutcome::Wake
                } else {
                    TickOutcome::Continue
                }
            }
            SessionState::Active => {
                if clients_active {
                    TickOutcome::Continue
                } else {
                    self.state = SessionState::IdlePending { since: now };
                    tracing::info!(
                        "No active clients detected: starting {}s standby timer",
                        self.idle_timeout.as_secs()
                    );
                    TickOutcome::Continue
                }
            }
            SessionState::IdlePending { since } => {
                if clients_active {
                    self.state = SessionState::Active;
                    tracing::info!(
                        "Client activity resumed before idle timeout: staying active"
                    );
                    TickOutcome::Continue
                } else if now.duration_since(since) >= self.idle_timeout {
                    self.state = SessionState::Standby;
                    TickOutcome::EnterStandby
                } else {
                    TickOutcome::Continue
                }
            }
        }
    }

    async fn stop_stream<D: ColorDevice>(stream: ColorStream<D>, failure_context: &str) {
        match stream.stop().await {
            Ok(()) => tracing::info!("Streams stopped"),
            Err(error) => {
                tracing::warn!("Failed to stop color stream {failure_context}: {error}")
            }
        }
    }

    pub(crate) async fn finish_standby<D: ColorDevice, P: FrameProvider>(
        &mut self,
        stream: ColorStream<D>,
        provider: &P,
        frames_completed: u64,
    ) -> SessionEnd {
        tracing::info!(
            "No active clients for {}s: entering standby and stopping Kinect streams",
            self.idle_timeout.as_secs()
        );
        tracing::info!("Session complete: {} JPEG frames.", frames_completed);
        provider.clear_frame_buffer();
        Self::stop_stream(stream, "on standby").await;
        self.state = SessionState::Standby;
        SessionEnd::Standby
    }

    pub(crate) async fn finish_shutdown<D: ColorDevice>(
        &self,
        stream: ColorStream<D>,
        frames_completed: u64,
    ) -> SessionEnd {
        tracing::info!("Session complete: {} JPEG frames.", frames_completed);
        Self::stop_stream(stream, "during shutdown").await;
        SessionEnd::Shutdown
    }

    pub(crate) async fn finish_disconnect<D: ColorDevice, P: FrameProvider>(
        &self,
        stream: ColorStream<D>,
        provider: &P,
        frames_completed: u64,
        shutdown: &AtomicBool,
    ) -> Result<SessionEnd> {
        tracing::info!("Session complete: {} JPEG frames.", frames_completed);
        provider.clear_frame_buffer();
        Self::stop_stream(stream, "after disconnect").await;
        if shutdown.load(Ordering::SeqCst) {
            return Ok(SessionEnd::Shutdown);
        }
        bail!("Color frame channel closed (device disconnected)");
    }

    pub(crate) fn failure(
        &mut self,
        error: &anyhow::Error,
        shutdown: &AtomicBool,
    ) -> FailureOutcome {
        if shutdown.load(Ordering::SeqCst) {
            tracing::warn!("Device session ended: {error}");
            return FailureOutcome::Shutdown;
        }
        tracing::warn!(
            "Device session ended: {error}. Retrying in {}s…",
            self.reconnect_delay.as_secs()
        );
        self.state = SessionState::Standby;
        FailureOutcome::Reconnect(self.reconnect_delay)
    }
}

#[derive(Default)]
pub(crate) struct FrameForwarder {
    frames_completed: u64,
}

impl FrameForwarder {
    pub(crate) fn process_color_frame<P: FrameProvider>(
        &mut self,
        jpeg: Vec<u8>,
        provider: &P,
    ) {
        self.frames_completed += 1;
        tracing::debug!("Frame {} - {} bytes", self.frames_completed, jpeg.len());

        provider.publish_frame(jpeg);
    }

    pub(crate) fn frames_completed(&self) -> u64 {
        self.frames_completed
    }
}

pub async fn run_daemon<F: ColorDeviceFactory, P: FrameProvider>(
    provider: &P,
    shutdown: &Arc<AtomicBool>,
    config: SessionConfig,
    factory: &F,
) -> Result<()> {
    // The startup instrumentation hook is intentionally emitted at this
    // boundary so the startup span remains consistent with previous logs.
    if !provider.has_active_clients() {
        tracing::info!(
            "No active PipeWire clients at startup: entering standby until demand appears"
        );
    }
    let mut lifecycle = SessionLifecycle::new(config);
    let mut control_tick = tokio::time::interval(config.control_tick);
    control_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        if shutdown.load(Ordering::SeqCst) {
            break;
        }

        if lifecycle.in_standby() {
            control_tick.tick().await;
            lifecycle.tick(provider.has_active_clients(), Instant::now());
            continue;
        }

        match run_color_session(
            &mut lifecycle,
            provider,
            shutdown,
            config.control_tick,
            factory,
        )
        .await
        {
            Ok(SessionEnd::Standby) => {}
            Ok(SessionEnd::Shutdown) => break,
            Err(error) => match lifecycle.failure(&error, shutdown) {
                FailureOutcome::Shutdown => break,
                FailureOutcome::Reconnect(delay) => {
                    tokio::select! {
                        () = tokio::time::sleep(delay) => {}
                        () = wait_for_shutdown(shutdown, config.control_tick) => break,
                    }
                }
            },
        }
    }

    Ok(())
}

async fn wait_for_shutdown(shutdown: &AtomicBool, poll_interval: Duration) {
    while !shutdown.load(Ordering::SeqCst) {
        tokio::time::sleep(poll_interval).await;
    }
}

async fn run_color_session<F: ColorDeviceFactory, P: FrameProvider>(
    lifecycle: &mut SessionLifecycle,
    provider: &P,
    shutdown: &Arc<AtomicBool>,
    control_tick: Duration,
    factory: &F,
) -> Result<SessionEnd> {
    let mut stream = open_color_session(factory).await?;
    tracing::info!("Running - Ctrl-C to stop");

    let mut frame_forwarder = FrameForwarder::default();
    let mut control_tick = tokio::time::interval(control_tick);
    control_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        if shutdown.load(Ordering::SeqCst) {
            return Ok(lifecycle
                .finish_shutdown(stream, frame_forwarder.frames_completed())
                .await);
        }

        tokio::select! {
            _ = control_tick.tick() => {
                if lifecycle.tick(provider.has_active_clients(), Instant::now())
                    == TickOutcome::EnterStandby
                {
                    return Ok(lifecycle
                        .finish_standby(stream, provider, frame_forwarder.frames_completed())
                        .await);
                }
            }
            maybe_jpeg = stream.recv() => {
                match maybe_jpeg {
                    Some(jpeg) => frame_forwarder.process_color_frame(jpeg, provider),
                    None => {
                        return lifecycle
                            .finish_disconnect(
                                stream,
                                provider,
                                frame_forwarder.frames_completed(),
                                shutdown,
                            )
                            .await;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
