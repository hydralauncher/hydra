//! Off-thread image loading. Files or URLs are fetched and decoded on a small
//! worker pool; pixels come back as BGRA buffers (what GPUI's `RenderImage`
//! takes), so the UI thread only wraps them.
//! Nothing is decoded until a view asks, and images are decoded at display
//! size (`Op::MaxWidth`) so memory follows what is on screen.

use image::{DynamicImage, ImageReader, imageops::FilterType};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    thread,
};

use hydra_anim::{resize, webp};

use crate::budget;
use crate::original::{Download, Original};

#[derive(Clone, Copy, Debug)]
pub enum Op {
    /// Decode as-is.
    Full,
    /// Downscale so the width is at most this many pixels (decode at display size).
    MaxWidth(u32),
    /// Stand-in for CSS `backdrop-filter: blur()`: shrink, then gaussian blur.
    Blur { shrink: u32, sigma: f32 },
    /// CSS `filter: grayscale(100%)` for locked achievements.
    Grayscale,
    /// `object-fit: cover` into a `width`×`height` box (never upscaled past
    /// the source), so a banner keeps only the strip it shows.
    Cover { width: u32, height: u32 },
    /// An `object-fit: cover` image in a `width`×`height` box under CSS
    /// `filter: blur(sigma)`: transparent outside the box, so the edges fade.
    /// The result has `pad` extra pixels on every side (at least 3σ). With
    /// `background`, it is composited over that colour and then darkened
    /// (multiplied by `darken`), like a black overlay on top.
    CoverBlur {
        width: u32,
        height: u32,
        sigma: f32,
        pad: u32,
        darken: f32,
        background: Option<[u8; 3]>,
    },
}

fn cover_blur(
    img: &DynamicImage,
    width: u32,
    height: u32,
    sigma: f32,
    pad: u32,
    darken: f32,
    background: Option<[u8; 3]>,
) -> DynamicImage {
    let fitted =
        resize::resize_to_fill(img, width.max(1), height.max(1), FilterType::Triangle).to_rgba8();
    // Transparent pixels are (0, 0, 0, 0), so the canvas is premultiplied as is.
    let mut canvas = image::RgbaImage::new(width + 2 * pad, height + 2 * pad);
    image::imageops::overlay(&mut canvas, &fitted, pad as i64, pad as i64);
    let blurred = image::imageops::blur(&canvas, sigma);
    match background {
        Some([r, g, b]) => {
            let mut out = image::RgbImage::new(blurred.width(), blurred.height());
            for (dst, src) in out.pixels_mut().zip(blurred.pixels()) {
                let inv = 1.0 - src[3] as f32 / 255.0;
                let mix = |c: u8, bg: u8| {
                    ((c as f32 + bg as f32 * inv) * darken)
                        .round()
                        .clamp(0.0, 255.0) as u8
                };
                *dst = image::Rgb([mix(src[0], r), mix(src[1], g), mix(src[2], b)]);
            }
            DynamicImage::ImageRgb8(out)
        }
        None => {
            let mut out = blurred;
            for px in out.pixels_mut() {
                let a = px[3] as f32 / 255.0;
                if a > 0.0 {
                    for c in 0..3 {
                        px[c] = (px[c] as f32 / a).round().clamp(0.0, 255.0) as u8;
                    }
                }
            }
            DynamicImage::ImageRgba8(out)
        }
    }
}

/// Decoded pixels in BGRA order (GPUI's atlas format), straight alpha.
pub struct Pixels(pub image::RgbaImage);

impl Pixels {
    /// RGBA -> BGRA in place.
    pub fn from_rgba(mut rgba: image::RgbaImage) -> Self {
        for px in rgba.pixels_mut() {
            px.0.swap(0, 2);
        }
        Pixels(rgba)
    }

    pub fn width(&self) -> u32 {
        self.0.width()
    }

    pub fn height(&self) -> u32 {
        self.0.height()
    }

    pub fn into_bgra(self) -> image::RgbaImage {
        self.0
    }
}

/// Where an image comes from.
#[derive(Clone, Debug)]
pub enum Source {
    Path(PathBuf),
    Url(String),
}

