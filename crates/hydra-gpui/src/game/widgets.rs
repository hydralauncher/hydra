//! Small pieces the game page repeats: Hydra's outline button, the skeleton
//! shimmer, round overlay buttons.

use std::time::Instant;

use gpui::{
    Bounds, Div, ElementId, InteractiveElement, IntoElement, MotionDurationExt, ParentElement,
    Pixels, SharedString, Stateful, Styled, canvas, div, millis, prelude::*, px, svg,
};

use crate::assets::icon;
use crate::theme::{self, ease, hex, white};

/// Hydra's outline button with a `border` color (the hero's is the muted
/// color): 40px, radius 8, 1px border, hover white .1 over 200ms. An icon
/// alone keeps the 16px sides (Favorite and Pin are 50px wide).
pub fn outline_button(
    id: impl Into<ElementId>,
    glyph: Option<&'static str>,
    label: Option<SharedString>,
    border: gpui::Rgba,
) -> Stateful<Div> {
    outline_button_with(id, glyph, label, border, true)
}

/// `outline_button` that can be disabled (no hover, the not-allowed
/// cursor). GPUI allows one hover style per element, so a
/// disabled button must not get the enabled one first.
pub fn outline_button_with(
    id: impl Into<ElementId>,
    glyph: Option<&'static str>,
    label: Option<SharedString>,
    border: gpui::Rgba,
    enabled: bool,
) -> Stateful<Div> {
    outline_button_in(
        crate::custom_theme::slot::BUTTON_OUTLINE,
        id,
        glyph,
        label,
        border,
        enabled,
    )
}

/// `outline_button_with` as the custom theme's `slot` (the hero panel's
/// actions are `.hero-panel-actions__action`).
pub fn outline_button_in(
    slot: &'static str,
    id: impl Into<ElementId>,
    glyph: Option<&'static str>,
    label: Option<SharedString>,
    border: gpui::Rgba,
    enabled: bool,
) -> Stateful<Div> {
    use crate::custom_theme::apply;
    let color = apply::text_color(slot).unwrap_or(hex(theme::MUTED));
    let glyph_color = apply::icon_color(slot).unwrap_or(color);
    div()
        .id(id)
        .h(px(40.))
        .px(px(if label.is_some() { 17. } else { 16. }))
        .rounded(px(8.))
        .border_1()
        .border_color(border)
        .bg(white(0.0))
        .map(|d| apply::text(apply::surface(d, slot, 8.), slot))
        .map(|d| apply::boxed(d, slot, apply::BoxProps::INNER_HEIGHT))
        .transitions(|t| {
            crate::custom_theme::apply::eased(t.bg(millis(200).with_easing(ease)), slot)
        })
        .when(enabled, |d| {
            d.hover(move |s| apply::hover(s.bg(white(0.1)), slot))
                .active(move |s| apply::active(s, slot))
                .cursor_pointer()
        })
        .when(!enabled, |d| {
            d.cursor(gpui::CursorStyle::OperationNotAllowed)
        })
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .when_some(glyph, |d, g| {
            d.child(
                svg()
                    .path(icon(g))
                    .size(px(16.))
                    .flex_none()
                    .text_color(glyph_color),
            )
        })
        .when_some(label, |d, l| {
            d.child(
                div()
                    .text_size(px(theme::BUTTON_SIZE))
                    .text_color(color)
                    .whitespace_nowrap()
                    .child(l),
            )
        })
}

/// The game page's skeleton colors (#1c1c1c, #2a2a2a).
pub fn paint_skeleton(
    window: &mut gpui::Window,
    bounds: Bounds<Pixels>,
    radius: f32,
    started: Instant,
) {
    crate::components::skeleton::paint(window, bounds, radius, started, hex(0x2a2a2a));
}

pub fn skeleton(w: Option<f32>, h: f32, radius: f32, started: Instant) -> impl IntoElement {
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
                move |bounds, _, window, _| paint_skeleton(window, bounds, radius, started),
            )
            .size_full(),
        )
}

/// A round button: a circle with rest/hover fills (150ms).
pub fn round_button(
    id: impl Into<ElementId>,
    glyph: &'static str,
    size_px: f32,
    icon_px: f32,
    alpha: f32,
) -> Stateful<Div> {
    round_button_in(None, id, glyph, size_px, icon_px, alpha)
}

/// `round_button` with a theme slot: its style, hover and timing over the
/// native ones, and its text color on the glyph.
pub fn round_button_in(
    slot: Option<&'static str>,
    id: impl Into<ElementId>,
    glyph: &'static str,
    size_px: f32,
    icon_px: f32,
    alpha: f32,
) -> Stateful<Div> {
    use crate::custom_theme::apply;
    let glyph_color = slot
        .and_then(apply::text_color)
        .map(|c| theme::with_alpha(c, alpha))
        .unwrap_or(white(alpha));
    div()
        .id(id)
        .size(px(size_px))
        .rounded(px(size_px / 2.0))
        .bg(theme::black(0.4 * alpha))
        .when_some(slot, |d, slot| apply::surface(d, slot, size_px / 2.0))
        .transitions(move |t| {
            let t = t.bg(millis(150).with_easing(ease));
            match slot {
                Some(slot) => apply::eased(t, slot),
                None => t,
            }
        })
        .hover(move |s| {
            let s = s.bg(theme::black(0.6 * alpha));
            match slot {
                Some(slot) => apply::hover(s, slot),
                None => s,
            }
        })
        .cursor_pointer()
        // a button's click is not also the slide's click (play/pause, lightbox)
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .flex()
        .items_center()
        .justify_center()
        .child(
            svg()
                .path(icon(glyph))
                .size(px(icon_px))
                .text_color(glyph_color),
        )
}

/// Bold white text with a `2px 2px 4px rgba(0, 0, 0, 0.8)` shadow (the
/// logo's text): GPUI draws no text shadows, so a black copy blurred by
/// 2px (the 4px radius) sits 2px right and down behind it.
pub fn shadowed_text(text: SharedString, size: f32, line_height: f32, width: f32) -> Div {
    let styled = |d: Div| {
        d.w(px(width))
            .text_size(px(size))
            .line_height(gpui::relative(line_height))
            .font_weight(gpui::FontWeight::BOLD)
    };
    div()
        .relative()
        .child(
            styled(div())
                .absolute()
                .left(px(2.))
                .top(px(2.))
                .text_color(theme::black(0.8))
                .blur(px(2.))
                .child(text.clone()),
        )
        .child(
            styled(div())
                .relative()
                .text_color(hex(0xffffff))
                .child(text),
        )
}
