//! Video playback (Steam trailers and any FFmpeg-readable URL/file).
//!
//! - A decode thread uses FFmpeg to open Steam's HLS stream, keep only the chosen
//!   rendition (+ audio), decode H.264 with the platform's hardware decoder
//!   (VideoToolbox / D3D11VA / DXVA2 / VAAPI / VDPAU; software fallback), and
//!   convert frames to BGRA (GPUI's atlas format) on that thread, so the UI
//!   thread only wraps them. On Windows, D3D11VA frames stay on the GPU
//!   instead: they are copied into shared NV12 textures the renderer samples
//!   directly (`gpu_frames`; `use_cpu_frames` and
//!   `HYDRA_VIDEO_CPU_FRAMES=1` turn that off).
//! - Audio is resampled to the output device format and played through cpal.
//! - On the UI thread a presenter shows the frame that is due at the playback
//!   clock and feeds the `Playback` global (time, buffering, end, quality).
//!
//! Everything here is the same code on macOS, Windows and Linux; only the list
//! of hardware decoders to try differs.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use ffmpeg_next as ff;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

/// Decoded frames queued ahead of the one on screen: Chromium's video
/// renderer keeps `media::limits::kMaxVideoFrames` (4). The video decoder
/// waits while it is full; audio keeps decoding (see `next_item`).
const MAX_FRAMES: usize = 4;
/// A video of a high frame rate
/// queues more, until the queue spans this long: four of its frames would
/// run out in one late frame of the UI thread, and the clock would stall.
const MIN_AHEAD_SECONDS: f64 = 0.075;
const MAX_FAST_FRAMES: usize = 20;
const AUDIO_AHEAD_SECONDS: f64 = 1.0;
/// Audio this far from the clock is dropped (late) or held back (early).
const AUDIO_SYNC_TOLERANCE: f64 = 0.06;

#[cfg(windows)]
static CPU_FRAMES: AtomicBool = AtomicBool::new(false);

/// Videos opened from now on hand over their frames as pixels, not as shared
/// textures (`gpu_frames`): a renderer on another adapter than the decoder
/// (software rendering on a PC with a GPU) can't open those, and drew black.
#[cfg(windows)]
pub fn use_cpu_frames() {
    CPU_FRAMES.store(true, Ordering::Relaxed);
}

pub struct Frame {
    pub pts: f64,
    generation: u64,
    pub picture: Picture,
}

/// A decoded frame, ready to draw.
#[derive(Clone)]
pub enum Picture {
    /// BGRA, opaque.
    Pixels(image::RgbaImage),
    /// NV12 in a texture shared with the renderer (no copy through the CPU).
    #[cfg(windows)]
    Gpu(crate::gpu_frames::GpuPicture),
}

impl Picture {
    pub fn size(&self) -> (u32, u32) {
        match self {
            Picture::Pixels(pixels) => (pixels.width(), pixels.height()),
            #[cfg(windows)]
            Picture::Gpu(gpu) => (gpu.width, gpu.height),
        }
    }
}

/// Wall clock that only advances while playing and not stalled.
struct Clock {
    pts: f64,
    since: Option<Instant>,
}

impl Clock {
    fn now(&self) -> f64 {
        self.pts + self.since.map_or(0.0, |s| s.elapsed().as_secs_f64())
    }
    fn stop(&mut self) {
        self.pts = self.now();
        self.since = None;
    }
    fn start(&mut self) {
        if self.since.is_none() {
            self.since = Some(Instant::now());
        }
    }
    fn running(&self) -> bool {
        self.since.is_some()
    }
    fn set(&mut self, pts: f64) {
        self.pts = pts;
        if self.since.is_some() {
            self.since = Some(Instant::now());
        }
    }
}

struct AudioQueue {
    samples: VecDeque<f32>,
    /// Presentation time of `samples.front()`.
    front_pts: f64,
    generation: u64,
}

struct Shared {
    frames: Mutex<VecDeque<Frame>>,
    audio: Mutex<AudioQueue>,
    clock: Mutex<Clock>,
    generation: AtomicU64,
    stop: AtomicBool,
    /// Generation whose stream reached its end (u64::MAX = none).
    eof: AtomicU64,
    duration: Mutex<f64>,
    buffered_to: Mutex<f64>,
    active_height: AtomicU32,
    /// f32 bits; 0 when muted.
    volume: AtomicU32,
    out_rate: u32,
    out_channels: u16,
    decoder: Mutex<String>,
    /// Generation whose stream broke (u64::MAX = none).
    error: AtomicU64,
    /// Demuxed packets waiting to be decoded (the network read-ahead).
    packets: Mutex<VecDeque<Item>>,
    /// Set when a command is queued; aborts a blocked network read.
    command_pending: AtomicBool,
    /// Only packet reads may be interrupted (never opening or seeking).
    reading: AtomicBool,
    /// The HLS master's rendition heights, tallest first, each once
    /// (hls.levels with a height, by height); empty for a plain file.
    levels: Mutex<Vec<u32>>,
    /// The largest box the frames are drawn in, in device pixels (width << 32
    /// | height; 0 = the video's own size): frames are scaled down to fit it
    /// in the decode thread, so a 1080p trailer in an 880px slot uploads
    /// 880px frames (Chromium keeps YUV at full size and scales on the GPU;
    /// here each frame is a BGRA texture of its own).
    fit: AtomicU64,
    /// Asked (`Session::open_silent`): decode only the reference frames
    /// where frames pass through the CPU; and whether that is what happens.
    thin: bool,
    thinned: AtomicBool,
}

/// Codec parameters + time base of the streams being played.
struct TrackParams {
    video: (ff::codec::Parameters, ff::Rational),
    audio: Option<(ff::codec::Parameters, ff::Rational)>,
}

/// What the demux thread hands to the decode thread.
enum Item {
    /// New streams (start, rendition switch): rebuild the decoders.
    Tracks {
        generation: u64,
        params: TrackParams,
        skip_until: f64,
    },
    /// Seek: flush the decoders and drop frames before `skip_until`.
    Flush {
        generation: u64,
        skip_until: f64,
    },
    Packet {
        generation: u64,
        video: bool,
        packet: ff::Packet,
    },
    End {
        generation: u64,
    },
}

impl Item {
    fn generation(&self) -> u64 {
        match self {
            Item::Tracks { generation, .. }
            | Item::Flush { generation, .. }
            | Item::Packet { generation, .. }
            | Item::End { generation } => *generation,
        }
    }
}

enum Command {
    Seek(f64),
    Quality(u32),
}

/// One open trailer. Dropping it stops the decode thread and the audio output.
pub struct Session {
    pub index: i32,
    shared: Arc<Shared>,
    tx: mpsc::Sender<Command>,
    _audio: Option<cpal::Stream>,
    playing: bool,
    stalled: bool,
    needs_first_frame: bool,
    seek_target: f64,
    shown_generation: u64,
    started_at: Instant,
    logged_start: bool,
}

pub struct Status {
    pub time: f64,
    pub duration: f64,
    pub buffered_to: f64,
    pub waiting: bool,
    pub ended: bool,
    /// The stream broke and everything read before that was shown: only a
    /// new session plays on.
    pub failed: bool,
    pub active_height: u32,
    pub frame: Option<Picture>,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
    }
}

impl Session {
    /// `quality`: 0 = automatic (pick by `auto_height`), otherwise a rendition height.
    pub fn open(index: i32, url: String, quality: u32, auto_height: u32, volume: f32) -> Session {
        Self::start(index, url, quality, auto_height, volume, true, false)
    }

    /// A file without sound: no audio output opens. `thin`: a video of a
    /// high frame rate made for it (a reference frame every few, the others
    /// not) plays only its reference frames where its frames would pass
    /// through the CPU (software decoding, and outside Windows), which
    /// can't take every one.
    pub fn open_silent(url: String, thin: bool) -> Session {
        Self::start(0, url, 0, 0, 0.0, false, thin)
    }

    /// Only the reference frames are decoded (`open_silent`'s `thin`).
    pub fn thinned(&self) -> bool {
        self.shared.thinned.load(Ordering::Relaxed)
    }

