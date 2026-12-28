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
    window.paint_quad(
        PaintQuad::new(bounds)
            .background(base)
            .corner_radii(apply::radii(slot::SKELETON, radius)),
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
        let (left, right) = (center - 0.5 * w, center + 0.5 * w);
        if right < 0.0 || left > w {
            continue;
        }
        for (a, b, c0, c1) in [(left, center, base, light), (center, right, light, base)] {
            let (x0, x1) = (a.max(0.0), b.min(w));
            if x1 <= x0 {
                continue;
            }
            // The visible part of the half band, colors at its clipped ends.
            let lerp = |x: f32| (x - a) / (b - a);
            let band = Bounds {
                origin: point(bounds.origin.x + px(x0), bounds.origin.y),
                size: size(px(x1 - x0), bounds.size.height),
            };
            // the band is clipped by the rounded box: a band that reaches
            // the box's side takes that side's corners (a div's overflow
            // clips square)
            let corner = px(radius);
            let (at_left, at_right) = (x0 <= 0.0, x1 >= w);
            let radii = gpui::Corners {
                top_left: if at_left { corner } else { px(0.) },
                bottom_left: if at_left { corner } else { px(0.) },
                top_right: if at_right { corner } else { px(0.) },
                bottom_right: if at_right { corner } else { px(0.) },
            };
            window.paint_quad(
                PaintQuad::new(band).corner_radii(radii).background(
                    gpui::linear_gradient(
                        90.0,
                        gpui::linear_color_stop(theme::mix(c0, c1, lerp(x0)), 0.0),
                        gpui::linear_color_stop(theme::mix(c0, c1, lerp(x1)), 1.0),
                    )
                    .color_space(gpui::ColorSpace::Srgb),
                ),
            );
        }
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
