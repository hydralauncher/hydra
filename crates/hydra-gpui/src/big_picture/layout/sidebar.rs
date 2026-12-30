//! The sidebar: the profile with the notifications bell, the routes and
//! Power, the library search, its four filters and the game list. 72px
//! wide, 328px while hovered, focused or held open, over a dimming overlay
//! that fades in 200ms.
//!
//! The game list is virtualized: every row is still declared to the
//! navigation each frame, the ones off screen with the rectangle they would
//! have, so focus movement and auto-scroll see the whole list.

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{
    AnyElement, Bounds, Context, InteractiveElement, IntoElement, ParentElement, Pixels,
    ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window, div, point, prelude::*,
    px, size,
};
use hydra_bp_nav::item_actions::{FocusItemActions, FocusItemPrimaryAction};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_core::library::{LibraryGame, compare_titles, parse_iso_millis};

use crate::big_picture::app::BigPicture;
use crate::big_picture::components::{
    divider, exact, icon,
    input::{Input, InputState},
    route_anchor::{AnchorIcon, RouteAnchor, anchor_box},
    user_profile::UserProfile,
};
use crate::big_picture::motion::{Tween, css_ease_in_out};
use crate::big_picture::nav::{
    self, Handler, elements::FocusItem, elements::Group, get_item_focus_target, layout as ids,
};
use crate::big_picture::theme;
use crate::images::{ImageCache, Recipe};

/// The collapsed width.
pub const COLLAPSED_WIDTH: f32 = 72.;
/// The width while hovered, focused or held open.
pub const EXPANDED_WIDTH: f32 = 328.;
/// A game row (a route anchor with a 32px icon) and the list's gap.
const ROW_HEIGHT: f32 = 48.;
const ROW_PITCH: f32 = ROW_HEIGHT + theme::SPACING_UNIT;
/// Rows drawn past each edge of the list.
const OVERSCAN: usize = 4;
const LIST_SCROLL_ID: &str = "sidebar-library-list";

const SIDEBAR_LIBRARY_FILTER_STORAGE_KEY: &str = "hydra:big-picture:sidebar-library-filter";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LibraryFilter {
    All,
    ReadyToPlay,
    RecentlyPlayed,
    Favorites,
}

/// The four library filters, in order.
const FILTERS: [(LibraryFilter, &str, &str, &str); 4] = [
    (
        LibraryFilter::All,
        "all",
        "Library",
        ids::BIG_PICTURE_SIDEBAR_LIBRARY_FILTER_ALL_ID,
    ),
    (
        LibraryFilter::ReadyToPlay,
        "ready_to_play",
        "Ready to Play",
        ids::BIG_PICTURE_SIDEBAR_LIBRARY_FILTER_READY_TO_PLAY_ID,
    ),
    (
        LibraryFilter::RecentlyPlayed,
        "recently_played",
        "Recent",
        ids::BIG_PICTURE_SIDEBAR_LIBRARY_FILTER_RECENTLY_PLAYED_ID,
    ),
    (
        LibraryFilter::Favorites,
        "favorites",
        "Favorites",
        ids::BIG_PICTURE_SIDEBAR_LIBRARY_FILTER_FAVORITES_ID,
    ),
];

impl LibraryFilter {
    fn focus_id(self) -> &'static str {
        FILTERS
            .iter()
            .find(|f| f.0 == self)
            .map(|f| f.3)
            .unwrap_or_default()
    }

    fn value(self) -> &'static str {
        FILTERS
            .iter()
            .find(|f| f.0 == self)
            .map(|f| f.1)
            .unwrap_or_default()
    }

    /// The filter's icon.
    fn icon(self) -> &'static str {
        match self {
            LibraryFilter::All => "book-open",
            LibraryFilter::ReadyToPlay => "play",
            LibraryFilter::Favorites => "star",
            LibraryFilter::RecentlyPlayed => "clock-countdown",
        }
    }
}

/// The stored filter, else All.
fn initial_filter() -> LibraryFilter {
    let stored = crate::app::storage_get(SIDEBAR_LIBRARY_FILTER_STORAGE_KEY);
    FILTERS
        .iter()
        .find(|f| stored.as_deref() == Some(f.1))
        .map(|f| f.0)
        .unwrap_or(LibraryFilter::All)
}

/// The sidebar routes, without the dev-only Component Lab.
fn routes() -> Vec<(&'static str, &'static str, &'static str, &'static str)> {
    // (item id, label, path, icon)
    let mut routes = vec![
        (ids::sidebar_item_ids::HOME, "Home", "/", "house"),
        (
            ids::sidebar_item_ids::CATALOGUE,
            "Catalogue",
            "/catalogue",
            "squares-four",
        ),
        (
            ids::sidebar_item_ids::LIBRARY,
            "Library",
            "/library",
            "book-open",
        ),
        (
            ids::sidebar_item_ids::DOWNLOADS,
            "Download",
            "/downloads",
            "download-simple",
        ),
        (
            ids::sidebar_item_ids::SETTINGS,
            "Settings",
            "/settings",
            "gear",
        ),
    ];
    if super::IS_DEV {
        routes.push((
            ids::sidebar_item_ids::COMPONENT_LAB,
            "Component Lab",
            "/component-lab",
            "puzzle-piece",
        ));
    }
    routes
}

fn date_ms(game: &LibraryGame, key: &str) -> Option<i64> {
    game.str(key).and_then(parse_iso_millis)
}

/// The newest `key` date first, games without one last, then by title.
fn compare_by_date(a: &LibraryGame, b: &LibraryGame, key: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let (ad, bd) = (date_ms(a, key), date_ms(b, key));
    if let (Some(ad), Some(bd)) = (ad, bd)
        && ad != bd
    {
        return bd.cmp(&ad);
    }
    match (ad, bd) {
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        _ => compare_titles(a.title(), b.title()),
    }
}

/// The game can launch: a Classics game with a disc, else an executable.
fn is_playable(game: &LibraryGame) -> bool {
    if game.shop() == "launchbox" {
        return game
            .get("discs")
            .and_then(|d| d.as_array())
            .is_some_and(|d| !d.is_empty());
    }
    game.str("executablePath").is_some_and(|p| !p.is_empty())
}

/// The games `filter` keeps: indexes into `games`.
fn filter_games(games: &[LibraryGame], filter: LibraryFilter) -> Vec<usize> {
    let mut indexes: Vec<usize> = match filter {
        LibraryFilter::All => (0..games.len()).collect(),
        LibraryFilter::ReadyToPlay => (0..games.len())
            .filter(|&i| is_playable(&games[i]))
            .collect(),
        LibraryFilter::Favorites => (0..games.len())
            .filter(|&i| games[i].flag("favorite"))
            .collect(),
        LibraryFilter::RecentlyPlayed => (0..games.len())
            .filter(|&i| date_ms(&games[i], "lastTimePlayed").is_some())
            .collect(),
    };
    match filter {
        LibraryFilter::All => {
            indexes.sort_by(|&a, &b| compare_titles(games[a].title(), games[b].title()))
        }
        LibraryFilter::ReadyToPlay => indexes
            .sort_by(|&a, &b| compare_by_date(&games[a], &games[b], "executablePathUpdatedAt")),
        LibraryFilter::Favorites => indexes.sort_by(|&a, &b| {
            let (pa, pb) = (
                games[a].displayed_play_time(),
                games[b].displayed_play_time(),
            );
            match pb.partial_cmp(&pa) {
                Some(std::cmp::Ordering::Equal) | None => {
                    compare_titles(games[a].title(), games[b].title())
                }
                Some(order) => order,
            }
        }),
        LibraryFilter::RecentlyPlayed => {
            indexes.sort_by(|&a, &b| compare_by_date(&games[a], &games[b], "lastTimePlayed"))
        }
    }
    indexes
}

/// A progress as a whole percentage (0% when unknown).
fn format_progress(progress: Option<f64>) -> String {
    match progress {
        Some(p) if p.is_finite() && p != 0.0 => {
            format!("{}%", (p.clamp(0.0, 1.0) * 100.0).round() as i64)
        }
        _ => "0%".into(),
    }
}

