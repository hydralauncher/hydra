//! The download manager (hydra-downloads) wired to the UI: its progress
//! packets and list changes reach the Downloads page, the sidebar and the
//! game page through the `Downloads` entity; the UI's actions run on
//! worker threads.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, OnceLock};

use gpui::{App, AppContext, Context, Entity, Global, SharedString};
use hydra_analytics::{DownloadStage, Protocol};
use hydra_bp_data::toast::ToastType;
use hydra_core::repacks::Downloader;
use hydra_downloads::layout;
use hydra_downloads::manager::{Event, Manager, Progress, StartPayload, Verification};
use serde_json::Value;

use crate::app::{self, tr, tr_with};
use crate::big_picture::prompts;
use crate::components::toast;
use crate::{shell, ui_thread};

static MANAGER: OnceLock<Arc<Manager>> = OnceLock::new();

/// What views read: the live packet, the extraction in progress, and a
/// revision that moves whenever the downloads list changed.
#[derive(Default)]
pub struct Downloads {
    /// The last progress packet.
    pub last_packet: Option<Progress>,
    /// The extraction in progress: (the game's visible id, progress)
    pub extraction: Option<(String, f64)>,
    pub revision: u64,
    /// Moves with every progress packet, and only then.
    pub packets: u64,
    /// The game ids the torrent engine seeds.
    pub seeding: Vec<String>,
    /// What each of them uploads: (bytes per second, peers).
    pub seed_rates: HashMap<String, (f64, u64)>,
    /// The PS4 PKG job running now (extracting a game or applying an
    /// update), shown like a download extracting.
    pub ps4_pkg_job: Option<hydra_emulators::ps4_pkg::job::JobEvent>,
    /// Resumed on the Downloads page and not downloading yet: shown as
    /// downloading at once, so that its Resume button doesn't stay until the
    /// first progress, seconds later (a torrent's metadata: up to a minute).
    /// The value: the manager answered.
    pub resuming: HashMap<String, bool>,
    /// The file verifications that run or found damage, by download id.
    pub verifications: HashMap<String, Verification>,
}

struct DownloadsGlobal(Entity<Downloads>);

impl Global for DownloadsGlobal {}

pub fn manager() -> Option<Arc<Manager>> {
    MANAGER.get().cloned()
}

/// The state entity (views `cx.observe` it).
pub fn state(cx: &App) -> Option<Entity<Downloads>> {
    cx.try_global::<DownloadsGlobal>().map(|g| g.0.clone())
}

