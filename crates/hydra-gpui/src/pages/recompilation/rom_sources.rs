//! The ROM's sources panel and download modal: the base game's download
//! options from the user's sources (the game page's download-sources
//! request, for launchbox), a filter and the source checkboxes, and a row
//! click that starts the ROM's download with the best downloader (extracted
//! on arrival). The panel is the install modal's "sources" step and the
//! download options modal (the "... > Download options" item).
//!
//! The ROM's download progress is read here too, for the install section
//! and modal.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, BoxShadow, Context, Entity, FontWeight, InteractiveElement, IntoElement,
    MotionDurationExt, ParentElement, SharedString, StatefulInteractiveElement, Styled, Window,
    div, millis, prelude::*, px, svg,
};
use gpui_elements::editable_text::{EditableTextState, TextChanged};
use hydra_core::api::Options;
use hydra_core::repacks::{self, Downloader, OptionsContext};
use serde_json::{Value, json};

use super::{RecompilationPage, t};
use crate::app::{self, tr};
use crate::assets::icon;
use crate::components::button::{ButtonTheme, button};
use crate::components::checkbox::checkbox;
use crate::components::modal::{ModalAnim, ModalSpec, modal_frame};
use crate::components::text_field::{FieldTheme, text_field, text_state};
use crate::components::{toast, tooltip};
use crate::game::{BoundsCell, track_bounds};
use crate::services::{downloads, features};
use crate::theme::{self, ease, hex, white};
use crate::ui_thread;

/// How long "starting" holds before the download's first packet.
pub(super) const START_TIMEOUT_MS: u128 = 10_000;

const REFRESH_DELAYS_MS: [u64; 2] = [1500, 4000];

/// The panel's state: the options (the game page's repacks), the
/// sources for the filter, and the download folder.
pub(super) struct RomSources {
    generation: u64,
    /// The download-sources request answered.
    loaded: bool,
    pub(super) list: Vec<Value>,
    /// Download sources, newest first: (name or URL, fingerprint).
    sources: Vec<(String, Option<String>)>,
    filter: Entity<EditableTextState>,
    filter_text: String,
    fingerprints: Vec<String>,
    /// The source filter is open.
    filter_open: bool,
    /// The folder the ROM downloads to (the downloads folder, or a pick).
    download_path: String,
    /// The row being started.
    starting: Option<String>,
    /// Each row's bounds (the download flight starts from the clicked one).
    rows: Rc<RefCell<HashMap<String, BoundsCell>>>,
    /// The download options modal
    pub(super) modal: Option<ModalAnim>,
    _filter_sub: gpui::Subscription,
}

/// The ROM's download state for the base game.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct RomDownload {
    /// "downloading" | "extracting"
    pub(super) phase: Option<&'static str>,
    /// 0..1
    pub(super) progress: f64,
}

impl RomDownload {
    pub(super) fn percent(&self) -> u32 {
        (self.progress * 100.0).round() as u32
    }
}

/// The ROM download's phase and progress from the library's download record
/// and the last progress packet.
pub(super) fn rom_download_state(
    download: Option<&Value>,
    packet_progress: Option<f64>,
) -> RomDownload {
    let field = |k: &str| download.and_then(|d| d.get(k));
    if field("extracting").and_then(Value::as_bool) == Some(true) {
        return RomDownload {
            phase: Some("extracting"),
            progress: field("extractionProgress")
                .and_then(Value::as_f64)
                .unwrap_or(0.0),
        };
    }
    if packet_progress.is_some() || field("status").and_then(Value::as_str) == Some("active") {
        return RomDownload {
            phase: Some("downloading"),
            progress: packet_progress
                .or_else(|| field("progress").and_then(Value::as_f64))
                .unwrap_or(0.0),
        };
    }
    RomDownload::default()
}

