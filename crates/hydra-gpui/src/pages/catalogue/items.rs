//! The results column: the modern rows, the classics cards, the skeleton,
//! and the pagination.

use std::time::Instant;

use gpui::{
    AnyElement, BoxShadow, Context, FontStyle, FontWeight, HighlightStyle, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, SharedString, StatefulInteractiveElement, Styled,
    StyledText, canvas, div, linear_color_stop, linear_gradient, prelude::*, px, svg,
};
use gpui_elements::editable_text::TextChanged;
use hydra_anim::resize::{resize, resize_to_fill};
use hydra_media::original::Original;
use image::{DynamicImage, imageops::FilterType};

use super::flat_row::{self, Part};
use super::{CataloguePage, Mode, data, language};
use crate::app::{self, tr};
use crate::assets::icon;
use crate::components::badge::wrapping_badge;
use crate::components::block_window::View;
use crate::components::skeleton::skeleton;
use crate::components::{ButtonTheme, button, focus};
use crate::geom::{contain_fit, cover_fit, image_aspect, radii, scaled};
use crate::nav::{GameRoute, NavEvent};
use crate::theme::{self, black, hex, white};

/// Decode a result's cover at its drawn size (modern: 200px wide;
/// classics: 135px tall plus the blurred backdrop) and hand it back.
pub(super) fn load_cover(
    page: &mut CataloguePage,
    index: usize,
    request: u64,
    cx: &mut Context<CataloguePage>,
) {
    let Some(url) = page.results.get(index).and_then(|i| i.cover_url.clone()) else {
        return;
    };
    let classics = page.results_mode == Mode::Classics;
    let scale = app::scale();
    let weak = cx.entity().downgrade();
    app::loader().run(move |http| {
        let source: hydra_media::images::Source = url.clone().into();
        let open = |original: &Original| hydra_media::images::open_bytes(&original.bytes()?);
        let Some(original) = hydra_media::images::fetch_original(http, &source) else {
            return;
        };
        let Some(img) = open(&original) else {
            return;
        };
        let (cover, backdrop) = if classics {
            let height = (135.0 * scale).ceil() as u32;
            let fit = move |img: &DynamicImage| {
                if img.height() > height {
                    resize(img, u32::MAX, height, FilterType::CatmullRom).into_rgba8()
                } else {
                    img.to_rgba8()
                }
            };
            // blur(14px) saturate(1.1), opacity .65 over #0a0a0a (baked in)
            let small = resize(&img, 64, 64, FilterType::Triangle);
            let sigma = 14.0 * small.width() as f32 / 260.0;
            let mut blurred = small.blur(sigma.max(0.5)).into_rgba8();
            for px in blurred.pixels_mut() {
                let [r, g, b, _] = px.0.map(|c| c as f32);
                let s = 1.1;
                let m = [
                    [0.213 + 0.787 * s, 0.715 - 0.715 * s, 0.072 - 0.072 * s],
                    [0.213 - 0.213 * s, 0.715 + 0.285 * s, 0.072 - 0.072 * s],
                    [0.213 - 0.213 * s, 0.715 - 0.715 * s, 0.072 + 0.928 * s],
                ];
                for (i, row) in m.iter().enumerate() {
                    let v = (row[0] * r + row[1] * g + row[2] * b).clamp(0.0, 255.0);
                    px.0[i] = (v * 0.65 + 10.0 * 0.35).round() as u8;
                }
                px.0[3] = 255;
            }
            (
                crate::images::render_restorable(fit(&img), &original, move |original| {
                    Some(fit(&open(original)?))
                }),
                Some(crate::images::render_image(blurred)),
            )
        } else {
            let w = (200.0 * scale).ceil() as u32;
            let h = (103.0 * scale).ceil() as u32;
            let fill = move |img: &DynamicImage| {
                resize_to_fill(img, w, h, FilterType::CatmullRom).into_rgba8()
            };
            let cover = crate::images::render_restorable(fill(&img), &original, move |original| {
                Some(fill(&open(original)?))
            });
            (cover, None)
        };
        crate::ui_thread::invoke(move |cx| {
            let _ = weak.update(cx, |page, cx| {
                if page.request == request
                    && let Some(item) = page.results.get_mut(index)
                {
                    crate::images::upload_ahead(&cover, crate::shell::main_window, cx);
                    item.cover = Some(cover);
                    item.backdrop = backdrop;
                    cx.notify();
                } else {
                    page.retired.push(cover);
                    page.retired.extend(backdrop);
                }
            });
        });
    });
}

fn localized_genres(page: &CataloguePage, genres: &[String]) -> Vec<String> {
    let language = language();
    let en = page.genres.get("en");
    let local = page.genres.get(&language);
    genres
        .iter()
        .map(|genre| {
            en.and_then(|en| en.iter().position(|e| e == genre))
                .and_then(|i| local?.get(i).cloned())
                .unwrap_or_else(|| genre.clone())
        })
        .collect()
}

