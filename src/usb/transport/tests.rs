use super::{CommandIo, CommandIoFactory, CommandTransport, ReadOutcome, TransferTimeouts};
use crate::protocol::{
    KCMD_LED_SETTING, KCMD_SET_STREAMING, PktRequest, RESPONSE_MAGIC, START_CMD,
};
use anyhow::{Result, bail};
use nusb::transfer::TransferError;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Debug, Clone)]
enum FakeTransfer<T> {
    Ready(T),
    Pending,
}

#[derive(Default)]
struct FakeState {
    opens: usize,
    open_error: bool,
    writes: Vec<Vec<u8>>,
    read_lens: Vec<usize>,
    write_results: VecDeque<FakeTransfer<Result<(), TransferError>>>,
    read_results: VecDeque<FakeTransfer<ReadOutcome>>,
}

struct FakeCommandIo {
    state: Arc<Mutex<FakeState>>,
}

impl CommandIo for FakeCommandIo {
    async fn write(&mut self, request: Vec<u8>) -> std::result::Result<(), TransferError> {
        let result = {
            let mut state = self.state.lock().expect("fake state lock");
            state.writes.push(request);
            state.write_results.pop_front()
        };
        match result {
            Some(FakeTransfer::Ready(status)) => status,
            Some(FakeTransfer::Pending) => std::future::pending().await,
            None => Ok(()),
        }
    }

    async fn read(&mut self, buffer_len: usize) -> ReadOutcome {
        let result = {
            let mut state = self.state.lock().expect("fake state lock");
            state.read_lens.push(buffer_len);
            state
                .read_results
                .pop_front()
                .expect("fake read without a scripted result")
        };
        match result {
            FakeTransfer::Ready(data) => data,
            FakeTransfer::Pending => std::future::pending().await,
        }
    }
}

struct FakeCommandIoFactory {
    state: Arc<Mutex<FakeState>>,
}

impl CommandIoFactory for FakeCommandIoFactory {
    type Io = FakeCommandIo;

    fn open(&self) -> Result<FakeCommandIo> {
        let mut state = self.state.lock().expect("fake state lock");
        state.opens += 1;
        if state.open_error {
            bail!("no endpoints");
        }
        Ok(FakeCommandIo {
            state: Arc::clone(&self.state),
        })
    }
}

fn fake_state() -> Arc<Mutex<FakeState>> {
    Arc::new(Mutex::new(FakeState::default()))
}

/// Zero timeouts: ready fake transfers still complete (the future is
/// polled before the deadline), pending ones time out immediately.
fn transport(state: &Arc<Mutex<FakeState>>) -> CommandTransport<FakeCommandIoFactory> {
    CommandTransport::with_timeouts(
        FakeCommandIoFactory {
            state: Arc::clone(state),
        },
        TransferTimeouts {
            out: Duration::ZERO,
            in_: Duration::ZERO,
        },
    )
}

fn completion_packet(dev_seq: u32) -> Vec<u8> {
    let mut packet = Vec::with_capacity(16);
    packet.extend_from_slice(&RESPONSE_MAGIC.to_le_bytes());
    packet.extend_from_slice(&dev_seq.to_le_bytes());
    packet.extend_from_slice(&[0u8; 8]);
    packet
}

fn script_read(state: &Arc<Mutex<FakeState>>, outcome: ReadOutcome) {
    state
        .lock()
        .expect("fake state lock")
        .read_results
        .push_back(FakeTransfer::Ready(outcome));
}

fn script_completion(state: &Arc<Mutex<FakeState>>, dev_seq: u32) {
    script_read(
        state,
        ReadOutcome {
            data: completion_packet(dev_seq),
            status: Ok(()),
        },
    );
}

fn script_reply(state: &Arc<Mutex<FakeState>>, data: Vec<u8>) {
    script_read(
        state,
        ReadOutcome {
            data,
            status: Ok(()),
        },
    );
}

fn writes_of(state: &Arc<Mutex<FakeState>>) -> Vec<Vec<u8>> {
    state.lock().expect("fake state lock").writes.clone()
}

fn read_lens_of(state: &Arc<Mutex<FakeState>>) -> Vec<usize> {
    state.lock().expect("fake state lock").read_lens.clone()
}

