//! Chromium's animated wheel scrolling (cc's ScrollOffsetAnimationCurve): a
//! notch moves 100px on Windows (3 lines x 100/3px) and 160/3px on Linux, over
//! 100 to 200ms with an ease-in-out curve; notches during the animation move
//! the target and keep the current speed, and the new segment lasts no
//! longer than 2.5x what the current speed needs for the rest of the way
//! (VelocityBasedDurationBound), so a fast flick stops when the wheel does.
//! Trackpad pixel deltas are applied directly.

use std::time::Instant;

use gpui::{ScrollDelta, ScrollWheelEvent};

/// Chromium on Windows: 100/3 px per wheel line (GPUI already multiplied the
/// notch by the system's wheel scroll lines). Chromium on Linux moves 120px
/// per notch on X11 and Wayland alike (ui/events/x/events_x_utils.cc
/// kWheelScrollAmount since crbug.com/1270089; Wayland's axis_value120, or
/// the axis value / 10 x 120); GPUI reports a notch as 3 lines there (a
/// high-resolution wheel's fraction of a notch as that fraction of 3).
pub const PX_PER_LINE: f32 = if cfg!(target_os = "linux") {
    40.0
} else {
    100.0 / 3.0
};

const MAX_WHEEL_LINES: f32 = 100.0;

const PAGE_LINES: f32 = 24.0;

/// VelocityBasedDurationBound's fudge factor for the ease-out.
const VELOCITY_BOUND_FACTOR: f32 = 2.5;

/// Whether wheel scrolling animates on software rendering (`HYDRA_SMOOTH_SCROLL=0`, measuring,
/// makes a notch jump there).
fn smooth_on_software() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("HYDRA_SMOOTH_SCROLL").is_none_or(|v| v != "0"))
}

#[derive(Clone, Copy, Debug)]
struct Tween {
    from: f32,
    to: f32,
    /// px per ms when the tween starts
    velocity: f32,
    start: Instant,
    span_ms: f32,
}

impl Tween {
    fn progress(&self, now: Instant) -> f32 {
        if self.span_ms <= 0.0 {
            return 1.0;
        }
        (now.duration_since(self.start).as_secs_f32() * 1000.0 / self.span_ms).clamp(0.0, 1.0)
    }

    /// Cubic Hermite: start speed, zero end speed.
    fn value(&self, now: Instant) -> f32 {
        let s = self.progress(now);
        self.from
            + (self.to - self.from) * (3.0 * s * s - 2.0 * s * s * s)
            + self.velocity * self.span_ms * (s * s * s - 2.0 * s * s + s)
    }

    fn speed(&self, now: Instant) -> f32 {
        let s = self.progress(now);
        if self.span_ms <= 0.0 || s >= 1.0 {
            return 0.0;
        }
        (self.to - self.from) * (6.0 * s - 6.0 * s * s) / self.span_ms
            + self.velocity * (3.0 * s * s - 4.0 * s + 1.0)
    }

    fn running(&self, now: Instant) -> bool {
        self.progress(now) < 1.0
    }
}

#[derive(Default, Debug)]
pub struct SmoothScroll {
    /// Where the scroller ends up (the shown offset trails it during a tween).
    target: f32,
    tween: Option<Tween>,
}

impl SmoothScroll {
    /// Where the scroller is at `now`, before any rounding.
    fn position(&self, now: Instant) -> f32 {
        match &self.tween {
            Some(t) if t.running(now) => t.value(now),
            _ => self.target,
        }
    }

    /// The offset shown at `now`.
    pub fn offset(&self, now: Instant) -> f32 {
        let offset = self.position(now);
        // software rendering: whole device pixels, so a scroll moves what
        // was drawn by exact pixels and the renderer shifts it instead of
        // drawing it again on the CPU
        if crate::theme::software_rendering() {
            let scale = crate::app::scale().max(0.01);
            return (offset * scale).round() / scale;
        }
        offset
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.tween.as_ref().is_some_and(|t| t.running(now))
    }

    /// A list change or a scrollbar drag: jump, ending any tween.
    pub fn set(&mut self, offset: f32) {
        self.target = offset;
        self.tween = None;
    }

