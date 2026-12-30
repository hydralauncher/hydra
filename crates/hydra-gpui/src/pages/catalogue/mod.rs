//! pages/catalogue: the header (result count, sort select, active filter
//! chips), the results (modern rows or classics cards, 30 a page, the
//! skeleton while the first search runs) with the pagination, and the
//! filter rail (mode toggle, release year, the filter sections).
//!
//! Filters, page and mode last for the session, so the shell keeps this
//! page alive between visits.

pub(crate) mod data;
mod flat_row;
mod items;
mod onboarding;
mod rail;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Context, Entity, EventEmitter, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, RenderImage, SharedString, Styled, Task, Window, div, prelude::*, px,
    relative,
};
use gpui_elements::editable_text::{EditableTextState, TextChanged};
use serde_json::Value;

use crate::app::{self, tr, tr_with};
use crate::components::block_window::{self, BlockWindow};
use crate::components::select::{Select, SelectOption};
use crate::components::{ButtonTheme, ScrollArea, button};
use crate::nav::NavEvent;
use crate::theme::{self, Tween, hex, white};
use crate::{shell, ui_thread};

pub use data::{Filters, show_proton};
use data::{Genres, LaunchboxFilters, Tags};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Modern,
    Classics,
}

/// Where a visit was left: the last search asked for, the one whose results
/// were on screen (an older one while a search runs) and the offset in them.
#[derive(Clone, Copy)]
pub struct Place {
    request: u64,
    results_request: u64,
    offset: f32,
}

/// One search result, ready to draw.
pub struct Item {
    pub shop: String,
    pub object_id: String,
    pub title: SharedString,
    pub platform: Option<String>,
    pub genres: Vec<String>,
    pub sources: Vec<SharedString>,
    pub recompilation: bool,
    /// The ProtonDB tier on the cover (Linux): tier ?? bestReportedTier ??
    /// protondbSupportBadge ?? protondbSupportBadges[0], when it is one.
    pub proton: Option<&'static str>,
    pub cover_url: Option<String>,
    pub cover: Option<Arc<RenderImage>>,
    /// classics: `blur(14px) saturate(1.1)` of the art, opacity baked in.
    pub backdrop: Option<Arc<RenderImage>>,
    pub hover: Tween,
    pub places: flat_row::Places,
}

/// A filter section's own state.
pub struct Section {
    pub open: bool,
    pub open_tween: Tween,
    pub chevron: Tween,
    pub search: Entity<EditableTextState>,
    pub search_text: String,
    pub group: Option<String>,
    pub list_scroll: crate::scroll::SmoothScroll,
    pub inner_height: std::rc::Rc<std::cell::Cell<f32>>,
    pub list_inset: std::rc::Rc<std::cell::Cell<Option<f32>>>,
}

pub struct CataloguePage {
    scroll: ScrollArea,
    pub(crate) filters: Filters,
    page: usize,
    mode: Mode,
    /// The onboarding modal on screen and the ones closed this visit.
    onboarding: Option<onboarding::Onboarding>,
    onboarding_closed: onboarding::Closed,
    on_screen: bool,
    features_seen: bool,
    request: u64,
    search_task: Option<Task<()>>,
    results: Vec<Item>,
    /// the search `results` came from
    results_request: u64,
    results_page: usize,
    results_title: String,
    results_mode: Mode,
    count: u64,
    loading: bool,
    search_failed: bool,
    has_results: bool,
    genres: Genres,
    tags: Tags,
    metadata_loading: HashSet<String>,
    developers: Option<std::sync::Arc<hydra_core::name_list::NameList>>,
    publishers: Option<std::sync::Arc<hydra_core::name_list::NameList>>,
    sources: Vec<Value>,
    launchbox: Option<LaunchboxFilters>,
    /// Bumped whenever a filter list above changes (the rail's row cache).
    pub(super) lists_version: u64,
    /// The rail's rows per section: (stamp, rows, loading). Building them
    /// cloned and sorted every developer and publisher each frame (about
    /// 28ms, the catalogue's scroll lag).
    pub(super) rail_rows:
        std::cell::RefCell<HashMap<&'static str, (u64, std::rc::Rc<rail::Rows>, bool)>>,
    /// Each section's rows after its tab and search, with the checked count.
    pub(super) rail_visible: std::cell::RefCell<HashMap<&'static str, rail::Visible>>,
    launchbox_loading: bool,
    sections: HashMap<&'static str, Section>,
    release: Section,
    /// The release-year thumb being dragged (0 gte, 1 lte) and the track.
    drag_thumb: Option<usize>,
    track: std::rc::Rc<std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>>>,
    /// The results' box width (last frame): a theme's grid counts its
    /// columns in it, beside the filter rail.
    pub(super) results_w: std::rc::Rc<std::cell::Cell<f32>>,
    result_rows: BlockWindow,
    rail_blocks: BlockWindow,
    sort: Select,
    /// The Recomps switch's knob (0 off, 1 on).
    recomp_switch: Tween,
    /// The ProtonDB tiers' radio dots (150ms).
    proton_dots: [Tween; 3],
    /// The ProtonDB tiers' radios and the release-year thumbs (gte, lte):
    /// the `<input type="radio">` / `<input type="range">` focus.
    pub(super) proton_focus: [gpui::FocusHandle; 3],
    pub(super) year_focus: [gpui::FocusHandle; 2],
    adding: HashSet<String>,
    jump: Option<Entity<EditableTextState>>,
    started: Instant,
    retired: Vec<Arc<RenderImage>>,
    _subscriptions: Vec<gpui::Subscription>,
}

