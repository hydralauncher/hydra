use std::sync::Arc;

use gpui::{
    Background, Bounds, ContentMask, Corners, Edges, FillOptions, FillRule, IntoElement, PaintQuad,
    PathBuilder, PathStyle, Pixels, Point, RenderImage, Rgba, Styled, Window, canvas, point, px,
    size,
};

pub type Rect = (f32, f32, f32, f32);
pub type Points = Vec<(f32, f32)>;

pub fn col(rgb: u32, alpha: f32) -> Rgba {
    gpui::rgba((rgb << 8) | (alpha.clamp(0.0, 1.0) * 255.0).round() as u32)
}

pub fn down(top: Rgba, bottom: Rgba) -> Background {
    gpui::linear_gradient(
        180.0,
        gpui::linear_color_stop(top, 0.0),
        gpui::linear_color_stop(bottom, 1.0),
    )
    .color_space(gpui::ColorSpace::Srgb)
}

pub fn across(left: Rgba, right: Rgba) -> Background {
    gpui::linear_gradient(
        90.0,
        gpui::linear_color_stop(left, 0.0),
        gpui::linear_color_stop(right, 1.0),
    )
    .color_space(gpui::ColorSpace::Srgb)
}

pub fn paint(draw: impl FnOnce(&mut Brush) + 'static) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            draw(&mut Brush {
                origin: bounds.origin,
                window,
            })
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

pub struct Brush<'a> {
    origin: Point<Pixels>,
    window: &'a mut Window,
}

impl Brush<'_> {
    fn point(&self, p: (f32, f32)) -> Point<Pixels> {
        point(self.origin.x + px(p.0), self.origin.y + px(p.1))
    }

    pub fn bounds(&self, r: Rect) -> Bounds<Pixels> {
        Bounds {
            origin: self.point((r.0, r.1)),
            size: size(px(r.2.max(0.0)), px(r.3.max(0.0))),
        }
    }

    pub fn scale(&self) -> f32 {
        self.window.scale_factor()
    }

    pub fn rect(&mut self, r: Rect, color: impl Into<Background>) {
        self.round(r, [0.0; 4], color);
    }

    pub fn round(&mut self, r: Rect, radii: [f32; 4], color: impl Into<Background>) {
        if r.2 <= 0.0 || r.3 <= 0.0 {
            return;
        }
        let background: Background = color.into();
        let quad = PaintQuad::new(self.bounds(r))
            .background(background)
            .corner_radii(corners(radii));
        self.window.paint_quad(quad);
    }

    pub fn masked(&mut self, r: Rect, fade_left: f32, draw: impl FnOnce(&mut Brush)) {
        let mask = ContentMask {
            bounds: self.bounds(r),
            fade_out: Edges {
                top: px(0.0),
                right: px(0.0),
                bottom: px(0.0),
                left: px(fade_left),
            },
            fade_start: Edges::default(),
        };
        let origin = self.origin;
        self.window
            .with_content_mask(Some(mask), |window| draw(&mut Brush { origin, window }));
    }

    pub fn polygons(&mut self, polygons: &[Points], color: Rgba) {
        let mut builder = PathBuilder::fill().with_style(PathStyle::Fill(
            FillOptions::default().with_fill_rule(FillRule::NonZero),
        ));
        let mut any = false;
        for points in polygons.iter().filter(|p| p.len() > 2) {
            builder.move_to(self.point(points[0]));
            for &p in &points[1..] {
                builder.line_to(self.point(p));
            }
            builder.close();
            any = true;
        }
        if any && let Ok(path) = builder.build() {
            self.window.paint_path(path, color);
        }
    }

    pub fn polygon(&mut self, points: &[(f32, f32)], color: Rgba) {
        self.polygons(std::slice::from_ref(&points.to_vec()), color);
    }

    pub fn stroke(&mut self, lines: &[Points], closed: bool, width: f32, color: Rgba) {
        if width <= 0.0 || color.alpha <= 0.0 {
            return;
        }
        let mut builder = PathBuilder::stroke(px(width));
        let mut any = false;
        for points in lines.iter().filter(|p| p.len() > 1) {
            builder.move_to(self.point(points[0]));
            for &p in &points[1..] {
                builder.line_to(self.point(p));
            }
            if closed {
                builder.close();
            }
            any = true;
        }
        if any && let Ok(path) = builder.build() {
            self.window.paint_path(path, color);
        }
    }

    pub fn picture(&mut self, shown: Rect, image: Rect, radii: [f32; 4], data: &Arc<RenderImage>) {
        if shown.2 <= 0.0 || shown.3 <= 0.0 {
            return;
        }
        let shown = self.bounds(shown);
        let image = self.bounds(image);
        let _ = self
            .window
            .paint_image(shown, image, corners(radii), 0.0, data.clone(), 0, false);
    }

    pub fn photo(&mut self, shown: Rect, image: Rect, radii: [f32; 4], data: &Arc<RenderImage>) {
        let scale = self.window.scale_factor();
        let data = super::textures::fitted(data, image.2 * scale, image.3 * scale);
        self.picture(shown, image, radii, &data);
    }

    pub fn split_photo(
        &mut self,
        shown: Rect,
        image: Rect,
        radii: [f32; 4],
        data: &Arc<RenderImage>,
        split: f32,
    ) {
        let scale = self.scale();
        let shift = (split * scale).round().max(0.0);
        if shift < 1.0 {
            return self.photo(shown, image, radii, data);
        }
        if shown.2 <= 0.0 || shown.3 <= 0.0 {
            return;
        }
        let side = |value: f32| (value * scale).round().max(1.0) as u32;
        let cut = super::textures::Cut {
            left: ((shown.0 - image.0) * scale).round() as i32,
            top: ((shown.1 - image.1) * scale).round() as i32,
            image: (side(image.2), side(image.3)),
            shown: (side(shown.2), side(shown.3)),
            radii: radii.map(|radius| (radius * scale).round() as u32),
        };
        if let Some(texture) = super::textures::split(data, &cut, shift as u32) {
            let margin = shift / scale;
            let wide = (shown.0 - margin, shown.1, shown.2 + 2.0 * margin, shown.3);
            self.image(wide, &texture);
        }
    }

    pub fn split_image(&mut self, r: Rect, data: &Arc<RenderImage>, split: f32) {
        self.split_photo(r, r, [0.0; 4], data, split);
    }

    pub fn image(&mut self, r: Rect, data: &Arc<RenderImage>) {
        self.picture(r, r, [0.0; 4], data);
    }

    pub fn cover(&mut self, r: Rect, radius: f32, zoom: f32, data: &Arc<RenderImage>) {
        self.photo(r, cover_rect(r, zoom, data), [radius; 4], data);
    }
}

