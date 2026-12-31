use std::panic::{AssertUnwindSafe, catch_unwind};

use gpui::{
    AnyElement, App, Context, Entity, InteractiveElement, IntoElement, MouseButton, MouseUpEvent,
    ParentElement, Render, StatefulInteractiveElement, Styled, Subscription, Window, div, px,
};

use super::super::card::{self, Area, Scene};
use super::super::model::{Notice, Pictures};
use super::{Host, Route};

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    #[cfg(windows)]
    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.width && y < self.y + self.height
    }

    pub fn clip(self, width: f32, height: f32) -> Self {
        let x = self.x.clamp(0.0, width);
        let y = self.y.clamp(0.0, height);
        Self {
            x,
            y,
            width: (self.x + self.width).clamp(0.0, width) - x,
            height: (self.y + self.height).clamp(0.0, height) - y,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Geometry {
    pub area: (f32, f32),
    pub card_box: (f32, f32),
    pub window: Rect,
}

pub fn anchor(position: &str) -> f32 {
    if position.ends_with("center") {
        0.5
    } else if position.ends_with("right") {
        1.0
    } else {
        0.0
    }
}

pub fn box_origin(position: &str, (width, height): (f32, f32)) -> (f32, f32) {
    let x = if position.ends_with("center") {
        (width - card::BOX_WIDTH) / 2.0
    } else if position.ends_with("right") {
        width - 592.0
    } else {
        -8.0
    };
    let y = if position.starts_with("bottom") {
        height - 188.0
    } else {
        -32.0
    };
    (x.round(), y.round())
}

pub fn card_bounds(position: &str, card_box: (f32, f32), reach: f32) -> Rect {
    let above = if position.starts_with("bottom") {
        reach
    } else {
        0.0
    };
    Rect {
        x: card_box.0,
        y: card_box.1 - above,
        width: card::BOX_WIDTH,
        height: card::BOX_HEIGHT + reach,
    }
}

pub fn geometry(position: &str, area: (f32, f32), full: bool, reach: f32) -> Geometry {
    let card_box = box_origin(position, area);
    let window = if full {
        Rect {
            x: 0.0,
            y: 0.0,
            width: area.0,
            height: area.1,
        }
    } else {
        card_bounds(position, card_box, reach).clip(area.0, area.1)
    };
    Geometry {
        area,
        card_box,
        window,
    }
}

pub fn card_rect(notice: &Notice, position: &str, geometry: &Geometry) -> Rect {
    let (width, height) = card::card_size(notice);
    Rect {
        x: geometry.card_box.0 + 40.0 + anchor(position) * (520.0 - width) - geometry.window.x,
        y: geometry.card_box.1 + 110.0 - height / 2.0 - geometry.window.y
            + card::climb_rest(notice, position.starts_with("bottom")),
        width,
        height,
    }
}

#[derive(Clone)]
pub struct Snapshot {
    pub id: u64,
    pub notice: Notice,
    pub pictures: Pictures,
    pub position: String,
    pub t: f32,
    pub stage: bool,
    pub animating: bool,
    pub waiting: bool,
    pub interactive: bool,
}

pub fn stage_active(snapshot: &Snapshot) -> bool {
    snapshot.stage
        && card::stage_span(&snapshot.notice)
            .is_some_and(|(from, to)| snapshot.t >= from && snapshot.t < to)
}

fn guarded(
    snapshot: &Snapshot,
    cx: &mut App,
    build: impl FnOnce(&mut App) -> Option<AnyElement>,
) -> Option<AnyElement> {
    match catch_unwind(AssertUnwindSafe(|| build(cx))) {
        Ok(element) => element,
        Err(_) => {
            log::error!(target: "hydra::notices", "drawing {:?} panicked", snapshot.notice.kind);
            super::fail(snapshot.id, cx);
            None
        }
    }
}

pub fn stage(
    snapshot: &Snapshot,
    geometry: &Geometry,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    if !stage_active(snapshot) {
        return None;
    }
    guarded(snapshot, cx, |cx| {
        card::render_stage(&scene(snapshot, geometry), window, cx)
    })
}

pub fn card_box(
    snapshot: &Snapshot,
    geometry: &Geometry,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    guarded(snapshot, cx, |cx| {
        Some(card::render(&scene(snapshot, geometry), window, cx))
    })
}

fn scene<'a>(snapshot: &'a Snapshot, geometry: &Geometry) -> Scene<'a> {
    Scene {
        notice: &snapshot.notice,
        pictures: &snapshot.pictures,
        t: snapshot.t,
        anchor: anchor(&snapshot.position),
        area: Area {
            x: -geometry.card_box.0,
            y: -geometry.card_box.1,
            width: geometry.area.0,
            height: geometry.area.1,
        },
    }
}

