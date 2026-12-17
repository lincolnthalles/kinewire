use super::{
    FailureOutcome, FrameProvider, SessionConfig, SessionEnd, SessionLifecycle, TickOutcome,
    run_daemon,
};
use crate::color_stream::open_color_session;
use crate::test_support::{
    FakeColorDeviceFactory, FakeState, START_CALLS, STOP_CALLS, calls_of, expect_error,
    fake_state, owned,
};
use anyhow::anyhow;
use std::cell::RefCell;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::Once;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

struct FakeProvider {
    state: Arc<Mutex<FakeState>>,
    clients_active: Arc<AtomicBool>,
}

impl FakeProvider {
    fn new(state: Arc<Mutex<FakeState>>, clients_active: Arc<AtomicBool>) -> Self {
        Self {
            state,
            clients_active,
        }
    }
}

impl FrameProvider for FakeProvider {
    fn has_active_clients(&self) -> bool {
        self.state.lock().expect("fake state lock").demand_polls += 1;
        self.clients_active.load(Ordering::SeqCst)
    }

    fn clear_frame_buffer(&self) {
        self.state
            .lock()
            .expect("fake state lock")
            .calls
            .push("clear_frame_buffer".to_owned());
    }

    fn publish_frame(&self, jpeg: Vec<u8>) {
        self.state
            .lock()
            .expect("fake state lock")
            .calls
            .push(format!("publish_frame({} bytes)", jpeg.len()));
    }
}

fn test_config() -> SessionConfig {
    SessionConfig {
        idle_timeout: Duration::from_secs(10),
        control_tick: Duration::from_millis(100),
        reconnect_delay: Duration::from_secs(3),
    }
}

thread_local! {
    static LOG_BUFFER: RefCell<Option<Vec<u8>>> = const { RefCell::new(None) };
}

struct ThreadLogWriter;

impl std::io::Write for ThreadLogWriter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        LOG_BUFFER.with(|buffer| {
            if let Some(buffer) = buffer.borrow_mut().as_mut() {
                buffer.extend_from_slice(bytes);
            }
        });
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

struct ThreadLogWriterFactory;

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for ThreadLogWriterFactory {
    type Writer = ThreadLogWriter;

    fn make_writer(&'a self) -> Self::Writer {
        ThreadLogWriter
    }
}

struct LogCapture;

impl LogCapture {
    fn start() -> Self {
        static INIT: Once = Once::new();
        INIT.call_once(|| {
            let subscriber = tracing_subscriber::fmt()
                .with_writer(ThreadLogWriterFactory)
                .with_max_level(tracing::Level::INFO)
                .with_ansi(false)
                .finish();
            let _ = tracing::subscriber::set_global_default(subscriber);
        });
        LOG_BUFFER.with(|buffer| *buffer.borrow_mut() = Some(Vec::new()));
        Self
    }

    fn text(&self) -> String {
        LOG_BUFFER.with(|buffer| {
            String::from_utf8(buffer.borrow().clone().unwrap_or_default())
                .expect("logs are UTF-8")
        })
    }
}

impl Drop for LogCapture {
    fn drop(&mut self) {
        LOG_BUFFER.with(|buffer| *buffer.borrow_mut() = None);
    }
}

fn assert_logged(logs: &str, expected: &[&str]) {
    let mut search_from = 0;
    for message in expected {
        let Some(offset) = logs[search_from..].find(message) else {
            panic!("missing log `{message}` in order; logs:\n{logs}");
        };
        search_from += offset + message.len();
    }
}

async fn wait_until<F>(state: &Arc<Mutex<FakeState>>, description: &str, predicate: F)
where
    F: Fn(&FakeState) -> bool,
{
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let is_ready = predicate(&state.lock().expect("fake state lock"));
        if is_ready {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {description}; calls={:?}",
            calls_of(state)
        );
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
}

fn count_call(calls: &[String], call: &str) -> usize {
    calls
        .iter()
        .filter(|candidate| candidate.as_str() == call)
        .count()
}

fn spawn_daemon(
    state: Arc<Mutex<FakeState>>,
    clients_active: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
    config: SessionConfig,
) -> tokio::task::JoinHandle<anyhow::Result<()>> {
    let provider = FakeProvider::new(Arc::clone(&state), clients_active);
    let factory = FakeColorDeviceFactory::new(state);
    tokio::spawn(async move { run_daemon(&provider, &shutdown, config, &factory).await })
}