/// Field offsets in the serialized request packet.
fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().expect("field fits"))
}

fn cmdseqs_of(writes: &[Vec<u8>]) -> Vec<u32> {
    writes.iter().map(|write| u32_at(write, 4)).collect()
}

fn expect_error<T>(result: Result<T>, message: &str) -> anyhow::Error {
    match result {
        Err(error) => error,
        Ok(_) => panic!("{message}"),
    }
}

#[tokio::test]
async fn send_builds_request_and_reads_only_the_completion_without_a_reply() {
    // GIVEN
    let state = fake_state();
    script_completion(&state, 0);
    let mut commands = transport(&state);

    // WHEN
    let reply = commands
        .send(KCMD_SET_STREAMING, &[START_CMD], 0)
        .await
        .expect("send");

    // THEN
    assert_eq!(reply, Vec::<u8>::new());
    let expected_request = PktRequest {
        cmd: KCMD_SET_STREAMING,
        param: [START_CMD, 0, 0, 0, 0, 0, 0, 0],
        ..Default::default()
    }
    .to_bytes()[..24]
        .to_vec();
    assert_eq!(writes_of(&state), vec![expected_request]);
    assert_eq!(read_lens_of(&state), vec![1024]);
    assert_eq!(state.lock().expect("fake state lock").opens, 1);
}

#[tokio::test]
async fn send_rejects_params_beyond_the_eight_request_slots() {
    // GIVEN
    let state = fake_state();
    let mut commands = transport(&state);
    let params: Vec<u32> = (0..9).collect();

    // WHEN
    let result = commands.send(KCMD_SET_STREAMING, &params, 0).await;

    // THEN
    let error = expect_error(result, "send fails");
    assert!(format!("{error:#}").contains("too many command params: 9 given"));
    assert!(writes_of(&state).is_empty());
    assert_eq!(state.lock().expect("fake state lock").opens, 0);

    // AND WHEN a valid command follows
    script_completion(&state, 0);
    commands
        .send(KCMD_SET_STREAMING, &[], 0)
        .await
        .expect("next");

    // THEN the rejected call consumed no sequence value
    assert_eq!(cmdseqs_of(&writes_of(&state)), vec![0]);
}

#[tokio::test]
async fn send_increments_sequence_and_opens_endpoints_per_exchange() {
    // GIVEN
    let state = fake_state();
    script_completion(&state, 0);
    script_completion(&state, 1);
    let mut commands = transport(&state);

    // WHEN
    commands
        .send(KCMD_SET_STREAMING, &[], 0)
        .await
        .expect("first");
    commands
        .send(KCMD_SET_STREAMING, &[], 0)
        .await
        .expect("second");

    // THEN
    assert_eq!(cmdseqs_of(&writes_of(&state)), vec![0, 1]);
    assert_eq!(state.lock().expect("fake state lock").opens, 2);
}

#[tokio::test]
async fn out_timeout_is_tolerated() {
    // GIVEN
    let state = fake_state();
    state
        .lock()
        .expect("fake state lock")
        .write_results
        .push_back(FakeTransfer::Pending);
    script_completion(&state, 0);
    let mut commands = transport(&state);

    // WHEN
    let reply = commands.send(KCMD_SET_STREAMING, &[], 0).await;

    // THEN
    assert!(reply.is_ok());
    assert_eq!(read_lens_of(&state), vec![1024]);
}

#[tokio::test]
async fn out_transfer_error_is_tolerated() {
    // GIVEN
    let state = fake_state();
    state
        .lock()
        .expect("fake state lock")
        .write_results
        .push_back(FakeTransfer::Ready(Err(TransferError::Stall)));
    script_completion(&state, 0);
    let mut commands = transport(&state);

    // WHEN
    let reply = commands.send(KCMD_SET_STREAMING, &[], 0).await;

    // THEN
    assert!(reply.is_ok());
}

