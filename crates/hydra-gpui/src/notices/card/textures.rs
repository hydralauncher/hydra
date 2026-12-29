use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use gpui::{RenderImage, Window};
use image::{Rgba, RgbaImage};

use super::draw::blend_rgb as blend;
use crate::images::render_image;

const NOISE: &[u8] = include_bytes!("../../../assets/notices-art/noise.png");
const HYDRA_BODY: [&str; 5] = [
    "M18.8447 8.70593V5.79413L20.1382 5H22.9839L27.3817 5.79413L31.7796 5H34.6252L35.9187 5.79413V8.70593L38.7644 11.353L37.2122 15.0589L37.9883 20.8825L35.9187 23.0002L33.3317 23.7943L32.8144 26.1767L33.3317 28.8238L32.8144 30.9415L31.7796 33.0591L30.2274 33.8533H27.3817H24.536L22.9839 33.0591L21.9491 30.9415L21.4317 28.8238L21.9491 26.1767L21.4317 23.7943L18.8447 23.0002L16.7751 20.8825L17.5512 15.0589L15.999 11.353L18.8447 8.70593Z",
    "M15.5205 6.88232L16.2966 8.73528L17.5901 7.67645V4.76465L15.5205 6.88232Z",
    "M39.2861 6.88232L38.51 8.73528L37.2166 7.67645V4.76465L39.2861 6.88232Z",
    "M18.3667 2.11767L18.6254 4.23534L19.4015 3.70593H20.9537L20.4363 2.11767L17.0732 0L18.3667 2.11767Z",
    "M35.6997 2.11767L35.441 4.23534L34.6649 3.70593H33.1127L33.6301 2.11767L36.9932 0L35.6997 2.11767Z",
];
const HYDRA_HEADS: [&str; 6] = [
    "M14.0238 19.4005L15.5327 19.9071L15.6426 19.0593L15.8559 17.7049L14.6001 14.777L12.7548 11.5721L9.92812 9.44001L7.30879 9.23162L5.18676 10.9371L3.70221 14.4032L2.91861 17.1031L3.44468 19.9071L5.07308 20.8916L8.69292 20.6206L10.5154 18.6282L11.178 16.675L9.4957 18.5142L6.89555 18.8992L4.94841 17.0344L4.8525 14.0673L7.4047 12.1987L10.6327 13.2776L12.6182 16.3293L14.0238 19.4005Z",
    "M17.8501 29.1176L19.9196 28.3235L20.6957 25.6764L20.437 24.8823L18.1088 25.9411L14.487 24.3528L10.0891 23.0293L5.69128 23.5587L3.10431 25.6764L2.58691 29.1176L4.1391 33.6177L5.69128 36.7942L8.53695 38.9118L10.8652 38.3824L13.9696 34.9412V31.5L12.9348 29.1176V32.2941L10.8652 34.9412H7.50216L4.91519 32.2941L5.69128 28.3235L9.57174 26.4705L13.9696 27.5294L17.8501 29.1176Z",
    "M19.9494 36.4343L22.554 34.3372L21.9876 34.0884L20.9528 31.9707L19.9494 32.5001L17.5898 34.0884L15.3904 37.377L14.744 40.4414L15.2615 43.0885L17.0724 45.4709L20.9528 47.3238L23.6932 46.5297L25.435 44.7653L26.0028 42.9192L25.6093 39.0508L25.0919 37.7913L23.6932 37.0002L24.3158 39.105L24.3158 42.0296L22.3597 43.9181L19.9494 43.9181L18.0225 42.0296L17.4949 39.105L19.9494 36.4343Z",
    "M35.0955 36.4343L32.4909 34.3372L33.0573 34.0884L34.0921 31.9707L35.0955 32.5001L37.4552 34.0884L39.6545 37.377L40.3009 40.4414L39.7834 43.0885L37.9725 45.4709L34.0921 47.3238L31.3518 46.5297L29.6099 44.7653L29.0421 42.9192L29.4356 39.0508L29.953 37.7913L31.3518 37.0002L30.7291 39.105L30.7291 42.0296L32.6852 43.9181L35.0955 43.9181L37.0224 42.0296L37.55 39.105L35.0955 36.4343Z",
    "M36.9585 29.1176L34.889 28.3235L34.1129 25.6764L34.3716 24.8823L36.6998 25.9411L40.3216 24.3528L44.7195 23.0293L49.1173 23.5587L51.7043 25.6764L52.2217 29.1176L50.6695 33.6177L49.1173 36.7942L46.2716 38.9118L43.9434 38.3824L40.839 34.9412V31.5L41.8738 29.1176V32.2941L43.9434 34.9412H47.3064L49.8934 32.2941L49.1173 28.3235L45.2369 26.4705L40.839 27.5294L36.9585 29.1176Z",
    "M40.3873 19.4005L38.8784 19.9071L38.7685 19.0593L38.5553 17.7049L39.811 14.777L41.6564 11.5721L44.483 9.44001L47.1023 9.23162L49.2244 10.9371L50.7089 14.4032L51.4925 17.1031L50.9665 19.9071L49.3381 20.8916L45.7182 20.6206L43.8957 18.6282L43.2332 16.675L44.9154 18.5142L47.5156 18.8992L49.4627 17.0344L49.5586 14.0673L47.0064 12.1987L43.7784 13.2776L41.7929 16.3293L40.3873 19.4005Z",
];

