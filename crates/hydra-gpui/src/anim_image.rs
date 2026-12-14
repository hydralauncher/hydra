//! Animated images (GIF, animated WebP, APNG) decoded frame by frame while
//! they play, as Chromium does, instead of every frame up front.
//!
//! GPUI's `RenderImage` holds every frame decoded (and its `img()` puts each
//! one in the GPU atlas): a profile banner or a Steam description GIF held
//! tens of MB. Chromium keeps the encoded bytes and decodes the frame due
//! (keeping the one the next frame builds on). Here a small pool of decoder
//! threads keeps [`AHEAD`] frames decoded past the one on screen, each frame
//! its own single-frame `RenderImage`; a frame leaves memory once the next
//! one is shown.
//!
//! An animation's frames share one atlas tile (`RenderImage::sharing_tile`,
//! a Hydra patch in gpui-ce). When the next frame is due, it is written over
//! the tile and the window shows its last frame again
//! (`Window::show_shared_frame`): no view is drawn, and the renderer redraws
//! only where the picture shows. A view used to draw again for every frame,
//! and GPUI draws a view's parents with it: a profile banner redrew the whole
//! page for each of its frames. A still of an animation (a paused banner, a
//! card's first frame) is a copy with no shared tile, so it doesn't play
//! along.
//!
//! Small animations are kept whole after their first loop, like WebKit's
//! large-animation cutoff (`BitmapImage`, 5 MB): decoding them again every
//! loop would cost CPU for nothing. The first loop keeps what it decoded
//! until the frames pass [`KEEP_ALL_BYTES`], then switches to streaming.
//!
//! Timing is Chromium's: a frame delay of 10 ms or less plays as 100 ms, the
//! animation loops forever, every element showing the same image shows the
//! same frame, and the frame advances only while the window shows it (a
//! timer runs at the next frame's due time instead of every vsync). An image
//! nobody drew for a while resumes where it stopped.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::io::Cursor;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender, TryRecvError};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use gpui::{
    AnyWindowHandle, App, AppContext, Bounds, DevicePixels, EntityId, ImageId, ImageSource, Pixels,
    RenderImage, Size, Window,
};
use image::{Frames, RgbaImage};

use hydra_anim::maybe_animated;
pub use hydra_anim::{chromium_delay, fill, fit_inside, fit_inside_premultiplied, fit_width};
use hydra_media::webm::{self, Webm};

/// Frames decoded past the one on screen.
pub const AHEAD: usize = 2;
/// An animation whose frames together stay under this is kept whole.
pub const KEEP_ALL_BYTES: usize = 5 * 1024 * 1024;
/// At most this many decoder threads (each animation stays on one).
const MAX_THREADS: usize = 4;
/// Not drawn for this long: paused (resumes where it was, no catch-up).
const PAUSED_AFTER: Duration = Duration::from_secs(1);
/// Further behind than this (the decoder starved): restart the clock.
const RESYNC_AFTER: Duration = Duration::from_secs(1);

type Process = Box<dyn Fn(RgbaImage) -> RgbaImage + Send>;

#[derive(Clone)]
enum Source {
    Image(Arc<[u8]>),
    Webm(Arc<Webm>),
}

type ParsedWebms = Mutex<HashMap<String, (usize, u64, Weak<Webm>)>>;

fn shared_webm(url: &str, bytes: &[u8]) -> Option<Arc<Webm>> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    static PARSED: OnceLock<ParsedWebms> = OnceLock::new();
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    let fingerprint = (bytes.len(), hasher.finish());
    let parsed = PARSED.get_or_init(Default::default);
    if let Some((len, hash, weak)) = parsed.lock().unwrap().get(url)
        && (*len, *hash) == fingerprint
        && let Some(webm) = weak.upgrade()
    {
        return Some(webm);
    }
    let webm = Webm::parse(bytes)?;
    let mut parsed = parsed.lock().unwrap();
    parsed.retain(|_, (_, _, weak)| weak.strong_count() > 0);
    parsed.insert(
        url.to_string(),
        (fingerprint.0, fingerprint.1, Arc::downgrade(&webm)),
    );
    Some(webm)
}

