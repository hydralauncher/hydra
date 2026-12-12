//! The Steam install watcher and the executable refresh around it: Steam's
//! `steamapps` folders (and `config`) are watched for app manifests and
//! `libraryfolders.vdf`; a changed manifest refreshes that imported game's
//! executable 3s and again 30s later, a changed library list watches the
//! new folders, and the library reloads when a game got or lost its
//! executable.
//!
//! The watched folders' file lists (names, sizes, modification times of the
//! manifests only) are polled every 2 seconds on one background thread,
//! which sees the changes without a file-watching dependency. The refreshes
//! go through `hydra_core::steam_link`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use hydra_core::api::HydraApi;
use hydra_core::steam_link::{self, SteamPaths};
use hydra_db::Db;

const MANIFEST_CHECK_DELAY: Duration = Duration::from_millis(3000);
const MANIFEST_RECHECK_DELAY: Duration = Duration::from_millis(30000);
const POLL_INTERVAL: Duration = Duration::from_secs(2);
const TICK: Duration = Duration::from_millis(500);
const LIBRARY_FOLDERS_FILE_NAME: &str = "libraryfolders.vdf";

/// What a watched folder held at the last look: the files that matter.
type Snapshot = HashMap<String, (u64, Option<SystemTime>)>;

#[derive(Default)]
struct Watch {
    handles: Option<(Arc<Db>, Arc<HydraApi>)>,
    directories: HashMap<PathBuf, Snapshot>,
    check_timers: HashMap<String, Instant>,
    recheck_timers: HashMap<String, Instant>,
    rewatch_at: Option<Instant>,
    last_poll: Option<Instant>,
}

fn watch() -> &'static Mutex<Watch> {
    static WATCH: OnceLock<Mutex<Watch>> = OnceLock::new();
    WATCH.get_or_init(|| {
        let _ = std::thread::Builder::new()
            .name("steam-install-watch".into())
            .spawn(run);
        Mutex::new(Watch::default())
    })
}

fn with<R>(f: impl FnOnce(&mut Watch) -> R) -> R {
    let mut guard = watch().lock().unwrap_or_else(|e| e.into_inner());
    f(&mut guard)
}

/// On the UI thread: the handles the refreshes use.
fn take_handles() -> bool {
    let (db, api) = (crate::app::db(), crate::app::api());
    with(|w| {
        if w.handles.is_none() {
            w.handles = Some((db, api));
        }
    });
    true
}

/// UI thread: watch every library's `steamapps` and Steam's `config`
/// folder (new ones only; the folders are read on the watcher's thread).
pub fn watch_libraries() {
    if !take_handles() {
        return;
    }
    with(|w| w.rewatch_at = Some(Instant::now()));
}

/// UI thread: after `steam://install` or `steam://uninstall`, refresh the
/// game once Steam has had a moment.
pub fn watch_app_install(steam_app_id: &str) {
    if !take_handles() {
        return;
    }
    let app = steam_app_id.to_string();
    with(|w| {
        w.rewatch_at = Some(Instant::now());
        w.check_timers
            .insert(app, Instant::now() + MANIFEST_CHECK_DELAY);
    });
}

fn snapshot(directory: &Path) -> std::io::Result<Snapshot> {
    let entries = std::fs::read_dir(directory)?;
    Ok(entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let relevant = name == LIBRARY_FOLDERS_FILE_NAME || steam_link_app_id(&name).is_some();
            if !relevant {
                return None;
            }
            let meta = entry.metadata().ok()?;
            meta.is_file()
                .then(|| (name, (meta.len(), meta.modified().ok())))
        })
        .collect())
}

/// The app id in a manifest's file name: `appmanifest_<digits>.acf…`
fn steam_link_app_id(file_name: &str) -> Option<String> {
    let lower = file_name.to_ascii_lowercase();
    let rest = lower.strip_prefix("appmanifest_")?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    (!digits.is_empty() && rest[digits.len()..].starts_with(".acf")).then_some(digits)
}

/// The files that differ between two looks at a folder.
fn changed_files(before: &Snapshot, after: &Snapshot) -> Vec<String> {
    let mut changed: Vec<String> = after
        .iter()
        .filter(|(name, state)| before.get(*name) != Some(state))
        .map(|(name, _)| name.clone())
        .collect();
    changed.extend(
        before
            .keys()
            .filter(|name| !after.contains_key(*name))
            .cloned(),
    );
    changed
}

/// A watched file changed: the library list is read again, or the game's
/// refreshes are scheduled.
fn on_file_changed(w: &mut Watch, file_name: &str, now: Instant) {
    if file_name == LIBRARY_FOLDERS_FILE_NAME {
        w.rewatch_at = Some(now + MANIFEST_CHECK_DELAY);
        return;
    }
    let Some(app_id) = steam_link_app_id(file_name) else {
        return;
    };
    w.check_timers
        .insert(app_id.clone(), now + MANIFEST_CHECK_DELAY);
    w.recheck_timers
        .insert(app_id, now + MANIFEST_RECHECK_DELAY);
}

