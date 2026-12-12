//! Middle-click autoscroll as Chromium does it (Windows only): a middle press
//! drops an anchor; moving the pointer away scrolls whatever is under the
//! anchor, faster the farther the pointer goes; any press ends it, and so
//! does releasing the middle button after dragging with it held.
//!
//! The speed follows the curve reported for Chromium's AutoscrollController:
//! 0.000008 x distance^2.2 px per ms past a 15px dead zone. Scrolling goes
//! through ordinary pixel wheel events at the anchor, so every scroller in
//! the app (pages, sidebar, lists) follows without its own code.

use std::f32::consts::FRAC_PI_4;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, Image, ImageFormat, IntoElement, Modifiers, ParentElement, Pixels, PlatformInput,
    Point, ScrollDelta, ScrollWheelEvent, Styled, TouchPhase, Window, div, img, point, px,
};

const DEAD_ZONE: f32 = 15.0;
const CURSOR_SIZE: f32 = 32.0;
/// Past this distance with the middle button held, releasing it ends autoscroll.
const DRAG_THRESHOLD: f32 = 8.0;

macro_rules! cursor_png {
    ($name:literal) => {
        include_bytes!(concat!("../assets/images/autoscroll/", $name, ".png"))
    };
}

const PAN_CURSORS: [&[u8]; 8] = [
    cursor_png!("pan-e"),
    cursor_png!("pan-se"),
    cursor_png!("pan-s"),
    cursor_png!("pan-sw"),
    cursor_png!("pan-w"),
    cursor_png!("pan-nw"),
    cursor_png!("pan-n"),
    cursor_png!("pan-ne"),
];
const ORIGIN_CURSOR: &[u8] = cursor_png!("origin-vertical");

pub struct Autoscroll {
    origin: Point<Pixels>,
    /// The real pointer (the synthetic wheel events move the window's own
    /// mouse position to the anchor, so it can't be read back).
    pointer: Point<Pixels>,
    last: Instant,
    held: bool,
    dragged: bool,
}

impl Autoscroll {
    pub fn enabled() -> bool {
        cfg!(windows)
    }

    pub fn start(origin: Point<Pixels>) -> Self {
        #[cfg(windows)]
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::ShowCursor(0);
        }
        Autoscroll {
            origin,
            pointer: origin,
            last: Instant::now(),
            held: true,
            dragged: false,
        }
    }

    /// The middle button came up: ends it only after a drag.
    pub fn release(&mut self, at: Point<Pixels>) -> bool {
        self.held = false;
        self.dragged |= distance(self.origin, at) > DRAG_THRESHOLD;
        self.dragged
    }

    pub fn moved(&mut self, at: Point<Pixels>) {
        self.pointer = at;
        if self.held && distance(self.origin, at) > DRAG_THRESHOLD {
            self.dragged = true;
        }
    }

    /// One frame: scroll by the pointer's offset and ask for the next frame.
    pub fn tick(&mut self, window: &mut Window) {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32() * 1000.0;
        self.last = now;
        let mouse = self.pointer;
        let dy = f32::from(mouse.y - self.origin.y);
        let dx = f32::from(mouse.x - self.origin.x);
        let speed = |d: f32| {
            let m = d.abs();
            if m <= DEAD_ZONE {
                0.0
            } else {
                // px per ms
                d.signum() * 0.000008 * m.powf(2.2)
            }
        };
        let (vx, vy) = (speed(dx), speed(dy));
        let origin = self.origin;
        if vx != 0.0 || vy != 0.0 {
            let dt = dt.min(50.0);
            let (sx, sy) = (vx * dt, vy * dt);
            window.on_next_frame(move |window, cx| {
                window.dispatch_event(
                    PlatformInput::ScrollWheel(ScrollWheelEvent {
                        position: origin,
                        // pixel deltas: positive y moves the content down
                        delta: ScrollDelta::Pixels(point(px(-sx), px(-sy))),
                        modifiers: Modifiers::default(),
                        touch_phase: TouchPhase::Moved,
                    }),
                    cx,
                );
            });
        }
        window.request_animation_frame();
    }

    /// Chromium's own pan cursors: the origin icon at the click, and the
    /// direction cursor where the hidden pointer is (none in the dead zone).
    pub fn anchor(&self) -> AnyElement {
        let dx = f32::from(self.pointer.x - self.origin.x);
        let dy = f32::from(self.pointer.y - self.origin.y);
        let direction = (dx.abs() > DEAD_ZONE || dy.abs() > DEAD_ZONE).then(|| {
            let slot = (dy.atan2(dx) / FRAC_PI_4).round() as i32;
            PAN_CURSORS[slot.rem_euclid(PAN_CURSORS.len() as i32) as usize]
        });
        div()
            .absolute()
            .inset_0()
            .child(cursor_sprite(self.origin, ORIGIN_CURSOR))
            .children(direction.map(|png| cursor_sprite(self.pointer, png)))
            .into_any_element()
    }
}

fn cursor_sprite(hotspot: Point<Pixels>, png: &'static [u8]) -> impl IntoElement {
    thread_local! {
        static CACHE: std::cell::RefCell<Vec<(usize, Arc<Image>)>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    let image = CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        let key = png.as_ptr() as usize;
        if let Some((_, image)) = cache.iter().find(|(k, _)| *k == key) {
            return image.clone();
        }
        let image = Arc::new(Image::from_bytes(ImageFormat::Png, png.to_vec()));
        cache.push((key, image.clone()));
        image
    });
    div()
        .absolute()
        .left(hotspot.x - px(CURSOR_SIZE / 2.))
        .top(hotspot.y - px(CURSOR_SIZE / 2.))
        .size(px(CURSOR_SIZE))
        .child(img(image).size_full())
}

#[cfg(windows)]
impl Drop for Autoscroll {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::ShowCursor(1);
        }
    }
}

fn distance(a: Point<Pixels>, b: Point<Pixels>) -> f32 {
    let (dx, dy) = (f32::from(a.x - b.x), f32::from(a.y - b.y));
    (dx * dx + dy * dy).sqrt()
}
