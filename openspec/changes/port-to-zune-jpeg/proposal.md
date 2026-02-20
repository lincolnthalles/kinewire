# Proposal: Port JPEG Decoding to `zune-jpeg`

## Why

`kinewire` currently decodes Kinect MJPEG frames through `turbojpeg`, which links to `libjpeg-turbo` via C FFI. This works, but it adds non-Rust build requirements (C toolchain and CMake) and keeps JPEG decoding outside Rust's memory-safety model.

Moving to `zune-jpeg` keeps the decode path in Rust and simplifies portability for local builds and cross-compilation.

## What Changes

1. Replace `turbojpeg` with `zune-jpeg` in `Cargo.toml`.
2. Refactor `src/pw.rs` to decode each JPEG frame with `zune_jpeg::JpegDecoder`.
3. Keep PipeWire output format as raw `BGRx`/`BGRA` semantics at `1920x1080@30`.
4. Add a fallback path if direct `BGRA` decode output is unavailable or regresses performance.

## Risks and Mitigations

1. **Color-space/output mismatch**: `zune-jpeg` can adjust output colorspace during header decode if a requested mapping is unsupported.
   - Mitigation: inspect `decoder.output_colorspace()` after headers, then either decode directly to `BGRA` or decode to a supported format and convert in-place before publishing to PipeWire.
2. **Performance regression**: software decode cost may increase.
   - Mitigation: compare against existing `turbojpeg` perf baseline and set explicit pass/fail thresholds.

## Success Criteria

1. Build uses only Rust crates for JPEG decode (no `turbojpeg` dependency and no `libjpeg-turbo` requirement).
2. PipeWire/OBS stream remains visually correct (no channel swap or corruption) at `1920x1080@30`.
3. `perf`/flamegraph comparison shows decode-path CPU time no worse than **+15%** versus the existing `turbojpeg` baseline on the same host and workload.
4. If criterion 3 fails, the fallback conversion path is documented and implemented, or the change is explicitly blocked pending optimization.