/// The game's status line: the live download packet and extraction
/// progress are the main app's download service's, over the record's own
/// values.
fn game_status(game: &LibraryGame, cx: &gpui::App) -> Option<SharedString> {
    if crate::services::games::is_running(game.id(), cx) {
        return Some(exact("Playing now"));
    }
    let download = game.download()?;
    let live = crate::services::downloads::state(cx).map(|state| {
        let state = state.read(cx);
        let packet = state
            .last_packet
            .as_ref()
            .filter(|p| p.game_id == game.id())
            .map(|p| p.progress);
        let extraction = state
            .extraction
            .as_ref()
            .filter(|(id, _)| id == game.id())
            .map(|(_, progress)| *progress);
        (packet, extraction)
    });
    let (live_packet, live_extraction) = live.unwrap_or((None, None));
    let field = |key: &str| download.get(key).filter(|v| !v.is_null());
    let truthy = |key: &str| {
        field(key).is_some_and(|v| match v {
            serde_json::Value::Bool(b) => *b,
            serde_json::Value::Null => false,
            serde_json::Value::Number(n) => n.as_f64().is_some_and(|n| n != 0.0),
            serde_json::Value::String(s) => !s.is_empty(),
            _ => true,
        })
    };
    let status = field("status").and_then(|v| v.as_str()).unwrap_or_default();
    if truthy("extracting") || status == "extracting" {
        let progress =
            live_extraction.or_else(|| field("extractionProgress").and_then(|v| v.as_f64()));
        return Some(format!("Extracting - {}", format_progress(progress)).into());
    }
    if status == "active" {
        let progress = live_packet.or_else(|| field("progress").and_then(|v| v.as_f64()));
        return Some(format!("Downloading - {}", format_progress(progress)).into());
    }
    if status == "seeding" {
        return Some(exact("Seeding"));
    }
    if truthy("queued") {
        return Some(exact("Download Queued"));
    }
    if status == "paused" {
        return Some(exact("Download Paused"));
    }
    None
}

/// The game's icon: `customIconUrl`, else `iconUrl`.
fn icon_url(game: &LibraryGame) -> Option<String> {
    game.get("customIconUrl")
        .or_else(|| game.get("iconUrl"))
        .and_then(|v| v.as_str())
        .map(str::to_string)
}

/// An installed game launches (the "launch" cue); one without an
/// executable (a Classics game without a disc) opens the download modal.
fn sidebar_launch_or_download(
    root: &mut BigPicture,
    game: &LibraryGame,
    cx: &mut Context<BigPicture>,
) {
    if !hydra_bp_data::library_page::is_playable(game) {
        // the download modal
        let modal = &mut root.sidebar.download_modal;
        modal.open(download_game_props(game), cx);
        modal.on_close(true, None);
        cx.notify();
        return;
    }
    launch_library_game(game, cx);
}

/// The download modal's game, from a library record.
pub(in crate::big_picture) fn download_game_props(
    game: &LibraryGame,
) -> crate::big_picture::modals::download_game::DownloadGame {
    crate::big_picture::modals::download_game::DownloadGame {
        object_id: game.object_id().to_string(),
        shop: game.shop().to_string(),
        title: game.title().to_string(),
        library_hero_image_url: game
            .str("libraryHeroImageUrl")
            .filter(|s| !s.is_empty())
            .map(str::to_string),
        platform: game.str("platform").map(str::to_string),
    }
}

/// Launches a playable game: the "launch" cue, then the game (a Classics
/// game through its emulator, on the disc picked last, its errors as Big
/// Picture's toasts).
pub(in crate::big_picture) fn launch_library_game(game: &LibraryGame, cx: &mut gpui::App) {
    nav::audio::play(nav::audio::Cue::Launch);
    if game.shop() == "launchbox" {
        let disc = game
            .str("selectedDiscPath")
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        crate::services::classics::launch_from(
            crate::services::classics::Origin::BigPictureLibrary,
            game.object_id(),
            disc,
            false,
        );
    } else {
        crate::services::games::play(game.shop(), game.object_id(), cx);
    }
}

/// A confirmed removal: stop the game's download, then delete its folder
/// or remove it from the library on a worker, reload the library, and call
/// `done` with the outcome on the UI thread. Writes the user's library:
/// never run it in tests.
///
/// `delete_source_archive` is the confirmation's checkbox, when the download
/// kept its archive ([`keeps_source_archive`]). Removing
/// from the library takes every member of the game's group; removing files,
/// the group's operational game.
pub(in crate::big_picture) fn execute_pending_action(
    game: &LibraryGame,
    remove_files: bool,
    delete_source_archive: bool,
    done: impl FnOnce(Result<(), String>, &mut gpui::App) + Send + 'static,
) {
    let games = crate::big_picture::library::games();
    let presentation = hydra_bp_data::library::find_library_game_presentation(
        &games[..],
        game.shop(),
        game.object_id(),
        &[],
    );
    let mut members: Vec<LibraryGame> = match &presentation {
        Some(group) if !remove_files => group.members.clone(),
        Some(group) => vec![hydra_bp_data::library::operational_game(group).clone()],
        None => vec![game.clone()],
    };
    // once per game
    let mut seen = std::collections::HashSet::new();
    members.retain(|m| seen.insert(format!("{}:{}", m.shop(), m.object_id())));
    type Job = Box<dyn FnOnce(&hydra_db::Db) -> Result<(), String> + Send>;
    let jobs: Vec<Job> = members
        .iter()
        .map(|member| {
            let (shop, object_id) = (member.shop().to_string(), member.object_id().to_string());
            // cancel an active or extracting download (there is no seeding
            // to pause)
            let status = member
                .download()
                .and_then(|d| d.get("status"))
                .and_then(|v| v.as_str())
                .map(str::to_string);
            if matches!(status.as_deref(), Some("active") | Some("extracting")) {
                crate::services::downloads::cancel(&shop, &object_id);
            }
            if remove_files {
                let key = format!("{shop}:{object_id}");
                Box::new(crate::services::epic::removal(&key, delete_source_archive)) as Job
            } else {
                Box::new(move |db: &hydra_db::Db| {
                    hydra_core::library_actions::remove_from_library(
                        db,
                        &crate::app::api(),
                        &shop,
                        &object_id,
                    )
                    .map_err(|e| format!("{e:?}"))
                }) as Job
            }
        })
        .collect();
    crate::ui_thread::spawn(
        "big-picture-pending-action",
        move || {
            // every member, then the first failure, if any
            let db = crate::app::db();
            jobs.into_iter()
                .map(|job| job(&db))
                .fold(Ok(()), |first, result| first.and(result))
        },
        move |result: Result<(), String>, cx| {
            // both libraries reload
            crate::big_picture::library::reload(cx);
            crate::shell::reload_library(cx);
            done(result, cx);
        },
    );
}

/// Whether the files [`execute_pending_action`] would remove for `game` came
/// from an archive that is still there.
pub(in crate::big_picture) fn keeps_source_archive(game: &LibraryGame) -> bool {
    let games = crate::big_picture::library::games();
    let group = hydra_bp_data::library::find_library_game_presentation(
        &games[..],
        game.shop(),
        game.object_id(),
        &[],
    );
    let game = group
        .as_ref()
        .map_or(game, |g| hydra_bp_data::library::operational_game(g));
    let key = format!("{}:{}", game.shop(), game.object_id());
    hydra_downloads::removal::has_source_archive(&crate::app::db(), &key)
}

/// The "removed" toast for `game`, without the accent color (the dominant
/// color lookup isn't wired).
pub(in crate::big_picture) fn removed_toast(
    game: &LibraryGame,
) -> (String, hydra_bp_data::toast::ToastOptions<Handler>) {
    let title = game.title().to_string();
    let image = game
        .str("coverImageUrl")
        .or_else(|| game.str("libraryImageUrl"))
        .or_else(|| game.str("iconUrl"))
        .map(str::to_string);
    (
        format!("{title} was removed from your library"),
        hydra_bp_data::toast::ToastOptions {
            message: Some(exact("You can add it back anytime from the catalogue.").to_string()),
            image_url: image,
            ..Default::default()
        },
    )
}