/// Start the manager.
pub fn init(cx: &mut App) {
    let entity = cx.new(|_| Downloads::default());
    cx.set_global(DownloadsGlobal(entity));
    // the PKG keys' folder, the finished download's PKG step and the PKG
    // job's events, before any download finishes
    super::ps4_pkg::init();
    let core = app::core();
    let manager = Manager::new(
        core.db.clone(),
        Some(core.api.clone()),
        &core.native_dir,
        Box::new(|event| ui_thread::invoke(move |cx| on_event(event, cx))),
    );
    // before the downloads start: off, they use the built-in hosters
    manager
        .hoster_scripts()
        .set_enabled(super::features::hoster_scripts());
    let _ = MANAGER.set(manager.clone());
    // the global trackers list, refreshed at startup
    {
        let db = core.db.clone();
        std::thread::spawn(move || hydra_downloads::global_trackers::refresh_on_startup(&db));
    }
    // the torrent engine, and its network interface (sent when the engine
    // starts)
    manager.set_torrent_bridge(super::torrent::bridge());
    // the managed Epic installs' transfers (built by epic::init)
    manager.set_epic_transfers(super::epic_managed::transfers());
    manager.set_network_interface(super::torrent::stored_binding(&super::prefs::get()));
    // the stored download speed limit
    manager.set_speed_limit(super::prefs::speed_limit(&super::prefs::get()));
    // HYDRA_DEV_INSTALLER_FOLDER: a test download with an installer
    super::installer::dev_seed(cx);
    super::game_transfer::dev_seed();
    super::prefs::dev_seed();
    // the installers a quit interrupted, before the downloads start
    super::installer::recover_interrupted(super::installer::Handles::current());
    std::thread::Builder::new()
        .name("downloads-bootstrap".into())
        .spawn(move || {
            manager.bootstrap();
            manager.spawn_watch_loop();
        })
        .ok();
    // the common redistributables' installers (Windows, after the downloads
    // start)
    super::common_redist::download_at_startup();
    // HYDRA_DEV_PS4_PKG_DOWNLOAD=<shop:objectId>|<download path>|<folder
    // name>[|keep]: a finished download of that library game at that local
    // file or folder (nothing is downloaded), then its extraction as when a
    // download completes with "extract automatically": its PS4 PKGs go
    // through the PKG step (test data copies only)
    if let Ok(spec) = std::env::var("HYDRA_DEV_PS4_PKG_DOWNLOAD") {
        dev_ps4_pkg_download(&spec);
    }
    // HYDRA_DEV_DOWNLOAD_ACTION=<cancel|extract>:<shop:objectId>: that
    // Downloads page action, 5 s after startup (test data copies only)
    if let Ok(value) = std::env::var("HYDRA_DEV_DOWNLOAD_ACTION")
        && let Some((action, id)) = value.split_once(':')
        && let Some((shop, object_id)) = id.split_once(':')
    {
        let (action, shop, object_id) =
            (action.to_string(), shop.to_string(), object_id.to_string());
        ui_thread::spawn(
            "dev-download-action",
            || std::thread::sleep(std::time::Duration::from_secs(5)),
            move |_, _| match action.as_str() {
                "cancel" => cancel_and_remove(&shop, &object_id),
                "extract" => extract(&format!("{shop}:{object_id}")),
                other => log::warn!("HYDRA_DEV_DOWNLOAD_ACTION: unknown action {other}"),
            },
        );
    }
}

/// HYDRA_DEV_PS4_PKG_DOWNLOAD: stage a completed download record and
/// extract it 3 s after startup.
fn dev_ps4_pkg_download(spec: &str) {
    let parts: Vec<&str> = spec.split('|').collect();
    let (Some(id), Some(path), Some(folder)) = (parts.first(), parts.get(1), parts.get(2)) else {
        log::warn!(
            "HYDRA_DEV_PS4_PKG_DOWNLOAD: <shop:objectId>|<download path>|<folder name>[|keep]"
        );
        return;
    };
    let Some((shop, object_id)) = id.split_once(':') else {
        return;
    };
    let keep = parts.get(3) == Some(&"keep");
    let mut download = serde_json::json!({
        "shop": shop,
        "objectId": object_id,
        "status": "complete",
        "progress": 1,
        "bytesDownloaded": 0,
        "downloadPath": path,
        "downloader": hydra_core::repacks::Downloader::Gofile.number(),
        "uri": "",
        "folderName": folder,
        "shouldSeed": false,
        "timestamp": app::now_ms(),
        "queued": false,
        "pinnedToHero": false,
        "extracting": true,
        "automaticallyExtract": true,
        "automaticallyDeleteArchiveFiles": !keep,
    });
    let Some(record) = download.as_object_mut().map(std::mem::take) else {
        return;
    };
    hydra_downloads::layout::put(&app::db(), &record);
    let id = id.to_string();
    ui_thread::spawn(
        "dev-ps4-pkg-download",
        || std::thread::sleep(std::time::Duration::from_secs(3)),
        move |_, cx| {
            touch(cx);
            if let Some(manager) = manager() {
                manager.extract(&id);
            }
        },
    );
}

fn update(cx: &mut App, f: impl FnOnce(&mut Downloads, &mut Context<Downloads>)) {
    if let Some(entity) = state(cx) {
        entity.update(cx, |d, cx| {
            f(d, cx);
            cx.notify();
        });
    }
}

