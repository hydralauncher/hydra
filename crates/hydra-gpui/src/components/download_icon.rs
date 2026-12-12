//! The Downloads menu icon. Idle, the plain download arrow. While games
//! download, the tray fades out, the arrow shrinks into a ring that shows
//! the current game's progress, and the ring splits into one step per
//! queued game (up to 5). Paused, the arrow gives way to two bars;
//! preparing, a quarter arc spins. Every part is always drawn and only
//! moves, fades and resizes (0.35s cubic-bezier(.2,.8,.2,1) morphs, 0.25s
//! fades, 0.4s steps, 0.6s progress). When a download lands, the icon
//! squashes and rebounds (560ms) and its row flashes (1s).

use std::cell::Cell;
use std::f32::consts::{PI, TAU};
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    Bounds, IntoElement, PathBuilder, PathStyle, Pixels, Rgba, StrokeOptions, Styled, Window,
    canvas, point, px,
};
use lyon::tessellation::{LineCap, LineJoin};

use crate::services::download_indicator::{IndicatorState, Phase};
use crate::theme::{self, Tween, ease, white};

const RING_RADIUS: f32 = 7.0;
const RING_LENGTH: f32 = 2.0 * PI * RING_RADIUS;
const STEP_GAP: f32 = 2.5;
const MAX_STEPS: usize = 5;
const SPINNER_LENGTH: f32 = RING_LENGTH * 0.25;
const CATCH_MS: f32 = 560.0;
pub const FLASH_MS: f32 = 1000.0;

fn morph(t: f32) -> f32 {
    theme::cubic_bezier(0.2, 0.8, 0.2, 1.0, t)
}

fn ease_out(t: f32) -> f32 {
    theme::cubic_bezier(0.0, 0.0, 0.58, 1.0, t)
}

/// A flag's transform (0.35s morph) and its opacity (0.25s ease).
struct Flag {
    on: bool,
    shape: Tween,
    fade: Tween,
}

impl Flag {
    fn new() -> Self {
        Flag {
            on: false,
            shape: Tween::new(0.0, 350.0, morph),
            fade: Tween::new(0.0, 250.0, ease),
        }
    }

    fn set(&mut self, on: bool, now: Instant) {
        if self.on != on {
            self.on = on;
            let v = if on { 1.0 } else { 0.0 };
            self.shape.set(v, now);
            self.fade.set(v, now);
        }
    }

    fn running(&self, now: Instant) -> bool {
        self.shape.running(now) || self.fade.running(now)
    }
}

