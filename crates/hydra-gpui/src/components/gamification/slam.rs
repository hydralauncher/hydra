//! The "Slam" level-up number (the designer's prototype v2): an extruded
//! number whose body fans out toward a vanishing point below it, grows,
//! holds and slams into place (~2.5s), drawn in three parts: the glow
//! behind it (four radial layers, returned for the GPU to draw), the body
//! (up to 110 copies of the text in the LUT's colors into a buffer at one
//! pixel per 2 CSS px, an ordered per-channel dither, then upscaled without
//! smoothing) and the face (a vertical gradient, then the ramp's film once
//! ignited), rendered with tiny-skia into one texture at device pixels.

use std::sync::OnceLock;

use hydra_core::gamification::{BAYER_4X4, STOPS, mix};
use resvg::tiny_skia::{
    self as sk, FillRule, GradientStop, LinearGradient, Paint, PathBuilder, Pixmap, SpreadMode,
    Stroke, Transform,
};

const W: [f32; 61] = [
    506., 552., 600., 617., 625., 631., 635., 636., 634., 631., 625., 617., 593., 412., 302., 309.,
    335., 403., 612., 726., 792., 835., 864., 885., 901., 913., 922., 930., 937., 942., 946., 950.,
    952., 952., 949., 937., 919., 904., 870., 476., 519., 545., 582., 611., 621., 628., 632., 635.,
    635., 635., 637., 637., 637., 637., 637., 637., 637., 637., 637., 637., 637.,
];
const CY: [f32; 61] = [
    500., 495., 489.5, 487.5, 486.5, 486., 485.5, 485.5, 485.5, 486., 486.5, 487.5, 492., 515.,
    532., 529.5, 527., 507.5, 425., 393.5, 378., 367.5, 360., 353., 345., 338., 332., 328., 324.,
    321., 318., 316.5, 315.5, 315.5, 316., 320., 325.5, 329., 341., 545., 540., 513., 499., 491.,
    487., 485.5, 485.5, 486., 486., 486., 485.5, 485.5, 485.5, 485.5, 485.5, 485.5, 485.5, 485.5,
    485.5, 485.5, 485.5,
];
const D: [f32; 61] = [
    0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 17., 29., 63., 160., 215., 246.,
    267., 281., 290., 298., 304., 309., 312., 315., 318., 320., 321., 322., 322., 321., 314., 305.,
    291., 259., 47., 44., 50., 56., 60., 63., 65., 66., 66., 66., 66., 67., 67., 67., 67., 67.,
    67., 67., 67., 67., 67., 67.,
];
const OFF: [f32; 46] = [
    0.784, 0.884, 0.055, 1.031, 0.952, 0.774, 0.65, 0.518, 0.397, 0.312, 0.246, 0.173, 0.133,
    0.001, -0.018, -0.001, -0.024, 0.104, 0.104, 0.104, 0.003, -0.003, 0.163, 0.177, 0.15, 0.12,
    0.1, 0.08, 0.08, 0.08, 0.08, 0.08, 0.08, 0.08, 0.08, 0.08, 0.08, 0.08, 0.08, 0.08, 0.08, 0.08,
    0.08, 0.08, 0.08, 0.08,
];
const SPAN: [f32; 46] = [
    -0.025, 0.097, 0.635, -0.539, -0.156, 0.117, 0.282, 0.446, 0.578, 0.654, 0.716, 0.791, 0.806,
    0.934, 0.959, 0.925, 0.965, 0.799, 0.799, 0.804, 0.923, 0.952, 0.768, 0.598, 0.1, 0.06, 0.04,
    0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0., 0.,
];
const TIPP: [f32; 46] = [
    0.756, 0.977, 0.673, 0.37, 0.7, 0.773, 0.845, 0.878, 0.908, 0.932, 0.95, 0.977, 1.0, 0.977,
    0.977, 0.977, 0.977, 0.977, 0.977, 0.977, 0.967, 0.967, 0.977, 0.87, 0.4, 0.252, 0.252, 0.254,
    0.252, 0.252, 0.252, 0.254, 0.252, 0.252, 0.252, 0.252, 0.252, 0.252, 0.252, 0.252, 0.252,
    0.252, 0.252, 0.252, 0.252, 0.252,
];
const IGNITE: f32 = 15.0;
const REST_FROM: f32 = 42.0;
const REST_FULL: f32 = 52.0;
const REST: [f32; 3] = [0.06, 0.42, 0.62];
const VP: f32 = 2.17;
const OUTLINE: f32 = 0.084;
const CUT: f32 = 38.0;
const BRIDGE: f32 = 5.0;
pub const END: f32 = 58.0;

