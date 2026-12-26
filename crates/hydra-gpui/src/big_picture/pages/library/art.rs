//! Pictures for the Big Picture pages (library, downloads, game,
//! achievements): fetched and processed on the shared loader's workers,
//! kept per key and handed to the Big Picture root, which redraws. A
//! picture no frame asked for in a while leaves the GPU atlas once more
//! than `KEEP` are held.
//!
//! Also the CPU stand-ins for what GPUI CE can't draw: gradients with more
//! than two stops (or a color hint), blur and saturation filters.

use std::cell::{Cell, RefCell};
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};

use gpui::{RenderImage, Window};
use hydra_anim::mipmap;
use hydra_media::images as media;
use hydra_media::original::Original;
use image::{DynamicImage, RgbaImage};

/// Pictures kept although no frame used them lately.
const KEEP: usize = 200;

const MAX_RUNNING: usize = 8;
const KEEP_BLURRED: usize = 64;

/// What a job made: the picture, and its dominant color when asked for.
pub struct Made {
    pub image: RgbaImage,
    pub color: Option<String>,
}

impl From<RgbaImage> for Made {
    fn from(image: RgbaImage) -> Self {
        Made { image, color: None }
    }
}

#[derive(Clone)]
pub enum Art {
    Loading,
    Ready {
        image: Arc<RenderImage>,
        color: Option<String>,
        size: (u32, u32),
    },
    Failed,
}

impl Art {
    pub fn image(&self) -> Option<Arc<RenderImage>> {
        match self {
            Art::Ready { image, .. } => Some(image.clone()),
            _ => None,
        }
    }

    /// The picture and its size in device pixels.
    pub fn ready(&self) -> Option<(Arc<RenderImage>, (u32, u32))> {
        match self {
            Art::Ready { image, size, .. } => Some((image.clone(), *size)),
            _ => None,
        }
    }

    pub fn color(&self) -> Option<&str> {
        match self {
            Art::Ready { color, .. } => color.as_deref(),
            _ => None,
        }
    }

    pub fn is_failed(&self) -> bool {
        matches!(self, Art::Failed)
    }
}

struct Entry {
    art: Art,
    used: u64,
    shown: bool,
}

type Job = Box<dyn FnOnce(&reqwest::blocking::Client) -> Option<Art> + Send>;

struct Waiting {
    key: String,
    listed: bool,
    url: Option<String>,
    job: Job,
}

#[derive(Default)]
struct Store {
    entries: HashMap<String, Entry>,
    frame: u64,
    to_drop: Vec<Arc<RenderImage>>,
    waiting: Vec<Waiting>,
    downloading: HashSet<String>,
    running: usize,
    starting: bool,
    blurred: HashMap<String, (Option<Arc<RenderImage>>, u64)>,
}

impl Store {
    fn next_job(&mut self) -> Option<Waiting> {
        let (entries, frame) = (&mut self.entries, self.frame);
        self.waiting.retain(|waiting| {
            let wanted = !waiting.listed
                || entries
                    .get(&waiting.key)
                    .is_some_and(|entry| entry.used >= frame);
            if !wanted {
                entries.remove(&waiting.key);
                IN_FLIGHT.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
            }
            wanted
        });
        if self.running >= MAX_RUNNING {
            return None;
        }
        let next = (0..self.waiting.len())
            .filter(|&index| {
                let url = self.waiting[index].url.as_ref();
                url.is_none_or(|url| !self.downloading.contains(url))
            })
            .min_by_key(|&index| {
                let entry = self.entries.get(&self.waiting[index].key);
                (
                    !entry.is_some_and(|entry| entry.shown),
                    Reverse(entry.map_or(0, |entry| entry.used)),
                )
            })?;
        self.running += 1;
        let next = self.waiting.remove(next);
        self.downloading.extend(next.url.clone());
        Some(next)
    }
}

type Ask = (bool, bool);

thread_local! {
    static STORE: RefCell<Store> = RefCell::new(Store::default());
    static ASK: Cell<Ask> = const { Cell::new((false, false)) };
}

pub fn in_list<R>(ahead: bool, f: impl FnOnce() -> R) -> R {
    let before = ASK.replace((ahead, true));
    let result = f();
    ASK.set(before);
    result
}

fn loader() -> &'static media::Loader {
    static LOADER: OnceLock<media::Loader> = OnceLock::new();
    LOADER.get_or_init(|| media::Loader::new(MAX_RUNNING))
}

fn start_waiting() {
    while let Some(Waiting { key, job, .. }) = STORE.with(|store| store.borrow_mut().next_job()) {
        loader().run(move |http| {
            let made = job(http);
            crate::ui_thread::invoke(move |cx| finished(&key, made, cx));
        });
    }
}

fn downloaded(url: &str) {
    STORE.with(|store| store.borrow_mut().downloading.remove(url));
    start_waiting();
}

fn finished(key: &str, made: Option<Art>, cx: &mut gpui::App) {
    IN_FLIGHT.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
    let art = made.unwrap_or(Art::Failed);
    if let Art::Ready { image, .. } = &art {
        crate::images::upload_ahead(image, |_| crate::big_picture::window(), cx);
    }
    let shown = STORE.with(|store| {
        let store = &mut *store.borrow_mut();
        store.running -= 1;
        let entry = store.entries.get_mut(key)?;
        if let Art::Ready { image, .. } = std::mem::replace(&mut entry.art, art) {
            store.to_drop.push(image);
        }
        entry.used = store.frame;
        Some(entry.shown)
    });
    start_waiting();
    if shown == Some(true)
        && let Some(root) = crate::big_picture::root()
    {
        root.update(cx, |_, cx| cx.notify());
    }
}