    fn start(
        index: i32,
        url: String,
        quality: u32,
        auto_height: u32,
        volume: f32,
        sound: bool,
        thin: bool,
    ) -> Session {
        let audio_config = if sound {
            cpal::default_host()
                .default_output_device()
                .and_then(|d| d.default_output_config().ok().map(|c| (d, c)))
        } else {
            None
        };
        let (out_rate, out_channels) = audio_config
            .as_ref()
            .map(|(_, c)| (c.sample_rate(), c.channels()))
            .unwrap_or((48_000, 2));

        let shared = Arc::new(Shared {
            frames: Mutex::new(VecDeque::new()),
            audio: Mutex::new(AudioQueue {
                samples: VecDeque::new(),
                front_pts: 0.0,
                generation: 0,
            }),
            clock: Mutex::new(Clock {
                pts: 0.0,
                since: None,
            }),
            generation: AtomicU64::new(0),
            stop: AtomicBool::new(false),
            eof: AtomicU64::new(u64::MAX),
            duration: Mutex::new(0.0),
            buffered_to: Mutex::new(0.0),
            active_height: AtomicU32::new(0),
            volume: AtomicU32::new(volume.to_bits()),
            out_rate,
            out_channels,
            decoder: Mutex::new(String::new()),
            error: AtomicU64::new(u64::MAX),
            packets: Mutex::new(VecDeque::new()),
            command_pending: AtomicBool::new(false),
            reading: AtomicBool::new(false),
            levels: Mutex::new(Vec::new()),
            fit: AtomicU64::new(0),
            thin,
            thinned: AtomicBool::new(false),
        });

        let audio = audio_config
            .and_then(|(device, config)| start_audio(&device, &config.into(), shared.clone()));

        // Network/demux and decoding run on separate threads, so a segment
        // download never starves the decoder.
        let (tx, rx) = mpsc::channel();
        let demux_shared = shared.clone();
        std::thread::Builder::new()
            .name("video-demux".into())
            .spawn(move || {
                if let Err(err) = demux_loop(&url, &demux_shared, &rx, quality, auto_height)
                    && !demux_shared.stop.load(Ordering::SeqCst)
                {
                    log::info!("video: {err}");
                    // the decoder plays out what it holds, then reports the end
                    let generation = demux_shared.generation.load(Ordering::SeqCst);
                    demux_shared.error.store(generation, Ordering::SeqCst);
                    let mut packets = demux_shared.packets.lock().unwrap();
                    // from before a seek that failed: they could keep the
                    // decoder from ever reaching the end
                    packets.retain(|item| item.generation() == generation);
                    packets.push_back(Item::End { generation });
                }
            })
            .expect("spawn demux thread");
        let decode_shared = shared.clone();
        std::thread::Builder::new()
            .name("video-decode".into())
            .spawn(move || decode_thread(&decode_shared))
            .expect("spawn decode thread");

        Session {
            index,
            shared,
            tx,
            _audio: audio,
            playing: false,
            stalled: true,
            needs_first_frame: true,
            seek_target: 0.0,
            shown_generation: 0,
            started_at: Instant::now(),
            logged_start: false,
        }
    }

    pub fn play(&mut self) {
        self.playing = true;
        if !self.stalled {
            self.shared.clock.lock().unwrap().start();
        }
    }

    pub fn pause(&mut self) {
        self.playing = false;
        self.shared.clock.lock().unwrap().stop();
    }

    pub fn seek(&mut self, seconds: f64) {
        let duration = *self.shared.duration.lock().unwrap();
        let target = if duration > 0.0 {
            seconds.clamp(0.0, (duration - 0.1).max(0.0))
        } else {
            seconds.max(0.0)
        };
        self.begin_reposition(target);
        self.shared.command_pending.store(true, Ordering::SeqCst);
        let _ = self.tx.send(Command::Seek(target));
    }

    pub fn set_quality(&mut self, height: u32) {
        let now = self.shared.clock.lock().unwrap().now();
        self.begin_reposition(now);
        self.shared.command_pending.store(true, Ordering::SeqCst);
        let _ = self.tx.send(Command::Quality(height));
    }

    /// The stream broke: what was read still plays, but a seek or another
    /// quality needs a new session.
    pub fn broken(&self) -> bool {
        self.shared.error.load(Ordering::SeqCst) != u64::MAX
    }

    /// The video decoder in use ("D3D11VA", "software", ...; empty until the
    /// streams are open).
    pub fn decoder(&self) -> String {
        self.shared.decoder.lock().unwrap().clone()
    }

    /// The stream's rendition heights, tallest first (empty until the master
    /// playlist is read, and for a plain file).
    pub fn levels(&self) -> Vec<u32> {
        self.shared.levels.lock().unwrap().clone()
    }

    /// The largest box the frames are drawn in (device pixels); frames are
    /// scaled down to fit it from the next one decoded. (0, 0): full size.
    pub fn set_fit(&self, width: u32, height: u32) {
        let packed = (u64::from(width) << 32) | u64::from(height);
        self.shared.fit.store(packed, Ordering::Relaxed);
    }

