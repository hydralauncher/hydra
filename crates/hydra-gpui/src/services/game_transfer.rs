//! Moving a game's files to another folder, with its progress and cancel:
//! one move per game on a worker thread (hydra-downloads'
//! `transfer::Mover`), then the record's executable and size and the
//! download's folder.
//!
//! `HYDRA_DEV_TRANSFER_EXE=<an .exe in a fixture folder>` adds a custom
//! game "Transfer test" (`custom:dev-transfer`) with that executable, and
//! `HYDRA_DEV_TRANSFER_SLOW=<ms>` pauses each copied 1MB block, so the
//! Locations section and its progress can be looked at. Fixtures only.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gpui::App;
use hydra_core::library_actions;
use hydra_db::keys;
use hydra_downloads::transfer::{self, Failure, Mover, Progress};
use serde_json::{Map, Value, json};

use crate::{app, shell, ui_thread};

/// A game's transfer state (the game page and the options modal's
/// progress).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct State {
    pub progress: f64,
    pub speed: f64,
    pub eta: u64,
}

impl State {
    /// `progress >= 0 && progress < 1`
    pub fn transferring(&self) -> bool {
        (0.0..1.0).contains(&self.progress)
    }
}

type Done = Box<dyn FnOnce(Result<String, Failure>, &mut App)>;

struct Entry {
    /// `None` until the first progress event
    state: Option<State>,
    cancel: Arc<AtomicBool>,
    done: Option<Done>,
}

thread_local! {
    static ACTIVE: RefCell<HashMap<String, Entry>> = RefCell::new(HashMap::new());
}

fn id(shop: &str, object_id: &str) -> String {
    format!("{shop}:{object_id}")
}

/// The game's transfer state while one is moving it.
pub fn state(shop: &str, object_id: &str) -> Option<State> {
    ACTIVE.with(|a| a.borrow().get(&id(shop, object_id)).and_then(|e| e.state))
}

/// The games being moved, as `shop:objectId`.
pub fn running() -> Vec<String> {
    ACTIVE.with(|a| a.borrow().keys().cloned().collect())
}

pub fn cancel(shop: &str, object_id: &str) {
    ACTIVE.with(|a| {
        if let Some(entry) = a.borrow().get(&id(shop, object_id)) {
            entry.cancel.store(true, Ordering::Relaxed);
        }
    });
}

fn set_state(key: &str, state: Option<State>, cx: &mut App) {
    ACTIVE.with(|a| {
        if let Some(entry) = a.borrow_mut().get_mut(key) {
            entry.state = state;
        }
    });
    cx.refresh_windows();
}

/// Move the game's folder under `dest_parent`: the new executable path, or
/// the failure the toast names.
pub fn start(
    shop: &str,
    object_id: &str,
    dest_parent: String,
    cx: &mut App,
    done: impl FnOnce(Result<String, Failure>, &mut App) + 'static,
) {
    let key = id(shop, object_id);
    let cancel = Arc::new(AtomicBool::new(false));
    ACTIVE.with(|a| {
        a.borrow_mut().insert(
            key.clone(),
            Entry {
                state: None,
                cancel: cancel.clone(),
                done: Some(Box::new(done)),
            },
        )
    });
    let _ = cx;
    // the core lives on the UI thread
    let db = app::db();
    let game_key = keys::game(shop, object_id);
    let worker_key = key.clone();
    // a thread of its own: a move takes minutes
    ui_thread::spawn(
        "game-transfer",
        move || run(&db, &worker_key, &game_key, Path::new(&dest_parent), cancel),
        move |result, cx| {
            let done = ACTIVE.with(|a| a.borrow_mut().remove(&key).and_then(|e| e.done));
            if result.is_ok() {
                shell::reload_library(cx);
            }
            cx.refresh_windows();
            if let Some(done) = done {
                done(result, cx);
            }
        },
    );
}

fn report(key: &str, progress: Progress) {
    let key = key.to_string();
    ui_thread::invoke(move |cx| {
        set_state(
            &key,
            Some(State {
                progress: progress.progress,
                speed: progress.speed,
                eta: progress.eta,
            }),
            cx,
        )
    });
}

