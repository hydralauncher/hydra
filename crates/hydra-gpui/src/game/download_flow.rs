//! A game's download options and starting a download: the download sources
//! from the API (the downloadable repacks, hoster availability), the repacks
//! modal and the download settings modal.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, BoxShadow, Context, Entity, FontWeight, InteractiveElement, IntoElement,
    MotionDurationExt, ParentElement, SharedString, StatefulInteractiveElement, Styled, Window,
    div, millis, prelude::*, px, svg,
};
use gpui_elements::editable_text::{EditableTextState, TextChanged};
use hydra_core::api::Options;
use hydra_core::download_sources;
use hydra_core::repacks::{self, DownloadOption, Downloader, OptionsContext};
use hydra_db::keys;
use serde_json::{Value, json};

use super::GamePage;
use crate::app::{self, tr, tr_with};
use crate::assets::icon;
use crate::components::checkbox::checkbox;
use crate::components::modal::{ModalAnim, ModalSpec, modal_frame};
use crate::components::text_field::{FieldTheme, text_field, text_state};
use crate::components::{ButtonTheme, button};
use crate::services::{downloads, features};
use crate::theme::{self, Tween, black, ease, hex, white};
use crate::ui_thread;

/// The repacks modal's state (one per game page).
pub struct Repacks {
    pub generation: u64,
    /// `features::revision()` the list was filtered with.
    pub features: u64,
    pub loaded: bool,
    pub list: Vec<Value>,
    /// Download sources, newest first: (name, id).
    pub sources: Vec<(String, String)>,
    pub filter: Entity<EditableTextState>,
    pub filter_text: String,
    pub selected_sources: Vec<String>,
    pub drawer: Tween,
    pub drawer_open: bool,
    /// `downloadSourcesSinceValue`: repacks created after it are "new".
    pub last_check: Option<String>,
    /// enableNewDownloadOptionsBadges (on unless false).
    pub badges: bool,
    /// `game.download.uri`: the option it came from is the "Last downloaded
    /// option".
    pub last_download_uri: Option<String>,
    /// The source grid: at most 200px tall, then it scrolls.
    pub grid_scroll: crate::components::ScrollArea,
    pub viewed: Vec<String>,
    pub anim: Option<ModalAnim>,
    _filter_sub: gpui::Subscription,
}

impl Repacks {
    pub fn new(cx: &mut Context<GamePage>) -> Self {
        let filter = text_state(cx);
        let sub = cx.subscribe(
            &filter,
            |page: &mut GamePage, state, _: &TextChanged, cx| {
                let text = state.read(cx).as_str().to_string();
                crate::services::analytics::searched("download_options", &text);
                if let Some(r) = page.download.repacks_state.as_mut() {
                    r.filter_text = text;
                }
                cx.notify();
            },
        );
        Repacks {
            generation: 0,
            features: features::revision(),
            loaded: false,
            list: Vec::new(),
            sources: Vec::new(),
            filter,
            filter_text: String::new(),
            selected_sources: Vec::new(),
            drawer: Tween::new(0.0, 300.0, ease),
            drawer_open: false,
            last_check: None,
            badges: true,
            last_download_uri: None,
            grid_scroll: crate::components::ScrollArea::new(),
            viewed: Vec::new(),
            anim: None,
            _filter_sub: sub,
        }
    }
}

/// The download settings modal's state.
pub struct Settings {
    pub repack: Value,
    pub options: Vec<DownloadOption>,
    /// The hosters that are still checking their links.
    pub checking: Vec<Downloader>,
    /// The check whose answers count; a modal opened later has its own.
    check: Arc<()>,
    /// The links the hosters could tell, and whether they work.
    pub checked: Vec<(String, bool)>,
    pub selected: Option<Downloader>,
    /// The user picked a hoster whose links seem to be offline.
    pub picked_offline: bool,
    pub check_in: Tween,
    pub path: String,
    pub free_space: Option<u64>,
    pub writable: Option<bool>,
    pub generation: u64,
    pub extract: bool,
    pub delete_archives: bool,
    pub starting: bool,
    pub has_active_download: bool,
    pub anim: ModalAnim,
    /// The `downloader:magnet` key of an option served as one archive.
    pub single_archive_key: Option<String>,
}

#[derive(Default)]
pub struct DownloadFlow {
    pub repacks_state: Option<Repacks>,
    pub settings: Option<Settings>,
    /// The Real-Debrid info modal (a debrid option without a token).
    pub debrid_info: Option<ModalAnim>,
    /// The torrent step (TorBox / Real-Debrid file selection).
    pub torrent: Option<super::torrent_step::TorrentStep>,
    /// Where the settings' and the step's download buttons sit (the flight
    /// starts from the one clicked).
    pub settings_button: BoundsCell,
    pub torrent_button: BoundsCell,
    pub epic_button: BoundsCell,
    /// The Epic install modal (stacked on the repacks modal).
    pub epic: Option<super::epic_install::EpicInstall>,
    /// The hero's Epic update check.
    pub epic_update: super::epic_update::EpicUpdate,
    /// The save conflict / play offline modals after a failed Epic launch.
    pub epic_launch: super::epic_launch_ui::EpicLaunchUi,
}

pub type BoundsCell = std::rc::Rc<std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>>>;

/// `el` with its bounds written to `cell` each frame.
pub fn track_bounds(el: impl IntoElement, cell: &BoundsCell) -> gpui::Div {
    let cell = cell.clone();
    div().relative().child(el).child(
        gpui::canvas(move |b, _, _| cell.set(Some(b)), |_, _, _, _| {})
            .absolute()
            .inset_0(),
    )
}

impl DownloadFlow {
    pub fn running(&self, now: Instant) -> bool {
        self.repacks_state.as_ref().is_some_and(|r| {
            r.drawer.running(now) || r.anim.as_ref().is_some_and(|a| a.running(now))
        }) || self
            .settings
            .as_ref()
            .is_some_and(|s| s.anim.running(now) || s.check_in.running(now))
            || self.debrid_info.as_ref().is_some_and(|a| a.running(now))
            || self.torrent.as_ref().is_some_and(|t| t.running(now))
            || self.epic.as_ref().is_some_and(|e| e.running(now))
            || self.epic_launch.running(now)
    }

    /// A modal of the flow is up (the page ignores the wheel; Escape closes it).
    pub fn is_open(&self) -> bool {
        self.settings.is_some()
            || self.debrid_info.is_some()
            || self.epic.is_some()
            || self.epic_launch.is_open()
            || self
                .repacks_state
                .as_ref()
                .is_some_and(|r| r.anim.is_some())
    }

    /// The settings modal pulses its online dots (an endless animation).
    pub fn pulsing(&self) -> bool {
        self.settings.as_ref().is_some_and(|s| {
            s.starting || (!s.anim.closing && s.options.iter().any(|o| o.available))
        })
    }
}

impl GamePage {
    fn flow(&mut self) -> &mut Repacks {
        self.download.repacks_state.as_mut().expect("repacks state")
    }

