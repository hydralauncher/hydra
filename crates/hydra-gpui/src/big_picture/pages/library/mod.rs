//! The library page: the hero (a collection has its art and name instead),
//! the filters and the games in a grid or a list (grid.rs). The collections
//! are screens over it (collections/).

pub(in crate::big_picture) mod art;
pub(in crate::big_picture::pages) mod cards;
mod collections;
mod context_menu;
pub(in crate::big_picture) mod filters;
mod grid;
pub(in crate::big_picture) mod hero;
mod stage;

use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Bounds, Context, ElementTransform, InteractiveElement, IntoElement, ParentElement,
    Pixels, Rgba, ScrollHandle, Styled, Task, WeakEntity, Window, canvas, div, point, prelude::*,
    px,
};
use hydra_bp_data::collections::CollectionsState;
use hydra_bp_data::library_page::{
    self as data, CONCEALED_TAB, PageData, SecondaryFilter, SortOption, ViewMode,
};
use hydra_bp_nav::screen_actions::{ScreenActionDefinition, ScreenActions};
use hydra_core::library::{LibraryGame, Presentation};

use super::super::app::BigPicture;
use crate::big_picture::components::empty_state::EmptyState;
use crate::big_picture::components::input::InputState;
use crate::big_picture::modals::download_game::DownloadGameModal;

use crate::big_picture::components::exact;
use crate::big_picture::components::tv_dialog::Sizes;
use crate::big_picture::motion::{Tween, ease_in_out};
use crate::big_picture::nav::{self, Handler, elements::Group};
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
    pub const FILTERS_CONSOLE_SELECT_ID: &str = "library-filters-console-select";
    pub const FILTERS_COLLECTIONS_BUTTON_ID: &str = "library-filters-collections-button";
    pub const FILTERS_LIST_VIEW_BUTTON_ID: &str = "library-filters-list-view-button";
    pub const FILTERS_GRID_VIEW_BUTTON_ID: &str = "library-filters-grid-view-button";
    pub const FOCUS_GRID_REGION_ID: &str = "library-focus-grid";
    pub const FOCUS_LIST_REGION_ID: &str = "library-focus-list";
    pub const FILTERS_PREFIX: &str = "library-filters-";
    pub const HERO_PREFIX: &str = "library-hero-";
    pub const GRID_ITEM_PREFIX: &str = "library-focus-grid-item-";
    pub const LIST_ITEM_PREFIX: &str = "library-focus-list-item-";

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
        format!("{GRID_ITEM_PREFIX}{game_id}")
    }

    pub fn list_item_id(game_id: &str) -> String {
        format!("{LIST_ITEM_PREFIX}{game_id}")
    }
}
use ids_local as ids;

/// The page's scroll container (the test script's `scroll page`).
const SCROLL_ID: &str = "page";
const FEATURED_GAME_INTERVAL: Duration = Duration::from_secs(60);
/// The page's left edge in the window: the collapsed sidebar and its gap.
const PAGE_LEFT: f32 = 88.;
const PAGE_PADDING_BOTTOM: f32 = 32.;
/// A collection's header, on a TV and on a handheld.
const COLLECTION_HEAD: (f32, f32) = (370., 236.);
const HEAD_WITHOUT_HERO: f32 = theme::HEADER_HEIGHT;
/// (name, count, the space under them)
const HEAD_TEXT: ((f32, f32), f32) = ((84., 26.), 22.);
/// Low enough to stay clear of the header when the first row is in view.
const HEAD_TEXT_HANDHELD: ((f32, f32), f32) = ((40., 19.), 4.);
/// The count's line height, for each pixel of its text.
const COUNT_LINE: f32 = 1.35;
/// The header's words slide this far with the tabs.
const HEAD_TRAVEL: f32 = 90.;
const HEAD_OUT_MS: f32 = 90.;
const HEAD_IN_DELAY_MS: f32 = 70.;
/// The empty state's fade.
const EMPTY_FADE_MS: f32 = 280.;
/// An empty collection's title and text.
const EMPTY_TEXT: (f32, f32) = (40., 22.);
const EMPTY_TEXT_HANDHELD: (f32, f32) = (28., 16.);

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

