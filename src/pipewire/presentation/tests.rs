use super::{ChunkMetadata, FRAME_INACTIVITY_TIMEOUT, FRAME_SIZE_BYTES, FramePresenter};
use crate::frame_delivery::{self, FrameSender};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use zune_core::colorspace::ColorSpace;
use zune_core::options::DecoderOptions;

fn fixed_instant() -> Instant {
    static BASE: OnceLock<Instant> = OnceLock::new();
    *BASE.get_or_init(Instant::now)
}

trait PresentExt {
    fn present_now(&mut self, dest: Option<&mut [u8]>) -> ChunkMetadata;
}

impl PresentExt for FramePresenter {
    fn present_now(&mut self, dest: Option<&mut [u8]>) -> ChunkMetadata {
        self.present_at(dest, fixed_instant())
    }
}

const SENTINEL: u8 = 0xEE;

// Chunk metadata expectations, spelled out as literals so the fixed
// ADR-0001 geometry (1920x1080, 4 bytes per pixel) is pinned by the tests.
const EMPTY: ChunkMetadata = ChunkMetadata {
    offset: Some(0),
    stride: Some(0),
    size: 0,
};
const FRAME: ChunkMetadata = ChunkMetadata {
    offset: Some(0),
    stride: Some(7680),
    size: 8_294_400,
};
const SUPPRESSED: ChunkMetadata = ChunkMetadata {
    offset: None,
    stride: None,
    size: 0,
};

const VALID_1X1_JPEG: [u8; 286] = [
    0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0x4A, 0x46, 0x49, 0x46, 0x00, 0x01, 0x01, 0x00, 0x00,
    0x01, 0x00, 0x01, 0x00, 0x00, 0xFF, 0xDB, 0x00, 0x43, 0x00, 0x03, 0x02, 0x02, 0x02, 0x02,
    0x02, 0x03, 0x02, 0x02, 0x02, 0x03, 0x03, 0x03, 0x03, 0x04, 0x06, 0x04, 0x04, 0x04, 0x04,
    0x04, 0x08, 0x06, 0x06, 0x05, 0x06, 0x09, 0x08, 0x0A, 0x0A, 0x09, 0x08, 0x09, 0x09, 0x0A,
    0x0C, 0x0F, 0x0C, 0x0A, 0x0B, 0x0E, 0x0B, 0x09, 0x09, 0x0D, 0x11, 0x0D, 0x0E, 0x0F, 0x10,
    0x10, 0x11, 0x10, 0x0A, 0x0C, 0x12, 0x13, 0x12, 0x10, 0x13, 0x0F, 0x10, 0x10, 0x10, 0xFF,
    0xDB, 0x00, 0x43, 0x01, 0x03, 0x03, 0x03, 0x04, 0x03, 0x04, 0x08, 0x04, 0x04, 0x08, 0x10,
    0x0B, 0x09, 0x0B, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10,
    0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10,
    0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10,
    0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0xFF, 0xC0, 0x00, 0x11, 0x08, 0x00, 0x01,
    0x00, 0x01, 0x03, 0x01, 0x11, 0x00, 0x02, 0x11, 0x01, 0x03, 0x11, 0x01, 0xFF, 0xC4, 0x00,
    0x14, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x08, 0xFF, 0xC4, 0x00, 0x14, 0x10, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0xC4, 0x00, 0x15,
    0x01, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x07, 0x09, 0xFF, 0xC4, 0x00, 0x14, 0x11, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0xDA, 0x00, 0x0C,
    0x03, 0x01, 0x00, 0x02, 0x11, 0x03, 0x11, 0x00, 0x3F, 0x00, 0x3A, 0x03, 0x15, 0x4D, 0xFF,
    0xD9,
];

