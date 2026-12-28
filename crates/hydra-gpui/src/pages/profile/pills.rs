//! The profile hero's gamification pills: the level pill (the XP bar with
//! its dotted trail and the pointer's dotted halo; opens the Missions tab
//! on the own profile), the streak pill (the stage's flame, the fire rising
//! from it; the stage's background from 14 days; the shaking number from
//! 180) and the coins pill (counting up; the shop when it's on). Also the
//! rail's level box data.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Bounds, Context, FontWeight, InteractiveElement, IntoElement, MouseMoveEvent,
    ParentElement, Pixels, Rgba, SharedString, StatefulInteractiveElement, Styled, Window, canvas,
    div, point, prelude::*, px, size,
};
use hydra_core::gamification::{BAYER_4X4, LoginStreak, Progress};
use hydra_core::profile::Tab;
use serde_json::Value;

use super::ProfilePage;
use super::missions::{ts, ts_count, ts_with};
use crate::components::gamification::{
    coin_icon, effects, flame_icon, number, reduced_motion, xp_bar_trail,
};
use crate::services::gamification;
use crate::theme::{self, hex, white};

const LEVEL_PILL_HALO_ALPHA: f32 = 0.07;
const HALO_CELL: f32 = 4.0;
const HALO_EASING: f32 = 0.14;
const HALO_MIN_RADIUS: f32 = 120.0;
const COUNT_DURATION_MS: f32 = 700.0;

/// Streak length where embers show, where they turn into a growing fire,
/// where it glows (the Blue flame stage) and where the number shakes.
pub const STREAK_EMBERS_DAYS: i64 = 7;
pub const STREAK_FIRE_DAYS: i64 = 14;
pub const STREAK_GLOW_DAYS: i64 = 100;
pub const STREAK_HOT_DAYS: i64 = 180;
const FIRE_CELL: f32 = 2.0;
const MAX_HEAT: f32 = 36.0;
/// The prototype's fire, played slower.
const FIRE_FRAME_MS: f32 = 1000.0 / 12.0;
const TONGUE_SPEED: f32 = 0.05;
const FIRE_GLOW_REACH: f32 = 42.0;
const SHAKE_STEP_S: f32 = 0.225;

/// The level, the streak and (own profile) the coins.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Shown {
    pub level: i64,
    pub xp: i64,
    pub xp_to_next_level: Option<i64>,
    pub streak: Option<LoginStreak>,
    pub coins: Option<i64>,
}

/// The fire's colors (background, mid, hot, core) by stage.
fn fire_palette(days: i64) -> (Rgba, Rgba, Rgba, Rgba) {
    match hydra_core::gamification::streak_stage_index(days) {
        4 => (
            theme::rgba8(61, 139, 255, 0.22),
            hex(0x3d8bff),
            hex(0x7cc4ff),
            hex(0xd6f1ff),
        ),
        5 => (
            theme::rgba8(164, 99, 255, 0.24),
            hex(0xa463ff),
            hex(0xe08bff),
            hex(0xffd9f6),
        ),
        _ => (
            theme::rgba8(255, 90, 60, 0.2),
            hex(0xff5a3c),
            hex(0xffaa36),
            hex(0xffe27a),
        ),
    }
}

/// Math.random (xorshift from the clock).
fn random() -> f32 {
    thread_local! {
        static SEED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    }
    SEED.with(|s| {
        let mut x = s.get();
        if x == 0 {
            x = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0x2545_f491_4f6c_dd1d, |d| d.as_nanos() as u64)
                | 1;
        }
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        s.set(x);
        (x >> 40) as f32 / (1u64 << 24) as f32
    })
}

struct Spark {
    x: f32,
    y: f32,
    vy: f32,
    dx: f32,
    life: f32,
}

/// The streak fire's dithered heat field, stepped 12 times a second.
struct Fire {
    days: i64,
    width: f32,
    columns: usize,
    rows: usize,
    heat: Vec<f32>,
    tongues: Vec<f32>,
    sparks: Vec<Spark>,
    frame: u64,
    last_step: Instant,
}

