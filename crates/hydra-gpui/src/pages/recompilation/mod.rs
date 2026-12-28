//! pages/recompilation: one native PC port of a classic (its hero, tabs and
//! sidebar), over hydra_emulators::recompilation.
//!
//! The ROM's download options (the download options modal, the install
//! modal's sources step) and its download progress are in `rom_sources.rs`.
//!
//! The README and the release notes are drawn by `markdown.rs`.
//!
//! The port's cloud saves (the controller and the hero widget) are in
//! `cloud.rs`.
//!
//! The reviews are the game page's section with the port's slug
//! (`reviews.rs`).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use gpui::{
    AnyElement, App, Bounds, Context, FontWeight, InteractiveElement, IntoElement,
    MotionDurationExt, ParentElement, Pixels, Render, RenderImage, ScrollWheelEvent, SharedString,
    StatefulInteractiveElement, Styled, WeakEntity, Window, canvas, div, img, linear_color_stop,
    linear_gradient, millis, prelude::*, px, svg,
};
use hydra_core::api::Options;
use hydra_emulators::recompilation::{self as recomp, Ctx, Event, Ref};
use hydra_emulators::recompilation_settings as recomp_settings;
use serde_json::Value;

use crate::app::{self, tr, tr_with};
use crate::assets::icon;
use crate::components::ScrollArea;
use crate::components::button::{ButtonTheme, button};
use crate::components::{dropdown, modal, toast};
use crate::nav::NavEvent;
use crate::theme::{self, ease, hex, white};
use crate::ui_thread;

mod cloud;
mod install;
pub(crate) mod markdown;
mod play_section;
mod preload;
mod release_rail;

pub use preload::preload_ports;
mod mods;
mod mods_manage;
mod reviews;
mod rom_sources;
mod settings_modal;

const GUTTER: f32 = 24.0;

fn t(key: &str) -> SharedString {
    tr(&format!("recompilation.{key}"))
}

fn tw(key: &str, args: &[(&str, hydra_i18n::Arg)]) -> SharedString {
    tr_with(&format!("recompilation.{key}"), args)
}

/// The downloads folder, read on the UI thread and kept for the workers.
static DOWNLOADS: Mutex<Option<PathBuf>> = Mutex::new(None);
/// The open page, for the recompilation events.
static LISTENING: OnceLock<()> = OnceLock::new();

thread_local! {
    static PAGE: std::cell::RefCell<Option<WeakEntity<RecompilationPage>>> = const { std::cell::RefCell::new(None) };
}

pub(crate) fn downloads_path() -> PathBuf {
    let path = crate::services::prefs::get()
        .get("downloadsPath")
        .and_then(Value::as_str)
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(crate::game::default_downloads_path()));
    *DOWNLOADS.lock().unwrap_or_else(|e| e.into_inner()) = Some(path.clone());
    path
}

fn downloads_on_worker() -> PathBuf {
    DOWNLOADS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .unwrap_or_default()
}

/// The handles the blocking recompilation calls need, read on the UI
/// thread and moved to the worker.
#[derive(Clone)]
struct Handles {
    db: Arc<hydra_db::Db>,
    api: Arc<hydra_core::api::HydraApi>,
}

fn handles() -> Handles {
    Handles {
        db: app::db(),
        api: app::api(),
    }
}

/// A recompilation call on a worker, with its Ctx.
fn with_ctx<R>(h: &Handles, f: impl FnOnce(&Ctx) -> R) -> R {
    let client = hydra_store::http_client();
    let downloads = downloads_on_worker();
    let temp = std::env::temp_dir();
    f(&Ctx {
        db: &h.db,
        api: &h.api,
        client: &client,
        downloads: &downloads,
        temp: &temp,
    })
}

/// At startup: the recompilation events (install and prepare progress,
/// sessions) go to the open page, and the ports' discs are reconciled.
pub fn install(_cx: &mut App) {
    if LISTENING.set(()).is_err() {
        return;
    }
    downloads_path();
    // "Apply PS4 update" finds the ports' game folders
    recomp::register_port_folders(app::db(), Box::new(downloads_path));
    recomp::set_listener(Box::new(|event| {
        ui_thread::invoke(move |cx| on_event(event, cx));
    }));
    let h = handles();
    std::thread::spawn(move || recomp::reconcile_discs(&h.db, &h.api, &downloads_path()));
    recomp::start_external_launch_watch(
        app::db(),
        app::core().api.clone(),
        Box::new(downloads_path),
    );
    hydra_core::library_actions::set_on_added(Box::new(|db, api, shop, object_id| {
        if shop == "launchbox" {
            recomp::link_ports_of_game(db, api, object_id);
        }
    }));
}

/// Launches a port's disc, on a worker (the classics launch path).
pub fn launch_disc(
    db: std::sync::Arc<hydra_db::Db>,
    api: std::sync::Arc<hydra_core::api::HydraApi>,
    object_id: &str,
    slug: &str,
) -> Result<hydra_emulators::launch::Launched, hydra_emulators::launch::LaunchError> {
    with_ctx(&Handles { db, api }, |ctx| {
        recomp::launch_disc(ctx, object_id, slug)
    })
    .map(|_| hydra_emulators::launch::Launched::Emulator)
}

/// Closes the port running this game (on a worker).
pub fn close_running(object_id: &str) -> bool {
    recomp::find_running(object_id).is_some_and(|r| recomp::close(&r))
}

/// App exit: the running port's playtime is saved.
pub fn shutdown() {
    recomp::save_playtime_on_quit(&app::db());
}

fn on_event(event: Event, cx: &mut App) {
    match &event {
        // the game page's PC versions tip goes once a port is installed
        Event::Install {
            slug,
            phase: "done",
            ..
        } => crate::game::port_tip::note_install_done(slug),
        Event::Session => crate::services::games::refresh_running(),
        Event::Library => crate::shell::reload_library(cx),
        Event::RomVersionWarning(name) => toast::warning(
            tw("rom_version_warning", &[("name", name.as_str().into())]),
            cx,
        ),
        // the game is older than the port requires
        Event::RomUpdateRequired { name, version } => toast::error(
            tw(
                "rom_update_required",
                &[
                    ("name", name.as_str().into()),
                    ("version", version.as_str().into()),
                ],
            ),
            cx,
        ),
        // the main window on `recompilation/...?openCloudSaveConflict=1`
        Event::CloudSaveConflict { object_id, slug } => {
            crate::big_picture::port_save_conflict(cx);
            crate::shell::navigate(
                format!("/recompilation/{object_id}/{slug}?openCloudSaveConflict=1"),
                cx,
            );
        }
        _ => {}
    }
    let page = PAGE.with(|p| p.borrow().clone()).and_then(|p| p.upgrade());
    if let Some(page) = page {
        page.update(cx, |p, cx| p.on_event(event, cx));
    }
}

/// The README's blocks.
struct Readme {
    blocks: Vec<markdown::Block>,
}

