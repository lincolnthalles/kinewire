# Session Summary: Debugging PipeWire & USB Initialization

## Current Status

The daemon successfully connects to PipeWire and captures USB data from the Kinect V2, but the stream remains in a `Paused` state, and hardware indicators (LED, IR array) are not initializing correctly.

## Key Findings

### 1. PipeWire Stream Logic

* **Node Collision**: A persistent `v4l2` node (id 106) was shadowing our daemon's stream. By removing `object.path`, the daemon now creates unique nodes (e.g., id 118).
* **Process Driving**: The node was stuck in `Paused` because PipeWire requires a driver.
  * Added the `DRIVER` and `RT_PROCESS` flags.
  * Implemented a 30fps timer in `pw.rs` that calls `trigger_process()` every 33ms.
  * Enabled the `v0_3_34` feature in `Cargo.toml` to access `trigger_process()`.
* **Adapter Wrapping**: Discovered that `node.driver = "true"` property caused PipeWire to wrap our node in a `libspa-videoconvert` adapter, which interfered with state transitions. This has been removed.

### 2. GStreamer Debugging

* **Property Names**: Corrected `gst-launch-1.0` syntax. `pipewiresrc` uses `path` or `target-object`, not `node-id`.
* **Link Failure**: Even when targeting the correct node ID/Serial, GStreamer fails to pull the stream into a `Streaming` state, likely due to the device not being in the expected hardware mode.

### 3. USB Initialization (New Focus)

* **Incomplete Handshake**: Research into `libfreenect2` revealed our daemon skips critical USB 3.0 initialization steps:
  * Binary/Vendor control transfers for Link Power Management (SEL, U1/U2 enable).
  * Setting `alt_setting = 1` on the IR interface (Interface 1).
  * Proper sequencing of firmware-specific setup commands.
* **Hardware Symptoms**: The white LED remains off, and the IR array does not light up consistently, confirming the device isn't fully "woken up."

## Next Steps

1. **Refine USB Initialization**: Implement the missing `libusb` (nusb) control transfers identified in `libfreenect2`'s `usb_control.cpp`.
2. **IR Interface Setup**: Ensure Interface 1 is correctly set to its active alternate setting.
3. **LED Control**: Locate and implement the specific command to enable the status LED as a heartbeat/init indicator.
4. **Re-verify PipeWire**: Once hardware is stable, re-test the GStreamer/OBS link.

## Update (Current Session)

Implemented the missing USB3 init sequence in the Rust daemon based on `libfreenect2`:

- Added standard control transfers in `src/usb.rs`:
  - `SET_ISOCH_DELAY` (bRequest `0x31`, value `40` ns)
  - `SET_SEL` (bRequest `0x30`, data `55 00 55 00 00 00`) as best-effort
  - `SET_FEATURE` for U1/U2 enable (selectors `48`, `49`)
  - `SET_FEATURE FUNCTION_SUSPEND` for video function enable/disable
- Added interface alternate-setting management for IR interface 1 (`alt=0` on init, `alt=1` when streaming depth).
- `KinectDevice::connect()` now performs USB link initialization immediately after claiming interfaces.
- Session flow now explicitly:
  - enables video transfer function before command traffic,
  - enables IR alt-setting before depth start,
  - disables both on shutdown.

Validation performed:

- `cargo check` passes.
- `cargo test --no-run` passes.

Additional progress:

- Implemented status LED command wiring:
  - Added `KCMD_LED_SETTING (0x4B)` in `src/protocol.rs`.
  - Added `set_status_led(enabled)` in `src/usb.rs` using the `LedSettings` payload layout from `libfreenect2` (`LedId`, `Mode`, levels, interval, reserved packed into 4 params).
  - Session now attempts LED on at start and LED off at shutdown (best-effort, warns on failure).
- Added command-sequence override support for protocol commands that may require fixed sequence ids; LED command is now sent with forced sequence `0` to match `libfreenect2` behavior.

Remaining work:

1. Hardware validation on-device (confirm LED/IR behavior and PipeWire consumer transitions to Streaming).
2. If LED command is ignored on some firmware variants, verify whether fixed sequence-id `0` is required for LED/color-setting command family and adjust command path accordingly.

## Update (Buffer Negotiation Follow-up)

Observed on-device progress:

- White LED and IR array now reliably power on.
- Stream reaches `Paused -> Streaming` once consumed.

Observed runtime issue:

- `PW buffer too small! (max 0, need 8294400)` after stream activation.

Fix applied:

- Removed custom `ParamBuffers` pod update path in `src/pw.rs` and now rely on standard PipeWire buffer negotiation/allocation, avoiding malformed/ignored buffer constraints leading to zero-sized buffers.
- Removed `ALLOC_BUFFERS` stream flag for the source node and switched process-path validation to mapped-slice length (`data().len()`) instead of `maxsize`, matching upstream PipeWire Rust examples for output streams.

Additional PipeWire follow-up:

- Added explicit `ParamBuffers` constraints at connect time in `src/pw.rs` requesting:
  - fixed buffer count/size/stride for 1920x1080 BGRx,
  - `dataType` allowing `MemPtr` and `MemFd`.
- Goal: avoid zero-length mapped slices (`mapped 0`) by steering allocator/data-type negotiation to mappable buffers.
