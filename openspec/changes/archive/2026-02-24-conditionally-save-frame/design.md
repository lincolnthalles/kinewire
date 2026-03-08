## Context

Kinewire currently saves the first valid frame to `/tmp/kinect2_first_frame.jpeg` as debug code in `process_color_frame()`. This change converts it into a proper CLI feature with user-specified destination and explicit capture mode.

Current state:

- CLI parsing uses `pico_args` for `--version`/`-v` flags
- Frames are validated by parser (corrupt frames dropped)
- Debug save happens on first frame only, unconditionally

## Goals / Non-Goals

**Goals:**

- Add `--capture=<path>` flag for single-frame capture mode
- Exit after successful capture (non-daemon mode)
- Provide clear success/error feedback
- Remove debug frame-saving code
- Require explicit opt-in (`--overwrite`) to replace existing files

**Non-Goals:**

- Multi-frame capture or continuous recording
- Integration with PipeWire in capture mode
- Advanced error recovery or retry logic

## Decisions

### CLI Parsing Approach

Use `pico_args` to parse `--capture=<path>` before any initialization, similar to `--version` handling.

**Rationale**: Keeps CLI handling simple and consistent with existing pattern. No need for more complex argument parsers.

### Execution Flow in Capture Mode

1. Parse `--capture` flag
2. Initialize USB device only (no PipeWire)
3. Start color stream
4. Wait for first valid frame
5. Save to specified path (bail if file exists unless `--overwrite` is provided)
6. Print result and exit

**Rationale**: Minimizes initialization overhead. No need for PipeWire since we're not streaming.

- File path validation: let `std::fs::write` fail naturally, but check existence ahead of time for overwrite handling
- Device errors: propagate via anyhow
- Frame timeout: use reasonable timeout (e.g., 10s) to prevent hanging
- Existing destination file behavior: overwrite existing file contents
- Flag interaction: `--version` takes precedence over `--capture`
- Cleanup behavior: always stop streams and reset device state before process exit in capture mode

**Rationale**: Keep it simple. Basic validation is sufficient for this use case.

## Risks / Trade-offs

| Risk                      | Mitigation                              |
| ------------------------- | --------------------------------------- |
| Device not connected      | Propagate error with clear message      |
| Invalid file path         | Let filesystem errors surface naturally |
| Timeout waiting for frame | Add configurable timeout with default   |

## Migration Plan

- No migration required; this is an additive CLI feature.
- Remove legacy debug save path to avoid unexpected file writes to `/tmp`.

## Open Questions

- Should a future iteration support a non-overwrite mode (for example, fail if file exists)?