// Decodes to 8 output bytes, unlike the 1x1 fixture's 4.
const VALID_2X1_JPEG: [u8; 321] = [
    0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0x4A, 0x46, 0x49, 0x46, 0x00, 0x01, 0x01, 0x00, 0x00,
    0x01, 0x00, 0x01, 0x00, 0x00, 0xFF, 0xDB, 0x00, 0x43, 0x00, 0x03, 0x02, 0x02, 0x02, 0x02,
    0x02, 0x03, 0x02, 0x02, 0x02, 0x03, 0x03, 0x03, 0x03, 0x04, 0x06, 0x04, 0x04, 0x04, 0x04,
    0x04, 0x08, 0x06, 0x06, 0x05, 0x06, 0x09, 0x08, 0x0A, 0x0A, 0x09, 0x08, 0x09, 0x09, 0x0A,
    0x0C, 0x0F, 0x0C, 0x0A, 0x0B, 0x0E, 0x0B, 0x09, 0x09, 0x0D, 0x11, 0x0D, 0x0E, 0x0F, 0x10,
    0x10, 0x11, 0x10, 0x0A, 0x0C, 0x12, 0x13, 0x12, 0x10, 0x13, 0x0F, 0x10, 0x10, 0x10, 0xFF,
    0xDB, 0x00, 0x43, 0x01, 0x03, 0x03, 0x03, 0x04, 0x03, 0x04, 0x08, 0x04, 0x04, 0x08, 0x10,
    0x0B, 0x09, 0x0B, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10,
    0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10,
    0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10,
    0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0xFF, 0xC0, 0x00, 0x11, 0x08, 0x00, 0x01,
    0x00, 0x02, 0x03, 0x01, 0x11, 0x00, 0x02, 0x11, 0x01, 0x03, 0x11, 0x01, 0xFF, 0xC4, 0x00,
    0x14, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x08, 0xFF, 0xC4, 0x00, 0x1B, 0x10, 0x00, 0x00, 0x07, 0x01, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x03, 0x05, 0x06,
    0x35, 0x74, 0xB2, 0xFF, 0xC4, 0x00, 0x15, 0x01, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x03, 0x09, 0xFF, 0xC4, 0x00, 0x1C,
    0x11, 0x00, 0x00, 0x07, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x02, 0x05, 0x07, 0x36, 0x74, 0xB3, 0x03, 0x04, 0xFF, 0xDA, 0x00, 0x0C,
    0x03, 0x01, 0x00, 0x02, 0x11, 0x03, 0x11, 0x00, 0x3F, 0x00, 0x03, 0xC8, 0x6F, 0xDC, 0xB6,
    0x2D, 0xD9, 0x8A, 0x34, 0xD8, 0x41, 0xD1, 0xAA, 0x79, 0xF1, 0x20, 0x07, 0x12, 0x60, 0xAD,
    0x67, 0xBE, 0xA7, 0x1F, 0xFF, 0xD9,
];

// Progressive JPEG with the scan data after the first SOS header zeroed:
// headers decode, but decode_into fails (partial decode).
const PARTIAL_DECODE_FAILURE_JPEG: [u8; 521] = [
    0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0x4A, 0x46, 0x49, 0x46, 0x00, 0x01, 0x01, 0x00, 0x00,
    0x01, 0x00, 0x01, 0x00, 0x00, 0xFF, 0xDB, 0x00, 0x43, 0x00, 0x08, 0x06, 0x06, 0x07, 0x06,
    0x05, 0x08, 0x07, 0x07, 0x07, 0x09, 0x09, 0x08, 0x0A, 0x0C, 0x14, 0x0D, 0x0C, 0x0B, 0x0B,
    0x0C, 0x19, 0x12, 0x13, 0x0F, 0x14, 0x1D, 0x1A, 0x1F, 0x1E, 0x1D, 0x1A, 0x1C, 0x1C, 0x20,
    0x24, 0x2E, 0x27, 0x20, 0x22, 0x2C, 0x23, 0x1C, 0x1C, 0x28, 0x37, 0x29, 0x2C, 0x30, 0x31,
    0x34, 0x34, 0x34, 0x1F, 0x27, 0x39, 0x3D, 0x38, 0x32, 0x3C, 0x2E, 0x33, 0x34, 0x32, 0xFF,
    0xDB, 0x00, 0x43, 0x01, 0x09, 0x09, 0x09, 0x0C, 0x0B, 0x0C, 0x18, 0x0D, 0x0D, 0x18, 0x32,
    0x21, 0x1C, 0x21, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32,
    0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32,
    0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32,
    0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0xFF, 0xC2, 0x00, 0x11, 0x08, 0x00, 0x01,
    0x00, 0x01, 0x03, 0x01, 0x22, 0x00, 0x02, 0x11, 0x01, 0x03, 0x11, 0x01, 0xFF, 0xC4, 0x00,
    0x15, 0x00, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x05, 0xFF, 0xC4, 0x00, 0x15, 0x01, 0x01, 0x01, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x05, 0x06, 0xFF, 0xDA,
    0x00, 0x0C, 0x03, 0x01, 0x00, 0x02, 0x10, 0x03, 0x10, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0xD9,
];

// Solid-color 1920x1080 baseline JPEG (RGB 220, 42, 120; 4:2:0, quality 50).
// At the advertised dimensions an RGB decode is 3/4 of FRAME_SIZE_BYTES, so
// only a full-frame fixture exercises the conversion branch's last-frame
// copies. Decodes uniformly to RGB (220, 42, 120), i.e. BGRx (120, 42, 220, 255).
const VALID_RGB_1080P_JPEG: &[u8] = include_bytes!("test_fixtures/rgb_1080p_solid.jpg");

const MISSING_SOI: [u8; 4] = [0x00, 0x11, 0xFF, 0xD9];
const MISSING_EOI: [u8; 5] = [0xFF, 0xD8, 0x12, 0x34, 0x56];
// Passes marker trimming but fails header decoding.
const UNDECODABLE: [u8; 4] = [0xFF, 0xD8, 0xFF, 0xD9];

