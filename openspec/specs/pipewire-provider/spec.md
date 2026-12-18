# PipeWire Provider

## Purpose

Define how the daemon publishes Kinect color frames to PipeWire as a camera source that OBS/WebRTC clients can consume reliably.

## Requirements

### Requirement PW-1: Camera Source Registration

The daemon MUST register a PipeWire `Video/Source` node for Kinect color output.

#### Scenario: Provider Initialization

- **WHEN** the daemon starts
- **THEN** it creates a color source stream named `Kinect V2 Color`
- **AND THEN** the node is discoverable by PipeWire camera clients.

### Requirement PW-2: Negotiated Raw Video Format

The daemon MUST advertise a concrete raw output format suitable for OBS/WebRTC.

#### Scenario: Format Negotiation

- **WHEN** clients negotiate format
- **THEN** the stream advertises raw `BGRx` at `1920x1080` and `30/1` framerate
- **AND THEN** negotiated buffers are sized for uncompressed frames.

### Requirement PW-3: Frame Delivery

The daemon SHALL deliver decoded frames to PipeWire clients with metadata that matches each frame.

#### Scenario: Active Consumer

- **WHEN** the stream transitions `Paused -> Streaming`
- **THEN** the daemon delivers decoded frame bytes with chunk metadata (`offset`, `stride`, `size`) matching the frame

#### Scenario: Frame Timestamps Advance While Streaming

- **WHEN** the provider presents frames continuously to a connected client
- **THEN** successive presented frames carry increasing presentation timestamps

### Requirement PW-4: Frame Pacing

The daemon SHALL pace frame delivery at approximately the camera framerate while clients are connected.

#### Scenario: Frames Delivered While Client Connected

- **WHEN** a client is connected
- **THEN** frames are delivered at approximately 30 fps

### Requirement PW-5: Backpressure Safety

The daemon MUST avoid unbounded growth when PipeWire is slower than USB ingest. When frames arrive faster than they are consumed, the daemon SHALL drop the oldest queued frames and keep the newest complete frame. Empty chunks carry no visible frame payload.

#### Scenario: Consumer Lag

- **WHEN** no free PipeWire buffers or no new frame are available
- **THEN** the daemon emits an empty chunk or drops stale queued frames
- **AND THEN** keeps the stream alive without crashing.

#### Scenario: Ingest Outruns Consumption

- **WHEN** USB ingest completes frames faster than the daemon forwards and presents them
- **THEN** the oldest queued frames are dropped
- **AND THEN** the newest queued frame is presented rather than stale queued frames

### Requirement PW-6: Client Activity State

The provider SHALL treat the stream as active while at least one client is consuming it and inactive when none remain.

#### Scenario: Client begins consuming

- **WHEN** a client starts consuming the stream
- **THEN** the stream is active

#### Scenario: Last client disconnects

- **WHEN** no clients remain
- **THEN** the provider reports inactive (see session-lifecycle for standby timing)

### Requirement PW-7: Provider Availability During Device Standby

The PipeWire provider MUST remain registered and discoverable while Kinect hardware streaming is in standby.

#### Scenario: Standby with no clients

- **WHEN** the daemon enters standby
- **THEN** the `Video/Source` node remains present in PipeWire
- **AND THEN** new clients can discover and connect.

### Requirement PW-8: First Visible Frame Is Valid After Startup, Wake, or Reconnect

The PipeWire provider MUST suppress visible decoded frame output after initial startup, standby wake, and device reconnect until three consecutive incoming frames each decode successfully. An incoming frame that fails to decode, or that is consumed while no full-size buffer is available, restarts the count; an interval with no incoming frame neither advances nor restarts it. Blackout placeholders (see PW-11) are not decoded frame output.

#### Scenario: Initial startup with early corrupt frames

- **WHEN** the daemon starts and initial JPEG frames are corrupted
- **THEN** the provider emits no visible frame chunks for those corrupted frames
- **AND** the first visible decoded frame appears only after three consecutive frames decode successfully

#### Scenario: Wake from standby with early corrupt frames

- **WHEN** the daemon wakes from standby and early frames are corrupted
- **THEN** the provider emits no visible frame chunks for those corrupted frames
- **AND** the first visible decoded frame after wake appears only after three consecutive frames decode successfully

#### Scenario: A failed frame restarts the count

- **WHEN** two frames decode successfully, a frame then fails to decode, and frames decode successfully again
- **THEN** no visible frame chunk is emitted until three consecutive frames have decoded successfully since the failure

#### Scenario: An empty interval does not restart the count

- **WHEN** two frames decode successfully and no frame arrives on following ticks
- **THEN** no visible decoded frame chunk is emitted for those ticks
- **AND** the next successfully decoded frame is the third consecutive successful decode

### Requirement PW-9: In-Stream Tearing Prevention Remains Active

After first-frame gating completes, when an incoming frame fails to decode, the provider MUST present the last successfully decoded frame in full when a full-size buffer is available, and MUST present no visible frame when no full-size buffer is available.

#### Scenario: Corrupt frame during active stream

- **WHEN** streaming is already active and a frame fails to decode
- **THEN** the provider keeps presenting the last successfully decoded frame
- **AND** stream continuity is preserved

#### Scenario: Decode failure with no full-size buffer available

- **WHEN** streaming is already active, a frame fails to decode, and no full-size buffer is available
- **THEN** the provider presents no visible frame for that tick

#### Scenario: Recovery after blackout

- **WHEN** the stream has blacked out (see PW-11) and a frame fails to decode after first-frame gating
- **THEN** the provider presents the last successfully decoded frame instead of the blackout placeholder

### Requirement PW-10: Frame Buffer Clear on Standby

The PipeWire provider MUST clear its frame buffer when the daemon transitions to standby state so stale frames from the previous session are not presented after wake. Clearing discards frames queued and retained from the ending session; emitting no visible frame while first-frame gating (see PW-8) is pending does not force a client to repaint. Inactivity blackout timing is owned by PW-11.

#### Scenario: Standby transition clears stale frames

- **WHEN** the daemon transitions to standby state
- **THEN** no frame decoded before standby is presented after wake

### Requirement PW-11: Inactive Stream Blackout

After at least one validated frame has been presented since daemon start, the provider SHALL present black after 3 seconds without incoming frame activity (measured from the last incoming frame or most recent buffer clear), and present no new visible frame on later no-frame ticks after that black frame until the next incoming frame arrives or the buffer is cleared. Incoming frames reset the window whether or not they decode; their presentation follows PW-8 and PW-9 (see PW-8, PW-9).

#### Scenario: Stream becomes inactive after presenting frames

- **WHEN** a validated frame has been presented and no frame arrives for 3 seconds
- **THEN** clients receive a black frame
- **AND THEN** the previously decoded frame remains available for decode-failure recovery (see PW-9)

#### Scenario: Corrupt frames do not trigger blackout

- **WHEN** frames continue arriving but fail to decode after the first-frame gate
- **THEN** the provider presents no black frame
- **AND THEN** presentation of those frames follows PW-9 (see PW-9)

#### Scenario: No blackout before the first validated frame

- **WHEN** no validated frame has been presented since daemon start
- **THEN** the inactivity timeout presents no black frame

#### Scenario: Buffer clear restarts the inactivity window

- **WHEN** the frame buffer is cleared after a validated frame has been presented and no frame then arrives for 3 seconds
- **THEN** clients receive a black frame 3 seconds after the clear
