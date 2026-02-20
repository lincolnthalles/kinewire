## ADDED Requirements

### Requirement: Color Stream Parsing

The daemon MUST parse the incoming bulk transfers to extract valid JPEG frames.

#### Scenario: Color Packet Reception

- **WHEN** a bulk payload is received from the color endpoint
- **THEN** the daemon strips the `kinect2_color_header` and verifies the `0x42424242` magic bytes
- **AND THEN** concatenates payloads until the frame is complete (indicated by a short bulk transfer or footer).

### Requirement: Depth Stream Parsing

The daemon MUST parse the incoming isochronous transfers to extract uncompressed `Y11BPACK` depth frames.

#### Scenario: Depth Packet Reception

- **WHEN** an isochronous payload is received from the depth endpoint
- **THEN** the daemon verifies the `kinect2_depth_footer` (checking `sequence` and `subsequence` to ensure frame alignment)
- **AND THEN** reconstructs the frame, discarding any payloads if a sequence mismatch occurs.
