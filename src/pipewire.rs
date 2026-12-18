//! PipeWire video source for the Kinect V2 color stream.
//!
//! Runs the PipeWire main loop in a dedicated OS thread to avoid blocking the
//! tokio runtime. JPEG frames are delivered from the tokio side via the
//! bounded frame-delivery handoff and the newest queued frame is consumed
//! inside the PW `process` callback.
//!
//! Only the Color (JPEG) stream is implemented here. Depth requires isochronous
//! USB which is pending `nusb` stable support.
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use crate::frame_delivery::{self, FrameReceiver, FrameSender};
use pipewire as pw;
use pw::spa::param::format::FormatProperties as FP;
use pw::spa::param::format::{MediaSubtype, MediaType};
use pw::spa::pod::{Value, object, property, serialize::PodSerializer};
use pw::spa::utils::{Fraction, Rectangle, SpaTypes};
use pw::{properties::properties, spa};
use spa::pod::Pod;
use zune_core::colorspace::ColorSpace;
use zune_core::options::DecoderOptions;

mod presentation;

use presentation::{
    FRAME_HEIGHT, FRAME_SIZE_BYTES, FRAME_STRIDE_BYTES, FRAME_WIDTH, FramePresenter,
};

/// Color camera node — a PipeWire raw `BGRx` video source presenting decoded
/// JPEG frames.
pub struct ColorSource {
    /// Sender delivering completed JPEG frames to the PipeWire thread.
    frame_sender: FrameSender,
    /// PipeWire thread handle — kept alive for the lifetime of the source.
    _thread: std::thread::JoinHandle<()>,
    /// Whether any PipeWire client is actively streaming.
    active_clients: Arc<AtomicBool>,
}

impl ColorSource {
    /// Spawn the PipeWire mainloop thread and create a raw `BGRx` Output
    /// stream named `node_name`.
    ///
    /// Returns the running `ColorSource`, ready to publish frames through
    /// the `FrameProvider` interface.
    pub fn start(node_name: &str) -> anyhow::Result<Self> {
        let (frame_sender, frame_receiver) = frame_delivery::channel();
        let name = node_name.to_owned();
        let active_clients = Arc::new(AtomicBool::new(false));
        let active_clients_thread = Arc::clone(&active_clients);

        let thread = std::thread::Builder::new()
            .name("pw-color".to_owned())
            .spawn(move || {
                if let Err(e) = run_pw_thread(&name, frame_receiver, active_clients_thread) {
                    tracing::error!("PipeWire color thread exited with error: {}", e);
                }
            })
            .map_err(|e| anyhow::anyhow!("Failed to spawn PipeWire thread: {}", e))?;

        Ok(Self {
            frame_sender,
            _thread: thread,
            active_clients,
        })
    }
}

impl crate::session::FrameProvider for ColorSource {
    fn has_active_clients(&self) -> bool {
        self.active_clients.load(Ordering::Acquire)
    }

    fn clear_frame_buffer(&self) {
        self.frame_sender.clear(Instant::now());
    }

    fn publish_frame(&self, jpeg: Vec<u8>) {
        self.frame_sender.push(jpeg);
    }
}

// -- PipeWire thread --

fn run_pw_thread(
    node_name: &str,
    frame_receiver: FrameReceiver,
    active_clients: Arc<AtomicBool>,
) -> anyhow::Result<()> {
    pw::init();
    let mainloop = pw::main_loop::MainLoopRc::new(None)
        .map_err(|e| anyhow::anyhow!("PW mainloop: {}", e))?;
    let context = pw::context::ContextRc::new(&mainloop, None)
        .map_err(|e| anyhow::anyhow!("PW context: {}", e))?;
    let core = context
        .connect_rc(None)
        .map_err(|e| anyhow::anyhow!("PW connect: {}", e))?;

    let stream_rc = pw::stream::StreamRc::new(
        core,
        node_name,
        properties! {
            *pw::keys::MEDIA_TYPE        => "Video",
            *pw::keys::MEDIA_CATEGORY    => "Capture",
            *pw::keys::MEDIA_ROLE        => "Camera",
            *pw::keys::NODE_NAME         => node_name,
            *pw::keys::NODE_DESCRIPTION  => "Kinect 2 Color Camera via Kinewire",
            "media.class"                => "Video/Source",
        },
    )
    .map_err(|e| anyhow::anyhow!("PW stream: {}", e))?;

    let decode_options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::BGRA);

    let presenter = FramePresenter::new(frame_receiver, decode_options);

    // Client activity requires both a streaming stream state and a
    // negotiated format. In graph-driven mode the stream state stays
    // Streaming after the last consumer disconnects, while PipeWire
    // removes the Format param; format presence tracks consumers.
    let is_streaming = Arc::new(AtomicBool::new(false));
    let has_format = Arc::new(AtomicBool::new(false));

    let _listener = stream_rc
        .add_local_listener_with_user_data(presenter)
        .state_changed({
            let active_clients_ = Arc::clone(&active_clients);
            let is_streaming_ = Arc::clone(&is_streaming);
            let has_format_ = Arc::clone(&has_format);
            move |stream, _, old, new| {
                tracing::info!(
                    "PW stream state: {:?} → {:?} (node_id={})",
                    old,
                    new,
                    stream.node_id()
                );

                is_streaming_
                    .store(new == pw::stream::StreamState::Streaming, Ordering::Release);
                update_client_activity(&active_clients_, &is_streaming_, &has_format_);
            }
        })
        .param_changed({
            let active_clients_ = Arc::clone(&active_clients);
            let is_streaming_ = Arc::clone(&is_streaming);
            let has_format_ = Arc::clone(&has_format);
            move |_stream, _user_data, id, param| {
                if id != spa::param::ParamType::Format.as_raw() {
                    return;
                }
                let negotiated_len = param
                    .filter(|param| !param.as_bytes().is_empty())
                    .map(|param| param.as_bytes().len());
                match negotiated_len {
                    Some(len) => tracing::info!("PW format negotiated (id={id}): {len}"),
                    None => tracing::info!("PW format removed (id={id})"),
                }
                has_format_.store(negotiated_len.is_some(), Ordering::Release);
                update_client_activity(&active_clients_, &is_streaming_, &has_format_);
            }
        })
        .process(|stream, presenter| {
            process_video_frame(stream, presenter);
        })
        .register()
        .map_err(|e| anyhow::anyhow!("PW register: {}", e))?;

    use pw::spa::param::video::VideoFormat;
    // BGRx is commonly supported by OBS Linux capture
    let format_pod = build_format_pod(VideoFormat::BGRx)?;
    let buffers_pod = build_buffers_pod(FRAME_SIZE_BYTES as i32, FRAME_STRIDE_BYTES as i32, 4)?;

    let format_param =
        Pod::from_bytes(&format_pod).ok_or_else(|| anyhow::anyhow!("Invalid format pod"))?;
    let buffers_param =
        Pod::from_bytes(&buffers_pod).ok_or_else(|| anyhow::anyhow!("Invalid buffers pod"))?;
    let mut params = [format_param, buffers_param];

    // No DRIVER flag or manual process timer: the PipeWire graph drives
    // this stream. Manually triggering process froze buffer timestamps, so
    // GStreamer consumers received every frame at one instant and their
    // synchronized sinks dropped all frames after the first.
    stream_rc
        .connect(
            spa::utils::Direction::Output,
            None,
            pw::stream::StreamFlags::MAP_BUFFERS
                | pw::stream::StreamFlags::AUTOCONNECT
                | pw::stream::StreamFlags::RT_PROCESS,
            &mut params,
        )
        .map_err(|e| anyhow::anyhow!("PW stream connect: {}", e))?;

    tracing::info!("PipeWire color stream '{}' running", node_name);
    mainloop.run();
    Ok(())
}

