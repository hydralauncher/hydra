//! The trails board (the trail selector with its segmented rings and claim
//! badges, the board's header, the orbits, the level wheel and the level's
//! detail) with its animations: the intro (rings drawn inside out, locked
//! ones fading in, the current dot riding the tip of its arc), the level
//! celebration replayed from the per-user seen record (the arc filling,
//! the done ring with its two waves, the dot's pop, the core's bump, the
//! banner, confetti and the toast), the claim badge's ping, the claimable
//! dots' pulse and the wheel's transitions.

use std::collections::{HashMap, VecDeque};
use std::f32::consts::{FRAC_PI_2, PI};
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Bounds, BoxShadow, Context, FocusHandle, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, MotionDurationExt, MouseButton, MouseDownEvent, MouseMoveEvent,
    ParentElement, PathBuilder, PathStyle, Pixels, Rgba, ScrollWheelEvent, SharedString,
    StatefulInteractiveElement, StrokeOptions, Styled, Window, canvas, div, linear_color_stop,
    linear_gradient, millis, point, prelude::*, px, size, svg,
};
use hydra_core::gamification::{
    self as logic, QueuedCelebration, Trail, TrailLevel, TrailLevelState,
};
use lyon::tessellation::LineCap;

use super::ProfilePage;
use super::missions::{ts, ts_count, ts_with};
use crate::app;
use crate::assets::icon;
use crate::components::gamification::{
    done_icon, effects, pixel_art_exact, pixel_icon, reduced_motion, reward_chips,
};
use crate::components::toast;
use crate::theme::{self, Tween, hex, white};

const ORBIT_SIZE: f32 = 300.0;
const ORBIT_CENTER: f32 = ORBIT_SIZE / 2.0;
const FIRST_RADIUS: f32 = 34.0;
const LAST_RADIUS: f32 = 140.0;
const LOCKED_DOT_OFFSET: f32 = -0.7;
const SELECTOR_RING_RADIUS: f32 = 33.0;
const SELECTOR_SEGMENT_GAP: f32 = 6.0;
const FILL_PHASE_MS: u64 = 1100;
const DONE_PHASE_MS: u64 = 2600;
/// Rings draw themselves, inside out, when a trail is shown.
const INTRO_RING_MS: f32 = 600.0;
const INTRO_STAGGER_MS: f32 = 80.0;
/// With reduced motion the phases still run in order, just without the wait.
const REDUCED_MOTION_PHASE_MS: u64 = 50;
const SEEN_STORAGE_PREFIX: &str = "hydra:gamification:trails-seen:";

// the wheel (prototype v2)
const ITEM_SPACING: f32 = 46.0;
const CENTER_GAP: f32 = 22.0;
const SCALE_STEP: f32 = 0.16;
const MIN_SCALE: f32 = 0.55;
const BLUR_STEP: f32 = 1.4;
const MAX_BLUR: f32 = 4.0;
const OPACITY_STEP: f32 = 0.24;
const HIDDEN_DISTANCE: i64 = 3;
const STEP_PX: f32 = 40.0;
const WHEEL_STEP_COOLDOWN_MS: u128 = 300;
const WHEEL_HEIGHT: f32 = 300.0;

/// $dim
const DIM: u32 = 0x6b6c72;
/// the current level's violet
const VIOLET: u32 = 0x7a7cff;

fn current_color() -> Rgba {
    hex(logic::ramp_color(0.5))
}

fn line_strong() -> Rgba {
    white(0.24)
}

/// cubic-bezier(0.5, 0, 0.2, 1): the fill and the intro
fn draw_curve(t: f32) -> f32 {
    theme::cubic_bezier(0.5, 0.0, 0.2, 1.0, t)
}

/// cubic-bezier(0.2, 1.6, 0.4, 1): the pop and the bump (overshoots)
fn spring(t: f32) -> f32 {
    theme::cubic_bezier(0.2, 1.6, 0.4, 1.0, t)
}

/// cubic-bezier(0.2, 0.8, 0.3, 1): the waves
fn wave_curve(t: f32) -> f32 {
    theme::cubic_bezier(0.2, 0.8, 0.3, 1.0, t)
}

/// the wheel items' transform: cubic-bezier(0.22, 1, 0.36, 1)
fn wheel_curve(t: f32) -> f32 {
    theme::cubic_bezier(0.22, 1.0, 0.36, 1.0, t)
}

/// An animation's progress, 0..1, after `delay_ms` (fill-mode both).
fn progress(elapsed_ms: f32, delay_ms: f32, duration_ms: f32) -> f32 {
    ((elapsed_ms - delay_ms) / duration_ms).clamp(0.0, 1.0)
}

/// A looping animation's 0..1 phase.
fn looped(elapsed: Duration, period_ms: f32) -> f32 {
    (elapsed.as_secs_f32() * 1000.0 % period_ms) / period_ms
}