/// The icon's transitions, kept by the sidebar.
pub struct DownloadIcon {
    applied: Option<IndicatorState>,
    /// The last non-idle look (the ring fades out as it was).
    shown: IndicatorState,
    active: Flag,
    stepped: Flag,
    paused: Flag,
    preparing: Flag,
    /// extracting and not stepped: the track turns dashed
    extracting: Flag,
    has_progress: Flag,
    progress: Tween,
    step_len: Tween,
    steps: usize,
    step_fades: [Tween; MAX_STEPS],
    /// The spinner's angle keeps going while it fades out.
    spin_started: Instant,
    pub bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl DownloadIcon {
    pub fn new(target: Rc<Cell<Option<Bounds<Pixels>>>>) -> Self {
        DownloadIcon {
            applied: None,
            shown: crate::services::download_indicator::IDLE,
            active: Flag::new(),
            stepped: Flag::new(),
            paused: Flag::new(),
            preparing: Flag::new(),
            extracting: Flag::new(),
            has_progress: Flag::new(),
            progress: Tween::new(0.0, 600.0, ease_out),
            step_len: Tween::new(0.0, 400.0, ease),
            steps: 0,
            step_fades: std::array::from_fn(|_| Tween::new(0.0, 250.0, ease)),
            spin_started: Instant::now(),
            bounds: target,
        }
    }

    /// Move the transitions toward `state`.
    pub fn apply(&mut self, state: IndicatorState, now: Instant) {
        if self.applied == Some(state) {
            return;
        }
        let first = self.applied.is_none();
        self.applied = Some(state);
        let active = state.phase != Phase::Idle;
        if active {
            self.shown = state;
        }
        let shown = self.shown;
        let steps = shown.games.min(MAX_STEPS);
        let stepped = steps >= 2;
        let step_len = RING_LENGTH / steps.max(1) as f32 - STEP_GAP;
        let progress = (if stepped { step_len } else { RING_LENGTH })
            * shown.progress.unwrap_or(0.0).clamp(0.0, 1.0) as f32;
        let has_progress = shown.progress.is_some() && progress > 0.0;
        self.active.set(active, now);
        self.stepped.set(active && stepped, now);
        self.paused.set(state.phase == Phase::Paused, now);
        if state.phase == Phase::Preparing && !self.preparing.on {
            self.spin_started = now;
        }
        self.preparing.set(state.phase == Phase::Preparing, now);
        self.extracting
            .set(state.phase == Phase::Extracting && !stepped, now);
        self.has_progress.set(has_progress, now);
        self.progress.set(progress, now);
        self.step_len.set(if stepped { step_len } else { 0.0 }, now);
        self.steps = steps;
        for (i, fade) in self.step_fades.iter_mut().enumerate() {
            fade.set(if stepped && i < steps { 1.0 } else { 0.0 }, now);
        }
        if first {
            // the first look shows as it is, without transitions
            for t in [
                &mut self.active,
                &mut self.stepped,
                &mut self.paused,
                &mut self.preparing,
                &mut self.extracting,
                &mut self.has_progress,
            ] {
                let v = if t.on { 1.0 } else { 0.0 };
                t.shape.jump(v);
                t.fade.jump(v);
            }
            self.progress.jump(progress);
            self.step_len.jump(if stepped { step_len } else { 0.0 });
            for f in &mut self.step_fades {
                let v = f.target();
                f.jump(v);
            }
        }
    }

    pub fn running(&self, now: Instant, landed_at: Option<Instant>) -> bool {
        self.active.running(now)
            || self.stepped.running(now)
            || self.paused.running(now)
            || self.preparing.on
            || self.preparing.running(now)
            || self.extracting.running(now)
            || self.has_progress.running(now)
            || self.progress.running(now)
            || self.step_len.running(now)
            || self.step_fades.iter().any(|f| f.running(now))
            || landed_at.is_some_and(|at| now.duration_since(at).as_secs_f32() * 1000.0 < FLASH_MS)
    }

    /// The 16px icon in `color`; `landed_at` plays the catch.
    pub fn element(
        &self,
        color: Rgba,
        now: Instant,
        landed_at: Option<Instant>,
    ) -> impl IntoElement {
        let v = |t: &Tween| t.value(now);
        let a = v(&self.active.shape);
        let af = v(&self.active.fade);
        let sf = v(&self.stepped.fade);
        let p = v(&self.paused.shape);
        let pf = v(&self.paused.fade);
        let prf = v(&self.preparing.fade);
        let exf = v(&self.extracting.fade);
        let hpf = v(&self.has_progress.fade);
        let progress = v(&self.progress);
        let step_len = v(&self.step_len);
        let steps = self.steps.max(1);
        let step_alpha: Vec<f32> = self.step_fades.iter().map(|f| f.value(now)).collect();
        let spin = (now.duration_since(self.spin_started).as_secs_f32() / 0.9).fract() * TAU;
        let stepped_cap = self.stepped.on;
        let (catch_dy, catch_sx, catch_sy) = landed_at
            .map(|at| catch(now.duration_since(at).as_secs_f32() * 1000.0 / CATCH_MS))
            .unwrap_or((0.0, 1.0, 1.0));
        let bounds_cell = self.bounds.clone();
        canvas(
            move |b, _, _| bounds_cell.set(Some(b)),
            move |b, _, window, _| {
                let o = b.origin;
                // the catch squashes the whole icon about its center
                let map = |x: f32, y: f32| {
                    point(
                        o.x + px(8.0 + (x - 8.0) * catch_sx),
                        o.y + px(8.0 + (y - 8.0) * catch_sy + catch_dy),
                    )
                };
                let stroke = |width: f32, round: bool| {
                    PathBuilder::stroke(px(width)).with_style(PathStyle::Stroke(
                        StrokeOptions::default()
                            .with_line_width(width)
                            .with_line_cap(if round { LineCap::Round } else { LineCap::Butt })
                            .with_line_join(LineJoin::Round),
                    ))
                };
                let paint = |window: &mut Window, path: PathBuilder, c: Rgba, alpha: f32| {
                    if alpha <= 0.002 {
                        return;
                    }
                    if let Ok(path) = path.build() {
                        window.paint_path(path, theme::with_alpha(c, c.alpha * alpha));
                    }
                };
                // ---- tray: fades, drops 1px and shrinks to .8 about its center
                {
                    let (cx_, cy_) = (8.0, 11.5);
                    let s = 1.0 - 0.2 * a;
                    let ty = 1.0 * a;
                    let t = |x: f32, y: f32| map(cx_ + (x - cx_) * s, cy_ + (y - cy_) * s + ty);
                    let mut path = stroke(1.5, true);
                    path.move_to(t(1.75, 9.75));
                    path.line_to(t(1.75, 12.25));
                    path.cubic_bezier_to(t(2.75, 13.25), t(1.75, 12.802), t(2.198, 13.25));
                    path.line_to(t(13.25, 13.25));
                    path.cubic_bezier_to(t(14.25, 12.25), t(13.802, 13.25), t(14.25, 12.802));
                    path.line_to(t(14.25, 9.75));
                    paint(window, path, color, 1.0 - af);
                }
                // ---- arrow: shrinks into the ring (.7), gone when paused (.35)
                {
                    let (cx_, cy_) = (8.0, 5.75);
                    let s = 1.0 - 0.3 * a - 0.35 * p;
                    let ty = 1.875 * a.max(p);
                    let t = |x: f32, y: f32| map(cx_ + (x - cx_) * s, cy_ + (y - cy_) * s + ty);
                    let mut path = stroke(1.5, true);
                    path.move_to(t(8.0, 2.0));
                    path.line_to(t(8.0, 9.5));
                    path.move_to(t(4.75, 6.25));
                    path.line_to(t(8.0, 9.5));
                    path.line_to(t(11.25, 6.25));
                    paint(window, path, color, (1.0 - pf) * (1.0 - 0.4 * prf));
                }
                // ---- pause bars
                {
                    let s = 0.5 + 0.5 * p;
                    let t = |x: f32, y: f32| map(8.0 + (x - 8.0) * s, 8.0 + (y - 8.0) * s);
                    let mut path = stroke(1.5, true);
                    path.move_to(t(6.5, 5.5));
                    path.line_to(t(6.5, 10.5));
                    path.move_to(t(9.5, 5.5));
                    path.line_to(t(9.5, 10.5));
                    paint(window, path, color, 0.6 * pf);
                }
                // ---- the ring: rotate(-90deg) scale(.6 -> 1), half opacity paused
                let ring_alpha = af * (1.0 - 0.5 * pf);
                if ring_alpha > 0.002 {
                    let scale = 0.6 + 0.4 * a;
                    let r = RING_RADIUS * scale;
                    let width = 1.5 * scale;
                    // an arc along the ring from `start` (path length from the
                    // top, clockwise) for `len`
                    let arc = |start: f32, len: f32, round: bool, extra: f32| {
                        let mut path = stroke(width, round);
                        let a0 = start / RING_LENGTH * TAU - PI / 2.0 + extra;
                        let sweep = (len / RING_LENGTH * TAU).min(TAU);
                        let n = ((sweep / TAU) * 64.0).ceil().max(2.0) as usize;
                        for k in 0..=n {
                            let ang = a0 + sweep * k as f32 / n as f32;
                            let pt = map(8.0 + r * ang.cos(), 8.0 + r * ang.sin());
                            if k == 0 {
                                path.move_to(pt);
                            } else {
                                path.line_to(pt);
                            }
                        }
                        path
                    };
                    let track = white(0.16);
                    // solid track (hidden stepped, dashed while extracting)
                    paint(
                        window,
                        arc(0.0, RING_LENGTH, false, 0.0),
                        track,
                        ring_alpha * (1.0 - sf) * (1.0 - exf),
                    );
                    // dashed track: 1.54 on, 2.13 off
                    if exf > 0.002 {
                        let mut at = 0.0;
                        while at < RING_LENGTH {
                            let len = 1.54f32.min(RING_LENGTH - at);
                            paint(
                                window,
                                arc(at * scale / scale, len, false, 0.0),
                                track,
                                ring_alpha * exf,
                            );
                            at += 1.54 + 2.13;
                        }
                    }
                    // the steps, one per queued game
                    for (i, alpha) in step_alpha.iter().enumerate() {
                        if *alpha > 0.002 && step_len > 0.01 {
                            let start = i as f32 * RING_LENGTH / steps as f32;
                            paint(
                                window,
                                arc(start, step_len, false, 0.0),
                                white(0.26),
                                ring_alpha * alpha,
                            );
                        }
                    }
                    // the current game's progress
                    if progress > 0.01 {
                        paint(
                            window,
                            arc(0.0, progress, !stepped_cap, 0.0),
                            color,
                            ring_alpha * hpf,
                        );
                    }
                    // the preparing spinner: a quarter arc, 0.9s a turn
                    if prf > 0.002 {
                        paint(
                            window,
                            arc(0.0, SPINNER_LENGTH, true, spin),
                            color,
                            ring_alpha * prf,
                        );
                    }
                }
            },
        )
        .size(px(16.))
        .flex_none()
    }
}

/// The landing squash's keyframes at `t` (0..1): (translateY, scaleX,
/// scaleY), each segment eased cubic-bezier(0.3, 0.7, 0.4, 1).
fn catch(t: f32) -> (f32, f32, f32) {
    const FRAMES: [(f32, f32, f32, f32); 5] = [
        (0.0, 0.0, 1.0, 1.0),
        (0.14, 1.0, 1.12, 0.82),
        (0.4, -0.5, 1.16, 1.24),
        (0.68, 0.0, 0.96, 0.96),
        (1.0, 0.0, 1.0, 1.0),
    ];
    if !(0.0..1.0).contains(&t) {
        return (0.0, 1.0, 1.0);
    }
    for w in FRAMES.windows(2) {
        let (a, b) = (w[0], w[1]);
        if t <= b.0 {
            let local = (t - a.0) / (b.0 - a.0);
            let e = if b.0 < 1.0 || a.0 < 0.68 {
                theme::cubic_bezier(0.3, 0.7, 0.4, 1.0, local)
            } else {
                theme::cubic_bezier(0.3, 0.7, 0.4, 1.0, local)
            };
            let lerp = |x: f32, y: f32| x + (y - x) * e;
            return (lerp(a.1, b.1), lerp(a.2, b.2), lerp(a.3, b.3));
        }
    }
    (0.0, 1.0, 1.0)
}

/// The row's flash: its extra white at `ms` after landing (to .14
/// at 8% ease-out, back by the end).
pub fn flash(ms: f32) -> f32 {
    let t = ms / FLASH_MS;
    if !(0.0..1.0).contains(&t) {
        return 0.0;
    }
    if t < 0.08 {
        0.14 * (t / 0.08)
    } else {
        0.14 * (1.0 - ease_out((t - 0.08) / 0.92))
    }
}
