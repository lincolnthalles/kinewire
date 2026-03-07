## MODIFIED Requirements

### Requirement: Track client demand across both streams for state transitions

The lifecycle controller SHALL consider demand from both color and IR PipeWire nodes when deciding state transitions. The USB streams start and stop as a unit; demand tracking is the union.

#### Scenario: Mixed client demand

- **WHEN** at least one client is active on either `Kinect V2 Color` or `Kinect V2 IR`
- **THEN** the controller transitions to `Active` and signals `Wake`
- **WHEN** no clients remain on either stream and the idle timer elapses
- **THEN** the controller transitions to `Standby` and emits `EnterStandby`

#### Scenario: IR-only demand keeps device active

- **WHEN** all color clients disconnect but IR clients remain
- **THEN** the controller stays `Active` (USB streams continue)
- **WHEN** the last IR client also disconnects
- **THEN** the idle timer begins, potentially transitioning to `Standby`
