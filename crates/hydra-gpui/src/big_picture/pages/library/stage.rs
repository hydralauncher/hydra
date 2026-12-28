//! The library's moving pictures: each has a key and a place, and a press
//! only changes the places. A picture then moves on from wherever it is, so
//! a motion never holds up the controller.
//!
//! The timings and curves of every library motion are here.

use std::time::Instant;

use gpui::ElementTransform;
use gpui::px;

use crate::big_picture::motion::ease_in_out;
use crate::theme::cubic_bezier;

type Ease = fn(f32) -> f32;

/// Fast away, a long landing.
pub fn quint(t: f32) -> f32 {
    cubic_bezier(0.22, 1., 0.36, 1., t)
}

/// Lands a little past its place, then settles.
fn overshoot(t: f32) -> f32 {
    cubic_bezier(0.34, 1.36, 0.64, 1., t)
}

/// Slow away, gone fast.
fn leave(t: f32) -> f32 {
    cubic_bezier(0.55, 0., 1., 0.45, t)
}

/// How a picture gets to a new place. The opacity takes `fade_ms`.
#[derive(Clone, Copy, Debug)]
pub struct Timing {
    pub ms: f32,
    pub ease: Ease,
    pub fade_ms: f32,
    pub delay: f32,
}

impl Timing {
    const fn new(ms: f32, ease: Ease, fade_ms: f32) -> Self {
        Timing {
            ms,
            ease,
            fade_ms,
            delay: 0.,
        }
    }

    pub fn delay(mut self, delay: f32) -> Self {
        self.delay = delay;
        self
    }

    pub fn fade(mut self, ms: f32) -> Self {
        self.fade_ms = ms;
        self
    }
}

/// The focus moves to another collection.
pub const FOCUS: Timing = Timing::new(380., quint, 228.);
/// A collection opens: its covers fly to their places in the grid.
pub const OPEN: Timing = Timing::new(560., quint, 336.);
/// Back from a collection to its card.
pub const BACK: Timing = Timing::new(480., quint, 288.);
/// LB / RB: the next tab slides in.
pub const SLIDE: Timing = Timing::new(360., quint, 216.);
/// The sort, the filter or the console reorders the grid.
pub const SORT: Timing = Timing::new(440., quint, 264.);
/// A game drops into a collection, or comes back out.
pub const DROP: Timing = Timing::new(460., overshoot, 276.);
/// A concealed game folds shut.
pub const FOLD: Timing = Timing::new(240., leave, 60.);
/// The grid closes the gap a game left.
pub const GAP: Timing = Timing::new(420., quint, 252.);
/// A new collection flies into place.
pub const CREATE: Timing = Timing::new(560., overshoot, 336.);
/// A deleted collection's covers fall.
pub const SCATTER: Timing = Timing::new(420., leave, 420.);
/// What has no other way out.
pub const GONE: Timing = Timing::new(180., quint, 180.);
/// The part of a screen that only fades.
pub const FADE: Timing = Timing::new(150., quint, 150.);
/// Sidebar, header and toolbar make room for the collections, and return.
pub const CHROME: Timing = Timing::new(360., quint, 220.);

/// Between two covers of an opening collection, and the last one that waits.
pub const OPEN_STAGGER_MS: f32 = 24.;
pub const OPEN_STAGGER_MAX: usize = 11;
/// Between two columns of a sliding grid.
pub const SLIDE_STAGGER_MS: f32 = 18.;
pub const SLIDE_STAGGER_MAX: usize = 4;
/// Between two covers dealt to the name screen.
pub const DEAL_STAGGER_MS: f32 = 45.;
/// The grid waits for a concealed game to fold, or a revealed one to rise.
pub const FOLD_GAP_DELAY_MS: f32 = 110.;
pub const REVEAL_GAP_DELAY_MS: f32 = 330.;