impl From<PathBuf> for Source {
    fn from(path: PathBuf) -> Self {
        Source::Path(path)
    }
}

impl From<String> for Source {
    fn from(url: String) -> Self {
        match url.strip_prefix("local:") {
            Some(path) => Source::Path(PathBuf::from(path)),
            None => Source::Url(url),
        }
    }
}

pub fn decode(path: &Path, op: Op) -> Option<Pixels> {
    Some(transform(open_path(path)?, op))
}

/// Decode a file or downloaded bytes without transforming it (callers derive
/// several sizes/effects from one decode).
pub fn open_bytes(bytes: &[u8]) -> Option<DynamicImage> {
    if let Some(image) = open_avif(bytes) {
        return Some(image);
    }
    if let Some(image) = open_webp(bytes).or_else(|| decode_ico(bytes)) {
        return Some(image);
    }
    ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()
        .and_then(decode_srgb)
        // an AVIF sequence: its first frame (Chromium plays it in an <img>)
        .or_else(|| {
            crate::clip::is_avif_sequence(bytes)
                .then(|| crate::clip::first_frame(bytes))
                .flatten()
                .map(DynamicImage::ImageRgba8)
        })
}

/// An AVIF still through [`crate::avif`] (Chromium's conversion), its ICC
/// profile applied; None for anything else (the `image` crate decodes it).
fn open_avif(bytes: &[u8]) -> Option<DynamicImage> {
    if !crate::avif::is_avif_still(bytes) {
        return None;
    }
    budget::decoding(bytes.len() * AVIF_DECODED_PER_BYTE);
    let decoded = crate::avif::decode(bytes)?;
    let image = DynamicImage::ImageRgba8(decoded.image);
    Some(match decoded.icc {
        Some(icc) => to_srgb(image, &icc),
        None => image,
    })
}

fn open_webp(bytes: &[u8]) -> Option<DynamicImage> {
    let still = webp::still(bytes, budget::decoding)?;
    Some(match still.icc {
        Some(icc) => to_srgb(still.image, &icc),
        None => still.image,
    })
}

pub fn open_path(path: &Path) -> Option<DynamicImage> {
    open_bytes(&std::fs::read(path).ok()?)
}

static CACHE_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
/// Cached images newer than this are used without asking the server.
const CACHE_FRESH: std::time::Duration = std::time::Duration::from_secs(7 * 24 * 3600);
/// The cache is trimmed (oldest first) past this size.
const CACHE_MAX_BYTES: u64 = 512 * 1024 * 1024;
const ICO_MAX_SIDE: usize = 1024;
const AVIF_DECODED_PER_BYTE: usize = 32;

/// Keep downloaded images on disk, so covers and icons last between runs.
/// Trims old entries in the background.
pub fn set_cache_dir(dir: PathBuf) {
    let _ = std::fs::create_dir_all(&dir);
    if CACHE_DIR.set(dir.clone()).is_ok() {
        let _ = thread::Builder::new()
            .name("image-cache-trim".into())
            .spawn(move || trim_cache(&dir));
    }
}

/// The image cache folder, once set.
pub fn cache_dir() -> Option<&'static Path> {
    CACHE_DIR.get().map(PathBuf::as_path)
}

fn trim_cache(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            if !meta.is_file() {
                return None;
            }
            Some((meta.modified().ok()?, meta.len(), e.path()))
        })
        .collect();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    if total <= CACHE_MAX_BYTES {
        return;
    }
    files.sort_by_key(|f| f.0);
    for (_, len, path) in files {
        if total <= CACHE_MAX_BYTES * 3 / 4 {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total -= len;
        }
    }
}

/// The `Accept` header Chromium sends for an `<img>`. Image CDNs negotiate
/// on it (`Vary: Accept`): Unsplash's `auto=format` answers AVIF to it and
/// JPEG to no header, so the same URL is a different picture. Sent with
/// every image download, so Hydra decodes the bytes a browser draws.
pub const CHROMIUM_IMAGE_ACCEPT: &str =
    "image/avif,image/webp,image/apng,image/svg+xml,image/*,*/*;q=0.8";

