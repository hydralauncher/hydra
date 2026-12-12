//! A page's vertical scroller: the animated wheel (scroll.rs), the 9px
//! scrollbar, and the content measured each frame. Every page scrolls
//! through one of these instead of its own copy.
//!
//! In a view:
//!   .on_scroll_wheel(cx.listener(|this, ev, _, cx| if this.scroll.wheel(ev) { cx.notify() }))
//!   .child(this.scroll.render(now, window, content))

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, Bounds, IntoElement, ParentElement, Pixels, ScrollWheelEvent, Styled, Window,
    canvas, div, prelude::FluentBuilder, px,
};

use crate::scroll::SmoothScroll;
use crate::shell;

/// The scrollbar's width: `.container__content`'s stable gutter, which
/// stays reserved on the right of every page.
pub const GUTTER: f32 = 9.0;

#[derive(Default)]
pub struct ScrollArea {
    /// No gutter and no scrollbar: the caller overlays its own.
    overlay: bool,
    /// Drawn against the bottom this frame (`set_pin_bottom`).
    pin_bottom: bool,
    /// The scrollbar track's right corners (`with_track_radius`).
    track_radius: f32,
    scroll: SmoothScroll,
    viewport: Rc<Cell<Option<Bounds<Pixels>>>>,
    content_height: Rc<Cell<f32>>,
    /// The thumb's drag (pointer y and offset at the press), the offset it
    /// asks for (applied on the next frame) and the pointer over it.
    thumb: Thumb,
}

/// A draggable scrollbar thumb's state, for scrollers of their own (the
/// game page, the sidebar list): apply `take_pending` before reading the
/// offset, then draw `scrollbar`.
#[derive(Default, Clone)]
pub struct Thumb {
    drag: Rc<Cell<Option<(f32, f32)>>>,
    pending: Rc<Cell<Option<f32>>>,
    hot: Rc<Cell<bool>>,
    /// the view to re-render (a cached view ignores a window refresh)
    view: Rc<Cell<Option<gpui::EntityId>>>,
}

impl ScrollArea {
    pub fn new() -> Self {
        Self::default()
    }

    /// Content to the edge; the caller draws an overlay scrollbar.
    pub fn overlay() -> Self {
        Self {
            overlay: true,
            ..Self::default()
        }
    }

    /// Inside a rounded box: the track's right corners follow the box's
    /// inner radius. GPUI clips children to a rectangle, so a square track
    /// would cover the box's corners.
    pub fn with_track_radius(mut self, radius: f32) -> Self {
        self.track_radius = radius;
        self
    }

    /// The right gutter the content leaves for the scrollbar.
    fn gutter(&self) -> f32 {
        if self.overlay { 0. } else { GUTTER }
    }

    /// The offset is still easing toward its target.
    pub fn animating(&self, now: Instant) -> bool {
        self.scroll.animating(now)
    }

    pub fn viewport_height(&self) -> f32 {
        self.viewport
            .get()
            .map(|b| f32::from(b.size.height))
            .unwrap_or(0.0)
    }

    /// The viewport's top edge in window coordinates (last frame).
    pub fn viewport_top(&self) -> f32 {
        self.viewport
            .get()
            .map(|b| f32::from(b.origin.y))
            .unwrap_or(0.0)
    }

    pub fn viewport_width(&self) -> f32 {
        self.viewport
            .get()
            .map(|b| f32::from(b.size.width))
            .unwrap_or(0.0)
    }

    /// The content's height (last frame).
    pub fn content_height(&self) -> f32 {
        self.content_height.get()
    }

    pub fn max(&self) -> f32 {
        (self.content_height.get() - self.viewport_height()).max(0.0)
    }

    pub fn offset(&self, now: Instant) -> f32 {
        self.scroll.offset(now)
    }

    /// The offset this frame draws: a thumb drag asked for since the last
    /// frame is applied and the offset clamped, so a page can lay out its
    /// pieces with the same offset `render` will use.
    pub fn settle(&mut self, now: Instant) -> f32 {
        let max = self.max();
        if let Some(dragged) = self.thumb.pending.take() {
            self.scroll.set(dragged.clamp(0.0, max));
        }
        self.scroll.clamp(max);
        self.scroll.offset(now)
    }

    /// A wheel event over the page. True when the offset moved.
    pub fn wheel(&mut self, event: &ScrollWheelEvent) -> bool {
        self.scroll.wheel(event, self.max(), Instant::now())
    }

    /// A new location starts at the top.
    pub fn reset(&mut self) {
        self.scroll.set(0.0);
    }

    /// A smooth scroll to `offset` over `span_ms`.
    pub fn glide_to(&mut self, offset: f32, span_ms: f32) {
        let max = self.max();
        self.scroll.glide(offset, max, Instant::now(), span_ms);
    }

