# Dev Installer

## Purpose

Define the just recipes used to install, uninstall, build, and package kinewire during development.

## Requirements

### Requirement: Justfile provides install recipe

The project SHALL include a `justfile` with an `install` recipe that installs kinewire to the system.

#### Scenario: Install recipe installs the daemon

- **WHEN** user runs `just install`
- **THEN** a release build of kinewire is installed to the system
- **AND THEN** udev rules and the systemd user unit are installed (see package-distribution, systemd-integration)
- **AND THEN** udev rules are reloaded, connected devices are re-evaluated, and systemd user units are reloaded

### Requirement: Justfile provides uninstall recipe

The project SHALL include a `justfile` with an `uninstall` recipe that removes kinewire from the system.

#### Scenario: Uninstall recipe removes the daemon

- **WHEN** user runs `just uninstall`
- **THEN** the kinewire binary, udev rules, and systemd user unit are removed (see package-distribution, systemd-integration)
- **AND THEN** the user service is stopped and disabled if it was running
- **AND THEN** udev rules are reloaded

### Requirement: Justfile provides build recipe

The project SHALL include a `justfile` with a `build` recipe for release builds.

#### Scenario: Build recipe produces a release binary

- **WHEN** user runs `just build`
- **THEN** a release build of the kinewire binary is produced

### Requirement: Justfile provides package build recipes

The project SHALL include `justfile` recipes for building deb and rpm packages.

#### Scenario: Deb recipe generates deb package

- **WHEN** user runs `just deb`
- **THEN** a `.deb` package is produced (see package-distribution)

#### Scenario: Rpm recipe generates rpm package

- **WHEN** user runs `just rpm`
- **THEN** an `.rpm` package is produced (see package-distribution)