/// Analytics' `download`. Only how it downloads is read from the record,
/// never what or from where.
fn track(game_id: &str, stage: DownloadStage, error: Option<hydra_analytics::ErrorCode>) {
    if !hydra_analytics::sends_usage() {
        return;
    }
    if let Some(download) = layout::get(&app::db(), game_id) {
        track_downloader(
            download.get("downloader").and_then(Value::as_i64),
            stage,
            error,
        );
    }
}

pub(crate) fn downloader_code(downloader: Downloader) -> &'static str {
    match downloader {
        Downloader::RealDebrid => "real_debrid",
        Downloader::Torrent => "torrent",
        Downloader::Gofile => "gofile",
        Downloader::PixelDrain => "pixeldrain",
        Downloader::Datanodes => "datanodes",
        Downloader::Mediafire => "mediafire",
        Downloader::TorBox => "torbox",
        Downloader::Hydra => "nimbus",
        Downloader::FuckingFast => "fuckingfast",
        Downloader::Rootz => "rootz",
        Downloader::Premiumize => "premiumize",
        Downloader::AllDebrid => "alldebrid",
        Downloader::ArchiveOrg => "archive_org",
        Downloader::Epic => "epic",
        Downloader::FileKeeper => "filekeeper",
        // Never its name: it may be the user's own
        Downloader::Script(_) => "script",
    }
}

fn failure_code(text: &str) -> hydra_analytics::ErrorCode {
    use hydra_analytics::ErrorCode;
    match hydra_downloads::errors::key::ALL
        .iter()
        .find(|key| **key == text)
    {
        Some(key) => ErrorCode::named(key),
        None => ErrorCode::of_text(text).unwrap_or_else(|| ErrorCode::named("unknown")),
    }
}

fn track_downloader(
    downloader: Option<i64>,
    stage: DownloadStage,
    error: Option<hydra_analytics::ErrorCode>,
) {
    let protocol = if downloader == Some(Downloader::Torrent.number()) {
        Protocol::Torrent
    } else {
        Protocol::Http
    };
    hydra_analytics::track(hydra_analytics::Event::Download {
        stage,
        protocol,
        downloader: downloader
            .and_then(Downloader::from_i64)
            .map(downloader_code),
        error,
    });
}

/// Analytics' `download` of a start: asked for, and refused.
fn track_start(
    downloader: Downloader,
    done: impl FnOnce(Result<(), String>, &mut App) + Send + 'static,
) -> impl FnOnce(Result<(), String>, &mut App) + Send + 'static {
    let downloader = Some(downloader.number());
    track_downloader(downloader, DownloadStage::Started, None);
    move |result, cx| {
        if let Err(error) = &result {
            track_downloader(downloader, DownloadStage::Failed, Some(failure_code(error)));
        }
        done(result, cx);
    }
}

/// Cancels the download, counted when there was a download to cancel (a
/// finished one only leaves the list).
fn cancel_counted(manager: &Arc<Manager>, shop: &str, object_id: &str) {
    let id = format!("{shop}:{object_id}");
    let unfinished = hydra_analytics::sends_usage()
        && layout::get(&app::db(), &id).is_some_and(|d| {
            !matches!(layout::status(&d), "complete" | "removed" | "seeding")
                && d.get("progress").and_then(Value::as_f64) != Some(1.)
        });
    if unfinished {
        track(&id, DownloadStage::Cancelled, None);
    }
    manager.cancel_by_id(shop, object_id);
}

