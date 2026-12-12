//! The sidebar's Downloads icon state and the download flight: when a
//! download starts, the game's icon (or a spark) flies from the button into
//! the icon, which keeps its look from before the click until the flyer
//! lands.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, AppContext, Bounds, Context, Entity, Global, IntoElement, ParentElement,
    Pixels, Point, RenderImage, Styled, Window, div, point, px,
};
use hydra_downloads::layout::{self, Download};
use hydra_downloads::manager::Progress;
use serde_json::Value;

use crate::app;
use crate::theme::{black, hex};

/// A download that never reports back stops holding the icon after this long.
const HOLD_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Preparing,
    Downloading,
    Extracting,
    Paused,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IndicatorState {
    pub phase: Phase,
    pub progress: Option<f64>,
    pub games: usize,
}

pub const IDLE: IndicatorState = IndicatorState {
    phase: Phase::Idle,
    progress: None,
    games: 0,
};

/// The icon's state from the downloads, the live progress, an extraction
/// and the queue order.
pub fn compute(
    downloads: &[Download],
    packet: Option<&Progress>,
    extraction: Option<f64>,
    queue_order: &[String],
) -> IndicatorState {
    let tracked: Vec<&Download> = downloads
        .iter()
        .filter(|d| layout::status(d) != "removed")
        .collect();
    let queued: Vec<&Download> = tracked
        .iter()
        .copied()
        .filter(|d| layout::is_queued(d))
        .collect();
    let games = 1 + queued.len();
    if let Some(p) = packet {
        if p.is_downloading_metadata || p.is_reconnecting {
            return IndicatorState {
                phase: Phase::Preparing,
                progress: None,
                games,
            };
        }
        let progress = if p.is_recovering {
            p.recovery_progress
        } else {
            p.progress
        };
        return IndicatorState {
            phase: Phase::Downloading,
            progress: Some(progress),
            games,
        };
    }
    if let Some(progress) = extraction {
        return IndicatorState {
            phase: Phase::Extracting,
            progress: Some(progress),
            games,
        };
    }
    if let Some(active) = tracked.iter().find(|d| layout::is_active_like(d)) {
        let extracting = active.get("extracting").and_then(Value::as_bool) == Some(true)
            || layout::status(active) == "extracting";
        if extracting {
            return IndicatorState {
                phase: Phase::Extracting,
                progress: active.get("extractionProgress").and_then(Value::as_f64),
                games,
            };
        }
        return IndicatorState {
            phase: Phase::Preparing,
            progress: None,
            games,
        };
    }
    if queued.is_empty() {
        return IDLE;
    }
    let position = |d: &Download| {
        queue_order
            .iter()
            .position(|id| *id == layout::id(d))
            .unwrap_or(usize::MAX)
    };
    let timestamp = |d: &Download| d.get("timestamp").and_then(Value::as_f64).unwrap_or(0.0);
    let head = queued
        .iter()
        .min_by(|a, b| {
            position(a).cmp(&position(b)).then(
                timestamp(a)
                    .partial_cmp(&timestamp(b))
                    .unwrap_or(std::cmp::Ordering::Equal),
            )
        })
        .expect("queued is not empty");
    IndicatorState {
        phase: Phase::Paused,
        progress: head.get("progress").and_then(Value::as_f64),
        games: queued.len(),
    }
}

/// A flight's motion: the game's icon's or the spark's.
#[derive(Clone, Copy)]
struct Profile {
    size: f32,
    start_scale: f32,
    lift_scale: f32,
    end_scale: f32,
    lift_height: f32,
    arc_ratio: f32,
    tilt: f32,
    lift: f32,
    travel: f32,
    absorb: f32,
}

const ICON_FLIGHT: Profile = Profile {
    size: 44.0,
    start_scale: 0.5,
    lift_scale: 1.1,
    end_scale: 0.3,
    lift_height: 20.0,
    arc_ratio: 0.24,
    tilt: -10.0,
    lift: 170.0,
    travel: 600.0,
    absorb: 90.0,
};

const SPARK_FLIGHT: Profile = Profile {
    size: 8.0,
    start_scale: 0.0,
    lift_scale: 1.3,
    end_scale: 0.7,
    lift_height: 10.0,
    arc_ratio: 0.15,
    tilt: 0.0,
    lift: 110.0,
    travel: 480.0,
    absorb: 70.0,
};

pub struct Flyer {
    from: Point<Pixels>,
    to: Point<Pixels>,
    image: Option<Arc<RenderImage>>,
    spark: bool,
    started: Instant,
    landed: bool,
}

