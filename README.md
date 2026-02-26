# Kinewire

<img height="128" src="icon2.svg" alt="app-icon" align="right" />

Kinewire is a user-space daemon to use the Kinect 2[^1] as a webcam on Linux via PipeWire.

[![Ask DeepWiki](https://deepwiki.com/badge.svg)](https://deepwiki.com/lincolnthalles/kinewire)

## Highlights

- Runs under 15 MB of RAM with low CPU usage.
- Efficient idling: turns the Kinect off when no clients are connected for 4 seconds and turns it back on when a client connects to the camera.

## Requirements

- Kinect 2
- PipeWire v0.3.34+
- A x86-64-v3 CPU: Intel Haswell (4th gen) / AMD Excavator (2015+) or newer

## Usage

1. Install Kinewire
2. Start the service for your user

> [!IMPORTANT]  
> As PipeWire video capture is relatively new, many applications still don't support it as of Feb 2026.
>
> To overcome this, use OBS Studio to source the Kinect V2 video and share it with other applications via its virtual camera feature that relies on V4L2.

## Installation

Pre-built packages are available on the [Releases](https://github.com/lincolnthalles/kinewire/releases) page.

### Debian / Ubuntu

Download the latest `.deb` package and install it:

```bash
curl -s https://api.github.com/repos/lincolnthalles/kinewire/releases/latest \
  | grep "browser_download_url.*deb\"" \
  | cut -d '"' -f 4 \
  | curl -L -o kinewire_latest.deb -  
sudo dpkg -i kinewire_*.deb
```

### Fedora / RHEL

Download the latest `.rpm` package and install it:

```bash
curl -s https://api.github.com/repos/lincolnthalles/kinewire/releases/latest \
    | grep "browser_download_url.*rpm\"" \
    | cut -d '"' -f 4 \
    | curl -L -o kinewire-latest.rpm -  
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

[^1]: Xbox One Kinect, sold from 2013 to 2017.
