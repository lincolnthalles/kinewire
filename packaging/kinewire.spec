Name: kinewire
Version: %{_version}
Release: 1%{?dist}
Summary: Kinewire Daemon - Kinect V2 PipeWire integration
License: GPL-2.0-or-later
URL: https://github.com/lincolnthalles/kinewire

BuildRequires: systemd-rpm-macros
Requires: pipewire >= 0.3.34

%description
Kinewire is a user-space daemon that exposes the Kinect V2 as a PipeWire video source.

%prep

%build

%install
# The installation of files is handled by cargo-generate-rpm's asset configuration

%post
# Reload udev rules
/usr/bin/udevadm control --reload-rules || true
/usr/bin/udevadm trigger || true

echo ""
echo "======================================================================"
echo "Kinewire has been installed successfully."
echo "To enable the service for your current user, run:"
echo ""
echo "  systemctl --user enable --now kinewire"
echo ""
echo "Note: PipeWire is user-level, so do not run this as root / with sudo."
echo "======================================================================"
echo ""

%postun
if [ $1 -eq 0 ]; then
    # Reload udev rules after removal runs
    /usr/bin/udevadm control --reload-rules || true
    echo "Kinewire has been removed."
    echo "If the service is still running for your user, you may want to run:"
    echo "  systemctl --user stop kinewire"
fi