    pub fn set_volume(&self, volume: f32) {
        self.shared
            .volume
            .store(volume.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    fn begin_reposition(&mut self, target: f64) {
        // Frames from before the reposition are stale; wait for new ones.
        self.shared.generation.fetch_add(1, Ordering::SeqCst);
        self.shared.frames.lock().unwrap().clear();
        let mut clock = self.shared.clock.lock().unwrap();
        clock.stop();
        clock.set(target);
        self.stalled = true;
        self.needs_first_frame = true;
        self.seek_target = target;
        self.started_at = Instant::now();
        self.logged_start = std::env::var_os("HYDRA_VIDEO_STATS").is_none();
    }

    /// Called from a UI timer: pick the due frame and report state.
    pub fn tick(&mut self) -> Status {
        let generation = self.shared.generation.load(Ordering::SeqCst);
        // Only an end reached after the latest seek counts.
        let eof = self.shared.eof.load(Ordering::SeqCst) == generation;
        let mut frames = self.shared.frames.lock().unwrap();
        frames.retain(|f| f.generation == generation);

        // Buffering: stall the clock when the queue runs dry, resume once refilled.
        if self.playing {
            if !self.stalled && frames.is_empty() && !eof {
                self.stalled = true;
                self.shared.clock.lock().unwrap().stop();
            } else if self.stalled
                && (frames.len() >= 3
                    || (eof && !frames.is_empty())
                    || (eof && !self.needs_first_frame))
            {
                self.stalled = false;
                self.shared.clock.lock().unwrap().start();
            }
        } else if self.stalled && !frames.is_empty() {
            self.stalled = false;
        }

        let mut shown = None;
        if self.needs_first_frame {
            // After open/seek, show the first decoded frame right away (also while paused).
            if let Some(first) = frames.pop_front() {
                self.shared
                    .clock
                    .lock()
                    .unwrap()
                    .set(first.pts.max(self.seek_target));
                shown = Some(first.picture);
                self.needs_first_frame = false;
                self.shown_generation = generation;
                if !self.logged_start {
                    self.logged_start = true;
                    eprintln!(
                        "video: first frame {:.0} ms after open/seek ({}, {}p)",
                        self.started_at.elapsed().as_secs_f64() * 1000.0,
                        self.shared.decoder.lock().unwrap(),
                        self.shared.active_height.load(Ordering::Relaxed)
                    );
                }
            }
        } else {
            let now = self.shared.clock.lock().unwrap().now();
            while frames.front().is_some_and(|f| f.pts <= now) {
                shown = frames.pop_front().map(|f| f.picture);
            }
        }
        drop(frames);

        let duration = *self.shared.duration.lock().unwrap();
        let time = self.shared.clock.lock().unwrap().now();
        let drained = eof && self.shared.frames.lock().unwrap().is_empty();
        // Also covers a seek that lands past the last frame (no frame ever arrives).
        let ended =
            drained && (self.needs_first_frame || duration <= 0.0 || time >= duration - 0.25);
        if ended {
            self.needs_first_frame = false;
        }
        if ended && self.shared.clock.lock().unwrap().running() {
            self.shared.clock.lock().unwrap().stop();
        }

        // everything read before the error was shown, or a reposition came
        // after it: nothing reads for that one
        let error = self.shared.error.load(Ordering::SeqCst);
        let errored = error != u64::MAX;
        let failed = errored && (drained || error != generation);

        Status {
            time: if duration > 0.0 {
                time.min(duration)
            } else {
                time
            },
            duration,
            buffered_to: *self.shared.buffered_to.lock().unwrap(),
            waiting: (self.playing && self.stalled && !ended && !failed)
                || (self.needs_first_frame && !drained && !errored),
            ended,
            failed,
            active_height: self.shared.active_height.load(Ordering::Relaxed),
            frame: shown,
        }
    }
}

fn start_audio(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    shared: Arc<Shared>,
) -> Option<cpal::Stream> {
    let channels = config.channels as usize;
    let rate = config.sample_rate as f64;
    let stream = device
        .build_output_stream(
            *config,
            move |out: &mut [f32], _| {
                out.fill(0.0);
                let clock = shared.clock.lock().unwrap();
                if !clock.running() {
                    return;
                }
                let now = clock.now();
                drop(clock);
                let volume = f32::from_bits(shared.volume.load(Ordering::Relaxed));
                let generation = shared.generation.load(Ordering::SeqCst);
                let mut queue = shared.audio.lock().unwrap();
                if queue.generation != generation {
                    return;
                }
                let per_second = rate * channels as f64;
                // Late audio: drop it so sound catches up with the picture.
                if queue.front_pts < now - AUDIO_SYNC_TOLERANCE {
                    let behind =
                        ((now - queue.front_pts) * per_second) as usize / channels * channels;
                    let drop = behind.min(queue.samples.len());
                    queue.samples.drain(..drop);
                    queue.front_pts += drop as f64 / per_second;
                }
                // Early audio: hold it back (silence) until the picture gets there.
                if queue.front_pts > now + AUDIO_SYNC_TOLERANCE {
                    return;
                }
                let n = out.len().min(queue.samples.len());
                for (dst, src) in out.iter_mut().zip(queue.samples.drain(..n)) {
                    *dst = src * volume;
                }
                queue.front_pts += n as f64 / per_second;
            },
            |err| log::info!("audio: {err}"),
            None,
        )
        .ok()?;
    stream.play().ok()?;
    Some(stream)
}

fn seconds(ts: Option<i64>, time_base: ff::Rational) -> Option<f64> {
    ts.map(|t| t as f64 * f64::from(time_base))
}

/// Attach the platform hardware decoder to an unopened codec context.
fn attach_hardware(ctx: &mut ff::codec::context::Context) -> Option<&'static str> {
    use ff::ffi::{AVHWDeviceType, av_buffer_ref, av_buffer_unref, av_hwdevice_ctx_create};
    let candidates: &[(AVHWDeviceType, &str)] = &[
        #[cfg(target_os = "macos")]
        (
            AVHWDeviceType::AV_HWDEVICE_TYPE_VIDEOTOOLBOX,
            "VideoToolbox",
        ),
        #[cfg(target_os = "windows")]
        (AVHWDeviceType::AV_HWDEVICE_TYPE_D3D11VA, "D3D11VA"),
        #[cfg(target_os = "windows")]
        (AVHWDeviceType::AV_HWDEVICE_TYPE_DXVA2, "DXVA2"),
        #[cfg(target_os = "linux")]
        (AVHWDeviceType::AV_HWDEVICE_TYPE_VAAPI, "VAAPI"),
        #[cfg(target_os = "linux")]
        (AVHWDeviceType::AV_HWDEVICE_TYPE_VDPAU, "VDPAU"),
    ];
    for (kind, name) in candidates {
        unsafe {
            let mut device = std::ptr::null_mut();
            if av_hwdevice_ctx_create(
                &mut device,
                *kind,
                std::ptr::null(),
                std::ptr::null_mut(),
                0,
            ) >= 0
            {
                (*ctx.as_mut_ptr()).hw_device_ctx = av_buffer_ref(device);
                av_buffer_unref(&mut device);
                return Some(name);
            }
        }
    }
    None
}

/// Hardware frames live in GPU memory; copy them to system memory (NV12).
fn download(frame: ff::frame::Video) -> ff::frame::Video {
    unsafe {
        if (*frame.as_ptr()).hw_frames_ctx.is_null() {
            return frame;
        }
        let mut software = ff::frame::Video::empty();
        if ff::ffi::av_hwframe_transfer_data(software.as_mut_ptr(), frame.as_ptr(), 0) < 0 {
            return frame;
        }
        software.set_pts(frame.pts());
        (*software.as_mut_ptr()).best_effort_timestamp = (*frame.as_ptr()).best_effort_timestamp;
        software
    }
}

struct VideoTrack {
    time_base: ff::Rational,
    decoder: ff::decoder::Video,
    /// The hardware decoder attached, if any. FFmpeg still decodes in
    /// software when it can't take the stream (H.264 High 10 on D3D11VA, a
    /// size the GPU doesn't do): the first frame tells (`frame_checked`).
    hardware: Option<&'static str>,
    frame_checked: bool,
    /// The scaler for (source format, width, height, output width, height).
    scaler: Option<(
        ff::format::Pixel,
        u32,
        u32,
        u32,
        u32,
        ff::software::scaling::Context,
    )>,
    /// The scaler's BGRA output, reused frame to frame.
    rgb: ff::frame::Video,
    /// Shared textures for D3D11VA frames (`gpu_frames`); `None` until the
    /// first one, and always with `gpu_frames` off.
    #[cfg(windows)]
    gpu_pool: Option<crate::gpu_frames::Pool>,
    #[cfg(windows)]
    gpu_frames: bool,
    /// Our own device for software-decoded frames (`gpu_frames::Uploader`):
    /// `None` until the first one, `Some(None)` when it can't be made.
    #[cfg(windows)]
    uploader: Option<Option<crate::gpu_frames::Uploader>>,
}

struct AudioTrack {
    time_base: ff::Rational,
    decoder: ff::decoder::Audio,
    resampler: ff::software::resampling::Context,
}

/// Read a (small) URL fully with FFmpeg's own I/O, so no second HTTP/TLS stack is needed.
fn fetch_playlist(url: &str) -> Option<String> {
    use std::ffi::CString;
    let path = url.split(['?', '#']).next()?;
    if let Some((_, extension)) = path.rsplit_once('.')
        && ["mp4", "m4v", "webm", "mov", "mkv", "mpd"]
            .iter()
            .any(|media| extension.eq_ignore_ascii_case(media))
    {
        return None;
    }
    unsafe {
        let c_url = CString::new(url).ok()?;
        let mut io = std::ptr::null_mut();
        if ff::ffi::avio_open2(
            &mut io,
            c_url.as_ptr(),
            ff::ffi::AVIO_FLAG_READ,
            std::ptr::null(),
            std::ptr::null_mut(),
        ) < 0
        {
            return None;
        }
        let mut out = Vec::new();
        let mut buf = [0u8; 16 * 1024];
        loop {
            let n = ff::ffi::avio_read(io, buf.as_mut_ptr(), buf.len() as i32);
            if n <= 0 {
                break;
            }
            let bytes = &buf[..n as usize];
            let bytes = if out.is_empty() {
                let header = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
                let header = header.trim_ascii_start();
                if !header.starts_with(b"#EXTM3U") {
                    ff::ffi::avio_closep(&mut io);
                    return None;
                }
                header
            } else {
                bytes
            };
            out.extend_from_slice(bytes);
        }
        ff::ffi::avio_closep(&mut io);
        String::from_utf8(out).ok()
    }
}

/// An HLS master playlist reduced to what we need.
struct Master {
    audio: Option<String>,
    /// (height, STREAM-INF line, absolute URI)
    variants: Vec<(u32, String, String)>,
    header: Vec<String>,
}

fn parse_master(url: &str, text: &str) -> Option<Master> {
    if !text.contains("#EXT-X-STREAM-INF") {
        return None;
    }
    let base = url.split('?').next().unwrap_or(url);
    let base = &base[..base.rfind('/').map_or(0, |i| i + 1)];
    let absolute = |uri: &str| {
        if uri.contains("://") {
            uri.to_string()
        } else {
            format!("{base}{uri}")
        }
    };
    let mut master = Master {
        audio: None,
        variants: Vec::new(),
        header: Vec::new(),
    };
    let mut pending: Option<String> = None;
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Some(info) = pending.take() {
            let height = info
                .split("RESOLUTION=")
                .nth(1)
                .and_then(|r| r.split([',', '\n']).next())
                .and_then(|r| r.split('x').nth(1))
                .and_then(|h| h.parse().ok())
                .unwrap_or(0);
            master.variants.push((height, info, absolute(line)));
        } else if line.starts_with("#EXT-X-STREAM-INF") {
            pending = Some(line.to_string());
        } else if line.starts_with("#EXT-X-MEDIA") && line.contains("TYPE=AUDIO") {
            let uri = line
                .split("URI=\"")
                .nth(1)
                .and_then(|r| r.split('"').next())
                .unwrap_or_default();
            master.audio = Some(line.replace(
                &format!("URI=\"{uri}\""),
                &format!("URI=\"{}\"", absolute(uri)),
            ));
        } else if line.starts_with("#EXTM3U")
            || line.starts_with("#EXT-X-VERSION")
            || line.starts_with("#EXT-X-INDEPENDENT")
        {
            master.header.push(line.to_string());
        }
    }
    master.variants.sort_by_key(|(h, _, _)| *h);
    (!master.variants.is_empty()).then_some(master)
}

/// Windows: FFmpeg's TLS (OpenSSL) has no CA store of its own. Export the
/// system's trusted roots to a PEM file and point OpenSSL at it
/// (`SSL_CERT_FILE`). Call once at startup, before any other thread runs.
///
/// Only the C runtime's copy of the environment gets the variable (OpenSSL
/// reads it with getenv); the process environment, which every child
/// process inherits (games, installers, 7-Zip, Legendary, ...), stays as the
/// user had it.
#[cfg(windows)]
pub fn prepare_tls(cache_dir: &std::path::Path) {
    use std::fmt::Write as _;
    if std::env::var_os("SSL_CERT_FILE").is_some() {
        return;
    }
    let certs = rustls_native_certs::load_native_certs();
    let mut pem = String::new();
    for cert in certs.certs {
        let encoded = base64_encode(cert.as_ref());
        pem.push_str("-----BEGIN CERTIFICATE-----\n");
        for line in encoded.as_bytes().chunks(64) {
            let _ = writeln!(pem, "{}", std::str::from_utf8(line).unwrap_or_default());
        }
        pem.push_str("-----END CERTIFICATE-----\n");
    }
    let path = cache_dir.join("ca-bundle.pem");
    if std::fs::create_dir_all(cache_dir).is_ok() && std::fs::write(&path, pem).is_ok() {
        // OpenSSL reads the C runtime's copy of the environment (getenv), which
        // SetEnvironmentVariableW (std::env::set_var) doesn't update.
        unsafe extern "C" {
            fn _putenv_s(name: *const std::ffi::c_char, value: *const std::ffi::c_char) -> i32;
        }
        let value = std::ffi::CString::new(path.to_string_lossy().as_bytes()).unwrap_or_default();
        // SAFETY: called on the main thread before workers start.
        unsafe {
            _putenv_s(c"SSL_CERT_FILE".as_ptr(), value.as_ptr());
            // _putenv_s also sets the process environment
            std::env::remove_var("SSL_CERT_FILE");
        }
    }
}