fn on_event(event: Event, cx: &mut App) {
    match event {
        Event::Failed { game_id, error } => {
            track(&game_id, DownloadStage::Failed, Some(failure_code(&error)))
        }
        Event::Progress(packet) => {
            // the taskbar button shows the active download
            super::taskbar_badge::set_progress(packet.as_ref().map(|p| p.progress), cx);
            // Big Picture's downloads hear every packet
            crate::big_picture::on_download_progress(packet.as_ref());
            update(cx, |d, _| {
                if let Some(packet) = &packet {
                    d.resuming.remove(&packet.game_id);
                }
                d.last_packet = packet;
                d.packets += 1;
            })
        }
        Event::Updated => {
            update(cx, |d, _| d.revision += 1);
            settle_resuming(cx);
            shell::reload_library(cx);
        }
        Event::ExtractionProgress { game_id, progress } => update(cx, |d, _| {
            d.extraction = Some((game_id, progress));
            d.revision += 1;
        }),
        Event::ExtractionComplete { game_id, notify } => {
            update(cx, |d, _| {
                d.extraction = None;
                d.revision += 1;
            });
            shell::reload_library(cx);
            if notify {
                crate::services::notify::extraction_complete(&game_id);
                prompts::tell_extraction_complete(&game_id, cx);
            }
        }
        Event::ExtractionFailed { game_id, failure } => {
            update(cx, |d, _| {
                d.extraction = None;
                d.revision += 1;
            });
            shell::reload_library(cx);
            use hydra_downloads::extraction::Failure;
            let (title, description): (SharedString, SharedString) = match failure {
                Failure::UnsupportedFormat(format) => (
                    tr("downloads.extraction_unsupported_format_title"),
                    tr_with(
                        "downloads.extraction_unsupported_format_description",
                        &[("format", format.as_str().into())],
                    ),
                ),
                Failure::FileNotFound => (
                    tr("downloads.extraction_file_not_found_title"),
                    tr("downloads.extraction_file_not_found_description"),
                ),
                Failure::Ps4PkgKeysUnavailable => (
                    tr("downloads.extraction_failed_title"),
                    tr("downloads.extraction_pkg_keys_unavailable_description"),
                ),
                Failure::Other => (
                    tr("downloads.extraction_failed_title"),
                    tr("downloads.extraction_failed_description"),
                ),
            };
            crate::services::notify::extraction_failed(&game_id, &title, &description);
            prompts::tell(
                prompts::Message {
                    subject: prompts::Subject::ExtractionFailed,
                    kind: ToastType::Error,
                    title,
                    text: Some(description),
                    game: Some(game_id),
                },
                cx,
            );
        }
        Event::SeedingStatus(seeds) => {
            let seeds: Vec<_> = seeds
                .into_iter()
                .filter(|s| s.status == hydra_downloads::manager::TORRENT_SEEDING)
                .collect();
            let seed_rates: HashMap<String, (f64, u64)> = seeds
                .iter()
                .map(|s| (s.game_id.clone(), (s.upload_speed, s.num_peers)))
                .collect();
            let seeding: Vec<String> = seeds.into_iter().map(|s| s.game_id).collect();
            // every 2 seconds: only a change redraws the views
            if state(cx).is_some_and(|s| {
                let s = s.read(cx);
                s.seeding != seeding || s.seed_rates != seed_rates
            }) {
                update(cx, |d, _| {
                    d.seeding = seeding;
                    d.seed_rates = seed_rates;
                });
            }
        }
        Event::Verifications(verifications) => {
            if state(cx).is_some_and(|s| s.read(cx).verifications != verifications) {
                update(cx, |d, _| d.verifications = verifications);
            }
        }
        Event::Verified {
            title,
            game_id,
            damaged_bytes,
        } => {
            log::info!("[Downloads] {game_id} verified: damaged bytes {damaged_bytes:?}");
            let title = [("title", title.into())];
            match damaged_bytes {
                Some(_) => toast::warning(tr_with("downloads.verify_damaged_toast", &title), cx),
                None => toast::success(tr_with("downloads.verify_intact_toast", &title), cx),
            }
        }
        Event::VerifyFailed { game_id } => {
            log::error!("[Downloads] {game_id}: the verification stopped with an error");
            toast::error(tr("downloads.verify_failed"), cx);
        }
        Event::Halted { title, game_id } => {
            track(
                &game_id,
                DownloadStage::Failed,
                Some(hydra_analytics::ErrorCode::named("disk_full")),
            );
            // the library reloads, then a toast and the OS notification
            shell::reload_library(cx);
            prompts::tell(
                prompts::Message {
                    subject: prompts::Subject::DiskFull,
                    kind: ToastType::Error,
                    title: tr("downloads.download_halted_title"),
                    text: Some(tr_with(
                        "downloads.download_halted_description",
                        &[("title", title.into())],
                    )),
                    game: Some(game_id.clone()),
                },
                cx,
            );
            crate::services::notify::download_halted(&game_id);
        }
        Event::Completed { title, game_id } => {
            track(&game_id, DownloadStage::Completed, None);
            log::info!("[Downloads] {game_id} complete: {title}");
            crate::services::notify::download_complete(&game_id);
            prompts::tell_download_complete(&game_id, cx);
        }
        Event::ArchiveDeletionPrompt { game_id, paths } => {
            archive_deletion_prompt(&game_id, paths, cx)
        }
        Event::ClassicsFilesReady { game_id, folder } => {
            // the downloaded discs link to their classics games, then the
            // library reloads
            let db = app::db();
            ui_thread::spawn(
                "classics-auto-link",
                move || {
                    let linked =
                        hydra_emulators::discs::auto_link_downloaded(&db, &game_id, &folder);
                    if linked.is_some_and(|l| l.added > 0 && l.retroarch) {
                        hydra_emulators::retroarch::refresh_library_stats(&db);
                    }
                    linked.is_some_and(|l| l.added > 0)
                },
                |added, cx| {
                    if added {
                        shell::reload_library(cx);
                    }
                },
            );
        }
    }
}