pub fn layers(
    snapshot: &Snapshot,
    geometry: &Geometry,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let mut root = div().relative().size_full().overflow_hidden();
    if let Some(stage) = stage(snapshot, geometry, window, cx) {
        root = root.child(
            div()
                .absolute()
                .left(px(-geometry.window.x))
                .top(px(-geometry.window.y))
                .w(px(geometry.area.0))
                .h(px(geometry.area.1))
                .child(stage),
        );
    }
    if let Some(card) = card_box(snapshot, geometry, window, cx) {
        root = root.child(
            div()
                .absolute()
                .left(px(geometry.card_box.0 - geometry.window.x))
                .top(px(geometry.card_box.1 - geometry.window.y))
                .w(px(card::BOX_WIDTH))
                .h(px(card::BOX_HEIGHT))
                .child(card),
        );
    }
    root.into_any_element()
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Frame {
    Fixed(Geometry),
    #[cfg_attr(windows, allow(dead_code))]
    Anchored {
        full: bool,
        screen: (f32, f32),
        reach: f32,
    },
}

impl Frame {
    pub fn geometry(self, position: &str, window: &Window) -> Geometry {
        match self {
            Frame::Fixed(geometry) => geometry,
            Frame::Anchored { full: true, .. } => {
                let size = window.viewport_size();
                geometry(
                    position,
                    (f32::from(size.width), f32::from(size.height)),
                    true,
                    0.0,
                )
            }
            Frame::Anchored {
                full: false,
                screen,
                reach,
            } => {
                let card_box = box_origin(position, screen);
                Geometry {
                    area: screen,
                    card_box,
                    window: card_bounds(position, card_box, reach),
                }
            }
        }
    }
}

pub struct NoticeWindow {
    host: Entity<Host>,
    painted: bool,
    #[cfg(target_os = "linux")]
    shaped: Option<(u64, Option<Rect>)>,
    _observe: Subscription,
}

impl NoticeWindow {
    pub fn new(host: Entity<Host>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let _observe = cx.observe_in(&host, window, |_, _, _, cx| cx.notify());
        Self {
            host,
            painted: false,
            #[cfg(target_os = "linux")]
            shaped: None,
            _observe,
        }
    }
}

fn released(button: MouseButton) -> impl Fn(&MouseUpEvent, &mut Window, &mut App) + 'static {
    move |_, _, cx| super::pointer_released(button, cx)
}

pub fn target(snapshot: &Snapshot, geometry: &Geometry) -> Option<AnyElement> {
    if !snapshot.interactive || snapshot.waiting {
        return None;
    }
    let rect = card_rect(&snapshot.notice, &snapshot.position, geometry);
    let id = snapshot.id;
    Some(
        crate::overlay::block_presses(div().id(("notice-card", id)))
            .absolute()
            .left(px(rect.x))
            .top(px(rect.y))
            .w(px(rect.width))
            .h(px(rect.height))
            .on_hover(move |inside, _, cx| super::pointed(id, *inside, cx))
            .on_mouse_up(MouseButton::Left, released(MouseButton::Left))
            .on_mouse_up(MouseButton::Right, released(MouseButton::Right))
            .on_mouse_up(MouseButton::Middle, released(MouseButton::Middle))
            .into_any_element(),
    )
}

impl Render for NoticeWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = {
            let host = self.host.read(cx);
            host.snapshot(Route::Window).zip(host.frame())
        };
        let Some((snapshot, frame)) = shown else {
            if self.painted {
                self.painted = false;
                card::release(window);
            }
            return div().into_any_element();
        };
        self.painted = true;
        if snapshot.waiting {
            let id = snapshot.id;
            window.on_next_frame(move |_, cx| super::presented(Some(id), cx));
        }
        if snapshot.animating {
            window.request_animation_frame();
        }
        let geometry = frame.geometry(&snapshot.position, window);
        #[cfg(target_os = "linux")]
        {
            let rect = snapshot
                .interactive
                .then(|| card_rect(&snapshot.notice, &snapshot.position, &geometry));
            if self.shaped != Some((snapshot.id, rect)) {
                self.shaped = Some((snapshot.id, rect));
                super::window::shape(rect, window);
            }
        }
        div()
            .size_full()
            .on_mouse_up(MouseButton::Left, released(MouseButton::Left))
            .on_mouse_up(MouseButton::Right, released(MouseButton::Right))
            .on_mouse_up(MouseButton::Middle, released(MouseButton::Middle))
            .child(layers(&snapshot, &geometry, window, cx))
            .into_any_element()
    }
}
