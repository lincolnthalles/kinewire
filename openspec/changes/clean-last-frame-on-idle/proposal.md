## Why

When clients disconnect and the daemon enters standby, the last decoded frame remains in memory. When a new client connects, they see this stale frame before fresh frames arrive. This is a side-effect of the tearing fix that stores the last good frame for error recovery during corrupt frame handling.

## What Changes

- Clear the PipeWire provider's `last_frame` buffer when transitioning to standby
- Preserve the tearing fix (fallback to last good frame on decode errors) during active streaming
- New clients will see a black frame initially, then fresh frames once Kinect streaming resumes

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pipewire-provider`: Add requirement to clear frame state when entering standby
- `idle-power-management`: Add requirement that standby transition notifies PipeWire provider to clear buffers

## Impact

- **Affected files**: `src/pw.rs`, `src/main.rs`
- **Behavior**: When `EnterStandby` action is triggered, the `last_frame` buffer in PipeWire provider is cleared to black
- **No breaking changes**: Existing streaming behavior unchanged; only affects the idle→active transition
