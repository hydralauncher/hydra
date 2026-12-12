//! The title bar's update indicator, right of the Hydra mark (canvas
//! XdkQtLamCn1SAHhyPXJPHh): a ghost button that is only there while there is
//! something to know. Downloading shows a ring and the percent; ready, a
//! manual update and a failed one show a grey glyph (white when ready) and
//! a label. No fill at rest, the title bar's hover fill, no colour.
//!
//! Labels: the longest of the full label, a one-word short one and the
//! glyph alone that fits the room the brand area leaves (it changes with the
//! sidebar's width and the language); the tooltip always says it in full.
//!
//! Motion (cubic-bezier(.33, 1, .68, 1) throughout; fades only under
//! reduced motion): the button grows out from behind the mark (320ms); the
//! ring eases to each new value (420ms); at 100% the ring closes, brightens
//! and holds (520ms), then the ring leaves upward while the label rises in
//! (200ms out, 280ms in after 90ms) and the width follows; one light pass
//! over "Restart to update" (1.1s, after 380ms).
//!
//! Ready also opens the update callout under the button (`update_callout`),
//! once per version, 600ms after the label comes in (at once under reduced
//! motion); the button keeps its pressed fill while the callout shows.

use std::cell::Cell;
use std::f32::consts::{PI, TAU};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, MotionDurationExt, ParentElement,
    PathBuilder, PathStyle, Render, SharedString, StatefulInteractiveElement, StrokeOptions,
    Styled, Subscription, TextRun, Window, canvas, div, linear_color_stop, linear_gradient, millis,
    point, prelude::*, px, svg,
};
use lyon::tessellation::{LineCap, LineJoin};

use crate::assets::icon;
use crate::components::tooltip;
use crate::services::app_update::{self, Phase};
use crate::shell;
use crate::theme::{self, hex, white};
use crate::update_callout;

const PAD: f32 = 6.0;
const GLYPH: f32 = 12.0;
const GAP: f32 = 6.0;
const RING: f32 = 14.0;
const PERCENT_W: f32 = 30.0;
/// The space between the mark and the indicator.
pub const MARGIN: f32 = 10.0;
const LABEL_SIZE: f32 = 12.0;
/// The button's height (the arrows' row).
const HEIGHT: f32 = 24.0;
const RING_RADIUS: f32 = 5.0;
const RING_STROKE: f32 = 1.5;
/// Segments per full turn of the ring's path.
const RING_SEGMENTS: f32 = 64.0;
const RING_TRACK_ALPHA: f32 = 0.12;
/// Below this the arc isn't drawn; at or above the other it's closed (white).
const RING_EMPTY: f32 = 0.001;
const RING_CLOSED: f32 = 0.999;
const PERCENT_COLOR: u32 = 0xa4a7b1;
/// The title bar's hover and pressed fills (the arrows').
const HOVER_ALPHA: f32 = 0.1;
const PRESSED_ALPHA: f32 = 0.14;
const SHEEN_WIDTH: f32 = 48.0;
const SHEEN_ALPHA: f32 = 0.08;
/// Width changes smaller than this don't start a new tween.
const WIDTH_EPSILON: f32 = 0.5;

const WIDTH_MS: f32 = 320.0;
const RING_MS: f32 = 420.0;
const HOLD_MS: f32 = 520.0;
const OUT_MS: f32 = 200.0;
const IN_DELAY_MS: f32 = 90.0;
const IN_MS: f32 = 280.0;
const SHEEN_DELAY_MS: f32 = 380.0;
/// After the ready label comes in, the callout opens.
const CALLOUT_DELAY_MS: f32 = 600.0;
const SHEEN_MS: f32 = 1100.0;
const SHIFT: f32 = 6.0;

fn curve(t: f32) -> f32 {
    theme::cubic_bezier(0.33, 1.0, 0.68, 1.0, t.clamp(0.0, 1.0))
}

fn ms_since(at: Instant, now: Instant) -> f32 {
    now.saturating_duration_since(at).as_secs_f32() * 1000.0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Hidden,
    Downloading,
    Ready,
    Manual,
    Failed,
}

