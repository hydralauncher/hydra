//! The pure part of animated images (GIF, animated WebP, APNG): reading an
//! animation's frames from its file and scaling them, without GPUI. Its own
//! crate so dev builds optimize it too (root Cargo.toml): the image crate's
//! decoders are generic over the reader, so they compile in the crate that
//! uses them, and in the app's unoptimized crate a 1600x400 WebP frame took
//! three times as long. `crates/hydra-gpui/src/anim_image.rs` plays them.

pub mod grain;
pub mod mipmap;
pub mod resize;
pub mod webp;

use std::io::{BufRead, Cursor, Read, Seek};
use std::sync::Arc;
use std::time::Duration;

use image::imageops::FilterType;
use image::{AnimationDecoder, DynamicImage, Frames, ImageDecoder, RgbaImage};

pub trait Reading: BufRead + Seek {}

impl<T: BufRead + Seek> Reading for T {}

type Source = Box<dyn Reading>;

#[derive(Clone, Copy, PartialEq)]
enum Format {
    Gif,
    Png,
    WebP,
}

impl Format {
    fn of(source: &mut Source) -> Option<Self> {
        let mut start = Vec::new();
        source.by_ref().take(12).read_to_end(&mut start).ok()?;
        source.rewind().ok()?;
        if start.starts_with(b"GIF8") {
            Some(Format::Gif)
        } else if start.starts_with(b"\x89PNG") {
            Some(Format::Png)
        } else if start.starts_with(b"RIFF") && start.ends_with(b"WEBP") {
            Some(Format::WebP)
        } else {
            None
        }
    }
}

/// A GIF (its frames tell), an animated WebP or an APNG (their headers
/// tell): the formats Chromium animates in an <img>. Cheap, so stills don't
/// queue behind the decoder threads.
pub fn maybe_animated(bytes: &[u8]) -> bool {
    if bytes.starts_with(b"GIF8") {
        true
    } else if bytes.starts_with(b"\x89PNG") {
        image::codecs::png::PngDecoder::new(Cursor::new(bytes))
            .and_then(|d| d.is_apng())
            .unwrap_or(false)
    } else if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        image::codecs::webp::WebPDecoder::new(Cursor::new(bytes))
            .map(|d| d.has_animation())
            .unwrap_or(false)
    } else {
        false
    }
}

pub fn animated_size(source: impl Reading + 'static) -> Option<(u32, u32)> {
    let mut source: Source = Box::new(source);
    match Format::of(&mut source)? {
        Format::Gif => Some(
            image::codecs::gif::GifDecoder::new(source)
                .ok()?
                .dimensions(),
        ),
        Format::Png => {
            let decoder = image::codecs::png::PngDecoder::new(source).ok()?;
            decoder.is_apng().ok()?.then(|| decoder.dimensions())
        }
        Format::WebP => {
            let decoder = image::codecs::webp::WebPDecoder::new(source).ok()?;
            decoder.has_animation().then(|| decoder.dimensions())
        }
    }
}

/// The file's frames from the start; None for a still WebP / PNG.
pub fn open_frames(bytes: &Arc<[u8]>) -> Option<Frames<'static>> {
    open_frames_from(Cursor::new(bytes.clone()))
}