pub struct SidebarState {
    hovered: bool,
    /// The notifications dropdown (always there).
    pub(in crate::big_picture) notifications: super::notifications_dropdown::NotificationsState,
    /// The power menu while it is open.
    pub(in crate::big_picture) power: Option<super::power_menu::PowerMenuState>,
    filter: LibraryFilter,
    pub(in crate::big_picture) search: InputState,
    /// The search's debounced value (100ms).
    search_value: String,
    search_generation: u64,
    list_scroll: ScrollHandle,
    /// The sorted, filtered list and what it was made from.
    sorted: Option<(Rc<Vec<LibraryGame>>, LibraryFilter, Rc<Vec<usize>>)>,
    searched: Option<(Rc<Vec<usize>>, String, Rc<Vec<usize>>)>,
    rows: Option<RowItems>,
    pub(in crate::big_picture) icons: ImageCache,
    pub(in crate::big_picture) avatar: ImageCache,
    /// The overlay's opacity (200ms ease-in-out).
    overlay: Tween,
    /// The friend code was copied (the check icon shows for 2s).
    copied: bool,
    /// The filters' transitions.
    filter_anims: [FilterAnim; 4],
    /// The filter under the pointer.
    filter_hover: Option<usize>,
    /// The open game menu: the game, where it opened and the row that gets
    /// the focus back.
    game_menu: Option<GameMenu>,
    /// The game whose favorite toggle is in flight.
    favorite_loading: Option<String>,
    /// The removal confirmation waiting for an answer.
    pending: Option<PendingAction>,
    pending_motion: crate::big_picture::components::modal::ModalMotion,
    pending_submitting: bool,
    /// The download modal (dropped on close).
    pub(in crate::big_picture) download_modal:
        crate::big_picture::modals::download_game::DownloadGameModal,
    /// The game settings modal (the game menu's Options; dropped on close).
    pub(in crate::big_picture) settings_modal:
        crate::big_picture::modals::game_settings::GameSettingsModal,
}

struct RowItems {
    games: Rc<Vec<LibraryGame>>,
    filtered: Rc<Vec<usize>>,
    filter: LibraryFilter,
    content_entry: FocusOverrideTarget,
    pathname: String,
    items: Rc<nav::Block>,
}

fn download_modal_access(
    root: &mut BigPicture,
) -> &mut crate::big_picture::modals::download_game::DownloadGameModal {
    &mut root.sidebar.download_modal
}

fn settings_modal_access(
    root: &mut BigPicture,
) -> &mut crate::big_picture::modals::game_settings::GameSettingsModal {
    &mut root.sidebar.settings_modal
}

fn settings_download_access(
    root: &mut BigPicture,
) -> &mut crate::big_picture::modals::download_game::DownloadGameModal {
    &mut root.sidebar.settings_modal.download_modal
}

fn settings_explorer_access(
    root: &mut BigPicture,
) -> &mut crate::big_picture::modals::file_explorer::FileExplorerModal {
    &mut root.sidebar.settings_modal.explorer
}

/// A removal waiting for its confirmation: the downloaded files or the
/// library entry.
#[derive(Clone)]
struct PendingAction {
    remove_files: bool,
    game: LibraryGame,
    restore_focus_id: Option<String>,
    /// The operational game's download kept its archive (read on a worker;
    /// false until answered).
    has_source_archive: bool,
    /// Delete the kept archive too (the checkbox; false for every new
    /// action).
    delete_source_archive: bool,
}

/// The open game menu.
#[derive(Clone)]
struct GameMenu {
    game_id: String,
    at: (f32, f32),
    restore_focus_id: String,
}

/// One filter's transitions: width, padding and background (300ms
/// cubic-bezier(0.25, 0.1, 0.25, 1)), its color (the same), and its label's
/// opacity (260ms ease-in-out; 0ms while the sidebar collapses).
struct FilterAnim {
    size: Tween,
    color: Tween,
    label: Tween,
}

impl FilterAnim {
    fn new(on: bool) -> Self {
        let v = if on { 1. } else { 0. };
        FilterAnim {
            size: Tween::new(v, 300., crate::theme::ease),
            color: Tween::new(v, 300., crate::theme::ease),
            label: Tween::new(v, 260., css_ease_in_out),
        }
    }
}

impl SidebarState {
    pub fn new(cx: &mut Context<BigPicture>) -> Self {
        let search = InputState::new(cx);
        // the sidebar's library search field
        search.info_mut().sidebar_library_search = true;
        cx.subscribe(
            &search.text,
            |root: &mut BigPicture, state, _: &gpui_elements::editable_text::TextChanged, cx| {
                let value = state.read(cx).as_str().to_string();
                root.sidebar_search_changed(value, cx);
            },
        )
        .detach();
        SidebarState {
            hovered: false,
            notifications: super::notifications_dropdown::NotificationsState::new(cx),
            power: None,
            filter: initial_filter(),
            search,
            search_value: String::new(),
            search_generation: 0,
            list_scroll: ScrollHandle::new(),
            sorted: None,
            searched: None,
            rows: None,
            icons: super::super::images::cache(cx, |root| &mut root.sidebar.icons),
            avatar: super::super::images::cache(cx, |root| &mut root.sidebar.avatar),
            overlay: Tween::new(0., 200., css_ease_in_out),
            copied: false,
            filter_anims: std::array::from_fn(|_| FilterAnim::new(false)),
            filter_hover: None,
            game_menu: None,
            favorite_loading: None,
            pending: None,
            pending_motion: crate::big_picture::components::modal::ModalMotion::new(),
            pending_submitting: false,
            download_modal: crate::big_picture::modals::download_game::DownloadGameModal::new(
                download_modal_access,
                "sidebar-download-modal",
            ),
            settings_modal: crate::big_picture::modals::game_settings::GameSettingsModal::new(
                settings_modal_access,
                settings_download_access,
                settings_explorer_access,
                "sidebar-modal-sidebar-game-settings",
            ),
        }
    }

    /// Expanded without the hover (what the navigation holds open).
    fn forced_open(&self, window: &Window) -> bool {
        self.notifications.open
            || self.notifications.restoring
            || self.game_menu.is_some()
            || nav::focus_within_region(ids::BIG_PICTURE_SIDEBAR_REGION_ID)
            // the search field has the keyboard
            || self.search.focus.is_focused(window)
            // the on-screen keyboard types into the search
            || crate::big_picture::components::virtual_keyboard::is_target(&self.search.focus)
    }

    /// The sidebar is expanded: hovered with the pointer on, or held open.
    pub fn expanded(&self, window: &Window) -> bool {
        (self.hovered && nav::pointer_events()) || self.forced_open(window)
    }
}

impl BigPicture {
    pub(in crate::big_picture) fn sidebar_search_effects(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if nav::input_mode() != hydra_bp_nav::input_mode::InputMode::Gamepad
            || !self.sidebar.search.focus.is_focused(window)
            || crate::big_picture::components::virtual_keyboard::is_target(
                &self.sidebar.search.focus,
            )
            || nav::active_layer_id().as_deref()
                == Some(hydra_bp_nav::virtual_keyboard::VIRTUAL_KEYBOARD_LAYER_ID)
            || nav::current_focus_id().as_deref()
                == Some(ids::BIG_PICTURE_SIDEBAR_LIBRARY_SEARCH_ID)
        {
            return;
        }
        window.focus(&self.root_focus, cx);
        cx.notify();
    }