/// The multi-part group that starts with `uri`.
fn uri_parts(repack: &serde_json::Map<String, Value>, uri: &str) -> Option<Vec<String>> {
    repack
        .get("uriGroups")
        .and_then(Value::as_array)?
        .iter()
        .filter_map(Value::as_array)
        .find(|g| g.first().and_then(Value::as_str) == Some(uri))
        .map(|g| {
            g.iter()
                .filter_map(|p| p.as_str().map(str::to_string))
                .collect()
        })
}

/// The download sources, newest first (by createdAt).
fn sorted_sources(db: &hydra_db::Db) -> Vec<Value> {
    let mut sources: Vec<Value> = db
        .values(hydra_db::keys::DOWNLOAD_SOURCES)
        .unwrap_or_default();
    let created = |v: &Value| {
        v.get("createdAt")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    sources.sort_by_key(|s| std::cmp::Reverse(created(s)));
    sources
}

fn repack_id(v: &Value) -> String {
    v.get("id")
        .map(|x| {
            x.as_str()
                .map(str::to_string)
                .unwrap_or_else(|| x.to_string())
        })
        .unwrap_or_default()
}

impl RomSources {
    fn new(cx: &mut Context<RecompilationPage>) -> Self {
        let filter = text_state(cx);
        let sub = cx.subscribe(
            &filter,
            |page: &mut RecompilationPage, state, _: &TextChanged, cx| {
                let text = state.read(cx).as_str().to_string();
                if let Some(r) = page.rom_sources.as_mut() {
                    r.filter_text = text;
                }
                cx.notify();
            },
        );
        RomSources {
            generation: 0,
            loaded: false,
            list: Vec::new(),
            sources: Vec::new(),
            filter,
            filter_text: String::new(),
            fingerprints: Vec::new(),
            filter_open: false,
            download_path: String::new(),
            starting: None,
            rows: Rc::default(),
            modal: None,
            _filter_sub: sub,
        }
    }
}

impl RecompilationPage {
    /// The base game's download options (the game page's request, for
    /// launchbox), asked when a modal that lists them opens; the folder
    /// starts at the downloads folder.
    pub(super) fn fetch_rom_sources(&mut self, cx: &mut Context<Self>) {
        let object_id = self.object_id();
        if self.rom_sources.is_none() {
            self.rom_sources = Some(RomSources::new(cx));
        }
        let Some(r) = self.rom_sources.as_mut() else {
            return;
        };
        r.generation += 1;
        r.loaded = false;
        r.list.clear();
        r.starting = None;
        let default_path = super::downloads_path().to_string_lossy().into_owned();
        r.download_path = default_path.clone();
        let generation = r.generation;
        let rom = self.rom.clone();
        let (api, db) = (app::api(), app::db());
        let multipart = features::enabled("MULTIPART_HOSTER_DOWNLOADS");
        let path = format!("/games/launchbox/{object_id}/download-sources");
        let weak = cx.entity().downgrade();
        std::thread::spawn(move || {
            if let Some(folder) = hydra_emulators::recompilation::rom_download_folder(&db, &rom) {
                let folder = folder.to_string_lossy().into_owned();
                let weak = weak.clone();
                ui_thread::invoke(move |cx| {
                    let _ = weak.update(cx, |page, cx| {
                        if let Some(r) = page.rom_sources.as_mut()
                            && r.generation == generation
                            && r.download_path == default_path
                        {
                            r.download_path = folder;
                            cx.notify();
                        }
                    });
                });
            }
            let sources = sorted_sources(&db);
            let mut query: Vec<(&str, String)> = vec![("take", "100".into()), ("skip", "0".into())];
            for source in &sources {
                if let Some(id) = source.get("id").and_then(|v| {
                    v.as_str()
                        .map(str::to_string)
                        .or_else(|| v.as_i64().map(|n| n.to_string()))
                }) {
                    query.push(("downloadSourceIds[]", id));
                }
            }
            let downloads = match api.get(&path, &query, Options::public()) {
                Ok(Value::Array(items)) => items,
                Ok(_) => Vec::new(),
                Err(error) => {
                    log::error!("Failed to fetch download sources: {error}");
                    Vec::new()
                }
            };
            let options = repacks::filter_downloadable(downloads, multipart);
            let rows: Vec<(String, Option<String>)> = sources
                .iter()
                .map(|s| {
                    (
                        s.get("name")
                            .and_then(Value::as_str)
                            .filter(|n| !n.is_empty())
                            .or_else(|| s.get("url").and_then(Value::as_str))
                            .unwrap_or_default()
                            .to_string(),
                        s.get("fingerprint")
                            .and_then(Value::as_str)
                            .map(str::to_string),
                    )
                })
                .collect();
            let publish = |options: Vec<Value>, rows: Vec<(String, Option<String>)>| {
                let weak = weak.clone();
                ui_thread::invoke(move |cx| {
                    let _ = weak.update(cx, |page, cx| {
                        if let Some(r) = page.rom_sources.as_mut()
                            && r.generation == generation
                        {
                            r.list = options;
                            r.sources = rows;
                            r.loaded = true;
                            cx.notify();
                        }
                    });
                });
            };
            publish(options.clone(), rows.clone());
            // the hosters' availability
            let urls = repacks::hoster_availability_uris(&options);
            if urls.is_empty() {
                return;
            }
            if let Ok(response) = api.post(
                "/hosters/availability",
                &json!({ "urls": urls }),
                Options::public(),
            ) {
                let results: Vec<(String, bool)> = response
                    .get("results")
                    .and_then(Value::as_array)
                    .map(|r| {
                        r.iter()
                            .filter_map(|x| {
                                Some((
                                    x.get("url")?.as_str()?.to_string(),
                                    x.get("available")?.as_bool()?,
                                ))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                if !results.is_empty() {
                    let mut options = options;
                    repacks::apply_hoster_availability(&mut options, &results);
                    publish(options, rows);
                }
            }
        });
    }

    /// `HYDRA_DEV_RECOMP_MODAL=rom-download|install|sources` opens the
    /// download options modal or the install modal's sources step once a page has
    /// loaded, for screenshots.
    pub(super) fn dev_open_rom_modal(&mut self, cx: &mut Context<Self>) {
        static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        let Ok(which) = std::env::var("HYDRA_DEV_RECOMP_MODAL") else {
            return;
        };
        if DONE.swap(true, std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let (which, fixture) = match which.strip_suffix(":fixture") {
            Some(which) => (which.to_string(), true),
            None => (which, false),
        };
        match which.as_str() {
            "rom-download" => self.open_rom_download(cx),
            // the install modal on its first step (location)
            "install" => {
                self.open_install_modal(false, cx);
                if let Some(install) = self.install.as_mut() {
                    install.step = "location";
                }
            }
            "sources" => {
                self.open_install_modal(false, cx);
                if let Some(install) = self.install.as_mut() {
                    install.step = "sources";
                }
            }
            _ => {}
        }
        // `:fixture`: three made-up options instead of the request's (their
        // URIs lead nowhere), for the rows' looks
        if fixture && let Some(r) = self.rom_sources.as_mut() {
            r.generation += 1;
            r.loaded = true;
            r.list = (1..=3)
                .map(|i| {
                    json!({
                        "id": format!("fixture-{i}"),
                        "title": format!("Legend of Zelda, The - Majora's Mask (USA) v1.{i}"),
                        "fileSize": format!("{}.4 MB", 20 + i),
                        "downloadSourceName": if i == 2 { "Another source" } else { "Fixture source" },
                        "uploadDate": format!("2026-0{i}-1{i}T10:00:00.000Z"),
                        "uris": [format!("magnet:?xt=urn:btih:{}", "0".repeat(40))],
                        "unavailableUris": if i == 3 {
                            json!([format!("magnet:?xt=urn:btih:{}", "0".repeat(40))])
                        } else {
                            json!([])
                        },
                    })
                })
                .collect();
            r.sources = vec![
                ("Fixture source".into(), Some("fp-1".into())),
                (
                    "Another source with a long name".into(),
                    Some("fp-2".into()),
                ),
            ];
        }
    }

    /// The "..." menu's Download options.
    pub(super) fn open_rom_download(&mut self, cx: &mut Context<Self>) {
        self.fetch_rom_sources(cx);
        if let Some(r) = self.rom_sources.as_mut() {
            r.modal = Some(ModalAnim::opening());
        }
        cx.notify();
    }

    fn close_rom_download(&mut self, cx: &mut Context<Self>) {
        if let Some(anim) = self.rom_sources.as_mut().and_then(|r| r.modal.as_mut()) {
            anim.close();
        }
        cx.notify();
    }

    /// The panel's Change: the folder the ROM downloads to.
    fn change_rom_download_path(&mut self, cx: &mut Context<Self>) {
        let current = self
            .rom_sources
            .as_ref()
            .map(|r| r.download_path.clone())
            .unwrap_or_default();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "recompilation-rom-download-path",
            move || {
                crate::services::file_dialog::FileDialog::new()
                    .set_directory(&current)
                    .pick_folder()
                    .map(|p| p.to_string_lossy().into_owned())
            },
            move |picked, cx| {
                let Some(folder) = picked else { return };
                let _ = weak.update(cx, |page, cx| {
                    if let Some(r) = page.rom_sources.as_mut() {
                        r.download_path = folder;
                    }
                    cx.notify();
                });
            },
        );
    }

    /// A row's start: the best available downloader and its first working
    /// URI, then the download into the folder (extracted on arrival).
    /// `in_modal`: the download options modal (it closes) or the install
    /// modal's sources step (back to the ROM step, waiting for the download).
    fn start_rom_download(&mut self, repack: Value, in_modal: bool, cx: &mut Context<Self>) {
        let Some(map) = repack.as_object().cloned() else {
            return;
        };
        let id = repack_id(&repack);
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
            premiumize_feature: features::downloader_enabled(Downloader::Premiumize),
            all_debrid_feature: features::downloader_enabled(Downloader::AllDebrid),
        };
        let available: Vec<Downloader> = repacks::download_options(&map, &ctx)
            .iter()
            .filter(|o| o.available)
            .map(|o| o.downloader)
            .collect();
        let downloader = repacks::default_downloader(&available);
        let unavailable: Vec<String> = map
            .get("unavailableUris")
            .and_then(Value::as_array)
            .map(|u| {
                u.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let uri = downloader.and_then(|downloader| {
            map.get("uris")
                .and_then(Value::as_array)?
                .iter()
                .filter_map(Value::as_str)
                .find(|candidate| {
                    !unavailable.iter().any(|u| u == candidate)
                        && repacks::downloaders_for_uri(candidate).contains(&downloader)
                })
                .map(str::to_string)
        });
        let (Some(downloader), Some(uri)) = (downloader, uri) else {
            toast::error(t("rom_download_unavailable"), cx);
            return;
        };
        let object_id = self.object_id();
        let title = self.detail("/game/title");
        let Some(r) = self.rom_sources.as_mut() else {
            return;
        };
        if r.download_path.is_empty() || r.starting.is_some() {
            return;
        }
        let from = r.rows.borrow().get(&id).and_then(|cell| cell.get());
        r.starting = Some(id);
        let payload = hydra_downloads::manager::StartPayload {
            object_id,
            title,
            shop: "launchbox".into(),
            download_path: r.download_path.clone(),
            downloader,
            parts: uri_parts(&map, &uri),
            uri,
            automatically_extract: true,
            automatically_delete_archive_files: prefs
                .get("deleteArchiveFilesAfterExtractionByDefault")
                .and_then(Value::as_bool)
                .unwrap_or(true),
            file_size: map
                .get("fileSize")
                .and_then(Value::as_str)
                .map(str::to_string),
            file_indices: None,
            selected_files_size: None,
        };
        crate::services::download_indicator::begin(cx);
        let weak = cx.entity().downgrade();
        downloads::start(
            payload,
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if let Some(r) = page.rom_sources.as_mut() {
                        r.starting = None;
                    }
                    match result {
                        Ok(()) => {
                            // flight.launch(null)
                            crate::services::download_indicator::launch(from, None, false, cx);
                            if in_modal {
                                page.close_rom_download(cx);
                            } else {
                                page.rom_download_started(cx);
                            }
                        }
                        Err(_) => {
                            crate::services::download_indicator::cancel(cx);
                            toast::error(t("rom_download_failed"), cx);
                        }
                    }
                    cx.notify();
                });
            },
            cx,
        );
        cx.notify();
    }

    /// The ROM's download state changed (a packet, the downloads list):
    /// a download that ended refreshes the ROM now and twice later
    /// ([`REFRESH_DELAYS_MS`]).
    pub(super) fn update_rom_download(&mut self, cx: &mut Context<Self>) {
        if self.current.is_none() {
            return;
        }
        let game_id = format!("launchbox:{}", self.object_id());
        let packet_progress = downloads::state(cx).and_then(|s| {
            s.read(cx)
                .last_packet
                .as_ref()
                .filter(|p| p.game_id == game_id)
                .map(|p| p.progress)
        });
        let record: Option<Value> = app::db().get_in(hydra_db::keys::DOWNLOADS, &game_id);
        // A PKG for this game extracts like a downloaded ROM does.
        let next = match crate::services::ps4_pkg::job(cx)
            .filter(|job| job.shop == "launchbox" && job.object_id == self.object_id())
        {
            Some(job) => RomDownload {
                phase: Some("extracting"),
                progress: job.progress,
            },
            None => rom_download_state(record.as_ref(), packet_progress),
        };
        if next == self.rom_download {
            return;
        }
        let ended = self.rom_download.phase.is_some() && next.phase.is_none();
        if next.phase.is_some()
            && let Some(install) = self.install.as_mut()
        {
            install.rom_starting = None;
            // the update step watches the update extract
            if install.step == "update" {
                install.was_updating = true;
            }
        }
        self.rom_download = next;
        // once it ended, the game is chosen again: the step moves on when
        // the game now has the version the port needs
        if ended
            && let Some(install) = self.install.as_mut()
            && install.step == "update"
            && std::mem::take(&mut install.was_updating)
        {
            self.check_update_needed(true, cx);
        }
        if ended {
            self.refresh_state(cx);
            for delay in REFRESH_DELAYS_MS {
                let weak = cx.entity().downgrade();
                cx.spawn(async move |_, cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(delay))
                        .await;
                    let _ = weak.update(cx, |page, cx| page.refresh_state(cx));
                })
                .detach();
            }
        }
        cx.notify();
    }

    /// The sources panel: where the ROM downloads to, then the list.
    pub(super) fn render_rom_sources(&self, in_modal: bool, cx: &mut Context<Self>) -> AnyElement {
        let Some(r) = self.rom_sources.as_ref() else {
            return div().into_any_element();
        };
        // __location: "Download to", the folder, Change
        let location = div()
            .w_full()
            .p(px(16.))
            .rounded(px(8.))
            .border_1()
            .border_color(white(0.06))
            .bg(hex(theme::DARK_BACKGROUND))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::SUBTLE))
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .child(t("rom_download_to")),
                    )
                    .child(tooltip::attach(
                        div()
                            .id("rom-download-path")
                            .text_size(px(theme::HINT_SIZE))
                            .text_color(hex(theme::MUTED))
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .child(r.download_path.clone()),
                        "rom-download-path",
                        r.download_path.clone(),
                        tooltip::Place::Top,
                    )),
            )
            .child(
                button("rom-download-change", ButtonTheme::Outline)
                    .label(t("rom_change_folder"))
                    .on_click(cx.listener(|page: &mut RecompilationPage, _, _, cx| {
                        page.change_rom_download_path(cx)
                    })),
            );
        // loaded, and no download options
        if r.loaded && r.list.is_empty() {
            return div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .children(self.rom_needs_line())
                .child(location)
                .child(
                    div()
                        .text_color(hex(theme::SUBTLE))
                        .child(t("rom_no_sources")),
                )
                .into_any_element();
        }
        // newest uploadDate first, the filter and the sources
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
        let term = r.filter_text.trim().to_lowercase();
        let language = app::i18n().language().to_string();
        let disabled = r.download_path.is_empty() || r.starting.is_some();
        let mut rows_map = r.rows.borrow_mut();
        rows_map.clear();
        let rows: Vec<AnyElement> = sorted
            .into_iter()
            .filter(|v| {
                let text = |k: &str| {
                    v.get(k)
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_lowercase()
                };
                (term.is_empty()
                    || text("title").contains(&term)
                    || text("downloadSourceName").contains(&term))
                    && (r.fingerprints.is_empty()
                        || r.sources.iter().any(|(name, fp)| {
                            fp.as_ref().is_some_and(|fp| r.fingerprints.contains(fp))
                                && v.get("downloadSourceName").and_then(Value::as_str)
                                    == Some(name.as_str())
                        }))
            })
            .enumerate()
            .map(|(i, v)| {
                let text = |k: &str| {
                    v.get(k)
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ")
                };
                let upload = v
                    .get("uploadDate")
                    .and_then(Value::as_str)
                    .and_then(hydra_core::library::parse_iso_millis)
                    .map(|ms| hydra_i18n::date::format_date(&language, ms))
                    .unwrap_or_default();
                let info = format!(
                    "{} - {} - {}",
                    text("fileSize"),
                    text("downloadSourceName"),
                    upload
                );
                let availability = v
                    .as_object()
                    .map(repacks::availability)
                    .unwrap_or("offline");
                let id = repack_id(&v);
                let title = text("title");
                let repack = v.clone();
                let cell: BoundsCell = Rc::default();
                rows_map.insert(id.clone(), cell.clone());
                let (color, glow) = match availability {
                    "online" => (hex(theme::SUCCESS), theme::rgba8(28, 151, 73, 0.5)),
                    "partial" => (hex(theme::WARNING), theme::rgba8(255, 193, 7, 0.5)),
                    _ => (hex(theme::ERROR), theme::rgba8(225, 29, 72, 0.4)),
                };
                let orb_key = format!("rom-source-orb-{i}");
                let orb = div()
                    .absolute()
                    .top(px(12.))
                    .right(px(12.))
                    .size(px(8.))
                    .child(tooltip::attach(
                        div()
                            .id(SharedString::from(orb_key.clone()))
                            .size(px(8.))
                            .rounded_full()
                            .bg(color)
                            .when(availability == "offline", |d| d.opacity(0.7))
                            .shadow(vec![
                                BoxShadow::new(px(0.), px(0.), glow).blur_radius(px(6.)),
                            ]),
                        orb_key,
                        tr(&format!("game_details.source_{availability}")),
                        tooltip::Place::Top,
                    ));
                let row = div()
                    .id(("rom-source", i))
                    .relative()
                    .flex_none()
                    .rounded(px(8.))
                    .bg(hex(theme::DARK_BACKGROUND))
                    .pt(px(12.))
                    .pb(px(12.))
                    .pl(px(16.))
                    .pr(px(32.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .transitions(|t| t.opacity(millis(200).with_easing(ease)))
                    .when(disabled, |d| {
                        d.opacity(theme::DISABLED_OPACITY)
                            .cursor(gpui::CursorStyle::OperationNotAllowed)
                    })
                    .when(!disabled, |d| {
                        d.cursor_pointer()
                            .active(|s| s.opacity(theme::ACTIVE_OPACITY))
                            .on_click(cx.listener(move |page: &mut RecompilationPage, _, _, cx| {
                                page.start_rom_download(repack.clone(), in_modal, cx)
                            }))
                    })
                    .child(
                        div()
                            .min_h(px(20.))
                            .text_size(px(theme::BUTTON_SIZE))
                            .text_color(hex(theme::MUTED))
                            .child(title),
                    )
                    .child(
                        div()
                            .min_h(px(20.))
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::BODY))
                            .child(info),
                    )
                    .child(orb);
                track_bounds(row, &cell).into_any_element()
            })
            .collect();
        drop(rows_map);
        // the sources with a fingerprint, 16 characters at most
        let filterable: Vec<(String, String, bool)> = r
            .sources
            .iter()
            .filter_map(|(name, fp)| {
                let fp = fp.clone()?;
                let label = if name.chars().count() > 16 {
                    format!("{}...", name.chars().take(16).collect::<String>())
                } else {
                    name.clone()
                };
                let checked = r.fingerprints.contains(&fp);
                Some((label, fp, checked))
            })
            .collect();
        let has_sources = !filterable.is_empty();
        let filter_open = r.filter_open;
        let cells: Vec<AnyElement> = filterable
            .into_iter()
            .enumerate()
            .map(|(i, (label, fp, checked))| {
                div()
                    .id(("rom-source-filter", i))
                    .h(px(40.))
                    .px(px(9.))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(white(0.12))
                    .hover(|s| s.border_color(white(0.2)))
                    .bg(theme::black(0.03))
                    .flex()
                    .items_center()
                    .child(
                        checkbox(("rom-source-filter-check", i), checked, label, false).on_click(
                            cx.listener(move |page: &mut RecompilationPage, _, _, cx| {
                                if let Some(r) = page.rom_sources.as_mut() {
                                    if r.fingerprints.contains(&fp) {
                                        r.fingerprints.retain(|f| *f != fp);
                                    } else {
                                        r.fingerprints.push(fp.clone());
                                    }
                                }
                                cx.notify();
                            }),
                        ),
                    )
                    .into_any_element()
            })
            .collect();
        let mut grid_rows = Vec::new();
        let mut cells = cells.into_iter().peekable();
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
        let list = div()
            .flex()
            .flex_col()
            .gap(px(16.))
            // __filter-top
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(
                        text_field(
                            "rom-sources-filter",
                            &r.filter,
                            t("rom_filter_sources"),
                            FieldTheme::Primary,
                        )
                        .flex_1(),
                    )
                    .when(has_sources, |d| {
                        d.child(
                            div()
                                .id("rom-sources-filter-toggle")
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
                                .on_click(cx.listener(|page: &mut RecompilationPage, _, _, cx| {
                                    if let Some(r) = page.rom_sources.as_mut() {
                                        r.filter_open = !r.filter_open;
                                    }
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
                                        .path(icon(if filter_open {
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
            // __source-grid
            .when(filter_open, |d| {
                d.child(div().flex().flex_col().gap(px(8.)).children(grid_rows))
            })
            // __repacks: 360px at most, scrolling
            .child(
                div()
                    .id("rom-sources-list")
                    .max_h(px(360.))
                    .overflow_y_scroll()
                    .pr(px(4.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .children(rows),
            );
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .children(self.rom_needs_line())
            .child(location)
            .child(list)
            .into_any_element()
    }

    /// The download options modal: the panel under "Download the ROM".
    pub(super) fn render_rom_download_modal(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self
            .rom_sources
            .as_ref()
            .and_then(|r| r.modal.as_ref())
            .is_some_and(|a| a.done(now))
            && let Some(r) = self.rom_sources.as_mut()
        {
            r.modal = None;
        }
        let anim = self.rom_sources.as_ref()?.modal.as_ref()?;
        if anim.running(now) {
            window.request_animation_frame();
        }
        let body = div()
            .w(px(560.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(self.render_rom_sources(true, cx))
            .into_any_element();
        let anim = self.rom_sources.as_ref()?.modal.as_ref()?;
        let weak = cx.entity().downgrade();
        Some(crate::overlay::window_layer(
            window,
            crate::overlay::priority::MODAL,
            modal_frame(
                "rom-download-modal",
                ModalSpec {
                    title: t("rom_choice_download"),
                    description: None,
                    large: false,
                    no_padding: false,
                    count: None,
                },
                anim,
                now,
                body,
                move |_, cx| {
                    let _ = weak.update(cx, |page, cx| page.close_rom_download(cx));
                },
            ),
        ))
    }
}