/// FNV-1a 64: a stable file name per URL and the `Accept` it was fetched
/// with (a body negotiated for another `Accept` is another picture; files
/// cached before the header was sent are never read again and age out).
fn cache_key(url: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in url
        .as_bytes()
        .iter()
        .chain(b"\naccept: ")
        .chain(CHROMIUM_IMAGE_ACCEPT.as_bytes())
    {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}-{:x}", url.len())
}

pub fn store_cached(url: &str, source: &Path) -> bool {
    let Some(dir) = CACHE_DIR.get() else {
        return false;
    };
    let path = dir.join(cache_key(url));
    let tmp = path.with_extension("tmp");
    if std::fs::copy(source, &tmp).is_err() {
        return false;
    }
    if std::fs::rename(&tmp, &path).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return false;
    }
    true
}

/// Fetch a source's bytes (blocking; call from a worker). URLs go through
/// the disk cache when one is set.
pub fn fetch(http: &reqwest::blocking::Client, source: &Source) -> Option<Vec<u8>> {
    match source {
        Source::Path(path) => std::fs::read(path).ok(),
        Source::Url(url) => match url.strip_prefix("local:") {
            Some(path) => std::fs::read(path).ok(),
            None => Some(fetch_url(http, url)?.bytes()?.into_owned()),
        },
    }
}

pub fn fetch_original(http: &reqwest::blocking::Client, source: &Source) -> Option<Original> {
    match source {
        Source::Url(url) if !url.starts_with("local:") => fetch_url(http, url),
        _ => fetch(http, source).map(Original::from),
    }
}

fn fetch_url(http: &reqwest::blocking::Client, url: &str) -> Option<Original> {
    let cached = CACHE_DIR.get().map(|dir| dir.join(cache_key(url)));
    if let Some(path) = &cached
        && let Ok(meta) = std::fs::metadata(path)
        && meta
            .modified()
            .ok()
            .and_then(|m| m.elapsed().ok())
            .is_some_and(|age| age < CACHE_FRESH)
        && let Some(original) = Original::open(path)
    {
        return Some(original);
    }
    // Offline: an expired copy beats nothing.
    download(http, url, cached.as_deref()).or_else(|| Original::open(&cached?))
}

/// Waits before the second and third tries of a download.
const RETRY_DELAYS: [std::time::Duration; 2] = [
    std::time::Duration::from_millis(300),
    std::time::Duration::from_millis(1200),
];

/// GET `url`'s body. A transient failure (a timeout, a dropped or refused
/// connection, a body cut short, 408 / 425 / 429 / 5xx) is tried again
/// twice: a cover, icon or banner that failed once would stay blank for the
/// rest of the session (the views remember failures so they fall back to
/// other art). Not found and other client errors fail at once.
fn download(
    http: &reqwest::blocking::Client,
    url: &str,
    cached: Option<&Path>,
) -> Option<Original> {
    budget::waiting_on_the_network();
    let mut attempt = 0;
    loop {
        let mut body = Download::new(cached.map(Path::to_path_buf));
        let result = http
            .get(url)
            .header(reqwest::header::ACCEPT, CHROMIUM_IMAGE_ACCEPT)
            .send()
            .and_then(|r| r.error_for_status())
            .and_then(|mut r| r.copy_to(&mut body));
        let error = match result {
            Ok(_) => return Some(body.finish()),
            Err(error) => error,
        };
        let transient = match error.status() {
            Some(status) => status.is_server_error() || matches!(status.as_u16(), 408 | 425 | 429),
            None => {
                error.is_timeout() || error.is_connect() || error.is_request() || error.is_body()
            }
        };
        match RETRY_DELAYS.get(attempt).filter(|_| transient) {
            Some(delay) => {
                log::debug!("image: retrying {url} after {error}");
                thread::sleep(*delay);
                attempt += 1;
            }
            None => {
                log::warn!("image: {url} failed: {error}");
                return None;
            }
        }
    }
}

/// Apply `op` to a decoded image.
pub fn to_pixels(img: DynamicImage, op: Op) -> Pixels {
    transform(img, op)
}

