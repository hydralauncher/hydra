//! The portal's PipeWire stream: its own thread runs a PipeWire main loop
//! on the portal's remote, accepts the window's raw RGB formats in shared
//! memory and keeps the latest frame as BGRA. A frame is copied at most five
//! times a second; a still window sends no new frames, so the last one
//! stays.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use pipewire as pw;
use pw::spa;
use spa::param::video::VideoFormat;
use spa::pod::Pod;

use super::portal::PortalShare;
use super::{to_bgra, PixelLayout, Share};
use crate::window_capture::CaptureError;
use crate::Frame;

/// At most five frames a second.
const MIN_COPY_INTERVAL: Duration = Duration::from_millis(200);
/// The error once the stream has ended.
const ENDED: &str = "Wayland screen stream is no longer active";

#[derive(Default)]
struct Latest {
    frame: Option<Arc<Frame>>,
    copied_at: Option<Instant>,
}

struct Shared {
    latest: Mutex<Latest>,
    arrived: Condvar,
    ended: AtomicBool,
}

pub struct Stream {
    shared: Arc<Shared>,
    quit: Option<pw::channel::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
    /// Kept open while the stream runs; dropped (session closed) after it.
    _share: PortalShare,
}

impl Stream {
    /// Connect to the share's node and wait up to `first_frame` for a frame.
    pub fn connect(mut share: PortalShare, first_frame: Duration) -> Result<Self, String> {
        let remote = share.remote.take().ok_or("no PipeWire remote")?;
        let node_id = share.node_id;
        let shared = Arc::new(Shared {
            latest: Mutex::default(),
            arrived: Condvar::new(),
            ended: AtomicBool::new(false),
        });
        let (ready_tx, ready_rx) = mpsc::channel::<Result<pw::channel::Sender<()>, String>>();
        let thread_shared = shared.clone();
        let thread = std::thread::Builder::new()
            .name("wayland-capture".into())
            .spawn(move || {
                if let Err(error) = run(remote, node_id, thread_shared.clone(), &ready_tx) {
                    let _ = ready_tx.send(Err(error));
                }
                thread_shared.ended.store(true, Ordering::Release);
                thread_shared.arrived.notify_all();
            })
            .map_err(|e| e.to_string())?;
        let quit = match ready_rx.recv_timeout(Duration::from_secs(10)) {
            Ok(Ok(quit)) => quit,
            Ok(Err(error)) => return Err(error),
            Err(_) => return Err("the PipeWire stream didn't start".into()),
        };
        let stream = Stream {
            shared,
            quit: Some(quit),
            thread: Some(thread),
            _share: share,
        };
        // wait for the first frame
        let deadline = Instant::now() + first_frame;
        let mut latest = stream
            .shared
            .latest
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        while latest.frame.is_none() && !stream.shared.ended.load(Ordering::Acquire) {
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            latest = stream
                .shared
                .arrived
                .wait_timeout(latest, deadline - now)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        drop(latest);
        Ok(stream)
    }
}

impl Share for Stream {
    fn frame(&self) -> Result<Frame, CaptureError> {
        if self.ended() {
            return Err(CaptureError::Failed(ENDED.into()));
        }
        let latest = self.shared.latest.lock().unwrap_or_else(|e| e.into_inner());
        let frame = latest.frame.clone().ok_or_else(|| {
            CaptureError::Failed("Wayland screen stream has no video frame".into())
        })?;
        drop(latest);
        let frame = Frame {
            width: frame.width,
            height: frame.height,
            pixels: frame.pixels.clone(),
        };
        if crate::frame::is_blank_frame(&frame) {
            return Err(CaptureError::Blank);
        }
        Ok(frame)
    }