fn plus_button(
    id: (&'static str, usize),
    added: bool,
    adding: bool,
    hover_t: f32,
    classics: bool,
) -> gpui::Stateful<gpui::Div> {
    let tooltip = if added {
        tr("game_details.already_in_library")
    } else {
        tr("game_details.add_to_library")
    };
    // button.game-item__plus-wrapper (the classics card's is its own class)
    let slot = (!classics).then_some(crate::custom_theme::slot::GAME_ITEM_PLUS);
    // a theme's plain opacity is the resting one: the card's hover (1) and
    // :disabled (0.5) are more specific rules in the stylesheet store themes
    // were written against
    let rest = slot
        .and_then(|slot| {
            crate::custom_theme::with_style(slot, hydra_theme::State::Normal, |s| s.opacity)
        })
        .flatten()
        .unwrap_or(0.0)
        .clamp(0.0, 1.0);
    // added or being added: the check at 0.5
    let opacity = if added || adding {
        0.5
    } else {
        rest + (1.0 - rest) * hover_t
    };
    // the button's `title` (shown on the disabled check too)
    let button = div()
        .id(id)
        .absolute()
        .top(px(8.))
        .right(px(8.))
        .rounded(px(999.))
        .p(px(if classics { 4. } else { 2. }))
        .when(classics, |d| {
            d.border_1()
                .border_color(white(0.12))
                .bg(black(0.6))
                // an invisible element's blur is still drawn
                .when(opacity > 0.0, |d| d.backdrop_blur(px(CLASSICS_PLUS_BLUR)))
        })
        .when_some(slot, |d, slot| {
            crate::custom_theme::apply::with_hover(
                crate::custom_theme::apply::surface(d, slot, 999.),
                slot,
            )
        })
        .opacity(opacity)
        .when(!added && !adding, |d| d.cursor_pointer())
        // a <button> (disabled once added): no ring (its outline uses the
        // undefined --color-primary), shown while keyboard-focused
        .when(!added && !adding, |d| {
            focus::keyboard_button_plain(d).focus_visible(move |s| {
                let s = s.opacity(1.0);
                // shown by focus while at rest: its blur too
                if classics {
                    s.backdrop_blur(px(CLASSICS_PLUS_BLUR))
                } else {
                    s
                }
            })
        })
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            svg()
                .path(icon(if added { "check" } else { "plus" }))
                .size(px(16.))
                .text_color(
                    slot.and_then(crate::custom_theme::apply::text_color)
                        .unwrap_or(hex(theme::MUTED)),
                ),
        );
    crate::components::title_tip::title(button, tooltip)
}

/// The ProtonDB badge's tier: the first of tier, bestReportedTier,
/// protondbSupportBadge and protondbSupportBadges[0], lowercased, when it
/// is a ProtonDB tier.
pub fn proton_tier(game: &serde_json::Value) -> Option<&'static str> {
    let raw = ["tier", "bestReportedTier", "protondbSupportBadge"]
        .iter()
        .find_map(|key| game.get(*key).and_then(serde_json::Value::as_str))
        .or_else(|| {
            game.get("protondbSupportBadges")?
                .as_array()?
                .first()?
                .as_str()
        })?;
    let value = raw.trim().to_lowercase();
    ["borked", "bronze", "silver", "gold", "platinum"]
        .into_iter()
        .find(|tier| *tier == value)
}

/// The ProtonDB badge: the logo and the tier's name on its color, 8px from
/// the cover's bottom-right corner; it lets the pointer through (no `title`
/// shows).
fn proton_badge(tier: &'static str) -> AnyElement {
    let (bg, light_text) = match tier {
        "gold" => (theme::rgba8(207, 181, 59, 1.0), false),
        "silver" => (theme::rgba8(166, 166, 166, 1.0), false),
        "bronze" => (theme::rgba8(205, 127, 50, 1.0), true),
        "borked" => (hex(0xd72626), true),
        _ => (theme::rgba8(180, 199, 220, 1.0), false),
    };
    div()
        .absolute()
        .right(px(8.))
        .bottom(px(8.))
        .flex()
        .items_center()
        .gap(px(4.))
        .px(px(8.))
        .py(px(4.))
        .rounded(px(4.))
        .border_1()
        .border_color(black(0.25))
        .bg(bg)
        .shadow(vec![
            BoxShadow::new(px(0.), px(2.), black(0.28)).blur_radius(px(4.)),
        ])
        .text_size(px(theme::SMALL_SIZE))
        .line_height(px(theme::SMALL_SIZE * 1.25))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if light_text {
            hex(0xffffff)
        } else {
            hex(0x0a0a0a)
        })
        .whitespace_nowrap()
        .child(
            gpui::img(SharedString::from("icons/protondb-logo.svg"))
                .size(px(12.))
                .flex_none()
                .opacity(0.95),
        )
        .child(tr(&format!("game_details.protondb_tier_{tier}")))
        .into_any_element()
}

