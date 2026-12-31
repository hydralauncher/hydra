//! A loading skeleton: a #1c1c1c box with the highlight band sweeping
//! across every 1.5s. The view that shows one asks for animation frames.
//! Under reduced motion (Windows' "Show animations" off, or software
//! rendering) the band is gone and the box stays still.

use std::time::Instant;

use gpui::{
    Bounds, IntoElement, PaintQuad, ParentElement, Pixels, Rgba, Styled, canvas, div, point,
    prelude::*, px, size,
};

use crate::theme::{self, hex};

/// The shimmer: `linear-gradient(90deg, base 25%, highlight 50%, base 75%)
/// / 200%` moving from 200% to -200% every 1.5s.
pub fn paint(
    window: &mut gpui::Window,
    bounds: Bounds<Pixels>,
    radius: f32,
    started: Instant,
    light: Rgba,
) {
    use crate::custom_theme::{apply, slot};
    // span.react-loading-skeleton: the theme's base color and corners; its
    // `::after` (the sweeping band) hidden or `animation: none` stops it
    let base = apply::background_color(slot::SKELETON).unwrap_or(hex(0x1c1c1c));
    let corners = apply::radii(slot::SKELETON, radius);
    window.paint_quad(
        PaintQuad::new(bounds)
            .background(base)
            .corner_radii(corners),
    );
    if apply::pseudo_hidden(slot::SKELETON, hydra_theme::PseudoElement::After)
        || apply::animation_off(slot::SKELETON)
        || crate::components::gamification::reduced_motion()
    {
        return;
    }
    let light = apply::pseudo_background(
        slot::SKELETON,
        hydra_theme::State::Normal,
        hydra_theme::PseudoElement::After,
    )
    .unwrap_or(light);
    let w = f32::from(bounds.size.width);
    let t = (started.elapsed().as_secs_f32() / 1.5).fract();
    // The tile is 2W wide; its bright band is centered at W within the tile.
    let offset = -2.0 * w + 4.0 * w * t;
    for k in -2..=2 {
        let center = offset + w + k as f32 * 2.0 * w;
        paint_band(
            window,
            bounds,
            corners,
            (center - 0.5 * w, center, center + 0.5 * w),
            light,
        );
    }
}

/// A shimmer band over a box: `light` fades in from nothing at `left` to
/// full at `center`, then out again by `right` (x from the box's left edge).
/// Nothing is painted outside the band, so a translucent box keeps its own
/// color there.
///
/// Each half of the band is a quad the size of the whole box with the box's
/// own corners, clipped to its half's strip, so the rounded corners clip the
/// band at every position (a canvas or a div's overflow only clips square,
/// and a quad cut to the band's own width would draw square edges over a
/// round box). The strips share the band's center, where both halves are at
/// full `light`, and a gradient holds its end colors past its stops. Each
/// quad keeps one color with only its alpha moving, so the result is the
/// same in any color space.
pub fn paint_band(
    window: &mut gpui::Window,
    bounds: Bounds<Pixels>,
    corners: gpui::Corners<Pixels>,
    (left, center, right): (f32, f32, f32),
    light: Rgba,
) {
    let w = f32::from(bounds.size.width);
    if w <= 0.0 || center <= left || right <= center {
        return;
    }
    let clear = theme::with_alpha(light, 0.0);
    for (from, to, c0, c1) in [(left, center, clear, light), (center, right, light, clear)] {
        let (x0, x1) = (from.max(0.0), to.min(w));
        if x1 <= x0 {
            continue;
        }
        let strip = Bounds {
            origin: point(bounds.origin.x + px(x0), bounds.origin.y),
            size: size(px(x1 - x0), bounds.size.height),
        };
        let mask = gpui::ContentMask {
            bounds: strip,
            ..Default::default()
        };
        window.with_content_mask(Some(mask), |window| {
            window.paint_quad(
                PaintQuad::new(bounds).corner_radii(corners).background(
                    gpui::linear_gradient(
                        90.0,
                        gpui::linear_color_stop(c0, from / w),
                        gpui::linear_color_stop(c1, to / w),
                    )
                    .color_space(gpui::ColorSpace::Srgb),
                ),
            );
        });
    }
}

/// A skeleton box, `w` wide (or the full width) and `h` tall.
pub fn skeleton(
    w: Option<f32>,
    h: f32,
    radius: f32,
    started: Instant,
    highlight: Rgba,
) -> impl IntoElement {
    div()
        .h(px(h))
        .map(|d| match w {
            Some(w) => d.w(px(w)).flex_none(),
            None => d.w_full(),
        })
        .rounded(px(radius))
        .overflow_hidden()
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    paint(window, bounds, radius, started, highlight);
                    // the shimmer keeps running whoever draws it (a still
                    // box under reduced motion needs no frames)
                    if !crate::components::gamification::reduced_motion() {
                        crate::pace::request_frame(window, crate::pace::DECORATIVE);
                    }
                },
            )
            .size_full(),
        )
}
