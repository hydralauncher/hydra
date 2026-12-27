//! The game page's images and trailer player.
//!
//! Images come through hydra-media's disk cache and HTTP client like the
//! library covers, decoded at the size they're drawn. Animated GIFs in Steam
//! descriptions, animated avatars and profile banners play through
//! `anim_image` (frames decoded while they play, a few at a time).
//! Everything the page loaded is dropped from the GPU atlas when the page
//! closes.
//!
//! Trailers: hydra-media's FFmpeg session decodes on its own threads and
//! hands frames to the UI thread. On Windows a hardware-decoded frame is an
//! NV12 texture shared with the renderer, painted as a surface (gpui-ce's
//! `WindowsVideoFrame`: no CPU copy, no atlas upload). Otherwise a frame is
//! BGRA pixels that become a new `RenderImage`, and the previous one is
//! dropped from the atlas.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::channel::mpsc::UnboundedSender;
use gpui::{RenderImage, Window};
use hydra_anim::resize::{resize, resize_exact, resize_to_fill};
use hydra_media::images::{self as media, Loader};
use hydra_media::original::Original;
use hydra_media::video;
use image::{DynamicImage, Frame, RgbaImage, imageops::FilterType};

use crate::anim_image::{AnimatedImage, Picture};
use crate::images::render_restorable;

/// A trailer frame on screen.
#[derive(Clone)]
pub enum VideoFrame {
    /// BGRA pixels in the sprite atlas.
    Image(Arc<RenderImage>),
    /// NV12 in a texture the decoder shares with the renderer, through the
    /// player's slot: the renderer reads the slot's frame when it draws, so a
    /// new frame shows with a present of the last scene (`Player::poll`).
    #[cfg(windows)]
    Surface(gpui::WindowsVideoSlot),
}

impl VideoFrame {
    pub(crate) fn new(
        picture: video::Picture,
        #[cfg(windows)] slot: &gpui::WindowsVideoSlot,
    ) -> Self {
        match picture {
            video::Picture::Pixels(pixels) => {
                VideoFrame::Image(Arc::new(RenderImage::new(vec![Frame::new(pixels)])))
            }
            #[cfg(windows)]
            video::Picture::Gpu(gpu) => {
                show_in(slot, video::Picture::Gpu(gpu));
                VideoFrame::Surface(slot.clone())
            }
        }
    }

    /// The frame's size in pixels.
    pub fn size(&self) -> gpui::Size<gpui::DevicePixels> {
        match self {
            VideoFrame::Image(image) => image.size(0),
            #[cfg(windows)]
            VideoFrame::Surface(slot) => slot.current().map(|f| f.size()).unwrap_or_default(),
        }
    }

    pub(crate) fn is_surface(&self) -> bool {
        match self {
            VideoFrame::Image(_) => false,
            #[cfg(windows)]
            VideoFrame::Surface(_) => true,
        }
    }

    /// Frees its atlas space (a surface frees itself when dropped).
    pub(crate) fn drop_from(self, window: &mut Window) {
        match self {
            VideoFrame::Image(image) => {
                let _ = window.drop_image(image);
            }
            #[cfg(windows)]
            VideoFrame::Surface(_) => {}
        }
    }
}

#[cfg(windows)]
pub(super) fn show_in(slot: &gpui::WindowsVideoSlot, picture: video::Picture) {
    use hydra_media::gpu_frames::ColorSpace;
    let video::Picture::Gpu(gpu) = picture else {
        return;
    };
    let color_space = match gpu.color {
        ColorSpace::Bt709Limited => gpui::VideoColorSpace::Bt709Limited,
        ColorSpace::Bt601Limited => gpui::VideoColorSpace::Bt601Limited,
        ColorSpace::Bt601Full => gpui::VideoColorSpace::Bt601Full,
    };
    slot.set(gpui::WindowsVideoFrame::new(
        gpu.handle(),
        gpu.id(),
        gpui::size(
            gpui::DevicePixels(gpu.width as i32),
            gpui::DevicePixels(gpu.height as i32),
        ),
        color_space,
        gpu.keepalive(),
    ));
}

