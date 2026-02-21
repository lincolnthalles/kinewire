//! PipeWire video source for the Kinect V2 color stream.
//!
//! Runs the PipeWire main loop in a dedicated OS thread to avoid blocking the
//! tokio runtime. JPEG frames are delivered from the tokio side via a bounded
//! `std::sync::mpsc::sync_channel` and consumed inside the PW `process`
//! callback.
//!
//! Only the Color (JPEG) stream is implemented here. Depth requires isochronous
//! USB which is pending `nusb` stable support.
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;

use pipewire as pw;
use pw::{properties::properties, spa};
use spa::pod::Pod;

use zune_core::colorspace::ColorSpace;
use zune_core::options::DecoderOptions;
use zune_jpeg::JpegDecoder;

/// Maximum number of assembled JPEG frames buffered between the USB reader and
/// the PipeWire thread. Older frames are dropped when the queue is full.
const FRAME_QUEUE_DEPTH: usize = 4;

/// Color camera node — a PipeWire video source that pushes JPEG frames.
pub struct ColorSource {
    /// Sender used by the async USB reader to deliver completed JPEG frames.
    pub frame_tx: mpsc::SyncSender<Vec<u8>>,
    /// PipeWire thread handle — kept alive for the lifetime of the source.
    _thread: std::thread::JoinHandle<()>,
    /// Whether any PipeWire client is actively streaming.
    active_clients: Arc<AtomicBool>,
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
        let active_clients = Arc::new(AtomicBool::new(false));
        let active_clients_thread = Arc::clone(&active_clients);

        let thread = std::thread::Builder::new()
            .name("pw-color".to_owned())
            .spawn(move || {
                if let Err(e) = run_pw_thread(&name, frame_rx, active_clients_thread) {
                    tracing::error!("PipeWire color thread exited with error: {}", e);
                }
            })
            .map_err(|e| anyhow::anyhow!("Failed to spawn PipeWire thread: {}", e))?;

        Ok(Self {
            frame_tx,
            _thread: thread,
            active_clients,
        })
    }

    pub fn has_active_clients(&self) -> bool {
        self.active_clients.load(Ordering::SeqCst)
    }
}

// ── PipeWire thread ────────────────────────────────────────────────────────────

struct UserData {
    /// Receive end of the JPEG frame queue.
    frame_rx: mpsc::Receiver<Vec<u8>>,
    /// Bytes per pixel negotiated
    bpp: usize,
    /// Decoder options for zune_jpeg
    decode_options: DecoderOptions,
    /// Last successfully decoded frame for error recovery
    last_frame: Vec<u8>,
}