pub const SLAM_SCALE: f32 = 0.8;
/// The number is set in Noto Sans at 122px.
const FONT_SIZE: f32 = 122.0;
const ZOOM: f32 = 2.3;
const QUANT_LEVELS: f32 = 6.0;
/// Rate at which the animation walks the keyframe tables above.
pub const KEYFRAMES_PER_SECOND: f32 = 25.0;
/// Time constants of the hover glow easing in and out.
pub const HOVER_IN_SECONDS: f32 = 0.24;
pub const HOVER_OUT_SECONDS: f32 = 0.48;
/// Caps the step after a stalled frame so the hover easing does not jump.
pub const MAX_FRAME_DELTA_SECONDS: f32 = 0.1;

/// The glow layers: (radius multiplier, alpha multiplier, LUT position).
pub const GLOW_LAYERS: [(f32, f32, f32); 4] = [
    (2.6, 0.3, 0.62),
    (1.5, 0.42, 0.8),
    (0.85, 0.62, 0.9),
    (0.42, 0.8, 0.97),
];

type Rgb = [f32; 3];

fn hex_rgb(hex: u32) -> Rgb {
    [
        ((hex >> 16) & 0xff) as f32,
        ((hex >> 8) & 0xff) as f32,
        (hex & 0xff) as f32,
    ]
}

/// The night-to-ramp-to-white palette, smoothed twice.
fn lut() -> &'static [[u8; 3]; 256] {
    static LUT: OnceLock<[[u8; 3]; 256]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut hexes: Vec<u32> = vec![0x06081a, 0x0c1236, 0x151a52, 0x22237a];
        hexes.extend(STOPS[1..].iter().map(|&c| mix(c, 0x000000, 0.1)));
        hexes.push(0xeafcff);
        let last = (hexes.len() - 1) as f32;
        let stops: Vec<(f32, Rgb)> = hexes
            .iter()
            .enumerate()
            .map(|(i, &c)| ((i as f32 / last).powf(0.55), hex_rgb(c)))
            .collect();
        let mut raw: Vec<Rgb> = (0..256)
            .map(|i| {
                let u = i as f32 / 255.0;
                let k = (0..stops.len() - 1)
                    .find(|&j| u <= stops[j + 1].0)
                    .unwrap_or(stops.len() - 2);
                let (p0, c0) = stops[k];
                let (p1, c1) = stops[k + 1];
                let t = if p1 > p0 { (u - p0) / (p1 - p0) } else { 0.0 };
                let eased = t * t * (3.0 - 2.0 * t);
                [0, 1, 2].map(|q| c0[q] + (c1[q] - c0[q]) * eased)
            })
            .collect();
        for _ in 0..2 {
            raw = (0..256)
                .map(|i: i32| {
                    let mut sum = [0.0f32; 3];
                    for offset in -7..=7 {
                        let c = raw[(i + offset).clamp(0, 255) as usize];
                        for q in 0..3 {
                            sum[q] += c[q];
                        }
                    }
                    sum.map(|v| (v / 15.0).round())
                })
                .collect();
        }
        let mut out = [[0u8; 3]; 256];
        for (i, c) in raw.iter().enumerate() {
            out[i] = c.map(|v| v.clamp(0.0, 255.0) as u8);
        }
        out
    })
}

/// The LUT's color at `u` (rounded, clamped).
pub fn ramp(u: f32) -> [u8; 3] {
    lut()[(u * 255.0).round().clamp(0.0, 255.0) as usize]
}

/// The dither's quantization table: 16 Bayer levels x 256 values.
fn quant() -> &'static [u8; 16 * 256] {
    static QUANT: OnceLock<[u8; 16 * 256]> = OnceLock::new();
    QUANT.get_or_init(|| {
        let mut table = [0u8; 16 * 256];
        for k in 0..16 {
            for v in 0..256 {
                let q = (((v as f32 / 255.0).sqrt() * QUANT_LEVELS + (k as f32 + 0.5) / 16.0)
                    .floor()
                    / QUANT_LEVELS)
                    .min(1.0);
                table[k * 256 + v] = (q * q * 255.0).round() as u8;
            }
        }
        table
    })
}

fn smooth(v: f32) -> f32 {
    v * v * (3.0 - 2.0 * v)
}

fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

fn at(table: &[f32], u: f32) -> f32 {
    let last = (table.len() - 1) as f32;
    if u <= 0.0 {
        return table[0];
    }
    if u >= last {
        return table[table.len() - 1];
    }
    let i = u.floor();
    if i == CUT {
        return table[i as usize];
    }
    let i = i as usize;
    table[i] + (table[i + 1] - table[i]) * (u - i as f32)
}