    /// The download options for this page (on open).
    pub(crate) fn fetch_download_options(&mut self, cx: &mut Context<Self>) {
        if self.download.repacks_state.is_none() {
            self.download.repacks_state = Some(Repacks::new(cx));
        }
        let shop = self.route.shop.clone();
        let object_id = self.route.object_id.clone();
        let r = self.flow();
        r.generation += 1;
        r.features = features::revision();
        r.list.clear();
        r.loaded = false;
        r.viewed.clear();
        let generation = r.generation;
        // a custom game is in no catalogue: its options are found by its title
        let title = (shop == "custom").then(|| self.title.to_string());
        let (api, db) = (app::api(), app::db());
        let multipart = features::enabled("MULTIPART_HOSTER_DOWNLOADS");
        let enabled = features::enabled_downloaders();
        let weak = cx.entity().downgrade();
        std::thread::spawn(move || {
            let downloads = match title {
                Some(title) => download_sources::downloads_by_title(&db, &title),
                None => download_sources::downloads(&db, &shop, &object_id),
            };
            let options = repacks::filter_downloadable(downloads, multipart, &enabled);
            let source_rows: Vec<(String, String)> = download_sources::stored(&db)
                .iter()
                .map(|source| {
                    let text = |key: &str| {
                        source
                            .get(key)
                            .and_then(Value::as_str)
                            .filter(|text| !text.is_empty())
                    };
                    let name = text("name").or_else(|| text("url")).unwrap_or_default();
                    (name.to_string(), download_sources::id_of(source))
                })
                .collect();
            let publish = |options: Vec<Value>, rows: Vec<(String, String)>| {
                let weak = weak.clone();
                ui_thread::invoke(move |cx| {
                    let _ = weak.update(cx, |page, cx| {
                        let r = page.flow();
                        if r.generation == generation {
                            r.list = options;
                            r.sources = rows;
                            r.loaded = true;
                            page.refresh_settings_options(cx);
                            cx.notify();
                        }
                    });
                });
            };
            publish(options.clone(), source_rows.clone());
            // the hosters' availability, after the list is on screen
            let urls = repacks::hoster_availability_uris(&options);
            if urls.is_empty() {
                return;
            }
            if let Ok(response) = api.post(
                "/hosters/availability",
                &json!({ "urls": urls }),
                Options::public(),
            ) {
                let results = availability_results(&response);
                if !results.is_empty() {
                    let mut options = options;
                    repacks::apply_hoster_availability(&mut options, &results);
                    publish(options, source_rows);
                }
            }
        });
    }

    /// Asks again once the feature flags changed: they decide which hosters
    /// and debrid services the list has.
    pub(crate) fn refresh_download_options(&mut self, cx: &mut Context<Self>) {
        if self
            .download
            .repacks_state
            .as_ref()
            .is_some_and(|r| r.features != features::revision())
        {
            self.fetch_download_options(cx);
        }
    }

    /// The hero's "Open download options".
    pub(crate) fn open_repacks(&mut self, cx: &mut Context<Self>) {
        let db = app::db();
        let badges = app::preferences()
            .get("enableNewDownloadOptionsBadges")
            .and_then(Value::as_bool)
            != Some(false);
        let last_check = if badges {
            db.get_utf8(keys::DOWNLOAD_SOURCES_SINCE_VALUE)
        } else {
            None
        };
        let key = format!("{}:{}", self.route.shop, self.route.object_id);
        let last_download_uri = db
            .get_in::<Value>(keys::DOWNLOADS, &key)
            .and_then(|d| d.get("uri").and_then(Value::as_str).map(str::to_string))
            .filter(|uri| !uri.is_empty());
        // the game's "+N" badge goes once its options were seen
        let flagged = db
            .get_in::<Value>(keys::GAMES, &key)
            .and_then(|g| g.get("newDownloadOptionsCount").and_then(Value::as_f64))
            .is_some_and(|count| count > 0.0);
        if flagged {
            ui_thread::spawn(
                "clear-new-download-options",
                move || {
                    hydra_core::library_actions::update_game_record(&db, &key, |game| {
                        game.remove("newDownloadOptionsCount");
                    })
                    .is_ok()
                },
                |_, cx| crate::shell::reload_library(cx),
            );
        }
        let r = self.flow();
        r.last_check = last_check;
        r.badges = badges;
        r.last_download_uri = last_download_uri;
        // HYDRA_DEV_REPACKS_DRAWER=1: the source filter starts open (screenshots)
        if std::env::var_os("HYDRA_DEV_REPACKS_DRAWER").is_some() {
            r.drawer_open = true;
            r.drawer.jump(1.0);
        }
        r.anim = Some(ModalAnim::opening());
        cx.notify();
    }

    pub(crate) fn close_repacks(&mut self, cx: &mut Context<Self>) {
        if let Some(r) = self.download.repacks_state.as_mut()
            && let Some(anim) = r.anim.as_mut()
        {
            anim.close();
        }
        cx.notify();
    }

    /// `HYDRA_DEV_DOWNLOAD_SETTINGS=<links>` with `--modal`: the download
    /// settings modal for a sample repack with those links (with
    /// HYDRA_DEV_TORRENT_FILES, the torrent's file step works offline).
    pub(crate) fn open_dev_download_settings(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(uri) = std::env::var("HYDRA_DEV_DOWNLOAD_SETTINGS")
            .ok()
            .filter(|u| !u.is_empty())
        else {
            return false;
        };
        let repack = serde_json::json!({
            "id": "dev-repack",
            "title": "Sample option",
            "fileSize": "1.2 GB",
            "uris": uri.split_whitespace().collect::<Vec<_>>(),
            "uploadDate": null,
            "downloadSourceId": "dev",
            "downloadSourceName": "Dev",
        });
        self.open_settings(repack, cx);
        true
    }

    /// The repack's download methods with the tokens and feature flags of now.
    fn settings_options(repack: &Value, cx: &gpui::App) -> Vec<DownloadOption> {
        let prefs = app::preferences();
        let token = |key: &str| {
            prefs
                .get(key)
                .and_then(Value::as_str)
                .is_some_and(|t| !t.is_empty())
        };
        let ctx = OptionsContext {
            real_debrid_token: token("realDebridApiToken"),
            premiumize_token: token("premiumizeApiToken"),
            all_debrid_token: token("allDebridApiToken"),
            torbox_token: token("torBoxApiToken"),
            subscription: app::session(cx).read(cx).has_subscription,
        };
        repack
            .as_object()
            .map(|r| repacks::download_options(r, &ctx, &features::enabled_downloaders()))
            .unwrap_or_default()
    }

    /// The open settings modal after the list was read again: its option from
    /// the new list and the methods of now. The picked method stays while it is
    /// available.
    fn refresh_settings_options(&mut self, cx: &mut Context<Self>) {
        let list = self.download.repacks_state.as_ref().map(|r| &r.list);
        let Some(s) = self
            .download
            .settings
            .as_mut()
            .filter(|s| !s.starting && !s.anim.closing)
        else {
            return;
        };
        if let Some(id) = s.repack.get("id")
            && let Some(repack) = list
                .into_iter()
                .flatten()
                .find(|repack| repack.get("id") == Some(id))
        {
            s.repack = repack.clone();
        }
        repacks::apply_hoster_availability(std::slice::from_mut(&mut s.repack), &s.checked);
        s.options = Self::settings_options(&s.repack, cx);
        let available: Vec<Downloader> = s
            .options
            .iter()
            .filter(|o| o.available)
            .map(|o| o.downloader)
            .collect();
        let picked_offline = s.picked_offline;
        let keep = |d: Downloader| {
            available.contains(&d)
                || (picked_offline && s.options.iter().any(|o| o.downloader == d && o.offline))
        };
        if !s.selected.is_some_and(keep) {
            s.picked_offline = false;
            let before = s.selected;
            s.selected = repacks::default_downloader(&available);
            if s.selected != before {
                self.reset_torrent_step(cx);
            }
        }
    }

    /// Asks the hosters whether the links of the open settings modal work.
    fn check_links(&mut self, cx: &mut Context<Self>) {
        let weak = cx.entity().downgrade();
        let Some(s) = self.download.settings.as_mut() else {
            return;
        };
        let check = s.check.clone();
        let downloaders = s.options.iter().filter(|o| o.available);
        s.checking = crate::services::hosters::check(
            &s.repack,
            downloaders.map(|o| o.downloader),
            move |downloader, results, cx| {
                let _ = weak.update(cx, |page, cx| {
                    let settings = page.download.settings.as_mut();
                    // the modal may be another one by now
                    let Some(s) = settings.filter(|s| Arc::ptr_eq(&s.check, &check)) else {
                        return;
                    };
                    s.checking.retain(|d| *d != downloader);
                    s.checked.extend(results);
                    page.refresh_settings_options(cx);
                    cx.notify();
                });
            },
        );
    }

