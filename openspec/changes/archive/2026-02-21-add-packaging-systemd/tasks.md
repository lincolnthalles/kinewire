## 1. Packaging Directory and Core Files

- [x] 1.1 Create `packaging/` directory
- [x] 1.2 Create `packaging/99-kinewire.rules` with udev rules for both Kinect V2 device IDs
- [x] 1.3 Create `packaging/kinewire.service` user-level systemd unit

## 2. Debian Package Scripts

- [x] 2.1 Create `packaging/postinst` script to reload udev rules
- [x] 2.2 Create `packaging/postrm` script to reload udev rules on removal

## 3. RPM Package Specification

- [x] 3.1 Create `packaging/kinewire.spec` with build/install instructions and %post/%postun hooks

## 4. Cargo.toml Configuration

- [x] 4.1 Add `[package.metadata.deb]` section with assets and maintainer scripts reference
- [x] 4.2 Add `[package.metadata.generate-rpm]` section with assets mapping

## 5. Justfile

- [x] 5.1 Create `justfile` with `build` recipe
- [x] 5.2 Add `install` recipe (build, install files, reload udev, reload systemd)
- [x] 5.3 Add `uninstall` recipe (stop service, remove files, reload udev/systemd)
- [x] 5.4 Add `deb` recipe to build debian package
- [x] 5.5 Add `rpm` recipe to build rpm package

## 6. GitHub Actions CI

- [x] 6.1 Create `.github/workflows/release.yml` triggered on `v*` tags
- [x] 6.2 Configure Rust toolchain installation
- [x] 6.3 Configure cargo-deb and cargo-generate-rpm installation
- [x] 6.4 Configure build and package steps
- [x] 6.5 Configure release asset upload

## 7. Documentation

- [x] 7.1 Update `README.md` with installation section (from source with just)
- [x] 7.2 Add Debian/Ubuntu package installation instructions
- [x] 7.3 Add Fedora/RHEL package installation instructions
- [x] 7.4 Remove or update existing manual udev rules section

## 8. Verification

- [x] 8.1 Test `just build` succeeds
- [x] 8.2 Test `just install` installs all files correctly
- [x] 8.3 Test `just uninstall` removes all files correctly
- [x] 8.4 Test `cargo deb` generates valid deb package
- [x] 8.5 Test `cargo generate-rpm` generates valid rpm package
