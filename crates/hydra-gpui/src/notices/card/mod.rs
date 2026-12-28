mod classic;
pub mod dev;
mod draw;
mod frame;
mod math;
mod spec;
mod stage;
mod text;
mod textures;
mod view;

use std::rc::Rc;

use gpui::{AnyElement, App, IntoElement, ParentElement, Styled, Window, div, px};

use super::model::{Notice, Pictures};
use spec::{HIT, LIT, Spec};
use view::{Card, at};

pub const BOX_WIDTH: f32 = 600.0;
pub const BOX_HEIGHT: f32 = 220.0;

const FRAME_STEP: f32 = 16.0;
const SLOW_STEP: f32 = 33.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timing {
    pub entrance: f32,
    pub hold: f32,
    pub exit: f32,
}

impl Timing {
    pub fn total(self) -> f32 {
        self.hold + self.exit
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

pub struct Scene<'a> {
    pub notice: &'a Notice,
    pub pictures: &'a Pictures,
    pub t: f32,
    pub anchor: f32,
    pub area: Area,
}

fn entrance(spec: &Spec) -> f32 {
    match (spec.tier, spec.ach && (spec.headline || spec.platinum())) {
        (3, _) => 6_100.0,
        (2, true) => 3_700.0,
        (1, true) => 3_200.0,
        (0, true) => 2_900.0,
        _ => 1_240.0,
    }
}

fn timing_of(spec: &Spec) -> Timing {
    Timing {
        entrance: entrance(spec),
        hold: spec.hold(),
        exit: spec.exit(),
    }
}

pub fn timing(notice: &Notice) -> Timing {
    timing_of(&Spec::of(notice))
}

pub fn card_size(notice: &Notice) -> (f32, f32) {
    let spec = Spec::of(notice);
    (spec.width(), spec.look().h)
}

pub fn next_change(notice: &Notice, t: f32) -> f32 {
    let spec = Spec::of(notice);
    let hold = spec.hold();
    let stage = stage_span_of(&spec);
    if t >= hold || stage.is_some_and(|(from, to)| t >= from && t < to) {
        return t;
    }
    let whole = Area {
        x: 0.0,
        y: 0.0,
        width: BOX_WIDTH,
        height: BOX_HEIGHT,
    };
    let at = |t: f32| frame::compute(&spec, t, 0.0, whole);
    let now = at(t);
    if !now.moves_like(&at(t + 4.0)) || !now.moves_like(&at(t + FRAME_STEP)) {
        return t;
    }
    let slow = spec.tier > 0 || spec.classic;
    let mut limit = if slow {
        (t + SLOW_STEP).min(hold)
    } else {
        hold
    };
    if let Some((from, _)) = stage
        && from > t
    {
        limit = limit.min(from);
    }
    let mut probe = t + FRAME_STEP;
    while probe + FRAME_STEP < limit {
        if !now.moves_like(&at(probe + FRAME_STEP)) {
            return probe;
        }
        probe += FRAME_STEP;
    }
    limit
}

fn stage_span_of(spec: &Spec) -> Option<(f32, f32)> {
    spec.platinum().then_some((LIT - 60.0, HIT + 1_500.0))
}

pub fn stage_span(notice: &Notice) -> Option<(f32, f32)> {
    stage_span_of(&Spec::of(notice))
}

pub fn render(scene: &Scene, window: &mut Window, _cx: &mut App) -> AnyElement {
    let spec = Spec::shown(scene.notice, scene.pictures);
    let f = Rc::new(frame::compute(&spec, scene.t, scene.anchor, scene.area));
    let mut card = Card {
        f: f.clone(),
        spec: &spec,
        notice: scene.notice,
        pictures: scene.pictures,
        scale: window.scale_factor(),
        split: 0.0,
    };
    let root = div().relative().w(px(BOX_WIDTH)).h(px(BOX_HEIGHT));
    if f.tear <= 0.02 {
        return root.child(card.build(window)).into_any_element();
    }
    card.split = 4.5 * f.tear;
    let mut root = root;
    let split = card.split;
    let (top, bottom) = (110.0 - f.h / 2.0, 110.0 + f.h / 2.0);
    for (y, height, shift) in tear_strips(f.tear_seed, 70.0 * f.tear) {
        root = root.child(
            at(-40.0, y, BOX_WIDTH + 80.0, height)
                .overflow_hidden()
                .child(at(40.0 + shift, -y, BOX_WIDTH, BOX_HEIGHT).child(card.build(window))),
        );
        let (from, to) = (y.max(top), (y + height).min(bottom));
        if to > from && f.card_o > 0.0 && f.seal_o > 0.0 {
            for (x, color) in [
                (f.seal_x + shift - split, 0xff0000),
                (f.seal_x + f.tray_w + shift, 0x00d0d0),
            ] {
                root = root.child(at(x, from, split, to - from).bg(draw::col(color, 0.75)));
            }
        }
    }
    root.into_any_element()
}

fn tear_strips(seed: u32, scale: f32) -> Vec<(f32, f32, f32)> {
    const STRIP: f32 = 7.0;
    const TABLE: [f32; 11] = [0.0, 0.1, 0.24, 0.4, 0.5, 0.5, 0.5, 0.62, 0.78, 1.0, 1.0];
    let noise = |y: f32, octave: f32| {
        let at = y * 0.07 * octave;
        let cell = at.floor();
        let value = |i: f32| math::rnd(i * 7.31 + seed as f32 * 53.7 + octave * 11.0) * 2.0 - 1.0;
        let k = math::smooth(at - cell);
        value(cell) + (value(cell + 1.0) - value(cell)) * k
    };
    let mut strips: Vec<(f32, f32, f32)> = Vec::new();
    let mut y = 0.0;
    while y < BOX_HEIGHT {
        let height = STRIP.min(BOX_HEIGHT - y);
        let middle = y + height / 2.0;
        let v = 0.5 + 0.26 * (noise(middle, 1.0) + 0.5 * noise(middle, 2.0));
        let step = ((v * 11.0).floor().max(0.0) as usize).min(10);
        let near = (middle - BOX_HEIGHT / 2.0).abs() < 66.0;
        let shift = if near {
            -(scale * (TABLE[step] - 0.5)).round()
        } else {
            0.0
        };
        match strips.last_mut() {
            Some(last) if last.2 == shift => last.1 += height,
            _ => strips.push((y, height, shift)),
        }
        y += STRIP;
    }
    strips
}

pub fn render_stage(scene: &Scene, _window: &mut Window, _cx: &mut App) -> Option<AnyElement> {
    let spec = Spec::shown(scene.notice, scene.pictures);
    let (from, to) = stage_span_of(&spec)?;
    if scene.t < from || scene.t >= to {
        return None;
    }
    let f = Rc::new(frame::compute(&spec, scene.t, scene.anchor, scene.area));
    Some(stage::build(scene, &spec, f).into_any_element())
}

pub fn release(window: &mut Window) {
    textures::release(window);
}
