//! The Xbox "X" button's glyph, drawn for every controller (there are no
//! per-brand glyphs), 24px with the picture inset by 12.5%.

use gpui::{Div, ParentElement, Styled, div, px};

/// The "X" button's glyph (the only glyph there is).
pub fn controller_button_glyph() -> Div {
    div()
        .relative()
        .flex_none()
        .size(px(24.))
        .overflow_hidden()
        .child(
            // the picture, inset by 12.5%
            div()
                .absolute()
                .top(px(3.))
                .left(px(3.))
                .size(px(18.))
                .child(super::icon(
                    "xbox-button-x",
                    18.,
                    crate::big_picture::theme::white(1.),
                )),
        )
}
