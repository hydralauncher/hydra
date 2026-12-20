//! Imported Steam games and their installed executables: a game Steam
//! installed gets its launch executable from `appinfo.vdf` (else from
//! Hydra's executable catalogue), and a game Steam uninstalled loses its
//! stale path.
//!
//! Everything here blocks (disk, the catalogue request): call it on a
//! worker thread. The follow-ups (cloud save sync, achievements, the
//! library refresh) belong to the caller, which gets the linked keys.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use hydra_db::{Db, keys};
use serde_json::{Map, Value, json};

use crate::api::HydraApi;
use crate::executables::{self, Scope};
use crate::{library_actions, scan, steam_apps};

type Obj = Map<String, Value>;

fn text<'a>(game: &'a Obj, key: &str) -> Option<&'a str> {
    game.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

fn flag(game: &Obj, key: &str) -> bool {
    game.get(key).and_then(Value::as_bool) == Some(true)
}

/// A Steam game, not deleted, with an active Steam import.
fn is_imported(game: &Obj) -> bool {
    text(game, "shop") == Some("steam")
        && !flag(game, "isDeleted")
        && flag(game, "hasActiveSteamImport")
}

/// Imported and without an executable.
fn is_link_candidate(game: &Obj) -> bool {
    is_imported(game) && text(game, "executablePath").is_none()
}

fn is_steam_game(game: &Obj) -> bool {
    text(game, "shop") == Some("steam") && !flag(game, "isDeleted")
}

fn same_file(a: &Path, b: &Path) -> bool {
    let normalize = |p: &Path| {
        let text = p.to_string_lossy().replace('\\', "/");
        if cfg!(windows) {
            text.to_lowercase()
        } else {
            text
        }
    };
    normalize(a) == normalize(b)
}

/// The Steam folder and its libraries.
#[derive(Clone, Debug, Default)]
pub struct SteamPaths {
    pub steam: Option<PathBuf>,
    pub libraries: Vec<PathBuf>,
}

impl SteamPaths {
    pub fn detect() -> Self {
        let steam = steam_apps::steam_location();
        let libraries = steam
            .as_deref()
            .map(steam_apps::library_folders)
            .unwrap_or_default();
        Self { steam, libraries }
    }

    fn app_infos(&self, app_ids: HashSet<String>) -> HashMap<String, steam_apps::AppInfo> {
        let Some(steam) = &self.steam else {
            return HashMap::new();
        };
        steam_apps::read_steam_app_info(steam, &app_ids).unwrap_or_else(|error| {
            log::error!(
                target: "steam-sync",
                "Failed to read Steam app info from {} {error}",
                steam.display()
            );
            HashMap::new()
        })
    }
}

/// Inside a library's `steamapps/common`, gone, and the library itself
/// still there (not an unplugged drive).
pub fn is_stale_library_executable(executable: &str, libraries: &[PathBuf]) -> bool {
    let file = Path::new(executable);
    let Some(library) = libraries
        .iter()
        .find(|l| steam_apps::is_inside(file, &l.join("steamapps").join("common")))
    else {
        return false;
    };
    !file.exists() && library.join("steamapps").exists()
}

/// Steam's launch entry, else the catalogue's.
fn find_executable(
    object_id: &str,
    install_directory: &Path,
    app_infos: &HashMap<String, steam_apps::AppInfo>,
) -> Option<(PathBuf, &'static str)> {
    if let Some(found) = app_infos
        .get(object_id)
        .and_then(|info| steam_apps::resolve_executable(info, install_directory))
    {
        return Some((found, "appinfo"));
    }
    let known = executables::for_game("steam", object_id)?;
    executables::find_in_folder(install_directory, &known, Scope::Installation, None)
        .map(|found| (found, "catalogue"))
}

/// Sets the path unless the game changed meanwhile.
fn link_executable(db: &Db, key: &str, previous: Option<&str>, executable: &str) -> bool {
    let mut linked = false;
    let _ = library_actions::update_game_record(db, key, |game| {
        if flag(game, "isDeleted") || text(game, "executablePath") != previous {
            return;
        }
        linked = true;
        game.insert("executablePath".into(), json!(executable));
        game.insert(
            "executablePathUpdatedAt".into(),
            json!(library_actions::now_iso()),
        );
    });
    linked
}

