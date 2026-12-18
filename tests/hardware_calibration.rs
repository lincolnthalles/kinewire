//! Opt-in hardware verification of Kinect v2 factory calibration.
//!
//! Requires an attached Kinect V2 whose interfaces are free (the
//! `kinewire` daemon stopped, or idle in standby with no client
//! demanding frames). Like the daemon, connecting detaches the kernel
//! drivers for interfaces 0 and 1; replug the device to restore them.
//! Dropping the device releases the interface claims, so a later run
//! reconnects through the same path.

use anyhow::{Context, Result};
use kinewire::calibration::{Calibration, ColorCameraParam, DepthCameraParam};
use kinewire::usb::KinectDevice;

const COLOR_FRAME_WIDTH: f32 = 1920.0;
const COLOR_FRAME_HEIGHT: f32 = 1080.0;
const DEPTH_FRAME_WIDTH: f32 = 512.0;
const DEPTH_FRAME_HEIGHT: f32 = 424.0;
const FOCAL_LENGTH_MAX: f32 = 10_000.0;

#[tokio::test]
#[ignore = "requires an attached Kinect V2 with its interfaces free"]
async fn reads_sane_factory_calibration_from_device() -> Result<()> {
    // GIVEN an attached Kinect V2 whose interfaces are free (see module docs)

    // WHEN connecting over real USB transport and reading calibration pages
    let mut device = KinectDevice::connect()
        .await
        .context("Failed to connect to Kinect V2")?;
    // A first read can consume a stale packet left by a previous session
    // on the device, leaving this connection's request/response stream
    // misaligned; retry exactly once on a fresh connection instead.
    let calibration = match device.read_calibration().await {
        Ok(calibration) => calibration,
        Err(first_error) => {
            eprintln!(
                "First calibration read failed ({first_error:#}); retrying once on a fresh connection…"
            );
            drop(device);
            let mut device = KinectDevice::connect().await.with_context(|| {
                format!("Failed to reconnect to Kinect V2 (first attempt: {first_error:#})")
            })?;
            device.read_calibration().await.with_context(|| {
                format!("Failed to read factory calibration (first attempt: {first_error:#})")
            })?
        }
    };

    // THEN the parsed values print for inspection and are sane factory values
    println!("{calibration:#?}");
    assert_calibration_is_sane(&calibration);
    Ok(())
}

fn assert_calibration_is_sane(calibration: &Calibration) {
    let Calibration { color, depth } = calibration;
    let ColorCameraParam {
        table_id: _,
        f,
        cx: color_cx,
        cy: color_cy,
        shift_d,
        shift_m,
        mx_x3y0,
        mx_x0y3,
        mx_x2y1,
        mx_x1y2,
        mx_x2y0,
        mx_x0y2,
        mx_x1y1,
        mx_x1y0,
        mx_x0y1,
        mx_x0y0,
        my_x3y0,
        my_x0y3,
        my_x2y1,
        my_x1y2,
        my_x2y0,
        my_x0y2,
        my_x1y1,
        my_x1y0,
        my_x0y1,
        my_x0y0,
    } = color;
    let DepthCameraParam {
        fx,
        fy,
        unknown0,
        cx: depth_cx,
        cy: depth_cy,
        k1,
        k2,
        p1,
        p2,
        k3,
    } = depth;

    for (name, value) in [
        ("color.f", *f),
        ("color.cx", *color_cx),
        ("color.cy", *color_cy),
        ("color.shift_d", *shift_d),
        ("color.shift_m", *shift_m),
        ("color.mx_x3y0", *mx_x3y0),
        ("color.mx_x0y3", *mx_x0y3),
        ("color.mx_x2y1", *mx_x2y1),
        ("color.mx_x1y2", *mx_x1y2),
        ("color.mx_x2y0", *mx_x2y0),
        ("color.mx_x0y2", *mx_x0y2),
        ("color.mx_x1y1", *mx_x1y1),
        ("color.mx_x1y0", *mx_x1y0),
        ("color.mx_x0y1", *mx_x0y1),
        ("color.mx_x0y0", *mx_x0y0),
        ("color.my_x3y0", *my_x3y0),
        ("color.my_x0y3", *my_x0y3),
        ("color.my_x2y1", *my_x2y1),
        ("color.my_x1y2", *my_x1y2),
        ("color.my_x2y0", *my_x2y0),
        ("color.my_x0y2", *my_x0y2),
        ("color.my_x1y1", *my_x1y1),
        ("color.my_x1y0", *my_x1y0),
        ("color.my_x0y1", *my_x0y1),
        ("color.my_x0y0", *my_x0y0),
        ("depth.fx", *fx),
        ("depth.fy", *fy),
        ("depth.unknown0", *unknown0),
        ("depth.cx", *depth_cx),
        ("depth.cy", *depth_cy),
        ("depth.k1", *k1),
        ("depth.k2", *k2),
        ("depth.p1", *p1),
        ("depth.p2", *p2),
        ("depth.k3", *k3),
    ] {
        assert!(value.is_finite(), "{name} is not finite: {value}");
    }

    assert_focal_is_sane("color.f", *f);
    assert_focal_is_sane("depth.fx", *fx);
    assert_focal_is_sane("depth.fy", *fy);
    assert_principal_point_is_in_frame("color.cx", *color_cx, COLOR_FRAME_WIDTH);
    assert_principal_point_is_in_frame("color.cy", *color_cy, COLOR_FRAME_HEIGHT);
    assert_principal_point_is_in_frame("depth.cx", *depth_cx, DEPTH_FRAME_WIDTH);
    assert_principal_point_is_in_frame("depth.cy", *depth_cy, DEPTH_FRAME_HEIGHT);
}

fn assert_focal_is_sane(name: &str, value: f32) {
    assert!(
        value > 0.0 && value < FOCAL_LENGTH_MAX,
        "{name} focal length out of range (0, {FOCAL_LENGTH_MAX}): {value}"
    );
}

fn assert_principal_point_is_in_frame(name: &str, value: f32, frame_size: f32) {
    assert!(
        (0.0..=frame_size).contains(&value),
        "{name} principal point outside frame size {frame_size}: {value}"
    );
}
