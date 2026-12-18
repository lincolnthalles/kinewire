use super::{
    ColorLoop, FrameSnapshot, MAX_CONSECUTIVE_READ_ERRORS, PacketReadError, PacketSource,
    channel,
};
use crate::test_support::color_packet;
use std::collections::VecDeque;
use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};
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
    async fn next_packet(&mut self) -> Result<Option<Vec<u8>>, PacketReadError> {
        if let Some(packet) = self.packets.pop_front() {
            return Ok(Some(packet));
        }
        let _ = self.exhausted.send(true);
        self.release.notified().await;
        Ok(None)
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
async fn spawn_ingest_recv_returns_only_the_newest_queued_frame() {
    // GIVEN: six packets fed through the real ingest loop before anyone receives
    let (mut color_loop, mut exhausted, release) = gated_loop(6);

    // WHEN: the source has handed over every packet and parks
    exhausted
        .wait_for(|is_exhausted| *is_exhausted)
        .await
        .expect("packet source exhaustion signal");

    // THEN: only the newest frame is delivered; the backlog is discarded
    assert_eq!(
        color_loop.recv().await,
        Some(payloads(6)[5].clone()),
        "newest ingested frame"
    );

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

    // AND: the session forwards the newest ingested frame
    let frame = color_loop.recv().await.expect("newest surviving frame");
    pipewire_sender.push(frame);
    release.notify_one();
    assert_eq!(color_loop.recv().await, None);

    // THEN: the PipeWire consumer takes the newest frame
    assert_eq!(
        pipewire_receiver.take_snapshot(),
        FrameSnapshot {
            frame: Some(payloads(6)[5].clone()),
            cleared_at: None,
        }
    );
}

#[tokio::test]
async fn sender_evicts_oldest_frames_and_snapshot_returns_the_newest() {
    // GIVEN
    let (sender, mut receiver) = channel();

    // WHEN: six frames are pushed before the consumer takes any
    for payload in payloads(6) {
        sender.push(payload);
    }

    // THEN
    assert_eq!(
        receiver.take_snapshot(),
        FrameSnapshot {
            frame: Some(payloads(6)[5].clone()),
            cleared_at: None,
        }
    );

    // AND WHEN every sender is gone
    drop(sender);

    // THEN: the snapshot drained the rest
    assert_eq!(receiver.recv().await, None);
}

#[tokio::test]
async fn recv_after_sender_drop_returns_newest_queued_frame_then_none() {
    // GIVEN: three frames queued before the sender goes away
    let (sender, mut receiver) = channel();
    for payload in payloads(3) {
        sender.push(payload);
    }
    drop(sender);

    // THEN: the newest queued frame is delivered first
    assert_eq!(receiver.recv().await, Some(payloads(3)[2].clone()));

    // AND THEN: the closed, drained handoff returns None
    assert_eq!(receiver.recv().await, None);
}

#[tokio::test]
async fn cancelled_pending_recv_still_delivers_newest_queued_frame() {
    // GIVEN: a receive pending on an empty handoff, dropped between polls
    // as a losing branch of the session select would be
    let (sender, mut receiver) = channel();
    let mut pending = Box::pin(receiver.recv());
    assert_eq!(
        pending
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop())),
        Poll::Pending
    );

    // WHEN: frames arrive and the pending receive is dropped unpolled
    sender.push(payloads(2)[0].clone());
    sender.push(payloads(2)[1].clone());
    drop(pending);

    // THEN: the newest queued frame is still delivered
    assert_eq!(receiver.recv().await, Some(payloads(2)[1].clone()));
}

#[test]
fn push_after_receiver_drop_is_discarded_without_panicking() {
    // GIVEN
    let (sender, receiver) = channel();
    drop(receiver);

    // WHEN / THEN: pushing and clearing with no receiver are safe
    sender.push(vec![0xFF, 0xD8, 0xFF, 0xD9]);
    sender.clear(Instant::now());
}

#[tokio::test]
async fn clear_discards_queued_frames() {
    // GIVEN
    let (sender, mut receiver) = channel();
    sender.push(vec![0xFF, 0xD8, 0xFF, 0xD9]);

    // WHEN
    sender.clear(Instant::now());
    drop(sender);

    // THEN
    assert_eq!(receiver.recv().await, None);
}

