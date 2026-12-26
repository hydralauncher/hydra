//! Big Picture's shared components, one file per component.

pub mod accordion;
pub mod backdrop;
pub mod bumper_badge;
pub mod button;
pub mod challenge_game_card;
pub mod checkbox;
pub mod chip;
pub mod confetti;
pub mod context_menu;
pub mod controller_button_glyph;
pub mod copy_size;
pub mod diagnostics;
pub mod divider;
pub mod download_source_card;
pub mod dropdown_select;
pub mod empty_state;
pub mod focus_carousel;
pub mod fx;
pub mod game_card;
pub mod game_context_menu_items;
pub mod horizontal_card;
pub mod horizontal_store_game_card;
pub mod image_lightbox;
pub mod inline_text_field;
pub mod input;
pub mod list_card;
pub mod modal;
pub mod prefix_question;
pub mod proton_choices;
pub mod route_anchor;
pub mod scroll_area;
pub mod segmented_control;
pub mod sidebar_modal;
pub mod skeleton;
pub mod source_anchor;
pub mod tabs;
pub mod toast;
pub mod tooltip;
pub mod tv_dialog;
pub mod tv_section;
pub mod typography;
pub mod user_profile;
pub mod vertical_game_card;
pub mod vertical_store_game_card;
pub mod virtual_keyboard;

use gpui::{Rgba, Styled, Svg, px, svg};

/// A phosphor icon from the `assets/icons/bp-<name>.svg` files, tinted with
/// `color`.
pub fn icon(name: &str, size: f32, color: Rgba) -> Svg {
    svg()
        .path(crate::assets::icon(&format!("bp-{name}")))
        .pixel_exact()
        .size(px(size))
        .flex_none()
        .text_color(color)
}

/// One literal through the exact-text translation: a literal Big Picture
/// renders, in any language, becomes the current language's text.
pub fn exact(text: &str) -> gpui::SharedString {
    crate::app::i18n().exact(text).into()
}

/// `transition: <property> 0.2s ease-in-out`, Big Picture's usual timing.
pub fn ease_in_out_200() -> gpui::Motion {
    css(200, crate::theme::ease_in_out)
}

/// `transition: <property> <ms> <easing>`
pub fn css(ms: u64, easing: fn(f32) -> f32) -> gpui::Motion {
    use gpui::MotionDurationExt;
    gpui::millis(ms).with_easing(easing)
}

/// `outline: <width>px solid <color>; outline-offset: <offset>px` around a
/// box with `border-radius: <radius>`: drawn outside the border box, its
/// corners following the radius grown by the offset.
pub fn outline(width: f32, offset: f32, radius: f32, color: Rgba) -> gpui::Div {
    outline_around_border(width, offset, radius, 0., color)
}

/// [`outline`] for a box with a `border` of its own: an absolute child sits
/// in the padding box, so it reaches out over the border too.
pub fn outline_around_border(
    width: f32,
    offset: f32,
    radius: f32,
    border: f32,
    color: Rgba,
) -> gpui::Div {
    use gpui::div;
    let out = width + offset + border;
    div()
        .absolute()
        .top(px(-out))
        .left(px(-out))
        .right(px(-out))
        .bottom(px(-out))
        .when(radius > 0., |d| d.rounded(px(radius + width + offset)))
        .border(px(width))
        .border_color(color)
}

use gpui::prelude::FluentBuilder;

/// [`outline`] whose `outline-color` has a transition (`outline-color 0.2s
/// ease-in-out` on a box with `outline: none` until it is focus-visible):
/// the style appears and goes at once, the colour eases from `from`
/// (`currentColor`) to `to`. Always in the tree (under `id`), so the colour
/// keeps easing while it is hidden.
pub fn outline_transition(
    id: impl Into<gpui::ElementId>,
    visible: bool,
    (width, offset, radius, border): (f32, f32, f32, f32),
    from: Rgba,
    to: Rgba,
    ms: u64,
) -> gpui::Stateful<gpui::Div> {
    use gpui::{InteractiveElement, StatefulInteractiveElement};
    let shown = outline_around_border(
        if visible { width } else { 0. },
        offset + if visible { 0. } else { width },
        radius,
        border,
        if visible { to } else { from },
    );
    shown
        .id(id)
        .transitions(|t| t.border_color(css(ms, crate::theme::ease_in_out)))
}

/// A portal built inside a page (a modal's): drawn over the whole window
/// from its top left, after everything else.
pub fn window_portal(el: gpui::AnyElement, window: &gpui::Window) -> gpui::AnyElement {
    use gpui::{IntoElement, ParentElement, div};
    let size = window.viewport_size();
    gpui::deferred(
        gpui::anchored()
            .position(gpui::point(px(0.), px(0.)))
            .child(div().w(size.width).h(size.height).child(el)),
    )
    .priority(2)
    .into_any_element()
}

/// CSS `box-shadow: <x> <y> <blur> <color>`. GPUI's blur radius is the
/// Gaussian's standard deviation; a CSS blur radius is twice it.
pub fn css_shadow(x: f32, y: f32, blur: f32, color: Rgba) -> gpui::BoxShadow {
    gpui::BoxShadow::new(px(x), px(y), color).blur_radius(px(blur / 2.))
}