pub fn open_frames_from(source: impl Reading + 'static) -> Option<Frames<'static>> {
    let mut source: Source = Box::new(source);
    match Format::of(&mut source)? {
        Format::Gif => Some(
            image::codecs::gif::GifDecoder::new(source)
                .ok()?
                .into_frames(),
        ),
        Format::Png => {
            let decoder = image::codecs::png::PngDecoder::new(source).ok()?;
            if !decoder.is_apng().ok()? {
                return None;
            }
            Some(decoder.apng().ok()?.into_frames())
        }
        Format::WebP => {
            let decoder = image::codecs::webp::WebPDecoder::new(&mut source).ok()?;
            if !decoder.has_animation() {
                return None;
            }
            let frames = webp::WebPFrames::open(source)?;
            Some(Frames::new(Box::new(frames)))
        }
    }
}

// ---- scaling frames -------------------------------------------------------
//
// Through `DynamicImage`'s methods, which the image crate instantiates (and
// optimizes, even in a debug build of the app); `imageops`' generic
// functions would be compiled here.

/// `frame` at `w` x `h` with the Triangle filter. A shrink past a quarter
/// first averages down to twice the size (each source pixel read once, like
/// a mipmap level), so the filter only does the last halving: a fraction of
/// a full filtered resize's cost, which runs on every frame of a streaming
/// animation.
pub fn scale(frame: RgbaImage, w: u32, h: u32) -> RgbaImage {
    let (w, h) = (w.max(1), h.max(1));
    scale_region(frame, (w, h), (0, 0, w, h))
}

fn scale_region(frame: RgbaImage, (w, h): (u32, u32), crop: (u32, u32, u32, u32)) -> RgbaImage {
    let (sw, sh) = frame.dimensions();
    if (sw, sh) == (w, h) && crop == (0, 0, w, h) {
        return frame;
    }
    let frame = if sw >= 4 * w && sh >= 4 * h {
        match resize::thumbnail(&frame, 2 * w, 2 * h) {
            Some(half) => half,
            None => DynamicImage::ImageRgba8(frame)
                .thumbnail_exact(2 * w, 2 * h)
                .into_rgba8(),
        }
    } else {
        frame
    };
    let frame = DynamicImage::ImageRgba8(frame);
    resize::region(&frame, (w, h), crop, FilterType::Triangle).into_rgba8()
}

/// object-fit: cover into `w` x `h` (centered, as `resize_to_fill`).
pub fn fill(frame: RgbaImage, w: u32, h: u32) -> RgbaImage {
    let (w, h) = (w.max(1), h.max(1));
    let (sw, sh) = (frame.width().max(1) as f64, frame.height().max(1) as f64);
    let k = (w as f64 / sw).max(h as f64 / sh);
    let (tw, th) = (
        ((sw * k).round() as u32).max(w),
        ((sh * k).round() as u32).max(h),
    );
    let crop = ((tw - w) / 2, (th - h) / 2, w, h);
    scale_region(frame, (tw, th), crop)
}

/// At most `max_w` wide, the aspect kept.
pub fn fit_width(frame: RgbaImage, max_w: u32) -> RgbaImage {
    if frame.width() <= max_w.max(1) {
        return frame;
    }
    let h = (frame.height() as f64 * max_w as f64 / frame.width() as f64).round() as u32;
    scale(frame, max_w, h)
}

/// At most `w` x `h`, the aspect kept (object-fit: contain, never grown).
pub fn fit_inside(frame: RgbaImage, w: u32, h: u32) -> RgbaImage {
    let (sw, sh) = (frame.width().max(1) as f64, frame.height().max(1) as f64);
    let k = (w as f64 / sw).min(h as f64 / sh);
    if k >= 1.0 {
        return frame;
    }
    let (tw, th) = ((sw * k).round() as u32, (sh * k).round() as u32);
    scale(frame, tw, th)
}

/// Chromium's frame duration: 10 ms or less plays as 100 ms
/// (SkiaImageDecoderBase::FrameDurationAtIndex, after Firefox).
pub fn chromium_delay(delay: image::Delay) -> Duration {
    let (num, den) = delay.numer_denom_ms();
    let ms = f64::from(num) / f64::from(den.max(1));
    if ms <= 10.0 {
        Duration::from_millis(100)
    } else {
        Duration::from_secs_f64(ms / 1000.0)
    }
}

/// RGBA to the BGRA `RenderImage` holds.
pub fn to_bgra(frame: &mut RgbaImage) {
    for px in frame.pixels_mut() {
        px.0.swap(0, 2);
    }
}

pub fn unpremultiply_rgba8(source: &[[u8; 4]], target: &mut [[u8; 4]], bgra: bool) {
    if bgra {
        convert_pixels::<2, 0>(source, target);
    } else {
        convert_pixels::<0, 2>(source, target);
    }
}

fn convert_pixels<const RED: usize, const BLUE: usize>(source: &[[u8; 4]], target: &mut [[u8; 4]]) {
    static STRAIGHT: [[u8; 256]; 256] = straight_channels();
    for (pixel, out) in source.iter().zip(target) {
        let alpha = pixel[3];
        *out = match alpha {
            0 => [0; 4],
            255 => [pixel[RED], pixel[1], pixel[BLUE], alpha],
            _ => {
                let channel = &STRAIGHT[alpha as usize];
                [
                    channel[pixel[RED] as usize],
                    channel[pixel[1] as usize],
                    channel[pixel[BLUE] as usize],
                    alpha,
                ]
            }
        };
    }
}

const CHANNEL_LEVELS: usize = 256;
const CHANNEL_MAX: usize = CHANNEL_LEVELS - 1;

const fn straight_channels() -> [[u8; CHANNEL_LEVELS]; CHANNEL_LEVELS] {
    let mut table = [[0; CHANNEL_LEVELS]; CHANNEL_LEVELS];
    let mut alpha = 1;
    while alpha < CHANNEL_LEVELS {
        let mut value = 0;
        while value < CHANNEL_LEVELS {
            let straight = (value * CHANNEL_MAX + alpha / 2) / alpha;
            table[alpha][value] = if straight > CHANNEL_MAX {
                CHANNEL_MAX as u8
            } else {
                straight as u8
            };
            value += 1;
        }
        alpha += 1;
    }
    table
}
