//! The game options' Customization tab: the asset tabs with their sliding
//! underline, the preview frame (pick a file, or restore the default), and
//! SteamGridDB artwork from the Hydra API, paged as the grid scrolls.
//!
//! A still picture (picked, dropped on the preview, or a static SteamGridDB
//! tile) goes through the crop (`components::image_crop`) at the tab's output
//! size; animated ones are applied as they are. A custom game has no
//! catalogue entry, so its artwork is searched by a title the user can change.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use gpui::{
    AnyElement, App, AppContext, Bounds, Entity, ExternalPaths, FontWeight, InteractiveElement,
    IntoElement, MotionDurationExt, ObjectFit, PaintQuad, ParentElement, Pixels, RenderImage,
    ScrollHandle, SharedString, StatefulInteractiveElement, Styled, StyledImage, Window, canvas,
    div, img, millis, point, prelude::*, px, svg,
};
use gpui_elements::editable_text::{EditableTextState, TextChanged};
use hydra_core::artwork::{self, ArtworkItem, AssetChange};
use hydra_db::keys;
use hydra_media::images::{self, Loader, Source};
use serde_json::{Map, Value};

use crate::anim_image::Picture;
use crate::app::{self, tr};
use crate::assets::icon;
use crate::components::text_field::{FieldTheme, text_field, text_state};
use crate::components::{ButtonTheme, button, image_crop, toast};
use crate::theme::{self, Tween, ease, ease_in_out, hex, white};
use crate::ui_thread;

/// Skeleton tiles while a tab's first page loads.
fn initial_skeletons(asset_type: &str) -> usize {
    match asset_type {
        "icon" => 28,
        "hero" => 8,
        _ => 12,
    }
}
const MORE_SKELETONS: usize = 4;

/// The file picker's image extensions.
const IMAGE_EXTENSIONS: [&str; 7] = ["jpg", "jpeg", "jfif", "png", "apng", "gif", "webp"];

/// The tile images fade in over 200ms.
const TILE_FADE_MS: f32 = 200.0;

/// The underline's motion, with a slight overshoot.
fn underline_ease(t: f32) -> f32 {
    theme::cubic_bezier(0.2, 0.9, 0.25, 1.05, t)
}

/// A tile's image: decoded (with the time it arrived) or failed.
enum TileImage {
    Loading,
    Ready(Arc<RenderImage>, Instant),
    Failed,
}

/// The title a custom game's artwork is searched by.
struct TitleSearch {
    field: Entity<EditableTextState>,
    searched: String,
    pending: Option<gpui::Task<()>>,
    _sub: gpui::Subscription,
}

const SEARCH_DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(500);

impl TitleSearch {
    fn new(title: &str, cx: &mut gpui::Context<Self>) -> Self {
        let field = text_state(cx);
        field.update(cx, |field, cx| field.emplace(title, cx));
        let sub = cx.subscribe(&field, |this: &mut Self, _, _: &TextChanged, cx| {
            // a new keystroke drops the search it replaces
            this.pending = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SEARCH_DEBOUNCE).await;
                let _ = this.update(cx, |this, cx| {
                    let title = this.field.read(cx).as_str().trim().to_string();
                    if title != this.searched {
                        this.searched = title;
                        cx.defer(reload);
                    }
                });
            }));
        });
        Self {
            field,
            searched: title.trim().to_string(),
            pending: None,
            _sub: sub,
        }
    }
}

struct State {
    shop: String,
    object_id: String,
    search: Option<Entity<TitleSearch>>,
    tab: &'static str,
    items: Vec<ArtworkItem>,
    page: usize,
    loading: bool,
    has_more: bool,
    failed: bool,
    /// The last page came from the API's stale cache.
    stale: bool,
    /// A file dragged over the preview box, and since when.
    drag_over: bool,
    drag_at: Option<Instant>,
    /// HYDRA_DEV_ASSET_DROP shows the drag without one
    dev_drag: bool,
    pending: Option<i64>,
    busy: bool,
    /// Shop defaults per asset type (icon, logo, hero, grid).
    defaults: [Option<String>; 4],
    images: HashMap<i64, TileImage>,
    /// The preview frame's picture (an animated one plays).
    preview: Option<Picture>,
    /// Images no longer shown, freed from the window's atlas on the next frame.
    evicted: Vec<Arc<RenderImage>>,
    /// The SteamGridDB pick for the open tab (read when it can change).
    selected: Option<i64>,
    has_preview: bool,
    preview_failed: bool,
    has_custom: bool,
    classics_warning: bool,
    skeleton_started: Instant,
    scroll: ScrollHandle,
    /// The tabs' and the row's bounds from the last frame (the underline).
    tab_bounds: [Option<Bounds<Pixels>>; 4],
    row_origin: Option<f32>,
    underline: Option<(Tween, Tween)>,
    /// The preview box's and the grid's widths from the last frame.
    box_width: f32,
    grid_width: f32,
}

