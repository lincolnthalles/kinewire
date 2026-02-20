## ADDED Requirements

### Requirement USB-1: Device Claiming

The daemon MUST exclusively claim the Kinect V2 USB interfaces required for control, color, and depth streams using the `nusb` crate.

#### Scenario: Daemon Startup

- **WHEN** the daemon starts
- **THEN** it must locate the Kinect V2 device (Vendor ID `0x045e`, Product ID `0x02d8` or `0x02c4`)
- **AND THEN** successfully claim the necessary interfaces without kernel driver interference (detaching generic drivers if necessary).

### Requirement USB-2: Command Sequences

The daemon MUST send the correct `REQUEST_MAGIC` initialization sequences to start the depth and color streams.

#### Scenario: Sending Commands (usbfs OUT Quirk Workaround)

```gherkin
GIVEN the daemon needs to send a command via the `0x02` Bulk OUT endpoint
WHEN the transfer is submitted and the host controller marks it as stalled or timed out
THEN the daemon MUST aggressively catch and ignore the timeout, proceeding immediately to the completion packet read
AND THEN verifies the `RESPONSE_MAGIC` from the `0x81` IN endpoint to confirm the command was processed by the hardware.
```

### Requirement USB-3: Async USB Transfers

The daemon MUST handle bulk (Color) and isochronous (Depth) transfers asynchronously.

#### Scenario: Continuous Streaming

- **WHEN** streams are active
- **THEN** the daemon maintains a queue of asynchronous bulk and isochronous requests to ensure no frames are dropped due to transfer stalls.

### Requirement USB-4: Transfer Fault Recovery

The daemon MUST recover from transient USB transfer failures without requiring a process restart.

#### Scenario: Temporary Transfer Failure

- **WHEN** one or more transfer requests fail due to a transient I/O error or timeout
- **THEN** the daemon logs the failure with context
- **AND THEN** retries transfer submission using bounded backoff
- **AND THEN** resumes active streaming when the device is responsive again.

### Requirement USB-5: Bounded Buffering

The daemon MUST enforce bounded buffering for incoming USB payloads.

#### Scenario: Consumer Backpressure

- **WHEN** downstream parsing or output cannot keep up temporarily
- **THEN** the daemon limits queued payload/frame state to configured bounds
- **AND THEN** drops the oldest stale data as needed to avoid unbounded memory growth.
