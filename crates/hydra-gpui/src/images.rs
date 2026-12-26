//! Covers and icons: fetched through hydra-media's disk cache
//! (`<userData>/Cache/images`) and HTTP client on its worker pool, decoded at
//! the size they are drawn (never at 600x900), and turned into GPUI
//! `RenderImage`s off the UI thread.
//!
//! GPUI keeps every image it ever painted in its GPU atlas until
//! `Window::drop_image` is called. `ImageCache` tracks what the view still
//! wants; entries that scroll far away are dropped from the CPU cache and
//! queued for `drop_image`, so GPU memory follows the viewport.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use futures::channel::mpsc::UnboundedSender;
use gpui::{AnyWindowHandle, App, AppContext, RenderImage, Window};
use hydra_anim::resize::{resize, resize_exact, resize_to_fill};
use hydra_media::images::{self as media, Loader, Source};
use hydra_media::original::Original;
use image::{DynamicImage, Frame, RgbaImage, imageops::FilterType};

use crate::anim_image::{AnimatedImage, Picture};
use crate::data::ArtMode;

const SVG_MIN_PX: u32 = 64;
const SVG_MAX_PX: u32 = 512;
const PIXELS_ALWAYS_KEPT: usize = 64 * 1024;

/// What a job makes from the downloaded bytes.
#[derive(Clone, Copy, Debug)]
pub enum Recipe {
    /// A library card: the art in a `w`x`h` device-pixel box (with room for
    /// the 1.02 hover scale) plus the badge frost and the classics backdrop.
    Card {
        mode: ArtMode,
        w: u32,
        h: u32,
        scale: f32,
    },
    /// A square icon, object-fit: cover.
    Square { px: u32 },
    /// A square icon whole (object-fit: contain): its own aspect kept,
    /// centered on a transparent square.
    SquareContain { px: u32 },
    /// [`Recipe::Square`] sampled as Chromium samples an `<img>` (Big
    /// Picture: `art::cover_fill`, the mip chain for a whole picture, none
    /// for a crop).
    ChromiumSquare { px: u32 },
    /// `px` device pixels wide, its own aspect kept (the running game's
    /// icon). Ask for it under `wide:` + the url, apart from the square.
    Width { px: u32 },
    /// The large card's hero, `w`x`h` device px (with room for the 1.01
    /// hover scale): the cover plus its frost; classics: the art contained
    /// in 60% x 80% over the blurred backdrop.
    Hero {
        classics: bool,
        w: u32,
        h: u32,
        scale: f32,
    },
    /// The large card's logo, at most `w` x `h` device px, with its
    /// `drop-shadow(0 4px 12px rgba(0,0,0,.6))` as a separate image.
    Logo { w: u32, h: u32, scale: f32 },
    /// An animated cover's every frame (GIF / WebP / APNG), fitted like the
    /// card's still: `fill` is object-fit: cover into `w`x`h`, else
    /// contained. Asked for under `anim:` + the url; a still fails.
    Animated { w: u32, h: u32, fill: bool },
}

/// A source whose extension may hold an animation (`.webp`, `.gif`, `.png`,
/// `.apng`).
pub fn is_animated_candidate(url: &str) -> bool {
    let path = url.split('?').next().unwrap_or(url).to_ascii_lowercase();
    [".webp", ".gif", ".png", ".apng"]
        .iter()
        .any(|ext| path.ends_with(ext))
}

/// Recipe::Animated: the animation, its frames fitted as they are decoded
/// (`anim_image`), or None for a still.
fn animated_art(original: &Original, w: u32, h: u32, fill: bool) -> Option<Art> {
    let (sw, sh) = hydra_anim::animated_size(original.reader())?;
    let aspect = sw.max(1) as f32 / sh.max(1) as f32;
    let anim = AnimatedImage::open(original, move |frame| {
        if fill {
            crate::anim_image::fill(frame, w, h)
        } else {
            crate::anim_image::fit_inside(frame, w, h)
        }
    })?;
    Some(Art {
        image: anim.current(),
        frost: None,
        backdrop: None,
        px_w: w,
        aspect,
        pad: 0.0,
        anim: Some(anim),
    })
}

