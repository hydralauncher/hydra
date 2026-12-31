use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, BoxShadow, Div, ElementTransform, FontWeight, IntoElement, ParentElement,
    RenderImage, Styled, TextShadow, Window, div, point, prelude::FluentBuilder, px, relative,
};

use super::draw::{Brush, across, col, cover_rect, dashes, paint, ring, rounded};
use super::frame::{Clip, Frame, Say};
use super::math::hexagon;
use super::spec::{ERROR, Glyph, Spec};
use super::text::{clamp_two, label, number, single, width};
use super::textures::{self, Part};
use super::{classic, stage};
use crate::app;
use crate::notices::model::{Notice, Pictures};

const BRIGHT: u32 = 0xf0f1f7;
const SOFT: u32 = 0xc3c5cc;
const TRAY: u32 = 0x0e0f11;
const WELL: u32 = 0x0b0c0e;

pub struct Card<'a> {
    pub f: Rc<Frame>,
    pub spec: &'a Spec,
    pub notice: &'a Notice,
    pub pictures: &'a Pictures,
    pub scale: f32,
    pub split: f32,
}

pub fn at(x: f32, y: f32, w: f32, h: f32) -> Div {
    div()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(w.max(0.0)))
        .h(px(h.max(0.0)))
}

pub fn full() -> Div {
    div().absolute().top_0().left_0().size_full()
}

fn shaded(on: bool, text: impl Fn() -> Div) -> Div {
    let out = div().relative().flex_none();
    if !on {
        return out.child(text());
    }
    let ink = |y: f32, blur: f32| TextShadow::new(px(0.0), px(y), px(blur), col(WELL, 1.0));
    out.child(
        text()
            .absolute()
            .top_0()
            .left_0()
            .text_color(col(WELL, 0.0))
            .text_shadow(ink(1.0, 2.0)),
    )
    .child(text().text_shadow(ink(0.0, 4.0)))
}

pub fn shadow(rgb: u32, alpha: f32, y: f32, blur: f32, spread: f32) -> BoxShadow {
    BoxShadow {
        color: col(rgb, alpha).into(),
        offset: point(px(0.0), px(y)),
        blur_radius: px(blur / 2.0),
        spread_radius: px(spread),
        inset: false,
    }
}

