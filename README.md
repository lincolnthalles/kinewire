# gspca-kinect2

Linux kernel driver for the "Kinect for Windows 2" sensor.

## Build & install

Build

```bash
make
```

Alternatively, using standard kbuild out-of-tree invocations:

```bash
make -C /lib/modules/`uname -r`/build M=`pwd` clean
make -C /lib/modules/`uname -r`/build M=`pwd` modules
```

If you already installed original `gspca_main` driver, remove it first.

```bash
sudo /sbin/rmmod gspca_main
```

Then, install and load the drivers using the Makefile target:

```bash
sudo make install
```

## Usage

This driver provides two v4l2 interfaces per a single kinect sensor; color camera is mapped to /dev/video0, and depth camera is mapped to /dev/video1. If you have two or more sensors, they shall be mappaed to /dev/videoX, where X are (2*n) for n-th color and (2*n+1) for n-th depth.

### Capture color video

```bash
ffmpeg  -framerate 30 -video_size 640x480 -i /dev/video0  test.avi  
mplayer test.avi  
```

## Using Kinect v2 it as a webcam

### Requirements

* Linux 3.x+
* `v4l2loopback` securely installed. You can clone and install it out-of-tree:

  ```bash
  git clone https://github.com/umlaeute/v4l2loopback.git
  cd v4l2loopback
  make KERNELRELEASE=$(uname -r)
  sudo make install
  sudo depmod -a
  echo "options video_nr=7 card_label='Kinect v2'" | sudo tee /etc/modprobe.d/v4l2loopback.conf
  ffmpeg -i /dev/video0 -vsync drop -filter:v fps=30,scale=1280:-1,hflip -pix_fmt yuyv422 -color_trc bt709 -color_primaries bt709 -color_range tv -f v4l2 /dev/video7
  ```

### Misc

```bash
v4l-info /dev/video0  
v4l-info /dev/video1  
v4l2ucp preview  
```

## Acknowledgements

This driver is based on the following discussions and source codes:

* [libfreenect2](https://github.com/OpenKinect/libfreenect2)
* [Analyzing Kinect 2 ISO data](https://groups.google.com/g/openkinect/c/8Aa8ab3aAs4)

* [yoshimoto/gspca-kinect2](https://github.com/yoshimoto/gspca-kinect2)

* [grandchild/gspca-kinect2](https://github.com/grandchild/gspca-kinect2)

* [jm2/gspca-kinect2](https://github.com/jm2/gspca-kinect2)

```text
├── libfreenect2
├── Analyzing Kinect 2 ISO data
└── yoshimoto/gspca-kinect2
    └── grandchild/gspca-kinect2
        └── jm2/gspca-kinect2
            └── This repo.
```
