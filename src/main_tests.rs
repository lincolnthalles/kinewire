use super::{SessionAction, SessionState, next_state};
use std::time::{Duration, Instant};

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
