# Calibration Metadata

## Purpose

Define how the daemon reads and parses Kinect factory calibration metadata for runtime use and diagnostics.

## Requirements

### Requirement CAL-1: Calibration Page Reads

The daemon MUST query calibration pages from device command transport during session bringup.

#### Scenario: Initialization Calibration Read

- **WHEN** the daemon connects to the Kinect device for a color session
- **THEN** the daemon sends `KCMD_READ_DATA_PAGE` for color page `0x04` and depth page `0x03`
- **AND THEN** receives fixed-size reply payloads for each page.

#### Scenario: Wake Reconnect Calibration Read

- **WHEN** the daemon reconnects to the Kinect device after wake
- **THEN** the daemon reads calibration again before streaming starts

### Requirement CAL-2: Parsed Calibration Values

The daemon MUST parse raw calibration replies into calibration values.

#### Scenario: Parse Successful Replies

- **WHEN** calibration payloads are available
- **THEN** the daemon parses color intrinsics/distortion and depth intrinsics/distortion parameters
- **AND THEN** exposes parsed values to consumers and logs them.

### Requirement CAL-3: Non-Fatal Calibration Failure

Calibration acquisition failures MUST not prevent stream startup.

#### Scenario: Read or Parse Failure

- **WHEN** calibration read or parse fails
- **THEN** daemon logs a warning
- **AND THEN** continues with stream startup path.