/// A revealed game: it squeezes shut, opens again and rises out of the grid.
const REVEAL_MS: f32 = 620.;
/// (time, squeeze, scale, rise, opacity)
const REVEAL: [(f32, f32, f32, f32, f32); 4] = [
    (0., 1., 1., 0., 1.),
    (0.3, 0.02, 1., 0., 1.),
    (0.62, 1., 1.08, 0., 1.),
    (1., 1., 1.02, -150., 0.),
];

/// The least a squeezed picture keeps of its width (nothing draws at zero).
const MIN_SQUEEZE: f32 = 0.001;

/// Where a picture is: its centre, its size, its turn in degrees, how far it
/// is squeezed sideways, its opacity and how much of its bottom fades out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub turn: f32,
    pub squeeze: f32,
    pub opacity: f32,
    pub fade: f32,
}

impl Pose {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Pose {
            x,
            y,
            w,
            h,
            turn: 0.,
            squeeze: 1.,
            opacity: 1.,
            fade: 0.,
        }
    }

    /// From the top left corner.
    pub fn at(x: f32, y: f32, w: f32, h: f32) -> Self {
        Pose::new(x + w / 2., y + h / 2., w, h)
    }

    pub fn turn(mut self, degrees: f32) -> Self {
        self.turn = degrees;
        self
    }

    pub fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity;
        self
    }

    pub fn squeeze(mut self, squeeze: f32) -> Self {
        self.squeeze = squeeze;
        self
    }

    pub fn fade(mut self, fade: f32) -> Self {
        self.fade = fade;
        self
    }

    pub fn moved(mut self, dx: f32, dy: f32) -> Self {
        self.x += dx;
        self.y += dy;
        self
    }

    pub fn scaled(mut self, scale: f32) -> Self {
        self.w *= scale;
        self.h *= scale;
        self
    }

    fn mix(self, to: Pose, t: f32, fade: f32) -> Pose {
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        Pose {
            x: mix(self.x, to.x, t),
            y: mix(self.y, to.y, t),
            w: mix(self.w, to.w, t),
            h: mix(self.h, to.h, t),
            turn: mix(self.turn, to.turn, t),
            squeeze: mix(self.squeeze, to.squeeze, t),
            opacity: mix(self.opacity, to.opacity, fade),
            fade: mix(self.fade, to.fade, t),
        }
    }

    /// The transform that draws a picture laid out at `slot` at this place.
    /// `slot`'s centre is the point to turn around.
    pub fn transform_from(&self, slot: &Pose) -> ElementTransform {
        let scale = self.w / slot.w.max(1.);
        ElementTransform::translate(px(self.x - slot.x), px(self.y - slot.y))
            .then_rotate_degrees(self.turn)
            .then_scale_xy(scale * self.squeeze.max(MIN_SQUEEZE), scale)
    }

    /// Something of it is inside a window `w` wide and `h` high.
    pub fn on_screen(&self, w: f32, h: f32) -> bool {
        // a turned picture reaches further than its box
        let reach = (self.w + self.h) / 2.;
        self.x + reach > 0. && self.x - reach < w && self.y + reach > 0. && self.y - reach < h
    }
}

fn elapsed_ms(since: Instant, now: Instant) -> f32 {
    now.saturating_duration_since(since).as_secs_f32() * 1000.
}

/// One picture on its way from a place to another.
#[derive(Clone, Copy, Debug)]
pub struct Flight {
    from: Pose,
    pub to: Pose,
    start: Instant,
    timing: Timing,
}

impl Flight {
    pub fn new(from: Pose, to: Pose, timing: Timing, now: Instant) -> Self {
        Self::with_motion(from, to, timing, now, !crate::theme::reduced_motion())
    }

    /// Reduced motion: nothing travels, pictures only fade.
    fn with_motion(from: Pose, to: Pose, timing: Timing, now: Instant, travels: bool) -> Self {
        let (from, timing) = if travels {
            (from, timing)
        } else {
            (to.opacity(from.opacity), FADE)
        };
        Flight {
            from,
            to,
            start: now,
            timing,
        }
    }

