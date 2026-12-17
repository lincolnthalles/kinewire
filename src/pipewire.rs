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
use pw::spa::param::format::FormatProperties as FP;
use pw::spa::param::format::{MediaSubtype, MediaType};
use pw::spa::pod::{Value, object, property, serialize::PodSerializer};
use pw::spa::utils::{Fraction, Rectangle, SpaTypes};
use pw::{properties::properties, spa};
use spa::pod::Pod;
use zune_core::colorspace::ColorSpace;
use zune_core::options::DecoderOptions;
use zune_jpeg::JpegDecoder;

/// Maximum number of assembled JPEG frames buffered between the USB reader and
/// the PipeWire thread. Older frames are dropped when the queue is full.
const FRAME_QUEUE_DEPTH: usize = 4;
const FIRST_FRAME_VALID_STREAK_REQUIRED: u8 = 3;

/// Color camera node — a PipeWire video source that pushes JPEG frames.
pub struct ColorSource {
    /// Sender delivering completed JPEG frames to the PipeWire thread.
    frame_tx: mpsc::SyncSender<Vec<u8>>,
    /// PipeWire thread handle — kept alive for the lifetime of the source.
    _thread: std::thread::JoinHandle<()>,
    /// Whether any PipeWire client is actively streaming.
    active_clients: Arc<AtomicBool>,
    /// Flag to signal the PipeWire thread to clear its frame buffer.
    clear_requested: Arc<AtomicBool>,
}

impl ColorSource {
    /// Spawn the PipeWire mainloop thread and create a `video/x-jpeg` Output
    /// stream named `node_name`.
    ///
    /// Returns the running `ColorSource`, ready to publish frames through
    /// the `FrameProvider` interface.
    pub fn start(node_name: &str) -> anyhow::Result<Self> {
        let (frame_tx, frame_rx) = mpsc::sync_channel::<Vec<u8>>(FRAME_QUEUE_DEPTH);
        let name = node_name.to_owned();
        let active_clients = Arc::new(AtomicBool::new(false));
        let active_clients_thread = Arc::clone(&active_clients);
        let clear_requested = Arc::new(AtomicBool::new(false));
        let clear_requested_thread = Arc::clone(&clear_requested);

        let thread = std::thread::Builder::new()
            .name("pw-color".to_owned())
            .spawn(move || {
                if let Err(e) = run_pw_thread(
                    &name,
                    frame_rx,
                    active_clients_thread,
                    clear_requested_thread,
                ) {
                    tracing::error!("PipeWire color thread exited with error: {}", e);
                }
            })
            .map_err(|e| anyhow::anyhow!("Failed to spawn PipeWire thread: {}", e))?;

        Ok(Self {
            frame_tx,
            _thread: thread,
            active_clients,
            clear_requested,
        })
    }
}

impl crate::session::FrameProvider for ColorSource {
    fn has_active_clients(&self) -> bool {
        self.active_clients.load(Ordering::Acquire)
    }

    fn clear_frame_buffer(&self) {
        self.clear_requested.store(true, Ordering::Release);
    }

    fn publish_frame(&self, jpeg: Vec<u8>) {
        // Non-blocking: drop if PipeWire is behind to keep fresh frames flowing.
        self.frame_tx.try_send(jpeg).ok();
    }
}

// -- PipeWire thread --

struct UserData {
    /// Receive end of the JPEG frame queue.
    frame_rx: mpsc::Receiver<Vec<u8>>,
    /// Bytes per pixel negotiated
    bpp: usize,
    /// Decoder options for zune_jpeg
    decode_options: DecoderOptions,
    /// Last successfully decoded frame for error recovery
    last_frame: Vec<u8>,
    /// Flag to clear the frame buffer on next process
    clear_requested: Arc<AtomicBool>,
    /// Suppress output until first valid decode after startup/wake.
    waiting_for_valid_first_frame: bool,
    /// Count consecutive successful decodes while first-frame gate is active.
    valid_first_frame_streak: u8,
}

