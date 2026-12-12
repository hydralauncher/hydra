//! The frameless Linux windows' 34px title bar with "Hydra" and the
//! minimize / close controls (46px each; background and color eased
//! 200ms). The rest of the bar drags the window.

use gpui::{
    App, FontWeight, InteractiveElement, IntoElement, MotionDurationExt, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, Window, WindowControlArea, div, millis, px,
    svg,
};

use crate::app::tr;
use crate::assets::icon;
use crate::components::title_tip;
use crate::theme::{self, ease, hex, white};
use gpui::prelude::FluentBuilder;

pub const HEIGHT: f32 = 34.;
const CONTROL_WIDTH: f32 = 46.;
/// The controls' background and color transition.
const TRANSITION_MS: u64 = 200;

/// The bar; `id` keeps the controls' element ids apart between windows.
pub fn window_title_bar(
    id: &'static str,
    on_minimize: impl Fn(&mut Window, &mut App) + 'static,
    on_close: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let control = |suffix: &str, glyph: &'static str, area: WindowControlArea, close: bool| {
        let control_id: SharedString = format!("{id}-{suffix}").into();
        use crate::custom_theme::{apply, slot as s};
        // button.window-title-bar__control {--close}
        let slot = if close {
            s::WINDOW_TITLE_BAR_CLOSE
        } else {
            s::WINDOW_TITLE_BAR_CONTROL
        };
        let ink = apply::text_color(slot).unwrap_or(hex(theme::MUTED));
        let control = div()
            .id(control_id.clone())
            .group(control_id.clone())
            // no-drag: above the bar's drag area
            .occlude()
            .w(px(CONTROL_WIDTH))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .window_control_area(area)
            .bg(white(0.0))
            .map(|d| apply::surface(d, slot, 0.))
            .transitions(move |t| apply::eased(t.bg(millis(TRANSITION_MS).with_easing(ease)), slot))
            .hover(move |st| {
                apply::hover(
                    st.bg(if close {
                        hex(theme::ERROR)
                    } else {
                        white(0.08)
                    }),
                    slot,
                )
            })
            .child(
                svg()
                    .path(icon(glyph))
                    .size(px(16.))
                    .text_color(ink)
                    .id(SharedString::from(format!("{control_id}-icon")))
                    .transitions(|t| t.text_color(millis(TRANSITION_MS).with_easing(ease)))
                    .group_hover(control_id, move |s| {
                        s.text_color(if close { hex(0xffffff) } else { hex(0xdadbe1) })
                    }),
            );
        // the native tooltip: Minimize / Close
        title_tip::title(
            control,
            tr(if close {
                "header.close"
            } else {
                "header.minimize"
            }),
        )
    };
    div()
        .id(id)
        .relative()
        .w_full()
        .h(px(HEIGHT))
        .flex_none()
        .flex()
        .items_center()
        .bg(hex(theme::DARK_BACKGROUND))
        .border_b_1()
        .border_color(theme::border())
        // header.window-title-bar
        .map(|d| {
            crate::custom_theme::apply::text(
                crate::custom_theme::apply::surface(
                    d,
                    crate::custom_theme::slot::WINDOW_TITLE_BAR,
                    0.,
                ),
                crate::custom_theme::slot::WINDOW_TITLE_BAR,
            )
        })
        .child(
            div()
                .id(SharedString::from(format!("{id}-drag")))
                .flex_1()
                .h_full()
                .pl(px(16.))
                .flex()
                .items_center()
                .window_control_area(WindowControlArea::Drag)
                .on_mouse_down(gpui::MouseButton::Left, |_, window, _| {
                    window.start_window_move()
                })
                .child(
                    div()
                        .text_size(px(theme::SMALL_SIZE))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(hex(theme::MUTED))
                        .child("Hydra"),
                ),
        )
        .child(
            div()
                .h_full()
                .flex()
                .items_center()
                .child(
                    control("min", "dash", WindowControlArea::Min, false)
                        .on_click(move |_, window, cx| on_minimize(window, cx)),
                )
                .child(
                    control("close", "x-16", WindowControlArea::Close, true)
                        .on_click(move |_, window, cx| on_close(window, cx)),
                ),
        )
}

/// Linux without the system's frame.
/// HYDRA_DEV_CUSTOM_TITLE_BAR=1 keeps it where the X server has no window
/// manager to draw one (Xvfb, screenshots).
pub fn has_custom_title_bar() -> bool {
    cfg!(target_os = "linux")
        && (!crate::services::prefs::native_decorations()
            || std::env::var_os("HYDRA_DEV_CUSTOM_TITLE_BAR").is_some())
}
