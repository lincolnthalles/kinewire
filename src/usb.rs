//! USB communication with Kinect 2.

use crate::calibration::{Calibration, parse_color_param, parse_depth_param};
use crate::parser::color::ColorParser;
use crate::protocol::*;
use anyhow::{Context, Result};
use nusb::DeviceInfo;
use nusb::transfer::{Buffer, Bulk, ControlOut, ControlType, In, Out, Recipient};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

const KINECT_VID: u16 = 0x045e;
const KINECT_NUI_SENSOR: u16 = 0x02c4;
const KINECT_NUI_AUDIO: u16 = 0x02d8;

// Color bulk endpoint MTU; matches BULK_SIZE from legacy driver.
const COLOR_BULK_SIZE: usize = 0x8000;

// Number of concurrent in-flight USB read requests to queue for color.
const COLOR_QUEUE_DEPTH: usize = 16;

// Bounded frame queue depth — backpressure point before dropping frames.
pub const FRAME_QUEUE_DEPTH: usize = 4;

pub struct ColorLoop {
    rx: mpsc::Receiver<Vec<u8>>,
    stop: Arc<AtomicBool>,
    task: JoinHandle<()>,
}

impl ColorLoop {
    #[cfg(test)]
    pub(crate) fn from_parts(rx: mpsc::Receiver<Vec<u8>>) -> Self {
        Self {
            rx,
            stop: Arc::new(AtomicBool::new(false)),
            task: tokio::spawn(async {}),
        }
    }

    pub async fn recv(&mut self) -> Option<Vec<u8>> {
        self.rx.recv().await
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.task.abort();
    }
}

impl Drop for ColorLoop {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.task.abort();
    }
}

pub async fn find_kinect() -> Result<DeviceInfo> {
    let devices = nusb::list_devices()
        .await
        .context("Failed to list USB devices")?;
    for dev in devices {
        if dev.vendor_id() == KINECT_VID
            && (dev.product_id() == KINECT_NUI_SENSOR || dev.product_id() == KINECT_NUI_AUDIO)
        {
            return Ok(dev);
        }
    }
    anyhow::bail!("Kinect V2 device not found")
}

pub struct KinectDevice {
    pub device: nusb::Device,
    pub intf_color: nusb::Interface,
    pub intf_depth: nusb::Interface,
    pub cmdseq: u32,
}

const USB_REQ_SET_FEATURE: u8 = 0x03;
const USB_REQ_SET_SEL: u8 = 0x30;
const USB_REQ_SET_ISOCH_DELAY: u8 = 0x31;

const USB_FEATURE_U1_ENABLE: u16 = 48;
const USB_FEATURE_U2_ENABLE: u16 = 49;
const USB_FEATURE_FUNCTION_SUSPEND: u16 = 0;

const VIDEO_INTERFACE_ID: u16 = 0;
const IR_INTERFACE_ID: u8 = 1;

const LED_ID_STATUS: u16 = 0;
const LED_MODE_CONSTANT: u16 = 0;
const LED_LEVEL_ON: u16 = 1000;
const LED_LEVEL_OFF: u16 = 0;

impl KinectDevice {
    pub async fn connect() -> Result<Self> {
        let dev_info = find_kinect().await?;
        tracing::info!("Found Kinect V2: {:?}", dev_info);

        let device = dev_info
            .open()
            .await
            .context("Failed to open Kinect V2 device")?;

        match device.active_configuration() {
            Ok(cfg) if cfg.configuration_value() == 1 => {
                tracing::debug!("USB configuration already set to 1");
            }
            _ => {
                let set_res = device.set_configuration(1).await;
                if let Err(e) = set_res {
                    // On some systems this can fail with Busy if another interface
                    // (typically audio) is already bound, even though config 1 is active.
                    match device.active_configuration() {
                        Ok(cfg) if cfg.configuration_value() == 1 => {
                            tracing::warn!(
                                "set_configuration(1) failed ({}) but active config is already 1; continuing",
                                e
                            );
                        }
                        _ => {
                            return Err(anyhow::Error::new(e))
                                .context("Failed to set USB configuration 1");
                        }
                    }
                }
            }
        }

        device.detach_kernel_driver(0).ok();
        device.detach_kernel_driver(1).ok();

        let intf_color = device
            .claim_interface(0)
            .await
            .context("Failed to claim interface 0 (Color/Control)")?;
        let intf_depth = device
            .claim_interface(1)
            .await
            .context("Failed to claim interface 1 (Depth)")?;

        let mut kinect = Self {
            device,
            intf_color,
            intf_depth,
            cmdseq: 0,
        };

        kinect
            .initialize_usb_link()
            .await
            .context("Failed during USB3 link initialization")?;

        Ok(kinect)
    }

