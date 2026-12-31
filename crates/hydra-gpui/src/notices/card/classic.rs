use gpui::{BoxShadow, Div, FontWeight, ParentElement, Styled, Window, div, point, px};

use super::draw::{Brush, clip, col, down, paint, rounded};
use super::frame::{Bar, Frame, Words};
use super::text::width;
use super::textures;
use super::view::{Card, at, full, noise_frame};

const DARK: u32 = 0x0b0c0e;
const CORNER: f32 = 8.0;

const NOISE_CELL: f32 = 480.0;

fn split_noise(split: f32, width: f32) -> std::sync::Arc<gpui::RenderImage> {
    let shift = split / width.max(1.0) * NOISE_CELL;
    textures::split_noise((shift / 2.0).round() as u32 * 2)
}

pub fn stripes(b: &mut Brush, f: &Frame, split: f32) {
    if f.tray_w <= 0.0 {
        return;
    }
    if f.stripes_settled {
        let across: Vec<(f32, f32, u32)> = f
            .stripes
            .iter()
            .map(|(points, color)| (f.w - points[0].0, f.w - points[3].0, *color))
            .collect();
        let size = across
            .iter()
            .fold(0.0_f32, |size, stripe| size.max(stripe.1))
            .ceil();
        let image = textures::corner(size, b.scale(), &across);
        b.split_image((f.tray_w - size, 0.0, size, size), &image, split);
        return;
    }
    let outline = rounded((0.0, 0.0, f.tray_w, f.h), 8.0);
    for (points, color) in &f.stripes {
        let moved = |right: f32, left: f32| {
            let [a, b, c, d] = *points;
            clip(
                &[
                    (a.0 + right, a.1),
                    (b.0 + right, b.1),
                    (c.0 + left, c.1),
                    (d.0 + left, d.1),
                ],
                &outline,
            )
        };
        if split > 0.3 {
            b.polygon(&moved(-split, -split), col(color & 0xff0000, 1.0));
            b.polygon(&moved(split, split), col(color & 0x00ffff, 1.0));
        }
        if points[0].0 - points[3].0 > 2.0 * split {
            b.polygon(&moved(-split, split), col(*color, 1.0));
        }
    }
}

pub fn copper(b: &mut Brush, f: &Frame) {
    for &(y, color, o) in &f.copper {
        let stops = [
            (DARK, 0.0),
            (color, 0.34),
            (0xffffff, 0.5),
            (color, 0.66),
            (DARK, 1.0),
        ];
        let inset = if y < 6.0 || y + 14.0 > f.h - 6.0 {
            3.0
        } else {
            0.0
        };
        for pair in stops.windows(2) {
            let ((top, from), (bottom, to)) = (pair[0], pair[1]);
            b.rect(
                (
                    inset,
                    y + 14.0 * from,
                    f.tray_w - 2.0 * inset,
                    14.0 * (to - from),
                ),
                down(col(top, o), col(bottom, o)),
            );
        }
    }
}

fn bars(b: &mut Brush, bars: &[Bar], w: f32, h: f32) {
    let mut rows: Vec<(f32, f32, f32)> = vec![(CORNER, h - 2.0 * CORNER, 0.0)];
    for row in 0..CORNER as usize {
        let y = row as f32;
        let inset = corner_inset(y, h, CORNER);
        rows.push((y, 1.0, inset));
        rows.push((h - 1.0 - y, 1.0, inset));
    }
    for bar in bars {
        for &(y, height, inset) in &rows {
            let (left, right) = (bar.x.max(inset), (bar.x + bar.w).min(w - inset));
            let (top, bottom) = (bar.y.max(y), (bar.y + bar.h).min(y + height));
            b.rect((left, top, right - left, bottom - top), col(bar.color, 1.0));
        }
    }
}

fn corner_inset(y: f32, h: f32, radius: f32) -> f32 {
    let depth = y.min(h - y - 1.0);
    if depth >= radius {
        0.0
    } else {
        let d = radius - depth.max(0.0);
        radius - (radius * radius - d * d).max(0.0).sqrt()
    }
}

fn scanlines(b: &mut Brush, x: f32, w: f32, h: f32, round_left: bool) {
    let mut y = h - 1.0;
    while y >= 0.0 {
        let inset = corner_inset(y, h, CORNER);
        let left = if round_left { inset } else { 0.0 };
        b.rect((x + left, y, w - inset - left, 1.0), col(0x000000, 0.34));
        y -= 3.0;
    }
}

fn scan_band(b: &mut Brush, x: f32, w: f32, h: f32, y: f32) {
    let (top, bottom) = (y.max(0.0), (y + 36.0).min(h));
    if bottom > top {
        let shade = |at: f32| col(0xffffff, 0.55 * ((at - y) / 36.0).clamp(0.0, 1.0));
        b.rect((x, top, w, bottom - top), down(shade(top), shade(bottom)));
    }
    let edge = y + 35.0;
    if edge >= 0.0 && edge < h {
        b.rect((x, edge, w, 1.0), col(0xffffff, 0.5));
    }
}