fn presenter() -> (FramePresenter, FrameSender) {
    let (sender, receiver) = frame_delivery::channel();
    let decode_options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::BGRA);
    (FramePresenter::new(receiver, decode_options), sender)
}

fn rgb_presenter() -> (FramePresenter, FrameSender) {
    let (sender, receiver) = frame_delivery::channel();
    let decode_options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB);
    (FramePresenter::new(receiver, decode_options), sender)
}

fn buffer() -> Vec<u8> {
    vec![SENTINEL; FRAME_SIZE_BYTES]
}

fn offer(sender: &FrameSender, frame: &[u8]) {
    sender.push(frame.to_vec());
}

fn pass_gate(presenter: &mut FramePresenter, sender: &FrameSender, frame: &[u8]) -> Vec<u8> {
    for _ in 0..2 {
        offer(sender, frame);
        assert_eq!(presenter.present_now(Some(&mut buffer())), EMPTY);
    }
    offer(sender, frame);
    let mut delivered = buffer();
    assert_eq!(presenter.present_now(Some(&mut delivered)), FRAME);
    delivered
}

#[test]
fn no_queued_frame_emits_empty_and_leaves_gate_closed() {
    // GIVEN
    let (mut presenter, sender) = presenter();
    let mut dest = buffer();

    // WHEN
    let metadata = presenter.present_now(Some(&mut dest));

    // THEN
    assert_eq!(metadata, EMPTY);
    assert_eq!(dest, buffer());

    // WHEN
    offer(&sender, &VALID_1X1_JPEG);
    let first = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &VALID_1X1_JPEG);
    let second = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &VALID_1X1_JPEG);
    let third = presenter.present_now(Some(&mut buffer()));

    // THEN
    assert_eq!(first, EMPTY);
    assert_eq!(second, EMPTY);
    assert_eq!(third, FRAME);
}

#[test]
fn valid_frames_are_gated_until_three_consecutive_decodes() {
    // GIVEN
    let (mut presenter, sender) = presenter();

    // WHEN
    offer(&sender, &VALID_1X1_JPEG);
    let mut first_dest = buffer();
    let first = presenter.present_now(Some(&mut first_dest));
    offer(&sender, &VALID_1X1_JPEG);
    let second = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &VALID_1X1_JPEG);
    let mut third_dest = buffer();
    let third = presenter.present_now(Some(&mut third_dest));

    // THEN
    assert_eq!(first, EMPTY);
    assert_eq!(second, EMPTY);
    assert_eq!(third, FRAME);
    assert_eq!(third_dest, first_dest);
}

#[test]
fn invalid_markers_reset_the_gate_streak() {
    // GIVEN
    let (mut presenter, sender) = presenter();

    // WHEN
    offer(&sender, &VALID_1X1_JPEG);
    let first = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &VALID_1X1_JPEG);
    let second = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &MISSING_SOI);
    let invalid = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &VALID_1X1_JPEG);
    let after_reset_first = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &VALID_1X1_JPEG);
    let after_reset_second = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &VALID_1X1_JPEG);
    let after_reset_third = presenter.present_now(Some(&mut buffer()));

    // THEN
    assert_eq!(first, EMPTY);
    assert_eq!(second, EMPTY);
    assert_eq!(invalid, EMPTY);
    assert_eq!(after_reset_first, EMPTY);
    assert_eq!(after_reset_second, EMPTY);
    assert_eq!(after_reset_third, FRAME);
}

#[test]
fn header_failure_resets_the_gate_streak() {
    // GIVEN
    let (mut presenter, sender) = presenter();

    // WHEN
    offer(&sender, &VALID_1X1_JPEG);
    let first = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &VALID_1X1_JPEG);
    let second = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &UNDECODABLE);
    let failed = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &VALID_1X1_JPEG);
    let after_reset_first = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &VALID_1X1_JPEG);
    let after_reset_second = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &VALID_1X1_JPEG);
    let after_reset_third = presenter.present_now(Some(&mut buffer()));

    // THEN
    assert_eq!(first, EMPTY);
    assert_eq!(second, EMPTY);
    assert_eq!(failed, EMPTY);
    assert_eq!(after_reset_first, EMPTY);
    assert_eq!(after_reset_second, EMPTY);
    assert_eq!(after_reset_third, FRAME);
}

#[test]
fn trailing_bytes_after_eoi_still_decode() {
    // GIVEN
    let (mut presenter, sender) = presenter();
    let mut frame = VALID_1X1_JPEG.to_vec();
    frame.extend_from_slice(&[0xAA, 0xBB, 0xCC]);

    // WHEN
    offer(&sender, &frame);
    let first = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &frame);
    let second = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &frame);
    let third = presenter.present_now(Some(&mut buffer()));

    // THEN
    assert_eq!(first, EMPTY);
    assert_eq!(second, EMPTY);
    assert_eq!(third, FRAME);
}