fn modern_item(
    page: &CataloguePage,
    index: usize,
    now: Instant,
    library: &std::collections::HashSet<String>,
    layout: u64,
    moving: bool,
    cx: &mut Context<CataloguePage>,
) -> AnyElement {
    let item = &page.results[index];
    let t = item.hover.value(now);
    let key = format!("{}:{}", item.shop, item.object_id);
    let added = library.contains(&key);
    let adding = page.adding.contains(&key);
    let genres = localized_genres(page, &item.genres);
    let places = &item.places;
    let flat = (moving
        && crate::custom_theme::current().is_none()
        && item.cover_url.is_some()
        && !genres.is_empty()
        && item.proton.filter(|_| data::show_proton()).is_none())
    .then(|| {
        flat_row::flat(
            places,
            layout,
            flat_row::Row {
                title: item.title.clone(),
                genres: genres.join(", ").into(),
                badges: item.sources.clone(),
                cover: item.cover.clone(),
                lit: t,
            },
        )
    })
    .flatten();
    let cover = item.cover.clone();
    let has_cover = item.cover_url.is_some();
    let proton = item.proton.filter(|_| data::show_proton());
    let route = GameRoute {
        shop: item.shop.clone(),
        object_id: item.object_id.clone(),
        title: item.title.to_string(),
    };
    let cover_radii =
        crate::custom_theme::apply::radii(crate::custom_theme::slot::GAME_ITEM_COVER_WRAPPER, 0.);
    let cover_box = || {
        div()
            .relative()
            .w(px(200.))
            .h(px(103.))
            .flex_none()
            .overflow_hidden()
            .border_r_1()
            .border_color(theme::border())
            // .game-item__cover-wrapper > img.game-item__cover: the wrapper
            // (200x103, overflow hidden) crops the image, so the cover's own
            // size never sizes the box (a `height: 100%` is the wrapper's)
            .map(|d| {
                crate::custom_theme::apply::base(d, crate::custom_theme::slot::GAME_ITEM_COVER)
            })
            // div.game-item__cover-wrapper: a theme's size (an aspect-ratio
            // too), its margins, border and corners
            .map(|d| {
                let slot = crate::custom_theme::slot::GAME_ITEM_COVER_WRAPPER;
                crate::custom_theme::apply::boxed(
                    crate::custom_theme::apply::surface(d, slot, 0.),
                    slot,
                    crate::custom_theme::apply::BoxProps {
                        margin: true,
                        ..crate::custom_theme::apply::BoxProps::SIZE
                    },
                )
            })
            .map(|d| {
                if has_cover {
                    d.child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, window, _| {
                                if let Some(cover) = cover {
                                    let fit = cover_fit(bounds, image_aspect(&cover));
                                    let _ = window.paint_image(
                                        bounds,
                                        fit,
                                        cover_radii,
                                        0.0,
                                        cover,
                                        0,
                                        false,
                                    );
                                }
                            },
                        )
                        .size_full(),
                    )
                } else {
                    // linear-gradient(90deg, white .1, .05, .1) with the question mark
                    d.child(
                        div()
                            .size_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                canvas(
                                    |_, _, _| (),
                                    |bounds, _, window, _| {
                                        let half = gpui::Bounds {
                                            origin: bounds.origin,
                                            size: gpui::size(
                                                bounds.size.width / 2.0,
                                                bounds.size.height,
                                            ),
                                        };
                                        let right = gpui::Bounds {
                                            origin: gpui::point(
                                                bounds.origin.x + bounds.size.width / 2.0,
                                                bounds.origin.y,
                                            ),
                                            size: half.size,
                                        };
                                        window.paint_quad(gpui::PaintQuad::new(half).background(
                                            linear_gradient(
                                                90.,
                                                linear_color_stop(white(0.1), 0.),
                                                linear_color_stop(white(0.05), 1.),
                                            ),
                                        ));
                                        window.paint_quad(gpui::PaintQuad::new(right).background(
                                            linear_gradient(
                                                90.,
                                                linear_color_stop(white(0.05), 0.),
                                                linear_color_stop(white(0.1), 1.),
                                            ),
                                        ));
                                    },
                                )
                                .absolute()
                                .inset_0(),
                            )
                            .child(
                                svg()
                                    .path(icon("question"))
                                    .size(px(28.))
                                    .text_color(hex(theme::BODY)),
                            ),
                    )
                }
            })
            // the ProtonDB badge (Linux)
            .children(proton.map(proton_badge))
            .child(places.probe(Part::Cover, layout))
    };
    let details = || {
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(4.))
            .py(px(16.))
            .min_w_0()
            // div.game-item__details
            .map(|d| {
                let slot = crate::custom_theme::slot::GAME_ITEM_DETAILS;
                crate::custom_theme::apply::boxed(
                    crate::custom_theme::apply::base(d, slot),
                    slot,
                    crate::custom_theme::apply::BoxProps::INNER,
                )
            })
            // the title: body size, muted, one line elided
            .child(
                div()
                    .relative()
                    .w_full()
                    .text_size(px(theme::BODY_SIZE))
                    .text_color(hex(theme::MUTED))
                    // .game-item__details > span
                    .map(|d| {
                        crate::custom_theme::apply::text(
                            d,
                            crate::custom_theme::slot::GAME_ITEM_TITLE,
                        )
                    })
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(item.title.clone())
                    .child(places.title_probe(item.title.clone(), layout)),
            )
            .child(if genres.is_empty() {
                div()
                    .mb(px(4.))
                    .text_size(px(theme::SMALL_SIZE))
                    .italic()
                    .text_color(white(0.35))
                    .child(tr("catalogue.no_genres"))
            } else {
                div()
                    .relative()
                    .mb(px(4.))
                    .text_size(px(theme::SMALL_SIZE))
                    .text_color(hex(theme::BODY))
                    // span.game-item__genres
                    .map(|d| {
                        crate::custom_theme::apply::text(
                            d,
                            crate::custom_theme::slot::GAME_ITEM_GENRES,
                        )
                    })
                    .child(genres.join(", "))
                    .child(places.probe(Part::Genres, layout))
            })
            .child(
                div()
                    .relative()
                    .child(crate::components::badge::flat_badges_in(
                        crate::custom_theme::slot::GAME_ITEM_BADGE,
                        &item.sources,
                    ))
                    .child(places.probe(Part::Badges, layout)),
            )
    };
    div()
        .id(("catalogue-item", index))
        // the card's link: a tab stop, no ring (var(--color-primary))
        .map(focus::keyboard_link_plain)
        .relative()
        .w_full()
        .min_h(px(103.))
        .rounded(px(4.))
        .border_1()
        .border_color(theme::border())
        .bg(hex(theme::DARK_BACKGROUND))
        .map(|d| crate::custom_theme::apply::surface(d, crate::custom_theme::slot::GAME_ITEM, 4.))
        .map(|d| {
            crate::custom_theme::apply::boxed(
                d,
                crate::custom_theme::slot::GAME_ITEM,
                crate::custom_theme::apply::BoxProps::INNER,
            )
        })
        .map(|d| crate::custom_theme::apply::with_hover(d, crate::custom_theme::slot::GAME_ITEM))
        .map(|d| crate::custom_theme::apply::transitions(d, crate::custom_theme::slot::GAME_ITEM))
        .overflow_hidden()
        .cursor_pointer()
        .on_hover(
            cx.listener(move |page: &mut CataloguePage, hovered: &bool, _, cx| {
                if let Some(item) = page.results.get_mut(index) {
                    item.hover
                        .set(if *hovered { 1.0 } else { 0.0 }, Instant::now());
                    crate::game::prefetch::hovered(&item.shop, &item.object_id, *hovered);
                }
                cx.notify();
            }),
        )
        .on_click(cx.listener(move |_, _, _, cx| cx.emit(NavEvent::game(route.clone()))))
        .map(|d| match flat {
            Some((height, picture)) => d.h(px(height + 2.0)).child(picture),
            None => d
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(16.))
                        .w_full()
                        .bg(white(0.05 * t))
                        .child(cover_box())
                        .child(details()),
                )
                .child(places.probe(Part::Row, layout)),
        })
        .child(
            plus_button(("catalogue-plus", index), added, adding, t, false).on_click(cx.listener(
                move |page: &mut CataloguePage, _, _, cx| {
                    cx.stop_propagation();
                    page.add_to_library(index, cx);
                },
            )),
        )
        // a theme's .game-item animation (entrances)
        .map(|d| {
            crate::custom_theme::apply::animate(
                d,
                crate::custom_theme::slot::GAME_ITEM,
                ("theme-anim-item", index),
            )
        })
}

