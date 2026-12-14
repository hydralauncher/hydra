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

use std::cell::RefCell;
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, IntoElement, ParentElement, RenderImage, Styled, Window, div, img, prelude::*,
    px, svg,
};
use hydra_core::frames::FrameAsset;

use crate::anim_image::Picture;
use crate::assets::icon;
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
const PLACEHOLDER_RADIUS: f32 = 4.0;
const PLACEHOLDER_ALPHA: f32 = 0.035;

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

/// One frame of the Aurora at `phase` (0-1 over the 6s loop), `pixels`
/// square, as straight RGBA.
pub fn draw_aurora(pixels: u32, phase: f32) -> image::RgbaImage {
    let size = pixels as f32;
    let n = pixels as usize;
    let g = geometry(size);
    // premultiplied while drawing, straight on the way out
    let mut buf = vec![[0.0f32; 4]; n * n];
    for (band, color) in AURORA_PALETTE.iter().enumerate() {
        let rgb = color.map(|c| c / 255.0);
        for (width, alpha) in [(0.034f32, 0.1f32), (0.012, 0.4)] {
            let half = size * width / 2.0;
            let mut previous: Option<(f32, f32)> = None;
            for index in 0..=SEGMENTS {
                let u = index as f32 / SEGMENTS as f32;
                let offset = size
                    * (0.02
                        + 0.03
                            * (0.5 + 0.5 * (TAU * (u * 3.0 + phase + band as f32 * 0.33)).sin()));
                let point = point_on_box(&g, u, offset);
                if let Some(from) = previous {
                    let glow = alpha
                        * (0.25
                            + 0.75
                                * (0.5
                                    + 0.5 * (TAU * (u * 2.0 - phase + band as f32 * 0.4)).sin())
                                .powi(2));
                    stroke_segment(&mut buf, n, from, point, half, rgb, glow.clamp(0.0, 1.0));
                }
                previous = Some(point);
            }
        }
    }
    // the outline: rgba(235, 255, 250, 0.45), source-over; then the avatar's
    // box cleared (destination-out)
    let outline = [235.0 / 255.0, 1.0, 250.0 / 255.0];
    let outline_half = size * 0.003 / 2.0;
    let outline_offset = size * 0.004;
    for y in 0..n {
        for x in 0..n {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let p = &mut buf[y * n + x];
            let d = box_distance(&g, outline_offset, fx, fy).abs();
            let a = 0.45 * coverage(d, outline_half);
            if a > 0.0 {
                for c in 0..3 {
                    p[c] = outline[c] * a + p[c] * (1.0 - a);
                }
                p[3] = a + p[3] * (1.0 - a);
            }
            let inside = (0.5 - box_distance(&g, 0.0, fx, fy)).clamp(0.0, 1.0);
            if inside > 0.0 {
                for v in p.iter_mut() {
                    *v *= 1.0 - inside;
                }
            }
        }
    }
    let mut out = image::RgbaImage::new(pixels, pixels);
    for (i, p) in out.pixels_mut().enumerate() {
        let [r, g, b, a] = buf[i];
        if a <= 0.0 {
            continue;
        }
        let a = a.min(1.0);
        let demultiply = |c: f32| ((c / a).min(1.0) * 255.0).round() as u8;
        p.0 = [
            demultiply(r),
            demultiply(g),
            demultiply(b),
            (a * 255.0).round() as u8,
        ];
    }
    out
}

