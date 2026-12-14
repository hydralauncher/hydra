use std::sync::Arc;
use std::time::Instant;

use gpui::{
    Bounds, Div, FontWeight, InteractiveElement, IntoElement, MotionDurationExt, ParentElement,
    Pixels, RenderImage, SharedString, Stateful, Styled, StyledImage, Window, canvas, div, img,
    prelude::*, px, svg,
};

use crate::assets::icon;
use crate::components::dropdown;
use crate::theme::{self, Tween, white};

pub const HOVER_MS: u64 = 150;

type BoundsCell = std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>;

thread_local! {
    static CHEVRONS: std::cell::RefCell<std::collections::HashMap<&'static str, Tween>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

pub enum Lead {
    Icon(&'static str),
    Image(Arc<RenderImage>),
}

pub fn filter_trigger(
    id: &'static str,
    placeholder: SharedString,
    value: Option<(Lead, SharedString)>,
    anchor: BoundsCell,
    window: &mut Window,
    cx: &gpui::App,
) -> Stateful<Div> {
    filter_trigger_bordered(id, placeholder, value, anchor, None, window, cx)
}

pub fn filter_trigger_bordered(
    id: &'static str,
    placeholder: SharedString,
    value: Option<(Lead, SharedString)>,
    anchor: BoundsCell,
    border: Option<gpui::Rgba>,
    window: &mut Window,
    cx: &gpui::App,
) -> Stateful<Div> {
    let open = anchor
        .get()
        .is_some_and(|b| dropdown::open_anchor(cx) == Some(b));
    let now = Instant::now();
    let turn = CHEVRONS.with(|c| {
        let mut c = c.borrow_mut();
        let tween = c
            .entry(id)
            .or_insert_with(|| Tween::new(0.0, HOVER_MS as f32, theme::ease));
        tween.set(if open { 1.0 } else { 0.0 }, now);
        if tween.running(now) {
            window.request_animation_frame();
        }
        tween.value(now)
    });
    let motion = gpui::millis(HOVER_MS).with_easing(theme::ease);
    div()
        .id(id)
        .map(crate::components::focus::keyboard_button)
        .relative()
        .h(px(36.))
        .px(px(13.))
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(px(8.))
        .border_1()
        .border_color(border.unwrap_or(if open { white(0.2) } else { theme::border() }))
        .bg(white(if open { 0.07 } else { 0.04 }))
        .transitions(move |t| t.bg(motion.clone()).border_color(motion.clone()))
        .when(!open, |d| {
            d.hover(move |s| {
                s.bg(white(0.07))
                    .border_color(border.unwrap_or(white(0.14)))
            })
        })
        .cursor_pointer()
        .text_size(px(theme::HINT_SIZE))
        .when(!placeholder.is_empty(), |d| {
            d.child(div().text_color(white(0.45)).child(placeholder))
        })
        .children(
            value
                .map(|(lead, label)| {
                    [
                        match lead {
                            Lead::Icon("classics") => img(icon("classics"))
                                .size(px(14.))
                                .flex_none()
                                .into_any_element(),
                            Lead::Icon(glyph) => svg()
                                .path(icon(glyph))
                                .size(px(14.))
                                .flex_none()
                                .text_color(white(0.95))
                                .into_any_element(),
                            Lead::Image(image) => img(image)
                                .size(px(16.))
                                .flex_none()
                                .rounded(px(4.))
                                .object_fit(gpui::ObjectFit::Cover)
                                .into_any_element(),
                        },
                        div()
                            .max_w(px(220.))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(white(0.95))
                            .child(label)
                            .into_any_element(),
                    ]
                })
                .into_iter()
                .flatten(),
        )
        .child(
            div().pl(px(2.)).child(
                svg()
                    .path(icon("chevron-down-14"))
                    .size(px(14.))
                    .text_color(white(0.5))
                    .with_transformation(gpui::Transformation::rotate(gpui::radians(
                        std::f32::consts::PI * turn,
                    ))),
            ),
        )
        .child(
            canvas(move |b, _, _| anchor.set(Some(b)), |_, _, _, _| {})
                .absolute()
                .inset_0(),
        )
}