    pub fn shift(&mut self, delta: f32, max: f32) {
        let upper = max.max(0.0);
        self.target = (self.target + delta).clamp(0.0, upper);
        if let Some(tween) = self.tween.as_mut() {
            tween.from += delta;
            tween.to = (tween.to + delta).clamp(0.0, upper);
        }
    }

    pub fn clamp(&mut self, max: f32) {
        if self.target > max {
            self.set(max.max(0.0));
        }
    }

    /// Apply a wheel event. Returns true when the offset changed.
    pub fn wheel(&mut self, event: &ScrollWheelEvent, max: f32, now: Instant) -> bool {
        match event.delta {
            ScrollDelta::Lines(lines) => {
                let y = if lines.y.abs() > MAX_WHEEL_LINES {
                    PAGE_LINES.copysign(lines.y)
                } else {
                    lines.y
                };
                let delta = -y * PX_PER_LINE;
                self.towards(delta, max, now)
            }
            ScrollDelta::Pixels(px) => {
                // from the unrounded position: on software rendering the
                // shown offset is whole pixels, and small deltas add up
                let here = self.position(now);
                self.set((here - f32::from(px.y)).clamp(0.0, max.max(0.0)));
                here != self.target
            }
        }
    }

    /// A new tween after a wheel delta: from where the scroller is now to the
    /// previous target moved by `delta`, kept within [0, max].
    pub fn towards(&mut self, delta: f32, max: f32, now: Instant) -> bool {
        let max = max.max(0.0);
        let moving = self.tween.filter(|t| t.running(now));
        let here = moving.map_or(self.target, |t| t.value(now));
        let target = (self.target + delta).clamp(0.0, max);
        let distance = target - here;
        if distance.abs() < 0.01 && moving.is_none() {
            return false;
        }
        // Software rendering animates too: a frame there now redraws only the strip that
        // scrolled in (the rest moves), so the tween's frames cost little, and a notch that
        // jumped felt sluggish. `HYDRA_SMOOTH_SCROLL=0` (measuring) makes a notch jump there.
        if crate::theme::software_rendering() && !smooth_on_software() {
            self.set(target);
            return true;
        }
        let frames = (14.0 - distance.abs() / 60.0).clamp(6.0, 12.0);
        let v = moving.map_or(0.0, |t| t.speed(now));
        // EaseInOutBoundedSegmentDuration: while moving the same way, no
        // longer than the current speed takes to cover the rest, x2.5.
        let mut span_ms = frames * 1000.0 / 60.0;
        if v.abs() > f32::EPSILON && v * distance > 0.0 {
            span_ms = span_ms.min(distance.abs() / v.abs() * VELOCITY_BOUND_FACTOR);
        }
        if span_ms < 1.0 {
            self.set(target);
            return true;
        }
        // Keep the speed only while it heads the same way, and never so fast
        // that the curve passes the target.
        let cap = 3.0 * distance / span_ms;
        let v0 = if v * distance <= 0.0 {
            0.0
        } else if v.abs() > cap.abs() {
            cap
        } else {
            v
        };
        self.target = target;
        self.tween = Some(Tween {
            from: here,
            to: target,
            velocity: v0,
            start: now,
            span_ms,
        });
        true
    }

    pub fn target(&self) -> f32 {
        self.target
    }

    /// A keyboard scroll: from where the scroller is now to `target` over
    /// `span_ms`, easing out like a cubic (the Hermite curve starting at
    /// three times the average speed).
    pub fn glide_out(&mut self, target: f32, max: f32, now: Instant, span_ms: f32) {
        let here = self.offset(now);
        let target = target.clamp(0.0, max.max(0.0));
        // software rendering: jump (see `towards`)
        if crate::theme::software_rendering() {
            self.set(target);
            return;
        }
        self.target = target;
        self.tween = Some(Tween {
            from: here,
            to: target,
            velocity: 3.0 * (target - here) / span_ms.max(1.0),
            start: now,
            span_ms,
        });
    }

    /// A glide to `target` over `span_ms` from where the scroller is now.
    pub fn glide(&mut self, target: f32, max: f32, now: Instant, span_ms: f32) {
        let here = self.offset(now);
        let target = target.clamp(0.0, max.max(0.0));
        self.target = target;
        self.tween = Some(Tween {
            from: here,
            to: target,
            velocity: 0.0,
            start: now,
            span_ms,
        });
    }
}
