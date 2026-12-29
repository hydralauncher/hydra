//! A titled row of store game cards in a snapping carousel (snaps aligned
//! to the start and trimmed to the scrollable range, duration 14), with
//! Previous / Next header buttons, the threshold focus scroll, the
//! remembered-focus alignment, the left-exit lock and the edge fade.
//!
//! The scroll is a fixed-step integration at 60 Hz (velocity +=
//! displacement / 14, velocity *= 0.68), rendered with the interpolation
//! between the last two steps, translated to 2 decimals ([`Embla`]). The
//! edge fade's side changes 120ms after the scroll state (a cut of the
//! 180ms ease opacity transition), and the fade comes back on the frame
//! after.
//!
//! The mouse drag follows the pointer at duration 0.75 / friction 0.3 while
//! held and is pulled back past the edges; on release, the force over the
//! last 170 ms, boosted 300x, picks the snap (the next-snap threshold, the
//! settle at `25 - 10 * force_factor`), and the click that ends a drag
//! doesn't activate the card. The `"library"` card mode is
//! [`CarouselOptions::card`] (the caller builds the library card; the
//! profile page's row).
//!
//! The opener keeps a [`FocusCarouselState`] per carousel and an [`Access`]
//! that finds it from the root (the header buttons change it).

use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, App, ElementTransform, FontWeight, ImageSource, InteractiveElement, IntoElement,
    MouseButton, ObjectFit, ParentElement, SharedString, StatefulInteractiveElement, Styled,
    StyledImage, Window, div, img, prelude::*, px,
};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};

use super::horizontal_store_game_card::HorizontalStoreGameCard;
use super::vertical_game_card::{Cover, cover_art_at};
use super::vertical_store_game_card::VerticalStoreGameCard;
use super::{css, icon};
use crate::big_picture::app::BigPicture;
use crate::big_picture::nav::{self, Handler, ItemActions, elements::FocusItem, elements::Group};
use crate::big_picture::pages::library::art::{self, Made, Premul};
use crate::big_picture::theme;

/// How long after the scroll state the edge fade's side changes.
const FADE_TRANSITION_MS: u128 = 120;
/// The edge fade's opacity transition (ease).
const FADE_MS: f32 = 180.;
const PARTIAL_VISIBLE_SLIDE_RATIO: f32 = 0.5;
const SLIDE_MEASUREMENT_EPSILON_PX: f32 = 1.;
const LEFT_INPUT_HELD_THRESHOLD: f64 = -0.5;
/// The focus ring's width plus its offset.
pub const RING_SPACE: f32 = 5.;
/// The gap between slides (4 spacing units).
const SLIDE_GAP: f32 = 16.;
/// The scroll's duration and friction.
const DURATION: f32 = 14.;
const FRICTION: f32 = 0.68;
const FIXED_STEP_MS: f32 = 1000. / 60.;

/// Finds the opener's state from the root.
pub type Access = fn(&mut BigPicture) -> &mut FocusCarouselState;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardVariant {
    Vertical,
    Horizontal,
}

impl CardVariant {
    /// The card's width (the slide's basis).
    pub fn card_width(self) -> f32 {
        match self {
            CardVariant::Vertical => 350.,
            CardVariant::Horizontal => 500.,
        }
    }
}

/// One game of the row.
pub struct CarouselItem {
    pub item_id: String,
    pub title: SharedString,
    /// The game's cover (vertical) or landscape picture (horizontal).
    pub image_url: Option<String>,
    pub download_source_count: usize,
    /// The caller's navigation overrides for this card.
    pub overrides: FocusOverrides,
    /// Runs when the card is activated.
    pub on_activate: Handler,
    /// Opens the card's context menu at a point.
    pub on_context_menu: Option<Rc<dyn Fn((f32, f32), &mut Window, &mut App)>>,
}

pub enum CarouselItems {
    Few(Vec<CarouselItem>),
    Many(Box<ManyItems>),
}

pub struct ManyItems {
    pub ids: Rc<Vec<String>>,
    pub overrides: FocusOverrides,
    pub item: Rc<dyn Fn(usize) -> CarouselItem>,
    pub card_height: f32,
}

impl CarouselItems {
    fn ids(&self) -> Rc<Vec<String>> {
        match self {
            CarouselItems::Few(items) => {
                Rc::new(items.iter().map(|item| item.item_id.clone()).collect())
            }
            CarouselItems::Many(many) => many.ids.clone(),
        }
    }
}

struct ManyDeclared {
    ids: Rc<Vec<String>>,
    overrides: FocusOverrides,
    block: Rc<nav::Block>,
}

pub struct FocusCarousel {
    pub title: Option<SharedString>,
    pub region_id: String,
    pub variant: CardVariant,
    /// The card's width (`flex-basis` less the ring space).
    pub card_width: f32,
    /// The viewport's width (the section's content box).
    pub width: f32,
    pub show_right_fade: bool,
    pub items: CarouselItems,
    pub access: Access,
}

/// The `"library"` card mode and a page's own look of the row (the
/// profile's library row).
#[derive(Default)]
pub struct CarouselOptions {
    /// A line drawn in place of the Previous / Next buttons.
    pub header_meta: Option<SharedString>,
    /// The library card mode: each slide's card from the item's index,
    /// `lit` (focused) and `focus_visible`.
    pub card: Option<Rc<dyn Fn(usize, bool, bool, &mut Window) -> AnyElement>>,
    /// The wrapper clips and the edge fade is a 240px mask on the viewport
    /// (the last 240px fade out), not a gradient laid over it.
    pub mask_fade: bool,
    /// The focus item's exact size when it is fractional
    /// (`FocusItem::exact_size`; the profile's 350x603.39 cards, whose slide
    /// has a 1px line box under the item).
    pub item_size: Option<(f32, f32)>,
}

