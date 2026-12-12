//! A 1px line (white at 0.1) centered in its container.

use gpui::{Div, ParentElement, Styled, div, px};

use crate::big_picture::theme::white;

/// A horizontal divider. `padding` is the container's own (the
/// sidebar gives it `32px 14px`).
pub fn horizontal(padding_y: f32, padding_x: f32) -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .w_full()
        .py(px(padding_y))
        .px(px(padding_x))
        .child(div().w_full().h(px(1.)).min_h(px(1.)).bg(white(0.1)))
}

/// A vertical divider.
pub fn vertical() -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(px(1.))
        .h_full()
        .child(div().w(px(1.)).min_w(px(1.)).h_full().bg(white(0.1)))
}