impl Card<'_> {
    fn device(&self, logical: f32) -> u32 {
        ((logical * self.scale * 1.5 / 4.0).ceil() * 4.0).max(4.0) as u32
    }

    fn glyph(&self, glyph: Glyph, rgb: u32, side: f32) -> Arc<RenderImage> {
        textures::glyph(glyph.path(), rgb, self.device(side))
    }

    fn icon(&self, w: f32, h: f32, viewed: Arc<RenderImage>) -> Div {
        div()
            .relative()
            .flex_none()
            .w(px(w))
            .h(px(h))
            .child(paint(move |b| b.image((0.0, 0.0, w, h), &viewed)))
    }

    fn transform(&self, scale: f32, origin: f32) -> ElementTransform {
        let f = &self.f;
        ElementTransform::translate(px(f.dx), px(f.dy))
            .then_rotate_degrees(f.rot)
            .then_scale_xy(f.sx * scale, f.sy * scale)
            .origin(px(origin), relative(0.5))
    }

    pub fn build(&self, window: &mut Window) -> Div {
        let f = self.f.clone();
        let mut root = at(0.0, 0.0, 600.0, 220.0)
            .font_family(super::text::BODY)
            .text_color(col(BRIGHT, 1.0));
        root = root.child(self.behind());
        for row in &f.rows {
            root = root.child(self.row(window, row));
        }
        let mut wrapper = full();
        if f.shut > 0.0 {
            wrapper = wrapper.transform(
                ElementTransform::scale_xy(1.0 + 0.03 * f.shut, (1.0 - f.shut).max(0.03))
                    .origin(px(f.x0 + f.w / 2.0), px(110.0)),
            );
        }
        if f.card_o > 0.0 {
            if f.seal_o > 0.0 {
                wrapper = wrapper
                    .child(self.tray(window))
                    .child(self.seal())
                    .child(self.lap())
                    .when(self.spec.classic, |d| d.child(classic::badge(self)));
            }
            if f.snap_o > 0.0 {
                wrapper = wrapper.child(
                    at(f.x0, 110.0 - f.h / 2.0, f.w, f.h)
                        .rounded(px(8.0))
                        .bg(col(0xffffff, f.snap_o)),
                );
            }
            root = root.child(wrapper);
        }
        root.child(self.above())
    }

    fn behind(&self) -> Div {
        let f = self.f.clone();
        let mut layer = full();
        if f.glow_o > 0.0 {
            let glow = textures::glow(f.accent);
            let (x, s) = (f.glow_x, f.glow_s);
            layer = layer.child(full().opacity(f.glow_o).child(paint(move |b| {
                let r = 130.0 * s;
                b.image((x - r, 110.0 - r, 2.0 * r, 2.0 * r), &glow);
            })));
        }
        for &(scale, o) in &f.ripples {
            layer = layer.child(
                at(f.seal_x, 110.0 - f.sh / 2.0, f.sw, f.sh)
                    .rounded(px(8.0))
                    .border(px(1.5))
                    .border_color(col(BRIGHT, o))
                    .transform(ElementTransform::scale(scale)),
            );
        }
        for shard in &f.shards {
            let color = col(shard.color, shard.o);
            layer = layer.child(
                at(f.glow_x, 109.0, shard.len, shard.h)
                    .rounded(px(1.0))
                    .bg(color)
                    .transform(
                        ElementTransform::translate(px(shard.x), px(shard.y))
                            .then_rotate_degrees(shard.deg)
                            .origin(px(0.0), relative(0.5)),
                    ),
            );
        }
        let rings = f.clone();
        layer.child(paint(move |b| {
            let cx = rings.seal_x + rings.sw / 2.0;
            for ((k, o), color, width) in [
                (rings.ring1, rings.light, 1.5),
                (rings.ring2, rings.accent, 1.0),
            ] {
                if o > 0.0 {
                    let side = 100.0 * k;
                    let line = rounded((cx - side / 2.0, 110.0 - side / 2.0, side, side), 11.0 * k);
                    b.stroke(&[line], true, width * k, col(color, o));
                }
            }
            for arc in &rings.arcs {
                let line = arc.points.iter().map(|p| (cx + p.0, 110.0 + p.1)).collect();
                b.stroke(&[line], false, arc.width, col(arc.color, arc.o));
            }
        }))
    }

    fn row(&self, window: &mut Window, row: &super::frame::Row) -> AnyElement {
        let Some(rival) = self.notice.rivals.get(row.rival) else {
            return div().into_any_element();
        };
        let picture = self.pictures.rivals.get(row.rival).cloned().flatten();
        let person = self.glyph(Glyph::User, BRIGHT, 16.0);
        let digits = row.from.max(row.to).to_string().len() as f32 + 1.0;
        let number_w = digits * 10.5 + 2.0;
        let name = single(
            window,
            &rival.name,
            14.0,
            FontWeight::MEDIUM,
            row.w - 6.0 - 14.0 - 22.0 - 20.0 - number_w - 2.0,
        );
        at(row.x, row.y, row.w, 34.0)
            .opacity(row.o)
            .child(
                full()
                    .rounded(px(8.0))
                    .bg(col(TRAY, 1.0))
                    .border_1()
                    .border_color(col(0xffffff, 0.12))
                    .shadow(vec![shadow(0x000000, 0.36, 6.0, 18.0, 0.0)]),
            )
            .child(
                full()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .pl(px(7.0))
                    .pr(px(15.0))
                    .child(
                        div()
                            .relative()
                            .flex_none()
                            .size(px(22.0))
                            .child(paint(move |b| match &picture {
                                Some(picture) => b.cover((0.0, 0.0, 22.0, 22.0), 4.0, 1.0, picture),
                                None => {
                                    b.round((0.0, 0.0, 22.0, 22.0), [4.0; 4], col(0xffffff, 0.1));
                                    b.image((3.0, 3.0, 16.0, 16.0), &person);
                                }
                            })),
                    )
                    .child(
                        label(14.0, 20.0, FontWeight::MEDIUM, col(SOFT, 1.0))
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .child(name),
                    )
                    .child(
                        div().h(px(22.0)).flex_none().overflow_hidden().child(
                            number(16.0, 22.0, FontWeight::SEMIBOLD, col(SOFT, 1.0))
                                .relative()
                                .top(px(row.ny))
                                .flex()
                                .flex_col()
                                .items_end()
                                .child(div().h(px(22.0)).child(format!("#{}", row.from)))
                                .child(div().h(px(22.0)).child(format!("#{}", row.to))),
                        ),
                    ),
            )
            .into_any_element()
    }

    fn tray(&self, window: &mut Window) -> Div {
        let f = self.f.clone();
        let top = 110.0 - f.h / 2.0;
        let mut inner = at(0.0, 0.0, f.w, f.h);
        inner = inner.child(self.backdrop());
        if self.spec.classic && f.glass_o > 0.0 {
            inner = inner.child(classic::glass(self));
        }
        for &(x, y, o) in &f.dots {
            inner = inner.child(at(x, y, 7.0, 7.0).rounded_full().bg(col(BRIGHT, o)));
        }
        inner = inner.child(self.words(window));
        inner = self.columns(window, inner);
        inner = inner.child(self.sheen());
        let lead = f.lead_o;
        at(f.seal_x, top, f.tray_w, f.h)
            .opacity(f.seal_o)
            .transform(self.transform(f.shrink, f.sw / 2.0))
            .child(
                full()
                    .rounded(px(8.0))
                    .bg(col(TRAY, 1.0))
                    .shadow(vec![shadow(0x000000, 0.46, 10.0, 28.0, 0.0)]),
            )
            .child(full().overflow_hidden().child(inner))
            .child(
                full()
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(col(f.edge.0, f.edge.1)),
            )
            .when(lead > 0.0, |d| {
                d.child(
                    at(f.tray_w - 3.0, 0.0, 3.0, f.h)
                        .rounded(px(2.0))
                        .bg(col(f.light, lead))
                        .shadow(vec![shadow(f.accent, lead, 0.0, 14.0, 2.0)]),
                )
            })
    }

    fn backdrop(&self) -> Div {
        let f = self.f.clone();
        let mut layer = full();
        let art = self.pictures.art.clone().filter(|_| self.spec.platinum());
        if let Some(art) = art
            && f.art_o > 0.0
        {
            let height = if self.spec.classic { 191.0 } else { 110.0 };
            let split = self.split;
            let frame = f.clone();
            layer = layer.child(full().opacity(f.art_o).child(paint(move |b| {
                let x = frame.w - 340.0;
                let y = (88.0 - height) * frame.slow.art_y;
                let shown = (x, 0.0, 340.0, frame.h);
                let image = cover_rect((x, y, 340.0, height), 1.0, &art);
                let radius = 8.0;
                b.masked(shown, 306.0, |b| {
                    b.split_photo(shown, image, [0.0, radius, radius, 0.0], &art, split);
                });
            })));
        }
        if self.spec.tier > 0 && !self.spec.classic {
            let frame = f.clone();
            let tier = self.spec.tier;
            let done = f.done;
            layer = layer.child(full().child(paint(move |b| {
                let (w, h, sw) = (frame.tray_w, frame.h, frame.w);
                let left = [8.0, 0.0, 0.0, 8.0];
                if tier == 3 && done {
                    let mid = sw * 0.55;
                    b.round(
                        (0.0, 0.0, mid, h),
                        left,
                        across(col(0x0a4f52, 0.92), col(0x0a4f52, 0.35)),
                    );
                    b.round(
                        (mid, 0.0, sw - mid, h),
                        [0.0, 8.0, 8.0, 0.0],
                        across(col(0x0a4f52, 0.35), col(TRAY, 0.35)),
                    );
                    let _ = w;
                } else {
                    let (alpha, reach) = if tier == 1 { (0.2, 0.58) } else { (0.24, 0.62) };
                    b.round(
                        (0.0, 0.0, sw * reach, h),
                        left,
                        across(col(frame.accent, alpha), col(frame.accent, 0.0)),
                    );
                }
            })));
        }
        if f.dither {
            let textures: Vec<_> = (0..3)
                .map(|i| textures::dither(f.accent, i, f.h.ceil() as u32))
                .collect();
            let (sw, h) = (f.sw, f.h.ceil());
            layer = layer.child(full().opacity(0.17).child(paint(move |b| {
                for (i, texture) in textures.iter().enumerate() {
                    b.image((sw + 48.0 * i as f32, 0.0, 48.0, h), texture);
                }
            })));
        }
        if !f.copper.is_empty() {
            let frame = f.clone();
            layer = layer.child(full().child(paint(move |b| classic::copper(b, &frame))));
        }
        layer
    }

    fn lines(&self, say: Say) -> (String, String) {
        let notice = self.notice;
        let game = notice.game.as_deref().unwrap_or_default().to_owned();
        match say {
            Say::Headline => notice
                .headline
                .as_ref()
                .map(|h| (h.title.to_string(), h.body.to_string()))
                .unwrap_or_default(),
            Say::Lines => (
                notice.lines.title.to_string(),
                notice.lines.body.to_string(),
            ),
            Say::Counting => (
                game,
                app::tr_or("notices.achievements_unlocked", "Achievements unlocked").to_string(),
            ),
            Say::Platinum => (app::tr_or("notices.platinum", "Platinum").to_string(), game),
        }
    }

    fn words(&self, window: &mut Window) -> Div {
        let f = self.f.clone();
        let mut layer = at(f.text_x + f.txt_x, 0.0, f.w, f.h).opacity(f.txt_o);
        if f.txt_o <= 0.0 {
            return layer;
        }
        let column_extra = if self.spec.rarity {
            let unit = app::tr_or("notices.of_players", "of players");
            (width(window, &unit, 12.0, FontWeight::NORMAL) - 62.0).max(0.0)
        } else {
            0.0
        };
        for words in &f.words {
            let mut words = *words;
            if matches!(words.say, Say::Headline | Say::Lines) {
                words.w -= column_extra;
            }
            let words = &words;
            let (title, body) = self.lines(words.say);
            let color = if words.bright {
                self.spec.look().light
            } else {
                BRIGHT
            };
            let eye = words
                .eye
                .then(|| textures::glyph(EYE, SOFT, self.device(15.0)));
            let room = words.w - if words.eye { 21.0 } else { 0.0 };
            let title = single(window, &title, words.size, FontWeight::SEMIBOLD, room);
            let body = clamp_two(window, &body, 13.0, FontWeight::NORMAL, words.w);
            let mut column = at(0.0, 0.0, words.w, f.h)
                .flex()
                .flex_col()
                .justify_center();
            if self.spec.classic {
                column = classic::typed(self, window, column, words, color, &title, &body);
            } else {
                let first = div()
                    .relative()
                    .top(px(words.y[0]))
                    .h(px(22.0))
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(6.0))
                    .opacity(words.o[0])
                    .when_some(eye, |d, eye| d.child(self.icon(15.0, 15.0, eye)))
                    .child(self.fringed(title, words.size, 22.0, FontWeight::SEMIBOLD, color));
                let mut second = div()
                    .relative()
                    .top(px(words.y[1]))
                    .flex()
                    .flex_col()
                    .flex_none()
                    .opacity(words.o[1]);
                for line in body {
                    second = second.child(self.fringed(line, 13.0, 17.0, FontWeight::NORMAL, SOFT));
                }
                column = column.child(first).child(second);
            }
            layer = layer.child(column);
        }
        layer
    }

    pub fn fringed(
        &self,
        text: String,
        size: f32,
        line: f32,
        weight: FontWeight,
        color: u32,
    ) -> Div {
        let write = move |color| label(size, line, weight, color).child(text.clone());
        self.ghosted(&write)
            .h(px(line))
            .child(shaded(self.spec.classic, || write(col(color, 1.0))))
    }

    fn ghosted(&self, text: impl Fn(gpui::Rgba) -> Div) -> Div {
        let mut out = div().relative().flex_none();
        if self.split > 0.3 {
            for (dx, tint) in [(-self.split, 0xff0000), (self.split, 0x00ffff)] {
                out = out.child(text(col(tint, 0.9)).absolute().top_0().left(px(dx)));
            }
        }
        out
    }

    fn columns(&self, window: &mut Window, mut inner: Div) -> Div {
        let f = self.f.clone();
        let right = f.w - f.end_r;
        if self.spec.points.is_some() && f.pts_o > 0.0 {
            let mark = textures::mark(Part::Whole, Some(f.light), self.device(17.0));
            inner = inner.child(
                at(f.end_x, 0.0, right, f.h)
                    .opacity(f.pts_o)
                    .flex()
                    .justify_end()
                    .items_center()
                    .gap(px(5.0))
                    .child(self.icon(17.0, 15.0, mark))
                    .child(shaded(self.spec.classic, || {
                        number(16.0, 22.0, FontWeight::SEMIBOLD, col(f.light, 1.0))
                            .child(format!("+{}", f.pts))
                    })),
            );
        }
        if let Some(rarity) = self.notice.rarity.clone().filter(|_| self.spec.rarity)
            && f.rar_o > 0.0
        {
            inner = inner.child(
                at(0.0, f.rar_y, right, f.h)
                    .opacity(f.rar_o)
                    .flex()
                    .flex_col()
                    .justify_center()
                    .items_end()
                    .child(shaded(self.spec.classic, || {
                        number(18.0, 21.0, FontWeight::SEMIBOLD, col(f.light, 1.0))
                            .child(rarity.clone())
                    }))
                    .child(shaded(self.spec.classic, || {
                        label(12.0, 15.0, FontWeight::NORMAL, col(SOFT, 1.0))
                            .child(app::tr_or("notices.of_players", "of players"))
                    })),
            );
        }
        if f.end_o > 0.0 {
            let mut end = at(f.end_x, 0.0, right, f.h)
                .opacity(f.end_o)
                .flex()
                .justify_end()
                .items_center()
                .gap(px(10.0));
            if self.spec.percent.is_some() {
                end = end.child(self.ring_gauge());
            }
            if !f.roll.is_empty() {
                end = end.child(self.roll(window));
            }
            if self.spec.thumb
                && let Some(thumb) = self.pictures.thumb.clone()
            {
                end = end.child(div().relative().flex_none().size(px(40.0)).child(paint(
                    move |b| b.cover((0.0, 0.0, 40.0, 40.0), 4.0, 1.0, &thumb),
                )));
            }
            if let Some(glyph) = self.spec.glyph {
                let (color, alpha) = if self.spec.err {
                    (ERROR, 1.0)
                } else {
                    (BRIGHT, 0.72)
                };
                let image = self.glyph(glyph, color, 22.0);
                end = end.child(self.icon(22.0, 22.0, image).opacity(alpha));
            }
            inner = inner.child(end);
        }
        if !f.stripes.is_empty() {
            let split = self.split;
            let frame = f.clone();
            inner = inner.child(full().child(paint(move |b| classic::stripes(b, &frame, split))));
        }
        inner
    }

    fn ring_gauge(&self) -> Div {
        let f = self.f.clone();
        let (arc, accent) = (f.arc, f.accent);
        div()
            .relative()
            .flex_none()
            .size(px(40.0))
            .child(paint(move |b| {
                let circle = |portion: f32| -> Vec<(f32, f32)> {
                    let steps = (64.0 * portion).ceil().max(1.0) as usize;
                    (0..=steps)
                        .map(|i| {
                            let a = (portion * i as f32 / steps as f32) * std::f32::consts::TAU
                                - std::f32::consts::FRAC_PI_2;
                            (20.0 + a.cos() * 17.0, 20.0 + a.sin() * 17.0)
                        })
                        .collect()
                };
                b.stroke(&[circle(1.0)], false, 2.5, col(0xffffff, 0.14));
                if arc > 0.0 {
                    let line = circle(arc.min(1.0));
                    for end in [line.first(), line.last()].into_iter().flatten() {
                        b.round(
                            (end.0 - 1.25, end.1 - 1.25, 2.5, 2.5),
                            [1.25; 4],
                            col(accent, 1.0),
                        );
                    }
                    b.stroke(&[line], false, 2.5, col(accent, 1.0));
                }
            }))
            .child(full().flex().items_center().justify_center().child(shaded(
                self.spec.classic,
                || {
                    number(13.0, 16.0, FontWeight::SEMIBOLD, col(BRIGHT, 1.0))
                        .child(self.f.pct.to_string())
                },
            )))
    }

    fn roll(&self, _window: &mut Window) -> Div {
        let f = &self.f;
        let size = if self.spec.ach { 30.0 } else { 22.0 };
        let counter = |color| {
            let mut rows = div()
                .relative()
                .top(px(f.roll_y))
                .flex()
                .flex_col()
                .items_end();
            for value in &f.roll {
                let text = if self.spec.hash {
                    format!("#{value}")
                } else {
                    value.to_string()
                };
                rows = rows.child(div().h(px(34.0)).child(text));
            }
            number(size, 34.0, FontWeight::BOLD, color)
                .h(px(34.0))
                .overflow_hidden()
                .child(rows)
        };
        let raise = if self.spec.tail.is_some() { -2.5 } else { 0.0 };
        let mut out = div().flex().flex_none().items_start().gap(px(2.0)).child(
            self.ghosted(counter)
                .child(shaded(self.spec.classic, || counter(col(f.light, 1.0))))
                .top(px(raise)),
        );
        if let Some(tail) = self.spec.tail {
            let total =
                |color| number(15.0, 34.0, FontWeight::SEMIBOLD, color).child(format!("/{tail}"));
            out = out.child(
                self.ghosted(total)
                    .child(shaded(self.spec.classic, || total(col(SOFT, 1.0))))
                    .top(px(size * 0.17)),
            );
        }
        out
    }

    fn sheen(&self) -> Div {
        let f = self.f.clone();
        let mut layer = full();
        if f.shine_o > 0.0 {
            let texture = textures::shine(f.h.ceil() as u32 + 20);
            let frame = f.clone();
            layer = layer.child(full().child(paint(move |b| {
                let skew = (22.0_f32).to_radians().tan();
                let width = (70.0 + 160.0 * skew).ceil();
                let image = (frame.shine_x - 80.0 * skew, -20.0, width, frame.h + 20.0);
                b.picture((0.0, 0.0, frame.tray_w, frame.h), image, [8.0; 4], &texture);
            })));
        }
        layer
    }

    fn seal(&self) -> Div {
        let f = self.f.clone();
        let (sw, sh) = (f.sw, f.sh);
        let mut seal = at(f.seal_x, 110.0 - sh / 2.0, sw, sh)
            .opacity(f.seal_o)
            .transform(self.transform(f.kick, sw / 2.0));
        if self.spec.tier > 0 {
            seal = seal.child(self.metal());
        }
        let mut face = full().transform(ElementTransform::scale_xy(f.face_sx, 1.0));
        if f.show_mark {
            face = face.child(self.mark());
        }
        if f.show_pic
            && let Some(picture) = self.pictures.picture.clone()
        {
            face = face.child(self.portrait(picture));
        }
        if !f.tiles.is_empty()
            && let Some(picture) = self.pictures.picture.clone()
        {
            face = face.child(self.tiles(picture));
        }
        if f.second
            && let Some(symbol) = self.spec.symbol
        {
            let (ground, alpha, fill) = if self.spec.err {
                (ERROR, 0.16, ERROR)
            } else {
                (0xffffff, 0.1, BRIGHT)
            };
            let image = self.glyph(symbol, fill, 30.0);
            face = face.child(full().child(paint(move |b| {
                b.round(
                    (8.0, 8.0, sw - 16.0, sh - 16.0),
                    [4.0; 4],
                    col(ground, alpha),
                );
                b.image(((sw - 30.0) / 2.0, (sh - 30.0) / 2.0, 30.0, 30.0), &image);
            })));
        }
        if f.second && self.spec.fan > 0 {
            for (i, picture) in self.pictures.fan.iter().take(3).enumerate() {
                let fan = f.fan[i];
                let picture = picture.clone();
                face = face.child(
                    at(15.0, 15.0, 42.0, 42.0)
                        .transform(
                            ElementTransform::translate(px(fan.dx), px(fan.dy))
                                .then_rotate_degrees(fan.deg),
                        )
                        .child(
                            at(-1.5, -1.5, 45.0, 45.0)
                                .rounded(px(5.5))
                                .bg(col(TRAY, 1.0)),
                        )
                        .child(full().child(paint(move |b| {
                            b.cover((0.0, 0.0, 42.0, 42.0), 4.0, 1.0, &picture)
                        }))),
                );
            }
        }
        seal = seal.child(face);
        if f.flash > 0.0 {
            seal = seal.child(full().rounded(px(8.0)).bg(col(0xffffff, f.flash)));
        }
        seal
    }

    fn metal(&self) -> Div {
        let f = self.f.clone();
        let classic = self.spec.classic;
        let tone = if f.done || self.spec.platinum() {
            if f.done {
                self.spec.look()
            } else {
                &super::spec::TIERS[2]
            }
        } else {
            self.spec.look()
        };
        let well = (f.done && !classic).then(textures::well);
        let (light, accent, dark) = (tone.light, tone.accent, tone.dark);
        let (scale, split) = (self.scale, self.split);
        full()
            .transform(ElementTransform::scale(f.shrink))
            .child(paint(move |b| {
                let side = f.sw;
                match &well {
                    Some(well) => {
                        b.picture(
                            (3.0, 3.0, side - 6.0, side - 6.0),
                            (3.0, 3.0, side - 6.0, side - 6.0),
                            [5.0; 4],
                            well,
                        );
                    }
                    None => b.round((3.0, 3.0, side - 6.0, side - 6.0), [5.0; 4], col(WELL, 1.0)),
                }
                let stops: &[(u32, f32)] = if classic {
                    &[
                        (light, 0.0),
                        (light, 0.24),
                        (accent, 0.24),
                        (accent, 0.72),
                        (dark, 0.72),
                        (dark, 1.0),
                    ]
                } else {
                    &[
                        (light, 0.0),
                        (accent, 0.32),
                        (dark, 0.56),
                        (accent, 0.74),
                        (light, 1.0),
                    ]
                };
                if classic {
                    let image = textures::ring(side, scale, f.slow.metal_angle, stops);
                    b.split_image((0.0, 0.0, side, side), &image, split);
                } else {
                    ring(b, side, f.slow.metal_angle, stops);
                }
            }))
    }

    fn mark(&self) -> Div {
        let f = self.f.clone();
        let width = f.mark_w;
        let height = width * 49.0 / 55.0;
        let fill = if self.spec.classic {
            None
        } else if self.spec.tier > 0 {
            Some(if f.done {
                self.spec.look().light
            } else if self.spec.platinum() {
                super::spec::TIERS[2].light
            } else {
                self.spec.look().light
            })
        } else {
            Some(0xffffff)
        };
        let raster = self.device(width);
        let split = self.split;
        let mut mark = at((f.sw - width) / 2.0, (f.sh - height) / 2.0, width, height);
        if f.mark_rot != 0.0 {
            mark = mark.transform(ElementTransform::identity().then_rotate_degrees(f.mark_rot));
        }
        if f.body_o > 0.0 {
            let body = textures::mark(Part::Body, fill, raster);
            mark = mark.child(full().opacity(f.body_o).child(paint(move |b| {
                b.split_image((0.0, 0.0, width, height), &body, split);
            })));
        }
        let unit = width / 55.0;
        for (i, head) in f.heads.iter().enumerate() {
            if head.o <= 0.0 {
                continue;
            }
            let image = textures::mark(Part::Head(i), fill, raster);
            let (dx, dy) = (head.dx * unit, head.dy * unit);
            mark = mark.child(full().opacity(head.o).child(paint(move |b| {
                b.split_image((dx, dy, width, height), &image, split);
            })));
        }
        mark
    }

    fn portrait(&self, picture: Arc<RenderImage>) -> Div {
        let f = self.f.clone();
        let (sw, sh) = (f.sw, f.sh);
        let inset = if self.spec.tier > 0 { 3.0 } else { 8.0 };
        let radius = if self.spec.tier > 0 { 5.0 } else { 4.0 };
        let shown = (inset, inset, sw - 2.0 * inset, sh - 2.0 * inset);
        let mut layer = full();
        if self.spec.halted
            && f.ghost_o > 0.0
            && let Some(ghost) = textures::ghost(&picture)
        {
            layer = layer.child(full().opacity(f.ghost_o).child(paint(move |b| {
                b.cover((8.0, 8.0, 56.0, 56.0), 4.0, 1.0, &ghost)
            })));
        }
        let mut processed = None;
        let mut zoom = f.pic_s;
        if f.reveal < 1.0 {
            processed = textures::revealing(&picture, f.reveal);
        }
        let mut baked = false;
        if let Clip::Iris(k, degrees) = f.pic_clip {
            let step = (k / 2.4 * 30.0).round() as u32;
            if let Some(image) = textures::iris(
                &picture,
                shown.2,
                shown.3,
                zoom,
                hexagon(k.max(0.01), degrees),
                step,
            ) {
                processed = Some(image);
                zoom = 1.0;
                baked = true;
            }
        }
        let image = processed.unwrap_or_else(|| picture.clone());
        let classic = self.spec.classic;
        let noise = (classic && f.noise_o > 0.0).then(textures::noise);
        let vignette = classic.then(textures::vignette);
        let frame = f.clone();
        let over = f.clone();
        let split = self.split;
        let mut pic = full()
            .opacity(f.pic_o)
            .transform(ElementTransform::scale_xy(f.tube_scale.0, f.tube_scale.1))
            .child(paint(move |b| {
                let dy = frame.pic_ty / 100.0 * shown.3;
                let zoomed = (
                    shown.0 - shown.2 * (zoom - 1.0) / 2.0,
                    shown.1 - shown.3 * (zoom - 1.0) / 2.0 + dy * zoom,
                    shown.2 * zoom,
                    shown.3 * zoom,
                );
                let art = if baked {
                    zoomed
                } else {
                    let fit = cover_rect(shown, 1.0, &image);
                    (
                        zoomed.0 + (fit.0 - shown.0) * zoom,
                        zoomed.1 + (fit.1 - shown.1) * zoom,
                        fit.2 * zoom,
                        fit.3 * zoom,
                    )
                };
                let clipped = match frame.pic_clip {
                    Clip::Fill(amount) => (
                        shown.0,
                        shown.1 + shown.3 * (1.0 - amount),
                        shown.2,
                        shown.3 * amount,
                    ),
                    _ => shown,
                };
                let radii = match frame.pic_clip {
                    Clip::Fill(amount) if amount < 1.0 => [0.0, 0.0, radius, radius],
                    Clip::Iris(..) => [0.0; 4],
                    _ => [radius; 4],
                };
                if let Clip::Iris(k, _) = frame.pic_clip
                    && k <= 0.0
                {
                    return;
                }
                b.split_photo(clipped, art, radii, &image, split);
            }));
        if let Some(noise) = noise {
            let step = f.slow.noise;
            pic = pic.child(full().opacity(f.noise_o).child(paint(move |b| {
                noise_frame(b, shown, [radius; 4], step, &noise);
            })));
        }
        if classic {
            pic = pic.child(full().child(paint(move |b| {
                if let Some(vignette) = &vignette {
                    b.picture(shown, shown, [radius; 4], vignette);
                }
                if over.white_o > 0.0 {
                    b.round(shown, [radius; 4], col(0xffffff, over.white_o));
                }
            })));
        }
        layer = layer.child(pic);
        if f.line_o > 0.0 {
            layer = layer.child(
                at(6.0, f.line_y - 1.0, sw - 12.0, 2.0)
                    .rounded(px(1.0))
                    .bg(col(f.light, f.line_o))
                    .shadow(vec![shadow(f.light, f.line_o, 0.0, 10.0, 1.0)]),
            );
        }
        layer
    }

    fn tiles(&self, picture: Arc<RenderImage>) -> Div {
        const SIDE: f32 = 18.8;
        const PITCH: f32 = 18.667;
        let mut layer = full();
        for tile in &self.f.tiles {
            let (column, row) = (tile.column, tile.row);
            let picture = picture.clone();
            let mut radii = [0.0; 4];
            match (column, row) {
                (0, 0) => radii[0] = 4.0,
                (2, 0) => radii[1] = 4.0,
                (2, 2) => radii[2] = 4.0,
                (0, 2) => radii[3] = 4.0,
                _ => {}
            }
            layer = layer.child(
                at(
                    8.0 + column as f32 * PITCH,
                    8.0 + row as f32 * PITCH,
                    SIDE,
                    SIDE,
                )
                .opacity(tile.o)
                .transform(
                    ElementTransform::translate(px(tile.dx), px(tile.dy))
                        .then_rotate_degrees(tile.deg),
                )
                .child(paint(move |b| {
                    let whole = (-(column as f32) * PITCH, -(row as f32) * PITCH, 56.0, 56.0);
                    let art = cover_rect(whole, 1.0, &picture);
                    b.photo((0.0, 0.0, SIDE, SIDE), art, radii, &picture);
                })),
            );
        }
        layer
    }

    fn lap(&self) -> Div {
        let f = self.f.clone();
        let layer = at(f.seal_x, 110.0 - f.h / 2.0, f.tray_w, f.h);
        if f.lap_o <= 0.0 {
            return layer;
        }
        let frame = f.clone();
        let color = if self.spec.err { ERROR } else { f.light };
        layer
            .opacity(f.lap_o)
            .transform(self.transform(f.shrink, f.sw / 2.0))
            .child(paint(move |b| {
                let outline = rounded(
                    (0.5, 0.5, (frame.tray_w - 1.0).max(0.0), frame.h - 1.0),
                    7.5,
                );
                let pieces = dashes(&outline, true, Some(100.0), 16.0, 84.0, frame.lap_off);
                b.stroke(&pieces, false, 1.75, col(color, 1.0));
            }))
    }

    fn above(&self) -> Div {
        let f = self.f.clone();
        let mut layer = full();
        if f.shut_o > 0.0 {
            layer = layer.child(
                at(f.line_l, 108.0, f.line_w, 4.0)
                    .opacity(f.shut_o)
                    .rounded(px(2.0))
                    .bg(col(0xffffff, 1.0))
                    .shadow(vec![shadow(0xd6e8ff, 0.75, 0.0, 18.0, 4.0)]),
            );
        }
        if f.dot_o > 0.0 {
            let dot = textures::dot();
            let x = f.x0 + f.w / 2.0 - 12.0;
            layer = layer.child(full().opacity(f.dot_o).child(paint(move |b| {
                b.image((x, 98.0, 24.0, 24.0), &dot);
            })));
        }
        if !f.icons.is_empty() || !f.trails.is_empty() {
            let (x, y) = (f.seal_x, 110.0 - f.h / 2.0 - 4.0);
            layer = layer.child(
                at(x, y, f.tray_w, f.h + 8.0)
                    .overflow_hidden()
                    .child(stage::flight(self.spec, self.pictures, &f, (-x, -y))),
            );
        }
        if f.glint_o > 0.0 {
            let glow = vec![shadow(f.accent, f.glint_o, 0.0, 12.0, 1.0)];
            let (across_w, down_h) = (220.0 * f.glint_s, 140.0 * f.glint_v);
            layer = layer.child(
                at(f.glow_x - across_w / 2.0, f.glint_y - 1.0, across_w, 2.0)
                    .rounded_full()
                    .bg(col(f.light, f.glint_o))
                    .shadow(glow.clone()),
            );
            if down_h > 0.0 {
                layer = layer.child(
                    at(f.glow_x - 1.0, f.glint_y - down_h / 2.0, 2.0, down_h)
                        .rounded_full()
                        .bg(col(f.light, f.glint_o))
                        .shadow(glow),
                );
            }
        }
        layer
    }
}