#[test]
fn post_clear_frames_count_toward_the_gate() {
    // GIVEN
    let (mut presenter, sender) = presenter();
    pass_gate(&mut presenter, &sender, &VALID_1X1_JPEG);
    offer(&sender, &VALID_1X1_JPEG);

    // WHEN a clear discards the queued frame before a new frame arrives
    sender.clear(fixed_instant());
    offer(&sender, &VALID_1X1_JPEG);
    let first = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &VALID_1X1_JPEG);
    let second = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &VALID_1X1_JPEG);
    let third = presenter.present_now(Some(&mut buffer()));

    // THEN
    assert_eq!(first, EMPTY);
    assert_eq!(second, EMPTY);
    assert_eq!(third, FRAME);
}

#[test]
fn clear_zeroes_the_last_presented_frame() {
    // GIVEN
    let (mut presenter, sender) = presenter();
    let wide_delivered = pass_gate(&mut presenter, &sender, &VALID_2X1_JPEG);
    assert_ne!(wide_delivered[4..8], [0, 0, 0, 0]);

    // WHEN
    sender.clear(fixed_instant());
    let narrow_delivered = pass_gate(&mut presenter, &sender, &VALID_1X1_JPEG);
    offer(&sender, &MISSING_EOI);
    let mut dest = buffer();
    let metadata = presenter.present_now(Some(&mut dest));

    // THEN
    assert_eq!(metadata, FRAME);
    let mut expected = vec![0u8; FRAME_SIZE_BYTES];
    expected[..4].copy_from_slice(&narrow_delivered[..4]);
    assert_eq!(dest, expected);
}

#[test]
fn clear_while_gating_resets_the_partial_streak() {
    // GIVEN
    let (mut presenter, sender) = presenter();
    offer(&sender, &VALID_1X1_JPEG);
    let first = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &VALID_1X1_JPEG);
    let second = presenter.present_now(Some(&mut buffer()));

    // WHEN
    sender.clear(fixed_instant());
    offer(&sender, &VALID_1X1_JPEG);
    let after_clear_first = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &VALID_1X1_JPEG);
    let after_clear_second = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &VALID_1X1_JPEG);
    let after_clear_third = presenter.present_now(Some(&mut buffer()));

    // THEN
    assert_eq!(first, EMPTY);
    assert_eq!(second, EMPTY);
    assert_eq!(after_clear_first, EMPTY);
    assert_eq!(after_clear_second, EMPTY);
    assert_eq!(after_clear_third, FRAME);
}

#[test]
fn invalid_markers_after_gate_present_last_frame() {
    // GIVEN
    let (mut presenter, sender) = presenter();
    let delivered = pass_gate(&mut presenter, &sender, &VALID_1X1_JPEG);

    // WHEN
    offer(&sender, &MISSING_EOI);
    let mut dest = buffer();
    let metadata = presenter.present_now(Some(&mut dest));

    // THEN
    assert_eq!(metadata, FRAME);
    let mut expected = vec![0u8; FRAME_SIZE_BYTES];
    expected[..4].copy_from_slice(&delivered[..4]);
    assert_eq!(dest, expected);
}

#[test]
fn header_failure_after_gate_presents_last_frame() {
    // GIVEN
    let (mut presenter, sender) = presenter();
    let delivered = pass_gate(&mut presenter, &sender, &VALID_1X1_JPEG);

    // WHEN
    offer(&sender, &UNDECODABLE);
    let mut dest = buffer();
    let metadata = presenter.present_now(Some(&mut dest));

    // THEN
    assert_eq!(metadata, FRAME);
    let mut expected = vec![0u8; FRAME_SIZE_BYTES];
    expected[..4].copy_from_slice(&delivered[..4]);
    assert_eq!(dest, expected);
}

#[test]
fn invalid_markers_after_gate_with_small_buffer_emit_empty() {
    // GIVEN
    let (mut presenter, sender) = presenter();
    pass_gate(&mut presenter, &sender, &VALID_1X1_JPEG);

    // WHEN
    offer(&sender, &MISSING_EOI);
    let mut small = vec![SENTINEL; 1024];
    let metadata = presenter.present_now(Some(&mut small));

    // THEN
    assert_eq!(metadata, EMPTY);
    assert_eq!(small, vec![SENTINEL; 1024]);
}

#[test]
fn small_buffer_suppresses_valid_frame_without_advancing_gate() {
    // GIVEN
    let (mut presenter, sender) = presenter();

    // WHEN
    offer(&sender, &VALID_1X1_JPEG);
    let mut small = vec![SENTINEL; 1024];
    let suppressed = presenter.present_now(Some(&mut small));

    // THEN
    assert_eq!(suppressed, SUPPRESSED);
    assert_eq!(small, vec![SENTINEL; 1024]);

    // WHEN
    let delivered = pass_gate(&mut presenter, &sender, &VALID_1X1_JPEG);

    // THEN
    assert_ne!(delivered[..4], [SENTINEL; 4]);

    // WHEN
    offer(&sender, &VALID_1X1_JPEG);
    let after_gate = presenter.present_now(Some(&mut small));

    // THEN
    assert_eq!(after_gate, SUPPRESSED);
}