#[cfg(not(windows))]
pub fn prepare_tls(_cache_dir: &std::path::Path) {}

#[cfg(windows)]
fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (chunk[0] as u32) << 16
            | (*chunk.get(1).unwrap_or(&0) as u32) << 8
            | *chunk.get(2).unwrap_or(&0) as u32;
        out.push(TABLE[(n >> 18) as usize & 63] as char);
        out.push(TABLE[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

fn open_url(
    url: &str,
    shared: &Arc<Shared>,
    local_playlist: bool,
) -> Result<ff::format::context::Input, String> {
    let mut options = ff::Dictionary::new();
    options.set("probesize", "65536");
    options.set("analyzeduration", "500000");
    options.set("fpsprobesize", "0");
    // Never hang forever on a dead connection.
    options.set("rw_timeout", "10000000");
    if local_playlist {
        options.set(
            "protocol_whitelist",
            "file,http,https,tcp,tls,crypto,data,httpproxy",
        );
    }
    let flags = shared.clone();
    // Only a blocked packet read is interrupted by a new command.
    let interrupt = move || {
        flags.stop.load(Ordering::SeqCst)
            || (flags.reading.load(Ordering::SeqCst)
                && flags.command_pending.load(Ordering::SeqCst))
    };
    ff::format::input_with_interrupt_and_dictionary(&url, interrupt, options)
        .map_err(|e| format!("{url}: {e}"))
}

/// An HLS media playlist (one rendition), parsed so we can start at any segment.
struct MediaPlaylist {
    /// Header lines (version, target duration, absolute EXT-X-MAP init segment).
    header: Vec<String>,
    /// (start time, EXTINF line, absolute URI)
    segments: Vec<(f64, String, String)>,
}

impl MediaPlaylist {
    fn fetch(url: &str) -> Option<MediaPlaylist> {
        let text = fetch_playlist(url)?;
        let base = url.split('?').next().unwrap_or(url);
        let base = &base[..base.rfind('/').map_or(0, |i| i + 1)];
        let absolute = |uri: &str| {
            if uri.contains("://") {
                uri.to_string()
            } else {
                format!("{base}{uri}")
            }
        };
        let mut playlist = MediaPlaylist {
            header: Vec::new(),
            segments: Vec::new(),
        };
        let mut start = 0.0;
        let mut pending: Option<(String, f64)> = None;
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            if let Some(extinf) = line.strip_prefix("#EXTINF:") {
                let duration = extinf
                    .split(',')
                    .next()
                    .and_then(|d| d.parse().ok())
                    .unwrap_or(0.0);
                pending = Some((line.to_string(), duration));
            } else if !line.starts_with('#') {
                if let Some((extinf, duration)) = pending.take() {
                    playlist.segments.push((start, extinf, absolute(line)));
                    start += duration;
                }
            } else if let Some(map) = line.strip_prefix("#EXT-X-MAP:URI=\"") {
                let uri = map.split('"').next().unwrap_or_default();
                playlist
                    .header
                    .push(format!("#EXT-X-MAP:URI=\"{}\"", absolute(uri)));
            } else if !line.starts_with("#EXT-X-MEDIA-SEQUENCE")
                && !line.starts_with("#EXT-X-ENDLIST")
            {
                playlist.header.push(line.to_string());
            }
        }
        (!playlist.segments.is_empty()).then_some(playlist)
    }

    /// Write a playlist that starts at the segment containing `time`.
    /// Returns (path, start time of that segment).
    fn starting_at(&self, time: f64, tag: &str) -> Result<(String, f64), String> {
        let index = self
            .segments
            .iter()
            .rposition(|(start, _, _)| *start <= time + 1e-3)
            .unwrap_or(0);
        let mut lines = self.header.clone();
        lines.push(format!("#EXT-X-MEDIA-SEQUENCE:{index}"));
        for (_, extinf, uri) in &self.segments[index..] {
            lines.push(extinf.clone());
            lines.push(uri.clone());
        }
        lines.push("#EXT-X-ENDLIST".to_string());
        sweep_stale_playlists();
        // one file per open: the previous one is deleted once its input closes
        static OPENS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = OPENS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "{PLAYLIST_PREFIX}{}-{tag}-{n}.m3u8",
            std::process::id()
        ));
        std::fs::write(&path, lines.join("\n") + "\n").map_err(|e| e.to_string())?;
        Ok((path.to_string_lossy().into_owned(), self.segments[index].0))
    }

    /// Open FFmpeg on a playlist starting at `time`. Returns the input, the
    /// segment start and the playlist file, which FFmpeg keeps open (Windows
    /// can't delete it until then): the caller holds it in a [`TempPlaylist`]
    /// placed after the input, so it goes once the input has closed.
    fn open_at(
        &self,
        time: f64,
        tag: &str,
        shared: &Arc<Shared>,
    ) -> Result<(ff::format::context::Input, f64, TempPlaylist), String> {
        let (path, start) = self.starting_at(time, tag)?;
        let file = TempPlaylist(Some(path.clone().into()));
        let input = open_url(&path, shared, true)?;
        Ok((input, start, file))
    }
}

const PLAYLIST_PREFIX: &str = "hydra-video-";

/// A rewritten playlist in the temp folder, deleted when dropped.
struct TempPlaylist(Option<std::path::PathBuf>);

impl Drop for TempPlaylist {
    fn drop(&mut self) {
        if let Some(path) = self.0.take() {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Once per process: playlists left by runs that ended without dropping
/// their sessions (a crash, a kill) and are over a day old.
fn sweep_stale_playlists() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else {
            return;
        };
        let day = std::time::Duration::from_secs(24 * 60 * 60);
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if !(name.starts_with(PLAYLIST_PREFIX) && name.ends_with(".m3u8")) {
                continue;
            }
            let old = entry
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|age| age > day);
            if old {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    });
}

/// One FFmpeg input. For HLS, video and audio renditions are separate inputs,
/// and seeking never uses FFmpeg's HLS seek (unreliable on these fMP4
/// playlists): we reopen on a playlist that starts at the right segment and
/// drop decoded frames before the target.
struct Source {
    url: String,
    tag: &'static str,
    playlist: Option<MediaPlaylist>,
    input: ff::format::context::Input,
    /// After `input`: fields drop in order, so the file goes once FFmpeg
    /// has closed it.
    playlist_file: TempPlaylist,
    video: Option<(usize, ff::Rational)>,
    audio: Option<(usize, ff::Rational)>,
    read_to: f64,
    eof: bool,
    interrupted: bool,
}

impl Source {
    fn open(
        url: &str,
        tag: &'static str,
        shared: &Arc<Shared>,
        want_video: bool,
        want_audio: bool,
    ) -> Result<Source, String> {
        let playlist = MediaPlaylist::fetch(url);
        let (input, playlist_file) = match &playlist {
            Some(p) => {
                let (input, _, file) = p.open_at(0.0, tag, shared)?;
                (input, file)
            }
            None => (open_url(url, shared, false)?, TempPlaylist(None)),
        };
        Ok(Source::from_input(
            url,
            tag,
            playlist,
            input,
            playlist_file,
            want_video,
            want_audio,
        ))
    }

    fn from_input(
        url: &str,
        tag: &'static str,
        playlist: Option<MediaPlaylist>,
        input: ff::format::context::Input,
        playlist_file: TempPlaylist,
        want_video: bool,
        want_audio: bool,
    ) -> Source {
        let video = if want_video {
            input
                .streams()
                .best(ff::media::Type::Video)
                .map(|s| (s.index(), s.time_base()))
        } else {
            None
        };
        let audio = if want_audio {
            input
                .streams()
                .best(ff::media::Type::Audio)
                .map(|s| (s.index(), s.time_base()))
        } else {
            None
        };
        Source {
            url: url.to_string(),
            tag,
            playlist,
            input,
            playlist_file,
            video,
            audio,
            read_to: 0.0,
            eof: false,
            interrupted: false,
        }
    }

    fn params(&self, index: usize) -> Option<ff::codec::Parameters> {
        // clone() makes owned copies that can move to the decode thread.
        self.input.stream(index).map(|s| s.parameters().clone())
    }