/// A keyframe pair `from -> 50% -> from` with `ease-in-out` per segment.
fn pulse(phase: f32) -> f32 {
    if phase < 0.5 {
        theme::ease_in_out(phase * 2.0)
    } else {
        1.0 - theme::ease_in_out((phase - 0.5) * 2.0)
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn lerp_color(a: Rgba, b: Rgba, t: f32) -> Rgba {
    theme::mix(a, b, t)
}

fn ring_radius(index: usize, total: usize) -> f32 {
    FIRST_RADIUS + index as f32 * (LAST_RADIUS - FIRST_RADIUS) / (total.max(2) - 1) as f32
}

fn point_on(radius: f32, angle: f32) -> (f32, f32) {
    (
        ORBIT_CENTER + radius * angle.cos(),
        ORBIT_CENTER + radius * angle.sin(),
    )
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Phase {
    Fill,
    Done,
}

struct Celebration {
    trail: String,
    level: i64,
    from_fraction: f64,
    phase: Phase,
    started: Instant,
}

/// One wheel item's transitioned style (keyed by level).
struct WheelItem {
    offset: Tween,
    scale: Tween,
    blur: Tween,
    opacity: Tween,
}

#[derive(Clone, Copy)]
struct Drag {
    y: f32,
    moved: bool,
    active: bool,
}

/// The trails board's state (a fresh one each time the tab opens).
pub(super) struct Board {
    selected_trail: Option<String>,
    selected_level: Option<i64>,
    celebration: Option<Celebration>,
    queue: VecDeque<QueuedCelebration>,
    /// the trail whose intro plays, and when it started
    intro: Option<(String, Instant)>,
    /// when the dots last changed racing (opacity 0.2s)
    racing_changed: Option<Instant>,
    wheel: HashMap<i64, WheelItem>,
    wheel_step_at: Option<Instant>,
    drag: Option<Drag>,
    focus: Option<FocusHandle>,
    orbits: super::BoundsCell,
    /// the looping animations' clock
    epoch: Instant,
}

impl Default for Board {
    fn default() -> Self {
        Board {
            selected_trail: None,
            selected_level: None,
            celebration: None,
            queue: VecDeque::new(),
            intro: None,
            racing_changed: None,
            wheel: HashMap::new(),
            wheel_step_at: None,
            drag: None,
            focus: None,
            orbits: Default::default(),
            epoch: Instant::now(),
        }
    }
}

/// `trail_amount_<key>`, plural by the amount.
fn trail_amount(trail: &str, amount: f64) -> SharedString {
    ts_count(
        &format!("trail_amount_{trail}"),
        amount,
        &[("amount", app::i18n().format_number(amount).into())],
    )
}

fn trail_name(trail: &str) -> SharedString {
    ts(&format!("trail_{trail}"))
}

impl ProfilePage {
    /// The trails arrived: replay every level reached since the last visit
    /// (the seen record per user), then pick the defaults.
    pub(super) fn trails_loaded(&mut self, cx: &mut Context<Self>) {
        let Some(trails) = self.missions_tab.trails.clone() else {
            return;
        };
        let user = app::user_details()
            .and_then(|u| u.get("id").and_then(|v| v.as_str()).map(str::to_string))
            .filter(|id| !id.is_empty());
        if let Some(user) = user
            && !trails.is_empty()
        {
            let key = format!("{SEEN_STORAGE_PREFIX}{user}");
            let seen = logic::mock_seen(&trails)
                .or_else(|| app::storage_get(&key).and_then(|raw| serde_json::from_str(&raw).ok()));
            app::storage_set(
                &key,
                &serde_json::to_string(&logic::seen_record(&trails)).unwrap_or_default(),
            );
            if let Some(seen) = seen {
                let queue = logic::celebrations_since(&seen, &trails);
                if std::env::var("HYDRA_GAMIFICATION_MOCK").as_deref() == Ok("celebrate") {
                    // the mock's replay waits 8s, time to scroll the board
                    // into view
                    cx.spawn(async move |page, cx| {
                        cx.background_executor().timer(Duration::from_secs(8)).await;
                        let _ = page.update(cx, |page, cx| {
                            page.missions_tab.board.queue.extend(queue);
                            page.play_next_celebration();
                            cx.notify();
                        });
                    })
                    .detach();
                } else {
                    self.missions_tab.board.queue.extend(queue);
                }
            }
        }
        let board = &mut self.missions_tab.board;
        if board.selected_trail.is_none() {
            board.selected_trail = logic::default_trail(&trails);
        }
        // the selected trail's data changed: its default level, unless a
        // celebration is choosing levels
        if board.celebration.is_none()
            && let Some(trail) = trails
                .iter()
                .find(|t| Some(&t.key) == board.selected_trail.as_ref())
        {
            board.selected_level = Some(logic::default_level(trail));
        }
        self.play_next_celebration();
        cx.notify();
    }

    /// Play queued celebrations one at a time.
    fn play_next_celebration(&mut self) {
        let board = &mut self.missions_tab.board;
        if board.celebration.is_some() {
            return;
        }
        let Some(next) = board.queue.pop_front() else {
            return;
        };
        let now = Instant::now();
        board.selected_trail = Some(next.trail.clone());
        board.selected_level = Some(next.level);
        // the level celebration animates the rings itself: no intro
        board.intro = Some((next.trail.clone(), now - Duration::from_secs(60)));
        board.racing_changed = Some(now);
        board.celebration = Some(Celebration {
            trail: next.trail,
            level: next.level,
            from_fraction: next.from_fraction,
            phase: Phase::Fill,
            started: now,
        });
    }

    /// The celebration's timers: fill, then done (confetti, toast), then
    /// the next one.
    fn advance_celebration(&mut self, now: Instant, cx: &mut Context<Self>) {
        let reduced = reduced_motion();
        let Some(celebration) = self.missions_tab.board.celebration.as_ref() else {
            return;
        };
        let elapsed = now.duration_since(celebration.started);
        let wait =
            |ms: u64| Duration::from_millis(if reduced { REDUCED_MOTION_PHASE_MS } else { ms });
        let trails = self.missions_tab.trails.clone().unwrap_or_default();
        match celebration.phase {
            Phase::Fill if elapsed >= wait(FILL_PHASE_MS) => {
                let (key, level) = (celebration.trail.clone(), celebration.level);
                let trail = trails.iter().find(|t| t.key == key);
                let board = &mut self.missions_tab.board;
                if let Some(c) = board.celebration.as_mut() {
                    c.phase = Phase::Done;
                    c.started = now;
                }
                board.racing_changed = Some(now);
                if trail.is_some_and(|t| t.levels.iter().any(|l| l.level == level + 1)) {
                    board.selected_level = Some(level + 1);
                }
                // confetti from the level's dot, at the top of its ring
                if let Some(orbits) = board.orbits.get() {
                    let total = trail.map_or(5, |t| t.levels.len());
                    let (x, y) =
                        point_on(ring_radius((level - 1).max(0) as usize, total), -FRAC_PI_2);
                    effects::launch_confetti(
                        Bounds::new(
                            point(orbits.origin.x + px(x - 9.0), orbits.origin.y + px(y - 9.0)),
                            size(px(18.), px(18.)),
                        ),
                        cx,
                    );
                }
                if let Some(trail) = trail {
                    let threshold = trail
                        .levels
                        .iter()
                        .find(|l| l.level == level)
                        .map_or(0.0, |l| l.threshold);
                    toast::show(
                        toast::Kind::Success,
                        ts_with(
                            "trail_level_reached_title",
                            &[(
                                "amount",
                                trail_amount(&trail.key, threshold).to_string().into(),
                            )],
                        ),
                        Some(ts("trail_level_reached_message")),
                        toast::DEFAULT_MS,
                        cx,
                    );
                }
            }
            Phase::Done if elapsed >= wait(DONE_PHASE_MS) => {
                let level = celebration.level;
                let board = &mut self.missions_tab.board;
                board.selected_level = Some(level);
                board.celebration = None;
                board.racing_changed = Some(now);
                self.play_next_celebration();
            }
            _ => {}
        }
    }

    // ---- actions ------------------------------------------------------------------

    fn select_trail(&mut self, key: String, cx: &mut Context<Self>) {
        let board = &mut self.missions_tab.board;
        if board.celebration.is_some() || board.selected_trail.as_deref() == Some(&key) {
            return;
        }
        if let Some(trail) = self
            .missions_tab
            .trails
            .as_ref()
            .and_then(|t| t.iter().find(|t| t.key == key))
        {
            board.selected_level = Some(logic::default_level(trail));
        }
        board.selected_trail = Some(key);
        cx.notify();
    }

    fn select_level(&mut self, level: i64, cx: &mut Context<Self>) {
        if self.missions_tab.board.selected_level != Some(level) {
            self.missions_tab.board.selected_level = Some(level);
            cx.notify();
        }
    }

    /// The wheel's selection: the levels top to bottom are last to first.
    fn wheel_step(&mut self, trail: &Trail, steps: i64, cx: &mut Context<Self>) {
        let levels: Vec<i64> = trail.levels.iter().rev().map(|l| l.level).collect();
        if levels.is_empty() {
            return;
        }
        let selected = self.missions_tab.board.selected_level;
        let index = levels
            .iter()
            .position(|l| Some(*l) == selected)
            .unwrap_or(0) as i64;
        let clamped = (index + steps).clamp(0, levels.len() as i64 - 1);
        if clamped != index {
            self.select_level(levels[clamped as usize], cx);
        }
    }

    /// POST /profile/trails/:trail/levels/:level/claim. An
    /// account write: tests only with HYDRA_GAMIFICATION_MOCK.
    fn claim_trail(
        &mut self,
        trail: String,
        level: i64,
        origin: Option<Bounds<Pixels>>,
        cx: &mut Context<Self>,
    ) {
        let id = format!("trail:{trail}:{level}");
        let path = format!("/profile/trails/{trail}/levels/{level}/claim");
        self.run_action(
            id,
            path,
            super::missions::Done::Trail { trail, level },
            origin,
            cx,
        );
    }

    // ---- rendering ------------------------------------------------------------------

    /// The board's state for a level: while a level fills, the trail shows
    /// as it was before it was reached.
    fn trail_state(&self, trail: &Trail, level: &TrailLevel) -> TrailLevelState {
        if let Some(c) = self.celebrating(trail)
            && c.phase == Phase::Fill
        {
            if level.level == c.level {
                return TrailLevelState::Current;
            }
            if level.level > c.level {
                return TrailLevelState::Locked;
            }
        }
        logic::real_state(trail, level)
    }

    fn trail_fraction(&self, trail: &Trail, level: &TrailLevel) -> f64 {
        if let Some(c) = self.celebrating(trail)
            && c.phase == Phase::Fill
            && level.level == c.level
        {
            return c.from_fraction;
        }
        logic::level_fraction(trail, level, trail.current)
    }

    fn celebrating(&self, trail: &Trail) -> Option<&Celebration> {
        self.missions_tab
            .board
            .celebration
            .as_ref()
            .filter(|c| c.trail == trail.key)
    }

    pub(super) fn render_trails(
        &mut self,
        main_w: f32,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let trails = self.missions_tab.trails.clone()?;
        self.advance_celebration(now, cx);
        let selected = trails
            .iter()
            .find(|t| Some(&t.key) == self.missions_tab.board.selected_trail.as_ref())?
            .clone();
        let reduced = reduced_motion();
        // a trail shown for the first time plays its intro
        let board = &mut self.missions_tab.board;
        if board.intro.as_ref().map(|(k, _)| k) != Some(&selected.key) {
            let start = if reduced {
                now - Duration::from_secs(60)
            } else {
                now
            };
            board.intro = Some((selected.key.clone(), start));
        }
        let wide = main_w >= 960.0;
        let levels_done: usize = trails.iter().map(logic::count_reached).sum();
        let level = selected
            .levels
            .iter()
            .find(|l| Some(l.level) == self.missions_tab.board.selected_level)
            .or(selected.levels.first())
            .cloned();
        let celebrating = self.missions_tab.board.celebration.is_some();
        let selector = self.trail_selector(&trails, &selected, wide, now, cx);
        let orbits = self.trail_orbits(&selected, level.as_ref(), now, cx);
        let wheel = self.trail_wheel(&selected, level.as_ref(), now, window, cx);
        let detail = level
            .as_ref()
            .map(|l| self.trail_detail(&selected, l, wide, cx));
        let header = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .size(px(40.))
                    .flex_none()
                    .rounded_full()
                    .bg(hex(0x1d1e22))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(pixel_icon(logic::trail_icon(&selected.key), 16., false)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(theme::MUTED))
                            .child(trail_name(&selected.key)),
                    )
                    .child(
                        div()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::SUBTLE))
                            .child(if selected.is_complete {
                                format!(
                                    "{} · {}",
                                    trail_amount(&selected.key, selected.current),
                                    ts("trail_complete")
                                )
                            } else {
                                trail_amount(&selected.key, selected.current).to_string()
                            }),
                    ),
            );
        // the orbits and the wheel side by side, wrapping under 552px
        let body = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(32.))
            .py(px(8.))
            .child(orbits)
            .child(wheel);
        let card = div()
            .relative()
            .rounded(px(8.))
            .border_1()
            .border_color(if selected.is_complete {
                white(0.16)
            } else {
                theme::border()
            })
            .bg(hex(theme::BACKGROUND))
            .pt(px(20.))
            .px(px(24.))
            .pb(px(24.))
            .child(dot_grid());
        let card = if wide {
            // header across, then the orbits and wheel beside the detail
            // (grid: minmax(0, 1fr) minmax(240px, 300px), column gap 24)
            card.flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(header)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(24.))
                        .child(div().flex_1().min_w_0().child(body))
                        .children(detail.map(|d| div().w(px(300.)).flex_none().child(d))),
                )
        } else {
            card.flex()
                .flex_col()
                .gap(px(8.))
                .child(header)
                .child(body)
                .children(detail.map(|d| div().mt(px(28.)).child(d)))
        };
        let wrap = if wide {
            div()
                .flex()
                .items_start()
                .gap(px(16.))
                .child(div().w(px(240.)).flex_none().child(selector))
                .child(card)
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(selector)
                .child(card)
        };
        // the looping pulses, the intro and the celebration keep drawing
        let looping = !reduced
            && trails
                .iter()
                .any(|t| t.levels.iter().any(|l| l.is_reached && !l.is_claimed));
        let intro_running = self
            .missions_tab
            .board
            .intro
            .as_ref()
            .is_some_and(|(_, start)| {
                now.duration_since(*start).as_secs_f32() * 1000.0
                    < INTRO_RING_MS + (selected.levels.len().max(1) - 1) as f32 * INTRO_STAGGER_MS
            });
        let wheel_moving = self
            .missions_tab
            .board
            .wheel
            .values()
            .any(|w| w.offset.running(now) || w.opacity.running(now));
        if looping || intro_running || celebrating || wheel_moving {
            window.request_animation_frame();
            crate::shell::animating();
        }
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(12.))
                        .child(
                            div()
                                .text_size(px(20.))
                                .line_height(px(28.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(hex(theme::MUTED))
                                .child(ts("trails_title")),
                        )
                        .child(
                            div()
                                .px(px(8.))
                                .rounded(px(4.))
                                .bg(white(0.08))
                                .text_size(px(theme::SMALL_SIZE))
                                .line_height(px(18.))
                                .text_color(hex(theme::MUTED))
                                .child(ts_count(
                                    "trail_levels_done",
                                    levels_done as f64,
                                    &[("count", (levels_done as i64).into())],
                                )),
                        ),
                )
                .child(wrap)
                .into_any_element(),
        )
    }

    /// The trail buttons (a wrapping row, a column on wide screens).
    fn trail_selector(
        &self,
        trails: &[Trail],
        selected: &Trail,
        wide: bool,
        now: Instant,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let disabled = self.missions_tab.board.celebration.is_some();
        let ping = looped(now.duration_since(self.missions_tab.board.epoch), 1600.0);
        let reduced = reduced_motion();
        let buttons = trails.iter().map(|trail| {
            let reached = logic::count_reached(trail);
            let claimable = trail.levels.iter().any(|l| l.is_reached && !l.is_claimed);
            let is_selected = trail.key == selected.key;
            let ring_size = if wide { 44.0 } else { 72.0 };
            let inner = if wide { 32.0 } else { 52.0 };
            let icon_block = div()
                .relative()
                .size(px(ring_size))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(selector_ring(trail, ring_size))
                .child(
                    div()
                        .absolute()
                        .left(px((ring_size - inner) / 2.0))
                        .top(px((ring_size - inner) / 2.0))
                        .size(px(inner))
                        .rounded_full()
                        .border_1()
                        .border_color(theme::border())
                        .bg(hex(if is_selected { 0x1d1e22 } else { 0x161618 }))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(pixel_icon(logic::trail_icon(&trail.key), 16., !is_selected)),
                );
            let badge = claimable.then(|| claim_badge(ping, reduced));
            let name = div()
                .text_size(px(theme::SMALL_SIZE))
                .line_height(px(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(hex(if is_selected {
                    theme::MUTED
                } else {
                    theme::SUBTLE
                }))
                .child(trail_name(&trail.key));
            let status = div()
                .text_size(px(theme::TINY_SIZE))
                .text_color(hex(if trail.is_complete {
                    theme::MUTED
                } else {
                    theme::SUBTLE
                }))
                .child(if trail.is_complete {
                    ts("trail_complete")
                } else {
                    ts_with("trail_level", &[("level", (reached as i64).into())])
                });
            let key = trail.key.clone();
            let button = div()
                .id(SharedString::from(format!("trail-select-{}", trail.key)))
                // .trails-board__trail, a <button> disabled while celebrating
                .when(!disabled, crate::components::focus::keyboard_button)
                .relative()
                .rounded(px(8.))
                .border_1()
                .border_color(if is_selected {
                    line_strong()
                } else {
                    white(0.0)
                })
                .bg(if is_selected {
                    hex(theme::BACKGROUND)
                } else {
                    white(0.0)
                })
                .when(!is_selected, |d| d.hover(|s| s.bg(white(0.03))))
                .transitions(|t| {
                    t.bg(millis(150).with_easing(theme::ease))
                        .border_color(millis(150).with_easing(theme::ease))
                })
                .when(!disabled, |d| {
                    d.cursor_pointer().on_click(
                        cx.listener(move |page, _, _, cx| page.select_trail(key.clone(), cx)),
                    )
                });
            if wide {
                // grid: 44px | 1fr | auto, the badge last
                button
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .px(px(12.))
                    .py(px(8.))
                    .child(icon_block)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(name)
                            .child(status),
                    )
                    .children(badge.map(|b| div().mr(px(4.)).flex_none().relative().child(b)))
                    .into_any_element()
            } else {
                button
                    .w(px(112.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.))
                    .px(px(8.))
                    .py(px(12.))
                    .child(icon_block)
                    .child(name.text_center())
                    .child(status)
                    .children(badge.map(|b| div().absolute().top(px(10.)).right(px(10.)).child(b)))
                    .into_any_element()
            }
        });
        if wide {
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .children(buttons)
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_wrap()
                .gap(px(12.))
                .children(buttons)
                .into_any_element()
        }
    }

    /// One ring per level around the trail's icon.
    fn trail_orbits(
        &mut self,
        trail: &Trail,
        selected_level: Option<&TrailLevel>,
        now: Instant,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let total = trail.levels.len();
        let board = &self.missions_tab.board;
        let celebrating = self.celebrating(trail);
        let phase = celebrating.map(|c| (c.level, c.phase, c.started));
        let intro_elapsed = board
            .intro
            .as_ref()
            .filter(|_| celebrating.is_none())
            .map(|(_, start)| now.duration_since(*start).as_secs_f32() * 1000.0)
            .filter(|ms| *ms < INTRO_RING_MS + (total.max(1) - 1) as f32 * INTRO_STAGGER_MS);
        let phase_ms =
            phase.map(|(_, _, started)| now.duration_since(started).as_secs_f32() * 1000.0);
        let reduced = reduced_motion();
        let pulse_phase = looped(now.duration_since(board.epoch), 1600.0);
        let racing_ms = board
            .racing_changed
            .map_or(f32::MAX, |t| now.duration_since(t).as_secs_f32() * 1000.0);
        struct Ring {
            radius: f32,
            state: TrailLevelState,
            color: Rgba,
            fraction: f32,
            intro_delay: f32,
            level: i64,
        }
        let rings: Vec<Ring> = trail
            .levels
            .iter()
            .enumerate()
            .map(|(index, level)| Ring {
                radius: ring_radius(index, total),
                state: self.trail_state(trail, level),
                color: hex(logic::ramp_color(index as f32 / (total.max(2) - 1) as f32)),
                fraction: self.trail_fraction(trail, level) as f32,
                intro_delay: index as f32 * INTRO_STAGGER_MS,
                level: level.level,
            })
            .collect();
        // the rings, back to front as the SVG draws them
        let ring_paint: Vec<(f32, TrailLevelState, Rgba, f32, f32, i64)> = rings
            .iter()
            .map(|r| {
                (
                    r.radius,
                    r.state,
                    r.color,
                    r.fraction,
                    r.intro_delay,
                    r.level,
                )
            })
            .collect();
        let rings_canvas = canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                let o = bounds.origin;
                for &(radius, state, color, fraction, delay, level) in &ring_paint {
                    let intro = intro_elapsed.map(|ms| progress(ms, delay, INTRO_RING_MS));
                    let celebrated = phase.filter(|(l, _, _)| *l == level);
                    match state {
                        TrailLevelState::Current => {
                            stroke_ring(window, o, radius, 4.0, white(0.1), None);
                            let mut sweep = fraction;
                            if let Some(p) = intro {
                                sweep *= draw_curve(p);
                            }
                            if let (Some((_, Phase::Fill, _)), Some(ms)) = (celebrated, phase_ms) {
                                // trails-board-fill: --from to the whole ring over 1s
                                let t = if reduced {
                                    1.0
                                } else {
                                    draw_curve(progress(ms, 0.0, 1000.0))
                                };
                                sweep = lerp(fraction, 1.0, t);
                            }
                            stroke_arc(window, o, radius, sweep, 4.0, current_color(), true);
                        }
                        TrailLevelState::Locked => {
                            let alpha = intro.map_or(1.0, |p| theme::ease(p));
                            stroke_ring(
                                window,
                                o,
                                radius,
                                1.5,
                                white(0.12 * alpha),
                                Some(&[px(2.), px(6.)]),
                            );
                        }
                        _ => {
                            let just_done = celebrated.is_some_and(|(_, p, _)| p == Phase::Done);
                            let new_track =
                                phase.is_some_and(|(l, p, _)| p == Phase::Done && l + 1 == level);
                            let (mut width, mut opacity) = (2.0, 0.55);
                            if let (true, Some(ms)) = (just_done, phase_ms) {
                                // trails-board-just-done: 6 -> 2, 1 -> 0.55 (0.9s ease-out)
                                let t = if reduced {
                                    1.0
                                } else {
                                    theme::ease_out(progress(ms, 0.0, 900.0))
                                };
                                width = lerp(6.0, 2.0, t);
                                opacity = lerp(1.0, 0.55, t);
                            }
                            if let (true, Some(ms)) = (new_track, phase_ms) {
                                // trails-board-new: 0 -> 0.55 after 0.35s (0.8s ease-out)
                                let t = if reduced {
                                    1.0
                                } else {
                                    theme::ease_out(progress(ms, 350.0, 800.0))
                                };
                                opacity = lerp(0.0, 0.55, t);
                            }
                            let sweep = intro.map_or(1.0, draw_curve);
                            stroke_arc(
                                window,
                                o,
                                radius,
                                sweep,
                                width,
                                theme::with_alpha(color, opacity),
                                false,
                            );
                            if let (true, Some(ms)) = (just_done, phase_ms) {
                                // the two waves (1.1s, the second 0.18s later)
                                for delay in [0.0, 180.0] {
                                    let p = progress(ms, delay, 1100.0);
                                    if reduced || p >= 1.0 {
                                        continue;
                                    }
                                    let k = wave_curve(p);
                                    let scale = lerp(1.0, 1.45, k);
                                    stroke_ring(
                                        window,
                                        o,
                                        radius * scale,
                                        2.0 * scale,
                                        theme::with_alpha(color, lerp(0.9, 0.0, k)),
                                        None,
                                    );
                                }
                            }
                        }
                    }
                }
            },
        )
        .absolute()
        .inset_0();
        // the dots
        let selected = selected_level.map(|l| l.level);
        let dots = rings.iter().map(|ring| {
            let mut sweep = match ring.state {
                TrailLevelState::Current => ring.fraction * 2.0 * PI,
                TrailLevelState::Locked => LOCKED_DOT_OFFSET,
                _ => 0.0,
            };
            let intro = intro_elapsed.map(|ms| progress(ms, ring.intro_delay, INTRO_RING_MS));
            let mut opacity = 1.0;
            if let Some(p) = intro {
                match ring.state {
                    // rides the tip of its arc from the top
                    TrailLevelState::Current => sweep *= draw_curve(p),
                    TrailLevelState::Locked => opacity = theme::ease(p),
                    _ => {}
                }
            }
            let racing = phase.is_some_and(|(l, p, _)| p == Phase::Fill && l == ring.level);
            // transition: opacity 0.2s
            let fade = (racing_ms / 200.0).min(1.0);
            if racing {
                opacity *= 1.0 - fade;
            } else if phase.is_some_and(|(l, p, _)| p == Phase::Done && l == ring.level) {
                opacity *= fade;
            }
            let popping = phase
                .filter(|(l, p, _)| *p == Phase::Done && *l == ring.level)
                .and(phase_ms)
                .map(|ms| {
                    if reduced {
                        1.0
                    } else {
                        progress(ms, 0.0, 600.0)
                    }
                });
            let (x, y) = point_on(ring.radius, -FRAC_PI_2 + sweep);
            let level = ring.level;
            div()
                .id(SharedString::from(format!(
                    "trail-dot-{}-{}",
                    trail.key, level
                )))
                // .trails-board__dot, a <button> (the ring)
                .map(crate::components::focus::keyboard_button)
                .absolute()
                .left(px(x - 9.0))
                .top(px(y - 9.0))
                .size(px(18.))
                .opacity(opacity)
                .cursor_pointer()
                .on_click(cx.listener(move |page, _, _, cx| page.select_level(level, cx)))
                .child(dot_span(
                    ring.state,
                    selected == Some(level),
                    popping,
                    pulse_phase,
                    reduced,
                ))
                .into_any_element()
        });
        // the core's bump when a level completes
        let bump = phase
            .filter(|(_, p, _)| *p == Phase::Done)
            .and(phase_ms)
            .map_or(1.0, |ms| {
                if reduced {
                    1.0
                } else {
                    lerp(1.25, 1.0, spring(progress(ms, 0.0, 600.0)))
                }
            });
        let core = 44.0 * bump;
        let icon_side = 24.0 * bump;
        let core = div()
            .absolute()
            .left(px(ORBIT_CENTER - core / 2.0))
            .top(px(ORBIT_CENTER - core / 2.0))
            .size(px(core))
            .rounded_full()
            .bg(hex(0x1d1e22))
            .flex()
            .items_center()
            .justify_center()
            .child(pixel_art_exact(
                crate::components::gamification::art::icon(logic::trail_icon(&trail.key)),
                theme::hex(theme::MUTED),
                icon_side,
            ));
        // the banner over the orbits while the level is done
        let banner = phase
            .filter(|(_, p, _)| *p == Phase::Done)
            .and(phase_ms)
            .map(|ms| {
                let threshold = trail
                    .levels
                    .iter()
                    .find(|l| Some(l.level) == phase.map(|p| p.0))
                    .map_or(0.0, |l| l.threshold);
                let (opacity, dy) = banner_frame(if reduced { 1.0 } else { ms / 2400.0 });
                div()
                    .absolute()
                    .top(px(-6.0 + dy))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .opacity(opacity)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .px(px(12.))
                            .py(px(8.))
                            .rounded(px(6.))
                            .border_1()
                            .border_color(line_strong())
                            .bg(hex(0x1f2023))
                            .shadow(vec![BoxShadow {
                                color: theme::black(0.5).into(),
                                offset: point(px(0.), px(8.)),
                                blur_radius: px(24.),
                                spread_radius: px(0.),
                                inset: false,
                            }])
                            .text_color(hex(theme::MUTED))
                            .whitespace_nowrap()
                            .child(
                                div()
                                    .text_size(px(theme::TINY_SIZE))
                                    .font_weight(FontWeight::BOLD)
                                    .letter_spacing(px(1.1))
                                    .opacity(0.75)
                                    .child(ts("trail_level_reached_banner").to_uppercase()),
                            )
                            .child(
                                div()
                                    .text_size(px(theme::BODY_SIZE))
                                    .font_weight(FontWeight::BOLD)
                                    .child(trail_amount(&trail.key, threshold)),
                            ),
                    )
            });
        let cell = self.missions_tab.board.orbits.clone();
        div()
            .relative()
            .size(px(ORBIT_SIZE))
            .flex_none()
            .child(
                canvas(move |b, _, _| cell.set(Some(b)), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .child(rings_canvas)
            .children(dots)
            .child(core)
            .children(banner)
            .into_any_element()
    }

    /// The level wheel: the levels, last on top, the selected one large in
    /// the middle; the wheel, drag, arrows and clicks move it.
    fn trail_wheel(
        &mut self,
        trail: &Trail,
        selected_level: Option<&TrailLevel>,
        now: Instant,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let levels: Vec<TrailLevel> = trail.levels.iter().rev().cloned().collect();
        let selected = selected_level.map(|l| l.level);
        let selected_index = levels
            .iter()
            .position(|l| Some(l.level) == selected)
            .unwrap_or(0) as i64;
        let reduced = reduced_motion();
        let claim_disabled = self.missions_tab.pending_action().is_some()
            || self.missions_tab.board.celebration.is_some();
        let dot_phase = looped(now.duration_since(self.missions_tab.board.epoch), 1800.0);
        // the items' transitions, keyed by level
        let board = &mut self.missions_tab.board;
        board
            .wheel
            .retain(|level, _| levels.iter().any(|l| l.level == *level));
        let mut items = Vec::new();
        for (index, level) in levels.iter().enumerate() {
            let distance = index as i64 - selected_index;
            let absolute = distance.unsigned_abs() as f32;
            let offset = distance as f32 * ITEM_SPACING + distance.signum() as f32 * CENTER_GAP;
            let scale = (1.0 - absolute * SCALE_STEP).max(MIN_SCALE);
            let blur = (absolute * BLUR_STEP).min(MAX_BLUR);
            let opacity = if distance.abs() > HIDDEN_DISTANCE {
                0.0
            } else {
                1.0 - absolute * OPACITY_STEP
            };
            let duration: f32 = if reduced { 0.0 } else { 380.0 };
            let item = board.wheel.entry(level.level).or_insert_with(|| WheelItem {
                offset: Tween::new(offset, duration.max(1.0), wheel_curve),
                scale: Tween::new(scale, duration.max(1.0), wheel_curve),
                blur: Tween::new(blur, duration.max(1.0), theme::ease),
                opacity: Tween::new(opacity, duration.max(1.0), theme::ease),
            });
            if reduced {
                item.offset.jump(offset);
                item.scale.jump(scale);
                item.blur.jump(blur);
                item.opacity.jump(opacity);
            } else {
                item.offset.set(offset, now);
                item.scale.set(scale, now);
                item.blur.set(blur, now);
                item.opacity.set(opacity, now);
            }
            items.push((
                level.clone(),
                distance == 0,
                item.offset.value(now),
                item.scale.value(now),
                item.blur.value(now),
                item.opacity.value(now),
            ));
        }
        // focusable, no outline; :focus-visible underlines the center value
        let focus = board
            .focus
            .get_or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone();
        let focus_visible = focus.is_focused(window) && window.last_input_was_keyboard();
        let rows = items
            .into_iter()
            .map(|(level, center, offset, scale, blur, opacity)| {
                let state = self.trail_state(trail, &level);
                // top: 50%, translateY(calc(-50% + offset)): centered on y
                let y = WHEEL_HEIGHT / 2.0 + offset;
                // filter: blur(), 0.38s ease (inside the scale, as CSS applies
                // an element's filter before its transform)
                let value = div()
                    .when(blur > 0.05, |d| d.blur(px(blur)))
                    .child(self.wheel_value(
                        trail,
                        &level,
                        state,
                        center,
                        center && focus_visible,
                        dot_phase,
                        reduced,
                    ));
                let status =
                    center.then(|| self.wheel_status(trail, &level, state, claim_disabled, cx));
                let n = level.level;
                // .trail-wheel__item: scale() around its left center
                let item = div()
                    .id(SharedString::from(format!("trail-wheel-{n}")))
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(4.))
                    .px(px(8.))
                    .py(px(4.))
                    .transform(
                        gpui::ElementTransform::scale(scale).origin(px(0.), gpui::relative(0.5)),
                    )
                    .opacity(opacity)
                    .cursor_pointer()
                    .on_click(cx.listener(move |page, _, _, cx| {
                        if !page.missions_tab.board.drag.is_some_and(|d| d.moved) {
                            page.select_level(n, cx);
                        }
                    }))
                    .child(value)
                    .children(status);
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(y))
                    .h(px(0.))
                    .flex()
                    .flex_col()
                    .justify_center()
                    .child(item)
                    .into_any_element()
            })
            .collect::<Vec<_>>();
        let wheel_trail = trail.clone();
        let key_trail = trail.clone();
        let drag_trail = trail.clone();
        div()
            .id("trail-wheel")
            .track_focus(&focus)
            .relative()
            .flex_1()
            .min_w(px(220.))
            .h(px(WHEEL_HEIGHT))
            .overflow_hidden()
            // mask: linear-gradient(180deg, transparent 0, #000 24%, #000 76%,
            // transparent 100%)
            .mask(
                gpui::EdgeMask::new()
                    .top(px(0.), gpui::relative(0.24))
                    .bottom(px(0.), gpui::relative(0.24)),
            )
            .cursor_grab()
            // non-passive: the page behind never scrolls
            .on_scroll_wheel(cx.listener(move |page, ev: &ScrollWheelEvent, window, cx| {
                cx.stop_propagation();
                let dy = f32::from(ev.delta.pixel_delta(window.line_height()).y);
                if dy == 0.0 {
                    return;
                }
                let now = Instant::now();
                if page
                    .missions_tab
                    .board
                    .wheel_step_at
                    .is_some_and(|t| now.duration_since(t).as_millis() < WHEEL_STEP_COOLDOWN_MS)
                {
                    return;
                }
                page.missions_tab.board.wheel_step_at = Some(now);
                // GPUI's y is up for a wheel toward the user
                page.wheel_step(&wheel_trail, if dy < 0.0 { 1 } else { -1 }, cx);
            }))
            .on_key_down(cx.listener(move |page, ev: &KeyDownEvent, _, cx| {
                match ev.keystroke.key.as_str() {
                    "down" => page.wheel_step(&key_trail, 1, cx),
                    "up" => page.wheel_step(&key_trail, -1, cx),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |page, ev: &MouseDownEvent, window, cx| {
                    let focus = page.missions_tab.board.focus.clone();
                    if let Some(focus) = focus {
                        window.focus(&focus, cx);
                    }
                    page.missions_tab.board.drag = Some(Drag {
                        y: f32::from(ev.position.y),
                        moved: false,
                        active: true,
                    });
                }),
            )
            .on_mouse_move(cx.listener(move |page, ev: &MouseMoveEvent, _, cx| {
                let Some(drag) = page.missions_tab.board.drag.filter(|d| d.active) else {
                    return;
                };
                if ev.pressed_button != Some(MouseButton::Left) {
                    page.missions_tab.board.drag = None;
                    return;
                }
                let y = f32::from(ev.position.y);
                let steps = ((drag.y - y) / STEP_PX).trunc() as i64;
                if steps != 0 {
                    page.missions_tab.board.drag = Some(Drag {
                        y,
                        moved: true,
                        active: true,
                    });
                    page.wheel_step(&drag_trail, steps, cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|page, _, _, _| {
                    if let Some(drag) = page.missions_tab.board.drag.as_mut() {
                        drag.active = false;
                    }
                }),
            )
            .on_hover(cx.listener(|page, hovered: &bool, _, _| {
                if !*hovered && let Some(drag) = page.missions_tab.board.drag.as_mut() {
                    drag.active = false;
                }
            }))
            .children(rows)
            .into_any_element()
    }

    /// trail-wheel__value: the amount, the lock or the claimable dot.
    #[allow(clippy::too_many_arguments)]
    fn wheel_value(
        &self,
        trail: &Trail,
        level: &TrailLevel,
        state: TrailLevelState,
        center: bool,
        // text-decoration: underline $line-strong (text-underline-offset: 6px
        // isn't GPUI's: the underline sits at the font's own position)
        underline: bool,
        dot_phase: f32,
        reduced: bool,
    ) -> AnyElement {
        let color = match (center, state) {
            (true, TrailLevelState::Claimed) => theme::SUBTLE,
            (true, _) => theme::MUTED,
            (false, TrailLevelState::Claimed) => DIM,
            _ => theme::BODY,
        };
        let (font, line, weight) = if center {
            (32.0, 36.0, FontWeight::BOLD)
        } else {
            (20.0, 28.0, FontWeight::SEMIBOLD)
        };
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .whitespace_nowrap()
            .text_size(px(font))
            .line_height(px(line))
            .font_weight(weight)
            .text_color(hex(color))
            .child(
                div()
                    .when(underline, |d| {
                        d.underline().text_decoration_color(line_strong())
                    })
                    .child(trail_amount(&trail.key, level.threshold)),
            )
            .when(state == TrailLevelState::Locked, |d| {
                d.child(
                    svg()
                        .path(icon("lock-16"))
                        .size(px(14.))
                        .text_color(hex(color)),
                )
            })
            .when(state == TrailLevelState::Claimable && !center, |d| {
                // trail-wheel-dot: a 3px ring growing to 6px as it fades (1.8s)
                let k = if reduced { 0.0 } else { pulse(dot_phase) };
                d.child(
                    div()
                        .size(px(8.))
                        .rounded_full()
                        .bg(hex(theme::MUTED))
                        .shadow(vec![BoxShadow {
                            color: theme::with_alpha(hex(theme::MUTED), lerp(0.18, 0.0, k)).into(),
                            offset: point(px(0.), px(0.)),
                            blur_radius: px(0.),
                            spread_radius: px(lerp(3.0, 6.0, k)),
                            inset: false,
                        }]),
                )
            })
            .into_any_element()
    }

    /// The center item's status: claim, done, the current bar, locked.
    fn wheel_status(
        &self,
        trail: &Trail,
        level: &TrailLevel,
        state: TrailLevelState,
        claim_disabled: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let row = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(theme::SMALL_SIZE))
            .text_color(hex(theme::SUBTLE))
            .whitespace_nowrap();
        match state {
            TrailLevelState::Claimable => {
                let key = trail.key.clone();
                let n = level.level;
                let id = format!("trail-wheel-claim-{}-{n}", trail.key);
                let origin = self.missions_tab.claim_origin(&id);
                row.mt(px(8.))
                    .child(
                        self.claim_pill(id.clone(), 30.0, theme::HINT_SIZE, claim_disabled)
                            .when(!claim_disabled, |d| {
                                d.on_click(cx.listener(move |page, _, _, cx| {
                                    cx.stop_propagation();
                                    let origin = page.missions_tab.claim_origin(&id).get();
                                    page.claim_trail(key.clone(), n, origin, cx)
                                }))
                            })
                            .child(
                                canvas(move |b, _, _| origin.set(Some(b)), |_, _, _, _| {})
                                    .absolute()
                                    .inset_0(),
                            ),
                    )
                    .child(reward_chips(
                        format!("trail-wheel-boost-{}-{n}", trail.key).into(),
                        level.xp,
                        level.coins,
                        None,
                    ))
                    .into_any_element()
            }
            TrailLevelState::Claimed => row
                .child(done_icon(14., true))
                .child(ts("trail_wheel_done"))
                .into_any_element(),
            TrailLevelState::Current => {
                let fraction = self.trail_fraction(trail, level);
                let remaining = level.threshold - logic::amount_at(trail, level, fraction);
                row.text_color(hex(theme::MUTED))
                    .child(
                        div().w(px(72.)).h(px(4.)).bg(white(0.12)).child(
                            div()
                                .h_full()
                                .w(px(72. * fraction as f32))
                                .bg(linear_gradient(
                                    90.,
                                    linear_color_stop(hex(0x22c7ee), 0.),
                                    linear_color_stop(hex(VIOLET), 1.),
                                )),
                        ),
                    )
                    .child(ts_with(
                        "trail_wheel_current",
                        &[
                            ("percent", ((fraction * 100.0).floor() as i64).into()),
                            ("remaining", app::i18n().format_number(remaining).into()),
                        ],
                    ))
                    .into_any_element()
            }
            TrailLevelState::Locked => row
                .child(
                    svg()
                        .path(icon("lock-16"))
                        .size(px(14.))
                        .text_color(hex(theme::SUBTLE)),
                )
                .child(ts("trail_wheel_locked"))
                .into_any_element(),
        }
    }

    /// The level's detail: its status and bar, its reward.
    fn trail_detail(
        &self,
        trail: &Trail,
        level: &TrailLevel,
        wide: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state = self.trail_state(trail, level);
        let fraction = self.trail_fraction(trail, level);
        let status: SharedString = match state {
            TrailLevelState::Claimable => ts("trail_status_claimable"),
            TrailLevelState::Claimed => ts("trail_status_claimed"),
            TrailLevelState::Current => {
                let current = logic::amount_at(trail, level, fraction);
                let i18n = app::i18n();
                ts_with(
                    "trail_status_current",
                    &[
                        ("current", i18n.format_number(current).into()),
                        ("target", i18n.format_number(level.threshold).into()),
                        (
                            "remaining",
                            i18n.format_number(level.threshold - current).into(),
                        ),
                    ],
                )
            }
            TrailLevelState::Locked => {
                let previous = trail
                    .levels
                    .iter()
                    .find(|l| l.level == level.level - 1)
                    .map_or(0.0, |l| l.threshold);
                ts_with(
                    "trail_status_locked",
                    &[(
                        "previous",
                        trail_amount(&trail.key, previous).to_string().into(),
                    )],
                )
            }
        };
        let text = div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .min_w_0()
            .child(
                div()
                    .text_size(px(theme::TINY_SIZE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .letter_spacing(px(0.66))
                    .text_color(hex(theme::SUBTLE))
                    .child(ts_with("trail_level", &[("level", level.level.into())]).to_uppercase()),
            )
            .child(
                div()
                    .text_size(px(16.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(hex(theme::MUTED))
                    .child(trail_amount(&trail.key, level.threshold)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(theme::SMALL_SIZE))
                    .text_color(hex(theme::SUBTLE))
                    .child(status)
                    .when(state == TrailLevelState::Current, |d| {
                        d.children(
                            self.pending_badge(
                                format!("trail-pending-{}", trail.key),
                                trail.pending,
                            ),
                        )
                    }),
            )
            .when(state == TrailLevelState::Current, |d| {
                d.child(
                    div()
                        .mt(px(4.))
                        .max_w(px(280.))
                        .w_full()
                        .h(px(4.))
                        .bg(white(0.12))
                        .child(
                            div()
                                .h_full()
                                .w(gpui::relative(fraction as f32))
                                .bg(current_color()),
                        ),
                )
            });
        let claim = (state == TrailLevelState::Claimable).then(|| {
            let disabled = self.missions_tab.pending_action().is_some();
            let (key, n) = (trail.key.clone(), level.level);
            let id = format!("trail-detail-claim-{}-{n}", trail.key);
            let origin = self.missions_tab.claim_origin(&id);
            self.claim_pill(id.clone(), 28.0, theme::SMALL_SIZE, disabled)
                .when(!disabled, |d| {
                    d.on_click(cx.listener(move |page, _, _, cx| {
                        let origin = page.missions_tab.claim_origin(&id).get();
                        page.claim_trail(key.clone(), n, origin, cx)
                    }))
                })
                .child(
                    canvas(move |b, _, _| origin.set(Some(b)), |_, _, _, _| {})
                        .absolute()
                        .inset_0(),
                )
        });
        let reward = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .when(wide, |d| d.flex_wrap())
            .child(
                div()
                    .when(level.is_claimed, |d| d.opacity(0.45))
                    .child(reward_chips(
                        format!("trail-detail-boost-{}-{}", trail.key, level.level).into(),
                        level.xp,
                        level.coins,
                        None,
                    )),
            )
            .children(claim);
        let card = div()
            .p(px(16.))
            .rounded(px(8.))
            .border_1()
            .border_color(theme::border())
            .bg(hex(0x161618))
            .flex()
            .gap(px(16.));
        if wide {
            card.flex_col()
                .items_start()
                .child(text)
                .child(reward)
                .into_any_element()
        } else {
            card.items_center()
                .justify_between()
                .child(text)
                .child(reward)
                .into_any_element()
        }
    }
}

/// The level banner: in over 15%, held to 80%, out by 100% (ease per
/// segment): (opacity, translateY).
fn banner_frame(t: f32) -> (f32, f32) {
    let t = t.clamp(0.0, 1.0);
    if t < 0.15 {
        let k = theme::ease(t / 0.15);
        (k, lerp(10.0, 0.0, k))
    } else if t < 0.8 {
        (1.0, 0.0)
    } else {
        let k = theme::ease((t - 0.8) / 0.2);
        (1.0 - k, lerp(0.0, -6.0, k))
    }
}

/// trails-board__dot's span: the state's size, color and glow, the
/// selection outline, the claimable pulse and the pop.
fn dot_span(
    state: TrailLevelState,
    selected: bool,
    popping: Option<f32>,
    pulse_phase: f32,
    reduced: bool,
) -> AnyElement {
    let (side, bg, shadow): (f32, Rgba, Option<(f32, f32, Rgba)>) = match state {
        TrailLevelState::Claimed => (8.0, hex(DIM), None),
        TrailLevelState::Current => (12.0, hex(VIOLET), Some((12.0, 0.0, hex(VIOLET)))),
        TrailLevelState::Claimable => {
            // trails-board-claim: 3px of rgba(47,155,255,.16) to 6px of
            // rgba(240,241,247,.08) at 50% (1.6s ease-in-out)
            let k = if reduced || popping.is_some() {
                0.0
            } else {
                pulse(pulse_phase)
            };
            (
                10.0,
                hex(0xb05cff),
                Some((
                    0.0,
                    lerp(3.0, 6.0, k),
                    lerp_color(
                        theme::rgba8(47, 155, 255, 0.16),
                        theme::rgba8(240, 241, 247, 0.08),
                        k,
                    ),
                )),
            )
        }
        TrailLevelState::Locked => (8.0, white(0.25), None),
    };
    let (mut scale, mut bg, mut shadow) = (1.0, bg, shadow);
    if let Some(p) = popping {
        // trails-board-pop: from 2.4x, white with a white glow
        let k = spring(p);
        scale = lerp(2.4, 1.0, k);
        bg = lerp_color(hex(0xffffff), bg, k);
        let (blur, spread, color) = shadow.unwrap_or((0.0, 0.0, theme::with_alpha(bg, 0.0)));
        shadow = Some((
            lerp(18.0, blur, k.clamp(0.0, 1.0)),
            lerp(0.0, spread, k.clamp(0.0, 1.0)),
            lerp_color(hex(0xffffff), color, k),
        ));
    }
    let s = side * scale;
    let mut span = div()
        .absolute()
        .left(px(9.0 - s / 2.0))
        .top(px(9.0 - s / 2.0))
        .size(px(s))
        .rounded_full()
        .bg(bg);
    if let Some((blur, spread, color)) = shadow {
        span = span.shadow(vec![BoxShadow {
            color: color.into(),
            offset: point(px(0.), px(0.)),
            blur_radius: px(blur),
            spread_radius: px(spread * scale),
            inset: false,
        }]);
    }
    let outline = selected.then(|| {
        // outline: 2px solid $ink, 3px away
        let o = s + 2.0 * (3.0 + 2.0) * scale;
        div()
            .absolute()
            .left(px(9.0 - o / 2.0))
            .top(px(9.0 - o / 2.0))
            .size(px(o))
            .rounded_full()
            .border(px(2.0 * scale))
            .border_color(hex(theme::MUTED))
    });
    div()
        .relative()
        .size(px(18.))
        .child(span)
        .children(outline)
        .into_any_element()
}

/// trails-board__claim-badge: an 8px $ink dot pinging out (scale 2.6,
/// fading by 80%, 1.6s ease-out).
fn claim_badge(phase: f32, reduced: bool) -> AnyElement {
    let ink = hex(theme::MUTED);
    let ping = (!reduced).then(|| {
        let t = (phase / 0.8).min(1.0);
        let k = theme::ease_out(t);
        let side = lerp(8.0, 8.0 * 2.6, k);
        div()
            .absolute()
            .left(px(4.0 - side / 2.0))
            .top(px(4.0 - side / 2.0))
            .size(px(side))
            .rounded_full()
            .bg(theme::with_alpha(ink, lerp(0.6, 0.0, k)))
    });
    div()
        .relative()
        .size(px(8.))
        .flex_none()
        .child(div().size_full().rounded_full().bg(ink))
        .children(ping)
        .into_any_element()
}

/// One 3px segment per level around the trail's icon, lit
/// with the ramp up to the levels reached (`side` scales the 72px SVG).
fn selector_ring(trail: &Trail, side: f32) -> AnyElement {
    let segments = trail.levels.len();
    let reached = logic::count_reached(trail);
    let k = side / 72.0;
    let colors: Vec<Rgba> = (0..segments)
        .map(|i| {
            if i < reached {
                hex(logic::ramp_color(i as f32 / (segments.max(2) - 1) as f32))
            } else {
                white(0.12)
            }
        })
        .collect();
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            if segments == 0 {
                return;
            }
            let r = SELECTOR_RING_RADIUS * k;
            let circumference = 2.0 * PI * r;
            let gap = SELECTOR_SEGMENT_GAP * k;
            let length = (circumference - segments as f32 * gap) / segments as f32;
            let center = point(
                bounds.origin.x + px(side / 2.0),
                bounds.origin.y + px(side / 2.0),
            );
            for (i, color) in colors.iter().enumerate() {
                // the dash starts at the top, each one a segment and a gap on
                let start = -FRAC_PI_2 + i as f32 * (length + gap) / r;
                stroke_path(
                    window,
                    center,
                    r,
                    start,
                    length / r,
                    3.0 * k,
                    *color,
                    false,
                    None,
                    false,
                );
            }
        },
    )
    .absolute()
    .inset_0()
    .into_any_element()
}

/// The board's background: radial-gradient dots, 0.04 white, every 8px.
fn dot_grid() -> AnyElement {
    canvas(
        |_, _, _| {},
        |bounds, _, window, _| {
            let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            let color = white(0.03);
            let mut y = 4.0 - 0.8;
            while y < h - 1.0 {
                let mut x = 4.0 - 0.8;
                while x < w - 1.0 {
                    window.paint_quad(
                        gpui::PaintQuad::new(Bounds::new(
                            point(bounds.origin.x + px(x), bounds.origin.y + px(y)),
                            size(px(1.6), px(1.6)),
                        ))
                        .background(color)
                        .corner_radii(px(0.8)),
                    );
                    x += 8.0;
                }
                y += 8.0;
            }
        },
    )
    .absolute()
    .inset_0()
    .into_any_element()
}

/// A whole circle's stroke at `radius` (SVG <circle>: starting at 3 o'clock).
fn stroke_ring(
    window: &mut Window,
    origin: gpui::Point<Pixels>,
    radius: f32,
    width: f32,
    color: Rgba,
    dash: Option<&[Pixels]>,
) {
    let center = point(origin.x + px(ORBIT_CENTER), origin.y + px(ORBIT_CENTER));
    stroke_path(
        window,
        center,
        radius,
        0.0,
        2.0 * PI,
        width,
        color,
        false,
        dash,
        true,
    );
}

/// An arc from the top, clockwise, over `sweep` of the circle (the
/// `rotate(-90)` circles with a dash of `sweep * C`).
fn stroke_arc(
    window: &mut Window,
    origin: gpui::Point<Pixels>,
    radius: f32,
    sweep: f32,
    width: f32,
    color: Rgba,
    round: bool,
) {
    let center = point(origin.x + px(ORBIT_CENTER), origin.y + px(ORBIT_CENTER));
    let sweep = sweep.clamp(0.0, 1.0) * 2.0 * PI;
    if sweep <= 0.0001 {
        // a zero-length dash with round caps still draws its dot
        if round {
            let d = width;
            window.paint_quad(
                gpui::PaintQuad::new(Bounds::new(
                    point(center.x - px(d / 2.0), center.y - px(radius + d / 2.0)),
                    size(px(d), px(d)),
                ))
                .background(color)
                .corner_radii(px(d / 2.0)),
            );
        }
        return;
    }
    let closed = sweep >= 2.0 * PI - 0.0001 && !round;
    stroke_path(
        window, center, radius, -FRAC_PI_2, sweep, width, color, round, None, closed,
    );
}

#[allow(clippy::too_many_arguments)]
fn stroke_path(
    window: &mut Window,
    center: gpui::Point<Pixels>,
    radius: f32,
    start: f32,
    sweep: f32,
    width: f32,
    color: Rgba,
    round: bool,
    dash: Option<&[Pixels]>,
    closed: bool,
) {
    if width <= 0.0 || color.alpha <= 0.001 || radius <= 0.0 {
        return;
    }
    let steps = ((sweep.abs() * radius / 2.0).ceil() as usize).clamp(8, 360);
    let mut path = PathBuilder::stroke(px(width)).with_style(PathStyle::Stroke(
        StrokeOptions::default()
            .with_line_width(width)
            .with_line_cap(if round { LineCap::Round } else { LineCap::Butt }),
    ));
    if let Some(dash) = dash {
        path = path.dash_array(dash);
    }
    let at = |a: f32| {
        point(
            center.x + px(radius * a.cos()),
            center.y + px(radius * a.sin()),
        )
    };
    path.move_to(at(start));
    let last = if closed { steps - 1 } else { steps };
    for step in 1..=last {
        path.line_to(at(start + sweep * step as f32 / steps as f32));
    }
    if closed {
        path.close();
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}