/// What a [`Player::poll_change`] changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    None,
    /// Only the frame in the player's slot: present the last scene again.
    SlotFrame,
    Presented,
    /// The page shows something else: render it.
    Page,
}

#[derive(Clone, Copy, Debug)]
pub enum Recipe {
    /// As sent (the hero, the logo).
    Full,
    /// At most this many device pixels wide (keeps GIF animation).
    MaxWidth(u32),
    /// object-fit: cover into w x h device pixels.
    Fill(u32, u32),
    /// A backdrop blur: quarter size, blurred.
    Blur { sigma: f32 },
    /// object-fit: cover into w x h, then blurred (the classics backdrop).
    CoverBlur { w: u32, h: u32, sigma: f32 },
}

#[derive(Clone)]
pub struct Img {
    /// `img(image)` plays an animation; a canvas paints `image.frame(..)`.
    pub image: Picture,
    pub width: u32,
    pub height: u32,
}

impl Img {
    pub fn aspect(&self) -> f32 {
        self.width.max(1) as f32 / self.height.max(1) as f32
    }
}

pub struct Loaded {
    pub key: String,
    pub img: Option<Img>,
    pub millis: u128,
}

enum Slot {
    Loading,
    Ready(Img),
    Failed,
}

pub struct PageImages {
    slots: HashMap<String, Slot>,
    loader: Loader,
    tx: UnboundedSender<Loaded>,
    to_drop: Vec<Arc<RenderImage>>,
    /// Frames and bytes of everything currently held (for the report).
    pub atlas_bytes: u64,
}

impl PageImages {
    pub fn new(loader: Loader, tx: UnboundedSender<Loaded>) -> Self {
        Self {
            slots: HashMap::new(),
            loader,
            tx,
            to_drop: Vec::new(),
            atlas_bytes: 0,
        }
    }

    pub fn get(&self, key: &str) -> Option<&Img> {
        match self.slots.get(key) {
            Some(Slot::Ready(img)) => Some(img),
            _ => None,
        }
    }

    pub fn settled(&self, key: &str) -> bool {
        matches!(self.slots.get(key), Some(Slot::Ready(_) | Slot::Failed))
    }

    /// Load `url` under `key` once. Art a hover prefetch already decoded
    /// (`super::prefetch`) is ready at once.
    pub fn request(&mut self, key: &str, url: &str, recipe: Recipe) {
        self.request_at(key, url, recipe, false);
    }

    /// `request` ahead of the pictures already queued: the art the page's
    /// skeleton waits on, when the gallery thumbnails were asked first.
    pub fn request_first(&mut self, key: &str, url: &str, recipe: Recipe) {
        self.request_at(key, url, recipe, true);
    }

    fn request_at(&mut self, key: &str, url: &str, recipe: Recipe, first: bool) {
        if self.slots.contains_key(key) || url.is_empty() {
            return;
        }
        if let Some(img) = super::prefetch::take_art(url, recipe) {
            self.atlas_bytes += img_bytes(&img.image);
            self.slots.insert(key.to_string(), Slot::Ready(img));
            return;
        }
        self.slots.insert(key.to_string(), Slot::Loading);
        let (key, url, tx) = (key.to_string(), url.to_string(), self.tx.clone());
        let job = move |http: &reqwest::blocking::Client| {
            let started = Instant::now();
            let img = load(http, &url, recipe);
            let _ = tx.unbounded_send(Loaded {
                key,
                img,
                millis: started.elapsed().as_millis(),
            });
        };
        if first {
            self.loader.run_first(job);
        } else {
            self.loader.run(job);
        }
    }

    pub fn finish(&mut self, loaded: Loaded) {
        match loaded.img {
            Some(img) => {
                self.atlas_bytes += img_bytes(&img.image);
                self.slots.insert(loaded.key, Slot::Ready(img));
            }
            None => {
                log::warn!(target: "renderer", "image: {} failed to load", loaded.key);
                self.slots.insert(loaded.key, Slot::Failed);
            }
        }
    }

