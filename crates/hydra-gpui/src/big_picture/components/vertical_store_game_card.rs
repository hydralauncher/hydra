//! A store game as a 268/400 cover with its sheen, the title and the
//! download source count.
//!
//! Presentational: the caller wraps it in its focus item and says whether
//! it is lit (the focus inside, focused in any input mode, or forced lit)
//! and shows the focus ring; hover lights it through a group. Transitions:
//! background / border 200ms ease-in-out, the sheen's opacity and translate
//! 300ms ease, the body's padding 200ms ease-in-out.

use gpui::{
    AnyElement, FontWeight, ImageSource, InteractiveElement, IntoElement, ObjectFit, ParentElement,
    Rgba, SharedString, Styled, StyledImage, Window, div, img, prelude::*, px,
};

use super::vertical_game_card::Cover;
use super::{css, outline_around_border};
use crate::big_picture::nav;
use crate::big_picture::pages::library::art::{self, Made, Premul};
use crate::big_picture::theme;
use crate::theme::white;

pub struct VerticalStoreGameCard {
    pub id: SharedString,
    /// `width: min(350px, 100%)` of its parent.
    pub width: f32,
    pub cover: Cover,
    pub title: SharedString,
    pub download_source_count: usize,
    pub lit: bool,
    pub focus_visible: bool,
    /// Clickable: the pointer cursor.
    pub clickable: bool,
}

impl VerticalStoreGameCard {
    pub fn new(id: impl Into<SharedString>, width: f32, title: impl Into<SharedString>) -> Self {
        VerticalStoreGameCard {
            id: id.into(),
            width,
            cover: Cover::Placeholder,
            title: title.into(),
            download_source_count: 0,
            lit: false,
            focus_visible: false,
            clickable: true,
        }
    }

    pub fn cover(mut self, cover: Cover) -> Self {
        self.cover = cover;
        self
    }

    pub fn download_source_count(mut self, count: usize) -> Self {
        self.download_source_count = count;
        self
    }

    pub fn lit(mut self, lit: bool) -> Self {
        self.lit = lit;
        self
    }

    pub fn focus_visible(mut self, visible: bool) -> Self {
        self.focus_visible = visible;
        self
    }

    /// The cover box in CSS px: inside the 1px border, 268/400.
    pub fn cover_size(width: f32) -> (f32, f32) {
        let w = width - 2.;
        (w, w * 400. / 268.)
    }

    pub fn render(self, window: &mut Window) -> AnyElement {
        let scale = window.scale_factor();
        let id = self.id.clone();
        let group: SharedString = format!("{id}-vsgc").into();
        let hover = nav::pointer_events();
        let lit = self.lit;
        let (cover_w, cover_h) = Self::cover_size(self.width);
        let ease_in_out = || css(200, crate::theme::ease_in_out);
        let ease = || css(300, crate::theme::ease);
        let part = |name: &str| SharedString::from(format!("{id}-{name}"));

        let cover_media = cover_media(self.cover);
        // the sheen: 172% tall, translateY(-36%) -> (-20%), opacity .5 -> 1
        let sheen_h = cover_h * 1.72;
        let sheen = sheen(
            (cover_w * scale).round() as u32,
            (sheen_h * scale).round() as u32,
        )
        .image()
        .map(|image| {
            div()
                .id(part("sheen"))
                .absolute()
                .left_0()
                .w(px(cover_w))
                .h(px(sheen_h))
                .top(px(-sheen_h * 0.36))
                .opacity(0.5)
                .when(lit, |d| d.top(px(-sheen_h * 0.2)).opacity(1.))
                .when(hover, |d| {
                    d.group_hover(group.clone(), |s| s.top(px(-sheen_h * 0.2)).opacity(1.))
                })
                .transitions(|t| t.top(ease()).opacity(ease()))
                .child(
                    img(ImageSource::Render(image))
                        .size_full()
                        .object_fit(ObjectFit::Fill),
                )
        });

        let body = store_card_body(
            part("body"),
            group.clone(),
            lit,
            hover,
            self.title.clone(),
            self.download_source_count,
        );

        let lit_card = |s: gpui::StyleRefinement| {
            s.bg(theme::surface())
                .border_color(theme::secondary_border())
        };
        div()
            .id(id.clone())
            .group(group.clone())
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(theme::spacing(5.)))
            .w(px(self.width))
            .rounded(px(theme::spacing(2.)))
            .border_1()
            .border_color(gpui::transparent_black())
            .when(lit, |d| {
                d.bg(theme::surface())
                    .border_color(theme::secondary_border())
            })
            .when(hover, |d| d.hover(lit_card))
            .when(hover && self.clickable, |d| d.cursor_pointer())
            .transitions(|t| t.bg(ease_in_out()).border_color(ease_in_out()))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .w(px(cover_w))
                    // aspect-ratio: the height stays fractional
                    .aspect_ratio(268. / 400.)
                    .rounded(px(theme::SPACING_UNIT))
                    .overflow_hidden()
                    .bg(theme::surface())
                    .children(cover_media)
                    .children(sheen),
            )
            .child(body)
            .when(self.focus_visible, |d| {
                d.child(outline_around_border(
                    2.,
                    3.,
                    theme::spacing(2.),
                    1.,
                    theme::primary(),
                ))
            })
            .into_any_element()
    }
}