    /// The list filters 100ms after the last keystroke.
    pub(in crate::big_picture) fn sidebar_search_changed(
        &mut self,
        value: String,
        cx: &mut Context<Self>,
    ) {
        crate::services::analytics::searched("sidebar_search", &value);
        self.sidebar.search_generation += 1;
        let generation = self.sidebar.search_generation;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(100))
                .await;
            let _ = this.update(cx, |root, cx| {
                if root.sidebar.search_generation == generation {
                    root.sidebar.search_value = value;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn set_library_filter(&mut self, filter: LibraryFilter, cx: &mut Context<Self>) {
        if self.sidebar.filter != filter {
            self.sidebar.filter = filter;
            crate::app::storage_set(SIDEBAR_LIBRARY_FILTER_STORAGE_KEY, filter.value());
            cx.notify();
        }
    }

    /// A press on the overlay: the search lets the keyboard go, the menus
    /// close and the focus goes back to the page.
    fn sidebar_overlay_pressed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sidebar.search.focus.is_focused(window) {
            window.focus(&self.root_focus, cx);
        }
        self.sidebar.notifications.open = false;
        self.sidebar.game_menu = None;
        let region = ids::get_big_picture_content_entry_region_id_from_pathname(self.pathname())
            .unwrap_or(ids::BIG_PICTURE_CONTENT_REGION_ID);
        nav::set_focus_region(region, FocusDirection::Right, Some(true), window);
        cx.notify();
    }

    /// Opens a game's context menu.
    fn sidebar_open_game_menu(
        &mut self,
        game_id: String,
        at: (f32, f32),
        restore_focus_id: String,
        cx: &mut Context<Self>,
    ) {
        self.sidebar.game_menu = Some(GameMenu {
            game_id,
            at,
            restore_focus_id,
        });
        crate::big_picture::components::context_menu::opened();
        cx.notify();
    }

    /// Adds or removes a favorite, then reloads both libraries.
    fn sidebar_toggle_favorite(&mut self, game: &LibraryGame, cx: &mut Context<Self>) {
        let id = game.id().to_string();
        self.sidebar.favorite_loading = Some(id.clone());
        cx.notify();
        let (db, api) = (crate::app::db(), crate::app::api());
        let (shop, object_id) = (game.shop().to_string(), game.object_id().to_string());
        let favorite = !game.flag("favorite");
        let this = cx.entity().downgrade();
        crate::ui_thread::spawn(
            "bp-sidebar-favorite",
            move || {
                hydra_core::library_actions::set_favorite(&db, &api, &shop, &object_id, favorite)
                    .is_ok()
            },
            move |_, cx| {
                crate::big_picture::library::reload(cx);
                crate::shell::reload_library(cx);
                let _ = this.update(cx, |root, cx| {
                    if root.sidebar.favorite_loading.as_deref() == Some(id.as_str()) {
                        root.sidebar.favorite_loading = None;
                    }
                    cx.notify();
                });
            },
        );
    }

    /// Asks to remove the files or the library entry: the focus to give
    /// back is the one before the menu opened.
    fn sidebar_request_pending(
        &mut self,
        game: &LibraryGame,
        remove_files: bool,
        cx: &mut Context<Self>,
    ) {
        let restore_focus_id = self
            .sidebar
            .game_menu
            .as_ref()
            .map(|menu| menu.restore_focus_id.clone());
        self.sidebar.pending = Some(PendingAction {
            remove_files,
            game: game.clone(),
            restore_focus_id,
            has_source_archive: false,
            delete_source_archive: false,
        });
        if remove_files {
            // whether the game's download kept its archive
            let key = format!("{}:{}", game.shop(), game.object_id());
            let id = game.id().to_string();
            let this = cx.entity().downgrade();
            crate::ui_thread::spawn(
                "big-picture-source-archive",
                move || hydra_downloads::removal::has_source_archive(&crate::app::db(), &key),
                move |has, cx| {
                    let _ = this.update(cx, |root, cx| {
                        if let Some(action) = root
                            .sidebar
                            .pending
                            .as_mut()
                            .filter(|a| a.remove_files && a.game.id() == id)
                        {
                            action.has_source_archive = has;
                            cx.notify();
                        }
                    });
                },
            );
        }
        self.sidebar.pending_submitting = false;
        self.sidebar.pending_motion = crate::big_picture::components::modal::ModalMotion::new();
        self.sidebar
            .pending_motion
            .set_visible(true, std::time::Instant::now());
        cx.notify();
    }

    /// Closes the removal confirmation; the focus goes back.
    fn sidebar_close_pending(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(action) = self.sidebar.pending.take() else {
            return;
        };
        self.sidebar.pending_submitting = false;
        if let Some(id) = action.restore_focus_id {
            nav::request_focus_when_available(&id, window);
        }
        cx.notify();
    }

    /// Confirms the removal: stop the download, delete the folder or the
    /// library entry on a worker, refresh, the removed toast, close.
    fn sidebar_confirm_pending(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(action) = self.sidebar.pending.clone() else {
            return;
        };
        if self.sidebar.pending_submitting {
            return;
        }
        self.sidebar.pending_submitting = true;
        cx.notify();
        let game = action.game.clone();
        let this = cx.entity().downgrade();
        let remove_files = action.remove_files;
        let title = game.title().to_string();
        let removed = game.clone();
        let delete_archive = action.has_source_archive && action.delete_source_archive;
        execute_pending_action(&game, remove_files, delete_archive, move |result, cx| {
            let _ = this.update(cx, |root, cx| {
                match result {
                    Ok(()) => {
                        if !remove_files {
                            let (toast_title, toast_options) = removed_toast(&removed);
                            root.toast_show(
                                hydra_bp_data::toast::ToastType::Success,
                                toast_title,
                                toast_options,
                                cx,
                            );
                        }
                        // the focus goes back to the row, for removed files
                        let restore = root.sidebar.pending.take().and_then(|a| {
                            if a.remove_files {
                                a.restore_focus_id
                            } else {
                                None
                            }
                        });
                        root.sidebar.pending_submitting = false;
                        if let Some(id) = restore {
                            cx.defer(move |cx| {
                                if let Some(window) = crate::big_picture::window() {
                                    let _ = window.update(cx, |_, window, _| {
                                        nav::request_focus_when_available(&id, window);
                                    });
                                }
                            });
                        }
                    }
                    Err(error) => {
                        log::error!("Failed to execute library action: {error}");
                        root.toast_show(
                            hydra_bp_data::toast::ToastType::Error,
                            "Failed to update library".into(),
                            hydra_bp_data::toast::ToastOptions {
                                message: Some(title.clone()),
                                ..Default::default()
                            },
                            cx,
                        );
                        root.sidebar.pending_submitting = false;
                    }
                }
                cx.notify();
            });
        });
    }

    /// The confirmation modal for the pending removal.
    fn render_sidebar_pending_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use crate::big_picture::modals::confirmation::{self, ConfirmationModal};
        let Some(action) = self.sidebar.pending.clone() else {
            return;
        };
        let this = cx.entity().downgrade();
        let handler = |f: fn(&mut BigPicture, &mut Window, &mut Context<BigPicture>)| {
            let this = this.clone();
            Handler::new(move |window, cx| {
                let _ = this.update(cx, |root, cx| f(root, window, cx));
            })
        };
        let title = action.game.title().to_string();
        let modal = ConfirmationModal {
            layer_id: "sidebar-pending-action-confirmation".into(),
            title: if action.remove_files {
                exact("Remove downloaded files?")
            } else {
                exact("Remove from library?")
            },
            description: if action.remove_files {
                format!("Remove downloaded files for {title}?").into()
            } else {
                format!("Remove {title} from library?").into()
            },
            confirm_label: exact("Remove"),
            cancel_label: exact("Cancel"),
            on_close: handler(BigPicture::sidebar_close_pending),
            on_confirm: handler(BigPicture::sidebar_confirm_pending),
            loading: self.sidebar.pending_submitting,
            danger: true,
            close_on_backdrop: true,
            style: confirmation::style(window),
            power_buttons: false,
        }
        .render_with_source_archive(
            &self.sidebar.pending_motion,
            // the archive checkbox: removing files whose archive was kept
            (action.remove_files && action.has_source_archive).then(|| {
                let this = this.clone();
                confirmation::SourceArchiveOption {
                    checked: action.delete_source_archive,
                    on_change: std::rc::Rc::new(move |checked, _, cx| {
                        let _ = this.update(cx, |root, cx| {
                            if let Some(action) = root.sidebar.pending.as_mut() {
                                action.delete_source_archive = checked;
                            }
                            cx.notify();
                        });
                    }),
                }
            }),
            window,
        );
        if let Some(modal) = modal {
            crate::big_picture::components::modal::layer_portal(modal);
        }
    }

    /// The context menu of the sidebar's games.
    fn render_sidebar_game_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use crate::big_picture::components::context_menu::ContextMenu;
        let Some(menu) = self.sidebar.game_menu.clone() else {
            return;
        };
        let games = crate::big_picture::library::games();
        let Some(game) = games.iter().find(|g| g.id() == menu.game_id).cloned() else {
            self.sidebar.game_menu = None;
            return;
        };
        let this = cx.entity().downgrade();
        let with_root =
            |f: fn(&mut BigPicture, &LibraryGame, &mut Window, &mut Context<BigPicture>)| {
                let this = this.clone();
                let game = game.clone();
                Handler::new(move |window, cx| {
                    let game = game.clone();
                    let _ = this.update(cx, |root, cx| f(root, &game, window, cx));
                })
            };
        // the library game menu's items
        use crate::big_picture::components::game_context_menu_items::{
            LibraryMenuHandlers, library_game_items,
        };
        let items = library_game_items(
            &game,
            LibraryMenuHandlers {
                launch_or_download: with_root(|root, game, _, cx| {
                    sidebar_launch_or_download(root, game, cx)
                }),
                toggle_favorite: with_root(|root, game, _, cx| {
                    root.sidebar_toggle_favorite(game, cx)
                }),
                view_achievements: Some(with_root(|root, game, _, cx| {
                    let path = hydra_bp_data::helpers::game::game_achievements_path(
                        game.shop(),
                        game.object_id(),
                    );
                    root.navigate(&path, false, cx);
                })),
                share: None,
                collection: None,
                conceal: None,
                // Options: the game settings modal
                options: Some(with_root(|root, game, _, cx| {
                    root.sidebar.settings_modal.open(game, cx);
                    root.sidebar.settings_modal.set_unmount_on_close(true);
                })),
                // the removals ask first
                uninstall: Some(with_root(|root, game, _, cx| {
                    root.sidebar_request_pending(game, true, cx)
                })),
                remove_from_library: Some(with_root(|root, game, _, cx| {
                    root.sidebar_request_pending(game, false, cx)
                })),
            },
            self.sidebar.favorite_loading.as_deref() == Some(game.id()),
        );
        let close = {
            let this = this.clone();
            Handler::new(move |_, cx| {
                let _ = this.update(cx, |root, cx| {
                    root.sidebar.game_menu = None;
                    cx.notify();
                });
            })
        };
        let element = ContextMenu {
            key: "sidebar-game".into(),
            items,
            position: menu.at,
            on_close: close,
            restore_focus_id: Some(menu.restore_focus_id),
        }
        .render(window);
        self.portals.push(element);
    }