fn corners(radii: [f32; 4]) -> Corners<Pixels> {
    Corners {
        top_left: px(radii[0]),
        top_right: px(radii[1]),
        bottom_right: px(radii[2]),
        bottom_left: px(radii[3]),
    }
}

pub fn cover_rect(r: Rect, zoom: f32, data: &RenderImage) -> Rect {
    let size = data.size(0);
    let (iw, ih) = (
        (size.width.0 as f32).max(1.0),
        (size.height.0 as f32).max(1.0),
    );
    let k = (r.2 / iw).max(r.3 / ih) * zoom;
    let (w, h) = (iw * k, ih * k);
    (r.0 + (r.2 - w) / 2.0, r.1 + (r.3 - h) / 2.0, w, h)
}

pub fn rounded(r: Rect, radius: f32) -> Points {
    let radius = radius.min(r.2 / 2.0).min(r.3 / 2.0).max(0.0);
    const STEPS: usize = 6;
    let centers = [
        (r.0 + r.2 - radius, r.1 + radius, -90.0_f32),
        (r.0 + r.2 - radius, r.1 + r.3 - radius, 0.0),
        (r.0 + radius, r.1 + r.3 - radius, 90.0),
        (r.0 + radius, r.1 + radius, 180.0),
    ];
    let mut points = vec![(r.0 + radius, r.1)];
    for (cx, cy, from) in centers {
        for i in 0..=STEPS {
            let a = (from + 90.0 * i as f32 / STEPS as f32).to_radians();
            points.push((cx + a.cos() * radius, cy + a.sin() * radius));
        }
    }
    points
}

fn half(points: &[(f32, f32)], inside: impl Fn((f32, f32)) -> f32) -> Points {
    let mut out = Vec::with_capacity(points.len() + 2);
    for (i, &a) in points.iter().enumerate() {
        let b = points[(i + 1) % points.len()];
        let (da, db) = (inside(a), inside(b));
        if da >= 0.0 {
            out.push(a);
        }
        if (da >= 0.0) != (db >= 0.0) {
            let k = da / (da - db);
            out.push((a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k));
        }
    }
    out
}

