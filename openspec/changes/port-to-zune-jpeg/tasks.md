# Tasks: Zune-JPEG Migration

## 1. Dependency and Build Surface

- [ ] 1.1 Remove `turbojpeg` from `Cargo.toml` and lockfile.
- [ ] 1.2 Add `zune-jpeg` dependency and ensure imports compile in `src/pw.rs`.
- [ ] 1.3 Confirm no remaining `turbojpeg` references under `src/`.

## 2. PipeWire Decode Path Refactor (`src/pw.rs`)

- [ ] 2.1 Replace `UserData` decompressor fields with `DecoderOptions`-based state.
- [ ] 2.2 Initialize `DecoderOptions` for preferred `BGRA` output.
- [ ] 2.3 In `.process`, instantiate `JpegDecoder` per frame and call `decode_headers()` before decode.
- [ ] 2.4 Validate `output_buffer_size()` and mapped slice bounds before `decode_into`.
- [ ] 2.5 Implement fallback handling when `output_colorspace()` is not `BGRA` (convert to `BGRA` before chunk publish).
- [ ] 2.6 Keep PipeWire stability behavior: on decode error, publish empty chunk and continue.

## 3. Verification (Definition of Done)

- [ ] 3.1 Run formatting and lint checks: `cargo fmt --check` and `cargo clippy --all-targets --all-features -- -D warnings`.
- [ ] 3.2 Run tests: `cargo test`.
- [ ] 3.3 Build release with tuned flags: `RUSTFLAGS="-C target-cpu=x86-64-v3" cargo build --release`.
- [ ] 3.4 Manually verify OBS/WebRTC stream correctness (no color-channel swap, no visible corruption).
- [ ] 3.5 Capture 15-second perf/flamegraph and compare decode CPU cost with turbojpeg baseline.
- [ ] 3.6 Accept only if decode-path CPU regression is <= +15%; otherwise document blocker or optimization follow-up.
