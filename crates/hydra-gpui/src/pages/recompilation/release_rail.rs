//! The Releases tab's rail of ticks beside the notes, one per release (24px
//! rows, 48px wide). Hovering widens the tick under the pointer and its
//! neighbours (48, 32, 20px; 12px at rest) on a spring (stiffness 500,
//! damping 38) and shows the release's name and date in a card 64px to the
//! right that follows the pointer on the same spring, fading in (out over
//! 0.12s); the card's text swaps with a blur (the old one out over 0.12s,
//! the new one in over 0.18s). A click shows that release's notes, which
//! fade in from 8px below over 0.3s.
//!
//! The rail isn't sticky: it scrolls with the notes.

use std::time::Instant;

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, div, millis, prelude::*, px,
};

use super::RecompilationPage;
use crate::theme::{self, Tween, hex, white};

const ITEM_SIZE: f32 = 24.0;
const TICK_WIDTHS: [f32; 3] = [48.0, 32.0, 20.0];
const REST_WIDTH: f32 = 12.0;
/// How long the spring runs (it has settled to 0.02% by then).
const SPRING_MS: f32 = 450.0;

/// The ticks' spring: { stiffness: 500, damping: 38 } (mass 1), as an easing.
fn spring(p: f32) -> f32 {
    let t = p * SPRING_MS / 1000.0;
    let w0 = 500f32.sqrt();
    let z = 38.0 / (2.0 * w0);
    let wd = w0 * (1.0 - z * z).sqrt();
    1.0 - (-z * w0 * t).exp() * ((wd * t).cos() + z * w0 / wd * (wd * t).sin())
}

/// EASE_OUT: cubic-bezier(0.22, 1, 0.36, 1)
fn ease_out(t: f32) -> f32 {
    theme::cubic_bezier(0.22, 1.0, 0.36, 1.0, t)
}

/// The rail's state, kept by the page.
pub(super) struct Rail {
    hovered: Option<usize>,
    ticks: Vec<Tween>,
    preview_y: Tween,
    preview_shown: Tween,
    /// The card's text: the one leaving (and when the swap began).
    text: Option<usize>,
    leaving: Option<(usize, Instant)>,
    entered_at: Instant,
    /// The notes' fade when another release is picked.
    pub(super) picked_at: Option<Instant>,
}

impl Default for Rail {
    fn default() -> Self {
        Rail {
            hovered: None,
            ticks: Vec::new(),
            preview_y: Tween::new(0.0, SPRING_MS, spring),
            preview_shown: Tween::new(0.0, SPRING_MS, spring),
            text: None,
            leaving: None,
            entered_at: Instant::now(),
            picked_at: None,
        }
    }
}

impl Rail {
    fn hover(&mut self, index: Option<usize>, count: usize, now: Instant) {
        if self.hovered == index {
            return;
        }
        self.hovered = index;
        self.ticks
            .resize_with(count, || Tween::new(REST_WIDTH, SPRING_MS, spring));
        for (i, tick) in self.ticks.iter_mut().enumerate() {
            let width = match index {
                Some(h) => TICK_WIDTHS
                    .get(i.abs_diff(h))
                    .copied()
                    .unwrap_or(REST_WIDTH),
                None => REST_WIDTH,
            };
            tick.set(width, now);
        }
        match index {
            Some(i) => {
                let y = i as f32 * ITEM_SIZE + ITEM_SIZE / 2.0;
                if self.preview_shown.target() < 0.5 && self.preview_shown.value(now) < 0.01 {
                    // the card appears at the row, hidden
                    self.preview_y.jump(y);
                    self.text = None;
                    self.leaving = None;
                }
                self.preview_y.set(y, now);
                self.preview_shown = Tween::new(self.preview_shown.value(now), SPRING_MS, spring);
                self.preview_shown.set(1.0, now);
                // the old text leaves first
                if let Some(old) = self.text.filter(|old| *old != i) {
                    self.leaving = Some((old, now));
                } else if self.text.is_none() {
                    self.entered_at = now;
                }
                self.text = Some(i);
            }
            None => {
                // exit: { opacity: 0, transition: { duration: 0.12 } }
                self.preview_shown = Tween::new(self.preview_shown.value(now), 120.0, |t| t);
                self.preview_shown.set(0.0, now);
            }
        }
    }

    fn running(&self, now: Instant) -> bool {
        self.ticks.iter().any(|t| t.running(now))
            || self.preview_y.running(now)
            || self.preview_shown.running(now)
            || self
                .leaving
                .is_some_and(|(_, at)| now.duration_since(at).as_secs_f32() < 0.3)
            || now.duration_since(self.entered_at).as_secs_f32() < 0.18
            || self
                .picked_at
                .is_some_and(|at| now.duration_since(at).as_secs_f32() < 0.3)
    }
}