fn run_pw_thread(
    node_name: &str,
    frame_rx: mpsc::Receiver<Vec<u8>>,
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

    let decode_options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::BGRA);

    let data = UserData {
        frame_rx,
        bpp: 4,
        decode_options,
        last_frame: vec![0u8; 1920 * 1080 * 4],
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
            let active_clients = Arc::clone(&active_clients);
            move |stream, _, old, new| {
                tracing::info!(
                    "PW stream state: {:?} → {:?} (node_id={})",
                    old,
                    new,
                    stream.node_id()
                );

                let now_active = new == pw::stream::StreamState::Streaming;
                let was_active = active_clients.swap(now_active, Ordering::SeqCst);
                if now_active && !was_active {
                    tracing::info!("PipeWire client activity: active");
                } else if !now_active && was_active {
                    tracing::info!("PipeWire client activity: inactive");
                }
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

            user_data.bpp = user_data_bpp;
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

            let mut frame = match user_data.frame_rx.try_recv() {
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

            // Drain any backed-up frames in the queue to ensure we only decode the freshest one.
            // If decoding takes slightly longer than the frame interval, the queue can build up.
            // Processing stale frames causes high latency, and dropping the newest ones at the USB layer causes jitter.
            while let Ok(f) = user_data.frame_rx.try_recv() {
                frame = f;
            }
            let stride = 1920 * user_data.bpp;
            let copy_len = stride * 1080;

            // The Kinect USB stream sometimes pads the final bulk packet with garbage
            // after the actual JPEG End Of Image (EOI) marker `FF D9`.
            // `zune-jpeg` is strict and will fail if it encounters this trailing garbage.
            // We search backwards for the EOI marker and slice off the padding.
            let mut valid_len = frame.len();
            for i in (1..frame.len()).rev() {
                if frame[i - 1] == 0xFF && frame[i] == 0xD9 {
                    valid_len = i + 1;
                    break;
                }
            }
            let clean_frame = &frame[..valid_len];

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
                let mut decoder = JpegDecoder::new_with_options(
                    std::io::Cursor::new(clean_frame),
                    user_data.decode_options,
                );

                if let Err(e) = decoder.decode_headers() {
                    tracing::error!("JPEG header decode error: {:?}", e);
                    let chunk = dest.chunk_mut();
                    *chunk.size_mut() = 0;
                    return;
                }

                let out_size = decoder.output_buffer_size().unwrap_or(0);
                if out_size > slice.len() {
                    tracing::error!(
                        "JPEG output size {} exceeds PW buffer {}",
                        out_size,
                        slice.len()
                    );
                    let chunk = dest.chunk_mut();
                    *chunk.size_mut() = 0;
                    return;
                }

                let out_colorspace = decoder.output_colorspace().unwrap_or(ColorSpace::Unknown);

                if out_colorspace == ColorSpace::BGRA {
                    let res = decoder.decode_into(&mut slice[..out_size]);
                    if let Err(e) = res {
                        tracing::warn!("JPEG partial decode (stream continues): {:?}", e);
                        // Copy the previous good frame to fill in any macroblocks that failed to decode.
                        slice[..out_size].copy_from_slice(&user_data.last_frame[..out_size]);
                    } else {
                        // Save the good frame for future error recovery.
                        user_data.last_frame[..out_size].copy_from_slice(&slice[..out_size]);
                    }
                } else {
                    tracing::trace!(
                        "decoder returned colorspace {:?}, converting to BGRA",
                        out_colorspace
                    );
                    let mut decoded_data = vec![0u8; out_size];
                    let decode_res = decoder.decode_into(&mut decoded_data);
                    if let Err(e) = &decode_res {
                        tracing::warn!(
                            "JPEG fallback partial decode (stream continues): {:?}",
                            e
                        );
                    }

                    if out_colorspace == ColorSpace::RGB
                        && decoded_data.len() == 1920 * 1080 * 3
                    {
                        for (i, pixel) in decoded_data.chunks_exact(3).enumerate() {
                            let out_idx = i * 4;
                            slice[out_idx] = pixel[2]; // B
                            slice[out_idx + 1] = pixel[1]; // G
                            slice[out_idx + 2] = pixel[0]; // R
                            slice[out_idx + 3] = 255; // A
                        }
                    } else if out_colorspace == ColorSpace::RGBA
                        && decoded_data.len() == 1920 * 1080 * 4
                    {
                        for (i, pixel) in decoded_data.chunks_exact(4).enumerate() {
                            let out_idx = i * 4;
                            slice[out_idx] = pixel[2]; // B
                            slice[out_idx + 1] = pixel[1]; // G
                            slice[out_idx + 2] = pixel[0]; // R
                            slice[out_idx + 3] = pixel[3]; // A
                        }
                    } else {
                        tracing::error!(
                            "Unsupported output colorspace or dimension mismatch: {:?}",
                            out_colorspace
                        );
                        let chunk = dest.chunk_mut();
                        *chunk.size_mut() = 0;
                        return;
                    }

                    // For the fallback path we also apply the last_frame recovery
                    if decode_res.is_err() {
                        slice[..out_size].copy_from_slice(&user_data.last_frame[..out_size]);
                    } else {
                        user_data.last_frame[..out_size].copy_from_slice(&slice[..out_size]);
                    }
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
    let stride = 1920 * 4;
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