/// A drag that moves further than this swallows the click that ends it.
const DRAG_THRESHOLD: f32 = 10.;
/// So does one that moves further than this, more along x than y.
const CLICK_DRAG_THRESHOLD_PX: f32 = 8.;
/// The window the release force is measured over.
const LOG_INTERVAL_MS: f32 = 170.;
/// The release force's boost for a mouse.
const SNAP_FORCE_BOOST_MOUSE: f32 = 300.;
/// The release force's boost for a finger.
const SNAP_FORCE_BOOST_TOUCH: f32 = 400.;
const BASE_SPEED: f32 = 25.;

/// A held left button on the viewport, from the press to the release.
struct Drag {
    /// The pointer at the press.
    start: (f32, f32),
    /// The force window's first and last pointer events (x, time).
    tracker_start: (f32, Instant),
    tracker_last: (f32, Instant),
    /// A finger, not the mouse.
    touch: bool,
    /// A touch drag took the horizontal axis.
    prevent_scroll: bool,
}

/// The carousel engine for one row: the contained snaps, the index, the
/// scroll body, the bounds' pull-back and the drag.
struct Embla {
    /// `(count, step, slide, view)` the snaps were measured for.
    measured: Option<(usize, f32, f32, f32)>,
    snaps: Vec<f32>,
    /// The container's width.
    view: f32,
    index: usize,
    location: f32,
    previous: f32,
    /// The rendered (interpolated) location.
    offset: f32,
    target: f32,
    velocity: f32,
    /// The scroll body's current duration and friction.
    duration: f32,
    friction: f32,
    animating: bool,
    last_frame: Option<Instant>,
    accumulated: f32,
    /// The drag while the button is held.
    drag: Option<Drag>,
    /// The click that ends a drag doesn't activate the card. Reset by the
    /// next press.
    suppress_click: Rc<std::cell::Cell<bool>>,
    /// `drag.is_some()`, for the window's listeners (a press and a release
    /// can come before the next frame).
    held: Rc<std::cell::Cell<bool>>,
}

impl Default for Embla {
    fn default() -> Self {
        Self {
            measured: None,
            snaps: Vec::new(),
            view: 0.,
            index: 0,
            location: 0.,
            previous: 0.,
            offset: 0.,
            target: 0.,
            velocity: 0.,
            duration: DURATION,
            friction: FRICTION,
            animating: false,
            last_frame: None,
            accumulated: 0.,
            drag: None,
            suppress_click: Rc::default(),
            held: Rc::default(),
        }
    }
}

