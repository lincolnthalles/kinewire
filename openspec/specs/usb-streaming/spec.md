# USB Streaming

## Purpose

Define the USB capture-loop lifecycle for Kinect color streaming: start and stop the loop, keep ingest running through decode failures, and report initialization errors with context.

## Requirements

### Requirement: Color capture-loop lifecycle

The daemon SHALL start the color capture loop when streaming is requested and stop it when streaming ends. Device transfer state and interface settings are managed by usb-transfer (see usb-transfer).

#### Scenario: Streaming starts and stops

- **WHEN** the lifecycle requests streaming
- **THEN** color ingest starts and frames flow to the PipeWire provider
- **WHEN** stop is requested
- **THEN** the color loop stops and device resources are released without panicking

### Requirement: Decode failure does not stop the capture loop

If a frame fails to decode, the capture loop SHALL continue ingesting and SHALL NOT trigger reconnect or reset the PipeWire provider.

#### Scenario: Corrupt frame during streaming

- **WHEN** a frame fails to decode
- **THEN** the capture loop keeps running
- **AND THEN** no reconnect starts unless the device disconnects
- **AND THEN** what is presented is decided by the provider (see pipewire-provider)

### Requirement: Streaming initialization errors carry context

The daemon SHALL return an error identifying the initialization step that failed.

#### Scenario: Capture-mode startup failure

- **WHEN** streaming initialization fails in capture mode
- **THEN** the error names the failed step
- **AND THEN** the CLI reports it and exits (see frame-capture)

#### Scenario: Daemon-mode startup failure

- **WHEN** streaming initialization fails in daemon mode
- **THEN** the error names the failed step
- **AND THEN** the daemon retries after the reconnect backoff (see session-lifecycle)
