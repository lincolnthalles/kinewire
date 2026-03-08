## Why

The current codebase contains debug code that saves the first frame to `/tmp/kinect2_first_frame.jpeg`. This should be converted into a proper CLI feature for capturing single frames to arbitrary destinations, useful for testing, calibration, and debugging workflows.

## What Changes

- Add `--capture=<destination_file>` CLI flag to capture a single valid frame and exit
- Remove hardcoded debug frame-saving logic from `process_color_frame`
- Program exits after successful capture (non-daemon mode)
- Basic success/error feedback to user via stdout/stderr

## Capabilities

### New Capabilities

- `frame-capture`: Single-frame capture mode with user-specified destination path that optionally overwrites existing files

### Modified Capabilities

- None.

## Impact

- `src/main.rs`: CLI parsing, frame capture logic, removal of debug code
- Existing frame validation (parser) ensures corrupt frames are not saved
- No changes to PipeWire provider or USB transfer behavior
