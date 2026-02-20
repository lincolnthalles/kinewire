# Design: Migrate PipeWire Decode Path to `zune-jpeg`

## Technical Approach

Replace the `turbojpeg::Decompressor` path in `src/pw.rs` with per-frame `zune_jpeg::JpegDecoder` instances, while preserving current PipeWire output behavior (raw `BGRx`/`BGRA` bytes, `1920x1080@30`).

This migration keeps the architecture the same from PipeWire's perspective: one decode per incoming JPEG into a mapped SHM buffer and chunk metadata publication (`offset`, `stride`, `size`).

## 1. Dependency Management

- Remove `turbojpeg` from `Cargo.toml`.
- Add `zune-jpeg` (and `zune-core` as needed by imports).
- The project is configured for `x86-64-v3` tuning via `.cargo/config.toml`, so `cargo build --release` uses SIMD-optimized paths automatically.

## 2. State and Initialization Changes (`src/pw.rs`)

Current `UserData` stores a persistent `turbojpeg::Decompressor` and `PixelFormat`.

New `UserData` stores decode configuration only:

```rust
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

struct UserData {
    frame_rx: mpsc::Receiver<Vec<u8>>,
    bpp: usize,
    decode_options: DecoderOptions,
}
```

Initialization in `run_pw_thread`:

```rust
let decode_options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::BGRA);
```

`DecoderOptions` is `Copy`, so we can pass it per decoder construction without shared mutable state.

## 3. Process Callback Decode Flow

Within `.process`, for each frame:

1. Receive the latest JPEG payload from `try_recv()`.
2. Create `JpegDecoder::new_with_options(&frame, user_data.decode_options)`.
3. Call `decode_headers()` before writing output.
4. Validate `decoder.output_buffer_size()` against expected PipeWire payload length.
5. Decode using one of two paths:
   - Preferred: direct decode to `BGRA` into the PipeWire slice.
   - Fallback: decode to supported output (for example `RGB`/`RGBA`) and convert to `BGRA` in a bounded conversion pass before publishing chunk metadata.
6. On any decode failure, emit empty chunk and continue loop (do not panic the PW thread).

Important detail: the implementation must not assume the requested output colorspace is always honored. After header parse, check `decoder.output_colorspace()` and branch accordingly.

## 4. Error Handling

`zune-jpeg` reports `DecodeErrors`. All failures are logged with actionable context (input length, expected output bytes, negotiated stride/size), then handled by writing an empty chunk (`size=0`) to keep graph stability.

## 5. Performance and Acceptance Strategy

The migration is accepted only if decode-path CPU cost remains within +15% of the existing turbojpeg baseline on the same host and stream workload.

Measurement plan:

1. Build release (`cargo build --release` — `x86-64-v3` tuning is automatic via `.cargo/config.toml`).
2. Run 15-second capture with active camera and consumer.
3. Generate flamegraph/perf report.
4. Compare time in decode routines (`turbojpeg` baseline vs `zune-jpeg` path).

If regression exceeds threshold, keep change unmerged or implement/optimize fallback conversion path before re-running benchmarks.

## Security and Portability Impact

- Security: removes C JPEG decode FFI boundary from hot path.
- Portability: removes external `libjpeg-turbo` build dependency from this feature area, simplifying cross-platform builds.
