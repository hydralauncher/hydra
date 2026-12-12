//! Tooltips: #222 at 0.9, 8px 16px padding, 10px from the anchor, an arrow,
//! a 300ms ease-out fade. One tooltip at a time, drawn at window level;
//! `attach` makes an element show its text while hovered.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use gpui::{
    App, AppContext, Bounds, Context, Div, Entity, Global, IntoElement, ParentElement, Pixels,
    Render, SharedString, Stateful, Styled, Transformation, Window, canvas, div, prelude::*, px,
    radians, svg,
};

use crate::assets::icon;
use crate::theme::{self, Tween, hex};

const EDGE_GAP: f32 = 4.;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Place {
    #[default]
    Top,
    Bottom,
    Left,
    Right,
}

struct Tip {
    owner: SharedString,
    text: SharedString,
    anchor: Bounds<Pixels>,
    place: Place,
    /// the selector tip's look (an icon-only selector option's name)
    selector: bool,
    /// the anchor element's `AnchorToken` (0: none)
    anchor_id: u64,
}

/// Lives in the anchor element's element state, so GPUI drops it at the end
/// of the first frame that doesn't draw the anchor (cached views carry their
/// element states over, so it stays while the sidebar is reused). Dropping
/// the shown tip's token hides the tip at once, so an anchor that goes away
/// (a button removed by its own click) takes its tip with it.
struct AnchorToken(u64);

static NEXT_ANCHOR: AtomicU64 = AtomicU64::new(1);

thread_local! {
    /// the shown tip's anchor id, so other anchors drop without a job
    static SHOWN_ANCHOR: Cell<u64> = const { Cell::new(0) };
}

impl Drop for AnchorToken {
    fn drop(&mut self) {
        let id = self.0;
        if SHOWN_ANCHOR.with(Cell::get) == id {
            // dropped while the window draws: hide from the UI thread's queue
            crate::ui_thread::invoke(move |cx| anchor_gone(id, cx));
        }
    }
}

/// The current element's anchor id (the element id stack names the element
/// that `attach` wraps). Call while prepainting.
fn anchor_id(window: &mut Window) -> u64 {
    window.with_global_id("tooltip-anchor".into(), |id, window| {
        window.with_element_state(id, |token: Option<AnchorToken>, _| {
            let token =
                token.unwrap_or_else(|| AnchorToken(NEXT_ANCHOR.fetch_add(1, Ordering::Relaxed)));
            (token.0, token)
        })
    })
}

fn anchor_gone(id: u64, cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    entity.update(cx, |t, cx| {
        if t.tip.as_ref().is_some_and(|tip| tip.anchor_id == id) {
            t.tip = None;
            t.hide_pending = false;
            t.fade.jump(0.0);
            t.selector_fade.jump(0.0);
            SHOWN_ANCHOR.with(|shown| shown.set(0));
            cx.notify();
        }
    });
}

pub struct Tooltips {
    tip: Option<Tip>,
    fade: Tween,
    /// the selector tip's fade: in over 0.15s after 0.25s, out at once
    selector_fade: Tween,
    /// a selector tip hides at the end of the frame, so moving straight to
    /// the next option (its show in the same frame) keeps it up
    hide_pending: bool,
    size: Rc<Cell<Option<gpui::Size<Pixels>>>>,
}

struct TooltipGlobal(Entity<Tooltips>);

impl Global for TooltipGlobal {}

fn ease_out(t: f32) -> f32 {
    theme::cubic_bezier(0.0, 0.0, 0.58, 1.0, t)
}

pub fn install(cx: &mut App) {
    let entity = cx.new(|_| Tooltips {
        tip: None,
        fade: Tween::new(0.0, 300.0, ease_out),
        selector_fade: Tween::new(0.0, 150.0, theme::ease),
        hide_pending: false,
        size: Rc::new(Cell::new(None)),
    });
    cx.set_global(TooltipGlobal(entity));
}

/// The layer the shell draws at window level.
pub fn entity(cx: &App) -> Option<Entity<Tooltips>> {
    cx.try_global::<TooltipGlobal>().map(|g| g.0.clone())
}

/// Show `text` next to `anchor` (window coordinates) for `owner`.
pub fn show(
    owner: SharedString,
    text: SharedString,
    anchor: Bounds<Pixels>,
    place: Place,
    cx: &mut App,
) {
    show_tip(owner, text, anchor, place, false, 0, cx);
}

