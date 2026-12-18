# USB Streaming

## Purpose

Define the color stream lifecycle: ordered start and stop, rollback of a failed start, cleanup on every exit path, and keeping ingest running through decode failures. Only color streaming is implemented; depth streaming is not implemented.

## Requirements

### Requirement: Color stream lifecycle

The daemon SHALL own the color stream lifecycle in one place: start starts color streaming and frame ingest; stop halts frame ingest and attempts every teardown step. Device transfer state and interface settings are managed by usb-transfer (see usb-transfer).

#### Scenario: Streaming starts and stops

- **WHEN** the lifecycle requests streaming
- **THEN** color ingest starts and frames flow to the PipeWire provider
- **WHEN** stop is requested
- **THEN** frame ingest stops and every teardown step is attempted even if an earlier step fails
- **AND THEN** the first teardown failure is reported if any step fails

#### Scenario: Stream dropped without stop

- **WHEN** a running color stream is dropped without an explicit stop
- **THEN** frame ingest stops
- **AND THEN** the daemon logs that USB teardown was skipped

### Requirement: Failed start rolls back

A color stream start that fails partway SHALL undo the completed start steps in reverse order, log warnings for rollback failures, and return the original start error without flowing frames.

#### Scenario: Start step fails

- **WHEN** a start step fails after earlier steps completed
- **THEN** the completed steps are undone in reverse order
- **AND THEN** no frames are delivered from the failed start

### Requirement: Decode failure does not stop the color stream

If a frame fails to decode, the color stream SHALL continue ingesting and SHALL NOT trigger reconnect or reset the PipeWire provider.

#### Scenario: Corrupt frame during streaming

- **WHEN** a frame fails to decode
- **THEN** the color stream keeps running
- **AND THEN** no reconnect starts unless the device disconnects
- **AND THEN** what is presented is decided by the provider (see pipewire-provider)

### Requirement: Persistent color read errors end the stream

The color stream SHALL retry a transient packet read error with a short backoff and SHALL end after a small bounded number of consecutive read errors. A device disconnect SHALL end the stream immediately. Ending the stream SHALL let the session follow its disconnect handling once.

#### Scenario: Transient read error recovers

- **WHEN** a color packet read fails transiently and a later read succeeds
- **THEN** the color stream continues
- **AND THEN** no disconnect sequence starts

#### Scenario: Persistent read errors end the stream

- **WHEN** color packet reads fail consecutively beyond the retry budget
- **THEN** the color stream ends and the session follows its disconnect handling once
- **AND THEN** retries wait the backoff so read-error warnings do not repeat in a tight loop

#### Scenario: Device disconnects mid-stream

- **WHEN** the device disconnects while color frames are streaming
- **THEN** the color stream ends immediately
- **AND THEN** the session follows its disconnect handling once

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
