//! Shared in-memory fakes for unit tests.
//!
//! The fake device records every call into one ordered log so tests can
//! assert cross-module ordering (for example clear-before-stop) between the
//! device and other fakes sharing the same state.

use crate::calibration::{Calibration, parse_color_param, parse_depth_param};
use crate::color_stream::{ColorDevice, ColorDeviceFactory};
use crate::frame_delivery::{ColorLoop, PacketReadError, PacketSource};
use anyhow::{Result, bail};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub(crate) const START_CALLS: [&str; 6] = [
    "video_transfer_function(true)",
    "status_led(true)",
    "stop_color",
    "start_color",
    "ir_interface(true)",
    "start_color_loop",
];

pub(crate) const STOP_CALLS: [&str; 4] = [
    "stop_color",
    "status_led(false)",
    "ir_interface(false)",
    "video_transfer_function(false)",
];

#[derive(Default)]
pub(crate) struct FakeState {
    pub calls: Vec<String>,
    pub fail_once: Vec<&'static str>,
    pub packets: VecDeque<Vec<u8>>,
    pub park_source: bool,
    pub source_dropped: Arc<AtomicBool>,
    pub calibration_error: bool,
    pub connect_failures: usize,
    pub demand_polls: u64,
    pub shutdown_on_stop: Option<Arc<AtomicBool>>,
}

/// Feeds fake color USB packets into the real ingest loop.
struct FakePacketSource {
    packets: VecDeque<Vec<u8>>,
    park: bool,
    dropped: Arc<AtomicBool>,
}

impl PacketSource for FakePacketSource {
    async fn next_packet(&mut self) -> Result<Option<Vec<u8>>, PacketReadError> {
        if self.park && self.packets.is_empty() {
            std::future::pending::<()>().await;
        }
        Ok(self.packets.pop_front())
    }
}

impl Drop for FakePacketSource {
    fn drop(&mut self) {
        self.dropped.store(true, Ordering::SeqCst);
    }
}

pub(crate) fn color_packet(payload: &[u8]) -> Vec<u8> {
    let mut packet = Vec::new();
    packet.extend_from_slice(&1u32.to_le_bytes());
    packet.extend_from_slice(&0x4242_4242_u32.to_le_bytes());
    packet.extend_from_slice(payload);
    packet
}

pub(crate) struct FakeColorDevice {
    state: Arc<Mutex<FakeState>>,
}

impl FakeColorDevice {
    pub(crate) fn new(state: Arc<Mutex<FakeState>>) -> Self {
        Self { state }
    }

    fn record(&self, call: &'static str) -> Result<()> {
        let mut state = self.state.lock().expect("fake state lock");
        state.calls.push(call.to_owned());
        if let Some(position) = state.fail_once.iter().position(|&fail| fail == call) {
            state.fail_once.remove(position);
            bail!("{call} failed");
        }
        Ok(())
    }
}

impl ColorDevice for FakeColorDevice {
    async fn set_video_transfer_function_state(&mut self, enabled: bool) -> Result<()> {
        self.record(if enabled {
            "video_transfer_function(true)"
        } else {
            "video_transfer_function(false)"
        })
    }

    async fn set_status_led(&mut self, enabled: bool) -> Result<()> {
        self.record(if enabled {
            "status_led(true)"
        } else {
            "status_led(false)"
        })
    }

    async fn stop_color(&mut self) -> Result<()> {
        let result = self.record("stop_color");
        let shutdown_on_stop = self
            .state
            .lock()
            .expect("fake state lock")
            .shutdown_on_stop
            .clone();
        if let Some(shutdown) = shutdown_on_stop {
            shutdown.store(true, Ordering::SeqCst);
        }
        result
    }

    async fn start_color(&mut self) -> Result<()> {
        self.record("start_color")
    }

    async fn set_ir_interface_enabled(&mut self, enabled: bool) -> Result<()> {
        self.record(if enabled {
            "ir_interface(true)"
        } else {
            "ir_interface(false)"
        })
    }

    fn start_color_loop(&self) -> Result<ColorLoop> {
        self.record("start_color_loop")?;
        let (packets, park, dropped) = {
            let mut state = self.state.lock().expect("fake state lock");
            (
                std::mem::take(&mut state.packets),
                state.park_source,
                Arc::clone(&state.source_dropped),
            )
        };
        Ok(ColorLoop::spawn(FakePacketSource {
            packets,
            park,
            dropped,
        }))
    }

    async fn read_calibration(&mut self) -> Result<Calibration> {
        self.record("read_calibration")?;
        let calibration_error = self
            .state
            .lock()
            .expect("fake state lock")
            .calibration_error;
        if calibration_error {
            bail!("calibration failed");
        }
        Ok(Calibration {
            color: parse_color_param(&[0u8; 105])?,
            depth: parse_depth_param(&[0u8; 40])?,
        })
    }
}

pub(crate) struct FakeColorDeviceFactory {
    state: Arc<Mutex<FakeState>>,
    connect_error: Option<String>,
}

impl FakeColorDeviceFactory {
    pub(crate) fn new(state: Arc<Mutex<FakeState>>) -> Self {
        Self {
            state,
            connect_error: None,
        }
    }

    pub(crate) fn failing_connect(state: Arc<Mutex<FakeState>>) -> Self {
        Self {
            state,
            connect_error: Some("no device".to_owned()),
        }
    }
}

impl ColorDeviceFactory for FakeColorDeviceFactory {
    type Device = FakeColorDevice;

    async fn connect(&self) -> Result<FakeColorDevice> {
        let mut state = self.state.lock().expect("fake state lock");
        state.calls.push("connect".to_owned());
        if let Some(message) = &self.connect_error {
            bail!("{message}");
        }
        if state.connect_failures > 0 {
            state.connect_failures -= 1;
            bail!("no device");
        }
        drop(state);
        Ok(FakeColorDevice::new(Arc::clone(&self.state)))
    }
}

pub(crate) fn fake_state() -> Arc<Mutex<FakeState>> {
    Arc::new(Mutex::new(FakeState::default()))
}

pub(crate) fn calls_of(state: &Arc<Mutex<FakeState>>) -> Vec<String> {
    state.lock().expect("fake state lock").calls.clone()
}

pub(crate) fn owned(calls: &[&str]) -> Vec<String> {
    calls.iter().map(|call| (*call).to_owned()).collect()
}

pub(crate) fn expect_error<T>(result: Result<T>, message: &str) -> anyhow::Error {
    match result {
        Err(error) => error,
        Ok(_) => panic!("{message}"),
    }
}
