//! A 3/4 cover (scaled 1.04 on hover, 200ms ease) over a one-line title.
//! Presentational; no page uses it.

use std::sync::Arc;

use gpui::{
    AnyElement, ElementTransform, FontWeight, ImageSource, InteractiveElement, IntoElement,
    ObjectFit, ParentElement, RenderImage, SharedString, Styled, StyledImage, Window, div, img,
    prelude::*, px, relative,
};

use crate::big_picture::nav;
use crate::big_picture::theme;

pub struct GameCard {
    pub id: SharedString,
    pub width: f32,
    /// The cover fitted to the cover box, or `None` for the placeholder.
    pub cover: Option<Arc<RenderImage>>,
    pub title: SharedString,
}

impl GameCard {
    pub fn render(self, window: &mut Window) -> AnyElement {
        let key = format!("{}-game-card", self.id);
        let cover_h = self.width * 4. / 3.;
        let hover = nav::pointer_events();
        // the cover scales to 1.04 on hover, 0.2s ease
        let lit = hover && super::fx::hovered(&key);
        let grow = super::fx::level(&key, lit, 200., crate::theme::ease, window);
        let cover = match self.cover {
            Some(image) => div()
                .size_full()
                .transform(ElementTransform::scale(1. + 0.04 * grow))
                .child(
                    img(ImageSource::Render(image))
                        .size_full()
                        .rounded(px(theme::spacing(2.)))
                        .object_fit(ObjectFit::Fill),
                )
                .into_any_element(),
            None => div().size_full().bg(theme::secondary()).into_any_element(),
        };
        super::fx::track_hover(div().id(self.id.clone()), key)
            .flex()
            .flex_col()
            .gap(px(theme::spacing(2.)))
            .w(px(self.width))
            .min_w_0()
            .when(hover, |d| d.cursor_pointer())
            .child(
                div()
                    .w_full()
                    .h(px(cover_h))
                    .rounded(px(theme::spacing(2.)))
                    .overflow_hidden()
                    .bg(theme::surface())
                    .child(cover),
            )
            .child(
                div()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_color(theme::text())
                    .text_size(px(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .line_height(relative(1.3))
                    .child(self.title),
            )
            .into_any_element()
    }
}
