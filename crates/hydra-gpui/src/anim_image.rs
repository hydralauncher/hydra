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
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender, TryRecvError};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use gpui::{
    AnyWindowHandle, App, AppContext, Bounds, DevicePixels, EntityId, ImageId, ImageSource, Pixels,
    RenderImage, Size, Window,
};
use hydra_media::original::Original;
use image::{Frames, RgbaImage};

use hydra_anim::{animated_size, open_frames_from};
pub use hydra_anim::{chromium_delay, fill, fit_inside, fit_width};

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
const REST_AFTER: [(Duration, Duration); 2] = [
    (Duration::from_secs(10), Duration::from_millis(250)),
    (Duration::from_secs(60), Duration::from_millis(600)),
];

type Process = Box<dyn Fn(RgbaImage) -> RgbaImage + Send>;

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
    index: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    /// First loop: shown frames are kept while the total stays small.
    Collecting,
    /// Too big to keep: [`AHEAD`] frames past the current one.
    Streaming,
    /// Every frame decoded and kept; the decoder let go of the file.
    Complete,
    Resting,
    /// The file broke after the first frames: the current frame stays.
    Ended,
}

struct State {
    current: Decoded,
    ahead: VecDeque<Decoded>,
    /// Collecting: the frames already shown, in order.
    shown: Vec<Decoded>,
    mode: Mode,
    resume: Mode,
    just_woken: bool,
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
    fn new(current: Decoded, ahead: Decoded) -> Self {
        State {
            current,
            ahead: VecDeque::from([ahead]),
            shown: Vec::new(),
            mode: Mode::Collecting,
            resume: Mode::Collecting,
            just_woken: false,
            until: None,
            last_seen: None,
            starved: Vec::new(),
            late: false,
            still: None,
        }
    }

    fn held(&self) -> usize {
        self.shown.len() + 1 + self.ahead.len()
    }

    fn held_bytes(&self, frame_bytes: usize) -> usize {
        self.held() * frame_bytes
    }

    fn set_mode(&mut self, mode: Mode) {
        let old = std::mem::replace(&mut self.mode, mode);
        match (old == Mode::Streaming, mode == Mode::Streaming) {
            (false, true) => STREAMING.fetch_add(1, Ordering::Relaxed),
            (true, false) => STREAMING.fetch_sub(1, Ordering::Relaxed),
            _ => return,
        };
    }

    fn complete(&mut self) {
        self.set_mode(Mode::Complete);
        let shown = std::mem::take(&mut self.shown);
        self.ahead.extend(shown);
    }

    fn rest(&mut self) {
        self.resume = match self.mode {
            Mode::Complete => Mode::Collecting,
            mode => mode,
        };
        self.set_mode(Mode::Resting);
        self.ahead = VecDeque::new();
        self.shown = Vec::new();
        self.still = None;
    }

    fn next_until(&mut self, until: Instant, now: Instant) -> Instant {
        let next = until + self.current.delay;
        let woken = std::mem::take(&mut self.just_woken) && until < now;
        if woken || now.saturating_duration_since(next) > RESYNC_AFTER {
            now + self.current.delay
        } else {
            next
        }
    }

