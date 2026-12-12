//! The full-window layer under a modal, its background faded from
//! transparent to black at 0.7 (200ms ease-in-out), the modal centered in it
//! with 12px of padding.

use gpui::{Div, InteractiveElement, Styled, div, prelude::FluentBuilder, px};

use crate::big_picture::theme;

/// The backdrop at fade `t` (0 to 1). `blur`: a backdrop blur radius (the
/// power menu's 12px). A press on it (its dialog's included) ends here,
/// after the caller's own press handlers: nothing under it gets one, the
/// window's text fields included. The modals also occlude it
/// (`overlay::block_presses` together); the lightboxes don't, so the
/// window's root still sees the pointer under them (the input mode, the
/// keyboard's outside press).
pub fn backdrop(t: f32, blur: Option<f32>) -> Div {
    div()
        .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .flex()
        .justify_center()
        .items_center()
        .p(px(theme::spacing(3.)))
        .bg(crate::big_picture::theme::black(0.7 * t))
        .map(|d| match blur {
            Some(radius) => d.backdrop_blur(px(radius)),
            None => d,
        })
}