/// One round-capped segment added to `buf` (`lighter`: each channel adds,
/// up to 1).
fn stroke_segment(
    buf: &mut [[f32; 4]],
    n: usize,
    (x0, y0): (f32, f32),
    (x1, y1): (f32, f32),
    half: f32,
    rgb: [f32; 3],
    alpha: f32,
) {
    let reach = half + 1.0;
    let min_x = (x0.min(x1) - reach).floor().max(0.0) as usize;
    let max_x = ((x0.max(x1) + reach).ceil() as usize).min(n);
    let min_y = (y0.min(y1) - reach).floor().max(0.0) as usize;
    let max_y = ((y0.max(y1) + reach).ceil() as usize).min(n);
    let (dx, dy) = (x1 - x0, y1 - y0);
    let length2 = dx * dx + dy * dy;
    for y in min_y..max_y {
        for x in min_x..max_x {
            let (px_, py_) = (x as f32 + 0.5, y as f32 + 0.5);
            let t = if length2 > 0.0 {
                (((px_ - x0) * dx + (py_ - y0) * dy) / length2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let d = (px_ - (x0 + dx * t)).hypot(py_ - (y0 + dy * t));
            let a = alpha * coverage(d, half);
            if a <= 0.0 {
                continue;
            }
            let p = &mut buf[y * n + x];
            for c in 0..3 {
                p[c] = (p[c] + rgb[c] * a).min(1.0);
            }
            p[3] = (p[3] + a).min(1.0);
        }
    }
}

/// The Aurora's current frame per canvas size, shared by every framed
/// avatar of a view. Old frames are dropped from the atlas on the next
/// `begin`.
pub struct AuroraFrames {
    started: Instant,
    frames: HashMap<u32, (u64, Arc<RenderImage>)>,
    stale: Vec<Arc<RenderImage>>,
    reduced: bool,
    /// a frame was drawn this render: the view asks for the next one
    pub animating: bool,
}

impl Default for AuroraFrames {
    fn default() -> Self {
        AuroraFrames {
            started: Instant::now(),
            frames: HashMap::new(),
            stale: Vec::new(),
            reduced: false,
            animating: false,
        }
    }
}

impl AuroraFrames {
    /// Before a render: frees the frames replaced last time.
    pub fn begin(&mut self, window: &mut Window) {
        for image in self.stale.drain(..) {
            let _ = window.drop_image(image);
        }
        self.reduced = super::reduced_motion();
        self.animating = false;
    }

    /// The frame for an avatar of `size` CSS px.
    fn frame(&mut self, size: f32, window: &Window) -> Arc<RenderImage> {
        let ratio = window.scale_factor().min(MAX_PIXEL_RATIO);
        let pixels = (canvas_size(size) * ratio).round().max(1.0) as u32;
        let (index, phase) = if self.reduced {
            (u64::MAX, STILL_PHASE)
        } else {
            self.animating = true;
            let ms = self.started.elapsed().as_secs_f32() * 1000.0;
            let index = (ms / FRAME_MS).floor() as u64;
            let phase = ((index as f32 * FRAME_MS) / 1000.0 / PERIOD_S).rem_euclid(1.0);
            (index, phase)
        };
        if let Some((at, image)) = self.frames.get(&pixels)
            && *at == index
        {
            return image.clone();
        }
        let image = crate::images::render_image(draw_aurora(pixels, phase));
        if let Some((_, old)) = self.frames.insert(pixels, (index, image.clone())) {
            self.stale.push(old);
        }
        image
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
        .child(
            img(frame)
                .absolute()
                .left(px(-overhang))
                .top(px(-overhang))
                .size(px(canvas)),
        )
        .into_any_element()
}

const MAX_ASSETS: usize = 160;
const ASSET_IDLE: Duration = Duration::from_secs(30);
const SWEEP_EVERY: Duration = Duration::from_secs(10);
const RETRY_AFTER: Duration = Duration::from_secs(30);
const RETRY_MAX: Duration = Duration::from_secs(600);
const MAX_ASSET_BYTES: u64 = 4 * 1024 * 1024;

type Key = (String, u32, bool);

enum Slot {
    Loading(u32),
    Ready(Picture),
    Failed { at: Instant, attempts: u32 },
}

struct Cached {
    slot: Slot,
    used: Instant,
}

fn retry_delay(attempts: u32) -> Duration {
    (RETRY_AFTER * attempts).min(RETRY_MAX)
}

impl Cached {
    fn idle(&self) -> bool {
        if self.used.elapsed() <= ASSET_IDLE {
            return false;
        }
        match &self.slot {
            Slot::Loading(_) => false,
            Slot::Ready(Picture::Animated(anim)) => !anim.seen_within(ASSET_IDLE),
            _ => true,
        }
    }
}

thread_local! {
    static ASSETS: RefCell<HashMap<Key, Cached>> = RefCell::new(HashMap::new());
    static EVICTED: RefCell<Vec<Arc<RenderImage>>> = const { RefCell::new(Vec::new()) };
    static SWEEPING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn sweep(cache: &mut HashMap<Key, Cached>) {
    let animations: Vec<Key> = cache
        .iter()
        .filter(|(_, c)| matches!(c.slot, Slot::Ready(Picture::Animated(_))) && c.idle())
        .map(|(key, _)| key.clone())
        .collect();
    for key in animations {
        cache.remove(&key);
    }
    if cache.len() > MAX_ASSETS {
        let mut idle: Vec<(Key, Instant)> = cache
            .iter()
            .filter(|(_, c)| c.idle())
            .map(|(key, c)| (key.clone(), c.used))
            .collect();
        idle.sort_by_key(|(_, used)| *used);
        for (key, _) in idle.into_iter().take(cache.len() - MAX_ASSETS) {
            if let Some(Cached {
                slot: Slot::Ready(Picture::Still(image)),
                ..
            }) = cache.remove(&key)
            {
                EVICTED.with(|e| e.borrow_mut().push(image));
            }
        }
    }
}

fn keep_sweeping(cx: &mut App) {
    if SWEEPING.with(|s| s.replace(true)) {
        return;
    }
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(SWEEP_EVERY).await;
            let more = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let flag = more.clone();
            cx.update(move |_| {
                let left = ASSETS.with(|a| {
                    let mut cache = a.borrow_mut();
                    sweep(&mut cache);
                    !cache.is_empty()
                });
                flag.store(left, std::sync::atomic::Ordering::Relaxed);
            });
            if !more.load(std::sync::atomic::Ordering::Relaxed) {
                SWEEPING.with(|s| s.set(false));
                break;
            }
        }
    })
    .detach();
}

pub fn forget_failed_assets() {
    ASSETS.with(|a| {
        a.borrow_mut()
            .retain(|_, c| !matches!(c.slot, Slot::Failed { .. }))
    });
}

fn set_slot(key: Key, picture: Option<Picture>, cx: &mut App) {
    let retry = ASSETS.with(|a| {
        let mut cache = a.borrow_mut();
        let attempts = match cache.get(&key).map(|c| &c.slot) {
            Some(Slot::Loading(attempts)) => *attempts,
            _ => 0,
        };
        let (slot, retry) = match picture {
            Some(picture) => (Slot::Ready(picture), None),
            None => (
                Slot::Failed {
                    at: Instant::now(),
                    attempts: attempts + 1,
                },
                Some(retry_delay(attempts + 1)),
            ),
        };
        cache.insert(
            key,
            Cached {
                slot,
                used: Instant::now(),
            },
        );
        retry
    });
    keep_sweeping(cx);
    cx.refresh_windows();
    if let Some(delay) = retry {
        cx.spawn(async move |cx| {
            cx.background_executor().timer(delay).await;
            cx.update(|cx| cx.refresh_windows());
        })
        .detach();
    }
}

enum Lookup {
    Found(Option<Picture>),
    Load(u32),
}

fn asset_picture(frame: &FrameAsset, pixels: u32) -> Option<Picture> {
    if frame.asset_url.is_empty() {
        return None;
    }
    let still = super::reduced_motion();
    let key: Key = (frame.asset_url.clone(), pixels, still);
    let lookup = ASSETS.with(|a| {
        let mut cache = a.borrow_mut();
        let Some(cached) = cache.get_mut(&key) else {
            return Lookup::Load(0);
        };
        cached.used = Instant::now();
        match &cached.slot {
            Slot::Ready(picture) => Lookup::Found(Some(picture.clone())),
            Slot::Loading(_) => Lookup::Found(None),
            Slot::Failed { at, attempts } if at.elapsed() < retry_delay(*attempts) => {
                Lookup::Found(None)
            }
            Slot::Failed { attempts, .. } => Lookup::Load(*attempts),
        }
    });
    let attempts = match lookup {
        Lookup::Found(picture) => return picture,
        Lookup::Load(attempts) => attempts,
    };
    ASSETS.with(|a| {
        a.borrow_mut().insert(
            key.clone(),
            Cached {
                slot: Slot::Loading(attempts),
                used: Instant::now(),
            },
        );
    });
    crate::images::load_frame_asset(
        frame.asset_url.clone(),
        MAX_ASSET_BYTES,
        still,
        move |image| {
            crate::anim_image::fit_inside_premultiplied(image.into_rgba8(), pixels, pixels)
        },
        move |picture, cx| set_slot(key, picture, cx),
    );
    None
}

pub fn framed_avatar_asset(
    size: f32,
    avatar: Option<AnyElement>,
    frame: &FrameAsset,
    window: &mut Window,
) -> AnyElement {
    for image in EVICTED.with(|e| std::mem::take(&mut *e.borrow_mut())) {
        let _ = window.drop_image(image);
    }
    let canvas = canvas_size(size);
    let overhang = (canvas - size) / 2.0;
    let pixels = (canvas * window.scale_factor()).ceil().max(1.0) as u32;
    let picture = asset_picture(frame, pixels);
    div()
        .relative()
        .size(px(size))
        .flex_none()
        .map(|d| match avatar {
            Some(avatar) => d.child(avatar),
            None => d
                .rounded(px(PLACEHOLDER_RADIUS))
                .bg(white(PLACEHOLDER_ALPHA)),
        })
        .children(picture.map(|picture| {
            img(picture)
                .absolute()
                .left(px(-overhang))
                .top(px(-overhang))
                .size(px(canvas))
                .object_fit(gpui::ObjectFit::Fill)
        }))
        .into_any_element()
}
