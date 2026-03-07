## Context

Kinewire drives the Kinect 2 via two USB interfaces: interface 0 (color/control, bulk endpoints) and interface 1 (depth/IR, isochronous endpoint 0x84). The current code already starts the depth hardware as part of the color startup sequence — `start_streaming()` calls `start_color()`, `set_ir_interface_enabled(true)`, then `start_depth()`. The isochronous packets are flowing but never consumed.

The existing `DepthParser` in `parser/depth.rs` already implements the `sd_pkt_scan_depth` logic from the legacy DKMS driver: it reassembles 10 isochronous sub-packets (subsequence 0–9) into a complete 512×424 frame of Y11BPACK data (11-bit packed, `512 * 424 * 11 / 8 = 352,000` bytes per frame).

### USB endpoint layout (from descriptor)

```text
Interface 0 (intf_color):
  EP 0x81 IN  Bulk       ← command responses
  EP 0x02 OUT Bulk       ← command sends
  EP 0x83 IN  Bulk       ← COLOR JPEG stream
  EP 0x82 IN  Interrupt  ← feedback

Interface 1 (intf_depth):
  Alt 0: no endpoints (idle)
  Alt 1: EP 0x84 IN Isochronous (Mult=2, MaxBurst=10) ← DEPTH/IR stream
```

### Key insight: depth == IR

The Kinect 2 does not have a separate IR endpoint. What libfreenect2 calls "IR" and "depth" are the same raw USB data on EP 0x84. The difference is processing:

- **IR image**: raw 11-bit values rendered as grayscale intensity.
- **Depth image**: same raw values + P0 table deconvolution → distance in mm.

For this change, we expose the raw IR intensity (no deconvolution).

## Goals / Non-Goals

**Goals:**

- Read isochronous packets from EP 0x84 via a dedicated async loop (analogous to `start_color_loop()` for bulk EP 0x83).
- Unpack Y11BPACK frames into GRAY16_LE for PipeWire compatibility.
- Publish a second PipeWire `Video/Source` node (`Kinect V2 IR`, 512×424@30, GRAY16_LE) that clients can connect to independently.
- Extend session demand tracking so wake/standby considers both color and IR clients.

**Non-Goals:**

- Depth deconvolution (P0 table processing). IR-only; depth can be a future extension.
- Changing color stream behavior, format, or resource budget.
- Independent USB start/stop for IR. The depth hardware piggybacks on the existing `start_streaming()` / `stop_streaming()` calls. Frame delivery to the IR PipeWire node is what gets toggled on demand.

## Decisions

- **Isoc read loop:** Create `start_depth_loop()` on `KinectDevice`, mirroring `start_color_loop()`. Uses isochronous transfers on EP 0x84 via interface 1 alt=1. Feeds `DepthParser::push()` with each packet, producing complete Y11BPACK frames.
  - **Decision (2026-02-26):** `nusb` 0.2.2 does not expose public isochronous transfer submission APIs. Implement EP 0x84 reads via a focused raw `usbfs` path for interface 1 instead of a full transport migration.
  - libfreenect2 expects max isoc packet size ≥ `0x8400` (33,792 bytes). The legacy driver reads this via `get_iso_max_packet_size(dev, 1, 1, 0x84)`.

- **Pixel format:** Unpack Y11BPACK (11-bit packed) → GRAY16_LE (16-bit little-endian gray). Each 11-bit sample maps to a 16-bit value (left-shift by 5 to use full range, or zero-extend). GRAY16 preserves the full dynamic range; GRAY8 would lose 3 bits.

- **PipeWire publication:** Add an `IrSource` struct (or generalize `ColorSource`) that creates a second PipeWire node on the same mainloop thread. Use `SPA_VIDEO_FORMAT_GRAY16_LE` with `512×424@30/1` caps. The IR node is created at daemon startup alongside the color node.

- **Session coordination:** The session FSM does not change structurally. `clients_active` becomes the union of `color_source.has_active_clients() || ir_source.has_active_clients()`. USB streams start/stop as a unit — only PipeWire frame delivery is per-node.

- **No new parser needed:** `DepthParser` already handles frame assembly. The only new processing is Y11B→GRAY16 unpacking after `DepthParser` produces a complete frame.

## Risks / Trade-offs

- [Risk] `nusb` may not support isochronous transfers.
  → Mitigation: Spike completed; proceed with direct `usbfs` ioctl for EP 0x84 while retaining `nusb` for existing control/bulk paths.

- [Risk] Isochronous bandwidth: EP 0x84 uses Mult=2, MaxBurst=10 which requires significant USB3 bandwidth. Already allocated today (depth is started), so no new bandwidth pressure.

- [Risk] Adding a second PipeWire node could complicate shutdown ordering.
  → Mitigation: Both nodes share the same mainloop. Shutdown drains both. Color loop and depth loop are independently abortable.

- [Risk] Y11BPACK unpacking CPU cost.
  → Mitigation: 352K → 434K per frame at 30 FPS ≈ 13 MB/s of bit manipulation. Negligible.

## Migration Plan

1. Spike `nusb` isoc feasibility (blocking).
2. Add `start_depth_loop()` alongside existing `start_color_loop()`.
3. Add Y11BPACK → GRAY16_LE unpacker.
4. Add `IrSource` PipeWire node.
5. Wire depth loop → unpacker → IR node in `session.rs` / `usb_streaming.rs`.
6. Extend demand tracking to both nodes.
7. Hardware validation (manual, with checklist).

## Open Questions

- Exact isoc packet size reported by the kernel for EP 0x84 on the target hardware. Legacy driver reads it dynamically; libfreenect2 requires ≥ 0x8400.
- Should Y11B→GRAY16 use left-shift (×32 to fill 16 bits) or zero-extend (raw 11-bit values in low bits)? Left-shift is better for display; zero-extend is better for processing. Leaning toward left-shift for visual utility.
