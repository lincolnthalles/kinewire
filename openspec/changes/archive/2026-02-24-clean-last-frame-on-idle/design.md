## Context

The PipeWire provider (`pw.rs`) maintains a `last_frame` buffer to prevent visual tearing when corrupted JPEG frames arrive during active streaming. When decode fails, the last good frame is displayed instead. This works well during streaming but persists when the daemon enters standby.

Currently, `main.rs` manages idle state transitions via `SessionAction::EnterStandby` but has no mechanism to notify the PipeWire provider to clear its internal state.

## Goals / Non-Goals

**Goals:**

- Clear `last_frame` buffer when daemon enters standby
- Preserve tearing fix during active streaming
- New clients see black frame initially, not stale frame

**Non-Goals:**

- Changing the tearing recovery mechanism
- Adding new CLI flags or configuration
- Modifying USB/Parser layers

## Decisions

### Add `clear_frame_buffer()` method to ColorSource

**Rationale**: The `last_frame` lives in `UserData` inside the PipeWire thread. We need a thread-safe way to signal the PipeWire thread to clear it. Alternatives:

- Shared mutex on `last_frame`: Adds contention on every frame decode
- Channel message: Overkill for a one-way signal
- Atomic flag checked in process callback: Simple, minimal overhead

**Chosen approach**: Add an `AtomicBool` flag to signal "clear on next process". The PipeWire process callback checks this flag and clears `last_frame` to black if set.

### Clear during EnterStandby action

**Rationale**: The `EnterStandby` action in `main.rs` is the cleanest integration point. It already stops Kinect streaming, so clearing the frame buffer at the same time is natural.

## Risks / Trade-offs

- **Risk**: Race condition if new frame arrives between flag set and clear
  - **Mitigation**: Flag is checked at start of process callback before any frame handling; frame is cleared to black, so even if race occurs, result is acceptable