    /// The profile row: the user's profile, or the sign-in window.
    fn sidebar_profile_pressed(&mut self, cx: &mut Context<Self>) {
        let user_id = crate::app::session(cx).read(cx).user_id.to_string();
        if user_id.is_empty() {
            // the sign-in window
            crate::services::auth::sign_in(cx);
            return;
        }
        self.navigate(&format!("/profile/{user_id}"), false, cx);
    }

    /// The filtered list, sorted (cached per library load and filter).
    fn sidebar_games(&mut self) -> (Rc<Vec<LibraryGame>>, Rc<Vec<usize>>) {
        let games = super::super::library::games();
        if let Some((cached, filter, indexes)) = &self.sidebar.sorted
            && Rc::ptr_eq(cached, &games)
            && *filter == self.sidebar.filter
        {
            return (games, indexes.clone());
        }
        let indexes = Rc::new(filter_games(&games, self.sidebar.filter));
        self.sidebar.sorted = Some((games.clone(), self.sidebar.filter, indexes.clone()));
        (games, indexes)
    }

    /// The sidebar and its overlay (the spacer is the root's): (sidebar,
    /// overlay). Built before the content so its items register first;
    /// drawn after it.
    pub(in crate::big_picture) fn render_sidebar(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (AnyElement, AnyElement) {
        let now = std::time::Instant::now();
        let this = cx.entity().downgrade();
        let pointer = nav::pointer_events();
        let expanded = self.sidebar.expanded(window);
        let collapsed = !expanded;
        self.sidebar
            .overlay
            .set(if expanded { 1. } else { 0. }, now);
        if self.sidebar.overlay.running(now) {
            window.request_animation_frame();
        }
        let pathname = self.pathname().to_string();
        let active_item =
            ids::get_big_picture_sidebar_item_id_from_pathname(&pathname, super::IS_DEV);
        let content_entry =
            ids::get_big_picture_content_sidebar_return_target_from_pathname(&pathname);
        let item_overrides = FocusOverrides::new()
            .with(FocusDirection::Left, FocusOverrideTarget::Block)
            .with(FocusDirection::Right, content_entry.clone());

        let sidebar = Group::vertical(ids::BIG_PICTURE_SIDEBAR_REGION_ID).scope(|| {
            // ---- the profile
            let session = crate::app::session(cx).read(cx);
            let signed_in = !session.user_id.is_empty();
            let name: SharedString = if signed_in {
                session.display_name.clone()
            } else {
                exact("Sign in")
            };
            let friend_code: SharedString = if signed_in {
                session.user_id.clone()
            } else {
                exact("Not signed in")
            };
            // the dropdown's unread count
            let notification_count = self.sidebar.notifications.unread_count();
            let avatar_url = session
                .details
                .as_ref()
                .and_then(|d| d.get("profileImageUrl"))
                .and_then(|v| v.as_str())
                .map(str::to_string);
            let avatar_px = (48. * window.scale_factor()).ceil() as u32;
            let avatar = avatar_url.as_ref().and_then(|url| {
                self.sidebar.avatar.set_wanted(HashSet::from([url.clone()]));
                self.sidebar.avatar.request(
                    url,
                    Recipe::ChromiumSquare { px: avatar_px },
                    avatar_px,
                );
                self.sidebar.avatar.get(url).map(|art| art.image.clone())
            });
            let profile_click = {
                let this = this.clone();
                Handler::new(move |_, cx| {
                    let _ = this.update(cx, |root, cx| root.sidebar_profile_pressed(cx));
                })
            };
            let notifications_click = {
                let this = this.clone();
                Handler::new(move |_, cx| {
                    let _ = this.update(cx, |root, cx| {
                        let open = root.sidebar.notifications.open;
                        root.notifications_set_open(!open, cx);
                    });
                })
            };
            let copy = {
                let this = this.clone();
                let code = friend_code.to_string();
                Handler::new(move |_, cx| {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(code.clone()));
                    let _ = this.update(cx, |root, cx| {
                        root.sidebar.copied = true;
                        cx.notify();
                        cx.spawn(async move |this, cx| {
                            cx.background_executor()
                                .timer(std::time::Duration::from_millis(2000))
                                .await;
                            let _ = this.update(cx, |root, cx| {
                                root.sidebar.copied = false;
                                cx.notify();
                            });
                        })
                        .detach();
                    });
                })
            };
            let mut profile_overrides = FocusOverrides::new()
                .with(FocusDirection::Up, FocusOverrideTarget::Block)
                .with(
                    FocusDirection::Down,
                    get_item_focus_target(ids::sidebar_item_ids::HOME),
                );
            if expanded {
                profile_overrides.set(
                    FocusDirection::Right,
                    Some(get_item_focus_target(
                        ids::BIG_PICTURE_SIDEBAR_NOTIFICATIONS_ID,
                    )),
                );
            }
            let profile = UserProfile {
                image: avatar,
                has_image: avatar_url.is_some(),
                name,
                friend_code,
                profile_focus_id: ids::BIG_PICTURE_SIDEBAR_PROFILE_ID,
                notifications_focus_id: ids::BIG_PICTURE_SIDEBAR_NOTIFICATIONS_ID,
                notifications_focusable: expanded,
                profile_overrides,
                notifications_overrides: FocusOverrides::new()
                    .with(FocusDirection::Up, FocusOverrideTarget::Block)
                    .with(
                        FocusDirection::Left,
                        get_item_focus_target(ids::BIG_PICTURE_SIDEBAR_PROFILE_ID),
                    )
                    .with(FocusDirection::Right, content_entry.clone())
                    .with(
                        FocusDirection::Down,
                        get_item_focus_target(ids::sidebar_item_ids::HOME),
                    ),
                notification_count,
                on_profile_click: profile_click,
                on_notifications_click: notifications_click,
                on_copy: copy,
                copied: self.sidebar.copied,
                collapsed,
            }
            .render();
            // the notifications dropdown: a portal
            let dropdown = self.render_notifications_dropdown(window, cx);
            self.portals.extend(dropdown);

            // ---- the routes
            let routes = routes();
            let route_rows: Vec<AnyElement> = routes
                .iter()
                .enumerate()
                .map(|(index, &(item_id, label, path, glyph))| {
                    let up = match index.checked_sub(1).and_then(|i| routes.get(i)) {
                        Some(previous) => get_item_focus_target(previous.0),
                        None => get_item_focus_target(ids::BIG_PICTURE_SIDEBAR_PROFILE_ID),
                    };
                    let down = match routes.get(index + 1) {
                        Some(next) => get_item_focus_target(next.0),
                        None => get_item_focus_target(ids::BIG_PICTURE_SIDEBAR_POWER_ID),
                    };
                    let go = {
                        let this = this.clone();
                        Handler::new(move |_, cx| {
                            let _ = this.update(cx, |root, cx| root.navigate(path, false, cx));
                        })
                    };
                    let mut actions = FocusItemActions::default();
                    actions.primary = FocusItemPrimaryAction::Handler(go.clone());
                    // the row
                    div()
                        .w_full()
                        .child(
                            RouteAnchor {
                                label: exact(label),
                                icon: AnchorIcon::Glyph(glyph),
                                subtitle: None,
                                active: active_item == Some(item_id),
                                favorite: false,
                                focus_id: item_id.to_string(),
                                navigation_order: None,
                                navigation_overrides: Some(
                                    item_overrides
                                        .clone()
                                        .with(FocusDirection::Up, up)
                                        .with(FocusDirection::Down, down),
                                ),
                                actions: Some(actions),
                                on_click: Some(go),
                                collapsed,
                            }
                            .render(),
                        )
                        .into_any_element()
                })
                .collect();
            let last_route = routes.last().map(|r| r.0);
            let power_overrides = item_overrides
                .clone()
                .with(
                    FocusDirection::Up,
                    get_item_focus_target(
                        last_route.unwrap_or(ids::BIG_PICTURE_SIDEBAR_PROFILE_ID),
                    ),
                )
                .with(
                    FocusDirection::Down,
                    get_item_focus_target(ids::BIG_PICTURE_SIDEBAR_LIBRARY_FILTER_ALL_ID),
                );
            let open_power = {
                let this = this.clone();
                Handler::new(move |_, cx| {
                    let _ = this.update(cx, |root, cx| {
                        if root.sidebar.power.is_none() {
                            root.sidebar.power = Some(super::power_menu::PowerMenuState::new());
                        }
                        cx.notify();
                    });
                })
            };
            let power = FocusItem::new(ids::BIG_PICTURE_SIDEBAR_POWER_ID)
                .label(exact("Power").to_string())
                .primary(open_power.clone())
                .on_click(open_power)
                .navigation_overrides(power_overrides)
                .wrap(
                    anchor_box(
                        ids::BIG_PICTURE_SIDEBAR_POWER_ID,
                        false,
                        false,
                        false,
                        collapsed,
                    )
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .size(px(24.))
                            .child(icon("power", 24., theme::text())),
                    )
                    .when(expanded, |d| {
                        d.child(
                            div()
                                .text_size(px(14.))
                                .line_height(px(16.))
                                .whitespace_nowrap()
                                .child(exact("Power")),
                        )
                    }),
                );
            // Text antialiasing: the sidebar's labels are grayscale (over its
            // opaque background) and LCD only on a focused row's own
            // background, so its parts are layers that leave the container's
            // background out.
            let router = div()
                .compositing_layer()
                .w_full()
                .flex()
                .flex_col()
                .justify_center()
                .items_start()
                .gap(px(theme::SPACING_UNIT / 2.))
                .px(px(theme::spacing(3.)))
                .children(route_rows)
                .child(
                    div()
                        .w_full()
                        .map(|d| if collapsed { d.w(px(48.)) } else { d })
                        .child(power),
                );
            // the power menu while open: a portal
            let power_menu = self.render_power_menu(window, cx);
            self.portals.extend(power_menu);

            // ---- the library
            let library =
                self.render_sidebar_library(&pathname, &content_entry, expanded, window, cx);

            div()
                .id("sidebar-container")
                .absolute()
                .left_0()
                .top_0()
                .bottom_0()
                .flex()
                .flex_col()
                .items_start()
                .w(px(if expanded {
                    EXPANDED_WIDTH
                } else {
                    COLLAPSED_WIDTH
                }))
                .bg(theme::background())
                // a 16px shadow, 4px to the right, black at 0.6
                .shadow(vec![crate::big_picture::components::css_shadow(
                    4.,
                    0.,
                    16.,
                    crate::big_picture::theme::black(0.6),
                )])
                .child(nav::elements::region_probe(
                    ids::BIG_PICTURE_SIDEBAR_REGION_ID,
                ))
                .on_hover({
                    let this = this.clone();
                    move |hovered, window, cx| {
                        let hovered = *hovered;
                        let _ = this.update(cx, |root, cx| {
                            if root.sidebar.hovered != hovered {
                                root.sidebar.hovered = hovered;
                                // the search field keeps the keyboard
                                // when the pointer leaves
                                cx.notify();
                            }
                            let _ = window;
                        });
                    }
                })
                // the profile
                .child(
                    div()
                        .compositing_layer()
                        .w_full()
                        .flex()
                        .flex_col()
                        .child(profile),
                )
                .child(divider::horizontal(32., theme::spacing(3.5)))
                .child(router)
                .child(divider::horizontal(32., theme::spacing(3.5)))
                .child(library)
                .into_any_element()
        });