/// Raw RGBA pixels (e.g. a ThumbHash) as `Pixels`.
pub fn rgba_pixels(width: u32, height: u32, rgba: &[u8]) -> Pixels {
    Pixels::from_rgba(image::RgbaImage::from_raw(width, height, rgba.to_vec()).expect("rgba size"))
}

pub fn decode_bytes(bytes: &[u8], op: Op) -> Option<Pixels> {
    if let Some(img) = open_avif(bytes) {
        return Some(transform(img, op));
    }
    let img = open_webp(bytes).or_else(|| decode_ico(bytes)).or_else(|| {
        ImageReader::new(std::io::Cursor::new(bytes))
            .with_guessed_format()
            .ok()
            .and_then(decode_srgb)
    })?;
    Some(transform(img, op))
}

/// Decode, then bring a picture with an embedded ICC profile to sRGB, as
/// Chromium does before it draws an `<img>` (the window is sRGB).
fn decode_srgb<R: std::io::BufRead + std::io::Seek>(
    reader: ImageReader<R>,
) -> Option<DynamicImage> {
    use image::ImageDecoder;
    let mut decoder = reader.into_decoder().ok()?;
    budget::decoding(decoder.total_bytes() as usize);
    let icc = decoder.icc_profile().ok().flatten();
    let image = DynamicImage::from_decoder(decoder).ok()?;
    Some(match icc {
        Some(icc) => to_srgb(image, &icc),
        None => image,
    })
}

/// `image` (decoded, in the colour space `icc` describes) in sRGB. Nothing
/// changes when the profile can't be read, isn't an RGB one (CMYK JPEGs
/// are already RGB once decoded), or already is sRGB (it maps a probe of
/// colours to themselves within one level).
pub fn to_srgb(image: DynamicImage, icc: &[u8]) -> DynamicImage {
    use moxcms::{ColorProfile, DataColorSpace, Layout, TransformOptions};
    let Ok(source) = ColorProfile::new_from_slice(icc) else {
        return image;
    };
    if source.color_space != DataColorSpace::Rgb {
        return image;
    }
    let srgb = ColorProfile::new_srgb();
    let Ok(transform) = source.create_transform_8bit(
        Layout::Rgba,
        &srgb,
        Layout::Rgba,
        TransformOptions::default(),
    ) else {
        return image;
    };
    // already sRGB: a 5x5x5 grid of colours comes back the same
    let levels = [0u8, 64, 128, 192, 255];
    let mut probe: Vec<u8> = Vec::with_capacity(levels.len().pow(3) * 4);
    for r in levels {
        for g in levels {
            for b in levels {
                probe.extend_from_slice(&[r, g, b, 255]);
            }
        }
    }
    let mut out = vec![0u8; probe.len()];
    if transform.transform(&probe, &mut out).is_err() {
        return image;
    }
    if probe.iter().zip(&out).all(|(a, b)| a.abs_diff(*b) <= 1) {
        return image;
    }
    let (width, height) = (image.width(), image.height());
    let source_pixels = image.into_rgba8().into_raw();
    let mut converted = vec![0u8; source_pixels.len()];
    let pixels = if transform.transform(&source_pixels, &mut converted).is_ok() {
        converted
    } else {
        source_pixels
    };
    DynamicImage::ImageRgba8(image::RgbaImage::from_raw(width, height, pixels).expect("same size"))
}

struct IcoEntry<'a> {
    dir: &'a [u8],
    data: &'a [u8],
    width: u32,
    bits: u16,
}

fn is_ico(bytes: &[u8]) -> bool {
    bytes.len() >= 6 && bytes[0..4] == [0, 0, 1, 0]
}

fn ico_entries(bytes: &[u8]) -> Vec<IcoEntry<'_>> {
    let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
    let mut entries = Vec::new();
    for i in 0..count {
        let at = 6 + i * 16;
        let Some(dir) = bytes.get(at..at + 16) else {
            break;
        };
        let size = u32::from_le_bytes([dir[8], dir[9], dir[10], dir[11]]) as usize;
        let offset = u32::from_le_bytes([dir[12], dir[13], dir[14], dir[15]]) as usize;
        let Some(data) = bytes.get(offset..offset.saturating_add(size)) else {
            continue;
        };
        entries.push(IcoEntry {
            dir,
            data,
            width: if dir[0] == 0 { 256 } else { u32::from(dir[0]) },
            bits: u16::from_le_bytes([dir[6], dir[7]]),
        });
    }
    entries
}