    /// Forget one image (it scrolled out of the media window).
    pub fn forget(&mut self, key: &str) {
        if let Some(Slot::Ready(img)) = self.slots.remove(key) {
            self.atlas_bytes = self.atlas_bytes.saturating_sub(img_bytes(&img.image));
            if let Picture::Still(image) = img.image {
                self.to_drop.push(image);
            }
        }
    }

    pub fn keys_with_prefix(&self, prefix: &str) -> Vec<String> {
        self.slots
            .keys()
            .filter(|k| k.starts_with(prefix))
            .cloned()
            .collect()
    }

    pub fn drop_evicted(&mut self, window: &mut Window) {
        for image in self.to_drop.drain(..) {
            let _ = window.drop_image(image);
        }
    }

    /// The page closed: every image leaves the GPU atlas.
    pub fn release(&mut self, window: &mut Window) {
        for (_, slot) in self.slots.drain() {
            if let Slot::Ready(Img {
                image: Picture::Still(image),
                ..
            }) = slot
            {
                let _ = window.drop_image(image);
            }
        }
        self.drop_evicted(window);
        self.atlas_bytes = 0;
    }
}

/// One frame's bytes (an animation holds a few at a time).
fn img_bytes(image: &Picture) -> u64 {
    let s = image.size();
    s.width.0 as u64 * s.height.0 as u64 * 4
}

/// Fetch (disk cache, HTTP, `local:` and plain paths) and decode one image.
/// Blocking: call from a worker.
pub(super) fn load(http: &reqwest::blocking::Client, url: &str, recipe: Recipe) -> Option<Img> {
    decode(&crate::images::fetch_from(http, url)?, recipe)
}

fn decode(original: &Original, recipe: Recipe) -> Option<Img> {
    // Animated GIFs, avatars and profile banners (GIF / WebP / APNG) play,
    // decoded while they play.
    if !matches!(recipe, Recipe::Blur { .. } | Recipe::CoverBlur { .. })
        && let Some(img) = decode_animated(original, recipe)
    {
        return Some(img);
    }
    let make = move |original: &Original| {
        Some(picture(media::open_bytes(&original.bytes()?)?, recipe).into_rgba8())
    };
    let pixels = make(original)?;
    let (width, height) = pixels.dimensions();
    Some(Img {
        image: render_restorable(pixels, original, make).into(),
        width,
        height,
    })
}

fn picture(img: DynamicImage, recipe: Recipe) -> DynamicImage {
    match recipe {
        Recipe::Full => img,
        Recipe::MaxWidth(max) if img.width() > max => {
            resize(&img, max, u32::MAX, FilterType::CatmullRom)
        }
        Recipe::MaxWidth(_) => img,
        Recipe::Fill(w, h) => resize_to_fill(&img, w.max(1), h.max(1), FilterType::CatmullRom),
        Recipe::CoverBlur { w, h, sigma } => {
            let cover = resize_to_fill(&img, w.max(1), h.max(1), FilterType::Triangle);
            drop(img);
            cover.blur(sigma)
        }
        Recipe::Blur { sigma } => {
            let small = resize_exact(
                &img,
                (img.width() / 4).max(1),
                (img.height() / 4).max(1),
                FilterType::Triangle,
            );
            drop(img);
            small.blur(sigma)
        }
    }
}

/// An animated GIF, WebP or APNG, each frame resized by `recipe` as it is
/// decoded. None for still images and other formats.
fn decode_animated(original: &Original, recipe: Recipe) -> Option<Img> {
    let anim = AnimatedImage::open(original, move |frame: RgbaImage| match recipe {
        Recipe::Fill(w, h) => crate::anim_image::fill(frame, w, h),
        Recipe::MaxWidth(max) => crate::anim_image::fit_width(frame, max),
        _ => frame,
    })?;
    let size = anim.size();
    Some(Img {
        image: Picture::Animated(anim),
        width: size.width.0 as u32,
        height: size.height.0 as u32,
    })
}

/// The trailers' volume and mute in `localStorage`: every trailer opens at
/// the last volume and mute.
const VOLUME_STORAGE_KEY: &str = "trailerVolume";
const MUTED_STORAGE_KEY: &str = "trailerMuted";