pub(super) type QueuedPrompt = Box<dyn FnOnce(&mut App)>;

thread_local! {
    static QUEUED_PROMPTS: RefCell<VecDeque<QueuedPrompt>> = RefCell::new(VecDeque::new());
    static PROMPTS_WAITING: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn enqueue_prompt(show: QueuedPrompt, cx: &mut App) {
    QUEUED_PROMPTS.with_borrow_mut(|queue| queue.push_back(show));
    if !PROMPTS_WAITING.replace(true) {
        crate::components::modal::when_idle(show_next_prompt, cx);
    }
}

fn show_next_prompt(cx: &mut App) {
    if crate::components::modal::is_open(cx) {
        crate::components::modal::when_idle(show_next_prompt, cx);
        return;
    }
    let Some(show) = QUEUED_PROMPTS.with_borrow_mut(VecDeque::pop_front) else {
        PROMPTS_WAITING.set(false);
        return;
    };
    show(cx);
    crate::components::modal::when_idle(show_next_prompt, cx);
}

pub fn short_file_name(paths: &[String]) -> String {
    let full = paths
        .first()
        .and_then(|p| p.rsplit(['/', '\\']).next())
        .unwrap_or_default()
        .to_string();
    const MAX_LENGTH: usize = 40;
    if full.chars().count() > MAX_LENGTH {
        format!("{}…", full.chars().take(MAX_LENGTH).collect::<String>())
    } else {
        full
    }
}

/// Deletes the archives of a finished extraction, off the UI thread.
pub fn delete_archives(paths: Vec<String>) {
    let db = app::db();
    std::thread::Builder::new()
        .name("delete-archive".into())
        .spawn(move || {
            for path in paths {
                hydra_downloads::extraction::delete_archive_file(&db, std::path::Path::new(&path));
            }
        })
        .ok();
}

/// The archive deletion modal: "Would you like to delete <first archive, 40
/// characters>?"; Yes deletes every archive. Each call is its own prompt,
/// shown after the one before it closes.
/// Big Picture asks in its own dialog while it is open.
pub fn archive_deletion_prompt(game_id: &str, paths: Vec<String>, cx: &mut App) {
    if prompts::ask_archives(game_id, &paths, cx) {
        return;
    }
    let file_name = short_file_name(&paths);
    let title = tr_with(
        "downloads.delete_archive_title",
        &[("fileName", file_name.into())],
    );
    let description = tr("downloads.delete_archive_description");
    enqueue_prompt(
        Box::new(move |cx| {
            let confirm = crate::components::modal::Confirm::new(
                title,
                description,
                tr("downloads.yes"),
                tr("downloads.no"),
                false,
                move |_, _| delete_archives(paths),
            );
            crate::components::modal::confirm(confirm, cx);
        }),
        cx,
    );
}

fn run<T: Send + 'static>(
    name: &str,
    work: impl FnOnce(Arc<Manager>) -> T + Send + 'static,
    done: impl FnOnce(T, &mut App) + Send + 'static,
) -> bool {
    let Some(manager) = manager() else {
        return false;
    };
    ui_thread::spawn(name, move || work(manager), done);
    true
}

