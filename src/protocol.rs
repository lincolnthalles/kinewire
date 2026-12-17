//! Protocol definitions for Kinect V2 devices.

pub const REQUEST_MAGIC: u32 = 0x06022009;
pub const RESPONSE_MAGIC: u32 = 0x0A6FE000;

pub const KCMD_READ_DATA_PAGE: u32 = 0x22;
pub const KCMD_SET_STREAMING: u32 = 0x2B;
pub const KCMD_LED_SETTING: u32 = 0x4B;

pub const START_CMD: u32 = 0x01;
pub const STOP_CMD: u32 = 0x00;

#[repr(C)]
pub struct PktRequest {
    pub magic: u32,
    pub cmdseq: u32,
    pub reply_len: u32,
    pub cmd: u32,
    pub reserved0: u32,
    pub param: [u32; 8],
}

// `to_bytes` serializes 13 `u32` fields to 52 bytes; with `#[repr(C)]`
// and every field `u32`, the struct layout must stay 52 bytes wide too.
const _: () = assert!(std::mem::size_of::<PktRequest>() == 52);

impl Default for PktRequest {
    fn default() -> Self {
        Self {
            magic: REQUEST_MAGIC,
            cmdseq: 0,
            reply_len: 0,
            cmd: 0,
            reserved0: 0,
            param: [0; 8],
        }
    }
}

impl PktRequest {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(52);
        buf.extend_from_slice(&self.magic.to_le_bytes());
        buf.extend_from_slice(&self.cmdseq.to_le_bytes());
        buf.extend_from_slice(&self.reply_len.to_le_bytes());
        buf.extend_from_slice(&self.cmd.to_le_bytes());
        buf.extend_from_slice(&self.reserved0.to_le_bytes());
        for p in &self.param {
            buf.extend_from_slice(&p.to_le_bytes());
        }
        buf
    }
}
