//! A favorite reaching the top of the list: the row lifts (lit, shadowed,
//! drawn over the others) and glides from its old place to its new one
//! while the rows it passes slide down to make room, all from the same
//! frame and on the same curve; its heart pops as it lands. An unfavorite
//! glides back down. Every row that changed place eases from where it was
//! drawn (FLIP), so a toggle during the motion
//! carries on from there. A place out of view is reached from (or left
//! through) the list's edge, so a long trip stays short. A favorite that
//! keeps its place (favorites not first) only pops its heart.
//!
//! The clock starts at the first frame drawn after the change, so the work
//! that applied the change never eats into the motion.

use std::collections::HashMap;
use std::ops::Range;
use std::time::Instant;

use super::ROW_PITCH;
use crate::data::SidebarRow;
use crate::theme;

/// The rows shifting one place (with no row gliding, or alongside it: as
/// long as its trip).
const MOVE_MS: f32 = 300.;
/// The toggled row's trip: longer the farther it goes, within these.
const GLIDE_MIN_MS: f32 = 280.;
const GLIDE_MAX_MS: f32 = 420.;
/// Added per px travelled.
const GLIDE_MS_PER_PX: f32 = 0.15;
/// The gliding row's light while it travels (a new favorite's is full).
const TRAVEL_LIT: f32 = 0.5;
/// The new favorite's light comes up, holds, then fades.
const LIT_RISE_MS: f32 = 120.;
const LIT_UNTIL_MS: f32 = 1000.;
const LIT_FADE_MS: f32 = 600.;
/// The heart pops as the row lands.
const HEART_DELAY_MS: f32 = 180.;
const HEART_MS: f32 = 350.;
/// The heart grows from this scale, fading in over HEART_FADE_MS.
const HEART_FROM: f32 = 0.4;
const HEART_FADE_MS: f32 = 150.;
/// More changes at once (a sync) aren't animated.
const MAX_CHANGED: usize = 3;
/// A row this far (px) or more from where it was drawn moves; a nearer one
/// is already in place.
const MIN_MOVE_PX: f32 = 0.5;

/// var(--ease-smooth-out): every move.
const EASE_SMOOTH_OUT: [f32; 4] = [0.22, 1., 0.36, 1.];
/// The heart's overshooting spring (like_burst.rs).
const EASE_SPRING: [f32; 4] = [0.34, 1.96, 0.64, 1.];

fn ease(curve: [f32; 4], t: f32) -> f32 {
    theme::cubic_bezier(curve[0], curve[1], curve[2], curve[3], t.clamp(0., 1.))
}

/// A row's place and look this frame.
#[derive(Clone, Copy)]
pub(super) struct Fx {
    /// From its resting place, px.
    pub dy: f32,
    /// The highlight, 0..1.
    pub lit: f32,
    pub heart_scale: f32,
    pub heart_alpha: f32,
    /// The row takes part in the motion (its transitions and hover wait).
    pub active: bool,
    /// The toggled row: opaque and drawn last, over the rows it passes.
    pub lifted: bool,
    /// How far it's lifted (its shadow and wash), 0..1: down as it lands.
    pub lift: f32,
}

impl Fx {
    pub const STILL: Fx = Fx {
        dy: 0.,
        lit: 0.,
        heart_scale: 1.,
        heart_alpha: 1.,
        active: false,
        lifted: false,
        lift: 0.,
    };
}

/// A row that changed place: drawn from `from_y` to `to_y` (list px; its
/// rest place unless that's out of view) over `ms`.
struct Move {
    index: usize,
    from_y: f32,
    to_y: f32,
    ms: f32,
}

#[derive(Default)]
pub(super) struct FavoriteMotion {
    /// The motion's first frame; None until it's drawn.
    started: Option<Instant>,
    /// A motion waits for its first frame.
    armed: bool,
    moves: HashMap<String, Move>,
    /// The toggled row that changed place, and whether it became a favorite.
    lead: Option<(String, bool)>,
    /// A new favorite that kept its place.
    pop: Option<String>,
    total_ms: f32,
}

