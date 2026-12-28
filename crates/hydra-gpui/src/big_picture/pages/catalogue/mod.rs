//! The catalogue: the search results page. Its state is the URL's search
//! params (`?title=`, `mode=classics`, `sortBy` / `sortOrder`, the filter
//! lists as JSON); every change starts a new search 200ms later, the grid
//! loads the next page when its sentinel comes into view, and Y opens the
//! filters modal.
//!
//! The page is mounted while `/catalogue` is the route: leaving it drops
//! its data, except what going back to the same history entry restores.

mod card;
mod data;
mod filters_modal;
mod geometry;
mod grid;
mod header;

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, ScrollHandle,
    SharedString, StatefulInteractiveElement, Styled, WeakEntity, Window, div, point, prelude::*,
    px,
};
use hydra_bp_nav::screen_actions::ScreenActionDefinition;

use self::data::{Edge, Metadata, SearchKey, Update, Values};
use self::grid::{Columns, GridRows, RowPlan};
use self::header::{HeaderEvent, HeaderState};
use crate::big_picture::app::BigPicture;
use crate::big_picture::nav::{self, Handler, elements::FocusItem, elements::Group, layout as ids};
use crate::big_picture::pages::library::art;
use crate::big_picture::router::{Location, Route};
use crate::big_picture::theme;

/// The page's scroll box (the test script's `scroll page`).
const SCROLL_ID: &str = "page";
const PAGE_REGION_ID: &str = "catalogue-page";
const GRID_REGION_ID: &str = ids::CATALOGUE_GRID_REGION_ID;
const EMPTY_STATE_ID: &str = "catalogue-empty-state";
const ERROR_STATE_ID: &str = "catalogue-error-state";
const SENTINEL_KEY: &str = "catalogue-load-more-sentinel";
/// How long a pointer scroll keeps the focus auto-scroll off.
const POINTER_SUPPRESSION_MS: u64 = 500;
const RESTORE_SCROLL_SUPPRESSION_FRAMES: u8 = 2;
/// The grid's row gap, then its column gap.
const ROW_GAP: f32 = 32.;
const COLUMN_GAP: f32 = 16.;

/// The focus id of a game's card.
fn card_focus_id(id: &str) -> String {
    format!("catalogue-card:{id}")
}

fn open_game(edge: &Edge) -> Handler {
    let path = hydra_bp_data::helpers::game::game_details_path(
        &edge.shop,
        &edge.object_id,
        Some(&edge.title),
    );
    Handler::new(move |_, cx| {
        crate::big_picture::navigate(&path, cx);
    })
}

/// The search's results and its flags.
#[derive(Default)]
struct Search {
    key: Option<SearchKey>,
    /// The latest search request's id.
    request_id: u64,
    /// A search request is in flight.
    fetching: bool,
    edges: Vec<Edge>,
    count: usize,
    has_data: bool,
    loading: bool,
    loading_more: bool,
    error: Option<String>,
}

impl Search {
    fn has_next_page(&self) -> bool {
        self.has_data && self.edges.len() < self.count
    }
    fn is_empty(&self) -> bool {
        !self.loading && self.edges.is_empty()
    }
}

struct SavedPage {
    location_key: String,
    search: Search,
    meta: Metadata,
    scroll_top: gpui::Pixels,
    focus: Option<String>,
    rows: GridRows,
}

#[derive(PartialEq)]
struct ItemsOf {
    count: usize,
    columns: usize,
    above: Vec<Option<String>>,
}

pub struct CataloguePage {
    this: WeakEntity<BigPicture>,
    mounted: bool,
    /// Bumped on every mount: answers for an older mount are dropped.
    generation: u64,
    location_key: String,
    location_search: String,
    values: Values,
    meta: Metadata,
    page_size: usize,
    search: Search,
    scroll: ScrollHandle,
    header: HeaderState,
    rows: GridRows,
    grid_items: Option<(ItemsOf, Rc<nav::Block>)>,
    filters_open: bool,
    filters: filters_modal::FiltersModal,
    /// A pointer scroll holds off the focus auto-scroll, and its release
    /// timer's generation.
    pointer_suppressed: bool,
    suppression_generation: u64,
    /// The scroll offset and card count the sentinel was last checked at.
    sentinel_seen: Option<(f32, usize)>,
    saved: Option<SavedPage>,
    restored_focus: Option<String>,
    restoring_frames: u8,
}