    pub fn shift(&mut self, delta: f32) {
        if !self.thumb.is_dragging() {
            let max = self.max();
            self.scroll.shift(delta, max);
        }
    }

    pub fn scroll_to(&mut self, offset: f32) {
        self.scroll.set(offset.clamp(0.0, self.max()));
    }

    /// A `column-reverse` list at its end (the chat): the content's bottom
    /// sits on the viewport's with this frame's layout instead of at an
    /// offset measured last frame, so a new list's first frame and a list
    /// that grows show their end; content shorter than the viewport sits
    /// at its bottom. The caller moves the offset to `max()` next frame.
    pub fn set_pin_bottom(&mut self, pinned: bool) {
        self.pin_bottom = pinned;
    }

    /// The content filling the viewport, without scrolling (a page laid
    /// out to the window's height): the gutter stays, and the viewport is
    /// still measured for `viewport_width`. A new size lays out again.
    pub fn fixed(&mut self, content: impl IntoElement) -> AnyElement {
        self.scroll.set(0.0);
        self.content_height.set(0.0);
        let viewport = self.viewport.clone();
        let gutter = self.gutter();
        div()
            .relative()
            .size_full()
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left_0()
                    .right(px(gutter))
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(
                        canvas(
                            move |b, window, _| {
                                if viewport.get().map(|v| v.size) != Some(b.size) {
                                    // (a refresh while drawing is dropped)
                                    window.on_next_frame(|window, _| window.refresh());
                                }
                                viewport.set(Some(b));
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .inset_0(),
                    )
                    .child(content),
            )
            .into_any_element()
    }

    /// The content laid out at the current offset, with the scrollbar when
    /// it overflows. Asks for the next frame while a wheel tween runs.
    pub fn render(
        &mut self,
        now: Instant,
        window: &mut Window,
        content: impl IntoElement,
    ) -> AnyElement {
        let max = self.max();
        let offset = self.settle(now);
        if self.scroll.animating(now) {
            window.request_animation_frame();
            shell::animating();
        }
        let viewport = self.viewport.clone();
        let content_height = self.content_height.clone();
        let viewport_h = self.viewport_height();
        let content_h = content_height.get();
        let thumb = self.thumb.clone();
        let track_radius = self.track_radius;
        let scrollbar = (!self.overlay && content_h > viewport_h + 0.5 && viewport_h > 0.0)
            .then(|| scrollbar_track(viewport_h, content_h, offset, max, thumb, track_radius));
        let pin_bottom = self.pin_bottom;
        // the page's stable gutter (`.container__content`): the 9px on the
        // right stay reserved under every page, scrolling or not, and the
        // scrollbar is drawn in them, against the window's edge (the content
        // keeps its width when the scrollbar appears).
        let gutter = self.gutter();
        div()
            .relative()
            .size_full()
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left_0()
                    .right(px(gutter))
                    .overflow_hidden()
                    .child(
                        canvas(move |b, _, _| viewport.set(Some(b)), |_, _, _, _| {})
                            .absolute()
                            .inset_0(),
                    )
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .map(|d| {
                                if pin_bottom {
                                    d.bottom_0()
                                } else {
                                    d.top(px(-offset))
                                }
                            })
                            .flex()
                            .flex_col()
                            .child(
                                canvas(
                                    move |b, _, _| content_height.set(f32::from(b.size.height)),
                                    |_, _, _, _| {},
                                )
                                .absolute()
                                .inset_0(),
                            )
                            .child(content),
                    ),
            )
            .children(scrollbar)
            .into_any_element()
    }
}

/// The scrollbar: 9px, the track, a thumb (32px at least)
/// that turns white .25 under the pointer or while dragged; the drag maps
/// the pointer's travel onto the offset (the area covers the still track,
/// so the positions don't lag the moving thumb).
impl Thumb {
    /// The view that draws this scrollbar (re-rendered while it drags).
    pub fn set_view(&self, view: gpui::EntityId) {
        self.view.set(Some(view));
    }

    pub fn is_dragging(&self) -> bool {
        self.drag.get().is_some()
    }

    fn redraw(&self, window: &mut Window, cx: &mut gpui::App) {
        if let Some(view) = self.view.get() {
            gpui::AppContext::notify(cx, view);
        }
        window.refresh();
    }

    /// The offset a drag asked for since the last frame.
    pub fn take_pending(&self) -> Option<f32> {
        self.pending.take()
    }
}

pub fn scrollbar(
    track: f32,
    content: f32,
    offset: f32,
    max: f32,
    thumb: Thumb,
) -> impl IntoElement {
    scrollbar_track(track, content, offset, max, thumb, 0.)
}

