//! The PS4 PKG wiring of the app.
//!
//! - The PKG job (`hydra_emulators::ps4_pkg::job`) is followed into the
//!   downloads state (`Downloads::ps4_pkg_job`), where Downloads, the
//!   sidebar's download icon and the game page show it; an applied update
//!   toasts its version, a failed job its reason.
//! - `request_extraction`: Play on a PKG disc asks before extracting it.
//! - `pick`: a PKG from the file dialog, checked, then applied as an
//!   update over the game folder, installed as DLC, or (with `Accept::Any`,
//!   after asking) extracted as a new disc.
//! - `has_game_folder`: checked on a worker, asked again on each game menu
//!   open and General tab mount (`ask_game_folder`).
//! - The finished download's PKG step (`hydra_downloads::ps4_pkg`).
//!
//! The keys live in `<userData>/ps4-pkg-keys.json` (`init` points the store
//! there).

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use gpui::{App, SharedString};
use hydra_bp_data::toast::ToastType;
use hydra_emulators::ps4_pkg::actions::{self, Accept};
use hydra_emulators::ps4_pkg::job::{self, Failure, JobEvent, Mode, Phase};

use crate::app::{self, tr, tr_with};
use crate::big_picture::prompts;
use crate::components::modal::{self, Confirm};
use crate::components::toast;
use crate::{shell, ui_thread};

thread_local! {
    /// The picks in progress, by `shop:objectId:accept`.
    static BUSY: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
    /// The game folder answers, by game id.
    static FOLDERS: RefCell<HashMap<String, Folder>> = RefCell::new(HashMap::new());
    /// The last game folder ask (each menu open, tab mount, disc change).
    static NEXT_ASK: Cell<u64> = const { Cell::new(0) };
}

/// Whether one game has an extracted PS4 game folder.
#[derive(Clone)]
struct Folder {
    /// The disc paths it was asked for.
    disc_key: String,
    /// The ask its answer has to come from.
    ask: u64,
    /// None while the check runs (unless a menu keeps its last answer).
    answer: Option<Found>,
}

#[derive(Clone, Copy)]
struct Found {
    any: bool,
    emulator: bool,
}

/// The finished download's PKG step: hydra-emulators' PKG extraction.
struct DownloadStep(std::sync::Arc<hydra_db::Db>);

impl hydra_downloads::ps4_pkg::Step for DownloadStep {
    fn is_ps4_pkg_download(&self, game_id: &str, file: &Path) -> bool {
        hydra_emulators::ps4_pkg::download::is_ps4_pkg_download(&self.0, game_id, file)
    }

    fn extract(
        &self,
        game_id: &str,
        download_path: &Path,
        folder_name: &str,
        delete_pkg: bool,
        progress: &(dyn Fn(f64, bool) + Sync),
    ) -> hydra_downloads::ps4_pkg::Outcome {
        use hydra_downloads::ps4_pkg::Outcome;
        use hydra_emulators::ps4_pkg::download::{self, Outcome as Done};
        match download::extract_download(
            &self.0,
            game_id,
            download_path,
            folder_name,
            delete_pkg,
            progress,
        ) {
            Done::Nothing => Outcome::Nothing,
            Done::Extracted {
                folder_name,
                kept_pkgs,
            } => Outcome::Extracted {
                folder_name,
                kept_pkgs,
            },
            Done::Cancelled => Outcome::Cancelled,
            Done::Failed {
                error,
                target,
                keys_unavailable,
            } => Outcome::Failed {
                error,
                target,
                keys_unavailable,
            },
        }
    }

    fn extracted_game_folder(&self, pkg: &Path) -> Option<PathBuf> {
        hydra_emulators::ps4_pkg::install::extracted_game_folder(pkg)
    }

    fn cancel(&self, game_id: &str) {
        hydra_emulators::ps4_pkg::download::cancel(game_id);
    }
}

