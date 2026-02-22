## ADDED Requirements

### Requirement: Systemd service unit is installed

The package SHALL install a user-level systemd service unit at `/usr/lib/systemd/user/kinewire.service`.

#### Scenario: Service unit file exists after package install

- **WHEN** package is installed
- **THEN** file `/usr/lib/systemd/user/kinewire.service` exists with correct permissions (644)

### Requirement: Service starts after PipeWire

The systemd service unit SHALL declare dependencies ensuring it starts after PipeWire is available.

#### Scenario: Service waits for PipeWire

- **WHEN** systemd evaluates service dependencies
- **THEN** service has `After=pipewire.service` and `Requires=pipewire.service` directives

### Requirement: Service binary path is correct

The systemd service unit SHALL reference the installed binary at `/usr/bin/kinewire`.

#### Scenario: ExecStart points to correct binary

- **WHEN** systemd parses the service unit
- **THEN** `ExecStart` directive is set to `/usr/bin/kinewire`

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
