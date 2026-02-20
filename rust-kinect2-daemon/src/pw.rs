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
            "media.class"                => "Video/Source",
            "device.api"                 => "v4l2",
            "node.driver"                => "true",
            "object.path"                => "v4l2:/dev/video_kinect",
        },
    )
    .map_err(|e| anyhow::anyhow!("PW stream: {}", e))?;

    let decompressor = turbojpeg::Decompressor::new()
        .map_err(|e| anyhow::anyhow!("Failed to init turbojpeg: {}", e))?;

    let data = UserData { frame_rx, decompressor };

    let _listener = stream
        .add_local_listener_with_user_data(data)
        .state_changed(|_, _, old, new| {
            tracing::info!("PW stream state: {:?} → {:?}", old, new);
        })
        .param_changed(|stream, _user_data, id, param| {
            let Some(param) = param else { return };
            if id != spa::param::ParamType::Format.as_raw() {
                return;
            }
            tracing::info!(
                "PW format negotiated (id={}): {:?}",
                id,
                param.as_bytes().len()
            );

            // Calculate buffer sizes for uncompressed RGB (1920x1080)
            let bpp = 3; // RGB is 3 bytes per pixel
            let stride = 1920 * bpp;
            let size = stride * 1080;

            let buffers_pod_bytes = match build_buffers_pod(size, stride, 4) {
                Ok(b) => b,
                Err(e) => {
                    tracing::error!("Failed to build buffers pod: {}", e);
                    return;
                }
            };

            let pod = match pw::spa::pod::Pod::from_bytes(&buffers_pod_bytes) {
                Some(p) => p,
                None => {
                    tracing::error!("Failed to parse buffers pod");
                    return;
                }
            };

            let mut params = [pod];
            if let Err(e) = stream.update_params(&mut params[..]) {
                tracing::error!("Failed to update PW buffers params: {}", e);
            }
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

            let stride = 1920 * 3;
            let copy_len = stride * 1080;

            if max < copy_len {
                tracing::error!("PW buffer too small! (max {}, need {})", max, copy_len);
                return;
            }

            if let Some(slice) = dest.data() {
                let img = turbojpeg::Image {
                    pixels: &mut slice[..copy_len],
                    width: 1920,
                    pitch: stride,
                    height: 1080,
                    format: turbojpeg::PixelFormat::RGB,
                };
                if let Err(e) = user_data.decompressor.decompress(&frame, img) {
                    tracing::error!("JPEG decode error: {}", e);
                    return;
                }
            }

            let chunk = dest.chunk_mut();
            *chunk.offset_mut() = 0;
            *chunk.stride_mut() = stride as i32;
            *chunk.size_mut() = copy_len as u32;

            tracing::trace!("PW: delivered frame ({} bytes)", copy_len);
        })
        .register()
        .map_err(|e| anyhow::anyhow!("PW register: {}", e))?;

    let format_pod = build_format_pod()?;
    let mut params = [Pod::from_bytes(&format_pod)
        .ok_or_else(|| anyhow::anyhow!("Invalid format pod"))?];

    stream
        .connect(
            spa::utils::Direction::Output,
            None,
            pw::stream::StreamFlags::ALLOC_BUFFERS | pw::stream::StreamFlags::DRIVER,
            &mut params,
        )
        .map_err(|e| anyhow::anyhow!("PW stream connect: {}", e))?;

    tracing::info!("PipeWire color stream '{}' running", node_name);
    mainloop.run();
    Ok(())
}

fn build_format_pod() -> anyhow::Result<Vec<u8>> {
    use pw::spa::pod::{object, property, serialize::PodSerializer, Value};
    use pw::spa::param::format::FormatProperties as FP;
    use pw::spa::param::format::{MediaSubtype, MediaType};
    use pw::spa::param::video::VideoFormat;
    use pw::spa::utils::{Fraction, Rectangle, SpaTypes};

    let obj = object!(
        SpaTypes::ObjectParamFormat,
        pw::spa::param::ParamType::EnumFormat,
        property!(FP::MediaType,    Id, MediaType::Video),
        property!(FP::MediaSubtype, Id, MediaSubtype::Raw),
        property!(FP::VideoFormat,
            Choice,
            Enum,
            Id,
            VideoFormat::YUY2,
            VideoFormat::YUY2,
            VideoFormat::RGB,
            VideoFormat::RGBA,
            VideoFormat::I420
        ),
        // Frame size choice enum
        property!(FP::VideoSize,
            Choice,
            Enum,
            Rectangle,
            Rectangle { width: 1920, height: 1080 },
            Rectangle { width: 1920, height: 1080 },
            Rectangle { width: 1280, height: 720 },
            Rectangle { width: 640, height: 480 }
        ),
        // Framerate choice enum
        property!(FP::VideoFramerate,
            Choice,
            Enum,
            Fraction,
            Fraction { num: 30, denom: 1 },
            Fraction { num: 30, denom: 1 }
        ),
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

fn build_buffers_pod(size: i32, stride: i32, buffers: i32) -> anyhow::Result<Vec<u8>> {
    use pw::spa::pod::{object, property, serialize::PodSerializer, Value};
    use pw::spa::utils::SpaTypes;

    struct BufProp(u32);
    impl BufProp {
        fn as_raw(&self) -> u32 {
            self.0
        }
    }

    let obj = object!(
        SpaTypes::ObjectParamBuffers,
        pw::spa::param::ParamType::Buffers,
        // SPA_PARAM_BUFFERS_buffers = 1
        property!(BufProp(1), Int, buffers),
        // SPA_PARAM_BUFFERS_size = 3
        property!(BufProp(3), Int, size),
        // SPA_PARAM_BUFFERS_stride = 4
        property!(BufProp(4), Int, stride)
    );

    let bytes = PodSerializer::serialize(
        std::io::Cursor::new(Vec::new()),
        &Value::Object(obj),
    )
    .map_err(|e| anyhow::anyhow!("Buffers pod serialize: {}", e))?
    .0
    .into_inner();

    Ok(bytes)
}