fn run_pw_thread(
    node_name: &str,
    frame_rx: mpsc::Receiver<Vec<u8>>,
    active_clients: Arc<AtomicBool>,
    clear_requested: Arc<AtomicBool>,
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

    let data = UserData {
        frame_rx,
        bpp: 4,
        decode_options,
        last_frame: vec![0u8; 1920 * 1080 * 4],
        clear_requested,
        waiting_for_valid_first_frame: true,
        valid_first_frame_streak: 0,
    };
    let s = stream_rc.clone();
    let timer = mainloop.loop_().add_timer(move |_| {
        let driving = s.is_driving();
        match s.trigger_process() {
            Ok(_) => tracing::trace!("trigger_process ok, is_driving={}", driving),
            Err(e) => tracing::warn!("trigger_process failed: {} is_driving={}", e, driving),
        }
    });
    timer.update_timer(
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
                let was_active = active_clients.swap(now_active, Ordering::AcqRel);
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
            process_video_frame(stream, user_data);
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

fn process_video_frame(stream: &pw::stream::Stream, user_data: &mut UserData) {
    if user_data.clear_requested.swap(false, Ordering::AcqRel) {
        user_data.last_frame.fill(0);
        while user_data.frame_rx.try_recv().is_ok() {}
        user_data.waiting_for_valid_first_frame = true;
        user_data.valid_first_frame_streak = 0;
        tracing::debug!("PW: frame buffer cleared; waiting for first valid frame");
    }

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
            let chunk = dest.chunk_mut();
            *chunk.offset_mut() = 0;
            *chunk.stride_mut() = 0;
            *chunk.size_mut() = 0;
            tracing::trace!("PW: no frame ready");
            return;
        }
    };

    while let Ok(f) = user_data.frame_rx.try_recv() {
        frame = f;
    }

    let stride = 1920 * user_data.bpp;
    let copy_len = stride * 1080;

    let Some(clean_frame) = extract_clean_frame(&frame) else {
        tracing::warn!("PW: dropped frame with invalid JPEG markers");
        if user_data.waiting_for_valid_first_frame {
            user_data.valid_first_frame_streak = 0;
        } else if let Some(slice) = dest.data()
            && slice.len() >= copy_len
        {
            slice[..copy_len].copy_from_slice(&user_data.last_frame[..copy_len]);
            let chunk = dest.chunk_mut();
            *chunk.offset_mut() = 0;
            *chunk.stride_mut() = stride as i32;
            *chunk.size_mut() = copy_len as u32;
            return;
        }

        let chunk = dest.chunk_mut();
        *chunk.offset_mut() = 0;
        *chunk.stride_mut() = 0;
        *chunk.size_mut() = 0;
        return;
    };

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

        let allow_fallback = !user_data.waiting_for_valid_first_frame;
        let decode_result =
            decode_and_copy_frame(clean_frame, slice, user_data, allow_fallback);
        if user_data.waiting_for_valid_first_frame {
            match decode_result {
                DecodeResult::Decoded => {
                    user_data.valid_first_frame_streak =
                        user_data.valid_first_frame_streak.saturating_add(1);
                    if user_data.valid_first_frame_streak < FIRST_FRAME_VALID_STREAK_REQUIRED {
                        let chunk = dest.chunk_mut();
                        *chunk.offset_mut() = 0;
                        *chunk.stride_mut() = 0;
                        *chunk.size_mut() = 0;
                        return;
                    }

                    user_data.waiting_for_valid_first_frame = false;
                    user_data.valid_first_frame_streak = 0;
                    tracing::debug!("PW: stable valid frames reached; resuming output");
                }
                DecodeResult::Recovered | DecodeResult::Failed => {
                    user_data.valid_first_frame_streak = 0;
                    let chunk = dest.chunk_mut();
                    *chunk.offset_mut() = 0;
                    *chunk.stride_mut() = 0;
                    *chunk.size_mut() = 0;
                    return;
                }
            }
        } else if matches!(decode_result, DecodeResult::Failed) {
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
}

enum DecodeResult {
    Decoded,
    Recovered,
    Failed,
}

pub(crate) fn extract_clean_frame(frame: &[u8]) -> Option<&[u8]> {
    if frame.len() < 4 || frame[0] != 0xFF || frame[1] != 0xD8 {
        return None;
    }

    for i in (1..frame.len()).rev() {
        if frame[i - 1] == 0xFF && frame[i] == 0xD9 {
            return Some(&frame[..=i]);
        }
    }

    None
}

fn decode_and_copy_frame(
    clean_frame: &[u8],
    slice: &mut [u8],
    user_data: &mut UserData,
    allow_fallback: bool,
) -> DecodeResult {
    let mut decoder = JpegDecoder::new_with_options(
        std::io::Cursor::new(clean_frame),
        user_data.decode_options,
    );

    if let Err(e) = decoder.decode_headers() {
        tracing::error!("JPEG header decode error: {:?}", e);
        return DecodeResult::Failed;
    }

    let out_size = decoder.output_buffer_size().unwrap_or(0);
    if out_size > slice.len() {
        tracing::error!(
            "JPEG output size {} exceeds PW buffer {}",
            out_size,
            slice.len()
        );
        return DecodeResult::Failed;
    }

    let out_colorspace = decoder.output_colorspace().unwrap_or(ColorSpace::Unknown);

    if out_colorspace == ColorSpace::BGRA {
        let res = decoder.decode_into(&mut slice[..out_size]);
        if let Err(e) = res {
            tracing::warn!("JPEG partial decode (stream continues): {:?}", e);
            if allow_fallback {
                slice[..out_size].copy_from_slice(&user_data.last_frame[..out_size]);
                return DecodeResult::Recovered;
            }
            DecodeResult::Failed
        } else {
            user_data.last_frame[..out_size].copy_from_slice(&slice[..out_size]);
            DecodeResult::Decoded
        }
    } else {
        tracing::trace!(
            "decoder returned colorspace {:?}, converting to BGRA",
            out_colorspace
        );
        let mut decoded_data = vec![0u8; out_size];
        let decode_res = decoder.decode_into(&mut decoded_data);
        if let Err(e) = &decode_res {
            tracing::warn!("JPEG fallback partial decode (stream continues): {:?}", e);
        }

        match (out_colorspace, decoded_data.len()) {
            (ColorSpace::RGB, len) if len == 1920 * 1080 * 3 => {
                for (i, pixel) in decoded_data.as_chunks::<3>().0.iter().enumerate() {
                    let out_idx = i * 4;
                    slice[out_idx] = pixel[2]; // B
                    slice[out_idx + 1] = pixel[1]; // G
                    slice[out_idx + 2] = pixel[0]; // R
                    slice[out_idx + 3] = 255; // A
                }
            }
            (ColorSpace::RGBA, len) if len == 1920 * 1080 * 4 => {
                for (i, pixel) in decoded_data.as_chunks::<4>().0.iter().enumerate() {
                    let out_idx = i * 4;
                    slice[out_idx] = pixel[2]; // B
                    slice[out_idx + 1] = pixel[1]; // G
                    slice[out_idx + 2] = pixel[0]; // R
                    slice[out_idx + 3] = pixel[3]; // A
                }
            }
            _ => {
                tracing::error!(
                    "Unsupported output colorspace or dimension mismatch: {:?}",
                    out_colorspace
                );
                return DecodeResult::Failed;
            }
        }

        if decode_res.is_err() {
            if allow_fallback {
                slice[..out_size].copy_from_slice(&user_data.last_frame[..out_size]);
                return DecodeResult::Recovered;
            }
            DecodeResult::Failed
        } else {
            user_data.last_frame[..out_size].copy_from_slice(&slice[..out_size]);
            DecodeResult::Decoded
        }
    }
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
