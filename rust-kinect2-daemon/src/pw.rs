/// PipeWire video source for the Kinect V2 color stream.
///
/// Runs the PipeWire main loop in a dedicated OS thread to avoid blocking the
/// tokio runtime. JPEG frames are delivered from the tokio side via a bounded
/// `std::sync::mpsc::sync_channel` and consumed inside the PW `process`
/// callback.
///
/// Only the Color (JPEG) stream is implemented here. Depth requires isochronous
/// USB which is pending `nusb` stable support.
use std::sync::mpsc;

use pipewire as pw;
use pw::{properties::properties, spa};
use spa::pod::Pod;

/// Maximum number of assembled JPEG frames buffered between the USB reader and
/// the PipeWire thread. Older frames are dropped when the queue is full.
const FRAME_QUEUE_DEPTH: usize = 4;

/// Color camera node — a PipeWire video source that pushes JPEG frames.
pub struct ColorSource {
    /// Sender used by the async USB reader to deliver completed JPEG frames.
    pub frame_tx: mpsc::SyncSender<Vec<u8>>,
    /// PipeWire thread handle — kept alive for the lifetime of the source.
    _thread: std::thread::JoinHandle<()>,
}

impl ColorSource {
    /// Spawn the PipeWire mainloop thread and create a `video/x-jpeg` Output
    /// stream named `node_name`.
    ///
    /// Returns the running `ColorSource`. The caller should then feed JPEG
    /// frames into `frame_tx`.
    pub fn start(node_name: &str) -> anyhow::Result<Self> {
        let (frame_tx, frame_rx) = mpsc::sync_channel::<Vec<u8>>(FRAME_QUEUE_DEPTH);
        let name = node_name.to_owned();

        let thread = std::thread::Builder::new()
            .name("pw-color".to_owned())
            .spawn(move || {
                if let Err(e) = run_pw_thread(&name, frame_rx) {
                    tracing::error!("PipeWire color thread exited with error: {}", e);
                }
            })
            .map_err(|e| anyhow::anyhow!("Failed to spawn PipeWire thread: {}", e))?;

        Ok(Self {
            frame_tx,
            _thread: thread,
        })
    }
}

// ── PipeWire thread ────────────────────────────────────────────────────────────

struct UserData {
    /// Receive end of the JPEG frame queue.
    frame_rx: mpsc::Receiver<Vec<u8>>,
}