pub(super) fn key(row: &SidebarRow) -> String {
    format!("{}:{}", row.shop, row.object_id)
}

fn ms(at: Instant, now: Instant) -> f32 {
    now.saturating_duration_since(at).as_secs_f32() * 1000.
}

/// The smoothstep curve (3t^2 - 2t^3): flat at both ends, 0..1.
fn smoothstep(t: f32) -> f32 {
    t * t * (3. - 2. * t)
}

fn smooth(t: f32) -> f32 {
    ease(EASE_SMOOTH_OUT, t)
}

/// The heart's pop, `t` ms after it starts.
fn heart(t: f32) -> (f32, f32) {
    if t <= 0. {
        return (HEART_FROM, 0.);
    }
    let spring = ease(EASE_SPRING, t / HEART_MS);
    (
        HEART_FROM + (1. - HEART_FROM) * spring,
        (t / HEART_FADE_MS).min(1.),
    )
}

/// The new favorite's light, `t` ms after the start.
fn lit(t: f32) -> f32 {
    if t < LIT_UNTIL_MS {
        (t / LIT_RISE_MS).min(1.)
    } else {
        1. - smooth((t - LIT_UNTIL_MS) / LIT_FADE_MS)
    }
}

impl FavoriteMotion {
    /// The rows were rebuilt: a favorite flag that flipped starts the motion.
    /// `view`: the list's visible span (list px), where the trips are kept.
    pub fn diff(&mut self, old: &[SidebarRow], new: &[SidebarRow], view: Range<f32>, now: Instant) {
        let before: HashMap<String, (usize, &SidebarRow)> = old
            .iter()
            .enumerate()
            .map(|(i, row)| (key(row), (i, row)))
            .collect();
        let changed: Vec<(usize, &SidebarRow)> = new
            .iter()
            .enumerate()
            .filter(|(_, row)| {
                before
                    .get(&key(row))
                    .is_some_and(|(_, was)| was.favorite != row.favorite)
            })
            .collect();
        if changed.is_empty() {
            return;
        }
        // where each row is drawn now: a motion still running carries on
        let drawn: HashMap<&str, f32> = before
            .iter()
            .map(|(key, &(i, row))| {
                let y = i as f32 * ROW_PITCH + self.fx(row, i, now).dy;
                (key.as_str(), y)
            })
            .collect();
        let mut motion = Self::default();
        if changed.len() > MAX_CHANGED || theme::reduced_motion() {
            *self = motion;
            return;
        }
        let moved = |(i, row): &&(usize, &SidebarRow)| before[&key(row)].0 != *i;
        let lead = changed
            .iter()
            .filter(moved)
            .find(|(_, row)| row.favorite)
            .or_else(|| changed.iter().find(moved))
            .map(|(_, row)| (key(row), row.favorite));
        let pop = changed
            .iter()
            .find(|c| c.1.favorite && !moved(c))
            .map(|(_, row)| key(row));
        // a trip out of view starts (or ends) just past the list's edge; one
        // wholly past the same edge keeps its places, so a scroll during the
        // motion doesn't find those rows piled at the edge
        let (top, bottom) = (view.start - ROW_PITCH, view.end.max(view.start));
        let keep = |from: f32, rest: f32| {
            if (from < top && rest < top) || (from > bottom && rest > bottom) {
                (from, rest)
            } else {
                (from.clamp(top, bottom), rest.clamp(top, bottom))
            }
        };
        let trips: Vec<(String, usize, f32, f32)> = new
            .iter()
            .enumerate()
            .filter_map(|(index, row)| {
                let key = key(row);
                let from = *drawn.get(key.as_str())?;
                let rest = index as f32 * ROW_PITCH;
                let (from_y, to_y) = keep(from, rest);
                ((from - rest).abs() >= MIN_MOVE_PX).then_some((key, index, from_y, to_y))
            })
            .collect();
        // the rows the gliding one passes move with it
        let ms = trips
            .iter()
            .find(|(key, ..)| lead.as_ref().is_some_and(|(k, _)| k == key))
            .map_or(MOVE_MS, |(_, _, from_y, to_y)| {
                (GLIDE_MIN_MS + (to_y - from_y).abs() * GLIDE_MS_PER_PX).min(GLIDE_MAX_MS)
            });
        for (key, index, from_y, to_y) in trips {
            motion.total_ms = motion.total_ms.max(ms);
            motion.moves.insert(
                key,
                Move {
                    index,
                    from_y,
                    to_y,
                    ms,
                },
            );
        }
        if lead.as_ref().is_some_and(|(_, favorite)| *favorite) {
            motion.total_ms = motion.total_ms.max(LIT_UNTIL_MS + LIT_FADE_MS);
        }
        if pop.is_some() {
            motion.total_ms = motion.total_ms.max(HEART_MS);
        }
        motion.armed = motion.total_ms > 0.;
        motion.lead = lead;
        motion.pop = pop;
        *self = motion;
    }

