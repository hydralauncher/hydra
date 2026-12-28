use gpui::{AnyElement, App, IntoElement, Window, div};

use super::model::{Notice, Pictures};

pub const BOX_WIDTH: f32 = 600.0;
pub const BOX_HEIGHT: f32 = 220.0;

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

pub fn timing(_notice: &Notice) -> Timing {
    Timing {
        entrance: 1_240.0,
        hold: 4_600.0,
        exit: 520.0,
    }
}

pub fn card_size(_notice: &Notice) -> (f32, f32) {
    (400.0, 72.0)
}

pub fn next_change(_notice: &Notice, t: f32) -> f32 {
    t
}

pub fn stage_span(_notice: &Notice) -> Option<(f32, f32)> {
    None
}

pub fn render(_scene: &Scene, _window: &mut Window, _cx: &mut App) -> AnyElement {
    div().into_any_element()
}

pub fn render_stage(_scene: &Scene, _window: &mut Window, _cx: &mut App) -> Option<AnyElement> {
    None
}

pub fn release(_window: &mut Window) {}
