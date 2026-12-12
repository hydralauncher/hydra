//! A list card: a 100px row (a link) with a 200x100 picture, the title and
//! description, optional source anchors and an action that shows while the
//! content is hovered.

use std::sync::Arc;

use gpui::{
    AnyElement, FontWeight, ImageSource, InteractiveElement, IntoElement, ObjectFit, ParentElement,
    RenderImage, SharedString, StatefulInteractiveElement, Styled, StyledImage, div, img,
    prelude::*, px, relative,
};

use super::{css, source_anchor::SourceAnchor};
use crate::big_picture::nav::{self, Handler};
use crate::big_picture::theme;

pub struct ListCard {
    pub id: SharedString,
    pub width: f32,
    /// The picture fitted to 200x100.
    pub image: Option<Arc<RenderImage>>,
    pub title: SharedString,
    pub description: SharedString,
    pub action: Option<AnyElement>,
    pub sources: Vec<SharedString>,
    /// The link's navigation.
    pub on_click: Option<Handler>,
}

impl ListCard {
    pub fn render(self) -> AnyElement {
        let pointer = nav::pointer_events();
        let content_group: SharedString = format!("{}-content", self.id).into();
        let id = self.id.clone();
        let picture = div()
            .flex_none()
            .w(px(200.))
            .h(px(100.))
            .rounded(px(theme::SPACING_UNIT))
            .overflow_hidden()
            .children(self.image.map(|image| {
                // the card's 8px clip on the left, the picture's 4px on the right
                img(ImageSource::Render(image))
                    .size_full()
                    .rounded_l(px(theme::spacing(2.)))
                    .rounded_r(px(theme::SPACING_UNIT))
                    .object_fit(ObjectFit::Fill)
            }));
        let sources = (!self.sources.is_empty()).then(|| {
            div()
                .mt(px(theme::SPACING_UNIT))
                .flex()
                .flex_row()
                .gap(px(theme::spacing(2.)))
                .children(self.sources.iter().enumerate().map(|(i, source)| {
                    SourceAnchor::new(source.clone())
                        .link(format!("{id}-source-{i}"), None)
                        .render()
                }))
        });
        let content = div()
            .id(content_group.clone())
            .group(content_group.clone())
            .flex()
            .flex_row()
            .flex_1()
            .justify_between()
            .gap(px(theme::SPACING_UNIT))
            .p(px(theme::spacing(4.)))
            .h(px(100.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .gap(px(theme::SPACING_UNIT))
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::BOLD)
                            .line_height(theme::normal_line_height(14.))
                            .text_color(theme::primary())
                            .opacity(0.8)
                            .child(self.title),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(theme::normal_line_height(12.))
                            .text_color(theme::primary())
                            .opacity(0.5)
                            .child(self.description),
                    )
                    .children(sources),
            )
            .children(self.action.map(|action| {
                // opacity 0 -> 1 while the content is hovered, 50ms
                div()
                    .id(SharedString::from(format!("{id}-action")))
                    .flex()
                    .items_center()
                    .justify_center()
                    .mr(px(theme::spacing(2.)))
                    .opacity(0.)
                    .when(pointer, |d| {
                        d.group_hover(content_group.clone(), |s| s.opacity(1.))
                    })
                    .transitions(|t| t.opacity(css(50, crate::theme::ease_in_out)))
                    .child(action)
            }));
        let card = div()
            .id(id.clone())
            .flex()
            .flex_row()
            .items_center()
            .h(px(100.))
            .w(px(self.width))
            .rounded(px(theme::spacing(2.)))
            .overflow_hidden()
            .transitions(|t| t.bg(css(100, crate::theme::ease_in_out)))
            .when(pointer, |d| d.hover(|s| s.bg(theme::secondary())))
            .child(picture)
            .child(content);
        match self.on_click {
            Some(click) if pointer => card
                .cursor_pointer()
                .on_click(move |_, window, cx| (click.0)(window, cx))
                .into_any_element(),
            _ => card.into_any_element(),
        }
    }
}