/// Before the download manager starts: the keys' folder, the download step
/// and the job's events.
pub fn init() {
    let core = app::core();
    hydra_emulators::ps4_pkg::keys::configure(core.native_dir.clone(), Some(core.api.clone()));
    hydra_downloads::ps4_pkg::register(Box::new(DownloadStep(core.db.clone())));
    job::subscribe(|event| {
        let event = event.clone();
        ui_thread::invoke(move |cx| on_job_event(event, cx));
    });
    // HYDRA_DEV_PS4_PKG_JOB=<shop:objectId>|<extract|update|dlc>|<progress 0..1>
    // [|<version>|<current version>]: the job's start and progress events
    // 3 s after startup, with no job behind them, so Downloads, the sidebar
    // and the game page hold one state (test runs only)
    if let Ok(spec) = std::env::var("HYDRA_DEV_PS4_PKG_JOB")
        && hydra_core::test_mode::account_writes_blocked()
    {
        dev_job(&spec, &core.db);
    }
}

/// HYDRA_DEV_PS4_PKG_JOB: a stand-in job's events.
fn dev_job(spec: &str, db: &hydra_db::Db) {
    let parts: Vec<&str> = spec.split('|').collect();
    let Some((shop, object_id)) = parts.first().and_then(|id| id.split_once(':')) else {
        log::warn!("HYDRA_DEV_PS4_PKG_JOB: <shop:objectId>|<extract|update|dlc>|<progress>");
        return;
    };
    let mode = match parts.get(1) {
        Some(&"update") => Mode::Update,
        Some(&"dlc") => Mode::Dlc,
        _ => Mode::Extract,
    };
    let progress = parts
        .get(2)
        .and_then(|p| p.parse::<f64>().ok())
        .unwrap_or(0.0);
    let title = db
        .get::<serde_json::Value>(&hydra_db::keys::game(shop, object_id))
        .and_then(|g| g.get("title").and_then(|t| t.as_str()).map(str::to_string))
        .unwrap_or_default();
    let event = JobEvent {
        shop: shop.to_string(),
        object_id: object_id.to_string(),
        title,
        mode,
        phase: Phase::Start,
        progress: 0.0,
        version: parts.get(3).map(|v| v.to_string()),
        current_version: parts.get(4).map(|v| v.to_string()),
        reason: None,
    };
    ui_thread::spawn(
        "dev-ps4-pkg-job",
        || std::thread::sleep(std::time::Duration::from_secs(3)),
        move |_, cx| {
            on_job_event(event.clone(), cx);
            on_job_event(
                JobEvent {
                    phase: Phase::Progress,
                    progress,
                    ..event
                },
                cx,
            );
        },
    );
}

/// What became of a job, in Big Picture or the main window.
fn tell(kind: ToastType, title: SharedString, game: String, cx: &mut App) {
    prompts::tell(
        prompts::Message {
            subject: prompts::Subject::Ps4Package,
            kind,
            title,
            text: None,
            game: Some(game),
        },
        cx,
    );
}

/// A PKG job event.
fn on_job_event(event: JobEvent, cx: &mut App) {
    let running = matches!(event.phase, Phase::Start | Phase::Progress);
    // the job ended: whatever was checked about this game may change
    if !running {
        FOLDERS.with(|f| f.borrow_mut().remove(&event.game_id()));
    }
    let shown = running.then(|| event.clone());
    if let Some(state) = super::downloads::state(cx) {
        state.update(cx, |d, cx| {
            d.ps4_pkg_job = shown;
            if !running {
                d.revision += 1;
            }
            cx.notify();
        });
    }
    match event.phase {
        Phase::Done => {
            shell::reload_library(cx);
            match event.mode {
                Mode::Update => tell(
                    ToastType::Success,
                    tr_with(
                        "game_details.ps4_update_done",
                        &[("version", event.version.clone().unwrap_or_default().into())],
                    ),
                    event.game_id(),
                    cx,
                ),
                Mode::Dlc => tell(
                    ToastType::Success,
                    tr("game_details.ps4_dlc_done"),
                    event.game_id(),
                    cx,
                ),
                Mode::Extract => {}
            }
        }
        Phase::Error => {
            shell::reload_library(cx);
            tell(
                ToastType::Error,
                tr(event.reason.unwrap_or(Failure::Failed).message_key()),
                event.game_id(),
                cx,
            );
        }
        Phase::Cancelled => shell::reload_library(cx),
        Phase::Start | Phase::Progress => {}
    }
    cx.refresh_windows();
}

/// The PKG job running now (start / progress), as the views see it.
pub fn job(cx: &App) -> Option<JobEvent> {
    super::downloads::state(cx).and_then(|s| s.read(cx).ps4_pkg_job.clone())
}

