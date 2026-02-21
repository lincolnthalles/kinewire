## Why

Users currently must manually set up udev rules and run the daemon manually, creating friction for adoption. Packaging the daemon with native deb/rpm packages and systemd integration enables one-command installation and automatic startup, making Kinewire accessible to non-technical users and suitable for production deployments.

## What Changes

- Add udev rules for Kinect V2 USB device access (VID 0x045e, PIDs 0x02c4 and 0x02d8)
- Add user-level systemd service unit for automatic startup
- Add `cargo-deb` configuration for Debian/Ubuntu packages
- Add `cargo-generate-rpm` configuration for Fedora/RHEL packages
- Add maintainer scripts (postinst/postrm) for udev reload on package install/remove
- Add `justfile` with `install` and `uninstall` recipes for local development
- Add GitHub Actions workflow for automated release builds
- Update README with installation instructions for packages and source installs

## Capabilities

### New Capabilities

- `systemd-integration`: User-level systemd service for automatic daemon startup and lifecycle management
- `package-distribution`: Native deb and rpm packages with udev rules, systemd unit, and maintainer scripts
- `dev-installer`: Justfile recipes for local install/uninstall from source

### Modified Capabilities

None - this change adds new distribution mechanisms without modifying existing daemon behavior.

## Impact

- **New files**: `packaging/` directory with udev rules, systemd unit, maintainer scripts, RPM spec
- **New files**: `justfile` for development tasks
- **New files**: `.github/workflows/release.yml` for CI/CD
- **Modified files**: `Cargo.toml` (add deb/rpm metadata)
- **Modified files**: `README.md` (add installation documentation)
- **Dependencies**: Requires `cargo-deb` and `cargo-generate-rpm` for package builds
- **System requirements**: pipewire >= 0.3.34
