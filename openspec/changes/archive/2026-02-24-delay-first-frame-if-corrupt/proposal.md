## Why

The first few frames after stream start can be corrupted, both on initial daemon startup and after waking from idle/standby. If those frames are forwarded, users can see visible tearing or stale visuals. We need to gate output until the first valid frame is decoded in each startup/wake cycle.

## What Changes

- Add a `waiting_for_valid_first_frame` flag that is set on both initial stream startup and when clearing the buffer on standby
- While this flag is true, skip emitting frames and continue decoding until a valid frame succeeds
- Once a valid frame is decoded, clear the flag and proceed with normal streaming
- Use optimized atomic memory ordering for transition flags (`Release` on producers, `AcqRel`/`Acquire` on consumer checks) instead of `SeqCst`
- Preserve existing tearing prevention during active streaming (fallback to `last_frame`)

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pipewire-provider`: Add requirement to delay first frame output after startup/wake until a valid frame is decoded

## Impact

- **Affected files**: `src/pw.rs`
- **Behavior**: After initial startup and after waking from standby, no frames are output until a valid JPEG decodes successfully
- **No breaking changes**: Normal streaming behavior unchanged; only affects startup/wake transition behavior