fn kind_of(phase: &Phase) -> Kind {
    match phase {
        Phase::Hidden => Kind::Hidden,
        Phase::Downloading { .. } => Kind::Downloading,
        Phase::Ready { .. } => Kind::Ready,
        Phase::Manual { .. } => Kind::Manual,
        Phase::Failed { .. } => Kind::Failed,
    }
}

/// Which label fits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tier {
    Full,
    Short,
    Glyph,
}

pub struct UpdateIndicator {
    /// The width the brand area leaves, set by the title bar each frame.
    room: Rc<Cell<f32>>,
    shown: Kind,
    prev: Kind,
    changed_at: Instant,
    /// A ready phase waiting for the ring to close and hold.
    morph_at: Option<Instant>,
    width_from: f32,
    width_to: f32,
    width_at: Instant,
    ring_from: f32,
    ring_to: f32,
    ring_at: Instant,
    sheen_at: Option<Instant>,
    /// The version the callout was asked to open for.
    offered: Option<String>,
    /// Wakes the indicator when the callout is due.
    callout_wake: Option<gpui::Task<()>>,
    _observe: Option<Subscription>,
    _observe_callout: Option<Subscription>,
}

impl UpdateIndicator {
    pub fn new(room: Rc<Cell<f32>>, cx: &mut Context<Self>) -> Self {
        let observe = app_update::entity(cx).map(|e| cx.observe(&e, |_, _, cx| cx.notify()));
        // the pressed fill follows the callout
        let observe_callout =
            update_callout::entity(cx).map(|e| cx.observe(&e, |_, _, cx| cx.notify()));
        let now = Instant::now();
        Self {
            room,
            shown: Kind::Hidden,
            prev: Kind::Hidden,
            changed_at: now,
            morph_at: None,
            width_from: 0.0,
            width_to: 0.0,
            width_at: now,
            ring_from: 0.0,
            ring_to: 0.0,
            ring_at: now,
            sheen_at: None,
            offered: None,
            callout_wake: None,
            _observe: observe,
            _observe_callout: observe_callout,
        }
    }

    fn width_now(&self, now: Instant, still: bool) -> f32 {
        if still {
            return self.width_to;
        }
        let t = curve(ms_since(self.width_at, now) / WIDTH_MS);
        self.width_from + (self.width_to - self.width_from) * t
    }

    fn ring_now(&self, now: Instant, still: bool) -> f32 {
        if still {
            return self.ring_to;
        }
        let t = curve(ms_since(self.ring_at, now) / RING_MS);
        self.ring_from + (self.ring_to - self.ring_from) * t
    }

    fn show(&mut self, kind: Kind, now: Instant) {
        if kind == self.shown {
            return;
        }
        self.prev = self.shown;
        self.shown = kind;
        self.changed_at = now;
        self.sheen_at =
            (kind == Kind::Ready).then(|| now + Duration::from_millis(SHEEN_DELAY_MS as u64));
        if kind == Kind::Downloading && self.prev != Kind::Downloading {
            self.ring_from = 0.0;
            self.ring_to = 0.0;
            self.ring_at = now;
        }
    }

    /// Follows the phase: a ready phase after downloading waits for the ring.
    fn follow(&mut self, phase: &Phase, now: Instant, still: bool) {
        let kind = kind_of(phase);
        if let Phase::Downloading { progress, .. } = phase {
            let progress = progress.clamp(0.0, 1.0);
            if self.shown != Kind::Downloading {
                self.show(Kind::Downloading, now);
            }
            if (progress - self.ring_to).abs() > f32::EPSILON {
                self.ring_from = self.ring_now(now, still);
                self.ring_to = progress;
                self.ring_at = now;
            }
            self.morph_at = None;
            return;
        }
        if kind == Kind::Ready && self.shown == Kind::Downloading && !still {
            let morph_at = match self.morph_at {
                Some(at) => at,
                None => {
                    let closing = if self.ring_to < 1.0 { RING_MS } else { 0.0 };
                    if self.ring_to < 1.0 {
                        self.ring_from = self.ring_now(now, still);
                        self.ring_to = 1.0;
                        self.ring_at = now;
                    }
                    let at = now + Duration::from_millis((closing + HOLD_MS) as u64);
                    self.morph_at = Some(at);
                    at
                }
            };
            if now < morph_at {
                return;
            }
        }
        self.morph_at = None;
        self.show(kind, now);
    }
}