    fn wake(&mut self) -> bool {
        if self.mode != Mode::Resting {
            return false;
        }
        self.set_mode(self.resume);
        self.just_woken = true;
        true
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
        if let Ok(state) = self.state.get_mut() {
            state.set_mode(Mode::Ended);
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
    /// Decode the start of an animated GIF / WebP / APNG, every frame run
    /// through `process` (RGBA in, RGBA out). None for a still or a broken
    /// file. Blocks until a decoder thread has the first two frames: call it
    /// from a worker, never the UI thread.
    pub fn open(
        original: &Original,
        process: impl Fn(RgbaImage) -> RgbaImage + Send + 'static,
    ) -> Option<Self> {
        let (w, h) = animated_size(original.reader())?;
        // the least busy decoder thread, by the source pixels it decodes
        let load = u64::from(w) * u64::from(h);
        let thread = (0..threads())
            .min_by_key(|&t| LOAD[t].load(Ordering::Relaxed))
            .unwrap_or(0);
        LOAD[thread].fetch_add(load, Ordering::Relaxed);
        let (reply, answer) = mpsc::sync_channel(1);
        let sent = pool()[thread].send(Msg::Open(Open {
            original: original.clone(),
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
        // software rendering or an inactive window: the animation holds its
        // frame (on software rendering each new one is drawn on the CPU)
        if crate::theme::software_rendering() || paused(window, cx) {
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
            let woken = s.wake() || s.last_seen.is_none();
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
                    Mode::Streaming | Mode::Ended | Mode::Resting => retired.push(old.image),
                }
                until = s.next_until(until, now);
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
            let refill = (woken || advanced && s.ahead.len() < AHEAD)
                && matches!(s.mode, Mode::Collecting | Mode::Streaming);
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

pub(crate) fn paused(window: &Window, cx: &App) -> bool {
    !window.is_window_active()
        && crate::achievement_notification::host_window(cx) != Some(window.window_handle())
}

/// The animation's next frame is due where `shower` shows it: written over
/// the shared tile, and the window's last frame shown again, with no view
/// drawn. When the window didn't draw the tile last frame (scrolled away,
/// covered, a view not drawn yet) or can't rewrite it, the view draws
/// instead, as it would for any change ([`AnimatedImage::frame`]).
fn tick(anim: &AnimatedImage, shower: Shower, window: &mut Window, cx: &mut App) {
    if paused(window, cx) {
        return;
    }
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
    original: Original,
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
    original: Original,
    frames: Option<Frames<'static>>,
    process: Process,
    /// Frames this pass through the file produced.
    pass_frames: usize,
    skip: usize,
    total: Option<usize>,
    decoded: u32,
    decode_time: Duration,
    opened: Instant,
    thread: usize,
    load: u64,
    counted: bool,
}

impl Drop for Entry {
    fn drop(&mut self) {
        self.close();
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
                    || s.last_seen.is_some()
                        && s.held_bytes(shared.frame_bytes) + shared.frame_bytes <= KEEP_ALL_BYTES
            }
            Mode::Streaming => s.ahead.len() < AHEAD,
            Mode::Complete | Mode::Ended | Mode::Resting => false,
        }
    }

    fn next_frame(&mut self, shared: &Shared) -> Option<image::Frame> {
        if self.frames.is_none() {
            self.skip = shared.state.lock().unwrap().current.index + 1;
            self.reopen();
        }
        self.frames.as_mut()?.next()?.ok()
    }

    fn reopen(&mut self) {
        self.pass_frames = 0;
        self.frames = open_frames_from(self.original.reader());
        if !std::mem::replace(&mut self.counted, true) {
            LOAD[self.thread].fetch_add(self.load, Ordering::Relaxed);
        }
    }

    fn close(&mut self) {
        self.frames = None;
        if std::mem::replace(&mut self.counted, false) {
            LOAD[self.thread].fetch_sub(self.load, Ordering::Relaxed);
        }
    }

    fn rests_at(&self) -> Option<Instant> {
        let shared = self.shared.upgrade()?;
        let s = shared.state.lock().unwrap();
        if matches!(s.mode, Mode::Resting | Mode::Ended) {
            return None;
        }
        let resume = self.decode_time / self.decoded.max(1) * (s.current.index as u32 + 2);
        let seen = s.last_seen.max(s.until).unwrap_or(self.opened);
        rest_after(resume).map(|after| seen + after)
    }

    fn rest(&mut self) {
        self.close();
        if let Some(shared) = self.shared.upgrade() {
            shared.state.lock().unwrap().rest();
        }
    }
}

fn rest_after(resume: Duration) -> Option<Duration> {
    REST_AFTER
        .iter()
        .find(|(_, at_most)| resume <= *at_most)
        .map(|(after, _)| *after)
}

fn rest_unseen(entries: &mut [Entry]) -> Option<Duration> {
    let now = Instant::now();
    let mut next: Option<Instant> = None;
    let mut rested = false;
    for entry in entries {
        match entry.rests_at() {
            Some(at) if at <= now => {
                entry.rest();
                rested = true;
            }
            Some(at) => next = Some(next.map_or(at, |next| next.min(at))),
            None => {}
        }
    }
    if rested {
        hydra_media::images::release_free_memory();
    }
    next.map(|at| at - now)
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

enum Received {
    Message(Msg),
    Nothing,
    Closed,
}

fn receive(rx: &Receiver<Msg>, entries: &mut [Entry]) -> Received {
    if entries.iter().any(Entry::wants_frame) {
        return match rx.try_recv() {
            Ok(msg) => Received::Message(msg),
            Err(TryRecvError::Empty) => Received::Nothing,
            Err(TryRecvError::Disconnected) => Received::Closed,
        };
    }
    loop {
        let received = match rest_unseen(entries) {
            Some(wait) => rx.recv_timeout(wait),
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match received {
            Ok(msg) => return Received::Message(msg),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Received::Closed,
        }
    }
}

fn run(thread: usize, rx: Receiver<Msg>, tx: Sender<Msg>) {
    let mut entries: Vec<Entry> = Vec::new();
    let mut turn = 0usize;
    loop {
        // messages first; block only when no animation needs a frame
        loop {
            let msg = match receive(&rx, &mut entries) {
                Received::Message(msg) => msg,
                Received::Nothing => break,
                Received::Closed => return,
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

/// Decode one frame. False when the entry is gone.
fn step(entry: &mut Entry) -> bool {
    let Some(shared) = entry.shared.upgrade() else {
        return false;
    };
    let started = Instant::now();
    if let Some(frame) = entry.next_frame(&shared) {
        let index = entry.pass_frames;
        entry.pass_frames += 1;
        entry.decoded += 1;
        entry.decode_time += started.elapsed();
        if entry.skip > 0 {
            entry.skip -= 1;
            return true;
        }
        let decoded = decode(frame, &entry.process, shared.tile, index);
        DECODED.fetch_add(1, Ordering::Relaxed);
        DECODE_NANOS.fetch_add(started.elapsed().as_nanos() as u64, Ordering::Relaxed);
        let mut s = shared.state.lock().unwrap();
        s.ahead.push_back(decoded);
        if s.mode == Mode::Collecting {
            if s.held_bytes(shared.frame_bytes) > KEEP_ALL_BYTES {
                s.set_mode(Mode::Streaming);
                s.shown.clear();
            } else if entry.total == Some(s.held()) {
                s.complete();
                entry.close();
            }
        }
        wake_starved(&shared, std::mem::take(&mut s.starved));
        return true;
    }
    // the end of a pass (or a broken frame, which ends it too)
    let mut s = shared.state.lock().unwrap();
    entry.total = Some(entry.pass_frames);
    if s.mode == Mode::Collecting && s.held() == entry.pass_frames {
        // small enough: every frame stays, in playing order
        s.complete();
        entry.close();
        wake_starved(&shared, std::mem::take(&mut s.starved));
        return true;
    }
    let again = entry.pass_frames > 0 && {
        entry.skip = 0;
        entry.reopen();
        entry.frames.is_some()
    };
    if !again {
        s.set_mode(Mode::Ended);
        entry.close();
    }
    true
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
        original,
        process,
        load,
        ..
    } = open;
    let started = Instant::now();
    let mut frames = open_frames_from(original.reader())?;
    let tile = RenderImage::new_shared_tile();
    let first = frames.next()?.ok()?;
    // a still has one frame
    let second = frames.next()?.ok()?;
    let decode_time = started.elapsed();
    let first = decode(first, &process, tile, 0);
    let second = decode(second, &process, tile, 1);
    let size = first.image.size(0);
    let frame_bytes = size.width.0.max(0) as usize * size.height.0.max(0) as usize * 4;
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let shared = Arc::new(Shared {
        id,
        tile,
        size,
        frame_bytes,
        tx: tx.clone(),
        state: Mutex::new(State::new(first, second)),
    });
    LIVE.fetch_add(1, Ordering::Relaxed);
    let entry = Entry {
        id,
        shared: Arc::downgrade(&shared),
        original,
        frames: Some(frames),
        process,
        pass_frames: 2,
        skip: 0,
        total: None,
        decoded: 2,
        decode_time,
        opened: Instant::now(),
        thread,
        load,
        counted: true,
    };
    Some((entry, AnimatedImage(shared)))
}

/// A copy of `frame` with no shared tile (`frame` itself if it has no
/// pixels, which a decoded frame always has).
fn still_of(frame: &Arc<RenderImage>) -> Arc<RenderImage> {
    let size = frame.size(0);
    let pixels = frame
        .as_bytes(0)
        .map(|bytes| bytes.to_vec())
        .and_then(|bytes| {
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

fn decode(frame: image::Frame, process: &Process, tile: ImageId, index: usize) -> Decoded {
    let delay = chromium_delay(frame.delay());
    let mut rgba = process(frame.into_buffer());
    hydra_anim::to_bgra(&mut rgba);
    Decoded {
        image: Arc::new(RenderImage::new(vec![image::Frame::new(rgba)]).sharing_tile(tile)),
        delay,
        index,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::FrameBytes;

    const FRAMES: u8 = 9;

    fn gif(side: u32) -> &'static [u8] {
        let mut out = Vec::new();
        {
            let mut encoder = image::codecs::gif::GifEncoder::new(&mut out);
            encoder
                .set_repeat(image::codecs::gif::Repeat::Infinite)
                .unwrap();
            for i in 0..FRAMES {
                let color = image::Rgba([i * 20, 255 - i * 20, 40, 255]);
                encoder
                    .encode_frame(image::Frame::from_parts(
                        RgbaImage::from_pixel(side, side, color),
                        0,
                        0,
                        image::Delay::from_numer_denom_ms(50, 1),
                    ))
                    .unwrap();
            }
        }
        out.leak()
    }

    fn open(side: u32) -> (Entry, AnimatedImage, Receiver<Msg>) {
        let (tx, rx) = mpsc::channel();
        let (reply, _) = mpsc::sync_channel(1);
        let open = Open {
            original: Original::from(gif(side)),
            process: Box::new(|frame| frame),
            load: 1,
            reply,
        };
        LOAD[0].fetch_add(1, Ordering::Relaxed);
        let (entry, anim) = start(open, 0, &tx).unwrap();
        (entry, anim, rx)
    }

    fn fill_up(entry: &mut Entry) {
        while entry.wants_frame() {
            assert!(step(entry));
        }
    }

    fn next(anim: &AnimatedImage) -> (usize, FrameBytes) {
        let mut s = anim.0.state.lock().unwrap();
        s.last_seen = Some(Instant::now());
        s.wake();
        let next = s.ahead.pop_front().unwrap();
        let old = std::mem::replace(&mut s.current, next);
        match s.mode {
            Mode::Complete => s.ahead.push_back(old),
            Mode::Collecting => s.shown.push(old),
            _ => {}
        }
        (s.current.index, s.current.image.as_bytes(0).unwrap())
    }

    fn plays_on_after_resting(side: u32, expected: Mode) {
        let (mut entry, anim, _rx) = open(side);
        let mut pictures: Vec<Option<FrameBytes>> = vec![None; FRAMES as usize];
        let mut at = 0;
        for round in 0..60 {
            anim.0.state.lock().unwrap().wake();
            fill_up(&mut entry);
            if round > 30 {
                assert!(anim.0.state.lock().unwrap().mode == expected);
            }
            let (index, bytes) = next(&anim);
            at = (at + 1) % FRAMES as usize;
            assert_eq!(index, at);
            match &pictures[index] {
                Some(known) => assert!(*known == bytes),
                None => pictures[index] = Some(bytes),
            }
            if [3, 7, 8, 21].contains(&round) {
                entry.rest();
                let s = anim.0.state.lock().unwrap();
                assert!(s.mode == Mode::Resting && s.held() == 1);
                assert_eq!(s.current.index, at);
                assert!(entry.frames.is_none());
            }
        }
    }

    #[test]
    fn a_kept_animation_goes_on_at_its_frame() {
        plays_on_after_resting(16, Mode::Complete);
    }

    #[test]
    fn a_streamed_animation_goes_on_at_its_frame() {
        let side = ((KEEP_ALL_BYTES / 4 / 4) as f64).sqrt() as u32;
        plays_on_after_resting(side, Mode::Streaming);
    }

    #[test]
    fn the_first_frame_after_a_rest_plays_its_whole_delay() {
        let (_entry, anim, _rx) = open(16);
        let mut s = anim.0.state.lock().unwrap();
        let (now, late) = (Instant::now(), Duration::from_millis(300));
        let delay = s.current.delay;
        s.rest();
        assert!(s.wake());
        assert_eq!(s.next_until(now, now + late), now + late + delay);
        assert_eq!(s.next_until(now, now + late), now + delay);
    }

    #[test]
    fn a_long_way_back_keeps_the_decoder() {
        let ms = Duration::from_millis;
        assert!(rest_after(ms(100)) < rest_after(ms(500)));
        assert_eq!(rest_after(ms(5000)), None);
    }
}