fn link_candidate(
    db: &Db,
    object_id: &str,
    install_directory: &Path,
    app_infos: &HashMap<String, steam_apps::AppInfo>,
) -> bool {
    let Some((executable, source)) = find_executable(object_id, install_directory, app_infos)
    else {
        return false;
    };
    let executable = executable.to_string_lossy().into_owned();
    if !link_executable(db, &keys::game("steam", object_id), None, &executable) {
        return false;
    }
    log::info!(
        target: "steam-sync",
        "Linked {source} executable for imported Steam game {object_id}: {executable}"
    );
    true
}

fn game(db: &Db, steam_app_id: &str) -> Option<Obj> {
    db.get_in(keys::GAMES, &keys::game("steam", steam_app_id))
}

/// Links one imported game, when Steam has it fully installed.
pub fn link_game(db: &Db, api: &HydraApi, paths: &SteamPaths, steam_app_id: &str) -> bool {
    if !game(db, steam_app_id).is_some_and(|g| is_link_candidate(&g)) {
        return false;
    }
    let Some(install) = steam_apps::find_installed_app(steam_app_id, &paths.libraries)
        .map(|app| app.install_directory)
    else {
        return false;
    };
    let infos = paths.app_infos(HashSet::from([steam_app_id.to_string()]));
    executables::ensure_games(api, [steam_app_id], false);
    link_candidate(db, steam_app_id, &install, &infos)
}

/// Drops the path of an imported game Steam uninstalled.
fn clear_stale(db: &Db, paths: &SteamPaths, steam_app_id: &str) -> bool {
    let Some(current) = game(db, steam_app_id) else {
        return false;
    };
    let Some(executable) = text(&current, "executablePath").map(str::to_string) else {
        return false;
    };
    if !is_imported(&current) || !is_stale_library_executable(&executable, &paths.libraries) {
        return false;
    }
    let mut cleared = false;
    let _ = library_actions::update_game_record(db, &keys::game("steam", steam_app_id), |game| {
        if text(game, "executablePath") != Some(executable.as_str()) {
            return;
        }
        cleared = true;
        game.insert("executablePath".into(), Value::Null);
        game.insert("executablePathUpdatedAt".into(), Value::Null);
        game.insert("installedSizeInBytes".into(), Value::Null);
    });
    if cleared {
        log::info!(
            target: "steam-sync",
            "Cleared missing Steam executable for {steam_app_id}: {executable}"
        );
    }
    cleared
}

/// What [`refresh_game`] did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Refresh {
    pub cleared: bool,
    pub linked: bool,
}

impl Refresh {
    pub fn changed(self) -> bool {
        self.cleared || self.linked
    }
}

/// Drops a path Steam uninstalled, then links the installed one.
pub fn refresh_game(db: &Db, api: &HydraApi, paths: &SteamPaths, steam_app_id: &str) -> Refresh {
    let cleared = clear_stale(db, paths, steam_app_id);
    let linked = link_game(db, api, paths, steam_app_id);
    Refresh { cleared, linked }
}

fn clear_missing(db: &Db, paths: &SteamPaths, games: &[(String, Obj)]) -> Vec<String> {
    let mut cleared = Vec::new();
    for (key, game) in games {
        let Some(executable) = text(game, "executablePath").map(str::to_string) else {
            continue;
        };
        if !scan::executable_gone(&executable, &paths.libraries) {
            continue;
        }
        let mut did_clear = false;
        let _ = library_actions::update_game_record(db, key, |current| {
            if text(current, "executablePath") != Some(executable.as_str()) {
                return;
            }
            did_clear = true;
            current.insert("executablePath".into(), Value::Null);
            current.insert("executablePathUpdatedAt".into(), Value::Null);
            current.insert("installedSizeInBytes".into(), Value::Null);
        });
        if did_clear {
            log::info!(
                "[ClearMissingExecutables] Cleared missing executable for {key}: {executable}"
            );
            cleared.push(key.clone());
        }
    }
    cleared
}

fn is_guessed_executable(object_id: &str, executable: &Path) -> bool {
    let Some(name) = executable
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
    else {
        return false;
    };
    executables::for_game("steam", object_id)
        .is_some_and(|known| known.iter().any(|k| k.exe == name))
}

