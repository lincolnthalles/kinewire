## Context

`main.rs` is currently the sole owner of CLI parsing, capture-mode wiring, lifecycle state transitions, and the USB + PipeWire streaming loops. This violates `.agent/docs/STANDARDS.md`’s emphasis on keeping `main.rs` as a thin wiring layer and makes it impossible to reason locally about idle/standby behavior, reconnect logic, or the hottest frame delivery loop without touching unrelated CLI guards.

## Goals / Non-Goals

**Goals:**

- Split lifecycle orchestration, USB streaming, and PipeWire delivery into focused modules so each has a single responsibility and Hourglass-shaped APIs.
- Keep the hottest loop (frame decoding → PipeWire handoff) performant by minimizing memory copies, avoiding unnecessary locking, and keeping async boundaries explicit.
- Preserve the existing CLI experience, tracing surface, and runtime behavior while enabling future tests and features to reuse the same primitives.

**Non-Goals:**

- Rewriting the protocol, USB parser, or PipeWire negotiation logic beyond what is required to plug into the new modules.
- Introducing new dependencies or major runtime knobs without measurement-backed justification.

## Decisions

- **Dedicated lifecycle controller module**: create a `session_lifecycle` module that owns the `SessionState`, idle/standby timing, and reconnection policy so `main.rs` only calls `run_session` through a lean entrypoint. This keeps control flow centralized, lets unit tests target the state machine, and honors the standard’s call to push `if`s up and `for`s down.
- **USB streaming as a service with a clear API**: encapsulate USB color/depth loop setup, teardown, and MJPEG gating in a `usb_streaming` module that exposes `start_stream` / `stop_stream` with minimal async boundaries. The module ensures the newest decoded frame is always cached without duplicating buffer management in both daemon and capture CLI paths, keeping the hottest loop localized for performance tuning.
- **PipeWire provider hooks by capability**: refactor `pw` so it consumes the streaming output via a callback/trait that signals client activity and accepts pre-decoded buffers. This lets the PipeWire path stay lean (no shared mutable state beyond necessary channels) and keeps the idle-power logic reactive to actual downstream demand.
- **CLI and just tasks reuse lifecycle streaming**: `main.rs` and `run_capture_mode` will call into the new lifecycle/streaming modules rather than duplicating `run_device_session`, ensuring all entry points benefit from the same optimizations and instrumentation.
- **Instrumentation boundaries stay unchanged**: tracing spans for startup, reconnection, and shutdown remain, but the new modules expose hooks so that logging and metrics align with the new structure without reworking the emitted messages.

## Risks / Trade-offs

- [Risk] Refactoring multiple tight modules simultaneously could introduce regressions in idle/standby behavior → **Mitigation:** add focused integration tests covering idle transitions and capture mode while steering critical logic through shared helpers.
- [Risk] Moving the frame delivery loop may surface new synchronization challenges → **Mitigation:** keep async boundaries explicit, favor `Mutex`/`Arc` only where necessary, and benchmark the new hot path before relaxing any constraints.
- [Risk] Modularizing may tempt extra abstractions that conflict with the standards → **Mitigation:** only introduce helper functions when they reduce duplication; keep module APIs minimal and documented.

## Migration Plan

1. Implement `session_lifecycle` and `usb_streaming` modules, wiring existing `run_device_session` logic through them while keeping the old entrypoints temporarily intact.
2. Update `main.rs`, `run_capture_mode`, and any test helpers to use the new APIs and remove leftover duplication.
3. Verify CLI capture mode, daemon startup, and reconnection behaviors via existing tests plus new unit tests for the lifecycle state machine.
4. Confirm `cargo fmt`, `cargo clippy`, and `cargo test --all-features` pass, ensuring the new modules align with the standards.

## Open Questions

- Should the lifecycle controller expose hooks for additional telemetry (e.g., idle timer events) beyond the tracing spans already in place?
- Do any downstream tests rely on the current structure of `run_device_session` that will need refactoring once the new modules are wired?
