//! An avatar wearing the prototype's sample "Aurora" frame, which the shop
//! shows on every item until the real frame sets exist. The canvas is the
//! avatar's size / 0.72; three bands (green, blue, violet) of short
//! round-capped strokes run around the avatar's box at a waving distance,
//! added together (`lighter`), then a faint outline, and the avatar's own
//! box is cleared. 30 frames a second over a 6s loop, at most 2 device
//! pixels per CSS pixel; reduced motion draws one still frame.
//!
//! The strokes are rasterized (each segment's coverage from its distance to
//! the pixel, added like `lighter`) into a texture per canvas size and
//! frame; every avatar of one size shares it, since the phase comes from
//! the clock.

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::ops::Range;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, IntoElement, ParentElement, RenderImage, Styled, Window, div, img, prelude::*, px,
    svg,
};

use crate::assets::icon;
use crate::shared_frame::SharedFrame;
use crate::theme::{self, hex, white};

const PERIOD_S: f32 = 6.0;
pub const FRAME_MS: f32 = 1000.0 / 30.0;
const STILL_PHASE: f32 = 0.35 / PERIOD_S;
const SEGMENTS: usize = 260;
const AURORA_PALETTE: [[f32; 3]; 3] = [
    [60.0, 255.0, 170.0],
    [70.0, 170.0, 255.0],
    [180.0, 100.0, 255.0],
];
/// The avatar takes 72% of the canvas; the frame draws in the margin.
const AVATAR_SHARE: f32 = 0.72;
const MAX_PIXEL_RATIO: f32 = 2.0;

/// The canvas' CSS size for an avatar of `size`.
pub fn canvas_size(size: f32) -> f32 {
    (size / AVATAR_SHARE).round()
}

struct Geometry {
    x: f32,
    y: f32,
    side: f32,
    radius: f32,
}

fn geometry(size: f32) -> Geometry {
    let margin = size * 0.14;
    let side = size - 2.0 * margin;
    Geometry {
        x: margin,
        y: margin,
        side,
        radius: side * 0.045,
    }
}

/// Point at `u` (0-1, clockwise from the top-left) on the box outline grown
/// by `offset`.
fn point_on_box(g: &Geometry, u: f32, offset: f32) -> (f32, f32) {
    let x = g.x - offset;
    let y = g.y - offset;
    let width = g.side + 2.0 * offset;
    let radius = (g.radius + offset).max(0.0001);
    let straight = width - 2.0 * radius;
    let corner = PI / 2.0 * radius;
    let mut length = u.rem_euclid(1.0) * (4.0 * straight + 4.0 * corner);
    let starts = [
        (x + radius, y, 1.0, 0.0),
        (x + width, y + radius, 0.0, 1.0),
        (x + width - radius, y + width, -1.0, 0.0),
        (x, y + width - radius, 0.0, -1.0),
    ];
    let centers = [
        (x + width - radius, y + radius),
        (x + width - radius, y + width - radius),
        (x + radius, y + width - radius),
        (x + radius, y + radius),
    ];
    for side in 0..4 {
        if length <= straight {
            let (sx, sy, dx, dy) = starts[side];
            return (sx + dx * length, sy + dy * length);
        }
        length -= straight;
        if length <= corner || side == 3 {
            let angle = -PI / 2.0 + side as f32 * PI / 2.0 + length.min(corner) / radius;
            return (
                centers[side].0 + radius * angle.cos(),
                centers[side].1 + radius * angle.sin(),
            );
        }
        length -= corner;
    }
    (x, y)
}

/// How much of a pixel at distance `d` from a stroke's center line a
/// stroke `half` wide covers (a box filter across the line).
fn coverage(d: f32, half: f32) -> f32 {
    ((d + 0.5).min(half) - (d - 0.5).max(-half)).clamp(0.0, 1.0)
}

/// The signed distance from (px, py) to the rounded box grown by `offset`.
fn box_distance(g: &Geometry, offset: f32, px_: f32, py_: f32) -> f32 {
    let half = g.side / 2.0 + offset;
    let radius = (g.radius + offset).max(0.0);
    let (cx, cy) = (g.x + g.side / 2.0, g.y + g.side / 2.0);
    let qx = (px_ - cx).abs() - (half - radius);
    let qy = (py_ - cy).abs() - (half - radius);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius
}

struct EdgePixel {
    index: usize,
    outline: f32,
    kept: f32,
}

struct Aurora {
    pixels: u32,
    geometry: Geometry,
    hidden: Vec<Range<usize>>,
    edges: Vec<EdgePixel>,
    light: Vec<[f32; 4]>,
}

