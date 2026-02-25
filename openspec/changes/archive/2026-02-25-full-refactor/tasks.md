## 1. Lifecycle controller

- [x] 1.1 Create `session_lifecycle` module that exposes `SessionState`, `SessionAction`, and a runner that accepts lifecycle callbacks
- [x] 1.2 Move idle/timer state machine and reconnect/backoff logic from `main.rs` into the module while keeping behavior unchanged
- [x] 1.3 Document instrumentation hooks so tracing spans report reconnect and standby transitions from the new module

## 2. USB streaming pipeline

- [x] 2.1 Refactor USB streaming into a dedicated module with `start_streaming`/`stop_streaming` and a cached last-good frame channel
- [x] 2.2 Ensure corrupt frames reuse the cached frame and that capture mode reuses the same API with contextual errors
- [x] 2.3 Wire the new streaming output to the PipeWire provider through a lean handoff interface (no extra copies or locks on the hottest loop)

## 3. CLI and daemon wiring

- [x] 3.1 Update `main.rs` and `run_capture_mode` to use the new lifecycle and streaming modules instead of the old `run_device_session`
- [x] 3.2 Adjust `just` targets, tests, and entrypoint helpers to instantiate the shared modules for deterministic behavior
- [x] 3.3 Keep existing tracing/logging statements by adding adapters that emit the same span names from the refactored paths

## 4. Verification

- [x] 4.1 Add or extend unit/integration tests to cover idle timer transitions, reconnect behavior, and capture-mode errors
- [x] 4.2 Run `cargo fmt --all --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test --all-features`