impl Embla {
    /// The snaps for `count` slides, contained in the scrollable range
    /// (duplicates at the edges trimmed).
    fn measure(&mut self, count: usize, slide: f32, step: f32, view: f32) {
        let key = (count, step, slide, view);
        if self.measured == Some(key) {
            return;
        }
        self.measured = Some(key);
        self.view = view;
        let content = if count == 0 {
            0.
        } else {
            (count - 1) as f32 * step + slide
        };
        let (min, max) = (-(content - view), 0f32);
        let snaps: Vec<f32> = if content <= view + 2. {
            vec![max]
        } else {
            let bounded: Vec<f32> = (0..count)
                .map(|i| {
                    let aligned = -(i as f32 * step);
                    let snap = aligned.clamp(min, max);
                    let value = if i == 0 {
                        max
                    } else if i + 1 == count {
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
            let end = bounded[bounded.len() - 1];
            let from = bounded.iter().rposition(|s| *s == start).unwrap_or(0);
            let to = bounded.iter().position(|s| *s == end).unwrap_or(0) + 1;
            bounded[from..to].to_vec()
        };
        self.snaps = snaps;
        self.index = self.index.min(self.snaps.len().saturating_sub(1));
        let target = self.snaps.get(self.index).copied().unwrap_or(0.);
        self.target = target;
        self.location = target;
        self.previous = target;
        self.offset = target;
        self.velocity = 0.;
        self.duration = DURATION;
        self.friction = FRICTION;
        self.stop();
    }

    fn last_index(&self) -> usize {
        self.snaps.len().saturating_sub(1)
    }

    fn can_scroll_prev(&self) -> bool {
        self.index > 0
    }

    fn can_scroll_next(&self) -> bool {
        self.index < self.last_index()
    }

    /// `(min, max)`: the last and the first snap.
    fn limit(&self) -> (f32, f32) {
        let max = self.snaps.first().copied().unwrap_or(0.);
        let min = self.snaps.last().copied().unwrap_or(0.);
        (min, max)
    }

    fn reached_any(&self, n: f32) -> bool {
        let (min, max) = self.limit();
        n < min || n > max
    }

    /// Starts the animation loop.
    fn start(&mut self) {
        if !self.animating {
            self.animating = true;
            self.last_frame = None;
            self.accumulated = 0.;
        }
    }

    /// Stops the animation loop.
    fn stop(&mut self) {
        self.animating = false;
        self.last_frame = None;
        self.accumulated = 0.;
    }

    /// Scrolls to the snap at `index`: the base friction, the duration (0
    /// for a jump), then [`Self::scroll_to_target`].
    fn scroll_to(&mut self, index: usize, jump: bool) {
        self.friction = FRICTION;
        self.duration = if jump { 0. } else { DURATION };
        let index = index.min(self.last_index());
        let distance = self.snaps.get(index).copied().unwrap_or(0.) - self.target;
        self.scroll_to_target(index, distance);
    }

    /// Moves the target by `distance` and animates there (at once with no
    /// duration).
    fn scroll_to_target(&mut self, index: usize, distance: f32) {
        self.target += distance;
        if distance != 0. {
            if self.duration != 0. {
                self.start();
            } else {
                // a step, the final location, a step
                self.update();
                self.render(1.);
                self.update();
            }
        }
        self.index = index;
    }

    /// The nearest snap to `target` (bounded) and the bounded target.
    fn find_target_snap(&self, target: f32) -> (usize, f32) {
        let (min, max) = self.limit();
        let distance = target.clamp(min, max);
        let index = self
            .snaps
            .iter()
            .enumerate()
            // a stable sort by |diff|: the first of equal ones
            .fold(None::<(usize, f32)>, |best, (i, snap)| {
                let diff = (snap - distance).abs();
                match best {
                    Some((_, d)) if d <= diff => best,
                    _ => Some((i, diff)),
                }
            })
            .map_or(0, |(i, _)| i);
        (index, distance)
    }

    /// The snap a scroll by `distance` lands on: `(index, distance)`, the
    /// distance moved to that snap when `snap` is set.
    fn by_distance(&self, distance: f32, snap: bool) -> (usize, f32) {
        let target = self.target + distance;
        let (index, bounded) = self.find_target_snap(target);
        if !snap || self.reached_any(target) {
            return (index, distance);
        }
        let diff_to_snap = self.snaps.get(index).copied().unwrap_or(0.) - bounded;
        (index, distance + diff_to_snap)
    }

    /// Both the target and the rendered location are past an edge.
    fn should_constrain(&self) -> bool {
        self.reached_any(self.target) && self.reached_any(self.offset)
    }

    /// Past an edge, the target is pulled back, harder the further it is;
    /// released near the edge, it snaps to it with duration 25.
    fn constrain(&mut self) {
        if !self.should_constrain() {
            return;
        }
        let (min, max) = self.limit();
        let edge = if self.offset < min { min } else { max };
        let diff_to_edge = (edge - self.offset).abs();
        let diff_to_target = self.target - self.offset;
        let friction = (diff_to_edge / (self.view * 0.5)).clamp(0.1, 0.99);
        self.target -= diff_to_target * friction;
        if self.drag.is_none() && diff_to_target.abs() < self.view * 0.1 {
            self.target = self.target.clamp(min, max);
            self.duration = 25.;
            self.friction = FRICTION;
        }
    }

    /// One step of the scroll body.
    fn seek(&mut self) {
        if self.duration == 0. {
            self.velocity = 0.;
            self.previous = self.target;
            self.location = self.target;
        } else {
            self.previous = self.location;
            self.velocity += (self.target - self.location) / self.duration;
            self.velocity *= self.friction;
            self.location += self.velocity;
        }
    }

    /// One fixed step: the bounds, then the scroll body.
    fn update(&mut self) {
        self.constrain();
        self.seek();
    }

    /// Stops once settled inside the bounds and not held, then the location
    /// interpolated by `alpha`.
    fn render(&mut self, alpha: f32) {
        let settled = (self.target - self.offset).abs() < 0.001;
        let within = !self.should_constrain();
        if settled && within && self.drag.is_none() {
            self.stop();
        }
        self.offset = self.location * alpha + self.previous * (1. - alpha);
    }

    /// One animation frame: the fixed steps since the last one, then the
    /// interpolated location.
    fn frame(&mut self, now: Instant) {
        if !self.animating {
            return;
        }
        let last = match self.last_frame {
            Some(last) => last,
            None => {
                self.update();
                self.update();
                now
            }
        };
        self.accumulated += now.duration_since(last).as_secs_f32() * 1000.;
        self.last_frame = Some(now);
        while self.accumulated >= FIXED_STEP_MS {
            self.update();
            self.accumulated -= FIXED_STEP_MS;
        }
        let alpha = self.accumulated / FIXED_STEP_MS;
        self.render(alpha);
    }

    /// A left button press (mouse).
    fn drag_down(&mut self, x: f32, y: f32, now: Instant) {
        self.pointer_down(x, y, now, false);
    }

    /// A touch start (one finger).
    #[allow(dead_code)] // no touch input reaches GPUI on Windows yet
    fn touch_down(&mut self, x: f32, y: f32, now: Instant) {
        self.pointer_down(x, y, now, true);
    }

    /// A touch move: two fingers, or a first move the page may not be
    /// denied (`!cancelable`) or that goes more along the cross axis than
    /// the scroll axis, end the drag and leave the gesture to the page;
    /// false then. Otherwise the drag moves.
    #[allow(dead_code)] // no touch input reaches GPUI on Windows yet
    fn touch_move(
        &mut self,
        x: f32,
        y: f32,
        touches: usize,
        cancelable: bool,
        now: Instant,
    ) -> bool {
        let Some(drag) = self.drag.as_mut() else {
            return false;
        };
        if touches >= 2 {
            self.drag_up(now);
            return false;
        }
        if !drag.prevent_scroll {
            let along = (x - drag.start.0).abs() > (y - drag.start.1).abs();
            if !cancelable || !along {
                self.drag_up(now);
                return false;
            }
            drag.prevent_scroll = true;
        }
        self.drag_move(x, y, now);
        true
    }

    fn pointer_down(&mut self, x: f32, y: f32, now: Instant, touch: bool) {
        self.suppress_click.set(false);
        self.held.set(true);
        self.friction = 0.;
        self.duration = 0.;
        self.target = self.location;
        self.drag = Some(Drag {
            start: (x, y),
            tracker_start: (x, now),
            tracker_last: (x, now),
            touch,
            prevent_scroll: false,
        });
    }

    /// A pointer move while held.
    fn drag_move(&mut self, x: f32, y: f32, now: Instant) {
        let Some(drag) = self.drag.as_mut() else {
            return;
        };
        let (dx, dy) = (x - drag.start.0, y - drag.start.1);
        // the force window
        let diff = x - drag.tracker_last.0;
        let expired =
            now.duration_since(drag.tracker_start.1).as_secs_f32() * 1000. > LOG_INTERVAL_MS;
        drag.tracker_last = (x, now);
        if expired {
            drag.tracker_start = (x, now);
        }
        if dx.abs() > DRAG_THRESHOLD || (dx.abs() > CLICK_DRAG_THRESHOLD_PX && dx.abs() > dy.abs())
        {
            self.suppress_click.set(true);
        }
        self.friction = 0.3;
        self.duration = 0.75;
        self.start();
        self.target += diff;
    }

    /// The release: its force picks the snap.
    fn drag_up(&mut self, now: Instant) {
        self.held.set(false);
        let Some(drag) = self.drag.take() else {
            return;
        };
        // the force over the window
        let raw_force = {
            let diff_drag = drag.tracker_last.0 - drag.tracker_start.0;
            let diff_time = now.duration_since(drag.tracker_start.1).as_secs_f32() * 1000.;
            let expired =
                now.duration_since(drag.tracker_last.1).as_secs_f32() * 1000. > LOG_INTERVAL_MS;
            let force = diff_drag / diff_time;
            if diff_time != 0. && !expired && force.abs() > 0.1 {
                force
            } else {
                0.
            }
        } * if drag.touch {
            SNAP_FORCE_BOOST_TOUCH
        } else {
            SNAP_FORCE_BOOST_MOUSE
        };
        // the force allowed: to the nearest snap, or the next one past the
        // threshold
        let force = {
            let base = self.by_distance(raw_force, true).1;
            let threshold = (self.view * 0.2).clamp(50., 225.);
            if raw_force.abs() < threshold {
                base
            } else {
                let step = -(raw_force.signum() as isize);
                let next =
                    (self.index as isize + step).clamp(0, self.last_index() as isize) as usize;
                self.snaps.get(next).copied().unwrap_or(0.) - self.target
            }
        };
        let force_factor = factor_abs(raw_force, force);
        self.duration = BASE_SPEED - 10. * force_factor;
        self.friction = FRICTION + force_factor / 50.;
        let (index, distance) = self.by_distance(force, true);
        self.scroll_to_target(index, distance);
    }
}

/// How much of `b` is left past `a`, relative to `b` (0 when it doesn't
/// reach past it).
fn factor_abs(b: f32, a: f32) -> f32 {
    if b == 0. || a == 0. || b.abs() <= a.abs() {
        return 0.;
    }
    ((b.abs() - a.abs()) / b).abs()
}

/// The edge fade: the side drawn and whether it is shown.
#[derive(Default)]
struct FadePresence {
    /// The side the scroll state asks for.
    wanted: Option<Option<Side>>,
    rendered: Option<Side>,
    visible: bool,
    /// The pending timer: when it fires and what it does.
    timer: Option<(Instant, Timer)>,
    /// The fade shows on the next frame.
    show_next_frame: bool,
    opacity: Option<crate::big_picture::motion::Tween>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Timer {
    Hide,
    Show(Side),
}

impl FadePresence {
    /// Runs when the wanted or the rendered side changed.
    fn effect(&mut self, side: Option<Side>, now: Instant) {
        // the pending timer goes
        self.timer = None;
        self.show_next_frame = false;
        match side {
            None => {
                self.visible = false;
                if self.rendered.is_some() {
                    self.timer = Some((now, Timer::Hide));
                }
            }
            Some(side) => {
                let was_rendered = self.rendered;
                if was_rendered.is_none() {
                    // the side is drawn at once
                    self.rendered = Some(side);
                }
                // hidden until the timer shows it
                self.visible = false;
                self.timer = Some((now, Timer::Show(side)));
                if was_rendered.is_none() {
                    // the rendered side changed: run again
                    self.effect(Some(side), now);
                }
            }
        }
    }

    /// Advance the timers; returns the fade's opacity.
    fn step(&mut self, side: Option<Side>, now: Instant, window: &mut Window) -> f32 {
        if self.wanted != Some(side) {
            self.wanted = Some(side);
            self.effect(side, now);
        }
        if self.show_next_frame {
            self.show_next_frame = false;
            self.visible = true;
        }
        if let Some((at, timer)) = self.timer
            && now.duration_since(at).as_millis() >= FADE_TRANSITION_MS
        {
            self.timer = None;
            match timer {
                Timer::Hide => {
                    self.rendered = None;
                }
                Timer::Show(side) => {
                    let changed = self.rendered != Some(side);
                    self.rendered = Some(side);
                    if changed {
                        self.effect(Some(side), now);
                    } else {
                        self.show_next_frame = true;
                    }
                }
            }
        }
        if self.timer.is_some() || self.show_next_frame {
            window.request_animation_frame();
        }
        let opacity = self.opacity.get_or_insert_with(|| {
            crate::big_picture::motion::Tween::new(0., FADE_MS, crate::theme::ease)
        });
        let target = if self.visible { 1. } else { 0. };
        if self.rendered.is_none() {
            opacity.jump(0.);
        } else {
            opacity.set(target, now);
        }
        if opacity.running(now) {
            window.request_animation_frame();
        }
        opacity.value(now)
    }
}

/// What the page keeps for one carousel.
#[derive(Default)]
pub struct FocusCarouselState {
    embla: Embla,
    /// The slide focused last, for the threshold focus scroll.
    last_focused_index: Option<usize>,
    /// The focused slide's index last frame.
    focused_seen: Option<usize>,
    /// The remembered focus last brought into view.
    last_aligned_focus: Option<String>,
    remembered_seen: Option<String>,
    /// Left stays blocked on the first card while left is held.
    left_locked: bool,
    fade: FadePresence,
    declared: Option<ManyDeclared>,
    track: Rc<std::cell::Cell<gpui::Point<gpui::Pixels>>>,
    /// Card hover / lit fades are the cards' own transitions.
    _private: (),
}

impl FocusCarouselState {
    fn declare(&mut self, region_id: &str, many: &ManyItems) -> Rc<nav::Block> {
        if let Some(declared) = &self.declared
            && Rc::ptr_eq(&declared.ids, &many.ids)
            && declared.overrides == many.overrides
        {
            return declared.block.clone();
        }
        let block = nav::elements::block(region_id, || {
            for (index, id) in many.ids.iter().enumerate() {
                FocusItem::new(id.clone())
                    .navigation_overrides(slide_overrides(&many.ids, index, &many.overrides, false))
                    .mount();
            }
        });
        self.declared = Some(ManyDeclared {
            ids: many.ids.clone(),
            overrides: many.overrides.clone(),
            block: block.clone(),
        });
        block
    }

    /// One snap back or forward (the header buttons).
    pub fn step(&mut self, delta: isize) {
        let index = (self.embla.index as isize + delta).max(0) as usize;
        if index != self.embla.index && index <= self.embla.last_index() {
            self.embla.scroll_to(index, false);
        }
    }
}

/// The viewport metrics of the rendered row.
struct Metrics {
    first_visible: usize,
    visible_count: usize,
}

fn visible_capacity(view: f32, slide: f32, step: f32) -> usize {
    if view <= 0. || slide <= 0. || step <= 0. {
        return 0;
    }
    let full = if view + SLIDE_MEASUREMENT_EPSILON_PX >= slide {
        ((view - slide + SLIDE_MEASUREMENT_EPSILON_PX) / step).floor() as usize + 1
    } else {
        0
    };
    let remaining = view - full as f32 * step;
    let half = remaining + SLIDE_MEASUREMENT_EPSILON_PX >= slide * PARTIAL_VISIBLE_SLIDE_RATIO;
    (full + usize::from(half)).max(1)
}

fn metrics(offset: f32, count: usize, slide: f32, step: f32, view: f32) -> Option<Metrics> {
    if count == 0 || slide <= 0. || step <= 0. {
        return None;
    }
    let first_visible = (0..count).find(|&i| {
        let left = offset + i as f32 * step;
        let visible = ((left + slide).min(view) - left.max(0.)).max(0.);
        visible + SLIDE_MEASUREMENT_EPSILON_PX >= slide * PARTIAL_VISIBLE_SLIDE_RATIO
    })?;
    let visible_count = visible_capacity(view, slide, step)
        .min(count - first_visible)
        .max(1);
    Some(Metrics {
        first_visible,
        visible_count,
    })
}

fn slide_overrides(
    ids: &[String],
    index: usize,
    own: &FocusOverrides,
    left_locked: bool,
) -> FocusOverrides {
    let mut overrides = FocusOverrides::new();
    if index > 0 {
        overrides.set(
            FocusDirection::Left,
            Some(FocusOverrideTarget::item(ids[index - 1].clone())),
        );
    }
    if index + 1 < ids.len() {
        overrides.set(
            FocusDirection::Right,
            Some(FocusOverrideTarget::item(ids[index + 1].clone())),
        );
    }
    for direction in [
        FocusDirection::Up,
        FocusDirection::Down,
        FocusDirection::Left,
        FocusDirection::Right,
    ] {
        if let Some(target) = own.get(direction) {
            overrides.set(direction, Some(target.clone()));
        }
    }
    if left_locked && index == 0 {
        overrides.set(FocusDirection::Left, Some(FocusOverrideTarget::Block));
    }
    overrides
}

fn built_slides(
    count: usize,
    offset: f32,
    slide: f32,
    step: f32,
    view: f32,
    focused: Option<usize>,
) -> Vec<usize> {
    (0..count)
        .filter(|index| {
            let left = offset + *index as f32 * step;
            let near = left + slide > -step && left < view + step;
            near || focused == Some(*index)
        })
        .collect()
}

impl FocusCarousel {
    /// The slide: the card plus the ring space.
    fn slide_width(&self) -> f32 {
        self.card_width + 2. * RING_SPACE
    }

    pub fn render(self, state: &mut FocusCarouselState, window: &mut Window) -> AnyElement {
        self.render_with(CarouselOptions::default(), state, window)
    }

    /// [`render`](Self::render) with the library card mode / a page's look.
    pub fn render_with(
        self,
        options: CarouselOptions,
        state: &mut FocusCarouselState,
        window: &mut Window,
    ) -> AnyElement {
        let ids = self.items.ids();
        if ids.is_empty() {
            return div().into_any_element();
        }
        let now = Instant::now();
        let count = ids.len();
        let slide = self.slide_width();
        let step = slide + SLIDE_GAP;
        let view = self.width;
        state.embla.measure(count, slide, step, view);

        let current = nav::current_focus_id();
        let focused_index = current
            .as_deref()
            .and_then(|id| ids.iter().position(|i| i == id));

        // a slide that gets the focus: the threshold focus scroll
        if focused_index != state.focused_seen {
            state.focused_seen = focused_index;
            if let Some(next) = focused_index {
                let previous = state.last_focused_index.replace(next);
                threshold_focus_scroll(state, previous, next, count, slide, step, view);
            }
        }

        // the remembered focus is brought into view when the focus is
        // elsewhere (when the current or the remembered focus changes)
        let remembered = nav::last_focused_in_region(&self.region_id);
        if remembered != state.remembered_seen {
            state.remembered_seen = remembered.clone();
            state.last_aligned_focus = None;
        }
        if focused_index.is_some() {
            state.last_aligned_focus = None;
        } else if let Some(target) = remembered.as_deref()
            && let Some(index) = ids.iter().position(|i| i == target)
            && state.last_aligned_focus.as_deref() != Some(target)
            && let Some(m) = metrics(state.embla.offset, count, slide, step, view)
        {
            let selected = m.visible_count / 2 + 1;
            let max_start = count.saturating_sub(m.visible_count);
            let start = index.saturating_sub(selected - 1).min(max_start);
            state.last_aligned_focus = Some(target.to_string());
            if m.first_visible != start {
                state.embla.scroll_to(start, true);
            }
        }

        // the left-exit lock: holding left on the first card doesn't leave
        // the row
        let first_focused = ids
            .first()
            .is_some_and(|id| current.as_deref() == Some(id.as_str()));
        let left_held = nav::input::keyboard_left_held()
            || nav::input::is_button_pressed(nav::input::PadButton::DpadLeft)
            || nav::gamepad::left_stick_x() <= LEFT_INPUT_HELD_THRESHOLD;
        if !left_held {
            state.left_locked = false;
        } else if first_focused {
            state.left_locked = true;
        }

        state.embla.frame(now);
        if state.embla.animating {
            window.request_animation_frame();
        }
        let offset = (state.embla.offset * 100.).round() / 100.;
        if crate::big_picture::dev::trace_carousel()
            && (state.embla.animating || state.embla.drag.is_some())
        {
            eprintln!(
                "bp carousel {} t={:.1} x={offset:.2} target={:.2} index={}",
                self.region_id,
                crate::big_picture::dev::trace_ms(now),
                state.embla.target,
                state.embla.index
            );
        }
        let held = state.embla.held.clone();
        let suppress_click = state.embla.suppress_click.clone();
        let can_prev = state.embla.can_scroll_prev();
        let can_next = state.embla.can_scroll_next();
        let side = if !self.show_right_fade {
            None
        } else if can_next {
            Some(Side::Right)
        } else if can_prev {
            Some(Side::Left)
        } else {
            None
        };
        let fade_opacity = state.fade.step(side, now, window);
        let fade_side = state.fade.rendered;

        let scale = window.scale_factor();
        let variant = self.variant;
        let card_w = self.card_width;
        let left_locked = state.left_locked;
        let region_id = self.region_id.clone();
        let items = self.items;
        let custom_card = options.card.clone();
        let item_size = options.item_size;
        let slides = Group::horizontal(region_id.clone()).scope(|| {
            let mut build = |index: usize, item: CarouselItem| {
                let overrides = slide_overrides(&ids, index, &item.overrides, left_locked);
                let custom = custom_card.clone().map(|card| (index, card));
                let suppress = suppress_click.clone();
                render_slide(
                    item, variant, card_w, overrides, scale, custom, suppress, item_size, window,
                )
            };
            let slides: Vec<AnyElement> = match items {
                CarouselItems::Few(items) => items
                    .into_iter()
                    .enumerate()
                    .map(|(index, item)| build(index, item))
                    .collect(),
                CarouselItems::Many(many) => {
                    let block = state.declare(&region_id, &many);
                    let track = state.track.clone();
                    let size = item_size.unwrap_or((card_w, many.card_height));
                    nav::elements::declare_block(
                        &block,
                        Rc::new(move |index| {
                            let origin = track.get();
                            Some(gpui::Bounds::new(
                                gpui::point(
                                    origin.x + px(index as f32 * step + RING_SPACE),
                                    origin.y + px(RING_SPACE),
                                ),
                                gpui::size(px(size.0), px(size.1)),
                            ))
                        }),
                    );
                    let mut slides = Vec::new();
                    let mut next = 0;
                    for index in built_slides(count, offset, slide, step, view, focused_index) {
                        if index > next {
                            let width = (index - next) as f32 * step - SLIDE_GAP;
                            slides.push(div().flex_none().w(px(width)).into_any_element());
                        }
                        slides.push(build(index, (many.item)(index)));
                        next = index + 1;
                    }
                    slides
                }
            };
            let track = state.track.clone();
            div()
                .relative()
                .flex()
                .gap(px(SLIDE_GAP))
                .w(px(view))
                .when(offset != 0., |d| {
                    d.transform(ElementTransform::translate(px(offset), px(0.)))
                })
                .child(nav::elements::region_probe(&region_id))
                .child(
                    gpui::canvas(
                        move |bounds, _, _| track.set(bounds.origin),
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_0(),
                )
                .children(slides)
                .into_any_element()
        });

        let mask_side = fade_side.filter(|_| options.mask_fade);
        let fade = fade_side.filter(|_| !options.mask_fade).map(|side| {
            // width: clamp(120px, 18vw, 240px); 90deg on the right, 270deg
            // on the left
            let fade_w = (f32::from(window.viewport_size().width) * 0.18).clamp(120., 240.);
            let device_w = (fade_w * scale).round() as u32;
            let angle = match side {
                Side::Right => 90.,
                Side::Left => 270.,
            };
            let art = art::art(&format!("bp-carousel-fade:{device_w}:{angle}"), move |_| {
                Some(Made::from(art::linear_gradient_image(
                    device_w,
                    1,
                    angle,
                    &[
                        (Premul::rgba(8, 8, 8, 0.), 0.),
                        (Premul::rgba(8, 8, 8, 1.), 1.),
                    ],
                    &[None],
                )))
            });
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .w(px(fade_w))
                .map(|d| match side {
                    Side::Right => d.right_0(),
                    Side::Left => d.left_0(),
                })
                .opacity(fade_opacity)
                .children(art.image().map(|image| {
                    img(ImageSource::Render(image))
                        .size_full()
                        .object_fit(ObjectFit::Fill)
                }))
        });

        let access = self.access;
        let header_button = |name: &'static str, enabled: bool, delta: isize| {
            let pointer = nav::pointer_events();
            div()
                .id(SharedString::from(format!("{}-{name}", self.region_id)))
                .flex()
                .items_center()
                .justify_center()
                .size(px(44.))
                .rounded(px(theme::SPACING_UNIT))
                .text_color(theme::text())
                .bg(theme::secondary())
                .border_1()
                .border_color(theme::secondary_border())
                .when(!enabled, |d| d.opacity(0.5))
                .transitions(|t| {
                    t.bg(css(200, crate::theme::ease_in_out))
                        .opacity(css(200, crate::theme::ease_in_out))
                })
                .when(enabled && pointer, |d| {
                    d.cursor_pointer()
                        .hover(|s| s.bg(theme::secondary_hover()))
                        .on_click(move |_, window, cx| {
                            if let Some(root) = crate::big_picture::root() {
                                root.update(cx, |root, cx| {
                                    (access)(root).step(delta);
                                    cx.notify();
                                });
                            }
                            window.refresh();
                        })
                })
                .child(icon(name, 20., theme::text()))
        };

        div()
            .flex()
            .flex_col()
            .gap(px(theme::spacing(3.)))
            .when_some(self.title.clone(), |d, title| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(24.))
                                .font_weight(FontWeight::BOLD)
                                .line_height(px(26.4))
                                .text_color(theme::text())
                                .child(title),
                        )
                        .child(match options.header_meta.clone() {
                            // the header line (the profile's look)
                            Some(meta) => div()
                                .flex_none()
                                .text_color(theme::text_secondary())
                                .text_size(px(14.))
                                .line_height(theme::normal_line_height(14.))
                                .child(meta),
                            None => div()
                                .flex()
                                .items_center()
                                .gap(px(theme::spacing(3.)))
                                .child(header_button("caret-left", can_prev, -1))
                                .child(header_button("caret-right", can_next, 1)),
                        }),
                )
            })
            .child(
                // the viewport's wrapper, moved 4px left
                div()
                    .relative()
                    .ml(px(-theme::SPACING_UNIT))
                    .mr(px(theme::SPACING_UNIT))
                    .when(options.mask_fade, |d| d.overflow_hidden())
                    // the translated track is a layer of its own: the
                    // cards' text is drawn grayscale
                    .child(
                        div()
                            .id(SharedString::from(format!("{}-viewport", self.region_id)))
                            .w_full()
                            .overflow_hidden()
                            .grayscale_text()
                            // a press on the viewport starts a drag
                            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                                let (x, y) =
                                    (f32::from(event.position.x), f32::from(event.position.y));
                                if let Some(root) = crate::big_picture::root() {
                                    root.update(cx, |root, cx| {
                                        (access)(root).embla.drag_down(x, y, Instant::now());
                                        cx.notify();
                                    });
                                }
                                window.refresh();
                            })
                            .child(drag_listeners(access, held))
                            // the mask over the track's whole picture:
                            // stacked card layers (a classics case, a cover
                            // over its body) fade as one
                            .map(|d| match mask_side {
                                Some(Side::Right) => d
                                    .mask(gpui::EdgeMask::new().right(px(0.), px(240.)))
                                    .mask_group(),
                                Some(Side::Left) => d
                                    .mask(gpui::EdgeMask::new().left(px(0.), px(240.)))
                                    .mask_group(),
                                None => d,
                            })
                            .child(slides),
                    )
                    .children(fade),
            )
            .into_any_element()
    }
}

