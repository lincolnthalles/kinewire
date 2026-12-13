use super::{ColorLoop, PacketSource, channel};
use crate::test_support::color_packet;
use std::collections::VecDeque;
use std::sync::Arc;
use tokio::sync::{Notify, watch};

fn payloads(count: u8) -> Vec<Vec<u8>> {
    (1..=count)
        .map(|n| vec![0xFF, 0xD8, n, 0xFF, 0xD9])
        .collect()
}

/// Packet source that hands over every packet, then parks until released.
///
/// The spawn loop requests the next packet only after ingesting the
/// previous one, so once this source signals exhaustion every packet has
/// been parsed and offered to the handoff.
struct GatedPacketSource {
    packets: VecDeque<Vec<u8>>,
    exhausted: watch::Sender<bool>,
    release: Arc<Notify>,
}

impl GatedPacketSource {
    fn new(packets: Vec<Vec<u8>>) -> (Self, watch::Receiver<bool>, Arc<Notify>) {
        let (exhausted, exhausted_receiver) = watch::channel(false);
        let release = Arc::new(Notify::new());
        (
            Self {
                packets: VecDeque::from(packets),
                exhausted,
                release: Arc::clone(&release),
            },
            exhausted_receiver,
            release,
        )
    }
}

impl PacketSource for GatedPacketSource {
    async fn next_packet(&mut self) -> Option<Vec<u8>> {
        if let Some(packet) = self.packets.pop_front() {
            return Some(packet);
        }
        let _ = self.exhausted.send(true);
        self.release.notified().await;
        None
    }
}

fn gated_loop(count: u8) -> (ColorLoop, watch::Receiver<bool>, Arc<Notify>) {
    let packets = payloads(count)
        .iter()
        .map(|payload| color_packet(payload))
        .collect();
    let (source, exhausted, release) = GatedPacketSource::new(packets);
    (ColorLoop::spawn(source), exhausted, release)
}

#[tokio::test]
async fn spawn_ingest_evicts_oldest_frames_when_the_handoff_is_full() {
    // GIVEN: six packets fed through the real ingest loop before anyone receives
    let (mut color_loop, mut exhausted, release) = gated_loop(6);

    // WHEN: the source has handed over every packet and parks
    exhausted
        .wait_for(|is_exhausted| *is_exhausted)
        .await
        .expect("packet source exhaustion signal");

    // THEN: only the newest four frames survive, oldest first
    let mut received = Vec::new();
    for _ in 0..4 {
        received.push(color_loop.recv().await.expect("surviving frame"));
    }
    assert_eq!(received, payloads(6)[2..]);

    // AND WHEN: the source is released to end
    release.notify_one();

    // THEN: the drained handoff closes
    assert_eq!(color_loop.recv().await, None);
}

#[tokio::test]
async fn packets_flow_through_both_handoffs_to_the_latest_frame() {
    // GIVEN
    let (mut color_loop, mut exhausted, release) = gated_loop(6);
    let (pipewire_sender, mut pipewire_receiver) = channel();

    // WHEN: ingest has consumed every packet
    exhausted
        .wait_for(|is_exhausted| *is_exhausted)
        .await
        .expect("packet source exhaustion signal");

    // AND: the session forwards every surviving frame
    let mut forwarded = Vec::new();
    for _ in 0..4 {
        let frame = color_loop.recv().await.expect("surviving frame");
        forwarded.push(frame.clone());
        pipewire_sender.push(frame);
    }
    release.notify_one();
    assert_eq!(color_loop.recv().await, None);

    // THEN: the first handoff kept only the newest four frames
    assert_eq!(forwarded, payloads(6)[2..]);

    // AND: the PipeWire consumer takes the newest frame
    assert_eq!(
        pipewire_receiver.take_latest(),
        Some(payloads(6)[5].clone())
    );
}

#[tokio::test]
async fn sender_evicts_oldest_frames_and_take_latest_returns_the_newest() {
    // GIVEN
    let (sender, mut receiver) = channel();

    // WHEN: six frames are pushed before the consumer takes any
    for payload in payloads(6) {
        sender.push(payload);
    }

    // THEN
    assert_eq!(receiver.take_latest(), Some(payloads(6)[5].clone()));

    // AND WHEN every sender is gone
    drop(sender);

    // THEN: take_latest drained the rest
    assert_eq!(receiver.recv().await, None);
}

#[test]
fn push_after_receiver_drop_is_discarded_without_panicking() {
    // GIVEN
    let (sender, receiver) = channel();
    drop(receiver);

    // WHEN / THEN: pushing and clearing with no receiver is a safe no-op
    sender.push(vec![0xFF, 0xD8, 0xFF, 0xD9]);
    sender.clear();
}

#[tokio::test]
async fn clear_discards_queued_frames() {
    // GIVEN
    let (sender, mut receiver) = channel();
    sender.push(vec![0xFF, 0xD8, 0xFF, 0xD9]);

    // WHEN
    sender.clear();
    drop(sender);

    // THEN
    assert_eq!(receiver.recv().await, None);
}
