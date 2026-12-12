//! The download modal's source carousel: snaps aligned to the slides'
//! starts, and the focus's threshold alignment.
//!
//! The snaps are each slide's start, contained between the content's end
//! and 0, trimmed. The carousel scrolls to a snap (or jumps to it), to the
//! next or previous snap, or by a distance, through a scroll body
//! (`velocity += diff / duration; velocity *= 0.68`) stepped at 60 updates
//! a second with the drawn location interpolated between the last two. A
//! jump (or duration 0) lands at once.
//!
//! The track has no end padding: it would change nothing on screen, as the
//! content size ends at the last slide and the track is translated, not
//! scrolled.

use std::cell::RefCell;
use std::time::Instant;

use gpui::{Bounds, Pixels};

/// The scroll body's fixed step.
const STEP_MS: f32 = 1000. / 60.;
/// The scroll body's duration.
const DURATION: f32 = 10.;
/// The scroll body's friction.
const FRICTION: f32 = 0.68;
/// How far the content may pass the viewport and still fit.
const PIXEL_TOLERANCE: f32 = 2.;
const PARTIAL_VISIBLE_SOURCE_RATIO: f32 = 0.5;
const SLIDE_MEASUREMENT_EPSILON_PX: f32 = 1.;

/// Probe keys: the viewport, the track and each slide.
pub const VIEWPORT_PROBE: &str = "download-game-modal-sources-viewport";
pub const TRACK_PROBE: &str = "download-game-modal-sources-track";

pub fn slide_probe(index: usize) -> String {
    format!("download-game-modal-source-slide-{index}")
}

#[derive(Default)]
struct Embla {
    /// the location, the previous one and the target (translate, <= 0)
    location: f32,
    previous: f32,
    target: f32,
    velocity: f32,
    /// the scroll body's duration (0: instant)
    duration: f32,
    /// the selected snap
    index: usize,
    running: bool,
    stepped: Option<Instant>,
    accumulated: f32,
    /// what the last frame drew
    drawn: f32,
    /// the slide focused last, and the focus id aligned last
    prev_focused: Option<usize>,
    last_aligned: Option<String>,
    /// the focus last frame (a focus moving in aligns the carousel)
    last_focus: Option<String>,
    /// a nudge for this slide, on the next frame
    nudge: Option<usize>,
    /// a restore-focus alignment, on the next frame
    restore: Option<(usize, String)>,
    /// the sources (and whether they load) the state belongs to
    key: Option<String>,
}

thread_local! {
    static EMBLA: RefCell<Embla> = RefCell::new(Embla {
        duration: DURATION,
        ..Default::default()
    });
}

/// The measured geometry: the viewport, and each slide's start and width
/// relative to the track (unaffected by the translate).
struct Geometry {
    viewport: Bounds<Pixels>,
    slides: Vec<(f32, f32)>,
}

impl Geometry {
    fn measure(count: usize) -> Option<Self> {
        let viewport = crate::big_picture::components::fx::bounds(VIEWPORT_PROBE)?;
        let track = crate::big_picture::components::fx::bounds(TRACK_PROBE)?;
        let slides = (0..count)
            .map(|i| {
                crate::big_picture::components::fx::bounds(&slide_probe(i)).map(|b| {
                    (
                        f32::from(b.origin.x - track.origin.x),
                        f32::from(b.size.width),
                    )
                })
            })
            .collect::<Option<Vec<_>>>()?;
        (!slides.is_empty()).then_some(Geometry { viewport, slides })
    }

    fn view(&self) -> f32 {
        f32::from(self.viewport.size.width)
    }

    /// The contained snaps and the scroll bounds (min, max).
    fn snaps(&self) -> (Vec<f32>, f32) {
        let view = self.view();
        let (last_x, last_w) = *self.slides.last().unwrap_or(&(0., 0.));
        // the content's size: the last slide's start and width (no end gap)
        let content = last_x + last_w;
        let min = (view - content).min(0.);
        let max = 0.;
        if content <= view + PIXEL_TOLERANCE {
            return (vec![max], min);
        }
        let count = self.slides.len();
        let bounded: Vec<f32> = self
            .slides
            .iter()
            .enumerate()
            .map(|(i, &(x, _))| {
                let snap = (-x).clamp(min, max);
                let value = if i == 0 {
                    max
                } else if i == count - 1 {
                    min
                } else if (min - snap).abs() <= 1. {
                    min
                } else if (max - snap).abs() <= 1. {
                    max
                } else {
                    snap
                };
                (value * 1000.).round() / 1000.
            })
            .collect();
        let start = bounded[0];
        let end = *bounded.last().unwrap_or(&start);
        let lo = bounded.iter().rposition(|s| *s == start).unwrap_or(0);
        let hi = bounded.iter().position(|s| *s == end).unwrap_or(count - 1) + 1;
        (bounded[lo..hi].to_vec(), min)
    }

