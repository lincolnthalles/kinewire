## ADDED Requirements

### Requirement TCODE-1: In-Process JPEG Decompression

The daemon MUST decode incoming MJPEG payloads from the Kinect into uncompressed `BGRx` frames entirely within the user-space process before exposing them to PipeWire.

#### Scenario: Frame Decompression

- **WHEN** a complete JPEG payload is reconstructed from the USB bulk transfer loop
- **THEN** the daemon passes the payload to a high-performance JPEG decoder (like `turbojpeg`).
- **AND THEN** the resulting `BGRx` pixel buffer is written directly to the PipeWire mapped buffer.

### Requirement TCODE-2: Format Negotiation Support

The daemon MUST advertise the uncompressed format it produces to the PipeWire graph, enabling clients lacking MJPEG decoders (like OBS Studio and Vesktop) to consume the stream natively.

#### Scenario: Client Connection

- **WHEN** a PipeWire client (e.g., WebRTC) queries the `Kinect V2 Color` node for supported formats
- **THEN** the node responds with an `EnumFormat` property for raw `BGRx` (`1920x1080`, `30fps`).
- **AND THEN** the daemon decodes JPEG frames into that negotiated format.

### Requirement TCODE-3: Mappable Buffer Negotiation

The daemon MUST request buffer constraints that result in mappable PipeWire buffers for the raw stream.

#### Scenario: Buffer Allocation

- **WHEN** the stream connects
- **THEN** it includes `ParamBuffers` constraints for frame `size`, `stride`, and `dataType` (`MemPtr`/`MemFd`)
- **AND THEN** process callbacks receive writable mapped buffer slices for decoded frame delivery.
