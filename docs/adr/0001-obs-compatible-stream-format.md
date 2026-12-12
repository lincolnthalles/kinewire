# ADR 0001: Advertise a fixed, opaque PipeWire stream format

- Status: Accepted
- Date: 2026-12-12

## Context

Kinewire exposes Kinect video through PipeWire as a `video/x-raw` source. OBS Studio and WebRTC-based clients failed to consume the stream when the `EnumFormat` pod advertised `Choice` enums for video format, size, or framerate: the clients rejected the stream with `no more input formats`.

The advertised pixel format also matters. `RGBA` and `BGRA` are 32-bit unpacked formats with an alpha channel. For decompressed frames whose alpha is unused, clients blend the stream with the background, making the video appear transparent or black.

## Decision

Advertise a single fixed stream configuration using scalar properties instead of `Choice` enums:

- video format: `BGRx` (opaque)
- size: 1920x1080
- framerate: 30/1

Use formats ending in `x` (`BGRx`, `RGBx`) for opaque output. The pod is built by `build_format_pod` in `src/pipewire.rs`.

## Consequences

- OBS Studio and WebRTC clients can parse and display the stream.
- The stream exposes no negotiation flexibility: one format, one size, one framerate. Clients cannot request alternatives.
- Supporting multiple formats, sizes, or framerates later requires re-testing against OBS and WebRTC, and likely a different way to advertise choices.
- Alpha-bearing formats remain unsuitable while the alpha channel carries no information.

## Alternatives considered

- `Choice` enums for format, size, and framerate: rejected because OBS and WebRTC clients crash with `no more input formats`.
- `RGBA`/`BGRA`: rejected because clients blend on the unused alpha channel and render the video transparent or black.