impl CataloguePage {
    pub fn new(this: WeakEntity<BigPicture>) -> Self {
        CataloguePage {
            this,
            mounted: false,
            generation: 0,
            location_key: String::new(),
            location_search: String::new(),
            values: data::values(""),
            meta: Metadata::default(),
            page_size: 0,
            search: Search::default(),
            scroll: ScrollHandle::new(),
            header: HeaderState::default(),
            rows: GridRows::default(),
            grid_items: None,
            filters_open: false,
            filters: Default::default(),
            pointer_suppressed: false,
            suppression_generation: 0,
            sentinel_seen: None,
            saved: None,
            restored_focus: None,
            restoring_frames: 0,
        }
    }

    /// The location changed: the route is (or isn't) `/catalogue`, with its
    /// search params.
    pub fn location_changed(&mut self, location: &Location) {
        let route = location.route();
        if route != Route::Catalogue {
            if self.mounted {
                let this = self.this.clone();
                let generation = self.generation;
                let mut left = std::mem::replace(self, CataloguePage::new(this));
                self.generation = generation;
                self.saved = left.save(&route);
            }
            return;
        }
        self.restored_focus = None;
        self.location_key = location.key.clone();
        self.location_search = location.search.clone();
        self.values = data::values(&location.search);
        if !self.mounted
            && let Some(saved) = self
                .saved
                .take_if(|saved| saved.location_key == location.key)
        {
            self.restore(saved);
        }
    }

    fn save(&mut self, next: &Route) -> Option<SavedPage> {
        if !self.search.has_data {
            return None;
        }
        let opened = match next {
            Route::Game { shop, object_id } => self
                .search
                .edges
                .iter()
                .find(|edge| edge.shop == *shop && edge.object_id == *object_id)
                .map(|edge| card_focus_id(&edge.id)),
            _ => None,
        };
        let focus = opened.or_else(|| {
            nav::current_focus_id().filter(|id| {
                self.search
                    .edges
                    .iter()
                    .any(|edge| card_focus_id(&edge.id) == *id)
            })
        });
        Some(SavedPage {
            location_key: std::mem::take(&mut self.location_key),
            search: std::mem::take(&mut self.search),
            meta: std::mem::take(&mut self.meta),
            scroll_top: self.scroll.offset().y,
            focus,
            rows: std::mem::take(&mut self.rows),
        })
    }

    fn restore(&mut self, saved: SavedPage) {
        self.search = Search {
            request_id: saved.search.request_id + 1,
            fetching: false,
            loading: false,
            loading_more: false,
            error: None,
            ..saved.search
        };
        self.meta = saved.meta;
        self.rows = saved.rows;
        nav::scroll::cancel(SCROLL_ID);
        self.scroll.set_offset(point(px(0.), saved.scroll_top));
        self.restored_focus = saved.focus;
        self.restoring_frames = RESTORE_SCROLL_SUPPRESSION_FRAMES;
    }

    pub fn restored_focus(&self) -> Option<&str> {
        self.restored_focus.as_deref()
    }

    /// Loads the filter metadata when the page mounts.
    fn mount(&mut self) {
        self.mounted = true;
        self.generation += 1;
        let this = self.this.clone();
        let generation = self.generation;
        crate::ui_thread::spawn(
            "bp-catalogue-metadata",
            data::load_metadata,
            move |meta, cx| {
                let _ = this.update(cx, |root, cx| {
                    let page = &mut root.pages.catalogue;
                    if page.mounted && page.generation == generation {
                        page.meta = meta;
                        cx.notify();
                    }
                });
            },
        );
    }

