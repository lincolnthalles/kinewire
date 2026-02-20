# Zune-JPEG Migration & Debugging Summary

## Goal

The objective was to port the Kinect V2 JPEG decompression from the C-based `turbojpeg` library to the pure-Rust `zune-jpeg` crate within the `kinewire` daemon. This change aimed to remove C dependencies and rely on memory-safe Rust implementations, while maintaining PipeWire compatibility and a steady 30FPS output.

## Work Completed

1. **Dependency Migration & Setup**
   * Removed `turbojpeg` dependency and added `zune-jpeg` and `zune-core`.
   * Refactored `src/pw.rs` to initialize `DecoderOptions` instead of `turbojpeg::Decompressor`.
   * Updated the PipeWire `.process` loop to instantiate a new `JpegDecoder` per frame.

2. **Colorspace Handling**
   * PipeWire expects `BGRA` pixels. `turbojpeg` natively supported rendering directly to `BGRA`.
   * implemented a fast-path for when `zune-jpeg` outputs `BGRA`, and a fallback path to manually swizzle `RGB` and `RGBA` channels into `BGRA` if required.

3. **Latency & Queue Management**
   * Identified a bug where occasionally slow `zune-jpeg` software decode times caused the `mpsc::Receiver` queue to fill up.
   * Fixed by forcefully draining the `mpsc` queue on every PipeWire cycle to guarantee we decode only the freshest JPEG frame, eliminating latency build-up.

4. **Kinect USB Hardware Quirks: Trailing Garbage**
   * The Kinect V2 hardware often pads the end of its final USB bulk packet with garbage bytes after the JPEG End-Of-Image marker (`FF D9`).
   * `turbojpeg` silently ignored these, but `zune-jpeg` failed strictly.
   * **Fix:** Implemented a reverse scan in `pw.rs` to find `FF D9` and manually truncate the frame length before passing it to the decoder.

5. **Kinect USB Hardware Quirks: Concatenated Frames**
   * `zune-jpeg` surfaced a `"Marker SOI found in bitstream"` error.
   * **Root cause:** The `ColorParser` in `usb.rs`/`parser.rs` relied on short USB packets (< 32KB) to delimit frames. If a short packet dropped, it blindly appended the start of Frame N+1 to the payload of Frame N.
   * **Fix:** Added constant scanning of the payload for the `0x42424242` (`COLOR_MAGIC`) header to identify new frame boundaries immediately. If found mid-frame, it drops the corrupted payload and perfectly resyncs to the new frame.

6. **Error Resilience & Visual Tearing**
   * `turbojpeg` gracefully aborted when it hit corrupt JPEG macros, leaving the rest of the PipeWire buffer untouched. This resulted in the bottom half of the image naturally falling back to the previous frame's pixels, resulting in an acceptable "tearing" look rather than a massive green glitch.
   * `zune-jpeg` errors out entirely when it encounters invalid markers or truncated inputs.
   * **Fix:** Added a persistent `last_frame` buffer to `pw.rs`'s `UserData`. If `decode_into` fails mid-way, the decoder logs a warning and we immediately copy the missing pixels from `last_frame` into the PipeWire mapping to eliminate macroblock flashing.

## Current Status & Outstanding Issues

The stream now successfully uses `zune-jpeg`, stays at 30 FPS, and gracefully handles structural frame errors from the Kinect's USB interface.

However, **occasional tearing remains visible on the stream**, particularly on the lower half of the frames. This means the USB layer is definitively dropping partial frame segments during USB Bulk transfers. While we successfully emulate `turbojpeg`'s ability to cover up these drops with `last_frame` data (which inherently looks like tearing), the ideal fix would involve tuning USB stack parameters or `libusb` batching / ring buffers in `src/usb.rs` to prevent the packets from dropping entirely in the first place.

The `port-to-zune-jpeg` codebase modification is functional, heavily tested, and ready. Future work should pivot to optimizing `src/usb.rs` payload ingest reliability.
