use std::rc::Rc;
use std::sync::Arc;

use gpui::{Div, ElementTransform, ParentElement, RenderImage, Styled, px};

use super::draw::{Brush, Points, col, dashes, down, paint, rounded};
use super::frame::{Frame, Icon};
use super::math::seg;
use super::spec::{HIT, LIT, STRIPES, Spec};
use super::textures;
use super::view::{at, full, noise_frame};
use super::{Area, Scene};
use crate::notices::model::Pictures;

const TEAL: u32 = 0x35dccb;

pub fn flight(spec: &Spec, pictures: &Pictures, f: &Rc<Frame>, offset: (f32, f32)) -> Div {
    let frame = f.clone();
    let classic = spec.classic;
    let mut layer = full().child(paint(move |b| {
        for trail in &frame.trails {
            let line: Points = trail
                .points
                .iter()
                .map(|p| (p.0 + offset.0, p.1 + offset.1))
                .collect();
            let lines = if classic {
                dashes(&line, false, None, 4.0, 4.0, 0.0)
            } else {
                for end in [line.first(), line.last()].into_iter().flatten() {
                    let r = trail.width / 2.0;
                    b.round(
                        (end.0 - r, end.1 - r, trail.width, trail.width),
                        [r; 4],
                        col(trail.color, trail.o),
                    );
                }
                vec![line]
            };
            b.stroke(&lines, false, trail.width, col(trail.color, trail.o));
        }
    }));
    if pictures.others.is_empty() {
        return layer;
    }
    for icon in &f.icons {
        let picture = pictures.others[icon.index % pictures.others.len()].clone();
        layer = layer.child(flying(icon, offset, picture));
    }
    layer
}

fn flying(icon: &Icon, offset: (f32, f32), picture: Arc<RenderImage>) -> Div {
    at(
        icon.x + offset.0 - 18.0,
        icon.y + offset.1 - 18.0,
        36.0,
        36.0,
    )
    .opacity(icon.o)
    .transform(ElementTransform::scale(icon.scale.max(0.0)))
    .child(paint(move |b| {
        b.cover((0.0, 0.0, 36.0, 36.0), 4.0, 1.0, &picture)
    }))
}

fn on_edge(distance: f32, w: f32, h: f32) -> (f32, f32) {
    let around = 2.0 * (w + h);
    let p = distance.rem_euclid(around);
    if p < w {
        (p, 0.0)
    } else if p < w + h {
        (w, p - w)
    } else if p < 2.0 * w + h {
        (2.0 * w + h - p, h)
    } else {
        (0.0, around - p)
    }
}

fn edge(from: f32, direction: f32, w: f32, h: f32) -> Points {
    let around = 2.0 * (w + h);
    let half = w + h;
    let mut stops = vec![0.0, half];
    for corner in [0.0, w, w + h, 2.0 * w + h] {
        let distance = (direction * (corner - from)).rem_euclid(around);
        if distance > 0.0 && distance < half {
            stops.push(distance);
        }
    }
    stops.sort_by(f32::total_cmp);
    stops
        .into_iter()
        .map(|d| on_edge(from + direction * d, w, h))
        .collect()
}

pub fn build(scene: &Scene, spec: &Spec, f: Rc<Frame>) -> Div {
    let Area {
        x,
        y,
        width,
        height,
    } = scene.area;
    let (t, anchor) = (scene.t, scene.anchor);
    let retro = spec.classic;
    let mut root = gpui::div()
        .relative()
        .w(px(width))
        .h(px(height))
        .overflow_hidden();

    let dim = 0.6 * seg(t, LIT - 60.0, LIT + 400.0) * (1.0 - seg(t, HIT + 300.0, HIT + 1_500.0));
    if dim > 0.0 {
        root = root.child(full().bg(col(0x05070a, dim)));
    }
    if !retro {
        let beams =
            (t > LIT + 200.0 && t < HIT).then(|| 16.0 - 100.0 * seg(t, LIT + 200.0, HIT).powf(1.8));
        let rim = if t < HIT {
            0.0
        } else {
            0.9 * (1.0 - seg(t, HIT, HIT + 1_100.0))
        };
        let low = 110.0 - y > height / 2.0;
        let spot = if low {
            width + height + (1.0 - anchor) * width
        } else {
            anchor * width
        };
        root = root.child(full().child(paint(move |b| {
            if let Some(offset) = beams {
                for direction in [1.0, -1.0] {
                    let line = edge(spot + width + height, direction, width, height);
                    let pieces = dashes(&line, false, Some(100.0), 16.0, 300.0, offset);
                    glowing(b, &pieces, false, 0xdcfffa, 1.0);
                }
            }
            if rim > 0.0 {
                let line = rounded((2.0, 2.0, width - 4.0, height - 4.0), 6.0);
                glowing(b, &[line], true, TEAL, rim);
            }
        })));
    }
    if retro && t > LIT - 60.0 && t < HIT + 1_500.0 {
        root = tube(root, t, width, height);
    }
    root.child(flight(spec, scene.pictures, &f, (-x, -y)))
}