thread_local! {
    static CACHE: RefCell<HashMap<String, Arc<RenderImage>>> = RefCell::new(HashMap::new());
}

pub fn release(window: &mut Window) {
    CACHE.with_borrow_mut(|cache| {
        for (_, image) in cache.drain() {
            let _ = window.drop_image(image);
        }
    });
}

fn cached(key: String, make: impl FnOnce() -> RgbaImage) -> Arc<RenderImage> {
    if let Some(image) = CACHE.with_borrow(|cache| cache.get(&key).cloned()) {
        return image;
    }
    let image = render_image(make());
    CACHE.with_borrow_mut(|cache| cache.insert(key, image.clone()));
    image
}

fn pixels(w: u32, h: u32, color: impl Fn(f32, f32) -> (u32, f32)) -> RgbaImage {
    RgbaImage::from_fn(w.max(1), h.max(1), |x, y| {
        let (rgb, alpha) = color(x as f32 + 0.5, y as f32 + 0.5);
        Rgba([
            (rgb >> 16) as u8,
            (rgb >> 8) as u8,
            rgb as u8,
            (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
        ])
    })
}

fn svg(svg: &str, w: u32, h: u32) -> RgbaImage {
    let mut out = RgbaImage::new(w.max(1), h.max(1));
    let options = resvg::usvg::Options::default();
    let Ok(tree) = resvg::usvg::Tree::from_data(svg.as_bytes(), &options) else {
        return out;
    };
    let Some(mut map) = resvg::tiny_skia::Pixmap::new(out.width(), out.height()) else {
        return out;
    };
    let size = tree.size();
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(
            out.width() as f32 / size.width(),
            out.height() as f32 / size.height(),
        ),
        &mut map.as_mut(),
    );
    for (p, source) in out.pixels_mut().zip(map.pixels()) {
        let c = source.demultiply();
        *p = Rgba([c.red(), c.green(), c.blue(), c.alpha()]);
    }
    out
}