    fn duration(&self) -> f64 {
        match &self.playlist {
            Some(p) => p.segments.last().map_or(0.0, |(start, extinf, _)| {
                start
                    + extinf
                        .trim_start_matches("#EXTINF:")
                        .split(',')
                        .next()
                        .and_then(|d| d.parse::<f64>().ok())
                        .unwrap_or(0.0)
            }),
            None => (self.input.duration() as f64 / f64::from(ff::ffi::AV_TIME_BASE)).max(0.0),
        }
    }

    fn seek(&mut self, target: f64, shared: &Arc<Shared>) -> Result<(), String> {
        match &self.playlist {
            Some(playlist) => {
                let (input, start, file) = playlist.open_at(target, self.tag, shared)?;
                // the old input closes here, then its playlist file goes
                self.input = input;
                self.playlist_file = file;
                self.read_to = start;
            }
            None => {
                let ts = (target * f64::from(ff::ffi::AV_TIME_BASE)) as i64;
                self.input.seek(ts, ..ts).map_err(|e| e.to_string())?;
                self.read_to = target;
            }
        }
        self.eof = false;
        self.interrupted = false;
        Ok(())
    }
}

fn pick_variant(master: &Master, wanted_height: u32) -> (u32, String) {
    master
        .variants
        .iter()
        .find(|(h, _, _)| *h >= wanted_height)
        .or(master.variants.last())
        .map(|(h, _, uri)| (*h, uri.clone()))
        .unwrap_or_default()
}

/// Audio playlist URI from the master's EXT-X-MEDIA line.
fn audio_uri(master: &Master) -> Option<String> {
    master
        .audio
        .as_ref()?
        .split("URI=\"")
        .nth(1)?
        .split('"')
        .next()
        .map(str::to_string)
}

fn tracks_of(sources: &[Source]) -> Option<TrackParams> {
    let video = sources
        .iter()
        .find_map(|s| s.video.and_then(|(i, tb)| s.params(i).map(|p| (p, tb))))?;
    let audio = sources
        .iter()
        .find_map(|s| s.audio.and_then(|(i, tb)| s.params(i).map(|p| (p, tb))));
    Some(TrackParams { video, audio })
}

/// Network read-ahead: keep this much demuxed (not yet decoded) media queued.
const READ_AHEAD_SECONDS: f64 = 15.0;

/// An end read this long before the stream's duration is a lost connection
/// (FFmpeg skips the HLS segments it can't download).
const EARLY_END_SECONDS: f64 = 5.0;

/// Demux thread: owns the network inputs, handles seeks and rendition
/// switches, and keeps READ_AHEAD_SECONDS of packets queued.
fn demux_loop(
    url: &str,
    shared: &Arc<Shared>,
    rx: &mpsc::Receiver<Command>,
    quality: u32,
    auto_height: u32,
) -> Result<(), String> {
    ff::init().map_err(|e| e.to_string())?;
    ff::log::set_level(ff::log::Level::Error);

    let opened = Instant::now();
    let master = fetch_playlist(url).and_then(|text| parse_master(url, &text));
    if let Some(m) = master.as_ref() {
        let mut heights: Vec<u32> = m.variants.iter().map(|v| v.0).filter(|h| *h > 0).collect();
        heights.sort_unstable_by(|a, b| b.cmp(a));
        heights.dedup();
        *shared.levels.lock().unwrap() = heights;
    }
    let mut sources = match master.as_ref() {
        Some(m) => {
            let (height, variant) =
                pick_variant(m, if quality > 0 { quality } else { auto_height });
            shared.active_height.store(height, Ordering::Relaxed);
            let separate_audio = audio_uri(m);
            let open_video =
                || Source::open(&variant, "video", shared, true, separate_audio.is_none());
            match separate_audio.as_deref() {
                Some(audio) => std::thread::scope(|scope| -> Result<Vec<Source>, String> {
                    let open_audio = std::thread::Builder::new()
                        .name("video-audio-open".into())
                        .spawn_scoped(scope, || Source::open(audio, "audio", shared, false, true))
                        .map_err(|error| error.to_string())?;
                    let video = open_video();
                    let audio = open_audio
                        .join()
                        .map_err(|_| "audio input thread panicked".to_string())?;
                    Ok(vec![video?, audio?])
                })?,
                None => vec![open_video()?],
            }
        }
        None => vec![Source::open(url, "file", shared, true, true)?],
    };
    let duration = sources.iter().map(Source::duration).fold(0.0, f64::max);
    *shared.duration.lock().unwrap() = duration;
    let mut generation = shared.generation.load(Ordering::SeqCst);
    let params = tracks_of(&sources).ok_or("no video stream")?;
    shared.packets.lock().unwrap().push_back(Item::Tracks {
        generation,
        params,
        skip_until: 0.0,
    });
    eprintln!(
        "video: opened {} in {:.0} ms ({} inputs, {} renditions available)",
        if master.is_some() { "HLS" } else { "file" },
        opened.elapsed().as_secs_f64() * 1000.0,
        sources.len(),
        master.as_ref().map_or(1, |m| m.variants.len())
    );
    let mut ended_pushed = false;
    let stats_enabled = std::env::var_os("HYDRA_VIDEO_STATS").is_some();
    let (mut stats_at, mut cpu_at) = (Instant::now(), thread_cpu_seconds());

    loop {
        if shared.stop.load(Ordering::SeqCst) {
            return Ok(());
        }
        if stats_enabled && stats_at.elapsed() >= Duration::from_secs(5) {
            let wall = stats_at.elapsed().as_secs_f64();
            eprintln!(
                "video stats: demux/network thread {:.1}% of a core",
                (thread_cpu_seconds() - cpu_at) / wall * 100.0
            );
            (stats_at, cpu_at) = (Instant::now(), thread_cpu_seconds());
        }

        // Commands: only the last seek / rendition request matters.
        if shared.command_pending.swap(false, Ordering::SeqCst) {
            let mut target = None;
            let mut new_height = None;
            while let Ok(command) = rx.try_recv() {
                match command {
                    Command::Seek(t) => target = Some(t),
                    Command::Quality(h) => new_height = Some(h),
                }
            }
            let target = target.unwrap_or_else(|| shared.clock.lock().unwrap().now());
            let mut tracks_changed = false;
            if let (Some(h), Some(m)) = (new_height, master.as_ref()) {
                let (height, variant) = pick_variant(m, h.max(1));
                let has_audio = sources[0].audio.is_some();
                sources[0] = Source::open(&variant, "video", shared, true, has_audio)?;
                shared.active_height.store(height, Ordering::Relaxed);
                tracks_changed = true;
            }
            let mut failed = None;
            for source in sources.iter_mut() {
                if source.playlist.is_none() && (source.interrupted || source.eof) {
                    // A progressive file reader that was interrupted: start fresh.
                    let (want_video, want_audio) = (source.video.is_some(), source.audio.is_some());
                    *source = Source::open(
                        &source.url.clone(),
                        source.tag,
                        shared,
                        want_video,
                        want_audio,
                    )?;
                }
                if let Err(err) = source.seek(target, shared) {
                    failed = Some(err);
                }
            }
            if let Some(err) = failed {
                if shared.command_pending.load(Ordering::SeqCst) {
                    continue; // superseded by a newer command
                }
                return Err(err);
            }
            generation = shared.generation.load(Ordering::SeqCst);
            let skip_until = target - 0.02;
            let item = match tracks_changed.then(|| tracks_of(&sources)).flatten() {
                Some(params) => Item::Tracks {
                    generation,
                    params,
                    skip_until,
                },
                None => Item::Flush {
                    generation,
                    skip_until,
                },
            };
            let mut packets = shared.packets.lock().unwrap();
            packets.clear();
            packets.push_back(item);
            drop(packets);
            *shared.buffered_to.lock().unwrap() = target;
            ended_pushed = false;
            continue;
        }

        // Read from whichever input is furthest behind, up to the read-ahead.
        let now = shared.clock.lock().unwrap().now();
        let next = sources
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.eof && s.read_to - now < READ_AHEAD_SECONDS)
            .min_by(|a, b| a.1.read_to.total_cmp(&b.1.read_to))
            .map(|(i, _)| i);
        let Some(i) = next.filter(|_| shared.packets.lock().unwrap().len() < 8192) else {
            if !ended_pushed && sources.iter().all(|s| s.eof) {
                ended_pushed = true;
                *shared.buffered_to.lock().unwrap() = duration;
                shared
                    .packets
                    .lock()
                    .unwrap()
                    .push_back(Item::End { generation });
            }
            std::thread::sleep(Duration::from_millis(5));
            continue;
        };

        let source = &mut sources[i];
        let mut packet = ff::Packet::empty();
        shared.reading.store(true, Ordering::SeqCst);
        let result = packet.read(&mut source.input);
        shared.reading.store(false, Ordering::SeqCst);
        match result {
            Ok(()) => {
                let index = packet.stream();
                let kind = match (source.video, source.audio) {
                    (Some((v, tb)), _) if v == index => Some((true, tb)),
                    (_, Some((a, tb))) if a == index => Some((false, tb)),
                    _ => None,
                };
                let Some((video, time_base)) = kind else {
                    continue;
                };
                if let Some(ts) = packet.pts().or(packet.dts()) {
                    source.read_to = source.read_to.max(ts as f64 * f64::from(time_base));
                }
                let buffered = sources
                    .iter()
                    .map(|s| if s.eof { duration } else { s.read_to })
                    .fold(f64::MAX, f64::min);
                *shared.buffered_to.lock().unwrap() = buffered;
                shared.packets.lock().unwrap().push_back(Item::Packet {
                    generation,
                    video,
                    packet,
                });
            }
            Err(ff::Error::Eof)
                if source.playlist.is_some()
                    && source.read_to + EARLY_END_SECONDS < source.duration()
                    && !shared.command_pending.load(Ordering::SeqCst) =>
            {
                return Err(format!(
                    "{} ended early at {:.1}s of {:.1}s",
                    source.tag,
                    source.read_to,
                    source.duration()
                ));
            }
            Err(ff::Error::Eof) => source.eof = true,
            Err(_) if shared.command_pending.load(Ordering::SeqCst) => source.interrupted = true,
            Err(ff::Error::Other { errno }) if errno == ff::ffi::EAGAIN => {
                std::thread::sleep(Duration::from_millis(2))
            }
            Err(err) => return Err(err.to_string()),
        }
    }
}