fn show_tip(
    owner: SharedString,
    text: SharedString,
    anchor: Bounds<Pixels>,
    place: Place,
    selector: bool,
    anchor_id: u64,
    cx: &mut App,
) {
    let Some(entity) = entity(cx) else { return };
    entity.update(cx, |t, cx| {
        if text.is_empty() {
            return;
        }
        let same = t
            .tip
            .as_ref()
            .is_some_and(|tip| tip.text == text && tip.place == place);
        if !same {
            t.size.set(None);
        }
        let was_selector = t.tip.as_ref().is_some_and(|tip| tip.selector);
        t.hide_pending = false;
        t.tip = Some(Tip {
            owner,
            text,
            anchor,
            place,
            selector,
            anchor_id,
        });
        SHOWN_ANCHOR.with(|shown| shown.set(anchor_id));
        let now = Instant::now();
        if selector {
            // already shown (moving between options): no second delay
            if !was_selector || t.selector_fade.target() < 1.0 {
                t.selector_fade.jump(0.0);
                t.selector_fade
                    .set(1.0, now + std::time::Duration::from_millis(250));
            }
            t.fade.jump(0.0);
        } else {
            t.fade.set(1.0, now);
            t.selector_fade.jump(0.0);
        }
        cx.notify();
    });
}

/// Hide the tooltip if `owner` still shows it.
pub fn hide(owner: &str, cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    entity.update(cx, |t, cx| {
        let Some(tip) = t.tip.as_ref().filter(|tip| tip.owner.as_ref() == owner) else {
            return;
        };
        if tip.selector {
            t.hide_pending = true;
        } else {
            t.fade.set(0.0, Instant::now());
        }
        cx.notify();
    });
}

/// `el` shows `text` while hovered (an empty text shows nothing).
pub fn attach(
    el: Stateful<Div>,
    owner: impl Into<SharedString>,
    text: impl Into<SharedString>,
    place: Place,
) -> Stateful<Div> {
    attach_tip(el, owner.into(), text.into(), place, false)
}

/// An icon-only selector option's name, 8px above it (aligned to its end
/// near the window's edge), fading in after 0.25s.
pub fn attach_selector(
    el: Stateful<Div>,
    owner: impl Into<SharedString>,
    text: impl Into<SharedString>,
) -> Stateful<Div> {
    attach_tip(el, owner.into(), text.into(), Place::Top, true)
}