#[tokio::test]
async fn completion_timeout_fails_and_the_sequence_is_still_consumed() {
    // GIVEN
    let state = fake_state();
    state
        .lock()
        .expect("fake state lock")
        .read_results
        .push_back(FakeTransfer::Pending);
    let mut commands = transport(&state);

    // WHEN
    let result = commands.send(KCMD_SET_STREAMING, &[], 0).await;

    // THEN
    let error = expect_error(result, "send fails");
    assert!(format!("{error:#}").contains("Timeout reading command completion"));

    // AND WHEN the next exchange runs with a valid completion
    script_completion(&state, 1);
    commands
        .send(KCMD_SET_STREAMING, &[], 0)
        .await
        .expect("next");

    // THEN its sequence proves the failed exchange consumed sequence 0
    assert_eq!(cmdseqs_of(&writes_of(&state)), vec![0, 1]);
}

#[tokio::test]
async fn completion_validation_rejects_short_packets_and_bad_magic() {
    // GIVEN
    let cases: [(Vec<u8>, &str); 2] = [
        (vec![0u8; 4], "Completion packet too short: 4 bytes"),
        (
            {
                let mut packet = Vec::new();
                packet.extend_from_slice(&0xdead_beefu32.to_le_bytes());
                packet.extend_from_slice(&0u32.to_le_bytes());
                packet
            },
            "Bad completion magic",
        ),
    ];

    for (completion, expected) in cases {
        // WHEN
        let state = fake_state();
        script_reply(&state, completion);
        let mut commands = transport(&state);
        let result = commands.send(KCMD_SET_STREAMING, &[], 0).await;

        // THEN
        let error = expect_error(result, "send fails");
        assert!(
            format!("{error:#}").contains(expected),
            "expected {expected:?}: {error:#}"
        );
    }
}

#[tokio::test]
async fn completion_transfer_error_fails_despite_preserved_bytes() {
    // GIVEN a transfer error whose received bytes look like a valid completion
    let state = fake_state();
    script_read(
        &state,
        ReadOutcome {
            data: completion_packet(0),
            status: Err(TransferError::Disconnected),
        },
    );
    let mut commands = transport(&state);

    // WHEN
    let result = commands.send(KCMD_SET_STREAMING, &[], 0).await;

    // THEN the preserved bytes are not parsed as a successful completion
    let error = expect_error(result, "send fails");
    assert!(format!("{error:#}").contains("Failed to read command completion"));
    assert!(format!("{error:#}").contains("device disconnected"));

    // AND WHEN the next exchange runs
    script_completion(&state, 1);
    commands
        .send(KCMD_SET_STREAMING, &[], 0)
        .await
        .expect("next");

    // THEN the submitted exchange consumed sequence 0
    assert_eq!(cmdseqs_of(&writes_of(&state)), vec![0, 1]);
}

#[tokio::test]
async fn sequence_mismatch_resynchronizes_the_next_command() {
    // GIVEN
    let cases: [(u32, u32); 2] = [(41, 42), (u32::MAX, 0)];

    for (dev_seq, expected_next_seq) in cases {
        // WHEN
        let state = fake_state();
        script_completion(&state, dev_seq);
        script_completion(&state, expected_next_seq);
        let mut commands = transport(&state);
        commands
            .send(KCMD_SET_STREAMING, &[], 0)
            .await
            .expect("mismatched echo still succeeds");
        commands
            .send(KCMD_SET_STREAMING, &[], 0)
            .await
            .expect("next");

        // THEN
        assert_eq!(
            cmdseqs_of(&writes_of(&state)),
            vec![0, expected_next_seq],
            "dev_seq={dev_seq}"
        );
    }
}

#[tokio::test]
async fn send_fixed_seq_neither_advances_nor_resynchronizes() {
    // GIVEN
    let state = fake_state();
    script_completion(&state, 0);
    script_completion(&state, 99);
    script_completion(&state, 1);
    let mut commands = transport(&state);

    // WHEN
    commands
        .send(KCMD_SET_STREAMING, &[], 0)
        .await
        .expect("regular");
    commands
        .send_fixed_seq(KCMD_LED_SETTING, &[0], 0, 0)
        .await
        .expect("fixed sequence tolerates a mismatched echo");
    commands
        .send(KCMD_SET_STREAMING, &[], 0)
        .await
        .expect("regular");

    // THEN
    assert_eq!(cmdseqs_of(&writes_of(&state)), vec![0, 0, 1]);
}

