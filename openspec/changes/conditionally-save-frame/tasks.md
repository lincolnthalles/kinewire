## 1. CLI Parsing

- [x] 1.1 Add `--capture` flag parsing in main.rs using pico_args
- [x] 1.2 Extract destination path from flag value
- [x] 1.3 Define and implement precedence when both `--version` and `--capture` are passed
- [x] 1.4 Add `--overwrite` flag parsing and wire its interaction with capture mode

## 2. Capture Mode Implementation

- [x] 2.1 Create capture-only execution path (skip PipeWire initialization)
- [x] 2.2 Implement frame capture with timeout handling
- [x] 2.3 Add file save with success/error output
- [x] 2.4 Exit with appropriate code (0 success, non-zero failure)
- [x] 2.5 Ensure destination overwrite behavior is explicit and covered by tests
- [x] 2.6 Ensure stream/device cleanup always runs on both success and failure paths
- [x] 2.7 Enforce failure path when destination exists and `--overwrite` is absent

## 3. Cleanup

- [x] 3.1 Remove debug frame-saving code from `process_color_frame`
- [x] 3.2 Remove unused first-frame counter tracking

## 4. Verification

- [ ] 4.1 Test capture with valid device and path
- [ ] 4.2 Test capture with invalid path (error handling)
- [ ] 4.3 Test capture without device connected (error handling)
- [ ] 4.4 Verify normal daemon mode still works (no --capture flag)
- [x] 4.5 Add/extend tests for CLI precedence (`--version` with `--capture`)
- [x] 4.6 Add/extend tests for overwrite behavior
- [x] 4.7 Add/extend tests for overwrite failure (file exists without `--overwrite`)
- [x] 4.8 Run full test suite, lint/format checks, and build
