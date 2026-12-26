//! The library page: the hero, the filters and the games in a grid (or a
//! list), each fading in when the tab, the view, the sort, the filter or
//! the search changes.
//!
//! The grid is virtualized: every card is declared to the navigation with
//! its rectangle, only the rows near the viewport are built.

pub(in crate::big_picture) mod art;
pub(in crate::big_picture::pages) mod cards;
mod context_menu;
pub(in crate::big_picture) mod filters;
pub(in crate::big_picture) mod hero;

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Bounds, Context, ElementTransform, InteractiveElement, IntoElement, ParentElement,
    Pixels, Rgba, ScrollHandle, Styled, Task, WeakEntity, Window, canvas, div, point, prelude::*,
    px, size,
};
use hydra_bp_data::collections::CollectionsState;
use hydra_bp_data::library_page::{self as data, PageData, SecondaryFilter, SortOption, ViewMode};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_core::library::{LibraryGame, Presentation};
use serde_json::Value;

use super::super::app::BigPicture;
use crate::big_picture::components::input::InputState;
use crate::big_picture::modals::download_game::{DownloadGame, DownloadGameModal};

use crate::big_picture::components::exact;
use crate::big_picture::nav::{self, Handler, elements::FocusItem, elements::Group};
use crate::big_picture::theme;

/// The library page's navigation ids.
pub(super) mod ids_local {
    pub const PAGE_REGION_ID: &str = "library-page";
    pub const HERO_ACTIONS_REGION_ID: &str = "library-hero-actions";
    pub const HERO_LAUNCH_BUTTON_ID: &str = "library-hero-launch-button";
    pub const HERO_OPEN_SETTINGS_BUTTON_ID: &str = "library-hero-open-settings-button";
    pub const HERO_FAVORITE_BUTTON_ID: &str = "library-hero-favorite-button";
    pub const FILTERS_TOOLBAR_REGION_ID: &str = "library-filters-toolbar";
    pub const FILTERS_SEARCH_INPUT_ID: &str = "library-filters-search-input";
    pub const FILTERS_SORT_SELECT_ID: &str = "library-filters-sort-select";
    pub const FILTERS_FILTER_SELECT_ID: &str = "library-filters-filter-select";
    pub const FILTERS_LIST_VIEW_BUTTON_ID: &str = "library-filters-list-view-button";
    pub const FILTERS_GRID_VIEW_BUTTON_ID: &str = "library-filters-grid-view-button";
    pub const FOCUS_GRID_REGION_ID: &str = "library-focus-grid";
    pub const FOCUS_LIST_REGION_ID: &str = "library-focus-list";

    /// The focus id of a filters tab.
    pub fn tab_focus_id(value: &str) -> String {
        match value {
            "all" | "moderns" | "classics" | "favorites" | "completed" => {
                format!("library-filters-tab-{value}")
            }
            collection => format!("library-filters-tab-collection-{collection}"),
        }
    }

    pub fn grid_item_id(game_id: &str) -> String {
        format!("library-focus-grid-item-{game_id}")
    }

    pub fn list_item_id(game_id: &str) -> String {
        format!("library-focus-list-item-{game_id}")
    }
}
use ids_local as ids;

/// The page's scroll container (the test script's `scroll page`).
const SCROLL_ID: &str = "page";
const FEATURED_GAME_INTERVAL: Duration = Duration::from_secs(60);
/// The content's fade (opacity and y, 0.18s ease-out).
const CONTENT_FADE_MS: f32 = 180.;
/// The grid's side padding, then its row gap.
const GRID_PADDING: f32 = 64.;
const ROW_GAP: f32 = 64.;
/// Gaps of the page's focus group, the filters' height and the bottom padding.
const SECTION_GAP: f32 = 16.;
const FILTERS_HEIGHT: f32 = 176.;
const PAGE_PADDING_BOTTOM: f32 = 32.;
const ROWS_AHEAD: usize = 2;
const CARD_OUTSET: f32 = 16.;

/// A CSS color string (`#rrggbb`, `rgb()`) as an Rgba.
pub(super) fn string_color(value: &str) -> Option<Rgba> {
    let value = value.trim();
    if let Some((r, g, b)) = hydra_core::dominant_color::parse_hex_color(value) {
        return Some(crate::theme::rgba8(r, g, b, 1.));
    }
    let inner = value
        .strip_prefix("rgb(")
        .or_else(|| value.strip_prefix("rgba("))?
        .strip_suffix(')')?;
    let parts: Vec<f32> = inner
        .split(',')
        .filter_map(|p| p.trim().parse().ok())
        .collect();
    match parts.as_slice() {
        [r, g, b] => Some(crate::theme::rgba8(*r as u8, *g as u8, *b as u8, 1.)),
        [r, g, b, a] => Some(crate::theme::rgba8(*r as u8, *g as u8, *b as u8, *a)),
        _ => None,
    }
}

