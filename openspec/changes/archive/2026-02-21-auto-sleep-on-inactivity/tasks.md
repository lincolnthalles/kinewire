## 1. PipeWire Activity Signaling

- [x] 1.1 Add an active-client signal in `src/pw.rs` based on PipeWire stream state transitions.
- [x] 1.2 Expose the signal through `pw::ColorSource` so `src/main.rs` can observe client demand.
- [x] 1.3 Add transition logs for client-active and client-inactive events.

## 2. Session Lifecycle State Machine

- [x] 2.1 Implement explicit lifecycle states in `src/main.rs` (`Active`, `IdlePending`, `Standby`).
- [x] 2.2 Start/reset a monotonic idle timer when client demand drops/returns.
- [x] 2.3 Enter standby only after 10 seconds of continuous no-client state.

## 3. Standby Stop/Start Control

- [x] 3.1 On standby entry, stop color/depth streaming and quiesce ingest/decode work while keeping PipeWire node alive.
- [x] 3.2 On wake, re-run Kinect stream initialization and resume frame delivery without daemon restart.
- [x] 3.3 Ensure repeated standby/wake cycles are handled safely without leaking tasks or handles.

## 4. Verification and Regression Checks

- [x] 4.1 Add/extend tests for idle debounce, standby transition, and wake behavior where feasible.
- [x] 4.2 Run `cargo fmt`, `cargo test`, and `cargo build` after implementation changes.
- [x] 4.3 Manually validate: no clients for >10s enters standby, reconnect wakes stream, and idle CPU usage drops versus active mode.
