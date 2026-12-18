//! Frame presentation policy for the PipeWire color source.
//!
//! [`FramePresenter`] owns the receiving end of the frame-delivery handoff,
//! the valid-first-frame gate, and the last successfully decoded frame. Each call to
//! [`FramePresenter::present_at`] consumes the newest queued frame and any
//! pending clear point from the handoff, then decides what the PipeWire buffer
//! should show: a freshly decoded frame, the last decoded frame, a black frame
//! after inactivity, or no frame at all. The decision is returned as
//! [`ChunkMetadata`]; applying it to a PipeWire buffer chunk is the adapter's
//! job and stays in `super`.
//!
//! The advertised format is fixed per ADR-0001: opaque BGRx at 1920x1080.
//! Decoder output in the advertised layout is delivered directly; RGB and
//! RGBA output at the advertised dimensions is converted to BGRx, and any
//! other colorspace or dimension fails the frame.

use crate::frame_delivery::FrameReceiver;
use std::time::{Duration, Instant};
use zune_core::colorspace::ColorSpace;
use zune_core::options::DecoderOptions;
use zune_jpeg::JpegDecoder;

pub(crate) const FRAME_WIDTH: u32 = 1920;
pub(crate) const FRAME_HEIGHT: u32 = 1080;
pub(crate) const BYTES_PER_PIXEL: usize = 4;
pub(crate) const FRAME_STRIDE_BYTES: usize = FRAME_WIDTH as usize * BYTES_PER_PIXEL;
pub(crate) const FRAME_SIZE_BYTES: usize = FRAME_STRIDE_BYTES * FRAME_HEIGHT as usize;

const FIRST_FRAME_VALID_STREAK_REQUIRED: u8 = 3;
const FRAME_INACTIVITY_TIMEOUT: Duration = Duration::from_secs(3);

/// Chunk fields a presentation applies to a PipeWire buffer.
///
/// `offset` and `stride` are `Some` when the caller must write them and
/// `None` when the chunk field must be left untouched; `size` is always
/// written. A `size` of 0 carries no visible frame payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ChunkMetadata {
    pub offset: Option<u32>,
    pub stride: Option<i32>,
    pub size: u32,
}

impl ChunkMetadata {
    fn frame() -> Self {
        Self {
            offset: Some(0),
            stride: Some(FRAME_STRIDE_BYTES as i32),
            size: FRAME_SIZE_BYTES as u32,
        }
    }

    fn empty() -> Self {
        Self {
            offset: Some(0),
            stride: Some(0),
            size: 0,
        }
    }

    fn suppressed() -> Self {
        Self {
            offset: None,
            stride: None,
            size: 0,
        }
    }
}

/// Presentation state behind the PipeWire color source.
///
/// Output is suppressed until [`FIRST_FRAME_VALID_STREAK_REQUIRED`]
/// consecutive frames decode successfully. After the gate opens, frames
/// with invalid JPEG markers present the last successfully decoded frame
/// when the destination holds a full frame, and emit an empty chunk
/// otherwise; any other frame that fails to decode presents the last frame
/// in a full destination.
/// When no frame arrives for [`FRAME_INACTIVITY_TIMEOUT`], the last presented
/// frame is replaced once by a black frame without altering the decoded
/// frame used for decode-failure recovery.
pub(crate) struct FramePresenter {
    frame_receiver: FrameReceiver,
    decode_options: DecoderOptions,
    last_frame: Vec<u8>,
    waiting_for_valid_first_frame: bool,
    valid_first_frame_streak: u8,
    has_presented_valid_frame: bool,
    last_frame_activity: Option<Instant>,
    blackout_active: bool,
}

impl FramePresenter {
    pub(crate) fn new(frame_receiver: FrameReceiver, decode_options: DecoderOptions) -> Self {
        Self {
            frame_receiver,
            decode_options,
            last_frame: vec![0u8; FRAME_SIZE_BYTES],
            waiting_for_valid_first_frame: true,
            valid_first_frame_streak: 0,
            has_presented_valid_frame: false,
            last_frame_activity: None,
            blackout_active: false,
        }
    }

    /// Forget the last decoded frame, re-arm the valid-first-frame gate, and
    /// restart the inactivity window at the clear timestamp.
    fn apply_clear(&mut self, cleared_at: Instant) {
        self.last_frame.fill(0);
        self.waiting_for_valid_first_frame = true;
        self.valid_first_frame_streak = 0;
        self.last_frame_activity = Some(cleared_at);
        self.blackout_active = false;
        tracing::debug!("PW: frame buffer cleared; waiting for first valid frame");
    }

