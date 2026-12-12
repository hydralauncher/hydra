//! object-fit: cover that crops from the middle.
//!
//! GPUI CE's `img` gives itself the image's aspect ratio, so an in-flow
//! `img(..).size_full()` takes the image's own height instead of its box's
//! and a tall picture shows its top. Absolutely placed with insets and full
//! size it takes the box exactly, and ObjectFit::Cover centers the crop.

use gpui::{Corners, Div, ImageSource, ParentElement, Pixels, Styled, StyledImage, div, img, px};

/// A box filling its parent with `source` covering it, cropped around the
/// middle.
pub fn cover(source: impl Into<ImageSource>) -> Div {
    cover_rounded(source, 0.0)
}

/// `cover` with the image's own corners rounded (a div's clip stays square).
pub fn cover_rounded(source: impl Into<ImageSource>, radius: f32) -> Div {
    cover_corners(source, Corners::all(px(radius)))
}

/// `cover` with each corner rounded on its own (an image in a grid rounds
/// only the corners it shares with its frame).
pub fn cover_corners(source: impl Into<ImageSource>, radii: Corners<Pixels>) -> Div {
    div().relative().size_full().child(
        img(source)
            .absolute()
            .inset_0()
            .size_full()
            .rounded_tl(radii.top_left)
            .rounded_tr(radii.top_right)
            .rounded_br(radii.bottom_right)
            .rounded_bl(radii.bottom_left)
            .object_fit(gpui::ObjectFit::Cover),
    )
}