pub struct RecompilationPage {
    current: Option<Ref>,
    generation: u64,
    loaded: bool,
    not_found: bool,
    details: Option<Value>,
    releases: Vec<Value>,
    releases_loaded: bool,
    /// The releases answered (the no-build note waits for them).
    releases_ok: bool,
    /// The releases response, until they are applied (they no longer wait
    /// for the README).
    pending_releases: Option<Option<Value>>,
    /// The README response (the outer `None` until it arrives).
    readme_response: Option<Option<Value>>,
    /// Whether `readme_response` was parsed already (it is parsed again
    /// when the details or the releases change).
    readme_applied: bool,
    /// `?rom=1` (Some(false)) or `?rom=update` (Some(true)): the install
    /// modal opens once the page loaded.
    pending_open_rom: Option<bool>,
    /// The refresh replaced the cached details (the initial load must not
    /// put the cached ones back).
    details_refreshed: bool,
    readme: Option<Readme>,
    readme_unavailable: bool,
    /// The language the README was asked in (it is translated when there
    /// is a translation, so a language change asks again).
    readme_language: String,
    /// "Show full README" pressed
    readme_expanded: bool,
    /// the README's full height, measured as drawn
    readme_height: Rc<Cell<f32>>,
    readme_heights: Rc<RefCell<Vec<f32>>>,
    readme_box: Rc<Cell<Option<Bounds<Pixels>>>>,
    readme_cull_key: Option<(u32, usize)>,
    /// each release's notes, in `releases` order
    notes: Vec<Vec<markdown::Block>>,
    /// README and notes images by URL, and the ones asked for
    md_images: HashMap<String, markdown::Loaded>,
    md_requested: std::collections::HashSet<String>,
    state: recomp::InstallState,
    rom: recomp::RomState,
    /// The install's progress (downloading / extracting / uninstalling /
    /// identifying)
    progress: Option<(String, Option<u64>, Option<u64>)>,
    progress_revision: u64,
    uninstall_starting: bool,
    linking: bool,
    rom_version: Option<String>,
    launching: bool,
    preparing: bool,
    prepare_failed: bool,
    /// A preparation event came for this port; until then the install
    /// state's `is_preparing` counts
    prepare_known: bool,
    running: bool,
    tab: &'static str,
    release_index: usize,
    /// The Releases tab's rail (release_rail.rs)
    rail: release_rail::Rail,
    /// The window's focus (the cloud save status checks again)
    _activation: Option<gpui::Subscription>,
    icon: Option<Arc<RenderImage>>,
    backdrop: Option<Arc<RenderImage>>,
    /// Bumped by `load_images`, so the artwork of older details cannot win.
    images_generation: u64,
    /// The sidebar ROM row's cover (the base game's cover, library image or icon)
    rom_cover: Option<Arc<RenderImage>>,
    scroll: ScrollArea,
    viewport: Rc<Cell<Option<Bounds<Pixels>>>>,
    more_anchor: Rc<Cell<Option<Bounds<Pixels>>>>,
    started: Instant,
    progress_shown: theme::Tween,
    last_running: Option<SharedString>,
    install: Option<install::Install>,
    settings: Option<settings_modal::SettingsModal>,
    mods: mods::ModsTab,
    /// The base game's download options (the ROM sources panel).
    rom_sources: Option<rom_sources::RomSources>,
    /// The ROM's download (phase and progress).
    rom_download: rom_sources::RomDownload,
    /// The cloud save widget (`cloud.rs`).
    cloud: cloud::CloudSave,
    /// The reviews section (`reviews.rs`).
    reviews: reviews::Reviews,
    /// The sidebar's sections: open, the content's grid-row transition (0.3s
    /// ease) and the chevron's turn (0.2s ease), by key.
    sections: Vec<(&'static str, bool, theme::Tween, theme::Tween)>,
    /// Each section's content height, measured as drawn.
    section_heights: HashMap<&'static str, Rc<Cell<f32>>>,
}

impl gpui::EventEmitter<NavEvent> for RecompilationPage {}

impl RecompilationPage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        install(cx);
        PAGE.with(|p| *p.borrow_mut() = Some(cx.entity().downgrade()));
        cx.observe(&app::session(cx), |page: &mut Self, session, cx| {
            // the running games changed (the port started or stopped)
            let running = session.read(cx).running_game.as_ref().map(|g| g.0.clone());
            if running != page.last_running {
                page.last_running = running;
                if page.current.is_some() {
                    page.refresh_state(cx);
                }
            }
        })
        .detach();
        // the ROM's download: progress packets and the downloads list
        if let Some(downloads) = crate::services::downloads::state(cx) {
            cx.observe(&downloads, |page: &mut Self, _, cx| {
                page.update_rom_download(cx)
            })
            .detach();
        }
        RecompilationPage {
            current: None,
            generation: 0,
            loaded: false,
            not_found: false,
            details: None,
            releases: Vec::new(),
            releases_loaded: false,
            releases_ok: false,
            pending_releases: None,
            readme_response: None,
            readme_applied: false,
            pending_open_rom: None,
            details_refreshed: false,
            readme: None,
            readme_unavailable: false,
            readme_language: String::new(),
            readme_expanded: false,
            readme_height: Rc::new(Cell::new(0.0)),
            readme_heights: Rc::default(),
            readme_box: Rc::new(Cell::new(None)),
            readme_cull_key: None,
            notes: Vec::new(),
            md_images: HashMap::new(),
            md_requested: Default::default(),
            state: Default::default(),
            rom: Default::default(),
            progress: None,
            progress_revision: 0,
            uninstall_starting: false,
            linking: false,
            rom_version: None,
            launching: false,
            preparing: false,
            prepare_failed: false,
            prepare_known: false,
            running: false,
            tab: "about",
            release_index: 0,
            rail: Default::default(),
            _activation: None,
            icon: None,
            backdrop: None,
            images_generation: 0,
            rom_cover: None,
            scroll: ScrollArea::new(),
            viewport: Rc::new(Cell::new(None)),
            more_anchor: Rc::new(Cell::new(None)),
            started: Instant::now(),
            progress_shown: theme::Tween::new(0.0, 150.0, ease),
            last_running: None,
            install: None,
            settings: None,
            mods: Default::default(),
            rom_sources: None,
            rom_download: Default::default(),
            cloud: Default::default(),
            reviews: reviews::Reviews::new(cx),
            sections: ["play", "tested", "about"]
                .into_iter()
                .map(|k| {
                    (
                        k,
                        true,
                        theme::Tween::new(1.0, 300.0, ease),
                        theme::Tween::new(1.0, 200.0, ease),
                    )
                })
                .collect(),
            section_heights: HashMap::new(),
        }
    }

    /// /recompilation/:objectId/:slug (`?rom=1` asks for the ROM,
    /// `?rom=update` for the game update a port requires,
    /// `?openCloudSaveConflict=1` opens the cloud save conflict).
    pub fn open(
        &mut self,
        object_id: &str,
        slug: &str,
        open_rom: Option<&str>,
        open_cloud_conflict: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(r) = Ref::parse(object_id, slug) else {
            self.loaded = true;
            self.not_found = true;
            cx.notify();
            return;
        };
        downloads_path();
        if self.current.as_ref() != Some(&r) {
            self.details = None;
            self.releases.clear();
            self.readme = None;
            self.readme_expanded = false;
            self.readme_height.set(0.0);
            self.notes.clear();
            self.md_images.clear();
            self.md_requested.clear();
            self.progress = None;
            self.uninstall_starting = false;
            self.linking = false;
            self.running = false;
            // the install state is per slug: a new port starts without the
            // last one's state or preparation
            self.state = Default::default();
            self.rom = Default::default();
            self.preparing = false;
            self.prepare_failed = false;
            self.prepare_known = false;
            self.icon = None;
            self.backdrop = None;
            self.rom_cover = None;
            self.scroll.reset();
            self.rom_sources = None;
            self.rom_download = Default::default();
            self.rom_version = None;
            self.cloud.unmount();
            self.cloud.reset();
            self.settings = None;
        }
        if open_cloud_conflict {
            self.cloud.open_conflict();
        }
        self.current = Some(r.clone());
        self.generation += 1;
        let generation = self.generation;
        self.loaded = false;
        self.not_found = false;
        self.tab = dev_tab();
        self.reset_mods();
        self.release_index = 0;
        self.rail = Default::default();
        self.started = Instant::now();
        cx.notify();
        let api = app::api();
        let db = app::db();
        let language = app::i18n().language().to_string();
        self.readme_language = language.clone();
        self.releases_loaded = false;
        self.releases_ok = false;
        self.pending_releases = None;
        self.readme_response = None;
        self.readme_applied = false;
        self.pending_open_rom = match open_rom {
            Some("1") => Some(false),
            Some("update") => Some(true),
            _ => None,
        };
        self.details_refreshed = false;
        let base = preload::base(&r.object_id, &r.slug);
        let cached = preload::cached(&base);
        if let Some(c) = cached.as_ref().filter(|c| c.language == language) {
            self.pending_releases = Some(c.releases.clone());
            self.readme_response = Some(c.readme.clone());
        }
        let refresh = cached.is_some();
        let cached_details = cached.map(|c| c.details);
        let weak = cx.entity().downgrade();
        {
            let (api, base) = (api.clone(), base.clone());
            ui_thread::spawn(
                "recompilation-load",
                move || {
                    let details = match cached_details {
                        Some(details) => Ok(details),
                        None => preload::details(&api, &base),
                    };
                    let downloads = downloads_on_worker();
                    let h = handles();
                    with_ctx(&h, |ctx| recomp::refresh_linked(ctx, &r));
                    let state = recomp::install_state(&db, &r, &downloads);
                    let rom = recomp::rom_state(&db, &r, &downloads);
                    let running = recomp::is_running(&r);
                    let rom_version = rom_folder_version(&rom);
                    (details, state, rom, running, rom_version)
                },
                move |(details, state, rom, running, rom_version), cx| {
                    let _ = weak.update(cx, |page, cx| {
                        if page.generation != generation {
                            return;
                        }
                        page.loaded = true;
                        match details {
                            Ok(details) => {
                                // a refresh that landed first stays
                                if !page.details_refreshed {
                                    page.details = Some(details);
                                    page.readme_applied = false;
                                    page.load_images(cx);
                                }
                                page.state = state;
                                page.rom = rom;
                                page.rom_version = rom_version;
                                page.running = running;
                                page.update_rom_download(cx);
                                page.open_reviews(cx);
                                page.dev_open_rom_modal(cx);
                                page.open_dev_settings(cx);
                                page.apply_extras(cx);
                            }
                            Err(error) => {
                                log::error!("Failed to load recompilation: {error}");
                                page.not_found = true;
                            }
                        }
                        cx.notify();
                    });
                },
            );
        }
        // The releases (and `?rom=1`) do not wait for the README.
        let weak = cx.entity().downgrade();
        {
            let (api, base) = (api.clone(), base.clone());
            ui_thread::spawn(
                "recompilation-releases",
                move || preload::releases(&api, &base),
                move |releases, cx| {
                    let _ = weak.update(cx, |page, cx| {
                        if page.generation != generation {
                            return;
                        }
                        page.pending_releases = Some(releases);
                        page.apply_extras(cx);
                        cx.notify();
                    });
                },
            );
        }
        // A preloaded port draws from the cache and refreshes in the
        // background, so it never shows stale details.
        if refresh {
            let weak = cx.entity().downgrade();
            let (api, base) = (api.clone(), base.clone());
            ui_thread::spawn(
                "recompilation-details-refresh",
                move || preload::details(&api, &base),
                move |details, cx| {
                    let _ = weak.update(cx, |page, cx| {
                        if page.generation != generation {
                            return;
                        }
                        let Ok(details) = details else {
                            return;
                        };
                        page.details = Some(details);
                        page.details_refreshed = true;
                        page.readme_applied = false;
                        page.load_images(cx);
                        page.apply_extras(cx);
                        cx.notify();
                    });
                },
            );
        }
        let weak = cx.entity().downgrade();
        {
            let (api, base) = (api.clone(), base.clone());
            ui_thread::spawn(
                "recompilation-readme",
                move || preload::readme(&api, &base, language),
                move |readme, cx| {
                    let _ = weak.update(cx, |page, cx| {
                        if page.generation != generation {
                            return;
                        }
                        page.readme_response = Some(readme);
                        page.readme_applied = false;
                        page.apply_extras(cx);
                        cx.notify();
                    });
                },
            );
        }
    }

    fn apply_extras(&mut self, cx: &mut Context<Self>) {
        self.apply_releases(cx);
        self.apply_readme(cx);
        if self.loaded
            && self.details.is_some()
            && self.releases_loaded
            && let Some(on_update) = self.pending_open_rom.take()
        {
            // the parameters leave the URL (replacing the entry)
            let path = format!("/recompilation/{}/{}", self.object_id(), self.slug());
            cx.emit(NavEvent::Replace(path.into()));
            self.open_install_modal(on_update, cx);
        }
    }

    fn apply_releases(&mut self, cx: &mut Context<Self>) {
        let Some(releases) = self.pending_releases.take() else {
            return;
        };
        let first = !self.releases_loaded;
        self.releases_ok = releases.is_some();
        self.releases = releases
            .and_then(|r| r.get("releases").and_then(Value::as_array).cloned())
            .unwrap_or_default();
        if first || self.release_index >= self.releases.len() {
            self.release_index = self
                .releases
                .iter()
                .position(|r| r.get("isLatest").and_then(Value::as_bool) == Some(true))
                .unwrap_or(0);
        }
        self.releases_loaded = true;
        if let Some(details) = self.details.clone() {
            let readme = self.readme_response.clone();
            let base = self.readme_base(&details, readme.as_ref().and_then(Option::as_ref));
            self.parse_notes(&base);
        }
    }

    fn apply_readme(&mut self, cx: &mut Context<Self>) {
        if self.readme_applied {
            return;
        }
        let (Some(details), Some(readme)) = (self.details.clone(), self.readme_response.clone())
        else {
            return;
        };
        self.readme_applied = true;
        self.set_readme(&details, readme, cx);
    }

    pub fn close(&mut self) {
        self.generation += 1;
        self.settings = None;
        self.cloud.unmount();
        self.mods.images.clear();
        self.mods.requested.clear();
    }

    /// The README again in `language` (the UI language changed): it empties
    /// first.
    fn refetch_readme(&mut self, language: String, cx: &mut Context<Self>) {
        let (Some(r), Some(details)) = (self.current.clone(), self.details.clone()) else {
            return;
        };
        self.readme = None;
        self.readme_expanded = false;
        self.readme_height.set(0.0);
        let generation = self.generation;
        let api = app::api();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "recompilation-readme",
            {
                let language = language.clone();
                move || {
                    let base =
                        format!("/games/launchbox/{}/recompilations/{}", r.object_id, r.slug);
                    api.get(
                        &format!("{base}/readme"),
                        &[("language", language)],
                        Options::public(),
                    )
                    .map_err(|error| log::error!("Failed to load README: {error}"))
                    .ok()
                }
            },
            move |readme, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if page.generation != generation || page.readme_language != language {
                        return;
                    }
                    page.readme_response = Some(readme.clone());
                    page.readme_applied = true;
                    page.set_readme(&details, readme, cx);
                    cx.notify();
                });
            },
        );
    }

    /// The port's ROM state follows the library (a ROM linked or removed
    /// elsewhere).
    pub fn on_library_changed(&mut self, cx: &mut Context<Self>) {
        let Some(r) = self.current.clone() else {
            return;
        };
        if !self.loaded || self.details.is_none() {
            return;
        }
        let generation = self.generation;
        let db = app::db();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "recompilation-rom-state",
            move || recomp::rom_state(&db, &r, &downloads_on_worker()),
            move |rom, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if page.generation != generation {
                        return;
                    }
                    page.rom = rom;
                    page.update_rom_download(cx);
                    cx.notify();
                });
            },
        );
    }

    fn object_id(&self) -> String {
        self.current
            .as_ref()
            .map(|r| r.object_id.clone())
            .unwrap_or_default()
    }

    fn slug(&self) -> String {
        self.current
            .as_ref()
            .map(|r| r.slug.clone())
            .unwrap_or_default()
    }

    fn detail(&self, pointer: &str) -> String {
        self.details
            .as_ref()
            .and_then(|d| d.pointer(pointer))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    }

    fn load_images(&mut self, cx: &mut Context<Self>) {
        let generation = self.generation;
        self.images_generation += 1;
        let images_generation = self.images_generation;
        let icon_url = self.detail("/iconUrl");
        let hero = self.detail("/game/libraryHeroImageUrl");
        if !icon_url.is_empty() {
            let weak = cx.entity().downgrade();
            // HYDRA_DEV_RECOMPILATION_ICON_DELAY_MS=<ms>: the hero icon lands
            // that much later (screenshots of the page before it loads)
            let delay = std::env::var("HYDRA_DEV_RECOMPILATION_ICON_DELAY_MS")
                .ok()
                .and_then(|v| v.parse::<u64>().ok())
                .filter(|_| hydra_core::test_mode::account_writes_blocked());
            crate::images::load_square(icon_url, 72, cx, move |image, cx| {
                let land = move |cx: &mut gpui::App| {
                    let _ = weak.update(cx, |page, cx| {
                        if page.generation == generation
                            && page.images_generation == images_generation
                        {
                            page.icon = Some(image);
                            cx.notify();
                        }
                    });
                };
                match delay {
                    Some(ms) => cx
                        .spawn(async move |cx| {
                            cx.background_executor()
                                .timer(std::time::Duration::from_millis(ms))
                                .await;
                            let _ = cx.update(land);
                        })
                        .detach(),
                    None => land(cx),
                }
            });
        }
        // the sidebar ROM row's cover: coverImageUrl ?? libraryImageUrl ?? iconUrl
        let cover = [
            "/game/coverImageUrl",
            "/game/libraryImageUrl",
            "/game/iconUrl",
        ]
        .into_iter()
        .map(|p| self.detail(p))
        .find(|u| !u.is_empty());
        if let Some(cover) = cover {
            let weak = cx.entity().downgrade();
            crate::images::load_square(cover, 32, cx, move |image, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if page.generation == generation && page.images_generation == images_generation
                    {
                        page.rom_cover = Some(image);
                        cx.notify();
                    }
                });
            });
        }
        if !hero.is_empty() {
            // __hero-backdrop: blur(2px)
            let sigma = app::scale();
            let weak = cx.entity().downgrade();
            crate::images::load_processed(
                hero,
                move |img| {
                    let small = hydra_anim::resize::resize(
                        &img,
                        img.width() / 2,
                        img.height() / 2,
                        image::imageops::FilterType::Triangle,
                    );
                    small.blur(sigma).to_rgba8()
                },
                move |image, cx| {
                    let _ = weak.update(cx, |page, cx| {
                        if page.generation == generation
                            && page.images_generation == images_generation
                        {
                            page.backdrop = Some(image);
                            cx.notify();
                        }
                    });
                },
            );
        }
    }

    /// The README's base URLs, the README and every release's notes parsed,
    /// the README's images asked for.
    fn set_readme(&mut self, details: &Value, readme: Option<Value>, cx: &mut Context<Self>) {
        let base = self.readme_base(details, readme.as_ref());
        self.parse_notes(&base);
        // HYDRA_DEV_README=<file.md>: that markdown instead, for screenshots
        let dev =
            std::env::var_os("HYDRA_DEV_README").and_then(|p| std::fs::read_to_string(p).ok());
        let Some(source) = dev.as_deref().or_else(|| {
            readme
                .as_ref()
                .and_then(|r| r.get("markdown"))
                .and_then(Value::as_str)
        }) else {
            self.readme = None;
            self.readme_unavailable = true;
            return;
        };
        self.readme_unavailable = false;
        let blocks = markdown::parse(source, &base);
        let urls = markdown::image_urls(&blocks);
        self.readme_heights.borrow_mut().clear();
        self.readme_cull_key = None;
        self.readme = Some(Readme { blocks });
        self.request_md_images(urls, cx);
    }

    /// The repository and branch the README and the release notes are
    /// relative to.
    fn readme_base(&self, details: &Value, readme: Option<&Value>) -> markdown::Base {
        let repository = details
            .pointer("/repository/fullName")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let branch = readme
            .and_then(|r| r.get("defaultBranch"))
            .or_else(|| details.pointer("/repository/defaultBranch"))
            .and_then(Value::as_str)
            .unwrap_or("main");
        markdown::base_urls(repository, branch)
    }

    /// Each release's notes parsed.
    fn parse_notes(&mut self, base: &markdown::Base) {
        self.notes = self
            .releases
            .iter()
            .map(|r| {
                markdown::parse(
                    r.get("notesMarkdown")
                        .and_then(Value::as_str)
                        .unwrap_or_default(),
                    base,
                )
            })
            .collect();
    }

    /// The markdown images not asked for yet.
    fn request_md_images(&mut self, urls: Vec<String>, cx: &mut Context<Self>) {
        // Kept while the page shows the same port: opening it again (a new
        // generation) keeps `md_requested`, so a picture still loading then
        // (SpartanPort's 1.2 MB monogram) is never asked for again.
        let port = self.current.clone();
        for url in urls {
            if !self.md_requested.insert(url.clone()) {
                continue;
            }
            let weak = cx.entity().downgrade();
            let port = port.clone();
            markdown::load_image(url.clone(), move |image, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if page.current == port {
                        page.md_images.insert(url, image);
                        cx.notify();
                    }
                });
            });
        }
    }

    /// Reload the install and ROM state off the UI thread.
    fn refresh_state(&mut self, cx: &mut Context<Self>) {
        let Some(r) = self.current.clone() else {
            return;
        };
        let db = app::db();
        let generation = self.generation;
        let progress_revision = self.progress_revision;
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "recompilation-state",
            move || {
                let downloads = downloads_on_worker();
                let rom = recomp::rom_state(&db, &r, &downloads);
                let rom_version = rom_folder_version(&rom);
                (
                    recomp::install_state(&db, &r, &downloads),
                    rom,
                    recomp::is_running(&r),
                    rom_version,
                )
            },
            move |(state, rom, running, rom_version), cx| {
                let _ = weak.update(cx, |page, cx| {
                    if page.generation == generation {
                        // A PKG extracted in the background is saved as the
                        // chosen ROM when it ends: the modal picks it up.
                        if let Some(install) = page.install.as_mut() {
                            let seen = (rom.source.clone(), rom.rom_path.clone());
                            if install.seen_rom.as_ref() != Some(&seen) {
                                if rom.source.as_deref() == Some("file") && install.picked.is_none()
                                {
                                    install.picked = rom.rom_path.clone();
                                }
                                install.seen_rom = Some(seen);
                            }
                        }
                        if page.progress_revision == progress_revision {
                            page.progress = state
                                .progress
                                .map(|(phase, loaded, total)| (phase.to_string(), loaded, total));
                        }
                        page.state = state;
                        page.rom = rom;
                        page.rom_version = rom_version;
                        page.running = running;
                        cx.notify();
                    }
                });
            },
        );
    }

    fn open_dev_settings(&mut self, cx: &mut Context<Self>) {
        static OPENED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        let Some(mode) = std::env::var_os("HYDRA_DEV_RECOMP_SETTINGS") else {
            return;
        };
        if self.state.install_path.is_none()
            || OPENED.swap(true, std::sync::atomic::Ordering::Relaxed)
        {
            return;
        }
        if mode == "menu" {
            let weak = cx.entity().downgrade();
            cx.defer(move |cx| {
                let _ = weak.update(cx, |page, cx| page.open_more(cx));
            });
        } else {
            self.open_settings(cx);
        }
    }

    fn on_event(&mut self, event: Event, cx: &mut Context<Self>) {
        let slug = self.slug();
        match event {
            Event::Install {
                slug: s,
                phase,
                loaded,
                total,
                ..
            } if s == slug => {
                self.progress_revision += 1;
                self.progress = match phase {
                    "downloading" | "extracting" | "uninstalling" | "identifying" => {
                        Some((phase.to_string(), loaded, total))
                    }
                    _ => None,
                };
                if matches!(phase, "done" | "error" | "uninstalled" | "changed") {
                    self.refresh_state(cx);
                }
                cx.notify();
            }
            Event::Prepare {
                slug: s,
                phase,
                step,
                steps,
                title,
                percent,
            } if s == slug => {
                self.preparing = phase == "running";
                self.prepare_failed = phase == "error";
                self.prepare_known = true;
                if let Some(install) = self.install.as_mut() {
                    install.prepare = Some((
                        phase,
                        recomp::PrepareStep {
                            step,
                            steps,
                            title,
                            percent,
                        },
                    ));
                    if phase == "done" && install.step == "prepare" {
                        install.step = "done";
                    }
                }
                if phase == "done" {
                    self.refresh_state(cx);
                }
                if phase == "error" {
                    log::error!("Failed to prepare the recompilation ROM: {slug}");
                    toast::error(t("prepare_failed"), cx);
                }
                cx.notify();
            }
            Event::Session => self.refresh_state(cx),
            // the base game's playtime (the review gate) may have changed
            Event::Library => {
                self.refresh_review_playtime();
                cx.notify();
            }
            _ => {}
        }
    }

    /// The last preparation event, or before any, the install state's (a
    /// preparation started from the game page, say).
    fn is_preparing(&self) -> bool {
        self.preparing || (!self.prepare_known && self.state.is_preparing)
    }

    /// Install: the install modal from its location step.
    fn run_install(&mut self, cx: &mut Context<Self>) {
        self.open_install_modal(false, cx);
    }

    fn run_update(&mut self, cx: &mut Context<Self>) {
        let Some(r) = self.current.clone() else {
            return;
        };
        self.progress_revision += 1;
        self.progress = Some(("downloading".into(), Some(0), None));
        cx.notify();
        let weak = cx.entity().downgrade();
        let h = handles();
        ui_thread::spawn(
            "recompilation-install",
            {
                let r = r.clone();
                move || with_ctx(&h, |ctx| recomp::install(ctx, &r, None))
            },
            move |result, cx| {
                if !result.ok && result.reason.as_deref() != Some("already_installing") {
                    if result.reason.as_deref() != Some("running") {
                        log::error!(
                            "Failed to update recompilation: {}",
                            result.reason.as_deref().unwrap_or_default()
                        );
                    }
                    toast::error(t(install_error_key(result.reason.as_deref())), cx);
                }
                let _ = weak.update(cx, |page, cx| {
                    // the page may show another port by now
                    if page.current.as_ref() != Some(&r) {
                        return;
                    }
                    if !result.ok {
                        page.progress = None;
                    }
                    // the reply can come before the "running" event
                    if result.preparing {
                        page.preparing = true;
                        page.prepare_failed = false;
                        page.prepare_known = true;
                        page.choose_rom(cx);
                    }
                    page.refresh_state(cx);
                    cx.notify();
                });
            },
        );
    }

    fn run_play(&mut self, cx: &mut Context<Self>) {
        let Some(r) = self.current.clone() else {
            return;
        };
        self.launching = true;
        self.prepare_failed = false;
        cx.notify();
        let weak = cx.entity().downgrade();
        let h = handles();
        ui_thread::spawn(
            "recompilation-play",
            move || with_ctx(&h, |ctx| recomp::play(ctx, &r)),
            move |result, cx| {
                // a launch that is held or is already running isn't one
                let held = matches!(
                    result.reason.as_deref(),
                    Some("already_running" | "cloud_save_conflict" | "running")
                );
                if result.ok || !held {
                    crate::services::games::track_launch(
                        hydra_analytics::Shop::Launchbox,
                        result.ok,
                    );
                }
                let _ = weak.update(cx, |page, cx| {
                    page.launching = false;
                    match result.reason.as_deref() {
                        _ if result.ok => {}
                        Some("already_running") => toast::error(t("already_running"), cx),
                        Some("cloud_save_conflict" | "running") => {}
                        Some("rom_prepare_failed") if page.prepare_failed => {}
                        // the launch already said which update the game
                        // needs; its install modal's update step opens
                        Some("rom_update_required") => page.open_install_modal(true, cx),
                        Some("pkg_job_running") => {
                            toast::error(app::tr("game_details.ps4_pkg_busy"), cx)
                        }
                        Some("port_update_required") => {
                            toast::error(t("link_folder_update_first"), cx)
                        }
                        Some("folder_missing") => toast::error(
                            app::tr("game_details.recompilation_folder_missing_toast"),
                            cx,
                        ),
                        Some("program_missing") => toast::error(
                            app::tr("game_details.recompilation_program_missing_toast"),
                            cx,
                        ),
                        _ => {
                            log::error!(
                                "Failed to launch recompilation: {}",
                                result.reason.as_deref().unwrap_or_default()
                            );
                            toast::error(t("play_failed"), cx)
                        }
                    }
                    page.refresh_state(cx);
                });
            },
        );
    }

    fn close_game(&mut self, _cx: &mut Context<Self>) {
        let Some(r) = self.current.clone() else {
            return;
        };
        ui_thread::spawn(
            "recompilation-close",
            move || recomp::close(&r),
            |ok, cx| {
                if !ok {
                    log::error!("Failed to close the recompilation");
                    toast::error(t("close_failed"), cx);
                }
            },
        );
    }

    fn choose_rom(&mut self, cx: &mut Context<Self>) {
        self.open_install_modal(false, cx);
    }

    fn open_folder(&self) {
        if let Some(path) = &self.state.install_path {
            crate::game::reveal(Path::new(path));
        }
    }

    fn open_more(&mut self, cx: &mut Context<Self>) {
        let Some(anchor) = self.more_anchor.get() else {
            return;
        };
        let needs_rom = self.needs_rom();
        let busy = self.running || self.is_preparing();
        let mut items = Vec::new();
        if self.rom.handles_rom && !needs_rom {
            items.push(
                dropdown::Item::new("change-rom", t("change_rom"), "disc-3-16").disabled(busy),
            );
        }
        // Apply PS4 update: the port's game folder takes an update PKG
        if self.rom.is_folder && self.rom.rom_path.is_some() {
            let picking = crate::services::ps4_pkg::is_picking(
                "launchbox",
                &self.object_id(),
                hydra_emulators::ps4_pkg::actions::Accept::Update,
            );
            items.push(
                dropdown::Item::new(
                    "apply-ps4-update",
                    app::tr("game_details.apply_ps4_update"),
                    "sync-16",
                )
                .disabled(busy || picking),
            );
        }
        if recomp_settings::has_settings(&self.slug())
            || hydra_emulators::recompilation_mods::has_mods(&self.slug())
        {
            items.push(dropdown::Item::new("settings", t("settings"), "gear"));
        }
        items.push(dropdown::Item::new(
            "open-folder",
            t("open_folder"),
            "file-directory-16",
        ));
        items.push(dropdown::Item::new(
            "download-options",
            t("download_options"),
            "download-16",
        ));
        if self.state.linked {
            items.push(dropdown::Item::new("unlink", t("unlink"), "unlink").disabled(busy));
        }
        if !self.state.linked || self.state.installed_file_count > 0 {
            items.push(
                dropdown::Item::new("uninstall", t("uninstall"), "trash-16")
                    .danger()
                    .disabled(busy),
            );
        }
        let weak = cx.entity().downgrade();
        dropdown::show(
            items,
            anchor,
            dropdown::Align::End,
            move |id, _, cx| {
                let _ = weak.update(cx, |page, cx| match id {
                    "change-rom" => page.choose_rom(cx),
                    "settings" => page.open_settings(cx),
                    "apply-ps4-update" => page.apply_ps4_update(cx),
                    "open-folder" => page.open_folder(),
                    "download-options" => page.open_rom_download(cx),
                    "unlink" => page.confirm_unlink(cx),
                    _ => page.confirm_uninstall(cx),
                });
            },
            cx,
        );
    }

    /// An update PKG over the game folders, the port's among them; the ROM
    /// state again after.
    fn apply_ps4_update(&mut self, cx: &mut Context<Self>) {
        let weak = cx.entity().downgrade();
        crate::services::ps4_pkg::pick(
            "launchbox",
            &self.object_id(),
            hydra_emulators::ps4_pkg::actions::Accept::Update,
            move |cx| {
                let _ = weak.update(cx, |page, cx| page.refresh_state(cx));
            },
            None,
            cx,
        );
        cx.notify();
    }

    fn confirm_uninstall(&mut self, cx: &mut Context<Self>) {
        let name = self.detail("/name");
        let linked = self.state.linked;
        let weak = cx.entity().downgrade();
        modal::confirm(
            modal::Confirm::new(
                tw("uninstall_title", &[("name", name.as_str().into())]),
                t(if linked {
                    "uninstall_linked_description"
                } else {
                    "uninstall_description"
                }),
                t("uninstall"),
                t("cancel"),
                true,
                move |_, cx| {
                    let _ = weak.update(cx, |page, cx| page.run_remove(false, name, cx));
                },
            ),
            cx,
        );
    }

    fn confirm_unlink(&mut self, cx: &mut Context<Self>) {
        let name = self.detail("/name");
        let weak = cx.entity().downgrade();
        modal::confirm(
            modal::Confirm::new(
                tw("unlink_title", &[("name", name.as_str().into())]),
                t("unlink_description"),
                t("unlink"),
                t("cancel"),
                false,
                move |_, cx| {
                    let _ = weak.update(cx, |page, cx| page.run_remove(true, name, cx));
                },
            ),
            cx,
        );
    }

    fn run_remove(&mut self, unlink: bool, name: String, cx: &mut Context<Self>) {
        let Some(r) = self.current.clone() else {
            return;
        };
        if !unlink {
            self.uninstall_starting = true;
            cx.notify();
        }
        let db = app::db();
        let weak = cx.entity().downgrade();
        let removed = r.clone();
        ui_thread::spawn(
            "recompilation-uninstall",
            move || {
                let downloads = downloads_on_worker();
                if unlink {
                    recomp::unlink(&db, &r, &downloads)
                } else {
                    recomp::uninstall(&db, &r, &downloads)
                }
            },
            move |result, cx| {
                let name_arg = [("name", name.as_str().into())];
                if result.ok && result.folder_missing {
                    toast::success(tw("removed_folder_missing", &name_arg), cx);
                } else if result.ok {
                    let done = if unlink {
                        "unlink_done"
                    } else {
                        "uninstall_done"
                    };
                    toast::success(tw(done, &name_arg), cx);
                } else {
                    if !matches!(
                        result.reason.as_deref(),
                        Some("running" | "already_installing" | "not_installed" | "not_linked")
                    ) {
                        log::error!(
                            "Failed to remove recompilation: {}",
                            result.reason.as_deref().unwrap_or_default()
                        );
                    }
                    toast::error(
                        t(if unlink {
                            "unlink_failed"
                        } else {
                            "uninstall_failed"
                        }),
                        cx,
                    );
                }
                let _ = weak.update(cx, |page, cx| {
                    if page.current.as_ref() != Some(&removed) {
                        return;
                    }
                    page.uninstall_starting = false;
                    page.refresh_state(cx);
                });
            },
        );
    }

    fn run_link_folder(&mut self, cx: &mut Context<Self>) {
        let Some(r) = self.current.clone() else {
            return;
        };
        if self.linking {
            return;
        }
        self.linking = true;
        cx.notify();
        let parent = self.state.install_parent_path.clone();
        let title = t("link_folder_title").to_string();
        let warm = r.clone();
        std::thread::spawn(move || {
            let h = handles();
            with_ctx(&h, |ctx| recomp::warm_folder_check(ctx, &warm));
        });
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "recompilation-link-pick",
            move || {
                if let Some(path) = std::env::var_os("HYDRA_DEV_PICK_FILE") {
                    return Some(PathBuf::from(path));
                }
                let mut dialog = crate::services::file_dialog::FileDialog::new().set_title(&title);
                if !parent.is_empty() && Path::new(&parent).is_dir() {
                    dialog = dialog.set_directory(&parent);
                }
                dialog.pick_folder()
            },
            move |picked, cx| {
                let _ = weak.update(cx, |page, cx| match picked {
                    Some(picked) => page.link_folder(r, picked, false, cx),
                    None if page.current.as_ref() == Some(&r) => {
                        page.linking = false;
                        cx.notify();
                    }
                    None => {}
                });
            },
        );
    }

    fn link_folder(&mut self, r: Ref, picked: PathBuf, force: bool, cx: &mut Context<Self>) {
        if self.current.as_ref() == Some(&r) {
            self.linking = true;
            cx.notify();
        }
        let weak = cx.entity().downgrade();
        let h = handles();
        ui_thread::spawn(
            "recompilation-link",
            {
                let (r, picked) = (r.clone(), picked.clone());
                move || with_ctx(&h, |ctx| recomp::link_folder(ctx, &r, &picked, force))
            },
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if page.current.as_ref() != Some(&r) {
                        return;
                    }
                    page.linking = false;
                    page.refresh_state(cx);
                    if !result.ok && result.reason.as_deref() == Some("doesnt_look_right") {
                        page.confirm_unsure_folder(r, picked, cx);
                        return;
                    }
                    if !result.ok {
                        toast::error(t(install_error_key(result.reason.as_deref())), cx);
                        return;
                    }
                    toast::success(t("link_folder_done"), cx);
                    if page.rom.handles_rom {
                        page.open_install_modal(false, cx);
                    }
                });
            },
        );
    }

    fn confirm_unsure_folder(&mut self, r: Ref, picked: PathBuf, cx: &mut Context<Self>) {
        let weak = cx.entity().downgrade();
        modal::confirm(
            modal::Confirm::new(
                t("link_folder_unsure_title"),
                t("link_folder_unsure_description"),
                t("link_folder_use_anyway"),
                t("cancel"),
                false,
                move |_, cx| {
                    let _ = weak.update(cx, |page, cx| page.link_folder(r, picked, true, cx));
                },
            ),
            cx,
        );
    }

    fn needs_rom(&self) -> bool {
        self.rom.handles_rom && self.rom.rom_path.is_none() && !self.rom.is_ready
    }

    fn latest_asset(&self) -> Option<Value> {
        let latest = self
            .releases
            .iter()
            .find(|r| r.get("isLatest").and_then(Value::as_bool) == Some(true))
            .or(self.releases.first())?;
        // `HYDRA_DEV_RECOMPILATION_OS=<windows|linux|macos>`: the build for
        // that system instead (macos: none installs, for the no-build note)
        let os = std::env::var("HYDRA_DEV_RECOMPILATION_OS")
            .ok()
            .filter(|os| !os.is_empty())
            .unwrap_or_else(|| if cfg!(windows) { "windows" } else { "linux" }.into());
        let assets = latest.get("assets").and_then(Value::as_array)?;
        let target = |os: &str| {
            assets.iter().find(|a| {
                a.get("isInstallTarget").and_then(Value::as_bool) == Some(true)
                    && a.get("os").and_then(Value::as_str) == Some(os)
            })
        };
        target(os.as_str())
            .or_else(|| (os == "linux").then(|| target("windows")).flatten())
            .cloned()
    }

    fn is_proton_asset(&self) -> bool {
        cfg!(target_os = "linux")
            && self
                .latest_asset()
                .is_some_and(|a| a.get("os").and_then(Value::as_str) == Some("windows"))
    }

    /// The base game's playtime.
    fn playtime(&self) -> Option<SharedString> {
        let key = format!("launchbox:{}", self.object_id());
        let library = app::library();
        let group = library
            .iter()
            .find(|g| g.members.iter().any(|m| m.identity_key() == key))?;
        if self.running {
            return Some(tr("game_details.playing_now"));
        }
        let game = &group.game;
        let ms = game.displayed_play_time();
        let i18n = app::i18n();
        if game.str("lastTimePlayed").is_none() && ms <= 0.0 {
            return Some(tr_with(
                "game_details.not_played_yet",
                &[("title", game.title().into())],
            ));
        }
        let minutes = ms / 60_000.0;
        let amount = if minutes < 120.0 {
            i18n.t_with(
                "game_details.amount_minutes",
                &[("amount", format!("{minutes:.0}").into())],
            )
        } else {
            i18n.t_with(
                "game_details.amount_hours",
                &[("amount", i18n.format_number(minutes / 60.0).into())],
            )
        };
        Some(tr_with(
            "game_details.play_time",
            &[("amount", amount.into())],
        ))
    }
}