pub fn blurred(hash: &str) -> Option<Arc<RenderImage>> {
    STORE.with(|store| {
        let store = &mut *store.borrow_mut();
        let frame = store.frame;
        if let Some((image, used)) = store.blurred.get_mut(hash) {
            *used = frame;
            return image.clone();
        }
        let image = crate::images::thumbhash_image(hash);
        store
            .blurred
            .insert(hash.to_string(), (image.clone(), frame));
        image
    })
}

/// Picture jobs started and not finished yet (the test script's
/// `waitimages`).
static IN_FLIGHT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// How many picture jobs are loading.
pub fn in_flight() -> usize {
    IN_FLIGHT.load(std::sync::atomic::Ordering::Relaxed)
}

/// A page starts drawing (the pictures it asks for now are in use).
pub fn begin_frame() {
    STORE.with(|store| store.borrow_mut().frame += 1);
    AUTOPLAY.set(None);
}

thread_local! {
    static AUTOPLAY: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

pub fn autoplay() -> bool {
    AUTOPLAY.get().unwrap_or_else(|| {
        let autoplay = crate::app::preference("autoplayAnimatedArtwork");
        AUTOPLAY.set(Some(autoplay));
        autoplay
    })
}

/// Evict the least recently used pictures past `KEEP` and free the atlas
/// tiles of what was evicted.
pub fn end_frame(window: &mut Window) {
    let to_drop = STORE.with(|store| {
        let mut store = store.borrow_mut();
        let frame = store.frame;
        if store.entries.len() > KEEP {
            let mut idle: Vec<(u64, String)> = store
                .entries
                .iter()
                .filter(|(_, entry)| entry.used < frame && !matches!(entry.art, Art::Loading))
                .map(|(key, entry)| (entry.used, key.clone()))
                .collect();
            idle.sort();
            let excess = store.entries.len() - KEEP;
            for (_, key) in idle.into_iter().take(excess) {
                if let Some(Entry {
                    art: Art::Ready { image, .. },
                    ..
                }) = store.entries.remove(&key)
                {
                    store.to_drop.push(image);
                }
            }
        }
        if store.blurred.len() > KEEP_BLURRED {
            let mut idle: Vec<(u64, String)> = store
                .blurred
                .iter()
                .filter(|(_, (_, used))| *used < frame)
                .map(|(hash, (_, used))| (*used, hash.clone()))
                .collect();
            idle.sort();
            let excess = store.blurred.len() - KEEP_BLURRED;
            for (_, hash) in idle.into_iter().take(excess) {
                if let Some((Some(image), _)) = store.blurred.remove(&hash) {
                    store.to_drop.push(image);
                }
            }
        }
        std::mem::take(&mut store.to_drop)
    });
    for image in to_drop {
        let _ = window.drop_image(image);
    }
}

pub fn clear() {
    STORE.with(|store| {
        let mut store = store.borrow_mut();
        store.entries.clear();
        store.to_drop.clear();
        store.blurred.clear();
        IN_FLIGHT.fetch_sub(store.waiting.len(), std::sync::atomic::Ordering::Relaxed);
        store.waiting.clear();
    });
    ANIMATED.with(|anims| anims.borrow_mut().clear());
}

/// Lets go of the pictures whose key starts with `prefix`, past the `keep`
/// used last: large ones that [`KEEP`] would hold for too long.
pub fn trim(prefix: &str, keep: usize) {
    STORE.with(|store| {
        let mut store = store.borrow_mut();
        let frame = store.frame;
        let mut kept: Vec<(u64, String)> = store
            .entries
            .iter()
            .filter(|(key, entry)| {
                key.starts_with(prefix) && !matches!(entry.art, Art::Loading) && entry.used < frame
            })
            .map(|(key, entry)| (entry.used, key.clone()))
            .collect();
        kept.sort();
        let excess = kept.len().saturating_sub(keep);
        for (_, key) in kept.into_iter().take(excess) {
            if let Some(Entry {
                art: Art::Ready { image, .. },
                ..
            }) = store.entries.remove(&key)
            {
                store.to_drop.push(image);
            }
        }
    });
}

/// The picture `key` if it was asked for and is still kept (marked used),
/// without starting anything.
pub fn peek(key: &str) -> Option<Art> {
    STORE.with(|store| {
        let mut store = store.borrow_mut();
        let frame = store.frame;
        store.entries.get_mut(key).map(|entry| {
            entry.shown = true;
            entry.used = frame;
            entry.art.clone()
        })
    })
}

/// The picture `key`; the first ask starts `job` on a loader worker.
pub fn art(
    key: &str,
    job: impl FnOnce(&reqwest::blocking::Client) -> Option<Made> + Send + 'static,
) -> Art {
    rendered(key, None, move |http| {
        let made = job(http)?;
        Some(ready(made, crate::images::render_image))
    })
}

fn ready(made: Made, render: impl FnOnce(RgbaImage) -> Arc<RenderImage>) -> Art {
    Art::Ready {
        size: made.image.dimensions(),
        image: render(made.image),
        color: made.color,
    }
}

fn rendered(
    key: &str,
    url: Option<&str>,
    job: impl FnOnce(&reqwest::blocking::Client) -> Option<Art> + Send + 'static,
) -> Art {
    let (ahead, listed) = ASK.get();
    STORE.with(|store| {
        let store = &mut *store.borrow_mut();
        let frame = store.frame;
        if let Some(entry) = store.entries.get_mut(key) {
            entry.shown = !ahead || (entry.shown && entry.used == frame);
            entry.used = frame;
            return entry.art.clone();
        }
        store.entries.insert(
            key.to_string(),
            Entry {
                art: Art::Loading,
                used: frame,
                shown: !ahead,
            },
        );
        IN_FLIGHT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        store.waiting.push(Waiting {
            key: key.to_string(),
            listed,
            url: url.map(str::to_string),
            job: Box::new(job),
        });
        if !std::mem::replace(&mut store.starting, true) {
            crate::ui_thread::invoke(|_| {
                STORE.with(|store| store.borrow_mut().starting = false);
                start_waiting();
            });
        }
        Art::Loading
    })
}

/// The picture at `url` (an `http` address, a `local:` path or a file path)
/// run through `process`.
pub fn picture(
    key: &str,
    url: &str,
    process: impl Fn(DynamicImage) -> Made + Send + Sync + 'static,
) -> Art {
    let shared = url.starts_with("http").then_some(url);
    let url = url.to_string();
    rendered(key, shared, move |http| {
        let make = move |original: &Original| Some(process(media::open_bytes(&original.bytes()?)?));
        let original = crate::images::fetch_from(http, &url);
        if url.starts_with("http") {
            let url = url.clone();
            crate::ui_thread::invoke(move |_| downloaded(&url));
        }
        let made = original.and_then(|original| Some((make(&original)?, original)));
        let Some((made, original)) = made else {
            log::warn!(target: "renderer", "big picture: failed to load {url}");
            return None;
        };
        Some(ready(made, |image| {
            crate::images::render_restorable(image, &original, move |original| {
                Some(make(original)?.image)
            })
        }))
    })
}

/// The picture at `url` decoded. Blocking: an [`art`] job.
pub fn open(http: &reqwest::blocking::Client, url: &str) -> Option<DynamicImage> {
    let image = crate::images::fetch_from(http, url)
        .and_then(|original| media::open_bytes(&original.bytes()?));
    if image.is_none() {
        log::warn!(target: "renderer", "big picture: failed to load {url}");
    }
    image
}

/// An image whose picture may move (GIF / WebP / APNG): played through
/// the main app's `anim_image` (frames decoded while it plays).
#[derive(Clone)]
pub enum Animated {
    Loading,
    /// It plays; its frames' size in device pixels.
    Playing(crate::anim_image::Picture, (u32, u32)),
    /// One frame only, or no such format: the still path draws it.
    Still,
}

/// Animations kept although no frame drew them lately.
const KEEP_ANIMATED: usize = 24;

thread_local! {
    static ANIMATED: RefCell<HashMap<String, (Animated, u64)>> = RefCell::new(HashMap::new());
}

/// The animation at `url` under `key`, each frame through `fit` as it is
/// decoded; the first ask starts the job on a loader worker. The least
/// recently drawn past `KEEP_ANIMATED` are let go (their frames leave the
/// atlas once nothing holds them).
pub fn animated(
    key: &str,
    url: &str,
    fit: impl Fn(RgbaImage) -> RgbaImage + Send + 'static,
) -> Animated {
    let frame = STORE.with(|store| store.borrow().frame);
    let known = ANIMATED.with(|anims| {
        let mut anims = anims.borrow_mut();
        if let Some((anim, used)) = anims.get_mut(key) {
            *used = frame;
            return Some(anim.clone());
        }
        let moving = anims
            .values()
            .filter(|(anim, _)| !matches!(anim, Animated::Still))
            .count();
        if moving >= KEEP_ANIMATED {
            let mut idle: Vec<(u64, String)> = anims
                .iter()
                .filter(|(_, (anim, used))| *used < frame && matches!(anim, Animated::Playing(..)))
                .map(|(key, (_, used))| (*used, key.clone()))
                .collect();
            idle.sort();
            for (_, key) in idle.into_iter().take(moving + 1 - KEEP_ANIMATED) {
                anims.remove(&key);
            }
        }
        anims.insert(key.to_string(), (Animated::Loading, frame));
        None
    });
    if let Some(anim) = known {
        return anim;
    }
    let (key, url) = (key.to_string(), url.to_string());
    IN_FLIGHT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    crate::app::loader().run(move |http| {
        let anim = crate::images::fetch_from(http, &url)
            .and_then(|original| crate::anim_image::AnimatedImage::open(&original, fit));
        crate::ui_thread::invoke(move |cx| {
            IN_FLIGHT.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
            let result = match anim {
                Some(anim) => {
                    let size = anim.size();
                    Animated::Playing(
                        crate::anim_image::Picture::Animated(anim),
                        (size.width.0 as u32, size.height.0 as u32),
                    )
                }
                None => Animated::Still,
            };
            ANIMATED.with(|anims| {
                if let Some(entry) = anims.borrow_mut().get_mut(&key) {
                    entry.0 = result;
                }
            });
            if let Some(root) = crate::big_picture::root() {
                root.update(cx, |_, cx| cx.notify());
            }
        });
    });
    Animated::Loading
}

/// Covers `w` x `h` device pixels, cropped around the middle.
pub fn cover_fill(image: &DynamicImage, w: u32, h: u32) -> RgbaImage {
    cover_fill_box(image, w, h, Snap::whole(w, h))
}

/// Where a box at a fractional layout position lies in the `w` x `h`
/// device pixels GPUI snapped it to: the picture is sampled at the
/// fractional box, while GPUI rounds the box's edges.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Snap {
    /// The box's left / top inside the output, in device pixels.
    pub dx: f64,
    pub dy: f64,
    /// The box's own (fractional) size, in device pixels.
    pub box_w: f64,
    pub box_h: f64,
    /// The box is an image's content box, painted by [`blink_fit_rects`]: the
    /// picture is fitted into pixel-snapped rects, not into the fractional box.
    pub blink: bool,
}