pub struct Art {
    /// The still (an animation's first frame).
    pub image: Arc<RenderImage>,
    /// `backdrop-filter: blur(8px)` stand-in: the art blurred at quarter size.
    pub frost: Option<Arc<RenderImage>>,
    /// Classics: `filter: blur(16px) saturate(1.1)` of the art.
    pub backdrop: Option<Arc<RenderImage>>,
    /// Decoded width in device pixels (to re-decode when cards grow).
    pub px_w: u32,
    /// The art's own aspect ratio (w / h), for contain/classics framing.
    pub aspect: f32,
    /// Logos: how far the shadow image reaches past the logo, in device px.
    pub pad: f32,
    /// Recipe::Animated: the animation (`frame` gives the one due).
    pub anim: Option<AnimatedImage>,
}

impl Art {
    fn images(&self) -> impl Iterator<Item = &Arc<RenderImage>> {
        std::iter::once(&self.image)
            .chain(self.frost.as_ref())
            .chain(self.backdrop.as_ref())
    }

    /// The decoded pixels it holds (BGRA), in bytes.
    fn bytes(&self) -> usize {
        self.images().map(|image| decoded_bytes(image)).sum()
    }
}

pub fn decoded_bytes(image: &RenderImage) -> usize {
    let size = image.size(0);
    size.width.0.max(0) as usize * size.height.0.max(0) as usize * 4
}

pub struct Done {
    pub key: String,
    pub art: Option<Art>,
    /// The job was skipped because nothing wanted it any more.
    pub cancelled: bool,
}

/// Every cache's jobs started and not finished yet (Big Picture's test
/// script `waitimages`).
pub static IN_FLIGHT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

const FAILED_RETRY: Duration = Duration::from_secs(60);

/// Keyed by URL; `wanted` is shared with the workers so jobs for cards that
/// scrolled away are skipped before they download or decode.
pub struct ImageCache {
    entries: HashMap<String, Art>,
    pending: HashSet<String>,
    failed: HashMap<String, Instant>,
    failed_retry: Option<Duration>,
    wanted: Arc<Mutex<HashSet<String>>>,
    /// Evicted images still in the GPU atlas.
    to_drop: Vec<Arc<RenderImage>>,
    tx: UnboundedSender<Done>,
    loader: Loader,
    /// How many bytes of images no longer wanted stay decoded (the most
    /// recently wanted first), so scrolling back doesn't decode them again.
    retain_bytes: usize,
    /// When each key was last wanted (`set_wanted` calls).
    stamps: HashMap<String, u64>,
    generation: u64,
}

impl ImageCache {
    pub fn new(loader: Loader, tx: UnboundedSender<Done>) -> Self {
        Self {
            entries: HashMap::new(),
            pending: HashSet::new(),
            failed: HashMap::new(),
            failed_retry: None,
            wanted: Arc::new(Mutex::new(HashSet::new())),
            to_drop: Vec::new(),
            tx,
            loader,
            retain_bytes: 0,
            stamps: HashMap::new(),
            generation: 0,
        }
    }

    pub fn with_failed_retry(mut self) -> Self {
        self.failed_retry = Some(FAILED_RETRY);
        self
    }

    /// Keep up to `bytes` of images decoded after they leave the wanted set.
    pub fn set_retained(&mut self, bytes: usize) {
        self.retain_bytes = bytes;
    }