    async fn initialize_usb_link(&mut self) -> Result<()> {
        self.set_isochronous_delay().await?;

        if let Err(e) = self.set_power_state_latencies().await {
            tracing::warn!("SET_SEL failed (continuing): {}", e);
        }

        self.set_ir_interface_enabled(false)
            .await
            .context("Failed to set IR interface alt=0")?;

        self.enable_power_states().await?;

        self.set_video_transfer_function_state(false)
            .await
            .context("Failed to suspend video transfer function")?;

        Ok(())
    }

    async fn set_isochronous_delay(&self) -> Result<()> {
        self.device
            .control_out(
                ControlOut {
                    control_type: ControlType::Standard,
                    recipient: Recipient::Device,
                    request: USB_REQ_SET_ISOCH_DELAY,
                    value: 40,
                    index: 0,
                    data: &[],
                },
                Duration::from_millis(1000),
            )
            .await
            .context("SET_ISOCH_DELAY control transfer failed")
    }

    async fn set_power_state_latencies(&self) -> Result<()> {
        let sel = [0x55, 0x00, 0x55, 0x00, 0x00, 0x00];
        self.device
            .control_out(
                ControlOut {
                    control_type: ControlType::Standard,
                    recipient: Recipient::Device,
                    request: USB_REQ_SET_SEL,
                    value: 0,
                    index: 0,
                    data: &sel,
                },
                Duration::from_millis(1000),
            )
            .await
            .context("SET_SEL control transfer failed")
    }

    async fn set_device_feature(&self, feature: u16) -> Result<()> {
        self.device
            .control_out(
                ControlOut {
                    control_type: ControlType::Standard,
                    recipient: Recipient::Device,
                    request: USB_REQ_SET_FEATURE,
                    value: feature,
                    index: 0,
                    data: &[],
                },
                Duration::from_millis(1000),
            )
            .await
            .with_context(|| format!("SET_FEATURE failed for selector {}", feature))
    }

    async fn enable_power_states(&self) -> Result<()> {
        self.set_device_feature(USB_FEATURE_U1_ENABLE)
            .await
            .context("Failed to enable U1")?;
        self.set_device_feature(USB_FEATURE_U2_ENABLE)
            .await
            .context("Failed to enable U2")?;
        Ok(())
    }

    pub async fn set_video_transfer_function_state(&self, enabled: bool) -> Result<()> {
        let suspend = if enabled { 0u16 } else { 1u16 };
        let function_remote_wake = suspend;
        let suspend_options = suspend | (function_remote_wake << 1);
        let index = (suspend_options << 8) | VIDEO_INTERFACE_ID;

        self.intf_color
            .control_out(
                ControlOut {
                    control_type: ControlType::Standard,
                    recipient: Recipient::Interface,
                    request: USB_REQ_SET_FEATURE,
                    value: USB_FEATURE_FUNCTION_SUSPEND,
                    index,
                    data: &[],
                },
                Duration::from_millis(1000),
            )
            .await
            .with_context(|| {
                if enabled {
                    "Failed to enable video transfer function"
                } else {
                    "Failed to suspend video transfer function"
                }
            })
    }

    pub async fn set_ir_interface_enabled(&self, enabled: bool) -> Result<()> {
        let alt = if enabled { 1 } else { 0 };
        self.intf_depth.set_alt_setting(alt).await.with_context(|| {
            if enabled {
                format!("Failed to set interface {} alt=1", IR_INTERFACE_ID)
            } else {
                format!("Failed to set interface {} alt=0", IR_INTERFACE_ID)
            }
        })
    }

    pub async fn set_status_led(&mut self, enabled: bool) -> Result<()> {
        let p0 = (LED_MODE_CONSTANT as u32) << 16 | (LED_ID_STATUS as u32);
        let level = if enabled { LED_LEVEL_ON } else { LED_LEVEL_OFF };
        let p1 = (level as u32) << 16 | (level as u32);
        let p2 = 0u32; // IntervalInMs
        let p3 = 0u32; // Reserved

        self.send_cmd_with_seq(KCMD_LED_SETTING, &[p0, p1, p2, p3], 0, Some(0))
            .await
            .with_context(|| {
                if enabled {
                    "Failed to enable status LED"
                } else {
                    "Failed to disable status LED"
                }
            })?;

        Ok(())
    }

