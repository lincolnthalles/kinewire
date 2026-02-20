## 1. Dependencies and Setup

- [x] 1.1 Add `turbojpeg` and `image` crates to `Cargo.toml`.
- [x] 1.2 Verify that `libjpeg-turbo` development headers are available in the build environment.

## 2. PipeWire Source Modifications

- [x] 2.1 Update `pw::ColorSource::start` and `build_format_pod` to advertise uncompressed video formats (YUY2, RGB) rather than MJPG.
- [x] 2.2 Calculate and allocate appropriately sized PipeWire DMA/SHM buffers for the uncompressed 1920x1080 YUYV422 frame (e.g., `1920 * 1080 * 2` bytes).
- [x] 2.3 Finalize format to fixed raw `BGRx` (`1920x1080@30`) and avoid alpha-bearing format pitfalls.
- [x] 2.4 Add explicit `ParamBuffers` constraints including `dataType` (`MemPtr`/`MemFd`) to prevent zero-length mapped buffers.

## 3. In-Process Transcoding (JPEG -> YUV)

- [x] 3.1 Initialize a `turbojpeg::Decompressor` instance inside the PipeWire thread state (`UserData`).
- [x] 3.2 In the PipeWire `process` callback, instead of copying the raw JPEG buffer, call `decompress()` to decode the frame directly into the PipeWire SHM buffer chunk.
- [x] 3.3 Add error handling for corrupted JPEG payloads to prevent the decompressor or PipeWire from panicking.

## 5. Session Findings and Stabilization

- [x] 5.1 Validate that OBS renders live video from the PipeWire node.
- [x] 5.2 Capture and record the `mapped 0` buffer symptom and negotiated-state behavior in design/spec artifacts.

## 4. Testing & Verification

- [x] 4.1 Run the daemon and confirm the PipeWire node successfully registers.
- [x] 4.2 Open OBS Studio and verify the "Kinect V2 Color" camera appears, allows format selection, and displays the video feed.
- [x] 4.3 Open Chromium/Vesktop and verify the camera can be selected and streams video without errors.
