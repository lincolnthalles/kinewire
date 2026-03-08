## Context

Kinect startup/wake can produce a few corrupted JPEG frames before the stream stabilizes. Today those early frames may still influence displayed output through the normal decode path and fallback behavior. The recent standby-clearing fix removes stale data, but startup/wake still needs an explicit gate so first visible output is a fully valid frame.

## Goals / Non-Goals

**Goals:**

- Ensure first visible frame after startup or wake is based on a valid decode.
- Keep existing in-stream tearing prevention (fallback to `last_frame`) unchanged.
- Use low-overhead synchronization for cross-thread transition flags.

**Non-Goals:**

- Changing parser behavior or USB ingest semantics.
- Adding retries, timeouts, or user-facing configuration for startup gating.
- Reworking PipeWire thread architecture.

## Decisions

1. Add a `waiting_for_valid_first_frame` gate in PipeWire user data.
   - Set it on initial stream setup and on standby clear transitions.
   - While true, decode candidate frames but withhold output chunks until decode succeeds.
   - On first successful decode, publish that frame and clear the gate.

2. Keep tearing fallback active only after gate is cleared.
   - During normal streaming, fallback to `last_frame` still prevents tearing on transient decode failures.
   - During gated startup/wake, do not emit fallback output for invalid first frames.

3. Use optimized atomic ordering for transition signals.
   - Producer-side flag writes use `Release`.
   - Consumer-side checks use `Acquire`/`AcqRel`.
   - Avoid `SeqCst` to reduce synchronization cost in the hot path.

## Risks / Trade-offs

- [Risk] Corrupted frames may persist for longer than expected, delaying visible output. → Mitigation: keep processing loop active and continue consuming queued frames until first valid decode.
- [Risk] Incorrect ordering semantics could miss one transition event. → Mitigation: use one-way latch style (`store(true)` + `swap(false)`) with release/acquire pairing.
- [Trade-off] Slightly more branching in process callback. → Mitigation: gating path is active only during startup/wake windows.
