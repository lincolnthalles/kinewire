//! Color frame delivery: packet parsing, bounded handoffs, and freshness.
//!
//! This module owns the rule for which complete JPEG frame survives when
//! producers outrun consumers: at both handoffs the consumer takes the
//! newest queued frame and discards older queued frames, so a lagging
//! consumer never replays a stale backlog, and frames discarded at a
//! handoff are never decoded or presented. Each handoff retains at most
//! `FRAME_QUEUE_DEPTH` frames — a memory bound only: pushing into a full
//! handoff evicts the oldest queued frame instead of dropping the incoming
//! frame. USB ingest and PipeWire are adapters at the seams: a
//! [`PacketSource`] feeds raw packets in, the session awaits the newest
//! ingested frame, and the PipeWire consumer takes the latest queued frame
//! out of the second handoff without awaiting.

use crate::parser::color::ColorParser;
use std::collections::VecDeque;
use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::sync::watch;
use tokio::task::JoinHandle;

/// Maximum frames retained at each delivery handoff. Consumers take the
/// newest queued frame, so this bounds memory, not backlog replay.
pub(crate) const FRAME_QUEUE_DEPTH: usize = 4;

/// Consecutive transient read errors allowed before ingest ends.
const MAX_CONSECUTIVE_READ_ERRORS: u32 = 3;

/// Backoff between transient read-error retries.
const READ_ERROR_RETRY_DELAY: Duration = Duration::from_millis(50);

/// Failure category for reading one raw color packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacketReadError {
    /// Recoverable read failure; ingest backs off and retries.
    Transient,
    /// Non-recoverable failure; ingest closes the frame handoff.
    Fatal,
}

/// Producer of raw color USB packets for [`ColorLoop::spawn`].
///
/// The production adapter reads bulk completions from the Kinect color
/// endpoint; tests feed fake packets through the same ingest path.
/// Returning `Ok(None)` ends the source normally, while transient errors are
/// retried with a short backoff and fatal errors end ingest immediately.
pub trait PacketSource: Send {
    fn next_packet(
        &mut self,
    ) -> impl Future<Output = Result<Option<Vec<u8>>, PacketReadError>> + Send;
}

/// Create a bounded frame handoff pair. See the module docs for the
/// freshness rule both ends share.
pub fn channel() -> (FrameSender, FrameReceiver) {
    let shared = Arc::new(Shared::new());
    let changed = shared.changed.subscribe();
    (
        FrameSender {
            shared: Arc::clone(&shared),
        },
        FrameReceiver { shared, changed },
    )
}

struct Shared {
    state: Mutex<QueueState>,
    changed: watch::Sender<u64>,
}

struct QueueState {
    frames: VecDeque<Vec<u8>>,
    sender_alive: bool,
    receiver_alive: bool,
}

impl QueueState {
    /// Remove and return the newest queued frame, discarding older ones.
    fn take_latest(&mut self) -> Option<Vec<u8>> {
        let latest = self.frames.pop_back();
        self.frames.clear();
        latest
    }
}

impl Shared {
    fn new() -> Self {
        let (changed, _) = watch::channel(0);
        Self {
            state: Mutex::new(QueueState {
                frames: VecDeque::new(),
                sender_alive: true,
                receiver_alive: true,
            }),
            changed,
        }
    }

    fn lock_state(&self) -> MutexGuard<'_, QueueState> {
        match self.state.lock() {
            Ok(state) => state,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    fn signal(&self) {
        self.changed
            .send_modify(|version| *version = version.wrapping_add(1));
    }
}

/// Sending end of a bounded frame handoff.
///
/// [`push`](FrameSender::push) never blocks: while a receiver is alive,
/// pushing into a full handoff evicts the oldest queued frame so the
/// newest frame is kept; with no receiver, pushed frames are discarded.
pub struct FrameSender {
    shared: Arc<Shared>,
}

impl FrameSender {
    pub fn push(&self, frame: Vec<u8>) {
        let mut evicted = false;
        {
            let mut state = self.shared.lock_state();
            if !state.receiver_alive {
                return;
            }
            while state.frames.len() >= FRAME_QUEUE_DEPTH {
                state.frames.pop_front();
                evicted = true;
            }
            state.frames.push_back(frame);
        }
        if evicted {
            tracing::debug!("Frame queue full — evicting oldest frame");
        }
        self.shared.signal();
    }