fn steam_executable_for(
    object_id: &str,
    current: &Path,
    install_directory: &Path,
    app_infos: &HashMap<String, steam_apps::AppInfo>,
) -> Option<PathBuf> {
    if !steam_apps::is_inside(current, install_directory) {
        return None;
    }
    let info = app_infos.get(object_id)?;
    let launch = steam_apps::launch_executables(info, install_directory);
    let best = launch.first()?;
    if launch.iter().any(|path| same_file(path, current)) {
        return None;
    }
    Some(best.clone())
}

fn correct_executable(db: &Db, object_id: &str, current: &str, steam_executable: &Path) -> bool {
    if !is_guessed_executable(object_id, Path::new(current)) {
        return false;
    }
    let executable = steam_executable.to_string_lossy().into_owned();
    if !link_executable(
        db,
        &keys::game("steam", object_id),
        Some(current),
        &executable,
    ) {
        return false;
    }
    log::info!(
        target: "steam-sync",
        "Replaced executable of Steam game {object_id} with Steam's launch executable: {current} -> {executable}"
    );
    true
}

enum Pending {
    Link(PathBuf),
    Correct { current: String, steam: PathBuf },
}

#[derive(Debug, Default)]
pub struct LinkOutcome {
    pub linked: Vec<String>,
    pub cleared: usize,
}

impl LinkOutcome {
    pub fn changed(&self) -> bool {
        self.cleared > 0 || !self.linked.is_empty()
    }
}

pub fn link_installed(
    db: &Db,
    api: &HydraApi,
    paths: &SteamPaths,
    progress: &(dyn Fn(usize, usize) + Sync),
    cancelled: &(dyn Fn() -> bool + Sync),
) -> LinkOutcome {
    let games: Vec<(String, Obj)> = db
        .entries::<Obj>(keys::GAMES)
        .unwrap_or_default()
        .into_iter()
        .filter(|(_, g)| is_steam_game(g))
        .collect();
    let mut outcome = LinkOutcome {
        linked: Vec::new(),
        cleared: clear_missing(db, paths, &games).len(),
    };
    let current: Vec<(String, Option<String>)> = games
        .iter()
        .filter_map(|(key, _)| db.get_in::<Obj>(keys::GAMES, key))
        .filter(is_steam_game)
        .filter_map(|g| {
            let object_id = text(&g, "objectId")?.to_string();
            Some((object_id, text(&g, "executablePath").map(str::to_string)))
        })
        .collect();
    let wanted: HashSet<String> = current.iter().map(|(id, _)| id.clone()).collect();
    let installs = steam_apps::app_install_directories(&wanted, &paths.libraries);
    let installed: Vec<(String, Option<String>, PathBuf)> = current
        .into_iter()
        .filter_map(|(id, executable)| {
            let install = installs.get(&id)?.clone();
            Some((id, executable, install))
        })
        .collect();
    let total = installed.len();
    progress(0, total);
    if total == 0 || cancelled() {
        return outcome;
    }
    let infos = paths.app_infos(installed.iter().map(|(id, _, _)| id.clone()).collect());
    let work: Vec<(String, Pending)> = installed
        .into_iter()
        .filter_map(|(id, executable, install)| {
            let pending = match executable {
                None => Pending::Link(install),
                Some(current) => {
                    let steam = steam_executable_for(&id, Path::new(&current), &install, &infos)?;
                    Pending::Correct { current, steam }
                }
            };
            Some((id, pending))
        })
        .collect();
    executables::ensure_games(api, work.iter().map(|(id, _)| id.as_str()), true);
    let skipped = total - work.len();
    progress(skipped, total);
    for (index, (object_id, pending)) in work.into_iter().enumerate() {
        if cancelled() {
            break;
        }
        let changed = match &pending {
            Pending::Link(install) => link_candidate(db, &object_id, install, &infos),
            Pending::Correct { current, steam } => {
                correct_executable(db, &object_id, current, steam)
            }
        };
        if changed {
            outcome.linked.push(object_id);
        }
        progress(skipped + index + 1, total);
    }
    outcome
}

/// Whether the Steam game is imported and not deleted.
pub fn is_imported_game(db: &Db, steam_app_id: &str) -> bool {
    game(db, steam_app_id)
        .is_some_and(|g| !flag(&g, "isDeleted") && flag(&g, "hasActiveSteamImport"))
}
