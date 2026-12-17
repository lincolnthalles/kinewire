# USB Transfer

## Purpose

Define how the daemon initializes Kinect V2 USB state, sends control commands, and sustains streaming reliably on Linux usbfs.

## Requirements

### Requirement USB-1: Device Discovery and Interface Claiming

The daemon MUST discover Kinect V2 devices by VID/PID and claim the control/color and depth interfaces.

#### Scenario: Startup Device Bringup

- **WHEN** the daemon starts a device session
- **THEN** it locates `0x045e:0x02d8` or `0x045e:0x02c4`
- **AND THEN** it opens the device and claims interface `0` (control/color) and `1` (depth). It uses interface `1` to control the IR alt setting.

### Requirement USB-2: USB3 Link Initialization Sequence

The daemon MUST execute the Kinect USB3 wake and power-state setup sequence before streaming.

#### Scenario: Link Setup

- **WHEN** interfaces are claimed
- **THEN** it performs `SET_ISOCH_DELAY` and power-state setup (`SET_SEL` best-effort, `SET_FEATURE` U1/U2)
- **AND THEN** it sets IR interface alt setting to `0`
- **AND THEN** it applies function suspend state for the video interface.

### Requirement USB-3: Command Transport over usbfs Quirk

The daemon MUST tolerate Linux usbfs Bulk OUT timeout behavior while still validating command completion.

#### Scenario: Command Submission

- **WHEN** a command is sent on endpoint `0x02` and OUT completion times out
- **THEN** the daemon treats the timeout as expected behavior
- **AND THEN** it reads completion on endpoint `0x81`
- **AND THEN** it validates the response magic (`0x0A6FE000`) before continuing.

#### Scenario: Failed IN Transfer Diagnostics

- **WHEN** an IN transfer on endpoint `0x81` reports an error after receiving bytes
- **THEN** the daemon logs the received length and completion data before failing the command.

### Requirement USB-4: Command Sequence Handling

The daemon MUST keep command sequencing stable and support fixed-sequence commands for compatibility.

#### Scenario: Mixed Command Families

- **WHEN** regular commands are sent
- **THEN** the daemon increments command sequence and resynchronizes on mismatch.
- **WHEN** an LED command family command is sent
- **THEN** the daemon uses the fixed sequence value the device requires.

#### Scenario: Endpoint Open Failure Before Submission

- **WHEN** opening the command endpoints fails before a command is submitted
- **THEN** the daemon does not consume a command sequence value, so the next command reuses it.

### Requirement USB-5: Runtime Device Control

The daemon MUST control Kinect streaming state during a session: video transfer function, IR interface alt setting, and status LED.

#### Scenario: Session Start/Stop

- **WHEN** a session starts
- **THEN** video transfer function is enabled
- **AND THEN** the status LED is enabled when the device accepts it.
- **AND THEN** IR interface alt setting is `1`.
- **WHEN** the session stops
- **THEN** streaming stops and IR alt setting, video transfer function, and status LED are disabled.