/// While the button is held: the pointer's moves and the release anywhere
/// in the window.
fn drag_listeners(access: Access, held: Rc<std::cell::Cell<bool>>) -> AnyElement {
    gpui::canvas(
        |_, _, _| (),
        move |_, _, window, _| {
            let moving = held.clone();
            window.on_mouse_event(move |event: &gpui::MouseMoveEvent, phase, window, cx| {
                if phase != gpui::DispatchPhase::Capture || !moving.get() {
                    return;
                }
                let (x, y) = (f32::from(event.position.x), f32::from(event.position.y));
                let held = event.pressed_button == Some(MouseButton::Left);
                if let Some(root) = crate::big_picture::root() {
                    root.update(cx, |root, cx| {
                        let embla = &mut (access)(root).embla;
                        if held {
                            embla.drag_move(x, y, Instant::now());
                        } else {
                            // the release happened where no event reached us
                            embla.drag_up(Instant::now());
                        }
                        cx.notify();
                    });
                }
                window.refresh();
            });
            window.on_mouse_event(move |event: &gpui::MouseUpEvent, phase, window, cx| {
                if phase != gpui::DispatchPhase::Capture
                    || event.button != MouseButton::Left
                    || !held.get()
                {
                    return;
                }
                if let Some(root) = crate::big_picture::root() {
                    root.update(cx, |root, cx| {
                        (access)(root).embla.drag_up(Instant::now());
                        cx.notify();
                    });
                }
                window.refresh();
            });
        },
    )
    .absolute()
    .size_0()
    .into_any_element()
}