    /// A slide's drawn box at `location`.
    fn rect(&self, index: usize, location: f32) -> Option<(f32, f32)> {
        let (x, w) = *self.slides.get(index)?;
        let left = f32::from(self.viewport.origin.x) + x + location;
        Some((left, left + w))
    }

    fn viewport_edges(&self) -> (f32, f32) {
        let left = f32::from(self.viewport.origin.x);
        (left, left + self.view())
    }
}

impl Embla {
    /// Scroll to `target`: the target moves, the index follows, the body
    /// animates (or lands at once).
    fn scroll_to(&mut self, target: f32, index: usize) {
        let distance = target - self.target;
        self.target = target;
        self.index = index;
        if distance != 0. {
            if self.duration == 0. {
                self.velocity = 0.;
                self.location = self.target;
                self.previous = self.target;
                self.drawn = self.target;
                self.running = false;
            } else if !self.running {
                self.running = true;
                self.stepped = None;
                self.accumulated = 0.;
            }
        }
    }

    /// Scroll to the snap at `index` (a jump lands at once).
    fn scroll_to_index(&mut self, g: &Geometry, index: usize, jump: bool) {
        let (snaps, _) = g.snaps();
        let index = index.min(snaps.len().saturating_sub(1));
        self.duration = if jump { 0. } else { DURATION };
        self.scroll_to(snaps[index], index);
    }

    /// Scroll by `distance`; the index follows the nearest snap.
    fn scroll_by(&mut self, g: &Geometry, distance: f32) {
        let (snaps, min) = g.snaps();
        // (a target past the ends is pulled back: clamped here)
        let target = (self.target + distance).clamp(min, 0.);
        let index = snaps
            .iter()
            .enumerate()
            .min_by(|a, b| (a.1 - target).abs().total_cmp(&(b.1 - target).abs()))
            .map_or(0, |(i, _)| i);
        self.scroll_to(target, index);
    }

    fn can_scroll(&self, g: &Geometry, next: bool) -> bool {
        let count = g.snaps().0.len();
        if next {
            self.index + 1 < count
        } else {
            self.index > 0
        }
    }

    /// The next or the previous snap (not a jump).
    fn scroll_step(&mut self, g: &Geometry, next: bool) {
        let index = if next {
            self.index + 1
        } else {
            self.index.saturating_sub(1)
        };
        self.scroll_to_index(g, index, false);
    }

    /// The focused slide pulled fully in.
    fn nudge_clipped(&mut self, g: &Geometry, focused: usize) {
        let Some((left, right)) = g.rect(focused, self.drawn) else {
            return;
        };
        let (view_left, view_right) = g.viewport_edges();
        let right_overflow = right - view_right + SLIDE_MEASUREMENT_EPSILON_PX;
        let left_overflow = view_left - left + SLIDE_MEASUREMENT_EPSILON_PX;
        let delta = if right_overflow > SLIDE_MEASUREMENT_EPSILON_PX {
            -right_overflow
        } else if left_overflow > SLIDE_MEASUREMENT_EPSILON_PX {
            left_overflow
        } else {
            0.
        };
        if delta.abs() <= SLIDE_MEASUREMENT_EPSILON_PX {
            return;
        }
        self.scroll_by(g, delta);
    }