    pub fn get(&self, key: &str) -> Option<&Art> {
        self.entries.get(key)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_failed(&self, key: &str) -> bool {
        self.failed
            .get(key)
            .is_some_and(|at| self.failed_retry.is_none_or(|retry| at.elapsed() < retry))
    }

    /// Ask for `key` unless it is decoded at `px_w` or more, on its way, or broken.
    pub fn request(&mut self, key: &str, recipe: Recipe, px_w: u32) {
        if self.pending.contains(key) || self.is_failed(key) {
            return;
        }
        self.failed.remove(key);
        if self.entries.get(key).is_some_and(|a| a.px_w + 1 >= px_w) {
            return;
        }
        self.pending.insert(key.to_string());
        IN_FLIGHT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let key = key.to_string();
        let wanted = self.wanted.clone();
        let tx = self.tx.clone();
        self.loader.run(move |http| {
            if !wanted.lock().unwrap().contains(&key) {
                let _ = tx.unbounded_send(Done {
                    key,
                    art: None,
                    cancelled: true,
                });
                return;
            }
            let path = key
                .strip_prefix("wide:")
                .or_else(|| key.strip_prefix("anim:"))
                .or_else(|| key.strip_prefix("disc:"))
                .unwrap_or(&key);
            let source: Source = match path.strip_prefix("local:") {
                Some(path) => std::path::PathBuf::from(path).into(),
                None if path.starts_with("http") => path.to_string().into(),
                None => std::path::PathBuf::from(path).into(),
            };
            let art = media::fetch_original(http, &source).and_then(|original| match recipe {
                Recipe::Animated { w, h, fill } => animated_art(&original, w, h, fill),
                _ => {
                    let open = move |original: &Original| {
                        open_or_rasterize(original, px_w.clamp(SVG_MIN_PX, SVG_MAX_PX))
                    };
                    open(&original).map(|img| make_art(img, recipe, &original, open))
                }
            });
            let _ = tx.unbounded_send(Done {
                key,
                art,
                cancelled: false,
            });
        });
    }

    /// A worker finished. Returns true when the result was kept.
    pub fn finish(&mut self, done: Done) -> bool {
        if self.pending.remove(&done.key) {
            IN_FLIGHT.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
        }
        if done.cancelled {
            return false;
        }
        match done.art {
            Some(art) => {
                if !self.wanted.lock().unwrap().contains(&done.key) {
                    // Scrolled away while decoding: never reaches the atlas,
                    // unless decoded images are retained (the next
                    // `set_wanted` evicts what doesn't fit).
                    if self.retain_bytes == 0 {
                        return false;
                    }
                    let key = done.key;
                    self.stamps.entry(key.clone()).or_insert(self.generation);
                    if let Some(old) = self.entries.insert(key, art) {
                        self.to_drop.extend(old.images().cloned());
                    }
                    return false;
                }
                if let Some(old) = self.entries.insert(done.key, art) {
                    self.to_drop.extend(old.images().cloned());
                }
                true
            }
            None => {
                self.failed.insert(done.key, Instant::now());
                true
            }
        }
    }

    /// The keys the view still shows or prefetches; everything else is evicted.
    pub fn set_wanted(&mut self, wanted: HashSet<String>) {
        self.generation += 1;
        for key in &wanted {
            self.stamps.insert(key.clone(), self.generation);
        }
        // the unwanted ones, most recently wanted first; past `retain_bytes`
        // (their decoded sizes, whatever size they were decoded at) they go
        let mut unwanted: Vec<(u64, String)> = self
            .entries
            .keys()
            .filter(|k| !wanted.contains(*k))
            .map(|k| (self.stamps.get(k).copied().unwrap_or(0), k.clone()))
            .collect();
        unwanted.sort_by_key(|(stamp, _)| std::cmp::Reverse(*stamp));
        let mut kept = 0usize;
        for (_, key) in unwanted {
            let bytes = self.entries.get(&key).map_or(0, Art::bytes);
            if kept + bytes <= self.retain_bytes {
                kept += bytes;
                continue;
            }
            if let Some(art) = self.entries.remove(&key) {
                self.to_drop.extend(art.images().cloned());
            }
        }
        let entries = &self.entries;
        self.stamps
            .retain(|key, _| entries.contains_key(key) || wanted.contains(key));
        *self.wanted.lock().unwrap() = wanted;
    }

    /// Free the GPU atlas tiles of evicted images. Call from render.
    pub fn drop_evicted(&mut self, window: &mut Window) -> usize {
        let n = self.to_drop.len();
        for image in self.to_drop.drain(..) {
            let _ = window.drop_image(image);
        }
        n
    }
}

fn rasterize_svg_fit(bytes: &[u8], max: u32) -> Option<RgbaImage> {
    let tree = resvg::usvg::Tree::from_data(bytes, &resvg::usvg::Options::default()).ok()?;
    let s = tree.size();
    let k = (max as f32 / s.width()).min(max as f32 / s.height());
    let w = ((s.width() * k).round() as u32).max(1);
    let h = ((s.height() * k).round() as u32).max(1);
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(k, k),
        &mut pixmap.as_mut(),
    );
    let mut rgba = RgbaImage::new(w, h);
    for (p, src) in rgba.pixels_mut().zip(pixmap.pixels()) {
        let c = src.demultiply();
        *p = image::Rgba([c.red(), c.green(), c.blue(), c.alpha()]);
    }
    Some(rgba)
}

pub(crate) fn rasterize_svg(bytes: &[u8], size: u32) -> Option<RgbaImage> {
    let fitted = rasterize_svg_fit(bytes, size)?;
    let mut out = RgbaImage::new(size, size);
    image::imageops::overlay(
        &mut out,
        &fitted,
        i64::from((size - fitted.width().min(size)) / 2),
        i64::from((size - fitted.height().min(size)) / 2),
    );
    Some(out)
}

