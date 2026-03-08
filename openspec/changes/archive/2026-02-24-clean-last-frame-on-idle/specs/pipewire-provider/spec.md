## ADDED Requirements

### Requirement: PW-8 Frame Buffer Clear on Standby

The PipeWire provider MUST clear its internal frame buffer when the daemon transitions to standby state.

#### Scenario: Standby transition clears frame buffer

- **WHEN** the daemon transitions to standby state
- **THEN** the `last_frame` buffer is cleared to black (all zeros)
- **AND THEN** subsequent clients connecting see a black frame before fresh frames arrive

#### Scenario: Active streaming preserves frame buffer

- **WHEN** the daemon is actively streaming
- **AND** a corrupted frame is decoded
- **THEN** the last good frame is still displayed (tearing fix preserved)
