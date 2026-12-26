//! A download source option (a repack: title, source, size, upload date),
//! its Steam and Epic variants (the store's logo and a green availability
//! dot), and the skeletons of an option and of a source anchor.

use gpui::{
    AnyElement, BoxShadow, FontWeight, InteractiveElement, IntoElement, ParentElement,
    SharedString, Styled, Window, div, prelude::*, px, svg,
};
use hydra_bp_nav::FocusOverrides;

use crate::big_picture::components::tv_dialog::Sizes;
use crate::big_picture::components::{css, icon, skeleton::skeleton};
use crate::big_picture::nav::{self, Handler, elements::FocusItem};
use crate::big_picture::theme;

/// `box-shadow: 0 6px 10px rgba(0, 0, 0, 0.05)`
fn drop() -> BoxShadow {
    crate::big_picture::components::css_shadow(0., 6., 10., theme::black(0.05))
}

fn text(size: f32, color: gpui::Rgba, content: impl Into<SharedString>) -> gpui::Div {
    div()
        .text_size(px(size))
        .line_height(theme::normal_line_height(size))
        .font_weight(FontWeight::NORMAL)
        .text_color(color)
        .child(content.into())
}

/// `border-top: 1px solid rgba(255, 255, 255, 0.025)` over a box whose other
/// sides keep their own border: GPUI has one border colour, so the top
/// edge is a 1px line over it (its rounded ends left out).
pub fn top_edge(radius: f32) -> gpui::Div {
    div()
        .absolute()
        .top(px(-1.))
        .left(px(radius - 1.))
        .right(px(radius - 1.))
        .h(px(1.))
        .bg(theme::white(0.025))
}

/// The button shell (`.download-source-option`) shared by the three
/// variants.
fn option_shell(
    focus_id: &str,
    steal_focus_on_appear: bool,
    overrides: Option<FocusOverrides>,
    on_select: Handler,
    header: gpui::Div,
) -> AnyElement {
    let focus_visible = nav::is_focus_visible(focus_id);
    let pointer = nav::pointer_events();
    let shadows = vec![drop()];

    let button = div()
        .id(SharedString::from(focus_id.to_string()))
        .relative()
        .flex()
        .flex_col()
        .flex_none()
        .gap(px(theme::spacing(4.)))
        .w_full()
        .p(px(theme::spacing(4.)))
        .rounded(px(theme::spacing(2.)))
        .border_1()
        .border_color(theme::border())
        .bg(theme::surface())
        .shadow(shadows)
        .text_color(theme::text())
        .transitions(|t| t.bg(css(200, crate::theme::ease_in_out)))
        .when(pointer, |d| {
            d.cursor_pointer().hover(|s| s.bg(theme::secondary()))
        })
        .child(top_edge(theme::spacing(2.)))
        .child(header)
        // :focus-visible: inset 0 0 0 2px primary, inside the border (GPUI's
        // inset shadow starts at the border box)
        .when(focus_visible, |d| {
            d.child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(theme::spacing(2.) - 1.))
                    .border_2()
                    .border_color(theme::primary()),
            )
        });
    let mut item = FocusItem::new(focus_id.to_string())
        .steal_focus_on_appear(steal_focus_on_appear)
        .primary(on_select.clone())
        .on_click(on_select);
    if let Some(overrides) = overrides {
        item = item.navigation_overrides(overrides);
    }
    item.wrap(button).into_any_element()
}

/// One repack.
pub struct SourceOption {
    pub focus_id: String,
    pub title: SharedString,
    pub source_name: SharedString,
    pub file_size: SharedString,
    pub upload_date: SharedString,
    pub steal_focus_on_appear: bool,
    pub overrides: Option<FocusOverrides>,
    pub on_select: Handler,
    pub sizes: Sizes,
}

impl SourceOption {
    pub fn render(self) -> AnyElement {
        let (large, small) = (self.sizes.body, self.sizes.small);
        let meta = |name: &'static str, size: f32, value: SharedString, color: gpui::Rgba| {
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(theme::spacing(2.)))
                .child(icon(name, size, color))
                .child(text(small, color, value))
        };
        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(theme::spacing(2.)))
                    .max_w(gpui::relative(0.6))
                    .child(text(large, theme::text(), self.title).line_clamp(2))
                    .child(text(small, theme::text_secondary(), self.source_name)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(theme::spacing(2.)))
                    .child(meta(
                        "download-simple",
                        small,
                        self.file_size,
                        theme::text(),
                    ))
                    .child(meta(
                        "calendar-dots",
                        small,
                        self.upload_date,
                        theme::text_secondary(),
                    )),
            );
        option_shell(
            &self.focus_id,
            self.steal_focus_on_appear,
            self.overrides,
            self.on_select,
            header,
        )
    }
}

/// The Steam or Epic option.
pub struct StoreOption {
    pub focus_id: String,
    /// `bi-steam` or `epic-integration-logo`
    pub logo: &'static str,
    pub title: SharedString,
    pub label: SharedString,
    pub steal_focus_on_appear: bool,
    pub overrides: Option<FocusOverrides>,
    pub on_select: Handler,
    pub sizes: Sizes,
}

impl StoreOption {
    pub fn render(self) -> AnyElement {
        let green = theme::rgba8(0x22, 0xc5, 0x5e, 1.);
        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(theme::spacing(2.)))
                    .max_w(gpui::relative(0.6))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(theme::spacing(2.)))
                            .child(
                                svg()
                                    .path(crate::assets::icon(self.logo))
                                    .size(px(self.sizes.small))
                                    .flex_none()
                                    .text_color(theme::text()),
                            )
                            .child(
                                text(self.sizes.body, theme::text(), self.title)
                                    .overflow_hidden()
                                    .text_ellipsis(),
                            ),
                    )
                    .child(text(self.sizes.small, theme::text_secondary(), self.label)),
            )
            .child(
                div()
                    .flex_none()
                    .size(px(8.))
                    .rounded_full()
                    .bg(green)
                    .shadow(vec![crate::big_picture::components::css_shadow(
                        0.,
                        0.,
                        6.,
                        theme::rgba8(0x22, 0xc5, 0x5e, 0.5),
                    )]),
            );
        option_shell(
            &self.focus_id,
            self.steal_focus_on_appear,
            self.overrides,
            self.on_select,
            header,
        )
    }
}

/// A download source option's skeleton.
pub fn option_skeleton(sizes: &Sizes, window: &mut Window) -> AnyElement {
    skeleton(2800., window)
        .flex()
        .flex_col()
        .flex_none()
        .w_full()
        .min_h(px(40. + (sizes.body + sizes.small) * 1.2))
        .p(px(theme::spacing(4.)))
        .rounded(px(theme::spacing(2.)))
        .border_1()
        .border_color(theme::border())
        .shadow(vec![drop()])
        .child(top_edge(theme::spacing(2.)))
        .into_any_element()
}

/// A large source anchor's skeleton: 58 x 40.
pub fn anchor_skeleton_large(sizes: &Sizes, window: &mut Window) -> AnyElement {
    skeleton(2800., window)
        .flex_none()
        .w(px(58.))
        .min_h(px(25. + sizes.small * 1.2))
        .py(px(theme::spacing(3.)))
        .px(px(theme::spacing(4.)))
        .rounded(px(theme::SPACING_UNIT))
        .border_t_1()
        .border_color(theme::white(0.025))
        .shadow(vec![drop()])
        .into_any_element()
}
