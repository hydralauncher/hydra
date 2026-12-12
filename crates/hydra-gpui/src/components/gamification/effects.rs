//! Reward effects: confetti (130 pieces thrown up from a point, falling and
//! fading out over 2.6s) and reward chips (+XP and +coins rising from the
//! coins pill), drawn in a window layer over the toasts, the chips over the
//! confetti. Neither shows with reduced motion.

use std::cell::Cell;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, AppContext, Bounds, Context, Entity, FontWeight, Global, IntoElement,
    ParentElement, PathBuilder, Pixels, Render, Rgba, SharedString, Styled, Window, canvas, div,
    point, prelude::FluentBuilder, px,
};
use hydra_core::gamification::{PALETTE_COIN, ramp_color};

use super::{art, pixel_art, reduced_motion};
use crate::theme::{self, hex};

const CONFETTI_PIECES: usize = 130;
const CONFETTI_SCALE: f32 = 0.36;
const CONFETTI_SPEED: f32 = 1.15;
const CONFETTI_END: f32 = 2.6;
const FLOAT_LIFETIME_MS: f32 = 1400.0;

struct Piece {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    w: f32,
    h: f32,
    color: Rgba,
    rotation: f32,
    spin: f32,
    flip: f32,
    delay: f32,
}

struct Burst {
    pieces: Vec<Piece>,
    started: Instant,
}

struct Float {
    /// the chip's center x and top, in window coordinates
    x: f32,
    y: f32,
    text: SharedString,
    coin: bool,
    delay_ms: f32,
    started: Instant,
}

pub struct Effects {
    bursts: Vec<Burst>,
    floats: Vec<Float>,
}

struct EffectsGlobal(Entity<Effects>);

impl Global for EffectsGlobal {}

pub fn install(cx: &mut App) -> Entity<Effects> {
    let entity = cx.new(|_| Effects {
        bursts: Vec::new(),
        floats: Vec::new(),
    });
    cx.set_global(EffectsGlobal(entity.clone()));
    entity
}

/// The layer the shell draws over the window (None until something plays).
pub fn entity(cx: &App) -> Option<Entity<Effects>> {
    cx.try_global::<EffectsGlobal>()
        .map(|g| g.0.clone())
        .filter(|e| {
            let e = e.read(cx);
            !e.bursts.is_empty() || !e.floats.is_empty()
        })
}

thread_local! {
    /// The coins pill's bounds as last painted, and when.
    static COINS_ANCHOR: Cell<Option<(Bounds<Pixels>, Instant)>> = const { Cell::new(None) };
    static SEED: Cell<u64> = const { Cell::new(0) };
}

/// The coins pill registers its bounds as it paints.
pub fn set_coins_anchor(bounds: Bounds<Pixels>) {
    COINS_ANCHOR.with(|a| a.set(Some((bounds, Instant::now()))));
}

/// The coins pill if it was on screen a moment ago.
fn coins_anchor() -> Option<Bounds<Pixels>> {
    COINS_ANCHOR
        .with(Cell::get)
        .filter(|(_, at)| at.elapsed() < Duration::from_millis(500))
        .map(|(b, _)| b)
}

/// A random number in 0..1: xorshift seeded from the clock.
fn random() -> f32 {
    SEED.with(|s| {
        let mut x = s.get();
        if x == 0 {
            x = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0x9e37_79b9_7f4a_7c15, |d| d.as_nanos() as u64)
                | 1;
        }
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        s.set(x);
        (x >> 40) as f32 / (1u64 << 24) as f32
    })
}

