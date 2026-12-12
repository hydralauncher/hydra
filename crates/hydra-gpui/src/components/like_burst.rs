//! transitions.dev's Like button for a 16px heart: liking fills the heart
//! (150ms, ease-smooth-out), pops it (scale 1 → 0.82 → 1 on the
//! overshooting cubic-bezier(0.34, 1.96, 0.64, 1), 350ms) and throws 8 dots
//! whose direction, reach, speed, delay, size and end scale change on every
//! like, so the spray never repeats. Unliking only empties the heart. With
//! reduced motion the heart fills without the pop or the burst.
//!
//! The heart is two Octicons with the same outline (heart, heart-fill)
//! crossfaded, standing in for CSS's fill transition on one path.

use std::cell::Cell;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use gpui::{
    AnyElement, IntoElement, ParentElement, Rgba, Styled, Transformation, div, px, size, svg,
};

use crate::assets::icon;
use crate::theme;

const DOTS: usize = 8;
/// --like-fill
const FILL_MS: f32 = 150.;
/// --like-pop
const POP_MS: f32 = 350.;
/// --like-particle-dur
const BURST_MS: f32 = 600.;
/// --like-particle-dist
const DIST: f32 = 20.;
/// --like-particle-size
const DOT_SIZE: f32 = 2.5;
const ICON: f32 = 16.;

// seedParticles' per-dot spread: a value is MIN + random * SPREAD
/// Off the dot's even angle, either way, degrees.
const ANGLE_JITTER_DEG: f32 = 16.;
/// The reach, a factor of DIST.
const REACH_MIN: f32 = 0.68;
const REACH_SPREAD: f32 = 0.5;
/// The flight's duration, a factor of BURST_MS.
const DURATION_MIN: f32 = 0.78;
const DURATION_SPREAD: f32 = 0.44;
/// The start's delay, up to this many ms.
const DELAY_MAX_MS: f32 = 70.;
/// The scale at the end of the flight.
const END_SCALE_MIN: f32 = 0.35;
const END_SCALE_SPREAD: f32 = 0.4;
/// The size, a factor of DOT_SIZE.
const SIZE_MIN: f32 = 0.6;
const SIZE_SPREAD: f32 = 0.8;

/// @keyframes t-like-pop: the low point's scale, and when it's reached.
const POP_LOW: f32 = 0.82;
const POP_LOW_AT: f32 = 0.3;
/// @keyframes t-like-burst: at BURST_IN_AT a dot is full size and opaque,
/// BURST_IN_REACH of the way out, from BURST_START_SCALE.
const BURST_IN_AT: f32 = 0.2;
const BURST_IN_REACH: f32 = 0.25;
const BURST_START_SCALE: f32 = 0.4;

/// var(--ease-smooth-out): the fill.
const EASE_SMOOTH_OUT: [f32; 4] = [0.22, 1., 0.36, 1.];
/// --like-pop-ease: the overshooting spring.
const EASE_SPRING: [f32; 4] = [0.34, 1.96, 0.64, 1.];
/// CSS `ease-out`: the burst.
const EASE_OUT: [f32; 4] = [0., 0., 0.58, 1.];

fn ease(curve: [f32; 4], t: f32) -> f32 {
    theme::cubic_bezier(curve[0], curve[1], curve[2], curve[3], t)
}

/// The random number generator's seed when the clock can't give one.
const SEED_FALLBACK: u64 = 0x9E37_79B9_7F4A_7C15;

#[derive(Clone, Copy, Default)]
struct Dot {
    /// The full flight, px from the heart's center.
    x: f32,
    y: f32,
    duration: f32,
    delay: f32,
    end_scale: f32,
    /// A factor of DOT_SIZE.
    size: f32,
}

#[derive(Default)]
pub struct LikeBurst {
    /// The last toggle: the fill eases from the other state.
    toggled: Option<Instant>,
    /// The last like: the pop and the burst.
    liked: Option<Instant>,
    dots: [Dot; DOTS],
    /// The burst's end (its slowest dot), ms after `liked`.
    burst_ms: f32,
    seed: Cell<u64>,
}

impl LikeBurst {
    /// The heart was clicked; `liking`: it becomes filled.
    pub fn toggle(&mut self, liking: bool) {
        let now = Instant::now();
        self.toggled = Some(now);
        self.liked = None;
        if liking && !theme::reduced_motion() {
            self.seed_dots();
            self.liked = Some(now);
        }
    }

    /// Still moving: the view asks for the next frame.
    pub fn animating(&self, now: Instant) -> bool {
        let fill = self.toggled.is_some_and(|at| ms(at, now) < FILL_MS);
        let like = self
            .liked
            .is_some_and(|at| ms(at, now) < self.burst_ms.max(POP_MS));
        fill || like
    }