impl Fire {
    fn growth(days: i64) -> f32 {
        if days < STREAK_FIRE_DAYS {
            0.0
        } else {
            ((days as f32 / STREAK_FIRE_DAYS as f32).ln() / (365.0 / STREAK_FIRE_DAYS as f32).ln())
                .min(1.0)
        }
    }

    fn embers(&self) -> bool {
        self.days < STREAK_FIRE_DAYS
    }

    fn flame_height(days: i64) -> f32 {
        if days < STREAK_FIRE_DAYS {
            14.0
        } else {
            (8.0 + Self::growth(days) * 20.0).round()
        }
    }

    fn new(days: i64, host_width: f32) -> Self {
        let width = host_width.max(40.0);
        let height = (Self::flame_height(days) * 1.7).round() + 8.0;
        let columns = (width / FIRE_CELL).ceil() as usize;
        let rows = (height / FIRE_CELL).ceil() as usize;
        let mut fire = Fire {
            days,
            width: host_width,
            columns,
            rows,
            heat: vec![0.0; columns * rows],
            tongues: vec![0.0; columns],
            sparks: Vec::new(),
            frame: 0,
            last_step: Instant::now(),
        };
        // reduced motion: a settled fire, drawn once
        let steps = if reduced_motion() { rows + 1 } else { 1 };
        for _ in 0..steps {
            fire.step();
        }
        fire
    }

    fn step(&mut self) {
        let growth = Self::growth(self.days);
        let embers = self.embers();
        let (columns, rows) = (self.columns, self.rows);
        let flame_height = Self::flame_height(self.days);
        let decay = MAX_HEAT / ((flame_height / FIRE_CELL) * (0.45 + growth * 0.4));
        let source = if embers {
            0.0
        } else {
            MAX_HEAT * (0.6 + 0.4 * growth)
        };
        self.frame += 1;
        let phase = self.frame as f32 * TONGUE_SPEED;
        for x in 0..columns {
            let u = x as f32 / (columns.max(2) - 1) as f32;
            let envelope = (std::f32::consts::PI * u).sin().max(0.0).powf(0.25);
            let tongue = 0.5
                + 0.5
                    * (u * 9.0 + phase * 1.3)
                        .sin()
                        .max((u * 14.0 - phase * 1.7 + 1.0).sin())
                        .max((u * 5.0 + phase * 0.6 + 2.0).sin());
            self.tongues[x] = envelope * (0.35 + 0.65 * tongue);
            self.heat[(rows - 1) * columns + x] = source * envelope;
            self.heat[(rows - 2) * columns + x] = source * envelope;
        }
        for y in 0..rows - 2 {
            for x in 0..columns {
                let drift = (random() * 3.0).trunc() as i64 - 1 + i64::from(random() < 0.3);
                let source_x = (x as i64 + drift).clamp(0, columns as i64 - 1) as usize;
                self.heat[y * columns + x] = (self.heat[(y + 1) * columns + source_x]
                    - random() * decay * (1.1 + 1.8 * (1.0 - self.tongues[source_x])))
                    .max(0.0);
            }
        }
        if random() < if embers { 0.06 } else { 0.1 + growth * 0.4 } {
            self.sparks.push(Spark {
                x: 2.0 + random() * (columns as f32 - 4.0),
                y: rows as f32
                    - 1.0
                    - if embers {
                        0.0
                    } else {
                        random() * rows as f32 * 0.4
                    },
                vy: if embers { 0.12 } else { 0.25 } + random() * 0.25 + growth * 0.3,
                dx: (random() - 0.5) * 0.3,
                life: 1.0,
            });
        }
        for spark in &mut self.sparks {
            spark.y -= spark.vy;
            spark.x += spark.dx;
            spark.life -= 0.02 + (1.0 - growth) * 0.02;
        }
        self.sparks.retain(|s| s.life > 0.0 && s.y >= 0.0);
    }

