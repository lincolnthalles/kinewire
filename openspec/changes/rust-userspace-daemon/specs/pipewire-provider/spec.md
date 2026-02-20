## ADDED Requirements

### Requirement PW-1: Register Camera Nodes

The daemon MUST register as a PipeWire provider, exposing two separate camera nodes (Color and Depth).

#### Scenario: Provider Initialization

- **WHEN** the daemon connects to the PipeWire server
- **THEN** it creates two nodes advertising `video/x-jpeg` (Color) and `video/x-raw`, `format=Y11BPACK` (Depth).

### Requirement PW-2: Buffer Negotiation and Delivery

The daemon MUST prefer DMA-BUF delivery to PipeWire consumers when negotiated, and MUST fall back to shared-memory buffers when DMA-BUF is unavailable.

#### Scenario: Client Connection

- **WHEN** an application (like OBS) connects to the Color or Depth node
- **THEN** the daemon negotiates buffer sharing
- **AND THEN** uses DMA-BUF if supported by both sides
- **AND THEN** otherwise falls back to shared-memory transport while preserving stream correctness.

### Requirement PW-3: Node Registration Stability

PipeWire node lifecycle MUST be robust during daemon restarts and device reconnects.

#### Scenario: Device Reconnect

- **WHEN** the sensor disconnects and later reconnects while the daemon is running
- **THEN** the daemon restores streaming and ensures Color and Depth nodes are available again without requiring a daemon restart.