impl Source {
    fn of(bytes: &[u8], url: Option<&str>) -> Option<Self> {
        if webm::is_webm(bytes) {
            let webm = match url {
                Some(url) => shared_webm(url, bytes),
                None => Webm::parse(bytes),
            };
            return webm.filter(|webm| webm.len() > 1).map(Source::Webm);
        }
        maybe_animated(bytes).then(|| Source::Image(Arc::from(bytes)))
    }

    fn pixels(&self) -> u64 {
        match self {
            Source::Image(bytes) => image::ImageReader::new(Cursor::new(bytes))
                .with_guessed_format()
                .ok()
                .and_then(|r| r.into_dimensions().ok())
                .map_or(1, |(w, h)| u64::from(w) * u64::from(h)),
            Source::Webm(webm) => {
                let (w, h) = webm.size();
                u64::from(w) * u64::from(h)
            }
        }
    }

    fn frames(&self) -> Option<Frames<'static>> {
        match self {
            Source::Image(bytes) => hydra_anim::open_frames(bytes),
            Source::Webm(webm) => webm.frames(),
        }
    }
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static LIVE: AtomicUsize = AtomicUsize::new(0);
static STREAMING: AtomicUsize = AtomicUsize::new(0);
static DECODED: AtomicU64 = AtomicU64::new(0);
static DECODE_NANOS: AtomicU64 = AtomicU64::new(0);
static LATE: AtomicU64 = AtomicU64::new(0);
/// Per decoder thread: the source pixels of the animations it still
/// decodes (a new one goes to the least busy thread).
static LOAD: [AtomicU64; MAX_THREADS] = [const { AtomicU64::new(0) }; MAX_THREADS];

/// Decoder threads: one per four logical cores, two to four. One animation
/// can only use one (its frames build on each other), and a 1600x400 WebP
/// banner at 30 ms a frame keeps a third of a fast core busy in a release
/// build; with four, the game page's banners each get a thread of their own.
fn threads() -> usize {
    static THREADS: OnceLock<usize> = OnceLock::new();
    *THREADS.get_or_init(|| {
        std::thread::available_parallelism()
            .map_or(2, |n| n.get() / 4)
            .clamp(2, MAX_THREADS)
    })
}

/// For HYDRA_MEM_STATS.
#[derive(Clone, Copy)]
pub struct Stats {
    /// Animations alive, and of those, streaming.
    pub live: usize,
    pub streaming: usize,
    /// Since start: frames decoded, the time it took (decoder threads),
    /// and frames that weren't decoded yet when due.
    pub frames: u64,
    pub decode_ms: f64,
    pub late: u64,
}

pub fn stats() -> Stats {
    Stats {
        live: LIVE.load(Ordering::Relaxed),
        streaming: STREAMING.load(Ordering::Relaxed),
        frames: DECODED.load(Ordering::Relaxed),
        decode_ms: DECODE_NANOS.load(Ordering::Relaxed) as f64 / 1e6,
        late: LATE.load(Ordering::Relaxed),
    }
}

#[derive(Clone)]
struct Decoded {
    image: Arc<RenderImage>,
    delay: Duration,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    /// First loop: shown frames are kept while the total stays small.
    Collecting,
    /// Too big to keep: [`AHEAD`] frames past the current one.
    Streaming,
    /// Every frame decoded and kept; the decoder let go of the file.
    Complete,
    /// The file broke after the first frames: the current frame stays.
    Ended,
}

struct State {
    current: Decoded,
    ahead: VecDeque<Decoded>,
    /// Collecting: the frames already shown, in order.
    shown: Vec<Decoded>,
    mode: Mode,
    /// When the current frame's time is up (None until first drawn).
    until: Option<Instant>,
    last_seen: Option<Instant>,
    /// Where the next frame was wanted before it was decoded.
    starved: Vec<Shower>,
    /// The frame due now wasn't decoded in time (counted once).
    late: bool,
    /// [`AnimatedImage::current`]'s copy of a frame, and that frame's id.
    still: Option<(ImageId, Arc<RenderImage>)>,
}