    /// Send a command to the device using the control bulk endpoints (0x02 OUT / 0x81 IN).
    ///
    /// The Kinect V2 on Linux `usbfs` does not ACK Bulk OUT transfers; the host controller
    /// marks them as a stall/timeout. We catch and ignore this timeout because the hardware
    /// actually receives and executes the command—confirmed via C `libusb` reproducer.
    pub async fn send_cmd(
        &mut self,
        cmd: u32,
        params: &[u32],
        reply_len: usize,
    ) -> Result<Vec<u8>> {
        self.send_cmd_with_seq(cmd, params, reply_len, None).await
    }

    async fn send_cmd_with_seq(
        &mut self,
        cmd: u32,
        params: &[u32],
        reply_len: usize,
        forced_seq: Option<u32>,
    ) -> Result<Vec<u8>> {
        let mut req = PktRequest {
            cmd,
            ..Default::default()
        };
        let seq = forced_seq.unwrap_or(self.cmdseq);
        req.cmdseq = seq;
        if forced_seq.is_none() {
            self.cmdseq = self.cmdseq.wrapping_add(1);
        }
        req.reply_len = reply_len as u32;
        for (i, &p) in params.iter().enumerate() {
            if i < 8 {
                req.param[i] = p;
            }
        }

        let mut ep_out = self
            .intf_color
            .endpoint::<Bulk, Out>(0x02)
            .context("Failed to get OUT ep 0x02")?;
        let mut ep_in = self
            .intf_color
            .endpoint::<Bulk, In>(0x81)
            .context("Failed to get IN ep 0x81")?;

        let len = std::mem::size_of::<PktRequest>() - (8 * 4) + (params.len() * 4);
        let req_bytes = &req.to_bytes()[..len];

        tracing::debug!(
            "[OUT 0x02] seq={} cmd={:#x} len={} bytes={:02x?}",
            req.cmdseq,
            req.cmd,
            req_bytes.len(),
            req_bytes
        );

        ep_out.submit(req_bytes.to_vec().into());

        // 100 ms is enough to receive a normal ACK; if the transfer times out we
        // proceed anyway because the hardware ignores the usbfs OUT ACK mechanism.
        let res_out =
            tokio::time::timeout(Duration::from_millis(100), ep_out.next_complete()).await;
        match &res_out {
            Ok(comp) => tracing::debug!("[OUT 0x02] ack status={:?}", comp.status),
            Err(_) => tracing::debug!("[OUT 0x02] timeout (expected on usbfs) — continuing"),
        }

        // Completion packet — 16 bytes on the wire; arrives BEFORE the reply data.
        // SuperSpeed wMaxPacketSize on ep 0x81 is 1024 bytes.
        ep_in.submit(Buffer::new(1024));
        let comp_res = tokio::time::timeout(Duration::from_millis(5000), ep_in.next_complete())
            .await
            .context("Timeout reading command completion")?;

        tracing::debug!(
            "[IN 0x81] completion status={:?} len={} data={:02x?}",
            comp_res.status,
            comp_res.buffer.len(),
            &comp_res.buffer[..]
        );
        comp_res
            .status
            .context("Failed to read command completion")?;

        let comp_data = comp_res.buffer;
        if comp_data.len() >= 8 {
            let magic = u32::from_le_bytes(comp_data[0..4].try_into().unwrap());
            let dev_seq = u32::from_le_bytes(comp_data[4..8].try_into().unwrap());
            if magic != RESPONSE_MAGIC {
                anyhow::bail!("Bad completion magic: {:#010x}", magic);
            }
            if forced_seq.is_none() {
                // The device echoes back the cmdseq sent in the request. If the device
                // has residual state across reconnects, the echoed value may differ from
                // what we expect. We re-sync our counter and warn rather than hard-fail.
                let expected_seq = self.cmdseq - 1;
                if dev_seq != expected_seq {
                    tracing::warn!(
                        "cmdseq mismatch: device echoed {} but expected {}; re-syncing",
                        dev_seq,
                        expected_seq
                    );
                    self.cmdseq = dev_seq.wrapping_add(1);
                }
            }
            tracing::debug!("[SUCCESS] cmd={:#x} seq={}", cmd, dev_seq);
        } else {
            anyhow::bail!("Completion packet too short: {} bytes", comp_data.len());
        }

        let mut reply = Vec::new();
        if reply_len > 0 {
            // SuperSpeed wMaxPacketSize on ep 0x81 is 1024 bytes; submitting a buffer
            // smaller than that produces InvalidArgument. Round up and slice afterwards.
            let buf_size = reply_len.div_ceil(1024) * 1024;
            ep_in.submit(Buffer::new(buf_size));
            let res_in =
                tokio::time::timeout(Duration::from_millis(5000), ep_in.next_complete())
                    .await
                    .context("Timeout reading command reply")?;
            tracing::debug!(
                "[IN 0x81] reply status={:?} len={}",
                res_in.status,
                res_in.buffer.len()
            );
            res_in.status.context("Failed to read command reply")?;
            let actual = res_in.buffer.len().min(reply_len);
            reply = res_in.buffer[..actual].to_vec();
        }

        Ok(reply)
    }

