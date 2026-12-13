use super::{ColorStream, open_color_session};
use crate::test_support::{
    FakeColorDevice, FakeColorDeviceFactory, START_CALLS, STOP_CALLS, calls_of, expect_error,
    fake_state, owned,
};
use std::sync::Arc;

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
