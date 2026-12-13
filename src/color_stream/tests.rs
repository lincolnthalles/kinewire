use super::{ColorDevice, ColorDeviceFactory, ColorStream, open_color_session};
use crate::calibration::{Calibration, parse_color_param, parse_depth_param};
use crate::usb::ColorLoop;
use anyhow::{Result, bail};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;

const START_CALLS: [&str; 8] = [
    "video_transfer_function(true)",
    "status_led(true)",
    "stop_color",
    "stop_depth",
    "start_color",
    "ir_interface(true)",
    "start_depth",
    "start_color_loop",
];

const STOP_CALLS: [&str; 5] = [
    "stop_color",
    "stop_depth",
    "status_led(false)",
    "ir_interface(false)",
    "video_transfer_function(false)",
];

#[derive(Default)]
struct FakeState {
    calls: Vec<String>,
    fail_once: Vec<&'static str>,
    frames: VecDeque<Vec<u8>>,
    calibration_error: bool,
}

struct FakeColorDevice {
    state: Arc<Mutex<FakeState>>,
}

impl FakeColorDevice {
    fn new(state: Arc<Mutex<FakeState>>) -> Self {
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
        self.record("stop_color")
    }

    async fn stop_depth(&mut self) -> Result<()> {
        self.record("stop_depth")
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

    async fn start_depth(&mut self) -> Result<()> {
        self.record("start_depth")
    }

    fn start_color_loop(&self) -> Result<ColorLoop> {
        self.record("start_color_loop")?;
        let (tx, rx) = mpsc::channel(4);
        let frames: Vec<Vec<u8>> = {
            let mut state = self.state.lock().expect("fake state lock");
            state.frames.drain(..).collect()
        };
        for frame in frames {
            tx.try_send(frame).expect("fake frame queue has room");
        }
        drop(tx);
        Ok(ColorLoop::from_parts(rx))
    }

    async fn read_calibration(&mut self) -> Result<Calibration> {
        self.record("read_calibration")?;
        if self
            .state
            .lock()
            .expect("fake state lock")
            .calibration_error
        {
            bail!("calibration failed");
        }
        Ok(Calibration {
            color: parse_color_param(&[0u8; 105])?,
            depth: parse_depth_param(&[0u8; 40])?,
        })
    }
}

struct FakeColorDeviceFactory {
    state: Arc<Mutex<FakeState>>,
    connect_error: Option<String>,
}

impl FakeColorDeviceFactory {
    fn new(state: Arc<Mutex<FakeState>>) -> Self {
        Self {
            state,
            connect_error: None,
        }
    }

    fn failing_connect(state: Arc<Mutex<FakeState>>) -> Self {
        Self {
            state,
            connect_error: Some("no device".to_owned()),
        }
    }
}

impl ColorDeviceFactory for FakeColorDeviceFactory {
    type Device = FakeColorDevice;