/// The keyframe position after `seconds` (the cut bridged with an ease).
pub fn bridged(seconds: f32) -> f32 {
    let u = seconds * KEYFRAMES_PER_SECOND;
    let u = if u < CUT {
        u
    } else if u < CUT + 1.0 + BRIDGE {
        CUT + (1.0 - (1.0 - (u - CUT) / (1.0 + BRIDGE)).powi(3))
    } else {
        u - BRIDGE
    };
    u.min(END)
}

fn windowed(table: &[f32], u: f32) -> f32 {
    let (mut sum, mut weight) = (0.0, 0.0);
    for i in -5..=5 {
        let w = 1.0 - (i as f32).abs() / 6.0;
        sum += at(table, (u - IGNITE + (i as f32 / 5.0) * 2.2).max(0.0)) * w;
        weight += w;
    }
    sum / weight
}

/// The text's glyph outlines at 122px, baseline at y = 122, and its width.
struct Glyphs {
    path: sk::Path,
    width: f32,
}

struct Outline<'a> {
    builder: &'a mut PathBuilder,
    x: f32,
    k: f32,
}

impl ttf_parser::OutlineBuilder for Outline<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.builder
            .move_to(self.x + x * self.k, FONT_SIZE - y * self.k);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.builder
            .line_to(self.x + x * self.k, FONT_SIZE - y * self.k);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.builder.quad_to(
            self.x + x1 * self.k,
            FONT_SIZE - y1 * self.k,
            self.x + x * self.k,
            FONT_SIZE - y * self.k,
        );
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.builder.cubic_to(
            self.x + x1 * self.k,
            FONT_SIZE - y1 * self.k,
            self.x + x2 * self.k,
            FONT_SIZE - y2 * self.k,
            self.x + x * self.k,
            FONT_SIZE - y * self.k,
        );
    }
    fn close(&mut self) {
        self.builder.close();
    }
}

fn glyphs(text: &str) -> Option<Glyphs> {
    let face = ttf_parser::Face::parse(crate::assets::FONTS[2], 0).ok()?;
    let k = FONT_SIZE / face.units_per_em() as f32;
    let mut builder = PathBuilder::new();
    let mut x = 0.0;
    for c in text.chars() {
        let Some(id) = face.glyph_index(c) else {
            continue;
        };
        face.outline_glyph(
            id,
            &mut Outline {
                builder: &mut builder,
                x,
                k,
            },
        );
        x += face.glyph_hor_advance(id).unwrap_or(0) as f32 * k;
    }
    Some(Glyphs {
        path: builder.finish()?,
        width: x,
    })
}

/// One glow layer, in CSS px over the overlay: its center, radius, alpha
/// and the index into GLOW_LAYERS (its color).
#[derive(Clone, Copy, Debug)]
pub struct Glow {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub alpha: f32,
    pub layer: usize,
}

/// One drawn frame: the glow layers and the body + face texture (straight
/// RGBA, device pixels) with its place in CSS px.
pub struct Frame {
    pub glows: Vec<Glow>,
    pub image: Option<image::RgbaImage>,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub struct Slam {
    glyphs: Option<Glyphs>,
}

impl Slam {
    pub fn new(text: &str) -> Self {
        Slam {
            glyphs: glyphs(text),
        }
    }