    pub fn resting(at: Pose, now: Instant) -> Self {
        let still = Timing::new(0., quint, 0.);
        Flight {
            from: at,
            to: at,
            start: now,
            timing: still,
        }
    }

    pub fn value(&self, now: Instant) -> Pose {
        self.toward(self.to, now)
    }

    /// The place now, on the way to a `to` that may have moved since.
    pub fn toward(&self, to: Pose, now: Instant) -> Pose {
        let elapsed = elapsed_ms(self.start, now) - self.timing.delay;
        let part = |ms: f32| {
            if ms <= 0. {
                1.
            } else {
                (elapsed / ms).clamp(0., 1.)
            }
        };
        let (move_t, fade_t) = (part(self.timing.ms), part(self.timing.fade_ms));
        let eased = |t: f32, ease: Ease| if t >= 1. { 1. } else { ease(t) };
        self.from.mix(
            to,
            eased(move_t, self.timing.ease),
            eased(fade_t, ease_in_out),
        )
    }

    pub fn running(&self, now: Instant) -> bool {
        elapsed_ms(self.start, now) < self.timing.delay + self.timing.ms.max(self.timing.fade_ms)
    }

    /// Goes to `to` from where it is now.
    pub fn retarget(&mut self, to: Pose, timing: Timing, now: Instant) {
        *self = Flight::new(self.value(now), to, timing, now);
    }
}

/// How a picture leaves the stage.
#[derive(Clone, Copy, Debug)]
pub enum Leave {
    To(Pose, Timing),
    Reveal,
}

/// A picture asked onto the stage.
pub struct Target<C> {
    pub key: String,
    pub content: C,
    pub pose: Pose,
    pub z: i32,
    /// Where it comes from when it is new.
    pub from: Pose,
    pub timing: Timing,
}

struct Sprite<C> {
    content: C,
    flight: Flight,
    z: i32,
    leaving: bool,
    revealed: bool,
}

impl<C> Sprite<C> {
    fn value(&self, now: Instant) -> Pose {
        if self.revealed {
            reveal(self.flight.to, elapsed_ms(self.flight.start, now))
        } else {
            self.flight.value(now)
        }
    }

    fn running(&self, now: Instant) -> bool {
        if self.revealed {
            elapsed_ms(self.flight.start, now) < REVEAL_MS
        } else {
            self.flight.running(now)
        }
    }
}

fn reveal(at: Pose, elapsed: f32) -> Pose {
    let t = (elapsed / REVEAL_MS).clamp(0., 1.);
    let after = REVEAL.iter().position(|k| t <= k.0).unwrap_or(0).max(1);
    let (a, b) = (REVEAL[after - 1], REVEAL[after]);
    let t = ease_in_out((t - a.0) / (b.0 - a.0));
    let mix = |a: f32, b: f32| a + (b - a) * t;
    at.squeeze(mix(a.1, b.1))
        .scaled(mix(a.2, b.2))
        .moved(0., mix(a.3, b.3))
        .opacity(mix(a.4, b.4))
}

/// A picture to draw this frame.
pub struct Drawn<'a, C> {
    pub key: &'a str,
    pub content: &'a C,
    pub pose: Pose,
}

/// The pictures on screen by key, the ones on their way out included.
pub struct Stage<C> {
    sprites: Vec<(String, Sprite<C>)>,
}

impl<C> Default for Stage<C> {
    fn default() -> Self {
        Stage {
            sprites: Vec::new(),
        }
    }
}

