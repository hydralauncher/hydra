//! The achievement metadata export: writes Goldberg's
//! `steam_settings/achievements.json` and downloads its icons for a Steam
//! game that is about to launch or just got its executable
//! (`hydra_core::achievement_metadata`), reporting to the game launcher
//! window (generating_achievements, downloading_achievement_icons with
//! `done/total`, complete). [`abort`] stops it when the game closes or
//! another export of the game starts.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant};

use hydra_core::achievement_metadata as metadata;
use hydra_core::api::HydraApi;
use hydra_db::{Db, keys};
use hydra_launch::watcher::Lifecycle;
use serde_json::{Map, Value};

use crate::app;

/// The file has to be written by then (the icon downloads that follow have
/// no overall limit).
const GENERATION_TIMEOUT: Duration = Duration::from_secs(15);

struct Run {
    id: u64,
    cancel: Arc<AtomicBool>,
}

/// The running exports' cancel flags, by game key.
static RUNS: LazyLock<Mutex<HashMap<String, Run>>> = LazyLock::new(Default::default);
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// The database and API for the export threads (`app`'s handles live on
/// the UI thread).
static HANDLES: OnceLock<(Arc<Db>, Arc<HydraApi>)> = OnceLock::new();

fn runs() -> std::sync::MutexGuard<'static, HashMap<String, Run>> {
    RUNS.lock().unwrap_or_else(|e| e.into_inner())
}

/// A game's close stops its export, and an executable bound to a game (one
/// found in a download) starts one, after the automatic cloud save sync.
pub fn init() {
    let _ = HANDLES.set((app::db(), app::api()));
    hydra_launch::watcher::add_lifecycle_hook(|event, key, _| {
        if event == Lifecycle::Closed {
            abort(key);
        }
    });
    super::game_shortcuts::init();
    hydra_core::executables::set_on_bound(|key, game| {
        if let Some((shop, object_id)) = key.split_once(':') {
            super::cloud_saves::sync_environment_changed(shop, object_id);
        }
        run(key, game);
        // The desktop shortcut, off the UI thread (the icon may come from
        // the network)
        let (key, game) = (key.to_string(), game.clone());
        std::thread::spawn(move || super::game_shortcuts::on_executable_bound(&key, &game));
    });
}

/// Stops the game's running export, if any.
pub fn abort(key: &str) {
    let Some(run) = runs().remove(key) else {
        return;
    };
    run.cancel.store(true, Ordering::SeqCst);
    log::info!(target: "achievements",
        "Stopped the achievement metadata export of {key}, the game was closed"
    );
}

/// The export of the game's current record, right before the launch
/// (blocking callers only read the record).
pub fn run_for_launch(db: &Db, key: &str) {
    if let Some(Value::Object(game)) = db.get_in::<Value>(keys::GAMES, key) {
        run(key, &game);
    }
}

/// `HYDRA_DEV_ACHIEVEMENT_EXPORT=<executable>` (with
/// `HYDRA_DEV_GAME_LAUNCHER`): the export of the game's record with that
/// executable, so it only writes into a fixture folder.
pub fn dev_run(key: &str) {
    let Some(executable) = std::env::var("HYDRA_DEV_ACHIEVEMENT_EXPORT")
        .ok()
        .filter(|e| !e.is_empty())
    else {
        return;
    };
    let mut game = match app::db().get_in::<Value>(keys::GAMES, key) {
        Some(Value::Object(game)) => game,
        _ => Map::new(),
    };
    game.insert("executablePath".into(), Value::String(executable));
    game.remove("winePrefixPath");
    log::info!("[dev] achievement export of {key}");
    run(key, &game);
}

/// Starts the export in the background, stopping the game's earlier one.
pub fn run(key: &str, game: &Map<String, Value>) {
    abort(key);
    let cancel = Arc::new(AtomicBool::new(false));
    let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
    runs().insert(
        key.to_string(),
        Run {
            id,
            cancel: cancel.clone(),
        },
    );
    let (key, game) = (key.to_string(), game.clone());
    let spawned = std::thread::Builder::new()
        .name("achievement-export".into())
        .spawn({
            let key = key.clone();
            move || export(&key, id, &game, &cancel)
        });
    if spawned.is_err() {
        finish(&key, id);
    }
}