fn attach_tip(
    el: Stateful<Div>,
    owner: SharedString,
    text: SharedString,
    place: Place,
    selector: bool,
) -> Stateful<Div> {
    // the anchor's bounds and its token's id, from the last prepaint
    let bounds: Rc<Cell<Option<(Bounds<Pixels>, u64)>>> = Rc::new(Cell::new(None));
    let cell = bounds.clone();
    let hide_owner = owner.clone();
    // (no relative(): taffy places absolute children against their parent,
    // and an absolutely placed element keeps its own position)
    el.child(
        canvas(
            move |b, window, _| cell.set(Some((b, anchor_id(window)))),
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0(),
    )
    .on_hover(move |hovered, _, cx| {
        if *hovered {
            if let Some((anchor, id)) = bounds.get() {
                show_tip(owner.clone(), text.clone(), anchor, place, selector, id, cx);
            }
        } else {
            hide(&hide_owner, cx);
        }
    })
}

impl Render for Tooltips {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        if std::mem::take(&mut self.hide_pending) {
            self.selector_fade.jump(0.0);
            self.tip = None;
        }
        let selector = self.tip.as_ref().is_some_and(|tip| tip.selector);
        let fade = if selector {
            &self.selector_fade
        } else {
            &self.fade
        };
        let t = fade.value(now);
        let running = fade.running(now);
        if running {
            window.request_animation_frame();
        }
        if !selector && t <= 0.0 && !running {
            self.tip = None;
        }
        let Some(tip) = self.tip.as_ref() else {
            return div().into_any_element();
        };
        if selector {
            return self.render_selector(tip, t, window, cx);
        }
        let viewport = window.viewport_size();
        let vw = f32::from(viewport.width);
        let measured = self.size.get();
        let (bw, bh) = measured.map_or((0.0, 0.0), |s| (f32::from(s.width), f32::from(s.height)));
        let a = tip.anchor;
        let (ax, ay, aw, ah) = (
            f32::from(a.origin.x),
            f32::from(a.origin.y),
            f32::from(a.size.width),
            f32::from(a.size.height),
        );
        let (x, y) = match tip.place {
            Place::Right => (ax + aw + 10.0, ay + ah / 2.0 - bh / 2.0),
            Place::Left => (ax - bw - 10.0, ay + ah / 2.0 - bh / 2.0),
            Place::Bottom => (
                (ax + aw / 2.0 - bw / 2.0).clamp(4.0, (vw - bw - 4.0).max(4.0)),
                ay + ah + 10.0,
            ),
            Place::Top => (
                (ax + aw / 2.0 - bw / 2.0).clamp(4.0, (vw - bw - 4.0).max(4.0)),
                ay - bh - 10.0,
            ),
        };
        // the arrow: a 12x6 triangle under (or beside) the bubble
        let (arrow_x, arrow_y, angle) = match tip.place {
            Place::Top => (
                (ax + aw / 2.0 - x - 6.0).clamp(4.0, (bw - 16.0).max(4.0)),
                bh,
                0.0,
            ),
            Place::Bottom => (
                (ax + aw / 2.0 - x - 6.0).clamp(4.0, (bw - 16.0).max(4.0)),
                -6.0,
                std::f32::consts::PI,
            ),
            Place::Right => (-9.0, bh / 2.0 - 3.0, std::f32::consts::FRAC_PI_2),
            Place::Left => (bw - 3.0, bh / 2.0 - 3.0, -std::f32::consts::FRAC_PI_2),
        };
        let size_cell = self.size.clone();
        if measured.is_none() {
            window.request_animation_frame();
            cx.notify();
        }
        let opacity = if measured.is_some() { 0.9 * t } else { 0.0 };
        let widest = (vw - 2. * EDGE_GAP).max(0.);
        div()
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(widest))
            .flex()
            .items_start()
            .opacity(opacity)
            .child(
                div()
                    .relative()
                    .flex_none()
                    .max_w(px(widest))
                    .px(px(16.))
                    .py(px(8.))
                    .rounded(px(3.))
                    .bg(hex(0x222222))
                    .text_size(px(12.6))
                    .text_color(hex(0xffffff))
                    .whitespace_normal()
                    // div.react-tooltip
                    .map(|d| {
                        let slot = crate::custom_theme::slot::TOOLTIP;
                        crate::custom_theme::apply::boxed(
                            crate::custom_theme::apply::text(
                                crate::custom_theme::apply::surface(d, slot, 3.),
                                slot,
                            ),
                            slot,
                            crate::custom_theme::apply::BoxProps::INNER,
                        )
                    })
                    .child(tip.text.clone())
                    .child(
                        svg()
                            .path(icon("tooltip-arrow"))
                            .absolute()
                            .left(px(arrow_x))
                            .top(px(arrow_y))
                            .w(px(12.))
                            .h(px(6.))
                            // the arrow takes the box's color
                            .text_color(
                                crate::custom_theme::apply::background_color(
                                    crate::custom_theme::slot::TOOLTIP,
                                )
                                .unwrap_or(hex(0x222222)),
                            )
                            .with_transformation(Transformation::rotate(radians(angle))),
                    )
                    .child(
                        canvas(
                            move |b, _, _| {
                                if size_cell.get() != Some(b.size) {
                                    size_cell.set(Some(b.size));
                                }
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .inset_0(),
                    ),
            )
            .into_any_element()
    }
}

impl Tooltips {
    /// The selector tip: the dark background with a 1px white 0.15 border,
    /// 26px tall, 9px each side of the 500-weight muted label, no arrow.
    fn render_selector(
        &self,
        tip: &Tip,
        t: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let vw = f32::from(window.viewport_size().width);
        let measured = self.size.get();
        let bw = measured.map_or(0.0, |s| f32::from(s.width));
        let a = tip.anchor;
        let (ax, ay, aw) = (
            f32::from(a.origin.x),
            f32::from(a.origin.y),
            f32::from(a.size.width),
        );
        let x = if vw - (ax + aw) < 72.0 {
            ax + aw - bw
        } else {
            ax + aw / 2.0 - bw / 2.0
        };
        let size_cell = self.size.clone();
        if measured.is_none() {
            window.request_animation_frame();
            cx.notify();
        }
        div()
            .absolute()
            .left(px(x))
            .top(px(ay - 8.0 - 26.0))
            .opacity(if measured.is_some() { t } else { 0.0 })
            .child(
                div()
                    .relative()
                    .h(px(26.))
                    // label + 18px wide: 8px in, the 1px border outside
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(theme::white(0.15))
                    .bg(hex(theme::DARK_BACKGROUND))
                    .text_size(px(theme::SMALL_SIZE))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(hex(theme::MUTED))
                    .whitespace_nowrap()
                    .child(tip.text.clone())
                    .child(
                        canvas(
                            move |b, _, _| {
                                if size_cell.get() != Some(b.size) {
                                    size_cell.set(Some(b.size));
                                }
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .inset_0(),
                    ),
            )
            .into_any_element()
    }
}
