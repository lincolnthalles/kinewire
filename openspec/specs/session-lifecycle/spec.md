# Purpose

Define how the daemon tracks client demand, idle timers, standby wake/wakeful transitions, and recovery so every consumer of the lifecycle controller can rely on consistent state transitions.

> **Parked: dual-stream demand (2026-02-26)** — Extending demand tracking to union color + IR clients was designed but is blocked by missing isochronous support in `nusb`. See `openspec/changes/add-ir-camera-device/`.

## ADDED Requirements

### Requirement: Track client demand for state transitions

The lifecycle controller SHALL maintain a `SessionState` that reflects whether the daemon is `Standby`, `Active`, or `IdlePending` so downstream modules can make precise decisions about powering the Kinect device.

#### Scenario: Clients start and stop consuming the stream

- **WHEN** the PipeWire provider reports at least one active client
- **THEN** the controller transitions to `Active` and signals a `Wake` action
- **WHEN** no clients remain and the idle timer elapses
- **THEN** the controller transitions to `Standby` and emits `EnterStandby`

### Requirement: Idle timer enforcement

The controller SHALL start a configurable idle timer (default 4 seconds) when the stream becomes inactive and SHALL cancel the timer immediately if a client resurfaces.

#### Scenario: Idle timer cancellation

- **WHEN** clients disconnect and the idle timer begins
- **THEN** the controller enters `IdlePending` while the timer runs
- **WHEN** a new client arrives before the timer finishes
- **THEN** the controller cancels the timer and re-enters `Active`

### Requirement: Controlled reconnect loop

On device disconnect/errors, the controller SHALL wait a fixed backoff (e.g., 3 seconds) before attempting to restart the streaming pipeline and SHALL expose the reconnect attempt status so instrumentation can observe it.

#### Scenario: Device disconnects unexpectedly

- **WHEN** the USB pipeline reports a disconnect error
- **THEN** the controller emits `EnterIdlePending`, waits the backoff, and retries the streaming setup
- **AND THEN** the controller reports the reconnect attempt via tracing before signaling success or failure

### Requirement: Lifecycle actions exposed to consumers

The controller SHALL expose a documented `SessionAction` enum and a callback interface that allows `usb-streaming` to start/stop streams based on lifecycle events without sharing mutable state.

#### Scenario: Lifecycle drives USB streaming

- **WHEN** the controller action is `Wake`
- **THEN** the streaming module starts color/depth loops via the provided callback
- **WHEN** the action is `EnterStandby`
- **THEN** the streaming module stops loops and clears buffers
