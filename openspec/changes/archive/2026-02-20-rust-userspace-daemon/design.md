## Context

The Kinect V2 sensor has traditionally been supported on Linux via the `gspca-kinect2-jm2` in-kernel module. However, the Linux kernel community is pushing towards safer alternatives, and Rust is an excellent choice for a user-space port. Given that `v4l2loopback` (the typical way to expose user-space cameras) presents configuration headaches, performance overheads, and doesn't easily support passing private calibration data (like custom IOCTLs), we need a more robust and modern architecture.

We are proposing a standalone **Rust user-space daemon** that communicates with the Kinect hardware using `nusb` and registers with the system as a **PipeWire camera provider**, bypassing V4L2 entirely while offering zero-copy buffer sharing and native support for modern Linux desktops and applications (OBS, browsers, etc.).

## Goals / Non-Goals

**Goals:**

- Completely port the C-based USB control, bulk parsing (Color), and isochronous parsing (Depth) logic to safe Rust.
- Connect to the device dynamically using `nusb`.
- Run as a PipeWire provider node, exposing two separate devices (Color and Depth).
- Implement zero-copy (DMA-BUF) where possible to minimize CPU overhead when streaming.
- Expose the Kinect's custom intrinsic/extrinsic parameters (e.g., P0 tables, focal lengths) as queried properties on the PipeWire node.

**Non-Goals:**

- **In-kernel driver**: We explicitly do not want to write a Rust Linux kernel module at this time, due to the experimental nature of Rust kernel abstractions for V4L2/USB.
- **Audio support**: The initial scope only covers the Color and Depth video streams. Microphone arrays already works with no user intervention on Linux and are out of scope.
- **Processing/Deconvolution**: The daemon only parses the stream and exposes raw JPEG (Color) and `Y11BPACK` (Depth) frames. Deconvoluting the depth stream into actual distances is left to the consuming application (like `libfreenect2`), just as it was in the kernel module.

## Decisions

1. **Legacy Reference**: The old C source code will be moved to `legacy_dkms/src/` so the agent and developers can use it as a reference for Kinect v2 intrinsics, protocol structures, and parsing logic.
2. **USB Stack (`nusb`)**: We will use `nusb` rather than `rusb`. `nusb` is pure Rust, cross-platform, and has excellent `async/await` support which maps beautifully to concurrently handling bulk and isochronous transfers.
3. **Video Sink (PipeWire)**: We will use the [pipewire](https://crates.io/crates/pipewire) or [lamco-pipewire](https://crates.io/crates/lamco-pipewire) crates to register as a camera node. This avoids the V4L2 stack entirely, allowing applications to capture via WebRTC/PipeWire directly.
4. **Parameter Exposure**: Instead of private V4L2 IOCTLs (which are difficult to pipe through virtual devices), the device calibration parameters will be serialized (e.g., to JSON) and exposed as custom PipeWire node properties. Any compatible app (like a modified `libfreenect2`) can query the PipeWire graph to read these properties.
5. **Risk-first Delivery**: The implementation will be delivered in phases, starting with a feasibility spike that proves reliable USB claiming and one complete Color and Depth frame path before broader integration and optimization.
6. **Buffer Strategy**: The daemon will prefer zero-copy (DMA-BUF) delivery when negotiated by PipeWire clients, but must gracefully fall back to shared memory buffers when DMA-BUF is unavailable.

## Operational Behavior

- **Hotplug and Reconnect**: If the sensor is unplugged or a transfer loop fails, the daemon should cleanly release claimed interfaces, keep running, and periodically attempt to rediscover and reinitialize the device.
- **Backpressure and Frame Drop Policy**: The daemon should prioritize freshness over completeness for live camera use. If consumers are slower than producers, old frames may be dropped to avoid unbounded memory growth.
- **Stream Integrity**: For depth sequence/subsequence mismatches, the parser should discard partial frame state and resynchronize on the next valid boundary rather than publishing corrupted output.
- **Shutdown Discipline**: On termination signals, the daemon should stop transfer loops, unclaim interfaces, and tear down PipeWire nodes in a deterministic order.

## Validation Targets

- **Startup**: Daemon discovers and initializes a connected Kinect V2 without manual intervention.
- **Color path**: Color stream remains stable for at least 5 minutes in a local validation run with no parser panics.
- **Depth path**: Depth stream remains synchronized (no persistent sequence mismatch loops) for at least 5 minutes in a local validation run.
- **Recovery**: Unplug/replug during runtime results in stream restoration without restarting the daemon.
- **Compatibility**: At least one PipeWire consumer (for example OBS Studio or Chromium) can open both nodes and receive frames.

## Requirement Traceability

To keep implementation tracking unambiguous, requirement IDs are mapped directly between `spec.md` files and `tasks.md` items.

- **USB transport requirements**: `USB-1` through `USB-5` in `specs/usb-transfer/spec.md`
- **Parser requirements**: `PARSE-1` through `PARSE-4` in `specs/stream-parsing/spec.md`
- **PipeWire requirements**: `PW-1` through `PW-3` in `specs/pipewire-provider/spec.md`
- **Calibration requirements**: `CAL-1` and `CAL-2` in `specs/calibration-metadata/spec.md`
- **Execution-only IDs**: `REF-*`, `INFRA-*`, and `SPIKE-*` in `tasks.md` represent enabling work that supports implementation but does not add standalone user-facing requirements.

Execution phases in `tasks.md` include these IDs inline so each task can be traced back to at least one requirement and each requirement has at least one implementation task.

## Risks / Trade-offs

- **Ecosystem Maturity**: The Rust PipeWire crates are still evolving. Creating a fully functional, zero-copy camera provider in Rust will require dealing with raw memory buffers and potentially some `unsafe` code around the FFI boundary, even if the USB side is entirely safe.
- **Consumer Adoption**: Legacy applications that hard-code a `/dev/video*` path and rely strictly on V4L2 (without supporting the modern PipeWire/libcamera portals) might not see the camera natively unless a translation layer (`pw-v4l2`) is used. We accept this trade-off for a vastly simplified architecture.
- **Hardware-dependent Iteration Speed**: End-to-end validation requires physical Kinect V2 hardware. To reduce iteration cost, packet replay fixtures and parser-focused tests should be used for most debugging and regression checks.
