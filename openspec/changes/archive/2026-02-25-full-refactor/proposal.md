## Why

Kinewire currently blends CLI parsing, session lifecycle management, and USB/PipeWire streaming inside `main.rs`, making it hard to evolve without regressions. A dedicated refactor will detach those layers so we can reason about idle power, reconnection, and capture mode independently while keeping the runtime lean and in strict compliance with `.agent/docs/STANDARDS.md`: simple modules, clear wiring, and minimal abstractions. The redesign will also bias performance toward the hottest loop (frame decoding and delivery) so the PipeWire render path remains rock solid.

## What Changes

- Extract the session lifecycle controller (state machine, idle/standby timer, reconnect loop) into its own module with a clear API so the daemon core can orchestrate wake/sleep without duplicating logic between CLI and service modes.
- Split the USB streaming pipeline from the lifecycle controller so starting/stopping color and depth loops becomes an orchestrated capability that handles calibration, error recovery, and frame gating consistently whether the daemon is running or `--capture` is invoked.
- Update the PipeWire + frame delivery plumbing to consume the new session and USB abstractions, including shared hooks for buffer handoff and client-activity signals so standby transitions remain reliable while the hottest loop stays lean and cache-friendly.
- Reroute CLI entry, signal handling, and just-based commands through the refactored layers so capture mode, unit tests, and future daemon extensions can reuse the same lifecycle and streaming primitives.
- Update tracing/logging and instrumentation boundaries (start/stop events, error paths, reconnection attempts) to reflect the new structure without changing exported APIs.

## Capabilities

### New Capabilities

- `session-lifecycle`: Define the lifecycle controller that tracks client demand, idle timers, standby wakeflow, and exposes session actions to downstream streaming components so the daemon can reason about state transitions in one place.
- `usb-streaming`: Specify the USB-managed pipeline that starts/stops color and depth loops, gates MJPEG frame delivery, and handles reconnect/error recovery every time the device is reinitialized.
- `daemon-architecture`: Capture how CLI entry points, capture mode, signal handling, and just tasks wire into the lifecycle controller and streaming pipeline so the runtime boots predictably while the same primitives power tests.

### Modified Capabilities

- _(none)_

## Impact

- `src/main.rs`: replace tangled orchestration code with clear wiring that boots the new lifecycle/session modules, keeping CLI parsing unchanged while preserving the hourglass-shaped entrypoint preferred by the standards.
- `src/usb.rs`, `src/pw.rs`, `src/parser/*`, `src/calibration.rs`: adapt exports to the refactored streaming lifecycle, especially for connection retries and client-active hooks.
- `Cargo.toml`, `justfile`, and unit tests: adjust features or helpers that depended on the old monolithic `run_device_session` flow.
- Documentation/test harnesses that describe the current startup/shutdown flow will need updated references to the new modules.
