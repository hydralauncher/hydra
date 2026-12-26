//! Settings read from a sofa: a title and its description over
//! [`TvButton`](super::tv_dialog::TvButton) rows, in the same sizes as
//! [`TvDialog`](super::tv_dialog::TvDialog).

use gpui::{AnyElement, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, px};

use super::icon;
use super::tv_dialog::Sizes;
use crate::big_picture::theme::{self, white};

/// A titled block.
pub fn section(
    title: SharedString,
    description: Option<SharedString>,
    content: impl IntoElement,
    sizes: &Sizes,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(px((sizes.gap * 0.55).round()))
        .w_full()
        .min_w_0()
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(sizes.body))
                        .line_height(px(sizes.body * 1.3))
                        .font_weight(FontWeight::BOLD)
                        .text_color(white(1.))
                        .child(title),
                )
                .children(description.map(|text| small_text(text, sizes))),
        )
        .child(content)
        .into_any_element()
}

/// A line in the small size.
pub fn small_text(text: SharedString, sizes: &Sizes) -> AnyElement {
    div()
        .text_size(px(sizes.small))
        .line_height(px(sizes.small * 1.4))
        .text_color(theme::text_secondary())
        .child(text)
        .into_any_element()
}

/// Rows under each other.
pub fn column(rows: Vec<AnyElement>, sizes: &Sizes) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(sizes.gap / 2.))
        .w_full()
        .children(rows)
        .into_any_element()
}

/// A folder to read, and its buttons. The path is cut at its start; the
/// buttons go under it when it would keep too little room.
pub fn folder_row(
    path: SharedString,
    unavailable: bool,
    buttons: Vec<AnyElement>,
    sizes: &Sizes,
) -> AnyElement {
    let glyph = if unavailable {
        "warning-circle-fill"
    } else {
        "folder-open-fill"
    };
    let gap = sizes.gap * 2. / 3.;
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(gap))
        .w_full()
        .min_w_0()
        .child(
            text_box(path, Some(glyph), sizes)
                .flex_1()
                .min_w(px(sizes.body * 17.)),
        )
        .children(buttons)
        .into_any_element()
}

/// One line of text in a box: a path or an address. Never takes the focus.
pub fn text_box(text: SharedString, glyph: Option<&'static str>, sizes: &Sizes) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap(px(sizes.gap / 2.))
        .h(px(sizes.button))
        .px(px(sizes.gap * 2. / 3.))
        .rounded(px(6.))
        .border_1()
        .border_color(theme::secondary_border())
        .text_size(px(sizes.body))
        .line_height(px(sizes.body * 1.35))
        .text_color(theme::text())
        .children(glyph.map(|name| {
            div()
                .flex_none()
                .child(icon(name, sizes.icon, theme::text()))
        }))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis_start()
                .child(text),
        )
}
