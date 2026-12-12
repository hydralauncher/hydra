//! pages/home: the Hydra Recap 2026 banner, the Hot now / Top games of the
//! week / Games to beat buttons (the flame animates while Hot is hovered),
//! Surprise me (Steam250), and twelve catalogue cards.

use std::cell::RefCell;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    BoxShadow, Context, EventEmitter, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Render, RenderImage, StatefulInteractiveElement, Styled, Window, canvas, div, img, prelude::*,
    px, relative,
};
use hydra_core::api::{ApiError, HydraApi, Options};
use hydra_media::clip::Clip;
use serde_json::Value;

use crate::app::{self, tr};
use crate::components::game_card::{CatalogueCard, game_card};
use crate::components::skeleton::skeleton;
use crate::components::{ButtonTheme, ScrollArea, button};
use crate::geom::{POSITION_CENTER, cover_fit_at, image_aspect, scaled};
use crate::nav::{GameRoute, NavEvent, encode};
use crate::pages::home_data;
use crate::theme::{self, Tween, black, ease, hex};
use crate::{gifs, shell, ui_thread};

/// `GET /catalogue/featured?language=` (public): Big Picture's hero, with a
/// fixed "en". The main window shows the Recap banner in its place.
pub fn fetch_featured(api: &HydraApi, language: &str) -> Result<Value, ApiError> {
    api.get(
        "/catalogue/featured",
        &[("language", language.to_string())],
        Options::public(),
    )
}

/// `GET /catalogue/{category}?take=&skip=0` and one `downloadSourceIds[]`
/// per source (newest first; public). The main window takes 12, Big
/// Picture's home rows 24 (12 for the hard platinums).
pub fn fetch_catalogue(
    api: &HydraApi,
    category: &str,
    take: usize,
    sources: &[Value],
) -> Result<Value, ApiError> {
    let mut query: Vec<(&str, String)> = vec![("take", take.to_string()), ("skip", "0".into())];
    for source in sources {
        if let Some(id) = source.get("id").and_then(|v| {
            v.as_str()
                .map(str::to_string)
                .or_else(|| v.as_i64().map(|n| n.to_string()))
        }) {
            query.push(("downloadSourceIds[]", id));
        }
    }
    api.get(&format!("/catalogue/{category}"), &query, Options::public())
}

/// The Hydra Recap 2026 banner: a 1920x620 VP9 WebM, 24 s at
/// 30 fps without sound, and its first frame as a WebP poster. The title is
/// part of the video, so nothing is drawn on it.
static RECAP_VIDEO: &[u8] = include_bytes!("../../assets/recap/recap-2026-banner.webm");
static RECAP_POSTER: &[u8] = include_bytes!("../../assets/recap/recap-2026-banner-poster.webp");
const RECAP_URL: &str = "https://hydrarecap.com";
/// The banner's own 3840x1240 ratio (`aspect-ratio: 3840 / 1240`): the
/// height is known before the video loads, and narrow windows show the
/// whole frame.
const RECAP_ASPECT: f32 = 3840.0 / 1240.0;
/// `object-position: center 45%`: wide windows crop the top and bottom, and
/// the banner's title block sits a little above the middle.
const RECAP_FOCUS_Y: f32 = 0.45;
/// The hero's `max-height`, and in a window at least 800px tall.
const HERO_MAX_HEIGHT: f32 = 300.0;
const HERO_TALL_MAX_HEIGHT: f32 = 400.0;
/// `transform: scale(1.02)` on hover: the zoom added at the hover's end.
const HERO_HOVER_ZOOM: f32 = 0.02;

thread_local! {
    /// The poster, decoded once: returning to Home paints it at once.
    static RECAP_STILL: RefCell<Option<Arc<RenderImage>>> = const { RefCell::new(None) };
    /// The shuffled Steam250 list and position.
    static RANDOM: RefCell<(Vec<(String, String)>, usize)> = const { RefCell::new((Vec::new(), 0)) };
}

