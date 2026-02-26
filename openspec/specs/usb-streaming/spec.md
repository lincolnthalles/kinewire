# Purpose

Describe the USB-managed pipeline responsible for enabling/disabling color+depth loops, buffering decoded MJPEG frames, and presenting them to the PipeWire provider without leaking state.

> **Parked: depth/IR read loop (2026-02-26)** — A `start_depth_loop()` for isochronous EP 0x84 reads was designed but is blocked because `nusb` 0.2.2 only exposes Bulk and Interrupt transfer APIs. The existing `DepthParser` is ready; only the USB transport layer is missing. See `openspec/changes/add-ir-camera-device/`.

## ADDED Requirements

### Requirement: USB stream lifecycle management

The USB streaming module SHALL provide `start_streaming` and `stop_streaming` APIs that perform calibration reads, enable transfer functions, and configure both color and depth interfaces before signaling readiness.

#### Scenario: Streaming starts cleanly

- **WHEN** lifecycle action requests a wake
- **THEN** USB streaming enables video transfer functions, configures IR alt settings, and starts both color and depth streams
- **AND THEN** it returns a live `ColorLoop` that exposes decoded frames
- **WHEN** stop is requested
- **THEN** it disables transfer functions and releases device resources without panicking

### Requirement: Last-good-frame gating for downstream hot path

The module SHALL cache the most recent successfully decoded MJPEG frame and expose it to PipeWire via a lock-free sender channel so the hottest loop remains a single memory copy per frame.

#### Scenario: Delivering a frame to PipeWire

- **WHEN** a new JPEG frame decodes successfully
- **THEN** the module updates the cached frame and forwards it to the PipeWire channel in one try-send
- **AND THEN** downstream consumers read from the channel without blocking the USB thread

### Requirement: Handle corrupt frames without dropping the stream

If decoding fails, USB streaming SHALL continue emitting the last cached frame and SHALL avoid resetting the PipeWire provider, preserving continuity.

#### Scenario: Corrupt frame occurs during streaming

- **WHEN** the decoder returns an error for a frame
- **THEN** the module refrains from emitting the corrupt frame and re-sends the last good frame
- **AND THEN** the stream keeps running without entering reconnect loop unless the device disconnects

### Requirement: Safe error propagation for capture mode

Capture mode SHALL reuse the same USB streaming APIs and SHALL gracefully return an error if the device cannot be initialized, providing context for CLI reporting.

#### Scenario: Capture mode startup failure

- **WHEN** `start_streaming` fails during capture mode
- **THEN** the CLI receives a propagated error with context describing which initialization step failed
- **AND THEN** the command exits with a user-friendly message while the daemon keeps retrying in regular mode
