## Context

The daemon currently initializes the Kinect once per session and keeps color/depth streaming active regardless of whether any PipeWire client is consuming frames. This keeps USB reads, JPEG parsing, and decode activity running even when no downstream consumer exists.

The change introduces idle power management driven by PipeWire client activity. The daemon should stop Kinect streaming after 10 seconds without active clients, then stay in a low-CPU standby mode until a client appears again.

Constraints:

- Keep the PipeWire node registered and discoverable while idle, so clients can reconnect without restarting the daemon.
- Avoid flapping (rapid stop/start) when clients briefly disconnect.
- Preserve reconnect behavior already present in the device session loop.

## Goals / Non-Goals

**Goals:**

- Detect active-consumer state from PipeWire stream lifecycle.
- Transition to standby after a continuous 10-second idle window.
- Stop Kinect streaming and USB ingest while in standby to reduce CPU usage.
- Automatically wake and reinitialize Kinect streaming when consumer activity resumes.
- Add clear logs for transitions: active, idle countdown, standby enter, wake.

**Non-Goals:**

- Changing advertised video format, resolution, or framerate.
- Reworking JPEG decode architecture.
- Adding persistent configuration knobs for idle timeout in this change.

## Decisions

### 1) Add a runtime state machine in the session controller

Use explicit states in `src/main.rs` for stream lifecycle orchestration:

- `Active`: Kinect initialized and streaming.
- `IdlePending`: no clients detected, timer running.
- `Standby`: Kinect streams stopped; waiting for demand.

The state machine centralizes policy and prevents ad-hoc branching across USB/PipeWire code.

Alternatives considered:

- Keep implicit boolean flags in loops: rejected due to higher risk of racey transitions.
- Kill/recreate the whole daemon process: rejected as operationally disruptive.

### 2) Surface client activity from PipeWire thread to main loop

Expose a lightweight activity signal from `pw::ColorSource` (e.g., atomic flag or channel notifications) that reflects whether the stream has active consumers (`Streaming` vs non-streaming state transitions).

`src/pw.rs` already receives stream state callbacks; use that as the source of truth for demand.

Alternatives considered:

- Poll PipeWire graph externally with shell/CLI tools: rejected as brittle and expensive.
- Infer demand indirectly from frame queue drain rate: rejected as ambiguous and laggy.

### 3) Stop/start only device streaming in standby transitions

On idle timeout, stop color/depth streams and disable transfer pathways, but keep the PipeWire node and process thread alive.

Wake path reuses existing session initialization steps to avoid duplicating protocol sequencing logic.

Alternatives considered:

- Destroy/recreate PipeWire stream on each idle cycle: rejected because it can break client discovery expectations and adds churn.
- Keep USB loop alive and only skip decode: rejected because USB/parse activity still burns CPU.

### 4) Debounce with fixed 10-second idle window

Use a monotonic timer that starts when client activity drops to zero. Enter standby only if inactivity remains continuous for 10 seconds.

Alternatives considered:

- Immediate standby on disconnect: rejected due to reconnect flapping.
- Longer adaptive timeout: deferred; adds policy complexity without current requirement.

## Risks / Trade-offs

- [Client activity signal is noisy during renegotiation] -> Mitigate with the 10-second debounce and ignore transient state blips shorter than threshold.
- [Wake reinitialization fails due to USB transient errors] -> Mitigate by reusing existing reconnect/backoff behavior and keeping detailed transition logs.
- [Standby transition races with in-flight frame processing] -> Mitigate by sequencing stop operations (stop streams first, then quiesce loops) and tolerating one final in-flight frame.
- [Behavioral mismatch with current PipeWire-provider requirements] -> Mitigate by updating `pipewire-provider` spec scenarios to include idle/standby lifecycle semantics.

## Migration Plan

1. Add client-activity signaling to `src/pw.rs` and expose it via `ColorSource`.
2. Implement state machine and idle timer handling in `src/main.rs`.
3. Refactor device lifecycle calls in `src/usb.rs` usage paths to support repeated stop/start without full daemon restart.
4. Add logs/counters for lifecycle transitions.
5. Validate manually with a consumer connect/disconnect loop and verify reduced CPU usage while idle.
6. Rollback strategy: disable standby transitions and keep current always-on streaming path (single code-path toggle during development).

## Open Questions

- Should standby stop depth stream only, or both depth and color unconditionally? (proposal implies both; keep both for maximum savings unless device constraints emerge)
- Do we need a small wake grace period before resuming frame delivery to avoid first-frame churn?
- Should idle timeout become configurable in a future follow-up, or remain fixed at 10 seconds by spec?
