## Context

Kinewire currently has no CLI argument handling. The daemon starts immediately on execution with no way to query version information. The git commit hash is already embedded at build time via `option_env!("GIT_HASH")`.

## Goals / Non-Goals

**Goals:**

- Add lightweight CLI argument parsing for version flags
- Output version in format: `kinewire <version> (<git-hash>)`
- Exit cleanly without starting the daemon when version flag is present

**Non-Goals:**

- Adding other CLI commands or flags (future work)
- Configuring logging or other runtime options via CLI
- Changing existing daemon behavior

## Decisions

### Use `pico-args` for argument parsing

**Rationale**: Minimal overhead, zero dependencies, sufficient for simple flag detection. Alternatives:

- `clap`: Overkill for single-flag use case, adds significant compile time
- `std::env::args`: Manual parsing, error-prone for future extensibility

### Check version flags before any initialization

**Rationale**: Fastest possible exit path. No need to initialize logging, PipeWire, or USB subsystems if user just wants version.

### Accept both `--version` and `-v`

**Rationale**: Convention alignment with standard Unix tools. Users expect both forms.

## Risks / Trade-offs

- **Risk**: pico-args parsing errors could prevent daemon from starting
  - **Mitigation**: Only parse for version flags; ignore unknown args and proceed normally
