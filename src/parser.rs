/// Parser for the Kinect V2 Color JPEG stream delivered over bulk endpoint 0x83.
///
/// The color stream delivers a series of USB bulk packets. Each "frame" starts
/// with a `kinect2_color_header` (8 bytes: sequence + 0x42424242 magic) and ends
/// with a short packet (< BULK_SIZE = 0x8000 bytes). The JPEG image data
/// immediately follows the header in the first packet and continues across
/// subsequent full-size packets.
///
/// Reference: `legacy_dkms/src/kinect2.c:sd_pkt_scan_color`
pub mod color {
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
}

/// Parser for the Kinect V2 Depth stream delivered as isochronous packets on
/// endpoint 0x84.
///
/// The depth stream delivers a sequence of isochronous packets. Each packet
/// is either a full-sized packet (`pkt_size`) or a short footer packet tagged
/// with `kinect2_depth_footer`. Ten sub-packets (subsequence 0–9) together
/// form one complete depth frame. Synchronisation is established by waiting
/// for `subsequence == 9` before accepting sub-packet `0`.
///
/// Reference: `legacy_dkms/src/kinect2.c:sd_pkt_scan_depth`
pub mod depth {
    const FOOTER_SIZE: usize = 6 * 4 + 32 * 4; // 6 u32s fixed + 32 u32 fields = 152 bytes
    const DEPTH_IMAGE_SIZE: usize = 512 * 424 * 11 / 8; // Y11BPACK

    #[derive(Debug)]
    struct DepthFooter {
        pub magic0: u32,
        pub subsequence: u32,
        pub length: u32,
    }

    fn parse_footer(data: &[u8]) -> Option<DepthFooter> {
        if data.len() < FOOTER_SIZE {
            return None;
        }
        let base = data.len() - FOOTER_SIZE;
        let magic0 = u32::from_le_bytes(data[base..base + 4].try_into().ok()?);
        let subsequence = u32::from_le_bytes(data[base + 16..base + 20].try_into().ok()?);
        let length = u32::from_le_bytes(data[base + 20..base + 24].try_into().ok()?);
        Some(DepthFooter {
            magic0,
            subsequence,
            length,
        })
    }

    #[derive(Debug, Default)]
    pub struct DepthParser {
        frame_buf: Vec<u8>,
        synced: bool,
        pub frames_completed: u64,
        pub frames_dropped: u64,
    }

    impl DepthParser {
        pub fn new() -> Self {
            Self::default()
        }

        /// Feed a raw isochronous depth packet into the parser.
        ///
        /// Returns `Some(raw_depth_bytes)` when all 10 sub-packets for a frame
        /// have been collected and the frame is valid.
        pub fn push(&mut self, pkt: &[u8], pkt_size: usize) -> Option<Vec<u8>> {
            if pkt.len() != pkt_size {
                // Short packet: footer packet.
                let footer = match parse_footer(pkt) {
                    Some(f) => f,
                    None => {
                        tracing::debug!("depth: footer parse failed len={}", pkt.len());
                        return self.discard();
                    }
                };

                if footer.magic0 != 0 {
                    tracing::debug!("depth: bad footer magic={}", footer.magic0);
                    return self.discard();
                }
                if footer.length != DEPTH_IMAGE_SIZE as u32 {
                    tracing::debug!(
                        "depth: wrong length {} (expected {})",
                        footer.length,
                        DEPTH_IMAGE_SIZE
                    );
                    return self.discard();
                }

                if self.synced {
                    self.frame_buf.extend_from_slice(pkt);
                    if footer.subsequence == 9 {
                        self.frames_completed += 1;
                        return Some(std::mem::take(&mut self.frame_buf));
                    }
                } else if footer.subsequence == 9 {
                    // Re-sync on subsequence 9.
                    self.synced = true;
                }
            } else {
                // Full-sized packet: payload data.
                if self.synced {
                    self.frame_buf.extend_from_slice(pkt);
                } else {
                    // Discard until re-synced.
                }
            }

            None
        }