/// The threshold focus scroll: a focus that moves past the middle of the
/// visible slides scrolls one snap; one outside them aligns the row to it.
fn threshold_focus_scroll(
    state: &mut FocusCarouselState,
    previous: Option<usize>,
    next: usize,
    count: usize,
    slide: f32,
    step: f32,
    view: f32,
) {
    let Some(previous) = previous.filter(|p| *p != next) else {
        return;
    };
    let Some(m) = metrics(state.embla.offset, count, slide, step, view) else {
        return;
    };
    let position = next as isize - m.first_visible as isize + 1;
    let moving_right = next > previous;
    let visible = m.visible_count as isize;
    let right_trigger = ((visible as f32 / 2.).ceil() as isize).max(1);
    let left_trigger = (visible / 2 + 1).min(visible);
    if position < 1 || position > visible {
        let selected = visible / 2 + 1;
        let max_start = (count as isize - visible).max(0);
        let start = (next as isize - (selected - 1)).clamp(0, max_start) as usize;
        if m.first_visible != start {
            state.embla.scroll_to(start, true);
        }
        return;
    }
    let scroll = if moving_right {
        position > right_trigger && state.embla.can_scroll_next()
    } else {
        position < left_trigger && state.embla.can_scroll_prev()
    };
    if scroll {
        state.step(if moving_right { 1 } else { -1 });
    }
}