impl<C> Stage<C> {
    /// The pictures wanted now. One that is there goes on from where it is;
    /// one no longer wanted leaves by `leave`.
    pub fn place(
        &mut self,
        targets: Vec<Target<C>>,
        leave: impl Fn(&str, &C, Pose) -> Leave,
        now: Instant,
    ) {
        for (key, sprite) in &mut self.sprites {
            if sprite.leaving || targets.iter().any(|t| t.key == *key) {
                continue;
            }
            sprite.leaving = true;
            match leave(key, &sprite.content, sprite.flight.to) {
                Leave::To(to, timing) => sprite.flight.retarget(to, timing, now),
                Leave::Reveal => {
                    sprite.revealed = !crate::theme::reduced_motion();
                    let to = sprite.flight.to;
                    let gone = if sprite.revealed { to } else { to.opacity(0.) };
                    sprite.flight = Flight::new(to, gone, GONE, now);
                }
            }
        }
        for target in targets {
            match self.sprites.iter_mut().find(|(key, _)| *key == target.key) {
                Some((_, sprite)) => {
                    if sprite.leaving || sprite.flight.to != target.pose {
                        let from = sprite.value(now);
                        sprite.flight = Flight::new(from, target.pose, target.timing, now);
                    }
                    sprite.leaving = false;
                    sprite.revealed = false;
                    sprite.content = target.content;
                    sprite.z = target.z;
                }
                None => self.sprites.push((
                    target.key,
                    Sprite {
                        content: target.content,
                        flight: Flight::new(target.from, target.pose, target.timing, now),
                        z: target.z,
                        leaving: false,
                        revealed: false,
                    },
                )),
            }
        }
        self.sprites.sort_by_key(|(_, sprite)| sprite.z);
    }

    /// Puts `content` on its way out, on top.
    pub fn send_off(&mut self, key: String, content: C, from: Pose, how: Leave, now: Instant) {
        self.sprites.retain(|(k, _)| *k != key);
        let z = self.sprites.last().map_or(0, |(_, s)| s.z);
        let flight = Flight::resting(from, now);
        self.sprites.push((
            key,
            Sprite {
                content,
                flight,
                z,
                leaving: false,
                revealed: false,
            },
        ));
        if let Some((_, sprite)) = self.sprites.last_mut() {
            sprite.leaving = true;
            match how {
                Leave::To(to, timing) => sprite.flight.retarget(to, timing, now),
                Leave::Reveal if crate::theme::reduced_motion() => {
                    sprite.flight.retarget(from.opacity(0.), GONE, now)
                }
                Leave::Reveal => sprite.revealed = true,
            }
        }
    }

    /// Lets go of the pictures that left.
    pub fn sweep(&mut self, now: Instant) {
        self.sprites
            .retain(|(_, sprite)| !sprite.leaving || sprite.running(now));
    }

    pub fn running(&self, now: Instant) -> bool {
        self.sprites.iter().any(|(_, s)| s.running(now))
    }

    pub fn is_empty(&self) -> bool {
        self.sprites.is_empty()
    }

    /// The pictures from back to front.
    pub fn drawn(&self, now: Instant) -> impl Iterator<Item = Drawn<'_, C>> {
        self.sprites.iter().map(move |(key, sprite)| Drawn {
            key,
            content: &sprite.content,
            pose: sprite.value(now),
        })
    }

    /// Where a picture that stays is now.
    pub fn pose(&self, key: &str, now: Instant) -> Option<Pose> {
        self.sprites
            .iter()
            .find(|(k, s)| k == key && !s.leaving)
            .map(|(_, s)| s.value(now))
    }

    pub fn clear(&mut self) {
        self.sprites.clear();
    }

    /// Takes a picture off at once: something else draws it from here on.
    pub fn take(&mut self, key: &str, now: Instant) -> Option<Pose> {
        let index = self.sprites.iter().position(|(k, _)| k == key)?;
        Some(self.sprites.remove(index).1.value(now))
    }

    /// The page under the pictures moved.
    pub fn shift(&mut self, dy: f32) {
        for (_, sprite) in &mut self.sprites {
            sprite.flight.from.y += dy;
            sprite.flight.to.y += dy;
        }
    }
}

/// One of several things shown at a place (a text, a backdrop): the new one
/// comes in while the old one goes.
pub struct Swap<T> {
    pub current: Option<T>,
    pub previous: Option<T>,
    since: Option<Instant>,
}

