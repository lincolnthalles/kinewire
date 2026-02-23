//! Parser for the Kinect V2 Depth stream delivered as isochronous packets on
//! endpoint 0x84.
//!
//! The depth stream delivers a sequence of isochronous packets. Each packet
//! is either a full-sized packet (`pkt_size`) or a short footer packet tagged
//! with `kinect2_depth_footer`. Ten sub-packets (subsequence 0-9) together
//! form one complete depth frame. Synchronisation is established by waiting
//! for `subsequence == 9` before accepting sub-packet `0`.
//!
//! Reference: `legacy_dkms/src/kinect2.c:sd_pkt_scan_depth`
//!
//! Reference: <https://github.com/yoshimoto/gspca-kinect2/blob/master/kinect2.c#L198>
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
        } else if self.synced {
            // Full-sized packet: payload data.
            self.frame_buf.extend_from_slice(pkt);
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

#[cfg(test)]
mod tests {
    use super::DepthParser;

    #[test]
    fn depth_syncs_on_subsequence_9() {
        let mut parser = DepthParser::new();
        let pkt_size = 512;
        let depth_image_size: u32 = 512 * 424 * 11 / 8;

        let mut footer_pkt = vec![0u8; 152];
        footer_pkt[16..20].copy_from_slice(&9_u32.to_le_bytes());
        footer_pkt[20..24].copy_from_slice(&depth_image_size.to_le_bytes());

        let r = parser.push(&footer_pkt, pkt_size);

        assert!(r.is_none());

        let full_pkt = vec![0u8; pkt_size];
        parser.push(&full_pkt, pkt_size);
    }
}
