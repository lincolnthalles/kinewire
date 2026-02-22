# in-process-transcoding Specification

## Purpose

TBD - created by archiving change port-to-zune-jpeg. Update Purpose after archive.

## Requirements

### Requirement: In-Process JPEG Decompression

The daemon MUST decode incoming MJPEG payloads from the Kinect into uncompressed `BGRx` frames entirely within the user-space process before exposing them to PipeWire.

#### Scenario: Frame Decompression Uses Rust Decoder

- **WHEN** a complete JPEG payload is reconstructed from the USB transfer loop
- **THEN** the daemon decodes it using `zune-jpeg`
- **AND THEN** writes decoded bytes into the mapped PipeWire output buffer.

### Requirement: Pure-Rust JPEG Decode Dependency

The daemon MUST implement JPEG decoding without linking `libjpeg-turbo` through `turbojpeg`.

#### Scenario: Build Dependency Check

- **WHEN** the project dependencies are resolved
- **THEN** `turbojpeg` is absent from the dependency graph for `kinewire`
- **AND THEN** JPEG decoding support is provided by `zune-jpeg`.

### Requirement: Output Colorspace Compatibility

The daemon MUST preserve PipeWire client compatibility by publishing valid raw `BGRx`-compatible frame bytes for each successful decode.

#### Scenario: Decoder Output Colorspace Differs

- **WHEN** `zune-jpeg` does not expose direct `BGRA` output for a frame
- **THEN** the daemon applies a bounded conversion step from the supported decoder output into `BGRx`/`BGRA`
- **AND THEN** publishes chunk metadata that matches the converted buffer.

### Requirement: Decode Failure Resilience

The daemon MUST keep the PipeWire stream alive when a JPEG frame fails to decode.

#### Scenario: Corrupt or Unsupported JPEG Frame

- **WHEN** `zune-jpeg` returns a decode error
- **THEN** the daemon logs the error and emits an empty chunk for that cycle
- **AND THEN** continues processing subsequent frames without crashing the PipeWire thread.