/// The classics card's platform and genres as one wrapping line: the
/// platform (white .7), " · ", then the genres, or "No categories" in
/// italic white .3. A card without a platform shows the genres alone.
/// The classics card's details: the genres' text opacity, the platform's
/// and the Recomp line's (a step brighter), "No categories"' (a step
/// dimmer), and the Recomp line's icon size (its text's size).
const CLASSICS_GENRES_ALPHA: f32 = 0.5;
const CLASSICS_EMPHASIS_ALPHA: f32 = 0.7;
const CLASSICS_NO_GENRES_ALPHA: f32 = 0.3;
const CLASSICS_RECOMP_ICON_SIZE: f32 = theme::SMALL_SIZE;
/// The classics plus button's backdrop blur (hover and keyboard focus).
const CLASSICS_PLUS_BLUR: f32 = 8.0;

fn classics_meta(platform: Option<&str>, genres: &[String]) -> StyledText {
    let mut text = String::new();
    let mut runs = Vec::new();
    if let Some(label) = platform.filter(|p| !p.is_empty()).map(data::platform_label) {
        text.push_str(label);
        runs.push((
            0..text.len(),
            HighlightStyle {
                color: Some(theme::hsla(white(CLASSICS_EMPHASIS_ALPHA))),
                ..Default::default()
            },
        ));
        text.push_str(" · ");
    }
    if genres.is_empty() {
        let start = text.len();
        text.push_str(&tr("catalogue.no_genres"));
        runs.push((
            start..text.len(),
            HighlightStyle {
                color: Some(theme::hsla(white(CLASSICS_NO_GENRES_ALPHA))),
                font_style: Some(FontStyle::Italic),
                ..Default::default()
            },
        ));
    } else {
        text.push_str(&genres.join(", "));
    }
    StyledText::new(text).with_highlights(runs)
}