/// One step through the shuffled list (reshuffled at its end); `None` while
/// it is empty.
fn advance_random() -> Option<(String, String)> {
    RANDOM.with(|r| {
        let mut r = r.borrow_mut();
        if r.0.is_empty() {
            return None;
        }
        r.1 += 1;
        if r.1 == r.0.len() {
            r.1 = 0;
            r.0 = home_data::shuffled(std::mem::take(&mut r.0));
        }
        r.0.get(r.1).cloned()
    })
}

/// The game page's randomizer: loads the Steam250 list first when it is
/// empty; `done` runs on a later turn of the UI thread.
pub fn next_random_game(
    done: impl FnOnce(Option<(String, String)>, &mut gpui::App) + Send + 'static,
) {
    if RANDOM.with(|r| !r.borrow().0.is_empty()) {
        let game = advance_random();
        ui_thread::invoke(move |cx| done(game, cx));
        return;
    }
    ui_thread::spawn("steam250", home_data::steam250_list, move |list, cx| {
        RANDOM.with(|r| {
            let mut r = r.borrow_mut();
            if r.0.is_empty() {
                *r = (home_data::shuffled(list), 0);
            }
        });
        done(advance_random(), cx);
    });
}

const CATEGORIES: [&str; 3] = ["hot", "weekly", "achievements"];

/// A `grid-auto-flow: column` card row's card width when the theme's
/// .game-card has no px min-width or width.
const DEFAULT_THEME_CARD_WIDTH: f32 = 300.0;

pub struct HomePage {
    scroll: ScrollArea,
    category: &'static str,
    loading: bool,
    request: u64,
    cards: Vec<CatalogueCard>,
    /// The banner's poster, then its newest video frame over it.
    poster: Option<Arc<RenderImage>>,
    clip: Option<Arc<Clip>>,
    frame: Option<Arc<RenderImage>>,
    hero_hover: Tween,
    hot_hovered: bool,
    random_ready: bool,
    started: Instant,
    /// Images to drop from the GPU atlas (replaced, or the page closed).
    retired: Vec<Arc<RenderImage>>,
}

impl EventEmitter<NavEvent> for HomePage {}