/// How high the page's head is on `tab`; without a game to feature
/// (`hero`), a built-in tab only keeps clear of the header.
fn head_height(tab: &str, tv: bool, hero: bool) -> f32 {
    match (collections::is_collection_tab(tab), tv) {
        (false, _) if hero => hero::HERO_HEIGHT,
        (false, _) => HEAD_WITHOUT_HERO,
        (true, true) => COLLECTION_HEAD.0,
        (true, false) => COLLECTION_HEAD.1,
    }
}

/// A collection's name and count over its art.
#[derive(Clone)]
struct HeadText {
    tab: String,
    name: gpui::SharedString,
    count: gpui::SharedString,
}

impl PartialEq for HeadText {
    fn eq(&self, other: &Self) -> bool {
        self.tab == other.tab
    }
}

struct TabsOf {
    data: Rc<PageData>,
    language: String,
    collections: Vec<(String, String)>,
    is_concealed: bool,
}

impl PartialEq for TabsOf {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.data, &other.data)
            && self.language == other.language
            && self.collections == other.collections
            && self.is_concealed == other.is_concealed
    }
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
    /// The choices on their way to the account the data has.
    choices: u64,
    collections: CollectionsState,
    /// The page was drawn since it was entered.
    entered: bool,
    /// The last frame's sign-in state.
    signed_in: bool,
    /// The user asked for the collections again.
    retrying: bool,
    /// The collections' screens.
    shelf: collections::Collections,
    /// The chosen console (empty: all).
    console: String,
    featured: usize,
    rotation: Option<Task<()>>,
    hero: hero::HeroState,
    /// The rows on the page, and what they were taken from.
    shown: Rc<Vec<Rc<Presentation>>>,
    shown_of: Option<Rc<PageData>>,
    shown_key: Option<(String, ViewMode)>,
    shown_tab: String,
    /// How the cards get to their places, once they are laid out.
    grid_motion: Option<grid::GridMotion>,
    flights: HashMap<String, stage::Flight>,
    /// The cards as drawn last, and the ones on their way out.
    drawn: Vec<grid::DrawnCard>,
    leaving: stage::Stage<grid::Leaver>,
    leave_count: usize,
    /// The words under the cards fade in from here.
    labels_from: Option<Instant>,
    /// The focused game and its place, for when it leaves the list.
    grid_focus: Option<(String, usize)>,
    /// The focus the page last scrolled for.
    focus_seen: Option<String>,
    /// The tab changed to the right (1) or to the left (-1) this frame.
    slide: Option<f32>,
    /// The tab changed: how much higher the new one's head is.
    head_grows: Option<f32>,
    /// How far (0..=1) a collection's light replaced the page's background.
    glow: Tween,
    head: stage::Swap<HeadText>,
    head_side: f32,
    /// The controls move to their new place under another head.
    chrome_shift: Tween,
    empty_since: Option<Instant>,
    tabs: Option<(TabsOf, Rc<Vec<filters::TabSpec>>)>,
    grid_items: Option<(grid::ItemsOf, Rc<nav::Block>)>,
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
        hydra_core::collections_dev::seed(&crate::app::db());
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
            choices: 0,
            collections: CollectionsState::default(),
            entered: false,
            signed_in: false,
            retrying: false,
            shelf: collections::Collections::new(cx),
            console: stored(data::CONSOLE_STORAGE_KEY).unwrap_or_default(),
            featured: 0,
            rotation: None,
            hero: hero::HeroState::default(),
            shown: Rc::new(Vec::new()),
            shown_of: None,
            shown_key: None,
            shown_tab: String::new(),
            grid_motion: None,
            flights: HashMap::new(),
            drawn: Vec::new(),
            leaving: stage::Stage::default(),
            leave_count: 0,
            labels_from: None,
            grid_focus: None,
            focus_seen: None,
            slide: None,
            head_grows: None,
            glow: level_tween(),
            head: stage::Swap::default(),
            head_side: 0.,
            chrome_shift: level_tween(),
            empty_since: None,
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
        self.shelf.forget_opened(tab);
        // the concealed games never open by themselves
        if tab != CONCEALED_TAB {
            crate::app::storage_set(data::TAB_STORAGE_KEY, tab);
        }
    }

    /// LB / RB, or a click on a tab: its games slide in from its side.
    fn step_tab(&mut self, tab: &str, window: &mut Window) {
        let tabs = self.tab_specs();
        let at = |tab: &str| tabs.iter().position(|spec| spec.value == tab);
        let from = self.active_tab();
        if from == tab {
            return;
        }
        let side = if at(tab) > at(&from) { 1. } else { -1. };
        self.set_tab(tab);
        self.slide = Some(side);
        self.head_side = side;
        self.grid_motion = Some(grid::GridMotion::Slide(side));
        let tv = Sizes::is_tv(window);
        // several steps can come between two frames
        let grows = self.head_height(tab, tv) - self.head_height(&from, tv);
        self.head_grows = Some(self.head_grows.unwrap_or(0.) + grows);
        let focused = nav::current_focus_id().unwrap_or_default();
        if collections::is_collection_tab(tab) && focused.starts_with(ids::HERO_PREFIX) {
            nav::request_focus_when_available(ids::FILTERS_SEARCH_INPUT_ID, window);
        }
        if tab == "moderns" && focused == ids::FILTERS_CONSOLE_SELECT_ID {
            nav::request_focus_when_available(ids::FILTERS_FILTER_SELECT_ID, window);
        }
    }

    /// Where the page rests on the tab it stepped to, once its games are
    /// known: on the focused one, or with the controls where they were.
    fn settle_step(&mut self, now: Instant, window: &mut Window) {
        let Some(grows) = self.head_grows.take() else {
            return;
        };
        let from = self.scroll_y();
        let scroll = match &self.grid_focus {
            Some((_, index)) => self.resting_scroll(*index, window),
            None => (from + grows).max(0.),
        };
        // a scroll that still runs belongs to the tab before
        nav::scroll::cancel(SCROLL_ID);
        // the controls go on from where they are in the window
        self.chrome_shift.animate(scroll - from - grows, 0., now);
        self.scroll.set_offset(point(px(0.), px(-scroll)));
    }

    /// How many games the collection has.
    fn games_in(&self, tab: &str) -> usize {
        if tab == CONCEALED_TAB {
            self.data.concealed.len()
        } else {
            self.data.games_in_collection(tab)
        }
    }

    fn head_height(&self, tab: &str, tv: bool) -> f32 {
        head_height(tab, tv, !self.data.grouped.is_empty())
    }

    fn scroll_y(&self) -> f32 {
        -f32::from(self.scroll.offset().y)
    }

    fn choose_console(&mut self, console: &str) {
        self.console = console.to_string();
        crate::app::storage_set(data::CONSOLE_STORAGE_KEY, console);
    }

    /// The page is left: it comes back without a screen, without the
    /// concealed games and without a motion.
    pub(in crate::big_picture) fn leave(&mut self) {
        if !self.entered {
            return;
        }
        self.entered = false;
        self.shelf.leave();
        if self.tab == CONCEALED_TAB {
            self.tab = "all".into();
        }
        self.drawn.clear();
        self.flights.clear();
        self.leaving.clear();
        self.grid_motion = None;
        self.shown_key = None;
        self.labels_from = None;
        self.grid_focus = None;
        self.slide = None;
        self.head = stage::Swap::default();
        self.chrome_shift.jump(0.);
    }

    /// The backdrop of the collections, drawn under the whole shell.
    pub(in crate::big_picture) fn take_backdrop(&mut self) -> Option<AnyElement> {
        self.shelf.take_backdrop()
    }

    /// How far (0..=1) the sidebar and the header are out of the way.
    pub(in crate::big_picture) fn chrome_level(&self) -> f32 {
        self.shelf.chrome_level(Instant::now())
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

    /// Loads the collections when the page is entered and after a sign-in; a
    /// sign-out lets go of them.
    fn follow_account(&mut self, cx: &mut Context<BigPicture>) {
        let signed_in = crate::app::api().is_logged_in();
        if !signed_in && self.signed_in {
            self.collections = CollectionsState::default();
            self.data_key.clear();
        }
        if signed_in && (!self.entered || !self.signed_in) {
            // it answers through the root, which this frame holds
            cx.defer(crate::services::collections::load);
        }
        self.entered = true;
        self.signed_in = signed_in;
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

    /// The tab shown: All in place of a collection that can't show.
    fn active_tab(&self) -> String {
        let known = !collections::is_collection_tab(&self.tab)
            || self.tab == CONCEALED_TAB
            || self.collection_name(&self.tab).is_some();
        let may_come = self.signed_in
            && !self.collections.has_loaded_collections
            && !self.collections.has_failed_to_load_collections;
        if known || may_come {
            self.tab.clone()
        } else {
            "all".into()
        }
    }

    fn refresh_data(&mut self, cx: &gpui::App) {
        // a remembered collection that is gone: the page opens on All from
        // now on
        if self.collections.has_loaded_collections
            && collections::is_collection_tab(&self.tab)
            && self.collection_name(&self.tab).is_none()
        {
            self.set_tab("all");
        }
        let library = crate::big_picture::library::games();
        let search = self.search.value(cx);
        let tab = self.active_tab();
        let key = format!(
            "{tab}:{}:{}:{}:{search}",
            self.sort_by.as_str(),
            self.filter_by.as_str(),
            self.console,
        );
        // a running game groups first (a change regroups)
        let running = super::game::running_games().running_game_ids();
        let choices = collections::saves::revision();
        let same_library = self
            .source
            .as_ref()
            .is_some_and(|s| Rc::ptr_eq(s, &library))
            && running == self.running_ids
            && choices == self.choices;
        if same_library && key == self.data_key {
            return;
        }
        let view = data::View {
            tab: &tab,
            search: &search,
            sort_by: self.sort_by,
            filter: self.filter_by,
            console: &self.console,
        };
        self.data = Rc::new(if same_library {
            self.data.viewed(view)
        } else {
            let concealed: Vec<LibraryGame> = crate::big_picture::library::with_store(|store| {
                let games = store.download_library().iter();
                games
                    .filter(|game| game.flag("isConcealed"))
                    .cloned()
                    .collect()
            });
            let (shown, concealed) = collections::saves::with_choices(&library, concealed);
            data::page_data(&shown, &concealed, &running, view)
        });
        self.source = Some(library);
        self.data_key = key;
        self.choices = choices;
        self.running_ids = running;
        if self.featured >= self.data.last_played.len() {
            self.featured = 0;
        }
    }

    fn tab_specs(&mut self) -> Rc<Vec<filters::TabSpec>> {
        let of = TabsOf {
            data: self.data.clone(),
            language: crate::app::i18n().language().to_string(),
            collections: self.collections.sorted(),
            is_concealed: self.tab == CONCEALED_TAB,
        };
        if let Some((made_of, tabs)) = &self.tabs
            && *made_of == of
        {
            return tabs.clone();
        }
        let tabs = Rc::new(self.make_tab_specs(&of));
        self.tabs = Some((of, tabs.clone()));
        tabs
    }

    fn make_tab_specs(&self, of: &TabsOf) -> Vec<filters::TabSpec> {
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
        for (id, name) in of.collections.clone() {
            let count = self.data.games_in_collection(&id);
            tabs.push(filters::TabSpec {
                focus_id: ids::tab_focus_id(&id),
                label: format!("{name} ({count})").into(),
                value: id,
            });
        }
        if of.is_concealed {
            let count = self.data.concealed.len();
            tabs.push(filters::TabSpec {
                focus_id: ids::tab_focus_id(CONCEALED_TAB),
                label: format!("{} ({count})", exact("Concealed games")).into(),
                value: CONCEALED_TAB.into(),
            });
        }
        tabs
    }

    /// The page for `/library`.
    pub fn render(&mut self, window: &mut Window, cx: &mut Context<BigPicture>) -> AnyElement {
        let now = Instant::now();
        art::begin_frame();
        self.follow_account(cx);
        self.ensure_rotation(cx);
        self.refresh_data(cx);
        self.shelf.follow_wanted_focus(window);
        self.follow_grid_focus(window);
        self.refresh_shown(window);
        self.settle_step(now, window);
        let tab = self.active_tab();
        self.glow = retimed(&self.glow, now);
        if self.shelf.covers_page(now) {
            self.glow.jump(self.glow_target(&tab));
        } else {
            self.glow.set(self.glow_target(&tab), now);
        }
        if self.glow.running(now) || self.chrome_shift.running(now) {
            window.request_animation_frame();
        }
        self.place_shelf(now, window);
        self.offer_way_back();

        let tv = Sizes::is_tv(window);
        let origin = self.origin.clone();
        let probe = canvas(
            move |bounds: Bounds<Pixels>, _, _| origin.set(bounds.origin),
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        // the page's own background goes while the collections' shows
        let solid = (1. - self.glow.value(now)) * self.shelf.page_level(now);
        // built inside the scroll box: the focus items know their scroll container
        let content = nav::elements::in_scroll(SCROLL_ID, || {
            if self.shelf.covers_page(now) {
                self.drawn.clear();
                self.grid_motion = None;
                // as high as the page: it keeps its scroll
                let games = self.games_height(window);
                let height = self.head_height(&tab, tv) + filters::height(&tab, tv) + games;
                div().h(px(height + PAGE_PADDING_BOTTOM)).into_any_element()
            } else if self.data.grouped.is_empty() && self.data.concealed.is_empty() {
                render_no_games(window)
            } else {
                self.render_content(&tab, now, window, cx)
            }
        });
        self.slide = None;

        self.draw_shelf(now, window);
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
                    .child(
                        div()
                            .min_h_full()
                            .when(solid == 1., |d| d.bg(theme::background()))
                            .when(solid < 1., |d| d.grayscale_text())
                            .child(content),
                    ),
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
                    .bg(fade(theme::background(), solid))
                    .child(probe)
                    .child(scroll),
            )
            .children(context_menu)
            .children(download_modal)
            .children(settings_modal)
            .into_any_element()
    }

    fn games_height(&self, window: &Window) -> f32 {
        let viewport_w = f32::from(window.viewport_size().width);
        grid::Layout::new(self.view_mode, viewport_w).height(self.shown.len())
    }

    fn glow_target(&self, tab: &str) -> f32 {
        if collections::is_collection_tab(tab) {
            1.
        } else {
            0.
        }
    }

    /// B goes from an opened collection back to its card.
    fn offer_way_back(&self) {
        if self.shelf.is_open()
            || !self.goes_back_to_card()
            || !nav::focus_within_region(ids::PAGE_REGION_ID)
            || crate::big_picture::components::dropdown_select::any_open()
        {
            return;
        }
        let mut actions = ScreenActions::default();
        actions.press.b = Some(ScreenActionDefinition::Handler(page_handler(
            &self.this,
            |page, window, cx| page.open_browser(window, cx),
        )));
        nav::screen_actions("library-back-to-collections", actions);
    }

    /// The head, the controls and the games.
    fn render_content(
        &mut self,
        tab: &str,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<BigPicture>,
    ) -> AnyElement {
        let tv = Sizes::is_tv(window);
        let tabs = self.tab_specs();
        let level = self.shelf.page_level(now);
        let first_item = self.shown.first().map(|row| self.item_id(row.game.id()));
        let head_h = self.head_height(tab, tv);
        let grid_top = head_h + filters::height(tab, tv);
        Group::vertical(ids::PAGE_REGION_ID).scope(|| {
            let head = self.render_head(tab, head_h, now, window);
            let filters = self.render_filters(tab, &tabs, first_item, window, cx);
            let shift = self.chrome_shift.value(now);
            let body = if self.shelf.is_full() {
                // the cards are on their way to the browser
                self.grid_motion = None;
                self.drawn.clear();
                div().h(px(self.games_height(window))).into_any_element()
            } else if self.shown.is_empty() {
                let grid = self.render_grid(grid_top, now, window);
                let since = *self.empty_since.get_or_insert(now);
                let t = now.duration_since(since).as_secs_f32() * 1000. / EMPTY_FADE_MS;
                if t < 1. {
                    window.request_animation_frame();
                }
                div()
                    .opacity(t.min(1.))
                    .child(grid)
                    .child(self.render_empty(tab, now, window, cx))
                    .into_any_element()
            } else {
                self.empty_since = None;
                self.render_grid(grid_top, now, window)
            };
            let leaving = self.render_leaving(now, window);
            div()
                .relative()
                .flex()
                .flex_col()
                .pb(px(PAGE_PADDING_BOTTOM))
                .child(nav::elements::region_probe(ids::PAGE_REGION_ID))
                .child(head)
                .child(
                    div()
                        .flex_none()
                        .opacity(level)
                        .when(shift != 0., |d| {
                            d.transform(ElementTransform::translate(px(0.), px(shift)))
                        })
                        .child(filters),
                )
                // the cards' labels are grayscale (the lit card too)
                .child(div().grayscale_text().w_full().child(body))
                .children(leaving)
                .into_any_element()
        })
    }

    /// The hero on the built-in tabs, the name over its art on a collection.
    fn render_head(
        &mut self,
        tab: &str,
        height: f32,
        now: Instant,
        window: &mut Window,
    ) -> AnyElement {
        let level = self.shelf.page_level(now);
        let hero_level = (1. - self.glow.value(now)) * level;
        let collection = collections::is_collection_tab(tab);
        let featured = self
            .data
            .last_played_rows()
            .nth(self.featured)
            .map(|row| row.game.clone());
        let hero = if self.data.grouped.is_empty() {
            None
        } else if !collection {
            Some(self.render_hero(featured.as_ref(), window))
        } else if hero_level > 0. {
            // it fades out behind the collection's
            Some(hero::render_art(&mut self.hero, featured.as_ref(), window).into_any_element())
        } else {
            None
        };
        let text = collection.then(|| HeadText {
            tab: tab.to_string(),
            name: self.collection_name(tab).unwrap_or_default().into(),
            count: collections::games_text(self.games_in(tab)),
        });
        self.head.set(text, now);
        let elapsed = self.head.elapsed(now).unwrap_or(f32::MAX);
        let part = |from: f32, ms: f32| ((elapsed - from) / ms).clamp(0., 1.);
        if elapsed < stage::SLIDE.ms {
            window.request_animation_frame();
        }
        let travel = if crate::theme::reduced_motion() {
            0.
        } else {
            self.head_side * HEAD_TRAVEL
        };
        let moved = stage::quint(part(0., stage::SLIDE.ms));
        let tv = Sizes::is_tv(window);
        let words = |text: &HeadText, x: f32, opacity: f32| {
            let ((name, count), bottom) = if tv { HEAD_TEXT } else { HEAD_TEXT_HANDHELD };
            div()
                .absolute()
                .left(px(theme::spacing(16.)))
                .right(px(theme::spacing(16.)))
                .bottom(px(height - head_height(&text.tab, tv, false) + bottom))
                .grayscale_text()
                .opacity(opacity * level)
                .transform(ElementTransform::translate(px(x), px(0.)))
                .child(collections::title_text(text.name.clone(), name))
                .child(
                    div()
                        .text_size(px(count))
                        .line_height(px((count * COUNT_LINE).round()))
                        .text_color(collections::light_text())
                        .child(text.count.clone()),
                )
        };
        let old = (elapsed < HEAD_OUT_MS)
            .then_some(self.head.previous.as_ref())
            .flatten()
            .map(|text| words(text, -travel * moved, 1. - part(0., HEAD_OUT_MS)));
        let new = self.head.current.as_ref().map(|text| {
            let shown = ease_in_out(part(HEAD_IN_DELAY_MS, stage::SLIDE.fade_ms));
            words(text, travel * (1. - moved), shown)
        });
        div()
            .relative()
            .flex_none()
            .w_full()
            .h(px(height))
            .children(hero.map(|hero| {
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .when(hero_level < 1., |d| d.opacity_group().opacity(hero_level))
                    .child(hero)
            }))
            .children(old)
            .children(new)
            .into_any_element()
    }

    fn render_hero(&mut self, game: Option<&LibraryGame>, window: &mut Window) -> AnyElement {
        let language = crate::app::i18n().language().to_string();
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as f64)
            .unwrap_or(0.);
        let none = || Handler::new(|_, _| {});
        hero::render(
            &mut self.hero,
            hero::HeroProps {
                game,
                language: &language,
                now_ms,
                favorite_loading: game
                    .is_some_and(|g| self.favorite_loading.as_deref() == Some(g.id())),
                on_primary: game.map_or_else(none, |game| {
                    launch_or_download(game, Some(ids::HERO_LAUNCH_BUTTON_ID))
                }),
                // Options: the featured game's settings
                on_options: {
                    let game = game.cloned();
                    page_handler(&self.this, move |page, _, cx| {
                        let Some(game) = &game else { return };
                        page.settings_modal.open(game, cx);
                        page.settings_modal.set_unmount_on_close(true);
                    })
                },
                // the featured game's favorite
                on_favorite: game.map_or_else(none, favorite_handler),
            },
            window,
        )
    }

    /// Why the page shows no game.
    fn render_empty(
        &mut self,
        tab: &str,
        now: Instant,
        window: &mut Window,
        cx: &gpui::App,
    ) -> AnyElement {
        let console = data::active_console(&self.tab, &self.console, &self.data.consoles);
        let narrowed = !self.search.value(cx).is_empty()
            || self.filter_by != SecondaryFilter::AllGames
            || !console.is_empty();
        let (title, text) = if narrowed {
            (
                "No results found",
                "Try adjusting your search terms or filters.",
            )
        } else {
            match tab {
                CONCEALED_TAB => ("No concealed games", "Concealed games appear here."),
                "favorites" => (
                    "No favorite games",
                    "Mark games as favorites to keep them handy here.",
                ),
                tab if collections::is_collection_tab(tab) => (
                    "Empty collection",
                    "Add games to this collection to see them here.",
                ),
                _ if self.data.grouped.is_empty() => (
                    "No games in library",
                    "All your games are concealed. Open Collections to see them.",
                ),
                _ => (
                    "No results found",
                    "Try adjusting your search terms or filters.",
                ),
            }
        };
        if narrowed || !collections::is_collection_tab(tab) {
            return EmptyState::new(exact(title))
                .description(exact(text))
                .icon("folder-open-bold")
                .render(window);
        }
        let (title_size, text_size) = if Sizes::is_tv(window) {
            EMPTY_TEXT
        } else {
            EMPTY_TEXT_HANDHELD
        };
        div()
            .flex()
            .flex_col()
            .items_center()
            .pt(px(theme::spacing(6.)))
            .child(self.empty_frames(tab, now, window))
            .child(collections::title_text(exact(title), title_size).mt(px(theme::spacing(6.))))
            .child(
                div()
                    .mt(px(theme::spacing(2.)))
                    .text_size(px(text_size))
                    .line_height(theme::normal_line_height(text_size))
                    .text_color(collections::light_text())
                    .child(exact(text)),
            )
            .into_any_element()
    }
}

fn render_no_games(window: &Window) -> AnyElement {
    let page_h = f32::from(window.viewport_size().height);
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
}

/// A level (0..=1) that goes with the tabs.
fn level_tween() -> Tween {
    Tween::new(0., stage::SLIDE.ms, stage::SLIDE.ease)
}

/// With reduced motion a level only fades, for a shorter time.
fn retimed(level: &Tween, now: Instant) -> Tween {
    if level.running(now) || !crate::theme::reduced_motion() {
        return *level;
    }
    Tween::new(level.value(now), stage::FADE.ms, stage::FADE.ease)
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
    let props = crate::big_picture::layout::sidebar::download_game_props(game);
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
