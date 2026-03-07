## ADDED Requirements

### Requirement: Expose IR camera source

The daemon SHALL expose the Kinect 2 IR stream as a second PipeWire `Video/Source` node that clients can consume alongside the color stream without disrupting it.

#### Scenario: IR node is discoverable

- **WHEN** the daemon starts
- **THEN** it registers a PipeWire node named `Kinect V2 IR` with `GRAY16_LE` caps at `512x424` @ `30/1`
- **AND THEN** the node is discoverable alongside `Kinect V2 Color`

#### Scenario: IR frames are delivered

- **WHEN** a client connects to `Kinect V2 IR` and the USB streams are active
- **THEN** the daemon reads isochronous packets from EP 0x84, assembles frames via `DepthParser`, unpacks Y11BPACK to GRAY16_LE, and delivers frames to the IR node
- **AND THEN** clients can attach or detach independently of the color source

#### Scenario: Color stream remains active when IR stream is toggled

- **WHEN** the IR stream starts or stops while color clients remain connected
- **THEN** the color node continues streaming unchanged (frames still delivered, idle tracking unaffected)

### Requirement: IR stream activates on client demand

The daemon SHALL deliver IR frames to the PipeWire node only when at least one client is connected to it. The underlying USB depth stream is always started/stopped as a unit with color (via `start_streaming()` / `stop_streaming()`); only PipeWire frame delivery is demand-driven.

#### Scenario: No IR client connected

- **WHEN** the daemon is running and no client is connected to `Kinect V2 IR`
- **THEN** depth frames from EP 0x84 are discarded (not forwarded to PipeWire)
- **AND THEN** the color stream lifecycle remains unchanged

#### Scenario: IR client disconnects

- **WHEN** the last client disconnects from `Kinect V2 IR`
- **THEN** IR frame delivery stops (frames discarded)
- **AND THEN** color streaming continues if color clients are still connected

### Requirement: Y11BPACK to GRAY16_LE unpacking

The daemon SHALL convert raw 11-bit packed depth/IR frames (352,000 bytes, 217,088 pixels) to GRAY16_LE (434,176 bytes) before delivering them to PipeWire.

#### Scenario: Frame conversion

- **WHEN** `DepthParser` produces a complete Y11BPACK frame
- **THEN** the unpacker extracts each 11-bit sample and writes it as a 16-bit LE value
- **AND THEN** the resulting buffer is exactly `512 * 424 * 2` bytes
