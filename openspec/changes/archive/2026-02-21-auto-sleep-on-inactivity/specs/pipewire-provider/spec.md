## ADDED Requirements

### Requirement: PW-6 Client Activity Signal

The PipeWire provider MUST expose whether at least one downstream client is actively consuming the stream so lifecycle orchestration can apply idle power management.

#### Scenario: Client begins consuming stream

- **WHEN** the PipeWire stream transitions to an active consumer state
- **THEN** the provider reports active-client status to the daemon lifecycle controller.

#### Scenario: Last active client disconnects

- **WHEN** the PipeWire stream no longer has active consumers
- **THEN** the provider reports inactive-client status to the daemon lifecycle controller.

### Requirement: PW-7 Provider Availability During Device Standby

The PipeWire provider MUST remain registered and discoverable while Kinect hardware streaming is in standby.

#### Scenario: Standby with no clients

- **WHEN** the daemon enters standby
- **THEN** the `Video/Source` node remains present in PipeWire
- **AND THEN** new clients can discover and connect to trigger wake.