    /// The lit cells: (column, row, color).
    fn cells(&self) -> Vec<(usize, usize, Rgba)> {
        let (background, mid, hot, core) = fire_palette(self.days);
        let flame = |v: f32| {
            if v > 0.5 {
                background
            } else if v > 0.4 {
                mid
            } else if v > 0.3 {
                hot
            } else {
                core
            }
        };
        let mut cells = Vec::new();
        for y in 0..self.rows {
            for x in 0..self.columns {
                let value = self.heat[y * self.columns + x] / MAX_HEAT;
                if value <= 0.04 {
                    continue;
                }
                if value < 0.5 && BAYER_4X4[y % 4][x % 4] as f32 >= value * 16.0 * 1.6 {
                    continue;
                }
                cells.push((x, y, flame(value)));
            }
        }
        for spark in &self.sparks {
            let (cx, cy) = (
                spark.x.trunc().max(0.0) as usize,
                spark.y.trunc().max(0.0) as usize,
            );
            if (BAYER_4X4[cy % 4][cx % 4] as f32) < spark.life * 16.0 {
                let color = if spark.life > 0.66 {
                    core
                } else if spark.life > 0.33 {
                    hot
                } else {
                    mid
                };
                cells.push((cx, cy, color));
            }
        }
        cells
    }
}

struct StreakStep {
    delay: Duration,
    fire: Option<(f32, f32)>,
    waits: Rc<Cell<bool>>,
}

impl StreakStep {
    fn schedule(self, pill: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let mut shown = pill;
        if let Some((width, height)) = self.fire {
            if (width - f32::from(pill.size.width)).abs() > 0.5 {
                window.request_animation_frame();
                return;
            }
            shown.origin.y -= px(height);
            shown.size.height += px(height);
            shown = shown.dilate(px(FIRE_GLOW_REACH));
        }
        if !window.content_mask().bounds.intersects(&shown) || self.waits.replace(true) {
            return;
        }
        let Self { delay, waits, .. } = self;
        let view = window.current_view();
        cx.spawn(async move |cx| {
            cx.background_executor().timer(delay).await;
            cx.update(|cx| {
                waits.set(false);
                cx.notify(view);
            });
        })
        .detach();
    }
}

/// The pills' animation state.
pub(crate) struct Pills {
    halo: f32,
    halo_target: f32,
    halo_at: (f32, f32),
    last_frame: Instant,
    level_bounds: super::BoundsCell,
    streak_bounds: super::BoundsCell,
    /// the coins' count-up: (from, to, started)
    coins: Option<(i64, i64, Instant)>,
    fire: Option<Fire>,
    epoch: Instant,
    step_waits: Rc<Cell<bool>>,
}

impl Default for Pills {
    fn default() -> Self {
        Pills {
            halo: 0.0,
            halo_target: 0.0,
            halo_at: (0.0, 0.0),
            last_frame: Instant::now(),
            level_bounds: Default::default(),
            streak_bounds: Default::default(),
            coins: None,
            fire: None,
            epoch: Instant::now(),
            step_waits: Default::default(),
        }
    }
}

impl Pills {
    fn next_step(&self, days: i64, now: Instant) -> Option<Duration> {
        let fire = self.fire.as_ref().map(|fire| {
            Duration::from_secs_f32(FIRE_FRAME_MS / 1000.0)
                .saturating_sub(now.duration_since(fire.last_step))
        });
        let shake = (days >= STREAK_HOT_DAYS).then(|| {
            let elapsed = now.duration_since(self.epoch).as_secs_f32();
            Duration::from_secs_f32(SHAKE_STEP_S - elapsed % SHAKE_STEP_S)
        });
        fire.into_iter().chain(shake).min()
    }

    /// The halo's easing: 14% of the way each frame (at once with
    /// reduced motion).
    pub(crate) fn step_halo(&mut self, now: Instant, reduced: bool) {
        let dt = now.duration_since(self.last_frame).as_secs_f32().min(0.1);
        self.last_frame = now;
        if reduced {
            self.halo = self.halo_target;
        } else {
            let k = 1.0 - (1.0 - HALO_EASING).powf(dt * 60.0);
            self.halo += (self.halo_target - self.halo) * k;
            if (self.halo_target - self.halo).abs() < 0.01 {
                self.halo = self.halo_target;
            }
        }
    }