fn build_video(
    params: &(ff::codec::Parameters, ff::Rational),
    shared: &Shared,
) -> Option<VideoTrack> {
    let mut ctx = ff::codec::context::Context::from_parameters(params.0.clone()).ok()?;
    // HYDRA_VIDEO_SOFTWARE=1: never try the hardware decoders (testing the fallback).
    let hardware = if std::env::var_os("HYDRA_VIDEO_SOFTWARE").is_some() {
        None
    } else {
        attach_hardware(&mut ctx)
    };
    let mut decoder = ctx.decoder().video().ok()?;
    if shared.thin && !(cfg!(windows) && hardware.is_some()) {
        thin_out(&mut decoder, shared);
    }
    *shared.decoder.lock().unwrap() = hardware.map_or("software".to_string(), |h| h.to_string());
    if shared.active_height.load(Ordering::Relaxed) == 0 {
        shared
            .active_height
            .store(decoder.height(), Ordering::Relaxed);
    }
    Some(VideoTrack {
        time_base: params.1,
        decoder,
        hardware,
        frame_checked: false,
        scaler: None,
        rgb: ff::frame::Video::empty(),
        #[cfg(windows)]
        gpu_pool: None,
        #[cfg(windows)]
        gpu_frames: !CPU_FRAMES.load(Ordering::Relaxed)
            && std::env::var_os("HYDRA_VIDEO_CPU_FRAMES").is_none(),
        #[cfg(windows)]
        uploader: None,
    })
}

/// Decodes only the reference frames from here on (`Session::open_silent`).
fn thin_out(decoder: &mut ff::decoder::Video, shared: &Shared) {
    decoder.skip_frame(ff::Discard::NonReference);
    shared.thinned.store(true, Ordering::Relaxed);
}

fn build_audio(
    params: &(ff::codec::Parameters, ff::Rational),
    shared: &Shared,
) -> Option<AudioTrack> {
    let decoder = ff::codec::context::Context::from_parameters(params.0.clone())
        .ok()?
        .decoder()
        .audio()
        .ok()?;
    let layout = if shared.out_channels >= 2 {
        ff::ChannelLayout::STEREO
    } else {
        ff::ChannelLayout::MONO
    };
    let resampler = ff::software::resampling::Context::get(
        decoder.format(),
        decoder.channel_layout(),
        decoder.rate(),
        ff::format::Sample::F32(ff::format::sample::Type::Packed),
        layout,
        shared.out_rate,
    )
    .ok()?;
    Some(AudioTrack {
        time_base: params.1,
        decoder,
        resampler,
    })
}

/// CPU time used by the calling thread, in seconds.
#[cfg(unix)]
fn thread_cpu_seconds() -> f64 {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut ts) };
    ts.tv_sec as f64 + ts.tv_nsec as f64 / 1e9
}

/// CPU time used by the calling thread, in seconds.
#[cfg(windows)]
fn thread_cpu_seconds() -> f64 {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};
    let zero = || FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut created, mut exited, mut kernel, mut user) = (zero(), zero(), zero(), zero());
    unsafe {
        GetThreadTimes(
            GetCurrentThread(),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        )
    };
    let ticks = |t: FILETIME| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f64;
    // FILETIME counts 100 ns intervals.
    (ticks(kernel) + ticks(user)) / 1e7
}

/// `HYDRA_VIDEO_STATS=1`: log decode-thread CPU and per-frame cost every 5s.
struct Stats {
    enabled: bool,
    since: Instant,
    cpu_at: f64,
    frames: u32,
    /// Of `frames`, those kept on the GPU (`gpu_frames`).
    gpu_frames: u32,
    convert_seconds: f64,
}

impl Stats {
    fn new() -> Self {
        Stats {
            enabled: std::env::var_os("HYDRA_VIDEO_STATS").is_some(),
            since: Instant::now(),
            cpu_at: thread_cpu_seconds(),
            frames: 0,
            gpu_frames: 0,
            convert_seconds: 0.0,
        }
    }
    fn report(&mut self, shared: &Shared) {
        if !self.enabled || self.since.elapsed() < Duration::from_secs(5) {
            return;
        }
        let wall = self.since.elapsed().as_secs_f64();
        let cpu = thread_cpu_seconds() - self.cpu_at;
        let now = shared.clock.lock().unwrap().now();
        let (queued, offset) = {
            let queue = shared.audio.lock().unwrap();
            let per_second = shared.out_rate as f64 * shared.out_channels as f64;
            (
                queue.samples.len() as f64 / per_second,
                (queue.front_pts - now) * 1000.0,
            )
        };
        eprintln!(
            "video stats: audio {:.2}s queued, next sample {:+.0} ms vs clock ({} Hz x{})",
            queued, offset, shared.out_rate, shared.out_channels
        );
        eprintln!(
            "video stats: {}p {} | {:.1} fps decoded ({} on the GPU) | decode thread {:.1}% of a core | download+convert {:.2} ms/frame",
            shared.active_height.load(Ordering::Relaxed),
            shared.decoder.lock().unwrap(),
            self.frames as f64 / wall,
            self.gpu_frames,
            cpu / wall * 100.0,
            if self.frames > 0 {
                self.convert_seconds / self.frames as f64 * 1000.0
            } else {
                0.0
            },
        );
        *self = Stats {
            enabled: true,
            since: Instant::now(),
            cpu_at: thread_cpu_seconds(),
            frames: 0,
            gpu_frames: 0,
            convert_seconds: 0.0,
        };
    }
}

/// The next packet or command to handle. Each stream is pulled on its own,
/// as Chromium's renderers pull a demuxer's streams: with the video frames
/// full only the next audio packet, with the audio full only the next video
/// packet (the other stream's packets stay queued, in order). Before, the
/// frame queue grew to three times its size while the audio caught up.
/// Never past a command (tracks, flush, end), so their order holds.
fn next_item(packets: &mut VecDeque<Item>, video_full: bool, audio_full: bool) -> Option<Item> {
    if video_full && audio_full {
        return None;
    }
    // a command first, or neither stream full: in order
    if !video_full && !audio_full || !matches!(packets.front(), Some(Item::Packet { .. })) {
        return packets.pop_front();
    }
    let index = packets
        .iter()
        .take_while(|item| matches!(item, Item::Packet { .. }))
        .position(|item| matches!(item, Item::Packet { video, .. } if *video == audio_full))?;
    packets.remove(index)
}

/// Seconds of audio queued past the playback clock. Samples the clock has
/// passed are dropped first, as the output callback does: without an
/// output device nothing else would, and the queue grew for the whole
/// trailer (24 s queued after 30 s here).
fn audio_ahead(shared: &Shared, generation: u64) -> f64 {
    let now = shared.clock.lock().unwrap().now();
    let mut queue = shared.audio.lock().unwrap();
    if queue.generation != generation || queue.samples.is_empty() {
        return 0.0;
    }
    let per_second = shared.out_rate as f64 * shared.out_channels as f64;
    let channels = shared.out_channels.max(1) as usize;
    if queue.front_pts < now - AUDIO_SYNC_TOLERANCE {
        let behind = ((now - queue.front_pts) * per_second) as usize / channels * channels;
        let drop = behind.min(queue.samples.len());
        queue.samples.drain(..drop);
        queue.front_pts += drop as f64 / per_second;
    }
    queue.front_pts + queue.samples.len() as f64 / per_second - now
}