impl Snap {
    pub fn whole(w: u32, h: u32) -> Self {
        Snap {
            dx: 0.,
            dy: 0.,
            box_w: w.max(1) as f64,
            box_h: h.max(1) as f64,
            blink: false,
        }
    }

    /// A box at `(x, y)` (fractional px from a whole-pixel origin), `w` x `h`
    /// px, at `scale`: the snapped output size and the snap.
    pub fn of(x: f32, y: f32, w: f32, h: f32, scale: f32) -> ((u32, u32), Snap) {
        // round, ties up
        let round = |v: f32| (v + 0.5).floor();
        let (x, y, w, h) = (x * scale, y * scale, w * scale, h * scale);
        let (left, top) = (round(x), round(y));
        let size = (
            ((round(x + w) - left) as u32).max(1),
            ((round(y + h) - top) as u32).max(1),
        );
        (
            size,
            Snap {
                dx: (x - left) as f64,
                dy: (y - top) as f64,
                box_w: w as f64,
                box_h: h as f64,
                blink: false,
            },
        )
    }

    /// An image covering its content box at `(x, y)` (fractional px from a
    /// whole-pixel origin), `w` x `h` px, in an output GPUI places at the box's
    /// rounded origin, painted by [`blink_fit_rects`].
    pub fn img_dest(x: f32, y: f32, w: f32, h: f32, scale: f32) -> Snap {
        let round = |v: f32| (v + 0.5).floor();
        let (x, y, w, h) = (x * scale, y * scale, w * scale, h * scale);
        Snap {
            dx: (x - round(x)) as f64,
            dy: (y - round(y)) as f64,
            box_w: w as f64,
            box_h: h as f64,
            blink: true,
        }
    }