    /// The halo still eases toward its target.
    pub(crate) fn halo_moving(&self) -> bool {
        (self.halo - self.halo_target).abs() > 0.0
    }

    /// The coins count up: a cubic ease-out over 700ms to a new balance; the
    /// value shown and whether it still counts.
    pub(crate) fn count_coins(&mut self, coins: i64, now: Instant, reduced: bool) -> (i64, bool) {
        let value_at = |(from, to, started): (i64, i64, Instant)| {
            let t =
                (now.duration_since(started).as_secs_f32() * 1000.0 / COUNT_DURATION_MS).min(1.0);
            let eased = 1.0 - (1.0 - t).powi(3);
            (
                (from as f32 + (to - from) as f32 * eased).round() as i64,
                t < 1.0,
            )
        };
        match self.coins {
            None => self.coins = Some((coins, coins, now)),
            Some(state) if state.1 != coins => {
                let (current, _) = value_at(state);
                let from = if reduced { coins } else { current };
                self.coins = Some((from, coins, now));
            }
            _ => {}
        }
        value_at(self.coins.unwrap_or((coins, coins, now)))
    }
}

/// The level pill: "Level N", the XP bar with its dotted
/// trail, the XP, and the pointer's halo over it. `pills` reaches the
/// view's Pills; `on_click` makes it a button (the own profile's Missions
/// tab).
pub(crate) fn level_pill<V: 'static>(
    state: &Pills,
    pills: fn(&mut V) -> &mut Pills,
    level: i64,
    xp: i64,
    xp_to_next_level: Option<i64>,
    on_click: Option<fn(&mut V, &mut Context<V>)>,
    cx: &mut Context<V>,
) -> AnyElement {
    let halo = state.halo;
    let (hx, hy) = state.halo_at;
    let cell = state.level_bounds.clone();
    let bounds_for_move = state.level_bounds.clone();
    div()
        .id("gamification-level-pill")
        .relative()
        .h(px(34.))
        .px(px(12.))
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(px(6.))
        .bg(white(0.1))
        .backdrop_blur(px(10.))
        .overflow_hidden()
        .text_size(px(theme::SMALL_SIZE))
        .text_color(hex(theme::MUTED))
        .whitespace_nowrap()
        .on_hover(cx.listener(move |view, hovered: &bool, _, cx| {
            let state = pills(view);
            state.halo_target = if *hovered { 1.0 } else { 0.0 };
            state.last_frame = Instant::now();
            cx.notify();
        }))
        .on_mouse_move(cx.listener(move |view, ev: &MouseMoveEvent, _, cx| {
            if let Some(b) = bounds_for_move.get() {
                pills(view).halo_at = (
                    f32::from(ev.position.x - b.origin.x),
                    f32::from(ev.position.y - b.origin.y),
                );
                cx.notify();
            }
        }))
        // --clickable: focusable as a button, Enter / Space press it on
        // keydown; :focus-visible { outline: 2px solid $muted; offset: 2px }
        .when_some(on_click, |d, on_click| {
            d.cursor_pointer()
                .map(|d| crate::components::focus::keyboard_button_muted(d, 2.))
                .capture_key_down(
                    cx.listener(move |view, ev: &gpui::KeyDownEvent, window, cx| {
                        let key = ev.keystroke.key.as_str();
                        if key == "enter" || key == "space" {
                            // the keyup click would press it a second time
                            window.prevent_default();
                            on_click(view, cx);
                        }
                    }),
                )
                .on_click(cx.listener(move |view, ev: &gpui::ClickEvent, _, cx| {
                    if !ev.is_keyboard() {
                        on_click(view, cx)
                    }
                }))
        })
        .child(
            div()
                .font_weight(FontWeight::BOLD)
                .child(ts_with("level_number", &[("level", level.into())])),
        )
        .child(
            div()
                .w(px(72.))
                .child(xp_bar_trail(xp, xp_to_next_level, halo)),
        )
        .child(match xp_to_next_level {
            None => ts("max_level"),
            Some(total) => ts_with(
                "xp_progress",
                &[("xp", number(xp).into()), ("total", number(total).into())],
            ),
        })
        // the halo's dots, over the pill
        .child(
            canvas(
                move |b, _, _| cell.set(Some(b)),
                move |bounds, _, window, _| {
                    paint_halo(window, bounds, halo, hx, hy);
                },
            )
            .absolute()
            .inset_0(),
        )
        .into_any_element()
}