fn update_client_activity(
    active_clients: &AtomicBool,
    is_streaming: &AtomicBool,
    has_format: &AtomicBool,
) {
    let now_active = is_streaming.load(Ordering::Acquire) && has_format.load(Ordering::Acquire);
    let was_active = active_clients.swap(now_active, Ordering::AcqRel);
    if now_active && !was_active {
        tracing::info!("PipeWire client activity: active");
    } else if !now_active && was_active {
        tracing::info!("PipeWire client activity: inactive");
    }
}

fn process_video_frame(stream: &pw::stream::Stream, presenter: &mut FramePresenter) {
    let now = Instant::now();

    let Some(mut buf) = stream.dequeue_buffer() else {
        tracing::trace!("PW: no free buffers");
        return;
    };

    let datas = buf.datas_mut();
    if datas.is_empty() {
        return;
    }

    let dest = &mut datas[0];
    let metadata = presenter.present_at(dest.data(), now);

    let chunk = dest.chunk_mut();
    if let Some(offset) = metadata.offset {
        *chunk.offset_mut() = offset;
    }
    if let Some(stride) = metadata.stride {
        *chunk.stride_mut() = stride;
    }
    *chunk.size_mut() = metadata.size;
}

fn build_format_pod(format: pw::spa::param::video::VideoFormat) -> anyhow::Result<Vec<u8>> {
    let obj = object!(
        SpaTypes::ObjectParamFormat,
        pw::spa::param::ParamType::EnumFormat,
        property!(FP::MediaType, Id, MediaType::Video),
        property!(FP::MediaSubtype, Id, MediaSubtype::Raw),
        // Try multiple standard formats to negotiate cleanly with OBS and apps
        property!(FP::VideoFormat, Id, format),
        property!(
            FP::VideoSize,
            Rectangle,
            Rectangle {
                width: FRAME_WIDTH,
                height: FRAME_HEIGHT
            }
        ),
        property!(FP::VideoFramerate, Fraction, Fraction { num: 30, denom: 1 })
    );

    let bytes = PodSerializer::serialize(std::io::Cursor::new(Vec::new()), &Value::Object(obj))
        .map_err(|e| anyhow::anyhow!("Pod serialize: {}", e))?
        .0
        .into_inner();

    Ok(bytes)
}

fn build_buffers_pod(size: i32, stride: i32, buffers: i32) -> anyhow::Result<Vec<u8>> {
    struct BufProp(u32);
    impl BufProp {
        fn as_raw(&self) -> u32 {
            self.0
        }
    }

    // spa_data_type bitset: MemPtr=1, MemFd=2
    let data_types = ((1u32 << 1) | (1u32 << 2)) as i32;

    let obj = object!(
        SpaTypes::ObjectParamBuffers,
        pw::spa::param::ParamType::Buffers,
        // SPA_PARAM_BUFFERS_* ids: buffers=1, blocks=2, size=3, stride=4, dataType=5
        property!(BufProp(1), Int, buffers),
        property!(BufProp(2), Int, 1),
        property!(BufProp(3), Int, size),
        property!(BufProp(4), Int, stride),
        property!(BufProp(5), Int, data_types)
    );

    let bytes = PodSerializer::serialize(std::io::Cursor::new(Vec::new()), &Value::Object(obj))
        .map_err(|e| anyhow::anyhow!("Buffers pod serialize: {}", e))?
        .0
        .into_inner();

    Ok(bytes)
}