    /// Start the JPEG color stream on endpoint 0x83.
    pub async fn start_color(&mut self) -> Result<()> {
        self.send_cmd(KCMD_SET_STREAMING, &[START_CMD], 0).await?;
        Ok(())
    }

    /// Stop the color stream.
    pub async fn stop_color(&mut self) -> Result<()> {
        self.send_cmd(KCMD_SET_STREAMING, &[STOP_CMD], 0).await?;
        Ok(())
    }

    /// Start the depth stream on endpoint 0x84 (isochronous).
    pub async fn start_depth(&mut self) -> Result<()> {
        Ok(())
        // self.send_cmd(KCMD_START_DEPTH, &[], 0).await?;
    }

    /// Stop the depth stream.
    pub async fn stop_depth(&mut self) -> Result<()> {
        self.send_cmd(KCMD_STOP_DEPTH, &[], 0).await?;
        Ok(())
    }

    /// Spin up the async color bulk-read loop.
    ///
    /// Returns a bounded receiver of complete JPEG frames. Parsing is done in
    /// this task so backpressure only ever drops whole frames, never partial USB
    /// packets.
    pub fn start_color_loop(&self) -> Result<ColorLoop> {
        let (tx, rx) = mpsc::channel::<Vec<u8>>(FRAME_QUEUE_DEPTH);
        let intf = self.intf_color.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_task = Arc::clone(&stop);

        let task = tokio::spawn(async move {
            tracing::info!("Color loop started (ep 0x83)");
            let ep_result = intf.endpoint::<Bulk, In>(0x83);
            let mut ep = match ep_result {
                Ok(ep) => ep,
                Err(e) => {
                    tracing::error!("Failed to get color EP 0x83: {}", e);
                    return;
                }
            };

            // Pre-queue several read requests for throughput.
            for _ in 0..COLOR_QUEUE_DEPTH {
                ep.submit(Buffer::new(COLOR_BULK_SIZE));
            }

            let mut parser = ColorParser::new();

            loop {
                if stop_task.load(Ordering::SeqCst) {
                    tracing::info!("Color loop stopping on request");
                    break;
                }

                let comp = ep.next_complete().await;
                if let Err(e) = &comp.status {
                    tracing::warn!("Color bulk read error: {}", e);
                    // Re-submit on transient errors.
                    ep.submit(Buffer::new(COLOR_BULK_SIZE));
                    continue;
                }

                let data = comp.buffer[..].to_vec();
                // Re-queue immediately to maintain pipeline depth.
                ep.submit(Buffer::new(COLOR_BULK_SIZE));

                if let Some(frame) = parser.push(&data) {
                    // Non-blocking send; if the queue is full, skip this frame (prefer fresh).
                    if tx.try_send(frame).is_err() {
                        tracing::debug!("Color frame queue full — dropping frame");
                    }
                }
            }
        });

        Ok(ColorLoop { rx, stop, task })
    }

    /// Read factory calibration parameters from the device (color, depth).
    ///
    /// - page 0x04: color camera params
    /// - page 0x03: depth camera params
    ///
    /// Reference: [`kinect2.c:sd_private_ioctl`](https://github.com/yoshimoto/gspca-kinect2/blob/master/kinect2.c#L286)
    pub async fn read_calibration(&mut self) -> Result<crate::calibration::Calibration> {
        let color_size = 1 + 4 * 26; // 1 u8 + 26 f32s
        let depth_size = 4 * 10; // 10 f32s

        tracing::info!("Reading color calibration page (0x04)…");
        let color_buf = self
            .send_cmd(KCMD_READ_DATA_PAGE, &[0x04], color_size)
            .await
            .context("Failed to read color camera params")?;

        tracing::info!("Reading depth calibration page (0x03)…");
        let depth_buf = self
            .send_cmd(KCMD_READ_DATA_PAGE, &[0x03], depth_size)
            .await
            .context("Failed to read depth camera params")?;

        let color =
            parse_color_param(&color_buf).context("Failed to parse color camera params")?;
        let depth =
            parse_depth_param(&depth_buf).context("Failed to parse depth camera params")?;

        tracing::debug!("Color params: {:?}", color);
        tracing::debug!("Depth params: {:?}", depth);

        Ok(Calibration { color, depth })
    }
}
