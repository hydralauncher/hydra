//! CSS gradients GPUI can't draw, rendered once on the CPU into small
//! textures: GPUI CE's `linear_gradient` has two stops, no conic gradients,
//! and its angle math is not CSS's (the direction is stretched by the box's
//! aspect ratio). Vertical multi-stop gradients are drawn as stacked 2-stop
//! bands instead (see `bands`), which is exact.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{
    Background, Bounds, Corners, PaintQuad, Pixels, RenderImage, Rgba, Window, point, px, size,
};
use image::RgbaImage;

use crate::images::render_image;
use crate::theme::{black, rgba8, white};

/// Premultiplied linear interpolation between stops, like Chromium.
pub(crate) fn sample(stops: &[(Rgba, f32)], t: f32) -> [f32; 4] {
    let premul = |c: Rgba| {
        let [r, g, b, a] = crate::theme::parts(c);
        [r * a, g * a, b * a, a]
    };
    if t <= stops[0].1 {
        return premul(stops[0].0);
    }
    for pair in stops.windows(2) {
        let ((a, ta), (b, tb)) = (pair[0], pair[1]);
        if t <= tb {
            let k = if tb > ta { (t - ta) / (tb - ta) } else { 1.0 };
            let (pa, pb) = (premul(a), premul(b));
            return [0, 1, 2, 3].map(|i| pa[i] + (pb[i] - pa[i]) * k);
        }
    }
    premul(stops[stops.len() - 1].0)
}

pub(crate) fn over(dst: &mut [f32; 4], src: [f32; 4]) {
    for i in 0..4 {
        dst[i] = src[i] + dst[i] * (1.0 - src[3]);
    }
}

pub(crate) fn to_straight(p: [f32; 4]) -> image::Rgba<u8> {
    let a = p[3];
    let c = |v: f32| {
        if a > 0.0 {
            (v / a * 255.0).round().clamp(0.0, 255.0) as u8
        } else {
            0
        }
    };
    image::Rgba([
        c(p[0]),
        c(p[1]),
        c(p[2]),
        (a * 255.0).round().clamp(0.0, 255.0) as u8,
    ])
}

/// CSS `linear-gradient(<angle>deg, stops…)` over a w×h box: the gradient
/// line runs through the center and is |w sinθ| + |h cosθ| long.
fn linear_t(angle_deg: f32, w: f32, h: f32, x: f32, y: f32) -> f32 {
    let a = angle_deg.to_radians();
    let (sin, cos) = (a.sin(), a.cos());
    let len = (w * sin).abs() + (h * cos).abs();
    let (dx, dy) = (x - w / 2.0, y - h / 2.0);
    (dx * sin - dy * cos) / len + 0.5
}

/// Several `linear-gradient`s layered like CSS `background` (first on top).
pub fn render_linear(w: u32, h: u32, layers: &[(f32, Vec<(Rgba, f32)>)], alpha: f32) -> RgbaImage {
    let mut img = RgbaImage::new(w.max(1), h.max(1));
    let (fw, fh) = (w as f32, h as f32);
    for (x, y, px) in img.enumerate_pixels_mut() {
        let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
        let mut acc = [0.0f32; 4];
        for (angle, stops) in layers.iter().rev() {
            over(&mut acc, sample(stops, linear_t(*angle, fw, fh, cx, cy)));
        }
        for v in &mut acc {
            *v *= alpha;
        }
        *px = to_straight(acc);
    }
    img
}

/// `conic-gradient(from 0deg, …)` with stops in degrees, centered.
pub fn render_conic(w: u32, h: u32, stops: &[(Rgba, f32)]) -> RgbaImage {
    let mut img = RgbaImage::new(w.max(1), h.max(1));
    let (cx0, cy0) = (w as f32 / 2.0, h as f32 / 2.0);
    for (x, y, px) in img.enumerate_pixels_mut() {
        let (dx, dy) = (x as f32 + 0.5 - cx0, y as f32 + 0.5 - cy0);
        // 0deg points up, clockwise.
        let mut deg = dx.atan2(-dy).to_degrees();
        if deg < 0.0 {
            deg += 360.0;
        }
        *px = to_straight(sample(stops, deg));
    }
    img
}

/// The card sheen (`.library-game-card__wrapper::before`): 35deg, four stops.
pub fn sheen_layers() -> Vec<(f32, Vec<(Rgba, f32)>)> {
    vec![(
        35.0,
        vec![
            (black(0.1), 0.0),
            (black(0.07), 0.515),
            (white(0.15), 0.64),
            (white(0.1), 1.0),
        ],
    )]
}

/// globals.platinum-gradient (the completed achievement bar), three layers.
pub fn platinum_layers() -> Vec<(f32, Vec<(Rgba, f32)>)> {
    let teal = crate::theme::hex(crate::theme::BRAND_TEAL);
    let clear = rgba8(255, 255, 255, 0.0);
    vec![
        (
            105.0,
            vec![
                (clear, 0.7),
                (white(0.1), 0.8),
                (white(0.2), 0.85),
                (white(0.1), 0.9),
                (clear, 1.0),
            ],
        ),
        (
            135.0,
            vec![(white(0.15), 0.0), (clear, 0.5), (white(0.15), 1.0)],
        ),
        (
            120.0,
            vec![
                (rgba8(0x30, 0xed, 0xc5, 0.0), 0.0),
                (crate::theme::hex(0x30edc5), 0.3),
                (teal, 1.0),
            ],
        ),
    ]
}

/// $classics-rainbow
pub fn rainbow_stops() -> Vec<(Rgba, f32)> {
    let c = crate::theme::hex;
    vec![
        (c(0xfb0026), 5.0),
        (c(0xc80078), 70.0),
        (c(0x7300a4), 145.0),
        (c(0xf8c802), 220.0),
        (c(0xfc5812), 290.0),
        (c(0xfb0026), 360.0),
    ]
}