/// Starts a download: `Err` carries the error key or message.
pub fn start(
    payload: StartPayload,
    done: impl FnOnce(Result<(), String>, &mut App) + Send + 'static,
    cx: &mut App,
) {
    // `run` drops `done` when there is no manager: answer here, after the
    // caller's update (the caller is usually updating the view `done` updates)
    if manager().is_none() {
        cx.defer(move |cx| done(Err("Downloads are not ready".into()), cx));
        return;
    }
    let done = track_start(payload.downloader, done);
    run(
        "download-start",
        move |m| m.start_game_download(payload),
        done,
    );
}

/// Adds a download to the queue (the modal's "Add to queue").
pub fn add_to_queue(
    payload: StartPayload,
    done: impl FnOnce(Result<(), String>, &mut App) + Send + 'static,
    cx: &mut App,
) {
    // `run` drops `done` when there is no manager: answer here, after the
    // caller's update (the caller is usually updating the view `done` updates)
    if manager().is_none() {
        cx.defer(move |cx| done(Err("Downloads are not ready".into()), cx));
        return;
    }
    let done = track_start(payload.downloader, done);
    run(
        "download-queue",
        move |m| m.add_game_to_queue(payload),
        done,
    );
}

pub fn pause(shop: &str, object_id: &str, confirmed: bool) {
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    run(
        "download-pause",
        move |m| m.pause_by_id_confirmed(&shop, &object_id, confirmed),
        |_, _| {},
    );
}

/// Pausing asks first: a TorBox ZIP that can't resume.
pub fn requires_pause_confirmation(shop: &str, object_id: &str) -> bool {
    manager().is_some_and(|m| m.requires_pause_confirmation(&format!("{shop}:{object_id}")))
}

/// Why the download can't resume: its hoster or debrid service is turned off.
pub fn turned_off(shop: &str, object_id: &str) -> Option<String> {
    let download = layout::get(&app::db(), &format!("{shop}:{object_id}"))?;
    let downloader = download
        .get("downloader")
        .and_then(Value::as_i64)
        .and_then(Downloader::from_i64)?;
    let flag_is_off = super::features::loaded() && !super::features::downloader_offered(downloader);
    (flag_is_off || hydra_core::hosters::is_off(downloader))
        .then(|| format!("{} downloads are turned off.", downloader.name()))
}

pub fn resume(shop: &str, object_id: &str, strategy: &'static str) {
    resume_then(shop, object_id, strategy, |_, _| {});
}

/// The Downloads page's Resume (`interruptActive`): the download shows as
/// downloading from the click on ([`Downloads::resuming`]).
pub fn resume_now(shop: &str, object_id: &str, cx: &mut App) {
    if let Some(reason) = turned_off(shop, object_id) {
        toast::error(reason, cx);
        return;
    }
    let id = format!("{shop}:{object_id}");
    update(cx, |d, _| {
        d.resuming.insert(id.clone(), false);
    });
    resume_then(shop, object_id, "interruptActive", move |resumed, cx| {
        update(cx, |d, _| {
            if !resumed {
                d.resuming.remove(&id);
            } else if let Some(answered) = d.resuming.get_mut(&id) {
                *answered = true;
            }
        });
        settle_resuming(cx);
    });
}