/// The stored volume: a finite number, clamped to 0..1, else 1.
fn stored_volume() -> f32 {
    crate::app::storage_get(VOLUME_STORAGE_KEY)
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .map_or(1.0, |v| v.clamp(0.0, 1.0) as f32)
}

/// Muted until something else is stored.
fn stored_muted() -> bool {
    crate::app::storage_get(MUTED_STORAGE_KEY).is_none_or(|s| s == "true")
}

/// Stores the volume and mute, only when they changed.
fn store_volume(volume: f32, muted: bool) {
    if stored_volume() == volume && stored_muted() == muted {
        return;
    }
    crate::app::storage_set(VOLUME_STORAGE_KEY, &volume.to_string());
    crate::app::storage_set(MUTED_STORAGE_KEY, if muted { "true" } else { "false" });
}

/// One trailer: hydra-media's FFmpeg session plus the frame on screen.
pub struct Player {
    /// None until the first play when trailers don't autoplay (only the
    /// start is preloaded before the big play button).
    session: Option<video::Session>,
    preload: Option<video::Preload>,
    _next: Option<video::Preload>,
    url: String,
    /// The progressive files' "HD" / "480p" (the quality menu's entries
    /// without HLS renditions); empty for a stream.
    pub sources: Vec<(gpui::SharedString, String)>,
    pub source_index: usize,
    /// The HLS renditions' heights, tallest first.
    pub levels: Vec<u32>,
    /// The seek preview: opened on the first hover over the progress bar.
    storyboard: Option<video::Storyboard>,
    /// The storyboard's frames by slice.
    previews: Vec<Option<Arc<RenderImage>>>,
    pub index: usize,
    pub frame: Option<VideoFrame>,
    retired: Vec<VideoFrame>,
    pub playing: bool,
    pub muted: bool,
    /// The volume slider's value (kept while muted).
    pub volume: f32,
    pub time: f64,
    pub duration: f64,
    pub waiting: bool,
    pub buffered_to: f64,
    pub ended: bool,
    /// The stream broke: playing, seeking or another quality opens it again.
    pub failed: bool,
    /// Played at least once (the big play button only shows before).
    pub started: bool,
    /// The rendition playing now (the quality menu's "Auto (720p)").
    pub active_height: u32,
    /// 0 = Auto, else a rendition's height.
    pub quality: u32,
    auto_height: u32,
    /// `loop` on the carousel's inline player.
    pub looping: bool,
    pub frame_size: (u32, u32),
    /// The largest box (device pixels) a frame was painted in since the last
    /// tick: the decoder scales frames down to it (`Player::paint_frame`).
    pub fit: std::rc::Rc<std::cell::Cell<(u32, u32)>>,
    /// The box last handed to the session.
    sent_fit: (u32, u32),
    /// The trailer's slide (its frame, or its poster before the first one)
    /// was painted on screen since the last `tick` (`mark_seen`): the page
    /// redraws for new frames only then (`GamePage::video_vsync`).
    pub seen: std::rc::Rc<std::cell::Cell<bool>>,
    /// Where GPU frames go (`VideoFrame::Surface`).
    #[cfg(windows)]
    slot: gpui::WindowsVideoSlot,
    #[cfg(windows)]
    thread: Option<super::video_thread::VideoThread>,
    #[cfg(windows)]
    missed_at: Option<Instant>,
    fed: u64,
    /// The last `advance` only put a new frame in `slot` (same size): the
    /// scene already shows the slot, so presenting it again shows the frame.
    slot_only: bool,
    /// Presentation times of the frames shown (for the video's frame rate).
    pub shown: Vec<Instant>,
    /// Time spent turning frames into images on the UI thread.
    pub convert_ms: f64,
}

const CHECK_EVERY: Duration = Duration::from_millis(50);
const ENDING_SECONDS: f64 = 0.5;
#[cfg(windows)]
const RETRY_APART_AFTER: Duration = Duration::from_secs(1);

/// Auto's highest rendition on software rendering (about the game page's slot
/// in a 1280px window), since every decoded pixel costs CPU there.
const SOFTWARE_AUTO_HEIGHT: u32 = 480;