fn classics_item(
    page: &CataloguePage,
    index: usize,
    now: Instant,
    library: &std::collections::HashSet<String>,
    cx: &mut Context<CataloguePage>,
) -> AnyElement {
    let item = &page.results[index];
    let t = item.hover.value(now);
    let pointer_over = item.hover.target() > 0.5;
    let key = format!("{}:{}", item.shop, item.object_id);
    let added = library.contains(&key);
    let adding = page.adding.contains(&key);
    let genres = localized_genres(page, &item.genres);
    let cover = item.cover.clone();
    let backdrop = item.backdrop.clone();
    let route = GameRoute {
        shop: item.shop.clone(),
        object_id: item.object_id.clone(),
        title: item.title.to_string(),
    };
    // the recompilation badge behind the RECOMPILATIONS flag, read when drawn
    let recompilation = item.recompilation && crate::services::features::enabled("RECOMPILATIONS");
    // the card's overflow: hidden with its 8px radius (7px inside the
    // border): GPUI clips square, so the cover's top corners are rounded
    // themselves
    let top_corners = gpui::Corners {
        top_left: px(7.),
        top_right: px(7.),
        bottom_left: px(0.),
        bottom_right: px(0.),
    };
    // Nothing is drawn over the cover but the hover's add button, which
    // sits beside the art: the platform and Recomp are in the details.
    let cover_area = div()
        .relative()
        .flex_none()
        .h(px(151.))
        .w_full()
        .overflow_hidden()
        .rounded_t(px(7.))
        .bg(hex(0x0a0a0a))
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    if let Some(backdrop) = backdrop {
                        let fit = scaled(cover_fit(bounds, image_aspect(&backdrop)), 1.25);
                        let _ =
                            window.paint_image(bounds, fit, top_corners, 0.0, backdrop, 0, false);
                    }
                    if let Some(cover) = cover {
                        // height 135px, max-width 80%, contain, centered
                        let aspect = image_aspect(&cover);
                        let h = 135.0f32;
                        let w = (h * aspect).min(f32::from(bounds.size.width) * 0.8);
                        let boxed =
                            gpui::Bounds::centered_at(bounds.center(), gpui::size(px(w), px(h)));
                        let fit = contain_fit(boxed, aspect);
                        window.paint_drop_shadows(
                            fit,
                            radii(4.),
                            0.0,
                            &[
                                BoxShadow::new(px(0.), px(11.), black(0.05)).blur_radius(px(7.)),
                                BoxShadow::new(px(0.), px(5.), black(0.09)).blur_radius(px(5.)),
                                BoxShadow::new(px(0.), px(1.), black(0.1)).blur_radius(px(3.)),
                            ],
                        );
                        let _ = window.paint_image(fit, fit, radii(4.), 0.0, cover, 0, false);
                        window.paint_quad(
                            gpui::PaintQuad::new(fit)
                                .corner_radii(radii(4.))
                                .border_widths(gpui::Edges::all(px(1.)))
                                .border_color(white(0.12)),
                        );
                    }
                },
            )
            .absolute()
            .inset_0(),
        )
        .when(item.cover_url.is_none(), |d| {
            d.flex().items_center().justify_center().child(
                svg()
                    .path(icon("question"))
                    .size(px(28.))
                    .text_color(white(0.4)),
            )
        });
    let sources = item.sources.clone();
    let shown = sources.len().min(3);
    let more = sources.len() - shown;
    // The title and the platform · genres line wrap instead of eliding, the
    // badges wrap instead of clipping, and the badges sit at the card's
    // bottom: a row's cards are as tall as its tallest.
    let details = div()
        .flex_grow(1.)
        .flex()
        .flex_col()
        .gap(px(4.))
        .pt(px(4.))
        .px(px(12.))
        .pb(px(12.))
        .child(crate::components::title_tip::title(
            div()
                .id(("classics-title", index))
                .text_size(px(theme::BODY_SIZE))
                .font_weight(FontWeight::BOLD)
                .text_color(white(0.8))
                .child(item.title.clone()),
            item.title.clone(),
        ))
        .child(
            div()
                .text_size(px(theme::SMALL_SIZE))
                .text_color(white(CLASSICS_GENRES_ALPHA))
                .child(classics_meta(item.platform.as_deref(), &genres)),
        )
        .when(recompilation, |d| {
            d.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .text_size(px(theme::SMALL_SIZE))
                    .text_color(white(CLASSICS_EMPHASIS_ALPHA))
                    .child(
                        svg()
                            .path(icon("device-desktop"))
                            .flex_none()
                            .size(px(CLASSICS_RECOMP_ICON_SIZE))
                            .text_color(white(CLASSICS_EMPHASIS_ALPHA)),
                    )
                    .child(tr("catalogue.recompilation_badge")),
            )
        })
        .when(!sources.is_empty(), |d| {
            d.child(
                div()
                    .mt_auto()
                    .pt(px(4.))
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .children(sources.into_iter().take(shown).map(wrapping_badge))
                    .when(more > 0, |d| d.child(wrapping_badge(format!("+{more}")))),
            )
        });
    div()
        .id(("catalogue-classic", index))
        .map(focus::keyboard_link_plain)
        .relative()
        .rounded(px(8.))
        .border_1()
        // white .16 under the pointer (0.15s)
        .border_color(if pointer_over {
            white(0.16)
        } else {
            theme::border()
        })
        .transitions(|tr| {
            tr.border_color(gpui::MotionDurationExt::with_easing(
                gpui::millis(150),
                crate::theme::ease,
            ))
        })
        .bg(hex(theme::DARK_BACKGROUND))
        .overflow_hidden()
        .cursor_pointer()
        // fills its cell, which the row stretches to its tallest card
        .flex_grow(1.)
        .flex()
        .flex_col()
        .gap(px(8.))
        .on_hover(
            cx.listener(move |page: &mut CataloguePage, hovered: &bool, _, cx| {
                if let Some(item) = page.results.get_mut(index) {
                    item.hover
                        .set(if *hovered { 1.0 } else { 0.0 }, Instant::now());
                    crate::game::prefetch::hovered(&item.shop, &item.object_id, *hovered);
                }
                cx.notify();
            }),
        )
        .on_click(cx.listener(move |_, _, _, cx| cx.emit(NavEvent::game(route.clone()))))
        .child(cover_area)
        .child(details)
        .child(
            plus_button(("catalogue-plus", index), added, adding, t, true).on_click(cx.listener(
                move |page: &mut CataloguePage, _, _, cx| {
                    cx.stop_propagation();
                    page.add_to_library(index, cx);
                },
            )),
        )
        .into_any_element()
}