    /// Present the newest queued frame into `dest` at `now`.
    ///
    /// Any clear point pending in the handoff is applied first, before a
    /// queued frame or inactivity handling can be presented. `dest` is the
    /// mapped PipeWire buffer payload, or `None` when the buffer is not
    /// mapped to memory. The newest queued frame is consumed even when `dest`
    /// cannot accept it. When no frame is queued and no clear point is
    /// pending, gate state is left unchanged; an empty chunk is returned until
    /// `FRAME_INACTIVITY_TIMEOUT` has elapsed since the last frame activity
    /// (received frame or clear point), after which a black frame is presented
    /// once.
    pub(crate) fn present_at(
        &mut self,
        dest: Option<&mut [u8]>,
        now: Instant,
    ) -> ChunkMetadata {
        let snapshot = self.frame_receiver.take_snapshot();
        if let Some(cleared_at) = snapshot.cleared_at {
            self.apply_clear(cleared_at);
        }
        let Some(frame) = snapshot.frame else {
            return self.present_inactivity(dest, now);
        };
        self.last_frame_activity = Some(now);
        self.blackout_active = false;

        let Some(clean_frame) = extract_clean_frame(&frame) else {
            tracing::warn!("PW: dropped frame with invalid JPEG markers");
            if self.waiting_for_valid_first_frame {
                self.valid_first_frame_streak = 0;
                return ChunkMetadata::empty();
            }
            return match dest {
                Some(slice) if slice.len() >= FRAME_SIZE_BYTES => {
                    slice[..FRAME_SIZE_BYTES]
                        .copy_from_slice(&self.last_frame[..FRAME_SIZE_BYTES]);
                    ChunkMetadata::frame()
                }
                _ => ChunkMetadata::empty(),
            };
        };

        let Some(slice) = dest else {
            tracing::error!("PW buffer not mapped to memory! (slice is None)");
            if self.waiting_for_valid_first_frame {
                self.valid_first_frame_streak = 0;
            }
            return ChunkMetadata::suppressed();
        };
        if slice.len() < FRAME_SIZE_BYTES {
            tracing::error!(
                "PW buffer too small! (mapped {}, need {})",
                slice.len(),
                FRAME_SIZE_BYTES
            );
            if self.waiting_for_valid_first_frame {
                self.valid_first_frame_streak = 0;
            }
            return ChunkMetadata::suppressed();
        }

        let allow_fallback = !self.waiting_for_valid_first_frame;
        let decode_result = self.decode_and_copy_frame(clean_frame, slice, allow_fallback);

        if self.waiting_for_valid_first_frame {
            return match decode_result {
                DecodeResult::Decoded => {
                    self.valid_first_frame_streak =
                        self.valid_first_frame_streak.saturating_add(1);
                    if self.valid_first_frame_streak < FIRST_FRAME_VALID_STREAK_REQUIRED {
                        ChunkMetadata::empty()
                    } else {
                        self.waiting_for_valid_first_frame = false;
                        self.valid_first_frame_streak = 0;
                        self.has_presented_valid_frame = true;
                        tracing::debug!("PW: stable valid frames reached; resuming output");
                        tracing::trace!("PW: delivered frame ({} bytes)", FRAME_SIZE_BYTES);
                        ChunkMetadata::frame()
                    }
                }
                DecodeResult::Recovered | DecodeResult::Failed => {
                    self.valid_first_frame_streak = 0;
                    ChunkMetadata::empty()
                }
            };
        }

        match decode_result {
            DecodeResult::Failed => {
                slice[..FRAME_SIZE_BYTES].copy_from_slice(&self.last_frame[..FRAME_SIZE_BYTES]);
                ChunkMetadata::frame()
            }
            DecodeResult::Decoded | DecodeResult::Recovered => {
                self.has_presented_valid_frame = true;
                tracing::trace!("PW: delivered frame ({} bytes)", FRAME_SIZE_BYTES);
                ChunkMetadata::frame()
            }
        }
    }

    fn present_inactivity(&mut self, dest: Option<&mut [u8]>, now: Instant) -> ChunkMetadata {
        if !self.has_presented_valid_frame {
            tracing::trace!("PW: no frame ready");
            return ChunkMetadata::empty();
        }
        let Some(last_activity) = self.last_frame_activity else {
            tracing::trace!("PW: no frame ready");
            return ChunkMetadata::empty();
        };
        if now.saturating_duration_since(last_activity) < FRAME_INACTIVITY_TIMEOUT {
            tracing::trace!("PW: no frame ready");
            return ChunkMetadata::empty();
        }
        if self.blackout_active {
            tracing::trace!("PW: holding black frame");
            return ChunkMetadata::empty();
        }

        let Some(slice) = dest else {
            tracing::debug!("PW: blackout frame skipped; buffer is not mapped");
            return ChunkMetadata::empty();
        };
        if slice.len() < FRAME_SIZE_BYTES {
            tracing::debug!(
                "PW: blackout frame skipped; mapped {} bytes, need {}",
                slice.len(),
                FRAME_SIZE_BYTES
            );
            return ChunkMetadata::empty();
        }

        slice[..FRAME_SIZE_BYTES].fill(0);
        self.blackout_active = true;
        tracing::debug!(
            "PW: no frames for {}s; presenting black frame",
            FRAME_INACTIVITY_TIMEOUT.as_secs()
        );
        ChunkMetadata::frame()
    }