fn label_width(text: &str, window: &mut Window) -> f32 {
    let mut font = gpui::font(theme::FONT);
    font.weight = FontWeight::MEDIUM;
    let run = TextRun {
        len: text.len(),
        font,
        color: theme::hsla(hex(theme::MUTED)),
        background_color: None,
        underline: None,
        strikethrough: None,
        letter_spacing: None,
    };
    let shaped = window.text_system().shape_line(
        SharedString::from(text.to_string()),
        px(LABEL_SIZE),
        &[run],
    );
    f32::from(shaped.width).ceil()
}

fn with_label(text_w: f32) -> f32 {
    PAD + GLYPH + GAP + text_w + PAD
}

fn tier(full_w: f32, short_w: f32, room: f32) -> (Tier, f32) {
    if with_label(full_w) <= room {
        (Tier::Full, with_label(full_w))
    } else if with_label(short_w) <= room {
        (Tier::Short, with_label(short_w))
    } else {
        (Tier::Glyph, PAD + GLYPH + PAD)
    }
}

struct Texts {
    full: SharedString,
    short: SharedString,
    tip: SharedString,
}

fn texts(phase: &Phase) -> Option<Texts> {
    let tr = crate::app::tr;
    let with_version = |key: &str, version: &str| {
        crate::app::tr_with(key, &[("version", version.to_string().into())])
    };
    let join = |a: SharedString, b: SharedString| SharedString::from(format!("{a} · {b}"));
    Some(match phase {
        Phase::Hidden => return None,
        Phase::Downloading { version, progress } => Texts {
            full: SharedString::default(),
            short: SharedString::default(),
            tip: join(
                tr("header.update_downloading"),
                SharedString::from(format!(
                    "{} · {}%",
                    with_version("header.update_version", version),
                    (progress * 100.0).floor() as i32
                )),
            ),
        },
        Phase::Ready { version } => Texts {
            full: tr("header.update_restart"),
            short: tr("header.update_restart_short"),
            tip: join(
                with_version("header.update_ready_version", version),
                tr("header.update_installs_on_quit"),
            ),
        },
        Phase::Manual { version, .. } => Texts {
            full: tr("header.update_available"),
            short: tr("header.update_available_short"),
            tip: join(
                with_version("header.update_version", version),
                tr("header.update_opens_download"),
            ),
        },
        Phase::Failed { version } => Texts {
            full: tr("header.update_failed"),
            short: tr("header.update_failed_short"),
            tip: join(
                with_version("header.update_failed_version", version),
                tr("header.update_click_to_try_again"),
            ),
        },
    })
}

/// The 14px ring: r 5, 1.5px, a white(.12) track and the progress from the
/// top, clockwise, with round caps; white once it closes.
fn ring(progress: f32) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            let c = (
                f32::from(b.origin.x) + RING / 2.0,
                f32::from(b.origin.y) + RING / 2.0,
            );
            let arc = |sweep: f32, round: bool| {
                let mut path = PathBuilder::stroke(px(RING_STROKE)).with_style(PathStyle::Stroke(
                    StrokeOptions::default()
                        .with_line_width(RING_STROKE)
                        .with_line_cap(if round { LineCap::Round } else { LineCap::Butt })
                        .with_line_join(LineJoin::Round),
                ));
                let n = ((sweep / TAU) * RING_SEGMENTS).ceil().max(2.0) as usize;
                for k in 0..=n {
                    let a = -PI / 2.0 + sweep * k as f32 / n as f32;
                    let p = point(
                        px(c.0 + RING_RADIUS * a.cos()),
                        px(c.1 + RING_RADIUS * a.sin()),
                    );
                    if k == 0 {
                        path.move_to(p);
                    } else {
                        path.line_to(p);
                    }
                }
                path
            };
            if let Ok(path) = arc(TAU, false).build() {
                window.paint_path(path, white(RING_TRACK_ALPHA));
            }
            if progress > RING_EMPTY
                && let Ok(path) = arc(TAU * progress.min(1.0), true).build()
            {
                let color = if progress >= RING_CLOSED {
                    white(1.0)
                } else {
                    hex(theme::BODY)
                };
                window.paint_path(path, color);
            }
        },
    )
    .size(px(RING))
    .flex_none()
}