pub(super) fn results(
    page: &mut CataloguePage,
    now: Instant,
    width: f32,
    view: Option<View>,
    window: &gpui::Window,
    cx: &mut Context<CataloguePage>,
) -> AnyElement {
    let classics = page.mode == Mode::Classics;
    let skeleton_on = !page.search_failed
        && (page.loading
            || page.results_page != page.page
            || page.results_title != page.filters.title
            || page.results_mode != page.mode);
    let error = page.search_failed.then(|| {
        const LOAD_ERROR_ROW_GAP: f32 = 8.;

        div()
            .flex()
            .items_center()
            .gap(px(LOAD_ERROR_ROW_GAP))
            .child(tr("catalogue.page_load_failed"))
            .child(
                button("retry-catalogue-page", ButtonTheme::Outline)
                    .label(tr("catalogue.retry_page"))
                    .on_click(cx.listener(|page: &mut CataloguePage, _, _, cx| page.refresh(cx))),
            )
    });
    let pagination = pagination(page, cx);
    // div.catalogue__games-container(--classics)
    let games = |d: gpui::Div| {
        let d = crate::custom_theme::apply::surface(
            d.relative(),
            crate::custom_theme::slot::CATALOGUE_GAMES,
            0.,
        );
        crate::custom_theme::apply::boxed(
            d,
            crate::custom_theme::slot::CATALOGUE_GAMES,
            crate::custom_theme::apply::BoxProps::INNER,
        )
    };
    let (columns, row_gap, column_gap) = if classics {
        // 3 columns (2 below 1024px of page width), gap 16; each cell is
        // stretched to the row's height and its card fills it
        let columns = if width > 9.0 && width <= 1024.0 { 2 } else { 3 };
        (columns, 16., 16.)
    } else {
        // a theme's div.catalogue__games-container grid
        // (`grid-template-columns: repeat(4, 24%)`): its rows of items
        let (themed, row_gap, column_gap) =
            crate::custom_theme::apply::grid(crate::custom_theme::slot::CATALOGUE_GAMES);
        let column_gap = column_gap.unwrap_or(0.);
        // its own box: the results' width (beside the filter rail, inside
        // the page's padding) less its padding; the page's before the
        // first layout
        let measured = page.results_w.get();
        let grid_w = if measured > 0.0 {
            (measured
                - crate::custom_theme::apply::padding_x(crate::custom_theme::slot::CATALOGUE_GAMES))
            .max(0.0)
        } else {
            width
        };
        let columns = themed.map_or(1, |c| c.count(grid_w, column_gap)).max(1);
        (columns, row_gap.unwrap_or(8.), column_gap)
    };
    let row = |cells: Vec<AnyElement>| -> AnyElement {
        if classics {
            let missing = columns - cells.len();
            div()
                .flex()
                .gap(px(column_gap))
                .children(
                    cells
                        .into_iter()
                        .map(|c| div().flex_1().min_w_0().flex().flex_col().child(c)),
                )
                .children((0..missing).map(|_| div().flex_1()))
                .into_any_element()
        } else if columns > 1 {
            let missing = columns - cells.len();
            div()
                .flex()
                .gap(px(column_gap))
                .children(cells.into_iter().map(|c| div().flex_1().min_w_0().child(c)))
                .children((0..missing).map(|_| div().flex_1()))
                .into_any_element()
        } else {
            div().w_full().children(cells).into_any_element()
        }
    };
    let mut rows: Vec<AnyElement> = Vec::new();
    if skeleton_on {
        let indices: Vec<usize> = (0..data::PAGE_SIZE).collect();
        for chunk in indices.chunks(columns) {
            rows.push(row(chunk
                .iter()
                .map(|_| {
                    if classics {
                        skeleton(None, 220., 8., page.started, hex(0x444444)).into_any_element()
                    } else {
                        div()
                            .rounded(px(4.))
                            .border_1()
                            .border_color(white(0.15))
                            .overflow_hidden()
                            .child(skeleton(None, 103., 4., page.started, hex(0x444444)))
                            .into_any_element()
                    }
                })
                .collect()));
        }
    } else if !page.search_failed {
        let library = app::library_keys();
        let count = page.results.len();
        let view = view.filter(|_| {
            !crate::custom_theme::apply::animated(crate::custom_theme::slot::GAME_ITEM)
        });
        let key = page.blocks_key((columns, page.results_w.get().to_bits()));
        let moving = page.scroll.animating(now);
        page.result_rows
            .begin(key, count.div_ceil(columns), view, window, cx);
        for index in 0..count.div_ceil(columns) {
            let items = index * columns..((index + 1) * columns).min(count);
            let hovered = page.results[items.clone()]
                .iter()
                .any(|item| item.hover.target() > 0.0 || item.hover.running(now));
            let content =
                (hovered || page.result_rows.skipped_height(index).is_none()).then(|| {
                    row(items
                        .map(|item| {
                            if classics {
                                classics_item(page, item, now, &library, cx)
                            } else {
                                modern_item(page, item, now, &library, key, moving, cx)
                            }
                        })
                        .collect())
                });
            rows.push(page.result_rows.block(index, content));
        }
    }
    div()
        .flex()
        .flex_col()
        .gap(px(row_gap))
        .map(games)
        .children(error)
        .children(rows)
        .child(pagination)
        .into_any_element()
}