impl State {
    fn held_bytes(&self, frame_bytes: usize) -> usize {
        (self.shown.len() + 1 + self.ahead.len()) * frame_bytes
    }
}

/// A view showing an animation, in a window.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Shower {
    view: EntityId,
    window: AnyWindowHandle,
}

struct Shared {
    id: u64,
    /// The atlas tile every frame draws from.
    tile: ImageId,
    size: Size<DevicePixels>,
    frame_bytes: usize,
    tx: Sender<Msg>,
    state: Mutex<State>,
}

impl Drop for Shared {
    fn drop(&mut self) {
        LIVE.fetch_sub(1, Ordering::Relaxed);
        let mode = self.state.get_mut().map(|s| s.mode).unwrap_or(Mode::Ended);
        if mode == Mode::Streaming {
            STREAMING.fetch_sub(1, Ordering::Relaxed);
        }
        let _ = self.tx.send(Msg::Close(self.id));
        gpui::release_shared_tile(self.tile);
    }
}

/// What [`AnimatedImage::advance`] did.
struct Step {
    /// The frame on screen now.
    image: Arc<RenderImage>,
    /// When the next frame is due (None: it isn't decoded yet).
    wake: Option<Instant>,
}

/// One animated image; clones share the frames and the playback.
#[derive(Clone)]
pub struct AnimatedImage(Arc<Shared>);

impl AnimatedImage {
    /// Decode the start of an animated GIF / WebP / APNG, or a WebM with
    /// alpha (found by its EBML header, not its name), every frame run
    /// through `process` (RGBA in, RGBA out). None for a still or a broken
    /// file. Blocks until a decoder thread has the first two frames: call it
    /// from a worker, never the UI thread.
    pub fn open(
        bytes: &[u8],
        process: impl Fn(RgbaImage) -> RgbaImage + Send + 'static,
    ) -> Option<Self> {
        Self::open_at(None, bytes, process)
    }

    pub fn open_at(
        url: Option<&str>,
        bytes: &[u8],
        process: impl Fn(RgbaImage) -> RgbaImage + Send + 'static,
    ) -> Option<Self> {
        let source = Source::of(bytes, url)?;
        // the least busy decoder thread, by the source pixels it decodes
        let load = source.pixels();
        let thread = (0..threads())
            .min_by_key(|&t| LOAD[t].load(Ordering::Relaxed))
            .unwrap_or(0);
        LOAD[thread].fetch_add(load, Ordering::Relaxed);
        let (reply, answer) = mpsc::sync_channel(1);
        let sent = pool()[thread].send(Msg::Open(Open {
            source,
            process: Box::new(process),
            load,
            reply,
        }));
        let opened = sent.ok().and_then(|_| answer.recv().ok()).flatten();
        if opened.is_none() {
            LOAD[thread].fetch_sub(load, Ordering::Relaxed);
        }
        opened
    }

    pub fn seen_within(&self, window: Duration) -> bool {
        self.0
            .state
            .lock()
            .unwrap()
            .last_seen
            .is_some_and(|seen| seen.elapsed() <= window)
    }

    /// Its size in device pixels (every frame has it).
    pub fn size(&self) -> Size<DevicePixels> {
        self.0.size
    }

    /// The frame on screen now, without advancing, as a still: a picture of
    /// its own. The frames draw from the animation's shared atlas tile, which
    /// shows each new frame where it is drawn, so a still drawn from it would
    /// play along (and keep the animation going while it is on screen). Kept
    /// until the frame on screen changes.
    pub fn current(&self) -> Arc<RenderImage> {
        let mut s = self.0.state.lock().unwrap();
        let frame = s.current.image.clone();
        if let Some((of, still)) = &s.still
            && *of == frame.id
        {
            return still.clone();
        }
        let still = still_of(&frame);
        s.still = Some((frame.id, still.clone()));
        still
    }

