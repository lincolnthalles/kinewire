use super::{
    CliMode, SessionAction, SessionState, next_state, parse_cli_mode_from,
    validate_capture_destination,
};
use std::ffi::OsString;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn unique_temp_file(name: &str) -> PathBuf {
    let nanos = match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_nanos(),
        Err(_) => 0,
    };
    let mut path = std::env::temp_dir();
    path.push(format!(
        "kinewire-test-{name}-{}-{nanos}.tmp",
        std::process::id()
    ));
    path
}

#[test]
fn idle_debounce_waits_full_timeout() {
    let now = Instant::now();
    let (state, action) = next_state(SessionState::Active, false, now, Duration::from_secs(10));
    assert!(matches!(state, SessionState::IdlePending { .. }));
    assert_eq!(action, SessionAction::EnterIdlePending);

    let (state, action) = next_state(
        state,
        false,
        now + Duration::from_secs(9),
        Duration::from_secs(10),
    );
    assert!(matches!(state, SessionState::IdlePending { .. }));
    assert_eq!(action, SessionAction::None);

    let (state, action) = next_state(
        state,
        false,
        now + Duration::from_secs(10),
        Duration::from_secs(10),
    );
    assert!(matches!(state, SessionState::Standby));
    assert_eq!(action, SessionAction::EnterStandby);
}

#[test]
fn wake_and_cancel_idle_transitions() {
    let now = Instant::now();

    let (state, action) = next_state(SessionState::Standby, true, now, Duration::from_secs(10));
    assert!(matches!(state, SessionState::Active));
    assert_eq!(action, SessionAction::Wake);

    let (state, action) = next_state(
        SessionState::IdlePending { since: now },
        true,
        now + Duration::from_secs(1),
        Duration::from_secs(10),
    );
    assert!(matches!(state, SessionState::Active));
    assert_eq!(action, SessionAction::CancelIdle);
}

#[test]
fn cli_mode_prefers_version_over_capture() {
    let args = vec![
        OsString::from("--version"),
        OsString::from("--capture=/tmp/frame.jpg"),
        OsString::from("--overwrite"),
    ];

    let parsed = parse_cli_mode_from(args);
    assert!(matches!(parsed, Ok(CliMode::Version)));
}

#[test]
fn cli_mode_parses_capture_and_overwrite() {
    let args = vec![
        OsString::from("--capture=/tmp/frame.jpg"),
        OsString::from("--overwrite"),
    ];

    let parsed = parse_cli_mode_from(args);
    match parsed {
        Ok(CliMode::Capture {
            destination,
            overwrite,
        }) => {
            assert_eq!(destination, PathBuf::from("/tmp/frame.jpg"));
            assert!(overwrite);
        }
        _ => panic!("expected capture mode with overwrite"),
    }
}

#[test]
fn capture_destination_rejects_existing_without_overwrite() {
    let path = unique_temp_file("no-overwrite");
    let write_res = std::fs::write(&path, b"existing");
    assert!(write_res.is_ok());

    let validation = validate_capture_destination(&path, false);
    assert!(validation.is_err());

    let _ = std::fs::remove_file(path);
}

#[test]
fn capture_destination_allows_existing_with_overwrite() {
    let path = unique_temp_file("allow-overwrite");
    let write_res = std::fs::write(&path, b"existing");
    assert!(write_res.is_ok());

    let validation = validate_capture_destination(&path, true);
    assert!(validation.is_ok());

    let _ = std::fs::remove_file(path);
}