fn glyph(name: &'static str, color: gpui::Rgba) -> impl IntoElement {
    svg()
        .path(icon(name))
        .size(px(GLYPH))
        .flex_none()
        .text_color(color)
}

/// One state's content, left aligned in the button.
fn layer(
    kind: Kind,
    tier: Tier,
    texts: &Texts,
    ring_progress: f32,
    percent: i32,
    fits_percent: bool,
) -> gpui::Div {
    let row = div()
        .absolute()
        .left_0()
        .top_0()
        .h(px(HEIGHT))
        .flex()
        .items_center()
        .gap(px(GAP))
        .px(px(PAD))
        .whitespace_nowrap()
        .text_size(px(LABEL_SIZE))
        .font_weight(FontWeight::MEDIUM);
    let label = |row: gpui::Div, color: u32| match tier {
        Tier::Full => row.child(div().text_color(hex(color)).child(texts.full.clone())),
        Tier::Short => row.child(div().text_color(hex(color)).child(texts.short.clone())),
        Tier::Glyph => row,
    };
    match kind {
        Kind::Hidden => row,
        Kind::Downloading => row.child(ring(ring_progress)).when(fits_percent, |r| {
            r.child(
                div()
                    .w(px(PERCENT_W))
                    .text_color(hex(PERCENT_COLOR))
                    .child(SharedString::from(format!("{percent}%"))),
            )
        }),
        Kind::Ready => label(row.child(glyph("rotate-ccw", white(1.0))), theme::MUTED),
        Kind::Manual => label(
            row.child(glyph("link-external-12", hex(theme::SUBTLE))),
            theme::BODY,
        ),
        Kind::Failed => label(
            row.child(glyph("alert-12", hex(theme::SUBTLE))),
            theme::BODY,
        ),
    }
}

impl Render for UpdateIndicator {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(entity) = app_update::entity(cx) else {
            return div().into_any_element();
        };
        let phase = entity.read(cx).phase.clone();
        let now = Instant::now();
        let still = theme::reduced_motion();
        self.follow(&phase, now, still);

        let room = self.room.get().max(0.0);
        let shown_phase_texts = match self.shown {
            // the ring keeps showing while a ready phase waits for its hold
            Kind::Downloading => texts(&Phase::Downloading {
                version: match &phase {
                    Phase::Downloading { version, .. } | Phase::Ready { version } => {
                        version.clone()
                    }
                    _ => String::new(),
                },
                progress: self.ring_to,
            }),
            _ => texts(&phase),
        };
        let texts = shown_phase_texts.unwrap_or(Texts {
            full: SharedString::default(),
            short: SharedString::default(),
            tip: SharedString::default(),
        });
        let (tier, labelled_w) = tier(
            label_width(&texts.full, window),
            label_width(&texts.short, window),
            room,
        );
        let ring_only = PAD + RING + PAD;
        let with_percent = PAD + RING + GAP + PERCENT_W + PAD;
        let fits_percent = with_percent <= room;
        let target = match self.shown {
            Kind::Hidden => 0.0,
            Kind::Downloading if fits_percent => with_percent,
            Kind::Downloading => ring_only,
            _ => labelled_w,
        };
        if (target - self.width_to).abs() > WIDTH_EPSILON {
            self.width_from = self.width_now(now, still);
            self.width_to = target;
            self.width_at = now;
        }
        let width = self.width_now(now, still);
        let ring_progress = self.ring_now(now, still);
        let percent = (ring_progress * 100.0).floor() as i32;