/// The job writes this game's files.
pub fn is_job_running_for(shop: &str, object_id: &str, cx: &App) -> bool {
    job(cx).is_some_and(|j| j.shop == shop && j.object_id == object_id)
}

pub fn cancel_job() {
    job::cancel();
}

/// Play on a PKG disc asks to extract it first.
pub fn request_extraction(shop: &str, object_id: &str, cx: &mut App) {
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    modal::confirm(
        Confirm::new(
            tr("game_details.ps4_pkg_extract_title"),
            tr("game_details.ps4_pkg_extract_description"),
            tr("game_details.ps4_pkg_extract_confirm"),
            tr("game_details.cancel"),
            false,
            move |_, _| extract(shop, object_id, None),
        ),
        cx,
    );
}

/// Extracts a classics game's package.
pub fn extract_game(object_id: &str) {
    extract("launchbox".into(), object_id.into(), None);
}

fn extract(shop: String, object_id: String, pkg: Option<PathBuf>) {
    run_job(Mode::Extract, shop, object_id, pkg, |_| {});
}

fn is_refused_before_job(reason: Failure) -> bool {
    matches!(
        reason,
        Failure::Busy
            | Failure::Unsupported
            | Failure::GameRunning
            | Failure::NotUpdate
            | Failure::NotDlc
            | Failure::DlcInstalled
            | Failure::OtherGame
            | Failure::NoGameFolder
            | Failure::NotNewer
    )
}

fn run_job(
    mode: Mode,
    shop: String,
    object_id: String,
    pkg: Option<PathBuf>,
    on_finish: impl FnOnce(&mut App) + Send + 'static,
) {
    let db = app::db();
    let game_id = hydra_db::keys::game(&shop, &object_id);
    ui_thread::spawn(
        "ps4-pkg-job",
        move || {
            let source = pkg.clone().filter(|pkg| !is_needed_by_download(&db, pkg));
            let result = match (mode, pkg.as_deref()) {
                (Mode::Update, Some(pkg)) => actions::apply_update(&db, &shop, &object_id, pkg),
                (Mode::Dlc, Some(pkg)) => actions::apply_dlc(&db, &shop, &object_id, pkg),
                (_, pkg) => {
                    let notify_id = hydra_db::keys::game(&shop, &object_id);
                    actions::extract_game_pkg(&db, &shop, &object_id, pkg, || {
                        ui_thread::invoke(move |cx| {
                            super::announce::extraction_complete(&notify_id);
                            prompts::tell_extraction_complete(&notify_id, cx);
                        })
                    })
                }
            };
            (result, source)
        },
        move |(result, source), cx| {
            match result {
                Err(reason) if is_refused_before_job(reason) => {
                    tell(ToastType::Error, tr(reason.message_key()), game_id, cx)
                }
                Ok(_) => {
                    if let Some(source) = source.filter(|p| p.exists()) {
                        super::downloads::archive_deletion_prompt(
                            &game_id,
                            vec![source.to_string_lossy().into_owned()],
                            cx,
                        );
                    }
                }
                Err(_) => {}
            }
            on_finish(cx);
        },
    );
}

fn is_needed_by_download(db: &hydra_db::Db, file: &std::path::Path) -> bool {
    hydra_downloads::layout::all(db).iter().any(|download| {
        let seeds = download
            .get("shouldSeed")
            .and_then(serde_json::Value::as_bool)
            == Some(true);
        let settled = matches!(
            hydra_downloads::layout::status(download),
            "complete" | "removed" | ""
        );
        (seeds || !settled)
            && download
                .get("downloadPath")
                .and_then(serde_json::Value::as_str)
                .zip(
                    download
                        .get("folderName")
                        .and_then(serde_json::Value::as_str),
                )
                .is_some_and(|(base, folder)| {
                    let root = std::path::Path::new(base).join(folder);
                    file == root || file.starts_with(&root)
                })
    })
}

fn busy_key(shop: &str, object_id: &str, accept: Accept) -> String {
    format!(
        "{shop}:{object_id}:{}",
        match accept {
            Accept::Update => "update",
            Accept::Dlc => "dlc",
            Accept::Any => "any",
        }
    )
}

