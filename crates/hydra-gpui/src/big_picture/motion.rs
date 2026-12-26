//! Tweens and springs for the Big Picture window: a value eased from one
//! target to the next over a duration, after a delay, read every frame.
//!
//! With only a duration given, opacity eases out ([`ease_out`]) and x / y /
//! scale / rotate ease in and out ([`ease_in_out`]); a named easing applies
//! to every property. An element shown from the first frame starts at its
//! target.

use std::time::Instant;

/// The tweens' ease-in-out: cubic-bezier(0.42, 0, 0.58, 1).
pub fn ease_in_out(t: f32) -> f32 {
    crate::theme::cubic_bezier(0.42, 0.0, 0.58, 1.0, t)
}

/// The tweens' ease-out: cubic-bezier(0, 0, 0.58, 1).
pub fn ease_out(t: f32) -> f32 {
    crate::theme::cubic_bezier(0.0, 0.0, 0.58, 1.0, t)
}

/// CSS `ease-in-out`: cubic-bezier(0.42, 0, 0.58, 1).
pub fn css_ease_in_out(t: f32) -> f32 {
    crate::theme::cubic_bezier(0.42, 0.0, 0.58, 1.0, t)
}

/// Milliseconds since the first call: the clock of looping animations (a
/// spinner's one turn per second).
pub fn clock_ms() -> f64 {
    use std::sync::OnceLock;
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0
}

thread_local! {
    static DRAWS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

pub fn begin_draw() {
    DRAWS.set(DRAWS.get() + 1);
}

pub fn draws() -> u64 {
    DRAWS.get()
}

/// One animated number.
#[derive(Clone, Copy, Debug)]
pub struct Tween {
    from: f32,
    to: f32,
    start: Option<Instant>,
    delay_ms: f32,
    duration_ms: f32,
    easing: fn(f32) -> f32,
}

impl Tween {
    /// At rest on `value`.
    pub fn new(value: f32, duration_ms: f32, easing: fn(f32) -> f32) -> Self {
        Tween {
            from: value,
            to: value,
            start: None,
            delay_ms: 0.0,
            duration_ms,
            easing,
        }
    }

    pub fn delay(mut self, delay_ms: f32) -> Self {
        self.delay_ms = delay_ms;
        self
    }

    fn progress(&self, now: Instant) -> Option<f32> {
        let start = self.start?;
        let elapsed = now.saturating_duration_since(start).as_secs_f32() * 1000.0 - self.delay_ms;
        if elapsed <= 0.0 {
            return Some(0.0);
        }
        if self.duration_ms <= 0.0 {
            return None;
        }
        let t = elapsed / self.duration_ms;
        (t < 1.0).then_some(t)
    }

    pub fn value(&self, now: Instant) -> f32 {
        match self.progress(now) {
            Some(t) => self.from + (self.to - self.from) * (self.easing)(t),
            None => self.to,
        }
    }

    /// Still moving (or waiting out its delay).
    pub fn running(&self, now: Instant) -> bool {
        self.progress(now).is_some()
    }

    pub fn target(&self) -> f32 {
        self.to
    }

    /// Animate to `to` from where it is now.
    pub fn set(&mut self, to: f32, now: Instant) {
        if self.to == to {
            return;
        }
        self.from = self.value(now);
        self.to = to;
        self.start = Some(now);
    }

    /// Animate from `from` to `to` (an element entering from its first state).
    pub fn animate(&mut self, from: f32, to: f32, now: Instant) {
        self.from = from;
        self.to = to;
        self.start = Some(now);
    }

    /// Stand at `value` with no animation.
    pub fn jump(&mut self, value: f32) {
        self.from = value;
        self.to = value;
        self.start = None;
    }
}

/// A spring (stiffness, damping, mass) from the current value and velocity
/// toward a target; the first target is set without animating.
#[derive(Clone, Copy, Debug, Default)]
pub struct Spring {
    pub stiffness: f32,
    pub damping: f32,
    pub mass: f32,
    from: f32,
    to: f32,
    velocity: f32,
    start: Option<Instant>,
    set: bool,
}

impl Spring {
    pub fn new(stiffness: f32, damping: f32, mass: f32) -> Self {
        Spring {
            stiffness,
            damping,
            mass,
            ..Spring::default()
        }
    }

    /// The value and velocity `t` seconds after the start.
    fn sample(&self, t: f32) -> (f32, f32) {
        let w0 = (self.stiffness / self.mass).sqrt();
        let zeta = self.damping / (2. * (self.stiffness * self.mass).sqrt());
        let x0 = self.from - self.to;
        let v0 = self.velocity;
        if zeta < 1. {
            let wd = w0 * (1. - zeta * zeta).sqrt();
            let a = x0;
            let b = (v0 + zeta * w0 * x0) / wd;
            let e = (-zeta * w0 * t).exp();
            let (s, c) = (wd * t).sin_cos();
            let x = e * (a * c + b * s);
            let v = e * ((-zeta * w0) * (a * c + b * s) + (-a * wd * s + b * wd * c));
            (self.to + x, v)
        } else {
            let e = (-w0 * t).exp();
            let x = e * (x0 + (v0 + w0 * x0) * t);
            let v = e * (v0 - w0 * (v0 + w0 * x0) * t);
            (self.to + x, v)
        }
    }

    /// The value now, and whether it is still moving (it rests within 0.01
    /// of the target, under 0.01/s).
    pub fn value(&self, now: Instant) -> (f32, bool) {
        match self.start {
            None => (self.to, false),
            Some(start) => {
                let (x, v) = self.sample(now.duration_since(start).as_secs_f32());
                let settled = (x - self.to).abs() < 0.01 && v.abs() < 0.01;
                (if settled { self.to } else { x }, !settled)
            }
        }
    }

    pub fn set(&mut self, to: f32, now: Instant) {
        if !self.set {
            self.from = to;
            self.to = to;
            self.set = true;
            return;
        }
        if (to - self.to).abs() < f32::EPSILON {
            return;
        }
        let (x, v) = match self.start {
            Some(start) => self.sample(now.duration_since(start).as_secs_f32()),
            None => (self.to, 0.),
        };
        self.from = x;
        self.to = to;
        self.velocity = v;
        self.start = Some(now);
    }
}