/// The watcher's thread: rewatch, poll, run what is due.
fn run() {
    loop {
        std::thread::sleep(TICK);
        let now = Instant::now();
        let rewatch = with(|w| {
            let due = w.rewatch_at.is_some_and(|t| t <= now);
            if due {
                w.rewatch_at = None;
            }
            due
        });
        if rewatch {
            rewatch_libraries();
        }
        poll(now);
        let (handles, due) = with(|w| {
            let mut due = Vec::new();
            for timers in [&mut w.check_timers, &mut w.recheck_timers] {
                let ready: Vec<String> = timers
                    .iter()
                    .filter(|(_, t)| **t <= now)
                    .map(|(id, _)| id.clone())
                    .collect();
                for id in ready {
                    timers.remove(&id);
                    if !due.contains(&id) {
                        due.push(id);
                    }
                }
            }
            (w.handles.clone(), due)
        });
        let Some((db, api)) = handles else { continue };
        if due.is_empty() {
            continue;
        }
        let paths = SteamPaths::detect();
        let mut changed = false;
        for app_id in &due {
            changed |= refresh_installed_state(&db, &api, &paths, app_id);
        }
        if changed {
            crate::ui_thread::invoke(crate::shell::reload_library);
        }
    }
}

/// One game's executable refresh on its own (the game page, a launch whose
/// executable is missing): the library reloads when it changed something.
pub fn refresh_executable(steam_app_id: &str) {
    if !hydra_core::steam_apps::is_valid_app_id(steam_app_id) {
        return;
    }
    let (db, api) = (crate::app::db(), crate::app::api());
    let app = steam_app_id.to_string();
    std::thread::spawn(move || {
        let refresh = steam_link::refresh_game(&db, &api, &SteamPaths::detect(), &app);
        if refresh.linked {
            after_executable_linked(&app, false);
        }
        if refresh.changed() {
            crate::ui_thread::invoke(crate::shell::reload_library);
        }
    });
}

/// Refresh an imported game's install state; true when it changed.
fn refresh_installed_state(db: &Db, api: &HydraApi, paths: &SteamPaths, app_id: &str) -> bool {
    if !steam_link::is_imported_game(db, app_id) {
        return false;
    }
    let refresh = steam_link::refresh_game(db, api, paths, app_id);
    if !refresh.changed() {
        return false;
    }
    log::info!(target: "steam-sync", "Steam install state changed for {app_id}");
    if refresh.linked {
        after_executable_linked(app_id, false);
    }
    true
}

/// After an executable was linked: in a Steam sync's achievement batch, the
/// game's first achievement sync (run here right away on the sync's
/// worker); always the "environment-changed" cloud save sync in the
/// background. Both skipped under
/// HYDRA_STEAM_SYNC_DRY_RUN (they can write to the account).
pub fn after_executable_linked(steam_app_id: &str, in_batch: bool) {
    if std::env::var_os("HYDRA_STEAM_SYNC_DRY_RUN").is_some_and(|v| !v.is_empty() && v != "0") {
        log::info!(
            target: "steam-sync",
            "dry run: no achievement or cloud save sync after linking {steam_app_id}"
        );
        return;
    }
    if in_batch {
        super::achievements::first_sync("steam", steam_app_id);
    }
    super::cloud_saves::sync_environment_changed("steam", steam_app_id);
}

/// The watched folder list, on the watcher's thread.
fn rewatch_libraries() {
    let paths = SteamPaths::detect();
    let mut directories: Vec<PathBuf> = paths
        .libraries
        .iter()
        .map(|library| library.join("steamapps"))
        .collect();
    if let Some(steam) = &paths.steam {
        directories.push(steam.join("config"));
    }
    for directory in directories {
        if with(|w| w.directories.contains_key(&directory)) {
            continue;
        }
        match snapshot(&directory) {
            Ok(files) => with(|w| {
                w.directories.insert(directory, files);
            }),
            Err(error) => log_unwatchable("Failed to watch", &directory, &error),
        }
    }
}

fn log_unwatchable(action: &str, directory: &Path, error: &std::io::Error) {
    if error.kind() == std::io::ErrorKind::NotFound {
        log::info!(
            target: "steam-sync",
            "{action} Steam library {}: it does not exist",
            directory.display()
        );
    } else {
        log::error!(
            target: "steam-sync",
            "{action} Steam library {}: {error}",
            directory.display()
        );
    }
}

/// One look at every watched folder; a folder that can't be read any more
/// stops being watched.
fn poll(now: Instant) {
    let directories: Vec<PathBuf> = with(|w| {
        if w.last_poll
            .is_some_and(|t| now.duration_since(t) < POLL_INTERVAL)
        {
            return Vec::new();
        }
        w.last_poll = Some(now);
        w.directories.keys().cloned().collect()
    });
    for directory in directories {
        let after = snapshot(&directory);
        with(|w| {
            let after = match after {
                Ok(after) => after,
                Err(error) => {
                    log_unwatchable("Stopped watching", &directory, &error);
                    w.directories.remove(&directory);
                    return;
                }
            };
            let Some(before) = w.directories.insert(directory.clone(), after.clone()) else {
                return;
            };
            for file in changed_files(&before, &after) {
                on_file_changed(w, &file, now);
            }
        });
    }
}