pub fn noise_frame(
    b: &mut Brush,
    r: super::draw::Rect,
    radii: [f32; 4],
    step: u32,
    noise: &Arc<RenderImage>,
) {
    let image = (r.0 - r.2 * step as f32, r.1, r.2 * 4.0, r.3);
    b.picture(r, image, radii, noise);
}

const EYE: &str = "M56.88,31.93A12,12,0,1,0,39.12,48.07l16,17.65C20.67,88.66,5.72,121.58,5,123.13a12.08,12.08,0,0,0,0,9.75c.37.82,9.13,20.26,28.49,39.61C59.37,198.34,92,212,128,212a131.34,131.34,0,0,0,51-10l20.09,22.1a12,12,0,0,0,17.76-16.14ZM128,188c-29.59,0-55.47-10.73-76.91-31.88A130.69,130.69,0,0,1,29.52,128c5.27-9.31,18.79-29.9,42-44.29l90.09,99.11A109.33,109.33,0,0,1,128,188Zm123-55.12c-.36.81-9,20-28,39.16a12,12,0,1,1-17-16.9A130.48,130.48,0,0,0,226.48,128a130.36,130.36,0,0,0-21.57-28.12C183.46,78.73,157.59,68,128,68c-3.35,0-6.7.14-10,.42a12,12,0,1,1-2-23.91c3.93-.34,8-.51,12-.51,36,0,68.63,13.67,94.49,39.52,19.35,19.35,28.11,38.8,28.48,39.61A12.08,12.08,0,0,1,251,132.88Z";