/// Confetti from the center of `origin` (window coordinates).
pub fn launch_confetti(origin: Bounds<Pixels>, cx: &mut App) {
    if reduced_motion() {
        return;
    }
    let Some(effects) = cx.try_global::<EffectsGlobal>().map(|g| g.0.clone()) else {
        return;
    };
    let mut palette: Vec<Rgba> = [0.0, 0.17, 0.33, 0.5, 0.67, 0.83, 1.0]
        .iter()
        .map(|f| hex(ramp_color(*f)))
        .collect();
    palette.push(hex(0xffffff));
    let origin_x = f32::from(origin.origin.x) + f32::from(origin.size.width) / 2.0;
    let origin_y = f32::from(origin.origin.y) + f32::from(origin.size.height) / 2.0;
    let scale = CONFETTI_SCALE;
    let pieces = (0..CONFETTI_PIECES)
        .map(|index| {
            let side = if index % 2 == 1 { 1.0 } else { -1.0 };
            let angle = (-90.0 + side * (18.0 + random() * 55.0)).to_radians();
            let speed = (1500.0 + random() * 1700.0) * scale;
            Piece {
                x: origin_x + side * random() * 30.0,
                y: origin_y,
                vx: angle.cos() * speed * (0.55 + random() * 0.6),
                vy: angle.sin() * speed,
                w: (12.0 + random() * 16.0) * scale * 1.3,
                h: (8.0 + random() * 24.0) * scale * 1.3,
                color: palette[index % palette.len()],
                // 6.28 on purpose, not TAU
                #[allow(clippy::approx_constant)]
                rotation: random() * 6.28,
                spin: (random() - 0.5) * 14.0,
                flip: 2.0 + random() * 5.0,
                delay: random() * 0.12,
            }
        })
        .collect();
    effects.update(cx, |effects, cx| {
        effects.bursts.push(Burst {
            pieces,
            started: Instant::now(),
        });
        cx.notify();
    });
    cx.refresh_windows();
}

/// "+N XP" and the coin with "+N" rising from `anchor`.
pub fn float_reward_chips(anchor: Option<Bounds<Pixels>>, xp: i64, coins: i64, cx: &mut App) {
    let Some(anchor) = anchor else {
        return;
    };
    if reduced_motion() {
        return;
    }
    let Some(effects) = cx.try_global::<EffectsGlobal>().map(|g| g.0.clone()) else {
        return;
    };
    let x = f32::from(anchor.origin.x) + f32::from(anchor.size.width) / 2.0;
    let y = f32::from(anchor.origin.y);
    let now = Instant::now();
    effects.update(cx, |effects, cx| {
        if xp != 0 {
            effects.floats.push(Float {
                x: x - 26.0,
                y,
                text: format!("+{xp} XP").into(),
                coin: false,
                delay_ms: 0.0,
                started: now,
            });
        }
        if coins != 0 {
            effects.floats.push(Float {
                x: x + 26.0,
                y,
                text: format!("+{coins}").into(),
                coin: true,
                delay_ms: 120.0,
                started: now,
            });
        }
        cx.notify();
    });
    cx.refresh_windows();
}

/// Confetti from the claim button, chips from the coins pill.
pub fn celebrate_reward(origin: Option<Bounds<Pixels>>, xp: i64, coins: i64, cx: &mut App) {
    if let Some(origin) = origin {
        launch_confetti(origin, cx);
    }
    float_reward_chips(coins_anchor(), xp, coins, cx);
}

/// The coin, inverted.
fn inverted_coin() -> AnyElement {
    let colors = super::shaded(PALETTE_COIN)
        .into_iter()
        .map(|(c, color)| {
            (
                c,
                Rgba::new(
                    1.0 - color.red,
                    1.0 - color.green,
                    1.0 - color.blue,
                    color.alpha,
                ),
            )
        })
        .collect();
    pixel_art(art::COIN_ROWS, colors, 16.0)
}

/// A chip's float: opacity 0 -> 1 by 15% -> 0, translateY 8 -> -56
/// (cubic-bezier(0.33, 1, 0.68, 1) per keyframe segment).
fn float_frame(t: f32) -> (f32, f32) {
    let ease = |t: f32| theme::cubic_bezier(0.33, 1.0, 0.68, 1.0, t);
    let opacity = if t < 0.15 {
        ease(t / 0.15)
    } else {
        1.0 - ease((t - 0.15) / 0.85)
    };
    (opacity, 8.0 + (-56.0 - 8.0) * ease(t))
}