async fn stop_daemon(
    handle: tokio::task::JoinHandle<anyhow::Result<()>>,
    shutdown: &AtomicBool,
) {
    shutdown.store(true, Ordering::SeqCst);
    tokio::time::timeout(Duration::from_secs(10), handle)
        .await
        .expect("daemon exits after shutdown")
        .expect("daemon task")
        .expect("daemon result");
}

#[test]
fn wake_and_idle_debounce_follow_the_timeout_boundary() {
    // GIVEN
    let mut lifecycle = SessionLifecycle::new(test_config());
    let now = Instant::now();

    // WHEN / THEN: standby wakes on demand, then the full idle window must elapse.
    assert_eq!(lifecycle.tick(true, now), TickOutcome::Wake);
    assert_eq!(lifecycle.tick(false, now), TickOutcome::Continue);
    assert_eq!(
        lifecycle.tick(false, now + Duration::from_secs(9)),
        TickOutcome::Continue
    );
    assert_eq!(
        lifecycle.tick(false, now + Duration::from_secs(10)),
        TickOutcome::EnterStandby
    );

    // AND: standby can wake again after the transition.
    assert_eq!(
        lifecycle.tick(true, now + Duration::from_secs(10)),
        TickOutcome::Wake
    );
}

#[test]
fn returning_client_cancels_idle_and_restarts_the_window() {
    // GIVEN
    let mut lifecycle = SessionLifecycle::new(test_config());
    let now = Instant::now();
    assert_eq!(lifecycle.tick(true, now), TickOutcome::Wake);
    assert_eq!(lifecycle.tick(false, now), TickOutcome::Continue);

    // WHEN the client returns during the idle window.
    assert_eq!(
        lifecycle.tick(true, now + Duration::from_secs(1)),
        TickOutcome::Continue
    );

    // THEN a later departure starts a fresh window instead of expiring immediately.
    assert_eq!(
        lifecycle.tick(false, now + Duration::from_secs(2)),
        TickOutcome::Continue
    );
    assert_eq!(
        lifecycle.tick(false, now + Duration::from_secs(11)),
        TickOutcome::Continue
    );
    assert_eq!(
        lifecycle.tick(false, now + Duration::from_secs(12)),
        TickOutcome::EnterStandby
    );
}

#[test]
fn failure_retries_and_resets_to_standby_unless_shutting_down() {
    // GIVEN
    let mut lifecycle = SessionLifecycle::new(test_config());
    let now = Instant::now();
    assert_eq!(lifecycle.tick(true, now), TickOutcome::Wake);
    let shutdown = AtomicBool::new(false);

    // WHEN the session fails without shutdown.
    let outcome = lifecycle.failure(&anyhow!("no device"), &shutdown);

    // THEN reconnect is scheduled and the next demand wakes from standby again.
    assert_eq!(outcome, FailureOutcome::Reconnect(Duration::from_secs(3)));
    assert_eq!(lifecycle.tick(true, now), TickOutcome::Wake);

    // WHEN shutdown is requested.
    shutdown.store(true, Ordering::SeqCst);

    // THEN failure exits instead of retrying.
    assert_eq!(
        lifecycle.failure(&anyhow!("no device"), &shutdown),
        FailureOutcome::Shutdown
    );
}

#[tokio::test]
async fn standby_exit_logs_completion_and_stream_stop() {
    // GIVEN
    let state = fake_state();
    let factory = FakeColorDeviceFactory::new(Arc::clone(&state));
    let provider = FakeProvider::new(Arc::clone(&state), Arc::new(AtomicBool::new(true)));
    let mut lifecycle = SessionLifecycle::new(test_config());
    let stream = open_color_session(&factory).await.expect("open");
    let capture = LogCapture::start();

    // WHEN
    let end = lifecycle.finish_standby(stream, &provider, 12).await;

    // THEN
    assert_eq!(end, SessionEnd::Standby);
    assert_logged(
        &capture.text(),
        &[
            "No active clients for 10s: entering standby and stopping Kinect streams",
            "Session complete: 12 JPEG frames.",
            "Streams stopped",
        ],
    );
}