/// `color` with its alpha scaled by `amount`.
pub(in crate::big_picture::pages) fn fade(mut color: Rgba, amount: f32) -> Rgba {
    color.alpha *= amount;
    color
}

pub(in crate::big_picture::pages) use context_menu::launch_handler;

/// The cards' hover / focus fades, for the other Big Picture pages.
#[derive(Default)]
pub(in crate::big_picture::pages) struct CardFxHandle(cards::CardFx);

impl CardFxHandle {
    /// How lit (0..=1) `key` is, fading over `ms` with an ease-in-out.
    pub fn level(&mut self, key: &str, lit: bool, ms: f32, window: &mut Window) -> f32 {
        let now = Instant::now();
        self.0.update(key, lit, now);
        let (level, moving) =
            self.0
                .level(key, now, ms, crate::big_picture::motion::css_ease_in_out);
        if moving {
            window.request_animation_frame();
        }
        level
    }
}

/// A handler that runs `f` on the library page and redraws.
pub(super) fn page_handler(
    this: &WeakEntity<BigPicture>,
    f: impl Fn(&mut LibraryPage, &mut Window, &mut Context<BigPicture>) + 'static,
) -> Handler {
    let this = this.clone();
    let f = Rc::new(f);
    Handler::new(move |window, cx| {
        let f = f.clone();
        let _ = this.update(cx, |root, cx| {
            f(&mut root.pages.library, window, cx);
            cx.notify();
        });
    })
}

/// The grid's content swap: the old content fades out, then the new one
/// fades in.
enum Phase {
    Idle,
    Exit(Instant),
    Enter(Instant),
}

pub struct LibraryPage {
    this: WeakEntity<BigPicture>,
    tab: String,
    view_mode: ViewMode,
    sort_by: SortOption,
    filter_by: SecondaryFilter,
    search: InputState,
    /// The running games the grouping last saw.
    running_ids: Vec<String>,
    scroll: ScrollHandle,
    /// The library the data was derived from, and the derivation's key.
    source: Option<Rc<Vec<LibraryGame>>>,
    data: Rc<PageData>,
    data_key: String,
    collections: CollectionsState,
    collections_requested: bool,
    featured: usize,
    rotation: Option<Task<()>>,
    hero: hero::HeroState,
    /// What the content area shows (its rows) and under which key.
    shown: Rc<PageData>,
    shown_view: ViewMode,
    shown_key: Option<String>,
    phase: Phase,
    tabs: Option<(Rc<PageData>, String, Rc<Vec<filters::TabSpec>>)>,
    grid_items: Option<(Rc<PageData>, usize, bool, Rc<nav::Block>)>,
    card_fx: cards::CardFx,
    context_menu: Option<context_menu::ContextMenu>,
    /// The remove confirmation.
    pending: context_menu::PendingState,
    favorite_loading: Option<String>,
    /// The download modal.
    download_modal: DownloadGameModal,
    /// The game settings modal.
    settings_modal: crate::big_picture::modals::game_settings::GameSettingsModal,
    /// The page's window origin (last frame).
    origin: Rc<std::cell::Cell<gpui::Point<Pixels>>>,
}

impl LibraryPage {
    pub fn new(this: WeakEntity<BigPicture>, cx: &mut Context<BigPicture>) -> Self {
        let stored = |key: &str| crate::app::storage_get(key);
        LibraryPage {
            this,
            tab: stored(data::TAB_STORAGE_KEY).unwrap_or_else(|| "all".into()),
            view_mode: stored(data::VIEW_MODE_STORAGE_KEY)
                .and_then(|v| ViewMode::parse(&v))
                .unwrap_or_default(),
            sort_by: stored(data::SORT_BY_STORAGE_KEY)
                .and_then(|v| SortOption::parse(&v))
                .unwrap_or_default(),
            filter_by: stored(data::SECONDARY_FILTER_STORAGE_KEY)
                .and_then(|v| SecondaryFilter::parse(&v))
                .unwrap_or_default(),
            search: InputState::new(cx),
            running_ids: Vec::new(),
            scroll: ScrollHandle::new(),
            source: None,
            data: Rc::new(PageData::default()),
            data_key: String::new(),
            collections: CollectionsState::default(),
            collections_requested: false,
            featured: 0,
            rotation: None,
            hero: hero::HeroState::default(),
            shown: Rc::new(PageData::default()),
            shown_view: ViewMode::Grid,
            shown_key: None,
            phase: Phase::Idle,
            tabs: None,
            grid_items: None,
            card_fx: cards::CardFx::default(),
            context_menu: None,
            pending: context_menu::PendingState::default(),
            favorite_loading: None,
            download_modal: DownloadGameModal::new(download_modal_access, "library-download-modal"),
            settings_modal: crate::big_picture::modals::game_settings::GameSettingsModal::new(
                settings_modal_access,
                settings_download_access,
                settings_explorer_access,
                "sidebar-modal-library-game-settings",
            ),
            origin: Rc::new(std::cell::Cell::new(point(px(88.), px(0.)))),
        }
    }

