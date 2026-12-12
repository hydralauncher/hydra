//! The animated wheel for GPUI's own scrollers (an `overflow_y_scroll` div
//! or a `uniform_list`, which keep their virtualization and scrollbar): a
//! layer over the scroller takes the wheel in the capture phase and eases
//! the scroller's ScrollHandle there (scroll.rs). A drag of the scrollbar
//! or a jump the list makes itself is followed, not fought.
//!
//! In a view: keep a `SmoothWheel` with the scroller's handle, put the
//! scroller in a `relative()` box and add `wheel.layer(handle)` as that box's
//! last child.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    DispatchPhase, Hitbox, HitboxBehavior, IntoElement, Pixels, ScrollHandle, ScrollWheelEvent,
    Styled, Window, canvas, point, px,
};

use crate::scroll::SmoothScroll;

#[derive(Clone, Default)]
pub struct SmoothWheel {
    scroll: Rc<RefCell<SmoothScroll>>,
    eased: Rc<Cell<Option<f32>>>,
}

impl SmoothWheel {
    pub fn new() -> Self {
        Self::default()
    }

    /// The wheel layer over the scroller that `handle` tracks.
    pub fn layer(&self, handle: ScrollHandle) -> impl IntoElement {
        let wheel = self.clone();
        canvas(
            // a hitbox that leaves the rows under it hovered and clickable
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |_, hitbox, window, _| wheel.paint(handle, hitbox, window),
        )
        .absolute()
        .inset_0()
    }

    pub(crate) fn jump(&self, offset: Pixels) {
        self.eased.set(None);
        self.scroll.borrow_mut().set(-f32::from(offset));
    }

    pub(crate) fn paint(&self, handle: ScrollHandle, hitbox: Hitbox, window: &mut Window) {
        let state = self.scroll.clone();
        let now = Instant::now();
        {
            let mut s = state.borrow_mut();
            let actual = -f32::from(handle.offset().y);
            if s.animating(now) {
                let y = s.offset(now);
                handle.set_offset(point(handle.offset().x, px(-y)));
                self.eased.set(Some(y));
                window.request_animation_frame();
            } else if self
                .eased
                .take()
                .is_some_and(|eased| (eased - actual).abs() <= 0.5)
            {
                handle.set_offset(point(handle.offset().x, px(-s.offset(now))));
                window.request_animation_frame();
            } else if (s.target() - actual).abs() > 0.5 {
                // the scrollbar, the keyboard or the list moved it
                s.set(actual);
            }
        }
        window.on_mouse_event(move |event: &ScrollWheelEvent, phase, window, cx| {
            if phase != DispatchPhase::Capture || !hitbox.should_handle_scroll(window) {
                return;
            }
            let max = f32::from(handle.max_offset().y);
            if max <= 0.0 {
                // nothing to scroll here: the page under it takes it
                return;
            }
            let now = Instant::now();
            let moved = state.borrow_mut().wheel(event, max, now);
            if moved {
                let y = state.borrow().offset(now);
                handle.set_offset(point(handle.offset().x, px(-y)));
                // the native scroller doesn't move it again
                cx.stop_propagation();
                window.refresh();
            }
        });
    }
}
