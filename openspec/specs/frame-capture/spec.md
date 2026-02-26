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

The system SHALL apply existing frame validation safeguards before saving captured frames.

#### Scenario: Corrupt frame is rejected

- **WHEN** the parser detects an invalid or corrupt frame
- **THEN** system continues waiting for a valid frame
- **AND** system does NOT save corrupt frames
- **AND** system does NOT exit until valid frame received or timeout

### Requirement: Capture provides user feedback

The system SHALL print a success or error message after capture attempt.

#### Scenario: Successful capture output

- **WHEN** frame is successfully saved
- **THEN** system prints "Frame saved to <path>" to stdout

#### Scenario: Failed capture output

- **WHEN** capture fails (device error, write error, timeout)
- **THEN** system prints error description to stderr

### Requirement: Capture mode defines flag precedence

The system SHALL prioritize `--version` over `--capture` when both flags are provided.

#### Scenario: Version and capture provided together

- **WHEN** user runs `kinewire --version --capture=/tmp/frame.jpg`
- **THEN** system prints version output
- **AND** system exits with code 0
- **AND** system does NOT initialize USB or PipeWire capture flow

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

The system SHALL stop active streams and restore device transfer state before exiting capture mode.

#### Scenario: Cleanup after successful capture

- **WHEN** a frame is captured and saved successfully
- **THEN** system stops color and depth streams
- **AND** system disables temporary streaming-related device state
- **AND** system exits with code 0

#### Scenario: Cleanup after failed capture

- **WHEN** capture fails after streams have started
- **THEN** system stops color and depth streams
- **AND** system disables temporary streaming-related device state
- **AND** system exits with non-zero code