    pub fn clear(&self) {
        {
            let mut state = self.shared.lock_state();
            state.frames.clear();
        }
        self.shared.signal();
    }
}

impl Drop for FrameSender {
    fn drop(&mut self) {
        self.shared.lock_state().sender_alive = false;
        self.shared.signal();
    }
}

/// Receiving end of a bounded frame handoff.
pub struct FrameReceiver {
    shared: Arc<Shared>,
    changed: watch::Receiver<u64>,
}

impl FrameReceiver {
    /// Receive the newest queued frame, waiting for the next push when the
    /// handoff is empty and discarding every older queued frame. Returns
    /// `None` only once the sender is gone and the handoff is empty; when
    /// the sender closes with frames queued, the newest queued frame is
    /// returned first and `None` follows on the next call.
    pub async fn recv(&mut self) -> Option<Vec<u8>> {
        loop {
            let observed_version = *self.changed.borrow();
            {
                let mut state = self.shared.lock_state();
                if let Some(frame) = state.take_latest() {
                    return Some(frame);
                }
                if !state.sender_alive {
                    return None;
                }
            }
            let _ = self
                .changed
                .wait_for(|version| *version != observed_version)
                .await;
        }
    }

    /// Remove and return the newest queued frame without waiting,
    /// discarding every older queued frame.
    pub fn take_latest(&mut self) -> Option<Vec<u8>> {
        self.shared.lock_state().take_latest()
    }
}

impl Drop for FrameReceiver {
    fn drop(&mut self) {
        self.shared.lock_state().receiver_alive = false;
    }
}

/// Running color ingest loop over a [`PacketSource`].
///
/// Packets are parsed and complete frames enter the first delivery handoff.
/// Stopping aborts the ingest task; dropping the loop does the same. When
/// the packet source ends, [`recv`](ColorLoop::recv) returns the newest
/// queued frame if any and then `None`.
pub struct ColorLoop {
    receiver: FrameReceiver,
    task: JoinHandle<()>,
}

impl ColorLoop {
    pub fn spawn<S: PacketSource + 'static>(mut source: S) -> Self {
        let (sender, receiver) = channel();

        let task = tokio::spawn(async move {
            let mut ingest = FrameIngest::new(sender);
            let mut consecutive_errors = 0u32;

            loop {
                match source.next_packet().await {
                    Ok(Some(packet)) => {
                        consecutive_errors = 0;
                        ingest.push_packet(&packet);
                    }
                    Ok(None) => break,
                    Err(PacketReadError::Fatal) => break,
                    Err(PacketReadError::Transient) => {
                        consecutive_errors += 1;
                        if consecutive_errors >= MAX_CONSECUTIVE_READ_ERRORS {
                            tracing::warn!(
                                "Color packet source failed {} times consecutively; closing frame channel",
                                consecutive_errors
                            );
                            break;
                        }
                        tokio::time::sleep(READ_ERROR_RETRY_DELAY).await;
                    }
                }
            }
        });

        Self { receiver, task }
    }

    /// Await the newest ingested frame, discarding older queued frames.
    /// Returns `None` once ingest ended and the handoff is empty.
    pub async fn recv(&mut self) -> Option<Vec<u8>> {
        self.receiver.recv().await
    }

    pub fn stop(&mut self) {
        self.task.abort();
    }
}

impl Drop for ColorLoop {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Parses raw packets from one packet source into complete frames offered
/// to a frame handoff.
struct FrameIngest {
    parser: ColorParser,
    sender: FrameSender,
}

impl FrameIngest {
    fn new(sender: FrameSender) -> Self {
        Self {
            parser: ColorParser::new(),
            sender,
        }
    }

    fn push_packet(&mut self, packet: &[u8]) {
        if let Some(frame) = self.parser.push(packet) {
            self.sender.push(frame);
        }
    }
}

#[cfg(test)]
mod tests;
