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
    /// TurboJPEG decompression handle
    decompressor: turbojpeg::Decompressor,
    /// Bytes per pixel negotiated
    bpp: usize,
    /// Pixel format negotiated
    pixel_format: turbojpeg::PixelFormat,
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

    let stream_rc = pw::stream::StreamRc::new(
        core.clone(),
        node_name,
        properties! {
            *pw::keys::MEDIA_TYPE        => "Video",
            *pw::keys::MEDIA_CATEGORY    => "Capture",
            *pw::keys::MEDIA_ROLE        => "Camera",
            *pw::keys::NODE_NAME         => node_name,
            *pw::keys::NODE_DESCRIPTION  => "Kinect V2 Color Camera",
            "media.class"                => "Video/Source",
        },
    )
    .map_err(|e| anyhow::anyhow!("PW stream: {}", e))?;

    let decompressor = turbojpeg::Decompressor::new()
        .map_err(|e| anyhow::anyhow!("Failed to init turbojpeg: {}", e))?;

    let data = UserData {
        frame_rx,
        decompressor,
        bpp: 4,
        pixel_format: turbojpeg::PixelFormat::BGRA,
    };
    let s = stream_rc.clone();
    let _timer = mainloop.loop_().add_timer(move |_| {
        let driving = s.is_driving();
        match s.trigger_process() {
            Ok(_) => tracing::trace!("trigger_process ok, is_driving={}", driving),
            Err(e) => tracing::warn!("trigger_process failed: {} is_driving={}", e, driving),
        }
    });
    _timer.update_timer(
        Some(std::time::Duration::from_millis(1)),
        Some(std::time::Duration::from_nanos(33_333_333)),
    );

    let _listener = stream_rc
        .add_local_listener_with_user_data(data)
        .state_changed({
            move |stream, _, old, new| {
                tracing::info!(
                    "PW stream state: {:?} → {:?} (node_id={})",
                    old,
                    new,
                    stream.node_id()
                );
            }
        })
        .param_changed(|_stream, user_data, id, param| {
            let Some(param) = param else { return };
            if id != spa::param::ParamType::Format.as_raw() {
                return;
            }
            tracing::info!(
                "PW format negotiated (id={}): {:?}",
                id,
                param.as_bytes().len()
            );

            let user_data_bpp = 4;
            let user_data_pixel_format = turbojpeg::PixelFormat::BGRA;

            user_data.bpp = user_data_bpp;
            user_data.pixel_format = user_data_pixel_format;
        })
        .process(|stream, user_data| {
            // Called by PW each time a consumer wants a new buffer.
            let Some(mut buf) = stream.dequeue_buffer() else {
                tracing::trace!("PW: no free buffers");
                return;
            };

            let datas = buf.datas_mut();
            if datas.is_empty() {
                return;
            }

            let dest = &mut datas[0];

            // Pull the latest completed JPEG from the USB reader.
            let frame = match user_data.frame_rx.try_recv() {
                Ok(f) => f,
                Err(_) => {
                    // No new frame yet — deliver an empty chunk so PW can
                    // keep the graph running without underrunning.
                    let chunk = dest.chunk_mut();
                    *chunk.offset_mut() = 0;
                    *chunk.stride_mut() = 0;
                    *chunk.size_mut() = 0;
                    tracing::trace!("PW: no frame ready");
                    return;
                }
            };
            let stride = 1920 * user_data.bpp;
            let copy_len = stride * 1080;

            if let Some(slice) = dest.data() {
                if slice.len() < copy_len {
                    tracing::error!(
                        "PW buffer too small! (mapped {}, need {})",
                        slice.len(),
                        copy_len
                    );
                    let chunk = dest.chunk_mut();
                    *chunk.size_mut() = 0;
                    return;
                }
                let img = turbojpeg::Image {
                    pixels: &mut slice[..copy_len],
                    width: 1920,
                    pitch: stride,
                    height: 1080,
                    format: user_data.pixel_format,
                };
                if let Err(e) = user_data.decompressor.decompress(&frame, img) {
                    tracing::error!("JPEG decode error: {}", e);
                    let chunk = dest.chunk_mut();
                    *chunk.size_mut() = 0;
                    return;
                }
            } else {
                tracing::error!("PW buffer not mapped to memory! (slice is None)");
                let chunk = dest.chunk_mut();
                *chunk.size_mut() = 0;
                return;
            }

            let chunk = dest.chunk_mut();
            *chunk.offset_mut() = 0;
            *chunk.stride_mut() = stride as i32;
            *chunk.size_mut() = copy_len as u32;

            tracing::trace!("PW: delivered frame ({} bytes)", copy_len);
        })
        .register()
        .map_err(|e| anyhow::anyhow!("PW register: {}", e))?;

    use pw::spa::param::video::VideoFormat;
    // BGRx is commonly supported by OBS Linux capture
    let format_pod = build_format_pod(VideoFormat::BGRx)?;
    let stride = (1920 * 4) as i32;
    let size = stride * 1080;
    let buffers_pod = build_buffers_pod(size, stride, 4)?;

    let format_param =
        Pod::from_bytes(&format_pod).ok_or_else(|| anyhow::anyhow!("Invalid format pod"))?;
    let buffers_param =
        Pod::from_bytes(&buffers_pod).ok_or_else(|| anyhow::anyhow!("Invalid buffers pod"))?;
    let mut params = [format_param, buffers_param];

    stream_rc
        .connect(
            spa::utils::Direction::Output,
            None,
            pw::stream::StreamFlags::MAP_BUFFERS
                | pw::stream::StreamFlags::AUTOCONNECT
                | pw::stream::StreamFlags::DRIVER
                | pw::stream::StreamFlags::RT_PROCESS,
            &mut params,
        )
        .map_err(|e| anyhow::anyhow!("PW stream connect: {}", e))?;

    tracing::info!("PipeWire color stream '{}' running", node_name);
    mainloop.run();
    Ok(())
}

fn build_format_pod(format: pw::spa::param::video::VideoFormat) -> anyhow::Result<Vec<u8>> {
    use pw::spa::param::format::FormatProperties as FP;
    use pw::spa::param::format::{MediaSubtype, MediaType};
    use pw::spa::pod::{Value, object, property, serialize::PodSerializer};
    use pw::spa::utils::{Fraction, Rectangle, SpaTypes};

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
                width: 1920,
                height: 1080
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
    use pw::spa::pod::{Value, object, property, serialize::PodSerializer};
    use pw::spa::utils::SpaTypes;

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
