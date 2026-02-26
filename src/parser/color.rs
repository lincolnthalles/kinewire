//! Parser for the Kinect V2 Color JPEG stream delivered over bulk endpoint 0x83.
//!
//! - The color stream delivers a series of USB bulk packets.
//! - Each "frame" starts with a `kinect2_color_header` (8 bytes: sequence + 0x42424242 magic)
//!   and ends with a short packet (< BULK_SIZE = 0x8000 bytes).
//! - The JPEG image data immediately follows the header in the first
//!   packet and continues across subsequent full-size packets.
//!
//! Reference: [`kinect2.c:sd_pkt_scan_color`](https://github.com/yoshimoto/gspca-kinect2/blob/master/kinect2.c#L176)

const COLOR_MAGIC: u32 = 0x42424242;

/// Maximum full-sized bulk transfer for a color packet.
pub const BULK_SIZE: usize = 0x8000;

#[derive(Debug, Default)]
pub struct ColorParser {
    frame_buf: Vec<u8>,
    in_frame: bool,
    pub frames_completed: u64,
    pub frames_dropped: u64,
}

impl ColorParser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed a raw USB bulk packet into the parser.
    ///
    /// Returns `Some(jpeg_bytes)` when a complete JPEG frame
    /// boundary is detected (short packet), otherwise `None`.
    pub fn push(&mut self, pkt: &[u8]) -> Option<Vec<u8>> {
        let is_last = pkt.len() < BULK_SIZE;

        if self.in_frame {
            // Check if we lost the short packet from the previous frame.
            // If this packet contains the magic header, it's the start of a new frame.
            if pkt.len() >= 8 {
                let magic = u32::from_le_bytes(pkt[4..8].try_into().unwrap());
                if magic == COLOR_MAGIC {
                    tracing::warn!(
                        "color: missed frame end, dropping previous frame and starting new"
                    );
                    self.frames_dropped += 1;
                    self.frame_buf.clear();
                    self.frame_buf.extend_from_slice(&pkt[8..]);
                    self.in_frame = true;
                    return None;
                }
            }
            self.frame_buf.extend_from_slice(pkt);
        } else {
            // Validate header magic at the start of a new frame.
            if pkt.len() < 8 {
                self.frames_dropped += 1;
                return None;
            }
            let magic = u32::from_le_bytes(pkt[4..8].try_into().unwrap());
            if magic != COLOR_MAGIC {
                tracing::warn!("color: bad magic {:#010x}, dropping packet", magic);
                self.frames_dropped += 1;
                return None;
            }
            // Strip 8-byte header from the first packet.
            self.frame_buf.clear();
            self.frame_buf.extend_from_slice(&pkt[8..]);
            self.in_frame = true;
        }

        if is_last {
            // Short packet marks end of JPEG frame.
            self.in_frame = false;
            self.frames_completed += 1;
            return Some(std::mem::take(&mut self.frame_buf));
        }

        None
    }

    /// Drop any partially assembled frame and reset to unsynced state.
    pub fn reset(&mut self) {
        self.frame_buf.clear();
        self.in_frame = false;
    }
}