/// A slide: its focus item and the store card.
#[allow(clippy::too_many_arguments)]
fn render_slide(
    item: CarouselItem,
    variant: CardVariant,
    card_w: f32,
    overrides: FocusOverrides,
    _scale: f32,
    custom: Option<(
        usize,
        Rc<dyn Fn(usize, bool, bool, &mut Window) -> AnyElement>,
    )>,
    suppress_click: Rc<std::cell::Cell<bool>>,
    item_size: Option<(f32, f32)>,
    window: &mut Window,
) -> AnyElement {
    let id = item.item_id.clone();
    let element_id = SharedString::from(id.clone());
    let card = match variant {
        // the library card mode: the caller's card
        _ if custom.is_some() => {
            let (index, card) = custom.expect("checked");
            card(
                index,
                nav::is_focused(&id),
                nav::is_focus_visible(&id),
                window,
            )
        }
        CardVariant::Vertical => {
            let (w, h) = VerticalStoreGameCard::cover_size(card_w);
            let cover = picture(
                item.image_url.as_deref(),
                w,
                h,
                cover_origin(&id, 1.),
                window,
            );
            VerticalStoreGameCard::new(format!("{id}-card"), card_w, item.title.clone())
                .cover(cover)
                .download_source_count(item.download_source_count)
                // lit while focused, in any input mode
                .lit(nav::is_focused(&id))
                .focus_visible(nav::is_focus_visible(&id))
                .render(window)
        }
        CardVariant::Horizontal => {
            let (w, h) = HorizontalStoreGameCard::cover_size(card_w, true);
            let cover = picture(
                item.image_url.as_deref(),
                w,
                h,
                cover_origin(&id, 0.),
                window,
            );
            HorizontalStoreGameCard::new(format!("{id}-card"), card_w, item.title.clone())
                .cover(cover)
                .download_source_count(item.download_source_count)
                // lit while focused in gamepad mode
                .lit(nav::is_focus_visible(&id))
                .focus_visible(nav::is_focus_visible(&id))
                .render(window)
        }
    };
    let mut actions = ItemActions {
        primary: hydra_bp_nav::item_actions::FocusItemPrimaryAction::Handler(
            item.on_activate.clone(),
        ),
        ..Default::default()
    };
    if let Some(open) = item.on_context_menu.clone() {
        let target = id.clone();
        actions.press.y = Some(Handler::new(move |window, cx| {
            if let Some(bounds) = nav::item_bounds(&target) {
                let center = bounds.center();
                open((f32::from(center.x), f32::from(center.y)), window, cx);
            }
        }));
    }
    let on_context = item.on_context_menu.clone();
    // the click that ends a drag doesn't activate
    let activate = item.on_activate;
    let on_click = Handler::new(move |window, cx| {
        if suppress_click.replace(false) {
            return;
        }
        (activate.0)(window, cx);
    });
    let mut wrapper = FocusItem::new(id.clone());
    if let Some((w, h)) = item_size {
        wrapper = wrapper.exact_size(w, h);
    }
    let wrapper = wrapper
        .navigation_overrides(overrides)
        .actions(actions)
        .on_click(on_click)
        .wrap(
            div()
                .id(element_id)
                .relative()
                .when_some(on_context, |d, open| {
                    d.on_mouse_down(MouseButton::Right, move |event, window, cx| {
                        cx.stop_propagation();
                        open(
                            (f32::from(event.position.x), f32::from(event.position.y)),
                            window,
                            cx,
                        );
                    })
                })
                .child(card),
        );
    div()
        .flex_none()
        .w(px(card_w + 2. * RING_SPACE))
        .min_w_0()
        .p(px(RING_SPACE))
        .child(wrapper)
        .into_any_element()
}

