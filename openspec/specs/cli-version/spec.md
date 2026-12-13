# CLI Version

## Purpose

Provide users a way to query the installed kinewire version for debugging, support requests, and verification.

## Requirements

### Requirement: Version flag displays program version

The system SHALL accept `--version` and `-v` command-line arguments to display version information.

#### Scenario: Long form version flag

- **WHEN** user runs `kinewire --version`
- **THEN** system prints version in format `kinewire <version> (<git-hash>)` to stdout
- **AND** system exits with code 0

#### Scenario: Short form version flag

- **WHEN** user runs `kinewire -v`
- **THEN** system prints version in format `kinewire <version> (<git-hash>)` to stdout
- **AND** system exits with code 0

### Requirement: Version output includes git hash

The system SHALL include the git commit hash in version output when available.

#### Scenario: Git hash available

- **WHEN** program was built with git hash embedded
- **THEN** version output includes short commit hash (e.g., `kinewire 1.0.0 (abc123)`)

#### Scenario: Git hash unavailable

- **WHEN** program was built without git hash
- **THEN** version output shows `unknown` (e.g., `kinewire 1.0.0 (unknown)`)

### Requirement: Daemon does not start when version flag is present

The system SHALL exit immediately after printing version information without initializing the daemon.

#### Scenario: No daemon initialization

- **WHEN** user runs `kinewire --version`
- **THEN** no PipeWire connections are established
- **AND** no USB device initialization occurs
- **AND** no logging subsystem is initialized

#### Scenario: Version and capture provided together

- **WHEN** user runs `kinewire --version --capture=/tmp/frame.jpg`
- **THEN** system prints version output
- **AND** system exits with code 0
- **AND** system does not initialize USB or PipeWire capture flow
