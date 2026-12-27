//! Video playback (Steam trailers and any FFmpeg-readable URL/file).
//!
//! - Steam's HLS streams are downloaded by segment and kept (`hls`,
//!   `streamed`); a decode thread decodes H.264 with the platform's hardware decoder
//!   (VideoToolbox / D3D11VA / DXVA2 / VAAPI / VDPAU; software fallback), and
//!   convert frames to BGRA (GPUI's atlas format) on that thread, so the UI
//!   thread only wraps them. On Windows, D3D11VA frames stay on the GPU
//!   instead: they are copied into shared NV12 textures the renderer samples
//!   directly (`gpu_frames`; `use_cpu_frames` and
//!   `HYDRA_VIDEO_CPU_FRAMES=1` turn that off).
//! - Audio is resampled to the output device format and played through cpal.
//! - On the UI thread a presenter follows the playback clock (time, buffering,
//!   end, quality) and shows the frames that are due; where a thread of their
//!   own can show them, it does while playback runs steadily (`feed`).
//!
//! Everything here is the same code on macOS, Windows and Linux; only the list
//! of hardware decoders to try differs.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use ffmpeg_next as ff;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant};

use crate::priority::Raised;

mod feed;
mod streamed;

pub use feed::{CanShow, Feed, Shown};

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
const AUDIO_LOW_SECONDS: f64 = 0.5;
const REFILL_SECONDS: f64 = 1.5;
const REFILL_LIMIT: Duration = Duration::from_secs(4);
const DRY_GRACE: Duration = Duration::from_millis(120);
const LATE_SECONDS: f64 = 0.25;
const STARVED_SECONDS: f64 = 0.2;
const START_SECONDS: f64 = 0.5;
const START_MARGIN_SECONDS: f64 = 0.3;
const BUSY_START_MARGIN_SECONDS: f64 = 1.0;
const UNANSWERED_SECONDS: f64 = 5.0;
const ROOMY_UNANSWERED_SECONDS: f64 = 2.8;
const PRELOADED_SEGMENTS: usize = 3;
const PRELOADED_NEXT_SEGMENTS: usize = 2;
const SETTLE_CHECK: Duration = Duration::from_millis(250);
const SETTLE_LIMIT: Duration = Duration::from_secs(120);
const OPEN_LIMIT: Duration = Duration::from_secs(20);
const STREAM_REFILL_LIMIT: Duration = Duration::from_secs(10);
const END_MARGIN_SECONDS: f64 = 0.1;
const JUST_AFTER_SECONDS: f64 = 1e-3;
const QUEUE_WAIT: Duration = Duration::from_millis(100);
const MIN_FULL_WAIT_SECONDS: f64 = 0.01;
const MAX_FULL_WAIT_SECONDS: f64 = 1.0;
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