    /// A frame is being drawn: a new motion starts its clock here.
    pub fn frame(&mut self, now: Instant) {
        if self.armed {
            self.armed = false;
            self.started = Some(now);
        }
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.armed || self.started.is_some_and(|at| ms(at, now) < self.total_ms)
    }

    /// Ms since the first frame, while the motion runs.
    fn t(&self, now: Instant) -> Option<f32> {
        let t = ms(self.started?, now);
        (t < self.total_ms).then_some(t)
    }

    /// The row at `index` this frame.
    pub fn fx(&self, row: &SidebarRow, index: usize, now: Instant) -> Fx {
        // armed: the first frame draws every row where it was
        let t = if self.armed { Some(0.) } else { self.t(now) };
        let Some(t) = t else {
            return Fx::STILL;
        };
        let key = key(row);
        let mut fx = Fx::STILL;
        let mut travel = 1.;
        if let Some(m) = self.moves.get(&key) {
            travel = (t / m.ms).min(1.);
            let p = smooth(travel);
            if p < 1. {
                fx.dy = m.from_y + (m.to_y - m.from_y) * p - index as f32 * ROW_PITCH;
                fx.active = true;
            }
        }
        if let Some((_, favorite)) = self.lead.as_ref().filter(|(k, _)| *k == key) {
            fx.active = true;
            fx.lifted = true;
            // held through most of the trip, set down as it lands
            fx.lift = 1. - smoothstep(travel);
            fx.lit = fx.lift * TRAVEL_LIT;
            if *favorite {
                fx.lit = fx.lit.max(lit(t));
                (fx.heart_scale, fx.heart_alpha) = heart(t - HEART_DELAY_MS);
            }
        }
        if self.pop.as_deref() == Some(key.as_str()) {
            fx.active = true;
            (fx.heart_scale, fx.heart_alpha) = heart(t);
        }
        fx
    }

    /// The rows still on their way (index, key, list px drawn at): the list
    /// also draws those that pass through view from outside the range it
    /// draws.
    pub fn moving(&self, now: Instant) -> impl Iterator<Item = (usize, &str, f32)> {
        let t = if self.armed { Some(0.) } else { self.t(now) };
        self.moves.iter().filter_map(move |(key, m)| {
            let t = t.filter(|t| *t < m.ms)?;
            let y = m.from_y + (m.to_y - m.from_y) * smooth(t / m.ms);
            Some((m.index, key.as_str(), y))
        })
    }

    /// The lifted row's key while the motion runs.
    pub fn lead(&self, now: Instant) -> Option<&str> {
        self.lead
            .as_ref()
            .filter(|_| self.animating(now))
            .map(|(key, _)| key.as_str())
    }
}