    fn ended(&self) -> bool {
        self.shared.ended.load(Ordering::Acquire)
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        if let Some(quit) = self.quit.take() {
            let _ = quit.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Negotiated {
    layout: Option<PixelLayout>,
    width: u32,
    height: u32,
}

fn run(
    remote: std::os::fd::OwnedFd,
    node_id: u32,
    shared: Arc<Shared>,
    ready: &mpsc::Sender<Result<pw::channel::Sender<()>, String>>,
) -> Result<(), String> {
    pw::init();
    let main_loop = pw::main_loop::MainLoopRc::new(None).map_err(|e| e.to_string())?;
    let context = pw::context::ContextRc::new(&main_loop, None).map_err(|e| e.to_string())?;
    let core = context
        .connect_fd_rc(remote, None)
        .map_err(|e| e.to_string())?;
    let stream = pw::stream::StreamBox::new(
        &core,
        "hydra-game-capture",
        pw::properties::properties! {
            *pw::keys::MEDIA_TYPE => "Video",
            *pw::keys::MEDIA_CATEGORY => "Capture",
            *pw::keys::MEDIA_ROLE => "Screen",
        },
    )
    .map_err(|e| e.to_string())?;

    let ended = shared.clone();
    let frames = shared.clone();
    let _listener = stream
        .add_local_listener_with_user_data(Negotiated {
            layout: None,
            width: 0,
            height: 0,
        })
        .state_changed(move |_, _, _, new| {
            if matches!(
                new,
                pw::stream::StreamState::Error(_) | pw::stream::StreamState::Unconnected
            ) {
                ended.ended.store(true, Ordering::Release);
                ended.arrived.notify_all();
            }
        })
        .param_changed(|_, negotiated, id, param| {
            let Some(param) = param else { return };
            if id != spa::param::ParamType::Format.as_raw() {
                return;
            }
            let mut info = spa::param::video::VideoInfoRaw::default();
            if info.parse(param).is_err() {
                return;
            }
            negotiated.layout = match info.format() {
                VideoFormat::BGRx => Some(PixelLayout::Bgrx),
                VideoFormat::BGRA => Some(PixelLayout::Bgra),
                VideoFormat::RGBx => Some(PixelLayout::Rgbx),
                VideoFormat::RGBA => Some(PixelLayout::Rgba),
                _ => None,
            };
            negotiated.width = info.size().width;
            negotiated.height = info.size().height;
        })
        .process(move |stream, negotiated| {
            let Some(mut buffer) = stream.dequeue_buffer() else {
                return;
            };
            let Some(layout) = negotiated.layout else {
                return;
            };
            {
                let latest = frames.latest.lock().unwrap_or_else(|e| e.into_inner());
                if latest
                    .copied_at
                    .is_some_and(|at| at.elapsed() < MIN_COPY_INTERVAL)
                {
                    return;
                }
            }
            let Some(data) = buffer.datas_mut().first_mut() else {
                return;
            };
            let (offset, size, stride) = {
                let chunk = data.chunk();
                (
                    chunk.offset() as usize,
                    chunk.size() as usize,
                    chunk.stride(),
                )
            };
            let Some(bytes) = data.data() else { return };
            let end = (offset + size).min(bytes.len());
            if offset >= end || stride <= 0 {
                return;
            }
            let Some(frame) = to_bgra(
                &bytes[offset..end],
                negotiated.width,
                negotiated.height,
                stride as usize,
                layout,
            ) else {
                return;
            };
            let mut latest = frames.latest.lock().unwrap_or_else(|e| e.into_inner());
            latest.frame = Some(Arc::new(frame));
            latest.copied_at = Some(Instant::now());
            drop(latest);
            frames.arrived.notify_all();
        })
        .register()
        .map_err(|e| e.to_string())?;

    let format = format_pod()?;
    let mut params = [Pod::from_bytes(&format).ok_or("bad format pod")?];
    stream
        .connect(
            spa::utils::Direction::Input,
            Some(node_id),
            pw::stream::StreamFlags::AUTOCONNECT | pw::stream::StreamFlags::MAP_BUFFERS,
            &mut params,
        )
        .map_err(|e| e.to_string())?;

    let (quit_tx, quit_rx) = pw::channel::channel::<()>();
    let quitting = main_loop.clone();
    let _quit = quit_rx.attach(main_loop.loop_(), move |()| quitting.quit());
    ready
        .send(Ok(quit_tx))
        .map_err(|_| "the capture was dropped".to_string())?;
    main_loop.run();
    let _ = stream.disconnect();
    Ok(())
}

/// EnumFormat: raw video in the RGB layouts we convert, any size, up to 5
/// frames a second.
fn format_pod() -> Result<Vec<u8>, String> {
    let object = spa::pod::object!(
        spa::utils::SpaTypes::ObjectParamFormat,
        spa::param::ParamType::EnumFormat,
        spa::pod::property!(
            spa::param::format::FormatProperties::MediaType,
            Id,
            spa::param::format::MediaType::Video
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::MediaSubtype,
            Id,
            spa::param::format::MediaSubtype::Raw
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::VideoFormat,
            Choice,
            Enum,
            Id,
            VideoFormat::BGRx,
            VideoFormat::BGRx,
            VideoFormat::BGRA,
            VideoFormat::RGBx,
            VideoFormat::RGBA
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::VideoSize,
            Choice,
            Range,
            Rectangle,
            spa::utils::Rectangle {
                width: 1920,
                height: 1080
            },
            spa::utils::Rectangle {
                width: 1,
                height: 1
            },
            spa::utils::Rectangle {
                width: 8192,
                height: 8192
            }
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::VideoFramerate,
            Choice,
            Range,
            Fraction,
            spa::utils::Fraction { num: 5, denom: 1 },
            spa::utils::Fraction { num: 0, denom: 1 },
            spa::utils::Fraction { num: 5, denom: 1 }
        ),
    );
    spa::pod::serialize::PodSerializer::serialize(
        std::io::Cursor::new(Vec::new()),
        &spa::pod::Value::Object(object),
    )
    .map(|(cursor, _)| cursor.into_inner())
    .map_err(|e| format!("{e:?}"))
}
