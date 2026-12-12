# Kinewire

<img height="128" src="icon.svg" alt="app-icon" align="right" />

Kinewire is a user-space daemon to use the Kinect 2 as a webcam on Linux via PipeWire.

> Kinect 2 is the Xbox One Kinect, sold from 2013 to 2017. It can be used on a PC with the Kinect Adapter or via a hardware mod.

[![Ask DeepWiki](https://deepwiki.com/badge.svg)](https://deepwiki.com/lincolnthalles/kinewire)

## Highlights

- Runs under 15 MB of RAM with low CPU usage.
- Efficient idling: turns the Kinect off when no clients are connected for 4 seconds and turns it back on when a client reconnects.
- Handles corrupted frames without disrupting the stream.

## Requirements

- Kinect 2
- A mainstream Linux distribution with PipeWire v0.3.34+
- An x86-64-v3 CPU: Intel Haswell (4th gen) / AMD Excavator (2015+) or newer

## Usage

1. Install Kinewire
2. Start the service for your user

> [!IMPORTANT]
> As PipeWire video capture is relatively new, many applications still don't support it as of Feb 2026.
>
> To overcome this, use OBS Studio to capture the Kinect video and share it with other applications via its virtual camera feature, which relies on V4L2.

## Installation

Pre-built packages are available on the [Releases](https://github.com/lincolnthalles/kinewire/releases) page.

### Debian / Ubuntu

Download and install the latest `.deb` package:

```bash
curl -s https://api.github.com/repos/lincolnthalles/kinewire/releases/latest \
  | grep "browser_download_url.*deb\"" \
  | cut -d '"' -f 4 \
  | curl -L -o kinewire_latest.deb -  
sudo dpkg -i kinewire_*.deb
```

### Fedora / RHEL

Download and install the latest `.rpm` package:

```bash
curl -s https://api.github.com/repos/lincolnthalles/kinewire/releases/latest \
    | grep "browser_download_url.*rpm\"" \
    | cut -d '"' -f 4 \
    | curl -L -o kinewire-latest.rpm -  
sudo dnf install ./kinewire-*.rpm
```

### After installing the package

> [!IMPORTANT]
> Enable and start the service for your user:
>
> ```bash
> systemctl --user enable --now kinewire
> ```

### From Source

After cloning this repository, you can build and install directly from source using [`just`](https://just.systems). Make sure [rust](https://rustup.rs) is installed.

> Make sure pipewire dependencies are installed on your system:
>
> Fedora/RHEL: `sudo dnf install pipewire-devel clang-devel`
> Debian/Ubuntu: `sudo apt install libpipewire-0.3-dev libclang-dev`

#### Install

```bash
just install
```

> This recipe will build the project before installing.

> [!TIP]
> Tweak the recipes in the `justfile` if you are using a distro without systemd.

#### Uninstall

```bash
just uninstall
```

## Troubleshooting

Check the service logs:

```bash
journalctl --user -u kinewire -f
```

## Responsible AI Usage

<a href="https://daiu.org/1.0/ag-major" style="text-decoration:none; color:inherit; margin-bottom: 1em; display: block;">
  <img
    src="https://daiu.org/badge-chooser/img/daiu-ag-major.svg"
    alt="DAIU badge - AG · Major"
    style="height:32px; vertical-align:middle; margin-right:0.5rem;"
  />
</a>

## Project Status

This project is feature-complete.

The main goal was to use the Kinect 2 as a webcam on Linux without having to fix kernel modules that break from time to time with system updates, and also to remove the overhead of running ffmpeg nonstop.

There is room for improvement, like supporting the IR camera (requires [nusb supporting isochronous transfers](https://github.com/kevinmehall/nusb/issues?q=isochronous%20transfers)) and making it work with camera apps, but those are low-priority.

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
```