impl Default for State {
    fn default() -> Self {
        Self {
            shop: String::new(),
            object_id: String::new(),
            search: None,
            tab: "icon",
            items: Vec::new(),
            page: 0,
            loading: false,
            has_more: false,
            failed: false,
            stale: false,
            drag_over: false,
            drag_at: None,
            dev_drag: false,
            pending: None,
            busy: false,
            defaults: Default::default(),
            images: HashMap::new(),
            preview: None,
            evicted: Vec::new(),
            selected: None,
            has_preview: false,
            preview_failed: false,
            has_custom: false,
            classics_warning: false,
            skeleton_started: Instant::now(),
            scroll: ScrollHandle::new(),
            tab_bounds: [None; 4],
            row_origin: None,
            underline: None,
            box_width: 548.0,
            grid_width: 548.0,
        }
    }
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

static GRID_REQUEST: AtomicU64 = AtomicU64::new(0);
static PREVIEW_REQUEST: AtomicU64 = AtomicU64::new(0);
static PREFETCH_GENERATION: AtomicU64 = AtomicU64::new(0);
static DECODED_GENERATION: AtomicU64 = AtomicU64::new(0);

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

fn t(key: &str) -> SharedString {
    tr(key)
}

fn type_index(asset_type: &str) -> usize {
    artwork::ASSET_TYPES
        .iter()
        .position(|t| *t == asset_type)
        .unwrap_or(0)
}

fn game_record(shop: &str, object_id: &str) -> Map<String, Value> {
    app::db()
        .get_in(keys::GAMES, &keys::game(shop, object_id))
        .unwrap_or_default()
}

fn signed_in() -> bool {
    app::api().is_logged_in()
}

fn subscriber(cx: &App) -> bool {
    app::session(cx).read(cx).has_subscription && signed_in()
}

/// Whether a change goes to the account from here. A custom game's artwork
/// goes with the game (`services::custom_games`).
fn uploads(shop: &str, cx: &App) -> bool {
    shop != "custom" && subscriber(cx)
}

/// A custom game's artwork is searched by title, which needs Hydra Cloud.
fn has_steamgriddb(shop: &str, cx: &App) -> bool {
    if shop == "custom" {
        subscriber(cx)
    } else {
        signed_in()
    }
}

fn refresh(cx: &mut App) {
    cx.refresh_windows();
}

/// The tab opened for a game: defaults from the stored shop assets, then the API's.
fn opened(shop: &str, object_id: &str, cx: &mut App) {
    with(|s| {
        s.shop = shop.to_string();
        s.object_id = object_id.to_string();
        s.tab = "icon";
        s.busy = false;
        s.pending = None;
        s.underline = None;
    });
    let custom = shop == "custom";
    let game = game_record(shop, object_id);
    let search = custom.then(|| {
        let title = game
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or_default();
        cx.new(|cx| TitleSearch::new(title, cx))
    });
    let text = |m: &Map<String, Value>, k: &str| {
        m.get(k)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    let stored: Map<String, Value> = app::db()
        .get_in(keys::GAME_SHOP_ASSETS, &keys::game(shop, object_id))
        .unwrap_or_default();
    // the defaults: the stored shop assets, else the library record
    let pick = |fields: &[&str]| {
        fields
            .iter()
            .find_map(|f| text(&stored, f).or_else(|| text(&game, f)))
    };
    let defaults = [
        pick(&["iconUrl"]),
        pick(&["logoImageUrl"]),
        pick(&["libraryHeroImageUrl"]),
        pick(&["coverImageUrl", "libraryImageUrl", "iconUrl"]),
    ];
    // a custom game has no artwork under the user's own
    let defaults = if custom { Default::default() } else { defaults };
    let launchbox_warning = shop == "launchbox" && !app::preference("classicsUseHeroLayout");
    with(|s| {
        s.search = search;
        s.defaults = defaults;
        s.classics_warning = launchbox_warning;
    });
    refresh_preview(cx);
    reload(cx);
    dev_drop(cx);
    // fresher defaults from the API's catalogue
    if !custom {
        let (db, api) = (app::db(), app::api());
        let (shop, object_id) = (shop.to_string(), object_id.to_string());
        ui_thread::spawn(
            "game-assets",
            {
                let (shop, object_id) = (shop.clone(), object_id.clone());
                move || {
                    crate::services::game_assets::get_game_assets(
                        &db, &api, &shop, &object_id, false,
                    )
                    .map(Value::Object)
                }
            },
            move |assets: Option<Value>, cx| {
                let Some(assets) = assets else { return };
                let field = |k: &str| {
                    assets
                        .get(k)
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                };
                if !with(|s| s.shop == shop && s.object_id == object_id) {
                    return;
                }
                with(|s| {
                    let d = &mut s.defaults;
                    d[0] = field("iconUrl").or(d[0].take());
                    d[1] = field("logoImageUrl").or(d[1].take());
                    d[2] = field("libraryHeroImageUrl").or(d[2].take());
                    d[3] = field("coverImageUrl")
                        .or_else(|| field("libraryImageUrl"))
                        .or(d[3].take());
                });
                refresh_preview(cx);
            },
        );
    }
}

/// The open tab's preview URL, and whether it has a custom asset.
fn refresh_preview(cx: &mut App) {
    let (shop, object_id, tab, defaults) = with(|s| {
        (
            s.shop.clone(),
            s.object_id.clone(),
            s.tab,
            s.defaults.clone(),
        )
    });
    if shop.is_empty() {
        return;
    }
    let db = app::db();
    let game = game_record(&shop, &object_id);
    let (url_field, _) = artwork::manual_fields(tab);
    let custom_url = if shop == "custom" {
        let selection = artwork::selection(&db, &shop, &object_id);
        artwork::custom_game_url(&game, selection.as_ref(), tab)
    } else {
        game.get(url_field)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    let selected = artwork::selected_id(&db, &shop, &object_id, tab);
    let has_custom = custom_url.is_some() || selected.is_some();
    // The picked SteamGridDB artwork shows like the library composes it.
    let selection_url = db
        .get_in::<Value>(keys::ARTWORK_SELECTION, &keys::game(&shop, &object_id))
        .and_then(|v| {
            v.get("selected")?
                .get(tab)?
                .get("url")?
                .as_str()
                .map(str::to_string)
        });
    let preview = custom_url
        .or(selection_url)
        .or_else(|| defaults[type_index(tab)].clone());
    let request = PREVIEW_REQUEST.fetch_add(1, Ordering::Relaxed) + 1;
    with(|s| {
        s.has_custom = has_custom;
        s.has_preview = preview.is_some();
        s.preview_failed = false;
        s.selected = selected;
        if let Some(Picture::Still(old)) = s.preview.take() {
            s.evicted.push(old);
        }
    });
    refresh(cx);
    let Some(url) = preview else { return };
    // The frame is at most 526px wide: decoded at twice that for HiDPI. A
    // GIF / animated WebP / APNG plays (it froze on its first frame).
    let fit = |img: ::image::DynamicImage| crate::anim_image::fit_width(img.into_rgba8(), 1100);
    crate::images::load_processed_animated_or(
        url,
        fit,
        move |image, cx| {
            if PREVIEW_REQUEST.load(Ordering::Relaxed) != request {
                return;
            }
            with(|s| {
                if let Some(Picture::Still(old)) = s.preview.replace(image) {
                    s.evicted.push(old);
                }
            });
            refresh(cx);
        },
        move |cx| {
            if PREVIEW_REQUEST.load(Ordering::Relaxed) != request {
                return;
            }
            with(|s| s.preview_failed = true);
            refresh(cx);
        },
    );
}

/// Starts the open tab over from its first page.
fn reload(cx: &mut App) {
    GRID_REQUEST.fetch_add(1, Ordering::Relaxed);
    with(|s| {
        s.items.clear();
        s.page = 0;
        s.has_more = true;
        s.failed = false;
        s.stale = false;
        s.loading = false;
        for (_, image) in s.images.drain() {
            if let TileImage::Ready(image, _) = image {
                s.evicted.push(image);
            }
        }
        s.scroll = ScrollHandle::new();
    });
    let (shop, search) = with(|s| (s.shop.clone(), s.search.clone()));
    let no_title = search.is_some_and(|search| search.read(cx).searched.is_empty());
    if no_title || !has_steamgriddb(&shop, cx) {
        with(|s| s.has_more = false);
        refresh(cx);
        return;
    }
    // prefetched when the game page loaded: shown at once (no fade), the
    // rest of the page's thumbnails load as before
    let (shop, object_id, tab) = with(|s| (s.shop.clone(), s.object_id.clone(), s.tab));
    let request = GRID_REQUEST.load(Ordering::Relaxed);
    if let Some(section) = prefetched_section(&shop, &object_id, tab) {
        let settled = Instant::now()
            .checked_sub(std::time::Duration::from_millis(TILE_FADE_MS as u64))
            .unwrap_or_else(Instant::now);
        with(|s| {
            s.items = section.items;
            s.has_more = section.has_more;
            // HYDRA_DEV_ARTWORK_STALE: as if the API's cache were stale
            s.stale = section.stale || std::env::var_os("HYDRA_DEV_ARTWORK_STALE").is_some();
            s.page = 1;
            for (id, image) in section.images {
                s.images.insert(id, TileImage::Ready(image, settled));
            }
        });
        load_tile_images(request);
    } else {
        load_page(0, cx);
    }
    refresh(cx);
}

fn load_page(page: usize, cx: &mut App) {
    let api = app::api();
    let (shop, object_id, tab) = with(|s| {
        s.loading = true;
        if s.items.is_empty() {
            s.skeleton_started = Instant::now();
        }
        (s.shop.clone(), s.object_id.clone(), s.tab)
    });
    let title = with(|s| s.search.clone()).map(|search| search.read(cx).searched.clone());
    let request = GRID_REQUEST.load(Ordering::Relaxed);
    refresh(cx);
    ui_thread::spawn(
        "artwork-page",
        move || match title {
            Some(title) => artwork::fetch_title_page(&api, &title, tab, page),
            None => artwork::fetch_page(&api, &shop, &object_id, tab, page),
        },
        move |result, cx| {
            if GRID_REQUEST.load(Ordering::Relaxed) != request {
                return;
            }
            match result {
                Ok(page_data) => with(|s| {
                    for item in page_data.items {
                        if !s.items.iter().any(|i| i.id == item.id) {
                            s.items.push(item);
                        }
                    }
                    s.has_more = page_data.has_more;
                    // HYDRA_DEV_ARTWORK_STALE: as if the API's cache were stale
                    s.stale =
                        page_data.stale || std::env::var_os("HYDRA_DEV_ARTWORK_STALE").is_some();
                    s.failed = false;
                    s.page = page + 1;
                }),
                Err(error) => {
                    log::error!("Failed to fetch game artwork: {error}");
                    with(|s| {
                        s.failed = true;
                        s.has_more = false;
                    });
                    toast::error(t("sidebar.steamgriddb_fetch_failed"), cx);
                }
            }
            with(|s| s.loading = false);
            load_tile_images(request);
            refresh(cx);
        },
    );
}

/// Thumbnails for the items that don't have one yet.
fn load_tile_images(request: u64) {
    let (shop, object_id, tab) = with(|s| (s.shop.clone(), s.object_id.clone(), s.tab));
    let jobs: Vec<(i64, String)> = with(|s| {
        let mut jobs = Vec::new();
        for item in &s.items {
            if s.images.contains_key(&item.id) {
                continue;
            }
            let url = item.display_source().to_string();
            // Video thumbnails (animated artwork): no frame decoder for grids yet.
            if artwork::is_video(&url) {
                s.images.insert(item.id, TileImage::Failed);
                continue;
            }
            s.images.insert(item.id, TileImage::Loading);
            jobs.push((item.id, url));
        }
        jobs
    });
    let jobs = without_decoding(jobs, &shop, &object_id, tab);
    fetch_thumbnails(
        jobs,
        ThumbnailBatch::Grid(request),
        move |id, image, cx| {
            let shown = with(|s| {
                if !matches!(s.images.get(&id), Some(TileImage::Loading) | None) {
                    return false;
                }
                s.images.insert(
                    id,
                    match image.clone() {
                        Some(image) => TileImage::Ready(image, Instant::now()),
                        None => TileImage::Failed,
                    },
                );
                true
            });
            if let Some(image) = image.filter(|_| shown) {
                PREFETCH.with(|p| {
                    let mut p = p.borrow_mut();
                    if p.shop == shop
                        && p.object_id == object_id
                        && let Some(section) = p.sections.get_mut(tab)
                    {
                        section.images.entry(id).or_insert(image);
                    }
                });
            }
            if shown {
                refresh(cx);
            }
        },
        |_| {},
    );
}

#[derive(Clone, Copy)]
enum ThumbnailBatch {
    Grid(u64),
    Download(u64),
    Decode(u64),
}

impl ThumbnailBatch {
    fn is_current(self) -> bool {
        match self {
            Self::Grid(request) => GRID_REQUEST.load(Ordering::Relaxed) == request,
            Self::Download(generation) | Self::Decode(generation) => {
                PREFETCH_GENERATION.load(Ordering::Relaxed) == generation
            }
        }
    }
}

/// Downloads and decodes `jobs` (id, url) on threads of their own:
/// SteamGridDB's CDN answers slowly (several seconds per image), so the grid
/// fetches many at once over one HTTP/2 connection. `each`
/// gets every picture (None: it failed) on the UI thread, and `done` runs
/// after the last one.
fn fetch_thumbnails(
    jobs: Vec<(i64, String)>,
    batch: ThumbnailBatch,
    each: impl Fn(i64, Option<Arc<RenderImage>>, &mut App) + Send + Sync + 'static,
    done: impl FnOnce(&mut App) + Send + 'static,
) {
    type Done = Box<dyn FnOnce(&mut App) + Send>;
    if jobs.is_empty() {
        ui_thread::invoke(move |cx| {
            if batch.is_current() {
                done(cx);
            }
        });
        return;
    }
    static LOADER: OnceLock<Loader> = OnceLock::new();
    let loader = LOADER.get_or_init(|| Loader::new(12));
    let width = (260.0 * app::scale()).ceil() as u32;
    let remaining = Arc::new(AtomicUsize::new(jobs.len()));
    let each = Arc::new(each);
    let done: Arc<Mutex<Option<Done>>> = Arc::new(Mutex::new(Some(Box::new(done))));
    for (id, url) in jobs {
        let (each, done, remaining) = (each.clone(), done.clone(), remaining.clone());
        let job = move |http: &reqwest::blocking::Client| {
            if !batch.is_current() {
                return;
            }
            let image = images::fetch_original(http, &Source::Url(url))
                .filter(|_| batch.is_current() && !matches!(batch, ThumbnailBatch::Download(_)))
                .and_then(|original| {
                    crate::images::render_processed(&original, move |image| {
                        let image = if image.width() > width {
                            hydra_anim::resize::resize(
                                &image,
                                width,
                                u32::MAX,
                                ::image::imageops::FilterType::CatmullRom,
                            )
                        } else {
                            image
                        };
                        image.into_rgba8()
                    })
                });
            ui_thread::invoke(move |cx| {
                if !batch.is_current() {
                    return;
                }
                if let Some(image) = &image {
                    crate::images::upload_ahead(image, crate::shell::main_window, cx);
                }
                each(id, image, cx);
                if remaining.fetch_sub(1, Ordering::Relaxed) == 1
                    && let Some(done) = done.lock().unwrap().take()
                {
                    done(cx);
                }
            });
        };
        match batch {
            ThumbnailBatch::Grid(_) => loader.run_first(job),
            ThumbnailBatch::Download(_) | ThumbnailBatch::Decode(_) => loader.run(job),
        }
    }
}

// ---- the prefetch -----------------------------------------------------------

/// Each tab's first screenful of SteamGridDB artwork (its skeleton count)
/// with the thumbnails, fetched tab after tab once the game page has
/// loaded: the Customization tab then opens on pictures instead of loading
/// tiles. The rest of a page still loads when its tab opens. Leaving the
/// game page drops it all.
#[derive(Default)]
struct Prefetch {
    shop: String,
    object_id: String,
    sections: HashMap<&'static str, Section>,
}

/// One tab's page 0, and the thumbnails fetched so far.
struct Section {
    items: Vec<ArtworkItem>,
    has_more: bool,
    stale: bool,
    images: HashMap<i64, Arc<RenderImage>>,
    downloaded: HashSet<i64>,
    decoding: HashSet<i64>,
}

/// The tabs, in their order.
const TABS: [&str; 4] = ["icon", "logo", "hero", "grid"];

thread_local! {
    static PREFETCH: RefCell<Prefetch> = RefCell::new(Prefetch::default());
}

/// The game page has loaded: fetch the tabs' artwork, one tab at a time.
pub(crate) fn prefetch(shop: &str, object_id: &str) {
    if shop == "custom" || !signed_in() {
        return;
    }
    let generation = PREFETCH.with(|p| {
        let mut p = p.borrow_mut();
        if p.shop == shop && p.object_id == object_id {
            return None;
        }
        let generation = PREFETCH_GENERATION.fetch_add(1, Ordering::Relaxed) + 1;
        p.shop = shop.to_string();
        p.object_id = object_id.to_string();
        p.sections.clear();
        Some(generation)
    });
    if let Some(generation) = generation {
        prefetch_tab(0, generation);
    }
}

/// Leaving the game page: the prefetched pictures leave the atlas.
pub(crate) fn release(window: &mut Window) {
    GRID_REQUEST.fetch_add(1, Ordering::Relaxed);
    PREVIEW_REQUEST.fetch_add(1, Ordering::Relaxed);
    let state = with(std::mem::take);
    let tiles = state.images.into_values().filter_map(|tile| match tile {
        TileImage::Ready(image, _) => Some(image),
        _ => None,
    });
    for image in tiles
        .chain(state.evicted)
        .chain(state.preview.map(|preview| preview.still()))
    {
        let _ = window.drop_image(image);
    }
    let sections = PREFETCH.with(|p| {
        let mut p = p.borrow_mut();
        PREFETCH_GENERATION.fetch_add(1, Ordering::Relaxed);
        p.shop.clear();
        p.object_id.clear();
        std::mem::take(&mut p.sections)
    });
    for section in sections.into_values() {
        for image in section.images.into_values() {
            let _ = window.drop_image(image);
        }
    }
}

fn prefetch_tab(index: usize, generation: u64) {
    let Some(&tab) = TABS.get(index) else {
        return;
    };
    let Some((shop, object_id)) = PREFETCH.with(|p| {
        let p = p.borrow();
        (PREFETCH_GENERATION.load(Ordering::Relaxed) == generation)
            .then(|| (p.shop.clone(), p.object_id.clone()))
    }) else {
        return;
    };
    let api = app::api();
    // behind the requests of what is on screen
    ui_thread::background(|| {
        ui_thread::spawn(
            "artwork-prefetch",
            move || artwork::fetch_page(&api, &shop, &object_id, tab, 0),
            move |result, _| {
                let page = match result {
                    Ok(page) => page,
                    Err(error) => {
                        log::warn!("artwork prefetch ({tab}): {error}");
                        prefetch_tab(index + 1, generation);
                        return;
                    }
                };
                let jobs: Vec<(i64, String)> = page
                    .items
                    .iter()
                    .map(|i| (i.id, i.display_source().to_string()))
                    .filter(|(_, url)| !artwork::is_video(url))
                    .take(initial_skeletons(tab))
                    .collect();
                let current = PREFETCH.with(|p| {
                    let mut p = p.borrow_mut();
                    if PREFETCH_GENERATION.load(Ordering::Relaxed) != generation {
                        return false;
                    }
                    p.sections.insert(
                        tab,
                        Section {
                            items: page.items,
                            has_more: page.has_more,
                            stale: page.stale,
                            images: HashMap::new(),
                            downloaded: HashSet::new(),
                            decoding: HashSet::new(),
                        },
                    );
                    true
                });
                if !current {
                    return;
                }
                let started = Instant::now();
                let count = jobs.len();
                fetch_thumbnails(
                    jobs,
                    ThumbnailBatch::Download(generation),
                    move |id, _, _| {
                        PREFETCH.with(|p| {
                            if let Some(section) = p.borrow_mut().sections.get_mut(tab) {
                                section.downloaded.insert(id);
                            }
                        });
                        if DECODED_GENERATION.load(Ordering::Relaxed) == generation {
                            decode_downloaded(tab, generation);
                        }
                    },
                    move |_| {
                        log::info!(
                            "artwork prefetch: {tab}, {count} thumbnails in {} ms",
                            started.elapsed().as_millis()
                        );
                        prefetch_tab(index + 1, generation)
                    },
                );
            },
        )
    });
}

pub(super) fn decode_prefetched(shop: &str, object_id: &str) {
    let is_prefetched = PREFETCH.with(|p| {
        let p = p.borrow();
        p.shop == shop && p.object_id == object_id
    });
    if !is_prefetched {
        return;
    }
    let generation = PREFETCH_GENERATION.load(Ordering::Relaxed);
    if DECODED_GENERATION.swap(generation, Ordering::Relaxed) == generation {
        return;
    }
    for tab in TABS {
        decode_downloaded(tab, generation);
    }
}

fn decode_downloaded(tab: &'static str, generation: u64) {
    let jobs = PREFETCH.with(|p| {
        let mut p = p.borrow_mut();
        let p = &mut *p;
        let section = p.sections.get_mut(tab)?;
        let downloaded = std::mem::take(&mut section.downloaded);
        let mut jobs = Vec::new();
        for item in &section.items {
            if !downloaded.contains(&item.id)
                || section.images.contains_key(&item.id)
                || has_tile(&p.shop, &p.object_id, tab, item.id)
            {
                continue;
            }
            section.decoding.insert(item.id);
            jobs.push((item.id, item.display_source().to_string()));
        }
        Some(jobs)
    });
    let Some(jobs) = jobs.filter(|jobs| !jobs.is_empty()) else {
        return;
    };
    fetch_thumbnails(
        jobs,
        ThumbnailBatch::Decode(generation),
        move |id, image, cx| {
            let game = PREFETCH.with(|p| {
                let mut p = p.borrow_mut();
                let section = p.sections.get_mut(tab)?;
                section.decoding.remove(&id);
                if let Some(image) = &image {
                    section.images.insert(id, image.clone());
                }
                Some((p.shop.clone(), p.object_id.clone()))
            });
            // the tab is open on it already: the tile fills in
            let shown = game.is_some_and(|(shop, object_id)| {
                with(|s| {
                    let open = s.shop == shop && s.object_id == object_id && s.tab == tab;
                    let waiting = matches!(s.images.get(&id), Some(TileImage::Loading));
                    open && waiting && {
                        let tile = match image {
                            Some(image) => TileImage::Ready(image, Instant::now()),
                            None => TileImage::Failed,
                        };
                        s.images.insert(id, tile);
                        true
                    }
                })
            });
            if shown {
                refresh(cx);
            }
        },
        |_| {},
    );
}

fn has_tile(shop: &str, object_id: &str, tab: &str, id: i64) -> bool {
    with(|s| {
        s.shop == shop && s.object_id == object_id && s.tab == tab && s.images.contains_key(&id)
    })
}

fn without_decoding(
    jobs: Vec<(i64, String)>,
    shop: &str,
    object_id: &str,
    tab: &str,
) -> Vec<(i64, String)> {
    PREFETCH.with(|p| {
        let p = p.borrow();
        let section = p
            .sections
            .get(tab)
            .filter(|_| p.shop == shop && p.object_id == object_id);
        jobs.into_iter()
            .filter(|(id, _)| section.is_none_or(|section| !section.decoding.contains(id)))
            .collect()
    })
}

/// The open tab's prefetched page 0, if it is there.
fn prefetched_section(shop: &str, object_id: &str, tab: &str) -> Option<Section> {
    PREFETCH.with(|p| {
        let p = p.borrow();
        if p.shop != shop || p.object_id != object_id {
            return None;
        }
        p.sections.get(tab).map(|s| Section {
            items: s.items.clone(),
            has_more: s.has_more,
            stale: s.stale,
            images: s.images.clone(),
            downloaded: HashSet::new(),
            decoding: HashSet::new(),
        })
    })
}

/// The refresh button: the tab's prefetched page is stale too.
fn forget_prefetched(cx: &mut App) {
    let (shop, object_id, tab) = with(|s| (s.shop.clone(), s.object_id.clone(), s.tab));
    PREFETCH.with(|p| {
        let mut p = p.borrow_mut();
        if p.shop == shop && p.object_id == object_id {
            p.sections.remove(tab);
        }
    });
    reload(cx);
}

fn set_busy(busy: bool, cx: &mut App) {
    with(|s| s.busy = busy);
    refresh(cx);
}

#[derive(Clone)]
struct Target {
    shop: String,
    object_id: String,
    tab: &'static str,
}

impl Target {
    fn open() -> Self {
        with(|s| Self {
            shop: s.shop.clone(),
            object_id: s.object_id.clone(),
            tab: s.tab,
        })
    }

    fn is_open(&self) -> bool {
        with(|s| s.shop == self.shop && s.object_id == self.object_id && s.tab == self.tab)
    }

    fn settle(&self, cx: &mut App) {
        if self.is_open() {
            with(|s| s.pending = None);
            set_busy(false, cx);
        }
    }
}

fn select_tab(tab: &'static str, cx: &mut App) {
    if with(|s| s.busy || s.tab == tab) {
        return;
    }
    with(|s| s.tab = tab);
    refresh_preview(cx);
    reload(cx);
}

/// The frame: restore the default when a custom asset is set, else pick a file.
fn preview_clicked(cx: &mut App) {
    let (busy, has_custom) = with(|s| (s.busy, s.has_custom));
    if busy {
        return;
    }
    if has_custom {
        restore_default(cx);
    } else {
        select_file();
    }
}

/// Restore the default: the manual asset and the SteamGridDB pick go away.
fn restore_default(cx: &mut App) {
    let target = Target::open();
    let (shop, object_id, tab) = (target.shop.clone(), target.object_id.clone(), target.tab);
    let db = app::db();
    set_busy(true, cx);
    artwork::update_custom_asset(
        &db,
        &shop,
        &object_id,
        &AssetChange {
            asset_type: tab,
            url: None,
            original: None,
            artwork_id: None,
        },
    );
    artwork::set_selection(&db, &shop, &object_id, tab, None);
    if uploads(&shop, cx) {
        let api = app::api();
        std::thread::spawn(move || artwork::delete_cloud(&api, &shop, &object_id, tab));
    }
    finish(&target, t("sidebar.steamgriddb_artwork_reset"), cx);
}

/// Pick a local image, copied into the assets folder.
fn select_file() {
    let target = Target::open();
    let label = t("sidebar.edit_game_modal_image_filter").to_string();
    ui_thread::spawn(
        "pick-asset",
        move || {
            // HYDRA_DEV_PICK_FILE answers the dialog in scripted runs
            if let Some(path) = std::env::var_os("HYDRA_DEV_PICK_FILE") {
                return Some(PathBuf::from(path));
            }
            crate::services::file_dialog::FileDialog::new()
                .add_filter(&label, &IMAGE_EXTENSIONS)
                .pick_file()
        },
        move |picked: Option<PathBuf>, cx| {
            let Some(picked) = picked else { return };
            if !target.is_open() {
                return;
            }
            let display = picked.to_string_lossy().to_string();
            prepare_local(target, picked, display, false, cx);
        },
    );
}

/// The crop's output size per asset type.
fn output_size(asset_type: &str) -> (u32, u32) {
    match asset_type {
        "logo" => (640, 360),
        "hero" => (1920, 620),
        "grid" => (600, 900),
        _ => (256, 256),
    }
}

/// A local picture: an animated one is applied as it is (so is one whose
/// metadata can't be read); a still one opens the crop first.
fn prepare_local(target: Target, source: PathBuf, display: String, cleanup: bool, cx: &mut App) {
    set_busy(true, cx);
    ui_thread::spawn(
        "asset-metadata",
        {
            let source = source.clone();
            move || hydra_core::profile_image::metadata(&source).is_animated
        },
        move |animated, cx| {
            if animated {
                apply_file(&target, source.clone(), display, None, cx);
                if cleanup {
                    let _ = std::fs::remove_file(&source);
                }
            } else if target.is_open() {
                open_crop(target, source, display, cleanup, None, cx);
            } else if cleanup {
                let _ = std::fs::remove_file(&source);
            }
        },
    );
}

/// The crop modal at the tab's output size (the logo keeps the picture's
/// shape); Apply copies the crop like a picked file, the temporary files
/// go either way.
fn open_crop(
    target: Target,
    source: PathBuf,
    display: String,
    cleanup: bool,
    artwork_id: Option<i64>,
    cx: &mut App,
) {
    let tab = target.tab;
    with(|s| s.busy = true);
    let closed_source = source.clone();
    let applied_source = source.clone();
    let closed_target = target.clone();
    image_crop::open(
        image_crop::Request {
            path: source,
            output: output_size(tab),
            preserve_source_aspect: tab == "logo",
            max_frame_width: None,
            title: t(&format!("sidebar.edit_game_modal_{tab}")),
            description: Some(t("user_profile.crop_profile_image_description")),
            error_message: t("user_profile.image_process_failure"),
            max_bytes: None,
            too_large_message: SharedString::default(),
            dimensions_message: image_crop::dimensions_message(),
            unsupported_message: tr("user_profile.image_unsupported"),
            labels: image_crop::Labels::profile(),
            on_apply: Box::new(move |cropped, cx| {
                apply_file(&target, cropped.clone(), display, artwork_id, cx);
                let _ = std::fs::remove_file(&cropped);
                if cleanup {
                    let _ = std::fs::remove_file(&applied_source);
                }
            }),
            on_close: Box::new(move |cx| {
                if cleanup {
                    let _ = std::fs::remove_file(&closed_source);
                }
                closed_target.settle(cx);
            }),
        },
        cx,
    );
    refresh(cx);
}

/// A file dragged in or out: the zone lights up while a file is over it
/// (not while an asset flow runs).
fn set_drag_over(over: bool, cx: &mut App) {
    let changed = with(|s| {
        let over = over && !s.busy;
        if s.drag_over == over {
            return false;
        }
        s.drag_over = over;
        s.drag_at = Some(Instant::now());
        true
    });
    if changed {
        refresh(cx);
    }
}

/// A drop: the first file, an image by its extension, prepared like a
/// picked one.
fn dropped(path: Option<PathBuf>, cx: &mut App) {
    set_drag_over(false, cx);
    with(|s| s.dev_drag = false);
    if with(|s| s.busy) {
        return;
    }
    let Some(path) = path else { return };
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    if !IMAGE_EXTENSIONS.contains(&extension.as_str()) {
        toast::error(t("user_profile.image_process_failure"), cx);
        return;
    }
    let display = path.to_string_lossy().to_string();
    prepare_local(Target::open(), path, display, false, cx);
}

/// HYDRA_DEV_ASSET_DROP=<image>: the tab shows a file dragged over its
/// preview, then drops it (a real drag can't be scripted).
fn dev_drop(cx: &mut App) {
    thread_local! {
        static DONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    let Some(path) = std::env::var_os("HYDRA_DEV_ASSET_DROP") else {
        return;
    };
    if DONE.with(|d| d.replace(true)) {
        return;
    }
    let path = PathBuf::from(path);
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(std::time::Duration::from_millis(2500))
            .await;
        let _ = cx.update(|cx| {
            with(|s| s.dev_drag = true);
            set_drag_over(true, cx);
        });
        cx.background_executor()
            .timer(std::time::Duration::from_millis(2000))
            .await;
        let _ = cx.update(|cx| dropped(Some(path), cx));
    })
    .detach();
}

/// Applies a picture as it is: copy, store, sync.
fn apply_file(
    target: &Target,
    source: PathBuf,
    original: String,
    artwork_id: Option<i64>,
    cx: &mut App,
) {
    let (shop, object_id, tab) = (target.shop.clone(), target.object_id.clone(), target.tab);
    let Some(assets_dir) = hydra_db::paths::native_user_data().map(|d| d.join("Assets")) else {
        target.settle(cx);
        return;
    };
    let db = app::db();
    if target.is_open() {
        set_busy(true, cx);
    }
    let copied = match artwork::copy_custom_asset(&assets_dir, &source, tab) {
        Ok(path) => path,
        Err(error) => {
            log::error!("Failed to copy {tab}: {error}");
            toast::error(t("user_profile.image_process_failure"), cx);
            target.settle(cx);
            return;
        }
    };
    let url = format!("local:{}", copied.display());
    artwork::update_custom_asset(
        &db,
        &shop,
        &object_id,
        &AssetChange {
            asset_type: tab,
            url: Some(url.clone()),
            original: Some(original),
            artwork_id,
        },
    );
    if uploads(&shop, cx) {
        let api = app::api();
        std::thread::spawn(move || {
            let http = hydra_store::http_client();
            if let Err(error) = artwork::upload_cloud(&api, &http, &shop, &object_id, tab, &url) {
                log::error!("Failed to sync custom artwork upload: {error}");
            }
        });
    }
    finish(target, t("sidebar.steamgriddb_artwork_updated"), cx);
}

/// After a change: the preview, the grid's active tile, the library and the page.
fn finish(target: &Target, message: SharedString, cx: &mut App) {
    if target.is_open() {
        with(|s| {
            s.busy = false;
            s.pending = None;
        });
        refresh_preview(cx);
    }
    toast::success(message, cx);
    crate::shell::reload_library(cx);
}

/// A tile picked: animated artwork is selected as is; static artwork is
/// downloaded and cropped.
fn tile_clicked(id: i64, cx: &mut App) {
    let Some(item) = with(|s| s.items.iter().find(|i| i.id == id).cloned()) else {
        return;
    };
    if with(|s| s.busy) {
        return;
    }
    let target = Target::open();
    let (shop, object_id, tab) = (target.shop.clone(), target.object_id.clone(), target.tab);
    let url = item.renderable_url(tab).to_string();
    with(|s| s.pending = Some(item.id));
    set_busy(true, cx);
    if item.is_animated() {
        let db = app::db();
        artwork::set_selection(&db, &shop, &object_id, tab, Some((&url, item.id)));
        if uploads(&shop, cx) {
            let api = app::api();
            let url = url.clone();
            std::thread::spawn(move || {
                artwork::sync_steamgriddb(&api, &shop, &object_id, tab, &url);
            });
        }
        finish(&target, t("sidebar.steamgriddb_artwork_updated"), cx);
        return;
    }
    // downloaded into a temp file, then like a picked file.
    let id = item.id;
    ui_thread::spawn(
        "artwork-download",
        {
            let url = url.clone();
            move || {
                let http = hydra_store::http_client();
                http.get(&url)
                    .send()
                    .and_then(|r| r.error_for_status())
                    .and_then(|r| r.bytes())
                    .map_err(|error| error.to_string())
                    .and_then(|bytes| {
                        let ext = url
                            .split('?')
                            .next()
                            .and_then(|u| u.rsplit('.').next())
                            .filter(|e| e.len() <= 5)
                            .unwrap_or("png")
                            .to_string();
                        let path = std::env::temp_dir().join(format!("hydra-artwork-{id}.{ext}"));
                        std::fs::write(&path, &bytes)
                            .map(|_| path)
                            .map_err(|error| error.to_string())
                    })
            }
        },
        move |downloaded: Result<PathBuf, String>, cx| match downloaded {
            // the crop on the downloaded file (removed after it closes)
            Ok(path) if target.is_open() => {
                with(|s| s.pending = None);
                open_crop(target, path, url, true, Some(id), cx);
            }
            Ok(path) => {
                let _ = std::fs::remove_file(&path);
            }
            Err(error) => {
                log::error!("Failed to download the artwork: {error}");
                if target.is_open() {
                    target.settle(cx);
                    toast::error(t("user_profile.image_process_failure"), cx);
                }
            }
        },
    );
}

// ---------------------------------------------------------------- the view

/// The preview box's checkerboard: 8px squares of white .1 over #0d0d0d,
/// which a file dragged over turns into rgba(22, 177, 149, .1) (`active`
/// eases it).
fn paint_checker(bounds: Bounds<Pixels>, active: f32, window: &mut Window) {
    window.paint_quad(
        PaintQuad::new(bounds).background(theme::with_alpha(hex(0x0d0d0d), 1.0 - active)),
    );
    if active > 0.0 {
        window.paint_quad(PaintQuad::new(bounds).background(theme::rgba8(
            22,
            177,
            149,
            0.1 * active,
        )));
    }
    let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let light = white(0.1);
    let (cols, rows) = ((w / 8.0).ceil() as i32, (h / 8.0).ceil() as i32);
    for row in 0..rows {
        for col in 0..cols {
            if (row + col) % 2 != 0 {
                continue;
            }
            let x = col as f32 * 8.0;
            let y = row as f32 * 8.0;
            let quad = Bounds::new(
                point(bounds.origin.x + px(x), bounds.origin.y + px(y)),
                gpui::size(px(8.0f32.min(w - x)), px(8.0f32.min(h - y))),
            );
            window.paint_quad(PaintQuad::new(quad).background(light));
        }
    }
}

/// A tab: the label (muted when active, 200ms); its bounds feed the underline.
fn asset_tab(
    index: usize,
    tab: &'static str,
    label: SharedString,
    active: bool,
    busy: bool,
) -> AnyElement {
    div()
        .id(SharedString::from(format!("asset-tab-{tab}")))
        .relative()
        .px(px(16.))
        .py(px(8.))
        .text_size(px(theme::BODY_SIZE))
        .font_weight(FontWeight::MEDIUM)
        .text_color(hex(if active { theme::MUTED } else { theme::BODY }))
        .transitions(|t| t.text_color(millis(200).with_easing(ease)))
        .when(!busy, |d| d.cursor_pointer())
        .on_click(move |_, _, cx| select_tab(tab, cx))
        .child(label)
        .child(
            canvas(
                move |bounds, _, _| with(|s| s.tab_bounds[index] = Some(bounds)),
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        )
        .into_any_element()
}

/// The tab row with its border and the underline under the active tab.
fn tabs(active: &'static str, busy: bool, now: Instant, window: &mut Window) -> AnyElement {
    let labels = [
        ("icon", t("sidebar.edit_game_modal_icon")),
        ("logo", t("sidebar.edit_game_modal_logo")),
        ("hero", t("sidebar.edit_game_modal_hero")),
        ("grid", t("sidebar.edit_game_modal_grid")),
    ];
    // the underline follows the active tab's bounds from the last frame
    let underline = with(|s| {
        let origin = s.row_origin?;
        let bounds = s.tab_bounds[type_index(active)]?;
        let x = f32::from(bounds.origin.x) - origin;
        let w = f32::from(bounds.size.width);
        let (tx, tw) = s.underline.get_or_insert_with(|| {
            (
                Tween::new(x, 350.0, underline_ease),
                Tween::new(w, 350.0, underline_ease),
            )
        });
        tx.set(x, now);
        tw.set(w, now);
        Some((
            tx.value(now),
            tw.value(now),
            tx.running(now) || tw.running(now),
        ))
    });
    if underline.is_some_and(|u| u.2) || underline.is_none() {
        window.request_animation_frame();
    }
    div()
        .pb(px(12.))
        .child(
            div()
                .relative()
                .border_b_1()
                .border_color(white(0.1))
                .flex()
                .gap(px(8.))
                .child(
                    canvas(
                        |bounds, _, _| with(|s| s.row_origin = Some(f32::from(bounds.origin.x))),
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                )
                .children(
                    labels
                        .into_iter()
                        .enumerate()
                        .map(|(i, (tab, label))| asset_tab(i, tab, label, tab == active, busy)),
                )
                .children(underline.map(|(x, w, _)| {
                    div()
                        .absolute()
                        .left(px(x))
                        .bottom(px(-1.))
                        .w(px(w))
                        .h(px(2.))
                        .bg(hex(theme::MUTED))
                })),
        )
        .into_any_element()
}

/// The preview box: 220px, the checkerboard, the dashed frame centered
/// (pencil to pick a file, trash to restore).
fn preview_box(snapshot: &Snapshot) -> AnyElement {
    // the frame per asset type, 170px tall
    let frame_width: f32 = match snapshot.tab {
        "icon" => 170.0,
        "logo" => 302.22,
        "hero" => 526.45,
        _ => 113.33,
    };
    let inner_w = frame_width.min(snapshot.box_width - 40.0).max(1.0);
    let inner_h = inner_w * 170.0 / frame_width;
    let busy = snapshot.busy;
    let has_custom = snapshot.has_custom;
    let group = "asset-frame";
    let inner: AnyElement = if snapshot.has_preview {
        div()
            .absolute()
            .left(px(10.))
            .top(px(10.))
            .w(px(inner_w))
            .h(px(inner_h))
            .rounded(px(4.))
            .overflow_hidden()
            .children(snapshot.preview.clone().map(|image| {
                img(image)
                    .size_full()
                    .rounded(px(4.))
                    .object_fit(ObjectFit::Contain)
            }))
            // darkened to 0.65 brightness on hover
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .bg(theme::black(0.35))
                    .opacity(0.0)
                    .transitions(|t| t.opacity(millis(200).with_easing(ease_in_out)))
                    .when(!busy, |d| d.group_hover(group, |s| s.opacity(1.0))),
            )
            // the action overlay with the pencil / trash circle
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .bg(theme::black(0.22))
                    .opacity(0.0)
                    .transitions(|t| t.opacity(millis(200).with_easing(ease_in_out)))
                    .when(!busy, |d| d.group_hover(group, |s| s.opacity(1.0)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .size(px(40.))
                            .rounded_full()
                            .border_1()
                            .border_color(if has_custom {
                                theme::rgba8(225, 29, 72, 0.6)
                            } else {
                                white(0.16)
                            })
                            .bg(if has_custom {
                                theme::rgba8(225, 29, 72, 0.6)
                            } else {
                                theme::black(0.4)
                            })
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                svg()
                                    .path(icon(if has_custom { "trash-16" } else { "pencil" }))
                                    .size(px(20.))
                                    .text_color(hex(0xffffff)),
                            ),
                    ),
            )
            .into_any_element()
    } else {
        div()
            .absolute()
            .left(px(10.))
            .top(px(10.))
            .w(px(inner_w))
            .h(px(inner_h))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .child(
                svg()
                    .path(icon("image"))
                    .size(px(24.))
                    .text_color(theme::with_alpha(hex(theme::SUBTLE), 0.6)),
            )
            .child(
                div()
                    .text_center()
                    .text_size(px(theme::BODY_SIZE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(hex(theme::MUTED))
                    .child(t(&if has_custom {
                        format!("sidebar.edit_game_modal_{}_load_failed", snapshot.tab)
                    } else {
                        format!("sidebar.edit_game_modal_no_{}_asset", snapshot.tab)
                    })),
            )
            .child(
                div()
                    .text_center()
                    .text_size(px(theme::BODY_SIZE))
                    .text_color(hex(theme::SUBTLE))
                    .child(t(&if has_custom {
                        "sidebar.edit_game_modal_click_to_restore_default".to_string()
                    } else {
                        format!("sidebar.edit_game_modal_drop_{}_image_here", snapshot.tab)
                    })),
            )
            .when(has_custom, |d| {
                d.child(
                    div()
                        .absolute()
                        .top(px(6.))
                        .right(px(6.))
                        .size(px(32.))
                        .rounded_full()
                        .border_1()
                        .border_color(theme::rgba8(225, 29, 72, 0.6))
                        .bg(theme::rgba8(225, 29, 72, 0.6))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            svg()
                                .path(icon("trash-16"))
                                .size(px(16.))
                                .text_color(hex(0xffffff)),
                        ),
                )
            })
            .into_any_element()
    };
    let frame = div()
        .id("asset-preview-frame")
        .group(group)
        .relative()
        .w(px(inner_w + 20.))
        .h(px(inner_h + 20.))
        .rounded(px(8.))
        .when(!busy, |d| d.cursor_pointer())
        .on_click(|_, _, cx| preview_clicked(cx))
        // box-shadow: 0 0 0 2px rgba(255,255,255,.18) on hover
        .child(
            div()
                .absolute()
                .top(px(-2.))
                .left(px(-2.))
                .w(px(inner_w + 24.))
                .h(px(inner_h + 24.))
                .rounded(px(10.))
                .border_2()
                .border_color(white(0.0))
                .transitions(|t| t.border_color(millis(200).with_easing(ease)))
                .when(!busy, |d| {
                    d.group_hover(group, |s| s.border_color(white(0.18)))
                }),
        )
        // the 2px dashed border
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(8.))
                .border_2()
                .border_dashed()
                .border_color(white(0.5))
                .transitions(|t| t.border_color(millis(200).with_easing(ease)))
                .when(!busy, |d| {
                    d.group_hover(group, |s| s.border_color(white(0.9)))
                }),
        )
        .child(inner);
    // a file over the zone, eased over 0.2s: the teal border, the teal tint
    // under the checker, scale(1.02) and the teal glow
    let a = snapshot.drag_t;
    let mix = |from: gpui::Rgba, to: gpui::Rgba| theme::mix(from, to, a);
    let has_preview = snapshot.has_preview;
    let tab = snapshot.tab;
    let zone = div()
        .id("asset-drop-zone")
        .relative()
        .h(px(220.))
        .rounded(px(6.))
        .border_1()
        .border_color(mix(white(0.04), hex(theme::BRAND_TEAL)))
        .when(a > 0.0, |d| {
            d.shadow(vec![
                gpui::BoxShadow::new(px(0.), px(4.), theme::rgba8(22, 177, 149, 0.3 * a))
                    .blur_radius(px(12.)),
            ])
        })
        .overflow_hidden()
        .flex()
        .items_center()
        .justify_center()
        .on_drag_move::<ExternalPaths>(|ev, _, cx| {
            set_drag_over(ev.bounds.contains(&ev.event.position), cx);
        })
        .on_drop(|paths: &ExternalPaths, _, cx| {
            dropped(paths.paths().first().cloned(), cx);
        })
        .child(
            canvas(
                |bounds, _, _| with(|s| s.box_width = f32::from(bounds.size.width)),
                move |bounds, _, window, _| paint_checker(bounds, a, window),
            )
            .absolute()
            .inset_0(),
        )
        .child(frame)
        // the drop text over everything
        .when(snapshot.drag_over, |d| {
            d.child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(8.))
                    .bg(theme::rgba8(16, 130, 108, 0.92))
                    .backdrop_blur(px(2.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(theme::BODY_SIZE))
                    .text_color(hex(0xffffff))
                    .child(t(&if has_preview {
                        format!("sidebar.edit_game_modal_drop_to_replace_{tab}")
                    } else {
                        format!("sidebar.edit_game_modal_drop_{tab}_image_here")
                    })),
            )
        });
    crate::components::grow::scaled(zone, 1.0 + 0.02 * a).into_any_element()
}