    fn set_tab(&mut self, tab: &str) {
        self.tab = tab.to_string();
        crate::app::storage_set(data::TAB_STORAGE_KEY, tab);
    }

    fn set_view_mode(&mut self, mode: ViewMode) {
        self.view_mode = mode;
        crate::app::storage_set(data::VIEW_MODE_STORAGE_KEY, mode.as_str());
    }

    /// The sort select's choice (the select closes itself).
    fn choose_sort(&mut self, value: &str) {
        if let Some(sort) = SortOption::parse(value) {
            self.sort_by = sort;
            crate::app::storage_set(data::SORT_BY_STORAGE_KEY, value);
        }
    }

    /// The filter select's choice.
    fn choose_filter(&mut self, value: &str) {
        if let Some(filter) = SecondaryFilter::parse(value) {
            self.filter_by = filter;
            crate::app::storage_set(data::SECONDARY_FILTER_STORAGE_KEY, value);
        }
    }
    /// Opens a game's context menu: at the pointer, or the center of the
    /// card's menu button.
    fn open_context_menu(&mut self, game_id: &str, at: Option<(f32, f32)>, restore: &str) {
        let at = at
            .or_else(|| {
                nav::item_bounds(restore)
                    .map(|b| (f32::from(b.center().x), f32::from(b.center().y)))
            })
            .unwrap_or((0., 0.));
        crate::big_picture::components::context_menu::opened();
        self.context_menu = Some(context_menu::ContextMenu {
            game_id: game_id.to_string(),
            at,
            restore_focus_id: restore.to_string(),
        });
    }

    fn close_context_menu(&mut self, restore: bool, window: &mut Window) {
        if let Some(menu) = self.context_menu.take()
            && restore
        {
            nav::set_focus(&menu.restore_focus_id, window);
        }
    }

    /// Fetches the game collections (signed in only; a failure keeps the tab
    /// row to the built-in tabs).
    fn request_collections(&mut self) {
        if self.collections_requested {
            return;
        }
        self.collections_requested = true;
        let api = crate::app::api();
        crate::ui_thread::spawn(
            "bp-collections",
            // the main window's fetcher; the page's own state below
            move || crate::services::collections::fetch(&api),
            |result, cx| {
                if let Some(root) = crate::big_picture::root() {
                    root.update(cx, |root, cx| {
                        root.pages.library.collections.apply(result);
                        root.pages.library.data_key.clear();
                        cx.notify();
                    });
                }
            },
        );
    }