impl Aurora {
    fn new(pixels: u32) -> Self {
        let size = pixels as f32;
        let n = pixels as usize;
        let geometry = geometry(size);
        let outline_half = size * 0.003 / 2.0;
        let outline_offset = size * 0.004;
        let mut hidden = Vec::with_capacity(n);
        let mut edges = Vec::new();
        for y in 0..n {
            let mut covered = 0..0;
            for x in 0..n {
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                let inside = (0.5 - box_distance(&geometry, 0.0, fx, fy)).clamp(0.0, 1.0);
                if inside >= 1.0 {
                    if covered.is_empty() {
                        covered.start = x;
                    }
                    covered.end = x + 1;
                    continue;
                }
                let d = box_distance(&geometry, outline_offset, fx, fy).abs();
                let outline = 0.45 * coverage(d, outline_half);
                if outline > 0.0 || inside > 0.0 {
                    edges.push(EdgePixel {
                        index: y * n + x,
                        outline,
                        kept: 1.0 - inside,
                    });
                }
            }
            hidden.push(covered);
        }
        Aurora {
            pixels,
            geometry,
            hidden,
            edges,
            light: vec![[0.0; 4]; n * n],
        }
    }

    /// The frame at `phase` (0-1 over the 6s loop), as straight BGRA.
    fn draw(&mut self, phase: f32) -> image::RgbaImage {
        let size = self.pixels as f32;
        // premultiplied while drawing, straight on the way out
        self.light.fill([0.0; 4]);
        for (band, color) in AURORA_PALETTE.iter().enumerate() {
            let rgb = color.map(|c| c / 255.0);
            let points: Vec<((f32, f32), f32)> = (0..=SEGMENTS)
                .map(|index| {
                    let u = index as f32 / SEGMENTS as f32;
                    let wave = 0.5 + 0.5 * (TAU * (u * 3.0 + phase + band as f32 * 0.33)).sin();
                    let glow = 0.5 + 0.5 * (TAU * (u * 2.0 - phase + band as f32 * 0.4)).sin();
                    let offset = size * (0.02 + 0.03 * wave);
                    (
                        point_on_box(&self.geometry, u, offset),
                        0.25 + 0.75 * glow.powi(2),
                    )
                })
                .collect();
            for (width, alpha) in [(0.034f32, 0.1f32), (0.012, 0.4)] {
                let half = size * width / 2.0;
                for ends in points.windows(2) {
                    let alpha = (alpha * ends[1].1).clamp(0.0, 1.0);
                    self.stroke_segment(ends[0].0, ends[1].0, half, rgb, alpha);
                }
            }
        }
        // the outline: rgba(235, 255, 250, 0.45), source-over; then the avatar's
        // box cleared (destination-out)
        let outline = [235.0 / 255.0, 1.0, 250.0 / 255.0];
        for edge in &self.edges {
            let p = &mut self.light[edge.index];
            let a = edge.outline;
            if a > 0.0 {
                for c in 0..3 {
                    p[c] = outline[c] * a + p[c] * (1.0 - a);
                }
                p[3] = a + p[3] * (1.0 - a);
            }
            for v in p.iter_mut() {
                *v *= edge.kept;
            }
        }
        let mut out = image::RgbaImage::new(self.pixels, self.pixels);
        for (out, light) in out.pixels_mut().zip(&self.light) {
            let [r, g, b, a] = *light;
            if a <= 0.0 {
                continue;
            }
            let a = a.min(1.0);
            let demultiply = |c: f32| ((c / a).min(1.0) * 255.0 + 0.5) as u8;
            out.0 = [
                demultiply(b),
                demultiply(g),
                demultiply(r),
                (a * 255.0 + 0.5) as u8,
            ];
        }
        out
    }