#[test]
fn clear_snapshot_reports_clear_once_and_discards_queued_frames() {
    // GIVEN
    let (sender, mut receiver) = channel();
    let cleared_at = Instant::now();
    sender.push(payloads(1)[0].clone());

    // WHEN
    sender.clear(cleared_at);

    // THEN the next snapshot reports the clear and no frame
    assert_eq!(
        receiver.take_snapshot(),
        FrameSnapshot {
            frame: None,
            cleared_at: Some(cleared_at),
        }
    );

    // AND a later snapshot sees no pending clear
    assert_eq!(
        receiver.take_snapshot(),
        FrameSnapshot {
            frame: None,
            cleared_at: None,
        }
    );
}

#[test]
fn latest_clear_wins_and_frames_after_it_are_kept() {
    // GIVEN
    let (sender, mut receiver) = channel();
    let first_clear_at = Instant::now();
    let second_clear_at = first_clear_at + Duration::from_millis(1);
    sender.push(payloads(3)[0].clone());
    sender.clear(first_clear_at);
    sender.push(payloads(3)[1].clone());
    sender.clear(second_clear_at);
    sender.push(payloads(3)[2].clone());

    // WHEN
    let snapshot = receiver.take_snapshot();

    // THEN the latest clear wins and the frame pushed after it survives
    assert_eq!(
        snapshot,
        FrameSnapshot {
            frame: Some(payloads(3)[2].clone()),
            cleared_at: Some(second_clear_at),
        }
    );
}

struct ScriptedPacketSource {
    outcomes: VecDeque<Result<Option<Vec<u8>>, PacketReadError>>,
    polls: Arc<AtomicUsize>,
}

impl ScriptedPacketSource {
    fn new(
        outcomes: impl IntoIterator<Item = Result<Option<Vec<u8>>, PacketReadError>>,
    ) -> (Self, Arc<AtomicUsize>) {
        let polls = Arc::new(AtomicUsize::new(0));
        (
            Self {
                outcomes: VecDeque::from_iter(outcomes),
                polls: Arc::clone(&polls),
            },
            polls,
        )
    }
}

impl PacketSource for ScriptedPacketSource {
    async fn next_packet(&mut self) -> Result<Option<Vec<u8>>, PacketReadError> {
        self.polls.fetch_add(1, Ordering::SeqCst);
        match self.outcomes.pop_front() {
            Some(outcome) => outcome,
            None => std::future::pending().await,
        }
    }
}

async fn recv_within_timeout(color_loop: &mut ColorLoop) -> Option<Vec<u8>> {
    tokio::time::timeout(Duration::from_secs(2), color_loop.recv())
        .await
        .expect("frame handoff settles within timeout")
}

#[tokio::test]
async fn transient_read_errors_below_budget_retry_and_recover() {
    // GIVEN: two transient errors followed by a valid packet and clean end
    let payload = vec![0xFF, 0xD8, 7, 0xFF, 0xD9];
    let (source, polls) = ScriptedPacketSource::new([
        Err(PacketReadError::Transient),
        Err(PacketReadError::Transient),
        Ok(Some(color_packet(&payload))),
        Ok(None),
    ]);
    let mut color_loop = ColorLoop::spawn(source);

    // WHEN / THEN: the packet survives the retries and the source ends normally
    assert_eq!(recv_within_timeout(&mut color_loop).await, Some(payload));
    assert_eq!(
        recv_within_timeout(&mut color_loop).await,
        None,
        "source end closes the handoff"
    );
    assert_eq!(polls.load(Ordering::SeqCst), 4);
}

#[tokio::test]
async fn persistent_transient_errors_close_the_frame_channel() {
    // GIVEN: more transient errors than the retry budget allows
    let errors = (0..MAX_CONSECUTIVE_READ_ERRORS + 5).map(|_| Err(PacketReadError::Transient));
    let (source, polls) = ScriptedPacketSource::new(errors);
    let mut color_loop = ColorLoop::spawn(source);

    // WHEN / THEN: ingest stops at the budget and closes the handoff
    assert_eq!(recv_within_timeout(&mut color_loop).await, None);
    assert_eq!(
        polls.load(Ordering::SeqCst),
        MAX_CONSECUTIVE_READ_ERRORS as usize
    );
}

#[tokio::test]
async fn fatal_read_error_closes_the_frame_channel_immediately() {
    // GIVEN: a fatal error followed by a packet that must never be polled
    let (source, polls) = ScriptedPacketSource::new([
        Err(PacketReadError::Fatal),
        Ok(Some(color_packet(&[0xFF, 0xD8, 1, 0xFF, 0xD9]))),
    ]);
    let mut color_loop = ColorLoop::spawn(source);

    // WHEN / THEN: the handoff closes after the first fatal error
    assert_eq!(recv_within_timeout(&mut color_loop).await, None);
    assert_eq!(polls.load(Ordering::SeqCst), 1);
}