    /// The featured game moves on every minute.
    fn ensure_rotation(&mut self, cx: &mut Context<BigPicture>) {
        if self.rotation.is_some() {
            return;
        }
        self.rotation = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(FEATURED_GAME_INTERVAL).await;
                let alive = this.update(cx, |root, cx| {
                    let page = &mut root.pages.library;
                    let count = page.data.last_played.len();
                    page.featured = if count > 1 {
                        (page.featured + 1) % count
                    } else {
                        0
                    };
                    cx.notify();
                });
                if alive.is_err() {
                    break;
                }
            }
        }));
    }

    /// The tab shown: a collection that failed to load falls back to "all".
    fn active_tab(&self) -> String {
        let available = data::is_builtin_tab(&self.tab)
            || self
                .collections
                .collections
                .iter()
                .any(|c| c.get("id").and_then(|v| v.as_str()) == Some(self.tab.as_str()));
        if available || !self.collections.has_failed_to_load_collections {
            self.tab.clone()
        } else {
            "all".into()
        }
    }

    fn refresh_data(&mut self, cx: &Context<BigPicture>) {
        let library = crate::big_picture::library::games();
        let search = self.search.value(cx);
        let tab = self.active_tab();
        let key = format!(
            "{tab}:{}:{}:{search}",
            self.sort_by.as_str(),
            self.filter_by.as_str()
        );
        // a running game groups first (a change regroups)
        let running = super::game::running_games().running_game_ids();
        let same_library = self
            .source
            .as_ref()
            .is_some_and(|s| Rc::ptr_eq(s, &library))
            && running == self.running_ids;
        if same_library && key == self.data_key {
            return;
        }
        self.data = Rc::new(if same_library {
            data::regroup(
                self.data.grouped.clone(),
                &tab,
                &search,
                self.sort_by,
                self.filter_by,
            )
        } else {
            data::page_data(
                &library,
                &running,
                &tab,
                &search,
                self.sort_by,
                self.filter_by,
            )
        });
        self.source = Some(library);
        self.data_key = key;
        self.running_ids = running;
        if self.featured >= self.data.last_played.len() {
            self.featured = 0;
        }
    }

    /// Advances the content fade; returns (opacity, y).
    fn content_motion(&mut self, window: &mut Window) -> (f32, f32) {
        let now = Instant::now();
        let key = format!("{}:{}", self.data_key, self.view_mode.as_str());
        let current = self.data.clone();
        match &self.shown_key {
            None => {
                // the first render doesn't animate
                self.shown = current;
                self.shown_view = self.view_mode;
                self.shown_key = Some(key);
                self.phase = Phase::Idle;
            }
            Some(shown) if *shown == key => {
                // same key, maybe a new library: shown in place
                if !matches!(self.phase, Phase::Exit(_)) {
                    self.shown = current;
                }
            }
            Some(_) => match self.phase {
                Phase::Exit(at) => {
                    if now.duration_since(at).as_secs_f32() * 1000. >= CONTENT_FADE_MS {
                        self.shown = current;
                        self.shown_view = self.view_mode;
                        self.shown_key = Some(key);
                        self.phase = Phase::Enter(now);
                    }
                }
                _ => self.phase = Phase::Exit(now),
            },
        }
        let ease = crate::big_picture::motion::ease_out;
        let (opacity, y) = match self.phase {
            Phase::Idle => (1., 0.),
            // The leaving content holds, opaque and in place, until the
            // new one mounts (it has no exit while the key is unchanged);
            // the new content appears at opacity 0, y 10.
            Phase::Exit(_) => (1., 0.),
            Phase::Enter(at) => {
                let t = (now.duration_since(at).as_secs_f32() * 1000. / CONTENT_FADE_MS).min(1.);
                if t >= 1. {
                    self.phase = Phase::Idle;
                }
                let v = ease(t);
                (v, 10. * (1. - v))
            }
        };
        if !matches!(self.phase, Phase::Idle) {
            window.request_animation_frame();
        }
        (opacity, y)
    }

    fn tab_specs(&mut self) -> Rc<Vec<filters::TabSpec>> {
        let language = crate::app::i18n().language().to_string();
        if let Some((data, of, tabs)) = &self.tabs
            && Rc::ptr_eq(data, &self.data)
            && *of == language
        {
            return tabs.clone();
        }
        let tabs = Rc::new(self.make_tab_specs());
        self.tabs = Some((self.data.clone(), language, tabs.clone()));
        tabs
    }

    fn make_tab_specs(&self) -> Vec<filters::TabSpec> {
        let counts = self.data.counts;
        let tr = |key: &str, count: usize| {
            crate::app::tr_count(&format!("big_picture.{key}"), count as f64, &[])
        };
        let mut tabs = vec![
            ("all", tr("library_tab_all", counts.all)),
            ("moderns", tr("library_tab_moderns", counts.moderns)),
            ("classics", tr("library_tab_classics", counts.classics)),
            ("favorites", tr("library_tab_favorites", counts.favorites)),
            ("completed", tr("library_tab_completed", counts.completed)),
        ]
        .into_iter()
        .map(|(value, label)| filters::TabSpec {
            value: value.into(),
            focus_id: ids::tab_focus_id(value),
            label,
        })
        .collect::<Vec<_>>();
        let mut collections: Vec<(String, String)> = self
            .collections
            .collections
            .iter()
            .filter_map(|c| {
                Some((
                    c.get("id")?.as_str()?.to_string(),
                    c.get("name")?.as_str()?.to_string(),
                ))
            })
            .collect();
        collections.sort_by(|a, b| hydra_core::library::compare_titles(&a.1, &b.1));
        for (id, name) in collections {
            let count = data::count_games_in_collection(&self.data.grouped, &id);
            tabs.push(filters::TabSpec {
                focus_id: ids::tab_focus_id(&id),
                label: format!("{name} ({count})").into(),
                value: id,
            });
        }
        tabs
    }

    /// The page for `/library`.
    pub fn render(&mut self, window: &mut Window, cx: &mut Context<BigPicture>) -> AnyElement {
        art::begin_frame();
        self.request_collections();
        self.ensure_rotation(cx);
        self.refresh_data(cx);
        let tabs = self.tab_specs();
        let searching = !self.search.value(cx).is_empty();

        let empty = self.data.grouped.is_empty() && self.data.last_played.is_empty();
        let viewport = window.viewport_size();
        let page_w = f32::from(viewport.width) - 88.;
        let page_h = f32::from(viewport.height);
        let scroll_y = -f32::from(self.scroll.offset().y);
        let origin = self.origin.clone();
        let probe = canvas(
            move |bounds: Bounds<Pixels>, _, _| origin.set(bounds.origin),
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();

        // built inside the scroll box: the focus items know their scroll container
        let content = nav::elements::in_scroll(SCROLL_ID, || {
            if empty {
                Group::vertical(ids::PAGE_REGION_ID).scope(|| {
                    div()
                        .relative()
                        .flex()
                        .flex_col()
                        .child(nav::elements::region_probe(ids::PAGE_REGION_ID))
                        .child(
                            div()
                                .flex()
                                .flex_1()
                                .items_center()
                                .justify_center()
                                .min_h(px(page_h))
                                .text_color(theme::text_secondary())
                                .child(exact("No games in library")),
                        )
                        .into_any_element()
                })
            } else {
                let (opacity, y) = self.content_motion(window);
                let first_item =
                    self.shown
                        .filtered_rows()
                        .next()
                        .map(|row| match self.shown_view {
                            ViewMode::Grid => ids::grid_item_id(row.game.id()),
                            ViewMode::List => ids::list_item_id(row.game.id()),
                        });
                let this = self.this.clone();
                let featured = self
                    .data
                    .last_played_rows()
                    .nth(self.featured)
                    .map(|row| row.game.clone());
                let language = crate::app::i18n().language().to_string();
                let now_ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as f64)
                    .unwrap_or(0.);
                Group::vertical(ids::PAGE_REGION_ID).scope(|| {
                    let hero = {
                        let game = featured.clone();
                        let primary = match &game {
                            Some(game) => {
                                launch_or_download(game, Some(ids::HERO_LAUNCH_BUTTON_ID))
                            }
                            None => Handler::new(|_, _| {}),
                        };
                        hero::render(
                            &mut self.hero,
                            hero::HeroProps {
                                game: featured.as_ref(),
                                language: &language,
                                now_ms,
                                favorite_loading: featured.as_ref().is_some_and(|g| {
                                    self.favorite_loading.as_deref() == Some(g.id())
                                }),
                                on_primary: primary,
                                // Options: the featured game's settings
                                on_options: {
                                    let game = featured.clone();
                                    Handler::new(move |_, cx| {
                                        let Some(game) = game.clone() else { return };
                                        if let Some(root) = crate::big_picture::root() {
                                            root.update(cx, |root, cx| {
                                                let modal = &mut root.pages.library.settings_modal;
                                                modal.open(&game, cx);
                                                modal.set_unmount_on_close(true);
                                            });
                                        }
                                    })
                                },
                                // the featured game's favorite
                                on_favorite: match featured.as_ref() {
                                    Some(game) => favorite_handler(game),
                                    None => Handler::new(|_, _| {}),
                                },
                            },
                            window,
                        )
                    };
                    let filters = self.render_filters(&tabs, first_item, window, cx);
                    let body = if self.shown.filtered.is_empty() {
                        self.render_empty(searching, window)
                    } else {
                        self.render_grid(page_w, scroll_y, page_h, window)
                    };
                    let _ = this;
                    div()
                        .relative()
                        .flex()
                        .flex_col()
                        .gap(px(SECTION_GAP))
                        .pb(px(PAGE_PADDING_BOTTOM))
                        .child(nav::elements::region_probe(ids::PAGE_REGION_ID))
                        .child(hero)
                        .child(filters)
                        .child(
                            // the content transition is its own layer, with no
                            // opaque box under the cards' text: every card and
                            // row label is grayscale there (the lit card too)
                            div()
                                .grayscale_text()
                                .w_full()
                                .opacity(opacity)
                                .when(y != 0., |d| {
                                    d.transform(ElementTransform::translate(px(0.), px(y)))
                                })
                                .child(body),
                        )
                        .into_any_element()
                })
            }
        });

        let context_menu = self.render_context_menu(window);
        self.render_pending(window);
        let download_modal = self.download_modal.render(window, cx);
        // the game settings modal: the record of the game it was opened
        // for
        let settings_game = self.settings_modal.visible().then(|| {
            crate::big_picture::library::with_store(|s| {
                s.download_library()
                    .iter()
                    .find(|g| self.settings_modal.is_for(g))
                    .cloned()
            })
        });
        let settings_modal =
            self.settings_modal
                .render(settings_game.flatten().as_ref(), window, cx);
        // the scroll area, with the content built above
        let scroll = div()
            .id("scroll-area-page")
            .relative()
            .size_full()
            .child(nav::elements::scroll_probe(SCROLL_ID, &self.scroll))
            .child(
                div()
                    .id("scroll-area-box-page")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    // the page's background painted inside the scroller's
                    // layer (text on it is LCD)
                    .child(div().min_h_full().bg(theme::background()).child(content)),
            );
        art::end_frame(window);
        div()
            .relative()
            .size_full()
            .child(
                div()
                    .absolute()
                    .top(px(-theme::HEADER_HEIGHT))
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .bg(theme::background())
                    .child(probe)
                    .child(scroll),
            )
            .children(context_menu)
            .children(download_modal)
            .children(settings_modal)
            .into_any_element()
    }

    /// The empty state (a 28px bold open-folder icon) under the filters.
    fn render_empty(&self, searching: bool, window: &mut Window) -> AnyElement {
        crate::big_picture::components::empty_state::EmptyState::new(exact(if searching {
            "No results found"
        } else {
            "Empty collection"
        }))
        .icon("folder-open-bold")
        .description(exact(if searching {
            "Try adjusting your search terms or filters."
        } else {
            "Add games to this collection to see them here."
        }))
        .render(window)
    }
    /// The grid: rows of vertical cards, only the visible ones built.
    fn render_grid(
        &mut self,
        page_w: f32,
        scroll_y: f32,
        viewport_h: f32,
        window: &mut Window,
    ) -> AnyElement {
        let viewport_w = page_w + 88.;
        let list = self.shown_view == ViewMode::List;
        // the list: 24px, 2 columns 16px apart; 3 columns from 1281px, 4 from
        // 2240px, 64px and 32px apart
        let padding = if list && viewport_w < 1281. {
            24.
        } else {
            GRID_PADDING
        };
        let grid_w = page_w - 2. * padding;
        let row_gap = if list { 32. } else { ROW_GAP };
        let (region, item_id): (&str, fn(&str) -> String) = if list {
            (ids::FOCUS_LIST_REGION_ID, ids::list_item_id)
        } else {
            (ids::FOCUS_GRID_REGION_ID, ids::grid_item_id)
        };
        // the grid's layout
        let (columns, gap) = if list {
            if viewport_w >= 2240. {
                (4usize, 32.)
            } else if viewport_w >= 1281. {
                (3, 32.)
            } else {
                (2, 16.)
            }
        } else if viewport_w >= 2560. {
            (6usize, 32.)
        } else if viewport_w >= 1920. {
            (5, 32.)
        } else if viewport_w >= 1280. {
            (4, 32.)
        } else {
            let gap = if viewport_w <= 720. { 16. } else { 24. };
            (
                ((grid_w + 24.) / (260. + 24.)).floor().max(1.) as usize,
                gap,
            )
        };
        let card_w = (grid_w - gap * (columns - 1) as f32) / columns as f32;
        let geom = if list {
            cards::CardGeom::horizontal(card_w)
        } else {
            cards::CardGeom::new(card_w)
        };
        let count = self.shown.filtered.len();
        let rows = count.div_ceil(columns);
        let pitch = geom.height + row_gap;
        let grid_h = rows as f32 * pitch - row_gap;
        // the grid's top in the page (hero, gap, filters, gap)
        // (the toolbar's second row up to 1440px wide: 16px gap + 44px)
        let filters_h = if viewport_w <= 1440. {
            FILTERS_HEIGHT + 60.
        } else {
            FILTERS_HEIGHT
        };
        let grid_top = hero::HERO_HEIGHT + SECTION_GAP + filters_h + SECTION_GAP;
        let row_at = |y: f32| ((y - grid_top) / pitch).floor().max(0.) as usize;
        let first_visible = row_at(scroll_y - CARD_OUTSET);
        let last_visible = row_at(scroll_y + viewport_h + CARD_OUTSET).min(rows.saturating_sub(1));
        let from = first_visible.saturating_sub(ROWS_AHEAD);
        let to = (last_visible + ROWS_AHEAD).min(rows.saturating_sub(1));
        let origin = self.origin.get();
        let shown = self.shown.clone();

        let overrides_for = |index: usize| -> FocusOverrides {
            // row navigation over the grid's measured rows
            let (row, col) = (index / columns, index % columns);
            let id_at = |i: usize| item_id(shown.filtered_row(i).game.id());
            let mut o = FocusOverrides::new();
            if col > 0 {
                o = o.with(
                    FocusDirection::Left,
                    FocusOverrideTarget::item(id_at(index - 1)),
                );
            }
            o = o.with(
                FocusDirection::Right,
                if col + 1 < columns && index + 1 < count {
                    FocusOverrideTarget::item(id_at(index + 1))
                } else {
                    FocusOverrideTarget::Block
                },
            );
            o = o.with(
                FocusDirection::Up,
                if row > 0 {
                    FocusOverrideTarget::item(id_at(index - columns))
                } else {
                    FocusOverrideTarget::Region {
                        region_id: ids::FILTERS_TOOLBAR_REGION_ID.into(),
                        entry_direction: Some(FocusDirection::Down),
                        initial_focus_id: None,
                        prefer_remembered_focus: None,
                    }
                },
            );
            o.with(
                FocusDirection::Down,
                if row + 1 < rows {
                    let below = ((row + 1) * columns + col).min(count - 1);
                    FocusOverrideTarget::item(id_at(below))
                } else {
                    FocusOverrideTarget::Block
                },
            )
        };

        Group::grid(region).scope(|| {
            let items = match &self.grid_items {
                Some((of, at, as_list, items))
                    if Rc::ptr_eq(of, &shown) && *at == columns && *as_list == list =>
                {
                    items.clone()
                }
                _ => {
                    let items = nav::elements::block(region, || {
                        for (index, row) in shown.filtered_rows().enumerate() {
                            FocusItem::new(item_id(row.game.id()))
                                .navigation_overrides(overrides_for(index))
                                .mount();
                        }
                    });
                    self.grid_items = Some((shown.clone(), columns, list, items.clone()));
                    items
                }
            };
            let place = move |index: usize| {
                let (r, c) = (index / columns, index % columns);
                (padding + c as f32 * (card_w + gap), r as f32 * pitch)
            };
            nav::elements::declare_block(
                &items,
                Rc::new(move |index| {
                    let (x, y) = place(index);
                    Some(Bounds::new(
                        point(origin.x + px(x), origin.y + px(grid_top + y - scroll_y)),
                        size(px(card_w), px(geom.height)),
                    ))
                }),
            );
            let focus = nav::current_focus_id().and_then(|id| items.position(&id));
            let menu = self.context_menu.as_ref().map(|menu| menu.game_id.clone());
            let now = Instant::now();
            let scale = window.scale_factor();
            let mut built: Vec<AnyElement> = Vec::new();
            for index in from * columns..((to + 1) * columns).min(count) {
                let (x, y) = place(index);
                // the grid's origin is on a whole pixel, the cards'
                // aren't (fractional columns and rows). The scroll
                // offset is left out: it would make a new picture on
                // every frame of a scroll.
                let geom = cards::CardGeom {
                    origin: Some((x, y)),
                    img_dest: true,
                    ..geom
                };
                let row = shown.filtered_row(index);
                let visible = (first_visible..=last_visible).contains(&(index / columns));
                let near_focus = focus.is_some_and(|focus| {
                    index == focus
                        || index.abs_diff(focus) == columns
                        || (index.abs_diff(focus) == 1 && index / columns == focus / columns)
                });
                if !visible && !near_focus && menu.as_deref() != Some(row.game.id()) {
                    self.card_fx.update(&item_id(row.game.id()), false, now);
                    art::in_list(true, || cards::load_ahead(row, geom, scale));
                    continue;
                }
                let card = art::in_list(!visible, || {
                    self.vertical_card(row, geom, overrides_for(index), window)
                });
                built.push(
                    div()
                        .absolute()
                        .left(px(x))
                        .top(px(y))
                        .child(card)
                        .into_any_element(),
                );
            }
            div()
                .relative()
                .w_full()
                .h(px(grid_h))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left(px(padding))
                        .w(px(grid_w))
                        .h(px(grid_h))
                        .child(nav::elements::region_probe(region)),
                )
                .children(built)
                .into_any_element()
        })
    }
}