/// Forgets the resumes that won't download: the manager answered, and the
/// record is no longer active (paused again, failed or cancelled).
fn settle_resuming(cx: &mut App) {
    let answered = state(cx).is_some_and(|s| s.read(cx).resuming.values().any(|a| *a));
    if !answered {
        return;
    }
    let db = app::db();
    update(cx, |d, _| {
        d.resuming.retain(|id, answered| {
            !*answered || layout::get(&db, id).is_some_and(|r| layout::status(&r) == "active")
        });
    });
}

/// Resumes the download, then gives the answer (false: it didn't resume).
pub fn resume_then(
    shop: &str,
    object_id: &str,
    strategy: &'static str,
    done: impl FnOnce(bool, &mut App) + Send + 'static,
) {
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    run(
        "download-resume",
        move |m| m.resume(&shop, &object_id, strategy, None),
        done,
    );
}

pub fn cancel(shop: &str, object_id: &str) {
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    run(
        "download-cancel",
        move |m| cancel_counted(&m, &shop, &object_id),
        |_, _| {},
    );
}

/// The Downloads page's cancel: the download stops, then the partial files,
/// the `.meta` file and the record go (an Epic download through the managed
/// removal, whose checks still run for an Epic update, which then keeps the
/// installed game).
pub fn cancel_and_remove(shop: &str, object_id: &str) {
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    let key = hydra_db::keys::game(&shop, &object_id);
    let db = app::db();
    let remove = super::epic::removal_with(&key, false, true);
    run(
        "download-cancel",
        move |m| {
            cancel_counted(&m, &shop, &object_id);
            remove(&db)
        },
        |result, cx| {
            if let Err(error) = result {
                log::error!("Failed to remove the files of a cancelled download: {error}");
            }
            touch(cx);
            shell::reload_library(cx);
        },
    );
}

/// [`cancel_and_remove`] for a caller that waits for it on a worker.
pub fn cancel_and_remove_blocking(
    shop: &str,
    object_id: &str,
) -> impl FnOnce() -> Result<(), String> + Send + use<> {
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    let key = hydra_db::keys::game(&shop, &object_id);
    let remove = super::epic::removal_with(&key, false, true);
    move || {
        let manager = manager().ok_or("Downloads are not ready")?;
        cancel_counted(&manager, &shop, &object_id);
        remove(&app::db())
    }
}

/// Moves the download up or down the queue.
pub fn move_in_queue(shop: &str, object_id: &str, up: bool) {
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    run(
        "download-queue-move",
        move |m| m.move_in_queue(&shop, &object_id, up),
        |_, _| {},
    );
}

/// A magnet's files through the debrid `downloader`.
pub fn debrid_files(
    magnet: String,
    downloader: hydra_core::repacks::Downloader,
    done: impl FnOnce(Result<hydra_downloads::manager::TorrentFiles, String>, &mut App) + Send + 'static,
) {
    // `run` drops `done` when there is no manager: answer here, after the
    // caller's update (the caller is usually updating the view `done` updates)
    if manager().is_none() {
        ui_thread::invoke(move |cx| {
            done(Err("download_error_torrent_files_unavailable".into()), cx)
        });
        return;
    }
    run(
        "debrid-files",
        move |m| m.debrid_files(&magnet, downloader),
        done,
    );
}

/// A plain torrent's files from the engine's metadata (the dry run's
/// stand-in has none).
pub fn torrent_files(
    magnet: String,
    done: impl FnOnce(Result<hydra_downloads::manager::TorrentFiles, String>, &mut App) + Send + 'static,
) {
    // `run` drops `done` when there is no manager: answer here, after the
    // caller's update (the caller is usually updating the view `done` updates)
    if manager().is_none() {
        ui_thread::invoke(move |cx| {
            done(Err("download_error_torrent_files_unavailable".into()), cx)
        });
        return;
    }
    run("torrent-files", move |m| m.torrent_files(&magnet), done);
}