/// The icon state the sidebar shows, the hold while a download flies and
/// the flyer.
pub struct Indicator {
    pub live: IndicatorState,
    held: Option<(IndicatorState, Instant)>,
    flyer: Option<Flyer>,
    /// When the last flyer landed (the icon's catch and the row's flash).
    pub landed_at: Option<Instant>,
    /// The Downloads icon on screen (the sidebar paints it).
    pub target: Rc<Cell<Option<Bounds<Pixels>>>>,
    revision: u64,
    downloads: Vec<Download>,
    queue_order: Vec<String>,
}

struct IndicatorGlobal(Entity<Indicator>);

impl Global for IndicatorGlobal {}

pub fn entity(cx: &App) -> Option<Entity<Indicator>> {
    cx.try_global::<IndicatorGlobal>().map(|g| g.0.clone())
}

/// After services::downloads::init: follows the downloads state.
pub fn init(cx: &mut App) {
    let entity = cx.new(|cx: &mut Context<Indicator>| {
        if let Some(downloads) = super::downloads::state(cx) {
            cx.observe(&downloads, |i: &mut Indicator, _, cx| i.refresh(cx))
                .detach();
        }
        let mut i = Indicator {
            live: IDLE,
            held: None,
            flyer: None,
            landed_at: None,
            target: Rc::new(Cell::new(None)),
            revision: u64::MAX,
            downloads: Vec::new(),
            queue_order: Vec::new(),
        };
        i.refresh(cx);
        i
    });
    cx.set_global(IndicatorGlobal(entity));
}

impl Indicator {
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(state) = super::downloads::state(cx) else {
            return;
        };
        let d = state.read(cx);
        if d.revision != self.revision {
            self.revision = d.revision;
            let db = app::db();
            self.downloads = layout::all(&db);
            self.queue_order = layout::normalized(&db, &self.downloads).queue_order;
        }
        // a PS4 PKG being extracted or applied shows like a download extracting
        let extraction = d
            .extraction
            .as_ref()
            .map(|(_, p)| *p)
            .or_else(|| d.ps4_pkg_job.as_ref().map(|job| job.progress));
        let live = compute(
            &self.downloads,
            d.last_packet.as_ref(),
            extraction,
            &self.queue_order,
        );
        if live != self.live {
            self.live = live;
            cx.notify();
        }
    }

    /// What the icon shows: the look from before the click while a
    /// download flies in, else the live state.
    pub fn shown(&self) -> IndicatorState {
        match self.held {
            Some((held, at)) if at.elapsed() < HOLD_TIMEOUT => held,
            _ => self.live,
        }
    }

    fn release(&mut self) {
        self.held = None;
    }

    fn land(&mut self, now: Instant) {
        self.release();
        self.landed_at = Some(now);
    }

    pub fn animating(&self) -> bool {
        self.flyer.is_some()
    }
}

/// A download is starting: hold the icon's look.
pub fn begin(cx: &mut App) {
    if let Some(e) = entity(cx) {
        e.update(cx, |i, cx| {
            let live = i.live;
            if i.held.is_none() {
                i.held = Some((live, Instant::now()));
            } else if let Some((_, at)) = i.held.as_mut() {
                *at = Instant::now();
            }
            cx.notify();
        });
    }
}

/// The download didn't start: let go of the icon's look.
pub fn cancel(cx: &mut App) {
    if let Some(e) = entity(cx) {
        e.update(cx, |i, cx| {
            i.release();
            cx.notify();
        });
    }
}

/// The flight, from the center of the button that started the download.
/// `on_downloads`: the Downloads page is open (no flight, no catch).
pub fn launch(
    from: Option<Bounds<Pixels>>,
    icon_url: Option<String>,
    on_downloads: bool,
    cx: &mut App,
) {
    let Some(e) = entity(cx) else { return };
    let weak = e.downgrade();
    e.update(cx, |i, cx| {
        if on_downloads {
            i.release();
            cx.notify();
            return;
        }
        let now = Instant::now();
        let target = i.target.get();
        let can_fly = from.is_some_and(|b| b.size.width > px(0.))
            && target.is_some_and(|b| b.size.width > px(0.))
            && i.flyer.is_none();
        let (Some(from), Some(target), true) = (from, target, can_fly) else {
            i.land(now);
            cx.notify();
            return;
        };
        i.flyer = Some(Flyer {
            from: from.center(),
            to: target.center(),
            image: None,
            spark: icon_url.is_none(),
            started: now,
            landed: false,
        });
        cx.notify();
        if let Some(url) = icon_url {
            let device = (88.0 * app::scale()).ceil() as u32;
            crate::images::load_max_width(url, device, move |image, cx| {
                let _ = weak.update(cx, |i, cx| {
                    if let Some(f) = i.flyer.as_mut() {
                        f.image = Some(image);
                        cx.notify();
                    }
                });
            });
        }
    });
}

fn ease_out_back(t: f32) -> f32 {
    let overshoot = 1.70158;
    1.0 + (overshoot + 1.0) * (t - 1.0).powi(3) + overshoot * (t - 1.0).powi(2)
}

