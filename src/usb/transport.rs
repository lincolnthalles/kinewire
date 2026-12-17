//! USB command transport for the Kinect control endpoints.
//!
//! [`CommandTransport`] owns command sequence state and the exchange
//! protocol: OUT submission with the expected Linux usbfs timeout
//! tolerated, completion validation, sequence resynchronization, and
//! reply rounding. Callers only send a command with parameters and an
//! optional reply length; endpoint details and sequence state stay
//! hidden behind that interface.
//!
//! Endpoints are opened per exchange through [`CommandIoFactory`].
//! Dropping the endpoint pair cancels any transfer still pending after
//! a timeout, exactly as dropping the endpoints of a failed exchange
//! did before this module existed.

use crate::protocol::{PktRequest, RESPONSE_MAGIC};
use anyhow::{Context, Result};
use nusb::transfer::{Buffer, Bulk, In, Out, TransferError};
use std::future::Future;
use std::time::Duration;

// Control command bulk endpoints on interface 0.
const COMMAND_OUT_ENDPOINT: u8 = 0x02;
const COMMAND_IN_ENDPOINT: u8 = 0x81;

// SuperSpeed wMaxPacketSize on the command IN endpoint. IN transfers
// must request a multiple of this size; smaller requests fail.
const COMMAND_PACKET_SIZE: usize = 1024;

/// How long a command exchange waits for OUT and IN transfers.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TransferTimeouts {
    pub out: Duration,
    pub in_: Duration,
}

impl Default for TransferTimeouts {
    fn default() -> Self {
        Self {
            // 100 ms is enough to receive a normal ACK; on usbfs the
            // OUT transfer times out even though the device executed
            // the command, so the timeout is tolerated.
            out: Duration::from_millis(100),
            in_: Duration::from_millis(5000),
        }
    }
}

/// Outcome of one IN bulk transfer: the received bytes and the
/// transfer status, mirroring the nusb completion. Implementations
/// must preserve whatever bytes were received even when the status
/// is an error, so failed transfers stay diagnosable in the logs.
pub(crate) struct ReadOutcome {
    pub(crate) data: Vec<u8>,
    pub(crate) status: Result<(), TransferError>,
}

/// Raw bulk transfers for exactly one command exchange.
///
/// The production implementation wraps the nusb OUT and IN endpoints;
/// tests use a fake that scripts transfer results. Implementations
/// must cancel pending transfers when dropped, as nusb endpoints do.
pub(crate) trait CommandIo: Send {
    fn write(
        &mut self,
        request: Vec<u8>,
    ) -> impl Future<Output = Result<(), TransferError>> + Send;
    fn read(&mut self, buffer_len: usize) -> impl Future<Output = ReadOutcome> + Send;
}

/// Opens the OUT/IN pair for exactly one exchange.
///
/// The production factory acquires the nusb endpoints from the color
/// interface; tests use a fake factory. Failure to open endpoints is
/// fatal to the exchange.
pub(crate) trait CommandIoFactory: Send {
    type Io: CommandIo;

    fn open(&self) -> Result<Self::Io>;
}

/// Sends Kinect commands over bulk endpoints `0x02`/`0x81`.
///
/// Owns the command sequence counter for one device connection.
/// Regular commands consume one sequence value each once the
/// exchange is submitted; failures before submission (over-wide
/// param lists, endpoint open failure) consume none. A
/// fixed-sequence command uses the given value without advancing
/// the counter or resynchronizing on mismatch.
pub(crate) struct CommandTransport<F: CommandIoFactory> {
    factory: F,
    cmdseq: u32,
    timeouts: TransferTimeouts,
}

impl<F: CommandIoFactory> CommandTransport<F> {
    pub(crate) fn new(factory: F) -> Self {
        Self {
            factory,
            cmdseq: 0,
            timeouts: TransferTimeouts::default(),
        }
    }

    #[cfg(test)]
    pub(crate) fn with_timeouts(factory: F, timeouts: TransferTimeouts) -> Self {
        Self {
            factory,
            cmdseq: 0,
            timeouts,
        }
    }

    /// Send a command. Fails without consuming a sequence value when
    /// more params are given than the eight request slots hold.
    pub(crate) async fn send(
        &mut self,
        cmd: u32,
        params: &[u32],
        reply_len: usize,
    ) -> Result<Vec<u8>> {
        self.exchange(cmd, params, reply_len, None).await
    }

    /// Send a command with a fixed sequence value, for command
    /// families where the device requires a specific sequence.
    pub(crate) async fn send_fixed_seq(
        &mut self,
        cmd: u32,
        params: &[u32],
        reply_len: usize,
        seq: u32,
    ) -> Result<Vec<u8>> {
        self.exchange(cmd, params, reply_len, Some(seq)).await
    }