/// The coins pill (the reward chips float from it); `shop` makes it open
/// /shop.
pub(crate) fn coins_pill(value: i64, total: i64, shop: bool) -> AnyElement {
    div()
        .id("gamification-coins-pill")
        .relative()
        .h(px(34.))
        .pl(px(8.))
        .pr(px(12.))
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(px(6.))
        .bg(white(0.1))
        .backdrop_blur(px(10.))
        .overflow_hidden()
        .text_size(px(theme::SMALL_SIZE))
        .text_color(hex(theme::MUTED))
        .whitespace_nowrap()
        .child(coin_icon(16.))
        .child(
            div()
                .flex()
                .gap(px(4.))
                .child(div().font_weight(FontWeight::BOLD).child(number(value)))
                .child(ts_count("coins_label", total as f64, &[])),
        )
        .child(
            canvas(|b, _, _| effects::set_coins_anchor(b), |_, _, _, _| {})
                .absolute()
                .inset_0(),
        )
        // a button then, with --clickable's outline (2px $muted, offset 2px)
        .when(shop, |d| {
            d.cursor_pointer()
                .map(|d| crate::components::focus::keyboard_button_muted(d, 2.))
                .on_click(|_, _, cx| {
                    crate::shell::navigate("/shop", cx);
                })
        })
        .into_any_element()
}

impl ProfilePage {
    /// The own progress once loaded, else the profile's `progress` and
    /// `loginStreak` (no coins).
    pub(super) fn profile_gamification(&self) -> Option<Shown> {
        if !gamification::enabled() {
            return None;
        }
        if self.is_me()
            && let Some(progress) = gamification::progress()
        {
            let Progress {
                level,
                xp,
                xp_to_next_level,
                coins,
                login_streak,
                ..
            } = progress;
            return Some(Shown {
                level,
                xp,
                xp_to_next_level,
                streak: Some(login_streak),
                coins: Some(coins),
            });
        }
        let profile = self.profile.as_ref()?;
        let level = profile.get("progress").filter(|v| v.is_object())?;
        let field = |k: &str| level.get(k).and_then(Value::as_i64);
        Some(Shown {
            level: field("level")?,
            xp: field("xp").unwrap_or(0),
            xp_to_next_level: field("xpToNextLevel"),
            streak: profile
                .get("loginStreak")
                .filter(|v| v.is_object())
                .and_then(|v| serde_json::from_value(v.clone()).ok()),
            coins: None,
        })
    }

