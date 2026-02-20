## Why

The current Kinect V2 driver exists as an in-kernel `gspca` module (`gspca-kinect2-jm2`). Writing USB webcam drivers in the kernel is complex, carries security and stability risks, and lacks the memory safety guarantees of modern languages. While there is an ongoing effort to introduce Rust abstractions for V4L2 and USB within the Linux kernel, they are currently highly experimental, feature-incomplete, and do not lack support for the `gspca` framework.

Moving the driver to a **Rust user-space daemon** represents a modern, safe, and easily maintainable approach. By acting as a PipeWire camera provider instead of creating a fake `/dev/videoX` device via `v4l2loopback`, the daemon achieves excellent performance and native compatibility with modern Linux desktops, browsers, and applications like OBS Studio.

## What Changes

- **Deprecation**: The in-kernel `gspca-kinect2-jm2` module will be conceptually replaced by a standalone user-space daemon. The existing C source code will be moved to `legacy_dkms/src/` to remain available as a reference for Kinect v2 intrinsics and protocol logic.
- **USB Communication**: The daemon will use safe Rust bindings (e.g., `nusb`) to claim the Kinect V2 USB interfaces, send control commands, and receive isochronous/bulk transfers.
- **Video Delivery**: The daemon will integrate with PipeWire to expose the parsed Color and Depth streams as standard camera nodes.
- **Calibration Data**: Custom parameters (intrinsics, extrinsics, P0 tables) previously exposed via private IOCTLs will be attached as metadata properties on the PipeWire nodes, making them globally accessible to any authorized client.
- **Delivery Strategy**: Work will be executed in a risk-first progression: prove USB/stream feasibility early, then harden parser reliability and reconnect behavior, then optimize transport and integration.

## Capabilities

### New Capabilities

- `usb-transfer`: Handling device discovery, claiming interfaces, and managing bulk (Color) and isochronous (Depth) endpoints using `nusb`.
- `stream-parsing`: Decoding the raw packets, verifying magic headers/footers, and reconstructing the JPEG (Color) and `Y11BPACK` (Depth) frames.
- `pipewire-provider`: Exposing the decoded camera streams to the system as PipeWire nodes, including negotiating formats and sharing memory buffers.
- `calibration-metadata`: Publishing the Kinect's custom intrinsic/extrinsic parameters and logic tables as readable properties on the PipeWire camera nodes.

### Modified Capabilities

## Impact

- **Users**: Users will run a user-space daemon instead of loading a kernel module. No need for DKMS or custom `modprobe` configuration.
- **Applications**: Applications relying on the private IOCTLs of the `gspca` driver will need to be updated to read properties from the PipeWire node instead. Ordinary webcam applications (browsers, OBS) will see the Kinect V2 seamlessly without needing `v4l2loopback`.
- **Validation Expectations**: Completion requires proving stable dual-stream operation, reconnect recovery after unplug/replug, and correct metadata publication through PipeWire properties.