#[tokio::test]
async fn shutdown_exit_logs_completion_and_stream_stop() {
    // GIVEN
    let state = fake_state();
    let factory = FakeColorDeviceFactory::new(Arc::clone(&state));
    let lifecycle = SessionLifecycle::new(test_config());
    let stream = open_color_session(&factory).await.expect("open");
    let capture = LogCapture::start();

    // WHEN
    let end = lifecycle.finish_shutdown(stream, 12).await;

    // THEN
    assert_eq!(end, SessionEnd::Shutdown);
    assert_logged(
        &capture.text(),
        &["Session complete: 12 JPEG frames.", "Streams stopped"],
    );
}

#[tokio::test]
async fn disconnect_clears_before_stop_and_bails_without_shutdown() {
    // GIVEN
    let state = fake_state();
    let factory = FakeColorDeviceFactory::new(Arc::clone(&state));
    let provider = FakeProvider::new(Arc::clone(&state), Arc::new(AtomicBool::new(true)));
    let shutdown = AtomicBool::new(false);
    let lifecycle = SessionLifecycle::new(test_config());
    let stream = open_color_session(&factory).await.expect("open");
    let capture = LogCapture::start();

    // WHEN
    let result = lifecycle
        .finish_disconnect(stream, &provider, 7, &shutdown)
        .await;

    // THEN
    let error = expect_error(result, "disconnect bails");
    assert!(format!("{error:#}").contains("Color frame channel closed (device disconnected)"));
    assert_logged(
        &capture.text(),
        &["Session complete: 7 JPEG frames.", "Streams stopped"],
    );
    let calls = calls_of(&state);
    let clear_position = calls
        .iter()
        .position(|call| call == "clear_frame_buffer")
        .expect("frame buffer cleared");
    assert_eq!(calls[clear_position + 1], "stop_color");
}

#[tokio::test]
async fn disconnect_returns_shutdown_when_the_flag_is_set_during_stop() {
    // GIVEN
    let state = fake_state();
    let shutdown = Arc::new(AtomicBool::new(false));
    let factory = FakeColorDeviceFactory::new(Arc::clone(&state));
    let provider = FakeProvider::new(Arc::clone(&state), Arc::new(AtomicBool::new(true)));
    let lifecycle = SessionLifecycle::new(test_config());
    let stream = open_color_session(&factory).await.expect("open");
    // Arm the hook only after bring-up: opening already calls stop_color, so
    // arming earlier would set the flag before disconnect handling starts.
    state.lock().expect("fake state lock").shutdown_on_stop = Some(Arc::clone(&shutdown));
    assert!(!shutdown.load(Ordering::SeqCst));

    // WHEN stop sets the shutdown flag, as a SIGINT arriving mid-teardown would.
    let result = lifecycle
        .finish_disconnect(stream, &provider, 0, &shutdown)
        .await;

    // THEN the disconnect is reported as shutdown, not as a retryable failure.
    assert_eq!(
        result.expect("disconnect during shutdown"),
        SessionEnd::Shutdown
    );
    let calls = calls_of(&state);
    let clear_position = calls
        .iter()
        .position(|call| call == "clear_frame_buffer")
        .expect("frame buffer cleared");
    assert_eq!(calls[clear_position + 1], "stop_color");
}

#[tokio::test]
async fn daemon_retries_after_connect_failure_and_disconnect() {
    // GIVEN
    let state = fake_state();
    state.lock().expect("fake state lock").connect_failures = 1;
    let clients_active = Arc::new(AtomicBool::new(true));
    let shutdown = Arc::new(AtomicBool::new(false));
    let config = SessionConfig {
        idle_timeout: Duration::from_secs(4),
        control_tick: Duration::from_millis(5),
        reconnect_delay: Duration::from_millis(10),
    };
    let handle = spawn_daemon(
        Arc::clone(&state),
        clients_active,
        Arc::clone(&shutdown),
        config,
    );

    // WHEN the first connect fails and two sessions disconnect immediately.
    wait_until(&state, "two disconnects", |fake| {
        count_call(&fake.calls, "clear_frame_buffer") >= 2
    })
    .await;

    // THEN the daemon reconnected after each failure instead of exiting.
    let calls = calls_of(&state);
    assert!(count_call(&calls, "connect") >= 3, "calls={calls:?}");
    let first_clear = calls
        .iter()
        .position(|call| call == "clear_frame_buffer")
        .expect("first clear");
    assert_eq!(calls[first_clear + 1], "stop_color");

    stop_daemon(handle, &shutdown).await;
}