fn decode_ico(bytes: &[u8]) -> Option<DynamicImage> {
    if !is_ico(bytes) {
        return None;
    }
    let mut entries = ico_entries(bytes);
    entries.sort_by_key(|e| std::cmp::Reverse((e.width, e.bits)));
    entries.iter().find_map(decode_ico_entry)
}

fn decode_ico_entry(entry: &IcoEntry) -> Option<DynamicImage> {
    if entry.data.starts_with(&[0x89, b'P', b'N', b'G']) {
        return decode_srgb(ImageReader::with_format(
            std::io::Cursor::new(entry.data),
            image::ImageFormat::Png,
        ));
    }
    if let Some(image) = decode_dib_bgra(entry.data) {
        return Some(image);
    }
    let mut single = Vec::with_capacity(22 + entry.data.len());
    single.extend_from_slice(&[0, 0, 1, 0, 1, 0]);
    single.extend_from_slice(&entry.dir[0..12]);
    single.extend_from_slice(&22u32.to_le_bytes());
    single.extend_from_slice(entry.data);
    decode_srgb(ImageReader::with_format(
        std::io::Cursor::new(&single),
        image::ImageFormat::Ico,
    ))
}

fn decode_dib_bgra(data: &[u8]) -> Option<DynamicImage> {
    let word = |at: usize| {
        data.get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    if word(0)? != 40 || data.get(14..16)? != [32, 0] || word(16)? != 0 || word(32)? != 0 {
        return None;
    }
    let width = word(4)? as usize;
    let height = (word(8)? as i32).unsigned_abs() as usize / 2;
    if width == 0 || height == 0 || width > ICO_MAX_SIDE || height > ICO_MAX_SIDE {
        return None;
    }
    let pixels = data.get(40..40 + width * height * 4)?;
    let mask_stride = width.div_ceil(32) * 4;
    let mask = data.get(40 + width * height * 4..40 + width * height * 4 + mask_stride * height);
    let any_alpha = pixels.as_chunks::<4>().0.iter().any(|p| p[3] != 0);
    let mut out = image::RgbaImage::new(width as u32, height as u32);
    for y in 0..height {
        let row = height - 1 - y;
        for x in 0..width {
            let p = &pixels[(row * width + x) * 4..][..4];
            let alpha = if any_alpha {
                p[3]
            } else if mask.is_some_and(|m| m[row * mask_stride + x / 8] & (0x80 >> (x % 8)) != 0) {
                0
            } else {
                255
            };
            out.put_pixel(x as u32, y as u32, image::Rgba([p[2], p[1], p[0], alpha]));
        }
    }
    Some(DynamicImage::ImageRgba8(out))
}

fn transform(img: DynamicImage, op: Op) -> Pixels {
    let img = match op {
        Op::Full => img,
        Op::MaxWidth(width) if img.width() > width => {
            resize::resize(&img, width, u32::MAX, FilterType::Triangle)
        }
        Op::MaxWidth(_) => img,
        Op::Blur { shrink, sigma } => {
            let (w, h) = (img.width() / shrink, img.height() / shrink);
            resize::resize_exact(&img, w, h, FilterType::Triangle).blur(sigma)
        }
        Op::Grayscale => DynamicImage::ImageLuma8(img.to_luma8()),
        Op::Cover { width, height } => {
            // Keep the box aspect, at most the source resolution.
            let scale = (img.width() as f32 / width.max(1) as f32)
                .min(img.height() as f32 / height.max(1) as f32)
                .min(1.0);
            let w = ((width as f32 * scale).round() as u32).max(1);
            let h = ((height as f32 * scale).round() as u32).max(1);
            resize::resize_to_fill(&img, w, h, FilterType::Triangle)
        }
        Op::CoverBlur {
            width,
            height,
            sigma,
            pad,
            darken,
            background,
        } => cover_blur(&img, width, height, sigma, pad, darken, background),
    };
    Pixels::from_rgba(img.into_rgba8())
}

/// Blur an already-decoded RGBA frame (e.g. a window snapshot).
/// `shrink` halves/quarters it first; the blur radius is in shrunk pixels.
pub fn blur_rgba(
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    shrink: u32,
    sigma: f32,
) -> Option<Pixels> {
    let img = image::RgbaImage::from_raw(width, height, rgba)?;
    let small = resize::resize_rgba(
        &img,
        (width / shrink).max(1),
        (height / shrink).max(1),
        FilterType::Triangle,
    );
    let blurred = DynamicImage::ImageRgba8(small).blur(sigma).into_rgba8();
    Some(Pixels::from_rgba(blurred))
}

type Job = Box<dyn FnOnce() + Send>;

static DRAINED: std::sync::OnceLock<fn()> = std::sync::OnceLock::new();

pub fn when_drained(run: fn()) {
    let _ = DRAINED.set(run);
}

/// Gives freed heap memory back to the system (Linux with glibc, Windows).
///
/// glibc keeps what a thread frees in that thread's arena; the decode
/// workers allocate full-size frames (an animated banner's every frame, a
/// screenshot before its resize) that are freed right after, and the arenas
/// kept hundreds of MB the app no longer used (a game page held ~1.2 GB in
/// WSL, ~0.5 GB of it free). Called when a loader's queue drains, at most
/// every two seconds.
pub fn release_free_memory() {
    #[cfg(any(windows, all(target_os = "linux", target_env = "gnu")))]
    {
        use std::sync::atomic::{AtomicU64, Ordering};
        static LAST_MS: AtomicU64 = AtomicU64::new(0);
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        let now = START
            .get_or_init(std::time::Instant::now)
            .elapsed()
            .as_millis() as u64
            + 2_000;
        let last = LAST_MS.load(Ordering::Relaxed);
        if now.saturating_sub(last) < 2_000
            || LAST_MS
                .compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed)
                .is_err()
        {
            return;
        }
        // SAFETY: malloc_trim only releases free pages of glibc's arenas.
        #[cfg(all(target_os = "linux", target_env = "gnu"))]
        unsafe {
            libc::malloc_trim(0);
        }
        #[cfg(windows)]
        {
            use windows_sys::Win32::System::Memory::{HeapOptimizeResources, HeapSetInformation};
            use windows_sys::Win32::System::SystemServices::{
                HEAP_OPTIMIZE_RESOURCES_CURRENT_VERSION, HEAP_OPTIMIZE_RESOURCES_INFORMATION,
            };
            let info = HEAP_OPTIMIZE_RESOURCES_INFORMATION {
                Version: HEAP_OPTIMIZE_RESOURCES_CURRENT_VERSION,
                Flags: 0,
            };
            unsafe {
                HeapSetInformation(
                    std::ptr::null_mut(),
                    HeapOptimizeResources,
                    (&raw const info).cast(),
                    std::mem::size_of_val(&info),
                );
            }
        }
    }
}

