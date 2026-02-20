## Context

PipeWire camera nodes that output pure MJPEG streams are often rejected by WebRTC implementations (Chromium, Firefox, Vesktop) and OBS Studio, as these applications typically expect raw uncompressed video formats (YUY2, RGB, I420) from virtual camera sources. While PipeWire has SPA plugins that can transcode MJPEG to raw formats, they are not universally configured or available on user systems, leading to discovery failures and black screens.

## Goals / Non-Goals

**Goals:**

- Provide a robust virtual camera source that works out-of-the-box with OBS and is compatible with WebRTC-style clients.
- Achieve this without spawning external dependency processes like `ffmpeg` or `v4l2loopback`.
- Perform MJPEG to raw BGRx decompression entirely within the Rust daemon.

**Non-Goals:**

- Advanced GPU-based transcoding (CPU decoding is sufficient for a single 1080p stream on modern hardware).
- Modifying the PipeWire core daemon itself.

## Decisions

1. **JPEG Decoding Library**: We will use the `turbojpeg` crate, which provides Rust bindings to `libjpeg-turbo`. It is an industry standard, fast (SIMD-accelerated), and battle-tested C library.
2. **Target Pixel Format**: Decode MJPEG frames into `BGRx` (opaque 4-byte pixels). This avoids alpha blending pitfalls seen with `BGRA` while remaining broadly accepted by OBS.
3. **PipeWire Integration**: The `ColorSource` node advertises raw `BGRx` (`1920x1080`, `30fps`) and uses mappable buffers (`MemPtr`/`MemFd`) sized for uncompressed output. `turbojpeg` decodes directly into mapped PipeWire buffers.

## Findings (Implementation)

- OBS video output is now confirmed working end-to-end.
- A critical negotiation pitfall was observed: stream could transition to `Streaming` while mapped buffer length was `0`, causing repeated `buffer too small` errors. The implementation now sets explicit buffer constraints (including `dataType`) at connect time to steer allocator behavior toward mappable buffers.

## Risks / Trade-offs

- **Risk**: Increased CPU usage on the host running the daemon. `libjpeg-turbo` is very fast, but decoding 1920x1080 @ 30fps still requires some CPU time.
- **Trade-off**: Adding a C dependency (`libjpeg-turbo`) to the Rust build process, which complicates cross-compilation slightly compared to a pure-Rust JPEG decoder. However, pure-Rust decoders (like `jpeg-decoder`) are currently too slow for real-time 1080p30 video.
