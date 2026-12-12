//! A 268x136 picture over the title, the description and an action that
//! shows on hover.
//!
//! Transitions: background and border 0.1s ease-in-out, the action's
//! opacity 0.1s ease-in-out (hover only: the card is not a focus item).

use gpui::{
    AnyElement, FontWeight, ImageSource, InteractiveElement, IntoElement, ObjectFit, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, StyledImage, Window, div, img, prelude::*,
    px,
};

use super::css;
use super::vertical_game_card::cover_art;
use crate::big_picture::nav;
use crate::big_picture::theme;

/// The picture's size.
const IMAGE_W: f32 = 268.;
const IMAGE_H: f32 = 136.;

pub struct HorizontalCard {
    pub id: SharedString,
    pub image: String,
    pub title: SharedString,
    pub description: SharedString,
    pub action: AnyElement,
}

impl HorizontalCard {
    pub fn render(self, window: &mut Window) -> AnyElement {
        let scale = window.scale_factor();
        let id = self.id.clone();
        let group = SharedString::from(format!("{id}-hc"));
        let hover = nav::pointer_events();
        let ease = || css(100, crate::theme::ease_in_out);
        let picture = cover_art(&self.image, IMAGE_W, IMAGE_H, scale);
        div()
            .id(id.clone())
            .group(group.clone())
            .flex()
            .flex_col()
            .items_center()
            .rounded(px(theme::SPACING_UNIT))
            .border_1()
            .border_color(gpui::transparent_black())
            .transitions(|t| t.bg(ease()).border_color(ease()))
            .when(hover, |d| {
                d.cursor_pointer().hover(|s| {
                    s.bg(theme::secondary())
                        .border_color(theme::secondary_border())
                })
            })
            .child(
                div()
                    .flex_none()
                    .w(px(IMAGE_W))
                    .h(px(IMAGE_H))
                    .rounded(px(theme::SPACING_UNIT))
                    .overflow_hidden()
                    .children(picture.image().map(|image| {
                        img(ImageSource::Render(image))
                            .size_full()
                            .rounded(px(theme::SPACING_UNIT))
                            .object_fit(ObjectFit::Fill)
                    })),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(theme::spacing(2.)))
                    .p(px(theme::spacing(2.)))
                    .w_full()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(theme::SPACING_UNIT))
                            .child(
                                div()
                                    .text_size(px(14.))
                                    .line_height(theme::normal_line_height(14.))
                                    .font_weight(FontWeight::BOLD)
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
                            ),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("{id}-action")))
                            .opacity(0.)
                            .when(hover, |d| d.group_hover(group, |s| s.opacity(1.)))
                            .transitions(|t| t.opacity(ease()))
                            .child(self.action),
                    ),
            )
            .into_any_element()
    }
}
