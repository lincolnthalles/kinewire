<!-- markdownlint-disable blanks-around-headings blanks-around-lists no-duplicate-heading -->

# Change Log

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

<!--
Types of changes
----------------
Added: for new features.
Changed: for changes in existing functionality.
Deprecated: for soon-to-be removed features.
Removed: for now removed features.
Fixed: for any bug fixes.
Security: in case of vulnerabilities.
-->

<!-- next-header -->

## [Unreleased] - ReleaseDate

## [1.0.1] - 2026-12-18

### Added

- Added a `-v`/`--version` flag that prints the version and git hash, then exits.
- Added a `--capture=<path>` flag that saves a single valid frame to a file and exits. Pass `--overwrite` to replace an existing file.

### Changed

- The Kinect now enters standby after 4 seconds without a client, down from 10 seconds.
- Standby now releases the Kinect device while idle and reconnects when a client connects.
- When no new frames arrive for 3 seconds, the last frame is now replaced with black instead of being held indefinitely.

### Fixed

- Fixed frozen frame timestamps that caused black output in apps such as GNOME Snapshot and KDE Kamoso.
- Fixed stale queued frames being replayed to lagging clients; only the newest frame is now delivered.
- Fixed corrupt or partial frames appearing after startup, wake, or reconnect; output now waits for three consecutive valid frames, and a later decode failure shows the last good frame.
- Fixed a valid short frame being discarded after a lost frame end.
- Fixed the daemon staying stuck on failing camera reads; it now ends the stream, returns to standby, and reconnects when a client connects.
- Fixed shutdown waiting for reconnect backoff to finish; the daemon now exits promptly when stopped during backoff.

### Security

- **Breaking:** Other local users can no longer access the Kinect device; only the user logged in at the seat can.

## [1.0.0] - 2026-02-27

- First release.

<!-- next-url -->

[Unreleased]: https://github.com/lincolnthalles/kinewire/compare/v1.0.1...HEAD
[1.0.1]: https://github.com/lincolnthalles/kinewire/compare/v1.0.1
[1.0.0]: https://github.com/lincolnthalles/kinewire/releases/tag/v1.0.0