/// The SteamGridDB grid: columns per asset type, skeletons while a page
/// loads, the active pick outlined, a spinner on the one being applied;
/// near the end the next page loads.
fn artwork_grid(snapshot: &Snapshot, now: Instant, window: &mut Window) -> AnyElement {
    let tab = snapshot.tab;
    // per asset type: min column width, aspect ratio, max columns
    let (min_col, aspect) = match tab {
        "icon" => (72.0, 1.0),
        "grid" => (110.0, 1.5),
        "hero" => (220.0, 0.3229),
        _ => (140.0, 0.5625),
    };
    // 12px of padding on the right
    let content_w = (snapshot.grid_width - 12.0).max(1.0);
    let fit = (((content_w + 8.0) / (min_col + 8.0)).floor() as usize).max(1);
    let columns = if tab == "grid" { fit.min(4) } else { fit };
    let cell_w = (content_w - 8.0 * (columns as f32 - 1.0)) / columns as f32;
    let cell_h = cell_w * aspect;
    let count = snapshot.tiles.len();
    let rows = count.div_ceil(columns);
    // 20px of padding at the end
    let total_h = rows as f32 * (cell_h + 8.0) - 8.0 + 20.0;
    let height = total_h.min(320.0).max(0.0);
    let scroll = snapshot.scroll.clone();
    let offset = -f32::from(scroll.offset().y);
    let max_scroll = (total_h - height).max(0.0);
    // the grid scrolled near its end: the next page
    if max_scroll > 0.0 && offset >= max_scroll - cell_h - 8.0 {
        let next = with(|s| (!s.loading && s.has_more && !s.items.is_empty()).then_some(s.page));
        if let Some(page) = next {
            ui_thread::invoke(move |cx| load_page(page, cx));
        }
    }
    let busy = snapshot.busy;
    let started = snapshot.skeleton_started;
    let mut fading = false;
    let tiles = snapshot.tiles.iter().enumerate().map(|(i, tile)| {
        let x = (i % columns) as f32 * (cell_w + 8.0);
        let y = (i / columns) as f32 * (cell_h + 8.0);
        let mut cell = div()
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(cell_w))
            .h(px(cell_h));
        let Some(tile) = tile else {
            return cell
                .rounded(px(4.))
                .overflow_hidden()
                .child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, window, _| {
                            crate::components::skeleton::paint(
                                window,
                                bounds,
                                0.0,
                                started,
                                hex(0x2a2a2a),
                            )
                        },
                    )
                    .size_full(),
                )
                .into_any_element();
        };
        let group = SharedString::from(format!("artwork-tile-{}", tile.id));
        let settled = tile.image.is_some() || tile.failed;
        let clickable = settled && !tile.failed && !busy;
        let alpha = tile.image.as_ref().map(|(_, at)| {
            let p =
                (now.saturating_duration_since(*at).as_secs_f32() * 1000.0 / TILE_FADE_MS).min(1.0);
            if p < 1.0 {
                fading = true;
            }
            ease(p)
        });
        // the active tile: a 1px ring
        if tile.active {
            cell = cell.child(
                div()
                    .absolute()
                    .top(px(-1.))
                    .left(px(-1.))
                    .w(px(cell_w + 2.))
                    .h(px(cell_h + 2.))
                    .rounded(px(5.))
                    .border_1()
                    .border_color(hex(theme::SUBTLE)),
            );
        }
        let id = tile.id;
        let logo = tab == "logo";
        let body = div()
            .id(SharedString::from(format!("artwork-tile-body-{id}")))
            .group(group.clone())
            .size_full()
            .rounded(px(4.))
            .border_2()
            .border_color(if tile.active {
                hex(theme::SUBTLE)
            } else {
                white(0.02)
            })
            .bg(white(0.02))
            .overflow_hidden()
            .relative()
            .when(clickable, |d| d.cursor_pointer())
            .on_click(move |_, _, cx| {
                let ok = with(|s| !s.busy);
                if ok && clickable {
                    tile_clicked(id, cx);
                }
            })
            .when(!settled, |d| {
                d.child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, window, _| {
                            crate::components::skeleton::paint(
                                window,
                                bounds,
                                0.0,
                                started,
                                hex(0x2a2a2a),
                            )
                        },
                    )
                    .absolute()
                    .inset_0(),
                )
            })
            .children(tile.image.clone().map(|(image, _)| {
                div()
                    .absolute()
                    .inset(px(if logo { 8. } else { 0. }))
                    .opacity(alpha.unwrap_or(1.0))
                    .child(
                        img(image)
                            .size_full()
                            .rounded(px(if logo { 0. } else { 2. }))
                            .object_fit(if logo {
                                ObjectFit::Contain
                            } else {
                                ObjectFit::Cover
                            }),
                    )
            }))
            // the image darkened to 0.85 brightness on hover
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .bg(theme::black(0.15))
                    .opacity(0.0)
                    .transitions(|t| t.opacity(millis(150).with_easing(ease)))
                    .when(clickable, |d| {
                        d.group_hover(group.clone(), |s| s.opacity(1.0))
                    }),
            )
            .when(tile.pending, |d| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .bg(theme::black(0.45))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(crate::screenshot_ui::widgets::ring_spinner(window)),
                )
            });
        cell.child(body).into_any_element()
    });
    let tiles: Vec<AnyElement> = tiles.collect();
    if fading {
        window.request_animation_frame();
    }
    // the scrollbar: 6px, the track ending 20px above the bottom
    let scrollbar = (max_scroll > 0.0).then(|| {
        let track = height - 20.0;
        let thumb = track.min((height / total_h * track).max(24.0));
        let top = (offset / max_scroll).clamp(0.0, 1.0) * (track - thumb);
        div()
            .absolute()
            .right_0()
            .top(px(top))
            .w(px(6.))
            .h(px(thumb))
            .rounded_full()
            .bg(white(0.15))
    });
    div()
        .relative()
        .h(px(height))
        .child(
            canvas(
                |bounds, _, _| with(|s| s.grid_width = f32::from(bounds.size.width)),
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        )
        .child(
            div()
                .id("artwork-scroll")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&scroll)
                .child(
                    div()
                        .relative()
                        .w(px(content_w))
                        .h(px(total_h))
                        .children(tiles),
                ),
        )
        // the scroll shadow when scrolled
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .w(px(content_w))
                .h(px(20.))
                .bg(gpui::linear_gradient(
                    180.,
                    gpui::linear_color_stop(theme::black(0.5), 0.),
                    gpui::linear_color_stop(theme::black(0.0), 1.),
                ))
                .opacity(if offset > 0.0 { 1.0 } else { 0.0 })
                .transitions(|t| t.opacity(millis(200).with_easing(ease))),
        )
        .children(scrollbar)
        .into_any_element()
}

