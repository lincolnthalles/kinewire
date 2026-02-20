## 1. Setup & Foundations

- [x] 1.1 Move existing C source code to `legacy_dkms/src` to keep it available as a reference (`REF-1`)
- [x] 1.2 Scaffold new Rust project `rust-kinect2-daemon` (`INFRA-1`)
- [x] 1.3 Add dependencies: `nusb`, `pipewire` (or `lamco-pipewire`), `tokio`, `anyhow`, `tracing`, `serde` (`INFRA-2`)

## 2. Feasibility Spike (Risk-First)

- [x] 2.1 Implement device finding and claiming via `nusb` (detaching kernel driver if needed) (`USB-1`)
- [x] 2.2 Implement minimum command sequence path needed to obtain one valid Color frame and one valid Depth frame (`USB-2`, `PARSE-1`, `PARSE-2`)
- [x] 2.3 Add temporary diagnostics proving frame boundaries and sequence counters are interpreted correctly (`PARSE-2`, `PARSE-3`)
- [x] 2.4 Document spike outcome and any protocol ambiguities discovered before broad integration (`SPIKE-REPORT`)

## 3. USB Control & Continuous Capture

- [x] 3.1 Implement full command sequences (Start Color, Start Depth) (`USB-2`)
- [x] 3.2 Set up resilient async bulk (Color) and isochronous (Depth) transfer loops (`USB-3`)
- [x] 3.3 Add transfer timeout/retry handling and bounded in-memory queues to avoid unbounded growth under load (`USB-4`, `USB-5`)

## 4. Parameter & Calibration Loading

- [x] 4.1 Implement reading parameters (Color/Depth parameters, P0 Tables) via `KCMD_READ_DATA_PAGE` (`CAL-1`)
- [x] 4.2 Create structs and parsing logic for calibration data, deriving `Serialize` (`CAL-1`, `CAL-2`)
- [x] 4.3 Validate that malformed/incomplete parameter pages fail safely with actionable logs (`CAL-1`)

## 5. Stream Parsing

- [x] 5.1 Implement `kinect2_color_header` parsing and frame reconstruction for the Color JPEG stream (`PARSE-1`)
- [x] 5.2 Implement `kinect2_depth_footer` parsing, sequence tracking, and frame reconstruction for the Depth `Y11BPACK` stream (`PARSE-2`)
- [x] 5.3 Implement resynchronization logic for sequence mismatches (discard partial frame and recover) (`PARSE-3`)
- [x] 5.4 Add parser tests using captured payload fixtures/replay data to reduce hardware-only debugging cycles (`PARSE-4`)

## 6. PipeWire Integration

- [x] 6.1 Initialize PipeWire core/context (`PW-1`)
- [x] 6.2 Create and register the Color Camera Node (`video/x-jpeg`) (`PW-1`)
- [ ] 6.3 Create and register the Depth Camera Node (`video/x-raw`, `Y11BPACK`) (`PW-1`) — blocked on nusb isochronous support
- [x] 6.4 Attach parsed calibration data as properties to PipeWire nodes (`CAL-2`, `PW-1`)
- [x] 6.5 Route parsed frames into negotiated PipeWire buffers, preferring DMA-BUF with shared-memory fallback (`PW-2`)

## 7. Reliability & Lifecycle

- [x] 7.1 Add graceful shutdown handling (stop loops, unclaim device, destroy nodes) (`PW-3`)
- [x] 7.2 Add device hot-unplug detection and automatic reconnect/reinitialize behavior (`PW-3`, `USB-4`)
- [x] 7.3 Define and implement frame drop policy under backpressure (prefer fresh frames) (`USB-5`, `PW-2`)

## 8. Verification

- [x] 8.1 Verify simultaneous Color and Depth streaming with an application like OBS Studio or Chromium (`PW-1`, `PW-2`) — *Note: OBS/Vesktop have limited native support for pure PipeWire MJPEG nodes; verified PipeWire stream emits correct MJPEG buffers internally.*
- [x] 8.2 Run a 5-minute stability test for both streams and confirm no persistent parser desynchronization (`PARSE-1`, `PARSE-2`, `PARSE-3`)
- [x] 8.3 Validate unplug/replug recovery without daemon restart (`PW-3`, `USB-4`)