    async fn connect(&self) -> Result<FakeColorDevice> {
        self.state
            .lock()
            .expect("fake state lock")
            .calls
            .push("connect".to_owned());
        match &self.connect_error {
            Some(message) => bail!("{message}"),
            None => Ok(FakeColorDevice::new(Arc::clone(&self.state))),
        }
    }
}

fn fake_state() -> Arc<Mutex<FakeState>> {
    Arc::new(Mutex::new(FakeState::default()))
}

fn calls_of(state: &Arc<Mutex<FakeState>>) -> Vec<String> {
    state.lock().expect("fake state lock").calls.clone()
}

fn owned(calls: &[&str]) -> Vec<String> {
    calls.iter().map(|call| (*call).to_owned()).collect()
}

fn expect_error<T>(result: Result<T>, message: &str) -> anyhow::Error {
    match result {
        Err(error) => error,
        Ok(_) => panic!("{message}"),
    }
}

#[tokio::test]
async fn start_runs_bringup_in_order_and_stop_runs_teardown_in_order() {
    // GIVEN
    let state = fake_state();
    state
        .lock()
        .expect("fake state lock")
        .frames
        .push_back(vec![0xFF, 0xD8, 0xFF, 0xD9]);

    // WHEN
    let mut stream = ColorStream::start(FakeColorDevice::new(Arc::clone(&state)))
        .await
        .expect("start");
    let frame = stream.recv().await;
    let stop_result = stream.stop().await;

    // THEN
    assert_eq!(frame, Some(vec![0xFF, 0xD8, 0xFF, 0xD9]));
    assert!(stop_result.is_ok());
    let mut expected = owned(&START_CALLS);
    expected.extend(owned(&STOP_CALLS));
    assert_eq!(calls_of(&state), expected);
}

#[tokio::test]
async fn start_rolls_back_completed_steps_when_a_step_fails() {
    // GIVEN
    let state = fake_state();
    state.lock().expect("fake state lock").fail_once = vec!["start_color"];

    // WHEN
    let result = ColorStream::start(FakeColorDevice::new(Arc::clone(&state))).await;

    // THEN
    let error = expect_error(result, "start fails");
    assert!(format!("{error:#}").contains("Failed to start color stream"));
    assert_eq!(
        calls_of(&state),
        owned(&[
            "video_transfer_function(true)",
            "status_led(true)",
            "stop_color",
            "stop_depth",
            "start_color",
            "status_led(false)",
            "video_transfer_function(false)",
        ])
    );
}

#[tokio::test]
async fn start_rolls_back_completed_steps_for_later_step_failures() {
    // GIVEN
    let cases: [(&'static str, &str, &[&str]); 3] = [
        (
            "ir_interface(true)",
            "Failed to enable IR interface",
            &[
                "video_transfer_function(true)",
                "status_led(true)",
                "stop_color",
                "stop_depth",
                "start_color",
                "ir_interface(true)",
                "stop_color",
                "status_led(false)",
                "video_transfer_function(false)",
            ],
        ),
        (
            "start_depth",
            "Failed to start depth stream",
            &[
                "video_transfer_function(true)",
                "status_led(true)",
                "stop_color",
                "stop_depth",
                "start_color",
                "ir_interface(true)",
                "start_depth",
                "ir_interface(false)",
                "stop_color",
                "status_led(false)",
                "video_transfer_function(false)",
            ],
        ),
        (
            "start_color_loop",
            "Failed to start color frame loop",
            &[
                "video_transfer_function(true)",
                "status_led(true)",
                "stop_color",
                "stop_depth",
                "start_color",
                "ir_interface(true)",
                "start_depth",
                "start_color_loop",
                "stop_depth",
                "ir_interface(false)",
                "stop_color",
                "status_led(false)",
                "video_transfer_function(false)",
            ],
        ),
    ];

    for (fail_once, error_text, expected_calls) in cases {
        // WHEN
        let state = fake_state();
        state.lock().expect("fake state lock").fail_once = vec![fail_once];
        let result = ColorStream::start(FakeColorDevice::new(Arc::clone(&state))).await;

        // THEN
        let error = expect_error(result, "start fails");
        assert!(
            format!("{error:#}").contains(error_text),
            "fail_once={fail_once}: {error:#}"
        );
        assert_eq!(
            calls_of(&state),
            owned(expected_calls),
            "fail_once={fail_once}"
        );
    }
}

#[tokio::test]
async fn stop_attempts_every_step_and_returns_the_first_error() {
    // GIVEN
    let state = fake_state();
    let stream = ColorStream::start(FakeColorDevice::new(Arc::clone(&state)))
        .await
        .expect("start");
    state.lock().expect("fake state lock").fail_once = vec!["stop_color", "stop_depth"];

    // WHEN
    let result = stream.stop().await;

    // THEN
    let error = expect_error(result, "stop fails");
    assert!(format!("{error:#}").contains("Failed to stop color stream"));
    let mut expected = owned(&START_CALLS);
    expected.extend(owned(&STOP_CALLS));
    assert_eq!(calls_of(&state), expected);
}

#[tokio::test]
async fn drop_aborts_the_loop_without_usb_teardown() {
    // GIVEN
    let state = fake_state();
    let stream = ColorStream::start(FakeColorDevice::new(Arc::clone(&state)))
        .await
        .expect("start");

    // WHEN
    drop(stream);

    // THEN
    assert_eq!(calls_of(&state), owned(&START_CALLS));
}

#[tokio::test]
async fn recv_returns_none_when_the_frame_channel_closes() {
    // GIVEN
    let state = fake_state();
    let mut stream = ColorStream::start(FakeColorDevice::new(Arc::clone(&state)))
        .await
        .expect("start");

    // WHEN
    let frame = stream.recv().await;
    let stop_result = stream.stop().await;

    // THEN
    assert_eq!(frame, None);
    assert!(stop_result.is_ok());
}

#[tokio::test]
async fn open_connects_reads_calibration_and_starts() {
    // GIVEN
    let state = fake_state();
    let factory = FakeColorDeviceFactory::new(Arc::clone(&state));

    // WHEN
    let stream = open_color_session(&factory).await.expect("open");
    let stop_result = stream.stop().await;

    // THEN
    assert!(stop_result.is_ok());
    let mut expected = owned(&["connect", "read_calibration"]);
    expected.extend(owned(&START_CALLS));
    expected.extend(owned(&STOP_CALLS));
    assert_eq!(calls_of(&state), expected);
}

#[tokio::test]
async fn open_propagates_connect_failure() {
    // GIVEN
    let state = fake_state();
    let factory = FakeColorDeviceFactory::failing_connect(Arc::clone(&state));

    // WHEN
    let result = open_color_session(&factory).await;

    // THEN
    let error = expect_error(result, "open fails");
    assert!(format!("{error:#}").contains("Failed to connect to Kinect V2"));
    assert_eq!(calls_of(&state), owned(&["connect"]));
}

#[tokio::test]
async fn open_treats_calibration_failure_as_non_fatal() {
    // GIVEN
    let state = fake_state();
    state.lock().expect("fake state lock").calibration_error = true;
    let factory = FakeColorDeviceFactory::new(Arc::clone(&state));

    // WHEN
    let stream = open_color_session(&factory).await.expect("open");
    let stop_result = stream.stop().await;

    // THEN
    assert!(stop_result.is_ok());
    let mut expected = owned(&["connect", "read_calibration"]);
    expected.extend(owned(&START_CALLS));
    expected.extend(owned(&STOP_CALLS));
    assert_eq!(calls_of(&state), expected);
}
