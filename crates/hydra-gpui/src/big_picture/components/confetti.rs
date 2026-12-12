//! Confetti with `canvas-confetti`'s physics, stepped at 60 ticks a
//! second, its default colours and its square / circle shapes, drawn on a
//! layer covering the window under the toast. The toast host fires none
//! under reduced motion.

use std::f32::consts::PI;
use std::time::Instant;

use gpui::{AnyElement, IntoElement, PathBuilder, Styled, canvas, point, px};

/// canvas-confetti's `colors`
const COLORS: [(u8, u8, u8); 7] = [
    (0x26, 0xcc, 0xff),
    (0xa2, 0x5a, 0xfd),
    (0xff, 0x5e, 0x7e),
    (0x88, 0xff, 0x5a),
    (0xfc, 0xff, 0x42),
    (0xff, 0xa6, 0x2d),
    (0xff, 0x36, 0xff),
];
/// One tick a frame, at most 60 a second (1000 / 60, floored).
const TICK_MS: f32 = 16.;
/// A burst's ticks the frame catches up at most (a stalled frame).
const MAX_CATCH_UP: u32 = 6;

/// The options `fire` takes (the ones the toast sets; `decay` 0.9).
#[derive(Clone, Copy, Debug)]
pub struct Fire {
    pub particle_count: usize,
    pub angle: f32,
    pub spread: f32,
    pub start_velocity: f32,
    pub ticks: u32,
    pub gravity: f32,
    pub drift: f32,
    pub scalar: f32,
    /// `origin`, in window pixels
    pub x: f32,
    pub y: f32,
}

struct Fetti {
    x: f32,
    y: f32,
    wobble: f32,
    wobble_speed: f32,
    velocity: f32,
    angle_2d: f32,
    tilt_angle: f32,
    color: (u8, u8, u8),
    circle: bool,
    tick: u32,
    total_ticks: u32,
    decay: f32,
    drift: f32,
    random: f32,
    tilt_sin: f32,
    tilt_cos: f32,
    wobble_x: f32,
    wobble_y: f32,
    gravity: f32,
    scalar: f32,
    /// `1 - progress` as last drawn
    alpha: f32,
}

#[derive(Default)]
pub struct Confetti {
    fetti: Vec<Fetti>,
    /// The last tick's time.
    ticked: Option<Instant>,
    /// Bursts waiting for their time.
    pending: Vec<(Instant, Fire)>,
    seed: u64,
}