pub fn clip(subject: &[(f32, f32)], convex: &[(f32, f32)]) -> Points {
    let mut points = subject.to_vec();
    for (i, &a) in convex.iter().enumerate() {
        let b = convex[(i + 1) % convex.len()];
        if points.is_empty() {
            break;
        }
        if (b.0 - a.0).abs() + (b.1 - a.1).abs() < 1e-4 {
            continue;
        }
        points = half(&points, |p| {
            (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0)
        });
    }
    points
}

pub fn dashes(
    line: &[(f32, f32)],
    closed: bool,
    units: Option<f32>,
    dash: f32,
    gap: f32,
    offset: f32,
) -> Vec<Points> {
    let mut points = line.to_vec();
    if closed && !points.is_empty() {
        points.push(points[0]);
    }
    let length = |a: (f32, f32), b: (f32, f32)| (b.0 - a.0).hypot(b.1 - a.1);
    let total: f32 = points.windows(2).map(|s| length(s[0], s[1])).sum();
    let unit = units.map(|units| total / units).unwrap_or(1.0);
    let period = (dash + gap) * unit;
    if period <= 0.0 || total <= 0.0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut start = -(offset * unit).rem_euclid(period);
    while start < total {
        let (from, to) = (start.max(0.0), (start + dash * unit).min(total));
        start += period;
        if to <= from {
            continue;
        }
        let mut piece = Vec::new();
        let mut walked = 0.0;
        for s in points.windows(2) {
            let len = length(s[0], s[1]);
            let end = walked + len;
            if end >= from && walked <= to && len > 0.0 {
                let at = |d: f32| {
                    let k = ((d - walked) / len).clamp(0.0, 1.0);
                    (
                        s[0].0 + (s[1].0 - s[0].0) * k,
                        s[0].1 + (s[1].1 - s[0].1) * k,
                    )
                };
                if piece.is_empty() {
                    piece.push(at(from));
                }
                piece.push(at(to.min(end)));
            }
            walked = end;
        }
        out.push(piece);
    }
    out
}

pub fn ring(brush: &mut Brush, side: f32, degrees: f32, stops: &[(u32, f32)]) {
    const BANDS: usize = 48;
    const OVERLAP: f32 = 1.0;
    let outer = rounded((0.0, 0.0, side, side), 8.0);
    let inner = rounded((3.0, 3.0, side - 6.0, side - 6.0), 5.0);
    let (sin, cos) = degrees.to_radians().sin_cos();
    let length = side * (sin.abs() + cos.abs());
    let along =
        |p: (f32, f32)| ((p.0 - side / 2.0) * sin - (p.1 - side / 2.0) * cos) / length + 0.5;
    let quads: Vec<Points> = (0..outer.len())
        .map(|i| {
            let j = (i + 1) % outer.len();
            vec![outer[i], outer[j], inner[j], inner[i]]
        })
        .collect();
    for band in 0..BANDS {
        let low = band as f32 / BANDS as f32;
        let high = (band + 1) as f32 / BANDS as f32;
        let pieces: Vec<Points> = quads
            .iter()
            .map(|quad| {
                let above = half(quad, |p| along(p) - low);
                half(&above, |p| high + OVERLAP / length - along(p))
            })
            .filter(|piece| piece.len() > 2)
            .collect();
        brush.polygons(&pieces, blend(stops, (low + high) / 2.0));
    }
}

fn blend(stops: &[(u32, f32)], t: f32) -> Rgba {
    col(blend_rgb(stops, t), 1.0)
}

pub fn blend_rgb(stops: &[(u32, f32)], t: f32) -> u32 {
    let channel = |c: u32, shift: u32| ((c >> shift) & 0xff) as f32;
    let mix = |a: u32, b: u32, k: f32| {
        let v = |shift| (channel(a, shift) + (channel(b, shift) - channel(a, shift)) * k).round();
        ((v(16) as u32) << 16) | ((v(8) as u32) << 8) | v(0) as u32
    };
    let mut previous = stops[0];
    for &stop in stops {
        if t <= stop.1 {
            let span = stop.1 - previous.1;
            let k = if span > 0.0 {
                (t - previous.1) / span
            } else {
                1.0
            };
            return mix(previous.0, stop.0, k.clamp(0.0, 1.0));
        }
        previous = stop;
    }
    previous.0
}
