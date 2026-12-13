# In-Process Transcoding

## Purpose

Define how Kinect MJPEG payloads are decoded into raw frames inside the daemon process.

## Requirements

### Requirement: In-process JPEG decompression

The daemon SHALL decode complete MJPEG payloads into raw frames within its own process before delivery to PipeWire.

#### Scenario: Complete payload

- **WHEN** a complete JPEG payload is reconstructed from the USB transfer loop
- **THEN** the daemon produces a decoded raw frame in the negotiated output format (see pipewire-provider)

### Requirement: Output compatibility

Every delivered frame SHALL contain valid bytes for the advertised output format (see pipewire-provider).

#### Scenario: Decoder output differs from the advertised format

- **WHEN** the decoder's native output is not the advertised format
- **THEN** the daemon converts it before delivery

### Requirement: Decode failure resilience

When a JPEG frame fails to decode, the daemon SHALL log the error and produce no new frame.

#### Scenario: Corrupt or unsupported frame

- **WHEN** a frame fails to decode
- **THEN** the error is logged
- **AND THEN** no new frame is produced
- **AND THEN** what is presented is decided by the provider (see pipewire-provider)
- **AND THEN** subsequent frames continue processing