#[test]
fn unmapped_buffer_suppresses_valid_frame_without_advancing_gate() {
    // GIVEN
    let (mut presenter, sender) = presenter();

    // WHEN
    offer(&sender, &VALID_1X1_JPEG);
    let suppressed = presenter.present_now(None);

    // THEN
    assert_eq!(suppressed, SUPPRESSED);

    // WHEN
    offer(&sender, &VALID_1X1_JPEG);
    let first = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &VALID_1X1_JPEG);
    let second = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &VALID_1X1_JPEG);
    let third = presenter.present_now(Some(&mut buffer()));

    // THEN
    assert_eq!(first, EMPTY);
    assert_eq!(second, EMPTY);
    assert_eq!(third, FRAME);
}

#[test]
fn unavailable_buffer_while_gating_resets_the_gate_streak() {
    // GIVEN
    let (mut presenter, sender) = presenter();
    offer(&sender, &VALID_1X1_JPEG);
    let first = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &VALID_1X1_JPEG);
    let second = presenter.present_now(Some(&mut buffer()));

    // WHEN a valid frame is consumed with no mapped buffer
    offer(&sender, &VALID_1X1_JPEG);
    let unmapped = presenter.present_now(None);
    offer(&sender, &VALID_1X1_JPEG);
    let after_reset_first = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &VALID_1X1_JPEG);
    let after_reset_second = presenter.present_now(Some(&mut buffer()));

    // WHEN a valid frame is consumed with too small a buffer
    offer(&sender, &VALID_1X1_JPEG);
    let mut small = vec![SENTINEL; 1024];
    let undersized = presenter.present_now(Some(&mut small));
    offer(&sender, &VALID_1X1_JPEG);
    let after_small_first = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &VALID_1X1_JPEG);
    let after_small_second = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &VALID_1X1_JPEG);
    let after_small_third = presenter.present_now(Some(&mut buffer()));

    // THEN both unavailable-buffer frames restart the count
    assert_eq!(first, EMPTY);
    assert_eq!(second, EMPTY);
    assert_eq!(unmapped, SUPPRESSED);
    assert_eq!(after_reset_first, EMPTY);
    assert_eq!(after_reset_second, EMPTY);
    assert_eq!(undersized, SUPPRESSED);
    assert_eq!(after_small_first, EMPTY);
    assert_eq!(after_small_second, EMPTY);
    assert_eq!(after_small_third, FRAME);
}

#[test]
fn unmapped_buffer_with_invalid_markers_resets_gate_streak() {
    // GIVEN
    let (mut presenter, sender) = presenter();

    // WHEN
    offer(&sender, &VALID_1X1_JPEG);
    let first = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &VALID_1X1_JPEG);
    let second = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &MISSING_SOI);
    let invalid = presenter.present_now(None);
    offer(&sender, &VALID_1X1_JPEG);
    let after_reset_first = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &VALID_1X1_JPEG);
    let after_reset_second = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &VALID_1X1_JPEG);
    let after_reset_third = presenter.present_now(Some(&mut buffer()));

    // THEN
    assert_eq!(first, EMPTY);
    assert_eq!(second, EMPTY);
    assert_eq!(invalid, EMPTY);
    assert_eq!(after_reset_first, EMPTY);
    assert_eq!(after_reset_second, EMPTY);
    assert_eq!(after_reset_third, FRAME);
}

#[test]
fn unmapped_buffer_after_gate_suppresses_valid_and_empties_invalid() {
    // GIVEN
    let (mut presenter, sender) = presenter();
    pass_gate(&mut presenter, &sender, &VALID_1X1_JPEG);

    // WHEN
    offer(&sender, &VALID_1X1_JPEG);
    let valid = presenter.present_now(None);
    offer(&sender, &MISSING_EOI);
    let invalid = presenter.present_now(None);
    offer(&sender, &VALID_1X1_JPEG);
    let still_open = presenter.present_now(Some(&mut buffer()));

    // THEN
    assert_eq!(valid, SUPPRESSED);
    assert_eq!(invalid, EMPTY);
    assert_eq!(still_open, FRAME);
}

#[test]
fn newest_queued_frame_wins() {
    // GIVEN
    let (mut presenter, sender) = presenter();
    let delivered = pass_gate(&mut presenter, &sender, &VALID_1X1_JPEG);
    offer(&sender, &VALID_1X1_JPEG);
    offer(&sender, &MISSING_SOI);

    // WHEN
    let mut dest = buffer();
    let metadata = presenter.present_now(Some(&mut dest));

    // THEN
    assert_eq!(metadata, FRAME);
    let mut expected = vec![0u8; FRAME_SIZE_BYTES];
    expected[..4].copy_from_slice(&delivered[..4]);
    assert_eq!(dest, expected);
}