    /// A short cache key part.
    pub fn key(&self) -> String {
        format!(
            "{:.2},{:.2},{:.2},{:.2}{}",
            self.dx,
            self.dy,
            self.box_w,
            self.box_h,
            if self.blink { ",b" } else { "" }
        )
    }
}

/// A rect `[x, y, w, h]`.
type Rect = [f64; 4];

/// The rects to paint an image of `iw` x `ih` covering (`grow`) or
/// contained in the content box `content` (fractional device px, from a
/// whole-pixel origin). In 1/64 px units (truncated from floats): the
/// fitted size keeps the image's aspect ratio, centred (half the
/// difference, truncated toward zero). The fitted rect and the content box
/// are each pixel-snapped (the left / top rounded, the size to the rounded
/// right / bottom); the picture is drawn into their intersection from the
/// source rect that maps to it. Returns `(source rect, destination rect)`.
pub fn blink_fit_rects(iw: f64, ih: f64, content: Rect, grow: bool) -> (Rect, Rect) {
    let raw = |v: f64| (v * 64. + 1e-6).floor() as i64;
    let round = |v: i64| (v + 32).div_euclid(64);
    let snap = |x: i64, y: i64, w: i64, h: i64| -> [i64; 4] {
        [
            round(x),
            round(y),
            round(x + w) - round(x),
            round(y + h) - round(y),
        ]
    };
    let [cx, cy, cw, ch] = content.map(raw);
    let (iw_r, ih_r) = (raw(iw.max(1.)), raw(ih.max(1.)));
    // cover grows to fill the box, contain shrinks to fit it
    let constrained_h = cw * ih_r / iw_r;
    let from_height = if grow {
        constrained_h < ch
    } else {
        constrained_h > ch
    };
    let (fw, fh) = if from_height {
        (ch * iw_r / ih_r, ch)
    } else {
        (cw, constrained_h)
    };
    let half = |diff: i64| ((diff as f64) * 0.5).trunc() as i64;
    let d = snap(cx + half(cw - fw), cy + half(ch - fh), fw, fh);
    let c = snap(cx, cy, cw, ch);
    // the intersection
    let (l, t) = (d[0].max(c[0]), d[1].max(c[1]));
    let (r, b) = (
        (d[0] + d[2]).min(c[0] + c[2]),
        (d[1] + d[3]).min(c[1] + c[3]),
    );
    if d[2] <= 0 || d[3] <= 0 || r <= l || b <= t {
        return ([0., 0., iw, ih], [0., 0., 0., 0.]);
    }
    let f = |v: i64| v as f64;
    (
        [
            f(l - d[0]) * iw / f(d[2]),
            f(t - d[1]) * ih / f(d[3]),
            f(r - l) * iw / f(d[2]),
            f(b - t) * ih / f(d[3]),
        ],
        [f(l), f(t), f(r - l), f(b - t)],
    )
}