/// Reports "complete" unless a newer export or the close took over.
fn finish(key: &str, id: u64) {
    let mut runs = runs();
    if runs.get(key).is_some_and(|r| r.id == id) {
        runs.remove(key);
        drop(runs);
        crate::game_launcher::status(key, "complete", None);
    }
}

fn status(key: &str, value: &str, detail: Option<String>) {
    crate::game_launcher::status(key, value, detail);
}

fn export(key: &str, id: u64, game: &Map<String, Value>, cancel: &AtomicBool) {
    let Some((shop, object_id)) = key.split_once(':') else {
        return finish(key, id);
    };
    status(key, "generating_achievements", None);
    let deadline = Instant::now() + GENERATION_TIMEOUT;
    let timed_out = AtomicBool::new(false);
    let aborted = || {
        if cancel.load(Ordering::SeqCst) || timed_out.load(Ordering::SeqCst) {
            return true;
        }
        let late = Instant::now() >= deadline;
        if late {
            timed_out.store(true, Ordering::SeqCst);
        }
        late
    };
    let generated = match executable_path(game, object_id) {
        Some(executable) => metadata::generate(
            shop,
            object_id,
            &executable,
            || fetch_achievements(shop, object_id, deadline),
            &aborted,
        ),
        None => Ok(None),
    };
    let stopped = cancel.load(Ordering::SeqCst) || timed_out.load(Ordering::SeqCst);
    let export = match generated {
        Ok(Some(export)) if !stopped && !export.targets.is_empty() => export,
        Err(error) if !stopped => {
            log::error!(target: "achievements",
                "Failed to export emulator achievement metadata: {error}"
            );
            return finish(key, id);
        }
        _ => return finish(key, id),
    };
    let total: usize = export.targets.iter().map(|t| t.icons.len()).sum();
    status(
        key,
        "downloading_achievement_icons",
        Some(format!("0/{total}")),
    );
    metadata::download_icons(
        &export,
        &fetch_icon,
        &|| cancel.load(Ordering::SeqCst),
        &|done, total| {
            status(
                key,
                "downloading_achievement_icons",
                Some(format!("{done}/{total}")),
            )
        },
    );
    finish(key, id);
}

/// The executable inside the game's Wine prefix when the file is there,
/// else the record's path.
pub(crate) fn executable_path(game: &Map<String, Value>, object_id: &str) -> Option<PathBuf> {
    let executable = game
        .get("executablePath")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())?;
    let prefs: Option<Map<String, Value>> = HANDLES
        .get()
        .and_then(|(db, _)| db.get(keys::USER_PREFERENCES));
    let prefix = hydra_launch::wine::Roots::current().and_then(|roots| {
        hydra_launch::wine::effective_prefix(
            &roots,
            prefs.as_ref(),
            game.get("winePrefixPath").and_then(Value::as_str),
            Some(object_id),
        )
    });
    if let Some(prefix) = prefix {
        let prefixed = prefix.join(executable.trim_start_matches(['/', '\\']));
        if prefixed.exists() {
            return Some(prefixed);
        }
    }
    Some(PathBuf::from(executable))
}

/// `GET /games/:shop/:objectId/achievements` with `language=en`, cut off
/// at the generation deadline.
fn fetch_achievements(
    shop: &str,
    object_id: &str,
    deadline: Instant,
) -> Result<Vec<Value>, String> {
    let options = hydra_core::api::Options {
        timeout: Some(deadline.saturating_duration_since(Instant::now())),
        ..Default::default()
    };
    let (_, api) = HANDLES.get().ok_or("not started")?;
    api.get(
        &format!("/games/{shop}/{object_id}/achievements"),
        &[("language", metadata::METADATA_LANGUAGE.to_string())],
        options,
    )
    .map(|body| body.as_array().cloned().unwrap_or_default())
    .map_err(|e| e.to_string())
}

/// The picture's bytes (15 s per request).
fn fetch_icon(url: &str) -> Result<Vec<u8>, String> {
    hydra_store::http_client()
        .get(url)
        .timeout(metadata::ICON_REQUEST_TIMEOUT)
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.bytes())
        .map(|b| b.to_vec())
        .map_err(|e| e.to_string())
}