fn open_or_rasterize(original: &Original, svg_px: u32) -> Option<DynamicImage> {
    let bytes = original.bytes()?;
    media::open_bytes(&bytes)
        .or_else(|| rasterize_svg_fit(&bytes, svg_px).map(DynamicImage::ImageRgba8))
}

fn bgra_frame(mut rgba: RgbaImage) -> Frame {
    for px in rgba.pixels_mut() {
        px.0.swap(0, 2);
    }
    Frame::new(rgba)
}

/// RGBA -> GPUI's BGRA frame.
pub fn render_image(rgba: RgbaImage) -> Arc<RenderImage> {
    Arc::new(RenderImage::new(vec![bgra_frame(rgba)]))
}

pub fn render_restorable(
    rgba: RgbaImage,
    original: &Original,
    make: impl Fn(&Original) -> Option<RgbaImage> + Send + Sync + 'static,
) -> Arc<RenderImage> {
    if rgba.as_raw().len() < PIXELS_ALWAYS_KEPT || !original.is_rereadable() {
        return render_image(rgba);
    }
    let original = original.clone();
    let image = RenderImage::new(vec![bgra_frame(rgba)])
        .restored_by(move || Some(vec![bgra_frame(make(&original)?)].into()));
    Arc::new(image)
}

pub fn render_processed(
    original: &Original,
    process: impl Fn(DynamicImage) -> RgbaImage + Send + Sync + 'static,
) -> Option<Arc<RenderImage>> {
    let make = move |original: &Original| Some(process(media::open_bytes(&original.bytes()?)?));
    Some(render_restorable(make(original)?, original, make))
}

pub fn render_embedded(bytes: &'static [u8]) -> image::ImageResult<Arc<RenderImage>> {
    let rgba = image::load_from_memory(bytes)?.into_rgba8();
    Ok(render_restorable(rgba, &bytes.into(), move |_| {
        Some(image::load_from_memory(bytes).ok()?.into_rgba8())
    }))
}

type WindowOf = fn(&App) -> Option<AnyWindowHandle>;

const UPLOAD_AHEAD_AFTER: Duration = Duration::from_millis(500);
const UPLOAD_AHEAD_EVERY: Duration = Duration::from_millis(40);
const UPLOAD_AHEAD_BYTES: usize = 1024 * 1024;

thread_local! {
    static TO_UPLOAD: RefCell<VecDeque<(Weak<RenderImage>, WindowOf)>> =
        const { RefCell::new(VecDeque::new()) };
    static UPLOADING: Cell<bool> = const { Cell::new(false) };
}

pub fn upload_ahead(image: &Arc<RenderImage>, window: WindowOf, cx: &mut App) {
    if crate::theme::software_rendering() {
        return;
    }
    TO_UPLOAD.with_borrow_mut(|queue| queue.push_back((Arc::downgrade(image), window)));
    if UPLOADING.replace(true) {
        return;
    }
    cx.spawn(async move |cx| {
        let mut wait = UPLOAD_AHEAD_AFTER;
        while TO_UPLOAD.with_borrow(|queue| !queue.is_empty()) {
            cx.background_executor().timer(wait).await;
            wait = UPLOAD_AHEAD_EVERY;
            cx.update(upload_some);
        }
        UPLOADING.set(false);
    })
    .detach();
}

fn upload_some(cx: &mut App) {
    let mut uploaded = 0;
    while uploaded < UPLOAD_AHEAD_BYTES {
        let Some((image, window)) = TO_UPLOAD.with_borrow_mut(VecDeque::pop_front) else {
            return;
        };
        let Some(image) = image.upgrade() else {
            continue;
        };
        if image.bytes_in_memory(0).is_none() {
            continue;
        }
        let Some(window) = window(cx) else {
            continue;
        };
        uploaded += decoded_bytes(&image);
        let _ = cx.update_window(window, |_, window, _| window.upload_image(&image));
    }
}

pub fn fetch_from(http: &reqwest::blocking::Client, url: &str) -> Option<Original> {
    let source: Source = if url.starts_with("http") {
        url.to_string().into()
    } else {
        std::path::PathBuf::from(url.strip_prefix("local:").unwrap_or(url)).into()
    };
    media::fetch_original(http, &source)
}

