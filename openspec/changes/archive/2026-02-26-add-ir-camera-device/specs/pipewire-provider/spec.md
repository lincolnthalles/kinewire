## MODIFIED Requirements

### Requirement PW-1: Camera Source Registration

The daemon SHALL register two PipeWire `Video/Source` nodes at startup: one for color output and one for IR output.

#### Scenario: Provider Initialization

- **WHEN** the daemon starts
- **THEN** it creates a color source stream named `Kinect V2 Color` (`video/x-jpeg`, 1920×1080@30)
- **AND THEN** it creates an IR source stream named `Kinect V2 IR` (`GRAY16_LE`, 512×424@30)
- **AND THEN** both nodes are discoverable by PipeWire clients
- **AND THEN** both nodes share the same PipeWire mainloop thread

#### Scenario: IR node demand drives frame delivery

- **WHEN** a client connects to `Kinect V2 IR`
- **THEN** the provider reports active IR demand and begins delivering unpacked GRAY16 frames
- **WHEN** no IR clients remain
- **THEN** the provider reports inactive IR demand and frames from `DepthParser` are discarded