pub fn preload(url: String, height: u32) -> video::Preload {
    video::Preload::open(url, 0, auto_height(height))
}

fn auto_height(height: u32) -> u32 {
    if crate::theme::software_rendering() {
        height.min(SOFTWARE_AUTO_HEIGHT)
    } else {
        height
    }
}

impl Player {
    /// At the stored volume and mute; `height` picks the HLS rendition.
    /// `autoplay` (the `autoplayGameTrailers` preference) starts it at once,
    /// else it waits for a play.
    pub fn open(
        index: usize,
        url: String,
        sources: Vec<(gpui::SharedString, String)>,
        height: u32,
        autoplay: bool,
        next: Option<String>,
    ) -> Self {
        let mut player = Player {
            session: None,
            preload: None,
            _next: None,
            url,
            sources,
            source_index: 0,
            levels: Vec::new(),
            storyboard: None,
            previews: vec![None; video::STORYBOARD_FRAMES],
            index,
            frame: None,
            retired: Vec::new(),
            playing: false,
            muted: stored_muted(),
            volume: stored_volume(),
            time: 0.0,
            duration: 0.0,
            waiting: false,
            buffered_to: 0.0,
            ended: false,
            failed: false,
            started: false,
            active_height: 0,
            quality: 0,
            auto_height: auto_height(height),
            looping: true,
            frame_size: (0, 0),
            fit: Default::default(),
            sent_fit: (0, 0),
            seen: Default::default(),
            #[cfg(windows)]
            slot: gpui::WindowsVideoSlot::new(),
            #[cfg(windows)]
            thread: None,
            #[cfg(windows)]
            missed_at: None,
            fed: 0,
            slot_only: false,
            shown: Vec::new(),
            convert_ms: 0.0,
        };
        if autoplay {
            player.start(0.0);
        } else {
            let height = player.auto_height;
            player.preload = Some(video::Preload::open(player.source_url(), 0, height));
        }
        player._next = next.map(|next| {
            let height = player.auto_height;
            video::Preload::open_after(player.source_url(), next, 0, height)
        });
        player
    }

    fn source_url(&self) -> String {
        self.sources
            .get(self.source_index)
            .map_or_else(|| self.url.clone(), |(_, url)| url.clone())
    }

    /// Opens the session (at `at` seconds) and plays it.
    fn start(&mut self, at: f64) {
        let height = if self.quality == 0 {
            self.auto_height
        } else {
            self.quality
        };
        self.preload.take_if(|preload| !preload.is_ready());
        let url = self.source_url();
        let mut session =
            video::Session::open(self.index as i32, url, self.quality, height, self.level());
        if at > 0.0 {
            session.seek(at);
        }
        session.play();
        crate::services::mem_stats::settle_soon();
        self.session = Some(session);
        self.fed = 0;
        #[cfg(windows)]
        {
            self.thread = None;
        }
        self.sent_fit = (0, 0);
        self.failed = false;
        self.playing = true;
        self.started = true;
        self.waiting = true;
    }

    /// Reopens a broken stream at `at`, in the same play state (a failed one
    /// plays). False when it isn't broken.
    fn reopen_broken(&mut self, at: f64) -> bool {
        if !self.session.as_ref().is_some_and(video::Session::broken) {
            return false;
        }
        let playing = self.failed || self.playing;
        self.start(at);
        if !playing {
            self.pause();
        }
        true
    }

    pub fn toggle(&mut self) {
        if self.playing {
            self.pause();
        } else {
            self.play();
        }
    }

    /// Toggles mute: unmuting at volume 0 restores the volume to .5.
    pub fn toggle_mute(&mut self) {
        if self.muted || self.volume == 0.0 {
            if self.volume == 0.0 {
                self.volume = 0.5;
            }
            self.muted = false;
        } else {
            self.muted = true;
        }
        self.volume_changed();
    }

    /// What the speaker plays at (0 while muted).
    pub fn level(&self) -> f32 {
        if self.muted { 0.0 } else { self.volume }
    }