fn ease_out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

/// The flyer at window level (the shell draws it over everything), or
/// None. Lands it at its arrival and drops it at the end.
pub fn render_flyer(window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let e = entity(cx)?;
    let now = Instant::now();
    let (element, landed_now, done) = {
        let i = e.read(cx);
        let f = i.flyer.as_ref()?;
        let p = if f.spark { SPARK_FLIGHT } else { ICON_FLIGHT };
        let elapsed = now.duration_since(f.started).as_secs_f32() * 1000.0;
        let arrival = p.lift + p.travel;
        let duration = arrival + p.absorb;
        let (from, to) = (
            (f32::from(f.from.x), f32::from(f.from.y)),
            (f32::from(f.to.x), f32::from(f.to.y)),
        );
        let launch = (from.0, from.1 - p.lift_height);
        let distance = ((to.0 - launch.0).powi(2) + (to.1 - launch.1).powi(2)).sqrt();
        let control = (
            to.0 + (launch.0 - to.0) * 0.36,
            (launch.1.min(to.1) - distance * p.arc_ratio).max(0.0),
        );
        let (center, scale, rotation, opacity) = if elapsed < p.lift {
            let t = elapsed / p.lift;
            (
                (from.0, from.1 - p.lift_height * ease_out_cubic(t)),
                p.start_scale + (p.lift_scale - p.start_scale) * ease_out_back(t),
                0.0,
                (t * 4.0).min(1.0),
            )
        } else if elapsed < arrival {
            let progress = (elapsed - p.lift) / p.travel;
            let t = 0.45 * progress + 0.55 * progress * progress;
            let q = |a: f32, c: f32, b: f32| {
                (1.0 - t).powi(2) * a + 2.0 * t * (1.0 - t) * c + t * t * b
            };
            (
                (q(launch.0, control.0, to.0), q(launch.1, control.1, to.1)),
                p.lift_scale + (p.end_scale - p.lift_scale) * progress.powf(2.2),
                p.tilt * (std::f32::consts::PI * (progress * 1.1).min(1.0)).sin(),
                1.0,
            )
        } else {
            let t = ((elapsed - arrival) / p.absorb).min(1.0);
            (to, p.end_scale * (1.0 - 0.75 * t), 0.0, 1.0 - t)
        };
        // placed by its center, then turned and scaled around it: the box,
        // its corners and its shadow all turn and scale
        let size = p.size;
        let base = div()
            .absolute()
            .left(px(center.0 - size / 2.0))
            .top(px(center.1 - size / 2.0))
            .size(px(size))
            .transform(gpui::ElementTransform::rotate_degrees(rotation).then_scale(scale.max(0.0)));
        let element = if f.spark {
            // the spark: the muted color with a glow
            base.rounded_full()
                .bg(theme_muted())
                .shadow(vec![
                    gpui::BoxShadow::new(px(0.), px(0.), with_alpha(theme_muted(), 0.55))
                        .blur_radius(px(10.))
                        .spread_radius(px(2.)),
                ])
                .when_some_opacity(opacity)
                .into_any_element()
        } else {
            base.rounded(px(8.))
                .bg(crate::theme::white(0.08))
                .shadow(vec![
                    gpui::BoxShadow::new(px(0.), px(10.), black(0.55)).blur_radius(px(24.)),
                ])
                // the icon covers the box inside the 8px corners
                .children(
                    f.image
                        .clone()
                        .map(|image| crate::components::cover::cover_rounded(image, 8.0)),
                )
                .when_some_opacity(opacity)
                .into_any_element()
        };
        (
            element,
            !f.landed && elapsed >= arrival,
            elapsed >= duration,
        )
    };
    e.update(cx, |i, cx| {
        if landed_now {
            if let Some(f) = i.flyer.as_mut() {
                f.landed = true;
            }
            i.land(now);
            cx.notify();
        }
        if done {
            i.flyer = None;
            cx.notify();
        }
    });
    window.request_animation_frame();
    if done {
        return None;
    }
    let _ = point::<Pixels>;
    Some(div().absolute().inset_0().child(element).into_any_element())
}

fn theme_muted() -> gpui::Rgba {
    hex(crate::theme::MUTED)
}

fn with_alpha(c: gpui::Rgba, a: f32) -> gpui::Rgba {
    crate::theme::with_alpha(c, a)
}

trait OpacityExt {
    fn when_some_opacity(self, opacity: f32) -> Self;
}

impl OpacityExt for gpui::Div {
    /// The flyer fades as one picture (its shadow stays under the cover);
    /// the group costs an offscreen pass, so only while below 1.
    fn when_some_opacity(self, opacity: f32) -> Self {
        if opacity < 0.999 {
            self.opacity(opacity).opacity_group()
        } else {
            self
        }
    }
}
