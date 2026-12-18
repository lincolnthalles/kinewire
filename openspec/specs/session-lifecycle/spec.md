# Session Lifecycle

## Purpose

Define how the daemon tracks client demand, applies the idle timeout, enters standby, wakes, and recovers from device failures so power and streaming behavior stay consistent.

## Requirements

### Requirement: Client demand drives power state

The daemon SHALL drive power and streaming state from PipeWire client activity (see pipewire-provider).

#### Scenario: Last client leaves

- **WHEN** no clients remain for the idle timeout
- **THEN** the daemon enters standby

### Requirement: Idle timeout is configurable and debounced

The daemon SHALL use an idle timeout of 4 seconds and SHALL cancel a pending standby when a client returns before the timeout elapses.

#### Scenario: Client returns during the idle window

- **WHEN** the last client disconnects and a new client connects before the idle timeout elapses
- **THEN** the daemon stays active and does not enter standby

#### Scenario: Idle threshold reached

- **WHEN** zero active PipeWire clients are observed continuously for the idle timeout
- **THEN** the daemon enters standby
- **AND THEN** it records the standby transition in the lifecycle log

### Requirement: Standby minimizes runtime work

In standby the daemon SHALL stop Kinect streaming, release the Kinect device, and SHALL NOT process new image data.

#### Scenario: Daemon is in standby

- **WHEN** standby is active
- **THEN** Kinect streaming is stopped
- **AND THEN** the Kinect device is released
- **AND THEN** no frames are ingested or decoded

### Requirement: Device connects lazily on client demand

The daemon SHALL NOT connect to the Kinect device while no client demands frames.

#### Scenario: Startup with no clients

- **WHEN** the daemon starts and no PipeWire client is active
- **THEN** the daemon does not connect to the Kinect device
- **AND THEN** it logs `No active PipeWire clients at startup: entering standby until demand appears`

### Requirement: New client demand wakes streaming

The daemon SHALL leave standby and reinitialize Kinect streaming when a new PipeWire client becomes active.

#### Scenario: Client connects during standby

- **WHEN** at least one PipeWire client becomes active during standby
- **THEN** the daemon reconnects to the Kinect device
- **AND THEN** Kinect streaming is reinitialized
- **AND THEN** frame delivery resumes without a daemon restart

### Requirement: Standby stops streams after the provider frame-buffer clear

On entering standby the daemon SHALL stop Kinect streams only after the PipeWire provider has cleared its frame buffer (see pipewire-provider).

#### Scenario: Standby ordering

- **WHEN** the daemon enters standby
- **THEN** Kinect streaming stops only after the provider has cleared its frame buffer

### Requirement: Controlled reconnect loop

On device disconnect or error the daemon SHALL wait a backoff of 3 seconds before restarting the streaming pipeline, SHALL log each attempt, and SHALL abort the backoff when shutdown is requested.

#### Scenario: Device disconnects unexpectedly

- **WHEN** the USB pipeline reports a disconnect or error
- **THEN** the daemon logs `Device session ended: <reason>. Retrying in <n>s…`
- **AND THEN** it waits the backoff and retries streaming setup

#### Scenario: Wake connect fails

- **WHEN** reconnecting to the Kinect device after wake fails
- **THEN** the daemon logs `Device session ended: <reason>. Retrying in <n>s…`
- **AND THEN** it waits the backoff and retries

#### Scenario: Failure returns to standby without demand

- **WHEN** a device failure ends the color session and no client demands frames after the reconnect backoff
- **THEN** the daemon stays in standby without reconnecting
- **AND THEN** later client demand wakes it and retries streaming setup

#### Scenario: Shutdown during reconnect backoff

- **WHEN** shutdown is requested while the daemon is waiting in a reconnect backoff
- **THEN** the daemon aborts the remaining backoff and exits promptly without retrying

### Requirement: Every session exit logs completion and stream teardown

Leaving an active color session SHALL log `Session complete: <n> JPEG frames.` before stopping Kinect streams, and SHALL log `Streams stopped` when stopping succeeds, regardless of whether the exit is standby, shutdown, or disconnect.

#### Scenario: Standby exit logs completion

- **WHEN** the daemon enters standby from an active session
- **THEN** it logs `Session complete: <n> JPEG frames.` before stopping Kinect streams
- **AND THEN** it logs `Streams stopped` after the stop succeeds

#### Scenario: Shutdown exit logs completion

- **WHEN** the daemon shuts down from an active session
- **THEN** it logs `Session complete: <n> JPEG frames.` before stopping Kinect streams
- **AND THEN** it logs `Streams stopped` after the stop succeeds

#### Scenario: Disconnect exit logs completion

- **WHEN** the color frame channel closes during an active session
- **THEN** it logs `Session complete: <n> JPEG frames.` before stopping Kinect streams
- **AND THEN** it logs `Streams stopped` after the stop succeeds

### Requirement: Graceful shutdown on interrupt

On SIGINT the daemon SHALL stop the color session, release device resources, and exit, logging the shutdown.

#### Scenario: User presses Ctrl-C

- **WHEN** the daemon receives SIGINT
- **THEN** it logs `Ctrl-C received — shutting down after current frame…`
- **AND THEN** it stops the color session and releases device resources
- **AND THEN** it logs `Kinewire Stopped.` and exits
