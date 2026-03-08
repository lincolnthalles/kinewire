# Purpose

Define how the CLI entrypoint, capture mode, and just-based commands should wire into the refactored lifecycle and streaming layers without duplicating behavior or losing observability.

## ADDED Requirements

### Requirement: CLI entrypoint remains hourglass-shaped

`main.rs` SHALL focus on parsing CLI arguments, instantiating shared services (lifecycle controller, USB streaming, PipeWire provider), and handling global signals, while delegating actual session work to the new modules.

#### Scenario: Daemon startup path

- **WHEN** the user runs `kinewire` without flags
- **THEN** `main.rs` parses arguments, initializes tracing, wires `session_lifecycle::run`, and awaits completion
- **AND THEN** control flow stays in `main.rs` only long enough to manage startup and shutdown wiring

### Requirement: Capture mode reuses lifecycle/streaming abstractions

`run_capture_mode` SHALL call the same lifecycle and USB streaming primitives to capture a single frame so CLI capture behavior does not drift from daemon behavior.

#### Scenario: `--capture` path

- **WHEN** `run_capture_mode` is invoked
- **THEN** it starts the streaming module through the lifecycle controller, reads one frame, and tears down the session without re-implementing timers or reconnect logic
- **AND THEN** any errors bubble up with contextual messages for the CLI

### Requirement: Instrumentation and logging stay consistent

Instrumentation hooks and tracing spans (startup, reconnect, shutdown) SHALL be emitted from the new modules but preserve the same names and structure so existing dashboards and logs continue to work.

#### Scenario: Reconnection logging

- **WHEN** the lifecycle controller initiates a reconnect
- **THEN** it emits the same `Device session ended` and `Retrying in…` logs via tracing spans that include the same field values
- **AND THEN** instrumentation consumers see no change in span shape

### Requirement: Tests share new modules

Integration and unit tests in `tests/` SHALL instantiate the lifecycle and streaming modules directly instead of depending on `main.rs`, enabling precise control over the hottest loop during testing.

#### Scenario: Lifecycle unit tests

- **WHEN** a test drives the state machine through idle transitions
- **THEN** it calls the controller APIs directly and inspects the returned `SessionAction` without invoking the CLI
- **AND THEN** the hottest loop can be mocked or stubbed for deterministic behavior
