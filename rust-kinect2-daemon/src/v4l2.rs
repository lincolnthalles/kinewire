/// V4L2 loopback sink for the Kinect V2 color stream.
///
/// Writes MJPEG frames directly to a v4l2loopback device (`/dev/videoN`).
/// The device must be configured at module load time (not via ioctl), e.g.:
/// `modprobe v4l2loopback video_nr=2 card_label="Kinect V2" exclusive_caps=1`
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::sync::mpsc;

const FRAME_QUEUE_DEPTH: usize = 4;

/// V4L2 loopback MJPEG writer.
pub struct ColorSource {
    pub frame_tx: mpsc::SyncSender<Vec<u8>>,
    _thread: std::thread::JoinHandle<()>,
}

impl ColorSource {
    /// Open `device` (e.g. `/dev/video2`) as O_WRONLY and start a writer thread.
    pub fn start(device: &str) -> anyhow::Result<Self> {
        let (frame_tx, frame_rx) = mpsc::sync_channel::<Vec<u8>>(FRAME_QUEUE_DEPTH);
        let dev = device.to_owned();

        let file = OpenOptions::new()
            .write(true)
            .open(&dev)
            .map_err(|e| anyhow::anyhow!("open {} O_WRONLY: {}", dev, e))?;

        tracing::info!("V4L2 loopback '{}' opened for writing", dev);

        let thread = std::thread::Builder::new()
            .name("v4l2-writer".to_owned())
            .spawn(move || writer_loop(file, frame_rx))
            .map_err(|e| anyhow::anyhow!("spawn writer thread: {}", e))?;

        Ok(Self { frame_tx, _thread: thread })
    }
}

// ── Writer thread ─────────────────────────────────────────────────────────────

fn writer_loop(mut file: File, rx: mpsc::Receiver<Vec<u8>>) {
    // Write frames as they arrive.
    // v4l2loopback parses the MJPEG headers automatically to deduce format.
    for frame in rx {
        if let Err(e) = file.write_all(&frame) {
            tracing::warn!("v4l2 write error: {}", e);
        } else {
            tracing::debug!("v4l2: wrote {} bytes", frame.len());
        }
    }
    tracing::info!("v4l2 writer thread exiting");
}