/// CSS `saturate(amount)` (the filter's color matrix), as library_page.rs does.
fn saturate(img: &mut RgbaImage, s: f32) {
    let m = [
        [0.213 + 0.787 * s, 0.715 - 0.715 * s, 0.072 - 0.072 * s],
        [0.213 - 0.213 * s, 0.715 + 0.285 * s, 0.072 - 0.072 * s],
        [0.213 - 0.213 * s, 0.715 - 0.715 * s, 0.072 + 0.928 * s],
    ];
    for pixel in img.pixels_mut() {
        let [r, g, b, _] = pixel.0.map(|c| c as f32);
        for (i, row) in m.iter().enumerate() {
            pixel.0[i] = (row[0] * r + row[1] * g + row[2] * b)
                .round()
                .clamp(0.0, 255.0) as u8;
        }
    }
}

fn fit_inside(img: &DynamicImage, w: u32, h: u32) -> DynamicImage {
    let (iw, ih) = (img.width().max(1) as f32, img.height().max(1) as f32);
    let k = (w as f32 / iw).min(h as f32 / ih);
    if k >= 1.0 {
        return img.clone();
    }
    resize_exact(
        img,
        ((iw * k).round() as u32).max(1),
        ((ih * k).round() as u32).max(1),
        FilterType::CatmullRom,
    )
}

fn main_picture(img: &DynamicImage, recipe: Recipe) -> DynamicImage {
    match recipe {
        Recipe::Square { px } => resize_to_fill(img, px.max(1), px.max(1), FilterType::CatmullRom),
        Recipe::SquareContain { px } => {
            let px = px.max(1);
            let fitted = resize(img, px, px, FilterType::CatmullRom).into_rgba8();
            let mut out = RgbaImage::new(px, px);
            image::imageops::overlay(
                &mut out,
                &fitted,
                i64::from((px - fitted.width()) / 2),
                i64::from((px - fitted.height()) / 2),
            );
            out.into()
        }
        Recipe::ChromiumSquare { px } => {
            crate::big_picture::images::chromium_square(img, px.max(1)).into()
        }
        Recipe::Width { px } => {
            let px = px.max(1);
            let h = ((px as f32 / aspect_of(img)).round() as u32).max(1);
            resize_exact(img, px, h, FilterType::CatmullRom)
        }
        Recipe::Hero {
            classics: true,
            w,
            h,
            ..
        } => {
            // max-width 60%, max-height 80%, contain
            fit_inside(img, (w as f32 * 0.6) as u32, (h as f32 * 0.8) as u32)
        }
        Recipe::Card {
            mode: ArtMode::Classics,
            w,
            h,
            ..
        } => {
            // max-width/height 80% (contain), plus the blurred backdrop
            // (object-fit: cover, scale 1.25, blur 16px, saturate 1.1).
            fit_inside(img, (w as f32 * 0.8) as u32, (h as f32 * 0.8) as u32)
        }
        // object-fit: cover at the hover size (1.02), center-cropped.
        Recipe::Hero { w, h, .. }
        | Recipe::Card {
            mode: ArtMode::Cover | ArtMode::None,
            w,
            h,
            ..
        } => resize_to_fill(img, w.max(1), h.max(1), FilterType::CatmullRom),
        // a still sent as Animated (never asked for: request decodes frames)
        Recipe::Animated { w, h, .. }
        | Recipe::Logo { w, h, .. }
        | Recipe::Card {
            mode: ArtMode::Contain,
            w,
            h,
            ..
        } => fit_inside(img, w, h),
    }
}

fn aspect_of(img: &DynamicImage) -> f32 {
    img.width().max(1) as f32 / img.height().max(1) as f32
}

fn blurred_backdrop(
    img: &DynamicImage,
    (w, h): (u32, u32),
    sigma: f32,
    opacity: f32,
    under: f32,
) -> RgbaImage {
    let small = resize_to_fill(img, (w / 4).max(1), (h / 4).max(1), FilterType::Triangle);
    let mut backdrop = small.blur((sigma / 4.0).max(0.5)).into_rgba8();
    saturate(&mut backdrop, 1.1);
    for px in backdrop.pixels_mut() {
        for c in 0..3 {
            px.0[c] = (px.0[c] as f32 * opacity + under).round() as u8;
        }
        px.0[3] = 255;
    }
    backdrop
}