/// "v1.2" for numbered releases; tags like "beta-rc1" are shown as they
/// are.
pub(super) fn format_version(version: Option<&str>) -> String {
    match version {
        Some(v) if v.starts_with(|c: char| c.is_ascii_digit()) => format!("v{v}"),
        Some(v) => v.to_string(),
        None => String::new(),
    }
}

fn rom_folder_version(rom: &recomp::RomState) -> Option<String> {
    let path = rom.rom_path.clone().filter(|_| rom.is_folder)?;
    hydra_emulators::ps4_pkg::actions::folder_versions(std::slice::from_ref(&path))
        .remove(&path)
        .flatten()
}

fn install_error_key(reason: Option<&str>) -> &'static str {
    match reason {
        Some("running") => "install_running",
        Some("no_executable") => "install_no_executable",
        Some("install_folder_unwritable") => "install_folder_unwritable",
        Some("other_port") => "link_folder_other_port",
        Some("invalid_folder") => "link_folder_invalid",
        Some("shared_folder") => "link_folder_shared",
        _ => "install_failed",
    }
}

/// "Name (details)" -> (Name, details)
fn split_rom_requirement(requirement: Option<&str>) -> (Option<String>, Option<String>) {
    let Some(text) = requirement.filter(|t| !t.is_empty()) else {
        return (None, None);
    };
    // the last detail loses its " in <format>", every
    // detail its " image"
    let (Some(open), true) = (text.find(" ("), text.ends_with(')')) else {
        return (Some(text.to_string()), None);
    };
    let mut parts: Vec<String> = text[open + 2..text.len() - 1]
        .split(", ")
        .map(str::to_string)
        .collect();
    if let Some(last) = parts.last_mut()
        && let Some(at) = last.find(" in ")
    {
        last.truncate(at);
    }
    let details = parts.join(", ").replace(" image", "").trim().to_string();
    (
        Some(text[..open].to_string()),
        Some(details).filter(|d| !d.is_empty()),
    )
}

