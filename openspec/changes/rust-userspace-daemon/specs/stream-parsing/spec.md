## ADDED Requirements

### Requirement PARSE-1: Color Stream Parsing

The daemon MUST parse the incoming bulk transfers to extract valid JPEG frames.

#### Scenario: Color Packet Reception

- **WHEN** a bulk payload is received from the color endpoint
- **THEN** the daemon strips the `kinect2_color_header` and verifies the `0x42424242` magic bytes
- **AND THEN** concatenates payloads until the frame is complete (indicated by a short bulk transfer or footer).

### Requirement PARSE-2: Depth Stream Parsing

The daemon MUST parse the incoming isochronous transfers to extract uncompressed `Y11BPACK` depth frames.

#### Scenario: Depth Packet Reception

- **WHEN** an isochronous payload is received from the depth endpoint
- **THEN** the daemon verifies the `kinect2_depth_footer` (checking `sequence` and `subsequence` to ensure frame alignment)
- **AND THEN** reconstructs the frame, discarding any payloads if a sequence mismatch occurs.

### Requirement PARSE-3: Parser Resynchronization

The daemon MUST recover parser alignment after packet corruption or sequence discontinuities.

#### Scenario: Sequence Discontinuity

- **WHEN** expected depth sequence/subsequence values do not match observed values
- **THEN** the daemon discards partial frame assembly state
- **AND THEN** resynchronizes on the next valid boundary before publishing subsequent frames.

### Requirement PARSE-4: Fixture-Based Parser Validation

The stream parser MUST be testable with captured payload fixtures in addition to live hardware streams.

#### Scenario: Offline Replay Test

- **WHEN** captured Color or Depth payload fixtures are replayed through parser tests
- **THEN** the parser reproduces valid frame boundaries and expected frame counts without live USB access.
