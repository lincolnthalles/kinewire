## Why

Users have no way to check which version of kinewire is installed without inspecting the binary's package metadata. This is needed for debugging, support requests, and verifying installations.

## What Changes

- Add CLI argument parsing using `pico-args` to handle `--version` and `-v` flags
- Display version string combining Cargo package version and git commit hash (format: `kinewire 1.0.0 (abc123)`)
- Exit immediately after displaying version; daemon is not started
- Git hash already available via `option_env!("GIT_HASH").unwrap_or("unknown")`

## Capabilities

### New Capabilities

- `cli-version`: Display program version and exit. Supports `--version` and `-v` flags. Outputs format `kinewire <version> (<git-hash>)` and exits with code 0.

### Modified Capabilities

None. This is an additive change with no impact on existing daemon behavior.

## Impact

- **Affected files**: `src/main.rs`, `Cargo.toml` (add pico-args dependency)
- **Behavior**: If `--version` or `-v` is passed, print version and exit before any daemon initialization
- **Dependencies**: Add `pico-args` crate (lightweight, zero-dep argument parser)
