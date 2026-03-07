## MODIFIED Requirements

### Requirement: USB stream lifecycle management

The USB streaming module SHALL manage both color and depth read loops as a unit. `start_streaming` returns both a `ColorLoop` and a `DepthLoop`; `stop_streaming` tears down both.

#### Scenario: Streaming starts cleanly

- **WHEN** lifecycle action requests a wake
- **THEN** USB streaming enables video transfer functions, sets IR alt=1, starts color and depth commands
- **AND THEN** it starts the color bulk-read loop (EP 0x83) and the depth isochronous-read loop (EP 0x84)
- **AND THEN** it returns both loop handles to the session

#### Scenario: Streaming stops cleanly

- **WHEN** stop is requested
- **THEN** both loops are stopped, transfer functions disabled, and device resources released

### Requirement: Isochronous read loop for depth/IR

The USB module SHALL provide a `start_depth_loop()` that reads isochronous packets from EP 0x84, feeds them to `DepthParser`, and produces complete Y11BPACK frames on a bounded channel.

#### Scenario: Depth loop produces frames

- **WHEN** the depth loop is running
- **THEN** isochronous packets are read from EP 0x84 and fed to `DepthParser::push(pkt, pkt_size)`
- **AND THEN** complete frames are sent on the depth frame channel
- **AND THEN** if the channel is full, frames are dropped (prefer fresh data)
