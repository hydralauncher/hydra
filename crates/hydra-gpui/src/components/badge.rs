//! components/badge: 11px text in a 6px-radius chip, white .1 fill, white
//! .2 border, `backdrop-filter: blur(10px)`, `box-shadow: 0 2px 4px
//! rgba(0,0,0,.1)`.

use std::rc::Rc;

use gpui::{
    BoxShadow, Edges, IntoElement, PaintQuad, ParentElement, SharedString, Styled, canvas, div,
    prelude::FluentBuilder, px,
};

use crate::frost::Backdrop;
use crate::theme::{self, black, hex, white};

const RADIUS: f32 = 6.0;

pub fn badge(text: impl Into<SharedString>) -> impl IntoElement {
    badge_in(crate::custom_theme::slot::BADGE, text)
}

/// A badge as the custom theme's `slot` (`.game-card__download-options
/// .badge`, `.game-item__repackers .badge`).
pub fn badge_in(slot: &'static str, text: impl Into<SharedString>) -> impl IntoElement {
    badge_box(slot, true)
        .flex_none()
        .whitespace_nowrap()
        .child(text.into())
}

/// [`badge_in`] without its own live `backdrop_blur` (the catalogue's rows,
/// where it redid a blur for every badge on every frame). Over the native
/// look's flat row it looks the same; over a theme's translucent row the
/// backdrop shows through sharp. A theme's own badge blur still applies.
pub fn flat_badge_in(slot: &'static str, text: impl Into<SharedString>) -> impl IntoElement {
    badge_box(slot, false)
        .flex_none()
        .whitespace_nowrap()
        .child(text.into())
}

/// [`badge`] in a row that wraps (the classics cards' sources): never wider
/// than its row, a name too long for it wraps inside the badge instead of
/// being cut off. On the card's flat fill, so without the live blur, as
/// [`flat_badge_in`].
pub fn wrapping_badge(text: impl Into<SharedString>) -> impl IntoElement {
    badge_box(crate::custom_theme::slot::BADGE, false)
        .min_w_0()
        .max_w_full()
        .child(text.into())
}

/// The badge's chip, without its sizing and text.
fn badge_box(slot: &'static str, blur: bool) -> gpui::Div {
    div()
        .px(px(8.))
        .py(px(4.))
        .rounded(px(RADIUS))
        .border_1()
        .border_color(white(0.2))
        .bg(white(0.1))
        .when(blur, |d| d.backdrop_blur(px(10.)))
        .shadow(vec![
            BoxShadow::new(px(0.), px(2.), black(0.1)).blur_radius(px(4.)),
        ])
        .text_size(px(theme::TINY_SIZE))
        .line_height(px(15.))
        .text_color(hex(theme::MUTED))
        .map(|d| {
            crate::custom_theme::apply::text(crate::custom_theme::apply::surface(d, slot, 6.), slot)
        })
        .map(|d| {
            crate::custom_theme::apply::boxed(d, slot, crate::custom_theme::apply::BoxProps::INNER)
        })
}

/// The badge over a still picture: its blur is the picture's pre-blurred
/// slice (frost.rs) instead of a live `backdrop_blur`, which redid the blur
/// for every badge on every frame.
pub fn frosted_badge(text: impl Into<SharedString>, backdrop: Rc<Backdrop>) -> impl IntoElement {
    div()
        .relative()
        .flex_none()
        // the padding plus the 1px border the canvas paints
        .px(px(9.))
        .py(px(5.))
        .shadow(vec![
            BoxShadow::new(px(0.), px(2.), black(0.1)).blur_radius(px(4.)),
        ])
        .rounded(px(RADIUS))
        // the blurred backdrop, then the chip's fill and border over it
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, cx| {
                    backdrop.paint(bounds, RADIUS, window, cx);
                    window.paint_quad(
                        PaintQuad::new(bounds)
                            .background(white(0.1))
                            .border_widths(Edges::all(px(1.)))
                            .border_color(white(0.2))
                            .corner_radii(crate::geom::radii(RADIUS)),
                    );
                },
            )
            .absolute()
            .inset_0(),
        )
        .child(
            div()
                .relative()
                .text_size(px(theme::TINY_SIZE))
                .line_height(px(15.))
                .text_color(hex(theme::MUTED))
                .whitespace_nowrap()
                .child(text.into()),
        )
}
