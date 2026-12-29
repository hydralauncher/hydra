use gpui::App;
use hydra_launch::overlay::Placement;

use crate::achievement_notification::card;

use super::{hud, panel};

const MIN_SCALE: f32 = 0.5;
const MAX_SCALE: f32 = 4.0;
const DEFAULT_DISPLAY_HEIGHT: f32 = 1080.0;

#[derive(Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    fn union(self, other: Self) -> Self {
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        Self {
            x,
            y,
            width: (self.x + self.width).max(other.x + other.width) - x,
            height: (self.y + self.height).max(other.y + other.height) - y,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Layout {
    pub bounds: Rect,
    pub card: Option<Rect>,
    pub panel: Option<Rect>,
    pub hud: Option<Rect>,
    pub scale: f32,
    pub placement: Placement,
}

impl Layout {
    pub fn new(
        (width, height): (u32, u32),
        card: Option<&str>,
        panel: bool,
        hud: Option<u8>,
        cx: &App,
    ) -> Option<Self> {
        let primary = display_height(cx);
        let scale =
            (crate::app::scale() * height as f32 / primary.max(1.0)).clamp(MIN_SCALE, MAX_SCALE);
        let size = |w: f32, h: f32| ((w * scale).ceil() as u32, (h * scale).ceil() as u32);
        let card = card.map(|position| {
            let (w, h) = size(card::WIDTH, card::HEIGHT);
            let (w, h) = (w.min(width), h.min(height));
            let x = if position.ends_with("center") {
                (width - w) / 2
            } else if position.ends_with("right") {
                width - w
            } else {
                0
            };
            let y = if position.starts_with("bottom") {
                height - h
            } else {
                0
            };
            Rect {
                x,
                y,
                width: w,
                height: h,
            }
        });
        let panel = panel.then(|| {
            let (w, h) = size(panel::WIDTH, panel::HEIGHT);
            let (w, h) = (w.min(width), h.min(height));
            Rect {
                x: (width - w) / 2,
                y: (height - h) / 2,
                width: w,
                height: h,
            }
        });
        let hud = hud.map(|level| {
            let (w, h) = hud::extent(level);
            let (w, h) = size(w, h);
            let (margin, _) = size(hud::MARGIN, 0.0);
            let (x, y) = (margin.min(width - 1), margin.min(height - 1));
            Rect {
                x,
                y,
                width: w.min(width - x),
                height: h.min(height - y),
            }
        });
        let bounds = [card, panel, hud]
            .into_iter()
            .flatten()
            .reduce(Rect::union)?;
        Some(Self {
            bounds,
            card,
            panel,
            hud,
            scale,
            placement: Placement {
                x: bounds.x,
                y: bounds.y,
                canvas_width: width,
                canvas_height: height,
            },
        })
    }
}

#[cfg(windows)]
fn display_height(_: &App) -> f32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CYSCREEN};
    let height = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    if height > 0 {
        height as f32
    } else {
        DEFAULT_DISPLAY_HEIGHT
    }
}

#[cfg(not(windows))]
fn display_height(cx: &App) -> f32 {
    cx.primary_display()
        .map_or(DEFAULT_DISPLAY_HEIGHT, |display| {
            f32::from(display.bounds().size.height)
        })
}