fn ask_before(
    mode: Mode,
    version: Option<String>,
    keep_pkg: bool,
    on_confirm: impl FnOnce(&mut App) + 'static,
    on_decline: impl FnOnce(&mut App) + 'static,
    cx: &mut App,
) {
    let (title, description, confirm, cancel) = match mode {
        Mode::Update => (
            match version {
                Some(version) => tr_with(
                    "game_details.ps4_pkg_apply_update_title",
                    &[("version", version.into())],
                ),
                None => tr("game_details.apply_ps4_update"),
            },
            tr("game_details.ps4_pkg_apply_update_description"),
            tr("game_details.ps4_pkg_apply_confirm"),
            tr("game_details.cancel"),
        ),
        Mode::Dlc => (
            tr("game_details.apply_ps4_dlc"),
            tr("game_details.ps4_pkg_apply_dlc_description"),
            tr("game_details.ps4_pkg_apply_confirm"),
            tr("game_details.cancel"),
        ),
        Mode::Extract => (
            tr("game_details.ps4_pkg_extract_title"),
            tr(if keep_pkg {
                "game_details.ps4_pkg_add_extract_description"
            } else {
                "game_details.ps4_pkg_extract_description"
            }),
            tr("game_details.ps4_pkg_extract_confirm"),
            tr(if keep_pkg {
                "game_details.ps4_pkg_extract_later"
            } else {
                "game_details.cancel"
            }),
        ),
    };
    let mut dialog = Confirm::new(title, description, confirm, cancel, false, move |_, cx| {
        on_confirm(cx)
    });
    dialog.on_cancel = Some(Box::new(move |_, cx| on_decline(cx)));
    super::downloads::enqueue_prompt(Box::new(move |cx| modal::confirm(dialog, cx)), cx);
}

pub type KeepPkg = Box<dyn FnOnce(PathBuf, &mut App) + Send>;

/// A picked PKG is being checked or applied.
pub fn is_picking(shop: &str, object_id: &str, accept: Accept) -> bool {
    BUSY.with(|b| b.borrow().contains(&busy_key(shop, object_id, accept)))
}

fn set_picking(key: &str, busy: bool, cx: &mut App) {
    BUSY.with(|b| {
        let mut set = b.borrow_mut();
        if busy {
            set.insert(key.to_string());
        } else {
            set.remove(key);
        }
    });
    notify_views(cx);
}

/// The views showing PKG actions draw again: the game page and the
/// downloads page follow the downloads state (cached views ignore a window
/// refresh), the open context menu rebuilds its items.
fn notify_views(cx: &mut App) {
    super::downloads::touch(cx);
    super::game_menu::refresh_open(cx);
}

/// The dialog (PKG files), the check, then the job. With `Accept::Any` it
/// asks first, and a game PKG the user keeps goes to `on_keep_pkg`.
/// `on_finish` runs once it all settled (or the dialog was cancelled).
pub fn pick(
    shop: &str,
    object_id: &str,
    accept: Accept,
    on_finish: impl FnOnce(&mut App) + Send + 'static,
    on_keep_pkg: Option<KeepPkg>,
    _cx: &mut App,
) {
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    let key = busy_key(&shop, &object_id, accept);
    ui_thread::spawn(
        "ps4-pkg-pick",
        || {
            // HYDRA_DEV_PICK_FILE answers the dialog in scripted runs
            if let Some(path) = std::env::var_os("HYDRA_DEV_PICK_FILE") {
                return Some(PathBuf::from(path));
            }
            super::file_dialog::FileDialog::new()
                .add_filter("PKG", &["pkg"])
                .pick_file()
        },
        move |picked, cx| {
            let Some(pkg) = picked else {
                on_finish(cx);
                return;
            };
            set_picking(&key, true, cx);
            let db = app::db();
            ui_thread::spawn(
                "ps4-pkg-check",
                move || {
                    actions::check(&db, &shop, &object_id, &pkg, accept)
                        .map(|checked| (checked, shop, object_id, pkg))
                },
                move |checked, cx| {
                    let (checked, shop, object_id, pkg) = match checked {
                        Err(reason) => {
                            toast::error(tr(reason.message_key()), cx);
                            set_picking(&key, false, cx);
                            on_finish(cx);
                            return;
                        }
                        Ok(checked) => checked,
                    };
                    let mode = checked.mode;
                    let finish_key = key.clone();
                    let finish = move |cx: &mut App| {
                        set_picking(&finish_key, false, cx);
                        on_finish(cx);
                    };
                    if accept != Accept::Any {
                        run_job(mode, shop, object_id, Some(pkg), finish);
                        return;
                    }
                    let finish = std::rc::Rc::new(std::cell::RefCell::new(Some(finish)));
                    let finish_declined = finish.clone();
                    let kept = pkg.clone();
                    let keep_pkg = on_keep_pkg.filter(|_| mode == Mode::Extract);
                    let keeps = keep_pkg.is_some();
                    ask_before(
                        mode,
                        checked.version,
                        keeps,
                        move |_| {
                            if let Some(finish) = finish.borrow_mut().take() {
                                run_job(mode, shop, object_id, Some(pkg), finish);
                            }
                        },
                        move |cx| {
                            if let Some(keep_pkg) = keep_pkg {
                                keep_pkg(kept, cx);
                            }
                            if let Some(finish) = finish_declined.borrow_mut().take() {
                                finish(cx);
                            }
                        },
                        cx,
                    );
                },
            );
        },
    );
}