/// The path shortened to "…\parent\name".
fn short_path(full: &str) -> String {
    let separator = if full.contains('\\') { '\\' } else { '/' };
    let parts: Vec<&str> = full.split(['\\', '/']).filter(|p| !p.is_empty()).collect();
    let tail = &parts[parts.len().saturating_sub(2)..];
    format!("…{separator}{}", tail.join(&separator.to_string()))
}

/// The date, e.g. "Nov 8, 2026".
fn format_date(iso: &str) -> String {
    match hydra_core::library::parse_iso_millis(iso) {
        Some(ms) => hydra_i18n::date::format_date(app::i18n().language(), ms),
        None => iso.to_string(),
    }
}

/// A filled check, or a faint x.
fn status_dot(ok: bool) -> impl IntoElement {
    div()
        .size(px(18.))
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .map(|d| {
            if ok {
                d.bg(hex(theme::MUTED))
            } else {
                d.bg(white(0.08)).border_1().border_color(white(0.05))
            }
        })
        .child(
            svg()
                .path(icon(if ok { "check" } else { "x-12" }))
                .size(px(12.))
                .text_color(if ok {
                    hex(theme::DARK_BACKGROUND)
                } else {
                    hex(theme::SUBTLE)
                }),
        )
}

/// The tested medal (tier gradients) with a check unless untested.
pub fn tested_medal(level: &str, size: f32) -> AnyElement {
    let (light, base, dark) = match level {
        "platinum" => (0xd6fff6, 0x5ee6c8, 0x159c84),
        "gold" => (0xfff1c2, 0xf2c94c, 0xb7861f),
        "silver" => (0xffffff, 0xc9ced6, 0x848b97),
        "bronze" => (0xffd9bd, 0xd4895a, 0x8f4f2a),
        _ => (0x6b6e75, 0x4a4d54, 0x2e3036),
    };
    let inner = size * 17.5 / 24.0;
    let check: Arc<gpui::Image> = Arc::new(gpui::Image::from_bytes(
        gpui::ImageFormat::Svg,
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="M8.4 12.2l2.5 2.5 4.7-4.9" fill="none" stroke="rgba(0,0,0,0.72)" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>"#
        )
        .into_bytes(),
    ));
    div()
        .relative()
        .size(px(size))
        .flex_none()
        .rounded_full()
        .bg(linear_gradient(
            149.,
            linear_color_stop(hex(light), 0.),
            linear_color_stop(hex(dark), 1.),
        ))
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .size(px(inner))
                .rounded_full()
                .border(px((size * 0.75 / 24.0).max(0.5)))
                .border_color(theme::black(0.18))
                .bg(linear_gradient(
                    329.,
                    linear_color_stop(hex(light), 0.),
                    linear_color_stop(hex(base), 0.6),
                )),
        )
        .when(level != "untested", |d| {
            d.child(img(check).absolute().inset_0().size(px(size)))
        })
        .into_any_element()
}