impl RecompilationPage {
    /// The notes' fade-in after a pick: (opacity, y offset).
    pub(super) fn release_fade(&self, now: Instant) -> (f32, f32) {
        let Some(at) = self.rail.picked_at else {
            return (1.0, 0.0);
        };
        let t = (now.duration_since(at).as_secs_f32() / 0.3).clamp(0.0, 1.0);
        // ease-out
        let k = theme::cubic_bezier(0.0, 0.0, 0.58, 1.0, t);
        (k, 8.0 * (1.0 - k))
    }

    /// The rail, for `items` (label, date) with `selected` picked.
    pub(super) fn render_release_rail(
        &mut self,
        items: Vec<(SharedString, SharedString)>,
        selected: usize,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let now = Instant::now();
        let count = items.len();
        if self.rail.ticks.len() != count {
            self.rail
                .ticks
                .resize_with(count, || Tween::new(REST_WIDTH, SPRING_MS, spring));
        }
        if self.rail.running(now) {
            window.request_animation_frame();
        }
        let rail = &self.rail;
        let rows = items.iter().enumerate().map(|(i, _)| {
            let lit = i == selected || rail.hovered == Some(i);
            let width = rail.ticks.get(i).map_or(REST_WIDTH, |t| t.value(now));
            div()
                .id(("release-rail-item", i))
                .w(px(48.))
                .h(px(ITEM_SIZE))
                .flex()
                .items_center()
                .cursor_pointer()
                .on_hover(cx.listener(move |page: &mut Self, hovering: &bool, _, cx| {
                    if *hovering {
                        page.rail.hover(Some(i), count, Instant::now());
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(move |page: &mut Self, _, _, cx| {
                    if page.release_index != i {
                        page.release_index = i;
                        page.rail.picked_at = Some(Instant::now());
                    }
                    cx.notify();
                }))
                .child(
                    // the tick in currentColor, its color easing 0.2s
                    div()
                        .id(("release-rail-tick", i))
                        .w(px(width))
                        .h(px(2.))
                        .rounded_full()
                        .bg(if lit { hex(theme::MUTED) } else { white(0.28) })
                        .transitions(|t| t.bg(millis(200).with_easing(theme::ease))),
                )
        });
        // the card: the leaving text first, then the new one
        let shown = rail.preview_shown.value(now);
        let preview = rail.text.filter(|_| shown > 0.001).map(|current| {
            let (index, opacity, y, blur) = match rail.leaving {
                Some((old, at)) if now.duration_since(at).as_secs_f32() < 0.12 => {
                    let k = ease_out(now.duration_since(at).as_secs_f32() / 0.12);
                    (old, 1.0 - k, -2.0 * k, 4.0 * k)
                }
                leaving => {
                    let start = leaving.map_or(rail.entered_at, |(_, at)| {
                        at + std::time::Duration::from_millis(120)
                    });
                    let k = ease_out(
                        (now.saturating_duration_since(start).as_secs_f32() / 0.18).min(1.0),
                    );
                    (current, k, 4.0 * (1.0 - k), 6.0 * (1.0 - k))
                }
            };
            let (label, date) = items.get(index).cloned().unwrap_or_default();
            div()
                .absolute()
                .left(px(64.))
                // translateY(-50%) of the card, at the row's centre
                .top(px(rail.preview_y.value(now) - 30.))
                .h(px(60.))
                .flex()
                .items_center()
                .opacity(shown.clamp(0.0, 1.0))
                .child(
                    div()
                        .relative()
                        .max_w(px(280.))
                        .py(px(12.))
                        .px(px(16.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(white(0.05))
                        .bg(hex(theme::BACKGROUND))
                        .child(div().bg(white(0.04)).absolute().inset_0().rounded(px(8.)))
                        .child(
                            div()
                                .relative()
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .opacity(opacity)
                                .top(px(y))
                                .when(blur > 0.05, |d| d.blur(px(blur)))
                                .child(
                                    div()
                                        .whitespace_nowrap()
                                        .text_size(px(theme::BODY_SIZE))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(hex(theme::MUTED))
                                        .child(label),
                                )
                                .child(
                                    div()
                                        .text_size(px(theme::SMALL_SIZE))
                                        .text_color(hex(theme::SUBTLE))
                                        .child(date),
                                ),
                        ),
                )
        });
        div()
            .id("release-rail")
            .relative()
            .pt(px(32.))
            .w(px(48.))
            .on_hover(cx.listener(move |page: &mut Self, hovering: &bool, _, cx| {
                // pointerleave clears the hover
                if !*hovering {
                    page.rail.hover(None, count, Instant::now());
                    cx.notify();
                }
            }))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .children(rows)
                    .children(preview),
            )
            .into_any_element()
    }
}