fn glowing(b: &mut Brush, lines: &[Points], closed: bool, color: u32, alpha: f32) {
    for (width, o) in [(21.0, 0.07), (13.0, 0.14), (8.0, 0.22)] {
        b.stroke(lines, closed, width, col(TEAL, o * alpha));
    }
    b.stroke(lines, closed, 5.0, col(color, alpha));
}

fn tube(mut root: Div, t: f32, width: f32, height: f32) -> Div {
    let crt = seg(t, LIT - 60.0, LIT + 400.0) * (1.0 - seg(t, HIT + 300.0, HIT + 1_500.0));
    let snow =
        0.05 * crt + 0.55 * seg(t, HIT - 40.0, HIT) * (1.0 - seg(t, HIT + 40.0, HIT + 420.0));
    if snow > 0.0 {
        let noise = textures::noise();
        let step = ((t / 45.0).floor() as u32) % 4;
        root = root.child(full().opacity(snow.min(1.0)).child(paint(move |b| {
            noise_frame(b, (0.0, 0.0, width, height), [0.0; 4], step, &noise);
        })));
    }
    if crt > 0.0 {
        let hum = -150.0 + ((t - LIT).max(0.0) % 1_300.0) / 1_300.0 * (height + 150.0);
        let vignette = textures::screen_vignette();
        root = root.child(full().opacity(crt).child(paint(move |b| {
            b.rect(
                (0.0, hum, width, 150.0),
                down(col(0xffffff, 0.0), col(0xffffff, 0.14)),
            );
            b.image((0.0, 0.0, width, height), &vignette);
            let mut line = height - 1.0;
            while line >= 0.0 {
                b.rect((0.0, line, width, 1.0), col(0x000000, 0.42));
                line -= 3.0;
            }
        })));
    }
    if t > LIT + 150.0 && t < HIT {
        let opacity = seg(t, LIT + 150.0, LIT + 300.0);
        let progress = seg(t, LIT, HIT);
        let shift = 1_900.0 * progress.powf(1.6) / 6.0;
        let shift = shift.floor() * 6.0;
        root = root.child(
            full()
                .opacity(opacity)
                .child(paint(move |b| raster(b, shift, width, height))),
        );
    }
    root
}

fn raster(b: &mut Brush, shift: f32, width: f32, height: f32) {
    let mut bands = Vec::new();
    let mut length = 0.0;
    let mut i = 0;
    while length < height + 100.0 {
        let h = (8 + (i * 17) % 25) as f32;
        let color = if i % 6 == 5 {
            0x0d0d0d
        } else {
            STRIPES[(i * 2) % 5]
        };
        bands.push((length, h, color));
        length += h;
        i += 1;
    }
    for (y, h, color) in bands {
        let top = (y + shift) % length - 40.0;
        let bottom = (top + h).min(height);
        let top = top.max(0.0);
        if bottom <= top {
            continue;
        }
        let color = col(color, 1.0);
        if top < 16.0 {
            b.rect((0.0, top, width, bottom.min(16.0) - top), color);
        }
        if bottom > height - 16.0 {
            let from = top.max(height - 16.0);
            b.rect((0.0, from, width, bottom - from), color);
        }
        let (from, to) = (top.max(16.0), bottom.min(height - 16.0));
        if to > from {
            b.rect((0.0, from, 16.0, to - from), color);
            b.rect((width - 16.0, from, 16.0, to - from), color);
        }
    }
}
