use gpui::prelude::FluentBuilder;
use gpui::{
    Div, ElementId, InteractiveElement, MotionDurationExt, ParentElement, Stateful, Styled, div,
    millis, px,
};

use crate::theme::{self, ease, hex, white};

const WIDTH: f32 = 36.0;
const HEIGHT: f32 = 20.0;
const THUMB: f32 = 14.0;
const INSET: f32 = 2.0;
const TRANSITION_MS: u64 = 200;

pub fn switch(id: impl Into<ElementId>, on: bool, disabled: bool) -> Stateful<Div> {
    let travel = WIDTH - 2.0 - THUMB - 2.0 * INSET;
    div()
        .id(id)
        .w(px(WIDTH))
        .h(px(HEIGHT))
        .flex_none()
        .flex()
        .items_center()
        .px(px(INSET))
        .rounded_full()
        .border_1()
        .border_color(if on { hex(0xffffff) } else { theme::border() })
        .bg(if on {
            hex(0xffffff)
        } else {
            hex(theme::DARK_BACKGROUND)
        })
        .transitions(|t| {
            t.bg(millis(TRANSITION_MS).with_easing(ease))
                .border_color(millis(TRANSITION_MS).with_easing(ease))
        })
        .when(!disabled, |d| {
            d.cursor_pointer()
                .tab_index(0)
                .focus_visible(super::focus::focus_ring)
                .hover(|s| s.border_color(white(0.5)))
        })
        .when(disabled, |d| {
            d.opacity(theme::DISABLED_OPACITY)
                .cursor(gpui::CursorStyle::OperationNotAllowed)
        })
        .child(
            div()
                .id("travel")
                .h_full()
                .flex_none()
                .w(px(if on { travel } else { 0.0 }))
                .transitions(|t| t.w(millis(TRANSITION_MS).with_easing(ease))),
        )
        .child(
            div()
                .id("thumb")
                .size(px(THUMB))
                .flex_none()
                .rounded_full()
                .bg(if on {
                    hex(theme::DARK_BACKGROUND)
                } else {
                    hex(theme::BODY)
                })
                .transitions(|t| t.bg(millis(TRANSITION_MS).with_easing(ease))),
        )
}
