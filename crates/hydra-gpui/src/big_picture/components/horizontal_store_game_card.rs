//! A store game card: a 460/215 landscape picture, the title and the
//! download source count.
//!
//! A clickable card has no border (`button.horizontal-store-game-card {
//! border: none }` outranks the class's `1px solid transparent`). Lit on
//! hover, `[data-focused]` in gamepad mode and `--force-hovered`: the
//! surface background (200ms ease-in-out), the picture's overlay from 0.65
//! to 1 (300ms ease), the body's padding (200ms ease-in-out).

use gpui::{
    AnyElement, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, Window, div,
    linear_color_stop, linear_gradient, prelude::*, px,
};

use super::vertical_game_card::Cover;
use super::vertical_store_game_card::{cover_media, store_card_body};
use super::{css, outline};
use crate::big_picture::nav;
use crate::big_picture::theme;
use crate::theme::{black, white};

pub struct HorizontalStoreGameCard {
    pub id: SharedString,
    /// `width: 100%` of its parent.
    pub width: f32,
    pub cover: Cover,
    pub title: SharedString,
    pub download_source_count: usize,
    pub lit: bool,
    pub focus_visible: bool,
    /// Clickable: no border, the pointer cursor.
    pub clickable: bool,
}

impl HorizontalStoreGameCard {
    pub fn new(id: impl Into<SharedString>, width: f32, title: impl Into<SharedString>) -> Self {
        HorizontalStoreGameCard {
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

    /// The picture box in CSS px: 460/215 of the card's inner width.
    pub fn cover_size(width: f32, clickable: bool) -> (f32, f32) {
        let w = if clickable { width } else { width - 2. };
        (w, w * 215. / 460.)
    }

    pub fn render(self, _window: &mut Window) -> AnyElement {
        let id = self.id.clone();
        let group: SharedString = format!("{id}-hsgc").into();
        let hover = nav::pointer_events();
        let lit = self.lit;
        let bordered = !self.clickable;
        let (cover_w, _) = Self::cover_size(self.width, self.clickable);
        let ease_in_out = || css(200, crate::theme::ease_in_out);
        let part = |name: &str| SharedString::from(format!("{id}-{name}"));

        // ::before: linear-gradient(180deg, rgba(255,255,255,.14) 0%,
        // transparent 42%), linear-gradient(0deg, rgba(0,0,0,.3) 0%,
        // transparent 50%); opacity .65 -> 1
        let overlay = div()
            .id(part("overlay"))
            .absolute()
            .inset_0()
            .opacity(0.65)
            .when(lit, |d| d.opacity(1.))
            .when(hover, |d| d.group_hover(group.clone(), |s| s.opacity(1.)))
            .transitions(|t| t.opacity(css(300, crate::theme::ease)))
            .child(div().absolute().inset_0().bg(linear_gradient(
                0.,
                linear_color_stop(black(0.3), 0.),
                linear_color_stop(black(0.), 0.5),
            )))
            .child(div().absolute().inset_0().bg(linear_gradient(
                180.,
                linear_color_stop(white(0.14), 0.),
                linear_color_stop(white(0.), 0.42),
            )));

        let body = store_card_body(
            part("body"),
            group.clone(),
            lit,
            hover,
            self.title.clone(),
            self.download_source_count,
        );

        let lit_card = move |s: gpui::StyleRefinement| {
            let s = s.bg(theme::surface());
            if bordered {
                s.border_color(theme::secondary_border())
            } else {
                s
            }
        };
        div()
            .id(id.clone())
            .group(group.clone())
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(theme::spacing(4.)))
            .w(px(self.width))
            .rounded(px(theme::spacing(2.)))
            .when(bordered, |d| {
                d.border_1().border_color(gpui::transparent_black())
            })
            .when(lit, |d| {
                d.bg(theme::surface())
                    .when(bordered, |d| d.border_color(theme::secondary_border()))
            })
            .when(hover, |d| d.hover(lit_card))
            .when(hover && self.clickable, |d| d.cursor_pointer())
            .transitions(|t| t.bg(ease_in_out()).border_color(ease_in_out()))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .w(px(cover_w))
                    // aspect-ratio: the height stays fractional, as Chromium's
                    .aspect_ratio(460. / 215.)
                    .rounded(px(theme::SPACING_UNIT))
                    .overflow_hidden()
                    .bg(theme::surface())
                    .children(cover_media(self.cover))
                    .child(overlay),
            )
            .child(body)
            .when(self.focus_visible, |d| {
                d.child(outline(2., 3., theme::spacing(2.), theme::primary()))
            })
            .into_any_element()
    }
}