    fn open_settings(&mut self, repack: Value, cx: &mut Context<Self>) {
        let prefs = app::preferences();
        let options = Self::settings_options(&repack, cx);
        let available: Vec<Downloader> = options
            .iter()
            .filter(|o| o.available)
            .map(|o| o.downloader)
            .collect();
        let flag = |key: &str| prefs.get(key).and_then(Value::as_bool).unwrap_or(true);
        let platform = (self.route.shop == "launchbox")
            .then(|| repack.get("platform").and_then(Value::as_str))
            .flatten();
        let path = download_directory(&app::db(), &prefs, platform);
        let mut check_in = Tween::new(0.0, 450.0, |t| {
            theme::cubic_bezier(0.34, 1.56, 0.64, 1.0, t)
        });
        check_in.set(1.0, Instant::now());
        self.download.settings = Some(Settings {
            repack,
            options,
            checking: Vec::new(),
            check: Arc::default(),
            checked: Vec::new(),
            selected: repacks::default_downloader(&available),
            picked_offline: false,
            check_in,
            path: String::new(),
            free_space: None,
            writable: None,
            generation: 0,
            extract: flag("extractFilesByDefault"),
            delete_archives: flag("deleteArchiveFilesAfterExtractionByDefault"),
            starting: false,
            has_active_download: downloads::has_active_download(cx),
            anim: ModalAnim::opening(),
            single_archive_key: None,
        });
        self.check_links(cx);
        self.reset_torrent_step(cx);
        self.set_download_path(path, cx);
    }