impl HomePage {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut page = HomePage {
            scroll: ScrollArea::new(),
            category: "hot",
            loading: true,
            request: 0,
            cards: Vec::new(),
            poster: RECAP_STILL.with(|s| s.borrow().clone()),
            clip: None,
            frame: None,
            hero_hover: Tween::new(0.0, 200.0, ease),
            hot_hovered: false,
            random_ready: RANDOM.with(|r| !r.borrow().0.is_empty()),
            started: Instant::now(),
            retired: Vec::new(),
        };
        page.load_banner(window, cx);
        page.load_catalogue("hot", window, cx);
        if !page.random_ready {
            Self::load_random(cx);
        }
        page
    }

    /// Leaving the page: its images leave the GPU atlas.
    pub fn release(&mut self, window: &mut Window) {
        let images = self
            .retired
            .drain(..)
            .chain(self.poster.take())
            .chain(self.frame.take())
            .chain(self.cards.iter_mut().filter_map(|c| c.cover.take()));
        for image in images {
            let _ = window.drop_image(image);
        }
    }

    /// The banner: the poster (decoded once per session), then the video,
    /// looping, while it is on screen. With reduced motion (Windows' "Show
    /// animations" off, and always on software rendering, where every frame
    /// is drawn on the CPU) the poster stays.
    fn load_banner(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.poster.is_none() {
            let weak = cx.entity().downgrade();
            ui_thread::spawn(
                "recap-poster",
                || {
                    image::load_from_memory(RECAP_POSTER)
                        .map_err(|error| log::warn!(target: "renderer", "recap poster: {error}"))
                        .ok()
                        .map(|image| crate::images::render_image(image.to_rgba8()))
                },
                move |poster, cx| {
                    let Some(poster) = poster else { return };
                    RECAP_STILL.with(|s| *s.borrow_mut() = Some(poster.clone()));
                    let _ = weak.update(cx, |page, cx| {
                        page.poster = Some(poster);
                        cx.notify();
                    });
                },
            );
        }
        if !theme::reduced_motion() {
            self.start_clip(window, cx);
        }
    }

    fn start_clip(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // frames at the drawn width at most (the window's: the hero spans it)
        let width = (f32::from(window.viewport_size().width) * app::scale()).ceil() as u32;
        let weak = cx.entity().downgrade();
        let clip = Clip::start(RECAP_VIDEO.to_vec(), width, move || {
            let weak = weak.clone();
            ui_thread::invoke(move |cx| {
                let _ = weak.update(cx, |_, cx| cx.notify());
            });
        });
        self.clip = Some(Arc::new(clip));
    }

    /// `/catalogue/{category}?take=12&skip=0&downloadSourceIds[]=…`
    fn load_catalogue(
        &mut self,
        category: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.category = category;
        self.loading = true;
        self.request += 1;
        self.started = Instant::now();
        let request = self.request;
        let (api, db) = (app::api(), app::db());
        let weak = cx.entity().downgrade();
        let card_px = (f32::from(window.viewport_size().width) / 2.0 * app::scale()).ceil() as u32;
        ui_thread::spawn(
            "home-catalogue",
            move || {
                // the download sources by createdAt, newest first.
                let sources = crate::pages::catalogue::data::download_sources(&db);
                match fetch_catalogue(&api, category, 12, &sources) {
                    Ok(Value::Array(items)) => items,
                    Ok(other) => {
                        log::warn!(target: "renderer", "Expected an array from /catalogue/{category}, received {other}");
                        Vec::new()
                    }
                    Err(error) => {
                        log::error!(target: "renderer", "catalogue {category}: {error}");
                        Vec::new()
                    }
                }
            },
            move |items, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if page.request != request {
                        return;
                    }
                    let old: Vec<_> = page
                        .cards
                        .iter_mut()
                        .filter_map(|c| c.cover.take())
                        .collect();
                    page.retired.extend(old);
                    page.cards = items.iter().map(CatalogueCard::from_json).collect();
                    page.loading = false;
                    // loading="lazy": all twelve cards are near the viewport.
                    for (index, card) in page.cards.iter().enumerate() {
                        let Some(url) = card.cover_url.clone() else {
                            continue;
                        };
                        let weak = cx.entity().downgrade();
                        crate::images::load_max_width(url, card_px, move |image, cx| {
                            let _ = weak.update(cx, |page, cx| {
                                if page.request == request
                                    && let Some(card) = page.cards.get_mut(index)
                                {
                                    card.cover = Some(image);
                                    cx.notify();
                                } else {
                                    page.retired.push(image);
                                }
                            });
                        });
                    }
                    cx.notify();
                });
            },
        );
    }

    /// A card's hover loads its game's stats, once per card.
    fn load_stats(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(card) = self.cards.get_mut(index) else {
            return;
        };
        if card.stats_requested || card.shop == "custom" {
            return;
        }
        card.stats_requested = true;
        let (shop, object_id) = (card.shop.clone(), card.object_id.clone());
        let (api, db) = (app::api(), app::db());
        let request = self.request;
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "game-stats",
            move || home_data::game_stats(&db, &api, &shop, &object_id),
            move |stats, cx| {
                let Some(stats) = stats else { return };
                let _ = weak.update(cx, |page, cx| {
                    if page.request == request
                        && let Some(card) = page.cards.get_mut(index)
                    {
                        card.set_stats(&stats);
                        cx.notify();
                    }
                });
            },
        );
    }

    fn load_random(cx: &mut Context<Self>) {
        let weak = cx.entity().downgrade();
        ui_thread::spawn("steam250", home_data::steam250_list, move |list, cx| {
            let ready = !list.is_empty();
            RANDOM.with(|r| *r.borrow_mut() = (home_data::shuffled(list), 0));
            let _ = weak.update(cx, |page, cx| {
                page.random_ready = ready;
                cx.notify();
            });
        });
    }

    /// The next game of the shuffled list.
    fn surprise(&mut self, cx: &mut Context<Self>) {
        if let Some((object_id, title)) = advance_random() {
            cx.emit(NavEvent::Navigate(format!(
                "/game/steam/{object_id}?title={}&fromRandomizer=1",
                encode(&title)
            )));
        }
    }

    /// button.hero: the Recap banner, which opens hydrarecap.com. `fill`: a
    /// theme's grid gives it its flexible row (what the header and the
    /// cards leave) in place of its own height.
    fn hero(
        &mut self,
        now: Instant,
        tall: bool,
        fill: bool,
        reduced: bool,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        if let Some(clip) = &self.clip
            && let Some(frame) = clip.take_frame()
            && let Some(old) = self
                .frame
                .replace(Arc::new(RenderImage::new(vec![image::Frame::new(frame)])))
        {
            self.retired.push(old);
        }
        // reduced motion: no zoom on hover
        let t = if reduced {
            0.0
        } else {
            self.hero_hover.value(now)
        };
        let media = self.frame.clone().or_else(|| self.poster.clone());
        let clip = self.clip.clone();
        div()
            .id("home-hero")
            .relative()
            .w_full()
            // `max-height: 300px` (400px in a window at least 800px tall)
            .when(!fill, |d| {
                d.max_h(px(if tall {
                    HERO_TALL_MAX_HEIGHT
                } else {
                    HERO_MAX_HEIGHT
                }))
            })
            .flex_none()
            .overflow_hidden()
            .bg(black(1.0))
            .shadow(vec![
                BoxShadow::new(px(0.), px(0.), black(1.0)).blur_radius(px(15.)),
            ])
            // button.hero
            .map(|d| crate::custom_theme::apply::surface(d, crate::custom_theme::slot::HERO, 0.))
            // the theme's side margins (a hero that bleeds past the page's
            // padding: `margin: 0 -16px`); its width then stretches with them
            .map(|mut d| {
                if let Some(m) = crate::custom_theme::with_style(
                    crate::custom_theme::slot::HERO,
                    hydra_theme::State::Normal,
                    |s| s.margin,
                ) {
                    let side = |m: Option<Option<hydra_theme::values::Length>>| match m {
                        Some(Some(hydra_theme::values::Length::Px(v))) => Some(v),
                        _ => None,
                    };
                    let (left, right) = (side(m[3]), side(m[1]));
                    if left.is_some() || right.is_some() {
                        let s = d.style();
                        s.size.width = Some(gpui::Length::Auto);
                        s.margin.left = left.map(|v| gpui::Length::Definite(px(v).into()));
                        s.margin.right = right.map(|v| gpui::Length::Definite(px(v).into()));
                    }
                }
                d
            })
            // the theme's height (`clamp(420px, 60vh, 640px)`)
            .map(|d| {
                crate::custom_theme::apply::boxed(
                    d,
                    crate::custom_theme::slot::HERO,
                    crate::custom_theme::apply::BoxProps {
                        width: false,
                        ..crate::custom_theme::apply::BoxProps::SIZE
                    },
                )
            })
            .when(fill, fill_rest)
            .cursor_pointer()
            .when(!reduced, |d| {
                d.on_hover(cx.listener(|page: &mut HomePage, hovered: &bool, _, cx| {
                    page.hero_hover
                        .set(if *hovered { 1.0 } else { 0.0 }, Instant::now());
                    cx.notify();
                }))
            })
            .on_click(|_, _, _| crate::services::checkout::open_external(RECAP_URL))
            // `aspect-ratio: 3840 / 1240`: the height follows the width, up
            // to the max-height (on the box itself, Taffy narrows the width
            // to keep the ratio under the max-height instead)
            .when(!fill, |d| {
                d.child(div().w_full().aspect_ratio(RECAP_ASPECT))
            })
            // video.hero__media (a theme's opacity: `.hero video { opacity: 0 }`)
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .opacity(crate::custom_theme::apply::shown(
                        crate::custom_theme::slot::HERO_MEDIA,
                    ))
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, window, _| {
                                // on screen (inside the page's viewport): it
                                // plays; scrolled away, it waits
                                if let Some(clip) = &clip
                                    && window.content_mask().bounds.intersects(&bounds)
                                {
                                    clip.seen();
                                }
                                let Some(media) = media else { return };
                                // `transform: scale(1.02)` on hover scales the
                                // video's box about its middle; object-fit
                                // covers that box
                                let fit = cover_fit_at(
                                    scaled(bounds, 1.0 + HERO_HOVER_ZOOM * t),
                                    image_aspect(&media),
                                    POSITION_CENTER,
                                    RECAP_FOCUS_Y,
                                );
                                let _ = window.paint_image(
                                    bounds,
                                    fit,
                                    Default::default(),
                                    0.0,
                                    media,
                                    0,
                                    false,
                                );
                            },
                        )
                        .absolute()
                        .inset_0(),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .border_1()
                    .border_color(theme::border()),
            )
            .into_any_element()
    }

    fn header(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let current = self.category;
        let hot_hovered = self.hot_hovered;
        let categories = CATEGORIES.iter().enumerate().map(|(index, &category)| {
            let theme = if category == current {
                ButtonTheme::Primary
            } else {
                ButtonTheme::Outline
            };
            // ul.home__buttons-list > li > button.button--{primary|outline}
            let mut b =
                button(("home-category", index), theme).theme_slot(if category == current {
                    crate::custom_theme::slot::HOME_CATEGORY_ACTIVE
                } else {
                    crate::custom_theme::slot::HOME_CATEGORY
                });
            if category == "hot" {
                // the flame: static, animated while hovered (30px at -5, -10)
                let flame = if hot_hovered {
                    gifs::get("flame-animated", 30.)
                } else {
                    gifs::still("images/flame-static.png", 30.)
                };
                b = b.child(icon_wrapper().children(
                    flame.map(|f| img(f).absolute().left(px(-5.)).top(px(-10.)).size(px(30.))),
                ));
            }
            let el = b
                .label(tr(&format!("home.{category}")))
                .on_click(cx.listener(move |page: &mut HomePage, _, window, cx| {
                    if page.category != category {
                        page.load_catalogue(category, window, cx);
                        cx.notify();
                    }
                }));
            if category == "hot" {
                el.on_hover(cx.listener(|page: &mut HomePage, hovered: &bool, _, cx| {
                    page.hot_hovered = *hovered;
                    cx.notify();
                }))
                .into_any_element()
            } else {
                el.into_any_element()
            }
        });
        let stars = gifs::get("stars-animated", 70.);
        // section.home__header > button.button--outline
        let surprise = button("home-surprise", ButtonTheme::Outline)
            .theme_slot(crate::custom_theme::slot::HOME_SURPRISE)
            .disabled(!self.random_ready)
            .child(icon_wrapper().children(
                stars.map(|s| img(s).absolute().left(px(-27.)).top(px(-28.)).size(px(70.))),
            ))
            .label(tr("home.surprise_me"))
            .on_click(cx.listener(|page: &mut HomePage, _, _, cx| page.surprise(cx)));
        // the page's padding around section.home__header, which a theme may
        // turn into a floating bar (a negative margin over the hero)
        let slot = crate::custom_theme::slot::HOME_HEADER;
        // section.home__header: 24px padding, or the theme's padding and
        // margins
        div()
            .relative()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .p(px(24.))
            .map(|d| crate::custom_theme::apply::surface(d, slot, 0.))
            .map(|d| {
                crate::custom_theme::apply::boxed(
                    d,
                    slot,
                    crate::custom_theme::apply::BoxProps::ROW,
                )
            })
            // ul.home__buttons-list (a theme's `width: 100%; justify-content:
            // center` centers the categories)
            .child({
                let list = crate::custom_theme::slot::HOME_BUTTONS_LIST;
                div()
                    .flex()
                    .gap(px(8.))
                    .map(|d| crate::custom_theme::apply::flex_layout(d, list))
                    .map(|d| {
                        crate::custom_theme::apply::boxed(
                            d,
                            list,
                            crate::custom_theme::apply::BoxProps {
                                width: true,
                                ..crate::custom_theme::apply::BoxProps::ROW
                            },
                        )
                    })
                    .children(categories)
            })
            .child(surprise)
            .into_any_element()
    }

    fn title(&self) -> gpui::AnyElement {
        let flame = (self.category == "hot")
            .then(|| gifs::get("flame-animated", 32.))
            .flatten();
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(24.))
            .h(px(28.))
            // h2.home__title (a theme may hide it)
            .map(|d| crate::custom_theme::apply::base(d, crate::custom_theme::slot::HOME_TITLE))
            .children(flame.map(|f| {
                // div.home__title-icon
                div()
                    .relative()
                    .size(px(24.))
                    .flex_none()
                    .map(|d| {
                        let slot = crate::custom_theme::slot::HOME_TITLE_ICON;
                        crate::custom_theme::apply::boxed(
                            crate::custom_theme::apply::base(d, slot),
                            slot,
                            crate::custom_theme::apply::BoxProps::SIZE,
                        )
                    })
                    .child(img(f).absolute().left(px(-4.)).top(px(-4.)).size(px(32.)))
            }))
            .child(
                // h2.home__title
                div()
                    .text_size(px(21.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(hex(theme::BODY))
                    .map(|d| {
                        crate::custom_theme::apply::text(d, crate::custom_theme::slot::CONTENT_H2)
                    })
                    .map(|d| {
                        crate::custom_theme::apply::text(d, crate::custom_theme::slot::HOME_TITLE)
                    })
                    .child(tr(&format!("home.{}", self.category))),
            )
            .into_any_element()
    }

    fn grid(&mut self, now: Instant, width: f32, cx: &mut Context<Self>) -> gpui::AnyElement {
        // 2 columns, 3 from 1000px, 4 from 1350px (page-min-width)
        // a theme's section.home__cards grid: its columns and gaps
        let cards_slot = crate::custom_theme::slot::HOME_CARDS;
        let (themed_columns, row_gap, column_gap) = crate::custom_theme::apply::grid(cards_slot);
        let row_gap = row_gap.unwrap_or(16.);
        let column_gap = column_gap.unwrap_or(16.);
        let columns = match themed_columns {
            Some(c) => c.count(width - 48., column_gap),
            None if width >= 1350.0 => 4,
            None if width >= 1000.0 => 3,
            None => 2,
        };
        let no_downloads = tr("game_card.no_downloads");
        let items: Vec<gpui::AnyElement> = if self.loading {
            (0..12)
                .map(|_| {
                    div()
                        .shadow(vec![
                            BoxShadow::new(px(0.), px(0.), black(1.0)).blur_radius(px(15.)),
                        ])
                        .child(skeleton(None, 180., 4., self.started, hex(0x444444)))
                        .into_any_element()
                })
                .collect()
        } else {
            self.cards
                .iter()
                .enumerate()
                .map(|(i, card)| {
                    let route = GameRoute {
                        shop: card.shop.clone(),
                        object_id: card.object_id.clone(),
                        title: card.title.to_string(),
                    };
                    game_card(("home-card", i), card, now, no_downloads.clone())
                        .on_hover(
                            cx.listener(move |page: &mut HomePage, hovered: &bool, _, cx| {
                                if let Some(card) = page.cards.get_mut(i) {
                                    card.hover
                                        .set(if *hovered { 1.0 } else { 0.0 }, Instant::now());
                                    crate::game::prefetch::hovered(
                                        &card.shop,
                                        &card.object_id,
                                        *hovered,
                                    );
                                }
                                if *hovered {
                                    page.load_stats(i, cx);
                                }
                                cx.notify();
                            }),
                        )
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(NavEvent::game(route.clone()));
                        }))
                        // a theme's .game-card animation (entrances)
                        .map(|d| {
                            crate::custom_theme::apply::animate(
                                d,
                                crate::custom_theme::slot::GAME_CARD,
                                ("theme-anim-card", i),
                            )
                        })
                })
                .collect()
        };
        // `grid-auto-flow: column`: every card on one row that scrolls
        // sideways, each as wide as the theme's .game-card min-width
        let flow_column =
            crate::custom_theme::with_style(cards_slot, hydra_theme::State::Normal, |s| {
                s.grid_flow_column
            })
            .unwrap_or(false);
        if flow_column {
            let card_w = crate::custom_theme::with_style(
                crate::custom_theme::slot::GAME_CARD,
                hydra_theme::State::Normal,
                |s| match s.min_width.or(s.width) {
                    Some(hydra_theme::values::Length::Px(v)) => Some(v),
                    _ => None,
                },
            )
            .flatten()
            .unwrap_or(DEFAULT_THEME_CARD_WIDTH);
            return div()
                .id("home-cards-row")
                .flex()
                .flex_none()
                .gap(px(column_gap))
                .overflow_x_scroll()
                .px(px(24.))
                .pb(px(24.))
                .map(|d| {
                    crate::custom_theme::apply::boxed(
                        d,
                        cards_slot,
                        crate::custom_theme::apply::BoxProps {
                            padding: true,
                            gap: false,
                            margin: true,
                            width: false,
                            height: false,
                        },
                    )
                })
                .children(
                    items
                        .into_iter()
                        .map(|c| div().flex_none().w(px(card_w)).child(c)),
                )
                .into_any_element();
        }
        let mut rows = Vec::new();
        let mut items = items.into_iter().peekable();
        while items.peek().is_some() {
            let row: Vec<_> = items.by_ref().take(columns).collect();
            let missing = columns - row.len();
            rows.push(
                div()
                    .flex()
                    .gap(px(column_gap))
                    .children(row.into_iter().map(|c| div().flex_1().min_w_0().child(c)))
                    .children((0..missing).map(|_| div().flex_1()))
                    .into_any_element(),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap(px(row_gap))
            .px(px(24.))
            .pb(px(24.))
            .map(|d| {
                crate::custom_theme::apply::boxed(
                    d,
                    cards_slot,
                    // its margins (Hydra's side padding is .home__content's)
                    crate::custom_theme::apply::BoxProps {
                        padding: false,
                        gap: false,
                        margin: true,
                        width: false,
                        height: false,
                    },
                )
            })
            .children(rows)
            .into_any_element()
    }

    fn animating(&self, now: Instant) -> bool {
        self.hero_hover.running(now)
            || self.cards.iter().any(|c| c.hover.running(now))
            || self.loading
    }
}

