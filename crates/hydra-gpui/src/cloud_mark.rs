//! Hydra Cloud's title bar mark: the Hydra logo filled with the cloud colors
//! of the installer's background video (hydralauncher/hydra-installer,
//! `assets/hydra-clouds-2.mp4`). Five soft radial blobs drift over a teal
//! base on slow loops of their own, and a faint teal glow sits around the
//! mark (CSS `drop-shadow(0 0 2.88px rgba(28, 236, 221, .35))`).
//!
//! GPUI's `svg()` tints the logo with one color, so the mark is drawn on the
//! CPU into a small texture (34x31 px with the glow's margin, times the
//! scale factor) and replaced 20 times a second. It only moves while the
//! window is active, and holds still with reduced motion.

use std::f32::consts::TAU;
use std::time::{Duration, Instant};

use gpui::{
    Context, IntoElement, ObjectFit, ParentElement, Render, Styled, StyledImage, Subscription,
    Task, Window, div, img, px, svg,
};
use image::RgbaImage;

use crate::assets::icon;
use crate::shared_frame::SharedFrame;
use crate::theme::white;

/// The mark's box in the title bar (hydra-logo.svg is 55x49 units).
pub const MARK_W: f32 = 24.0;
pub const MARK_H: f32 = MARK_W * 49.0 / 55.0;
const LOGO: &[u8] = include_bytes!("../assets/icons/hydra-logo.svg");
const LOGO_W: f32 = 55.0;
/// The glow's blur radius is 12% of the mark's width; its sigma is half that.
const GLOW_SIGMA: f32 = MARK_W * 0.12 / 2.0;
/// Room for the glow on every side of the mark (3 sigma, rounded up).
const PAD: f32 = 5.0;
const GLOW_RGB: u32 = 0x1cecdd;
const GLOW_ALPHA: f32 = 0.35;
const BASE_RGB: u32 = 0x018a85;
/// 20 fps: the fastest blob crosses about 5 px a second at 24 px.
const FRAME: Duration = Duration::from_millis(50);

/// A radial gradient from `color` at `alpha` in the center to transparent at
/// `radius`, in logo units. It drifts by `x = ax sin(2π fx t + phase)`,
/// `y = ay sin(2π fy t + 1.3 phase)`.
struct Blob {
    center: (f32, f32),
    radius: f32,
    color: u32,
    alpha: f32,
    /// ax, ay (logo units), fx, fy (Hz), phase (radians)
    drift: [f32; 5],
}

/// Bottom to top: the video's deep teals, its cyans and its white highlight.
const BLOBS: [Blob; 5] = [
    Blob {
        center: (10.0, 42.0),
        radius: 22.0,
        color: 0x00605e,
        alpha: 1.0,
        drift: [14.0, 9.0, 0.09, 0.07, 0.0],
    },
    Blob {
        center: (50.0, 44.0),
        radius: 18.0,
        color: 0x00736b,
        alpha: 1.0,
        drift: [16.0, 11.0, 0.07, 0.11, 1.7],
    },
    Blob {
        center: (42.0, 10.0),
        radius: 20.0,
        color: 0x1cecdd,
        alpha: 1.0,
        drift: [15.0, 14.0, 0.12, 0.08, 3.1],
    },
    Blob {
        center: (18.0, 18.0),
        radius: 14.0,
        color: 0x67fcf7,
        alpha: 0.95,
        drift: [18.0, 13.0, 0.08, 0.13, 4.4],
    },
    Blob {
        center: (30.0, 26.0),
        radius: 9.0,
        color: 0xe5fffe,
        alpha: 0.9,
        drift: [13.0, 10.0, 0.15, 0.1, 2.2],
    },
];

fn rgb(c: u32) -> [f32; 3] {
    [(c >> 16) & 0xff, (c >> 8) & 0xff, c & 0xff].map(|v| v as f32 / 255.0)
}

/// The logo's coverage and its glow at one scale factor.
struct Raster {
    scale: f32,
    w: u32,
    h: u32,
    mark: Vec<f32>,
    glow: Vec<f32>,
}

fn raster(scale: f32) -> Option<Raster> {
    let w = ((MARK_W + 2.0 * PAD) * scale).ceil() as u32;
    let h = ((MARK_H + 2.0 * PAD) * scale).ceil() as u32;
    let tree = resvg::usvg::Tree::from_data(LOGO, &resvg::usvg::Options::default()).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)?;
    let k = MARK_W * scale / tree.size().width();
    let pad = PAD * scale;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_row(k, 0.0, 0.0, k, pad, pad),
        &mut pixmap.as_mut(),
    );
    let mark: Vec<f32> = pixmap
        .pixels()
        .iter()
        .map(|p| p.alpha() as f32 / 255.0)
        .collect();
    let glow = blur(&mark, w as usize, h as usize, GLOW_SIGMA * scale);
    Some(Raster {
        scale,
        w,
        h,
        mark,
        glow,
    })
}