pub fn glass(card: &Card) -> Div {
    let f = card.f.clone();
    let mut layer = at(0.0, 0.0, f.tray_w, f.h)
        .overflow_hidden()
        .opacity(f.glass_o);
    if !f.bars.is_empty() {
        let frame = f.clone();
        layer = layer.child(full().child(paint(move |b| {
            bars(b, &frame.bars, frame.tray_w, frame.h);
        })));
    }
    let (sw, w, h) = (f.sw, (f.tray_w - f.sw).max(0.0), f.h);
    if w > 0.0 {
        if f.snow > 0.0 {
            let noise = split_noise(card.split, w);
            let step = f.slow.noise;
            layer = layer.child(full().opacity(f.snow.min(1.0)).child(paint(move |b| {
                noise_frame(b, (sw, 0.0, w, h), [0.0, 8.0, 8.0, 0.0], step, &noise);
            })));
        }
        let scan_y = f.slow.scan_y;
        layer = layer.child(full().opacity(0.16).child(paint(move |b| {
            scan_band(b, sw, w, h, scan_y);
        })));
        layer = layer.child(full().child(paint(move |b| scanlines(b, sw, w, h, false))));
    }
    layer.child(full().rounded(px(8.0)).shadow(vec![BoxShadow {
        color: col(0x000000, 0.5).into(),
        offset: point(px(0.0), px(0.0)),
        blur_radius: px(10.0),
        spread_radius: px(0.0),
        inset: true,
    }]))
}

pub fn badge(card: &Card) -> Div {
    let f = card.f.clone();
    let mut layer = at(f.seal_x, 110.0 - f.h / 2.0, f.sw, f.h);
    if f.badge_o <= 0.0 || (f.bars.is_empty() && f.badge_snow <= 0.0) {
        return badge_lines(card, layer);
    }
    let frame = f.clone();
    layer = layer.child(full().child(paint(move |b| {
        bars(b, &frame.bars, frame.sw, frame.h);
    })));
    if f.badge_snow > 0.0 {
        let noise = split_noise(card.split, f.sw);
        let (sw, h, step) = (f.sw, f.h, f.slow.noise);
        layer = layer.child(full().opacity(f.badge_snow.min(1.0)).child(paint(move |b| {
            noise_frame(b, (0.0, 0.0, sw, h), [8.0; 4], step, &noise);
        })));
    }
    badge_lines(card, layer)
}

fn badge_lines(card: &Card, layer: Div) -> Div {
    let f = card.f.clone();
    if f.badge_o <= 0.0 {
        return layer;
    }
    let (sw, h, y) = (f.sw, f.h, f.slow.scan_y);
    layer
        .opacity(f.badge_o)
        .transform(
            gpui::ElementTransform::translate(px(f.dx), px(f.dy))
                .then_rotate_degrees(f.rot)
                .then_scale_xy(f.sx * f.shrink, f.sy * f.shrink)
                .origin(px(sw / 2.0), gpui::relative(0.5)),
        )
        .child(full().opacity(0.16).child(paint(move |b| {
            scan_band(b, 0.0, sw, h, y);
        })))
        .child(full().child(paint(move |b| scanlines(b, 0.0, sw, h, true))))
}

const TYPE_CHAR_MS: f32 = 16.0;
const TYPE_MAX_MS: f32 = 620.0;
const CARET_AFTER_MS: f32 = 900.0;
const CARET_BLINK_MS: f32 = 150.0;

pub fn typed(
    card: &Card,
    window: &mut Window,
    column: Div,
    words: &Words,
    color: u32,
    title: &str,
    body: &[String],
) -> Div {
    let total: usize = body.iter().map(|line| line.chars().count()).sum();
    let duration = (TYPE_CHAR_MS * total as f32).min(TYPE_MAX_MS);
    let clock = words.clock;
    let mut left = (total as f32 * (clock / duration.max(1.0)).clamp(0.0, 1.0)).round() as usize;
    let blinking = clock >= 0.0
        && clock < duration + CARET_AFTER_MS
        && (clock < duration || ((clock - duration) / CARET_BLINK_MS).floor() as i64 % 2 == 1);
    let shown = (title.chars().count() as f32 * words.typed).round() as usize;
    let title: String = title.chars().take(shown).collect();
    let caret = |x: f32, y: f32| {
        div()
            .absolute()
            .left(px(x + 1.0))
            .top(px(y))
            .w(px(7.0))
            .h(px(13.0))
            .bg(col(color, 1.0))
    };
    let first_caret =
        (clock < 0.0).then(|| width(window, &title, words.size, FontWeight::SEMIBOLD));
    let mut first = card
        .fringed(title, words.size, 22.0, FontWeight::SEMIBOLD, color)
        .top(px(words.y[0]));
    if let Some(x) = first_caret {
        first = first.child(caret(x, 5.0));
    }
    let mut second = div()
        .relative()
        .top(px(words.y[1]))
        .flex()
        .flex_col()
        .flex_none();
    let mut placed = !blinking;
    for (i, line) in body.iter().enumerate() {
        let count = line.chars().count();
        let part: String = line.chars().take(left).collect();
        let here = !placed && (left <= count || i == body.len() - 1);
        left = left.saturating_sub(count);
        let x = here.then(|| width(window, &part, 13.0, FontWeight::NORMAL));
        let mut row = card.fringed(part, 13.0, 17.0, FontWeight::NORMAL, 0xc3c5cc);
        if let Some(x) = x {
            placed = true;
            row = row.child(caret(x, 2.0));
        }
        second = second.child(row);
    }
    column.child(first).child(second)
}