impl Render for Effects {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        self.bursts.retain(|b| {
            now.duration_since(b.started).as_secs_f32() * CONFETTI_SPEED < CONFETTI_END
        });
        self.floats.retain(|f| {
            (now.duration_since(f.started).as_secs_f32() * 1000.0) < FLOAT_LIFETIME_MS + f.delay_ms
        });
        if !self.bursts.is_empty() || !self.floats.is_empty() {
            window.request_animation_frame();
            crate::shell::animating();
        }
        let height = f32::from(window.viewport_size().height);
        // the pieces this frame: (center, half extents rotated, color)
        let mut quads: Vec<([gpui::Point<Pixels>; 4], Rgba)> = Vec::new();
        for burst in &self.bursts {
            let elapsed = now.duration_since(burst.started).as_secs_f32() * CONFETTI_SPEED;
            let scale = CONFETTI_SCALE;
            for piece in &burst.pieces {
                let t = elapsed - piece.delay;
                if t < 0.0 {
                    continue;
                }
                let drag = (-2.2 * t).exp();
                let x = piece.x
                    + piece.vx * (1.0 - drag) / 2.2
                    + (t * piece.flip).sin() * 30.0 * scale * t;
                let y = piece.y + piece.vy * (1.0 - drag) / 2.2 + 520.0 * scale * t * t;
                let alpha = (t * 12.0).min(1.0) * (1.0 - ((elapsed - 1.9) / 0.7).max(0.0));
                if alpha <= 0.0 || y > height + 20.0 {
                    continue;
                }
                // translate, rotate, then scale(1, cos(t * flip * 1.6))
                let angle = piece.rotation + piece.spin * t;
                let squash = (t * piece.flip * 1.6).cos();
                let (sin, cos) = angle.sin_cos();
                let corner = |cx_: f32, cy_: f32| {
                    let (lx, ly) = (cx_, cy_ * squash);
                    point(px(x + lx * cos - ly * sin), px(y + lx * sin + ly * cos))
                };
                let (hw, hh) = (piece.w / 2.0, piece.h / 2.0);
                quads.push((
                    [
                        corner(-hw, -hh),
                        corner(hw, -hh),
                        corner(hw, hh),
                        corner(-hw, hh),
                    ],
                    theme::with_alpha(piece.color, alpha),
                ));
            }
        }
        let confetti = canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                for (corners, color) in &quads {
                    let mut path = PathBuilder::fill();
                    path.add_polygon(corners, true);
                    if let Ok(path) = path.build() {
                        window.paint_path(path, *color);
                    }
                }
            },
        )
        .absolute()
        .inset_0();
        let floats = self.floats.iter().filter_map(|f| {
            let ms = now.duration_since(f.started).as_secs_f32() * 1000.0 - f.delay_ms;
            // the chip waits unseen (opacity 0) for its delay
            if ms < 0.0 {
                return None;
            }
            let (opacity, dy) = float_frame((ms / 1200.0).min(1.0));
            Some(
                div()
                    .absolute()
                    .left(px(f.x))
                    .top(px(f.y + dy))
                    .w(px(0.))
                    .flex()
                    .justify_center()
                    .opacity(opacity)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .px(px(8.))
                            .py(px(4.))
                            .rounded(px(6.))
                            .bg(hex(theme::MUTED))
                            .text_color(hex(theme::DARK_BACKGROUND))
                            .text_size(px(theme::SMALL_SIZE))
                            .font_weight(FontWeight::BOLD)
                            .whitespace_nowrap()
                            .when(f.coin, |d| d.child(inverted_coin()))
                            .child(f.text.clone()),
                    ),
            )
        });
        div()
            .size_full()
            .relative()
            .child(confetti)
            .children(floats)
    }
}
