## Status: PARKED (2026-02-26)

**Blocked:** `nusb` 0.2.2 does not expose isochronous transfer APIs, which are required to read EP 0x84 (the only endpoint providing depth/IR data). Adding `rusb` as a secondary USB stack solely for this feature introduces disproportionate complexity for what is a nice-to-have beyond the project's core scope. This change is parked until `nusb` gains isochronous support.

---

## Why

Kinewire currently exposes only the color stream even though the Kinect 2 depth/IR hardware is already initialized and streaming at startup (`start_depth()` is called, `set_ir_interface_enabled(true)` sets alt=1 on interface 1). The raw 11-bit IR intensity data arrives on EP 0x84 but is never read. Exposing it as a secondary PipeWire source is low-hanging fruit — the hardware path is live, and `DepthParser` already handles the isochronous packet assembly.

## What Changes

- Add an isochronous read loop for EP 0x84 (mirroring `start_color_loop()` for bulk EP 0x83), gated by a feasibility spike on `nusb` isoc support.
- Unpack the raw Y11BPACK (11-bit packed) frames into GRAY16_LE for PipeWire consumption.
- Register a second PipeWire `Video/Source` node (`Kinect V2 IR`, 512×424@30, GRAY16_LE) that clients can attach to independently.
- Extend session demand tracking to consider both color and IR clients for wake/standby transitions.

## Key Findings

- **Depth and IR share EP 0x84.** There is no separate IR endpoint. The "depth" stream is the raw IR intensity image; "depth" in libfreenect2 is derived from the same data via P0 table deconvolution.
- **`DepthParser` already exists** in `parser/depth.rs` and correctly implements `sd_pkt_scan_depth`.
- **The hardware is already started.** `usb_streaming::start_streaming()` already calls `start_depth()` and `set_ir_interface_enabled(true)`. No separate IR startup sequence is needed.
- **The gating risk is `nusb` isochronous support.** `start_color_loop()` uses Bulk transfers; EP 0x84 is Isochronous (`Mult=2, MaxBurst=10`). If `nusb` cannot do isoc reads, an alternative USB library or approach is required.

## Capabilities

### New Capabilities

- `ir-camera-device`: Expose Kinect 2 infrared frames as a secondary PipeWire source, including the isoc read loop, Y11B→GRAY16 unpacking, and publication lifecycle.

### Modified Capabilities

- `pipewire-provider`: Register a second `Video/Source` node for IR alongside the existing color node, sharing the same mainloop thread.
- `session-lifecycle`: Track demand across both nodes for wake/standby decisions.
- `usb-streaming`: Add an isoc read loop for EP 0x84 alongside the existing bulk read loop for EP 0x83.

## Impact

- `src/usb.rs`: Add `start_depth_loop()` (isochronous, mirrors `start_color_loop()`).
- `src/pipewire.rs`: Add `IrSource` (or generalize `ColorSource`) for the IR PipeWire node.
- `src/session.rs`: Extend `handle_tick` / demand tracking to union color + IR client state.
- `src/usb_streaming.rs`: Wire depth loop into `start_streaming()` / `stop_streaming()`.
- `src/parser/depth.rs`: Already implemented; may need minor adjustments for isoc packet size parameter.
- New: Y11BPACK → GRAY16_LE unpacker (small utility module or function).