    pub(super) fn render_pills(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let shown = self.profile_gamification()?;
        let me = self.is_me();
        let reduced = reduced_motion();
        let pills = &mut self.pills;
        pills.step_halo(now, reduced);
        let shown_coins = shown
            .coins
            .map(|coins| pills.count_coins(coins, now, reduced));
        // the fire follows the streak and the pill's width
        let days = shown.streak.as_ref().map_or(0, |s| s.current);
        let streak_width = pills
            .streak_bounds
            .get()
            .map_or(0.0, |b| f32::from(b.size.width));
        if days >= STREAK_EMBERS_DAYS && shown.streak.is_some() {
            let stale = pills
                .fire
                .as_ref()
                .is_none_or(|f| f.days != days || (f.width - streak_width).abs() > 0.5);
            if stale {
                pills.fire = Some(Fire::new(days, streak_width));
            } else if !reduced
                && let Some(fire) = pills.fire.as_mut()
                && now.duration_since(fire.last_step).as_secs_f32() * 1000.0 >= FIRE_FRAME_MS
            {
                fire.last_step = now;
                fire.step();
            }
        } else {
            pills.fire = None;
        }
        if pills.halo_moving() || shown_coins.is_some_and(|(_, running)| running) {
            window.request_animation_frame();
            crate::shell::animating();
        }
        fn pills_of(page: &mut ProfilePage) -> &mut Pills {
            &mut page.pills
        }
        fn open_missions(page: &mut ProfilePage, cx: &mut Context<ProfilePage>) {
            page.set_tab(Tab::Missions, cx)
        }
        let level_pill = level_pill(
            &self.pills,
            pills_of,
            shown.level,
            shown.xp,
            shown.xp_to_next_level,
            me.then_some(open_missions as fn(&mut ProfilePage, &mut Context<ProfilePage>)),
            cx,
        );
        let streak_pill = shown
            .streak
            .as_ref()
            .map(|streak| self.streak_pill(streak, now, reduced));
        let coins_pill = shown_coins.map(|(value, _)| {
            coins_pill(
                value,
                shown.coins.unwrap_or(0),
                gamification::shop_enabled(),
            )
        });
        Some(
            div()
                .mt(px(8.))
                .flex()
                .flex_wrap()
                .gap(px(8.))
                .child(level_pill)
                .children(streak_pill)
                .children(coins_pill)
                .into_any_element(),
        )
    }

    /// The streak pill, its flame and the fire above it.
    fn streak_pill(&self, streak: &LoginStreak, now: Instant, reduced: bool) -> AnyElement {
        let days = streak.current;
        let lit = days >= STREAK_FIRE_DAYS;
        let hot = days >= STREAK_HOT_DAYS && !reduced;
        let (background, ..) = fire_palette(days);
        // profile-gamification-pills-combo: steps(2) over 0.9s to
        // translate(0.5px, -0.5px) rotate(-1.5deg) at 50%, so a quarter of the
        // way (0.225s) at a time: none, half, all, half
        let combo = if hot {
            let quarter =
                ((now.duration_since(self.pills.epoch).as_secs_f32() / SHAKE_STEP_S) as u32) % 4;
            match quarter {
                1 | 3 => 0.5,
                2 => 1.0,
                _ => 0.0,
            }
        } else {
            0.0
        };
        let fire = self.pills.fire.as_ref().map(|fire| {
            let cells = fire.cells();
            let (w, h) = (
                fire.columns as f32 * FIRE_CELL,
                fire.rows as f32 * FIRE_CELL,
            );
            let paint = move |glow: Option<Rgba>| {
                let cells = cells.clone();
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        for &(x, y, color) in &cells {
                            window.paint_quad(
                                gpui::PaintQuad::new(Bounds::new(
                                    point(
                                        bounds.origin.x + px(x as f32 * FIRE_CELL),
                                        bounds.origin.y + px(y as f32 * FIRE_CELL),
                                    ),
                                    size(px(FIRE_CELL), px(FIRE_CELL)),
                                ))
                                // drop-shadow follows each cell's alpha
                                .background(
                                    glow.map_or(color, |g| theme::with_alpha(g, color.alpha)),
                                ),
                            );
                        }
                    },
                )
                .absolute()
                .inset_0()
            };
            let glow = days >= STREAK_GLOW_DAYS;
            div()
                .absolute()
                .left_0()
                .bottom_full()
                .w(px(w))
                .h(px(h))
                // the glow: drop-shadow(0 0 4px #ff8a3c cc), (0 0 14px #ff4fa3 66)
                .when(glow, |d| {
                    d.child(
                        div()
                            .absolute()
                            .inset_0()
                            .blur(px(14.))
                            .child(paint(Some(theme::rgba8(255, 79, 163, 0.4)))),
                    )
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .blur(px(4.))
                            .child(paint(Some(theme::rgba8(255, 138, 60, 0.8)))),
                    )
                })
                .child(paint(None))
        });
        let cell = self.pills.streak_bounds.clone();
        let step = (!reduced)
            .then(|| self.pills.next_step(days, now))
            .flatten()
            .map(|delay| StreakStep {
                delay,
                fire: self
                    .pills
                    .fire
                    .as_ref()
                    .map(|fire| (fire.width, fire.rows as f32 * FIRE_CELL)),
                waits: self.pills.step_waits.clone(),
            });
        let pill = div()
            .id("profile-streak-pill")
            .relative()
            .h(px(34.))
            .pl(px(8.))
            .pr(px(12.))
            .flex()
            .items_center()
            .gap(px(8.))
            .map(|d| {
                if lit {
                    d.rounded_b(px(6.)).bg(background)
                } else {
                    d.rounded(px(6.)).bg(white(0.1))
                }
            })
            .backdrop_blur(px(10.))
            .text_size(px(theme::SMALL_SIZE))
            .text_color(hex(theme::MUTED))
            .whitespace_nowrap()
            .children(fire)
            .child(flame_icon(days, 12.))
            .child(
                div()
                    .relative()
                    .when(combo > 0.0, |d| {
                        d.transform(
                            gpui::ElementTransform::translate(px(0.5 * combo), px(-0.5 * combo))
                                .then_rotate_degrees(-1.5 * combo),
                        )
                    })
                    .font_weight(FontWeight::BOLD)
                    .child(ts_count("streak_days", days as f64, &[])),
            )
            .child(
                canvas(
                    move |b, _, _| cell.set(Some(b)),
                    move |bounds, _, window, cx| {
                        if let Some(step) = step {
                            step.schedule(bounds, window, cx);
                        }
                    },
                )
                .absolute()
                .inset_0(),
            );
        let title: SharedString = ts_count(
            "streak_tooltip",
            days as f64,
            &[("record", streak.record.into())],
        );
        crate::components::title_tip::title(pill, title).into_any_element()
    }
}

