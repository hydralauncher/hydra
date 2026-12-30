use gpui::App;
use hydra_launch::overlay::Placement;

use crate::notices::host;

use super::{hud, panel};

const MAX_FRAME_WIDTH: u32 = 3840;
const MAX_FRAME_HEIGHT: u32 = 2160;
const MIN_SCALE: f32 = 0.5;
const MAX_SCALE: f32 = 4.0;
const DEFAULT_DISPLAY_HEIGHT: f32 = 1080.0;
/// The empty room a card's box leaves at its left.
const CARD_INSET: f32 = 40.0;

#[derive(Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    pub fn pixels(self) -> u32 {
        self.width.saturating_mul(self.height)
    }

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
    pub card_box: (f32, f32),
    pub stage: bool,
    pub panel: Option<Rect>,
    pub hud: Option<Rect>,
    pub scale: f32,
    pub placement: Placement,
}

impl Layout {
    pub fn new(
        canvas: (u32, u32),
        card: Option<(&str, bool, f32)>,
        panel: bool,
        hud: Option<u8>,
        stage_scale: f32,
        cx: &App,
    ) -> Option<Self> {
        let stage = card.is_some_and(|(_, stage, _)| stage);
        let fit = if stage {
            (MAX_FRAME_WIDTH as f32 / canvas.0.max(1) as f32)
                .min(MAX_FRAME_HEIGHT as f32 / canvas.1.max(1) as f32)
                .min(1.0)
                * stage_scale
        } else {
            1.0
        };
        let width = ((canvas.0 as f32 * fit) as u32).max(1);
        let height = ((canvas.1 as f32 * fit) as u32).max(1);
        let primary = display_height(cx);
        let scale = (crate::app::scale() * height as f32 / primary.max(1.0))
            .clamp(MIN_SCALE * fit.min(1.0), MAX_SCALE);
        let size = |w: f32, h: f32| ((w * scale).ceil() as u32, (h * scale).ceil() as u32);
        let mut card_box = (0.0, 0.0);
        let card = card.map(|(position, _, reach)| {
            card_box = host::box_origin(position, (width as f32 / scale, height as f32 / scale));
            if !position.starts_with("bottom") {
                card_box.1 += hud.map_or(0.0, |level| below_metrics(level, card_box.0));
            }
            let bounds = host::card_bounds(position, card_box, reach);
            let left = (bounds.x * scale).floor();
            let top = (bounds.y * scale).floor();
            let right = ((bounds.x + bounds.width) * scale).ceil();
            let bottom = ((bounds.y + bounds.height) * scale).ceil();
            let x = (left.max(0.0) as u32).min(width.saturating_sub(1));
            let y = (top.max(0.0) as u32).min(height.saturating_sub(1));
            Rect {
                x,
                y,
                width: (right.max(0.0) as u32).min(width).saturating_sub(x).max(1),
                height: (bottom.max(0.0) as u32)
                    .min(height)
                    .saturating_sub(y)
                    .max(1),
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
        let full = stage.then_some(Rect {
            x: 0,
            y: 0,
            width,
            height,
        });
        let bounds = [full.or(card), panel, hud]
            .into_iter()
            .flatten()
            .reduce(Rect::union)?;
        Some(Self {
            bounds,
            card,
            card_box,
            stage,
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

/// How far a card at the top of the screen, its box at `x`, moves down to
/// stay clear of the metrics.
fn below_metrics(level: u8, x: f32) -> f32 {
    let (width, height) = hud::extent(level);
    if x + CARD_INSET < hud::MARGIN + width {
        height
    } else {
        0.0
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