    /// The frame on screen now, drawing from the shared tile: for a layout,
    /// or a paint that doesn't show it (clipped away).
    fn shown(&self) -> Arc<RenderImage> {
        self.0.state.lock().unwrap().current.image.clone()
    }

    /// The frame for a picture painted at `bounds`: on screen (inside the
    /// content mask) it plays ([`Self::frame`]); off screen it holds its
    /// frame and wakes nothing, as a browser stops animating an image that
    /// isn't visible.
    pub fn frame_in(
        &self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> Arc<RenderImage> {
        if window.content_mask().bounds.intersects(&bounds) {
            self.frame(window, cx)
        } else {
            self.shown()
        }
    }

    /// The frame due now, for a draw in progress (render, layout or paint)
    /// that shows it: advances the playback, and shows the next frame when it
    /// is due ([`tick`]).
    pub fn frame(&self, window: &mut Window, cx: &mut App) -> Arc<RenderImage> {
        // software rendering: the animation holds its frame (each new one is
        // drawn on the CPU)
        if crate::theme::software_rendering() {
            return self.shown();
        }
        let shower = Shower {
            view: window.current_view(),
            window: window.window_handle(),
        };
        let step = self.advance(Instant::now(), shower);
        if let Some(at) = step.wake {
            schedule(&self.0, shower, at, cx);
        }
        step.image
    }

    /// Plays the animation up to `now` and returns the frame on screen.
    /// When the next frame isn't decoded yet, the decoder wakes `shower`.
    fn advance(&self, now: Instant, shower: Shower) -> Step {
        let mut retired = Vec::new();
        let (step, refill) = {
            let mut s = self.0.state.lock().unwrap();
            if let (Some(seen), Some(until)) = (s.last_seen, s.until)
                && now.saturating_duration_since(seen) > PAUSED_AFTER
            {
                // nothing drew it for a while: go on from where it stopped
                s.until = Some(now + until.saturating_duration_since(seen));
            }
            s.last_seen = Some(now);
            let delay = s.current.delay;
            let mut until = *s.until.get_or_insert(now + delay);
            let mut advanced = false;
            while until <= now {
                let Some(next) = s.ahead.pop_front() else {
                    break;
                };
                let old = std::mem::replace(&mut s.current, next);
                match s.mode {
                    Mode::Complete => s.ahead.push_back(old),
                    Mode::Collecting => s.shown.push(old),
                    Mode::Streaming | Mode::Ended => retired.push(old.image),
                }
                until += s.current.delay;
                if now.saturating_duration_since(until) > RESYNC_AFTER {
                    until = now + s.current.delay;
                }
                advanced = true;
            }
            s.until = Some(until);
            if advanced {
                s.late = false;
            }
            let wake = if until > now {
                Some(until)
            } else {
                // late: the decoder wakes the view when the frame lands
                if !s.late && matches!(s.mode, Mode::Collecting | Mode::Streaming) {
                    s.late = true;
                    LATE.fetch_add(1, Ordering::Relaxed);
                }
                if !s.starved.contains(&shower) {
                    s.starved.push(shower);
                }
                None
            };
            let refill = advanced
                && matches!(s.mode, Mode::Collecting | Mode::Streaming)
                && s.ahead.len() < AHEAD;
            (
                Step {
                    image: s.current.image.clone(),
                    wake,
                },
                refill,
            )
        };
        // shown frames leave memory outside the lock (they were never in the
        // atlas: the shared tile was)
        drop(retired);
        if refill {
            let _ = self.0.tx.send(Msg::Refill);
        }
        step
    }
}

/// The animation's next frame is due where `shower` shows it: written over
/// the shared tile, and the window's last frame shown again, with no view
/// drawn. When the window didn't draw the tile last frame (scrolled away,
/// covered, a view not drawn yet) or can't rewrite it, the view draws
/// instead, as it would for any change ([`AnimatedImage::frame`]).
fn tick(anim: &AnimatedImage, shower: Shower, window: &mut Window, cx: &mut App) {
    let step = anim.advance(Instant::now(), shower);
    if !window.show_shared_frame(&step.image) {
        cx.notify(shower.view);
        return;
    }
    if let Some(at) = step.wake {
        schedule(&anim.0, shower, at, cx);
    }
}

thread_local! {
    /// The next tick already scheduled per animation and view (UI thread).
    static WAKES: RefCell<HashMap<(u64, Shower), Instant>> = RefCell::new(HashMap::new());
}

/// Show `shared`'s frame due at `at` where `shower` shows it ([`tick`]),
/// unless a tick no later than that is pending.
fn schedule(shared: &Arc<Shared>, shower: Shower, at: Instant, cx: &mut App) {
    let key = (shared.id, shower);
    let now = Instant::now();
    let pending = WAKES.with(|w| {
        let mut w = w.borrow_mut();
        if let Some(&t) = w.get(&key)
            && t > now
            && t <= at
        {
            return true;
        }
        w.insert(key, at);
        false
    });
    if pending {
        return;
    }
    let delay = at.saturating_duration_since(now);
    let shared = Arc::downgrade(shared);
    cx.spawn(async move |cx| {
        cx.background_executor().timer(delay).await;
        cx.update(|cx| {
            let ours = WAKES.with(|w| {
                let mut w = w.borrow_mut();
                let ours = w.get(&key) == Some(&at);
                if ours {
                    w.remove(&key);
                }
                ours
            });
            // a later frame() scheduled an earlier tick, which runs instead
            if !ours {
                return;
            }
            let Some(shared) = shared.upgrade() else {
                return;
            };
            let anim = AnimatedImage(shared);
            let _ = cx.update_window(shower.window, |_, window, cx| {
                tick(&anim, shower, window, cx);
            });
        });
    })
    .detach();
}

/// A picture that may be animated: what pages hold and draw.
#[derive(Clone)]
pub enum Picture {
    Still(Arc<RenderImage>),
    Animated(AnimatedImage),
}

impl Picture {
    /// The still, or the animation's frame on screen (not advancing it).
    pub fn still(&self) -> Arc<RenderImage> {
        match self {
            Picture::Still(image) => image.clone(),
            Picture::Animated(anim) => anim.current(),
        }
    }

