## ADDED Requirements

### Requirement: Device Claiming

The daemon MUST exclusively claim the Kinect V2 USB interfaces required for control, color, and depth streams using the `nusb` crate.

#### Scenario: Daemon Startup

- **WHEN** the daemon starts
- **THEN** it must locate the Kinect V2 device (Vendor ID `0x045e`, Product ID `0x02d8` or `0x02c4`)
- **AND THEN** successfully claim the necessary interfaces without kernel driver interference (detaching generic drivers if necessary).

### Requirement: Command Sequences

The daemon MUST send the correct `REQUEST_MAGIC` initialization sequences to start the depth and color streams.

#### Scenario: Stream Initialization

- **WHEN** preparing to receive video data
- **THEN** the daemon pushes `KCMD_SET_STREAMING` (Color) and `KCMD_START_DEPTH` (Depth) commands
- **AND THEN** verifies the `RESPONSE_MAGIC` from the device.

### Requirement: Async USB Transfers

The daemon MUST handle bulk (Color) and isochronous (Depth) transfers asynchronously.

#### Scenario: Continuous Streaming

- **WHEN** streams are active
- **THEN** the daemon maintains a queue of asynchronous bulk and isochronous requests to ensure no frames are dropped due to transfer stalls.