/// Extracts the finished download.
pub fn extract(id: &str) {
    let id = id.to_string();
    run(
        "download-extract",
        move |m| m.extract_game_download(&id),
        |_, _| {},
    );
}

/// The downloads list changed outside the manager (files deleted).
pub fn touch(cx: &mut App) {
    update(cx, |d, _| d.revision += 1);
}

/// Stops seeding the game.
pub fn pause_seed(shop: &str, object_id: &str) {
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    run(
        "seed-pause",
        move |m| m.pause_game_seed(&shop, &object_id),
        |_, _| {},
    );
}

/// Seeds the game again.
pub fn resume_seed(shop: &str, object_id: &str) {
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    run(
        "seed-resume",
        move |m| m.resume_game_seed(&shop, &object_id),
        |_, _| {},
    );
}

/// The game's files are being removed: a repair would download them again.
fn is_being_deleted(shop: &str, object_id: &str) -> bool {
    super::deleting::is_deleting(&format!("{shop}:{object_id}"))
}

/// Checks a finished torrent's files against the torrent's hashes.
pub fn verify_files(shop: &str, object_id: &str) {
    if is_being_deleted(shop, object_id) {
        return;
    }
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    run(
        "verify-files",
        move |m| m.verify_files(&shop, &object_id),
        |result, cx| {
            if let Err(error) = result {
                log::error!("[Downloads] Could not verify files: {error}");
                toast::error(tr("downloads.verify_failed"), cx);
            }
        },
    );
}

/// Stops a running verification.
pub fn stop_verifying(shop: &str, object_id: &str) {
    if is_being_deleted(shop, object_id) {
        return;
    }
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    run(
        "verify-stop",
        move |m| m.stop_verifying(&shop, &object_id),
        |_, _| {},
    );
}

/// Downloads again what a verification found damaged.
pub fn repair_files(shop: &str, object_id: &str) {
    if is_being_deleted(shop, object_id) {
        return;
    }
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    run(
        "verify-repair",
        move |m| m.repair_files(&shop, &object_id),
        |result, cx| {
            if let Err(error) = result {
                log::error!("[Downloads] Could not repair files: {error}");
                toast::error(tr("downloads.verify_failed"), cx);
            }
        },
    );
}

/// Stops the active download (sign-out).
pub fn stop_active() {
    run("download-stop", |m| m.stop_active(), |_, _| {});
}

pub fn has_active_download(cx: &App) -> bool {
    state(cx).is_some_and(|s| s.read(cx).last_packet.is_some())
}

/// Work on a game's files that a restart would cut short.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Running {
    /// Downloading, or resuming.
    Download,
    Extraction,
    Ps4Package,
}

/// What runs now, each with its game (`shop:objectId`).
pub fn running(cx: &App) -> Vec<(String, Running)> {
    let Some(state) = state(cx) else {
        return Vec::new();
    };
    let state = state.read(cx);
    let packet = state.last_packet.as_ref().map(|p| &p.game_id);
    let extraction = state.extraction.as_ref().map(|(id, _)| id);
    let mut running: Vec<(String, Running)> = packet
        .into_iter()
        .chain(state.resuming.keys().filter(|id| Some(*id) != packet))
        // the extraction follows the game's download
        .filter(|id| Some(*id) != extraction)
        .map(|id| (id.clone(), Running::Download))
        .chain(extraction.map(|id| (id.clone(), Running::Extraction)))
        .collect();
    running.extend(
        state
            .ps4_pkg_job
            .iter()
            .map(|job| (job.game_id(), Running::Ps4Package)),
    );
    running
}

pub fn busy(cx: &App) -> bool {
    !running(cx).is_empty()
}
