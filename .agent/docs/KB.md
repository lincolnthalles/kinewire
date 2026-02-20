# Agent Knowledge Base

## PipeWire Video Source Requirements for OBS and WebRTC

When writing a PipeWire video source (e.g., using `pipewire-rs`) that targets clients like OBS Studio and WebRTC:

- **Never use `Choice` Enums for basic streams:** `video/x-raw` Streams advertised with PipeWire `Choice Enums` (e.g., `Choice(Enum(VideoFormat::RGBA, VideoFormat::BGRA))` or for dimensions/framerate) will fail to be parsed by OBS and WebRTC clients, immediately resulting in a `no more input formats` stream crash. You must advertise a fixed stream configuration using singular **scalars** in `EnumFormat`:

```rust
property!(FP::VideoFormat,  Id, VideoFormat::BGRx),
property!(FP::VideoSize, Rectangle, Rectangle { width: 1920, height: 1080 }),
property!(FP::VideoFramerate, Fraction, Fraction { num: 30, denom: 1 }),
```

- **Avoid formats with Alpha Channels:** `RGBA` or `BGRA` are 32-bit unpacked formats, but their alpha channel means the destination application will attempt to blend the stream with the background. For decompressed `v4l2` frames where alpha is unused, this causes the video to appear entirely transparent / black. Using **formats ending in `x`** (like `BGRx` or `RGBx`) explicitly tells PipeWire and OBS to ignore the 4th alpha byte, creating a properly opaque frame.
