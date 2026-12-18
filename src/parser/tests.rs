mod color_tests {
    use crate::parser::color::BULK_SIZE;
    use crate::parser::color::ColorParser;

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
    fn color_resync_to_short_new_frame_emits_recovered_frame() {
        // GIVEN a parser assembling a partial frame whose short end packet was missed
        let mut parser = ColorParser::new();
        let partial_payload = vec![0xABu8; BULK_SIZE - 8];
        let partial_pkt = color_packet(1, &partial_payload, true);
        assert_eq!(parser.push(&partial_pkt), None);

        // WHEN a short packet starts the next frame
        let recovered_payload = vec![0xCDu8; 100];
        let recovered_pkt = color_packet(2, &recovered_payload, true);
        let frame = parser.push(&recovered_pkt);

        // THEN the recovered payload is emitted as a complete frame and the partial frame is dropped
        assert_eq!(frame, Some(recovered_payload));
        assert_eq!((parser.frames_completed, parser.frames_dropped), (1, 1));

        // AND WHEN a following single-packet frame arrives
        let following_payload = vec![0xEFu8; 64];
        let following_pkt = color_packet(3, &following_payload, true);
        let following_frame = parser.push(&following_pkt);

        // THEN only the following payload is emitted, without the recovered payload merged into it
        assert_eq!(following_frame, Some(following_payload));
        assert_eq!((parser.frames_completed, parser.frames_dropped), (2, 1));
    }

    #[test]
    fn color_resync_to_full_new_frame_waits_for_continuation() {
        // GIVEN a parser assembling a partial frame whose short end packet was missed
        let mut parser = ColorParser::new();
        let partial_payload = vec![0xABu8; BULK_SIZE - 8];
        let partial_pkt = color_packet(1, &partial_payload, true);
        assert_eq!(parser.push(&partial_pkt), None);

        // WHEN a full-size packet starts the next frame
        let new_frame_first_payload = vec![0xCDu8; BULK_SIZE - 8];
        let new_frame_first_pkt = color_packet(2, &new_frame_first_payload, true);
        let first_result = parser.push(&new_frame_first_pkt);

        // THEN no frame is emitted yet and the partial frame is dropped
        assert_eq!(first_result, None);
        assert_eq!((parser.frames_completed, parser.frames_dropped), (0, 1));

        // WHEN the short continuation packet of the new frame arrives
        let last_payload = vec![0xEFu8; 512];
        let last_pkt = color_packet(0, &last_payload, false);
        let frame = parser.push(&last_pkt);

        // THEN the new frame is emitted without the partial payload
        let mut expected_payload = new_frame_first_payload;
        expected_payload.extend_from_slice(&last_payload);
        assert_eq!(frame, Some(expected_payload));
        assert_eq!((parser.frames_completed, parser.frames_dropped), (1, 1));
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

mod depth_tests {
    use crate::parser::depth::DepthParser;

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
