//! The chat window's transform keyframes, as element transforms.

use gpui::{ElementTransform, px, relative};

use crate::theme;

/// cubic-bezier(0.34, 1.4, 0.64, 1): the overshooting curve of the pops.
pub(super) fn overshoot(t: f32) -> f32 {
    theme::cubic_bezier(0.34, 1.4, 0.64, 1.0, t)
}

/// The badge pop at `t` (0..1 of its duration): opacity and scale.
/// Keyframes 0% (0, .3), 70% (1, 1.15), 100% (1, 1), the timing function
/// applied to each segment.
pub(super) fn badge_in(t: f32) -> (f32, f32) {
    let t = t.clamp(0.0, 1.0);
    if t < 0.7 {
        let u = overshoot(t / 0.7);
        (u.clamp(0.0, 1.0), 0.3 + 0.85 * u)
    } else {
        let u = overshoot((t - 0.7) / 0.3);
        (1.0, 1.15 - 0.15 * u)
    }
}

/// A popover's entrance at eased progress `e`: translateY(4px) scale(.94)
/// to none, around the bottom corner on the `right` or left side.
pub(super) fn popover_in(e: f32, right: bool) -> ElementTransform {
    ElementTransform::translate(px(0.), px(4. * (1. - e)))
        .then_scale(0.94 + 0.06 * e)
        .origin(relative(if right { 1. } else { 0. }), relative(1.))
}

/// A quick reaction's entrance at eased progress `e`: translateY(6px)
/// scale(.6) to none, around the center.
pub(super) fn option_in(e: f32) -> ElementTransform {
    ElementTransform::translate(px(0.), px(6. * (1. - e))).then_scale(0.6 + 0.4 * e)
}