    /// The chosen folder's free space and write permission.
    fn set_download_path(&mut self, path: String, cx: &mut Context<Self>) {
        let Some(s) = self.download.settings.as_mut() else {
            return;
        };
        s.generation += 1;
        s.path = path.clone();
        s.free_space = None;
        s.writable = None;
        let generation = s.generation;
        let check_write = features::enabled("CHECK_DOWNLOAD_WRITE_PERMISSION");
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "disk-check",
            move || {
                let folder = PathBuf::from(&path);
                let free = existing_ancestor(&folder).and_then(|p| fs2::available_space(p).ok());
                let writable = !check_write || { can_write(&folder) };
                (free, writable)
            },
            move |(free, writable), cx| {
                let _ = weak.update(cx, |page, cx| {
                    if let Some(s) = page.download.settings.as_mut()
                        && s.generation == generation
                    {
                        s.free_space = free;
                        s.writable = Some(writable);
                        cx.notify();
                    }
                });
            },
        );
        cx.notify();
    }

    fn close_settings(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.download.settings.as_mut() {
            s.anim.close();
            s.single_archive_key = None;
        }
        self.reset_torrent_step(cx);
        cx.notify();
    }

    /// The selected option's magnet, when its files can be chosen (a
    /// torrent, or TorBox and Real-Debrid with a token).
    fn selected_magnet(&self) -> Option<(Downloader, String)> {
        let s = self.download.settings.as_ref()?;
        let downloader = s.selected?;
        let uri = repacks::uri_for(s.repack.as_object()?, downloader)?;
        super::torrent_files::can_choose(downloader, &uri, &app::preferences())
            .then_some((downloader, uri))
    }

    /// Starts the download (or adds it to the queue while one runs) with
    /// the chosen downloader and folder.
    fn start_download(&mut self, cx: &mut Context<Self>) {
        let from = self.download.settings_button.get();
        self.start_download_with(None, None, from, cx);
    }

    pub(crate) fn flight_icon_url(&self) -> Option<String> {
        let db = app::db();
        let key = format!("{}:{}", self.route.shop, self.route.object_id);
        let from = |sub: &str| {
            db.get_in::<Value>(sub, &key).and_then(|v| {
                v.get("iconUrl")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
            })
        };
        from(keys::GAME_SHOP_ASSETS).or_else(|| from(keys::GAMES))
    }

    /// Starts the download with the torrent step's files (or all of them).
    pub(crate) fn start_download_with(
        &mut self,
        file_indices: Option<Vec<i64>>,
        selected_files_size: Option<u64>,
        from: Option<gpui::Bounds<gpui::Pixels>>,
        cx: &mut Context<Self>,
    ) {
        let title = self.title.to_string();
        // the game's icon for the flight (shop assets, else the library record)
        let icon_url = self.flight_icon_url();
        let (shop, object_id) = (self.route.shop.clone(), self.route.object_id.clone());
        let Some(s) = self.download.settings.as_mut() else {
            return;
        };
        let Some(downloader) = s.selected else { return };
        let Some(map) = s.repack.as_object() else {
            return;
        };
        let uri = repacks::uri_for(map, downloader).unwrap_or_default();
        let parts = map
            .get("uriGroups")
            .and_then(Value::as_array)
            .and_then(|groups| {
                groups
                    .iter()
                    .filter_map(Value::as_array)
                    .find(|g| g.first().and_then(Value::as_str) == Some(uri.as_str()))
                    .map(|g| {
                        g.iter()
                            .filter_map(|p| p.as_str().map(str::to_string))
                            .collect()
                    })
            });
        let payload = hydra_downloads::manager::StartPayload {
            object_id,
            title,
            shop,
            download_path: s.path.clone(),
            downloader,
            uri,
            parts,
            automatically_extract: s.extract,
            automatically_delete_archive_files: s.delete_archives,
            file_size: map
                .get("fileSize")
                .and_then(Value::as_str)
                .map(str::to_string),
            file_indices,
            selected_files_size,
        };
        s.starting = true;
        let add_to_queue = s.has_active_download;
        crate::services::download_indicator::begin(cx);
        let weak = cx.entity().downgrade();
        let done = move |result: Result<(), String>, cx: &mut gpui::App| {
            let _ = weak.update(cx, |page, cx| {
                if let Some(s) = page.download.settings.as_mut() {
                    s.starting = false;
                }
                match result {
                    Ok(()) => {
                        // the flight to Downloads, with the game's icon
                        crate::services::download_indicator::launch(from, icon_url, false, cx);
                        page.close_torrent_step(cx);
                        page.close_settings(cx);
                        if page.options.as_ref().is_some_and(|o| !o.anim.closing) {
                            page.close_options(cx);
                        }
                        page.close_repacks(cx);
                    }
                    Err(error) => {
                        crate::services::download_indicator::cancel(cx);
                        // the error toast: the download error over the reason
                        let message: SharedString = if error.starts_with("download_error_") {
                            tr(&format!("game_details.{error}"))
                        } else {
                            error.into()
                        };
                        crate::components::toast::error_with(
                            tr("game_details.download_error"),
                            message,
                            4_000,
                            cx,
                        );
                    }
                }
                cx.notify();
            });
        };
        if add_to_queue {
            downloads::add_to_queue(payload, done, cx);
        } else {
            downloads::start(payload, done, cx);
        }
        cx.notify();
    }

    /// The repacks modal and, stacked on it, the download settings.
    pub(crate) fn render_download_flow(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut out = Vec::new();
        if self
            .download
            .settings
            .as_ref()
            .is_some_and(|s| s.anim.done(now))
        {
            self.download.settings = None;
        }
        if let Some(r) = self.download.repacks_state.as_mut()
            && r.anim.as_ref().is_some_and(|a| a.done(now))
        {
            r.anim = None;
            r.filter_text.clear();
            r.selected_sources.clear();
            let filter = r.filter.clone();
            filter.update(cx, |t, cx| t.emplace("", cx));
        }
        if let Some(el) = self.render_repacks(now, window, cx) {
            out.push(crate::overlay::window_layer(
                window,
                crate::overlay::priority::REPACKS,
                el,
            ));
        }
        if let Some(el) = self.render_settings(now, window, cx) {
            out.push(crate::overlay::window_layer(
                window,
                crate::overlay::priority::DOWNLOAD_SETTINGS,
                el,
            ));
        }
        if let Some(el) = self.render_epic_install(now, window, cx) {
            out.push(crate::overlay::window_layer(
                window,
                crate::overlay::priority::DOWNLOAD_SETTINGS,
                el,
            ));
        }
        out.extend(self.render_epic_launch(now, window, cx));
        if let Some(el) = self.render_torrent_step(now, window, cx) {
            out.push(crate::overlay::window_layer(
                window,
                crate::overlay::priority::TORRENT_STEP,
                el,
            ));
        }
        if let Some(el) = self.render_debrid_info(now, cx) {
            out.push(crate::overlay::window_layer(
                window,
                crate::overlay::priority::REAL_DEBRID,
                el,
            ));
        }
        out
    }

    /// The Steam option: the library group's Steam import (whatever store
    /// the page was opened from) with no executable yet, or one that isn't
    /// Steam's, while no source filter is set and `term` matches "steam" or
    /// the page's title. Gives the title and the Steam app id.
    fn steam_option(&self, term: &str, no_source_filter: bool) -> Option<(SharedString, String)> {
        if !no_source_filter {
            return None;
        }
        // HYDRA_DEV_STEAM_OPTION=1: shown for any Steam game (to look at it)
        if std::env::var_os("HYDRA_DEV_STEAM_OPTION").is_some() && self.route.shop == "steam" {
            let title = self
                .details
                .as_ref()
                .map(|d| d.name.clone())
                .unwrap_or_else(|| self.route.title.clone());
            let matches =
                term.is_empty() || "steam".contains(term) || title.to_lowercase().contains(term);
            return matches.then(|| (title.into(), self.route.object_id.clone()));
        }
        let entry = self.entry.as_ref()?;
        let member = entry
            .members
            .iter()
            .filter(|g| !g.flag("isDeleted"))
            .find(|g| {
                g.shop() == "steam" && g.get("hasActiveSteamImport") == Some(&Value::Bool(true))
            })?;
        // no executable yet, or one that isn't Steam's
        let no_executable = member.str("executablePath").is_none_or(str::is_empty)
            || crate::services::steam_executable_check::is_non_steam_executable(&member.0);
        // the group's title, else the member's
        let title = entry
            .game
            .str("title")
            .unwrap_or(member.title())
            .to_string();
        let matches =
            term.is_empty() || "steam".contains(term) || title.to_lowercase().contains(term);
        (no_executable && matches).then(|| (title.into(), member.object_id().to_string()))
    }

    fn render_repacks(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let language = app::i18n().language().to_string();
        let r = self.download.repacks_state.as_ref()?;
        let anim = r.anim.clone()?;
        // the newest upload first, then the filter and the sources
        let mut sorted = r.list.clone();
        sorted.sort_by(|a, b| {
            let date = |v: &Value| {
                v.get("uploadDate")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            date(b).cmp(&date(a))
        });
        let by_title = self.route.shop == "custom";
        let has_options = !sorted.is_empty();
        let term = r.filter_text.trim().to_lowercase();
        let rows: Vec<(String, String, String, bool, bool, Value)> = sorted
            .iter()
            .filter(|v| {
                let text = |k: &str| {
                    v.get(k)
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_lowercase()
                };
                term.is_empty()
                    || text("title").contains(&term)
                    || text("downloadSourceName").contains(&term)
            })
            .filter(|v| {
                r.selected_sources.is_empty()
                    || r.selected_sources.iter().any(|id| {
                        v.get("downloadSourceId").and_then(Value::as_str) == Some(id.as_str())
                    })
            })
            .map(|v| {
                let text = |k: &str| {
                    v.get(k)
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string()
                };
                let id = v
                    .get("id")
                    .map(|x| {
                        x.as_str()
                            .map(str::to_string)
                            .unwrap_or_else(|| x.to_string())
                    })
                    .unwrap_or_default();
                let upload = v
                    .get("uploadDate")
                    .and_then(Value::as_str)
                    .and_then(hydra_core::library::parse_iso_millis)
                    .map(|ms| hydra_i18n::date::format_date(&language, ms))
                    .unwrap_or_default();
                let is_new = r.badges
                    && !r.viewed.contains(&id)
                    && r.last_check
                        .as_deref()
                        .zip(v.get("createdAt").and_then(Value::as_str))
                        .is_some_and(|(last, created)| {
                            hydra_core::library::parse_iso_millis(last)
                                .zip(hydra_core::library::parse_iso_millis(created))
                                .is_some_and(|(last, created)| created > last)
                        });
                // whitespace collapses: a fileSize or title carrying a
                // newline would break the line in the middle
                let collapse = |t: String| t.split_whitespace().collect::<Vec<_>>().join(" ");
                (
                    id,
                    collapse(text("title")),
                    collapse(format!(
                        "{} - {} - {}",
                        text("fileSize"),
                        text("downloadSourceName"),
                        upload
                    )),
                    is_new,
                    // the last downloaded option
                    r.last_download_uri.as_deref().is_some_and(|uri| {
                        v.get("uris").and_then(Value::as_array).is_some_and(|uris| {
                            uris.iter()
                                .filter_map(Value::as_str)
                                .any(|u| u.contains(uri))
                        })
                    }),
                    v.clone(),
                )
            })
            .collect();
        let sources: Vec<(String, String, bool)> = r
            .sources
            .iter()
            .map(|(name, id)| {
                let label = if name.chars().count() > 16 {
                    format!("{}...", name.chars().take(16).collect::<String>())
                } else {
                    name.clone()
                };
                (label, id.clone(), r.selected_sources.contains(id))
            })
            .collect();
        let drawer_t = r.drawer.value(now);
        let filter = r.filter.clone();
        let drawer_open = r.drawer_open;
        let loaded = r.loaded;

        let mut list: Vec<AnyElement> = Vec::new();
        // the Steam option: a game imported from the Steam library with no
        // executable yet, kept by the filter like a "Steam" option
        let steam_option = self.steam_option(&term, r.selected_sources.is_empty());
        let steam_title = steam_option.as_ref().map(|(title, _)| title.clone());
        if let Some((title, app_id)) = steam_option {
            list.push(
                div()
                    .id("repack-steam")
                    .map(repack_row)
                    // install through Steam, then close
                    .on_click(cx.listener(move |page: &mut GamePage, _, _, cx| {
                        install_on_steam(&app_id);
                        page.close_repacks(cx);
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                svg()
                                    .path(crate::assets::icon("bi-steam"))
                                    .size(px(16.))
                                    .flex_none()
                                    .text_color(hex(theme::BODY)),
                            )
                            .child(
                                div()
                                    .min_h(px(20.))
                                    .text_size(px(theme::BUTTON_SIZE))
                                    .text_color(hex(theme::BODY))
                                    .map(|d| repack_text(d, false))
                                    .child(title),
                            ),
                    )
                    .child(
                        div()
                            .min_h(px(20.))
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::BODY))
                            .map(|d| repack_text(d, true))
                            .child(tr("game_details.download_on_steam")),
                    )
                    .into_any_element(),
            );
        }
        // the Epic option: the group's Epic import in the current link
        let epic_title = self.epic_option(&term, r.selected_sources.is_empty());
        if let Some(title) = epic_title.clone() {
            list.push(
                div()
                    .id("repack-epic")
                    .map(repack_row)
                    .on_click(
                        cx.listener(|page: &mut GamePage, _, _, cx| page.open_epic_install(cx)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                svg()
                                    .path(crate::assets::icon("epic-integration-logo"))
                                    .size(px(16.))
                                    .flex_none()
                                    .text_color(hex(theme::BODY)),
                            )
                            .child(
                                div()
                                    .min_h(px(20.))
                                    .text_size(px(theme::BUTTON_SIZE))
                                    .text_color(hex(theme::BODY))
                                    .map(|d| repack_text(d, false))
                                    .child(title),
                            ),
                    )
                    .child(
                        div()
                            .min_h(px(20.))
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::BODY))
                            .map(|d| repack_text(d, true))
                            .child(tr("game_details.download_on_epic")),
                    )
                    .into_any_element(),
            );
        }
        let store_option = steam_title.is_some() || epic_title.is_some();
        // the sponsored key; the empty state still shows under it
        let sponsored_key = r
            .selected_sources
            .is_empty()
            .then(|| self.render_key_option(&term))
            .flatten();
        let key_shown = sponsored_key.is_some();
        list.extend(sponsored_key);
        // a separator between the store options and the repacks
        if (store_option || key_shown) && !rows.is_empty() {
            list.push(
                div()
                    .h(px(1.))
                    .flex_none()
                    .bg(theme::border())
                    .into_any_element(),
            );
        }
        if rows.is_empty() && !store_option {
            list.push(
                div()
                    .py(px(32.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::MUTED))
                            .child(if loaded {
                                tr("game_details.no_repacks_found")
                            } else {
                                tr("game_details.loading")
                            }),
                    )
                    .when(loaded, |d| {
                        d.child(
                            button("repacks-add-source", ButtonTheme::Primary)
                                .glyph("plus-circle", 16.)
                                .label(tr("settings.add_download_source"))
                                .on_click(cx.listener(|page: &mut GamePage, _, _, cx| {
                                    page.close_repacks(cx);
                                    crate::shell::navigate("/settings?tab=download_sources", cx);
                                })),
                        )
                    })
                    .into_any_element(),
            );
        }
        for (i, (id, title, info, is_new, last, value)) in rows.into_iter().enumerate() {
            list.push(
                div()
                    .id(("repack", i))
                    .map(repack_row)
                    .on_click(cx.listener(move |page: &mut GamePage, _, _, cx| {
                        if let Some(r) = page.download.repacks_state.as_mut()
                            && !r.viewed.contains(&id)
                        {
                            r.viewed.push(id.clone());
                        }
                        page.open_settings(value.clone(), cx);
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            // a long title wraps inside the row
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .min_h(px(20.))
                                    .text_size(px(theme::BUTTON_SIZE))
                                    .text_color(hex(theme::MUTED))
                                    .map(|d| repack_text(d, false))
                                    .child(title),
                            )
                            .when(is_new, |d| {
                                d.child(
                                    div()
                                        .px(px(8.))
                                        .py(px(2.))
                                        .rounded(px(6.))
                                        .border_1()
                                        .border_color(theme::rgba8(34, 197, 94, 0.5))
                                        .bg(theme::rgba8(34, 197, 94, 0.15))
                                        .text_size(px(theme::TINY_SIZE))
                                        .text_color(theme::rgba8(187, 247, 208, 1.0))
                                        .child(tr("game_details.new_download_option")),
                                )
                            }),
                    )
                    // the badge, as wide as its text
                    .when(last, |d| {
                        d.child(div().flex().child(crate::components::badge::badge(tr(
                            "game_details.last_downloaded_option",
                        ))))
                    })
                    .child(
                        div()
                            .min_h(px(20.))
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::BODY))
                            .map(|d| repack_text(d, true))
                            .child(info),
                    )
                    .into_any_element(),
            );
        }
        let source_cells = sources
            .into_iter()
            .enumerate()
            .map(|(i, (label, fp, checked))| {
                div()
                    .id(("repack-source", i))
                    .h(px(40.))
                    .px(px(9.))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(white(0.12))
                    .hover(|s| s.border_color(white(0.2)))
                    .bg(black(0.03))
                    .flex()
                    .items_center()
                    .child(
                        checkbox(("repack-source-check", i), checked, label, false).on_click(
                            cx.listener(move |page: &mut GamePage, _, _, cx| {
                                let r = page.flow();
                                if r.selected_sources.contains(&fp) {
                                    r.selected_sources.retain(|f| *f != fp);
                                } else {
                                    r.selected_sources.push(fp.clone());
                                }
                                cx.notify();
                            }),
                        ),
                    )
                    .into_any_element()
            });
        let source_cells: Vec<AnyElement> = source_cells.collect();
        let has_sources = !source_cells.is_empty();
        let drawer_rows = source_cells.len().div_ceil(3);
        // the grid with its 4px top and bottom padding: 48px a row
        let grid_full = drawer_rows as f32 * 48.0;
        let drawer_full = grid_full.min(200.0);
        let mut grid_rows = Vec::new();
        let mut cells = source_cells.into_iter().peekable();
        while cells.peek().is_some() {
            let row: Vec<_> = cells.by_ref().take(3).collect();
            let missing = 3 - row.len();
            grid_rows.push(
                div()
                    .flex()
                    .gap(px(8.))
                    .children(row.into_iter().map(|c| div().flex_1().min_w_0().child(c)))
                    .children((0..missing).map(|_| div().flex_1())),
            );
        }
        let grid = div()
            .pt(px(4.))
            .pb(px(4.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .children(grid_rows);
        // more than four rows: the grid scrolls inside its 200px, with a
        // scrollbar
        let grid = if grid_full > drawer_full {
            let scroll = &mut self.download.repacks_state.as_mut()?.grid_scroll;
            div()
                .id("repacks-source-grid")
                .h(px(drawer_full))
                .on_scroll_wheel(cx.listener(|page: &mut GamePage, ev, _, cx| {
                    if let Some(r) = page.download.repacks_state.as_mut()
                        && r.grid_scroll.wheel(ev)
                    {
                        cx.notify();
                    }
                    cx.stop_propagation();
                }))
                .child(scroll.render(now, window, grid))
                .into_any_element()
        } else {
            grid.into_any_element()
        };
        let body = div()
            .w(px(568.))
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .pb(px(16.))
                    .child(
                        text_field(
                            "repacks-filter",
                            &filter,
                            tr("game_details.filter"),
                            FieldTheme::Primary,
                        )
                        .flex_1(),
                    )
                    .when(has_sources, |d| {
                        d.child(
                            div()
                                .id("repacks-filter-toggle")
                                .flex_none()
                                .h(px(40.))
                                .px(px(12.))
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .rounded(px(6.))
                                .border_1()
                                .border_color(theme::border())
                                .bg(white(0.0))
                                .transitions(|t| t.bg(millis(200).with_easing(ease)))
                                .hover(|s| s.bg(white(0.1)))
                                .cursor_pointer()
                                .on_click(cx.listener(|page: &mut GamePage, _, _, cx| {
                                    let r = page.flow();
                                    r.drawer_open = !r.drawer_open;
                                    r.drawer
                                        .set(if r.drawer_open { 1.0 } else { 0.0 }, Instant::now());
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .text_size(px(theme::SMALL_SIZE))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(hex(theme::BODY))
                                        .child(tr("game_details.filter_by_source")),
                                )
                                .child(
                                    svg()
                                        .path(icon(if drawer_open {
                                            "chevron-up"
                                        } else {
                                            "chevron-down"
                                        }))
                                        .size(px(16.))
                                        .text_color(hex(theme::BODY)),
                                ),
                        )
                    }),
            )
            .child(
                // the drawer clips to its open height; 16px under it either way
                div().pb(px(16.)).child(
                    div()
                        .h(px(drawer_full * drawer_t))
                        .rounded(px(8.))
                        .overflow_hidden()
                        .child(grid),
                ),
            )
            .when(by_title && has_options, |d| {
                d.child(
                    div()
                        .pb(px(16.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .text_size(px(theme::HINT_SIZE))
                        .text_color(hex(theme::SUBTLE))
                        .child(
                            svg()
                                .path(icon("info-14"))
                                .size(px(14.))
                                .flex_none()
                                .text_color(hex(theme::SUBTLE)),
                        )
                        .child(tr("game_details.custom_game_download_options_hint")),
                )
            })
            // div.repacks-modal__repacks
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .map(|d| {
                        let slot = crate::custom_theme::slot::REPACKS;
                        crate::custom_theme::apply::boxed(
                            crate::custom_theme::apply::surface(d, slot, 0.),
                            slot,
                            crate::custom_theme::apply::BoxProps::INNER,
                        )
                    })
                    .children(list),
            )
            .into_any_element();
        let weak = cx.entity().downgrade();
        Some(modal_frame(
            "repacks-modal",
            ModalSpec {
                title: tr("game_details.download_options_title"),
                description: Some(tr("game_details.repacks_modal_description")),
                large: false,
                no_padding: false,
                count: None,
            },
            &anim,
            now,
            body,
            move |_, cx| {
                let _ = weak.update(cx, |page, cx| page.close_repacks(cx));
            },
        ))
    }

    fn render_settings(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let s = self.download.settings.as_ref()?;
        let required = s
            .repack
            .get("fileSize")
            .and_then(Value::as_str)
            .and_then(repacks::parse_bytes)
            .map(repacks::required_free_space);
        let enough_space = match (s.free_space, required) {
            (Some(free), Some(required)) => free >= required,
            _ => true,
        };
        let option_ok = s
            .options
            .iter()
            .find(|o| Some(o.downloader) == s.selected)
            .is_some_and(|o| (o.available || o.offline) && !o.not_configured);
        let can_start = !s.starting
            && s.selected.is_some()
            && s.writable == Some(true)
            && enough_space
            && option_ok;
        let no_write_permission = s.writable == Some(false);
        let error: Option<SharedString> = if no_write_permission {
            Some(tr("game_details.no_write_permission"))
        } else if !enough_space {
            Some(tr_with(
                "game_details.not_enough_space_on_disk",
                &[
                    (
                        "required",
                        crate::data::format_bytes(required.unwrap_or(0) as f64)
                            .as_str()
                            .into(),
                    ),
                    (
                        "available",
                        crate::data::format_bytes(s.free_space.unwrap_or(0) as f64)
                            .as_str()
                            .into(),
                    ),
                ],
            ))
        } else {
            None
        };
        let check_t = s.check_in.value(now);
        // "Select files to download" (torrent, TorBox and Real-Debrid
        // magnets), or the notice that the service serves the torrent as
        // one archive
        let files_link: Option<AnyElement> = self.selected_magnet().map(|(downloader, magnet)| {
            let key = super::torrent_files::key(downloader, &magnet);
            let single = s.single_archive_key == Some(key);
            let files_loading = self.download.torrent.as_ref().is_some_and(|t| t.loading);
            if single {
                div()
                    .pt(px(8.))
                    .text_size(px(theme::SMALL_SIZE))
                    .text_color(hex(theme::BODY))
                    .child(tr("game_details.single_archive_download_notice"))
                    .into_any_element()
            } else {
                let enabled = !s.starting && !files_loading;
                div()
                    .id("select-files")
                    .pt(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .text_size(px(theme::SMALL_SIZE))
                    .text_color(hex(theme::BODY))
                    .when(!enabled, |d| {
                        d.opacity(0.55)
                            .cursor(gpui::CursorStyle::OperationNotAllowed)
                    })
                    .when(enabled, |d| {
                        d.cursor_pointer()
                            .hover(|st| st.text_color(hex(theme::MUTED)))
                            .on_click(cx.listener(|page: &mut GamePage, _, _, cx| {
                                if let Some((downloader, magnet)) = page.selected_magnet() {
                                    page.fetch_torrent_files(downloader, magnet, cx);
                                }
                            }))
                    })
                    .child(
                        svg()
                            .path(icon("file"))
                            .size(px(12.))
                            .text_color(hex(theme::BODY)),
                    )
                    .child(div().underline().child(if files_loading {
                        tr("game_details.loading_torrent_files")
                    } else {
                        tr("game_details.select_files_to_download")
                    }))
                    .into_any_element()
            }
        });
        let count = s.options.len();
        let rows = s.options.iter().enumerate().map(|(i, o)| {
            let (state, tip) = if o.available && s.checking.contains(&o.downloader) {
                (3, "game_details.downloader_checking")
            } else if o.available {
                (0, "game_details.downloader_online")
            } else if o.not_configured {
                (
                    2,
                    if o.downloader == Downloader::VikingFile {
                        "game_details.downloader_requires_hydra_cloud"
                    } else {
                        "game_details.downloader_not_configured"
                    },
                )
            } else {
                (1, "game_details.downloader_offline")
            };
            let selected = s.selected == Some(o.downloader);
            // a hoster can be wrong about its links, so the user may still try
            let disabled = state == 1 && !o.offline;
            let dimmed = state == 1 && !selected;
            let option = *o;
            // the online dot pulses (2s cosine): scale 1.1 and .7 opacity at its peak
            let phase = if state == 0 {
                let ms = (app::now_ms() % 2000) as f32;
                (1.0 - (ms / 2000.0 * std::f32::consts::TAU).cos()) / 2.0
            } else {
                0.0
            };
            let (dot, glow) = match state {
                0 => (hex(theme::SUCCESS), theme::rgba8(28, 151, 73, 0.5)),
                2 => (hex(theme::WARNING), theme::rgba8(255, 193, 7, 0.5)),
                _ => (hex(theme::ERROR), theme::rgba8(225, 29, 72, 0.5)),
            };
            div()
                .id(("downloader", i))
                .h(px(48.))
                .px(px(17.))
                .flex()
                .items_center()
                .gap(px(8.))
                .when(i + 1 < count, |d| {
                    d.border_b_1().border_color(theme::border())
                })
                .bg(if selected { white(0.08) } else { white(0.0) })
                .transitions(|t| t.bg(millis(150).with_easing(ease)))
                .when(!disabled && !selected, |d| d.hover(|s| s.bg(white(0.05))))
                .when(!disabled, |d| d.cursor_pointer())
                .on_click(cx.listener(move |page: &mut GamePage, _, _, cx| {
                    if disabled {
                        return;
                    }
                    crate::services::analytics::detail(
                        "download_hoster",
                        crate::services::downloads::downloader_code(option.downloader),
                    );
                    if option.not_configured {
                        if matches!(
                            option.downloader,
                            Downloader::RealDebrid | Downloader::Premiumize | Downloader::AllDebrid
                        ) {
                            page.download.debrid_info = Some(ModalAnim::opening());
                        } else if option.downloader == Downloader::VikingFile {
                            crate::hydra_cloud::show("vikingfile");
                        }
                        cx.notify();
                        return;
                    }
                    if let Some(s) = page.download.settings.as_mut()
                        && s.selected != Some(option.downloader)
                    {
                        s.selected = Some(option.downloader);
                        s.picked_offline = option.offline;
                        s.check_in.jump(0.0);
                        s.check_in.set(1.0, Instant::now());
                        page.reset_torrent_step(cx);
                    }
                    cx.notify();
                }))
                .child(
                    div()
                        .text_color(hex(theme::BODY))
                        .when(dimmed, |d| d.opacity(0.5))
                        .child(o.downloader.name()),
                )
                // the dot (scaled around its 8px box), or a spinner while the
                // hoster checks its links; named in a tooltip
                .child(crate::components::tooltip::attach(
                    div()
                        .id(("downloader-dot", i))
                        .size(px(8.))
                        .flex_none()
                        .child(if state == 3 {
                            // centred on the dot's box, so nothing moves
                            div().absolute().left(px(-2.)).top(px(-2.)).child(
                                crate::cloud_save::panel::spinner(12., hex(theme::BODY), window),
                            )
                        } else {
                            div()
                                .absolute()
                                .left(px(-0.4 * phase))
                                .top(px(-0.4 * phase))
                                .size(px(8. * (1.0 + 0.1 * phase)))
                                .rounded_full()
                                .bg(theme::with_alpha(dot, 1.0 - 0.3 * phase))
                                .shadow(vec![
                                    BoxShadow::new(px(0.), px(0.), glow).blur_radius(px(6.)),
                                ])
                                .when(dimmed, |d| d.opacity(0.5))
                        }),
                    format!("downloader-dot-{i}"),
                    tr(tip),
                    crate::components::tooltip::Place::Top,
                ))
                .child(div().flex_1())
                .when(selected, |d| {
                    d.child(
                        div().w(px(20.)).flex().justify_center().child(
                            svg()
                                .path(icon("check-circle-fill"))
                                .size(px(16. * check_t.max(0.0)))
                                .text_color(hex(0xffffff)),
                        ),
                    )
                })
                .when(!selected && o.downloader == Downloader::RealDebrid, |d| {
                    d.child(
                        div()
                            .h(px(16.))
                            .px(px(8.))
                            .rounded(px(6.))
                            .border_1()
                            .border_color(white(0.2))
                            .bg(white(0.1))
                            .flex()
                            .items_center()
                            .text_size(px(theme::TINY_SIZE))
                            .text_color(hex(theme::MUTED))
                            .child(tr("game_details.recommended")),
                    )
                })
                .when(
                    !selected && o.downloader == Downloader::VikingFile && o.not_configured,
                    |d| {
                        // linear-gradient(270deg, #0d8f8f 50%, #0f5ea8 100%)
                        d.child(
                            div()
                                .px(px(8.))
                                .rounded(px(4.))
                                .bg(gpui::linear_gradient(
                                    270.,
                                    gpui::linear_color_stop(hex(0x0d8f8f), 0.5),
                                    gpui::linear_color_stop(hex(0x0f5ea8), 1.0),
                                ))
                                .text_size(px(theme::SMALL_SIZE))
                                .text_color(hex(0xffffff))
                                .child("Hydra Cloud"),
                        )
                    },
                )
                .into_any_element()
        });
        let rows: Vec<AnyElement> = rows.collect();
        let free = s.free_space.map(|free| {
            tr_with(
                "game_details.space_left_on_disk",
                &[(
                    "space",
                    crate::data::format_bytes(free as f64).as_str().into(),
                )],
            )
        });
        let hint = tr("game_details.select_folder_hint").to_string();
        let (before, link, after) = (
            app::trans_part(&hint, 0),
            app::trans_part(&hint, 1),
            app::trans_part(&hint, 2),
        );
        let (extract, delete_archives, starting, active, path) = (
            s.extract,
            s.delete_archives,
            s.starting,
            s.has_active_download,
            s.path.clone(),
        );
        let body = div()
            .w(px(568.))
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_color(hex(theme::BODY))
                            .child(tr("game_details.downloader")),
                    )
                    .child(
                        div()
                            .id("downloaders")
                            .border_1()
                            .border_color(theme::border())
                            .bg(hex(theme::DARK_BACKGROUND))
                            .max_h(px(202.))
                            .overflow_y_scroll()
                            .children(rows),
                    )
                    .children(files_link),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_color(hex(theme::BODY))
                            .child(tr("game_details.download_path")),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(
                                div()
                                    .id("download-path-field")
                                    .flex_1()
                                    .min_w_0()
                                    .h(px(40.))
                                    .px(px(9.))
                                    .rounded(px(8.))
                                    .border_1()
                                    .border_color(if error.is_some() {
                                        hex(theme::DANGER)
                                    } else {
                                        theme::border()
                                    })
                                    // white .5 under the pointer (0.2s)
                                    .transitions(|t| t.border_color(millis(200).with_easing(ease)))
                                    .when(error.is_none(), |d| {
                                        d.hover(|s| s.border_color(white(0.5)))
                                    })
                                    .bg(hex(theme::DARK_BACKGROUND))
                                    .flex()
                                    .items_center()
                                    .text_size(px(theme::BUTTON_SIZE))
                                    .text_color(hex(0xdadbe1))
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(path.clone()),
                            )
                            .child(
                                button("download-path-change", ButtonTheme::Outline)
                                    .disabled(starting)
                                    .label(tr("game_details.change"))
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        let current = path.clone();
                                        let weak = cx.entity().downgrade();
                                        ui_thread::spawn(
                                            "pick-folder",
                                            move || {
                                                crate::services::file_dialog::FileDialog::new()
                                                    .set_directory(&current)
                                                    .pick_folder()
                                            },
                                            move |picked, cx| {
                                                if let Some(folder) = picked {
                                                    let _ = weak.update(cx, |page, cx| {
                                                        page.set_download_path(
                                                            folder.to_string_lossy().into_owned(),
                                                            cx,
                                                        )
                                                    });
                                                }
                                            },
                                        );
                                    })),
                            ),
                    )
                    .children(error.map(|e| {
                        div()
                            .flex()
                            .text_size(px(11.67))
                            .text_color(hex(theme::ERROR))
                            // the path error: the write permission error opens
                            // the cannot-write-directory article
                            .child(div().id("download-path-error").child(e).when(
                                no_write_permission,
                                |d| {
                                    d.cursor_pointer().hover(|s| s.underline()).on_click(
                                        |_, _, _| {
                                            crate::services::help::open_article(
                                                "cannot-write-directory",
                                            )
                                        },
                                    )
                                },
                            ))
                    }))
                    .child(
                        div()
                            .flex()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::BODY))
                            .child(before)
                            .child(
                                div()
                                    .id("download-settings-link")
                                    .text_color(hex(0xc0c1c7))
                                    .hover(|s| s.underline())
                                    .cursor_pointer()
                                    .on_click(cx.listener(|page: &mut GamePage, _, _, cx| {
                                        page.close_settings(cx);
                                        page.close_repacks(cx);
                                        crate::shell::navigate("/settings", cx);
                                    }))
                                    .child(link),
                            )
                            .child(after),
                    ),
            )
            .child(
                checkbox(
                    "download-extract",
                    extract,
                    tr("game_details.automatically_extract_downloaded_files"),
                    false,
                )
                .on_click(cx.listener(|page: &mut GamePage, _, _, cx| {
                    if let Some(s) = page.download.settings.as_mut() {
                        s.extract = !s.extract;
                    }
                    cx.notify();
                })),
            )
            .child(
                checkbox(
                    "download-delete-archives",
                    delete_archives,
                    tr("game_details.delete_archive_files_after_extraction"),
                    false,
                )
                .on_click(cx.listener(|page: &mut GamePage, _, _, cx| {
                    if let Some(s) = page.download.settings.as_mut() {
                        s.delete_archives = !s.delete_archives;
                    }
                    cx.notify();
                })),
            )
            .child(track_bounds(
                super::torrent_step::download_button("download-start", starting, active, now)
                    .disabled(!can_start)
                    .on_click(cx.listener(|page: &mut GamePage, _, _, cx| page.start_download(cx)))
                    .w_full(),
                &self.download.settings_button,
            ))
            .into_any_element();
        let weak = cx.entity().downgrade();
        let anim = &self.download.settings.as_ref()?.anim;
        Some(modal_frame(
            "download-settings",
            ModalSpec {
                title: tr("game_details.download_settings"),
                description: free,
                large: false,
                no_padding: false,
                count: None,
            },
            anim,
            now,
            body,
            move |_, cx| {
                let _ = weak.update(cx, |page, cx| page.close_settings(cx));
            },
        ))
    }
}