/// Whether a PS4 classics game has an extracted game folder, as the open
/// game menu or the mounted General tab last asked it: None until the
/// worker answered; asked again when the discs change (`disc_key`), a job
/// ends, the menu opens or the General tab mounts (`ask_game_folder`).
pub fn has_game_folder(shop: &str, object_id: &str, disc_key: &str) -> Option<bool> {
    found_folder(shop, object_id, disc_key).map(|found| found.any)
}

pub fn has_emulator_game_folder(shop: &str, object_id: &str, disc_key: &str) -> Option<bool> {
    found_folder(shop, object_id, disc_key).map(|found| found.emulator)
}

fn found_folder(shop: &str, object_id: &str, disc_key: &str) -> Option<Found> {
    if shop != "launchbox" {
        return Some(Found {
            any: false,
            emulator: false,
        });
    }
    let id = hydra_db::keys::game(shop, object_id);
    let cached = FOLDERS.with(|f| f.borrow().get(&id).cloned());
    if let Some(folder) = cached
        && folder.disc_key == disc_key
    {
        return folder.answer;
    }
    check_game_folder(id, shop, object_id, disc_key, None);
    None
}

/// The game folder asked again, off the UI thread: when the game menu opens
/// (its last answer stays until the new one) and when the General tab
/// mounts (`keep` false: its answer starts false).
pub fn ask_game_folder(shop: &str, object_id: &str, disc_key: &str, keep: bool) {
    if shop != "launchbox" {
        return;
    }
    let id = hydra_db::keys::game(shop, object_id);
    let kept = keep
        .then(|| FOLDERS.with(|f| f.borrow().get(&id).and_then(|folder| folder.answer)))
        .flatten();
    check_game_folder(id, shop, object_id, disc_key, kept);
}

/// The worker's check; an answer to an older ask is dropped.
fn check_game_folder(
    id: String,
    shop: &str,
    object_id: &str,
    disc_key: &str,
    answer: Option<Found>,
) {
    let ask = NEXT_ASK.with(|n| {
        let ask = n.get() + 1;
        n.set(ask);
        ask
    });
    FOLDERS.with(|f| {
        f.borrow_mut().insert(
            id.clone(),
            Folder {
                disc_key: disc_key.to_string(),
                ask,
                answer,
            },
        )
    });
    let (db, shop, object_id) = (app::db(), shop.to_string(), object_id.to_string());
    ui_thread::spawn(
        "ps4-game-folder",
        move || Found {
            any: actions::has_game_folder(&db, &shop, &object_id),
            emulator: actions::has_emulator_game_folder(&db, &shop, &object_id),
        },
        move |found, cx| {
            let current = FOLDERS.with(|f| {
                let mut folders = f.borrow_mut();
                match folders.get_mut(&id) {
                    Some(folder) if folder.ask == ask => {
                        folder.answer = Some(found);
                        true
                    }
                    _ => false,
                }
            });
            if current {
                notify_views(cx);
            }
        },
    );
}

/// The discs' paths, the key the folder check is cached under.
pub fn disc_key(game: &serde_json::Map<String, serde_json::Value>) -> String {
    game.get("discs")
        .and_then(serde_json::Value::as_array)
        .map(|discs| {
            discs
                .iter()
                .filter_map(|d| d.get("path").and_then(serde_json::Value::as_str))
                .collect::<Vec<_>>()
                .join("|")
        })
        .unwrap_or_default()
}