/// What a store card's cover box shows (the picture with `object-fit:
/// cover`, or the placeholder's gradient over `--secondary`).
pub(super) fn cover_media(cover: Cover) -> Option<AnyElement> {
    match cover {
        Cover::Image(image) => Some(
            img(ImageSource::Render(image))
                .absolute()
                .inset_0()
                .size_full()
                .rounded(px(theme::SPACING_UNIT))
                .object_fit(ObjectFit::Fill)
                .into_any_element(),
        ),
        Cover::Media(el) => Some(el),
        Cover::Loading => None,
        Cover::Placeholder => Some(
            div()
                .absolute()
                .inset_0()
                .rounded(px(theme::SPACING_UNIT))
                .bg(theme::secondary())
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(px(theme::SPACING_UNIT))
                        .bg(gpui::linear_gradient(
                            180.,
                            gpui::linear_color_stop(white(0.08), 0.),
                            gpui::linear_color_stop(white(0.02), 1.),
                        )),
                )
                .into_any_element(),
        ),
    }
}

/// The body: the title and the download source count
/// (`download_sources_count`), padded 8px on the sides while lit.
pub(super) fn store_card_body(
    id: SharedString,
    group: SharedString,
    lit: bool,
    hover: bool,
    title: SharedString,
    download_source_count: usize,
) -> gpui::Stateful<gpui::Div> {
    let ease_in_out = || css(200, crate::theme::ease_in_out);
    let text = |s: SharedString, weight: FontWeight, color: Rgba| {
        div()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_size(px(14.))
            .line_height(theme::normal_line_height(14.))
            // the text's line box (taller with an emoji)
            .h(theme::normal_line_height_for(&s, 14.))
            .font_weight(weight)
            .text_color(color)
            .child(s)
    };
    let count = download_source_count as f64;
    div()
        .id(id)
        .flex()
        .flex_col()
        .gap(px(theme::SPACING_UNIT))
        .w_full()
        .min_w_0()
        .pb(px(theme::spacing(2.)))
        .px(px(0.))
        .when(lit, |d| d.px(px(theme::spacing(2.))))
        .when(hover, |d| {
            d.group_hover(group, |s| s.px(px(theme::spacing(2.))))
        })
        .transitions(|t| t.px(ease_in_out()))
        .child(text(title, FontWeight::BOLD, theme::text()))
        .child(text(
            crate::app::tr_count(
                "big_picture.download_sources_count",
                count,
                &[("count", count.into())],
            )
            .into(),
            FontWeight::NORMAL,
            theme::text_secondary(),
        ))
}

/// The cover's sheen: `linear-gradient(35deg, ...)` (the vertical game
/// card's).
fn sheen(w: u32, h: u32) -> art::Art {
    art::art(&format!("bp-card-sheen:{w}x{h}"), move |_| {
        let stops = [
            (Premul::rgba(0, 0, 0, 0.1), 0.),
            (Premul::rgba(0, 0, 0, 0.07), 0.515),
            (Premul::rgba(255, 255, 255, 0.15), 0.64),
            (Premul::rgba(255, 255, 255, 0.1), 1.),
        ];
        Some(Made::from(art::linear_gradient_image(
            w,
            h,
            35.,
            &stops,
            &[None, None, None],
        )))
    })
}