/// `downloadsPath`'s default: the system Downloads folder.
pub fn default_downloads_path() -> String {
    dirs::download_dir()
        .or_else(|| {
            if cfg!(target_os = "linux") {
                dirs::home_dir().map(|home| home.join("Downloads"))
            } else {
                None
            }
        })
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Where a download goes by default: classics into the first ROM folder of
/// their platform's emulator, the rest into the downloads folder.
pub fn download_directory(db: &hydra_db::Db, prefs: &Value, platform: Option<&str>) -> String {
    rom_folders(db, platform)
        .into_iter()
        .next()
        .unwrap_or_else(|| {
            prefs
                .get("downloadsPath")
                .and_then(Value::as_str)
                .filter(|p| !p.is_empty())
                .map(str::to_string)
                .unwrap_or_else(default_downloads_path)
        })
}

/// The ROM folders of the emulator (or RetroArch) a classics platform uses,
/// the preferred one first.
pub fn rom_folders(db: &hydra_db::Db, platform: Option<&str>) -> Vec<String> {
    let paths = |config: Option<Value>| -> Vec<String> {
        config
            .as_ref()
            .and_then(|c| c.get("romFolders"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|folder| folder.get("path")?.as_str())
            .map(str::to_string)
            .collect()
    };
    if let Some(system) = hydra_core::emulation::platform_to_system(platform) {
        return paths(db.get_in(keys::EMULATORS, system));
    }
    if hydra_core::emulation::platform_to_retroarch_platform(platform).is_none() {
        return Vec::new();
    }
    paths(db.get_in(keys::RETROARCH, "config"))
}

/// Whether files can be made in `folder`: makes a file of its own and
/// deletes it. A file that is already there is never touched.
pub fn can_write(folder: &Path) -> bool {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_nanos());
    make_and_delete(&folder.join(format!(".hydra-write-test-{}-{unique}", std::process::id())))
}

fn make_and_delete(file: &Path) -> bool {
    std::fs::File::create_new(file).is_ok() && std::fs::remove_file(file).is_ok()
}

#[cfg(test)]
mod write_check_tests {
    use super::{can_write, make_and_delete};

    #[test]
    fn the_write_check_leaves_existing_files_alone() {
        let folder = std::env::temp_dir().join(format!("hydra-can-write-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mine = folder.join("mine");
        std::fs::write(&mine, "keep").unwrap();
        assert!(!make_and_delete(&mine));
        assert!(can_write(&folder));
        let left: Vec<_> = std::fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        let text = std::fs::read_to_string(&mine).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!((left, text.as_str()), (vec![mine], "keep"));
        assert!(!can_write(&folder));
    }
}

/// The last existing folder of `path`.
pub fn existing_ancestor(path: &Path) -> Option<PathBuf> {
    path.ancestors()
        .find(|p| !p.as_os_str().is_empty() && p.exists())
        .map(Path::to_path_buf)
}

/// Real-Debrid's site, with the `RENDERER_VITE_REAL_DEBRID_REFERRAL_ID`
/// referral when set.
fn real_debrid_url() -> String {
    match std::env::var("RENDERER_VITE_REAL_DEBRID_REFERRAL_ID") {
        Ok(id) if !id.is_empty() => format!("https://real-debrid.com/?id={id}"),
        _ => "https://real-debrid.com".into(),
    }
}

impl GamePage {
    /// The hero's summary: the latest option's upload date and the count.
    pub(crate) fn download_summary(&self) -> Option<(String, usize)> {
        let r = self.download.repacks_state.as_ref()?;
        if r.list.is_empty() {
            return None;
        }
        let language = app::i18n().language().to_string();
        let date = r
            .list
            .first()
            .and_then(|v| v.get("uploadDate").and_then(Value::as_str))
            .and_then(hydra_core::library::parse_iso_millis)
            .map(|ms| hydra_i18n::date::format_date(&language, ms))
            .unwrap_or_default();
        Some((date, r.list.len()))
    }

    /// Escape: the top modal of the flow closes. False when none is open.
    pub(crate) fn close_top_download_modal(&mut self, cx: &mut Context<Self>) -> bool {
        if self.download.epic_launch.close_top() {
            // the Epic launch modals sit on their own
        } else if let Some(info) = self.download.debrid_info.as_mut().filter(|a| !a.closing) {
            info.close();
        } else if self.download.epic.as_ref().is_some_and(|e| !e.anim.closing) {
            self.close_epic_install(cx);
        } else if self
            .download
            .settings
            .as_ref()
            .is_some_and(|s| !s.anim.closing)
        {
            self.close_settings(cx);
        } else if self
            .download
            .repacks_state
            .as_ref()
            .and_then(|r| r.anim.as_ref())
            .is_some_and(|a| !a.closing)
        {
            self.close_repacks(cx);
        } else {
            return false;
        }
        cx.notify();
        true
    }

    /// The Real-Debrid info modal: what Real-Debrid is, a link to make an account
    /// and "Go to settings".
    fn render_debrid_info(&mut self, now: Instant, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self
            .download
            .debrid_info
            .as_ref()
            .is_some_and(|a| a.done(now))
        {
            self.download.debrid_info = None;
        }
        let anim = self.download.debrid_info.as_ref()?;
        let body = div()
            .max_w(px(500.))
            .flex()
            .flex_col()
            .gap(px(20.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(
                        div()
                            .text_color(hex(theme::BODY))
                            .child(tr("settings.real_debrid_description")),
                    )
                    .child(
                        // only the label takes the pointer
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .text_color(hex(theme::BODY))
                            .child(
                                svg()
                                    .path(icon("link-external"))
                                    .size(px(16.))
                                    .text_color(hex(theme::BODY)),
                            )
                            .child(
                                div()
                                    .id("debrid-create-account")
                                    .cursor_pointer()
                                    .on_click(|_, _, cx| cx.open_url(&real_debrid_url()))
                                    .underline()
                                    .child(tr("settings.create_real_debrid_account")),
                            ),
                    ),
            )
            .child(
                button("debrid-go-to-settings", ButtonTheme::Primary)
                    .label(tr("game_details.go_to_settings"))
                    .on_click(cx.listener(|page: &mut GamePage, _, _, cx| {
                        if let Some(a) = page.download.debrid_info.as_mut() {
                            a.close();
                        }
                        page.close_settings(cx);
                        page.close_repacks(cx);
                        crate::shell::navigate("/settings?tab=integrations", cx);
                    })),
            )
            .into_any_element();
        let weak = cx.entity().downgrade();
        Some(modal_frame(
            "debrid-info",
            ModalSpec {
                title: tr("settings.enable_real_debrid"),
                description: None,
                large: false,
                no_padding: false,
                count: None,
            },
            anim,
            now,
            body,
            move |_, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if let Some(a) = page.download.debrid_info.as_mut() {
                        a.close();
                    }
                    cx.notify();
                });
            },
        ))
    }
}

/// Installs through Steam: steam://install/<appid>
fn install_on_steam(app_id: &str) {
    if app_id.is_empty() || !app_id.chars().all(|c| c.is_ascii_digit()) {
        return;
    }
    crate::services::checkout::open_external(&format!("steam://install/{app_id}"));
    crate::services::steam_install_watch::watch_app_install(app_id);
}

/// button.button--dark.repacks-modal__repack-button: 8px corners, 16px in
/// (32px on the right, the orb's room), dimmed while pressed (0.2s); the
/// theme's style, hover and press over it.
pub(super) fn repack_row(el: gpui::Stateful<gpui::Div>) -> gpui::Stateful<gpui::Div> {
    use crate::custom_theme::apply;
    const SLOT: &str = crate::custom_theme::slot::REPACK_BUTTON;
    let el = el
        .relative()
        .rounded(px(8.))
        .bg(hex(theme::DARK_BACKGROUND))
        .p(px(16.))
        .pr(px(32.))
        .flex()
        .flex_col()
        .gap(px(8.))
        .cursor_pointer();
    let el = apply::boxed(apply::surface(el, SLOT, 8.), SLOT, apply::BoxProps::INNER);
    apply::with_hover(el, SLOT)
        .transitions(|t| apply::eased(t.opacity(millis(200).with_easing(ease)), SLOT))
        .active(|s| apply::active(s.opacity(theme::ACTIVE_OPACITY), SLOT))
}

/// p.repacks-modal__repack-title / __repack-info: the theme's text over the
/// native one.
pub(super) fn repack_text(el: gpui::Div, info: bool) -> gpui::Div {
    crate::custom_theme::apply::text(
        el,
        if info {
            crate::custom_theme::slot::REPACK_INFO
        } else {
            crate::custom_theme::slot::REPACK_TITLE
        },
    )
}

/// `{ results: [{ url, available }] }` (POST /hosters/availability).
fn availability_results(response: &Value) -> Vec<(String, bool)> {
    response
        .get("results")
        .and_then(Value::as_array)
        .map(|results| {
            results
                .iter()
                .filter_map(|x| {
                    Some((
                        x.get("url")?.as_str()?.to_string(),
                        x.get("available")?.as_bool()?,
                    ))
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn classics_download_to_their_platforms_rom_folder() {
        let dir = std::env::temp_dir().join(format!("hydra-rom-folder-{}", std::process::id()));
        let db = hydra_db::Db::open(&dir).unwrap();
        for system in ["ps1", "ps2", "ps3", "ps4", "psp", "dolphin"] {
            let config = json!({ "romFolders": [{ "path": format!("/roms/{system}") }] });
            db.put_in(keys::EMULATORS, system, &config).unwrap();
        }
        let config = json!({ "romFolders": [{ "path": "/roms/retroarch" }] });
        db.put_in(keys::RETROARCH, "config", &config).unwrap();
        let prefs = json!({ "downloadsPath": "/downloads" });
        let found: Vec<String> = [
            Some("Sony Playstation"),
            Some("Sony Playstation 2"),
            Some("Sony Playstation 3"),
            Some("Sony Playstation 4"),
            Some("Sony PSP"),
            Some("Nintendo GameCube"),
            Some("Nintendo Wii"),
            Some("Nintendo 64"),
            Some("Nintendo Game Boy Advance"),
            Some("Super Nintendo Entertainment System"),
            Some("Microsoft Xbox 360"),
            None,
        ]
        .into_iter()
        .map(|platform| download_directory(&db, &prefs, platform))
        .collect();
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            found,
            [
                "/roms/ps1",
                "/roms/ps2",
                "/roms/ps3",
                "/roms/ps4",
                "/roms/psp",
                "/roms/dolphin",
                "/roms/dolphin",
                "/roms/retroarch",
                "/roms/retroarch",
                "/roms/retroarch",
                "/downloads",
                "/downloads",
            ]
        );
    }
}