impl<T> Default for Swap<T> {
    fn default() -> Self {
        Swap {
            current: None,
            previous: None,
            since: None,
        }
    }
}

impl<T: PartialEq> Swap<T> {
    /// Shows `value`; true when it is another one. An equal one takes the
    /// place at once (its details may differ).
    pub fn set(&mut self, value: Option<T>, now: Instant) -> bool {
        if self.current == value {
            self.current = value;
            return false;
        }
        self.previous = std::mem::replace(&mut self.current, value);
        self.since = Some(now);
        true
    }

    /// Milliseconds since the change (None: nothing changed yet).
    pub fn elapsed(&self, now: Instant) -> Option<f32> {
        self.since.map(|since| elapsed_ms(since, now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn after(start: Instant, ms: u64) -> Instant {
        start + Duration::from_millis(ms)
    }

    fn target(key: &str, x: f32) -> Target<()> {
        let pose = Pose::new(x, 0., 10., 10.);
        Target {
            key: key.into(),
            content: (),
            pose,
            z: 0,
            from: pose.opacity(0.),
            timing: FOCUS,
        }
    }

    fn gone(_: &str, _: &(), pose: Pose) -> Leave {
        Leave::To(pose.opacity(0.), GONE)
    }

    #[test]
    fn a_new_place_starts_from_where_the_picture_is() {
        let start = Instant::now();
        let at = |x| Pose::new(x, 0., 10., 10.);
        let mut flight = Flight::with_motion(at(0.), at(100.), FOCUS, start, true);
        let half = after(start, 60);
        let before = flight.value(half);
        assert!(before.x > 0. && before.x < 100.);
        flight.from = before;
        flight.to = at(-50.);
        flight.start = half;
        assert_eq!(flight.value(half).x, before.x);
        assert_eq!(flight.value(after(half, 400)).x, -50.);
    }

    #[test]
    fn reduced_motion_only_fades() {
        let start = Instant::now();
        let from = Pose::new(0., 0., 10., 10.).opacity(0.);
        let to = Pose::new(100., 40., 20., 20.);
        let flight = Flight::with_motion(from, to, OPEN.delay(200.), start, false);
        let first = flight.value(start);
        assert_eq!((first.x, first.y, first.w), (100., 40., 20.));
        assert_eq!(first.opacity, 0.);
        assert!(!flight.running(after(start, 151)));
    }

    #[test]
    fn a_picture_that_left_goes_once_it_is_out() {
        let now = Instant::now();
        let mut stage = Stage::default();
        stage.place(vec![target("a", 0.), target("b", 10.)], gone, now);
        stage.place(vec![target("b", 10.)], gone, now);
        assert_eq!(stage.drawn(now).count(), 2);
        assert!(stage.pose("a", now).is_none());
        stage.sweep(after(now, 600));
        assert_eq!(stage.drawn(now).count(), 1);
    }

    #[test]
    fn a_picture_asked_for_again_turns_back() {
        let now = Instant::now();
        let mut stage = Stage::default();
        stage.place(vec![target("a", 0.)], gone, now);
        stage.place(vec![], gone, after(now, 500));
        stage.place(vec![target("a", 0.)], gone, after(now, 550));
        stage.sweep(after(now, 2000));
        assert_eq!(stage.pose("a", after(now, 2000)).unwrap().opacity, 1.);
    }

    #[test]
    fn a_revealed_game_squeezes_opens_and_rises() {
        let at = Pose::new(0., 0., 100., 150.);
        assert_eq!(reveal(at, 0.), at);
        assert!(reveal(at, REVEAL_MS * 0.3).squeeze < 0.03);
        let open = reveal(at, REVEAL_MS * 0.62);
        assert!(open.squeeze > 0.99 && open.w > 107.);
        let end = reveal(at, REVEAL_MS);
        assert_eq!((end.y, end.opacity), (-150., 0.));
    }
}