/// A card's picture fitted to `w` x `h` CSS px.
/// The card's cover box origin from its focus item's last box (inset: the
/// card's border; the vertical card's cover sits inside its 1px border).
fn cover_origin(id: &str, inset: f32) -> Option<(f32, f32)> {
    nav::item_bounds(id).map(|b| (f32::from(b.origin.x) + inset, f32::from(b.origin.y) + inset))
}

fn picture(
    url: Option<&str>,
    w: f32,
    h: f32,
    origin: Option<(f32, f32)>,
    window: &mut Window,
) -> Cover {
    match url.filter(|u| !u.is_empty()) {
        None => Cover::Placeholder,
        Some(url) => match cover_art_at(url, w, h, window, origin) {
            art::Art::Ready { image, .. } => Cover::Image(image),
            art::Art::Loading => Cover::Loading,
            art::Art::Failed => Cover::Loading,
        },
    }
}

#[cfg(test)]
mod long_row_tests {
    use super::*;

    #[test]
    fn a_long_row_builds_only_the_slides_near_the_view() {
        assert_eq!(built_slides(1000, 0., 90., 100., 300., None), [0, 1, 2, 3]);
        let middle = built_slides(1000, -5000., 90., 100., 300., Some(7));
        assert_eq!(middle, [7, 49, 50, 51, 52, 53]);
    }

    #[test]
    fn a_locked_first_slide_keeps_the_focus() {
        let ids: Vec<String> = ["a", "b"].map(String::from).to_vec();
        let own = FocusOverrides::new();
        let locked = slide_overrides(&ids, 0, &own, true);
        assert_eq!(
            locked.get(FocusDirection::Left),
            Some(&FocusOverrideTarget::Block)
        );
        assert_eq!(
            slide_overrides(&ids, 1, &own, true).get(FocusDirection::Left),
            Some(&FocusOverrideTarget::item("a"))
        );
    }
}