#[cfg(windows)]
pub(crate) fn hands_over_textures() -> bool {
    !CPU_FRAMES.load(Ordering::Relaxed) && std::env::var_os("HYDRA_VIDEO_CPU_FRAMES").is_none()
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
    fn playing_at(&self) -> Option<f64> {
        self.running().then(|| self.now())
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

#[derive(Default)]
struct Signal {
    count: Mutex<u64>,
    changed: Condvar,
}

impl Signal {
    fn seen(&self) -> u64 {
        *self.count.lock().unwrap()
    }

    fn notify(&self) {
        *self.count.lock().unwrap() += 1;
        self.changed.notify_all();
    }

    fn wait(&self, seen: u64, timeout: Duration) {
        let count = self.count.lock().unwrap();
        let _ = self
            .changed
            .wait_timeout_while(count, timeout, |count| *count == seen);
    }
}

struct Arrival {
    is_whole: bool,
    is_slow: bool,
    left: Option<f64>,
    ahead: f64,
    end: f64,
    expected: f64,
}

fn will_last(arrivals: &[Arrival], is_roomy: bool) -> bool {
    let Some(first) = arrivals.iter().position(|arrival| !arrival.is_whole) else {
        return arrivals.last().is_none_or(|last| last.end >= START_SECONDS);
    };
    let (margin, unasked, unanswered) = if is_roomy {
        (
            START_MARGIN_SECONDS,
            REFILL_SECONDS,
            ROOMY_UNANSWERED_SECONDS,
        )
    } else {
        let expected = arrivals[first].expected;
        (
            BUSY_START_MARGIN_SECONDS,
            expected.max(REFILL_SECONDS),
            UNANSWERED_SECONDS,
        )
    };
    arrivals
        .iter()
        .enumerate()
        .skip(first)
        .all(|(at, arrival)| {
            let ahead = arrival.ahead;
            match (arrival.left, arrival.is_slow) {
                _ if arrival.is_whole => true,
                (Some(left), true) => left + START_MARGIN_SECONDS < ahead,
                (Some(left), false) => left + margin < ahead,
                (None, true) => ahead >= unanswered,
                (None, false) => at > first || ahead >= unasked,
            }
        })
}

#[derive(Clone, Copy)]
struct Loading {
    key: crate::hls::Key,
    covered: f64,
    end: f64,
    expected: f64,
}

struct Shared {
    demux: Signal,
    decode: Signal,
    feed: feed::State,
    stream: OnceLock<Arc<crate::hls::Stream>>,
    coming: Mutex<Vec<Loading>>,
    is_starting: AtomicBool,
    level: AtomicUsize,
    seamless: AtomicBool,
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
    output: OnceLock<(u32, u16)>,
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

impl Shared {
    fn new(volume: f32, thin: bool) -> Self {
        Shared {
            demux: Signal::default(),
            decode: Signal::default(),
            feed: feed::State::default(),
            stream: OnceLock::new(),
            coming: Mutex::default(),
            is_starting: AtomicBool::new(true),
            level: AtomicUsize::new(0),
            seamless: AtomicBool::new(false),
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
            output: OnceLock::new(),
            decoder: Mutex::new(String::new()),
            error: AtomicU64::new(u64::MAX),
            packets: Mutex::new(VecDeque::new()),
            command_pending: AtomicBool::new(false),
            reading: AtomicBool::new(false),
            levels: Mutex::new(Vec::new()),
            fit: AtomicU64::new(0),
            thin,
            thinned: AtomicBool::new(false),
        }
    }

    fn output(&self) -> (u32, u16) {
        *self.output.get_or_init(|| {
            cpal::default_host()
                .default_output_device()
                .and_then(|device| device.default_output_config().ok())
                .map_or((48_000, 2), |config| {
                    (config.sample_rate(), config.channels())
                })
        })
    }

    fn queue(&self, pts: f64, generation: u64, picture: Picture) {
        if self.generation.load(Ordering::SeqCst) != generation {
            return;
        }
        self.frames.lock().unwrap().push_back(Frame {
            pts,
            generation,
            picture,
        });
        self.feed.changed.notify();
    }

    fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        self.wake();
    }

    fn wake(&self) {
        self.demux.notify();
        self.decode.notify();
        self.feed.changed.notify();
        if let Some(stream) = self.stream.get() {
            stream.poke();
        }
    }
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
    Video {
        generation: u64,
        params: (ff::codec::Parameters, ff::Rational),
        height: u32,
        starts: f64,
    },
    Packet {
        generation: u64,
        video: bool,
        at: f64,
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
            | Item::Video { generation, .. }
            | Item::Packet { generation, .. }
            | Item::End { generation } => *generation,
        }
    }
}

enum Command {
    Seek(f64),
    Quality { height: u32, auto: bool },
}

/// One open trailer. Dropping it stops the decode thread and the audio output.
pub struct Session {
    pub index: i32,
    shared: Arc<Shared>,
    tx: mpsc::Sender<Command>,
    speaker: Option<mpsc::Sender<bool>>,
    sound: bool,
    audible: bool,
    playing: bool,
    stalled: bool,
    dry_since: Option<Instant>,
    empty_since: Option<Instant>,
    raised: Option<Raised>,
    needs_first_frame: bool,
    seek_target: f64,
    pointing: Option<streamed::Pointing>,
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

pub struct Preload {
    held: Arc<Mutex<Option<streamed::Preloading>>>,
    is_dropped: Arc<AtomicBool>,
}

impl Preload {
    pub fn open(url: String, quality: u32, auto_height: u32) -> Preload {
        Self::start(None, url, quality, auto_height)
    }

    pub fn open_after(current: String, url: String, quality: u32, auto_height: u32) -> Preload {
        Self::start(Some(current), url, quality, auto_height)
    }

    fn start(current: Option<String>, url: String, quality: u32, auto_height: u32) -> Preload {
        let preload = Preload {
            held: Arc::default(),
            is_dropped: Arc::default(),
        };
        let (held, is_dropped) = (preload.held.clone(), preload.is_dropped.clone());
        let spawned = std::thread::Builder::new()
            .name("video-preload".into())
            .spawn(move || {
                let segments = match &current {
                    Some(current) if !settles(current, &is_dropped) => return,
                    Some(_) => PRELOADED_NEXT_SEGMENTS,
                    None => PRELOADED_SEGMENTS,
                };
                let preloading = crate::hls::Stream::open(&url).and_then(|stream| {
                    stream.map_or(Ok(None), |stream| {
                        streamed::preload(stream, quality, auto_height, segments)
                    })
                });
                let mut held = held.lock().unwrap();
                match preloading {
                    Ok(preloading) if !is_dropped.load(Ordering::SeqCst) => *held = preloading,
                    Ok(_) => {}
                    Err(error) => log::debug!("video: preload: {error}"),
                }
            });
        if let Err(error) = spawned {
            log::warn!("video: preload: {error}");
        }
        preload
    }

    pub fn is_ready(&self) -> bool {
        self.held.lock().unwrap().is_some()
    }
}

fn settles(url: &str, is_dropped: &AtomicBool) -> bool {
    let started = Instant::now();
    let mut was_open = false;
    while !is_dropped.load(Ordering::SeqCst) && started.elapsed() < SETTLE_LIMIT {
        let stream = crate::hls::Stream::opened(url);
        was_open |= stream.is_some();
        if stream.is_some_and(|stream| stream.is_settled()) {
            return true;
        }
        if !was_open && started.elapsed() > OPEN_LIMIT {
            return false;
        }
        std::thread::sleep(SETTLE_CHECK);
    }
    false
}

impl Drop for Preload {
    fn drop(&mut self) {
        self.is_dropped.store(true, Ordering::SeqCst);
        self.held.lock().unwrap().take();
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.shared.stop();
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
        let shared = Arc::new(Shared::new(volume, thin));
        if !sound {
            let _ = shared.output.set((48_000, 2));
        }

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
                    drop(packets);
                    demux_shared.decode.notify();
                }
            })
            .expect("spawn demux thread");
        let decode_shared = shared.clone();
        std::thread::Builder::new()
            .name("video-decode".into())
            .spawn(move || decode_thread(&decode_shared))
            .expect("spawn decode thread");
        Self::over(index, shared, tx, sound)
    }

    fn over(index: i32, shared: Arc<Shared>, tx: mpsc::Sender<Command>, sound: bool) -> Session {
        Session {
            index,
            shared,
            tx,
            speaker: None,
            sound,
            audible: false,
            playing: false,
            stalled: true,
            dry_since: Some(Instant::now()),
            empty_since: None,
            raised: None,
            needs_first_frame: true,
            seek_target: 0.0,
            pointing: None,
            shown_generation: 0,
            started_at: Instant::now(),
            logged_start: false,
        }
    }

    pub fn play(&mut self) {
        self.playing = true;
        self.raised.get_or_insert_with(Raised::new);
        if !self.stalled {
            self.shared.clock.lock().unwrap().start();
        }
        self.shared.wake();
        self.sync_speaker();
    }

    pub fn pause(&mut self) {
        self.shared.feed.hold();
        self.playing = false;
        self.raised = None;
        self.shared.clock.lock().unwrap().stop();
        self.sync_speaker();
    }

    fn sync_speaker(&mut self) {
        let volume = f32::from_bits(self.shared.volume.load(Ordering::Relaxed));
        let audible = self.sound && self.playing && volume > 0.0;
        if audible == self.audible {
            return;
        }
        self.audible = audible;
        if self.speaker.is_none() {
            self.speaker = start_speaker(self.shared.clone());
        }
        if let Some(speaker) = &self.speaker {
            let _ = speaker.send(audible);
        }
    }

    fn command(&self, command: Command) {
        let _ = self.tx.send(command);
        self.shared.command_pending.store(true, Ordering::SeqCst);
        self.shared.wake();
    }

    pub fn point(&mut self, seconds: Option<f64>) {
        let previous = self.pointing.take();
        let (Some(seconds), Some(stream)) = (seconds, self.shared.stream.get()) else {
            return;
        };
        let level = self.shared.level.load(Ordering::Relaxed);
        self.pointing = streamed::point(stream, level, seconds, previous);
    }

    pub fn seek(&mut self, seconds: f64) {
        let duration = *self.shared.duration.lock().unwrap();
        let target = if duration > 0.0 {
            seconds.clamp(0.0, (duration - 0.1).max(0.0))
        } else {
            seconds.max(0.0)
        };
        self.begin_reposition(target);
        self.command(Command::Seek(target));
    }

    pub fn set_quality(&mut self, height: u32) {
        self.change_quality(height, false);
    }

    pub fn set_auto_quality(&mut self, height: u32) {
        self.change_quality(height, true);
    }

    fn change_quality(&mut self, height: u32, auto: bool) {
        let streaming = self.shared.stream.get().is_some();
        let seamless =
            self.playing && !self.stalled && self.shared.seamless.load(Ordering::Relaxed);
        if streaming && !seamless {
            let now = self.shared.clock.lock().unwrap().now();
            self.begin_reposition(now);
        }
        self.command(Command::Quality { height, auto });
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

    pub fn feed(&self, can_show: CanShow) -> Feed {
        Feed::new(self.shared.clone(), can_show)
    }

    pub fn set_fed_size(&self, size: Option<(u32, u32)>) {
        self.shared.feed.set_size(size);
    }

    pub fn is_fed(&self) -> bool {
        let generation = self.shared.generation.load(Ordering::SeqCst);
        self.shared.feed.is_taking(generation) && !self.shared.frames.lock().unwrap().is_empty()
    }

    pub fn fed(&self) -> u64 {
        self.shared.feed.shown()
    }

    /// The largest box the frames are drawn in (device pixels); frames are
    /// scaled down to fit it from the next one decoded. (0, 0): full size.
    pub fn set_fit(&self, width: u32, height: u32) {
        let packed = (u64::from(width) << 32) | u64::from(height);
        self.shared.fit.store(packed, Ordering::Relaxed);
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.shared
            .volume
            .store(volume.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        self.sync_speaker();
    }

    fn begin_reposition(&mut self, target: f64) {
        // Frames from before the reposition are stale; wait for new ones.
        self.shared.feed.hold();
        self.shared.generation.fetch_add(1, Ordering::SeqCst);
        self.shared.frames.lock().unwrap().clear();
        let mut clock = self.shared.clock.lock().unwrap();
        clock.stop();
        clock.set(target);
        self.stalled = true;
        self.dry_since = Some(Instant::now());
        self.needs_first_frame = true;
        self.shared.is_starting.store(true, Ordering::Relaxed);
        self.shared.feed.set_shown_to(target);
        self.seek_target = target;
        self.started_at = Instant::now();
        self.logged_start = std::env::var_os("HYDRA_VIDEO_STATS").is_none();
    }

    fn is_refilled(&self) -> bool {
        let now = self.shared.clock.lock().unwrap().now();
        let last = *self.shared.duration.lock().unwrap() - END_MARGIN_SECONDS;
        let buffered = *self.shared.buffered_to.lock().unwrap();
        let Some(stream) = self.shared.stream.get() else {
            return self.shared.is_starting.load(Ordering::Relaxed)
                || buffered >= (now + REFILL_SECONDS).min(last);
        };
        if buffered < (now + START_SECONDS).min(last) {
            return false;
        }
        let coming = self.shared.coming.lock().unwrap();
        let arrivals: Vec<_> = coming
            .iter()
            .map(|loading| Arrival {
                is_whole: stream.is_whole(loading.key),
                is_slow: stream.is_slow(loading.key),
                left: stream.time_left(loading.key).map(|(left, _)| left),
                ahead: loading.covered - now,
                end: loading.end - now,
                expected: loading.expected,
            })
            .collect();
        will_last(&arrivals, stream.is_roomy())
    }

    fn is_starved(&self, generation: u64) -> bool {
        let now = self.shared.clock.lock().unwrap().now();
        now - self.shared.feed.shown_to() > STARVED_SECONDS
            && !has_video(&self.shared.packets.lock().unwrap(), generation)
    }

    /// Called from a UI timer: pick the due frame and report state.
    pub fn tick(&mut self) -> Status {
        let generation = self.shared.generation.load(Ordering::SeqCst);
        // Only an end reached after the latest seek counts.
        let eof = self.shared.eof.load(Ordering::SeqCst) == generation;
        let limit = match self.shared.stream.get() {
            Some(_) => STREAM_REFILL_LIMIT,
            None => REFILL_LIMIT,
        };
        let refilled = self
            .dry_since
            .is_none_or(|since| since.elapsed() > limit || self.is_refilled());
        let mut frames = self.shared.frames.lock().unwrap();
        let queued = frames.len();
        frames.retain(|f| f.generation == generation);

        // Buffering: stall the clock when the queue runs dry, resume once refilled.
        if self.playing {
            if !frames.is_empty() {
                self.empty_since = None;
            }
            if !self.stalled
                && frames.is_empty()
                && !eof
                && (self.empty_since.get_or_insert_with(Instant::now).elapsed() > DRY_GRACE
                    || self.is_starved(generation))
            {
                self.stalled = true;
                self.dry_since = Some(Instant::now());
                if !self.needs_first_frame {
                    log::debug!(
                        "video: ran out of pictures at {:.1} s",
                        self.shared.clock.lock().unwrap().now()
                    );
                }
                self.shared.clock.lock().unwrap().stop();
            } else if self.stalled
                && (frames.len() >= 3 && refilled
                    || (eof && !frames.is_empty())
                    || (eof && !self.needs_first_frame))
            {
                self.stalled = false;
                if let Some(since) = self.dry_since.filter(|_| !self.needs_first_frame) {
                    log::debug!("video: went on after {} ms", since.elapsed().as_millis());
                }
                self.shared.is_starting.store(false, Ordering::Relaxed);
                self.dry_since = None;
                self.shared.clock.lock().unwrap().start();
            }
        } else if self.stalled && !frames.is_empty() {
            self.stalled = false;
        }

        let mut shown = None;
        if self.needs_first_frame {
            // After open/seek, show the first decoded frame: right away while paused.
            let is_buffering = self.playing && self.stalled && !eof;
            if let Some(first) = (!is_buffering).then(|| frames.pop_front()).flatten() {
                self.shared
                    .clock
                    .lock()
                    .unwrap()
                    .set(first.pts.max(self.seek_target));
                shown = Some(first.picture);
                self.shared.feed.set_shown_to(first.pts);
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
            let feed = &self.shared.feed;
            while frames
                .front()
                .is_some_and(|f| f.pts <= now && !feed.takes(f, generation, now))
            {
                shown = frames.pop_front().map(|frame| {
                    feed.set_shown_to(frame.pts);
                    frame.picture
                });
            }
        }
        let is_steady = self.playing && !self.stalled && !self.needs_first_frame && shown.is_none();
        self.shared.feed.steady(is_steady.then_some(generation));
        let taken = frames.len() < queued;
        drop(frames);
        if taken {
            self.shared.decode.notify();
        }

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

fn start_speaker(shared: Arc<Shared>) -> Option<mpsc::Sender<bool>> {
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("video-audio".into())
        .spawn(move || {
            let (sample_rate, channels) = shared.output();
            let config = cpal::StreamConfig {
                channels,
                sample_rate,
                buffer_size: cpal::BufferSize::Default,
            };
            let Some(device) = cpal::default_host().default_output_device() else {
                return;
            };
            let Some(stream) = start_audio(&device, &config, shared) else {
                return;
            };
            while let Ok(audible) = rx.recv() {
                let result = if audible {
                    stream.play()
                } else {
                    stream.pause()
                };
                if let Err(error) = result {
                    log::info!("audio: {error}");
                }
            }
        })
        .ok()?;
    Some(tx)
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
    Some(stream)
}

fn seconds(ts: Option<i64>, time_base: ff::Rational) -> Option<f64> {
    ts.map(|t| t as f64 * f64::from(time_base))
}

pub(crate) struct HardwareDevice {
    context: *mut ff::ffi::AVBufferRef,
    name: &'static str,
}

impl Drop for HardwareDevice {
    fn drop(&mut self) {
        unsafe { ff::ffi::av_buffer_unref(&mut self.context) };
    }
}

/// Attach the platform hardware decoder to an unopened codec context.
pub(crate) fn attach_hardware(
    ctx: &mut ff::codec::context::Context,
    device: &mut Option<HardwareDevice>,
) -> Option<&'static str> {
    if device.is_none() {
        *device = open_hardware();
    }
    let device = device.as_ref()?;
    unsafe {
        (*ctx.as_mut_ptr()).hw_device_ctx = ff::ffi::av_buffer_ref(device.context);
    }
    Some(device.name)
}

fn open_hardware() -> Option<HardwareDevice> {
    // HYDRA_VIDEO_SOFTWARE=1: never try the hardware decoders (testing the fallback).
    if std::env::var_os("HYDRA_VIDEO_SOFTWARE").is_some() {
        return None;
    }
    use ff::ffi::{AVHWDeviceType, av_hwdevice_ctx_create};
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
                return Some(HardwareDevice {
                    context: device,
                    name,
                });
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

impl VideoTrack {
    fn decode(&mut self, packet: &ff::Packet, unseen: bool, shared: &Shared) -> bool {
        if !shared.thinned.load(Ordering::Relaxed) {
            self.decoder.skip_frame(if unseen {
                ff::Discard::NonReference
            } else {
                ff::Discard::Default
            });
        }
        self.decoder.send_packet(packet).is_ok()
    }
}

struct AudioTrack {
    time_base: ff::Rational,
    decoder: ff::decoder::Audio,
    resampler: ff::software::resampling::Context,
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

fn open_url(url: &str, shared: &Arc<Shared>) -> Result<ff::format::context::Input, String> {
    let mut options = ff::Dictionary::new();
    options.set("probesize", "65536");
    options.set("analyzeduration", "500000");
    options.set("fpsprobesize", "0");
    // Never hang forever on a dead connection.
    options.set("rw_timeout", "10000000");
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

struct Source {
    url: String,
    input: ff::format::context::Input,
    video: Option<(usize, ff::Rational)>,
    audio: Option<(usize, ff::Rational)>,
    read_to: f64,
    eof: bool,
    interrupted: bool,
}

impl Source {
    fn open(url: &str, shared: &Arc<Shared>, want_audio: bool) -> Result<Source, String> {
        let input = open_url(url, shared)?;
        let best = |kind| {
            input
                .streams()
                .best(kind)
                .map(|stream| (stream.index(), stream.time_base()))
        };
        let video = best(ff::media::Type::Video);
        let audio = best(ff::media::Type::Audio).filter(|_| want_audio);
        Ok(Source {
            url: url.to_string(),
            input,
            video,
            audio,
            read_to: 0.0,
            eof: false,
            interrupted: false,
        })
    }

    fn params(&self, index: usize) -> Option<ff::codec::Parameters> {
        // clone() makes owned copies that can move to the decode thread.
        self.input.stream(index).map(|s| s.parameters().clone())
    }

    fn duration(&self) -> f64 {
        (self.input.duration() as f64 / f64::from(ff::ffi::AV_TIME_BASE)).max(0.0)
    }

    fn seek(&mut self, target: f64) -> Result<(), String> {
        let ts = (target * f64::from(ff::ffi::AV_TIME_BASE)) as i64;
        self.input.seek(ts, ..ts).map_err(|e| e.to_string())?;
        self.read_to = target;
        self.eof = false;
        self.interrupted = false;
        Ok(())
    }
}

fn tracks_of(source: &Source) -> Option<TrackParams> {
    let track = |stream: Option<(usize, ff::Rational)>| {
        let (index, time_base) = stream?;
        source.params(index).map(|params| (params, time_base))
    };
    Some(TrackParams {
        video: track(source.video)?,
        audio: track(source.audio),
    })
}

/// Network read-ahead: keep this much demuxed (not yet decoded) media queued.
const READ_AHEAD_SECONDS: f64 = 15.0;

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
    if let Some(stream) = crate::hls::Stream::open(url)?
        && let Some(start) = streamed::start(stream, quality, auto_height)?
    {
        return streamed::run(shared, rx, start);
    }
    let mut source = Source::open(url, shared, true)?;
    let duration = source.duration();
    *shared.duration.lock().unwrap() = duration;
    let mut generation = shared.generation.load(Ordering::SeqCst);
    let params = tracks_of(&source).ok_or("no video stream")?;
    shared.packets.lock().unwrap().push_back(Item::Tracks {
        generation,
        params,
        skip_until: 0.0,
    });
    shared.decode.notify();
    eprintln!(
        "video: opened file in {:.0} ms",
        opened.elapsed().as_secs_f64() * 1000.0
    );
    let mut ended_pushed = false;
    let stats_enabled = std::env::var_os("HYDRA_VIDEO_STATS").is_some();
    let (mut stats_at, mut cpu_at) = (Instant::now(), thread_cpu_seconds());

    loop {
        let seen = shared.demux.seen();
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
            while let Ok(command) = rx.try_recv() {
                if let Command::Seek(t) = command {
                    target = Some(t);
                }
            }
            let latest = shared.generation.load(Ordering::SeqCst);
            if target.is_none() && latest == generation {
                continue;
            }
            let target = target.unwrap_or_else(|| shared.clock.lock().unwrap().now());
            if source.interrupted || source.eof {
                // A progressive file reader that was interrupted: start fresh.
                source = Source::open(&source.url.clone(), shared, true)?;
            }
            if let Err(err) = source.seek(target) {
                if shared.command_pending.load(Ordering::SeqCst) {
                    continue; // superseded by a newer command
                }
                return Err(err);
            }
            generation = shared.generation.load(Ordering::SeqCst);
            let skip_until = target - 0.02;
            let item = Item::Flush {
                generation,
                skip_until,
            };
            let mut packets = shared.packets.lock().unwrap();
            packets.clear();
            packets.push_back(item);
            drop(packets);
            shared.decode.notify();
            *shared.buffered_to.lock().unwrap() = target;
            ended_pushed = false;
            continue;
        }

        let now = shared.clock.lock().unwrap().now();
        let read = !source.eof
            && source.read_to - now < READ_AHEAD_SECONDS
            && shared.packets.lock().unwrap().len() < 8192;
        if !read {
            if !ended_pushed && source.eof {
                ended_pushed = true;
                *shared.buffered_to.lock().unwrap() = duration;
                shared
                    .packets
                    .lock()
                    .unwrap()
                    .push_back(Item::End { generation });
                shared.decode.notify();
            }
            shared.demux.wait(seen, QUEUE_WAIT);
            continue;
        }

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
                *shared.buffered_to.lock().unwrap() = source.read_to;
                let at = seconds(packet.pts().or(packet.dts()), time_base).unwrap_or(0.0);
                shared.packets.lock().unwrap().push_back(Item::Packet {
                    generation,
                    video,
                    at,
                    packet,
                });
                shared.decode.notify();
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
    device: &mut Option<HardwareDevice>,
) -> Option<VideoTrack> {
    let mut ctx = ff::codec::context::Context::from_parameters(params.0.clone()).ok()?;
    let hardware = attach_hardware(&mut ctx, device);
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
        gpu_frames: hands_over_textures(),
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
    let (rate, channels) = shared.output();
    let layout = if channels >= 2 {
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
        rate,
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
            let (rate, channels) = shared.output();
            let per_second = rate as f64 * channels as f64;
            (
                queue.samples.len() as f64 / per_second,
                (queue.front_pts - now) * 1000.0,
            )
        };
        eprintln!(
            "video stats: audio {:.2}s queued, next sample {:+.0} ms vs clock ({} Hz x{})",
            queued,
            offset,
            shared.output().0,
            shared.output().1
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
    let wanted = packets.iter().enumerate().find_map(|(index, item)| {
        let is_video = match item {
            Item::Packet { video, .. } => *video,
            Item::Video { .. } => true,
            _ => return Some(None),
        };
        (is_video == audio_full).then_some(Some(index))
    });
    packets.remove(wanted??)
}

fn has_video(packets: &VecDeque<Item>, current: u64) -> bool {
    packets.iter().any(|item| {
        matches!(item, Item::Packet { generation, video: true, .. } if *generation == current)
    })
}

fn skip_late(packets: &mut VecDeque<Item>, current: u64, late: f64) -> bool {
    let (mut first, mut key) = (None, None);
    for (index, item) in packets.iter().enumerate() {
        match item {
            Item::Packet {
                generation,
                video: true,
                at,
                packet,
            } if *generation == current => {
                if *at > late {
                    break;
                }
                first = first.or(Some(index));
                if packet.is_key() {
                    key = Some(index);
                }
            }
            Item::Packet { video: false, .. } | Item::Video { .. } => {}
            _ => break,
        }
    }
    let Some(key) = key.filter(|key| first.is_some_and(|first| first < *key)) else {
        return false;
    };
    let mut index = 0;
    packets.retain(|item| {
        let stays = index >= key || !matches!(item, Item::Packet { video: true, .. });
        index += 1;
        stays
    });
    true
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
    let (rate, channels) = shared.output();
    let per_second = rate as f64 * channels as f64;
    let channels = channels.max(1) as usize;
    if queue.front_pts < now - AUDIO_SYNC_TOLERANCE {
        let behind = ((now - queue.front_pts) * per_second) as usize / channels * channels;
        let drop = behind.min(queue.samples.len());
        queue.samples.drain(..drop);
        queue.front_pts += drop as f64 / per_second;
    }
    queue.front_pts + queue.samples.len() as f64 / per_second - now
}

fn fills_audio(ahead: f64, was_filling: bool) -> bool {
    ahead < AUDIO_LOW_SECONDS || was_filling && ahead < AUDIO_AHEAD_SECONDS
}

fn full_wait(playing_at: Option<f64>, ahead: f64) -> Duration {
    let wait = match playing_at {
        Some(_) => (ahead - AUDIO_LOW_SECONDS).clamp(MIN_FULL_WAIT_SECONDS, MAX_FULL_WAIT_SECONDS),
        None => MAX_FULL_WAIT_SECONDS,
    };
    Duration::from_secs_f64(wait)
}

fn flush(video: &mut Option<VideoTrack>, audio: &mut Option<AudioTrack>) {
    if let Some(track) = video {
        track.decoder.flush();
    }
    if let Some(track) = audio {
        track.decoder.flush();
    }
}

/// Decode thread: turns queued packets into RGB frames and audio samples.
fn decode_thread(shared: &Arc<Shared>) {
    let _raised = Raised::new();
    let mut video: Option<VideoTrack> = None;
    let mut audio: Option<AudioTrack> = None;
    let mut device = open_hardware();
    let mut generation = u64::MAX;
    let mut skip_until = 0.0_f64;
    let mut shown_to = f64::MIN;
    let mut audio_filling = true;
    let mut decoded = ff::frame::Video::empty();
    let mut sound = ff::frame::Audio::empty();
    let mut resampled = ff::frame::Audio::empty();
    let mut stats = Stats::new();

    while !shared.stop.load(Ordering::SeqCst) {
        stats.report(shared);

        let seen = shared.decode.seen();
        let video_full = queue_full(&shared.frames.lock().unwrap());
        let ahead = audio
            .as_ref()
            .map_or(f64::MAX, |_| audio_ahead(shared, generation));
        audio_filling = fills_audio(ahead, audio_filling);
        let audio_full = !audio_filling;
        let playing_at = shared.clock.lock().unwrap().playing_at();
        let jumped = playing_at.is_some_and(|now| {
            skip_late(
                &mut shared.packets.lock().unwrap(),
                generation,
                now - LATE_SECONDS,
            )
        });
        if jumped && let Some(track) = video.as_mut() {
            track.decoder.flush();
        }
        if video_full && audio_full {
            shared.decode.wait(seen, full_wait(playing_at, ahead));
            continue;
        }

        let next = next_item(&mut shared.packets.lock().unwrap(), video_full, audio_full);
        let Some(item) = next else {
            shared.decode.wait(seen, QUEUE_WAIT);
            continue;
        };
        match item {
            Item::Tracks {
                generation: g,
                params,
                skip_until: s,
            } => {
                video = build_video(&params.video, shared, &mut device);
                audio = params.audio.as_ref().and_then(|a| build_audio(a, shared));
                (generation, skip_until, shown_to) = (g, s, f64::MIN);
                reset_outputs(shared, generation);
            }
            Item::Flush {
                generation: g,
                skip_until: s,
            } => {
                flush(&mut video, &mut audio);
                (generation, skip_until, shown_to) = (g, s, f64::MIN);
                reset_outputs(shared, generation);
            }
            Item::Packet { generation: g, .. } if g != generation => {}
            // the open or seek failed: nothing of this generation to drain
            Item::End { generation: g } if g != generation => {
                shared.eof.store(g, Ordering::SeqCst);
            }
            Item::Video { generation: g, .. } if g != generation => {}
            Item::Video {
                params,
                height,
                starts,
                ..
            } => {
                if let Some(track) = video.as_mut() {
                    let _ = track.decoder.send_eof();
                    drain_video(
                        track,
                        &mut decoded,
                        shared,
                        generation,
                        skip_until..starts - JUST_AFTER_SECONDS,
                        &mut shown_to,
                        &mut stats,
                    );
                }
                skip_until = skip_until.max(shown_to + JUST_AFTER_SECONDS);
                shared.active_height.store(height, Ordering::Relaxed);
                video = build_video(&params, shared, &mut device);
            }
            Item::Packet {
                video: true,
                at,
                packet,
                ..
            } => {
                if let Some(now) = playing_at.filter(|now| at < now - LATE_SECONDS) {
                    skip_until = skip_until.max(now);
                }
                if let Some(track) = video.as_mut()
                    && track.decode(&packet, at < skip_until, shared)
                {
                    drain_video(
                        track,
                        &mut decoded,
                        shared,
                        generation,
                        skip_until..f64::MAX,
                        &mut shown_to,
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
                        skip_until..f64::MAX,
                        &mut shown_to,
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
    let channels = shared.output().1 as usize;
    let stereo = channels.min(2);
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
    wanted: std::ops::Range<f64>,
    shown_to: &mut f64,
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
        if !wanted.contains(&pts) {
            continue; // decoding forward from the keyframe to an exact seek target
        }
        *shown_to = shown_to.max(pts);
        let started = Instant::now();
        #[cfg(windows)]
        if track.gpu_frames
            && let Some(gpu) = crate::gpu_frames::share(&mut track.gpu_pool, decoded)
        {
            stats.frames += 1;
            stats.gpu_frames += 1;
            stats.convert_seconds += started.elapsed().as_secs_f64();
            shared.queue(pts, generation, Picture::Gpu(gpu));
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
            shared.queue(pts, generation, Picture::Gpu(gpu));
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
        shared.queue(pts, generation, Picture::Pixels(pixels));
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
const STORYBOARD_HEIGHT: u32 = 240;

/// The gallery video player's seek preview: a second, silent input on a small
/// rendition seeks to STORYBOARD_FRAMES points (the middle of each slice)
/// and keeps one frame at each, the hovered slice first. Dropping it stops
/// the thread.
pub struct Storyboard {
    shared: Arc<Shared>,
    /// The slice under the pointer (-1: none).
    requested: Arc<AtomicI64>,
    ready: Arc<Mutex<Vec<(usize, image::RgbaImage)>>>,
    finished: Arc<AtomicBool>,
}

impl Drop for Storyboard {
    fn drop(&mut self) {
        self.shared.stop();
    }
}

impl Storyboard {
    pub fn open(url: String) -> Storyboard {
        let shared = Arc::new(Shared::new(0.0, false));
        let requested = Arc::new(AtomicI64::new(-1));
        let ready = Arc::new(Mutex::new(Vec::new()));
        let finished = Arc::new(AtomicBool::new(false));
        let thread_finished = finished.clone();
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
                thread_finished.store(true, Ordering::SeqCst);
            });
        Storyboard {
            shared,
            requested,
            ready,
            finished,
        }
    }

    pub fn finished(&self) -> bool {
        self.finished.load(Ordering::SeqCst)
    }

    /// The slice at `ratio` (0..1) of the video is captured next.
    pub fn request(&self, ratio: f64) {
        let index = storyboard_index(ratio) as i64;
        if self.requested.swap(index, Ordering::SeqCst) != index {
            self.shared.wake();
        }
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
    requested: &Arc<AtomicI64>,
    ready: &Mutex<Vec<(usize, image::RgbaImage)>>,
) -> Result<(), String> {
    ff::init().map_err(|e| e.to_string())?;
    if let Some(stream) = crate::hls::Stream::open(url)?
        && let Some(track) = streamed::storyboard_track(&stream)?
    {
        return streamed::storyboard(stream, track, shared, requested, ready);
    }
    let mut source = Source::open(url, shared, false)?;
    let duration = source.duration();
    if duration <= 0.0 {
        return Err("no duration".into());
    }
    let (stream, time_base) = source.video.ok_or("no video stream")?;
    let params = source.params(stream).ok_or("no video parameters")?;
    let mut decoder = video_decoder(params)?;
    let mut captured = [false; STORYBOARD_FRAMES];
    let mut skipped = [false; STORYBOARD_FRAMES];
    let mut cursor = 0usize;
    let mut thumbnails = Thumbnails::default();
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
        if source.seek(target).is_ok() {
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
        let Some(pixels) = thumbnails.make(&frame) else {
            skipped[index] = true;
            continue;
        };
        captured[index] = true;
        cursor = (index + 1) % STORYBOARD_FRAMES;
        ready.lock().unwrap().push((index, pixels));
    }
}

fn video_decoder(params: ff::codec::Parameters) -> Result<ff::decoder::Video, String> {
    ff::codec::context::Context::from_parameters(params)
        .and_then(|context| context.decoder().video())
        .map_err(|e| e.to_string())
}

#[derive(Default)]
struct Thumbnails {
    scaler: Option<(ff::format::Pixel, u32, u32, ff::software::scaling::Context)>,
}

impl Thumbnails {
    fn make(&mut self, frame: &ff::frame::Video) -> Option<image::RgbaImage> {
        let (format, width, height) = (frame.format(), frame.width(), frame.height());
        if width == 0 || height == 0 {
            return None;
        }
        let out_w = STORYBOARD_FRAME_WIDTH;
        let out_h = ((u64::from(out_w) * u64::from(height)) / u64::from(width)).max(1) as u32;
        if self
            .scaler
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
            .ok()?;
            self.scaler = Some((format, width, height, context));
        }
        let (_, _, _, context) = self.scaler.as_mut()?;
        let mut bgra = ff::frame::Video::empty();
        context.run(frame, &mut bgra).ok()?;
        let mut pixels = image::RgbaImage::new(out_w, out_h);
        let (stride, row) = (bgra.stride(0), out_w as usize * 4);
        let src = bgra.data(0);
        let dst: &mut [u8] = &mut pixels;
        for y in 0..out_h as usize {
            dst[y * row..(y + 1) * row].copy_from_slice(&src[y * stride..y * stride + row]);
        }
        Some(pixels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packet(video: bool, at: f64) -> Item {
        Item::Packet {
            generation: 1,
            video,
            at,
            packet: ff::Packet::empty(),
        }
    }

    fn new_rendition() -> Item {
        Item::Video {
            generation: 1,
            params: (ff::codec::Parameters::new(), ff::Rational(1, 1000)),
            height: 720,
            starts: 9.0,
        }
    }

    #[test]
    fn it_starts_once_the_next_piece_will_be_there() {
        let arrival = |is_whole, is_slow, left, ahead| Arrival {
            is_whole,
            is_slow,
            left,
            ahead,
            end: ahead + 3.0,
            expected: 2.5,
        };
        let whole = |ahead| arrival(true, false, None, ahead);
        let unasked = |ahead| arrival(false, false, None, ahead);
        let slow = |left, ahead| arrival(false, true, left, ahead);
        for (arrivals, is_roomy, starts) in [
            (vec![whole(-2.0), unasked(1.0), unasked(4.0)], false, false),
            (vec![whole(-2.0), unasked(1.0), unasked(4.0)], true, false),
            (vec![whole(0.0), unasked(3.0), unasked(6.0)], false, true),
            (vec![whole(0.0), slow(None, 3.0)], true, true),
            (vec![whole(0.0), slow(None, 3.0)], false, false),
            (vec![whole(-1.0), slow(None, 2.0)], true, false),
            (vec![whole(0.0), slow(Some(2.0), 3.0)], true, true),
            (vec![whole(0.0), unasked(3.0), slow(None, 6.0)], true, true),
            (vec![whole(-2.0)], true, true),
            (vec![whole(-2.8)], true, false),
            (vec![], true, true),
        ] {
            assert_eq!(will_last(&arrivals, is_roomy), starts);
        }
    }

    #[test]
    fn a_trickle_of_late_frames_stops_the_clock() {
        for (has_packets, stops) in [(false, true), (true, false)] {
            let shared = Arc::new(Shared::new(0.0, false));
            let mut session = Session::over(0, shared.clone(), mpsc::channel().0, false);
            let frames = |times: &[f64]| {
                let frame = |pts: &f64| Frame {
                    pts: *pts,
                    generation: 0,
                    picture: Picture::Pixels(image::RgbaImage::new(1, 1)),
                };
                shared
                    .frames
                    .lock()
                    .unwrap()
                    .extend(times.iter().map(frame));
            };
            session.playing = true;
            frames(&[0.0, 0.03, 0.06, 0.1]);
            session.tick();
            session.tick();
            assert!(shared.clock.lock().unwrap().running());
            if has_packets {
                shared.packets.lock().unwrap().push_back(Item::Packet {
                    generation: 0,
                    video: true,
                    at: 0.2,
                    packet: ff::Packet::empty(),
                });
            }
            shared.clock.lock().unwrap().set(1.0);
            frames(&[0.13]);
            assert!(session.tick().frame.is_some());
            session.tick();
            assert_eq!(shared.clock.lock().unwrap().running(), !stops);
        }
    }

    #[test]
    fn a_full_sound_queue_does_not_hold_back_a_new_rendition() {
        let mut items = VecDeque::from([
            packet(false, 8.0),
            packet(false, 8.1),
            new_rendition(),
            packet(true, 9.0),
        ]);
        assert!(matches!(
            next_item(&mut items, false, true),
            Some(Item::Video { .. })
        ));
        assert!(matches!(
            next_item(&mut items, false, true),
            Some(Item::Packet { video: true, .. })
        ));
        assert!(next_item(&mut items, false, true).is_none());
        assert_eq!(items.len(), 2);
    }

    fn key(at: f64) -> Item {
        let mut packet = ff::Packet::empty();
        packet.set_flags(ff::packet::Flags::KEY);
        Item::Packet {
            generation: 1,
            video: true,
            at,
            packet,
        }
    }

    fn times(items: &VecDeque<Item>) -> Vec<(bool, f64)> {
        items
            .iter()
            .filter_map(|item| match item {
                Item::Packet { video, at, .. } => Some((*video, *at)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn late_pictures_are_skipped_up_to_the_last_key_that_is_due() {
        let mut items = VecDeque::from([
            packet(true, 1.0),
            packet(false, 1.0),
            key(2.0),
            packet(true, 2.5),
            key(3.0),
            packet(true, 3.5),
            key(4.0),
        ]);
        assert!(skip_late(&mut items, 1, 3.2));
        assert_eq!(
            times(&items),
            [(false, 1.0), (true, 3.0), (true, 3.5), (true, 4.0)]
        );
        assert!(!skip_late(&mut items, 1, 3.2));
        assert!(!skip_late(&mut items, 2, 9.0));
    }

    #[test]
    fn nothing_past_a_seek_is_skipped() {
        let mut items = VecDeque::from([
            packet(true, 1.0),
            Item::Flush {
                generation: 1,
                skip_until: 0.0,
            },
            key(2.0),
        ]);
        assert!(!skip_late(&mut items, 1, 9.0));
        assert_eq!(items.len(), 3);
    }

    #[test]
    fn full_frames_let_sound_pass_but_not_a_seek() {
        let mut items = VecDeque::from([
            packet(true, 8.0),
            new_rendition(),
            packet(false, 9.0),
            Item::Flush {
                generation: 2,
                skip_until: 0.0,
            },
            packet(false, 0.0),
        ]);
        assert!(matches!(
            next_item(&mut items, true, false),
            Some(Item::Packet { video: false, at, .. }) if at == 9.0
        ));
        assert!(next_item(&mut items, true, false).is_none());
        assert_eq!(items.len(), 4);
    }
}