    /// The frame at keyframe `u` for a `width` x `height` overlay (CSS px),
    /// `offset_y` from [`layout`] and the hover glow.
    pub fn draw(
        &self,
        u: f32,
        hover: f32,
        width: f32,
        height: f32,
        offset_y: f32,
        scale_factor: f32,
    ) -> Frame {
        let empty = Frame {
            glows: Vec::new(),
            image: None,
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
        };
        let Some(glyphs) = self.glyphs.as_ref() else {
            return empty;
        };
        let text_width = glyphs.width;
        let w = at(&W, u);
        let center_y = at(&CY, u);
        let depth = at(&D, u);
        let mut off = windowed(&OFF, u);
        let mut span = windowed(&SPAN, u);
        let mut tipp = windowed(&TIPP, u);
        let ignited = u >= IGNITE;
        if u > REST_FROM {
            let k = smooth(clamp01((u - REST_FROM) / (REST_FULL - REST_FROM)));
            off += (REST[0] - off) * k;
            span += (REST[1] - span) * k;
            tipp += (REST[2] - tipp) * k;
        }
        off += 0.075 * hover;
        span += 0.06 * hover * if span == 0.0 { 1.0 } else { span.signum() };
        tipp += 0.075 * hover;

        // the design space (1500 x 1000) over the overlay
        let scale = (width / 1500.0).min(height / 1000.0) * SLAM_SCALE;
        let tx = width / 2.0 - 750.0 * scale;
        let ty = height / 2.0 - 467.5 * scale + offset_y;
        let css = |x: f32, y: f32| (tx + x * scale, ty + y * scale);

        let ws = w / 726.0 * ZOOM;
        let wh = FONT_SIZE * ws;
        let wx = 750.0 - text_width * ws / 2.0;
        let wy = 500.0 + (center_y - 500.0) * ZOOM * 0.55 - wh / 2.0;
        let base = wy + wh;
        let vanish = VP * wh;
        let stroke_width = 2.0 * OUTLINE * FONT_SIZE;
        // copy(fraction) in design space
        let copy = |fraction: f32| {
            let q = 1.0 - fraction;
            Transform::from_translate(750.0, base + vanish)
                .pre_scale(q, q)
                .pre_translate(-750.0, -(base + vanish))
                .pre_translate(wx, wy)
                .pre_scale(ws, ws)
        };

        // the glow behind the number
        let glows = {
            let k = clamp01(depth / 322.0);
            let alpha = (0.08 + 0.18 * smooth(k)) * (1.0 + 0.35 * hover);
            let (cx, cy) = css(750.0, base + 0.35 * wh);
            let radius = 0.95 * text_width * ws * (0.75 + 0.45 * k);
            GLOW_LAYERS
                .iter()
                .enumerate()
                .map(|(layer, &(rm, am, _))| Glow {
                    x: cx,
                    y: cy,
                    radius: radius * rm * scale,
                    alpha: alpha * am,
                    layer,
                })
                .collect()
        };

        // the texture's box: the dither box, around the face too
        let body_bottom = base + depth * ZOOM * 0.42 + 40.0;
        let (x0, y0) = css(wx - 40.0, wy - 40.0);
        let (x1, y1) = css(wx + text_width * ws + 40.0, body_bottom.max(wy + wh + 40.0));
        let sf = scale_factor.max(0.5);
        let dx0 = (x0 * sf).floor().max(0.0);
        let dy0 = (y0 * sf).floor().max(0.0);
        let dx1 = (x1 * sf).ceil().min(width * sf).max(dx0 + 1.0);
        let dy1 = (y1 * sf).ceil().min(height * sf).max(dy0 + 1.0);
        let (dw, dh) = ((dx1 - dx0) as u32, (dy1 - dy0) as u32);
        let Some(mut out) = Pixmap::new(dw, dh) else {
            return Frame { glows, ..empty };
        };
        // design space to the texture's device pixels
        let to_out = Transform::from_row(
            scale * sf,
            0.0,
            0.0,
            scale * sf,
            tx * sf - dx0,
            ty * sf - dy0,
        );

        if ignited && depth > 1.0 {
            // the body buffer: one pixel per 2 CSS px, absolute coordinates
            let bx0 = (x0 / 2.0).floor().max(0.0);
            let by0 = (y0 / 2.0).floor().max(0.0);
            let bx1 = (x1 / 2.0).ceil().max(bx0 + 1.0);
            let by1 = (y1 / 2.0).ceil().max(by0 + 1.0);
            if let Some(mut body) = Pixmap::new((bx1 - bx0) as u32, (by1 - by0) as u32) {
                let to_body = Transform::from_row(
                    scale / 2.0,
                    0.0,
                    0.0,
                    scale / 2.0,
                    tx / 2.0 - bx0,
                    ty / 2.0 - by0,
                );
                let copies = ((depth / ZOOM * 0.75).ceil()).clamp(12.0, 110.0) as usize;
                let stroke = Stroke {
                    width: stroke_width,
                    line_join: sk::LineJoin::Miter,
                    ..Stroke::default()
                };
                for i in (0..=copies).rev() {
                    let offset = depth * ZOOM * 0.42 * i as f32 / copies as f32;
                    let fraction = i as f32 / copies as f32;
                    let mut position = off + span * fraction;
                    if fraction > 0.9 {
                        position += (tipp - position) * ((fraction - 0.9) / 0.07).min(1.0);
                    }
                    let [r, g, b] = ramp(position);
                    let mut paint = Paint::default();
                    paint.set_color_rgba8(r, g, b, 255);
                    paint.anti_alias = true;
                    let t = to_body.pre_concat(copy(offset / vanish));
                    body.stroke_path(&glyphs.path, &paint, &stroke, t, None);
                    body.fill_path(&glyphs.path, &paint, FillRule::Winding, t, None);
                }
                // ordered dither per channel, gamma-spaced steps
                let quant = quant();
                let bw = body.width() as usize;
                let (abs_x, abs_y) = (bx0 as usize, by0 as usize);
                let pixels = body.data_mut();
                for y in 0..pixels.len() / 4 / bw {
                    let bayer = BAYER_4X4[(y + abs_y) & 3];
                    for x in 0..bw {
                        let i = (y * bw + x) * 4;
                        let a = pixels[i + 3];
                        if a == 0 {
                            continue;
                        }
                        let o = (bayer[(x + abs_x) & 3] as usize) << 8;
                        for c in 0..3 {
                            // demultiplied, quantized, premultiplied again
                            let v = (pixels[i + c] as u32 * 255 / a as u32).min(255) as usize;
                            pixels[i + c] = (quant[o + v] as u32 * a as u32 / 255) as u8;
                        }
                    }
                }
                // upscaled without smoothing into the texture
                let bh = body.height() as usize;
                let src = body.data();
                let dst_w = dw as usize;
                let dst = out.data_mut();
                for y in 0..dh as usize {
                    let by = (((dy0 + y as f32 + 0.5) / sf / 2.0).floor() - by0) as isize;
                    if by < 0 || by as usize >= bh {
                        continue;
                    }
                    for x in 0..dst_w {
                        let bx = (((dx0 + x as f32 + 0.5) / sf / 2.0).floor() - bx0) as isize;
                        if bx < 0 || bx as usize >= bw {
                            continue;
                        }
                        let s = (by as usize * bw + bx as usize) * 4;
                        let d = (y * dst_w + x) * 4;
                        dst[d..d + 4].copy_from_slice(&src[s..s + 4]);
                    }
                }
            }
        }

        // the face
        let face_t = to_out.pre_concat(copy(0.0));
        let stops = vec![
            GradientStop::new(0.0, sk::Color::from_rgba8(0xf4, 0xf4, 0xfb, 255)),
            GradientStop::new(0.18, sk::Color::from_rgba8(0xff, 0xff, 0xff, 255)),
            GradientStop::new(1.0, sk::Color::from_rgba8(0xc9, 0xcb, 0xe4, 255)),
        ];
        if let Some(shader) = LinearGradient::new(
            sk::Point::from_xy(0.0, 0.0),
            sk::Point::from_xy(0.0, FONT_SIZE),
            stops,
            SpreadMode::Pad,
            Transform::identity(),
        ) {
            let paint = Paint {
                shader,
                anti_alias: true,
                ..Paint::default()
            };
            out.fill_path(&glyphs.path, &paint, FillRule::Winding, face_t, None);
        }
        if ignited {
            let [r, g, b] = ramp((off + span * 0.55).min(1.0));
            let film = vec![
                GradientStop::new(0.0, sk::Color::from_rgba8(r, g, b, 0)),
                GradientStop::new(1.0, sk::Color::from_rgba8(r, g, b, 77)),
            ];
            if let Some(shader) = LinearGradient::new(
                sk::Point::from_xy(0.0, FONT_SIZE * 0.55),
                sk::Point::from_xy(0.0, FONT_SIZE),
                film,
                SpreadMode::Pad,
                Transform::identity(),
            ) {
                let paint = Paint {
                    shader,
                    anti_alias: true,
                    ..Paint::default()
                };
                out.fill_path(&glyphs.path, &paint, FillRule::Winding, face_t, None);
            }
        }

        // straight alpha for the texture
        let mut rgba = image::RgbaImage::new(dw, dh);
        for (p, q) in out.pixels().iter().zip(rgba.pixels_mut()) {
            let c = p.demultiply();
            q.0 = [c.red(), c.green(), c.blue(), c.alpha()];
        }
        Frame {
            glows,
            image: Some(rgba),
            x: dx0 / sf,
            y: dy0 / sf,
            w: dw as f32 / sf,
            h: dh as f32 / sf,
        }
    }
}

/// The tag, number and footer as one centered group. Returns (tag top,
/// number offset, footer top).
pub fn layout(width: f32, height: f32, tag_height: f32, footer_height: f32) -> (f32, f32, f32) {
    let scale = (width / 1500.0).min(height / 1000.0) * SLAM_SCALE;
    let number_top = height / 2.0 + (404.0 - 467.5) * scale;
    let number_height = 284.0 * scale;
    let gap = 40.0;
    let tag_space = tag_height + 32.0;
    let total = tag_space + number_height + gap + footer_height;
    let top = ((height - total) / 2.0).max(16.0);
    (
        top.round(),
        (top + tag_space - number_top).round(),
        (top + tag_space + number_height + gap).round(),
    )
}