    /// A new search key drops the results and searches again 200ms later.
    fn sync_key(&mut self, cx: &mut Context<BigPicture>) {
        let key = SearchKey {
            values: self.values.clone(),
            page_size: self.page_size,
        };
        if self.search.key.as_ref() == Some(&key) {
            return;
        }
        let request_id = self.search.request_id + 1;
        self.search = Search {
            key: Some(key),
            request_id,
            loading: true,
            ..Default::default()
        };
        self.rows = GridRows::default();
        self.grid_items = None;
        // the page back at the top, the suppression released
        self.pointer_suppressed = false;
        self.restored_focus = None;
        self.restoring_frames = 0;
        nav::scroll::cancel(SCROLL_ID);
        self.scroll.set_offset(point(px(0.), px(0.)));
        let this = self.this.clone();
        cx.spawn(async move |_, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(200))
                .await;
            let _ = this.update(cx, |root, cx| {
                let page = &mut root.pages.catalogue;
                if page.search.request_id == request_id {
                    page.fetch(0, false, cx);
                }
            });
        })
        .detach();
    }

    /// Fetches the page of results from `skip`.
    fn fetch(&mut self, skip: usize, more: bool, cx: &mut Context<BigPicture>) {
        if self.search.fetching {
            return;
        }
        let Some(key) = self.search.key.clone() else {
            return;
        };
        self.search.request_id += 1;
        let request_id = self.search.request_id;
        self.search.fetching = true;
        if more {
            self.search.loading_more = true;
        } else {
            self.search.loading = true;
        }
        cx.notify();
        let this = self.this.clone();
        let request_key = key.clone();
        crate::ui_thread::spawn(
            "bp-catalogue-search",
            move || data::fetch_page(&request_key, skip),
            move |result, cx| {
                let _ = this.update(cx, |root, cx| {
                    let search = &mut root.pages.catalogue.search;
                    if search.request_id != request_id || search.key.as_ref() != Some(&key) {
                        return;
                    }
                    match result {
                        Ok((edges, count)) => {
                            if more {
                                let known: HashSet<&str> =
                                    search.edges.iter().map(|e| e.id.as_str()).collect();
                                let next: Vec<Edge> = edges
                                    .into_iter()
                                    .filter(|e| !known.contains(e.id.as_str()))
                                    .collect();
                                search.edges.extend(next);
                            } else {
                                search.edges = edges;
                            }
                            search.count = count;
                            search.has_data = true;
                            search.error = None;
                        }
                        Err(error) => {
                            log::error!("[catalogue] search failed: {error}");
                            search.error = Some(error);
                        }
                    }
                    search.fetching = false;
                    search.loading = false;
                    search.loading_more = false;
                    cx.notify();
                });
            },
        );
    }

    /// Loads the next page (the sentinel is in view).
    fn load_more(&mut self, cx: &mut Context<BigPicture>) {
        let s = &self.search;
        if !s.has_data
            || !s.has_next_page()
            || s.loading
            || s.loading_more
            || s.error.is_some()
            || s.fetching
        {
            return;
        }
        let skip = s.edges.len();
        self.fetch(skip, true, cx);
    }

    /// A pointer scroll keeps the focus auto-scroll off until 500ms after it
    /// (and while a page loads).
    fn pointer_scroll(&mut self, cx: &mut Context<BigPicture>) {
        nav::scroll::cancel(SCROLL_ID);
        self.pointer_suppressed = true;
        self.schedule_suppression_release(cx);
    }

    fn schedule_suppression_release(&mut self, cx: &mut Context<BigPicture>) {
        self.suppression_generation += 1;
        let generation = self.suppression_generation;
        let this = self.this.clone();
        cx.spawn(async move |_, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(POINTER_SUPPRESSION_MS))
                .await;
            let _ = this.update(cx, |root, cx| {
                let page = &mut root.pages.catalogue;
                if page.suppression_generation != generation {
                    return;
                }
                if page.search.loading_more {
                    page.schedule_suppression_release(cx);
                    return;
                }
                page.pointer_suppressed = false;
                cx.notify();
            });
        })
        .detach();
    }

    /// Updates the search params as a new history entry.
    fn update_search_params(&self, updates: &[Update], cx: &mut Context<BigPicture>) {
        let query = data::update_search(&self.location_search, updates);
        let path = if query.is_empty() {
            "/catalogue".to_string()
        } else {
            format!("/catalogue?{query}")
        };
        let this = self.this.clone();
        cx.defer(move |cx| {
            let _ = this.update(cx, |root, cx| root.navigate(&path, false, cx));
        });
    }

    /// Opens the filters modal.
    fn open_filters(&mut self) {
        if self.filters_open {
            return;
        }
        nav::audio::play(nav::audio::Cue::Select);
        self.filters_open = true;
        self.show_filters();
    }

    fn header_event(
        &mut self,
        event: HeaderEvent,
        window: &mut Window,
        cx: &mut Context<BigPicture>,
    ) {
        match event {
            HeaderEvent::Mode(mode) => {
                if mode != self.values.mode {
                    self.update_search_params(&[Update::Mode(mode)], cx);
                }
            }
            HeaderEvent::Sort(index) => {
                let option = &data::SORT_OPTIONS[index];
                self.update_search_params(
                    &[
                        Update::Text("sortBy", option.sort_by.into()),
                        Update::Text("sortOrder", option.sort_order.into()),
                    ],
                    cx,
                );
            }
            HeaderEvent::Remove(item, index) => self.remove_filter(item, index, window, cx),
            HeaderEvent::RemoveAll => {
                use data::FilterType as F;
                self.update_search_params(
                    &[
                        Update::Strings(F::Platforms, vec![]),
                        Update::Strings(F::Genres, vec![]),
                        Update::Tags(vec![]),
                        Update::Strings(F::Publishers, vec![]),
                        Update::Strings(F::Developers, vec![]),
                        Update::Strings(F::DownloadSourceIds, vec![]),
                    ],
                    cx,
                );
                restore_header_focus(header::CLEAR_FILTERS_ID, header::FILTERS_BUTTON_ID, window);
            }
            HeaderEvent::OpenFilters => self.open_filters(),
        }
    }

    /// Removes an active filter: the next chip (or the one before, "+N",
    /// "Clear all", Filters) takes the focus.
    fn remove_filter(
        &mut self,
        item: header::FilterItem,
        index: usize,
        window: &mut Window,
        cx: &mut Context<BigPicture>,
    ) {
        use data::FilterType as F;
        let source = header::chip_focus_id(item.filter, &item.value);
        let filters = header::active_filters(&self.values, &self.meta);
        let next: Vec<header::FilterItem> = filters
            .into_iter()
            .filter(|f| !(f.filter == item.filter && f.value == item.value))
            .collect();
        // the next layout from the same measurements: the chips that were
        // visible stay visible
        let visible_ids: Vec<String> = self
            .header
            .ids
            .iter()
            .filter(|id| id.starts_with("catalogue-filter-chip:") && **id != source)
            .cloned()
            .collect();
        let target = visible_ids
            .get(index)
            .or_else(|| index.checked_sub(1).and_then(|i| visible_ids.get(i)))
            .cloned()
            .unwrap_or_else(|| {
                if next.len() > visible_ids.len() {
                    header::HIDDEN_FILTERS_BUTTON_ID.to_string()
                } else if !next.is_empty() {
                    header::CLEAR_FILTERS_ID.to_string()
                } else {
                    header::FILTERS_BUTTON_ID.to_string()
                }
            });
        let update = match item.filter {
            F::Tags => Update::Tags(
                self.values
                    .tags
                    .iter()
                    .copied()
                    .filter(|t| data::js_number(*t) != item.value)
                    .collect(),
            ),
            filter => Update::Strings(
                filter,
                self.values
                    .strings(filter)
                    .into_iter()
                    .filter(|v| *v != item.value)
                    .collect(),
            ),
        };
        self.update_search_params(&[update], cx);
        restore_header_focus(&source, &target, window);
    }

    /// The page for `/catalogue`.
    pub fn render(&mut self, window: &mut Window, cx: &mut Context<BigPicture>) -> AnyElement {
        crate::big_picture::pages::library::art::begin_frame();
        if !self.mounted {
            self.mount();
        }
        let viewport = window.viewport_size();
        let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
        self.page_size = data::page_size(vw);
        self.sync_key(cx);
        let suppressed = self.pointer_suppressed || self.restoring_frames > 0;

        // the sentinel: in view inside the scroll box. Its probe measures during
        // the frame, so a frame whose scroll offset or list moved asks for one
        // more to see where it landed.
        let seen = (f32::from(self.scroll.offset().y), self.search.edges.len());
        if self.sentinel_seen != Some(seen) {
            self.sentinel_seen = Some(seen);
            window.request_animation_frame();
        }
        if self.search.has_data
            && self.search.has_next_page()
            && !self.search.loading
            && !self.search.loading_more
            && self.search.error.is_none()
            && let Some(sentinel) = crate::big_picture::components::fx::bounds(SENTINEL_KEY)
        {
            // 640px beyond the viewport, but the scroll box (the window's height)
            // clips the sentinel first
            let top = f32::from(sentinel.origin.y);
            if top < vh && top + 1. > 0. {
                let this = self.this.clone();
                cx.defer(move |cx| {
                    let _ = this.update(cx, |root, cx| root.pages.catalogue.load_more(cx));
                });
            }
        }

        // Y opens the filters
        let mut actions = nav::ScreenActionSet::default();
        if !self.filters_open {
            let this = self.this.clone();
            actions.press.y = Some(ScreenActionDefinition::Handler(Handler::new(
                move |_, cx| {
                    let _ = this.update(cx, |root, cx| {
                        root.pages.catalogue.open_filters();
                        cx.notify();
                    });
                },
            )));
        }
        nav::screen_actions("catalogue-page", actions);

        // the content area (the window less the sidebar spacer), padded 64px on
        // the sides
        let page_w = (vw - 88.).max(1.);
        let inner_w = (page_w - 2. * theme::spacing(16.)).max(1.);
        let columns = if vw >= 1440. {
            4
        } else if vw >= 768. {
            2
        } else {
            1
        };
        let column_w = ((inner_w - COLUMN_GAP * (columns as f32 - 1.)) / columns as f32).max(0.);

        let first_row = self.first_row_ids(columns);
        let header_positions = header::positions(&self.header.ids);
        let above: Vec<Option<String>> = first_row
            .iter()
            .map(|id| {
                let position = header::positions(std::slice::from_ref(id));
                geometry::header_above(position.first(), &header_positions)
            })
            .collect();
        let columns = Columns {
            count: columns,
            width: column_w,
        };

        let this = self.this.clone();
        let content = nav::elements::in_scroll(SCROLL_ID, || {
            Group::horizontal(PAGE_REGION_ID).scope(|| {
                let on_event: header::OnEvent = {
                    let this = this.clone();
                    std::rc::Rc::new(move |event, window, cx| {
                        let _ = this.update(cx, |root, cx| {
                            root.pages.catalogue.header_event(event, window, cx);
                            cx.notify();
                        });
                    })
                };
                let header = header::render(
                    &mut self.header,
                    header::HeaderProps {
                        values: &self.values,
                        meta: &self.meta,
                        grid_ids: &first_row,
                        suppress_auto_scroll: suppressed,
                        on_event,
                    },
                    window,
                    cx,
                );
                let grid = self.render_grid(columns, above, suppressed, window);
                // the container (its top margin as the scrolled box's padding: GPUI's
                // scroll height leaves a child's margin out)
                div()
                    .pt(px(theme::spacing(18.)))
                    .child(nav::elements::region_probe(PAGE_REGION_ID))
                    .child(
                        div()
                            .relative()
                            .flex()
                            .flex_col()
                            .gap(px(theme::spacing(8.)))
                            .w(px(page_w))
                            .px(px(theme::spacing(16.)))
                            .py(px(theme::spacing(8.)))
                            .child(header)
                            .child(grid),
                    )
                    .into_any_element()
            })
        });
        self.render_filters_modal(window, cx);
        if self.restoring_frames > 0 {
            self.restoring_frames -= 1;
            window.request_animation_frame();
        }
        crate::big_picture::pages::library::art::end_frame(window);

        let wheel_this = self.this.clone();
        let down_this = self.this.clone();
        // the page, its top pulled up by the header's height; the scroll box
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
                    .child(
                        div()
                            .id("scroll-area-page")
                            .relative()
                            .size_full()
                            .child(nav::elements::scroll_probe(SCROLL_ID, &self.scroll))
                            .child(
                                div()
                                    .id("catalogue-results-page")
                                    .size_full()
                                    .bg(theme::background())
                                    .overflow_y_scroll()
                                    .track_scroll(&self.scroll)
                                    .on_scroll_wheel(move |_, _, cx| {
                                        let _ = wheel_this.update(cx, |root, cx| {
                                            root.pages.catalogue.pointer_scroll(cx)
                                        });
                                    })
                                    .capture_any_mouse_down(move |_, _, cx| {
                                        let _ = down_this.update(cx, |root, cx| {
                                            root.pages.catalogue.pointer_scroll(cx)
                                        });
                                    })
                                    .child(content),
                            ),
                    ),
            )
            .into_any_element()
    }

    /// The first row's item ids (cards, or the empty / error state).
    fn first_row_ids(&self, columns: usize) -> Vec<String> {
        let s = &self.search;
        let has_items = !s.edges.is_empty();
        if s.loading && !has_items {
            Vec::new()
        } else if s.error.is_some() && !has_items {
            vec![ERROR_STATE_ID.into()]
        } else if s.is_empty() {
            vec![EMPTY_STATE_ID.into()]
        } else {
            s.edges
                .iter()
                .take(columns)
                .map(|e| card_focus_id(&e.id))
                .collect()
        }
    }

    /// The results grid.
    fn render_grid(
        &mut self,
        columns: Columns,
        above: Vec<Option<String>>,
        suppressed: bool,
        window: &mut Window,
    ) -> AnyElement {
        // the cards are declared inside the grid's group
        Group::grid(GRID_REGION_ID)
            .scope(|| self.render_grid_cells(columns, above, suppressed, window))
    }

    fn grid_items(
        &mut self,
        ids: &[String],
        columns: usize,
        above: &[Option<String>],
    ) -> Rc<nav::Block> {
        let of = ItemsOf {
            count: ids.len(),
            columns,
            above: above.to_vec(),
        };
        if let Some((made_of, items)) = &self.grid_items
            && *made_of == of
        {
            return items.clone();
        }
        let items = nav::elements::block(GRID_REGION_ID, || {
            for (index, edge) in self.search.edges.iter().enumerate() {
                FocusItem::new(ids[index].clone())
                    .label(edge.title.clone())
                    .primary(open_game(edge))
                    .navigation_overrides(grid::card_overrides(ids, index, columns, above))
                    .mount();
            }
        });
        self.grid_items = Some((of, items.clone()));
        items
    }

    fn render_grid_cells(
        &mut self,
        columns: Columns,
        above: Vec<Option<String>>,
        suppressed: bool,
        window: &mut Window,
    ) -> AnyElement {
        let Columns {
            count,
            width: column_w,
        } = columns;
        let ids: Vec<String> = self
            .search
            .edges
            .iter()
            .map(|edge| card_focus_id(&edge.id))
            .collect();
        let full_rows = ids.len() / count;
        let items = self.grid_items(&ids, count, &above);
        let focused: Vec<usize> = [nav::current_focus_id(), self.restored_focus.clone()]
            .into_iter()
            .flatten()
            .filter_map(|id| items.position(&id))
            .map(|index| index / count)
            .collect();
        let plan = self.rows.plan(
            columns,
            full_rows,
            self.scroll.offset().y,
            f32::from(window.viewport_size().height),
            &focused,
            std::time::Instant::now(),
        );
        if !ids.is_empty() {
            nav::elements::declare_block(&items, self.rows.card_rects(&plan));
        }
        let scale = window.scale_factor();
        let s = &self.search;
        let has_items = !s.edges.is_empty();
        let mode = self.values.mode;
        let mut cells: Vec<AnyElement> = Vec::new();
        if s.loading && !has_items {
            for _ in 0..self.page_size {
                cells.push(card::skeleton_card(mode, column_w, window));
            }
        }
        let mut rows: Vec<AnyElement> = Vec::new();
        let mut skipped: Option<f32> = None;
        let spacer = |height: f32| div().flex_none().w_full().h(px(height)).into_any_element();
        let build = |index: usize, window: &mut Window| {
            let edge = &s.edges[index];
            let item_id = &ids[index];
            let open = open_game(edge);
            let card = art::in_list(false, || {
                card::CatalogueCard {
                    item_id,
                    game: edge,
                    width: column_w,
                    lit: nav::is_focused(item_id),
                    focus_visible: nav::is_focus_visible(item_id),
                    on_open: open.clone(),
                }
                .render(window)
            });
            FocusItem::new(item_id.clone())
                .label(edge.title.clone())
                .primary(open)
                .suppress_auto_scroll(suppressed)
                .navigation_overrides(grid::card_overrides(&ids, index, count, &above))
                .wrap(card)
                .into_any_element()
        };
        for (row, row_plan) in plan.rows.iter().enumerate() {
            let cards = row * count..(row + 1) * count;
            if *row_plan == RowPlan::Build {
                rows.extend(skipped.take().map(spacer));
                rows.push(
                    div()
                        .relative()
                        .flex()
                        .flex_row()
                        .items_start()
                        .gap(px(COLUMN_GAP))
                        .children(self.rows.row_probe(row))
                        .children(cards.map(|index| build(index, window)))
                        .into_any_element(),
                );
                continue;
            }
            if *row_plan == RowPlan::LoadAhead {
                art::in_list(true, || {
                    for edge in &s.edges[cards] {
                        card::load_ahead(edge, column_w, scale);
                    }
                });
            }
            let height = plan.height(row);
            skipped = Some(skipped.map_or(height, |above| above + ROW_GAP + height));
        }
        rows.extend(skipped.take().map(spacer));
        for index in full_rows * count..ids.len() {
            cells.push(build(index, window));
        }
        if s.loading_more {
            for _ in 0..self.page_size {
                cells.push(card::skeleton_card(mode, column_w, window));
            }
        }
        let status = |id: &'static str, text: SharedString| {
            let overrides = grid::card_overrides(&[id.to_string()], 0, 1, &above);
            FocusItem::new(id)
                .navigation_overrides(overrides)
                .wrap(
                    div()
                        .id(id)
                        .flex()
                        .items_center()
                        .w(px(column_w))
                        .min_h(px(theme::spacing(8.)))
                        .text_size(px(14.))
                        .line_height(theme::normal_line_height(14.))
                        .text_color(theme::text_secondary())
                        // a focused status shows the default focus ring
                        .when(nav::is_focus_visible(id), |mut d| {
                            d.style().focus_ring =
                                crate::components::focus::focus_ring(Default::default()).focus_ring;
                            d
                        })
                        .child(text),
                )
                .into_any_element()
        };
        if !s.loading && s.error.is_none() && s.is_empty() {
            cells.push(status(
                EMPTY_STATE_ID,
                crate::big_picture::components::exact("No results found"),
            ));
        }
        if !s.loading && s.error.is_some() && !has_items {
            cells.push(status(
                ERROR_STATE_ID,
                s.error.clone().unwrap_or_default().into(),
            ));
        }
        // full-width rows after the cells
        let mut wide: Vec<AnyElement> = Vec::new();
        if has_items && s.error.is_some() {
            wide.push(
                div()
                    .flex()
                    .items_center()
                    .w_full()
                    .min_h(px(theme::spacing(8.)))
                    .text_size(px(14.))
                    .line_height(theme::normal_line_height(14.))
                    .text_color(theme::text_secondary())
                    .child(s.error.clone().unwrap_or_default())
                    .into_any_element(),
            );
        }
        if has_items && s.has_next_page() {
            wide.push(
                div()
                    .relative()
                    .w_full()
                    .h(px(1.))
                    .child(crate::big_picture::components::fx::probe(SENTINEL_KEY))
                    .into_any_element(),
            );
        }

        // rows of n equal columns; gap 32px 16px
        let mut iter = cells.into_iter().peekable();
        while iter.peek().is_some() {
            let row: Vec<AnyElement> = iter.by_ref().take(count).collect();
            rows.push(
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(COLUMN_GAP))
                    .children(row)
                    .into_any_element(),
            );
        }
        rows.extend(wide);
        div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(ROW_GAP))
            .w_full()
            .child(nav::elements::region_probe(GRID_REGION_ID))
            .child(self.rows.origin_probe(&self.scroll))
            .children(rows)
            .into_any_element()
    }
}

/// Moves the header's focus from `source` to `target` after the next
/// frame, only while the source still has the focus.
fn restore_header_focus(source: &str, target: &str, window: &mut Window) {
    if nav::current_focus_id().as_deref() != Some(source) {
        return;
    }
    nav::request_focus_when_available(target, window);
}