fn frosted(cover: &DynamicImage, w: u32, h: u32, scale: f32) -> RgbaImage {
    // Frost: quarter size, gaussian sigma = 8 CSS px.
    let small = resize_exact(cover, (w / 4).max(1), (h / 4).max(1), FilterType::Triangle);
    small.blur((8.0 * scale / 4.0).max(0.5)).into_rgba8()
}

fn logo_shadow(logo: &RgbaImage, scale: f32) -> (RgbaImage, u32) {
    // drop-shadow: the alpha, blurred (sigma = 12px / 2), black at .6
    let sigma = 6.0 * scale;
    let pad = (sigma * 3.0).ceil() as u32;
    let mut alpha = image::RgbaImage::new(logo.width() + 2 * pad, logo.height() + 2 * pad);
    for (x, y, p) in logo.enumerate_pixels() {
        alpha.put_pixel(x + pad, y + pad, image::Rgba([0, 0, 0, p.0[3]]));
    }
    let mut shadow = image::imageops::blur(&alpha, sigma);
    for p in shadow.pixels_mut() {
        p.0[3] = (p.0[3] as f32 * 0.6).round() as u8;
    }
    (shadow, pad)
}

fn make_art(
    img: DynamicImage,
    recipe: Recipe,
    original: &Original,
    open: impl Fn(&Original) -> Option<DynamicImage> + Send + Sync + 'static,
) -> Art {
    let aspect = aspect_of(&img);
    let picture = main_picture(&img, recipe);
    let backdrop = match recipe {
        // blur(18px) saturate(1.1), scale(1.2), opacity .6 over $background
        Recipe::Hero {
            classics: true,
            w,
            h,
            scale,
        } => Some(blurred_backdrop(
            &img,
            (w, h),
            18.0 * scale,
            0.6,
            18.0 * 0.4,
        )),
        // opacity: 0.65 over the #0a0a0a frame, baked in (GPUI has no
        // per-image opacity, and the frame under it is a flat color).
        Recipe::Card {
            mode: ArtMode::Classics,
            w,
            h,
            scale,
        } => Some(blurred_backdrop(
            &img,
            (w, h),
            16.0 * scale,
            0.65,
            10.0 * 0.35,
        )),
        _ => None,
    };
    drop(img);
    let frost = match recipe {
        Recipe::Hero { w, h, scale, .. }
        | Recipe::Card {
            mode: ArtMode::Cover | ArtMode::None,
            w,
            h,
            scale,
        } if backdrop.is_none() => Some(frosted(&picture, w, h, scale)),
        _ => None,
    };
    let picture = picture.into_rgba8();
    let (backdrop, pad) = match recipe {
        Recipe::Logo { scale, .. } => {
            let (shadow, pad) = logo_shadow(&picture, scale);
            (Some(shadow), pad as f32)
        }
        _ => (backdrop, 0.0),
    };
    let px_w = match recipe {
        Recipe::Square { px } => px,
        Recipe::SquareContain { px } | Recipe::ChromiumSquare { px } | Recipe::Width { px } => {
            px.max(1)
        }
        Recipe::Hero { w, .. }
        | Recipe::Animated { w, .. }
        | Recipe::Logo { w, .. }
        | Recipe::Card { w, .. } => w,
    };
    Art {
        image: render_restorable(picture, original, move |original| {
            Some(main_picture(&open(original)?, recipe).into_rgba8())
        }),
        frost: frost.map(render_image),
        backdrop: backdrop.map(render_image),
        px_w,
        aspect,
        pad,
        anim: None,
    }
}

fn thumbhash_bytes(hash: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD
        .decode(hash)
        .or_else(|_| {
            base64::engine::general_purpose::STANDARD_NO_PAD.decode(hash.trim_end_matches('='))
        })
        .ok()
}

pub fn thumbhash_aspect(hash: &str) -> Option<f32> {
    thumbhash::thumb_hash_to_approximate_aspect_ratio(&thumbhash_bytes(hash)?).ok()
}

/// A catalogue thumbhash: base64 -> ThumbHash -> a small image.
pub fn thumbhash_image(hash: &str) -> Option<Arc<RenderImage>> {
    let (w, h, rgba) = thumbhash::thumb_hash_to_rgba(&thumbhash_bytes(hash)?).ok()?;
    let img = RgbaImage::from_raw(w as u32, h as u32, rgba)?;
    Some(render_image(img))
}

