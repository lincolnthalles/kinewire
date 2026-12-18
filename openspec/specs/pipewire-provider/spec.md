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

### Requirement PW-4: Frame Pacing

The daemon SHALL pace frame delivery at approximately the camera framerate while clients are connected.

#### Scenario: Process Triggering

- **WHEN** a client is connected
- **THEN** frames are delivered at approximately 30 fps

### Requirement PW-5: Backpressure Safety

The daemon MUST avoid unbounded growth when PipeWire is slower than USB ingest. When frames arrive faster than they are consumed, the daemon SHALL drop the oldest queued frames and keep the newest complete frame. Empty chunks carry no visible frame payload and are used only for backpressure.

#### Scenario: Consumer Lag

- **WHEN** no free PipeWire buffers or no new frame are available
- **THEN** the daemon emits an empty chunk or drops stale queued frames
- **AND THEN** keeps the stream alive without crashing.

#### Scenario: Ingest Outruns Consumption

- **WHEN** USB ingest completes frames faster than PipeWire consumes them
- **THEN** the oldest queued frames are dropped
- **AND THEN** the newest queued frame is presented rather than stale queued frames

### Requirement PW-6: Client Activity State

The provider SHALL treat the stream as active while at least one client is consuming it and inactive when none remain.

#### Scenario: Client begins consuming

- **WHEN** a client starts consuming the stream
- **THEN** the stream is active

#### Scenario: Last client disconnects

- **WHEN** no clients remain
- **THEN** the stream is inactive

### Requirement PW-7: Provider Availability During Device Standby

The PipeWire provider MUST remain registered and discoverable while Kinect hardware streaming is in standby.

#### Scenario: Standby with no clients

- **WHEN** the daemon enters standby
- **THEN** the `Video/Source` node remains present in PipeWire
- **AND THEN** new clients can discover and connect.

### Requirement PW-8: First Visible Frame Is Valid After Startup or Wake

The PipeWire provider MUST suppress decoded frame output after initial startup and after standby wake until at least one frame decodes successfully. Blackout placeholders (see PW-11) are not decoded frame output.

#### Scenario: Initial startup with early corrupt frames

- **WHEN** the daemon starts and initial JPEG frames are corrupted
- **THEN** the provider emits no visible frame chunks for those corrupted frames
- **AND** the first emitted decoded frame is a successfully decoded frame

#### Scenario: Wake from standby with early corrupt frames

- **WHEN** the daemon wakes from standby and early frames are corrupted
- **THEN** the provider emits no visible frame chunks for those corrupted frames
- **AND** the first emitted decoded frame after wake is a successfully decoded frame

### Requirement PW-9: In-Stream Tearing Prevention Remains Active

After first-frame gating completes, the provider MUST continue presenting the last successfully decoded frame when a transient decode failure occurs.

#### Scenario: Corrupt frame during active stream

- **WHEN** streaming is already active and a frame decode fails
- **THEN** the provider keeps presenting the last successfully decoded frame
- **AND** stream continuity is preserved

### Requirement PW-10: Frame Buffer Clear on Standby

The PipeWire provider MUST clear its frame buffer when the daemon transitions to standby state so stale frames from the previous session are not presented after wake. Inactivity blackout timing is owned by PW-11.

#### Scenario: Standby transition clears stale frames

- **WHEN** the daemon transitions to standby state
- **THEN** frames queued before standby are discarded
- **AND THEN** no frame from before standby is presented after wake

### Requirement PW-11: Inactive Stream Blackout

After at least one validated frame has been presented, the provider SHALL replace the last displayed frame with black after 3 seconds without new frame activity, measured from the last incoming frame or the most recent buffer clear, and SHALL hold black until a fresh frame arrives. Incoming frames that fail to decode SHALL count as activity and SHALL keep the tearing-prevention behavior in PW-9.

#### Scenario: Stream becomes inactive after presenting frames

- **WHEN** a frame has been presented and no new frame arrives for 3 seconds
- **THEN** clients receive a black frame
- **AND THEN** the previously decoded frame remains available for decode-failure recovery

#### Scenario: Corrupt frames do not trigger blackout

- **WHEN** frames continue arriving but fail to decode after the first-frame gate
- **THEN** the provider keeps presenting the last successfully decoded frame
- **AND THEN** the inactivity blackout does not replace it

#### Scenario: Recovery after blackout

- **WHEN** the stream has blacked out and a frame fails to decode
- **THEN** the provider presents the last successfully decoded frame instead of the blackout placeholder
