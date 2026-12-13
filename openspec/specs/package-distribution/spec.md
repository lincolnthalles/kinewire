# Package Distribution

## Purpose

Define the files and metadata shipped in the kinewire deb and rpm packages and published on release.

## Requirements

### Requirement: Binary is installed

The package SHALL install the kinewire binary at `/usr/bin/kinewire`.

#### Scenario: Binary present after install

- **WHEN** package is installed
- **THEN** `/usr/bin/kinewire` exists and is executable

### Requirement: udev rules are installed

The package SHALL install udev rules at `/usr/lib/udev/rules.d/99-kinewire.rules` with permissions 644.

#### Scenario: udev rules file exists after package install

- **WHEN** package is installed
- **THEN** file `/usr/lib/udev/rules.d/99-kinewire.rules` exists with permissions 644

### Requirement: udev rules grant device access

The udev rules SHALL grant read/write access to both Kinect V2 USB devices (VID 0x045e, PIDs 0x02c4 and 0x02d8) for the active seat user, and SHALL NOT grant access to other unprivileged users.

#### Scenario: Both devices are accessible only to the seat user

- **WHEN** either Kinect V2 USB device (PID 0x02c4 or 0x02d8) is connected and a seat user is active
- **THEN** that user can read and write the device node, and no other unprivileged user can

### Requirement: systemd user unit is installed

The package SHALL install the systemd user unit at `/usr/lib/systemd/user/kinewire.service` with permissions 644 (see systemd-integration).

#### Scenario: Unit file exists after package install

- **WHEN** package is installed
- **THEN** file `/usr/lib/systemd/user/kinewire.service` exists with permissions 644

### Requirement: udev rules are reloaded on package install

After installation the package SHALL reload udev rules and re-evaluate connected devices.

#### Scenario: Updated rules apply without reboot

- **WHEN** package post-install completes
- **THEN** udev rules are reloaded
- **AND THEN** connected Kinect devices are re-evaluated

### Requirement: Debian package is generated

The build system SHALL generate a `.deb` package with all required files and metadata.

#### Scenario: deb package contains binary

- **WHEN** deb package is built
- **THEN** package contains `/usr/bin/kinewire`

#### Scenario: deb package contains udev rules

- **WHEN** deb package is built
- **THEN** package contains `/usr/lib/udev/rules.d/99-kinewire.rules`

#### Scenario: deb package contains systemd unit

- **WHEN** deb package is built
- **THEN** package contains `/usr/lib/systemd/user/kinewire.service`

#### Scenario: deb package declares pipewire dependency

- **WHEN** deb package is built
- **THEN** package metadata declares dependency on `pipewire (>= 0.3.34)`

### Requirement: RPM package is generated

The build system SHALL generate an `.rpm` package with all required files and metadata.

#### Scenario: rpm package contains binary

- **WHEN** rpm package is built
- **THEN** package contains `/usr/bin/kinewire`

#### Scenario: rpm package contains udev rules

- **WHEN** rpm package is built
- **THEN** package contains `/usr/lib/udev/rules.d/99-kinewire.rules`

#### Scenario: rpm package contains systemd unit

- **WHEN** rpm package is built
- **THEN** package contains `/usr/lib/systemd/user/kinewire.service`

#### Scenario: rpm package declares pipewire dependency

- **WHEN** rpm package is built
- **THEN** package metadata declares dependency on `pipewire >= 0.3.34`

### Requirement: GitHub Release publishes packages

When a version tag is pushed, CI SHALL build and publish deb and rpm packages to GitHub Releases.

#### Scenario: Release triggered by version tag

- **WHEN** git tag matching `v*` is pushed
- **THEN** GitHub Actions workflow is triggered

#### Scenario: Packages uploaded to release

- **WHEN** CI workflow completes
- **THEN** deb and rpm files are attached to the GitHub release as assets