/// The halo's paint: 3px dots every 4px, dithered by the distance to
/// the pointer (rgba(240, 241, 247, alpha), `mix-blend-mode: screen`).
fn paint_halo(window: &mut Window, bounds: Bounds<Pixels>, amount: f32, px_: f32, py_: f32) {
    if amount <= 0.0 {
        return;
    }
    let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let radius = HALO_MIN_RADIUS.max(w.min(h) * 0.9);
    let color = theme::rgba8(240, 241, 247, LEVEL_PILL_HALO_ALPHA);
    let mut y = 0.0;
    while y < h {
        let mut x = 0.0;
        while x < w {
            let distance = (x + HALO_CELL / 2.0 - px_).hypot(y + HALO_CELL / 2.0 - py_);
            let strength = (1.0 - distance / radius).max(0.0) * amount;
            let threshold =
                BAYER_4X4[((y / HALO_CELL) as usize) % 4][((x / HALO_CELL) as usize) % 4] as f32;
            if strength > 0.0 && threshold < strength * 16.0 * 0.85 {
                window.paint_quad(
                    gpui::PaintQuad::new(Bounds::new(
                        point(bounds.origin.x + px(x), bounds.origin.y + px(y)),
                        size(px(HALO_CELL - 1.0), px(HALO_CELL - 1.0)),
                    ))
                    .background(color),
                );
            }
            x += HALO_CELL;
        }
        y += HALO_CELL;
    }
}

impl ProfilePage {
    /// The hero's Shop button (own profile, GAMIFICATION and
    /// GAMIFICATION_SHOP on): an outline profile button with the coin.
    pub(super) fn shop_button(&self) -> Option<AnyElement> {
        if !self.is_me() || !gamification::shop_enabled() {
            return None;
        }
        Some(
            super::hero::profile_button(
                "profile-shop",
                super::hero::Kind::Outline,
                None,
                ts("shop"),
                !self.busy,
            )
            .child(div().absolute().left(px(17.)).child(coin_icon(16.)))
            .pl(px(17. + 16. + 8.))
            .on_click(|_, _, cx| crate::shell::navigate("/shop", cx))
            .into_any_element(),
        )
    }
}