impl Render for HomePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        for image in self.retired.drain(..) {
            let _ = window.drop_image(image);
        }
        let viewport = window.viewport_size();
        let tall = f32::from(viewport.height) >= 800.0;
        // page-min-width queries the app container (scroll area + 9px gutter,
        // plus the padding a theme gives .container__content)
        let width =
            self.scroll.viewport_width() + 9.0 + crate::custom_theme::apply::content_padding_x();
        if self.animating(now) {
            window.request_animation_frame();
            shell::animating();
        }
        // a theme's section.home__content grid with a flexible row
        // (`grid-template-rows: 1fr min-content min-content`, overflow
        // hidden): the page fills the window, the hero takes what the
        // header and the cards leave, and nothing scrolls
        let fill = crate::custom_theme::with_style(
            crate::custom_theme::slot::HOME,
            hydra_theme::State::Normal,
            |s| s.grid_fill_rows,
        )
        .unwrap_or(false);
        // Windows' "Show animations" (prefers-reduced-motion) turned on: the
        // video stops and the poster stays; turned off: it plays again
        let reduced = theme::reduced_motion();
        if reduced {
            if self.clip.take().is_some()
                && let Some(frame) = self.frame.take()
            {
                let _ = window.drop_image(frame);
            }
        } else if self.clip.is_none() {
            self.start_clip(window, cx);
        }
        let hero = self.hero(now, tall, fill, reduced, cx);
        let header = self.header(cx);
        let title = self.title();
        let grid = self.grid(now, width, cx);
        // a theme's animation on section.home__content's children
        // (`.home__content > * { animation: fadeInUp }`)
        let child_anim = |el: gpui::AnyElement, slot: &str, id: &'static str| {
            if crate::custom_theme::apply::animated(slot) {
                crate::custom_theme::apply::animate(div().w_full().child(el), slot, id)
            } else {
                el
            }
        };
        // (its box takes the hero's flexible row in a fill layout)
        let hero = if fill && crate::custom_theme::apply::animated(crate::custom_theme::slot::HERO)
        {
            crate::custom_theme::apply::animate(
                div().w_full().map(fill_rest).flex().flex_col().child(hero),
                crate::custom_theme::slot::HERO,
                "theme-anim-hero",
            )
        } else {
            child_anim(hero, crate::custom_theme::slot::HERO, "theme-anim-hero")
        };
        let header = child_anim(
            header,
            crate::custom_theme::slot::HOME_HEADER,
            "theme-anim-home-header",
        );
        let title = child_anim(
            title,
            crate::custom_theme::slot::HOME_TITLE,
            "theme-anim-home-title",
        );
        let grid = child_anim(
            grid,
            crate::custom_theme::slot::HOME_CARDS,
            "theme-anim-home-cards",
        );
        let content = div()
            .w_full()
            .when(fill, |d| d.h_full().overflow_hidden())
            .flex()
            .flex_col()
            .gap(px(16.))
            // section.home__content: padding 0, gap 16px, or a theme's
            .map(|d| {
                crate::custom_theme::apply::boxed(
                    d,
                    crate::custom_theme::slot::HOME,
                    crate::custom_theme::apply::BoxProps::INNER,
                )
            })
            .child(hero)
            .child(header)
            .child(title)
            .child(grid);
        let body = if fill {
            // nothing scrolls, but the page is still measured (the cards'
            // columns follow its width)
            self.scroll.fixed(content)
        } else {
            self.scroll.render(now, window, content).into_any_element()
        };
        div()
            .id("home")
            .size_full()
            .bg(hex(theme::BACKGROUND))
            .map(crate::custom_theme::apply::page_root)
            // section.home__content
            .relative()
            .map(|d| crate::custom_theme::apply::surface(d, crate::custom_theme::slot::HOME, 0.))
            .text_size(px(theme::BODY_SIZE))
            .line_height(relative(1.362))
            .on_scroll_wheel(cx.listener(|page: &mut HomePage, ev, _, cx| {
                if page.scroll.wheel(ev) {
                    cx.notify();
                }
            }))
            .child(body)
            // a theme's section.home__content animation (a fade-in)
            .map(|d| {
                crate::custom_theme::apply::animate(
                    d,
                    crate::custom_theme::slot::HOME,
                    "theme-anim-home",
                )
            })
    }
}

/// The rest of a column's height (a fill layout's `1fr` row): the box
/// grows and shrinks to it, its own height set aside.
fn fill_rest<E: Styled>(mut el: E) -> E {
    el.style().size.height = None;
    el.flex_1().min_h_0()
}

/// div.home__icon-wrapper: the 16px box a category button's flame or the
/// Surprise button's stars sit in.
fn icon_wrapper() -> gpui::Div {
    let slot = crate::custom_theme::slot::HOME_ICON_WRAPPER;
    crate::custom_theme::apply::boxed(
        crate::custom_theme::apply::base(div().relative().size(px(16.)).flex_none(), slot),
        slot,
        crate::custom_theme::apply::BoxProps::SIZE,
    )
}
