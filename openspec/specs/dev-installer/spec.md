## ADDED Requirements

### Requirement: Justfile provides install recipe

The project SHALL include a `justfile` with an `install` recipe that installs kinewire to the system.

#### Scenario: Install recipe builds and installs binary

- **WHEN** user runs `just install`
- **THEN** binary is built in release mode and installed to `/usr/bin/kinewire`

#### Scenario: Install recipe installs udev rules

- **WHEN** user runs `just install`
- **THEN** udev rules are installed to `/usr/lib/udev/rules.d/99-kinewire.rules`

#### Scenario: Install recipe installs systemd unit

- **WHEN** user runs `just install`
- **THEN** systemd user unit is installed to `/usr/lib/systemd/user/kinewire.service`

#### Scenario: Install recipe reloads udev

- **WHEN** user runs `just install`
- **THEN** `udevadm control --reload-rules` and `udevadm trigger` are executed

#### Scenario: Install recipe reloads systemd

- **WHEN** user runs `just install`
- **THEN** `systemctl --user daemon-reload` is executed

### Requirement: Justfile provides uninstall recipe

The project SHALL include a `justfile` with an `uninstall` recipe that removes kinewire from the system.

#### Scenario: Uninstall recipe removes binary

- **WHEN** user runs `just uninstall`
- **THEN** `/usr/bin/kinewire` is removed

#### Scenario: Uninstall recipe removes udev rules

- **WHEN** user runs `just uninstall`
- **THEN** `/usr/lib/udev/rules.d/99-kinewire.rules` is removed

#### Scenario: Uninstall recipe removes systemd unit

- **WHEN** user runs `just uninstall`
- **THEN** `/usr/lib/systemd/user/kinewire.service` is removed

#### Scenario: Uninstall recipe stops and disables service

- **WHEN** user runs `just uninstall`
- **THEN** user service is stopped and disabled if it was running

#### Scenario: Uninstall recipe reloads udev

- **WHEN** user runs `just uninstall`
- **THEN** `udevadm control --reload-rules` is executed

### Requirement: Justfile provides build recipe

The project SHALL include a `justfile` with a `build` recipe for release builds.

#### Scenario: Build recipe compiles in release mode

- **WHEN** user runs `just build`
- **THEN** `cargo build --release` is executed

### Requirement: Justfile provides package build recipes

The project SHALL include `justfile` recipes for building deb and rpm packages.

#### Scenario: Deb recipe generates deb package

- **WHEN** user runs `just deb`
- **THEN** `cargo deb` is executed

#### Scenario: Rpm recipe generates rpm package

- **WHEN** user runs `just rpm`
- **THEN** `cargo generate-rpm` is executed