/// A tile to draw: None is a skeleton cell.
struct TileView {
    id: i64,
    image: Option<(Arc<RenderImage>, Instant)>,
    failed: bool,
    active: bool,
    pending: bool,
}

/// This frame's copy of the state.
struct Snapshot {
    tab: &'static str,
    busy: bool,
    has_preview: bool,
    has_custom: bool,
    preview: Option<Picture>,
    classics_warning: bool,
    tiles: Vec<Option<TileView>>,
    empty: bool,
    failed: bool,
    stale: bool,
    /// the drop zone: active, and its 0.2s ease toward it (0..1)
    drag_over: bool,
    drag_t: f32,
    skeleton_started: Instant,
    scroll: ScrollHandle,
    box_width: f32,
    grid_width: f32,
}

fn snapshot() -> Snapshot {
    with(|s| {
        let selected = s.selected;
        let mut tiles: Vec<Option<TileView>> = s
            .items
            .iter()
            .map(|item| {
                let (image, failed) = match s.images.get(&item.id) {
                    Some(TileImage::Ready(image, at)) => (Some((image.clone(), *at)), false),
                    Some(TileImage::Failed) => (None, true),
                    Some(TileImage::Loading) | None => (None, false),
                };
                Some(TileView {
                    id: item.id,
                    image,
                    failed,
                    active: selected == Some(item.id),
                    pending: s.pending == Some(item.id),
                })
            })
            .collect();
        if s.loading {
            let count = if s.items.is_empty() {
                initial_skeletons(s.tab)
            } else {
                MORE_SKELETONS
            };
            tiles.extend((0..count).map(|_| None));
        }
        Snapshot {
            tab: s.tab,
            busy: s.busy,
            has_preview: s.has_preview && !s.preview_failed,
            has_custom: s.has_custom,
            preview: s.preview.clone(),
            classics_warning: s.classics_warning && (s.tab == "hero" || s.tab == "logo"),
            empty: !s.loading && s.items.is_empty(),
            failed: s.failed,
            stale: s.stale,
            drag_over: s.drag_over,
            drag_t: s.drag_at.map_or(if s.drag_over { 1.0 } else { 0.0 }, |at| {
                let p = (at.elapsed().as_secs_f32() / 0.2).min(1.0);
                ease(if s.drag_over { p } else { 1.0 - p })
            }),
            tiles,
            skeleton_started: s.skeleton_started,
            scroll: s.scroll.clone(),
            box_width: s.box_width,
            grid_width: s.grid_width,
        }
    })
}