/// Decode thread: turns queued packets into RGB frames and audio samples.
fn decode_thread(shared: &Arc<Shared>) {
    let mut video: Option<VideoTrack> = None;
    let mut audio: Option<AudioTrack> = None;
    let mut generation = u64::MAX;
    let mut skip_until = 0.0_f64;
    let mut decoded = ff::frame::Video::empty();
    let mut sound = ff::frame::Audio::empty();
    let mut resampled = ff::frame::Audio::empty();
    let mut stats = Stats::new();

    while !shared.stop.load(Ordering::SeqCst) {
        stats.report(shared);

        let video_full = queue_full(&shared.frames.lock().unwrap());
        let audio_full = audio.is_none() || audio_ahead(shared, generation) >= AUDIO_AHEAD_SECONDS;
        if video_full && audio_full {
            std::thread::sleep(Duration::from_millis(3));
            continue;
        }

        let Some(item) = next_item(&mut shared.packets.lock().unwrap(), video_full, audio_full)
        else {
            std::thread::sleep(Duration::from_millis(3));
            continue;
        };
        match item {
            Item::Tracks {
                generation: g,
                params,
                skip_until: s,
            } => {
                video = build_video(&params.video, shared);
                audio = params.audio.as_ref().and_then(|a| build_audio(a, shared));
                (generation, skip_until) = (g, s);
                reset_outputs(shared, generation);
            }
            Item::Flush {
                generation: g,
                skip_until: s,
            } => {
                if let Some(track) = video.as_mut() {
                    track.decoder.flush();
                }
                if let Some(track) = audio.as_mut() {
                    track.decoder.flush();
                }
                (generation, skip_until) = (g, s);
                reset_outputs(shared, generation);
            }
            Item::Packet { generation: g, .. } if g != generation => {}
            // the open or seek failed: nothing of this generation to drain
            Item::End { generation: g } if g != generation => {
                shared.eof.store(g, Ordering::SeqCst);
            }
            Item::Packet {
                video: true,
                packet,
                ..
            } => {
                if let Some(track) = video.as_mut()
                    && track.decoder.send_packet(&packet).is_ok()
                {
                    drain_video(
                        track,
                        &mut decoded,
                        shared,
                        generation,
                        skip_until,
                        &mut stats,
                    );
                }
            }
            Item::Packet { packet, .. } => {
                if let Some(track) = audio.as_mut()
                    && track.decoder.send_packet(&packet).is_ok()
                {
                    drain_audio(
                        track,
                        &mut sound,
                        &mut resampled,
                        shared,
                        generation,
                        skip_until,
                    );
                }
            }
            Item::End { .. } => {
                if let Some(track) = video.as_mut() {
                    let _ = track.decoder.send_eof();
                    drain_video(
                        track,
                        &mut decoded,
                        shared,
                        generation,
                        skip_until,
                        &mut stats,
                    );
                }
                shared.eof.store(generation, Ordering::SeqCst);
            }
        }
    }
}

/// The decoded queue is full: `MAX_FRAMES`, or more of a high frame rate
/// video until they span `MIN_AHEAD_SECONDS`.
fn queue_full(frames: &VecDeque<Frame>) -> bool {
    if frames.len() < MAX_FRAMES {
        return false;
    }
    if frames.len() >= MAX_FAST_FRAMES {
        return true;
    }
    match (frames.front(), frames.back()) {
        (Some(first), Some(last)) => last.pts - first.pts >= MIN_AHEAD_SECONDS,
        _ => true,
    }
}

fn reset_outputs(shared: &Shared, generation: u64) {
    let mut queue = shared.audio.lock().unwrap();
    queue.samples.clear();
    queue.generation = generation;
}

fn drain_audio(
    track: &mut AudioTrack,
    sound: &mut ff::frame::Audio,
    resampled: &mut ff::frame::Audio,
    shared: &Shared,
    generation: u64,
    skip_until: f64,
) {
    let stereo = shared.out_channels.min(2) as usize;
    while track.decoder.receive_frame(sound).is_ok() {
        let Some(pts) = seconds(sound.timestamp().or(sound.pts()), track.time_base) else {
            continue;
        };
        if pts < skip_until || track.resampler.run(sound, resampled).is_err() {
            continue;
        }
        let bytes = &resampled.data(0)[..resampled.samples() * stereo * 4];
        let mut queue = shared.audio.lock().unwrap();
        if queue.generation != generation {
            continue;
        }
        if queue.samples.is_empty() {
            queue.front_pts = pts;
        }
        let channels = shared.out_channels as usize;
        for chunk in bytes.chunks_exact(4 * stereo) {
            let left = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            let right = if stereo == 2 {
                f32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]])
            } else {
                left
            };
            // Stereo into however many channels the device has.
            for c in 0..channels {
                queue
                    .samples
                    .push_back(if c % 2 == 0 { left } else { right });
            }
        }
    }
}

fn drain_video(
    track: &mut VideoTrack,
    decoded: &mut ff::frame::Video,
    shared: &Shared,
    generation: u64,
    skip_until: f64,
    stats: &mut Stats,
) {
    while track.decoder.receive_frame(decoded).is_ok() {
        let Some(pts) = seconds(decoded.timestamp().or(decoded.pts()), track.time_base) else {
            continue;
        };
        if !track.frame_checked {
            track.frame_checked = true;
            // SAFETY: a decoded frame; hw_frames_ctx is set only on GPU frames.
            let on_gpu = unsafe { !(*decoded.as_ptr()).hw_frames_ctx.is_null() };
            if let Some(name) = track.hardware.filter(|_| !on_gpu) {
                log::info!("video: {name} can't decode this stream, decoding in software");
                *shared.decoder.lock().unwrap() = format!("software ({name} can't decode it)");
                if shared.thin {
                    thin_out(&mut track.decoder, shared);
                }
            }
        }
        if pts < skip_until {
            continue; // decoding forward from the keyframe to an exact seek target
        }
        let started = Instant::now();
        #[cfg(windows)]
        if track.gpu_frames
            && let Some(gpu) = crate::gpu_frames::share(&mut track.gpu_pool, decoded)
        {
            stats.frames += 1;
            stats.gpu_frames += 1;
            stats.convert_seconds += started.elapsed().as_secs_f64();
            if shared.generation.load(Ordering::SeqCst) == generation {
                shared.frames.lock().unwrap().push_back(Frame {
                    pts,
                    generation,
                    picture: Picture::Gpu(gpu),
                });
            }
            continue;
        }
        let frame = download(std::mem::replace(decoded, ff::frame::Video::empty()));
        // Decoded in software (or a GPU frame that couldn't be shared): its
        // planes go up as NV12, still drawn by the renderer's shader.
        #[cfg(windows)]
        if track.gpu_frames
            && let Some(uploader) = track
                .uploader
                .get_or_insert_with(crate::gpu_frames::Uploader::new)
            && let Some(gpu) = uploader.upload(&frame)
        {
            stats.frames += 1;
            stats.gpu_frames += 1;
            stats.convert_seconds += started.elapsed().as_secs_f64();
            if shared.generation.load(Ordering::SeqCst) == generation {
                shared.frames.lock().unwrap().push_back(Frame {
                    pts,
                    generation,
                    picture: Picture::Gpu(gpu),
                });
            }
            continue;
        }
        let (format, src_w, src_h) = (frame.format(), frame.width(), frame.height());
        let (width, height) = fit_size(src_w, src_h, shared.fit.load(Ordering::Relaxed));
        if track.scaler.as_ref().is_none_or(|(f, sw, sh, w, h, _)| {
            (*f, *sw, *sh, *w, *h) != (format, src_w, src_h, width, height)
        }) {
            match ff::software::scaling::Context::get(
                format,
                src_w,
                src_h,
                ff::format::Pixel::BGRA,
                width,
                height,
                ff::software::scaling::Flags::BILINEAR,
            ) {
                Ok(scaler) => {
                    track.scaler = Some((format, src_w, src_h, width, height, scaler));
                    track.rgb = ff::frame::Video::empty();
                }
                Err(_) => continue,
            }
        }
        let Some((_, _, _, _, _, scaler)) = track.scaler.as_mut() else {
            continue;
        };
        let rgb = &mut track.rgb;
        if scaler.run(&frame, rgb).is_err() {
            continue;
        }
        let mut pixels = image::RgbaImage::new(width, height);
        let stride = rgb.stride(0);
        let row = width as usize * 4;
        let src = rgb.data(0);
        let dst: &mut [u8] = &mut pixels;
        for y in 0..height as usize {
            dst[y * row..(y + 1) * row].copy_from_slice(&src[y * stride..y * stride + row]);
        }
        stats.frames += 1;
        stats.convert_seconds += started.elapsed().as_secs_f64();
        if shared.generation.load(Ordering::SeqCst) == generation {
            shared.frames.lock().unwrap().push_back(Frame {
                pts,
                generation,
                picture: Picture::Pixels(pixels),
            });
        }
    }
}