/// A small fixed pool, so scrubbing through the gallery never spawns unbounded threads.
#[derive(Clone)]
pub struct Loader {
    tx: mpsc::Sender<Job>,
    /// Jobs that go before the queued ones (`run_first`): the next worker to
    /// take a job runs these first.
    urgent: Arc<Mutex<std::collections::VecDeque<Job>>>,
    /// Jobs sent and not finished; the worker that finishes the last one
    /// releases the freed memory.
    pending: Arc<std::sync::atomic::AtomicUsize>,
    http: reqwest::blocking::Client,
}

impl Loader {
    pub fn new(workers: usize) -> Self {
        let (tx, rx) = mpsc::channel::<Job>();
        let rx = Arc::new(Mutex::new(rx));
        let pending = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let urgent: Arc<Mutex<std::collections::VecDeque<Job>>> = Default::default();
        for i in 0..workers {
            let rx = Arc::clone(&rx);
            let pending = Arc::clone(&pending);
            let urgent = Arc::clone(&urgent);
            thread::Builder::new()
                .name(format!("image-decode-{i}"))
                .spawn(move || {
                    // Below the UI thread: a page opening with dozens of images
                    // to decode stays responsive (a low-end PC has 2 cores).
                    #[cfg(windows)]
                    // SAFETY: changes the priority of this thread only.
                    unsafe {
                        use windows_sys::Win32::System::Threading::{
                            GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
                        };
                        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
                    }
                    let finished = || {
                        let left = pending
                            .fetch_sub(1, std::sync::atomic::Ordering::AcqRel)
                            .saturating_sub(1);
                        if left == 0 {
                            release_free_memory();
                            if let Some(drained) = DRAINED.get() {
                                drained();
                            }
                        }
                    };
                    loop {
                        let job = { rx.lock().unwrap().recv() };
                        match job {
                            Ok(job) => {
                                // the jobs sent ahead of the queue first
                                loop {
                                    let first = urgent.lock().unwrap().pop_front();
                                    let Some(first) = first else { break };
                                    let running = budget::Running::start(true);
                                    first();
                                    drop(running);
                                    finished();
                                }
                                let running = budget::Running::start(false);
                                job();
                                drop(running);
                                finished();
                            }
                            Err(_) => break,
                        }
                    }
                })
                .expect("spawn image worker");
        }
        // A connection that stops answering is noticed (HTTP/2 pings) and
        // a host that doesn't answer is given up on quickly, instead of a
        // worker waiting out the whole timeout while the images queued
        // behind it wait too; `download` then tries again on a fresh
        // connection.
        let http = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .connect_timeout(std::time::Duration::from_secs(10))
            .http2_keep_alive_interval(std::time::Duration::from_secs(10))
            .http2_keep_alive_timeout(std::time::Duration::from_secs(10))
            .http2_keep_alive_while_idle(true)
            .build()
            .expect("HTTP client");
        Self {
            tx,
            urgent,
            pending,
            http,
        }
    }