    /// The volume slider: 0 mutes, anything else unmutes.
    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
        self.muted = self.volume == 0.0;
        self.volume_changed();
    }

    fn volume_changed(&mut self) {
        let level = self.level();
        if let Some(session) = self.session.as_mut() {
            session.set_volume(level);
        }
        store_volume(self.volume, self.muted);
    }

    pub fn play(&mut self) {
        // a paused player isn't polled: see a failure before resuming
        self.advance();
        if self.session.is_none() {
            self.start(0.0);
            return;
        }
        if self.failed {
            self.start(self.time);
            return;
        }
        if self.ended {
            self.seek(0.0);
            self.ended = false;
        }
        if !self.playing {
            if let Some(session) = self.session.as_mut() {
                session.play();
            }
            self.playing = true;
        }
        self.started = true;
    }

    pub fn pause(&mut self) {
        if self.playing {
            if let Some(session) = self.session.as_mut() {
                session.pause();
            }
            self.playing = false;
        }
    }

    /// The quality: 0 = Auto (the rendition for the view), else a height.
    pub fn set_quality(&mut self, quality: u32) {
        if quality == self.quality {
            return;
        }
        self.quality = quality;
        if self.reopen_broken(self.time) {
            return;
        }
        let auto_height = self.auto_height;
        match self.session.as_mut() {
            Some(session) if quality == 0 => session.set_auto_quality(auto_height),
            Some(session) => session.set_quality(quality),
            None => {}
        }
    }

    /// The other progressive file, from the same time and in the same play
    /// state.
    pub fn select_source(&mut self, index: usize) {
        if index == self.source_index || index >= self.sources.len() {
            return;
        }
        self.source_index = index;
        if self.session.is_none() {
            return;
        }
        let (time, playing) = (self.time, self.failed || self.playing && !self.ended);
        self.session = None;
        self.ended = false;
        self.start(time);
        if !playing {
            self.pause();
        }
    }

    /// "Auto" follows the view: the viewer asks for more than the carousel.
    pub fn set_auto_height(&mut self, height: u32) {
        let height = auto_height(height);
        if self.auto_height != height {
            self.auto_height = height;
            if self.quality == 0
                && let Some(session) = self.session.as_mut()
            {
                session.set_auto_quality(height);
            }
        }
    }

    pub fn seek(&mut self, seconds: f64) {
        let target = seconds.clamp(0.0, self.duration.max(0.0));
        if self.reopen_broken(target) {
            return;
        }
        if let Some(session) = self.session.as_mut() {
            session.seek(target);
        }
    }

    /// The presenter, from the page's render: picks up the frame due at the
    /// playback clock and hands the decoder the box the last frame painted
    /// it in. Returns true when a new frame arrived.
    pub fn tick(&mut self) -> bool {
        self.seen.set(false);
        // the box the frames were painted in (kept while nothing paints them)
        let painted = self.fit.replace((0, 0));
        if let Some(session) = self.session.as_mut()
            && painted != (0, 0)
            && painted != self.sent_fit
        {
            session.set_fit(painted.0, painted.1);
            self.sent_fit = painted;
        }
        self.advance()
    }

    /// The trailer's slide was painted on screen in the last drawn frame.
    pub fn on_screen(&self) -> bool {
        self.seen.get()
    }

    pub fn is_shown_by_page(&self) -> bool {
        self.playing
            && self.on_screen()
            && self
                .session
                .as_ref()
                .is_some_and(|session| !session.is_fed())
    }

    pub fn rests_for(&self, on_screen: bool, still: bool) -> Option<Duration> {
        let session = self.session.as_ref()?;
        let is_alone = !on_screen || (still && session.is_fed());
        let is_ending = self.duration - self.time < ENDING_SECONDS;
        (is_alone && !self.waiting && !is_ending).then_some(CHECK_EVERY)
    }

    #[cfg(windows)]
    pub fn present_apart(&mut self, window: &Window, on_screen: bool) {
        let Some(session) = self.session.as_ref() else {
            return;
        };
        let is_shown = on_screen
            && self.frame.as_ref().is_some_and(VideoFrame::is_surface)
            && self
                .missed_at
                .is_none_or(|at| at.elapsed() > RETRY_APART_AFTER);
        if is_shown && self.thread.is_none() {
            let Some(presenter) = window.video_presenter() else {
                return;
            };
            match super::video_thread::VideoThread::start(
                session.feed(|picture| matches!(picture, video::Picture::Gpu(_))),
                self.slot.clone(),
                presenter,
            ) {
                Ok(thread) => self.thread = Some(thread),
                Err(error) => {
                    log::warn!("video: no thread to show the pictures: {error}");
                    self.missed_at = Some(Instant::now());
                    return;
                }
            }
        }
        session.set_fed_size(is_shown.then_some(self.frame_size));
    }

    /// The presenter between draws (`GamePage::video_vsync`): picks up the
    /// frame due at the playback clock and tells what that changed: nothing,
    /// only the frame in the player's slot, or something the page has to
    /// render (a new image frame, buffering started or ended, the end).
    pub fn poll_change(&mut self) -> Change {
        let before = (self.waiting, self.playing, self.ended, self.failed);
        let frame = self.advance();
        let fed = self.session.as_ref().map_or(0, video::Session::fed);
        let is_fed = std::mem::replace(&mut self.fed, fed) != fed;
        #[cfg(windows)]
        let is_missed = self.thread.as_ref().is_some_and(|t| t.take_missed());
        #[cfg(windows)]
        if is_missed {
            self.missed_at = Some(Instant::now());
            if let Some(session) = &self.session {
                session.set_fed_size(None);
            }
        }
        #[cfg(not(windows))]
        let is_missed = false;
        if before != (self.waiting, self.playing, self.ended, self.failed) {
            Change::Page
        } else if !frame && is_missed {
            Change::SlotFrame
        } else if !frame && is_fed {
            Change::Presented
        } else if !frame {
            Change::None
        } else if self.slot_only {
            Change::SlotFrame
        } else {
            Change::Page
        }
    }

    fn advance(&mut self) -> bool {
        let Some(session) = self.session.as_mut() else {
            return false;
        };
        let status = session.tick();
        if self.levels.is_empty() {
            self.levels = session.levels();
        }
        self.time = status.time;
        if status.duration > 0.0 {
            self.duration = status.duration;
        }
        self.waiting = status.waiting;
        self.buffered_to = status.buffered_to;
        if status.active_height > 0 {
            self.active_height = status.active_height;
        }
        if status.failed && !self.failed {
            self.failed = true;
            self.playing = false;
            session.pause();
        }
        if status.ended && self.playing {
            if self.looping {
                // The carousel's inline player loops.
                session.seek(0.0);
            } else {
                self.ended = true;
                self.playing = false;
                session.pause();
            }
        }
        let Some(picture) = status.frame else {
            return false;
        };
        self.preload = None;
        let started = Instant::now();
        // Already BGRA (or a shared texture) from the decode thread: only wrapped here.
        let (w, h) = picture.size();
        let was_surface = self.frame.as_ref().is_some_and(VideoFrame::is_surface);
        let image = VideoFrame::new(
            picture,
            #[cfg(windows)]
            &self.slot,
        );
        self.slot_only = was_surface && image.is_surface() && self.frame_size == (w, h);
        self.convert_ms += started.elapsed().as_secs_f64() * 1000.0;
        self.frame_size = (w, h);
        // An atlas image leaves the atlas after the next draw; a surface
        // wrapper (the same slot) has nothing to free.
        if let Some(old) = self.frame.replace(image)
            && !old.is_surface()
        {
            self.retired.push(old);
        }
        let now = Instant::now();
        self.shown.push(now);
        // One line every 5s: the video's frame rate and the conversion cost
        // (for the benchmarks).
        if let Some(first) = self.shown.first().copied()
            && now.duration_since(first).as_secs_f64() >= 5.0
        {
            let secs = now.duration_since(first).as_secs_f64();
            eprintln!(
                "video: {:.1} fps over {:.1}s at {}x{}, {:.2} ms per frame converting on the UI thread",
                (self.shown.len() - 1) as f64 / secs,
                secs,
                w,
                h,
                self.convert_ms / self.shown.len() as f64
            );
            self.shown.clear();
            self.shown.push(now);
            self.convert_ms = 0.0;
        }
        true
    }

    /// Free the frames that are no longer on screen.
    pub fn drop_retired(&mut self, window: &mut Window) {
        for frame in self.retired.drain(..) {
            frame.drop_from(window);
        }
    }

    pub fn release(&mut self, window: &mut Window) {
        self.drop_retired(window);
        if let Some(frame) = self.frame.take() {
            frame.drop_from(window);
        }
        self.storyboard = None;
        for image in self.previews.iter_mut().filter_map(Option::take) {
            let _ = window.drop_image(image);
        }
    }

    pub fn prepare_previews(&mut self) {
        if self.started && !self.url.is_empty() {
            self.storyboard
                .get_or_insert_with(|| video::Storyboard::open(self.url.clone()));
        }
    }

    pub fn point(&mut self, ratio: Option<f64>) {
        if let Some(session) = self.session.as_mut() {
            session.point(ratio.map(|ratio| ratio * self.duration));
        }
    }

    pub fn preview_pending(&self, ratio: f64) -> bool {
        let missing = self
            .previews
            .get(video::storyboard_index(ratio))
            .is_some_and(Option::is_none);
        missing && self.storyboard.as_ref().is_some_and(|s| !s.finished())
    }

    /// The seek preview's frame for `ratio` (0..1) of the video: the
    /// storyboard opens on the first call and captures that slice next; until
    /// it has, the nearest captured frame stands in.
    pub fn preview(&mut self, ratio: f64) -> Option<Arc<RenderImage>> {
        // nothing loads before the first play (the tooltip needs a duration)
        if !self.started {
            return None;
        }
        let storyboard = self
            .storyboard
            .get_or_insert_with(|| video::Storyboard::open(self.url.clone()));
        storyboard.request(ratio);
        for (index, pixels) in storyboard.take_ready() {
            if let Some(slot) = self.previews.get_mut(index) {
                *slot = Some(Arc::new(RenderImage::new(vec![Frame::new(pixels)])));
            }
        }
        let captured: Vec<bool> = self.previews.iter().map(Option::is_some).collect();
        video::storyboard_nearest(ratio, &captured).and_then(|i| self.previews[i].clone())
    }
}