impl RecompilationPage {
    /// A sidebar section (as the game page's): the 60px header with its
    /// chevron, a toggle over it (the hover fill, the press dimming the
    /// chevron and title), and the content that collapses with
    /// `grid-template-rows` 0.3s ease.
    fn side_section(
        &mut self,
        key: &'static str,
        title: SharedString,
        now: Instant,
        body: impl IntoElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (open, t, turn, running) = self
            .sections
            .iter()
            .find(|s| s.0 == key)
            .map(|s| {
                (
                    s.1,
                    s.2.value(now),
                    s.3.value(now),
                    s.2.running(now) || s.3.running(now),
                )
            })
            .unwrap_or((true, 1.0, 1.0, false));
        let height = self
            .section_heights
            .entry(key)
            .or_insert_with(|| Rc::new(Cell::new(0.0)))
            .clone();
        let full = height.get();
        let group: SharedString = format!("recomp-section-{key}").into();
        div()
            .relative()
            .rounded(px(12.))
            .border_1()
            .border_color(white(0.05))
            .bg(hex(theme::BACKGROUND))
            .shadow(vec![
                gpui::BoxShadow::new(px(0.), px(4.), theme::black(0.1)).blur_radius(px(12.)),
            ])
            .map(|d| {
                crate::custom_theme::apply::surface(
                    d,
                    crate::custom_theme::slot::SIDEBAR_SECTION,
                    12.,
                )
            })
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(
                div()
                    .id(SharedString::from(format!("recomp-section-header-{key}")))
                    .group(group.clone())
                    .h(px(60.))
                    .px(px(16.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .rounded_t(px(11.))
                    .when(!open && !running, |d| d.rounded_b(px(11.)))
                    .bg(white(0.0))
                    .relative()
                    .map(|d| {
                        crate::custom_theme::apply::boxed(
                            crate::custom_theme::apply::surface(
                                d,
                                crate::custom_theme::slot::SIDEBAR_SECTION_HEADER,
                                11.,
                            ),
                            crate::custom_theme::slot::SIDEBAR_SECTION_HEADER,
                            crate::custom_theme::apply::BoxProps::INNER_HEIGHT,
                        )
                    })
                    .transitions(|t| {
                        crate::custom_theme::apply::eased(
                            t.bg(millis(200).with_easing(ease)),
                            crate::custom_theme::slot::SIDEBAR_SECTION_HEADER,
                        )
                    })
                    .hover(|s| {
                        crate::custom_theme::apply::hover(
                            s.bg(white(0.1)),
                            crate::custom_theme::slot::SIDEBAR_SECTION_HEADER,
                        )
                    })
                    .cursor_pointer()
                    // .sidebar-section__toggle, a <button> over the header
                    .map(crate::components::focus::keyboard_button)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let now = Instant::now();
                        if let Some(s) = this.sections.iter_mut().find(|s| s.0 == key) {
                            s.1 = !s.1;
                            let to = if s.1 { 1.0 } else { 0.0 };
                            s.2.set(to, now);
                            s.3.set(to, now);
                        }
                        cx.notify();
                    }))
                    .child(
                        div()
                            .id(SharedString::from(format!("recomp-section-title-{key}")))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .map(|d| {
                                let slot = crate::custom_theme::slot::SIDEBAR_SECTION_BUTTON;
                                crate::custom_theme::apply::boxed(
                                    crate::custom_theme::apply::surface(d, slot, 0.),
                                    slot,
                                    crate::custom_theme::apply::BoxProps {
                                        width: true,
                                        ..crate::custom_theme::apply::BoxProps::INNER
                                    },
                                )
                            })
                            .transitions(|t| t.opacity(millis(200).with_easing(ease)))
                            .group_active(group.clone(), |s| s.opacity(theme::ACTIVE_OPACITY))
                            .child(
                                svg()
                                    .path(icon("chevron-down"))
                                    .size(px(16.))
                                    .text_color(hex(theme::MUTED))
                                    .with_transformation(gpui::Transformation::rotate(
                                        gpui::radians(std::f32::consts::PI * turn),
                                    )),
                            )
                            .child(
                                div()
                                    .text_size(px(theme::BODY_SIZE))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(theme::MUTED))
                                    .map(|d| {
                                        let d = crate::custom_theme::apply::text(
                                            d,
                                            crate::custom_theme::slot::SIDEBAR_SECTION_BUTTON,
                                        );
                                        crate::custom_theme::apply::text(
                                            d,
                                            crate::custom_theme::slot::SIDEBAR_SECTION_TITLE,
                                        )
                                    })
                                    .child(title),
                            ),
                    ),
            )
            .child(
                div()
                    .relative()
                    .rounded_b(px(11.))
                    .bg(hex(theme::DARK_BACKGROUND))
                    .map(|d| {
                        crate::custom_theme::apply::surface(
                            d,
                            crate::custom_theme::slot::SIDEBAR_SECTION_CONTENT,
                            11.,
                        )
                    })
                    .overflow_hidden()
                    .when(running || !open, |d| d.h(px(full * t)))
                    .child(
                        div().relative().child(body).child(
                            canvas(
                                move |b, _, _| height.set(f32::from(b.size.height)),
                                |_, _, _, _| {},
                            )
                            .absolute()
                            .inset_0(),
                        ),
                    ),
            )
            .into_any_element()
    }

    fn render_hero(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = self.detail("/name");
        let version = self.detail("/version");
        let downloading = self.progress.as_ref().is_some_and(|p| p.0 == "downloading");
        let extracting = self.progress.as_ref().is_some_and(|p| p.0 == "extracting")
            || (self.state.is_installing && !downloading);
        let installed = self.state.installed;
        let has_update = installed && self.state.version.as_deref() != Some(version.as_str());
        let needs_rom = self.needs_rom();
        let running = self.running;
        // the game's files are being written while a PS4 PKG extracts or
        // applies
        let pkg_job =
            crate::services::ps4_pkg::is_job_running_for("launchbox", &self.object_id(), cx);
        let busy_play = self.launching || self.is_preparing();
        let mut actions: Vec<AnyElement> = Vec::new();
        let phase = self.progress.as_ref().map(|p| p.0.as_str());
        let uninstalling =
            self.uninstall_starting || self.state.is_uninstalling || phase == Some("uninstalling");
        let phase_percent = |wanted: &str| match self.progress.as_ref() {
            Some((p, Some(l), Some(t))) if p == wanted && *t > 0 => {
                Some(((*l as f64 / *t as f64) * 100.0).round().min(100.0))
            }
            _ => None,
        };
        let rom_downloading = self.rom_download.phase.is_some() && !running;
        let hero_progress: Option<(SharedString, SharedString, f32, bool)> = if uninstalling {
            let percent = phase_percent("uninstalling");
            Some((
                match percent {
                    Some(p) => tw("uninstalling_percent", &[("percent", p.into())]),
                    None => t("uninstalling"),
                },
                SharedString::default(),
                percent.map_or(-1.0, |p| (p / 100.0) as f32),
                false,
            ))
        } else if downloading {
            let (loaded, total) = self.progress.as_ref().map_or((None, None), |p| (p.1, p.2));
            let percent = phase_percent("downloading").unwrap_or(0.0);
            let fmt = crate::data::format_bytes;
            let detail: SharedString = match (loaded, total) {
                (Some(l), Some(t)) => tw(
                    "size_of_total",
                    &[
                        ("loaded", fmt(l as f64).into()),
                        ("total", fmt(t as f64).into()),
                    ],
                ),
                _ => SharedString::default(),
            };
            Some((
                tw("downloading_percent", &[("percent", percent.into())]),
                detail,
                (percent / 100.0) as f32,
                false,
            ))
        } else if extracting {
            let percent = phase_percent("extracting");
            Some((
                match percent {
                    Some(p) => format!("{} · {}%", t("extracting"), p as u32).into(),
                    None => t("extracting"),
                },
                SharedString::default(),
                percent.map_or(-1.0, |p| (p / 100.0) as f32),
                false,
            ))
        } else if rom_downloading {
            let percent = self.rom_download.percent();
            Some((
                tw(
                    if self.rom_download.phase == Some("extracting") {
                        "rom_extracting_button"
                    } else {
                        "rom_downloading_button"
                    },
                    &[("percent", (percent as f64).into())],
                ),
                SharedString::default(),
                percent as f32 / 100.0,
                true,
            ))
        } else {
            None
        };
        // the cloud save widget, when there is one, before the primary action
        if !uninstalling {
            actions.extend(self.cloud.widget(now, window));
        }
        if let Some((label, detail, value, opens_install)) = hero_progress {
            if value >= 0.0 {
                self.progress_shown.set(value, now);
            }
            let shown = self.progress_shown.value(now);
            window.request_animation_frame();
            let bar = if value >= 0.0 {
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left_0()
                    .w(gpui::relative(shown.clamp(0.0, 1.0)))
            } else {
                // 1.1s ease-in-out sweep of a 35% bar
                let t = (self.started.elapsed().as_secs_f32() / 1.1).fract();
                let eased = if t < 0.5 {
                    2.0 * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(2) / 2.0
                };
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .w(gpui::relative(0.35))
                    .left(gpui::relative(0.35 * (-1.1 + 4.4 * eased)))
            };
            actions.push(
                div()
                    .id("recomp-hero-progress")
                    .when(opens_install, |d| {
                        d.cursor_pointer().on_click(
                            cx.listener(|page, _, _, cx| page.open_install_modal(false, cx)),
                        )
                    })
                    .min_w(px(260.))
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .flex()
                            .text_size(px(theme::HINT_SIZE))
                            .child(
                                div()
                                    .flex_1()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(theme::MUTED))
                                    .child(label),
                            )
                            .child(div().text_color(hex(0xc0c1c7)).child(detail)),
                    )
                    .child(
                        div()
                            .relative()
                            .h(px(6.))
                            .rounded(px(3.))
                            .bg(hex(0x323237))
                            .overflow_hidden()
                            .child(bar.rounded(px(3.)).bg(hex(theme::MUTED))),
                    )
                    .into_any_element(),
            );
        } else if !installed {
            let enabled = self.latest_asset().is_some();
            actions.push(
                button("recomp-install", ButtonTheme::Primary)
                    .glyph("download", 16.)
                    .label(t("install"))
                    .disabled(!enabled)
                    .on_click(cx.listener(|page, _, _, cx| page.run_install(cx)))
                    .into_any_element(),
            );
            let link = button("recomp-link-folder", ButtonTheme::Outline)
                .glyph("file-directory-16", 16.)
                .label(t("link_folder"))
                .disabled(
                    self.linking
                        || recomp::is_linking_folder(&self.slug())
                        || recomp::is_busy(&self.slug()),
                )
                .on_click(cx.listener(|page, _, _, cx| page.run_link_folder(cx)));
            actions.push(link.into_any_element());
        } else {
            if has_update && !running && !busy_play {
                actions.push(
                    button("recomp-update", ButtonTheme::Primary)
                        .glyph("sync-16", 16.)
                        .label(t("update"))
                        .on_click(cx.listener(|page, _, _, cx| page.run_update(cx)))
                        .into_any_element(),
                );
            }
            let secondary = if has_update {
                ButtonTheme::Outline
            } else {
                ButtonTheme::Primary
            };
            if needs_rom && !running {
                actions.push(
                    button("recomp-rom", secondary)
                        .glyph("disc-3-16", 16.)
                        .label(t("choose_rom"))
                        .on_click(cx.listener(|page, _, _, cx| page.choose_rom(cx)))
                        .into_any_element(),
                );
            }
            if running {
                actions.push(
                    // lucide's XCircle (size 16), not the octicon
                    button("recomp-close", ButtonTheme::Outline)
                        .glyph("lucide-circle-x-16", 16.)
                        .label(t("close"))
                        .on_click(cx.listener(|page, _, _, cx| page.close_game(cx)))
                        .into_any_element(),
                );
            }
            let needs_port_update = self.state.linked && !self.state.verified;
            if !running && !needs_rom && !needs_port_update {
                actions.push(
                    button("recomp-play", secondary)
                        .glyph("play", 16.)
                        .label(if self.is_preparing() {
                            t("prepare_title")
                        } else {
                            t("play")
                        })
                        .disabled(busy_play || pkg_job)
                        .on_click(cx.listener(|page, _, _, cx| page.run_play(cx)))
                        .into_any_element(),
                );
            }
            let anchor = self.more_anchor.clone();
            let more = button("recomp-more", ButtonTheme::Outline)
                .glyph("kebab-horizontal", 16.)
                .child(
                    canvas(move |b, _, _| anchor.set(Some(b)), |_, _, _, _| {})
                        .absolute()
                        .inset_0(),
                )
                .on_click(cx.listener(|page, _, _, cx| page.open_more(cx)))
                .relative()
                .w(px(40.))
                .px_0();
            actions.push(more.into_any_element());
        }
        let playtime = self.playtime();
        // the no-file note
        let shows_no_file_note = self.releases_ok
            && self.loaded
            && !installed
            && !downloading
            && !extracting
            && self.latest_asset().is_none();
        div()
            .relative()
            .overflow_hidden()
            .border_b_1()
            .border_color(theme::border())
            .children(self.backdrop.clone().map(|b| {
                img(b)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(gpui::ObjectFit::Cover)
                    .opacity(0.35)
            }))
            // linear-gradient(90deg, $dark-background 20%, rgba(13,13,13,.7))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .child(
                        div()
                            .h_full()
                            .w(gpui::relative(0.2))
                            .bg(hex(theme::DARK_BACKGROUND)),
                    )
                    .child(div().h_full().flex_1().bg(linear_gradient(
                        90.,
                        linear_color_stop(hex(theme::DARK_BACKGROUND), 0.),
                        linear_color_stop(theme::rgba8(13, 13, 13, 0.7), 1.),
                    ))),
            )
            .child(
                div()
                    .relative()
                    .p(px(GUTTER))
                    .flex()
                    .items_center()
                    .gap(px(20.))
                    // __hero-icon: a light backdrop (0.14) and a 1px border
                    // (0.08), so dark transparent icons stand out.
                    // With an `iconUrl`, the sized box is there from the URL
                    // on, the picture fills it once loaded (the title doesn't
                    // move when it lands)
                    .when(!self.detail("/iconUrl").is_empty(), |d| {
                        d.child(
                            div()
                                .size(px(72.))
                                .flex_none()
                                .rounded(px(12.))
                                .border_1()
                                .border_color(white(0.08))
                                .bg(white(0.14))
                                .overflow_hidden()
                                .children(
                                    self.icon
                                        .clone()
                                        .map(|i| crate::components::cover::cover_rounded(i, 11.0)),
                                ),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(240.))
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_size(px(28.))
                                    .line_height(px(34.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(theme::MUTED))
                                    .child(name),
                            )
                            .children(playtime.map(|p| {
                                div()
                                    .text_size(px(theme::SMALL_SIZE))
                                    .text_color(hex(theme::MUTED))
                                    .child(p)
                            })),
                    )
                    // __hero-actions: the buttons, then the note why this
                    // system has no build (once the releases answered)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_end()
                            .gap(px(8.))
                            .child(div().flex().items_center().gap(px(8.)).children(actions))
                            .when(shows_no_file_note, |d| {
                                d.child(
                                    div()
                                        .text_size(px(theme::SMALL_SIZE))
                                        .text_color(hex(theme::MUTED))
                                        .child(t("no_file_for_this_pc")),
                                )
                            }),
                    ),
            )
            .into_any_element()
    }

    fn render_tabs(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if hydra_emulators::recompilation_mods::has_mods(&self.slug()) {
            self.ensure_mods(cx);
        }
        let mut tabs: Vec<(&'static str, SharedString, usize)> = vec![("about", t("tab_about"), 0)];
        if self.has_mods_tab() {
            tabs.push(("mods", mods::mt("tab"), self.mods_count()));
        }
        tabs.push(("releases", t("tab_releases"), self.releases.len()));
        div()
            .pt(px(16.))
            .child(
                div()
                    .relative()
                    .flex()
                    .gap(px(8.))
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .bottom_0()
                            .h(px(1.))
                            .bg(white(0.1)),
                    )
                    .children(tabs.into_iter().map(|(id, label, count)| {
                        let active = self.tab == id;
                        div()
                            .id(SharedString::from(format!("recomp-tab-{id}")))
                            .relative()
                            .px(px(16.))
                            .py(px(8.))
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .cursor_pointer()
                            .on_click(cx.listener(move |page, _, _, cx| {
                                page.tab = id;
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .id(SharedString::from(format!("recomp-tab-label-{id}")))
                                    .text_size(px(theme::BODY_SIZE))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(if active {
                                        hex(theme::MUTED)
                                    } else {
                                        white(0.5)
                                    })
                                    .transitions(|t| t.text_color(millis(200).with_easing(ease)))
                                    .when(!active, |d| d.hover(|s| s.text_color(white(0.8))))
                                    .child(label),
                            )
                            .when(count > 0, |d| {
                                d.child(
                                    div()
                                        .h(px(18.))
                                        .min_w(px(18.))
                                        .px(px(4.))
                                        .rounded(px(9.))
                                        .bg(white(0.15))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_size(px(theme::TINY_SIZE))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(white(0.9))
                                        .child(count.to_string()),
                                )
                            })
                            .when(active, |d| {
                                d.child(
                                    div()
                                        .absolute()
                                        .left_0()
                                        .right_0()
                                        .bottom(px(-1.))
                                        .h(px(2.))
                                        .bg(hex(theme::MUTED)),
                                )
                            })
                    })),
            )
            .into_any_element()
    }

    fn column_header(
        title: SharedString,
        subtitle: SharedString,
        url: Option<String>,
        id: impl Into<gpui::ElementId>,
    ) -> AnyElement {
        // header.recompilation-page__column-header: padding-bottom 16px,
        // its border, then margin-bottom 16px
        div()
            .flex()
            .flex_col()
            .mb(px(16.))
            .child(
                div()
                    .pb(px(16.))
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                div()
                                    .text_size(px(20.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(theme::MUTED))
                                    .child(title),
                            )
                            // a paragraph's 20px line height
                            .child(
                                div()
                                    .text_size(px(theme::SMALL_SIZE))
                                    .line_height(px(20.))
                                    .text_color(hex(theme::BODY))
                                    .child(subtitle),
                            ),
                    )
                    .children(url.map(|url| {
                        button(id, ButtonTheme::Outline)
                            .label(t("view_on_github"))
                            .glyph("link-external-16", 16.)
                            .on_click(move |_, _, _| crate::services::checkout::open_external(&url))
                    })),
            )
            .child(div().h(px(1.)).bg(theme::border()))
            .into_any_element()
    }

    fn render_about(
        &mut self,
        column: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let repository_url = self.detail("/repository/url");
        let subtitle = tw(
            "readme_from",
            &[("repository", self.detail("/repository/fullName").into())],
        );
        let mut col =
            div()
                .w(px(column))
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(Self::column_header(
                    "README".into(),
                    subtitle,
                    Some(repository_url).filter(|u| !u.is_empty()),
                    "recomp-readme-github",
                ));
        if self.readme_unavailable {
            col = col.child(
                div()
                    .text_color(hex(theme::BODY))
                    .child(t("readme_unavailable")),
            );
        }
        if let Some(readme) = self.readme.take() {
            // collapsible: over 600px it's cut at 600px with a 60px fade
            // until "Show full README"
            const COLLAPSED: f32 = 600.;
            let height = self.readme_height.clone();
            let overflowing = height.get() > COLLAPSED;
            let collapsed = overflowing && !self.readme_expanded;
            let key = (column.to_bits(), self.md_images.len());
            if self.readme_cull_key != Some(key) {
                self.readme_cull_key = Some(key);
                self.readme_heights.borrow_mut().clear();
            }
            const OVERSCAN: f32 = 1200.;
            let mut visible = match (self.viewport.get(), self.readme_box.get()) {
                (Some(view), Some(doc)) => {
                    let top = f32::from(view.origin.y - doc.origin.y);
                    (top - OVERSCAN, top + f32::from(view.size.height) + OVERSCAN)
                }
                _ => (f32::NEG_INFINITY, f32::INFINITY),
            };
            if collapsed {
                visible.1 = visible.1.min(COLLAPSED);
            }
            let cull = markdown::Cull {
                heights: self.readme_heights.clone(),
                visible,
            };
            let doc = markdown::render_culled(
                &readme.blocks,
                column,
                &self.md_images,
                "readme",
                &cull,
                window,
            );
            let readme_box = self.readme_box.clone();
            let measured = div().relative().child(doc).child(
                canvas(
                    move |bounds, _, _| {
                        height.set(f32::from(bounds.size.height));
                        readme_box.set(Some(bounds));
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            );
            col = col.child(
                div()
                    .relative()
                    .w(px(column))
                    .when(collapsed, |d| d.h(px(COLLAPSED)).overflow_hidden())
                    .child(measured)
                    .when(collapsed, |d| {
                        d.child(
                            div()
                                .absolute()
                                .left_0()
                                .right_0()
                                .bottom_0()
                                .h(px(60.))
                                .bg(linear_gradient(
                                    180.,
                                    linear_color_stop(
                                        theme::with_alpha(hex(theme::BACKGROUND), 0.),
                                        0.,
                                    ),
                                    linear_color_stop(hex(theme::BACKGROUND), 1.),
                                )),
                        )
                    }),
            );
            if overflowing {
                col = col.child(
                    div().flex().justify_center().child(
                        div()
                            .id("recomp-readme-toggle")
                            .mt(px(12.))
                            .py(px(8.))
                            .px(px(12.))
                            .rounded(px(4.))
                            .border_1()
                            .border_color(theme::border())
                            .text_color(hex(theme::BODY))
                            .cursor_pointer()
                            .transitions(|t| {
                                t.bg(millis(200).with_easing(ease))
                                    .border_color(millis(200).with_easing(ease))
                            })
                            .hover(|s| s.bg(white(0.1)).border_color(white(0.1)))
                            .on_click(cx.listener(|page, _, _, cx| {
                                page.readme_expanded = !page.readme_expanded;
                                cx.notify();
                            }))
                            .child(if self.readme_expanded {
                                t("hide_readme")
                            } else {
                                t("show_full_readme")
                            }),
                    ),
                );
            }
            self.readme = Some(readme);
        }
        col.into_any_element()
    }

    fn render_releases(
        &mut self,
        column: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.releases.is_empty() {
            return div()
                .w(px(column))
                .text_color(hex(theme::BODY))
                .child(t("no_releases"))
                .into_any_element();
        }
        // __releases: 80px on the left for the rail below a 1400px page
        let page = self
            .viewport
            .get()
            .map(|b| f32::from(b.size.width))
            .unwrap_or(1200.0);
        let pad = if page >= 1400.0 { 0.0 } else { 80.0 };
        let (fade, rise) = self.release_fade(std::time::Instant::now());
        let mut col = div()
            .relative()
            .top(px(rise))
            .opacity(fade)
            .w(px(column - pad))
            .flex()
            .flex_col()
            .gap(px(12.));
        let release = &self.releases[self.release_index.min(self.releases.len() - 1)];
        let text = |k: &str| {
            release
                .get(k)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string()
        };
        let url = text("url");
        col = col.child(Self::column_header(
            text("name").into(),
            tw(
                "released_on",
                &[("date", format_date(&text("publishedAt")).into())],
            ),
            Some(url).filter(|u| !u.is_empty()),
            "recomp-release-github",
        ));
        let index = self.release_index.min(self.releases.len() - 1);
        let notes = self.notes.get(index).cloned().unwrap_or_default();
        if notes.is_empty() {
            col = col.child(
                div()
                    .text_color(hex(theme::BODY))
                    .child(t("no_release_notes")),
            );
        } else {
            self.request_md_images(markdown::image_urls(&notes), cx);
            col = col.child(markdown::render(
                &notes,
                column - pad,
                &self.md_images,
                "notes",
                window,
            ));
        }
        // the release rail with more than one release: 28px left of the notes
        let rail = (self.releases.len() > 1).then(|| {
            let items = self
                .releases
                .iter()
                .map(|r| {
                    let text = |k: &str| r.get(k).and_then(Value::as_str).unwrap_or_default();
                    (
                        SharedString::from(text("name").to_string()),
                        SharedString::from(format_date(text("publishedAt"))),
                    )
                })
                .collect();
            let rail = self.render_release_rail(items, index, window, cx);
            div()
                .absolute()
                .top_0()
                .left(px(pad - 48. - 28.))
                .child(rail)
        });
        div()
            .relative()
            .w(px(column))
            .pl(px(pad))
            .child(col)
            .children(rail)
            .into_any_element()
    }

    fn render_sidebar(
        &mut self,
        width: f32,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self
            .sections
            .iter()
            .any(|s| s.2.running(now) || s.3.running(now))
        {
            window.request_animation_frame();
        }
        let play = self.render_play_section(cx);
        // Tested on Hydra
        let level = {
            let l = self.detail("/tested/level");
            if l.is_empty() {
                "untested".to_string()
            } else {
                l
            }
        };
        let features: Vec<(&str, bool)> =
            ["launch", "playtime", "cloudSaves", "controllerBigPicture"]
                .into_iter()
                .map(|key| {
                    let works = self
                        .details
                        .as_ref()
                        .and_then(|d| d.pointer("/tested/features"))
                        .and_then(Value::as_array)
                        .is_some_and(|f| {
                            f.iter().any(|x| {
                                x.get("key").and_then(Value::as_str) == Some(key)
                                    && x.get("status").and_then(Value::as_str) == Some("works")
                            })
                        });
                    (key, works)
                })
                .collect();
        let working = features.iter().filter(|f| f.1).count();
        let tested = div()
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(tested_medal(&level, 18.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(theme::MUTED))
                                    .child(t(&format!("tested_level_{level}"))),
                            )
                            .child(
                                div()
                                    .text_size(px(theme::SMALL_SIZE))
                                    .text_color(hex(theme::BODY))
                                    .child(app::i18n().t_count(
                                        "recompilation.tested_count",
                                        working as f64,
                                        &[("total", 4.0.into())],
                                    )),
                            ),
                    ),
            )
            .child(div().pt(px(4.)).flex().flex_col().gap(px(16.)).children(
                features.into_iter().map(|(key, works)| {
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(status_dot(works))
                        .child(
                            div()
                                .text_size(px(theme::HINT_SIZE))
                                .text_color(hex(theme::MUTED))
                                .child(t(&format!("tested_feature_{key}"))),
                        )
                }),
            ));
        // About the project
        let systems: Vec<String> = self
            .details
            .as_ref()
            .and_then(|d| d.get("systems"))
            .and_then(Value::as_array)
            .map(|s| {
                s.iter()
                    .filter_map(Value::as_str)
                    .map(|s| match s {
                        "windows" => "Windows".to_string(),
                        "linux" => "Linux".to_string(),
                        "macos" => "macOS".to_string(),
                        other => other.to_string(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let downloads = self
            .details
            .as_ref()
            .and_then(|d| d.get("downloadCount"))
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        let mut rows: Vec<(&str, SharedString, String)> = vec![
            (
                "download",
                t("downloads"),
                app::i18n().format_number(downloads),
            ),
            ("device-desktop-14", t("systems"), systems.join(", ")),
        ];
        let license = self.detail("/license");
        if !license.is_empty() {
            rows.push(("law-14", t("license"), license));
        }
        let repository = self.detail("/repository/url");
        let about = div()
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .children(rows.into_iter().map(|(glyph, label, value)| {
                        div()
                            .flex()
                            .items_center()
                            .gap(px(16.))
                            .text_size(px(theme::SMALL_SIZE))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .flex_none()
                                    .child(
                                        svg()
                                            .path(icon(glyph))
                                            .size(px(14.))
                                            .text_color(hex(theme::MUTED)),
                                    )
                                    .child(
                                        div()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(hex(theme::MUTED))
                                            .child(label),
                                    ),
                            )
                            // dd: right-aligned, wrapping (justify-content:
                            // space-between, dt never shrinks)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_right()
                                    .text_color(hex(theme::BODY))
                                    .child(value),
                            )
                    })),
            )
            .child(div().h(px(1.)).bg(white(0.06)))
            .child(
                div()
                    .id("recomp-github")
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.8))
                    .on_click(move |_, _, _| {
                        if !repository.is_empty() {
                            crate::services::checkout::open_external(&repository);
                        }
                    })
                    .child(
                        svg()
                            .path(icon("mark-github-16"))
                            .size(px(16.))
                            .text_color(hex(theme::MUTED)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(theme::HINT_SIZE))
                            .text_color(hex(theme::MUTED))
                            .child(t("github_repository")),
                    )
                    .child(
                        svg()
                            .path(icon("link-external-14"))
                            .size(px(14.))
                            .text_color(hex(theme::SUBTLE)),
                    ),
            );
        div()
            .w(px(width))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(self.side_section("play", t("play_section_title"), now, play, cx))
            .child(self.side_section("tested", t("tested_title"), now, tested, cx))
            .child(self.side_section("about", t("about_project"), now, about, cx))
            .into_any_element()
    }
}

