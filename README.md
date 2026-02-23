# Kinewire

<img height="128" src="icon.svg" alt="app-icon" align="right" />

Kinewire is a user-space daemon to use the Xbox One Kinect (a.k.a Kinect V2) as a webcam on Linux via PipeWire.

The daemon runs under 15 MB of RAM and idles with very low CPU usage. It turns the Kinect off when no clients are connected for 10 seconds and turns it back on when a client connects to the camera.

[![Ask DeepWiki](https://deepwiki.com/badge.svg)](https://deepwiki.com/lincolnthalles/kinewire)

## Usage

As PipeWire video capture is relatively new, many applications still don't support it.

To overcome this, use OBS Studio to source the Kinect V2 video and share it with other applications via its virtual camera feature.

## Requirements

- Kinect v2
- Debian or RHEL-based Linux desktop with PipeWire
- A x86-64-v3 CPU: Intel Haswell (4th gen) / AMD Excavator (2015+) and newer

## Installation

Pre-built packages are available on the [Releases](https://github.com/lincolnthalles/kinewire/releases) page.

### Debian / Ubuntu

Download the latest `.deb` package and install it:

```bash
sudo dpkg -i kinewire_*.deb
# Or using apt:
# sudo apt install ./kinewire_*.deb
```

### Fedora / RHEL

Download the latest `.rpm` package and install it:

```bash
sudo dnf install ./kinewire-*.rpm
```

### After installing the package

Enable and start the service for your user:

```bash
systemctl --user enable --now kinewire
```

### From Source (Development)

You can build and install directly from source using [`just`](https://just.systems). Make sure [rust](https://rustup.rs) is set up.

```bash
# Build the binary
just build

# Install binary, udev rules, and systemd unit (requires sudo)
just install

# Enable the service for your user
systemctl --user enable --now kinewire
```

To uninstall:

```bash
just uninstall
```

## Acknowledgements

This project is based on the following discussions and source codes:

- [Analyzing Kinect 2 ISO data](https://groups.google.com/g/openkinect/c/8Aa8ab3aAs4)
- [libfreenect2](https://github.com/OpenKinect/libfreenect2)
- [yoshimoto/gspca-kinect2](https://github.com/yoshimoto/gspca-kinect2)
- [grandchild/gspca-kinect2](https://github.com/grandchild/gspca-kinect2)
- [jm2/gspca-kinect2](https://github.com/jm2/gspca-kinect2)

```text
├─ Analyzing Kinect 2 ISO data
├─ libfreenect2
└─ yoshimoto/gspca-kinect2
   └── grandchild/gspca-kinect2
       └── jm2/gspca-kinect2
           └── Kinewire
```