fn pagination(page: &mut CataloguePage, cx: &mut Context<CataloguePage>) -> AnyElement {
    let total = page.count.div_ceil(data::PAGE_SIZE as u64) as usize;
    let current = page.page;
    let container = div().flex().justify_end().items_center().mt(px(16.));
    if total <= 1 {
        return container.into_any_element();
    }
    let i18n = app::i18n();
    let mut start = current.saturating_sub(1).max(1);
    let mut end = start + 4;
    if end > total {
        end = total;
        start = end.saturating_sub(4).max(1);
    }
    let leading_jump = end >= total && start > 1;
    let trailing_jump = end < total;
    let square = |id: SharedString, theme: ButtonTheme| button(id, theme);
    let page_button = |n: usize, cx: &mut Context<CataloguePage>| {
        square(
            format!("page-{n}").into(),
            if n == current {
                ButtonTheme::Primary
            } else {
                ButtonTheme::Outline
            },
        )
        .theme_slot(if n == current {
            crate::custom_theme::slot::PAGINATION_BUTTON_ACTIVE
        } else {
            crate::custom_theme::slot::PAGINATION_BUTTON
        })
        .label(i18n.format_number(n as f64))
        .w(px(40.))
        .px_0()
        .on_click(cx.listener(move |page: &mut CataloguePage, _, _, cx| page.set_page(n, cx)))
        .into_any_element()
    };
    // the arrows name what they do in a tooltip
    let arrow = |id: &'static str,
                 glyph: &'static str,
                 size: f32,
                 target: usize,
                 disabled: bool,
                 cx: &mut Context<CataloguePage>| {
        // English defaults: no locale has these keys
        let (key, default) = match id {
            "page-first" => ("catalogue.go_to_first_page", "Go to first page"),
            "page-prev" => ("catalogue.go_to_previous_page", "Go to previous page"),
            "page-next" => ("catalogue.go_to_next_page", "Go to next page"),
            _ => ("catalogue.go_to_last_page", "Go to last page"),
        };
        let tip = crate::app::tr_or(key, default);
        let el =
            div().id(SharedString::from(format!("{id}-tip"))).child(
                square(id.into(), ButtonTheme::Outline)
                    .theme_slot(crate::custom_theme::slot::PAGINATION_BUTTON)
                    .disabled(disabled)
                    .glyph(glyph, size)
                    .w(px(40.))
                    .px_0()
                    .on_click(cx.listener(move |page: &mut CataloguePage, _, _, cx| {
                        page.set_page(target, cx)
                    })),
            );
        crate::components::tooltip::attach(el, id, tip, crate::components::tooltip::Place::Top)
            .into_any_element()
    };
    let jump = |page: &mut CataloguePage, cx: &mut Context<CataloguePage>| -> AnyElement {
        if let Some(state) = page.jump.clone() {
            return div()
                .id("page-jump")
                .w(px(40.))
                .h(px(40.))
                .rounded(px(8.))
                .border_1()
                .border_color(theme::border())
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(theme::SMALL_SIZE))
                .on_key_down(cx.listener(
                    move |page: &mut CataloguePage, ev: &KeyDownEvent, _, cx| {
                        match ev.keystroke.key.as_str() {
                            "enter" => {
                                let total = page.count.div_ceil(data::PAGE_SIZE as u64) as i32;
                                let text = page
                                    .jump
                                    .as_ref()
                                    .map(|j| j.read(cx).as_str().to_string())
                                    .unwrap_or_default();
                                let value = data::jump_value(&text, total);
                                if let Ok(n) = value.parse::<usize>() {
                                    page.set_page(n, cx);
                                }
                                page.jump = None;
                                cx.notify();
                            }
                            "escape" => {
                                page.jump = None;
                                cx.notify();
                            }
                            _ => {}
                        }
                    },
                ))
                .on_mouse_down_out(cx.listener(|page: &mut CataloguePage, _, _, cx| {
                    page.jump = None;
                    cx.notify();
                }))
                // __page-input: text-align center, 0 4px padding. The editable
                // text draws left-aligned, so the field takes its text's width
                // (no width set) and the box centers it; the caret is the text
                // color (muted), 1px wide.
                .child(
                    gpui_elements::editable_text::text_input("page-jump-input")
                        .state(state.downgrade())
                        .max_w(px(30.))
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(hex(theme::MUTED))
                        .caret_color(theme::hsla(hex(theme::MUTED)))
                        .caret_w(px(1.))
                        .map(|input| {
                            crate::components::input_viewport::input_viewport(input, &state)
                        }),
                )
                .into_any_element();
        }
        square("page-jump-open".into(), ButtonTheme::Outline)
            .label("...")
            .w(px(40.))
            .px_0()
            .on_click(cx.listener(|page: &mut CataloguePage, _, window, cx| {
                let state = crate::components::text_field::text_state(cx);
                let total = page.count.div_ceil(data::PAGE_SIZE as u64) as i32;
                cx.subscribe(&state, move |_, state, _: &TextChanged, cx| {
                    let text = state.read(cx).as_str().to_string();
                    let value = data::jump_value(&text, total);
                    if value != text {
                        state.update(cx, |s, cx| s.emplace(&value, cx));
                    }
                })
                .detach();
                let focus = gpui::Focusable::focus_handle(state.read(cx), cx);
                window.focus(&focus, cx);
                page.jump = Some(state);
                cx.notify();
            }))
            .into_any_element()
    };
    let mut row: Vec<AnyElement> = Vec::new();
    if start > 1 {
        row.push(arrow(
            "page-first",
            "lucide-chevrons-left",
            18.,
            1,
            false,
            cx,
        ));
    }
    row.push(arrow(
        "page-prev",
        "lucide-chevron-left",
        16.,
        current.saturating_sub(1).max(1),
        current == 1,
        cx,
    ));
    if leading_jump {
        row.push(page_button(1, cx));
        row.push(jump(page, cx));
    }
    for n in start..=end {
        row.push(page_button(n, cx));
    }
    if trailing_jump {
        row.push(jump(page, cx));
        row.push(
            square("page-last-number".into(), ButtonTheme::Outline)
                .disabled(current == total)
                .label(i18n.format_number(total as f64))
                .w(px(40.))
                .px_0()
                .on_click(
                    cx.listener(move |page: &mut CataloguePage, _, _, cx| page.set_page(total, cx)),
                )
                .into_any_element(),
        );
    }
    row.push(arrow(
        "page-next",
        "lucide-chevron-right",
        16.,
        (current + 1).min(total),
        current == total,
        cx,
    ));
    if end < total {
        row.push(arrow(
            "page-last",
            "lucide-chevrons-right",
            18.,
            total,
            false,
            cx,
        ));
    }
    container
        .child(div().flex().gap(px(4.)).children(row))
        .into_any_element()
}