pub fn glyph(path: &str, rgb: u32, px: u32) -> Arc<RenderImage> {
    cached(format!("glyph{rgb}-{px}-{path}"), || {
        svg(
            &format!(
                "<svg xmlns='http://www.w3.org/2000/svg' width='256' height='256' viewBox='0 0 256 256'><path fill='#{rgb:06x}' d='{path}'/></svg>"
            ),
            px,
            px,
        )
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Body,
    Head(usize),
    Whole,
}

pub fn mark(part: Part, fill: Option<u32>, width: u32) -> Arc<RenderImage> {
    let key = match part {
        Part::Body => 6,
        Part::Head(i) => i,
        Part::Whole => 7,
    };
    let height = (width as f32 * 49.0 / 55.0).round() as u32;
    cached(format!("mark{key}-{fill:?}-{width}"), || {
        let paths: Vec<&str> = match part {
            Part::Body => HYDRA_BODY.to_vec(),
            Part::Head(i) => vec![HYDRA_HEADS[i]],
            Part::Whole => HYDRA_BODY.iter().chain(&HYDRA_HEADS).copied().collect(),
        };
        let paint = fill
            .map(|rgb| format!("#{rgb:06x}"))
            .unwrap_or_else(|| "url(#classic)".into());
        let body: String = paths.iter().map(|d| format!("<path d='{d}'/>")).collect();
        svg(
            &format!(
                "<svg xmlns='http://www.w3.org/2000/svg' width='55' height='49' viewBox='0 0 55 49'><defs><linearGradient id='classic' x1='4' y1='2' x2='51' y2='47' gradientUnits='userSpaceOnUse'><stop offset='0' stop-color='#f8c802'/><stop offset='.25' stop-color='#fc5812'/><stop offset='.5' stop-color='#fb0026'/><stop offset='.75' stop-color='#e0218f'/><stop offset='1' stop-color='#9a35c8'/></linearGradient></defs><g fill='{paint}'>{body}</g></svg>"
            ),
            width,
            height,
        )
    })
}

fn inside(x: f32, y: f32, inset: f32, side: f32, radius: f32) -> f32 {
    let half = side / 2.0;
    let reach = half - inset - radius;
    let (dx, dy) = ((x - half).abs() - reach, (y - half).abs() - reach);
    let outside = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0);
    radius - outside
}

pub fn ring(side: f32, scale: f32, degrees: f32, stops: &[(u32, f32)]) -> Arc<RenderImage> {
    let pixels = (side * scale).round().max(1.0);
    let key = format!("ring{pixels}-{degrees}-{:?}", stops);
    let (sin, cos) = degrees.to_radians().sin_cos();
    cached(key, || {
        let unit = side / pixels;
        let length = side * (sin.abs() + cos.abs());
        self::pixels(pixels as u32, pixels as u32, |x, y| {
            let (x, y) = (x * unit, y * unit);
            let cover =
                |inset, radius| (inside(x, y, inset, side, radius) / unit + 0.5).clamp(0.0, 1.0);
            let along = ((x - side / 2.0) * sin - (y - side / 2.0) * cos) / length + 0.5;
            (
                blend(stops, along),
                cover(0.0, 8.0) * (1.0 - cover(3.0, 5.0)),
            )
        })
    })
}

pub fn corner(size: f32, scale: f32, stripes: &[(f32, f32, u32)]) -> Arc<RenderImage> {
    let pixels = (size * scale).round().max(1.0);
    cached(format!("corner{pixels}-{stripes:?}"), || {
        let unit = size / pixels;
        self::pixels(pixels as u32, pixels as u32, |x, y| {
            let (x, y) = (x * unit, y * unit);
            let diagonal = size - x + y;
            let edge = |distance: f32| {
                (distance / (unit * std::f32::consts::SQRT_2) + 0.5).clamp(0.0, 1.0)
            };
            let (dx, dy) = ((x - (size - 8.0)).max(0.0), (8.0 - y).max(0.0));
            let round = ((8.0 - dx.hypot(dy)) / unit + 0.5).clamp(0.0, 1.0);
            stripes
                .iter()
                .map(|&(from, to, color)| {
                    (
                        color,
                        edge(diagonal - from).min(edge(to - diagonal)) * round,
                    )
                })
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .unwrap_or((0, 0.0))
        })
    })
}

pub fn glow(rgb: u32) -> Arc<RenderImage> {
    cached(format!("glow{rgb}"), || {
        pixels(260, 260, |x, y| {
            let r = (x - 130.0).hypot(y - 130.0);
            let edge = (130.0 - r).clamp(0.0, 1.0);
            (rgb, (1.0 - r / (0.62 * 183.85)).max(0.0) * edge)
        })
    })
}

pub fn vignette() -> Arc<RenderImage> {
    cached("vignette".into(), || {
        pixels(128, 128, |x, y| {
            let r = (x - 64.0).hypot(y - 64.0) / 90.5;
            (0, ((r - 0.58) / 0.42).clamp(0.0, 1.0) * 0.42)
        })
    })
}

pub fn screen_vignette() -> Arc<RenderImage> {
    cached("screen-vignette".into(), || {
        pixels(256, 144, |x, y| {
            let r = ((x - 128.0) / 128.0).hypot((y - 72.0) / 72.0) / std::f32::consts::SQRT_2;
            (0, ((r - 0.55) / 0.45).clamp(0.0, 1.0) * 0.55)
        })
    })
}

pub fn well() -> Arc<RenderImage> {
    cached("well".into(), || {
        pixels(164, 164, |x, y| {
            let k = ((x - 82.0).hypot(y - 62.3) / 130.5).min(1.0);
            let mix = |a: u32, b: u32| (a as f32 + (b as f32 - a as f32) * k).round() as u32;
            let rgb = (mix(0x11, 0x06) << 16) | (mix(0x7a, 0x2a) << 8) | mix(0x7a, 0x2c);
            (rgb, 1.0)
        })
    })
}

pub fn dot() -> Arc<RenderImage> {
    cached("dot".into(), || {
        pixels(48, 48, |x, y| {
            let r = (x - 24.0).hypot(y - 24.0) / 33.94;
            if r <= 0.28 {
                let k = r / 0.28;
                let rgb = if k < 0.5 { 0xffffff } else { 0xe9f1ff };
                (rgb, 1.0 - 0.2 * k)
            } else {
                (0xd6e8ff, 0.8 * (1.0 - (r - 0.28) / 0.4).max(0.0))
            }
        })
    })
}

pub fn dither(rgb: u32, pattern: usize, height: u32) -> Arc<RenderImage> {
    cached(format!("dither{rgb}-{pattern}-{height}"), || {
        pixels(96, height * 2, move |x, y| {
            let (col, row) = ((x % 12.0) < 6.0, (y % 12.0) < 6.0);
            let on = match pattern {
                0 => !(col && row),
                1 => col != row,
                _ => !col && row,
            };
            (rgb, if on { 1.0 } else { 0.0 })
        })
    })
}

pub fn shine(height: u32) -> Arc<RenderImage> {
    cached(format!("shine{height}"), || {
        let slope = (22.0_f32).to_radians().tan();
        let width = 70.0 + 160.0 * slope;
        pixels(width.ceil() as u32, height, move |x, y| {
            let local = x - width / 2.0 + (y - 20.0 - 40.0) * slope + 35.0;
            let k = 1.0 - (local / 35.0 - 1.0).abs();
            (0xffffff, k.clamp(0.0, 1.0) * 0.34)
        })
    })
}

pub fn noise() -> Arc<RenderImage> {
    cached("noise".into(), || {
        let Ok(strip) = image::load_from_memory(NOISE) else {
            return RgbaImage::new(1, 1);
        };
        image::imageops::resize(
            &strip.into_rgba8(),
            1_920,
            480,
            image::imageops::FilterType::Nearest,
        )
    })
}

fn bytes_of(source: &RenderImage) -> Option<RgbaImage> {
    let size = source.size(0);
    let bytes = source.as_bytes(0)?;
    RgbaImage::from_raw(size.width.0 as u32, size.height.0 as u32, bytes.to_vec())
}

fn square_cover(source: &RenderImage, w: u32, h: u32, zoom: f32) -> Option<RgbaImage> {
    let original = bytes_of(source)?;
    let (iw, ih) = (original.width() as f32, original.height() as f32);
    let k = (w as f32 / iw).max(h as f32 / ih) * zoom;
    let (cw, ch) = (
        (w as f32 / k).min(iw).max(1.0),
        (h as f32 / k).min(ih).max(1.0),
    );
    let cropped = image::imageops::crop_imm(
        &original,
        ((iw - cw) / 2.0) as u32,
        ((ih - ch) / 2.0) as u32,
        cw as u32,
        ch as u32,
    )
    .to_image();
    Some(image::imageops::resize(
        &cropped,
        w,
        h,
        image::imageops::FilterType::Triangle,
    ))
}

fn processed(key: String, make: impl FnOnce() -> Option<RgbaImage>) -> Option<Arc<RenderImage>> {
    if let Some(image) = CACHE.with_borrow(|cache| cache.get(&key).cloned()) {
        return Some(image);
    }
    let image = Arc::new(RenderImage::new(vec![image::Frame::new(make()?)]));
    CACHE.with_borrow_mut(|cache| cache.insert(key, image.clone()));
    Some(image)
}

pub fn fitted(source: &Arc<RenderImage>, width: f32, height: f32) -> Arc<RenderImage> {
    let size = source.size(0);
    let (width, height) = (
        width.round().max(1.0) as u32,
        height.round().max(1.0) as u32,
    );
    if width >= size.width.0 as u32 || height >= size.height.0 as u32 {
        return source.clone();
    }
    processed(format!("fitted{:?}-{width}-{height}", source.id), || {
        Some(image::imageops::resize(
            &bytes_of(source)?,
            width,
            height,
            image::imageops::FilterType::CatmullRom,
        ))
    })
    .unwrap_or_else(|| source.clone())
}

fn channels(source: &RgbaImage, shift: u32, margin: u32) -> RgbaImage {
    let (w, h) = source.dimensions();
    let shift = i64::from(shift);
    let sample = |x: i64, y: u32| {
        if x < 0 || x >= i64::from(w) {
            [0; 4]
        } else {
            source.get_pixel(x as u32, y).0
        }
    };
    RgbaImage::from_fn(w + 2 * margin, h, |x, y| {
        let x = i64::from(x) - i64::from(margin);
        let (red, cyan) = (sample(x + shift, y), sample(x - shift, y));
        let alpha = red[3].max(cyan[3]);
        let level = |value: u8, own: u8| {
            (u32::from(value) * u32::from(own) / u32::from(alpha.max(1))) as u8
        };
        Rgba([
            level(cyan[0], cyan[3]),
            level(cyan[1], cyan[3]),
            level(red[2], red[3]),
            alpha,
        ])
    })
}

pub struct Cut {
    pub left: i32,
    pub top: i32,
    pub image: (u32, u32),
    pub shown: (u32, u32),
    pub radii: [u32; 4],
}

pub fn split(source: &Arc<RenderImage>, cut: &Cut, shift: u32) -> Option<Arc<RenderImage>> {
    let Cut {
        left,
        top,
        image,
        shown,
        radii,
    } = *cut;
    let key = format!(
        "split{:?}-{left}-{top}-{image:?}-{shown:?}-{radii:?}-{shift}",
        source.id
    );
    processed(key, || {
        let whole = fitted(source, image.0 as f32, image.1 as f32);
        let mut whole = bytes_of(&whole)?;
        if whole.dimensions() != image {
            whole = image::imageops::resize(
                &whole,
                image.0,
                image.1,
                image::imageops::FilterType::Triangle,
            );
        }
        let (w, h) = (shown.0 as f32, shown.1 as f32);
        let out = RgbaImage::from_fn(shown.0, shown.1, |x, y| {
            let (sx, sy) = (x as i32 + left, y as i32 + top);
            if sx < 0 || sy < 0 || sx >= image.0 as i32 || sy >= image.1 as i32 {
                return Rgba([0; 4]);
            }
            let mut pixel = *whole.get_pixel(sx as u32, sy as u32);
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let corner = match (px < w / 2.0, py < h / 2.0) {
                (true, true) => radii[0],
                (false, true) => radii[1],
                (false, false) => radii[2],
                (true, false) => radii[3],
            } as f32;
            let (dx, dy) = (
                (corner - px.min(w - px)).max(0.0),
                (corner - py.min(h - py)).max(0.0),
            );
            if dx > 0.0 && dy > 0.0 {
                let cover = (corner - dx.hypot(dy) + 0.5).clamp(0.0, 1.0);
                pixel.0[3] = (f32::from(pixel.0[3]) * cover).round() as u8;
            }
            pixel
        });
        Some(channels(&out, shift, shift))
    })
}

pub fn split_noise(shift: u32) -> Arc<RenderImage> {
    let plain = noise();
    if shift == 0 {
        return plain;
    }
    processed(format!("noise-{shift}"), || {
        Some(channels(&bytes_of(&plain)?, shift, 0))
    })
    .unwrap_or(plain)
}

pub fn revealing(source: &RenderImage, reveal: f32) -> Option<Arc<RenderImage>> {
    let step = (reveal * 16.0).round();
    processed(format!("hidden{:?}-{step}", source.id), || {
        let reveal = step / 16.0;
        let mut out = square_cover(source, 96, 96, 1.0)?;
        let sigma = 12.0 * (1.0 - reveal) * 96.0 / 66.0;
        if sigma > 0.3 {
            out = image::imageops::blur(&out, sigma);
        }
        let bright = 0.35 + 0.65 * reveal;
        for p in out.pixels_mut() {
            for c in &mut p.0[..3] {
                *c = (*c as f32 * bright).round() as u8;
            }
        }
        Some(out)
    })
}

pub fn ghost(source: &RenderImage) -> Option<Arc<RenderImage>> {
    processed(format!("ghost{:?}", source.id), || {
        let mut out = square_cover(source, 112, 112, 1.0)?;
        for p in out.pixels_mut() {
            let [b, g, r, a] = p.0;
            let luma = 0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32;
            let v = (luma * 0.38).round() as u8;
            p.0 = [v, v, v, a];
        }
        Some(out)
    })
}

pub fn iris(
    source: &RenderImage,
    w: f32,
    h: f32,
    zoom: f32,
    hexagon: [(f32, f32); 6],
    step: u32,
) -> Option<Arc<RenderImage>> {
    processed(format!("iris{:?}-{w}-{h}-{step}", source.id), || {
        let (pw, ph) = ((w * 2.0) as u32, (h * 2.0) as u32);
        let mut out = square_cover(source, pw, ph, zoom)?;
        let inside = |x: f32, y: f32| {
            (0..6).all(|i| {
                let (a, b) = (hexagon[i], hexagon[(i + 1) % 6]);
                (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0) >= 0.0
            })
        };
        for (x, y, p) in out.enumerate_pixels_mut() {
            let covered = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)]
                .iter()
                .filter(|(dx, dy)| inside((x as f32 + dx) / pw as f32, (y as f32 + dy) / ph as f32))
                .count();
            p.0[3] = (p.0[3] as usize * covered / 4) as u8;
        }
        Some(out)
    })
}
