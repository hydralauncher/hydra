//! The leaderboard toast's 44px tile and the rank chip (also on the slam's
//! card).
//!
//! - A game board: the game's hero (else its cover) as the background under
//!   a rgba(13, 13, 13, .55) shade, in a 1px white .12 border, with its logo
//!   (else its icon) 37px, object-fit contain; the metric's icon without one.
//! - Otherwise the gradient tile (a 1px border from #3ad1ff to #b05cff at
//!   135deg around #141418 tinted 160deg from rgba(58, 209, 255, .18) to
//!   rgba(176, 92, 255, .22)) with the camera (a missing photo), your own
//!   avatar (a friends board: 28px, the #141418 border and a 1px violet
//!   ring) or the metric's icon.

use std::sync::Arc;

use gpui::{
    AnyElement, BoxShadow, ColorSpace, FontWeight, IntoElement, ObjectFit, ParentElement,
    RenderImage, Styled, StyledImage, div, img, linear_color_stop, linear_gradient, point,
    prelude::*, px, svg,
};

use super::Info;
use crate::assets::icon;
use crate::theme::{self, hex, rgba8, white};

const TILE: f32 = 44.0;
const TILE_BG: u32 = 0x141418;
const UP: u32 = 0x4ade80;
const DOWN: u32 = 0xff6b81;

fn metric_glyph(metric: &str) -> AnyElement {
    svg()
        .path(crate::pages::leaderboards::metric_icon(metric))
        .size(px(20.))
        .text_color(hex(theme::MUTED))
        .into_any_element()
}

/// The gradient tile.
fn gradient_tile(content: AnyElement) -> AnyElement {
    let srgb = |g: gpui::Background| g.color_space(ColorSpace::Srgb);
    div()
        .relative()
        .size(px(TILE))
        .flex_none()
        .rounded(px(8.))
        .bg(srgb(linear_gradient(
            135.,
            linear_color_stop(hex(0x3ad1ff), 0.),
            linear_color_stop(hex(0xb05cff), 1.),
        )))
        .child(
            div()
                .absolute()
                .inset(px(1.))
                .rounded(px(7.))
                .bg(hex(TILE_BG))
                .child(div().size_full().rounded(px(7.)).bg(srgb(linear_gradient(
                    160.,
                    linear_color_stop(rgba8(58, 209, 255, 0.18), 0.),
                    linear_color_stop(rgba8(176, 92, 255, 0.22), 1.),
                )))),
        )
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(content),
        )
        .into_any_element()
}

/// A game board's tile.
fn game_tile(
    metric: &str,
    hero: Option<Arc<RenderImage>>,
    logo: Option<Arc<RenderImage>>,
) -> AnyElement {
    div()
        .relative()
        .size(px(TILE))
        .flex_none()
        .rounded(px(8.))
        .bg(hex(TILE_BG))
        .when_some(hero, |d, hero| {
            d.child(
                div()
                    .absolute()
                    .inset_0()
                    .child(crate::components::cover::cover_rounded(hero, 8.)),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(8.))
                    .bg(rgba8(13, 13, 13, 0.55)),
            )
        })
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(8.))
                .border_1()
                .border_color(white(0.12))
                .flex()
                .items_center()
                .justify_center()
                .child(match logo {
                    Some(logo) => img(logo)
                        .size(px(super::TILE_LOGO))
                        .object_fit(ObjectFit::Contain)
                        .into_any_element(),
                    None => metric_glyph(metric),
                }),
        )
        .into_any_element()
}

/// The toast's tile: the camera, a game board's art, your avatar or the
/// metric's icon.
pub fn notification_icon(
    info: &Info,
    hero: Option<Arc<RenderImage>>,
    logo: Option<Arc<RenderImage>>,
    avatar: Option<Arc<RenderImage>>,
) -> AnyElement {
    let tile = if info.missing_photo {
        gradient_tile(
            svg()
                .path(icon("device-camera-20"))
                .size(px(20.))
                .text_color(hex(theme::MUTED))
                .into_any_element(),
        )
    } else if info.game.is_some() {
        game_tile(&info.metric, hero, logo)
    } else if info.friends {
        gradient_tile(match avatar {
            // your avatar: 28px with a 2px #141418 border, then the 1px ring
            Some(avatar) => div()
                .size(px(28.))
                .rounded(px(4.))
                .bg(hex(TILE_BG))
                .p(px(2.))
                .shadow(vec![BoxShadow {
                    color: rgba8(176, 92, 255, 0.7).into(),
                    offset: point(px(0.), px(0.)),
                    blur_radius: px(0.),
                    spread_radius: px(1.),
                    inset: false,
                }])
                .child(crate::components::cover::cover_rounded(avatar, 2.))
                .into_any_element(),
            None => metric_glyph("friends"),
        })
    } else {
        gradient_tile(metric_glyph(&info.metric))
    };
    div()
        .relative()
        .size(px(TILE))
        .flex_none()
        .child(tile)
        .into_any_element()
}

/// The rank chip: ▲ / ▼ and the places moved; nothing without a previous
/// rank.
pub fn rank_chip(info: &Info) -> Option<AnyElement> {
    let delta = info.delta()?;
    let (color, bg) = if info.down {
        (DOWN, rgba8(255, 107, 129, 0.12))
    } else {
        (UP, rgba8(74, 222, 128, 0.12))
    };
    Some(
        div()
            .flex_none()
            .h(px(22.))
            .px(px(8.))
            .flex()
            .items_center()
            .rounded(px(6.))
            .bg(bg)
            .text_color(hex(color))
            .text_size(px(theme::SMALL_SIZE))
            .font_weight(FontWeight::BOLD)
            .child(format!("{}{delta}", if info.down { "▼" } else { "▲" }))
            .into_any_element(),
    )
}