    /// One round-capped segment added to the light (`lighter`: each channel
    /// adds, up to 1).
    fn stroke_segment(
        &mut self,
        (x0, y0): (f32, f32),
        (x1, y1): (f32, f32),
        half: f32,
        rgb: [f32; 3],
        alpha: f32,
    ) {
        let n = self.pixels as usize;
        let reach = half + 1.0;
        let min_x = (x0.min(x1) - reach).floor().max(0.0) as usize;
        let max_x = ((x0.max(x1) + reach).ceil() as usize).min(n);
        let min_y = (y0.min(y1) - reach).floor().max(0.0) as usize;
        let max_y = ((y0.max(y1) + reach).ceil() as usize).min(n);
        let (dx, dy) = (x1 - x0, y1 - y0);
        let length2 = dx * dx + dy * dy;
        for y in min_y..max_y {
            let hidden = &self.hidden[y];
            let left = min_x..max_x.min(hidden.start.max(min_x));
            let right = min_x.max(hidden.end)..max_x;
            let columns = if hidden.is_empty() {
                (min_x..max_x).chain(0..0)
            } else {
                left.chain(right)
            };
            let fy = y as f32 + 0.5;
            for x in columns {
                let fx = x as f32 + 0.5;
                let t = if length2 > 0.0 {
                    (((fx - x0) * dx + (fy - y0) * dy) / length2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let (away_x, away_y) = (fx - (x0 + dx * t), fy - (y0 + dy * t));
                let distance2 = away_x * away_x + away_y * away_y;
                if distance2 >= (half + 0.5) * (half + 0.5) {
                    continue;
                }
                let a = alpha * coverage(distance2.sqrt(), half);
                if a <= 0.0 {
                    continue;
                }
                let p = &mut self.light[y * n + x];
                for c in 0..3 {
                    p[c] = (p[c] + rgb[c] * a).min(1.0);
                }
                p[3] = (p[3] + a).min(1.0);
            }
        }
    }
}

struct AuroraCanvas {
    aurora: Aurora,
    index: Option<u64>,
    frame: SharedFrame,
    is_used: bool,
}

/// The Aurora's current frame per canvas size, shared by every framed
/// avatar of a view.
pub struct AuroraFrames {
    started: Instant,
    canvases: HashMap<u32, AuroraCanvas>,
    reduced: bool,
    /// a frame was drawn this render: the view asks for the next one
    pub animating: bool,
}

impl Default for AuroraFrames {
    fn default() -> Self {
        AuroraFrames {
            started: Instant::now(),
            canvases: HashMap::new(),
            reduced: false,
            animating: false,
        }
    }
}

impl AuroraFrames {
    /// Before a render: frees the sizes the last one didn't use.
    pub fn begin(&mut self) {
        self.canvases
            .retain(|_, canvas| std::mem::take(&mut canvas.is_used));
        self.reduced = super::reduced_motion();
        self.animating = false;
    }

    fn now(&self) -> (u64, f32) {
        if self.reduced {
            return (u64::MAX, STILL_PHASE);
        }
        let ms = self.started.elapsed().as_secs_f32() * 1000.0;
        let index = (ms / FRAME_MS).floor() as u64;
        let phase = ((index as f32 * FRAME_MS) / 1000.0 / PERIOD_S).rem_euclid(1.0);
        (index, phase)
    }

    /// The frame for an avatar of `size` CSS px.
    fn frame(&mut self, size: f32, window: &Window) -> Option<Arc<RenderImage>> {
        let ratio = window.scale_factor().min(MAX_PIXEL_RATIO);
        let pixels = (canvas_size(size) * ratio).round().max(1.0) as u32;
        let now = self.now();
        self.animating |= !self.reduced;
        let canvas = self.canvases.entry(pixels).or_insert_with(|| AuroraCanvas {
            aurora: Aurora::new(pixels),
            index: None,
            frame: SharedFrame::default(),
            is_used: false,
        });
        canvas.is_used = true;
        canvas.draw(now);
        canvas.frame.image()
    }

    pub fn advance(&mut self, window: &mut Window) -> bool {
        let now = self.now();
        let mut is_shown = false;
        for canvas in self.canvases.values_mut() {
            if canvas.is_used && canvas.frame.show(window) {
                canvas.draw(now);
                is_shown |= canvas.frame.show(window);
            }
        }
        is_shown
    }
}

impl AuroraCanvas {
    fn draw(&mut self, (index, phase): (u64, f32)) {
        if self.index != Some(index) {
            self.index = Some(index);
            self.frame.set(self.aurora.draw(phase));
        }
    }
}

/// The profile avatar: a 4px-rounded box with the 1px border, the picture
/// covering it, else the person glyph at 70%.
pub fn avatar(size: f32, image: Option<Arc<RenderImage>>) -> AnyElement {
    div()
        .size(px(size))
        .flex_none()
        .rounded(px(4.))
        .border_1()
        .border_color(theme::border())
        .bg(hex(theme::BACKGROUND))
        .overflow_hidden()
        .flex()
        .items_center()
        .justify_center()
        .map(|d| match image {
            Some(image) => d.child(
                img(image)
                    .size(px(size - 2.0))
                    .rounded(px(3.))
                    .object_fit(gpui::ObjectFit::Cover),
            ),
            None => d.child(
                svg()
                    .path(icon(if size * 0.7 >= 24.0 {
                        "person-24"
                    } else {
                        "person"
                    }))
                    .size(px(size * 0.7))
                    .text_color(hex(theme::MUTED)),
            ),
        })
        .into_any_element()
}

/// The avatar (or, `frame_only`, the shop cards' faint box) with the Aurora
/// around it, drawn past the avatar's box.
pub fn framed_avatar(
    size: f32,
    image: Option<Arc<RenderImage>>,
    frame_only: bool,
    frames: &mut AuroraFrames,
    window: &Window,
) -> AnyElement {
    let canvas = canvas_size(size);
    let overhang = (canvas - size) / 2.0;
    let frame = frames.frame(size, window);
    div()
        .relative()
        .size(px(size))
        .flex_none()
        .map(|d| {
            if frame_only {
                // frame only: the photo hidden
                d.rounded(px(4.)).bg(white(0.035))
            } else {
                d.child(avatar(size, image))
            }
        })
        .children(frame.map(|frame| {
            img(frame)
                .absolute()
                .left(px(-overhang))
                .top(px(-overhang))
                .size(px(canvas))
        }))
        .into_any_element()
}
