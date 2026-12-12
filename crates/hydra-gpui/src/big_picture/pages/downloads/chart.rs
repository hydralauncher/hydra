//! The network panel's bar chart, drawn with recharts' geometry: each bar
//! a rounded rect antialiased at its fractional place. GPUI's quads snap to
//! the pixel grid, so the bars are drawn here into a picture laid on whole
//! pixels, at the chart's rounded origin.
//!
//! The geometry: the chart is its box's rounded width x rounded height,
//! with 5px margins; 120 bands of `(width - 10) / 120`; a bar is the band
//! floored, capped at 5px, centred in the floored band (offset
//! `(floored - 5) / 2` from the band's start); the y axis maps 0..nice max
//! onto 95..5.

use std::cell::RefCell;
use std::sync::Arc;

use gpui::{Bounds, Pixels, RenderImage, Rgba, Window, point, px, size};

use super::super::library::art::{Canvas, Premul, unpremultiply};

/// One frame's bars.
#[derive(Clone, PartialEq)]
pub struct Bars {
    /// The chart's box as laid out (fractional, before pixel snapping).
    pub exact: Bounds<Pixels>,
    pub scale: f32,
    /// Speed samples, oldest first (120).
    pub history: Vec<f64>,
    pub chart_max: f64,
    /// Every bar's track height (the max sample on the nice domain).
    pub track_h: f32,
    pub track: Rgba,
    pub fill: Rgba,
}

thread_local! {
    /// The last picture and what it was drawn from (a new one each packet).
    static LAST: RefCell<Option<(Bars, Arc<RenderImage>)>> = const { RefCell::new(None) };
}

/// Paints the bars (call from a canvas' paint).
pub fn paint(bars: Bars, window: &mut Window) {
    let origin = point(
        px(f32::from(bars.exact.origin.x).round()),
        px(f32::from(bars.exact.origin.y).round()),
    );
    let (w, h) = chart_size(&bars);
    let image = LAST.with(|last| {
        let mut last = last.borrow_mut();
        if let Some((drawn, image)) = last.as_ref()
            && *drawn == bars
        {
            return image.clone();
        }
        let image = crate::images::render_image(draw(&bars));
        *last = Some((bars.clone(), image.clone()));
        image
    });
    let bounds = Bounds::new(origin, size(px(w), px(h)));
    let _ = window.paint_image(
        bounds,
        bounds,
        gpui::Corners::default(),
        0.,
        image,
        0,
        false,
    );
}

/// The chart's width x height: its box, rounded.
fn chart_size(bars: &Bars) -> (f32, f32) {
    (
        f32::from(bars.exact.size.width).round().max(1.),
        f32::from(bars.exact.size.height).round().max(1.),
    )
}

/// Each bar's x in the chart and its width.
pub fn bar_slots(width: f32, count: usize) -> Vec<(f32, f32)> {
    let band = (width - 10.).max(0.) / count.max(1) as f32;
    let floored = if band > 1. { band.floor() } else { band };
    let bar = floored.min(5.);
    (0..count)
        .map(|i| (5. + i as f32 * band + (floored - bar) / 2., bar))
        .collect()
}

fn draw(bars: &Bars) -> image::RgbaImage {
    let (w, h) = chart_size(bars);
    let s = bars.scale;
    let mut canvas = Canvas::new((w * s).round() as usize, (h * s).round() as usize);
    let rgba = crate::theme::parts;
    let bottom = 95.;
    for (i, (x, bw)) in bar_slots(w, bars.history.len()).into_iter().enumerate() {
        let y = bottom - bars.track_h;
        fill_rrect(&mut canvas, [x, y, bw, bars.track_h], s, rgba(bars.track));
        let value = bars.history[i];
        let ratio = (value / bars.chart_max).clamp(0., 1.) as f32;
        let fill = bars.track_h * ratio;
        if value > 0. && fill > 0. {
            fill_rrect(
                &mut canvas,
                [x, bottom - fill, bw, fill],
                s,
                rgba(bars.fill),
            );
        }
    }
    let mut out = image::RgbaImage::new(canvas.w as u32, canvas.h as u32);
    for (i, px) in out.pixels_mut().enumerate() {
        px.0 = unpremultiply(Premul(canvas.px[i]));
    }
    out
}

/// A rounded rect with `rx = ry = width / 2`, each clamped to half its
/// side, drawn source-over with analytic coverage (half a pixel each side
/// of the edge: `clamp(0.5 - distance)`).
fn fill_rrect(canvas: &mut Canvas, rect: [f32; 4], s: f32, color: [f32; 4]) {
    let [x, y, w, h] = rect.map(|v| v * s);
    if w <= 0. || h <= 0. {
        return;
    }
    // `rx = ry = min(width / 2, 999)`, each clamped to its half side
    let rx = w / 2.;
    let ry = (w / 2.).min(h / 2.);
    let (cx, cy) = (x + w / 2., y + h / 2.);
    let x0 = (x - 1.).floor().max(0.) as usize;
    let x1 = ((x + w + 1.).ceil() as usize).min(canvas.w);
    let y0 = (y - 1.).floor().max(0.) as usize;
    let y1 = ((y + h + 1.).ceil() as usize).min(canvas.h);
    for py in y0..y1 {
        for px in x0..x1 {
            let (qx, qy) = ((px as f32 + 0.5 - cx).abs(), (py as f32 + 0.5 - cy).abs());
            let d = rrect_distance(qx, qy, w / 2., h / 2., rx, ry);
            let coverage = (0.5 - d).clamp(0., 1.);
            if coverage <= 0. {
                continue;
            }
            let a = color[3] * coverage;
            let dst = &mut canvas.px[py * canvas.w + px];
            for c in 0..3 {
                dst[c] = color[c] * a + dst[c] * (1. - a);
            }
            dst[3] = a + dst[3] * (1. - a);
        }
    }
}

/// The signed distance from a point (folded into the first quadrant, from
/// the centre) to a rounded rectangle of half size `hw` x `hh` with
/// elliptical corners `rx` x `ry`.
fn rrect_distance(qx: f32, qy: f32, hw: f32, hh: f32, rx: f32, ry: f32) -> f32 {
    let (ex, ey) = (qx - (hw - rx), qy - (hh - ry));
    if ex > 0. && ey > 0. && rx > 0. && ry > 0. {
        // the ellipse's distance, to first order
        let k0 = ((ex / rx).powi(2) + (ey / ry).powi(2)).sqrt();
        let k1 = ((ex / (rx * rx)).powi(2) + (ey / (ry * ry)).powi(2)).sqrt();
        return k0 * (k0 - 1.) / k1;
    }
    (qx - hw).max(qy - hh)
}
