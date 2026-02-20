## Why

OBS Studio and Vesktop (WebRTC) have poor native support for PipeWire camera nodes that exclusively output MJPEG frames. While PipeWire can theoretically negotiate and transcode these frames via SPA plugins, many environments lack the correct plugins or configuration to do so seamlessly, resulting in black screens or failure to discover the camera stream.

By decoding the incoming MJPEG frames from the Kinect into a standard uncompressed format (BGRx) directly within our Rust daemon, we can offer a universally supported format to PipeWire clients natively, ensuring immediate out-of-the-box compatibility with major recording and conferencing software.

## What Changes

We will introduce a high-performance, in-process JPEG decompression step to the color stream pipeline. Instead of passing the raw MJPEG buffers to PipeWire, the daemon will:

1. Parse the incoming JPEG payload from USB.
2. Use a fast decompression library (`turbojpeg`) to convert the frame into a raw pixel format (`BGRx`).
3. Send the uncompressed raw frame to the PipeWire video source node.
4. Update the PipeWire node properties to advertise the correct uncompressed raw format.

## Capabilities

### New Capabilities

- `in-process-transcoding`: Decompressing MJPEG payloads into raw `BGRx` frames efficiently using CPU-accelerated bindings before PipeWire delivery.

### Modified Capabilities

- `pipewire-provider`: The PipeWire stream properties and buffer memory sizing must be adapted to advertise and allocate space for uncompressed raw frames rather than compressed MJPEG payloads.

## Impact

- **Dependencies**: Need to introduce a JPEG decoding crate (e.g., `turbojpeg` bounding to `libjpeg-turbo`).
- **Performance**: CPU usage will increase slightly due to software decoding, but `libjpeg-turbo` is highly optimized (SIMD accelerated).
- **Compatibility**: Verified compatibility with OBS Studio on this hardware/session.
