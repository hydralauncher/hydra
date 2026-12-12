//! Text in a typography variant (`.typography--<variant>`): `--text`,
//! with the variant's size and weight. Line heights are `normal` except
//! h1's 3.5rem.

use gpui::{Div, FontWeight, ParentElement, SharedString, Styled, div, px};

use crate::big_picture::theme;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    H1,
    H2,
    H3,
    H4,
    H5,
    H6,
    Body,
    Label,
}

impl Variant {
    /// (font-size, font-weight)
    pub fn metrics(self) -> (f32, FontWeight) {
        match self {
            Variant::H1 => (40., FontWeight::BOLD),
            Variant::H2 => (32., FontWeight::BOLD),
            Variant::H3 => (24., FontWeight::BOLD),
            Variant::H4 => (20., FontWeight::BOLD),
            Variant::H5 => (16., FontWeight::BOLD),
            Variant::H6 => (14., FontWeight::BOLD),
            Variant::Body | Variant::Label => (14., FontWeight::NORMAL),
        }
    }
}

/// Text in the variant's look.
pub fn typography(variant: Variant, text: impl Into<SharedString>) -> Div {
    let (size, weight) = variant.metrics();
    div()
        .text_color(theme::text())
        .text_size(px(size))
        .font_weight(weight)
        .line_height(if variant == Variant::H1 {
            px(56.)
        } else {
            theme::normal_line_height(size)
        })
        .child(text.into())
}
