# idle-power-management Specification

## Purpose

TBD - created by archiving change auto-sleep-on-inactivity. Update Purpose after archive.

## Requirements

### Requirement: IPM-1 Idle Timeout Transition to Standby

The daemon MUST transition from active streaming to standby when no PipeWire clients are active for a continuous 4-second interval.

#### Scenario: Idle threshold reached

- **WHEN** the daemon observes zero active PipeWire clients continuously for 4 seconds
- **THEN** it transitions to standby state
- **AND THEN** it records the standby transition in lifecycle logs.

### Requirement: IPM-2 Standby Must Minimize Runtime Work

In standby state, the daemon MUST minimize CPU usage by stopping Kinect stream activity and avoiding frame ingest or decode work.

#### Scenario: Daemon is in standby

- **WHEN** standby is active
- **THEN** Kinect color/depth streaming is stopped
- **AND THEN** USB ingest and frame decode loops do not process new image data.

### Requirement: IPM-3 Automatic Wake on New Client Demand

The daemon MUST automatically wake from standby and reinitialize Kinect streaming when a new PipeWire client becomes active.

#### Scenario: Client connects while in standby

- **WHEN** at least one PipeWire client becomes active during standby
- **THEN** the daemon reinitializes Kinect streaming lifecycle steps
- **AND THEN** frame delivery resumes without requiring a daemon restart.

### Requirement: IPM-4 Idle Debounce Against Client Churn

The daemon MUST debounce short client disconnects so it does not enter standby before the 4-second idle interval completes.

#### Scenario: Brief disconnect shorter than threshold

- **WHEN** all clients disconnect but at least one client reconnects before 4 seconds elapse
- **THEN** the daemon remains in active streaming state
- **AND THEN** standby is not entered for that transient disconnect.

### Requirement: IPM-5 Notify PipeWire Provider on Standby

The idle power management MUST signal the PipeWire provider to clear its frame buffer when entering standby.

#### Scenario: Standby triggers frame buffer clear

- **WHEN** the daemon executes `EnterStandby` action
- **THEN** the PipeWire provider is notified to clear its frame buffer
- **AND THEN** frame buffer is cleared before Kinect streams are stopped