/// A PNG embedded in the binary (the emulator icons).
pub fn embedded_png(bytes: &[u8], px: u32) -> Option<Arc<RenderImage>> {
    let img = image::load_from_memory(bytes).ok()?;
    let img = if img.width() > px {
        resize(&img, px, px, FilterType::CatmullRom)
    } else {
        img
    };
    Some(render_image(img.to_rgba8()))
}

/// Load `url` as a `px` x `px` square (object-fit: cover) at the window
/// scale and hand it to `done` on the UI thread. Failures are logged.
pub fn load_square(
    url: String,
    px: u32,
    _cx: &mut gpui::App,
    done: impl FnOnce(Arc<RenderImage>, &mut gpui::App) + Send + 'static,
) {
    let device = ((px as f32) * crate::app::scale()).ceil() as u32;
    crate::app::loader().run(move |http| {
        let square = move |img: DynamicImage| {
            resize_to_fill(&img, device.max(1), device.max(1), FilterType::CatmullRom).into_rgba8()
        };
        let Some(image) =
            fetch_from(http, &url).and_then(|original| render_processed(&original, square))
        else {
            log::warn!(target: "renderer", "image: failed to load {url}");
            return;
        };
        crate::ui_thread::invoke(move |cx| done(image, cx));
    });
}

pub fn warm(url: String) {
    crate::app::loader().run(move |http| {
        let _ = media::fetch(http, &url.into());
    });
}

/// load_square in grayscale (Op::Grayscale: blocked users' avatars).
pub fn load_square_grayscale(
    url: String,
    px: u32,
    done: impl FnOnce(Arc<RenderImage>, &mut gpui::App) + Send + 'static,
) {
    let device = ((px as f32) * crate::app::scale()).ceil() as u32;
    crate::app::loader().run(move |http| {
        let gray = move |img: DynamicImage| {
            resize_to_fill(&img, device.max(1), device.max(1), FilterType::CatmullRom)
                .grayscale()
                .into_rgba8()
        };
        let Some(image) =
            fetch_from(http, &url).and_then(|original| render_processed(&original, gray))
        else {
            log::warn!(target: "renderer", "image: failed to load {url}");
            return;
        };
        crate::ui_thread::invoke(move |cx| done(image, cx));
    });
}

/// Load `url` at most `device_w` device pixels wide (aspect kept) and hand
/// it to `done` on the UI thread. Failures are logged and `done` isn't called.
pub fn load_max_width(
    url: String,
    device_w: u32,
    done: impl FnOnce(Arc<RenderImage>, &mut gpui::App) + Send + 'static,
) {
    crate::app::loader().run(move |http| {
        let fitted = move |img: DynamicImage| {
            if img.width() > device_w.max(1) {
                resize(&img, device_w.max(1), u32::MAX, FilterType::CatmullRom).into_rgba8()
            } else {
                img.into_rgba8()
            }
        };
        let Some(image) =
            fetch_from(http, &url).and_then(|original| render_processed(&original, fitted))
        else {
            log::warn!(target: "renderer", "image: failed to load {url}");
            return;
        };
        crate::ui_thread::invoke(move |cx| done(image, cx));
    });
}

/// Load `url` and run `process` on the decoded image (on the loader's
/// worker), then hand the result to `done` on the UI thread.
pub fn load_processed(
    url: String,
    process: impl Fn(DynamicImage) -> RgbaImage + Send + Sync + 'static,
    done: impl FnOnce(Arc<RenderImage>, &mut gpui::App) + Send + 'static,
) {
    load_processed_result(url, process, move |image, cx| {
        if let Some(image) = image {
            done(image, cx);
        }
    });
}

pub fn load_processed_result(
    url: String,
    process: impl Fn(DynamicImage) -> RgbaImage + Send + Sync + 'static,
    done: impl FnOnce(Option<Arc<RenderImage>>, &mut gpui::App) + Send + 'static,
) {
    crate::app::loader().run(move |http| {
        let image =
            fetch_from(http, &url).and_then(|original| render_processed(&original, process));
        if image.is_none() {
            log::warn!(target: "renderer", "image: failed to load {url}");
        }
        crate::ui_thread::invoke(move |cx| done(image, cx));
    });
}