#[tokio::test]
async fn daemon_shutdown_interrupts_reconnect_backoff() {
    // GIVEN the first connect fails and the retry backoff is far longer than
    // the shutdown poll interval.
    let state = fake_state();
    state.lock().expect("fake state lock").connect_failures = 1;
    let clients_active = Arc::new(AtomicBool::new(true));
    let shutdown = Arc::new(AtomicBool::new(false));
    let config = SessionConfig {
        idle_timeout: Duration::from_secs(4),
        control_tick: Duration::from_millis(5),
        reconnect_delay: Duration::from_secs(30),
    };
    let handle = spawn_daemon(
        Arc::clone(&state),
        clients_active,
        Arc::clone(&shutdown),
        config,
    );

    // WHEN the failed connect enters the backoff and shutdown is requested.
    wait_until(&state, "failed connect attempt", |fake| {
        count_call(&fake.calls, "connect") >= 1
    })
    .await;
    shutdown.store(true, Ordering::SeqCst);

    // THEN the daemon exits promptly without waiting out the backoff or retrying.
    tokio::time::timeout(Duration::from_secs(5), handle)
        .await
        .expect("daemon exits without waiting the full reconnect delay")
        .expect("daemon task")
        .expect("daemon result");
    let calls = calls_of(&state);
    assert_eq!(count_call(&calls, "connect"), 1, "calls={calls:?}");
}

#[tokio::test]
async fn daemon_standby_wake_and_shutdown_through_both_loops() {
    // GIVEN
    let state = fake_state();
    {
        let mut fake = state.lock().expect("fake state lock");
        fake.hold_frame_channel = true;
    }
    let clients_active = Arc::new(AtomicBool::new(true));
    let shutdown = Arc::new(AtomicBool::new(false));
    let config = SessionConfig {
        idle_timeout: Duration::from_secs(1),
        control_tick: Duration::from_millis(5),
        reconnect_delay: Duration::from_millis(10),
    };
    let handle = spawn_daemon(
        Arc::clone(&state),
        Arc::clone(&clients_active),
        Arc::clone(&shutdown),
        config,
    );

    // WHEN the first session runs and demand briefly disappears.
    wait_until(&state, "first session start", |fake| {
        count_call(&fake.calls, "start_color_loop") >= 1
    })
    .await;
    let polls_at_start = state.lock().expect("fake state lock").demand_polls;
    clients_active.store(false, Ordering::SeqCst);
    wait_until(&state, "demand polls during idle window", |fake| {
        fake.demand_polls >= polls_at_start + 5
    })
    .await;

    // AND demand returns well before the idle timeout. Waiting past
    // roughly 220 polls (~1.1s at a 5ms tick) outlasts the 1s deadline,
    // so a broken cancel would have entered standby by now, while the
    // remaining margin keeps a runtime stall from expiring the timer.
    clients_active.store(true, Ordering::SeqCst);
    wait_until(&state, "demand polls after cancel", |fake| {
        fake.demand_polls >= polls_at_start + 220
    })
    .await;

    // THEN the session stayed connected: no clear, no second connect.
    let calls = calls_of(&state);
    assert_eq!(
        count_call(&calls, "clear_frame_buffer"),
        0,
        "calls={calls:?}"
    );
    assert_eq!(count_call(&calls, "connect"), 1, "calls={calls:?}");

    // WHEN demand disappears for the full idle timeout, then returns.
    clients_active.store(false, Ordering::SeqCst);
    wait_until(&state, "standby clear", |fake| {
        count_call(&fake.calls, "clear_frame_buffer") >= 1
    })
    .await;
    clients_active.store(true, Ordering::SeqCst);
    wait_until(&state, "second session start", |fake| {
        count_call(&fake.calls, "start_color_loop") >= 2
    })
    .await;

    // WHEN shutdown is requested during the second session.
    stop_daemon(handle, &shutdown).await;

    // THEN standby cleared before stopping, wake reconnected, and shutdown
    // stopped the second session without another clear.
    let mut expected = owned(&["connect", "read_calibration"]);
    expected.extend(owned(&START_CALLS));
    expected.push("clear_frame_buffer".to_owned());
    expected.extend(owned(&STOP_CALLS));
    expected.extend(owned(&["connect", "read_calibration"]));
    expected.extend(owned(&START_CALLS));
    expected.extend(owned(&STOP_CALLS));
    assert_eq!(calls_of(&state), expected);
}
