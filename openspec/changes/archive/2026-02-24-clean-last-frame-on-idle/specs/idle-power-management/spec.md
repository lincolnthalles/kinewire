## ADDED Requirements

### Requirement: IPM-5 Notify PipeWire Provider on Standby

The idle power management MUST signal the PipeWire provider to clear its frame buffer when entering standby.

#### Scenario: Standby triggers frame buffer clear

- **WHEN** the daemon executes `EnterStandby` action
- **THEN** the PipeWire provider is notified to clear its frame buffer
- **AND THEN** frame buffer is cleared before Kinect streams are stopped
