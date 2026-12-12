//! A challenge game card: a 280px landscape picture (200/103) beside the
//! title, the genres and up to three download sources (`+N` for the rest).
//!
//! Presentational: the caller wraps it in its focus item. Lit on hover,
//! `[data-focused]` in gamepad mode and `--force-hovered`: the surface
//! background and the secondary border (200ms ease-in-out); the focus ring
//! is the 2px primary outline 3px out.

use gpui::{
    AnyElement, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, Styled,
    Window, div, prelude::*, px,
};

use super::source_anchor::SourceAnchor;
use super::vertical_game_card::Cover;
use super::vertical_store_game_card::cover_media;
use super::{css, outline_around_border};
use crate::big_picture::nav;
use crate::big_picture::theme;

/// `MAX_VISIBLE_SOURCES`
const MAX_VISIBLE_SOURCES: usize = 3;
/// `.challenge-game-card__cover { flex: 0 0 280px; aspect-ratio: 200 / 103 }`
pub const COVER_WIDTH: f32 = 280.;

pub struct ChallengeGameCard {
    pub id: SharedString,
    pub cover: Cover,
    pub title: SharedString,
    pub genres: Vec<String>,
    pub download_sources: Vec<String>,
    pub lit: bool,
    pub focus_visible: bool,
}

impl ChallengeGameCard {
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        ChallengeGameCard {
            id: id.into(),
            cover: Cover::Placeholder,
            title: title.into(),
            genres: Vec::new(),
            download_sources: Vec::new(),
            lit: false,
            focus_visible: false,
        }
    }

    pub fn cover(mut self, cover: Cover) -> Self {
        self.cover = cover;
        self
    }

    pub fn genres(mut self, genres: Vec<String>) -> Self {
        self.genres = genres;
        self
    }

    pub fn download_sources(mut self, sources: Vec<String>) -> Self {
        self.download_sources = sources;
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

    /// The picture box in CSS px (LayoutUnit: 1/64 px, floored).
    pub fn cover_size() -> (f32, f32) {
        let h = (COVER_WIDTH * 103. / 200. * 64.).floor() / 64.;
        (COVER_WIDTH, h)
    }

    pub fn render(self, _window: &mut Window) -> AnyElement {
        let id = self.id.clone();
        let hover = nav::pointer_events();
        let lit = self.lit;
        let (cover_w, _) = Self::cover_size();
        let ease_in_out = || css(200, crate::theme::ease_in_out);
        let line = |size: f32, weight: FontWeight, color: gpui::Rgba, text: SharedString| {
            div()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(size))
                .line_height(theme::normal_line_height(size))
                .h(theme::normal_line_height_for(&text, size))
                .font_weight(weight)
                .text_color(color)
                .child(text)
        };
        let hidden = self
            .download_sources
            .len()
            .saturating_sub(MAX_VISIBLE_SOURCES);
        let mut sources: Vec<AnyElement> = self
            .download_sources
            .iter()
            .take(MAX_VISIBLE_SOURCES)
            .map(|source| SourceAnchor::new(source.clone()).render())
            .collect();
        if hidden > 0 {
            sources.push(SourceAnchor::new(format!("+{hidden}")).render());
        }

        let lit_card = |s: gpui::StyleRefinement| {
            s.bg(theme::surface())
                .border_color(theme::secondary_border())
        };
        div()
            .id(id.clone())
            .relative()
            .flex()
            .items_stretch()
            .gap(px(theme::spacing(4.)))
            .w_full()
            .min_w_0()
            .rounded(px(theme::spacing(2.)))
            .border_1()
            .border_color(gpui::transparent_black())
            .when(lit, |d| {
                d.bg(theme::surface())
                    .border_color(theme::secondary_border())
            })
            .when(hover, |d| d.hover(lit_card).cursor_pointer())
            .transitions(|t| t.bg(ease_in_out()).border_color(ease_in_out()))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .w(px(cover_w))
                    // aspect-ratio: the height stays fractional, as Chromium's
                    .aspect_ratio(200. / 103.)
                    .rounded(px(theme::SPACING_UNIT))
                    .overflow_hidden()
                    .bg(theme::surface())
                    .children(cover_media(self.cover)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .justify_center()
                    .min_w_0()
                    .gap(px(theme::spacing(3.)))
                    .pt(px(theme::spacing(2.)))
                    .pr(px(theme::spacing(2.)))
                    .pb(px(theme::spacing(2.)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .gap(px(theme::SPACING_UNIT))
                            .child(line(
                                16.,
                                FontWeight::BOLD,
                                theme::text(),
                                self.title.clone(),
                            ))
                            .when(!self.genres.is_empty(), |d| {
                                d.child(line(
                                    14.,
                                    FontWeight::NORMAL,
                                    theme::text_secondary(),
                                    self.genres.join(", ").into(),
                                ))
                            }),
                    )
                    .when(!sources.is_empty(), |d| {
                        d.child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap(px(theme::spacing(2.)))
                                .children(sources),
                        )
                    }),
            )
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
