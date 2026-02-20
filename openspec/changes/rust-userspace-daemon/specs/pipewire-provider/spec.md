## ADDED Requirements

### Requirement: Register Camera Nodes

The daemon MUST register as a PipeWire provider, exposing two separate camera nodes (Color and Depth).

#### Scenario: Provider Initialization

- **WHEN** the daemon connects to the PipeWire server
- **THEN** it creates two nodes advertising `video/x-jpeg` (Color) and `video/x-raw`, `format=Y11BPACK` (Depth).

### Requirement: Zero-Copy Delivery

The daemon MUST support DMA-BUF or shared memory delivery to PipeWire consumers when possible.

#### Scenario: Client Connection

- **WHEN** an application (like OBS) connects to the Color or Depth node
- **THEN** the daemon negotiates buffer sharing
- **AND THEN** pushes the parsed frames directly into the negotiated buffers without unnecessary memory copies.