/// The tab's panel in the options modal.
pub(crate) fn panel(
    shop: &str,
    object_id: &str,
    on_open_settings: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    if with(|s| s.shop != shop || s.object_id != object_id) {
        opened(shop, object_id, cx);
    }
    let now = Instant::now();
    // a file drag that ended elsewhere (or was cancelled) leaves the zone
    if with(|s| s.drag_over && !s.dev_drag) && !cx.has_active_drag() {
        with(|s| {
            s.drag_over = false;
            s.drag_at = Some(now);
        });
    }
    let snap = snapshot();
    if with(|s| s.drag_at.is_some_and(|at| at.elapsed().as_millis() < 220)) {
        window.request_animation_frame();
    }
    // the images no longer shown leave the atlas
    for image in with(|s| std::mem::take(&mut s.evicted)) {
        let _ = window.drop_image(image);
    }
    let custom = shop == "custom";
    let signed_in = signed_in();
    let subscription_notice = !app::session(cx).read(cx).has_subscription;
    let mut out = div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(tabs(snap.tab, snap.busy, now, window));
    // classics_hero_layout_warning (launchbox, hero/logo, classics layout)
    if snap.classics_warning {
        out = out.child(
            div()
                .p(px(13.))
                .rounded(px(8.))
                .border_1()
                .border_color(theme::rgba8(255, 193, 7, 0.3))
                .bg(theme::rgba8(255, 193, 7, 0.1))
                .flex()
                .items_center()
                .gap(px(12.))
                .child(
                    svg()
                        .path(icon("alert"))
                        .size(px(16.))
                        .flex_none()
                        .text_color(hex(theme::WARNING)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(theme::HINT_SIZE))
                        .text_color(hex(theme::BODY))
                        .child(t("sidebar.classics_hero_layout_warning")),
                )
                .child(
                    button("asset-classics-settings", ButtonTheme::Outline)
                        .label(t("sidebar.classics_hero_layout_open_settings"))
                        .on_click(move |_, window, cx| on_open_settings(window, cx)),
                ),
        );
    }
    out = out.child(preview_box(&snap));
    // .subscription-required-button (margin-top 8px)
    if subscription_notice {
        out = out.child(
            div().pt(px(8.)).flex().justify_center().child(
                div()
                    .id("asset-subscription")
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_center()
                    .cursor_pointer()
                    .text_size(px(theme::BODY_SIZE))
                    .text_color(hex(theme::WARNING))
                    .hover(|s| s.underline())
                    .on_click(|_, _, _| crate::hydra_cloud::show("customization"))
                    .child(
                        svg()
                            .path(icon("alert"))
                            .size(px(14.))
                            .flex_none()
                            .text_color(hex(theme::WARNING)),
                    )
                    .child(div().min_w_0().child(t("sidebar.custom_assets_not_sync"))),
            ),
        );
    }
    if !custom && !signed_in {
        out = out.child(
            div()
                .text_size(px(theme::HINT_SIZE))
                .text_color(theme::with_alpha(hex(theme::BODY), 0.7))
                .child(t("sidebar.steamgriddb_sign_in_required")),
        );
    }
    // the artwork section: margin-top 8px, gap 12px
    if has_steamgriddb(shop, cx) {
        let mut section = div().pt(px(8.)).flex().flex_col().gap(px(12.)).child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(
                    div()
                        .text_size(px(theme::HINT_SIZE))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(theme::BODY))
                        .child(t("sidebar.steamgriddb_section_title")),
                )
                .child(div().flex_1().mt(px(2.)).h(px(1.)).bg(white(0.1)))
                // the reload button: a stale cache or a failed page
                .when(snap.failed || snap.stale, |d| {
                    d.child(
                        button("asset-reload", ButtonTheme::Outline)
                            .label(t("sidebar.steamgriddb_refresh"))
                            .disabled(snap.busy)
                            .on_click(|_, _, cx| forget_prefetched(cx)),
                    )
                }),
        );
        if let Some(search) = with(|s| s.search.clone()) {
            section = section.child(text_field(
                "asset-title-search",
                &search.read(cx).field,
                t("sidebar.steamgriddb_search_placeholder"),
                FieldTheme::Primary,
            ));
        }
        // the stale cache's hint
        if snap.stale {
            section = section.child(
                div()
                    .text_size(px(theme::HINT_SIZE))
                    .text_color(theme::with_alpha(hex(theme::BODY), 0.7))
                    .child(t("sidebar.steamgriddb_stale_cache")),
            );
        }
        section = if snap.empty {
            section.child(
                div()
                    .text_size(px(theme::HINT_SIZE))
                    .text_color(theme::with_alpha(hex(theme::BODY), 0.7))
                    .child(t("sidebar.steamgriddb_no_results")),
            )
        } else {
            section.child(artwork_grid(&snap, now, window))
        };
        out = out.child(section);
    }
    if snap.tiles.iter().any(|t| t.is_none()) {
        // the skeletons' shimmer
        window.request_animation_frame();
    }
    out.into_any_element()
}