#[allow(dead_code)]
fn _unused(_: DynamicImage) {}

/// The trailer's slide is painted at `bounds`: when that is inside the
/// content mask, the trailer is on screen (`Player::seen`).
pub fn mark_seen(
    window: &gpui::Window,
    bounds: gpui::Bounds<gpui::Pixels>,
    seen: &std::cell::Cell<bool>,
) {
    if window.content_mask().bounds.intersects(&bounds) {
        seen.set(true);
    }
}

/// Paints a trailer frame contained in `rect` (window pixels) and records
/// the device size it covers in `fit`, so the decoder makes frames that size
/// (`Player::fit`).
pub fn paint_frame(
    window: &mut gpui::Window,
    bounds: gpui::Bounds<gpui::Pixels>,
    rect: gpui::Bounds<gpui::Pixels>,
    radii: gpui::Corners<gpui::Pixels>,
    frame: VideoFrame,
    fit: &std::cell::Cell<(u32, u32)>,
) {
    let scale = window.scale_factor();
    let w = (f32::from(rect.size.width) * scale).ceil().max(1.0) as u32;
    let h = (f32::from(rect.size.height) * scale).ceil().max(1.0) as u32;
    let (fw, fh) = fit.get();
    fit.set((fw.max(w), fh.max(h)));
    match frame {
        VideoFrame::Image(image) => {
            let _ = window.paint_image(bounds, rect, radii, 0.0, image, 0, false);
        }
        // The visible part of `rect` (as `paint_image` crops to `bounds`).
        #[cfg(windows)]
        VideoFrame::Surface(surface) => {
            let mask = gpui::ContentMask {
                bounds,
                ..Default::default()
            };
            window.with_content_mask(Some(mask), |window| {
                window.paint_rounded_surface(rect, radii, surface);
            });
        }
    }
}
