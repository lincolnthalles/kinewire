# Kinewire

Kinewire is a user-space daemon to use the Xbox One Kinect (a.k.a Kinect v2) as a webcam on Linux via PipeWire.

## udev rules

```bash
echo 'SUBSYSTEM=="usb", ATTR{idVendor}=="045e", ATTR{idProduct}=="02c4", MODE="0666"' | sudo tee /etc/udev/rules.d/99-kinect.rules
echo 'SUBSYSTEM=="usb", ATTR{idVendor}=="045e", ATTR{idProduct}=="02d8", MODE="0666"' | sudo tee -a /etc/udev/rules.d/99-kinect.rules
sudo udevadm control --reload-rules && sudo udevadm trigger
```

## Getting a flamegraph

The project is configured to build for `x86-64-v3` by default (via `.cargo/config.toml`).

```bash
cargo build --release

timeout 15s flamegraph -- target/release/kinewire

flamegraph --perfdata perf.data -o flamegraph.svg
```

## Acknowledgements

This driver is based on the following discussions and source codes:

* [libfreenect2](https://github.com/OpenKinect/libfreenect2)
* [Analyzing Kinect 2 ISO data](https://groups.google.com/g/openkinect/c/8Aa8ab3aAs4)
* [yoshimoto/gspca-kinect2](https://github.com/yoshimoto/gspca-kinect2)
* [grandchild/gspca-kinect2](https://github.com/grandchild/gspca-kinect2)
* [jm2/gspca-kinect2](https://github.com/jm2/gspca-kinect2)

```text
├─ libfreenect2
├─ Analyzing Kinect 2 ISO data
└─ yoshimoto/gspca-kinect2
   └── grandchild/gspca-kinect2
       └── jm2/gspca-kinect2
           └── Kinewire
```
