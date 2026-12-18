//! Calibration data structures and parsing for Kinect v2 factory calibration.

use serde::Serialize;

/// Color camera intrinsic and depth-to-color mapping parameters (page 0x04).
///
/// Reference: [`kinect2.h:kinect2_color_camera_param`](https://github.com/yoshimoto/gspca-kinect2/blob/master/kinect2.h#L30)
#[derive(Debug, Clone, Serialize)]
#[allow(dead_code)]
pub struct ColorCameraParam {
    pub table_id: u8,
    pub f: f32,
    pub cx: f32,
    pub cy: f32,
    pub shift_d: f32,
    pub shift_m: f32,
    pub mx_x3y0: f32,
    pub mx_x0y3: f32,
    pub mx_x2y1: f32,
    pub mx_x1y2: f32,
    pub mx_x2y0: f32,
    pub mx_x0y2: f32,
    pub mx_x1y1: f32,
    pub mx_x1y0: f32,
    pub mx_x0y1: f32,
    pub mx_x0y0: f32,
    pub my_x3y0: f32,
    pub my_x0y3: f32,
    pub my_x2y1: f32,
    pub my_x1y2: f32,
    pub my_x2y0: f32,
    pub my_x0y2: f32,
    pub my_x1y1: f32,
    pub my_x1y0: f32,
    pub my_x0y1: f32,
    pub my_x0y0: f32,
}

/// Depth camera intrinsic and distortion parameters (page 0x03).
///
/// Reference: [`kinect2.h:kinect2_depth_camera_param`](https://github.com/yoshimoto/gspca-kinect2/blob/master/kinect2.h#L73).
#[derive(Debug, Clone, Serialize)]
pub struct DepthCameraParam {
    pub fx: f32,
    pub fy: f32,
    pub unknown0: f32,
    pub cx: f32,
    pub cy: f32,
    pub k1: f32,
    pub k2: f32,
    pub p1: f32,
    pub p2: f32,
    pub k3: f32,
}

/// All factory calibration reading from the device.
#[derive(Debug, Clone, Serialize)]
pub struct Calibration {
    pub color: ColorCameraParam,
    pub depth: DepthCameraParam,
}

// -- parsing helpers --
fn read_u8(buf: &[u8], offset: &mut usize) -> u8 {
    let v = buf[*offset];
    *offset += 1;
    v
}

fn read_f32(buf: &[u8], offset: &mut usize) -> f32 {
    let bytes: [u8; 4] = buf[*offset..*offset + 4].try_into().unwrap();
    *offset += 4;
    f32::from_le_bytes(bytes)
}
// --

pub fn parse_color_param(buf: &[u8]) -> anyhow::Result<ColorCameraParam> {
    // Reply buffers carry 105 bytes; the fields below consume the first 101 (1 u8 + 25 f32s).
    if buf.len() < 105 {
        anyhow::bail!("color param too short: {} bytes", buf.len());
    }
    let mut o = 0;
    Ok(ColorCameraParam {
        table_id: read_u8(buf, &mut o),
        f: read_f32(buf, &mut o),
        cx: read_f32(buf, &mut o),
        cy: read_f32(buf, &mut o),
        shift_d: read_f32(buf, &mut o),
        shift_m: read_f32(buf, &mut o),
        mx_x3y0: read_f32(buf, &mut o),
        mx_x0y3: read_f32(buf, &mut o),
        mx_x2y1: read_f32(buf, &mut o),
        mx_x1y2: read_f32(buf, &mut o),
        mx_x2y0: read_f32(buf, &mut o),
        mx_x0y2: read_f32(buf, &mut o),
        mx_x1y1: read_f32(buf, &mut o),
        mx_x1y0: read_f32(buf, &mut o),
        mx_x0y1: read_f32(buf, &mut o),
        mx_x0y0: read_f32(buf, &mut o),
        my_x3y0: read_f32(buf, &mut o),
        my_x0y3: read_f32(buf, &mut o),
        my_x2y1: read_f32(buf, &mut o),
        my_x1y2: read_f32(buf, &mut o),
        my_x2y0: read_f32(buf, &mut o),
        my_x0y2: read_f32(buf, &mut o),
        my_x1y1: read_f32(buf, &mut o),
        my_x1y0: read_f32(buf, &mut o),
        my_x0y1: read_f32(buf, &mut o),
        my_x0y0: read_f32(buf, &mut o),
    })
}

pub fn parse_depth_param(buf: &[u8]) -> anyhow::Result<DepthCameraParam> {
    if buf.len() < 40 {
        anyhow::bail!("depth param too short: {} bytes", buf.len());
    }
    let mut o = 0;
    Ok(DepthCameraParam {
        fx: read_f32(buf, &mut o),
        fy: read_f32(buf, &mut o),
        unknown0: read_f32(buf, &mut o),
        cx: read_f32(buf, &mut o),
        cy: read_f32(buf, &mut o),
        k1: read_f32(buf, &mut o),
        k2: read_f32(buf, &mut o),
        p1: read_f32(buf, &mut o),
        p2: read_f32(buf, &mut o),
        k3: read_f32(buf, &mut o),
    })
}