#[test]
fn partial_decode_failure_after_gate_presents_last_frame() {
    // GIVEN
    let (mut presenter, sender) = presenter();
    let delivered = pass_gate(&mut presenter, &sender, &VALID_1X1_JPEG);

    // WHEN
    offer(&sender, &PARTIAL_DECODE_FAILURE_JPEG);
    let mut dest = buffer();
    let metadata = presenter.present_now(Some(&mut dest));

    // THEN
    assert_eq!(metadata, FRAME);
    let mut expected = vec![0u8; FRAME_SIZE_BYTES];
    expected[..4].copy_from_slice(&delivered[..4]);
    assert_eq!(dest, expected);
}

#[test]
fn partial_decode_failure_resets_the_gate_streak() {
    // GIVEN
    let (mut presenter, sender) = presenter();

    // WHEN
    offer(&sender, &VALID_1X1_JPEG);
    let first = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &VALID_1X1_JPEG);
    let second = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &PARTIAL_DECODE_FAILURE_JPEG);
    let partial = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &VALID_1X1_JPEG);
    let after_reset_first = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &VALID_1X1_JPEG);
    let after_reset_second = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &VALID_1X1_JPEG);
    let after_reset_third = presenter.present_now(Some(&mut buffer()));

    // THEN
    assert_eq!(first, EMPTY);
    assert_eq!(second, EMPTY);
    assert_eq!(partial, EMPTY);
    assert_eq!(after_reset_first, EMPTY);
    assert_eq!(after_reset_second, EMPTY);
    assert_eq!(after_reset_third, FRAME);
}

#[test]
fn no_queued_frame_after_gate_emits_empty_and_keeps_gate_open() {
    // GIVEN
    let (mut presenter, sender) = presenter();
    pass_gate(&mut presenter, &sender, &VALID_1X1_JPEG);

    // WHEN
    let mut dest = buffer();
    let metadata = presenter.present_now(Some(&mut dest));

    // THEN
    assert_eq!(metadata, EMPTY);
    assert_eq!(dest, buffer());

    // WHEN
    offer(&sender, &VALID_1X1_JPEG);
    let next = presenter.present_now(Some(&mut buffer()));

    // THEN
    assert_eq!(next, FRAME);
}

#[test]
fn empty_tick_while_gating_keeps_the_streak() {
    // GIVEN
    let (mut presenter, sender) = presenter();

    // WHEN
    offer(&sender, &VALID_1X1_JPEG);
    let first = presenter.present_now(Some(&mut buffer()));
    let empty_tick = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &VALID_1X1_JPEG);
    let after_tick_first = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &VALID_1X1_JPEG);
    let after_tick_second = presenter.present_now(Some(&mut buffer()));

    // THEN
    assert_eq!(first, EMPTY);
    assert_eq!(empty_tick, EMPTY);
    assert_eq!(after_tick_first, EMPTY);
    assert_eq!(after_tick_second, FRAME);
}

#[test]
fn oversized_decoder_output_is_gated_then_presents_last_frame() {
    // GIVEN
    let (mut presenter, sender) = presenter();
    let mut oversized = VALID_1X1_JPEG.to_vec();
    let sof = oversized
        .windows(2)
        .position(|window| window == [0xFF, 0xC0])
        .expect("SOF marker present");
    oversized[sof + 5..sof + 7].copy_from_slice(&1080u16.to_be_bytes());
    oversized[sof + 7..sof + 9].copy_from_slice(&1921u16.to_be_bytes());

    // WHEN
    offer(&sender, &oversized);
    let mut dest = buffer();
    let gated = presenter.present_now(Some(&mut dest));

    // THEN
    assert_eq!(gated, EMPTY);
    assert_eq!(dest, buffer());

    // WHEN
    let delivered = pass_gate(&mut presenter, &sender, &VALID_1X1_JPEG);
    offer(&sender, &oversized);
    let mut dest = buffer();
    let after_gate = presenter.present_now(Some(&mut dest));

    // THEN the last successfully decoded frame is presented in full
    assert_eq!(after_gate, FRAME);
    let mut expected = vec![0u8; FRAME_SIZE_BYTES];
    expected[..4].copy_from_slice(&delivered[..4]);
    assert_eq!(dest, expected);
}

#[test]
fn unsupported_decoder_output_dimensions_never_open_the_gate() {
    // GIVEN
    let (sender, receiver) = frame_delivery::channel();
    let decode_options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut presenter = FramePresenter::new(receiver, decode_options);

    // WHEN
    offer(&sender, &VALID_1X1_JPEG);
    let mut dest = buffer();
    let first = presenter.present_now(Some(&mut dest));
    offer(&sender, &VALID_1X1_JPEG);
    let second = presenter.present_now(Some(&mut buffer()));
    offer(&sender, &VALID_1X1_JPEG);
    let third = presenter.present_now(Some(&mut buffer()));

    // THEN
    assert_eq!(first, EMPTY);
    assert_eq!(second, EMPTY);
    assert_eq!(third, EMPTY);
    assert_eq!(dest, buffer());
}

