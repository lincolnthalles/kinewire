use super::pw::extract_clean_frame;

#[test]
fn extract_clean_frame_rejects_missing_soi() {
    let frame = [0x00, 0x11, 0xFF, 0xD9];
    assert!(extract_clean_frame(&frame).is_none());
}

#[test]
fn extract_clean_frame_rejects_missing_eoi() {
    let frame = [0xFF, 0xD8, 0x12, 0x34, 0x56];
    assert!(extract_clean_frame(&frame).is_none());
}

#[test]
fn extract_clean_frame_trims_trailing_bytes_after_eoi() {
    let frame = [0xFF, 0xD8, 0x12, 0x34, 0xFF, 0xD9, 0xAA, 0xBB];
    let clean = extract_clean_frame(&frame).expect("expected valid clean frame");
    assert_eq!(clean, &[0xFF, 0xD8, 0x12, 0x34, 0xFF, 0xD9]);
}
