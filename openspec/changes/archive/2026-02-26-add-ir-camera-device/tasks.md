## 1. Feasibility spike: nusb isochronous support

- [x] 1.1 Verify that `nusb` supports isochronous IN transfers (check API docs / source for `Isochronous` transfer type on endpoints)
- [ ] 1.2 Write a throwaway test that opens EP 0x84 on interface 1 (alt=1) and reads packets — confirm data arrives and measure `pkt_size` (blocked: `nusb` 0.2.2 does not expose a public isochronous endpoint API)
- [x] 1.3 If `nusb` lacks isoc support: evaluate `rusb` or raw `usbfs` as a fallback; document decision

### Spike findings (2026-02-26)

- `nusb` 0.2.2 recognizes isochronous endpoint descriptors, but only exposes transfer submission APIs for `Bulk` and `Interrupt` endpoint types.
- Decision: keep the existing `nusb` control/bulk path for color and command transport, and add a dedicated EP 0x84 isochronous path using raw `usbfs` ioctl calls as a focused fallback for IR/depth reads.
- Rationale: `rusb` would require broader migration or dual-stack coordination for interface ownership, while a narrow `usbfs` reader can target only interface 1 alt=1 and EP 0x84.

## 2. Isochronous read loop

- [ ] 2.1 Add `DepthLoop` struct (mirrors `ColorLoop`: channel rx, stop flag, task handle)
- [ ] 2.2 Implement `start_depth_loop()` on `KinectDevice` — isoc reads on EP 0x84 → `DepthParser::push()` → frame channel
- [ ] 2.3 Determine correct `pkt_size` for `DepthParser::push()` (max isoc packet size from endpoint descriptor or hardcoded from legacy driver)

## 3. Y11BPACK → GRAY16_LE unpacker

- [ ] 3.1 Implement Y11B→GRAY16 conversion: unpack each 11-bit sample from the 352,000-byte raw frame into a 16-bit LE value (512×424 = 217,088 pixels → 434,176 bytes output)
- [ ] 3.2 Unit test the unpacker with known bit patterns

## 4. IR PipeWire node

- [ ] 4.1 Add `IrSource` struct (or generalize `ColorSource`) — creates a PipeWire `Video/Source` node named `Kinect V2 IR` with `SPA_VIDEO_FORMAT_GRAY16_LE`, 512×424, 30/1 FPS
- [ ] 4.2 Wire `has_active_clients()` on the IR node
- [ ] 4.3 Create IR node at daemon startup alongside color node in `main.rs`

## 5. Session and streaming integration

- [ ] 5.1 Extend `start_streaming()` / `stop_streaming()` in `usb_streaming.rs` to also return/manage `DepthLoop`
- [ ] 5.2 Add `process_ir_frame()` to `FrameForwarder` — unpacks Y11B→GRAY16 and sends to `IrSource`
- [ ] 5.3 Update `run_device_session()` in `session.rs` to `select!` on both `color_rx` and `depth_rx`
- [ ] 5.4 Update `handle_tick()` demand check: `clients_active = color_source.has_active_clients() || ir_source.has_active_clients()`

## 6. Verification

- [ ] 6.1 Hardware validation checklist: IR node appears in PipeWire, OBS or `pw-dump` can see it, frame data arrives as GRAY16
- [ ] 6.2 Color continuity: color stream remains stable when IR clients connect/disconnect
- [ ] 6.3 Standby behavior: device enters standby only when BOTH color and IR have no clients; wakes if either gets a client
- [ ] 6.4 Update README / docs to mention IR source availability