    fn decode_and_copy_frame(
        &mut self,
        clean_frame: &[u8],
        slice: &mut [u8],
        allow_fallback: bool,
    ) -> DecodeResult {
        let mut decoder = JpegDecoder::new_with_options(
            std::io::Cursor::new(clean_frame),
            self.decode_options,
        );

        if let Err(error) = decoder.decode_headers() {
            tracing::error!("JPEG header decode error: {error:?}");
            return DecodeResult::Failed;
        }

        let out_size = decoder.output_buffer_size().unwrap_or(0);
        if out_size > slice.len() {
            tracing::error!(
                "JPEG output size {} exceeds PW buffer {}",
                out_size,
                slice.len()
            );
            return DecodeResult::Failed;
        }

        let out_colorspace = decoder.output_colorspace().unwrap_or(ColorSpace::Unknown);

        if out_colorspace == ColorSpace::BGRA {
            match decoder.decode_into(&mut slice[..out_size]) {
                Err(error) => {
                    tracing::warn!("JPEG partial decode (stream continues): {error:?}");
                    if allow_fallback {
                        slice[..FRAME_SIZE_BYTES]
                            .copy_from_slice(&self.last_frame[..FRAME_SIZE_BYTES]);
                        DecodeResult::Recovered
                    } else {
                        DecodeResult::Failed
                    }
                }
                Ok(()) => {
                    self.last_frame[..out_size].copy_from_slice(&slice[..out_size]);
                    DecodeResult::Decoded
                }
            }
        } else {
            tracing::trace!(
                "decoder returned colorspace {out_colorspace:?}, converting to BGRA"
            );
            let mut decoded_data = vec![0u8; out_size];
            let decode_res = decoder.decode_into(&mut decoded_data);
            if let Err(error) = &decode_res {
                tracing::warn!("JPEG fallback partial decode (stream continues): {error:?}");
            }

            let frame_pixels = FRAME_WIDTH as usize * FRAME_HEIGHT as usize;
            match (out_colorspace, decoded_data.len()) {
                (ColorSpace::RGB, len) if len == frame_pixels * 3 => {
                    for (i, pixel) in decoded_data.as_chunks::<3>().0.iter().enumerate() {
                        let out_idx = i * 4;
                        slice[out_idx] = pixel[2]; // B
                        slice[out_idx + 1] = pixel[1]; // G
                        slice[out_idx + 2] = pixel[0]; // R
                        slice[out_idx + 3] = 255; // A
                    }
                }
                (ColorSpace::RGBA, len) if len == frame_pixels * 4 => {
                    for (i, pixel) in decoded_data.as_chunks::<4>().0.iter().enumerate() {
                        let out_idx = i * 4;
                        slice[out_idx] = pixel[2]; // B
                        slice[out_idx + 1] = pixel[1]; // G
                        slice[out_idx + 2] = pixel[0]; // R
                        slice[out_idx + 3] = pixel[3]; // A
                    }
                }
                _ => {
                    tracing::error!(
                        "Unsupported output colorspace or dimension mismatch: {out_colorspace:?}"
                    );
                    return DecodeResult::Failed;
                }
            }

            if decode_res.is_err() {
                if allow_fallback {
                    slice[..FRAME_SIZE_BYTES]
                        .copy_from_slice(&self.last_frame[..FRAME_SIZE_BYTES]);
                    DecodeResult::Recovered
                } else {
                    DecodeResult::Failed
                }
            } else {
                self.last_frame[..FRAME_SIZE_BYTES].copy_from_slice(&slice[..FRAME_SIZE_BYTES]);
                DecodeResult::Decoded
            }
        }
    }
}

#[cfg(test)]
mod tests;

enum DecodeResult {
    Decoded,
    Recovered,
    Failed,
}

fn extract_clean_frame(frame: &[u8]) -> Option<&[u8]> {
    if frame.len() < 4 || frame[0] != 0xFF || frame[1] != 0xD8 {
        return None;
    }

    for i in (1..frame.len()).rev() {
        if frame[i - 1] == 0xFF && frame[i] == 0xD9 {
            return Some(&frame[..=i]);
        }
    }

    None
}