    /// The threshold alignment as the focus moves from `previous` to
    /// `next` (`restore`: the focus came back to `next`).
    fn sync(&mut self, g: &Geometry, previous: Option<usize>, next: usize, restore: bool) {
        // the slides in view
        let (view_left, view_right) = g.viewport_edges();
        let visible: Vec<usize> = (0..g.slides.len())
            .filter(|&i| {
                let Some((left, right)) = g.rect(i, self.drawn) else {
                    return false;
                };
                let width = right - left;
                let shown = (right.min(view_right) - left.max(view_left)).max(0.);
                shown + SLIDE_MEASUREMENT_EPSILON_PX >= width * PARTIAL_VISIBLE_SOURCE_RATIO
            })
            .collect();
        let Some(&first_visible) = visible.first() else {
            return;
        };
        let slide_count = g.slides.len();
        let visible_count = visible.len().min(slide_count - first_visible).max(1);
        let right_trigger = visible_count.div_ceil(2).max(1);
        let left_trigger = (visible_count / 2 + 1).min(visible_count);
        let position = next as i64 - first_visible as i64 + 1;
        let out_of_bounds = position < 1 || position > visible_count as i64;
        let (left, right) = g.rect(next, self.drawn).unwrap_or((view_left, view_left));
        let clipped_left = left + SLIDE_MEASUREMENT_EPSILON_PX < view_left;
        let clipped_right = right - SLIDE_MEASUREMENT_EPSILON_PX > view_right;
        // the first slide that puts `next` in the middle
        let selected_position = visible_count / 2 + 1;
        let max_start = slide_count.saturating_sub(visible_count);
        let target_start =
            (next as i64 - (selected_position as i64 - 1)).clamp(0, max_start as i64) as usize;
        let within_initial = first_visible == 0 && next <= right_trigger;

        if restore {
            // the focus came back: jump to it
            if next <= right_trigger {
                if first_visible != 0 {
                    self.scroll_to_index(g, 0, true);
                }
            } else if first_visible != target_start {
                self.scroll_to_index(g, target_start, true);
            }
            self.nudge = Some(next);
            return;
        }
        let Some(previous) = previous.filter(|p| *p != next) else {
            return;
        };
        if within_initial {
            if clipped_left || clipped_right {
                self.nudge_clipped(g, next);
            }
            return;
        }
        if out_of_bounds {
            // out of view: jump to it
            if first_visible != target_start {
                self.scroll_to_index(g, target_start, true);
                self.nudge = Some(next);
            } else {
                self.nudge_clipped(g, next);
            }
            return;
        }
        let moving_right = next > previous;
        let should_scroll = if moving_right {
            position > right_trigger as i64
        } else {
            position < left_trigger as i64
        };
        if should_scroll {
            // past the trigger: one snap that way
            if self.can_scroll(g, moving_right) {
                self.scroll_step(g, moving_right);
                self.nudge = Some(next);
            }
            return;
        }
        if visible.contains(&next) && (clipped_left || clipped_right) {
            self.nudge_clipped(g, next);
        }
    }

    /// The animation's frame: fixed updates, then the interpolated location.
    fn frame(&mut self, now: Instant) -> f32 {
        if !self.running {
            self.drawn = self.location;
            return self.drawn;
        }
        let last = self.stepped.unwrap_or(now);
        self.stepped = Some(now);
        self.accumulated += now.saturating_duration_since(last).as_secs_f32() * 1000.;
        while self.accumulated >= STEP_MS && self.running {
            // the scroll body's step
            self.previous = self.location;
            self.velocity += (self.target - self.location) / self.duration.max(1.);
            self.velocity *= FRICTION;
            self.location += self.velocity;
            self.accumulated -= STEP_MS;
            if (self.target - self.location).abs() < 0.001 {
                self.running = false;
            }
        }
        let alpha = (self.accumulated / STEP_MS).clamp(0., 1.);
        self.drawn = if self.running {
            self.location * alpha + self.previous * (1. - alpha)
        } else {
            self.location
        };
        self.drawn
    }
}

/// The carousel's frame: the focus moves it, the body steps; the
/// translate to draw, and whether it is still moving.
pub fn frame(focus_ids: &[String], loading: bool, now: Instant) -> (f32, bool) {
    EMBLA.with(|e| {
        let mut e = e.borrow_mut();
        // a new set of sources (or the load ending): the carousel starts
        // over, the alignment state cleared
        let key = format!("{loading}|{}", focus_ids.join("|"));
        if e.key.as_deref() != Some(key.as_str()) {
            let fresh = Embla {
                duration: DURATION,
                key: Some(key),
                last_focus: e.last_focus.clone(),
                ..Default::default()
            };
            *e = fresh;
        }
        let focus = crate::big_picture::nav::current_focus_id();
        if loading {
            e.last_focus = focus;
            return (0., false);
        }
        let geometry = Geometry::measure(focus_ids.len());
        if let Some(g) = &geometry {
            // the work last frame left for this one
            if let Some(index) = e.nudge.take() {
                e.nudge_clipped(g, index);
            }
            if let Some((index, id)) = e.restore.take()
                && focus.as_deref() == Some(id.as_str())
            {
                e.sync(g, None, index, true);
                e.prev_focused = Some(index);
                e.last_aligned = Some(id);
            }
            let focused = focus
                .as_deref()
                .and_then(|f| focus_ids.iter().position(|id| id == f));
            if let Some(index) = focused {
                let id = focus_ids[index].clone();
                if e.last_focus.as_deref() != Some(id.as_str()) {
                    // the focus moved to a slide
                    let previous = e.prev_focused;
                    e.sync(g, previous, index, false);
                    e.prev_focused = Some(index);
                    e.last_aligned = Some(id);
                } else if e.last_aligned.as_deref() != Some(id.as_str()) {
                    // the focus came back: its alignment, a frame later
                    e.restore = Some((index, id));
                }
            }
        }
        e.last_focus = focus;
        let drawn = e.frame(now);
        let moving = e.running || e.nudge.is_some() || e.restore.is_some();
        (drawn, moving)
    })
}