#[tokio::test]
async fn reply_reads_round_up_to_packet_size_and_truncate_to_reply_len() {
    // GIVEN
    let cases: [(usize, usize, usize); 3] = [
        // (reply_len, scripted reply bytes, expected read buffer)
        (1, 16, 1024),
        (1025, 1025, 2048),
        (100, 4, 1024),
    ];

    for (reply_len, scripted_len, expected_read_len) in cases {
        // WHEN
        let state = fake_state();
        script_completion(&state, 0);
        let scripted: Vec<u8> = (0..scripted_len).map(|byte| byte as u8).collect();
        script_reply(&state, scripted.clone());
        let mut commands = transport(&state);
        let reply = commands
            .send(KCMD_SET_STREAMING, &[], reply_len)
            .await
            .expect("send with reply");

        // THEN
        let expected_len = scripted_len.min(reply_len);
        assert_eq!(
            reply,
            scripted[..expected_len].to_vec(),
            "reply_len={reply_len}"
        );
        assert_eq!(
            read_lens_of(&state),
            vec![1024, expected_read_len],
            "reply_len={reply_len}"
        );
        assert_eq!(
            u32_at(&writes_of(&state)[0], 8),
            reply_len as u32,
            "reply_len={reply_len}"
        );
    }
}

#[tokio::test]
async fn reply_timeout_and_transfer_error_fail() {
    // GIVEN
    let cases: [(FakeTransfer<ReadOutcome>, &str); 2] = [
        (FakeTransfer::Pending, "Timeout reading command reply"),
        (
            FakeTransfer::Ready(ReadOutcome {
                data: vec![0xAA; 16],
                status: Err(TransferError::Fault),
            }),
            "Failed to read command reply",
        ),
    ];

    for (reply_result, expected) in cases {
        // WHEN
        let state = fake_state();
        script_completion(&state, 0);
        state
            .lock()
            .expect("fake state lock")
            .read_results
            .push_back(reply_result);
        let mut commands = transport(&state);
        let result = commands.send(KCMD_SET_STREAMING, &[], 16).await;

        // THEN
        let error = expect_error(result, "send fails");
        assert!(
            format!("{error:#}").contains(expected),
            "expected {expected:?}: {error:#}"
        );
    }
}

#[tokio::test]
async fn endpoint_open_failure_is_fatal_and_consumes_no_sequence() {
    // GIVEN
    let state = fake_state();
    state.lock().expect("fake state lock").open_error = true;
    let mut commands = transport(&state);

    // WHEN
    let result = commands.send(KCMD_SET_STREAMING, &[], 0).await;

    // THEN
    let error = expect_error(result, "send fails");
    assert!(format!("{error:#}").contains("no endpoints"));
    assert!(writes_of(&state).is_empty());

    // AND WHEN endpoints open again
    state.lock().expect("fake state lock").open_error = false;
    script_completion(&state, 0);
    commands
        .send(KCMD_SET_STREAMING, &[], 0)
        .await
        .expect("next");

    // THEN the pre-submission failure consumed no sequence value
    assert_eq!(cmdseqs_of(&writes_of(&state)), vec![0]);
}

#[tokio::test]
async fn send_accepts_exactly_eight_params() {
    // GIVEN
    let state = fake_state();
    script_completion(&state, 0);
    let mut commands = transport(&state);
    let params = [10, 11, 12, 13, 14, 15, 16, 17];

    // WHEN
    let reply = commands.send(KCMD_SET_STREAMING, &params, 0).await;

    // THEN
    assert!(reply.is_ok());
    let expected_request = PktRequest {
        cmd: KCMD_SET_STREAMING,
        param: params,
        ..Default::default()
    }
    .to_bytes();
    assert_eq!(writes_of(&state), vec![expected_request]);
}

#[tokio::test]
async fn send_truncates_param_slots_beyond_the_params_given() {
    // GIVEN
    let state = fake_state();
    script_completion(&state, 0);
    let mut commands = transport(&state);
    let params = [START_CMD, 2];

    // WHEN
    commands
        .send(KCMD_SET_STREAMING, &params, 0)
        .await
        .expect("send");

    // THEN the wire length follows the serialized request, cut after the given params
    let expected_request = PktRequest {
        cmd: KCMD_SET_STREAMING,
        param: [START_CMD, 2, 0, 0, 0, 0, 0, 0],
        ..Default::default()
    }
    .to_bytes()[..28]
        .to_vec();
    assert_eq!(writes_of(&state), vec![expected_request]);
}