/// An image contained in its content box `content` (fractional device px
/// from the output's whole-pixel origin), painted by [`blink_fit_rects`]
/// into a `w` x `h` output, empty around it.
pub fn contain_fill_blink(image: &DynamicImage, w: u32, h: u32, content: Rect) -> RgbaImage {
    blink_fill(&image.to_rgba8(), w.max(1), h.max(1), content, false)
}

/// An image fitted by [`blink_fit_rects`] into a `w` x `h` output: the
/// source rect into the snapped destination, sampled by
/// [`chromium_resample_src`], empty around it.
fn blink_fill(source: &RgbaImage, w: u32, h: u32, content: Rect, grow: bool) -> RgbaImage {
    let (iw, ih) = (source.width().max(1) as f64, source.height().max(1) as f64);
    let (src, dest) = blink_fit_rects(iw, ih, content, grow);
    if dest[2] <= 0. || dest[3] <= 0. {
        return RgbaImage::new(w, h);
    }
    let (sx, sy) = (dest[2] / src[2].max(1e-9), dest[3] / src[3].max(1e-9));
    let mut out = chromium_resample_src(
        source,
        w,
        h,
        (sx, sy),
        src[0] - dest[0] / sx,
        src[1] - dest[1] / sy,
        Some(src),
    );
    // the output's pixels outside the destination rect stay empty
    for (x, y, px) in out.enumerate_pixels_mut() {
        let (x, y) = (f64::from(x), f64::from(y));
        if x < dest[0] || y < dest[1] || x >= dest[0] + dest[2] || y >= dest[1] + dest[3] {
            px.0 = [0, 0, 0, 0];
        }
    }
    out
}

/// [`cover_fill`] for a box placed as `snap` says inside the output.
pub fn cover_fill_box(image: &DynamicImage, w: u32, h: u32, snap: Snap) -> RgbaImage {
    let (w, h) = (w.max(1), h.max(1));
    let source = image.to_rgba8();
    let (iw, ih) = (source.width().max(1) as f64, source.height().max(1) as f64);
    if snap.blink {
        return blink_fill(
            &source,
            w,
            h,
            [snap.dx, snap.dy, snap.box_w, snap.box_h],
            true,
        );
    }
    let scale = (snap.box_w / iw).max(snap.box_h / ih);
    // centred; the source point at the output's top left
    let x0 = -(snap.dx + (snap.box_w - iw * scale) / 2.) / scale;
    let y0 = -(snap.dy + (snap.box_h - ih * scale) / 2.) / scale;
    let crop = cover_source_rect(iw, ih, snap.box_w, snap.box_h);
    chromium_resample_src(&source, w, h, (scale, scale), x0, y0, Some(crop))
}

/// The part of a picture `iw` x `ih` that covering (centred) shows in a
/// `box_w` x `box_h` box, in source pixels `[x, y, w, h]`: the source rect
/// a cover image draws from.
pub fn cover_source_rect(iw: f64, ih: f64, box_w: f64, box_h: f64) -> [f64; 4] {
    let scale = (box_w / iw.max(1.)).max(box_h / ih.max(1.)).max(1e-9);
    let (w, h) = ((box_w / scale).min(iw), (box_h / scale).min(ih));
    [(iw - w) / 2., (ih - h) / 2., w, h]
}

/// The mip level a picture is sampled from, drawn at `(sx, sy)` output
/// pixels per source pixel from the source rect `src` (`None`: the whole
/// picture). A source rect that rounds out to less than the whole picture
/// is a crop: it is uploaded at level 0 and drawn bilinearly with no mips
/// (a cover crop, a background's subset). Otherwise the level is the
/// smallest whose size (each axis rounded up) is still at least the drawn
/// size (rounded up too).
pub fn chromium_mip_level(iw: u32, ih: u32, (sx, sy): (f64, f64), src: Option<[f64; 4]>) -> u32 {
    let (iw, ih) = (iw.max(1), ih.max(1));
    if let Some([x, y, w, h]) = src {
        let (l, t) = (x.max(0.).floor(), y.max(0.).floor());
        let (r, b) = (
            (x + w).min(f64::from(iw)).ceil(),
            (y + h).min(f64::from(ih)).ceil(),
        );
        if l > 0. || t > 0. || r < f64::from(iw) || b < f64::from(ih) {
            return 0;
        }
    }
    // float noise must not ceil an exact size up
    let ceiled = |base: u32, s: f64| ((f64::from(base) * s.abs() - 1e-6).ceil().max(0.)) as u32;
    let (tw, th) = (ceiled(iw, sx), ceiled(ih, sy));
    let axis = |base: u32, level: u32| -> u32 {
        if level == 0 {
            base
        } else {
            ((u64::from(base) + (1u64 << level) - 1) >> level).max(1) as u32
        }
    };
    let mut level = 0;
    while level < 30 {
        let (w, h) = (axis(iw, level), axis(ih, level));
        let (nw, nh) = (axis(iw, level + 1), axis(ih, level + 1));
        if nw < tw || nh < th || (w == 1 && h == 1) {
            break;
        }
        level += 1;
    }
    level
}

/// [`chromium_resample_xy`] with the level from [`chromium_mip_level`]:
/// `src` is the source rect the picture is drawn from (`None`: all of it),
/// so a crop is sampled from level 0.
#[allow(clippy::too_many_arguments)]
pub fn chromium_resample_src(
    source: &RgbaImage,
    w: u32,
    h: u32,
    (sx, sy): (f64, f64),
    x0: f64,
    y0: f64,
    src: Option<[f64; 4]>,
) -> RgbaImage {
    let level = chromium_mip_level(source.width(), source.height(), (sx, sy), src);
    resample_at_level(source, w, h, (sx, sy), x0, y0, level)
}