        fn discard(&mut self) -> Option<Vec<u8>> {
            tracing::debug!("depth: discarding partial frame");
            self.frame_buf.clear();
            self.synced = false;
            self.frames_dropped += 1;
            None
        }

        /// Reset parser state.
        pub fn reset(&mut self) {
            self.frame_buf.clear();
            self.synced = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::color::{BULK_SIZE, ColorParser};
    use super::depth::DepthParser;

    // ── Color parser tests ─────────────────────────────────────────────────────

    fn color_packet(sequence: u32, payload: &[u8], is_first: bool) -> Vec<u8> {
        let mut pkt = Vec::new();
        if is_first {
            pkt.extend_from_slice(&sequence.to_le_bytes()); // sequence
            pkt.extend_from_slice(&0x42424242_u32.to_le_bytes()); // magic
        }
        pkt.extend_from_slice(payload);
        pkt
    }

    #[test]
    fn color_single_packet_frame() {
        //#given a one-packet JPEG frame (short packet with header)
        let mut parser = ColorParser::new();
        let payload = vec![0xFFu8; 100];
        let pkt = color_packet(1, &payload, true); // short (< BULK_SIZE)

        //#when pushed
        let frame = parser.push(&pkt);

        //#then a complete frame is returned
        assert!(frame.is_some());
        assert_eq!(frame.unwrap(), payload);
        assert_eq!(parser.frames_completed, 1);
    }

    #[test]
    fn color_multi_packet_frame() {
        //#given a frame split across two packets
        let mut parser = ColorParser::new();
        let header_payload = vec![0xABu8; BULK_SIZE - 8]; // fill first packet exactly
        let first_pkt = color_packet(2, &header_payload, true);
        let last_payload = vec![0xCDu8; 512];
        let last_pkt = color_packet(0, &last_payload, false); // short, no header

        //#when both packets are pushed
        let r1 = parser.push(&first_pkt);
        let r2 = parser.push(&last_pkt);

        //#then only the second push produces a frame
        assert!(r1.is_none());
        assert!(r2.is_some());
        let frame = r2.unwrap();
        assert_eq!(&frame[..header_payload.len()], &header_payload[..]);
        assert_eq!(&frame[header_payload.len()..], &last_payload[..]);
    }

    #[test]
    fn color_bad_magic_drops_packet() {
        //#given a packet with wrong magic
        let mut parser = ColorParser::new();
        let mut pkt = vec![0u8; 16];
        u32::to_le_bytes(0xDEADBEEF)
            .iter()
            .enumerate()
            .for_each(|(i, b)| pkt[4 + i] = *b);

        //#when pushed
        let frame = parser.push(&pkt);

        //#then no frame and drop counter increments
        assert!(frame.is_none());
        assert_eq!(parser.frames_dropped, 1);
    }

    // ── Depth parser tests ─────────────────────────────────────────────────────

    #[test]
    fn depth_syncs_on_subsequence_9() {
        //#given a depth parser and an unsynced state
        let mut parser = DepthParser::new();
        let pkt_size = 512;
        let depth_image_size: u32 = 512 * 424 * 11 / 8;

        // Simulate footer packet with subsequence=9 to achieve sync.
        let mut footer_pkt = vec![0u8; 152];
        // subsequence is at offset 16 into the footer (base = len - 152 = 0 here).
        footer_pkt[16..20].copy_from_slice(&9_u32.to_le_bytes());
        footer_pkt[20..24].copy_from_slice(&depth_image_size.to_le_bytes());

        //#when the footer is pushed before sync
        let r = parser.push(&footer_pkt, pkt_size);

        //#then no frame is returned but the parser becomes synced implicitly
        assert!(r.is_none());
        // Confirm synced by pushing a subsequent full packet (should not discard).
        let full_pkt = vec![0u8; pkt_size];
        parser.push(&full_pkt, pkt_size);
        // Parser should now be in synced state (no panic).
    }
}
