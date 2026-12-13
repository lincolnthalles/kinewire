# Systemd Integration

## Purpose

Define the user-level systemd unit that runs the kinewire daemon.

## Requirements

### Requirement: Service starts after PipeWire

The systemd service unit SHALL declare dependencies ensuring it starts after PipeWire is available.

#### Scenario: Service waits for PipeWire

- **WHEN** systemd evaluates service dependencies
- **THEN** the unit declares `After=pipewire.service` and `Requires=pipewire.service`

### Requirement: Service invokes the installed binary

The systemd service unit SHALL start the installed kinewire binary.

#### Scenario: ExecStart invokes kinewire

- **WHEN** systemd parses the service unit
- **THEN** `ExecStart` invokes the kinewire binary installed by the package (see package-distribution)

### Requirement: Service restarts on failure

The systemd service unit SHALL automatically restart on non-zero exit status.

#### Scenario: Service restarts after crash

- **WHEN** daemon exits with non-zero status
- **THEN** systemd restarts the service after `RestartSec` delay

### Requirement: Service type is simple

The systemd service unit SHALL use `Type=simple` since the daemon runs in foreground.

#### Scenario: Service uses simple type

- **WHEN** systemd starts the service
- **THEN** service is configured with `Type=simple`

### Requirement: User can enable service manually

The package SHALL NOT auto-enable the user service. Users MUST enable it explicitly.

#### Scenario: Service not enabled after install

- **WHEN** package is installed
- **THEN** user service is NOT automatically enabled or started

#### Scenario: User can enable service

- **WHEN** user runs `systemctl --user enable --now kinewire`
- **THEN** service is enabled and started for the current user session
