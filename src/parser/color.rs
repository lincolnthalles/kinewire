//! Parser for the Kinect V2 Color JPEG stream delivered over bulk endpoint 0x83.
//!
//! The color stream delivers a series of USB bulk packets. Each "frame" starts
//! with a `kinect2_color_header` (8 bytes: sequence + 0x42424242 magic) and ends
//! with a short packet (< BULK_SIZE = 0x8000 bytes).
//!
//! The JPEG image data immediately follows the header in the first
//! packet and continues across subsequent full-size packets.
//!
//! Reference: `legacy_dkms/src/kinect2.c:sd_pkt_scan_color`
//!
//! Reference: <https://github.com/yoshimoto/gspca-kinect2/blob/master/kinect2.c#L176>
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
    /// Returns `Some(jpeg_bytes)` when a complete JPEG frame boundary is
    /// detected (short packet), otherwise `None`.
    pub fn push(&mut self, pkt: &[u8]) -> Option<Vec<u8>> {
        let is_last = pkt.len() < BULK_SIZE;

        if !self.in_frame {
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
        } else {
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

#[cfg(test)]
mod tests {
    use super::{BULK_SIZE, ColorParser};

    fn color_packet(sequence: u32, payload: &[u8], is_first: bool) -> Vec<u8> {
        let mut pkt = Vec::new();
        if is_first {
            pkt.extend_from_slice(&sequence.to_le_bytes());
            pkt.extend_from_slice(&0x42424242_u32.to_le_bytes());
        }
        pkt.extend_from_slice(payload);
        pkt
    }

    #[test]
    fn color_single_packet_frame() {
        let mut parser = ColorParser::new();
        let payload = vec![0xFFu8; 100];
        let pkt = color_packet(1, &payload, true);

        let frame = parser.push(&pkt);

        assert!(frame.is_some());
        assert_eq!(frame.unwrap(), payload);
        assert_eq!(parser.frames_completed, 1);
    }

    #[test]
    fn color_multi_packet_frame() {
        let mut parser = ColorParser::new();
        let header_payload = vec![0xABu8; BULK_SIZE - 8];
        let first_pkt = color_packet(2, &header_payload, true);
        let last_payload = vec![0xCDu8; 512];
        let last_pkt = color_packet(0, &last_payload, false);

        let r1 = parser.push(&first_pkt);
        let r2 = parser.push(&last_pkt);

        assert!(r1.is_none());
        assert!(r2.is_some());
        let frame = r2.unwrap();
        assert_eq!(&frame[..header_payload.len()], &header_payload[..]);
        assert_eq!(&frame[header_payload.len()..], &last_payload[..]);
    }

    #[test]
    fn color_bad_magic_drops_packet() {
        let mut parser = ColorParser::new();
        let mut pkt = vec![0u8; 16];
        u32::to_le_bytes(0xDEADBEEF)
            .iter()
            .enumerate()
            .for_each(|(i, b)| pkt[4 + i] = *b);

        let frame = parser.push(&pkt);

        assert!(frame.is_none());
        assert_eq!(parser.frames_dropped, 1);
    }
}
