# Frame Capture

## Purpose

Specify how single-frame capture mode works when the `--capture` flag is provided.

## Requirements

### Requirement: Capture flag triggers single-frame mode

The system SHALL accept a `--capture=<path>` command-line argument to capture a single frame to the specified file path.

#### Scenario: Capture with valid path

- **WHEN** user runs `kinewire --capture=/home/user/frame.jpg`
- **THEN** system connects to Kinect device
- **AND** system captures one valid frame
- **AND** system saves the frame to the specified path
- **AND** system prints success message to stdout
- **AND** system exits with code 0

#### Scenario: Capture with invalid path

- **WHEN** user runs `kinewire --capture=/nonexistent/dir/frame.jpg`
- **AND** the parent directory does not exist
- **THEN** system prints error message to stderr
- **AND** system exits with non-zero code

### Requirement: Capture mode exits after single frame

The system SHALL exit after capturing one frame when `--capture` flag is provided.

#### Scenario: No daemon mode in capture

- **WHEN** user runs `kinewire --capture=/tmp/test.jpg`
- **THEN** system does NOT initialize PipeWire
- **AND** system does NOT enter the main daemon loop
- **AND** system exits after capture completes or fails

### Requirement: Capture preserves frame validation

The system SHALL save only a complete frame that passed parser validation (see stream-parsing).

#### Scenario: Corrupt frame is rejected

- **WHEN** a frame is incomplete or fails parser validation
- **THEN** system continues waiting for a valid frame
- **AND** system does NOT save corrupt frames
- **AND** system does NOT exit until valid frame received or capture timeout expires

### Requirement: Capture provides user feedback

The system SHALL print a success or error message after capture attempt.

#### Scenario: Successful capture output

- **WHEN** frame is successfully saved
- **THEN** system prints "Frame saved to <path>" to stdout

#### Scenario: Failed capture output

- **WHEN** capture fails (device error, write error, timeout)
- **THEN** system prints error description to stderr

### Requirement: Capture mode requires explicit overwrite opt-in

The system SHALL fail to capture if the destination file already exists unless `--overwrite` is supplied.

#### Scenario: Destination exists without overwrite flag

- **WHEN** user runs `kinewire --capture=/tmp/frame.jpg`
- **AND** `/tmp/frame.jpg` already exists
- **THEN** system prints error message to stderr indicating file already exists
- **AND** system exits with non-zero code

#### Scenario: Destination exists with overwrite flag

- **WHEN** user runs `kinewire --capture=/tmp/frame.jpg --overwrite`
- **AND** `/tmp/frame.jpg` already exists and is writable
- **THEN** system replaces the existing file contents with the captured frame
- **AND** system prints success message to stdout

### Requirement: Capture mode performs cleanup before exit

The system SHALL stop the streaming session and restore device transfer state before exiting capture mode (see usb-transfer).

#### Scenario: Cleanup after successful capture

- **WHEN** a frame is captured and saved successfully
- **THEN** system stops the streaming session
- **AND** system restores device transfer state
- **AND** system exits with code 0

#### Scenario: Cleanup after failed capture

- **WHEN** capture fails after streams have started
- **THEN** system stops the streaming session
- **AND** system restores device transfer state
- **AND** system exits with non-zero code