/// A separable Gaussian blur of a coverage map (transparent past the edges).
fn blur(src: &[f32], w: usize, h: usize, sigma: f32) -> Vec<f32> {
    let r = (sigma * 3.0).ceil() as isize;
    let mut kernel: Vec<f32> = (-r..=r)
        .map(|i| (-((i * i) as f32) / (2.0 * sigma * sigma)).exp())
        .collect();
    let sum: f32 = kernel.iter().sum();
    kernel.iter_mut().for_each(|k| *k /= sum);
    let pass = |src: &[f32], horizontal: bool| {
        let mut out = vec![0.0; src.len()];
        for y in 0..h {
            for x in 0..w {
                let mut acc = 0.0;
                for (j, k) in kernel.iter().enumerate() {
                    let o = j as isize - r;
                    let (sx, sy) = if horizontal {
                        (x as isize + o, y as isize)
                    } else {
                        (x as isize, y as isize + o)
                    };
                    if (0..w as isize).contains(&sx) && (0..h as isize).contains(&sy) {
                        acc += src[sy as usize * w + sx as usize] * k;
                    }
                }
                out[y * w + x] = acc;
            }
        }
        out
    };
    pass(&pass(src, true), false)
}

/// One frame at `t` seconds of drift: the blobs over the base inside the
/// logo, the logo over its glow.
fn paint(r: &Raster, t: f32) -> RgbaImage {
    let k = MARK_W * r.scale / LOGO_W;
    let pad = PAD * r.scale;
    let base = rgb(BASE_RGB);
    let glow = rgb(GLOW_RGB);
    let blobs: Vec<(f32, f32, f32, [f32; 3], f32)> = BLOBS
        .iter()
        .map(|b| {
            let [ax, ay, fx, fy, phase] = b.drift;
            (
                b.center.0 + ax * (TAU * fx * t + phase).sin(),
                b.center.1 + ay * (TAU * fy * t + phase * 1.3).sin(),
                b.radius,
                rgb(b.color),
                b.alpha,
            )
        })
        .collect();
    let mut img = RgbaImage::new(r.w, r.h);
    for (i, (x, y, px)) in img.enumerate_pixels_mut().enumerate() {
        let m = r.mark[i];
        let g = r.glow[i] * GLOW_ALPHA;
        let a = m + g * (1.0 - m);
        if a <= 0.0 {
            continue;
        }
        let mut c = base;
        if m > 0.0 {
            let u = (x as f32 + 0.5 - pad) / k;
            let v = (y as f32 + 0.5 - pad) / k;
            for &(bx, by, radius, color, alpha) in &blobs {
                let d = ((u - bx).powi(2) + (v - by).powi(2)).sqrt();
                let s = alpha * (1.0 - d / radius).max(0.0);
                if s > 0.0 {
                    for j in 0..3 {
                        c[j] += (color[j] - c[j]) * s;
                    }
                }
            }
        }
        let byte = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8;
        let out = [0, 1, 2].map(|j| byte((c[j] * m + glow[j] * g * (1.0 - m)) / a));
        *px = image::Rgba([out[0], out[1], out[2], byte(a)]);
    }
    img
}

pub struct CloudMark {
    /// Seconds of drift so far; it stops while the window is inactive.
    t: f32,
    last: Option<Instant>,
    raster: Option<Raster>,
    /// The scale factor and time `frame` was drawn at.
    drawn: Option<(f32, f32)>,
    frame: SharedFrame,
    missed: bool,
    tick: Option<Task<()>>,
    _activation: Subscription,
}

impl CloudMark {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        CloudMark {
            t: 0.0,
            last: None,
            raster: None,
            drawn: None,
            frame: SharedFrame::default(),
            missed: false,
            tick: None,
            _activation: cx.observe_window_activation(window, |_, _, cx| cx.notify()),
        }
    }

    fn advance(&mut self, now: Instant) {
        if let Some(last) = self.last {
            self.t += now.duration_since(last).as_secs_f32().min(0.1);
        }
        self.last = Some(now);
    }

    fn draw(&mut self, scale: f32) {
        if self.raster.as_ref().is_none_or(|r| r.scale != scale) {
            self.raster = raster(scale);
        }
        let Some(raster) = self.raster.as_ref() else {
            self.frame.clear();
            return;
        };
        if self.drawn != Some((scale, self.t)) {
            let mut image = paint(raster, self.t);
            hydra_anim::to_bgra(&mut image);
            self.frame.set(image);
            self.drawn = Some((scale, self.t));
        }
    }

    fn schedule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tick = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(FRAME).await;
            let _ = this.update_in(cx, |mark, window, cx| mark.step(window, cx));
        }));
    }

    fn step(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !moving(window) {
            cx.notify();
            return;
        }
        self.advance(Instant::now());
        self.draw(window.scale_factor());
        if self.frame.show(window) {
            self.missed = false;
            self.schedule(window, cx);
        } else if !std::mem::replace(&mut self.missed, true) || !window.is_visible() {
            cx.notify();
        }
    }
}

fn moving(window: &Window) -> bool {
    window.is_window_active() && !crate::components::gamification::reduced_motion()
}

impl Render for CloudMark {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if moving(window) {
            self.advance(Instant::now());
            self.schedule(window, cx);
        } else {
            self.last = None;
            self.tick = None;
        }

        let scale = window.scale_factor();
        self.draw(scale);
        let Some(r) = self.raster.as_ref() else {
            // the logo didn't rasterize: the white mark everyone else gets
            return svg()
                .path(icon("hydra-logo"))
                .flex_none()
                .w(px(MARK_W))
                .h(px(MARK_H))
                .text_color(white(1.0))
                .into_any_element();
        };
        div()
            .relative()
            .flex_none()
            .w(px(MARK_W))
            .h(px(MARK_H))
            .children(self.frame.image().map(|image| {
                img(image)
                    .absolute()
                    .left(px(-PAD))
                    .top(px(-PAD))
                    .w(px(r.w as f32 / scale))
                    .h(px(r.h as f32 / scale))
                    .object_fit(ObjectFit::Fill)
            }))
            .into_any_element()
    }
}
