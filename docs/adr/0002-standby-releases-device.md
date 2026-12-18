# ADR 0002: Release the Kinect device during standby

- Status: Accepted
- Date: 2026-12-13

## Context

The daemon exposes a PipeWire `Video/Source` that stays registered while no client consumes
frames. Today standby stops Kinect streaming but keeps the USB device open and the interfaces
claimed. Keeping the device open makes wake cheap, but it holds USB state and device activity
while the camera is unused.

## Decision

Standby releases the Kinect device. The daemon connects lazily when a client first demands
frames, reads calibration at each connect, and starts a new color session. Wake reconnects
instead of resuming an already-open device. The PipeWire source remains registered so clients
can still discover it during standby.

Device teardown is explicit and asynchronous. `Drop` only aborts the capture task because Rust
`Drop` cannot await USB control transfers; every production path calls the async stop.

## Consequences

- Idle standby no longer holds USB interfaces or runs device activity.
- Wake pays a reconnect and a calibration read, and can fail if the device is absent or busy.
- A failed wake connect goes through the existing three-second reconnect loop.
- The daemon loop splits: one loop owns client demand and reconnect, one loop owns a single
  connected color session.
- Standby and disconnect clear the provider frame buffer before stopping Kinect streams. The
  clear call returns only after the provider's frame handoff records a clear point that discards
  queued frames; the presenter applies the reset before any presentation that has not already
  begun, and the inactivity window restarts at the clear timestamp. A frame already being
  presented by the PipeWire process callback may finish presenting.

## Alternatives considered

- Keep the device claimed while streaming stops (the previous behavior): faster wake, but keeps
  USB interfaces and device state while unused.
- Release the device only after a delay: reduces thrash for short client gaps, but adds timer
  state and a second standby path.
- Suspend the device without releasing interfaces: keeps wake fast, but does not meet the goal of
  releasing the device.