impl EventEmitter<NavEvent> for CataloguePage {}

pub fn language() -> String {
    app::i18n()
        .language()
        .split('-')
        .next()
        .unwrap_or("en")
        .to_string()
}

const MODERN_SECTIONS: [&str; 5] = [
    "genres",
    "tags",
    "downloadSourceIds",
    "developers",
    "publishers",
];
const CLASSICS_SECTIONS: [&str; 5] = [
    "platforms",
    "genres",
    "developers",
    "publishers",
    "downloadSourceIds",
];

impl CataloguePage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let mut subscriptions = Vec::new();
        let mut sections = HashMap::new();
        for key in MODERN_SECTIONS
            .iter()
            .chain(CLASSICS_SECTIONS.iter())
            .chain(["protondb"].iter())
        {
            if sections.contains_key(key) {
                continue;
            }
            let search = crate::components::text_field::text_state(cx);
            let k: &'static str = key;
            subscriptions.push(cx.subscribe(
                &search,
                move |page: &mut Self, state, _: &TextChanged, cx| {
                    let text = state.read(cx).as_str().to_string();
                    crate::services::analytics::searched(
                        crate::analytics_names::catalogue_field(k),
                        &text,
                    );
                    if let Some(s) = page.sections.get_mut(k) {
                        s.search_text = text;
                        s.list_scroll.set(0.0);
                    }
                    cx.notify();
                },
            ));
            sections.insert(k, Self::new_section(search));
        }
        let release = Self::new_section(crate::components::text_field::text_state(cx));
        let mut page = CataloguePage {
            scroll: ScrollArea::new(),
            filters: Filters::initial(),
            page: 1,
            mode: Mode::Modern,
            onboarding: None,
            onboarding_closed: Default::default(),
            on_screen: true,
            features_seen: false,
            request: 0,
            search_task: None,
            results: Vec::new(),
            results_request: 0,
            results_page: 1,
            results_title: String::new(),
            results_mode: Mode::Modern,
            count: 0,
            loading: true,
            search_failed: false,
            has_results: false,
            genres: HashMap::new(),
            tags: HashMap::new(),
            metadata_loading: HashSet::new(),
            lists_version: 0,
            rail_rows: Default::default(),
            rail_visible: Default::default(),
            results_w: Default::default(),
            result_rows: Default::default(),
            rail_blocks: Default::default(),
            developers: None,
            publishers: None,
            sources: Vec::new(),
            launchbox: None,
            launchbox_loading: false,
            sections,
            release,
            drag_thumb: None,
            track: Default::default(),
            sort: Select::default(),
            recomp_switch: Tween::new(0.0, 200.0, theme::ease),
            proton_dots: std::array::from_fn(|_| Tween::new(0.0, 150.0, theme::ease)),
            proton_focus: std::array::from_fn(|_| cx.focus_handle()),
            year_focus: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            adding: HashSet::new(),
            jump: None,
            started: Instant::now(),
            retired: Vec::new(),
            _subscriptions: subscriptions,
        };
        page.load_lists(cx);
        page.refresh(cx);
        page.schedule_onboarding(cx);
        page
    }

    /// The page loaded before its first visit (the shell, at startup): its
    /// filter lists and first results are there when it opens. It counts as
    /// off screen until `on_enter`, so the onboarding waits for the visit.
    pub fn new_ahead(cx: &mut Context<Self>) -> Self {
        let mut page = Self::new(cx);
        page.on_screen = false;
        page
    }

    fn new_section(search: Entity<EditableTextState>) -> Section {
        Section {
            open: true,
            open_tween: Tween::new(1.0, 300.0, theme::ease),
            chevron: Tween::new(1.0, 200.0, theme::ease),
            search,
            search_text: String::new(),
            group: None,
            list_scroll: Default::default(),
            inner_height: Default::default(),
            list_inset: Default::default(),
        }
    }

    /// The place to come back to with Back or Forward.
    pub fn place(&self) -> Place {
        Place {
            request: self.request,
            results_request: self.results_request,
            offset: self.scroll.offset(Instant::now()),
        }
    }

    /// No search was asked for since `place`.
    pub fn is_current(&self, place: Place) -> bool {
        self.request == place.request
    }

    /// Back on a history entry: the offset it was left at, unless other
    /// results are on screen or on their way.
    pub fn restore(&mut self, place: Place, cx: &mut Context<Self>) {
        if self.is_current(place) && self.results_request == place.results_request {
            self.scroll.scroll_to(place.offset);
            cx.notify();
        }
    }

    /// The page is shown again (the shell keeps it): a new visit starts at
    /// the top, and `restore` follows for Back and Forward.
    pub fn on_enter(&mut self, cx: &mut Context<Self>) {
        self.scroll.reset();
        // the catalogue mounted: the closed refs start over, and the due
        // onboarding shows once the page is on screen
        self.on_screen = true;
        self.reset_onboarding();
        self.schedule_onboarding(cx);
        self.sources = hydra_core::download_sources::stored(&app::db());
        self.lists_version += 1;
        self.load_metadata(cx);
        // `release` dropped the covers when the page was left: load them
        // again for the results still on screen
        let request = self.request;
        for index in 0..self.results.len() {
            if self.results[index].cover.is_none() {
                items::load_cover(self, index, request, cx);
            }
        }
        cx.notify();
    }

    /// The due onboarding, 150ms after the page shows.
    fn schedule_onboarding(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |page, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(150))
                .await;
            let _ = page.update(cx, |page, cx| page.due_onboarding(cx));
        })
        .detach();
    }

    /// Leaving: covers leave the GPU atlas (they load again on return).
    pub fn release(&mut self, window: &mut Window) {
        self.on_screen = false;
        for item in &mut self.results {
            if let Some(i) = item.cover.take() {
                let _ = window.drop_image(i);
            }
            if let Some(i) = item.backdrop.take() {
                let _ = window.drop_image(i);
            }
        }
        for image in self.retired.drain(..) {
            let _ = window.drop_image(image);
        }
        // the rail's cached rows and visible lists are built again on the
        // way back (the developer and publisher names stay with the page)
        self.rail_rows.borrow_mut().clear();
        self.rail_visible.borrow_mut().clear();
    }

    /// The catalogue's title search (the title bar's text on this page).
    pub fn title(&self) -> String {
        self.filters.title.clone()
    }

    /// The title bar's search on this page (catalogue filters.title).
    pub fn set_title(&mut self, title: &str, cx: &mut Context<Self>) {
        if self.filters.title != title {
            self.filters.title = title.to_string();
            self.page = 1;
            self.refresh(cx);
        }
    }

    /// `/catalogue?downloadSourceId=…` from Settings.
    pub fn show_download_source(&mut self, id: &str, cx: &mut Context<Self>) {
        self.mode = Mode::Modern;
        self.filters.clear_categories();
        self.filters.download_source_ids = vec![id.to_string()];
        self.page = 1;
        self.refresh(cx);
    }

    /// The filter lists and the LaunchBox filters: each list once per session.
    fn load_lists(&mut self, cx: &mut Context<Self>) {
        let (api, db) = (app::api(), app::db());
        self.sources = hydra_core::download_sources::stored(&db);
        self.lists_version += 1;
        self.load_metadata(cx);
        for list in ["developers", "publishers"] {
            let loaded = if list == "developers" {
                self.developers.is_some()
            } else {
                self.publishers.is_some()
            };
            if loaded {
                continue;
            }
            let (api, db) = (api.clone(), db.clone());
            let weak = cx.entity().downgrade();
            ui_thread::spawn(
                "catalogue-names",
                move || data::catalogue_names(&db, &api, list).unwrap_or_default(),
                move |names, cx| {
                    let _ = weak.update(cx, |page, cx| {
                        let names = Some(std::sync::Arc::new(names));
                        if list == "developers" {
                            page.developers = names;
                        } else {
                            page.publishers = names;
                        }
                        page.lists_version += 1;
                        cx.notify();
                    });
                },
            );
        }
        self.load_launchbox(cx);
    }

    fn load_metadata(&mut self, cx: &mut Context<Self>) {
        let ui_language = language();
        if self.genres.contains_key(&ui_language)
            || !self.metadata_loading.insert(ui_language.clone())
        {
            return;
        }
        let api = app::api();
        let weak = cx.entity().downgrade();
        let requested = ui_language.clone();
        ui_thread::spawn(
            "catalogue-metadata",
            move || data::steam_metadata(&api, &ui_language),
            move |(genres, tags), cx| {
                let _ = weak.update(cx, |page, cx| {
                    page.metadata_loading.remove(&requested);
                    page.genres.extend(genres);
                    page.tags.extend(tags);
                    page.lists_version += 1;
                    cx.notify();
                });
            },
        );
    }

    fn load_launchbox(&mut self, cx: &mut Context<Self>) {
        if self.mode != Mode::Classics || self.launchbox.is_some() || self.launchbox_loading {
            return;
        }
        self.launchbox_loading = true;
        let api = app::api();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "launchbox-filters",
            move || data::launchbox_filters(&api),
            move |filters, cx| {
                let _ = weak.update(cx, |page, cx| {
                    page.launchbox = Some(filters);
                    page.lists_version += 1;
                    page.launchbox_loading = false;
                    cx.notify();
                });
            },
        );
    }

    pub fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        if self.mode == mode {
            return;
        }
        // the filters reset with the mode (to the initial filters)
        let title = std::mem::take(&mut self.filters.title);
        let (sort_by, sort_order) = (
            self.filters.sort_by.clone(),
            self.filters.sort_order.clone(),
        );
        self.filters = Filters::initial();
        self.filters.title = title;
        self.filters.sort_by = sort_by;
        self.filters.sort_order = sort_order;
        self.mode = mode;
        self.page = 1;
        self.load_launchbox(cx);
        self.refresh(cx);
        self.due_onboarding(cx);
    }

    /// The filters, page or mode changed: search again after 500ms (the
    /// debounced search), keeping the old results on screen meanwhile. With
    /// nothing to keep (the first search, or the other mode's results under
    /// the skeleton) the search goes at once.
    pub(crate) fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.mode == Mode::Classics {
            let checked = self.filters.recompilation.as_deref() == Some("has");
            self.recomp_switch
                .set(if checked { 1.0 } else { 0.0 }, Instant::now());
        } else {
            self.recomp_switch.jump(0.0);
        }
        self.request += 1;
        self.search_failed = false;
        self.loading = !self.has_results
            || self.results_page != self.page
            || self.results_title != self.filters.title;
        if self.loading {
            self.started = Instant::now();
        }
        let debounce = if self.has_results && self.results_mode == self.mode {
            Duration::from_millis(500)
        } else {
            Duration::ZERO
        };
        let request = self.request;
        let requested_page = self.page;
        let requested_title = self.filters.title.clone();
        let body = data::search_body(&self.filters, requested_page, self.mode == Mode::Classics);
        let source_ids = self.filters.download_source_ids.clone();
        let mode = self.mode;
        let (api, db) = (app::api(), app::db());
        self.search_task = Some(cx.spawn(async move |this, cx| {
            if !debounce.is_zero() {
                cx.background_executor().timer(debounce).await;
            }
            let response = cx
                .background_executor()
                .spawn(async move { data::search(&api, &db, body, &source_ids) })
                .await;
            let _ = this.update(cx, |page: &mut CataloguePage, cx| {
                if page.request != request {
                    return;
                }
                match response {
                    Ok((edges, count)) => {
                        page.apply_results(edges, count, requested_page, requested_title, mode, cx)
                    }
                    Err(error) => {
                        log::error!(target: "renderer", "catalogue search: {error}");
                        page.search_failed = page.loading || page.results_mode != page.mode;
                        page.loading = false;
                        cx.notify();
                    }
                }
            });
        }));
        cx.notify();
    }

    fn apply_results(
        &mut self,
        edges: Vec<Value>,
        count: u64,
        requested_page: usize,
        requested_title: String,
        mode: Mode,
        cx: &mut Context<Self>,
    ) {
        for item in self.results.drain(..) {
            self.retired.extend(item.cover);
            self.retired.extend(item.backdrop);
        }
        let recompilations = true;
        self.results = edges
            .iter()
            .map(|game| {
                let s = |k: &str| {
                    game.get(k)
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string()
                };
                Item {
                    shop: s("shop"),
                    object_id: s("objectId"),
                    title: s("title").into(),
                    platform: game
                        .get("platform")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                    genres: game
                        .get("genres")
                        .and_then(Value::as_array)
                        .map(|g| {
                            g.iter()
                                .filter_map(|v| v.as_str().map(str::to_string))
                                .collect()
                        })
                        .unwrap_or_default(),
                    sources: game
                        .get("downloadSources")
                        .and_then(Value::as_array)
                        .map(|a| {
                            a.iter()
                                .filter_map(|v| v.as_str().map(SharedString::from))
                                .collect()
                        })
                        .unwrap_or_default(),
                    recompilation: recompilations
                        && game
                            .get("recompilations")
                            .and_then(Value::as_array)
                            .is_some_and(|r| !r.is_empty()),
                    proton: items::proton_tier(game),
                    cover_url: Some(s("libraryImageUrl")).filter(|u| !u.is_empty()),
                    cover: None,
                    backdrop: None,
                    hover: Tween::new(0.0, 200.0, theme::ease),
                    places: Default::default(),
                }
            })
            .collect();
        self.result_rows = Default::default();
        self.count = count;
        self.results_request = self.request;
        self.results_page = requested_page;
        self.results_title = requested_title;
        self.results_mode = mode;
        self.loading = false;
        self.has_results = !self.results.is_empty();
        let request = self.request;
        for index in 0..self.results.len() {
            items::load_cover(self, index, request, cx);
        }
        cx.notify();
    }

    pub(crate) fn set_page(&mut self, page: usize, cx: &mut Context<Self>) {
        if page == self.page {
            return;
        }
        self.page = page;
        self.jump = None;
        self.scroll.reset();
        self.refresh(cx);
    }

    /// Adds a result's game to the library (its "+").
    pub(crate) fn add_to_library(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(item) = self.results.get(index) else {
            return;
        };
        let key = format!("{}:{}", item.shop, item.object_id);
        if self.adding.contains(&key) || app::library_keys().contains(&key) {
            return;
        }
        self.adding.insert(key.clone());
        let (shop, object_id, title, platform) = (
            item.shop.clone(),
            item.object_id.clone(),
            item.title.to_string(),
            item.platform.clone(),
        );
        let (db, api) = (app::db(), app::api());
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "add-to-library",
            move || {
                hydra_core::library_actions::add_to_library(
                    &db,
                    &api,
                    &shop,
                    &object_id,
                    &title,
                    platform.as_deref(),
                )
            },
            move |result, cx| {
                if let Err(error) = result {
                    log::error!(target: "renderer", "addGameToLibrary: {error}");
                    crate::components::toast::error(tr("game_details.failed_add_to_library"), cx);
                }
                let _ = weak.update(cx, |page, cx| {
                    page.adding.remove(&key);
                    cx.notify();
                });
                shell::reload_library(cx);
            },
        );
        cx.notify();
    }

    fn sort_options() -> Vec<SelectOption> {
        [
            ("popularity:desc", "catalogue.sort_popularity"),
            ("releaseDate:desc", "catalogue.sort_newest"),
            ("releaseDate:asc", "catalogue.sort_oldest"),
            ("alphabetical:asc", "catalogue.sort_title_asc"),
            ("alphabetical:desc", "catalogue.sort_title_desc"),
            ("hydraScore:desc", "catalogue.sort_highest_rating"),
            ("hydraScore:asc", "catalogue.sort_lowest_rating"),
        ]
        .into_iter()
        .map(|(value, key)| SelectOption::new(value, tr(key)))
        .collect()
    }

    /// The active filter chips: (label, type, color, key, value).
    fn chips(&self) -> Vec<(String, SharedString, gpui::Rgba, &'static str, String)> {
        let mut out = Vec::new();
        let source_name = |id: &str| {
            self.sources
                .iter()
                .find(|s| hydra_core::download_sources::id_of(s) == id)
                .and_then(|s| s.get("name").and_then(Value::as_str))
                .unwrap_or_default()
                .to_string()
        };
        let color = data::category_color;
        if self.mode == Mode::Classics {
            if self.filters.recompilation.is_some() {
                out.push((
                    tr("catalogue.recompilations_filter").to_string(),
                    tr("catalogue.recompilations_filter"),
                    color("recompilation"),
                    "recompilation",
                    "toggle".into(),
                ));
            }
            for p in &self.filters.platforms {
                let name = self
                    .launchbox
                    .as_ref()
                    .and_then(|l| l.platforms.iter().find(|(k, _)| k == p))
                    .map(|(_, n)| data::platform_label(n).to_string())
                    .unwrap_or_else(|| p.clone());
                out.push((
                    name,
                    tr("catalogue.platforms"),
                    color("platforms"),
                    "platforms",
                    p.clone(),
                ));
            }
            for g in &self.filters.genres {
                out.push((
                    g.clone(),
                    tr("catalogue.genres"),
                    color("genres"),
                    "genres",
                    g.clone(),
                ));
            }
        } else {
            let language = language();
            let en = self.genres.get("en");
            let local = self.genres.get(&language);
            for g in &self.filters.genres {
                let label = en
                    .and_then(|en| en.iter().position(|e| e == g))
                    .and_then(|i| local?.get(i).cloned())
                    .unwrap_or_else(|| g.clone());
                out.push((
                    label,
                    tr("catalogue.genres"),
                    color("genres"),
                    "genres",
                    g.clone(),
                ));
            }
            for t in &self.filters.tags {
                let label = self
                    .tags
                    .get(&language)
                    .and_then(|tags| tags.iter().find(|(_, id)| id == t))
                    .map(|(name, _)| name.clone())
                    .unwrap_or_default();
                out.push((
                    label,
                    tr("catalogue.tags"),
                    color("tags"),
                    "tags",
                    t.to_string(),
                ));
            }
        }
        for f in &self.filters.download_source_ids {
            out.push((
                source_name(f),
                tr("catalogue.download_sources"),
                color("downloadSourceIds"),
                "downloadSourceIds",
                f.clone(),
            ));
        }
        for d in &self.filters.developers {
            out.push((
                d.clone(),
                tr("catalogue.developers"),
                color("developers"),
                "developers",
                d.clone(),
            ));
        }
        for p in &self.filters.publishers {
            out.push((
                data::decode_html(p),
                tr("catalogue.publishers"),
                color("publishers"),
                "publishers",
                p.clone(),
            ));
        }
        if self.mode == Mode::Modern {
            if data::show_proton()
                && let Some((_, label, _, _)) = data::PROTON_THRESHOLDS
                    .iter()
                    .find(|(_, _, v, _)| data::same_values(&self.filters.protondb, v))
            {
                out.push((
                    tr(label).to_string(),
                    tr("catalogue.protondb"),
                    color("protondbSupportBadges"),
                    "protondbSupportBadges",
                    "threshold".into(),
                ));
            }
            if data::show_proton() && data::deck_compatible(&self.filters.deck) {
                out.push((
                    tr("catalogue.steam_deck_compatible").to_string(),
                    tr("catalogue.steam_deck_minimum"),
                    color("deckCompatibility"),
                    "deckCompatibility",
                    "threshold".into(),
                ));
            }
            if let Some((gte, lte)) = self.filters.release_year {
                out.push((
                    format!(
                        "{} – {}",
                        gte.unwrap_or(data::MIN_RELEASE_YEAR),
                        lte.unwrap_or_else(data::current_year)
                    ),
                    tr("catalogue.release_year"),
                    color("releaseYear"),
                    "releaseYear",
                    "range".into(),
                ));
            }
        }
        out
    }

    fn remove_chip(&mut self, key: &str, value: &str, cx: &mut Context<Self>) {
        match (key, value) {
            (_, "range") => self.filters.release_year = None,
            ("recompilation", _) => self.filters.recompilation = None,
            ("protondbSupportBadges", "threshold") => self.filters.protondb.clear(),
            ("deckCompatibility", "threshold") => self.filters.deck.clear(),
            ("tags", v) => {
                let id: i64 = v.parse().unwrap_or_default();
                self.filters.tags.retain(|t| *t != id);
            }
            (k, v) => {
                if let Some(list) = self.filters.list_mut(k) {
                    list.retain(|x| x != v);
                }
            }
        }
        self.page = 1;
        self.refresh(cx);
    }

    fn header(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let i18n = app::i18n();
        let chips = self.chips();
        let count = chips.len();
        let result_count = tr_with(
            "catalogue.result_count",
            &[(
                "resultCount",
                i18n.format_number(self.count as f64).as_str().into(),
            )],
        );
        let sort_value = format!("{}:{}", self.filters.sort_by, self.filters.sort_order);
        let options = Self::sort_options();
        let sort_value = if options.iter().any(|o| o.value.as_ref() == sort_value) {
            sort_value
        } else {
            "popularity:desc".into()
        };
        let select = self.sort.render(
            "catalogue-sort",
            &options,
            &sort_value,
            true,
            window,
            cx,
            |page: &mut CataloguePage| &mut page.sort,
            |page, value, _, cx| {
                if let Some((by, order)) = value.split_once(':') {
                    page.filters.sort_by = by.to_string();
                    page.filters.sort_order = order.to_string();
                    page.page = 1;
                    page.refresh(cx);
                }
            },
        );
        let summary_row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .min_w_0()
                    .child(
                        // span.catalogue__result-count
                        div()
                            .text_size(px(theme::SMALL_SIZE))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(hex(theme::BODY))
                            .map(|d| {
                                crate::custom_theme::apply::text(
                                    d,
                                    crate::custom_theme::slot::CATALOGUE_RESULT_COUNT,
                                )
                            })
                            .child(result_count),
                    )
                    .when(count == 0, |d| {
                        d.child(
                            div()
                                .text_size(px(theme::SMALL_SIZE))
                                .text_color(white(0.6))
                                // .catalogue__filters-hint
                                .map(|d| {
                                    crate::custom_theme::apply::text(
                                        d,
                                        crate::custom_theme::slot::CATALOGUE_FILTERS_HINT,
                                    )
                                })
                                .child(tr("catalogue.filters_sidebar_hint")),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .flex_none()
                    .child(
                        div()
                            .text_size(px(theme::BODY_SIZE))
                            .text_color(white(0.7))
                            .whitespace_nowrap()
                            // span.catalogue__sort-label
                            .map(|d| {
                                crate::custom_theme::apply::text(
                                    d,
                                    crate::custom_theme::slot::CATALOGUE_SORT_LABEL,
                                )
                            })
                            // `font-size: 0; width: 0`: a theme that hides the
                            // label but keeps it for screen readers
                            .when(
                                crate::custom_theme::apply::font_size(
                                    crate::custom_theme::slot::CATALOGUE_SORT_LABEL,
                                ) == Some(0.0),
                                |d| d.hidden(),
                            )
                            .child(tr("catalogue.sort_by")),
                    )
                    .child(div().w(px(180.)).child(select)),
            );
        let filters_row = (count > 0).then(|| {
            let chip_els =
                chips
                    .into_iter()
                    .enumerate()
                    .map(|(i, (label, kind, color, key, value))| {
                        rail::chip(
                            i,
                            label,
                            kind,
                            color,
                            cx.listener(move |page: &mut CataloguePage, _, _, cx| {
                                page.remove_chip(key, &value, cx)
                            }),
                        )
                    });
            div()
                .flex()
                .items_start()
                .justify_between()
                .gap(px(12.))
                .child(
                    div()
                        .flex_none()
                        .self_center()
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(white(0.7))
                        .child(tr("catalogue.active_filters").to_uppercase()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_wrap()
                        .gap(px(8.))
                        // ul.catalogue__filters-list
                        .map(|d| {
                            let slot = crate::custom_theme::slot::CATALOGUE_FILTERS_LIST;
                            crate::custom_theme::apply::boxed(
                                crate::custom_theme::apply::surface(d, slot, 0.),
                                slot,
                                crate::custom_theme::apply::BoxProps::INNER,
                            )
                        })
                        .children(chip_els),
                )
                .child(
                    button("catalogue-clear-all", ButtonTheme::Outline)
                        .small(true)
                        .label(tr_with(
                            "catalogue.clear_filters",
                            &[(
                                "filterCount",
                                i18n.format_number(count as f64).as_str().into(),
                            )],
                        ))
                        .on_click(cx.listener(|page: &mut CataloguePage, _, _, cx| {
                            page.filters.clear_categories();
                            page.page = 1;
                            page.refresh(cx);
                        }))
                        // .catalogue__clear-all-button: a regular outline
                        // button (radius 8) with min-height 32px, padding
                        // 8px 12px and the small font (the label's 12px)
                        .min_h(px(32.))
                        .px(px(12.))
                        .py(px(8.))
                        .rounded(px(8.)),
                )
        });
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(summary_row)
            .children(filters_row)
            .into_any_element()
    }
}

impl Render for CataloguePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = crate::frame_clock::frame();
        for image in self.retired.drain(..) {
            let _ = window.drop_image(image);
        }
        // The app container (.container__content) is the scroll area plus
        // its 9px stable gutter; the grid is that minus this page's own
        // scrollbar and the 24px gutters.
        let container = self.scroll.viewport_width() + 9.0;
        let grid_w = (container - 18.0 - 48.0).max(0.0);
        // its @container queries measure outside a theme's content padding
        // (9px alone: not laid out yet)
        let container = if container > 9.0 {
            container + crate::custom_theme::apply::content_padding_x()
        } else {
            container
        };
        let offset = self.scroll.settle(now);
        crate::frames::FRAMES.with(|f| f.borrow_mut().offset = offset);
        let keyboard = window.last_input_was_keyboard() && !self.scroll.animating(now);
        let view = (!keyboard).then(|| block_window::View {
            origin: self.scroll.viewport_top(),
            offset,
            height: self.scroll.viewport_height(),
            around: if self.scroll.animating(now) {
                block_window::MOVING
            } else {
                block_window::AT_REST
            },
        });
        let header = self.header(window, cx);
        let results = items::results(self, now, container, view, window, cx);
        let rail = rail::rail(self, now, view, window, cx);
        let narrow = container > 9.0 && container <= 768.0;
        let rail_w = (grid_w * 0.28).clamp(280.0, 380.0);
        // div.catalogue__content
        let content = div()
            .relative()
            .flex()
            .when(narrow, |d| d.flex_col())
            .items_start()
            .gap(px(16.))
            .map(|d| {
                crate::custom_theme::apply::surface(
                    d,
                    crate::custom_theme::slot::CATALOGUE_CONTENT,
                    0.,
                )
            })
            .map(|d| {
                crate::custom_theme::apply::boxed(
                    d,
                    crate::custom_theme::slot::CATALOGUE_CONTENT,
                    crate::custom_theme::apply::BoxProps::INNER,
                )
            })
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .w_full()
                    .child({
                        let results_w = self.results_w.clone();
                        gpui::canvas(
                            move |b, window, _| {
                                let w = f32::from(b.size.width);
                                if (results_w.get() - w).abs() > 0.5 {
                                    // the grid's columns follow the measured
                                    // width (a refresh while drawing is
                                    // dropped)
                                    window.on_next_frame(|window, _| window.refresh());
                                }
                                results_w.set(w);
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .inset_0()
                    })
                    .child(results),
            )
            // div.catalogue__filters-container (a theme's `display: none`
            // gives the results its room)
            .when(
                !crate::custom_theme::apply::removed(crate::custom_theme::slot::CATALOGUE_FILTERS),
                |d| {
                    d.child(
                        div()
                            .when(!narrow, |d| d.w(px(rail_w)).flex_none())
                            .when(narrow, |d| d.w_full())
                            .child(rail),
                    )
                },
            );
        let body = div()
            .w_full()
            .p(px(24.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(header)
            .child(content);
        if self.animating(now) {
            window.request_animation_frame();
            shell::animating();
        }
        let scrolled = self.scroll.render(now, window, body);
        // the recompilations onboarding waits for the feature flags
        if !self.features_seen && crate::services::features::loaded() {
            self.features_seen = true;
            let weak = cx.entity().downgrade();
            cx.defer(move |cx| {
                let _ = weak.update(cx, |page, cx| page.due_onboarding(cx));
            });
        }
        let onboarding = self.render_onboarding(now, window, cx);
        div()
            .id("catalogue")
            .size_full()
            .bg(hex(theme::BACKGROUND))
            .map(crate::custom_theme::apply::page_root)
            // div.catalogue
            .relative()
            .map(|d| {
                crate::custom_theme::apply::surface(d, crate::custom_theme::slot::CATALOGUE, 0.)
            })
            .text_size(px(theme::BODY_SIZE))
            .line_height(relative(1.362))
            .text_color(hex(theme::MUTED))
            .on_scroll_wheel(cx.listener(|page: &mut CataloguePage, ev, _, cx| {
                if page.sort.open {
                    return;
                }
                if page.scroll.wheel(ev) {
                    cx.notify();
                }
            }))
            .on_mouse_move(cx.listener(rail::on_drag_move))
            .on_mouse_up(gpui::MouseButton::Left, cx.listener(rail::on_drag_end))
            .on_mouse_up_out(gpui::MouseButton::Left, cx.listener(rail::on_drag_end))
            .child(scrolled)
            .children(onboarding)
    }
}

impl CataloguePage {
    fn blocks_key(&self, extra: impl std::hash::Hash) -> u64 {
        block_window::key_of((
            self.mode == Mode::Classics,
            self.lists_version,
            language(),
            crate::custom_theme::styles_revision(),
            app::scale().to_bits(),
            self.scroll.viewport_width().to_bits(),
            extra,
        ))
    }

    fn animating(&self, now: Instant) -> bool {
        // loading: the skeletons' shimmer (still under reduced motion)
        (self.loading && !crate::components::gamification::reduced_motion())
            || self.results.iter().any(|i| i.hover.running(now))
            || self
                .sections
                .values()
                .chain(std::iter::once(&self.release))
                .any(|s| {
                    s.open_tween.running(now)
                        || s.chevron.running(now)
                        || s.list_scroll.animating(now)
                })
            || self.recomp_switch.running(now)
            || self.proton_dots.iter().any(|t| t.running(now))
    }
}