    /// Run `work` on a worker and hand its result to `done` there; `done`
    /// sends it on to the UI thread.
    pub fn spawn(
        &self,
        work: impl FnOnce() -> Option<Pixels> + Send + 'static,
        done: impl FnOnce(Pixels) + Send + 'static,
    ) {
        self.pending
            .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        let _ = self.tx.send(Box::new(move || {
            if let Some(pixels) = work() {
                done(pixels);
            }
        }));
    }

    /// Run `job` on a worker with the shared HTTP client. The job hands its
    /// results back to the UI thread itself.
    pub fn run(&self, job: impl FnOnce(&reqwest::blocking::Client) + Send + 'static) {
        let http = self.http.clone();
        self.pending
            .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        let _ = self.tx.send(Box::new(move || job(&http)));
    }

    /// `run`, ahead of every job still queued: the next worker that is free
    /// takes it (what a page waits on, before the pictures it only shows).
    pub fn run_first(&self, job: impl FnOnce(&reqwest::blocking::Client) + Send + 'static) {
        let http = self.http.clone();
        // the job, and the empty one that wakes a waiting worker for it
        self.pending
            .fetch_add(2, std::sync::atomic::Ordering::AcqRel);
        self.urgent
            .lock()
            .unwrap()
            .push_back(Box::new(move || job(&http)));
        let _ = self.tx.send(Box::new(|| {}));
    }

    /// Fetch + decode `source` on a worker, then run `done` there.
    pub fn load(
        &self,
        source: impl Into<Source>,
        op: Op,
        done: impl FnOnce(Pixels) + Send + 'static,
    ) {
        let source = source.into();
        let http = self.http.clone();
        self.pending
            .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        let _ = self.tx.send(Box::new(move || {
            let pixels = match &source {
                Source::Path(path) => decode(path, op),
                Source::Url(_) => fetch(&http, &source).and_then(|bytes| decode_bytes(&bytes, op)),
            };
            match pixels {
                Some(pixels) => done(pixels),
                None => log::warn!(target: "renderer", "image: failed to load {source:?}"),
            }
        }));
    }
}
