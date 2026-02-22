# Default recipe
default:
    @just --list

# Build the kinewire daemon in release mode
build:
    cargo build --release

# Build the Debian package (requires cargo-deb)
deb:
    cargo deb

# Build the RPM package (requires cargo-generate-rpm)
rpm:
    cargo generate-rpm

# Install kinewire to the system (requires sudo)
install: build
    sudo cp target/release/kinewire /usr/bin/kinewire
    sudo cp packaging/99-kinewire.rules /usr/lib/udev/rules.d/99-kinewire.rules
    sudo cp packaging/kinewire.service /usr/lib/systemd/user/kinewire.service
    sudo udevadm control --reload-rules
    sudo udevadm trigger
    systemctl --user daemon-reload
    @echo "======================================================================"
    @echo "Kinewire has been installed successfully."
    @echo "To enable the service for your current user, run:"
    @echo ""
    @echo "  systemctl --user enable --now kinewire"
    @echo "======================================================================"

# Uninstall kinewire from the system (requires sudo)
uninstall:
    -systemctl --user stop kinewire 2>/dev/null
    -systemctl --user disable kinewire 2>/dev/null
    sudo rm -f /usr/bin/kinewire
    sudo rm -f /usr/lib/udev/rules.d/99-kinewire.rules
    sudo rm -f /usr/lib/systemd/user/kinewire.service
    sudo udevadm control --reload-rules
    systemctl --user daemon-reload
    @echo "Kinewire has been uninstalled."

# Format code
fmt:
    cargo fmt --all

# Lint Rust code with cargo fmt and clippy')]
lint:
    cargo fmt --all --check
    cargo clippy --all-features --all-targets --workspace --locked


# Clean project artifacts
clean:
    #!/usr/bin/env bash
    set +e
    cargo cache -a || true
    dirs=(
        "./target"
    )
    for item in "${dirs[@]}"; do
        test -d "$item" && rm -rf "$item"
    done
    exit 0