/// The output size for a `src_w` x `src_h` frame drawn in the box `fit`
/// (`Shared::fit`): scaled down to fit it, the aspect kept, never up.
fn fit_size(src_w: u32, src_h: u32, fit: u64) -> (u32, u32) {
    let (fw, fh) = ((fit >> 32) as u32, fit as u32);
    if fw == 0 || fh == 0 || (src_w <= fw && src_h <= fh) {
        return (src_w, src_h);
    }
    let k = (f64::from(fw) / f64::from(src_w)).min(f64::from(fh) / f64::from(src_h));
    (
        ((f64::from(src_w) * k).round() as u32).max(1),
        ((f64::from(src_h) * k).round() as u32).max(1),
    )
}

// ---- seek preview ----------------------------------------------------------

/// The seek preview's storyboard: frames at this many points across the
/// video.
pub const STORYBOARD_FRAMES: usize = 50;
/// The width of a storyboard frame (the frames keep the video's aspect
/// ratio).
pub const STORYBOARD_FRAME_WIDTH: u32 = 400;
/// A frame that takes longer than this is skipped.
const STORYBOARD_SEEK_TIMEOUT: Duration = Duration::from_secs(4);

/// The gallery video player's seek preview: a second, silent input on a small
/// rendition seeks to STORYBOARD_FRAMES points (the middle of each slice)
/// and keeps one frame at each, the hovered slice first. Dropping it stops
/// the thread.
pub struct Storyboard {
    shared: Arc<Shared>,
    /// The slice under the pointer (-1: none).
    requested: Arc<AtomicI64>,
    ready: Arc<Mutex<Vec<(usize, image::RgbaImage)>>>,
}

impl Drop for Storyboard {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
    }
}

impl Storyboard {
    pub fn open(url: String) -> Storyboard {
        let shared = Arc::new(Shared {
            frames: Mutex::new(VecDeque::new()),
            audio: Mutex::new(AudioQueue {
                samples: VecDeque::new(),
                front_pts: 0.0,
                generation: 0,
            }),
            clock: Mutex::new(Clock {
                pts: 0.0,
                since: None,
            }),
            generation: AtomicU64::new(0),
            stop: AtomicBool::new(false),
            eof: AtomicU64::new(u64::MAX),
            duration: Mutex::new(0.0),
            buffered_to: Mutex::new(0.0),
            active_height: AtomicU32::new(0),
            volume: AtomicU32::new(0),
            out_rate: 48_000,
            out_channels: 2,
            decoder: Mutex::new(String::new()),
            error: AtomicU64::new(u64::MAX),
            packets: Mutex::new(VecDeque::new()),
            command_pending: AtomicBool::new(false),
            reading: AtomicBool::new(false),
            levels: Mutex::new(Vec::new()),
            fit: AtomicU64::new(0),
            thin: false,
            thinned: AtomicBool::new(false),
        });
        let requested = Arc::new(AtomicI64::new(-1));
        let ready = Arc::new(Mutex::new(Vec::new()));
        let (thread_shared, thread_requested, thread_ready) =
            (shared.clone(), requested.clone(), ready.clone());
        let _ = std::thread::Builder::new()
            .name("video-storyboard".into())
            .spawn(move || {
                if let Err(err) =
                    storyboard_loop(&url, &thread_shared, &thread_requested, &thread_ready)
                    && !thread_shared.stop.load(Ordering::SeqCst)
                {
                    log::info!("video storyboard: {err}");
                }
            });
        Storyboard {
            shared,
            requested,
            ready,
        }
    }

    /// The slice at `ratio` (0..1) of the video is captured next.
    pub fn request(&self, ratio: f64) {
        self.requested
            .store(storyboard_index(ratio) as i64, Ordering::SeqCst);
    }

    /// Frames captured since the last call: (slice, BGRA pixels).
    pub fn take_ready(&self) -> Vec<(usize, image::RgbaImage)> {
        std::mem::take(&mut *self.ready.lock().unwrap())
    }
}

/// The slice that holds `ratio` (0..1) of the video.
pub fn storyboard_index(ratio: f64) -> usize {
    ((ratio.max(0.0) * STORYBOARD_FRAMES as f64).floor() as usize).min(STORYBOARD_FRAMES - 1)
}

/// The captured slice closest to `ratio`, the earlier one first at the same
/// distance.
pub fn storyboard_nearest(ratio: f64, captured: &[bool]) -> Option<usize> {
    let index = storyboard_index(ratio);
    (0..STORYBOARD_FRAMES).find_map(|distance| {
        [index.checked_sub(distance), Some(index + distance)]
            .into_iter()
            .flatten()
            .find(|&i| captured.get(i).copied().unwrap_or(false))
    })
}

fn storyboard_loop(
    url: &str,
    shared: &Arc<Shared>,
    requested: &AtomicI64,
    ready: &Mutex<Vec<(usize, image::RgbaImage)>>,
) -> Result<(), String> {
    ff::init().map_err(|e| e.to_string())?;
    // the smallest rendition that still fills a 400px wide frame
    let master = fetch_playlist(url).and_then(|text| parse_master(url, &text));
    let source_url = match master.as_ref() {
        Some(m) => pick_variant(m, 240).1,
        None => url.to_string(),
    };
    let mut source = Source::open(&source_url, "storyboard", shared, true, false)?;
    let duration = source.duration();
    if duration <= 0.0 {
        return Err("no duration".into());
    }
    let (stream, time_base) = source.video.ok_or("no video stream")?;
    let params = source.params(stream).ok_or("no video parameters")?;
    let mut decoder = ff::codec::context::Context::from_parameters(params)
        .map_err(|e| e.to_string())?
        .decoder()
        .video()
        .map_err(|e| e.to_string())?;
    let mut captured = [false; STORYBOARD_FRAMES];
    let mut skipped = [false; STORYBOARD_FRAMES];
    let mut cursor = 0usize;
    let mut scaler: Option<(ff::format::Pixel, u32, u32, ff::software::scaling::Context)> = None;
    loop {
        if shared.stop.load(Ordering::SeqCst) {
            return Ok(());
        }
        // the requested slice, else the next missing one
        let wanted = requested.load(Ordering::SeqCst);
        let index = match usize::try_from(wanted) {
            Ok(i) if i < STORYBOARD_FRAMES && !captured[i] && !skipped[i] => i,
            _ => match (0..STORYBOARD_FRAMES)
                .map(|step| (cursor + step) % STORYBOARD_FRAMES)
                .find(|&i| !captured[i] && !skipped[i])
            {
                Some(i) => i,
                None => return Ok(()),
            },
        };
        let target = (index as f64 + 0.5) / STORYBOARD_FRAMES as f64 * duration;
        let started = Instant::now();
        let mut frame = None;
        if source.seek(target, shared).is_ok() {
            decoder.flush();
            let mut decoded = ff::frame::Video::empty();
            'read: for (packet_stream, packet) in source.input.packets() {
                if shared.stop.load(Ordering::SeqCst) || started.elapsed() > STORYBOARD_SEEK_TIMEOUT
                {
                    break;
                }
                if packet_stream.index() != stream || decoder.send_packet(&packet).is_err() {
                    continue;
                }
                while decoder.receive_frame(&mut decoded).is_ok() {
                    let pts = seconds(decoded.timestamp().or(decoded.pts()), time_base);
                    // decode forward from the keyframe to the slice's middle
                    if pts.is_none_or(|p| p + 0.05 >= target) {
                        frame = Some(std::mem::replace(&mut decoded, ff::frame::Video::empty()));
                        break 'read;
                    }
                }
            }
        }
        let Some(frame) = frame else {
            skipped[index] = true;
            continue;
        };
        let (format, width, height) = (frame.format(), frame.width(), frame.height());
        if width == 0 || height == 0 {
            skipped[index] = true;
            continue;
        }
        let out_w = STORYBOARD_FRAME_WIDTH;
        let out_h = ((u64::from(out_w) * u64::from(height)) / u64::from(width)).max(1) as u32;
        if scaler
            .as_ref()
            .is_none_or(|(f, w, h, _)| (*f, *w, *h) != (format, width, height))
        {
            let context = ff::software::scaling::Context::get(
                format,
                width,
                height,
                ff::format::Pixel::BGRA,
                out_w,
                out_h,
                ff::software::scaling::Flags::BILINEAR,
            )
            .map_err(|e| e.to_string())?;
            scaler = Some((format, width, height, context));
        }
        let Some((_, _, _, context)) = scaler.as_mut() else {
            continue;
        };
        let mut bgra = ff::frame::Video::empty();
        if context.run(&frame, &mut bgra).is_err() {
            skipped[index] = true;
            continue;
        }
        let mut pixels = image::RgbaImage::new(out_w, out_h);
        let (stride, row) = (bgra.stride(0), out_w as usize * 4);
        let src = bgra.data(0);
        let dst: &mut [u8] = &mut pixels;
        for y in 0..out_h as usize {
            dst[y * row..(y + 1) * row].copy_from_slice(&src[y * stride..y * stride + row]);
        }
        captured[index] = true;
        cursor = (index + 1) % STORYBOARD_FRAMES;
        ready.lock().unwrap().push((index, pixels));
    }
}