fn run(
    db: &hydra_db::Db,
    key: &str,
    game_key: &str,
    dest_parent: &Path,
    cancel: Arc<AtomicBool>,
) -> Result<String, Failure> {
    let game: Map<String, Value> = db
        .get_in(keys::GAMES, game_key)
        .ok_or(Failure::GameNotFound)?;
    let executable = game
        .get("executablePath")
        .and_then(Value::as_str)
        .filter(|p| !p.is_empty())
        .ok_or(Failure::GameNotFound)?
        .to_string();
    let game_root = hydra_cloud_save::game_root::find_game_root_from_exe(&executable)
        .map(PathBuf::from)
        .ok_or(Failure::RootNotFound)?;
    let folder = game_root.file_name().unwrap_or_default().to_os_string();
    let target_root = dest_parent.join(&folder);
    transfer::validate_destination(&game_root, &target_root)?;
    report(
        key,
        Progress {
            progress: 0.0,
            speed: 0.0,
            eta: 0,
            transferred: 0,
            total: 0,
        },
    );
    let size = hydra_downloads::extraction::directory_size(&game_root);
    transfer::check_space(dest_parent, size)?;
    std::fs::create_dir_all(dest_parent).map_err(|e| {
        log::error!("Game transfer failed to create the destination: {e}");
        Failure::Other(e.to_string())
    })?;
    let reporter_key = key.to_string();
    let reporter = move |p: Progress| report(&reporter_key, p);
    let throttle = std::env::var("HYDRA_DEV_TRANSFER_SLOW")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .map(Duration::from_millis);
    let moved = Mover::new(size, cancel, &reporter)
        .throttle(throttle)
        .move_game(&game_root, &target_root);
    if let Err(message) = moved {
        // a failed or cancelled move leaves nothing at the destination
        let _ = std::fs::remove_dir_all(&target_root);
        return Err(if message == "cancelled" {
            Failure::Cancelled
        } else {
            log::error!("Game transfer failed: {message}");
            Failure::Other(message)
        });
    }
    let relative = Path::new(&executable)
        .strip_prefix(&game_root)
        .map(Path::to_path_buf)
        .unwrap_or_else(|_| PathBuf::from(Path::new(&executable).file_name().unwrap_or_default()));
    let new_exe = target_root.join(relative).to_string_lossy().into_owned();
    // the record follows the move
    library_actions::update_game_record(db, game_key, |game| {
        if library_actions::is_manual_executable(game, &executable) {
            game.insert(
                library_actions::MANUAL_EXECUTABLE_PATH.into(),
                json!(new_exe),
            );
        }
        if game.get("executablePath").and_then(Value::as_str) != Some(new_exe.as_str()) {
            game.insert("executablePath".into(), json!(new_exe));
            game.insert(
                "executablePathUpdatedAt".into(),
                json!(library_actions::now_iso()),
            );
        }
        if game.get("installedSizeInBytes").is_none_or(Value::is_null) {
            game.insert("installedSizeInBytes".into(), json!(size));
        }
    })
    .map_err(|_| Failure::DatabaseUpdate)?;
    let download: Option<Map<String, Value>> = db.get_in(keys::DOWNLOADS, game_key);
    if let Some(mut download) = download {
        download.insert("downloadPath".into(), json!(dest_parent.to_string_lossy()));
        download.insert("folderName".into(), json!(folder.to_string_lossy()));
        let _ = db.put_in(keys::DOWNLOADS, game_key, &download);
    }
    Ok(new_exe)
}

/// HYDRA_DEV_TRANSFER_EXE (see the module docs).
pub fn dev_seed() {
    let Some(exe) = std::env::var_os("HYDRA_DEV_TRANSFER_EXE") else {
        return;
    };
    let exe = exe.to_string_lossy().into_owned();
    let db = app::db();
    let key = keys::game("custom", "dev-transfer");
    let size = hydra_cloud_save::game_root::find_game_root_from_exe(&exe)
        .map(|root| hydra_downloads::extraction::directory_size(Path::new(&root)));
    let game = json!({
        "title": "Transfer test",
        "shop": "custom",
        "objectId": "dev-transfer",
        "remoteId": null,
        "isDeleted": false,
        "playTimeInMilliseconds": 0,
        "lastTimePlayed": null,
        "executablePath": exe,
        "installedSizeInBytes": size,
        "iconUrl": null,
        "libraryHeroImageUrl": null,
        "logoImageUrl": null,
        "createdAt": library_actions::now_iso(),
        "updatedAt": library_actions::now_iso(),
    });
    let _ = db.put_in(keys::GAMES, &key, &game);
}