        // the overlay
        let overlay_t = self.sidebar.overlay.value(now);
        let overlay = div()
            .id("sidebar-drawer-overlay")
            .absolute()
            .inset_0()
            .bg(crate::big_picture::theme::black(0.5))
            .opacity(overlay_t)
            // over the header and the page: a press ends here, so nothing
            // under it gets one, and it still blurs a text field as the
            // root's press does (no occlusion: the root still sees the
            // pointer)
            .when(expanded, |d| {
                d.on_any_mouse_down(|_, _, cx| cx.stop_propagation())
                    .on_any_mouse_down(|_, window, cx| nav::input::press_blur(window, cx))
            })
            .when(expanded && pointer, |d| {
                let this = this.clone();
                d.on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                    let _ = this.update(cx, |root, cx| root.sidebar_overlay_pressed(window, cx));
                })
            })
            .into_any_element();
        // the game menu (after the sidebar in the tree)
        self.render_sidebar_game_menu(window, cx);
        self.render_sidebar_pending_action(window, cx);
        // its own layer portal (the page modals' layer)
        let _ = self.sidebar.download_modal.render(window, cx);
        // the game settings modal while open: the record of the game it was
        // opened for (portals into the layer)
        let settings_game = self.sidebar.settings_modal.visible().then(|| {
            crate::big_picture::library::with_store(|s| {
                s.download_library()
                    .iter()
                    .find(|g| self.sidebar.settings_modal.is_for(g))
                    .cloned()
            })
        });
        let _ = self
            .sidebar
            .settings_modal
            .render(settings_game.flatten().as_ref(), window, cx);
        (sidebar, overlay)
    }

    fn render_sidebar_library(
        &mut self,
        pathname: &str,
        content_entry: &FocusOverrideTarget,
        expanded: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let this = cx.entity().downgrade();
        let collapsed = !expanded;
        let (games, sorted) = self.sidebar_games();
        // the search matches titles
        let query = self.sidebar.search_value.to_lowercase();
        let filtered = if query.is_empty() {
            sorted
        } else {
            match &self.sidebar.searched {
                Some((of, by, filtered)) if Rc::ptr_eq(of, &sorted) && *by == query => {
                    filtered.clone()
                }
                _ => {
                    let filtered: Rc<Vec<usize>> = Rc::new(
                        sorted
                            .iter()
                            .copied()
                            .filter(|&i| games[i].title().to_lowercase().contains(&query))
                            .collect(),
                    );
                    self.sidebar.searched = Some((sorted, query, filtered.clone()));
                    filtered
                }
            }
        };
        let empty_message = if games.is_empty() {
            exact("No games in library")
        } else if !self.sidebar.search_value.trim().is_empty() {
            exact("No games found")
        } else {
            exact("No games here")
        };
        let selected = self.sidebar.filter;
        let selected_focus = selected.focus_id();
        let first_game_focus = filtered.first().map(|&i| {
            ids::get_big_picture_sidebar_library_game_focus_id(
                games[i].shop(),
                games[i].object_id(),
            )
        });

        // the search field
        let search = Input {
            state: &self.sidebar.search,
            focus_id: ids::BIG_PICTURE_SIDEBAR_LIBRARY_SEARCH_ID,
            placeholder: exact("Search"),
            icon_left: Some("magnifying-glass"),
            navigation_overrides: Some(
                FocusOverrides::new()
                    .with(FocusDirection::Left, FocusOverrideTarget::Block)
                    .with(FocusDirection::Right, content_entry.clone())
                    .with(
                        FocusDirection::Up,
                        get_item_focus_target(ids::BIG_PICTURE_SIDEBAR_POWER_ID),
                    )
                    .with(FocusDirection::Down, get_item_focus_target(selected_focus)),
            ),
            collapsed,
        }
        .render(window);

        // the filters
        let filter_down = match &first_game_focus {
            Some(id) => get_item_focus_target(id),
            None => FocusOverrideTarget::Block,
        };
        let now = std::time::Instant::now();
        let mut anim_values = [(0f32, 0f32, 0f32); 4];
        for (index, &(filter, _, _, focus_id)) in FILTERS.iter().enumerate() {
            let on = filter == selected && expanded;
            let lit = on
                || nav::is_focus_visible(focus_id)
                || (self.sidebar.filter_hover == Some(index) && nav::pointer_events());
            let anim = &mut self.sidebar.filter_anims[index];
            anim.size.set(if on { 1. } else { 0. }, now);
            anim.color.set(if lit { 1. } else { 0. }, now);
            if on {
                anim.label.set(1., now);
            } else if collapsed {
                // collapsing hides the label at once
                anim.label.jump(0.);
            } else {
                anim.label.set(0., now);
            }
            if anim.size.running(now) || anim.color.running(now) || anim.label.running(now) {
                window.request_animation_frame();
            }
            anim_values[index] = (
                anim.size.value(now),
                anim.color.value(now),
                anim.label.value(now),
            );
        }
        let filters: Vec<AnyElement> = FILTERS
            .iter()
            .enumerate()
            .filter_map(|(index, &(filter, _, label, focus_id))| {
                let active = filter == selected;
                let (size_t, color_t, label_t) = anim_values[index];
                let left = match index.checked_sub(1) {
                    Some(i) => get_item_focus_target(FILTERS[i].3),
                    None => FocusOverrideTarget::Block,
                };
                let right = match FILTERS.get(index + 1) {
                    Some(next) => get_item_focus_target(next.3),
                    None => content_entry.clone(),
                };
                let down = if focus_id == selected_focus {
                    filter_down.clone()
                } else {
                    get_item_focus_target(selected_focus)
                };
                let pick = {
                    let this = this.clone();
                    Handler::new(move |_, cx| {
                        let _ = this.update(cx, |root, cx| root.set_library_filter(filter, cx));
                    })
                };
                let focus_visible = nav::is_focus_visible(focus_id);
                let pointer = nav::pointer_events();
                let item = FocusItem::new(focus_id)
                    .label(exact(label).to_string())
                    .primary(pick.clone())
                    .on_click(pick)
                    .navigation_overrides(
                        FocusOverrides::new()
                            .with(FocusDirection::Left, left)
                            .with(FocusDirection::Right, right)
                            .with(
                                FocusDirection::Up,
                                get_item_focus_target(ids::BIG_PICTURE_SIDEBAR_LIBRARY_SEARCH_ID),
                            )
                            .with(FocusDirection::Down, down),
                    );
                // collapsed: only the active filter shows, 44px, no fill
                if collapsed && !active {
                    // hidden: still declared, with no box
                    item.declare(None);
                    return None;
                }
                let color = crate::theme::mix(theme::text_secondary(), hex_body(), color_t);
                let hover = {
                    let this = this.clone();
                    move |hovered: &bool, _: &mut Window, cx: &mut gpui::App| {
                        let hovered = *hovered;
                        let _ = this.update(cx, |root, cx| {
                            let next = if hovered {
                                Some(index)
                            } else if root.sidebar.filter_hover == Some(index) {
                                None
                            } else {
                                root.sidebar.filter_hover
                            };
                            if next != root.sidebar.filter_hover {
                                root.sidebar.filter_hover = next;
                                cx.notify();
                            }
                        });
                    }
                };
                let el = div()
                    .id(SharedString::from(focus_id))
                    .relative()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .h(px(44.))
                    .min_w(px(44.))
                    .rounded(px(theme::SPACING_UNIT))
                    .overflow_hidden()
                    // width 44 -> 148, padding 0 -> 0 12px, background
                    .w(px(44. + 104. * size_t))
                    .px(px(theme::spacing(3.) * size_t))
                    .bg(crate::big_picture::theme::white(0.15 * size_t))
                    .text_color(color)
                    .when(pointer, |d| d.on_hover(hover))
                    .when(focus_visible && expanded, |d| {
                        // a 1px inset ring of `--primary` at 45%
                        d.shadow(vec![
                            gpui::BoxShadow::new(
                                px(0.),
                                px(0.),
                                crate::big_picture::theme::white(0.45),
                            )
                            .spread_radius(px(1.))
                            .inset(),
                        ])
                    })
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .size(px(24.))
                            .child(icon(filter.icon(), 24., color)),
                    )
                    .when(size_t > 0. || label_t > 0., |d| {
                        // margin-left 0 -> 4px, max-width 0 -> 100px
                        d.child(
                            div()
                                .ml(px(theme::SPACING_UNIT * size_t))
                                .max_w(px(100. * size_t))
                                .min_w_0()
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .opacity(label_t)
                                .text_size(px(14.))
                                .line_height(theme::normal_line_height(14.))
                                .child(exact(label)),
                        )
                    });
                Some(item.wrap(el).into_any_element())
            })
            .collect();

        // the list (virtualized)
        let count = filtered.len();
        let scroll = self.sidebar.list_scroll.clone();
        let list_bounds = nav::scroll_bounds(LIST_SCROLL_ID);
        let offset_y = -f32::from(scroll.offset().y);
        let viewport_h = list_bounds
            .map(|b| f32::from(b.size.height))
            .unwrap_or(f32::from(window.viewport_size().height));
        let first = ((offset_y / ROW_PITCH).floor().max(0.) as usize).saturating_sub(OVERSCAN);
        let last = (((offset_y + viewport_h) / ROW_PITCH).ceil() as usize + OVERSCAN).min(count);
        let scale = window.scale_factor();
        let icon_px = (32. * scale).ceil() as u32;
        let mut wanted = HashSet::new();
        for &i in filtered.get(first..last).unwrap_or_default() {
            if let Some(url) = icon_url(&games[i]) {
                wanted.insert(url);
            }
        }
        self.sidebar.icons.set_wanted(wanted.clone());
        for url in &wanted {
            self.sidebar
                .icons
                .request(url, Recipe::ChromiumSquare { px: icon_px }, icon_px);
        }
        let normalized = ids::normalize_big_picture_pathname(pathname);
        let active_game = ids::get_big_picture_game_route_match(&normalized);
        let list_content = nav::elements::in_scroll(LIST_SCROLL_ID, || {
            Group::vertical(ids::BIG_PICTURE_SIDEBAR_LIBRARY_LIST_REGION_ID).scope(|| {
                let anchor_at = |index: usize, icon: AnchorIcon, subtitle: Option<SharedString>| {
                    let game = &games[filtered[index]];
                    let focus_id = ids::get_big_picture_sidebar_library_game_focus_id(
                        game.shop(),
                        game.object_id(),
                    );
                    let active = active_game
                        .as_ref()
                        .is_some_and(|g| g.shop == game.shop() && g.object_id == game.object_id());
                    let mut overrides =
                        FocusOverrides::new().with(FocusDirection::Right, content_entry.clone());
                    if index == 0 {
                        overrides.set(
                            FocusDirection::Up,
                            Some(get_item_focus_target(selected_focus)),
                        );
                    }
                    if index + 1 == count {
                        overrides.set(FocusDirection::Down, Some(FocusOverrideTarget::Block));
                    }
                    let mut actions = FocusItemActions::default();
                    actions.primary = FocusItemPrimaryAction::Null;
                    // Y: the menu at the row's center
                    actions.press.y = Some({
                        let this = this.clone();
                        let game_id = game.id().to_string();
                        let focus_id = focus_id.clone();
                        Handler::new(move |_, cx| {
                            let Some(rect) = nav::item_bounds(&focus_id) else {
                                return;
                            };
                            let at = (
                                f32::from(rect.left() + rect.size.width / 2.),
                                f32::from(rect.top() + rect.size.height / 2.),
                            );
                            let (game_id, focus_id) = (game_id.clone(), focus_id.clone());
                            let _ = this.update(cx, |root, cx| {
                                root.sidebar_open_game_menu(game_id, at, focus_id, cx)
                            });
                        })
                    });
                    let go = {
                        let this = this.clone();
                        let path = format!("/game/{}/{}", game.shop(), game.object_id());
                        Handler::new(move |_, cx| {
                            let _ = this.update(cx, |root, cx| root.navigate(&path, false, cx));
                        })
                    };
                    RouteAnchor {
                        label: game.title().to_string().into(),
                        icon,
                        subtitle,
                        active,
                        favorite: game.flag("favorite"),
                        focus_id,
                        navigation_order: Some(index as f64),
                        navigation_overrides: Some(overrides),
                        actions: Some(actions),
                        on_click: Some(go),
                        collapsed,
                    }
                };
                let items = match &self.sidebar.rows {
                    Some(rows)
                        if Rc::ptr_eq(&rows.games, &games)
                            && Rc::ptr_eq(&rows.filtered, &filtered)
                            && rows.filter == selected
                            && rows.content_entry == *content_entry
                            && rows.pathname == normalized =>
                    {
                        rows.items.clone()
                    }
                    _ => {
                        let items = nav::elements::block(
                            ids::BIG_PICTURE_SIDEBAR_LIBRARY_LIST_REGION_ID,
                            || {
                                for index in 0..count {
                                    anchor_at(index, AnchorIcon::Empty, None).mount();
                                }
                            },
                        );
                        self.sidebar.rows = Some(RowItems {
                            games: games.clone(),
                            filtered: filtered.clone(),
                            filter: selected,
                            content_entry: content_entry.clone(),
                            pathname: normalized.clone(),
                            items: items.clone(),
                        });
                        items
                    }
                };
                nav::elements::declare_block(
                    &items,
                    Rc::new(move |index| {
                        list_bounds.map(|b| {
                            Bounds::new(
                                point(
                                    b.origin.x,
                                    b.origin.y + px(index as f32 * ROW_PITCH - offset_y),
                                ),
                                size(b.size.width, px(ROW_HEIGHT)),
                            )
                        })
                    }),
                );
                let mut rows = Vec::new();
                for index in first..last {
                    let game = &games[filtered[index]];
                    let icon = match icon_url(game) {
                        Some(url) => AnchorIcon::Game(
                            self.sidebar.icons.get(&url).map(|art| art.image.clone()),
                        ),
                        None => AnchorIcon::Empty,
                    };
                    let anchor = anchor_at(index, icon, game_status(game, cx));
                    // a right-click: the menu at the pointer
                    let this = this.clone();
                    let game_id = game.id().to_string();
                    let focus_id = anchor.focus_id.clone();
                    let right_click =
                        move |event: &gpui::MouseDownEvent, _: &mut Window, cx: &mut gpui::App| {
                            cx.stop_propagation();
                            let at = (f32::from(event.position.x), f32::from(event.position.y));
                            let (game_id, focus_id) = (game_id.clone(), focus_id.clone());
                            let _ = this.update(cx, |root, cx| {
                                root.sidebar_open_game_menu(game_id, at, focus_id, cx)
                            });
                        };
                    rows.push(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .top(px(index as f32 * ROW_PITCH))
                            .h(px(ROW_HEIGHT))
                            .on_mouse_down(gpui::MouseButton::Right, right_click)
                            .child(anchor.render())
                            .into_any_element(),
                    );
                }
                div()
                    .relative()
                    .w_full()
                    .h(px((count as f32 * ROW_PITCH - theme::SPACING_UNIT).max(0.)))
                    .children(rows)
                    .into_any_element()
            })
        });

        let list = div()
            .id("sidebar-library-list-region")
            .relative()
            .w_full()
            .flex_1()
            .min_h_0()
            .child(nav::elements::region_probe(
                ids::BIG_PICTURE_SIDEBAR_LIBRARY_LIST_REGION_ID,
            ))
            .child(nav::elements::scroll_probe(LIST_SCROLL_ID, &scroll))
            .child(
                div()
                    .id("sidebar-library-scroll")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&scroll)
                    .map(|d| {
                        if count == 0 {
                            d.when(expanded, |d| {
                                d.child(
                                    div()
                                        .w_full()
                                        .py(px(theme::spacing(6.)))
                                        .px(px(theme::spacing(2.)))
                                        .text_color(theme::text_secondary())
                                        .text_size(px(14.))
                                        .line_height(theme::normal_line_height(14.))
                                        .text_center()
                                        .child(empty_message),
                                )
                            })
                        } else {
                            d.child(list_content)
                        }
                    }),
            );

        // the library (a layer: see the routes' note on antialiasing)
        div()
            .compositing_layer()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .flex()
            .flex_col()
            .items_start()
            .w_full()
            .gap(px(theme::spacing(3.)))
            .px(px(theme::spacing(3.)))
            .child(div().w_full().child(search))
            .child(
                div()
                    .flex()
                    .map(|d| {
                        if collapsed {
                            d.flex_col().items_start().w(px(44.))
                        } else {
                            d.items_center().w_full()
                        }
                    })
                    .gap(px(theme::spacing(2.)))
                    .overflow_hidden()
                    .children(filters),
            )
            .child(list)
            .into_any_element()
    }
}

/// The body text colour (the filters' lit colour).
fn hex_body() -> gpui::Rgba {
    crate::theme::hex(crate::theme::BODY)
}

#[allow(dead_code)]
fn _bounds_type(_: Bounds<Pixels>) {}