/// Contained inside `w` x `h` device pixels (never larger than the box; a
/// smaller picture is scaled up).
pub fn contain_fit(image: &DynamicImage, w: u32, h: u32) -> RgbaImage {
    let source = image.to_rgba8();
    let (iw, ih) = (source.width().max(1) as f64, source.height().max(1) as f64);
    let scale = (w.max(1) as f64 / iw).min(h.max(1) as f64 / ih);
    if scale == 1. {
        // drawn at its own size: the pixels as they are
        return source;
    }
    let (ow, oh) = (
        ((iw * scale).round() as u32).max(1),
        ((ih * scale).round() as u32).max(1),
    );
    // the pixel-snapped destination rect is filled exactly: each axis
    // takes its own scale (235 / 557 down, 337 / 800 across, for the
    // classics game logo), the mip level the fitted scale's
    chromium_resample_xy(
        &source,
        ow,
        oh,
        (f64::from(ow) / iw, f64::from(oh) / ih),
        0.,
        0.,
        scale,
    )
}

/// [`contain_fit`] drawn from the full-size GPU upload
/// ([`chromium_resample_trilinear`]): a picture in a composited layer over
/// an animation (the game page's and the achievements page's hero logos).
pub fn contain_fit_trilinear(image: &DynamicImage, w: u32, h: u32) -> RgbaImage {
    let source = image.to_rgba8();
    let (iw, ih) = (source.width().max(1) as f64, source.height().max(1) as f64);
    let scale = (w.max(1) as f64 / iw).min(h.max(1) as f64 / ih);
    if scale >= 1. {
        return contain_fit(image, w, h);
    }
    let (ow, oh) = (
        ((iw * scale).round() as u32).max(1),
        ((ih * scale).round() as u32).max(1),
    );
    chromium_resample_trilinear(
        &source,
        ow,
        oh,
        (f64::from(ow) / iw, f64::from(oh) / ih),
        0.,
        0.,
    )
}

/// How a scaled picture is drawn: a mip chain of 2x2 box filters (3 taps
/// 1-2-1 along an odd side), the level from [`chromium_mip_level`] for the
/// whole picture (about `floor(log2(1 / scale))`, the smallest level still
/// at least the drawn size), sampled bilinearly with no blend between
/// levels. Filtering is on premultiplied pixels. `(x0, y0)` is the source
/// point at the output's top left, `scale` output pixels per source pixel.
/// A picture drawn from part of its source (a crop) goes through
/// [`chromium_resample_src`].
pub fn chromium_resample(
    source: &RgbaImage,
    w: u32,
    h: u32,
    scale: f64,
    x0: f64,
    y0: f64,
) -> RgbaImage {
    chromium_resample_src(source, w, h, (scale, scale), x0, y0, None)
}

/// [`chromium_resample`] with a scale per axis, `(sx, sy)` output pixels
/// per source pixel (a picture drawn into its pixel-snapped destination
/// rect), the mip level from `level_scale` for the whole picture.
#[allow(clippy::too_many_arguments)]
pub fn chromium_resample_xy(
    source: &RgbaImage,
    w: u32,
    h: u32,
    (sx, sy): (f64, f64),
    x0: f64,
    y0: f64,
    level_scale: f64,
) -> RgbaImage {
    let level = chromium_mip_level(
        source.width(),
        source.height(),
        (level_scale, level_scale),
        None,
    );
    resample_at_level(source, w, h, (sx, sy), x0, y0, level)
}

/// The level-of-detail bias for mipmapped textures, which sharpens them.
const SHARPEN_TEXTURES_BIAS: f64 = -0.475;

/// A picture drawn from its full-size GPU texture with GPU mipmaps, sampled
/// trilinearly at the level of detail `log2(source px per output px) +
/// SHARPEN_TEXTURES_BIAS`: how a picture is drawn when the same picture is
/// also uploaded at full size for another draw (one upload per picture),
/// as the library's classics case is (its backdrop is a crop of the same
/// picture, uploaded at level 0). Arguments as [`chromium_resample_xy`].
pub fn chromium_resample_trilinear(
    source: &RgbaImage,
    w: u32,
    h: u32,
    (sx, sy): (f64, f64),
    x0: f64,
    y0: f64,
) -> RgbaImage {
    let rho = (1. / sx.abs().max(1e-9)).max(1. / sy.abs().max(1e-9));
    let lod = (rho.log2() + SHARPEN_TEXTURES_BIAS).max(0.);
    let lower = lod.floor() as u32;
    let t = lod - lod.floor();
    let mip = mipmap::halve(source, lower);
    let next = (t > 0. && !mip.is_one_pixel()).then(|| mip.half());
    let (iw, ih) = (source.width().max(1) as f64, source.height().max(1) as f64);
    let xs = |m: &mipmap::Level| -> Vec<f64> {
        (0..w)
            .map(|x| (x0 + (x as f64 + 0.5) / sx) * m.width() / iw - 0.5)
            .collect()
    };
    let ys = |m: &mipmap::Level| -> Vec<f64> {
        (0..h)
            .map(|y| (y0 + (y as f64 + 0.5) / sy) * m.height() / ih - 0.5)
            .collect()
    };
    match &next {
        Some(next) => {
            mipmap::sample_between((&mip, xs(&mip), ys(&mip)), (next, xs(next), ys(next)), t)
        }
        None => mip.sample(xs(&mip).into_iter(), ys(&mip).into_iter()),
    }
}