#[test]
fn rgb_conversion_stores_full_frame_for_invalid_marker_fallback() {
    // GIVEN
    let (mut presenter, sender) = rgb_presenter();

    // WHEN
    let delivered = pass_gate(&mut presenter, &sender, VALID_RGB_1080P_JPEG);
    offer(&sender, &MISSING_EOI);
    let mut dest = buffer();
    let metadata = presenter.present_now(Some(&mut dest));

    // THEN the converted frame is full-size BGRx, and the fallback presents
    // the whole stored frame rather than leaving its last quarter stale
    assert_eq!(metadata, FRAME);
    assert_eq!(delivered, [120, 42, 220, 255].repeat(FRAME_SIZE_BYTES / 4));
    assert_eq!(dest, delivered);
}

#[test]
fn rgb_partial_decode_restores_full_last_frame() {
    // GIVEN
    let (mut presenter, sender) = rgb_presenter();
    let delivered = pass_gate(&mut presenter, &sender, VALID_RGB_1080P_JPEG);
    // Corrupt the entropy data with an invalid marker so decoding fails
    // after the headers, exercising the conversion branch's partial path.
    let mut partial = VALID_RGB_1080P_JPEG.to_vec();
    let sos = partial
        .windows(2)
        .position(|window| window == [0xFF, 0xDA])
        .expect("SOS marker present");
    let scan_len = u16::from_be_bytes([partial[sos + 2], partial[sos + 3]]) as usize;
    let corrupted_at = sos + 2 + scan_len + 100;
    partial[corrupted_at] = 0xFF;
    partial[corrupted_at + 1] = 0xD8;

    // WHEN
    offer(&sender, &partial);
    let mut dest = buffer();
    let metadata = presenter.present_now(Some(&mut dest));

    // THEN the whole last frame is restored, not only the RGB-sized prefix
    assert_eq!(metadata, FRAME);
    assert_eq!(dest, delivered);
}

#[test]
fn inactivity_after_timeout_presents_black_and_preserves_recovery() {
    // GIVEN
    let (mut presenter, sender) = presenter();
    let base = fixed_instant();
    let delivered = pass_gate(&mut presenter, &sender, &VALID_1X1_JPEG);

    // WHEN no frame arrives before the inactivity timeout
    let mut held = buffer();
    let before_timeout = presenter.present_at(
        Some(&mut held),
        base + FRAME_INACTIVITY_TIMEOUT - Duration::from_millis(1),
    );

    // THEN the previous frame stays available and no blackout is sent yet
    assert_eq!(before_timeout, EMPTY);
    assert_eq!(held, buffer());

    // WHEN no frame arrives for the full timeout
    let mut black = buffer();
    let at_timeout = presenter.present_at(Some(&mut black), base + FRAME_INACTIVITY_TIMEOUT);

    // THEN a black frame is delivered once
    assert_eq!(at_timeout, FRAME);
    assert_eq!(black, vec![0u8; FRAME_SIZE_BYTES]);

    // AND later empty ticks hold the blackout instead of rewriting it
    let mut after_black = buffer();
    let held_black = presenter.present_at(
        Some(&mut after_black),
        base + FRAME_INACTIVITY_TIMEOUT + Duration::from_millis(1),
    );
    assert_eq!(held_black, EMPTY);
    assert_eq!(after_black, buffer());

    // WHEN a corrupt frame arrives after the blackout
    offer(&sender, &MISSING_EOI);
    let mut recovered = buffer();
    let metadata = presenter.present_at(
        Some(&mut recovered),
        base + FRAME_INACTIVITY_TIMEOUT + Duration::from_millis(2),
    );

    // THEN decoder recovery still replicates the previous decoded frame
    assert_eq!(metadata, FRAME);
    let mut expected = vec![0u8; FRAME_SIZE_BYTES];
    expected[..4].copy_from_slice(&delivered[..4]);
    assert_eq!(recovered, expected);
}

#[test]
fn incoming_corrupt_frames_reset_the_inactivity_timer() {
    // GIVEN
    let (mut presenter, sender) = presenter();
    let base = fixed_instant();
    pass_gate(&mut presenter, &sender, &VALID_1X1_JPEG);

    // WHEN a corrupt frame arrives before the inactivity timeout
    offer(&sender, &PARTIAL_DECODE_FAILURE_JPEG);
    let corrupt_at = base + FRAME_INACTIVITY_TIMEOUT - Duration::from_secs(1);
    assert_eq!(presenter.present_at(Some(&mut buffer()), corrupt_at), FRAME);

    // THEN the original deadline does not black out the stream
    let mut held = buffer();
    let at_original_deadline =
        presenter.present_at(Some(&mut held), base + FRAME_INACTIVITY_TIMEOUT);
    assert_eq!(at_original_deadline, EMPTY);
    assert_eq!(held, buffer());

    // AND the timeout runs from the corrupt frame
    let mut black = buffer();
    let after_corrupt_timeout =
        presenter.present_at(Some(&mut black), corrupt_at + FRAME_INACTIVITY_TIMEOUT);
    assert_eq!(after_corrupt_timeout, FRAME);
    assert_eq!(black, vec![0u8; FRAME_SIZE_BYTES]);
}

