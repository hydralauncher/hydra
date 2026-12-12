//! Text and a question glyph that open a help article
//! (`services::help::open_article`). The text underlines while hovered; an
//! optional native `title`.

use std::cell::RefCell;
use std::collections::HashMap;

use gpui::{
    AnyElement, ElementId, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, TextRun, Window, canvas, div, prelude::*, px, svg,
};

use crate::assets::icon;
use crate::theme;

/// The theme slot of a link (`a.link`).
const LINK: &str = crate::custom_theme::slot::CONTENT_LINK;

/// `text` then the question icon at `icon_size` (12 or 16), the glyph in the
/// muted color (the section titles it sits in).
pub fn guide_link(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    article: &'static str,
    icon_size: f32,
    title: Option<SharedString>,
) -> AnyElement {
    let id: ElementId = id.into();
    let group = SharedString::from(format!("guide-link-{article}"));
    let link = div()
        .id(id)
        .group(group.clone())
        .flex()
        .items_center()
        .gap(px(4.))
        .cursor_pointer()
        .on_click(move |_, _, _| crate::services::help::open_article(article))
        // an id gives the text its hover state, so a change of the group's
        // hover redraws it (without one the underline waited for the next
        // repaint of the view)
        .child(
            div()
                .id("guide-link-text")
                .map(|d| crate::custom_theme::apply::text(d, LINK))
                .group_hover(group, |s| {
                    crate::custom_theme::apply::hover(s.underline(), LINK)
                })
                .child(text.into()),
        )
        .child(
            svg()
                .path(icon(if icon_size >= 16.0 {
                    "question-16"
                } else {
                    "question-12"
                }))
                .size(px(icon_size))
                .flex_none()
                .text_color(crate::theme::hex(crate::theme::MUTED)),
        );
    match title {
        Some(title) => crate::components::title_tip::title(link, title).into_any_element(),
        None => link.into_any_element(),
    }
}

thread_local! {
    /// Each inline guide link's paragraph width, measured last frame.
    static WIDTHS: RefCell<HashMap<String, f32>> = RefCell::default();
}

/// A guide link inside a paragraph (inline, the text wrapping, a space then
/// the 12px question icon after its last word, vertical-align middle; on a
/// line of its own when it doesn't fit). It fills the paragraph's width,
/// measured last frame per `key`; `color` is the text's and the glyph's, at
/// Noto Sans' natural line height.
pub fn guide_link_inline(
    key: &str,
    text: SharedString,
    article: &'static str,
    font_size: f32,
    color: gpui::Rgba,
    title: Option<SharedString>,
    window: &mut Window,
) -> AnyElement {
    const ICON: f32 = 12.0;
    let line_h = font_size * 1.362;
    let w = WIDTHS.with(|w| w.borrow().get(key).copied()).unwrap_or(0.0);
    // the end of the last line, from the text wrapped at the last width
    let end = (w > 0.0)
        .then(|| {
            let run = TextRun {
                len: text.len(),
                font: gpui::font(theme::FONT),
                color: theme::hsla(color),
                background_color: None,
                underline: None,
                strikethrough: None,
                letter_spacing: None,
            };
            window
                .text_system()
                .shape_text(text.clone(), px(font_size), &[run], Some(px(w)), None)
                .ok()
                .and_then(|shaped| {
                    let lines = shaped.line_count().max(1);
                    shaped
                        .visual_position_for_byte_index(text.len(), px(line_h))
                        .map(|p| (f32::from(p.x), lines))
                })
        })
        .flatten();
    // a space (0.26em) then the icon, on the last line when it fits
    let space = font_size * 0.26;
    let (icon_x, icon_line, wraps) = match end {
        Some((x, lines)) => {
            let wraps = x + space + ICON > w;
            (
                if wraps { 0.0 } else { x + space },
                lines - 1 + usize::from(wraps),
                wraps,
            )
        }
        None => (0.0, 0, false),
    };
    // vertical-align: middle: the glyph's middle half an x-height (0.536em)
    // above the baseline (the ascent, 1.069em, under the half-leading)
    let baseline = (line_h - font_size * 1.362) / 2.0 + font_size * 1.069;
    let icon_top = baseline - font_size * 0.268 - ICON / 2.0;
    let group = SharedString::from(format!("guide-inline-{key}"));
    let measured = key.to_string();
    let color = crate::custom_theme::apply::text_color(LINK).unwrap_or(color);
    let link = div()
        .id(SharedString::from(format!("guide-inline-{key}")))
        .group(group.clone())
        .relative()
        .w_full()
        .cursor_pointer()
        .text_size(px(font_size))
        .line_height(px(line_h))
        .text_color(color)
        .when(wraps, |d| d.pb(px(line_h)))
        .on_click(move |_, _, _| crate::services::help::open_article(article))
        .child(
            div()
                .id("guide-inline-text")
                .w_full()
                .map(|d| crate::custom_theme::apply::text(d, LINK))
                .group_hover(group, |s| {
                    crate::custom_theme::apply::hover(s.underline(), LINK)
                })
                .child(text),
        )
        .when(end.is_some(), |d| {
            d.child(
                svg()
                    .path(icon("question-12"))
                    .absolute()
                    .left(px(icon_x))
                    .top(px(icon_line as f32 * line_h + icon_top))
                    .size(px(ICON))
                    .text_color(color),
            )
        })
        .child(
            canvas(
                move |bounds, window, _| {
                    let width = f32::from(bounds.size.width);
                    let old = WIDTHS.with(|w| w.borrow_mut().insert(measured, width));
                    if old.is_none_or(|old| (old - width).abs() > 0.5) {
                        window.refresh();
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        );
    match title {
        Some(title) => crate::components::title_tip::title(link, title).into_any_element(),
        None => link.into_any_element(),
    }
}
