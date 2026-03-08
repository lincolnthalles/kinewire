## Context

Kinewire is a user-space daemon that exposes the Kinect V2 as a PipeWire video source. Currently, users must:

1. Manually create udev rules for USB device access
2. Build and run the daemon manually

This change introduces native Linux packaging (deb/rpm) with systemd integration, enabling one-command installation and automatic startup.

**Constraints:**

- Daemon runs without privileges (udev rules handle device access)
- PipeWire is user-level, so daemon should be user-level service
- Packages install system-wide (requires root), but user service is per-user

## Goals / Non-Goals

**Goals:**

- Provide deb and rpm packages via GitHub Releases
- Auto-install udev rules and systemd unit via package
- Reload udev rules on package install
- Provide `just install` for local development
- Automate package builds on git tags

**Non-Goals:**

- Auto-enabling user service (requires per-user action)
- Windows or macOS support
- Distribution in apt/yum official repositories
- GUI installer or configuration tool

## Decisions

### D1: User-level vs System-level systemd service

**Decision:** User-level service (`systemctl --user`)

**Rationale:**

- PipeWire is user-level; system-level service would need user bus access
- Webcam use-case is desktop-oriented (user logs in → daemon starts)
- No root privileges needed at runtime
- Standard pattern for desktop services (pipewire, wireplumber, etc.)

**Alternatives considered:**

- System-level service: Overkill for desktop use, adds complexity with user bus access

### D2: Package scripts: what to automate

**Decision:** Package scripts (postinst/%post) handle udev reload only, and print a clear warning/instruction with the command the user should run. The user must manually enable the service.

**Rationale:**

- Package scripts run as root, cannot affect active user sessions.
- `systemctl --user enable` is per-user; it cannot be reliably executed for the active user by the root installer.
- Printing a warning with the exact command (e.g. `systemctl --user enable --now kinewire`) bridges the gap safely.
- Explicit user action documents intent and avoids surprises.

**Alternatives considered:**

- `systemctl --global enable`: This would enable the service for all users on their next login (adding symlinks to `/etc/systemd/user/...`). Currently rejected because it requires admin intent to run the daemon for _everyone_, rather than just the user who needs it, but it is a viable standard alternative if we prefer "install = enabled for all".

### D3: udev rules strategy

**Decision:** Use `MODE="0666"` with `TAG+="uaccess"` for modern logind integration

**Rationale:**

- `TAG+="uaccess"` integrates with systemd-logind for ACL-based access
- `MODE="0666"` as fallback for older systems
- Both Kinect PIDs (0x02c4, 0x02d8) covered

**Alternatives considered:**

- `GROUP="video"`: Requires group membership setup
- `MODE="0666"` only: Works but less integrated with modern desktop

### D4: Packaging tools

**Decision:** `cargo-deb` for deb, `cargo-generate-rpm` for rpm

**Rationale:**

- Native Cargo integration, config in `Cargo.toml`
- No external build scripts needed
- Well-maintained, widely used

**Alternatives considered:**

- Manual `dpkg-deb`/`rpmbuild`: More boilerplate, harder to maintain
- `nfpm`: Generic but less Cargo-native

### D5: CI/CD approach

**Decision:** GitHub Actions triggered on `v*` tags, single ubuntu-latest runner

**Rationale:**

- Simple setup, no matrix needed (Rust is portable)
- Builds both packages in one job
- Uses `softprops/action-gh-release` for release asset upload

**Alternatives considered:**

- Multi-distro matrix: Overkill for Rust binaries
- External CI (CircleCI, etc.): GitHub-native is simpler

## Risks / Trade-offs

| Risk                                          | Mitigation                                                                                       |
| --------------------------------------------- | ------------------------------------------------------------------------------------------------ |
| User forgets to enable service                | README shows clear one-time command; postinst prints reminder                                    |
| udev rules conflict with other Kinect drivers | Rules are specific to VID/PID; document uninstall steps                                          |
| Package paths differ across distros           | Standard paths (`/usr/bin`, `/usr/lib/udev`, `/usr/lib/systemd/user`) work on all target distros |
| Rust toolchain changes break CI               | Pin to `dtolnay/rust-toolchain@stable` which is well-maintained                                  |

## Migration Plan

1. Merge packaging files to main
2. Create `v0.1.0` tag → triggers CI → publishes release with deb/rpm
3. Update README with installation instructions
4. Users install package, run `systemctl --user enable --now kinewire`

**Rollback:** Users can `just uninstall` or remove package via system package manager. No persistent state changes beyond udev rules and service symlinks.

## Open Questions

None - design is straightforward. Implementation proceeds to specs and tasks.