#[test]
fn no_activity_before_first_frame_stays_empty() {
    // GIVEN
    let (mut presenter, _sender) = presenter();
    let base = fixed_instant();

    // WHEN time passes before any frame has been presented
    let mut dest = buffer();
    let metadata = presenter.present_at(Some(&mut dest), base + Duration::from_secs(60));

    // THEN startup stays gated instead of presenting a blackout placeholder
    assert_eq!(metadata, EMPTY);
    assert_eq!(dest, buffer());
}

#[test]
fn blackout_waits_for_a_full_buffer() {
    // GIVEN
    let (mut presenter, sender) = presenter();
    let base = fixed_instant();
    pass_gate(&mut presenter, &sender, &VALID_1X1_JPEG);

    // WHEN the timeout elapses but the buffer is too small
    let mut small = vec![SENTINEL; 1024];
    let small_tick = presenter.present_at(Some(&mut small), base + FRAME_INACTIVITY_TIMEOUT);

    // THEN no black frame is delivered yet and the state remains pending
    assert_eq!(small_tick, EMPTY);
    assert_eq!(small, vec![SENTINEL; 1024]);

    // WHEN a full buffer is available on the next tick
    let mut black = buffer();
    let full_tick = presenter.present_at(
        Some(&mut black),
        base + FRAME_INACTIVITY_TIMEOUT + Duration::from_millis(1),
    );

    // THEN the black frame is delivered
    assert_eq!(full_tick, FRAME);
    assert_eq!(black, vec![0u8; FRAME_SIZE_BYTES]);
}

#[test]
fn frames_before_the_gate_opens_do_not_arm_blackout() {
    // GIVEN
    let (mut presenter, sender) = presenter();
    let base = fixed_instant();

    // WHEN frames arrive but the first-frame gate never opens
    offer(&sender, &VALID_1X1_JPEG);
    assert_eq!(presenter.present_at(Some(&mut buffer()), base), EMPTY);
    offer(&sender, &VALID_1X1_JPEG);
    assert_eq!(presenter.present_at(Some(&mut buffer()), base), EMPTY);
    offer(&sender, &MISSING_SOI);
    assert_eq!(presenter.present_at(Some(&mut buffer()), base), EMPTY);

    // THEN the inactivity timeout does not present a blackout placeholder
    let mut dest = buffer();
    let metadata = presenter.present_at(Some(&mut dest), base + FRAME_INACTIVITY_TIMEOUT);
    assert_eq!(metadata, EMPTY);
    assert_eq!(dest, buffer());
}

#[test]
fn clear_restarts_the_inactivity_window() {
    // GIVEN
    let (mut presenter, sender) = presenter();
    let base = fixed_instant();
    pass_gate(&mut presenter, &sender, &VALID_1X1_JPEG);

    // WHEN clear happens after a long quiet period
    let cleared_at = base + Duration::from_secs(10);
    sender.clear(cleared_at);

    // THEN the stale timestamp does not trigger an immediate blackout
    let mut held = buffer();
    let just_after_clear = presenter.present_at(
        Some(&mut held),
        cleared_at + FRAME_INACTIVITY_TIMEOUT - Duration::from_millis(1),
    );
    assert_eq!(just_after_clear, EMPTY);
    assert_eq!(held, buffer());

    // AND the timeout runs from the clear
    let mut black = buffer();
    let at_timeout =
        presenter.present_at(Some(&mut black), cleared_at + FRAME_INACTIVITY_TIMEOUT);
    assert_eq!(at_timeout, FRAME);
    assert_eq!(black, vec![0u8; FRAME_SIZE_BYTES]);
}

#[test]
fn header_failure_after_blackout_restores_last_decoded_frame() {
    // GIVEN
    let (mut presenter, sender) = presenter();
    let base = fixed_instant();
    let delivered = pass_gate(&mut presenter, &sender, &VALID_1X1_JPEG);
    let mut black = buffer();
    assert_eq!(
        presenter.present_at(Some(&mut black), base + FRAME_INACTIVITY_TIMEOUT),
        FRAME
    );
    assert_eq!(black, vec![0u8; FRAME_SIZE_BYTES]);

    // WHEN a frame passes marker trimming but fails header decoding
    offer(&sender, &UNDECODABLE);
    let mut restored = buffer();
    let metadata = presenter.present_at(
        Some(&mut restored),
        base + FRAME_INACTIVITY_TIMEOUT + Duration::from_millis(1),
    );

    // THEN the last decoded frame is presented instead of leaving black
    assert_eq!(metadata, FRAME);
    let mut expected = vec![0u8; FRAME_SIZE_BYTES];
    expected[..4].copy_from_slice(&delivered[..4]);
    assert_eq!(restored, expected);
}
