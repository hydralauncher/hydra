//! The game card (Home and the catalogue's lists): 180px, the cover
//! scales to 1.05 and the details slide up 24px on hover (0.2s ease), a
//! dark gradient over the cover, download-source badges and the stats the
//! card fetches the first time the pointer enters it.

use std::sync::Arc;
use std::time::Instant;

use gpui::{
    BoxShadow, Div, ElementId, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, RenderImage, SharedString, Stateful, StatefulInteractiveElement, Styled, canvas,
    div, linear_color_stop, linear_gradient, millis, px, svg,
};

use gpui::prelude::FluentBuilder;

use crate::assets::icon;
use crate::components::badge::frosted_badge;
use crate::frost::Backdrop;
use crate::geom::{cover_fit, image_aspect, radii, scaled};
use crate::theme::{self, Tween, black, ease, hex};

pub struct CardStats {
    pub downloads: SharedString,
    pub players: SharedString,
    pub rating: SharedString,
}

pub struct CatalogueCard {
    pub shop: String,
    pub object_id: String,
    pub title: SharedString,
    pub cover_url: Option<String>,
    /// The first three download sources, then "+N available".
    pub sources: Vec<SharedString>,
    pub more_sources: Option<SharedString>,
    pub cover: Option<Arc<RenderImage>>,
    pub stats: Option<CardStats>,
    pub stats_requested: bool,
    pub hover: Tween,
}

