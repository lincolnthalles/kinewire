# Purpose

Define packet-to-frame parsing behavior for Kinect color/depth USB payload streams.

## Requirements

### Requirement PARSE-1: Color Header Validation

The color parser MUST validate Kinect color packet framing before assembling JPEG payload bytes.

#### Scenario: New Color Frame Packet

- **WHEN** parser is not currently assembling a frame
- **THEN** it requires at least 8 bytes and validates header magic `0x42424242`
- **AND THEN** strips the 8-byte header before appending JPEG data.

### Requirement PARSE-2: Color Frame Boundary Detection

The color parser MUST finalize a frame on short-packet boundary.

#### Scenario: End of JPEG Frame

- **WHEN** a color packet is shorter than `0x8000`
- **THEN** parser emits one complete JPEG frame from accumulated payload bytes.

### Requirement PARSE-3: Parser Robustness on Corruption

Parsers MUST drop invalid fragments and recover on subsequent valid boundaries.

#### Scenario: Bad Color Magic

- **WHEN** color header magic is invalid
- **THEN** parser increments drop counters and skips the packet without panicking.

#### Scenario: Invalid Depth Footer

- **WHEN** depth footer validation fails (`magic/length/subsequence` mismatch)
- **THEN** parser clears partial frame state and waits for next sync boundary.

### Requirement PARSE-4: Testable Parser Behavior

Core parser behavior MUST be covered by unit tests without requiring hardware.

#### Scenario: Offline Tests

- **WHEN** parser test fixtures simulate packet sequences
- **THEN** tests verify frame completion, drop behavior, and resynchronization logic.