fn run_pw_thread(node_name: &str, frame_rx: mpsc::Receiver<Vec<u8>>) -> anyhow::Result<()> {
    pw::init();
    let mainloop = pw::main_loop::MainLoopRc::new(None)
        .map_err(|e| anyhow::anyhow!("PW mainloop: {}", e))?;
    let context = pw::context::ContextRc::new(&mainloop, None)
        .map_err(|e| anyhow::anyhow!("PW context: {}", e))?;
    let core = context
        .connect_rc(None)
        .map_err(|e| anyhow::anyhow!("PW connect: {}", e))?;

    let stream = pw::stream::StreamBox::new(
        &core,
        node_name,
        properties! {
            *pw::keys::MEDIA_TYPE        => "Video",
            *pw::keys::MEDIA_CATEGORY    => "Capture",
            *pw::keys::MEDIA_ROLE        => "Camera",
            *pw::keys::NODE_NAME         => node_name,
            *pw::keys::NODE_DESCRIPTION  => "Kinect V2 Color Camera",
            // OBS and other PW clients discover camera sources via Video/Source.
            "media.class"                => "Video/Source",
        },
    )
    .map_err(|e| anyhow::anyhow!("PW stream: {}", e))?;

    let data = UserData { frame_rx };

    let _listener = stream
        .add_local_listener_with_user_data(data)
        .state_changed(|_, _, old, new| {
            tracing::info!("PW stream state: {:?} → {:?}", old, new);
        })
        .param_changed(|_, _user_data, id, param| {
            let Some(param) = param else { return };
            if id != spa::param::ParamType::Format.as_raw() {
                return;
            }
            tracing::info!(
                "PW format negotiated (id={}): {:?}",
                id,
                param.as_bytes().len()
            );
        })
        .process(|stream, user_data| {
            // Called by PW each time a consumer wants a new buffer.
            let Some(mut buf) = stream.dequeue_buffer() else {
                tracing::debug!("PW: no free buffers");
                return;
            };

            let datas = buf.datas_mut();
            if datas.is_empty() {
                return;
            }

            // Pull the latest completed JPEG from the USB reader.
            let frame = match user_data.frame_rx.try_recv() {
                Ok(f) => f,
                Err(_) => {
                    // No new frame yet — deliver an empty chunk so PW can
                    // keep the graph running without underrunning.
                    tracing::trace!("PW: no frame ready");
                    return;
                }
            };

            let dest = &mut datas[0];
            let max = dest.as_raw().maxsize as usize;
            let copy_len = frame.len().min(max);

            if let Some(slice) = dest.data() {
                slice[..copy_len].copy_from_slice(&frame[..copy_len]);
            }
            let chunk = dest.chunk_mut();
            *chunk.offset_mut() = 0;
            *chunk.stride_mut() = 0; // JPEG is not strided
            *chunk.size_mut() = copy_len as u32;

            tracing::debug!("PW: delivered JPEG frame {} bytes", copy_len);
        })
        .register()
        .map_err(|e| anyhow::anyhow!("PW register: {}", e))?;

    // Advertise EnumFormat: video/x-jpeg, 1920×1080, variable framerate.
    // PipeWire clients negotiate a concrete format from this enum.
    let format_pod = build_jpeg_format_pod()?;
    let mut params = [Pod::from_bytes(&format_pod)
        .ok_or_else(|| anyhow::anyhow!("Invalid format pod"))?];

    stream
        .connect(
            spa::utils::Direction::Output,
            None,
            // ALLOC_BUFFERS: PipeWire allocates the SHM buffers; our process
            // callback writes JPEG data directly into the mapped memory.
            pw::stream::StreamFlags::ALLOC_BUFFERS,
            &mut params,
        )
        .map_err(|e| anyhow::anyhow!("PW stream connect: {}", e))?;

    tracing::info!("PipeWire color stream '{}' running", node_name);
    mainloop.run();
    Ok(())
}

/// Build a serialized SPA EnumFormat Pod advertising MJPEG at 1920×1080 @ 30fps.
///
/// Uses fixed scalar values (no Choice/Range wrappers) so that OBS and other
/// clients can successfully negotiate the format without entering an "unknown"
/// state.
fn build_jpeg_format_pod() -> anyhow::Result<Vec<u8>> {
    use pw::spa::pod::{object, property, serialize::PodSerializer, Value};
    use pw::spa::param::format::FormatProperties as FP;
    use pw::spa::param::format::{MediaSubtype, MediaType};
    use pw::spa::utils::{Fraction, Rectangle, SpaTypes};

    // Fixed format — single option, no Choice wrapper.
    // This is what a standard MJPEG V4L2 device advertises.
    let obj = object!(
        SpaTypes::ObjectParamFormat,
        pw::spa::param::ParamType::EnumFormat,
        property!(FP::MediaType,    Id, MediaType::Video),
        property!(FP::MediaSubtype, Id, MediaSubtype::Mjpg),
        // Fixed 1920×1080 — the Kinect V2 color camera native resolution.
        property!(FP::VideoSize, Rectangle, Rectangle { width: 1920, height: 1080 }),
        // Fixed 30 fps.
        property!(FP::VideoFramerate, Fraction, Fraction { num: 30, denom: 1 }),
    );

    let bytes = PodSerializer::serialize(
        std::io::Cursor::new(Vec::new()),
        &Value::Object(obj),
    )
    .map_err(|e| anyhow::anyhow!("Pod serialize: {}", e))?
    .0
    .into_inner();

    Ok(bytes)
}
