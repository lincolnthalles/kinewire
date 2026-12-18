[private]
default:
    @just --list

# Build the Kinewire daemon in release mode
build:
    cargo build --release

# Build the Debian package (requires cargo-deb)
[group('package')]
deb:
    cargo deb

# Build the RPM package (requires cargo-generate-rpm)
[group('package')]
rpm:
    cargo generate-rpm

# Install Kinewire to the system (requires sudo)
[group('install from source')]
install: build
    sudo install -Dm 755 target/release/kinewire /usr/bin/kinewire
    sudo install -Dm 644 packaging/99-kinewire.rules /usr/lib/udev/rules.d/99-kinewire.rules
    sudo install -Dm 644 packaging/kinewire.service /usr/lib/systemd/user/kinewire.service
    sudo udevadm control --reload-rules
    sudo udevadm trigger
    systemctl --user daemon-reload
    systemctl --user enable --now kinewire
    @echo "==========================================="
    @echo " Kinewire has been installed successfully. "
    @echo "==========================================="

# Uninstall kinewire from the system (requires sudo)
[group('install from source')]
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
    dprint fmt

fmt-check:
    dprint check

# Lint Rust code with cargo fmt and clippy')]
lint:
    cargo fmt --all --check
    cargo clippy --all-features --all-targets --workspace --locked

# Run tests
test:
    cargo test --all-features --workspace --locked

# Run the hardware calibration test against an attached Kinect V2 (requires the daemon stopped or idle; detaches kernel drivers like the daemon — replug to restore them)
test-hardware-calibration:
    @echo "Prerequisite: Kinect V2 attached and its interfaces free (systemctl --user stop kinewire, or idle standby with no client demanding frames)."
    cargo test --test hardware_calibration --locked -- --include-ignored --test-threads=1 --nocapture

# Full validation (format check, lint, test)
validate: fmt-check lint test

[no-exit-message]
[script('bash')]
gate:
    if just validate >/dev/null 2>&1; then
        echo "[OK] All validations passed."
    else
        echo "[ERROR] Run 'just validate' for more details." >&2
        exit 1
    fi

# Clean project artifacts. Use --deep or -d to clean cargo cache as well.
clean deep='':
    #!/usr/bin/env bash
    set +e
    dirs=(
        "./target"
    )
    for item in "${dirs[@]}"; do
        test -d "$item" && rm -rf "$item"
    done
    if [ "{{ deep }}" = "--deep" ] || [ "{{ deep }}" = "-d" ]; then
        cargo cache -a || true
    fi

[doc('Publish a new version (bumpversion + pushtag)')]
[group('project maintainer')]
publish v:
    #!/usr/bin/env bash
    set -euo pipefail

    VERSION="v{{ trim_start_match(v, "v") }}"
    if [[ ! "$VERSION" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
        echo "Error: Version must be in format vMAJOR.MINOR.PATCH (e.g., v1.2.3)"
        exit 1
    fi

    CURRENT_BRANCH=$(git branch --show-current)
    if [ "$CURRENT_BRANCH" != "main" ]; then
        echo "Error: Must be on main branch to publish (currently on: $CURRENT_BRANCH)"
        exit 1
    fi

    if [ -n "$(git status --porcelain)" ]; then
        echo "Error: Working directory is not clean. Please commit or stash changes first."
        exit 1
    fi

    echo "Publishing release $VERSION…"
    git pull origin main

    echo "Running validation…"
    just validate

    cargo set-version "$VERSION"
    just fmt
    git add \
        ./Cargo.lock \
        ./Cargo.toml
    if ! git diff --cached --quiet; then
        git commit -m "chore: bump version to v$VERSION"
    else
        echo "Version v$VERSION already committed; nothing to commit."
    fi
    git push origin main

    if git rev-parse -q --verify "refs/tags/v$VERSION" >/dev/null; then
        echo "Error: Tag v$VERSION already exists locally; refusing to move it." >&2
        exit 1
    fi

    # This will trigger the release workflow
    echo "Creating tag v$VERSION…"
    git tag -a "v$VERSION" -m "chore: push v$VERSION"
    git push origin "v$VERSION"

    echo ""
    echo "Release $VERSION published!"
    echo "The release workflow will now:"
    echo "  - Build the project"
    echo "  - Create a GitHub release"
    echo ""
    echo "Monitor progress at: https://github.com/$(git remote get-url origin | sed 's/.*github.com[:/]//' | sed 's/\.git$//')/actions"

# Delete all GitHub Actions workflow runs for the current repository.
[group('project maintainer')]
gh-purge-workflow-runs:
    #!/usr/bin/env bash
    set -euo pipefail

    repo=$(gh repo view --json nameWithOwner -q .nameWithOwner)
    run_count=$(gh api "repos/$repo/actions/runs" --paginate --jq '.workflow_runs[].id' | wc -l)
    echo "Repo: $repo"
    echo "Workflow runs found: $run_count"
    gh api "repos/$repo/actions/runs" --paginate --jq '.workflow_runs[].id' | while read -r id; do gh api -X DELETE "repos/$repo/actions/runs/$id" >/dev/null
    echo "deleted $id"; done && remaining=$(gh api "repos/$repo/actions/runs" --paginate --jq '.workflow_runs[].id' | wc -l)
    echo "Remaining runs: $remaining"
    echo "Done!"

# Delete all cached data for the current repository.
[group('project maintainer')]
gh-purge-cache:
    gh cache delete -a