/// Textures made on demand, by kind and pixel size.
#[derive(Default)]
pub struct GradientCache {
    /// (w, h, level) -> sheen at opacity 0.5 + level/20
    sheen: HashMap<(u32, u32, u32), Arc<RenderImage>>,
    rainbow: HashMap<(u32, u32), Arc<RenderImage>>,
}

/// The sheen's opacity runs 0.5 -> 1 on hover; it is drawn from 11 textures
/// (0.05 apart) because GPUI CE has no per-image opacity, and element
/// opacity costs a full-window offscreen pass per element.
pub const SHEEN_LEVELS: u32 = 10;

impl GradientCache {
    pub fn sheen(&mut self, w: u32, h: u32, opacity: f32) -> Arc<RenderImage> {
        let level = (((opacity - 0.5) / 0.5) * SHEEN_LEVELS as f32)
            .round()
            .clamp(0.0, SHEEN_LEVELS as f32) as u32;
        self.sheen
            .entry((w, h, level))
            .or_insert_with(|| {
                let alpha = 0.5 + 0.5 * level as f32 / SHEEN_LEVELS as f32;
                render_image(render_linear(w, h, &sheen_layers(), alpha))
            })
            .clone()
    }

    pub fn rainbow(&mut self, w: u32, h: u32) -> Arc<RenderImage> {
        self.rainbow
            .entry((w, h))
            .or_insert_with(|| render_image(render_conic(w, h, &rainbow_stops())))
            .clone()
    }

    /// The sheen textures for a card size that is gone (window resized).
    pub fn drop_sheens_except(&mut self, w: u32, h: u32, window: &mut Window) {
        let stale: Vec<_> = self
            .sheen
            .keys()
            .filter(|(sw, sh, _)| (*sw, *sh) != (w, h))
            .copied()
            .collect();
        for key in stale {
            if let Some(img) = self.sheen.remove(&key) {
                let _ = window.drop_image(img);
            }
        }
    }
}

/// A vertical gradient with any number of stops, as stacked 2-stop quads
/// (exact for 0deg/180deg). `stops` run top to bottom, offsets 0..1 of `bounds`.
pub fn paint_vertical(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    stops: &[(Rgba, f32)],
    corner_radii: Corners<Pixels>,
) {
    let h = f32::from(bounds.size.height);
    let last = stops.len().saturating_sub(2);
    for (i, pair) in stops.windows(2).enumerate() {
        let ((a, ta), (b, tb)) = (pair[0], pair[1]);
        if tb <= ta || (a.alpha == 0.0 && b.alpha == 0.0) {
            continue;
        }
        let band = Bounds {
            origin: point(bounds.origin.x, bounds.origin.y + px(h * ta)),
            size: size(bounds.size.width, px(h * (tb - ta))),
        };
        let bg: Background = gpui::linear_gradient(
            180.0,
            gpui::linear_color_stop(a, 0.0),
            gpui::linear_color_stop(b, 1.0),
        )
        .color_space(gpui::ColorSpace::Srgb);
        let radii = Corners {
            top_left: if i == 0 {
                corner_radii.top_left
            } else {
                px(0.)
            },
            top_right: if i == 0 {
                corner_radii.top_right
            } else {
                px(0.)
            },
            bottom_left: if i == last {
                corner_radii.bottom_left
            } else {
                px(0.)
            },
            bottom_right: if i == last {
                corner_radii.bottom_right
            } else {
                px(0.)
            },
        };
        window.paint_quad(PaintQuad::new(band).background(bg).corner_radii(radii));
    }
}

const PLATINUM_FILL_RADIUS: f32 = 4.0;
const PLATINUM_TEXTURE_LIMIT: usize = 16;

thread_local! {
    static PLATINUM_TEXTURES: std::cell::RefCell<HashMap<(u32, u32), Arc<RenderImage>>> =
        std::cell::RefCell::new(HashMap::new());
    static RETIRED_PLATINUM_TEXTURES: std::cell::RefCell<Vec<Arc<RenderImage>>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

pub fn platinum_texture(w: f32, h: f32, window: &mut Window) -> Arc<RenderImage> {
    let scale = window.scale_factor();
    let device = |v: f32| (v * scale).round().max(1.0) as u32;
    let key = (device(w), device(h));
    PLATINUM_TEXTURES.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(tex) = cache.get(&key) {
            return tex.clone();
        }
        if cache.len() >= PLATINUM_TEXTURE_LIMIT {
            RETIRED_PLATINUM_TEXTURES.with(|retired| {
                retired
                    .borrow_mut()
                    .extend(cache.drain().map(|(_, image)| image));
            });
        }
        let tex = render_image(render_linear(key.0, key.1, &platinum_layers(), 1.0));
        cache.insert(key, tex.clone());
        tex
    })
}

pub fn drop_retired_platinum_textures(window: &mut Window) {
    RETIRED_PLATINUM_TEXTURES.with(|retired| {
        for image in retired.borrow_mut().drain(..) {
            let _ = window.drop_image(image);
        }
    });
}

pub fn platinum_fill() -> gpui::Canvas<()> {
    use gpui::Styled;
    gpui::canvas(
        |_, _, _| (),
        |bounds, _, window, _| {
            let tex = platinum_texture(
                f32::from(bounds.size.width),
                f32::from(bounds.size.height),
                window,
            );
            let _ = window.paint_image(
                bounds,
                bounds,
                crate::geom::radii(PLATINUM_FILL_RADIUS),
                0.0,
                tex,
                0,
                false,
            );
        },
    )
    .size_full()
}