    /// The heart in `color`, filled when `liked`, mid-animation at `now`.
    pub fn render(&self, liked: bool, color: Rgba, now: Instant) -> AnyElement {
        let fill = match self.toggled {
            Some(at) => {
                let t = ease(EASE_SMOOTH_OUT, ms(at, now) / FILL_MS);
                if liked { t } else { 1. - t }
            }
            None if liked => 1.,
            None => 0.,
        };
        let scale = self
            .liked
            .map(|at| pop_scale(ms(at, now) / POP_MS))
            .unwrap_or(1.);
        let heart = |name: &'static str, opacity: f32| {
            svg()
                .path(icon(name))
                .absolute()
                .top_0()
                .left_0()
                .size(px(ICON))
                .text_color(color)
                .opacity(opacity)
                .with_transformation(Transformation::scale(size(scale, scale)))
        };
        let since = self.liked.map(|at| ms(at, now));
        div()
            .relative()
            .size(px(ICON))
            .flex_none()
            .child(heart("heart", 1. - fill))
            .child(heart("heart-fill", fill))
            .children(since.into_iter().flat_map(|since| {
                self.dots
                    .iter()
                    .filter_map(move |dot| particle(dot, since, color))
            }))
            .into_any_element()
    }

    /// transitions.dev's seedParticles.
    fn seed_dots(&mut self) {
        let mut burst = 0f32;
        for (i, dot) in self.dots.iter_mut().enumerate() {
            let jitter = (random(&self.seed) * 2. - 1.) * ANGLE_JITTER_DEG;
            let angle = (360. / DOTS as f32) * i as f32 + jitter;
            let reach = DIST * (REACH_MIN + random(&self.seed) * REACH_SPREAD);
            let (sin, cos) = angle.to_radians().sin_cos();
            *dot = Dot {
                x: cos * reach,
                y: sin * reach,
                duration: BURST_MS * (DURATION_MIN + random(&self.seed) * DURATION_SPREAD),
                delay: (random(&self.seed) * DELAY_MAX_MS).round(),
                end_scale: END_SCALE_MIN + random(&self.seed) * END_SCALE_SPREAD,
                size: SIZE_MIN + random(&self.seed) * SIZE_SPREAD,
            };
            burst = burst.max(dot.delay + dot.duration);
        }
        self.burst_ms = burst;
    }
}

fn ms(at: Instant, now: Instant) -> f32 {
    now.saturating_duration_since(at).as_secs_f32() * 1000.
}

/// @keyframes t-like-pop { 0% 1, 30% 0.82, 100% 1 }, the spring easing each
/// stretch as CSS does.
fn pop_scale(t: f32) -> f32 {
    let dip = 1. - POP_LOW;
    if t >= 1. {
        1.
    } else if t < POP_LOW_AT {
        1. - dip * ease(EASE_SPRING, t / POP_LOW_AT)
    } else {
        POP_LOW + dip * ease(EASE_SPRING, (t - POP_LOW_AT) / (1. - POP_LOW_AT))
    }
}

/// @keyframes t-like-burst, ease-out on each stretch: in over the first
/// BURST_IN_AT (BURST_IN_REACH of the way, full size), then out to the end
/// and faded.
fn particle(dot: &Dot, since: f32, color: Rgba) -> Option<AnyElement> {
    let t = (since - dot.delay) / dot.duration;
    if !(0. ..1.).contains(&t) {
        return None;
    }
    let (opacity, reach, scale) = if t < BURST_IN_AT {
        let u = ease(EASE_OUT, t / BURST_IN_AT);
        (
            u,
            BURST_IN_REACH * u,
            BURST_START_SCALE + (1. - BURST_START_SCALE) * u,
        )
    } else {
        let u = ease(EASE_OUT, (t - BURST_IN_AT) / (1. - BURST_IN_AT));
        (
            1. - u,
            BURST_IN_REACH + (1. - BURST_IN_REACH) * u,
            1. + (dot.end_scale - 1.) * u,
        )
    };
    let d = DOT_SIZE * dot.size * scale;
    Some(
        div()
            .absolute()
            .left(px(ICON / 2. + dot.x * reach - d / 2.))
            .top(px(ICON / 2. + dot.y * reach - d / 2.))
            .size(px(d))
            .rounded_full()
            .bg(color)
            .opacity(opacity)
            .into_any_element(),
    )
}

/// xorshift64, seeded from the clock: the spray only has to look random.
fn random(state: &Cell<u64>) -> f32 {
    let mut x = state.get();
    if x == 0 {
        x = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(SEED_FALLBACK)
            | 1;
    }
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    state.set(x);
    (x >> 40) as f32 / (1u64 << 24) as f32
}