/// Load every one of `urls` (the ones that fail are left out) and run
/// `process` on the decoded images, in order, on the loader's worker; the
/// one image it makes goes to `done` on the UI thread.
pub fn load_composed(
    urls: Vec<String>,
    process: impl FnOnce(Vec<DynamicImage>) -> RgbaImage + Send + 'static,
    done: impl FnOnce(Arc<RenderImage>, &mut gpui::App) + Send + 'static,
) {
    crate::app::loader().run(move |http| {
        let images = urls
            .into_iter()
            .filter_map(|url| {
                let image = fetch_from(http, &url)
                    .and_then(|original| media::open_bytes(&original.bytes()?));
                if image.is_none() {
                    log::warn!(target: "renderer", "image: failed to load {url}");
                }
                image
            })
            .collect();
        let image = render_image(process(images));
        crate::ui_thread::invoke(move |cx| done(image, cx));
    });
}

/// load_processed for pictures that may be animated (avatars, profile
/// banners): an animated GIF / WebP / APNG plays (`anim_image`), each frame
/// run through `process` as it is decoded.
pub fn load_processed_animated(
    url: String,
    process: impl Fn(DynamicImage) -> RgbaImage + Send + Sync + 'static,
    done: impl FnOnce(Picture, &mut gpui::App) + Send + 'static,
) {
    load_processed_animated_or(url, process, done, |_| {});
}

/// [`load_processed_animated`] that also calls `failed` when the picture
/// can't be fetched or decoded.
pub fn load_processed_animated_or(
    url: String,
    process: impl Fn(DynamicImage) -> RgbaImage + Send + Sync + 'static,
    done: impl FnOnce(Picture, &mut gpui::App) + Send + 'static,
    failed: impl FnOnce(&mut gpui::App) + Send + 'static,
) {
    crate::app::loader().run(move |http| {
        let Some(original) = fetch_from(http, &url) else {
            log::warn!(target: "renderer", "image: failed to load {url}");
            crate::ui_thread::invoke(failed);
            return;
        };
        let process = Arc::new(process);
        let anim = AnimatedImage::open(&original, {
            let process = process.clone();
            move |frame| process(DynamicImage::ImageRgba8(frame))
        });
        let picture = match anim {
            Some(anim) => Picture::Animated(anim),
            None => {
                let make = move |original: &Original| {
                    Some(process(open_or_rasterize(original, SVG_MAX_PX)?))
                };
                let Some(rgba) = make(&original) else {
                    log::warn!(target: "renderer", "image: failed to load {url}");
                    crate::ui_thread::invoke(failed);
                    return;
                };
                Picture::Still(render_restorable(rgba, &original, make))
            }
        };
        crate::ui_thread::invoke(move |cx| done(picture, cx));
    });
}

#[cfg(test)]
mod restore_tests {
    use super::*;

    fn photo(w: u32, h: u32) -> &'static [u8] {
        let mut state = 0x2545_f491u32;
        let img = RgbaImage::from_fn(w, h, |x, y| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            image::Rgba([
                (x * 3) as u8,
                (y * 5) as u8,
                state as u8,
                255 - (x as u8 / 4),
            ])
        });
        let mut png = std::io::Cursor::new(Vec::new());
        img.write_to(&mut png, image::ImageFormat::Png).unwrap();
        png.into_inner().leak()
    }

    #[test]
    fn a_picture_is_made_again_to_the_byte() {
        let original = Original::from(photo(613, 411));
        let recipes = [
            Recipe::Square { px: 200 },
            Recipe::SquareContain { px: 200 },
            Recipe::ChromiumSquare { px: 200 },
            Recipe::Width { px: 300 },
            Recipe::Hero {
                classics: false,
                w: 400,
                h: 200,
                scale: 1.25,
            },
            Recipe::Card {
                mode: ArtMode::Classics,
                w: 300,
                h: 400,
                scale: 1.0,
            },
            Recipe::Logo {
                w: 300,
                h: 200,
                scale: 1.0,
            },
        ];
        for recipe in recipes {
            let open = |original: &Original| open_or_rasterize(original, 100);
            let art = make_art(open(&original).unwrap(), recipe, &original, open);
            let (size, first) = (art.image.size(0), art.image.as_bytes(0).unwrap());
            assert!(art.image.bytes_in_memory(0).is_some());
            let again = RenderImage::new(vec![bgra_frame(
                main_picture(&open(&original).unwrap(), recipe).into_rgba8(),
            )]);
            assert_eq!(again.size(0), size);
            assert!(again.as_bytes(0).unwrap() == first, "{recipe:?}");
        }
    }
}