        let since = ms_since(self.changed_at, now);
        let incoming = if still {
            1.0
        } else {
            curve((since - IN_DELAY_MS) / IN_MS)
        };
        let outgoing = if still { 1.0 } else { curve(since / OUT_MS) };
        let sheen = self
            .sheen_at
            .filter(|_| !still)
            .map(|at| ms_since(at, now) / SHEEN_MS)
            .filter(|t| (0.0..1.0).contains(t) || now < self.sheen_at.unwrap_or(now));
        let animating = (!still && ms_since(self.width_at, now) < WIDTH_MS)
            || (!still && ms_since(self.ring_at, now) < RING_MS)
            || (!still && since < IN_DELAY_MS + IN_MS)
            || self.morph_at.is_some()
            || sheen.is_some();
        if animating {
            window.request_animation_frame();
            shell::animating();
        }
        if width < WIDTH_EPSILON && self.shown == Kind::Hidden {
            return div().into_any_element();
        }
        if self.shown == Kind::Ready
            && let Phase::Ready { version } = &phase
            && self.offered.as_ref() != Some(version)
        {
            if still || since >= CALLOUT_DELAY_MS {
                self.offered = Some(version.clone());
                self.callout_wake = None;
                let version = version.clone();
                cx.defer(move |cx| update_callout::offer(&version, cx));
            } else if self.callout_wake.is_none() {
                // one frame when the wait is over (nothing else may draw)
                let wait = std::time::Duration::from_secs_f32((CALLOUT_DELAY_MS - since) / 1000.0);
                self.callout_wake = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(wait).await;
                    let _ = this.update(cx, |i: &mut UpdateIndicator, cx| {
                        i.callout_wake = None;
                        cx.notify();
                    });
                }));
            }
        }
        let callout_open = update_callout::is_open(cx);

        let clickable = matches!(self.shown, Kind::Ready | Kind::Manual | Kind::Failed);
        let mut button = div()
            .id("update-indicator")
            .relative()
            .flex_none()
            .ml(px(MARGIN * (width / HEIGHT).min(1.0)))
            .w(px(width))
            .h(px(HEIGHT))
            .rounded(px(4.))
            .overflow_hidden()
            .occlude()
            .bg(white(if callout_open { HOVER_ALPHA } else { 0.0 }))
            .transitions(|t| t.bg(millis(100).with_easing(theme::ease)))
            .when(clickable, |b| {
                crate::components::focus::keyboard_button(
                    b.cursor_pointer()
                        .hover(|s| s.bg(white(HOVER_ALPHA)))
                        .active(|s| s.bg(white(PRESSED_ALPHA))),
                )
            });
        if self.prev != self.shown && since < IN_DELAY_MS + IN_MS {
            let out = layer(
                self.prev,
                tier,
                &texts,
                ring_progress,
                percent,
                fits_percent,
            );
            button = button.child(
                out.opacity(1.0 - outgoing)
                    .top(px(-SHIFT * if still { 0.0 } else { outgoing })),
            );
        }
        button = button.child(
            layer(
                self.shown,
                tier,
                &texts,
                ring_progress,
                percent,
                fits_percent,
            )
            .opacity(incoming)
            .top(px(SHIFT * (1.0 - incoming))),
        );
        if let Some(t) = sheen.filter(|t| *t >= 0.0) {
            let band = SHEEN_WIDTH;
            let x = -band + (width + band) * curve(t);
            let half = |from: f32, to: f32| {
                div().w(px(band / 2.0)).h_full().bg(linear_gradient(
                    90.,
                    linear_color_stop(white(from), 0.0),
                    linear_color_stop(white(to), 1.0),
                ))
            };
            button = button.child(
                div()
                    .absolute()
                    .top_0()
                    .left(px(x))
                    .w(px(band))
                    .h(px(HEIGHT))
                    .flex()
                    .child(half(0.0, SHEEN_ALPHA))
                    .child(half(SHEEN_ALPHA, 0.0)),
            );
        }
        // where the callout opens from
        let button = button.child(
            canvas(|b, _, _| update_callout::set_anchor(b), |_, _, _, _| {})
                .absolute()
                .inset_0(),
        );
        let button = button.on_click(cx.listener(|this, _, _, cx| match this.shown {
            Kind::Ready => app_update::restart(cx),
            Kind::Manual => app_update::open_release_page(cx),
            Kind::Failed => app_update::try_again(cx),
            _ => {}
        }));
        tooltip::attach(
            button,
            "update-indicator",
            texts.tip,
            tooltip::Place::Bottom,
        )
        .into_any_element()
    }
}