/// The library page's download modal, from the root.
fn download_modal_access(root: &mut BigPicture) -> &mut DownloadGameModal {
    &mut root.pages.library.download_modal
}

fn settings_modal_access(
    root: &mut BigPicture,
) -> &mut crate::big_picture::modals::game_settings::GameSettingsModal {
    &mut root.pages.library.settings_modal
}

fn settings_download_access(root: &mut BigPicture) -> &mut DownloadGameModal {
    &mut root.pages.library.settings_modal.download_modal
}

fn settings_explorer_access(
    root: &mut BigPicture,
) -> &mut crate::big_picture::modals::file_explorer::FileExplorerModal {
    &mut root.pages.library.settings_modal.explorer
}

/// Toggles the favorite on every member of the game through the main
/// app's `set_favorite` (the API's favorite / unfavorite PUT and the
/// record), reloads the library, then shows the favorite toast or "Failed
/// to update favorites". A write: never pressed in a test (test mode
/// refuses the PUT in the API client).
pub(in crate::big_picture::pages) fn favorite_handler(game: &LibraryGame) -> Handler {
    let game = game.clone();
    Handler::new(move |_, _| {
        let members: Vec<(String, String)> = crate::big_picture::library::with_store(|s| {
            hydra_bp_data::library::find_library_game_presentation(
                s.download_library(),
                game.shop(),
                game.object_id(),
                &[],
            )
            .map(|p| {
                p.members
                    .iter()
                    .map(|m| (m.shop().to_string(), m.object_id().to_string()))
                    .collect()
            })
        })
        .unwrap_or_else(|| vec![(game.shop().to_string(), game.object_id().to_string())]);
        let was_favorite = game.flag("favorite");
        let obj = game.0.to_object();
        let (db, api) = (crate::app::db(), crate::app::api());
        crate::ui_thread::spawn(
            "bp-library-favorite",
            move || {
                members.iter().all(|(shop, object_id)| {
                    hydra_core::library_actions::set_favorite(
                        &db,
                        &api,
                        shop,
                        object_id,
                        !was_favorite,
                    )
                    .map_err(|error| log::error!("Failed to update favorites: {error}"))
                    .is_ok()
                })
            },
            move |ok, cx| {
                use hydra_bp_data::helpers::library_toast::{ToastMutation, favorite_toast};
                crate::big_picture::library::reload(cx);
                crate::shell::reload_library(cx);
                if ok {
                    let mutation = if was_favorite {
                        ToastMutation::Removed
                    } else {
                        ToastMutation::Added
                    };
                    let toast = favorite_toast(&obj, mutation, None);
                    crate::big_picture::components::toast::show_success(
                        toast.title,
                        hydra_bp_data::toast::ToastOptions {
                            message: Some(toast.message),
                            image_url: toast.image_url,
                            ..Default::default()
                        },
                        cx,
                    );
                } else {
                    let title = obj
                        .get("title")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or_default()
                        .to_string();
                    crate::big_picture::components::toast::show_error(
                        "Failed to update favorites",
                        hydra_bp_data::toast::ToastOptions {
                            message: Some(format!("{title} couldn't be updated right now.")),
                            ..Default::default()
                        },
                        cx,
                    );
                }
            },
        );
    })
}

/// Plays an installed game, else opens the download modal (it unmounts at
/// once on close and gives the focus back to `restore_focus`).
pub(in crate::big_picture::pages) fn launch_or_download(
    game: &LibraryGame,
    restore_focus: Option<&str>,
) -> Handler {
    if hydra_bp_data::library_page::is_playable(game) {
        return launch_handler(game);
    }
    let restore = restore_focus.map(str::to_string);
    let props = DownloadGame {
        object_id: game.object_id().to_string(),
        shop: game.shop().to_string(),
        title: game.title().to_string(),
        library_hero_image_url: game
            .str("libraryHeroImageUrl")
            .filter(|s| !s.is_empty())
            .map(str::to_string),
    };
    Handler::new(move |_, cx| {
        let (props, restore) = (props.clone(), restore.clone());
        if let Some(root) = crate::big_picture::root() {
            root.update(cx, |root, cx| {
                let modal = &mut root.pages.library.download_modal;
                modal.open(props, cx);
                modal.on_close(true, restore);
            });
        }
    })
}