impl Confetti {
    fn random(&mut self) -> f32 {
        let mut x = self.seed;
        if x == 0 {
            x = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0x9e37_79b9_7f4a_7c15, |d| d.as_nanos() as u64)
                | 1;
        }
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.seed = x;
        (x >> 40) as f32 / (1u64 << 24) as f32
    }

    /// Fires a burst at `at` (now, or later).
    pub fn fire_at(&mut self, at: Instant, options: Fire) {
        self.pending.push((at, options));
    }

    fn fire(&mut self, o: Fire) {
        let rad_angle = o.angle * (PI / 180.);
        let rad_spread = o.spread * (PI / 180.);
        for index in 0..o.particle_count {
            let wobble = self.random() * 10.;
            let wobble_speed = (self.random() * 0.1 + 0.05).min(0.11);
            let velocity = o.start_velocity * 0.5 + self.random() * o.start_velocity;
            let angle_2d = -rad_angle + (0.5 * rad_spread - self.random() * rad_spread);
            let tilt_angle = (self.random() * (0.75 - 0.25) + 0.25) * PI;
            // a square or a circle, one chance in two
            let circle = self.random() >= 0.5;
            let random = self.random() + 2.;
            self.fetti.push(Fetti {
                x: o.x,
                y: o.y,
                wobble,
                wobble_speed,
                velocity,
                angle_2d,
                tilt_angle,
                color: COLORS[index % COLORS.len()],
                circle,
                tick: 0,
                total_ticks: o.ticks,
                decay: 0.9,
                drift: o.drift,
                random,
                tilt_sin: 0.,
                tilt_cos: 0.,
                wobble_x: 0.,
                wobble_y: 0.,
                gravity: o.gravity * 3.,
                scalar: o.scalar,
                alpha: 1.,
            });
        }
    }

    /// Moves every piece one tick; the finished ones go.
    fn tick(&mut self) {
        let mut fetti = std::mem::take(&mut self.fetti);
        for f in &mut fetti {
            f.x += f.angle_2d.cos() * f.velocity + f.drift;
            f.y += f.angle_2d.sin() * f.velocity + f.gravity;
            f.velocity *= f.decay;
            f.wobble += f.wobble_speed;
            f.wobble_x = f.x + 10. * f.scalar * f.wobble.cos();
            f.wobble_y = f.y + 10. * f.scalar * f.wobble.sin();
            f.tilt_angle += 0.1;
            f.tilt_sin = f.tilt_angle.sin();
            f.tilt_cos = f.tilt_angle.cos();
            f.random = self.random() + 2.;
            f.alpha = 1. - f.tick as f32 / f.total_ticks as f32;
            f.tick += 1;
        }
        self.fetti = fetti;
    }

    /// The pieces as this frame draws them (None when nothing is left).
    pub fn render(&mut self, now: Instant) -> Option<AnyElement> {
        let due: Vec<Fire> = {
            let (ready, waiting): (Vec<_>, Vec<_>) =
                self.pending.drain(..).partition(|(at, _)| *at <= now);
            self.pending = waiting;
            ready.into_iter().map(|(_, fire)| fire).collect()
        };
        for fire in due {
            if self.fetti.is_empty() {
                self.ticked = None;
            }
            self.fire(fire);
        }
        if self.fetti.is_empty() {
            self.ticked = None;
            return None;
        }
        // the first frame draws the first tick; later ones catch up
        let ticks = match self.ticked {
            None => 1,
            Some(at) => {
                let elapsed = now.saturating_duration_since(at).as_secs_f32() * 1000.;
                ((elapsed / TICK_MS) as u32).min(MAX_CATCH_UP)
            }
        };
        if ticks > 0 {
            for _ in 0..ticks {
                // the ones whose last tick was drawn go
                self.fetti.retain(|f| f.tick < f.total_ticks);
                self.tick();
            }
            self.ticked = Some(now);
        }
        let shapes: Vec<(Vec<gpui::Point<gpui::Pixels>>, gpui::Rgba)> = self
            .fetti
            .iter()
            .filter(|f| f.alpha > 0.)
            .map(|f| {
                let x1 = f.x + f.random * f.tilt_cos;
                let y1 = f.y + f.random * f.tilt_sin;
                let x2 = f.wobble_x + f.random * f.tilt_cos;
                let y2 = f.wobble_y + f.random * f.tilt_sin;
                let points = if f.circle {
                    // ellipse(x, y, |x2 - x1| * .6, |y2 - y1| * .6, PI / 10 * wobble)
                    let (rx, ry) = ((x2 - x1).abs() * 0.6, (y2 - y1).abs() * 0.6);
                    let rotation = PI / 10. * f.wobble;
                    let (sin, cos) = rotation.sin_cos();
                    (0..20)
                        .map(|i| {
                            let a = i as f32 / 20. * 2. * PI;
                            let (ex, ey) = (rx * a.cos(), ry * a.sin());
                            point(px(f.x + ex * cos - ey * sin), px(f.y + ex * sin + ey * cos))
                        })
                        .collect()
                } else {
                    vec![
                        point(px(f.x.floor()), px(f.y.floor())),
                        point(px(f.wobble_x.floor()), px(y1.floor())),
                        point(px(x2.floor()), px(y2.floor())),
                        point(px(x1.floor()), px(f.wobble_y.floor())),
                    ]
                };
                let (r, g, b) = f.color;
                (points, crate::big_picture::theme::rgba8(r, g, b, f.alpha))
            })
            .collect();
        Some(
            canvas(
                |_, _, _| {},
                move |_, _, window, _| {
                    window.request_animation_frame();
                    for (points, color) in &shapes {
                        let mut path = PathBuilder::fill();
                        path.add_polygon(points, true);
                        if let Ok(path) = path.build() {
                            window.paint_path(path, *color);
                        }
                    }
                },
            )
            .absolute()
            .inset_0()
            .into_any_element(),
        )
    }
}
