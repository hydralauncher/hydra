//! HYDRA_DEV_TRANSFORMS=1: a window-level screen of element transform and
//! mask cases (the vendored GPUI patch), for screenshots on each renderer.
//! `=anim` animates the scale and rotation cases every frame.

use std::time::Instant;

use gpui::{
    AnyElement, App, EdgeMask, ElementTransform, FontWeight, InteractiveElement, IntoElement,
    ParentElement, PathBuilder, Styled, Window, canvas, div, img, linear_color_stop,
    linear_gradient, point, prelude::FluentBuilder, px, relative, svg,
};

use crate::assets::icon;
use crate::theme::{self, hex};

fn mode() -> Option<bool> {
    static MODE: std::sync::OnceLock<Option<bool>> = std::sync::OnceLock::new();
    *MODE.get_or_init(
        || match std::env::var("HYDRA_DEV_TRANSFORMS").ok()?.as_str() {
            "" | "0" => None,
            "anim" => Some(true),
            _ => Some(false),
        },
    )
}

fn started() -> Instant {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    *START.get_or_init(Instant::now)
}

/// The screen, or None when the hook is off.
pub fn render(window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let animated = mode()?;
    // 0..1..0 over two seconds when animated
    let phase = if animated {
        window.request_animation_frame();
        let t = started().elapsed().as_secs_f32() % 2.0;
        if t < 1.0 { t } else { 2.0 - t }
    } else {
        1.0
    };
    let cell = |label: &'static str, content: AnyElement| {
        div()
            .w(px(270.))
            .h(px(300.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(theme::white(0.6))
                    .child(label),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .border_1()
                    .border_color(theme::white(0.15))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(content),
            )
    };
    let card = || {
        div()
            .w(px(180.))
            .h(px(120.))
            .rounded(px(8.))
            .border_1()
            .border_color(hex(0x3e62c0))
            .bg(hex(0x1c1c1c))
            .shadow(vec![
                gpui::BoxShadow::new(px(0.), px(10.), gpui::hsla(0., 0., 0., 0.55))
                    .blur_radius(px(24.)),
            ])
            .p(px(10.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        svg()
                            .path(icon("download"))
                            .size(px(16.))
                            .text_color(hex(0xffffff)),
                    )
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(0xffffff))
                            .child("Transform"),
                    ),
            )
            .child(
                img("images/emulation/ps2.png")
                    .w_full()
                    .h(px(56.))
                    .rounded(px(4.)),
            )
    };
    let scale = if animated { 0.5 + 0.5 * phase } else { 0.7 };
    let tilt = if animated { 10.0 * phase } else { 10.0 };
    let rows = |n: usize| {
        div().flex().flex_col().children((0..n).map(|i| {
            div()
                .h(px(28.))
                .px(px(8.))
                .flex()
                .items_center()
                .bg(if i % 2 == 0 {
                    hex(0x2a4a8a)
                } else {
                    hex(0x8a2a4a)
                })
                .text_color(hex(0xffffff))
                .text_size(px(13.))
                .child(format!("Row {i}"))
        }))
    };
    // opacity .5 (0..1 when animated) per primitive and as one group: the
    // card's shadow and the red square show through per primitive
    let faded = |group: bool| {
        div()
            .relative()
            .w(px(110.))
            .h(px(150.))
            .rounded(px(8.))
            .bg(hex(0x1c1c1c))
            .shadow(vec![
                gpui::BoxShadow::new(px(0.), px(10.), gpui::hsla(0., 0., 0., 0.9))
                    .blur_radius(px(12.)),
            ])
            .opacity(if animated { phase } else { 0.5 })
            .when(group, |d| d.opacity_group())
            .child(
                div()
                    .absolute()
                    .left(px(10.))
                    .top(px(36.))
                    .size(px(60.))
                    .bg(hex(0xff0000)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(40.))
                    .top(px(66.))
                    .size(px(60.))
                    .bg(hex(0x0000ff)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(10.))
                    .top(px(8.))
                    .text_size(px(13.))
                    .text_color(hex(0xffffff))
                    .child(if group { "group" } else { "primitive" }),
            )
    };
    let cases: Vec<AnyElement> = vec![
        cell(
            "opacity: per primitive | group",
            div()
                .flex()
                .gap(px(16.))
                .child(faded(false))
                .child(faded(true))
                .into_any_element(),
        )
        .into_any_element(),
        cell(
            "scale(0.5 -> 1) center",
            card()
                .transform(ElementTransform::scale(scale))
                .into_any_element(),
        )
        .into_any_element(),
        cell(
            "rotate(10deg) flyer",
            card()
                .transform(ElementTransform::rotate_degrees(tilt))
                .into_any_element(),
        )
        .into_any_element(),
        cell(
            "rotate(1.5deg) text",
            div()
                .text_size(px(64.))
                .font_weight(FontWeight::BOLD)
                .text_color(hex(0xffffff))
                .transform(ElementTransform::rotate_degrees(1.5))
                .child("128")
                .into_any_element(),
        )
        .into_any_element(),
        cell(
            "clip inside scale(0.8)",
            div()
                .id("check-scroll")
                .w(px(200.))
                .h(px(160.))
                .overflow_hidden()
                .border_1()
                .border_color(hex(0xffffff))
                .transform(ElementTransform::scale(0.8))
                .child(rows(10))
                .into_any_element(),
        )
        .into_any_element(),
        cell(
            "mask top/bottom 24%",
            div()
                .w(px(200.))
                .h(px(200.))
                .overflow_hidden()
                .mask(
                    EdgeMask::new()
                        .top(px(0.), relative(0.24))
                        .bottom(px(0.), relative(0.24)),
                )
                .child(rows(8))
                .into_any_element(),
        )
        .into_any_element(),
        cell(
            "mask right 20% -> 70%",
            div()
                .w(px(240.))
                .h(px(120.))
                .mask(EdgeMask::new().right(relative(0.2), relative(0.7)))
                .bg(linear_gradient(
                    90.,
                    linear_color_stop(hex(0xff8800), 0.),
                    linear_color_stop(hex(0x0088ff), 1.),
                ))
                .child(
                    img("images/emulation/ps1.png")
                        .absolute()
                        .inset_0()
                        .size_full(),
                )
                .into_any_element(),
        )
        .into_any_element(),
        cell(
            "fade carried into a child clip",
            div()
                .w(px(200.))
                .h(px(200.))
                .mask(EdgeMask::new().top(px(0.), px(80.)))
                .child(
                    div()
                        .mt(px(20.))
                        .h(px(160.))
                        .overflow_hidden()
                        .child(rows(8)),
                )
                .into_any_element(),
        )
        .into_any_element(),
        cell(
            "hover rotate(20deg) + path",
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(24.))
                .child(
                    div()
                        .id("check-hover")
                        .w(px(160.))
                        .h(px(40.))
                        .rounded(px(4.))
                        .bg(hex(0x333333))
                        .hover(|s| s.bg(hex(0x22aa55)))
                        .transform(ElementTransform::rotate_degrees(20.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(hex(0xffffff))
                        .child("hover me"),
                )
                .child(
                    div()
                        .size(px(80.))
                        .transform(ElementTransform::rotate_degrees(30.).then_scale(scale))
                        .child(
                            canvas(
                                |_, _, _| (),
                                |bounds, _, window, _| {
                                    let mut path = PathBuilder::fill();
                                    let o = bounds.origin;
                                    path.move_to(o);
                                    path.line_to(o + point(px(80.), px(0.)));
                                    path.line_to(o + point(px(40.), px(80.)));
                                    path.close();
                                    if let Ok(path) = path.build() {
                                        window.paint_path(path, hex(0xffcc00));
                                    }
                                },
                            )
                            .size_full(),
                        ),
                )
                .into_any_element(),
        )
        .into_any_element(),
        cell(
            "deferred popover in rotate(8deg)",
            div()
                .relative()
                .w(px(160.))
                .h(px(40.))
                .rounded(px(4.))
                .bg(hex(0x333333))
                .transform(ElementTransform::rotate_degrees(8.).then_scale(scale))
                .text_color(hex(0xffffff))
                .child("anchor")
                .child(
                    gpui::deferred(
                        div()
                            .absolute()
                            .top(px(48.))
                            .left_0()
                            .w(px(160.))
                            .p(px(8.))
                            .rounded(px(6.))
                            .bg(hex(0x22aa55))
                            .child("deferred, transformed"),
                    )
                    // above the check screen (a window layer itself)
                    .priority(crate::overlay::priority::NOTIFICATION + 1)
                    .transformed(true),
                )
                .into_any_element(),
        )
        .into_any_element(),
        cell("list scale(0.8) rotate(-6deg)", {
            let state = window.use_keyed_state("check-list", cx, |_, _| {
                gpui::ListState::new(12, gpui::ListAlignment::Top, px(100.))
            });
            gpui::list(state.read(cx).clone(), move |i, _, _| {
                rows(1).child(format!("list item {i}")).into_any_element()
            })
            .w(px(200.))
            .h(px(180.))
            .border_1()
            .border_color(hex(0xffffff))
            .transform(ElementTransform::rotate_degrees(-6.).then_scale(0.8))
            .into_any_element()
        })
        .into_any_element(),
        cell(
            "container_query rotate(90deg)",
            div()
                .w(px(200.))
                .h(px(60.))
                .child(
                    gpui::container_query(|size, _, _| {
                        div()
                            .size_full()
                            .bg(hex(0x2a4a8a))
                            .text_color(hex(0xffffff))
                            .child(format!("{:.0} px wide", f32::from(size.width)))
                    })
                    .transform(ElementTransform::rotate_degrees(90.)),
                )
                .into_any_element(),
        )
        .into_any_element(),
    ];
    Some(
        div()
            .id("transform-check")
            .size_full()
            .bg(hex(theme::BACKGROUND))
            .p(px(16.))
            .flex()
            .flex_wrap()
            .gap(px(16.))
            .children(cases)
            .into_any_element(),
    )
}