impl Render for RecompilationPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        self.refresh_rom_sources(cx);
        // the launcher's language changed: the README in the new one
        let language = app::i18n().language().to_string();
        if self.loaded && self.details.is_some() && self.readme_language != language {
            self.readme_language = language.clone();
            self.refetch_readme(language, cx);
        }
        if self._activation.is_none() {
            // the port's cloud save status checks again on focus
            self._activation = Some(cx.observe_window_activation(window, |page, window, _| {
                if window.is_window_active() && page.current.is_some() {
                    crate::cloud_save::page::on_window_focus();
                }
            }));
        }
        let viewport = self.viewport.clone();
        let root = div().id("recompilation-page").size_full().relative().child(
            canvas(move |b, _, _| viewport.set(Some(b)), |_, _, _, _| {})
                .absolute()
                .inset_0(),
        );
        // the RECOMPILATIONS flag: off once the flags are known
        let disabled = crate::services::features::loaded()
            && !crate::services::features::enabled("RECOMPILATIONS");
        if self.not_found || disabled {
            return root
                .flex()
                .items_center()
                .justify_center()
                .child(div().text_color(hex(theme::MUTED)).child(t("not_found")))
                .into_any_element();
        }
        if !self.loaded {
            return root.into_any_element();
        }
        // the port's cloud save controller, with its game record
        if let Some(port) = self.current.clone() {
            self.cloud
                .sync(&port, self.details.as_ref(), &self.state, cx);
        }
        // the layout's widths (the game page's container queries)
        let page = self
            .viewport
            .get()
            .map(|b| f32::from(b.size.width))
            .unwrap_or(1200.0);
        let container = page - 9.0 - 2.0 * GUTTER;
        let sidebar = (container * 0.28).clamp(280.0, 380.0);
        let content = container - GUTTER - sidebar;
        let column = content.min(800.0);
        let hero = self.render_hero(now, window, cx);
        let tabs = self.render_tabs(cx);
        let main = if self.tab == "about" {
            let about = self.render_about(column, window, cx);
            let reviews = self.render_reviews(column, window, cx);
            div()
                .flex()
                .flex_col()
                .child(about)
                .children(reviews.map(|r| div().w(px(column)).child(r)))
                .into_any_element()
        } else if self.tab == "mods" && self.has_mods_tab() {
            self.render_mods(column, window, cx)
        } else {
            self.render_releases(column, window, cx)
        };
        let side = self.render_sidebar(sidebar, now, window, cx);
        let body = div().flex().flex_col().child(hero).child(tabs).child(
            div()
                .bg(linear_gradient(
                    0.,
                    linear_color_stop(hex(theme::BACKGROUND), 0.5),
                    linear_color_stop(hex(theme::DARK_BACKGROUND), 1.),
                ))
                .p(px(GUTTER))
                .pt(px(32.))
                .flex()
                .gap(px(GUTTER))
                .child(div().flex_1().min_w_0().flex().justify_center().child(main))
                .child(side),
        );
        let scrolled = self.scroll.render(now, window, body);
        // the ROM's bar sweeps while it extracts
        if self.rom_download.phase == Some("extracting") {
            window.request_animation_frame();
        }
        let modal = self.render_install_modal(now, window, cx);
        let rom_modal = self.render_rom_download_modal(now, window, cx);
        let settings_modal = self.render_settings_modal(now, window, cx);
        let mod_modal = self.render_mod_modal(now, window, cx);
        root.children(modal)
            .children(rom_modal)
            .children(settings_modal)
            .children(mod_modal)
            .on_scroll_wheel(cx.listener(|page, ev: &ScrollWheelEvent, _, cx| {
                if page.scroll.wheel(ev) {
                    cx.notify();
                }
            }))
            .child(scrolled)
            .into_any_element()
    }
}

#[cfg(debug_assertions)]
fn dev_tab() -> &'static str {
    match std::env::var("HYDRA_DEV_RECOMP_TAB").as_deref() {
        Ok("mods") => "mods",
        Ok("releases") => "releases",
        _ => "about",
    }
}

#[cfg(not(debug_assertions))]
fn dev_tab() -> &'static str {
    "about"
}