    async fn exchange(
        &mut self,
        cmd: u32,
        params: &[u32],
        reply_len: usize,
        fixed_seq: Option<u32>,
    ) -> Result<Vec<u8>> {
        let mut req = PktRequest {
            cmd,
            ..Default::default()
        };
        if params.len() > req.param.len() {
            anyhow::bail!(
                "too many command params: {} given, at most {} fit the request packet",
                params.len(),
                req.param.len()
            );
        }
        let sent_seq = fixed_seq.unwrap_or(self.cmdseq);
        req.cmdseq = sent_seq;
        req.reply_len = reply_len as u32;
        for (slot, &param) in req.param.iter_mut().zip(params.iter()) {
            *slot = param;
        }

        // The serialized bytes are the source of truth for the request
        // length: trailing param slots beyond the params given are cut.
        let serialized = req.to_bytes();
        let len = serialized.len() - (req.param.len() - params.len()) * 4;
        let req_bytes = serialized[..len].to_vec();

        tracing::debug!(
            "[OUT 0x02] seq={} cmd={:#x} len={} bytes={:02x?}",
            req.cmdseq,
            req.cmd,
            req_bytes.len(),
            req_bytes
        );

        let mut io = self.factory.open()?;

        // Consume the sequence value only now that the exchange is
        // submitted: an endpoint open failure never reached the wire,
        // so burning a value here would drift the counter against the
        // device echo until a spurious resync.
        if fixed_seq.is_none() {
            self.cmdseq = self.cmdseq.wrapping_add(1);
        }
        let out_status = tokio::time::timeout(self.timeouts.out, io.write(req_bytes)).await;
        match &out_status {
            Ok(status) => tracing::debug!("[OUT 0x02] ack status={status:?}"),
            Err(_) => tracing::debug!("[OUT 0x02] timeout (expected on usbfs) — continuing"),
        }

        // Completion packet — arrives BEFORE any reply data.
        let comp_res = tokio::time::timeout(self.timeouts.in_, io.read(COMMAND_PACKET_SIZE))
            .await
            .context("Timeout reading command completion")?;
        let ReadOutcome {
            data: comp_data,
            status: comp_status,
        } = comp_res;
        tracing::debug!(
            "[IN 0x81] completion status={comp_status:?} len={} data={comp_data:02x?}",
            comp_data.len()
        );
        let comp_data = match comp_status {
            Ok(()) => comp_data,
            Err(status) => return Err(status).context("Failed to read command completion"),
        };

        if comp_data.len() >= 8 {
            let magic = u32::from_le_bytes(comp_data[0..4].try_into().unwrap());
            let dev_seq = u32::from_le_bytes(comp_data[4..8].try_into().unwrap());
            if magic != RESPONSE_MAGIC {
                anyhow::bail!("Bad completion magic: {magic:#010x}");
            }
            if fixed_seq.is_none() && dev_seq != sent_seq {
                // The device echoes back the cmdseq sent in the request. If the device
                // has residual state across reconnects, the echoed value may differ from
                // what we expect. We re-sync our counter and warn rather than hard-fail.
                tracing::warn!(
                    "cmdseq mismatch: device echoed {} but expected {}; re-syncing",
                    dev_seq,
                    sent_seq
                );
                self.cmdseq = dev_seq.wrapping_add(1);
            }
            tracing::debug!("[SUCCESS] cmd={:#x} seq={}", cmd, dev_seq);
        } else {
            anyhow::bail!("Completion packet too short: {} bytes", comp_data.len());
        }

        let mut reply = Vec::new();
        if reply_len > 0 {
            // Submitting a buffer smaller than the packet size produces
            // InvalidArgument. Round up and slice afterwards.
            let buf_size = reply_len.div_ceil(COMMAND_PACKET_SIZE) * COMMAND_PACKET_SIZE;
            let res_in = tokio::time::timeout(self.timeouts.in_, io.read(buf_size))
                .await
                .context("Timeout reading command reply")?;
            let ReadOutcome { data, status } = res_in;
            tracing::debug!("[IN 0x81] reply status={status:?} len={}", data.len());
            let data = match status {
                Ok(()) => data,
                Err(status) => {
                    tracing::debug!("[IN 0x81] reply data={data:02x?}");
                    return Err(status).context("Failed to read command reply");
                }
            };
            let actual = data.len().min(reply_len);
            reply = data[..actual].to_vec();
        }

        Ok(reply)
    }
}

/// Factory that opens the nusb command endpoints from the color interface.
pub(crate) struct NusbCommandIoFactory {
    interface: nusb::Interface,
}

impl NusbCommandIoFactory {
    pub(crate) fn new(interface: nusb::Interface) -> Self {
        Self { interface }
    }
}

impl CommandIoFactory for NusbCommandIoFactory {
    type Io = NusbCommandIo;

    fn open(&self) -> Result<NusbCommandIo> {
        let out = self
            .interface
            .endpoint::<Bulk, Out>(COMMAND_OUT_ENDPOINT)
            .context("Failed to get OUT ep 0x02")?;
        let in_endpoint = self
            .interface
            .endpoint::<Bulk, In>(COMMAND_IN_ENDPOINT)
            .context("Failed to get IN ep 0x81")?;
        Ok(NusbCommandIo { out, in_endpoint })
    }
}

/// Nusb bulk endpoints for one command exchange.
pub(crate) struct NusbCommandIo {
    out: nusb::Endpoint<Bulk, Out>,
    in_endpoint: nusb::Endpoint<Bulk, In>,
}

impl CommandIo for NusbCommandIo {
    async fn write(&mut self, request: Vec<u8>) -> std::result::Result<(), TransferError> {
        self.out.submit(request.into());
        self.out.next_complete().await.status
    }

    async fn read(&mut self, buffer_len: usize) -> ReadOutcome {
        self.in_endpoint.submit(Buffer::new(buffer_len));
        let completion = self.in_endpoint.next_complete().await;
        ReadOutcome {
            data: completion.buffer[..].to_vec(),
            status: completion.status,
        }
    }
}

#[cfg(test)]
mod tests;