impl CatalogueCard {
    pub fn from_json(game: &serde_json::Value) -> Self {
        let s = |k: &str| {
            game.get(k)
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_string()
        };
        let sources: Vec<String> = game
            .get("downloadSources")
            .and_then(serde_json::Value::as_array)
            .map(|s| {
                s.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let more = sources.len().saturating_sub(3);
        CatalogueCard {
            shop: s("shop"),
            object_id: s("objectId"),
            title: s("title").into(),
            cover_url: Some(s("libraryImageUrl")).filter(|u| !u.is_empty()),
            sources: sources.iter().take(3).map(|s| s.clone().into()).collect(),
            more_sources: (more > 0).then(|| {
                format!(
                    "+{more} {}",
                    crate::app::tr_count("game_card.available", more as f64, &[])
                )
                .into()
            }),
            cover: None,
            stats: None,
            stats_requested: false,
            hover: Tween::new(0.0, 200.0, ease),
        }
    }

    /// The game's stats (GET /games/:shop/:objectId/stats), formatted for the
    /// card.
    pub fn set_stats(&mut self, stats: &serde_json::Value) {
        let i18n = crate::app::i18n();
        let number = |key: &str| {
            stats
                .get(key)
                .and_then(serde_json::Value::as_f64)
                .unwrap_or(0.0)
        };
        self.stats = Some(CardStats {
            downloads: i18n.format_number(number("downloadCount").round()).into(),
            players: i18n.format_number(number("playerCount").round()).into(),
            rating: match stats
                .get("averageScore")
                .and_then(serde_json::Value::as_f64)
            {
                Some(score) if score != 0.0 => format!("{score:.1}").into(),
                _ => "…".into(),
            },
        });
    }
}

/// div.game-card__specifics-item: its look (the star rating's item too), at
/// the card's hover progress `t` (a theme may reveal the items on hover).
fn specifics_item(d: Div, t: f32) -> Div {
    let slot = crate::custom_theme::slot::GAME_CARD_SPECIFICS_ITEM;
    let d = crate::custom_theme::apply::surface(d.relative(), slot, 0.);
    let d = crate::custom_theme::apply::boxed(
        d,
        slot,
        crate::custom_theme::apply::BoxProps::INNER_HEIGHT,
    );
    match crate::custom_theme::apply::hover_opacity(slot, t) {
        Some(o) => d.opacity(o),
        None => d,
    }
}

fn stat(glyph: &'static str, text: SharedString, t: f32) -> impl IntoElement {
    let slot = crate::custom_theme::slot::GAME_CARD_SPECIFICS_ITEM;
    // the icon and the count take the item's color
    let color = crate::custom_theme::apply::text_color(slot).unwrap_or(hex(theme::MUTED));
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .map(|d| specifics_item(d, t))
        .child(svg().path(icon(glyph)).size(px(16.)).text_color(color))
        .child(
            div()
                .text_size(px(theme::SMALL_SIZE))
                .text_color(color)
                .map(|d| crate::custom_theme::apply::text(d, slot))
                .child(text),
        )
}

/// The card at its hover progress. The caller adds `on_click` / `on_hover`.
pub fn game_card(
    id: impl Into<ElementId>,
    card: &CatalogueCard,
    now: Instant,
    no_downloads: SharedString,
) -> Stateful<Div> {
    let t = card.hover.value(now);
    // a theme's floating .game-card__specifics (position: absolute), faded
    // between its normal and its card-hover opacity
    let float =
        crate::custom_theme::apply::is_positioned(crate::custom_theme::slot::GAME_CARD_SPECIFICS);
    let specifics_opacity = crate::custom_theme::apply::hover_opacity(
        crate::custom_theme::slot::GAME_CARD_SPECIFICS,
        t,
    )
    .unwrap_or(1.);
    let cover = card.cover.clone();
    let shop_icon = match card.shop.as_str() {
        "steam" => Some("steam-logo"),
        "epic" => Some("epic-logo"),
        _ => None,
    };
    let dots: SharedString = "…".into();
    let (downloads, players, rating) = match &card.stats {
        Some(s) => (s.downloads.clone(), s.players.clone(), s.rating.clone()),
        None => (dots.clone(), dots.clone(), dots),
    };
    // the badges' backdrop: the cover under the gradient, blurred once
    // (frost.rs) rather than by a backdrop_blur per badge per frame
    let backdrop = Backdrop::new(cover.clone(), Some((0.7, 0.5, 1.0)));
    let themed_badges = crate::custom_theme::with_style(
        crate::custom_theme::slot::GAME_CARD_BADGE,
        hydra_theme::State::Normal,
        |_| (),
    )
    .is_some();
    let sources = if card.sources.is_empty() {
        div()
            .text_size(px(theme::BUTTON_SIZE))
            .font_weight(FontWeight::BOLD)
            .text_color(hex(theme::BODY))
            .child(no_downloads)
            .into_any_element()
    } else {
        div()
            .flex()
            .flex_wrap()
            .gap(px(8.))
            // a theme's .game-card__download-options .badge draws the
            // themed chip; natively, the frosted one over the still cover
            .children(card.sources.iter().map(|s| {
                if themed_badges {
                    crate::components::badge::badge_in(
                        crate::custom_theme::slot::GAME_CARD_BADGE,
                        s.clone(),
                    )
                    .into_any_element()
                } else {
                    frosted_badge(s.clone(), backdrop.clone()).into_any_element()
                }
            }))
            .children(card.more_sources.clone().map(|m| {
                if themed_badges {
                    crate::components::badge::badge_in(
                        crate::custom_theme::slot::GAME_CARD_BADGE,
                        m,
                    )
                    .into_any_element()
                } else {
                    frosted_badge(m, backdrop.clone()).into_any_element()
                }
            }))
            .into_any_element()
    };
    let painted = backdrop.clone();
    // div.game-card__backdrop's background (over the cover, its z-index -1
    // img): the native gradient, or the theme's in its place
    let themed_backdrop =
        crate::custom_theme::apply::has_background(crate::custom_theme::slot::GAME_CARD_BACKDROP); // overflow: hidden clips at the padding box, inside the 1px border: the
    // cover, the gradient and the details pushed 24px down stop there (the
    // stats row's top no longer shows under the badges, nor through the
    // translucent border)
    let clip = div()
        .absolute()
        .inset(px(1.))
        .overflow_hidden()
        // the cover (object-fit: cover, scale 1 -> 1.05) and the gradient
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    if let Some(cover) = cover {
                        let fit = scaled(cover_fit(bounds, image_aspect(&cover)), 1.0 + 0.05 * t);
                        painted.painted.set(Some((bounds, fit)));
                        let _ = window.paint_image(bounds, fit, radii(3.), 0.0, cover, 0, false);
                    }
                    if themed_backdrop {
                        return;
                    }
                    // linear-gradient(0deg, rgba(0,0,0,.7) 50%, transparent 100%)
                    window.paint_quad(
                        gpui::PaintQuad::new(bounds)
                            .background(linear_gradient(
                                0.,
                                linear_color_stop(black(0.7), 0.5),
                                linear_color_stop(black(0.0), 1.0),
                            ))
                            .corner_radii(radii(3.)),
                    );
                },
            )
            .absolute()
            .inset_0(),
        )
        .children(crate::custom_theme::apply::overlay(
            crate::custom_theme::slot::GAME_CARD_BACKDROP,
            3.,
        ));
    div()
        .id(id)
        .relative()
        .w_full()
        .h(px(180.))
        .rounded(px(4.))
        .bg(hex(theme::DARK_BACKGROUND))
        .shadow(vec![
            BoxShadow::new(px(0.), px(0.), black(1.0)).blur_radius(px(15.)),
        ])
        .map(|d| crate::custom_theme::apply::surface(d, crate::custom_theme::slot::GAME_CARD, 4.))
        // the theme's height or aspect-ratio
        .map(|d| {
            crate::custom_theme::apply::boxed(
                d,
                crate::custom_theme::slot::GAME_CARD,
                crate::custom_theme::apply::BoxProps {
                    width: false,
                    ..crate::custom_theme::apply::BoxProps::SIZE
                },
            )
        })
        .overflow_hidden()
        .cursor_pointer()
        .transitions(|t| {
            crate::custom_theme::apply::eased(
                t.opacity(millis(200).with_easing(ease)),
                crate::custom_theme::slot::GAME_CARD,
            )
        })
        .active(|s| s.opacity(theme::ACTIVE_OPACITY))
        // .game-card__content: translateY(24px) -> 0
        .child(
            clip.child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    // the stats row slides in from under the edge, unless
                    // the theme floats it (then the content stays put)
                    .bottom(px(if float { 0. } else { -24.0 * (1.0 - t) }))
                    .px(px(16.))
                    .py(px(8.))
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(8.))
                    .text_color(hex(0xdadbe1))
                    // div.game-card__content (absolute: also the parent of
                    // its positioned children)
                    .map(|d| {
                        let slot = crate::custom_theme::slot::GAME_CARD_CONTENT;
                        crate::custom_theme::apply::boxed(
                            crate::custom_theme::apply::surface(d, slot, 0.),
                            slot,
                            crate::custom_theme::apply::BoxProps::INNER,
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .max_w_full()
                            // div.game-card__title-container
                            .map(|d| {
                                crate::custom_theme::apply::base(
                                    d,
                                    crate::custom_theme::slot::GAME_CARD_TITLE_CONTAINER,
                                )
                            })
                            .children(shop_icon.map(|g| {
                                svg()
                                    .path(icon(g))
                                    .size(px(20.))
                                    .flex_none()
                                    .text_color(hex(theme::MUTED))
                            }))
                            .child(
                                // one line, elided
                                div()
                                    .min_w_0()
                                    .text_size(px(16.))
                                    .line_height(px(20.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(theme::MUTED))
                                    // p.game-card__title
                                    .map(|d| {
                                        crate::custom_theme::apply::text(
                                            d,
                                            crate::custom_theme::slot::GAME_CARD_TITLE,
                                        )
                                    })
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .child(card.title.clone()),
                            ),
                    )
                    // ul.game-card__download-options
                    .child(
                        div()
                            .map(|d| {
                                crate::custom_theme::apply::base(
                                    d,
                                    crate::custom_theme::slot::GAME_CARD_SOURCES,
                                )
                            })
                            .child(sources),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(16.))
                            // div.game-card__specifics: a theme may float it
                            // over the content and show it on hover
                            .map(|mut d| {
                                let slot = crate::custom_theme::slot::GAME_CARD_SPECIFICS;
                                d = crate::custom_theme::apply::boxed(
                                    crate::custom_theme::apply::base(d, slot),
                                    slot,
                                    crate::custom_theme::apply::BoxProps::INNER,
                                );
                                if float {
                                    crate::custom_theme::apply::positioned(&mut d, slot);
                                    d = d.opacity(specifics_opacity);
                                }
                                d
                            })
                            .child(stat("download", downloads, t))
                            .child(stat("people", players, t))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .map(|d| specifics_item(d, t))
                                    .child(
                                        svg()
                                            .path(icon("star-fill"))
                                            .size(px(14.))
                                            .text_color(hex(0xffffff)),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(theme::SMALL_SIZE))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(hex(theme::MUTED))
                                            .child(rating),
                                    ),
                            ),
                    ),
            ),
        )
        // a theme's .game-card::before / ::after
        .map(|d| crate::custom_theme::apply::over(d, crate::custom_theme::slot::GAME_CARD, 4.))
        // the 1px border over everything
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(4.))
                .border_1()
                .border_color(theme::border()),
        )
}
