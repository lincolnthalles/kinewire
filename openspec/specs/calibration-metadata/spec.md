# Calibration Metadata

## Purpose

Define how the daemon reads and parses Kinect factory calibration metadata for runtime use and diagnostics.

## Requirements

### Requirement CAL-1: Calibration Page Reads

The daemon MUST read the color and depth calibration pages from the attached device during session bringup.

#### Scenario: Initialization Calibration Read

- **WHEN** the daemon connects to the Kinect device for a color session
- **THEN** the daemon reads the color calibration page `0x04` and the depth calibration page `0x03`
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

### Requirement CAL-4: Hardware Calibration Verification

The project MUST provide an opt-in verification of factory calibration against a real device (see CAL-1).

#### Scenario: Opted-In Run Passes Only On Sane Values

- **WHEN** a developer runs `just test-hardware-calibration` with a Kinect V2 attached and its interfaces free
- **THEN** the run reads calibration (see CAL-1) without starting color streaming, publishing frames, or managing services
- **AND THEN** the run passes only when every parsed float is finite, every focal value is greater than 0 and less than 10000, color principal points lie within the 1920×1080 color frame, and depth principal points lie within the 512×424 depth frame
- **AND THEN** the run prints the parsed values for inspection

#### Scenario: Opted-In Run Fails Fast When The Device Cannot Be Claimed

- **WHEN** no Kinect V2 is attached or another process holds the device
- **THEN** the run fails with a nonzero exit and connection context instead of passing
- **AND THEN** the run does not stop, start, or otherwise manage the kinewire service

#### Scenario: Default Suite Excludes The Hardware Run

- **WHEN** the default test suite runs on any host, including one with a device attached
- **THEN** the hardware verification does not run
