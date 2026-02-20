## ADDED Requirements

### Requirement CAL-1: Read Device Calibration

The daemon MUST read the factory calibration parameters (intrinsics, extrinsics, P0 tables) from the device upon initialization.

#### Scenario: Reading Calibration Pages

- **WHEN** the device is claimed
- **THEN** the daemon sends `KCMD_READ_DATA_PAGE` requests corresponding to the color, depth, and P0 table parameters.

### Requirement CAL-2: PipeWire Property Exposure

The daemon MUST expose the retrieved calibration parameters as readable string properties (e.g., JSON objects) attached to the PipeWire camera nodes.

#### Scenario: Property Publication

- **WHEN** the PipeWire camera nodes are registered
- **THEN** the daemon attaches a namespaced property (e.g., `kinect2.calibration.json`) containing the parsed focal lengths, shift parameters, and P0 tables.
- **AND THEN** any PipeWire client querying the node's properties can access these values.