    /// The still, or the animation's frame for a canvas painting it at
    /// `bounds` (see [`AnimatedImage::frame_in`]).
    pub fn frame_in(
        &self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> Arc<RenderImage> {
        match self {
            Picture::Still(image) => image.clone(),
            Picture::Animated(anim) => anim.frame_in(bounds, window, cx),
        }
    }

    pub fn size(&self) -> Size<DevicePixels> {
        match self {
            Picture::Still(image) => image.size(0),
            Picture::Animated(anim) => anim.size(),
        }
    }
}

impl From<Arc<RenderImage>> for Picture {
    fn from(image: Arc<RenderImage>) -> Self {
        Picture::Still(image)
    }
}

impl From<AnimatedImage> for Picture {
    fn from(anim: AnimatedImage) -> Self {
        Picture::Animated(anim)
    }
}

/// `img(picture)`: an animation plays through `ImageSource::Custom`, which
/// GPUI asks for the image at every layout and paint.
impl From<Picture> for ImageSource {
    fn from(picture: Picture) -> Self {
        match picture {
            Picture::Still(image) => ImageSource::Render(image),
            // laid out: its size; painted: plays while on screen
            Picture::Animated(anim) => ImageSource::Custom(Arc::new(move |window, cx| {
                Some(Ok(match window.painting_image_bounds() {
                    Some(bounds) => anim.frame_in(bounds, window, cx),
                    None => anim.shown(),
                }))
            })),
        }
    }
}

impl From<&Picture> for ImageSource {
    fn from(picture: &Picture) -> Self {
        picture.clone().into()
    }
}

// ---- decoder threads ------------------------------------------------------

enum Msg {
    Open(Open),
    /// The UI showed a frame: there is room ahead.
    Refill,
    Close(u64),
}

struct Open {
    source: Source,
    process: Process,
    /// Its source pixels, counted in LOAD while it decodes.
    load: u64,
    reply: SyncSender<Option<AnimatedImage>>,
}

/// One animation on its decoder thread. `image`'s frame iterators aren't
/// `Send`, so an animation stays on the thread that opened it.
struct Entry {
    id: u64,
    shared: Weak<Shared>,
    source: Source,
    frames: Frames<'static>,
    process: Process,
    /// Frames this pass through the file produced.
    pass_frames: usize,
    thread: usize,
    load: u64,
}

impl Drop for Entry {
    fn drop(&mut self) {
        LOAD[self.thread].fetch_sub(self.load, Ordering::Relaxed);
    }
}

impl Entry {
    fn wants_frame(&self) -> bool {
        let Some(shared) = self.shared.upgrade() else {
            return false;
        };
        let s = shared.state.lock().unwrap();
        match s.mode {
            Mode::Collecting => {
                s.ahead.len() < AHEAD
                    || s.held_bytes(shared.frame_bytes) + shared.frame_bytes <= KEEP_ALL_BYTES
            }
            Mode::Streaming => s.ahead.len() < AHEAD,
            Mode::Complete | Mode::Ended => false,
        }
    }
}

fn pool() -> &'static [Sender<Msg>] {
    static POOL: OnceLock<Vec<Sender<Msg>>> = OnceLock::new();
    POOL.get_or_init(|| {
        (0..threads())
            .map(|i| {
                let (tx, rx) = mpsc::channel();
                let own = tx.clone();
                let _ = std::thread::Builder::new()
                    .name(format!("anim-decode-{i}"))
                    .spawn(move || run(i, rx, own));
                tx
            })
            .collect()
    })
}

fn run(thread: usize, rx: Receiver<Msg>, tx: Sender<Msg>) {
    let mut entries: Vec<Entry> = Vec::new();
    let mut turn = 0usize;
    loop {
        // messages first; block only when no animation needs a frame
        loop {
            let busy = entries.iter().any(Entry::wants_frame);
            let msg = if busy {
                match rx.try_recv() {
                    Ok(msg) => msg,
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return,
                }
            } else {
                match rx.recv() {
                    Ok(msg) => msg,
                    Err(_) => return,
                }
            };
            match msg {
                Msg::Open(open) => {
                    let reply = open.reply.clone();
                    match start(open, thread, &tx) {
                        Some((entry, anim)) => {
                            entries.push(entry);
                            let _ = reply.send(Some(anim));
                        }
                        None => {
                            let _ = reply.send(None);
                        }
                    }
                }
                Msg::Refill => {}
                Msg::Close(id) => entries.retain(|e| e.id != id),
            }
        }
        // one frame for the next animation that needs one (round robin)
        let n = entries.len();
        let Some(index) = (0..n)
            .map(|k| (turn + k) % n)
            .find(|&i| entries[i].wants_frame())
        else {
            continue;
        };
        turn = index + 1;
        if !step(&mut entries[index]) {
            entries.swap_remove(index);
        }
    }
}

/// Decode one frame. False when the entry is done (whole, broken or gone).
fn step(entry: &mut Entry) -> bool {
    let Some(shared) = entry.shared.upgrade() else {
        return false;
    };
    let started = Instant::now();
    let next_frame = entry.frames.next();
    match next_frame {
        Some(Ok(frame)) => {
            let exact = matches!(entry.source, Source::Webm(_));
            let decoded = decode(frame, &entry.process, shared.tile, exact);
            DECODED.fetch_add(1, Ordering::Relaxed);
            DECODE_NANOS.fetch_add(started.elapsed().as_nanos() as u64, Ordering::Relaxed);
            entry.pass_frames += 1;
            let mut s = shared.state.lock().unwrap();
            s.ahead.push_back(decoded);
            if s.mode == Mode::Collecting && s.held_bytes(shared.frame_bytes) > KEEP_ALL_BYTES {
                s.mode = Mode::Streaming;
                STREAMING.fetch_add(1, Ordering::Relaxed);
                s.shown.clear();
            }
            wake_starved(&shared, std::mem::take(&mut s.starved));
            true
        }
        // the end of a pass (or a broken frame, which ends it too)
        _ => {
            let mut s = shared.state.lock().unwrap();
            match s.mode {
                Mode::Collecting => {
                    // small enough: every frame stays, in playing order
                    s.mode = Mode::Complete;
                    let shown = std::mem::take(&mut s.shown);
                    s.ahead.extend(shown);
                    wake_starved(&shared, std::mem::take(&mut s.starved));
                    false
                }
                Mode::Streaming if entry.pass_frames > 0 => match entry.source.frames() {
                    Some(frames) => {
                        entry.frames = frames;
                        entry.pass_frames = 0;
                        true
                    }
                    None => {
                        s.mode = Mode::Ended;
                        false
                    }
                },
                _ => {
                    s.mode = Mode::Ended;
                    false
                }
            }
        }
    }
}

/// Show the frame where it was wanted before it was decoded ([`tick`]).
fn wake_starved(shared: &Arc<Shared>, showers: Vec<Shower>) {
    if showers.is_empty() {
        return;
    }
    let shared = Arc::downgrade(shared);
    crate::ui_thread::invoke(move |cx| {
        let Some(shared) = shared.upgrade() else {
            return;
        };
        let anim = AnimatedImage(shared);
        for shower in showers {
            let _ = cx.update_window(shower.window, |_, window, cx| {
                tick(&anim, shower, window, cx);
            });
        }
    });
}

fn start(open: Open, thread: usize, tx: &Sender<Msg>) -> Option<(Entry, AnimatedImage)> {
    let Open {
        source,
        process,
        load,
        ..
    } = open;
    let mut frames = source.frames()?;
    let exact = matches!(source, Source::Webm(_));
    let tile = RenderImage::new_shared_tile();
    let first = decode(frames.next()?.ok()?, &process, tile, exact);
    // a still has one frame
    let second = decode(frames.next()?.ok()?, &process, tile, exact);
    let size = first.image.size(0);
    let frame_bytes = size.width.0.max(0) as usize * size.height.0.max(0) as usize * 4;
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let shared = Arc::new(Shared {
        id,
        tile,
        size,
        frame_bytes,
        tx: tx.clone(),
        state: Mutex::new(State {
            current: first,
            ahead: VecDeque::from([second]),
            shown: Vec::new(),
            mode: Mode::Collecting,
            until: None,
            last_seen: None,
            starved: Vec::new(),
            late: false,
            still: None,
        }),
    });
    LIVE.fetch_add(1, Ordering::Relaxed);
    let entry = Entry {
        id,
        shared: Arc::downgrade(&shared),
        source,
        frames,
        process,
        pass_frames: 2,
        thread,
        load,
    };
    Some((entry, AnimatedImage(shared)))
}

/// A copy of `frame` with no shared tile (`frame` itself if it has no
/// pixels, which a decoded frame always has).
fn still_of(frame: &Arc<RenderImage>) -> Arc<RenderImage> {
    let size = frame.size(0);
    let pixels = frame.as_bytes(0).map(<[u8]>::to_vec).and_then(|bytes| {
        RgbaImage::from_raw(
            size.width.0.max(0) as u32,
            size.height.0.max(0) as u32,
            bytes,
        )
    });
    match pixels {
        Some(pixels) => Arc::new(RenderImage::new(vec![image::Frame::new(pixels)])),
        None => frame.clone(),
    }
}

fn decode(frame: image::Frame, process: &Process, tile: ImageId, exact: bool) -> Decoded {
    let delay = if exact {
        Duration::from(frame.delay())
    } else {
        chromium_delay(frame.delay())
    };
    let mut rgba = process(frame.into_buffer());
    hydra_anim::to_bgra(&mut rgba);
    Decoded {
        image: Arc::new(RenderImage::new(vec![image::Frame::new(rgba)]).sharing_tile(tile)),
        delay,
    }
}