/// The sampler: `level` halvings of the mip chain, then bilinear.
#[allow(clippy::too_many_arguments)]
fn resample_at_level(
    source: &RgbaImage,
    w: u32,
    h: u32,
    (sx, sy): (f64, f64),
    x0: f64,
    y0: f64,
    level: u32,
) -> RgbaImage {
    let mip = mipmap::halve(source, level);
    let (fx, fy) = (
        mip.width() / source.width().max(1) as f64,
        mip.height() / source.height().max(1) as f64,
    );
    mip.sample(
        (0..w).map(|x| (x0 + (x as f64 + 0.5) / sx) * fx - 0.5),
        (0..h).map(|y| (y0 + (y as f64 + 0.5) / sy) * fy - 0.5),
    )
}

// ---- Paint on the CPU ----------------------------------------------------------

/// A premultiplied RGBA color in 0..=1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Premul(pub [f32; 4]);

impl Premul {
    pub fn rgba(r: u8, g: u8, b: u8, a: f32) -> Self {
        Premul([
            r as f32 / 255. * a,
            g as f32 / 255. * a,
            b as f32 / 255. * a,
            a,
        ])
    }

    fn lerp(self, other: Premul, t: f32) -> Premul {
        let mut out = [0.0; 4];
        for (i, value) in out.iter_mut().enumerate() {
            *value = self.0[i] + (other.0[i] - self.0[i]) * t;
        }
        Premul(out)
    }
}

/// One stop of a gradient: color and position in 0..=1.
pub type Stop = (Premul, f32);

/// The color at `t` (0..=1 along the gradient line) of `stops`, with an
/// optional color hint between each pair (`hints[i]` sits between stop i
/// and i + 1, as a position in 0..=1 of the whole line).
pub fn gradient_at(stops: &[Stop], hints: &[Option<f32>], t: f32) -> Premul {
    let Some(first) = stops.first() else {
        return Premul([0.0; 4]);
    };
    if t <= first.1 {
        return first.0;
    }
    for (i, pair) in stops.windows(2).enumerate() {
        let ((a, pa), (b, pb)) = (pair[0], pair[1]);
        if t <= pb {
            if pb <= pa {
                return b;
            }
            let mut f = (t - pa) / (pb - pa);
            if let Some(Some(hint)) = hints.get(i) {
                // the hint is where the midpoint color lands
                let h = ((hint - pa) / (pb - pa)).clamp(0.0001, 0.9999);
                f = f.powf(0.5f32.ln() / h.ln());
            }
            return a.lerp(b, f);
        }
    }
    stops[stops.len() - 1].0
}

/// A linear gradient at `angle_deg` painted into a `w` x `h` box.
pub fn linear_gradient_image(
    w: u32,
    h: u32,
    angle_deg: f32,
    stops: &[Stop],
    hints: &[Option<f32>],
) -> RgbaImage {
    let (w, h) = (w.max(1), h.max(1));
    let angle = angle_deg.to_radians();
    let (dx, dy) = (angle.sin(), -angle.cos());
    let length = (w as f32 * angle.sin()).abs() + (h as f32 * angle.cos()).abs();
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    let mut out = RgbaImage::new(w, h);
    for (x, y, px) in out.enumerate_pixels_mut() {
        let (px_x, px_y) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
        let t = (px_x * dx + px_y * dy) / length + 0.5;
        px.0 = unpremultiply(gradient_at(stops, hints, t));
    }
    out
}

pub fn unpremultiply(color: Premul) -> [u8; 4] {
    let [r, g, b, a] = color.0;
    if a <= 0.0 {
        return [0, 0, 0, 0];
    }
    let channel = |c: f32| ((c / a).clamp(0.0, 1.0) * 255.0).round() as u8;
    [
        channel(r),
        channel(g),
        channel(b),
        (a.clamp(0.0, 1.0) * 255.0).round() as u8,
    ]
}

/// A premultiplied float canvas.
#[derive(Clone)]
pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pub px: Vec<[f32; 4]>,
}

impl Canvas {
    pub fn new(w: usize, h: usize) -> Self {
        Canvas {
            w,
            h,
            px: vec![[0.0; 4]; w * h],
        }
    }

    /// Draws the `src` rect of `image` into `dst`, opaque, bilinear, without
    /// the blur (that comes after, on this canvas).
    pub fn draw_scaled(&mut self, image: &RgbaImage, src: [f32; 4], dst: [f32; 4]) {
        let [sx, sy, sw, sh] = src;
        let [dx, dy, dw, dh] = dst;
        let (iw, ih) = (image.width() as f32, image.height() as f32);
        for y in 0..self.h {
            let fy = (y as f32 + 0.5 - dy) / dh;
            if !(0.0..1.0).contains(&fy) {
                continue;
            }
            for x in 0..self.w {
                let fx = (x as f32 + 0.5 - dx) / dw;
                if !(0.0..1.0).contains(&fx) {
                    continue;
                }
                let u = (sx + fx * sw).clamp(0.0, iw - 1.0);
                let v = (sy + fy * sh).clamp(0.0, ih - 1.0);
                self.px[y * self.w + x] = sample(image, u, v);
            }
        }
    }

