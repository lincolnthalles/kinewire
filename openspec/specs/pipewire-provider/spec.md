# Purpose

Define how the daemon publishes Kinect color frames to PipeWire as a camera source that OBS/WebRTC clients can consume reliably.

> **Parked: IR source (2026-02-26)** — A second `Video/Source` node for depth/IR (`Kinect V2 IR`, GRAY16_LE, 512×424@30) was designed but is blocked because `nusb` lacks isochronous transfer support for EP 0x84. See `openspec/changes/add-ir-camera-device/` for full design and findings.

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

### Requirement PW-3: Mappable Buffer Delivery

The daemon MUST request mappable PipeWire buffers and write decoded frames into mapped memory.

#### Scenario: Active Consumer

- **WHEN** the stream transitions `Paused -> Streaming`
- **THEN** the daemon dequeues output buffers
- **AND THEN** writes decoded frame bytes into mapped data slices
- **AND THEN** publishes chunk metadata (`offset`, `stride`, `size`) for each frame.

### Requirement PW-4: Graph Driving

The daemon MUST keep process callbacks advancing at camera framerate while clients are connected.

#### Scenario: Process Triggering

- **WHEN** the stream is configured as a driver stream
- **THEN** a periodic trigger drives processing at approximately 30 fps.

### Requirement PW-5: Backpressure Safety

The daemon MUST avoid unbounded growth when PipeWire is slower than USB ingest.

#### Scenario: Consumer Lag

- **WHEN** no free PipeWire buffers or no new frames are available
- **THEN** the daemon emits empty chunks or drops stale queued frames
- **AND THEN** keeps the stream alive without crashing.

### Requirement: PW-6 Client Activity Signal

The PipeWire provider MUST expose whether at least one downstream client is actively consuming the stream so lifecycle orchestration can apply idle power management.

#### Scenario: Client begins consuming stream

- **WHEN** the PipeWire stream transitions to an active consumer state
- **THEN** the provider reports active-client status to the daemon lifecycle controller.

#### Scenario: Last active client disconnects

- **WHEN** the PipeWire stream no longer has active consumers
- **THEN** the provider reports inactive-client status to the daemon lifecycle controller.

### Requirement: PW-7 Provider Availability During Device Standby

The PipeWire provider MUST remain registered and discoverable while Kinect hardware streaming is in standby.

#### Scenario: Standby with no clients

- **WHEN** the daemon enters standby
- **THEN** the `Video/Source` node remains present in PipeWire
- **AND THEN** new clients can discover and connect to trigger wake.

### Requirement: PW-8 First Visible Frame MUST Be Valid After Startup or Wake

The PipeWire provider MUST suppress frame output after initial startup and after standby wake until at least one frame decodes successfully.

#### Scenario: Initial startup with early corrupt frames

- **WHEN** the daemon starts and initial JPEG frames are corrupted
- **THEN** the provider emits no visible frame chunks for those corrupted frames
- **AND** the first emitted frame is a successfully decoded frame

#### Scenario: Wake from standby with early corrupt frames

- **WHEN** the daemon wakes from standby and early frames are corrupted
- **THEN** the provider emits no visible frame chunks for those corrupted frames
- **AND** the first emitted frame after wake is a successfully decoded frame

### Requirement: PW-9 In-Stream Tearing Prevention Remains Active

After first-frame gating completes, the provider MUST continue using last-good-frame fallback for transient decode failures during active streaming.

#### Scenario: Corrupt frame during active stream

- **WHEN** streaming is already active and a frame decode fails
- **THEN** the provider falls back to the last successfully decoded frame
- **AND** stream continuity is preserved without visible tearing spikes

### Requirement: PW-10 Frame Buffer Clear on Standby

The PipeWire provider MUST clear its internal frame buffer when the daemon transitions to standby state.

#### Scenario: Standby transition clears frame buffer

- **WHEN** the daemon transitions to standby state
- **THEN** the `last_frame` buffer is cleared to black (all zeros)
- **AND THEN** subsequent clients connecting see a black frame before fresh frames arrive

#### Scenario: Active streaming preserves frame buffer

- **WHEN** the daemon is actively streaming
- **AND** a corrupted frame is decoded
- **THEN** the last good frame is still displayed (tearing fix preserved)