/// `scrollbar` with the track's right corners rounded (`radius` 0: square).
pub fn scrollbar_track(
    track: f32,
    content: f32,
    offset: f32,
    max: f32,
    thumb: Thumb,
    radius: f32,
) -> impl IntoElement {
    use crate::theme::{self, black, hex, white};
    use gpui::{DispatchPhase, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent};
    let thumb_h = (track * track / content.max(1.0)).max(32.0).min(track);
    let y = if max <= 0.0 {
        0.0
    } else {
        (track - thumb_h) * (offset / max).clamp(0.0, 1.0)
    };
    let lit = thumb.hot.get() || thumb.drag.get().is_some();
    // a custom theme's ::-webkit-scrollbar, -track and -thumb (they apply to
    // every scroller)
    let themed = |state, pseudo| {
        crate::custom_theme::apply::pseudo_background(
            crate::custom_theme::slot::CONTENT,
            state,
            pseudo,
        )
    };
    use hydra_theme::{PseudoElement as Pe, State};
    let bar = themed(State::Normal, Pe::Scrollbar).unwrap_or(hex(theme::DARK_BACKGROUND));
    let track_color = themed(State::Normal, Pe::ScrollbarTrack).unwrap_or(black(0.2));
    let thumb_color = if lit {
        themed(State::Hover, Pe::ScrollbarThumb).unwrap_or(white(0.25))
    } else {
        themed(State::Normal, Pe::ScrollbarThumb).unwrap_or(white(0.15))
    };
    // ::-webkit-scrollbar { width } inside the 9px gutter (0: hidden, the
    // area still scrolls); the thumb's radius
    let (theme_w, theme_radius) = crate::custom_theme::apply::scrollbar_metrics();
    let bar_w = theme_w.map(|w| w.min(GUTTER)).unwrap_or(GUTTER);
    let thumb_radius = theme_radius.unwrap_or(24.0);
    div()
        .absolute()
        .top_0()
        .right_0()
        .w(px(bar_w))
        .h(px(track))
        .rounded_r(px(radius))
        .bg(bar)
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded_r(px(radius))
                .bg(track_color),
        )
        .child(
            div()
                .absolute()
                .left_0()
                .top(px(y))
                .w(px(bar_w))
                .h(px(thumb_h))
                .rounded(px(thumb_radius))
                .bg(thumb_color),
        )
        .child(
            canvas(
                |bounds, window, _| window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
                move |bounds, hitbox, window, _| {
                    let top = f32::from(bounds.origin.y);
                    let on_thumb = move |py: f32| py >= top + y && py <= top + y + thumb_h;
                    {
                        let thumb = thumb.clone();
                        let hitbox = hitbox.clone();
                        window.on_mouse_event(move |ev: &MouseDownEvent, phase, window, cx| {
                            // in the capture phase: the press is the scrollbar's,
                            // whatever the page under it does with presses
                            if phase != DispatchPhase::Capture
                                || ev.button != MouseButton::Left
                                || !hitbox.is_hovered(window)
                            {
                                return;
                            }
                            if on_thumb(f32::from(ev.position.y)) && max > 0.0 {
                                thumb.drag.set(Some((f32::from(ev.position.y), offset)));
                                thumb.redraw(window, cx);
                            }
                            cx.stop_propagation();
                        });
                    }
                    {
                        let thumb = thumb.clone();
                        let hitbox = hitbox.clone();
                        window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
                            if phase != DispatchPhase::Capture {
                                return;
                            }
                            let hot =
                                hitbox.is_hovered(window) && on_thumb(f32::from(ev.position.y));
                            if thumb.hot.replace(hot) != hot {
                                thumb.redraw(window, cx);
                            }
                            let Some((start_y, start)) = thumb.drag.get() else {
                                return;
                            };
                            if ev.pressed_button != Some(MouseButton::Left) {
                                thumb.drag.set(None);
                                thumb.redraw(window, cx);
                                return;
                            }
                            if track > thumb_h {
                                let to = start
                                    + (f32::from(ev.position.y) - start_y) * max
                                        / (track - thumb_h);
                                thumb.pending.set(Some(to.clamp(0.0, max)));
                                thumb.redraw(window, cx);
                            }
                        });
                    }
                    window.on_mouse_event(move |ev: &MouseUpEvent, phase, window, cx| {
                        if phase == DispatchPhase::Capture
                            && ev.button == MouseButton::Left
                            && thumb.drag.take().is_some()
                        {
                            thumb.redraw(window, cx);
                        }
                    });
                },
            )
            .absolute()
            .inset_0(),
        )
}