    /// A gaussian blur of `sigma`: three box blurs.
    pub fn blur(&mut self, sigma: f32) {
        if sigma <= 0.0 {
            return;
        }
        // Box sizes for three passes approximating a gaussian of `sigma`.
        let n = 3.0f32;
        let ideal = (12.0 * sigma * sigma / n + 1.0).sqrt();
        let mut lower = ideal.floor() as i32;
        if lower % 2 == 0 {
            lower -= 1;
        }
        let upper = lower + 2;
        let m =
            ((12.0 * sigma * sigma - n * (lower * lower) as f32 - 4.0 * n * lower as f32 - 3.0 * n)
                / (-4.0 * lower as f32 - 4.0))
                .round() as i32;
        for pass in 0..3 {
            let size = if pass < m { lower } else { upper };
            let radius = ((size - 1) / 2).max(0) as usize;
            self.box_pass(radius, true);
            self.box_pass(radius, false);
        }
    }

    fn box_pass(&mut self, radius: usize, horizontal: bool) {
        if radius == 0 {
            return;
        }
        let (len, lines) = if horizontal {
            (self.w, self.h)
        } else {
            (self.h, self.w)
        };
        let scale = 1.0 / (2 * radius + 1) as f32;
        let mut line = vec![[0.0f32; 4]; len];
        for l in 0..lines {
            let index = |i: usize| {
                if horizontal {
                    l * self.w + i
                } else {
                    i * self.w + l
                }
            };
            for (i, value) in line.iter_mut().enumerate() {
                *value = self.px[index(i)];
            }
            let mut acc = [0.0f32; 4];
            // Transparent outside the canvas (the canvas is padded enough).
            for value in line.iter().take(radius.min(len)) {
                for c in 0..4 {
                    acc[c] += value[c];
                }
            }
            for i in 0..len {
                if i + radius < len {
                    for c in 0..4 {
                        acc[c] += line[i + radius][c];
                    }
                }
                if i > radius {
                    for c in 0..4 {
                        acc[c] -= line[i - radius - 1][c];
                    }
                }
                let out = &mut self.px[index(i)];
                for c in 0..4 {
                    out[c] = (acc[c] * scale).max(0.0);
                }
            }
        }
    }

    /// Saturates by `s` (the saturation filter's matrix).
    pub fn saturate(&mut self, s: f32) {
        let m = [
            0.213 + 0.787 * s,
            0.715 - 0.715 * s,
            0.072 - 0.072 * s,
            0.213 - 0.213 * s,
            0.715 + 0.285 * s,
            0.072 - 0.072 * s,
            0.213 - 0.213 * s,
            0.715 - 0.715 * s,
            0.072 + 0.928 * s,
        ];
        for p in &mut self.px {
            let [r, g, b, a] = *p;
            *p = [
                (m[0] * r + m[1] * g + m[2] * b).clamp(0.0, a),
                (m[3] * r + m[4] * g + m[5] * b).clamp(0.0, a),
                (m[6] * r + m[7] * g + m[8] * b).clamp(0.0, a),
                a,
            ];
        }
    }

    /// Source-over `other` (same size) at `alpha`.
    pub fn draw_over(&mut self, other: &Canvas, alpha: f32) {
        for (dst, src) in self.px.iter_mut().zip(&other.px) {
            let sa = src[3] * alpha;
            for c in 0..4 {
                dst[c] = src[c] * alpha + dst[c] * (1.0 - sa);
            }
        }
    }

    /// A crop of this canvas (`x`, `y` its top left in this canvas).
    pub fn crop(&self, x: usize, y: usize, w: usize, h: usize) -> Canvas {
        let mut out = Canvas::new(w, h);
        for row in 0..h {
            let from = (y + row) * self.w + x;
            out.px[row * w..row * w + w].copy_from_slice(&self.px[from..from + w]);
        }
        out
    }

    pub fn to_image(&self) -> RgbaImage {
        let mut out = RgbaImage::new(self.w as u32, self.h as u32);
        for (dst, src) in out.pixels_mut().zip(&self.px) {
            dst.0 = unpremultiply(Premul(*src));
        }
        out
    }
}

/// A bilinear premultiplied sample at (u, v) in pixel space.
fn sample(image: &RgbaImage, u: f32, v: f32) -> [f32; 4] {
    let (w, h) = (image.width() as i64, image.height() as i64);
    let (x0, y0) = ((u - 0.5).floor(), (v - 0.5).floor());
    let (fx, fy) = (u - 0.5 - x0, v - 0.5 - y0);
    let at = |x: i64, y: i64| -> [f32; 4] {
        let p = image
            .get_pixel(x.clamp(0, w - 1) as u32, y.clamp(0, h - 1) as u32)
            .0;
        let a = p[3] as f32 / 255.0;
        [
            p[0] as f32 / 255.0 * a,
            p[1] as f32 / 255.0 * a,
            p[2] as f32 / 255.0 * a,
            a,
        ]
    };
    let (x0, y0) = (x0 as i64, y0 as i64);
    let (a, b, c, d) = (
        at(x0, y0),
        at(x0 + 1, y0),
        at(x0, y0 + 1),
        at(x0 + 1, y0 + 1),
    );
    let mut out = [0.0; 4];
    for i in 0..4 {
        let top = a[i] + (b[i] - a[i]) * fx;
        let bottom = c[i] + (d[i] - c[i]) * fx;
        out[i] = top + (bottom - top) * fy;
    }
    out
}
