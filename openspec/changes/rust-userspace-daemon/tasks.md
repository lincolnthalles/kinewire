## 1. Setup & Foundations

- [ ] 1.1 Move existing C source code to `legacy_dkms/src` to keep it available as a reference
- [ ] 1.2 Scaffold new Rust project `rust-kinect2-daemon`
- [ ] 1.3 Add dependencies: `nusb`, `pipewire` (or `lamco-pipewire`), `tokio`, `anyhow`, `tracing`, `serde`

## 2. USB Control & Capture

- [ ] 2.1 Implement device finding and claiming via `nusb` (detaching kernel driver if needed)
- [ ] 2.2 Implement command sequences (Start Color, Start Depth)
- [ ] 2.3 Setup async bulk (Color) and isochronous (Depth) transfer loops

## 3. Parameter & Calibration Loading

- [ ] 3.1 Implement reading parameters (Color/Depth parameters, P0 Tables) via `KCMD_READ_DATA_PAGE`
- [ ] 3.2 Create structs and parsing logic for the calibration data, deriving `Serialize`

## 4. Stream Parsing

- [ ] 4.1 Implement `kinect2_color_header` parsing and frame reconstruction for the Color JPEG stream
- [ ] 4.2 Implement `kinect2_depth_footer` parsing, sequence tracking, and frame reconstruction for the Depth `Y11BPACK` stream

## 5. PipeWire Integration

- [ ] 5.1 Initialize PipeWire core/context
- [ ] 5.2 Create and register the Color Camera Node (`video/x-jpeg`)
- [ ] 5.3 Create and register the Depth Camera Node (`video/x-raw`, `Y11BPACK`)
- [ ] 5.4 Attach the parsed calibration data as properties to the PipeWire nodes
- [ ] 5.5 Route parsed frames from the USB streams into the PipeWire buffers (DMA-BUF/shm)

## 6. Polish & Verification

- [ ] 6.1 Add proper graceful shutdown handling (unclaiming device, destroying nodes)
- [ ] 6.2 Verify simultaneous streaming of Color and Depth with an application like OBS Studio or Chromium
