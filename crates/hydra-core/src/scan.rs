//! Adding games from disk: the installed-games scan, clearing executables
//! that are gone, and custom games.
//!
//! The scan walks the default game folders (or the picked ones), links library
//! games without an executable by the names the API knows for them, and adds
//! the games of the API's executable catalogue it finds outside the library.
//! Executables that could belong to several games come back as choices.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use hydra_db::{Db, keys};
use serde_json::{Map, Value, json};

use crate::api::{HydraApi, Options};
use crate::executables::{self, Known, Scope, comparable_name, comparable_segments};
use crate::library_actions::{self, now_iso};
use crate::name_list::NameList;
use crate::steam_apps;

type Obj = Map<String, Value>;

const SHOP: &str = "steam";
const UNNAMED_PATH_CANDIDATE_LIMIT: usize = 40;
const ASSET_LOOKUP_CONCURRENCY: usize = 8;
const LOCAL_CACHE_EXPIRATION_MS: i64 = 1000 * 60 * 60 * 8;

/// The game folders the scan always looks in on Windows.
pub const WINDOWS_GAME_DIRECTORIES: [&str; 2] = [r"C:\Games", r"D:\Games"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundGame {
    pub title: String,
    pub executable_path: String,
    pub icon_url: Option<String>,
    /// The library record's shop and id (the batch follow-ups use them).
    pub shop: String,
    pub object_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub object_id: String,
    pub title: String,
    pub icon_url: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ambiguous {
    pub executable_path: String,
    pub choices: Vec<Choice>,
}

#[derive(Clone, Debug, Default)]
pub struct ScanResult {
    pub linked: Vec<FoundGame>,
    pub added: Vec<FoundGame>,
    pub ambiguous: Vec<Ambiguous>,
    pub total: usize,
}

#[derive(Debug)]
pub enum ScanError {
    /// game-executable-catalogue-unavailable
    CatalogueUnavailable,
}

impl std::fmt::Display for ScanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("game-executable-catalogue-unavailable")
    }
}

struct Scanned {
    directory: PathBuf,
    relative: NameList,
    /// lowercased file name -> relative paths (catalogue names only)
    by_name: HashMap<String, Vec<String>>,
}

/// Forward slashes, lower case: for comparing paths.
fn normalize(value: &str) -> String {
    value.replace('\\', "/").to_lowercase()
}

fn display(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// The canonical path without Windows' `\\?\` prefix.
fn real_path(path: &Path) -> Option<PathBuf> {
    let resolved = std::fs::canonicalize(path).ok()?;
    let text = display(&resolved);
    Some(match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        Some(rest) => PathBuf::from(format!(r"\\{}", &rest[4..])),
        None => resolved,
    })
}

/// `child` is inside `parent` (not equal to it).
fn is_within(child: &Path, parent: &Path) -> bool {
    steam_apps::is_inside(child, parent)
}

fn list_files(root: &Path, cancel: &AtomicBool) -> NameList {
    fn walk(dir: &Path, relative: &mut String, cancel: &AtomicBool, out: &mut NameList) {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(error) => {
                log::error!(
                    "[ScanInstalledGames] Error reading folder {}: {error}",
                    dir.display()
                );
                return;
            }
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let parent = relative.len();
            if parent > 0 {
                relative.push(std::path::MAIN_SEPARATOR);
            }
            relative.push_str(&name);
            if kind.is_dir() {
                if !executables::is_redistributable_directory(&name) {
                    walk(&entry.path(), relative, cancel, out);
                }
            } else if kind.is_file() && !executables::is_redistributable_path(relative) {
                out.push(relative);
            }
            relative.truncate(parent);
        }
    }
    let mut out = NameList::default();
    walk(root, &mut String::new(), cancel, &mut out);
    out.shrunk()
}

fn file_name_lower(relative: &str) -> String {
    relative
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(relative)
        .to_lowercase()
}

fn scan_directory(directory: PathBuf, names: &HashSet<String>, cancel: &AtomicBool) -> Scanned {
    let relative = list_files(&directory, cancel);
    let mut by_name: HashMap<String, Vec<String>> = HashMap::new();
    for path in relative.iter() {
        let name = file_name_lower(path);
        if names.contains(&name) {
            by_name.entry(name).or_default().push(path.to_string());
        }
    }
    Scanned {
        directory,
        relative,
        by_name,
    }
}

/// The folders to scan: real paths, no duplicates, none inside another.
fn resolve_roots(directories: &[PathBuf]) -> Vec<PathBuf> {
    let mut resolved: Vec<PathBuf> = Vec::new();
    for directory in directories {
        if let Some(real) = real_path(directory)
            && !resolved.contains(&real)
        {
            resolved.push(real);
        }
    }
    resolved
        .iter()
        .filter(|d| !resolved.iter().any(|o| is_within(d, o)))
        .cloned()
        .collect()
}

/// The game's executable in one scanned folder, without the files whose name
/// other games use too and that aren't in a folder of this game.
fn resolve_within(executables: &[Known], title: &str, scanned: &Scanned) -> Option<String> {
    let mut named: Vec<&String> = Vec::new();
    for executable in executables {
        if let Some(paths) = scanned.by_name.get(&executable.exe.to_lowercase()) {
            for path in paths {
                if !named.contains(&path) {
                    named.push(path);
                }
            }
        }
    }
    let own = |path: &&String| {
        let path = display(&scanned.directory.join(path));
        executables::may_be_own(&path, executables, title)
    };
    let (candidates, foreign): (Vec<&String>, Vec<&String>) = named.into_iter().partition(own);
    let found = match candidates.len() {
        0 => return None,
        1 => candidates[0].clone(),
        _ => {
            let foreign: HashSet<&str> = foreign.into_iter().map(String::as_str).collect();
            let files: Vec<&str> = scanned
                .relative
                .iter()
                .filter(|path| !foreign.contains(path))
                .collect();
            executables::rank(&files, executables, Scope::Library)?
        }
    };
    Some(display(&scanned.directory.join(found)))
}

fn resolve_path(executables: &[Known], title: &str, scanned: &[Scanned]) -> Option<String> {
    scanned
        .iter()
        .find_map(|s| resolve_within(executables, title, s))
}

/// The path ends with the catalogue name's folders and file (two names at
/// least).
fn ends_with_known_folder(path: &str, name: &str) -> bool {
    let path = comparable_segments(path);
    let name = comparable_segments(name);
    if name.len() < 2 || name.len() > path.len() {
        return false;
    }
    path[path.len() - name.len()..] == name[..]
}

/// A folder on the path is named after the title.
fn names_the_folder(path: &str, title: &str) -> bool {
    let Some(wanted) = comparable_name(title) else {
        return false;
    };
    let segments = comparable_segments(path);
    segments[..segments.len().saturating_sub(1)].contains(&wanted)
}

/// `<root>/<first folder>` of a normalized path.
fn installation_folder(normalized: &str, roots: &[String]) -> Option<String> {
    for root in roots {
        let Some(rest) = normalized.strip_prefix(&format!("{root}/")) else {
            continue;
        };
        let folder = rest.split('/').next().unwrap_or_default();
        return (!folder.is_empty()).then(|| format!("{root}/{folder}"));
    }
    None
}

#[derive(Clone)]
enum Lookup {
    Found(Choice),
    Missing,
    Failed,
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// A Steam game's shop assets: the 8h local cache, else the API (the cached
/// title wins over a renamed one).
pub fn game_assets(db: &Db, api: &HydraApi, object_id: &str) -> Result<Option<Obj>, String> {
    let key = format!("{SHOP}:{object_id}");
    let cached: Option<Obj> = db.get_in(keys::GAME_SHOP_ASSETS, &key);
    if let Some(cached) = &cached
        && cached
            .get("updatedAt")
            .and_then(Value::as_i64)
            .is_some_and(|t| t + LOCAL_CACHE_EXPIRATION_MS > now_ms())
    {
        return Ok(Some(cached.clone()));
    }
    let assets = api
        .get(
            &format!("/games/{SHOP}/{object_id}/assets"),
            &[],
            Options::public(),
        )
        .map_err(|e| e.to_string())?;
    let Value::Object(mut assets) = assets else {
        return Ok(None);
    };
    let cached_title = cached
        .as_ref()
        .and_then(|c| c.get("title"))
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty())
        .map(str::to_string);
    if let Some(title) = cached_title
        && assets.get("title").and_then(Value::as_str) != Some(title.as_str())
    {
        assets.insert("title".into(), json!(title));
    }
    assets.insert("updatedAt".into(), json!(now_ms()));
    let _ = db.put_in(keys::GAME_SHOP_ASSETS, &key, &assets);
    Ok(Some(assets))
}

fn str_of(obj: &Obj, key: &str) -> Option<String> {
    obj.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// The titles of the games a path may belong to: cached lookups, 8 at a
/// time, each retried once.
struct Choices {
    cache: Mutex<HashMap<String, Lookup>>,
}

impl Choices {
    fn new() -> Self {
        Choices {
            cache: Mutex::new(HashMap::new()),
        }
    }

    fn prefetch(&self, db: &Arc<Db>, api: &Arc<HydraApi>, ids: Vec<String>) {
        let missing: Vec<String> = {
            let cache = self.cache.lock().unwrap();
            let mut seen = HashSet::new();
            ids.into_iter()
                .filter(|id| !cache.contains_key(id) && seen.insert(id.clone()))
                .collect()
        };
        if missing.is_empty() {
            return;
        }
        let queue = Mutex::new(missing.into_iter());
        std::thread::scope(|scope| {
            for _ in 0..ASSET_LOOKUP_CONCURRENCY {
                scope.spawn(|| {
                    loop {
                        let Some(id) = queue.lock().unwrap().next() else {
                            break;
                        };
                        let result =
                            game_assets(db, api, &id).or_else(|_| game_assets(db, api, &id));
                        let lookup = match result {
                            Ok(Some(assets)) => match str_of(&assets, "title") {
                                Some(title) => Lookup::Found(Choice {
                                    object_id: id.clone(),
                                    title,
                                    icon_url: str_of(&assets, "iconUrl"),
                                }),
                                None => Lookup::Missing,
                            },
                            Ok(None) => Lookup::Missing,
                            Err(error) => {
                                log::error!(
                                    "[ScanInstalledGames] Failed to fetch assets for {id}: {error}"
                                );
                                Lookup::Failed
                            }
                        };
                        self.cache.lock().unwrap().insert(id, lookup);
                    }
                });
            }
        });
    }

    /// The choices found for `ids`, and whether a lookup failed.
    fn read(&self, ids: &[String]) -> (Vec<Choice>, bool) {
        let cache = self.cache.lock().unwrap();
        let mut choices = Vec::new();
        let mut failed = false;
        for id in ids {
            match cache.get(id) {
                Some(Lookup::Found(choice)) => choices.push(choice.clone()),
                Some(Lookup::Failed) | None => failed = true,
                Some(Lookup::Missing) => {}
            }
        }
        (choices, failed)
    }
}

fn sorted_ids<'a>(ids: impl Iterator<Item = &'a String>) -> Vec<String> {
    let mut ids: Vec<String> = ids.cloned().collect();
    ids.sort_by(|a, b| {
        let (x, y) = (
            a.parse::<f64>().unwrap_or(f64::NAN),
            b.parse::<f64>().unwrap_or(f64::NAN),
        );
        x.partial_cmp(&y)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.cmp(b))
    });
    ids
}

/// Object id to path, in insertion order.
#[derive(Default)]
struct PathMap {
    order: Vec<(String, String)>,
}

impl PathMap {
    fn has(&self, id: &str) -> bool {
        self.order.iter().any(|(k, _)| k == id)
    }
    fn set(&mut self, id: String, path: String) {
        if let Some(entry) = self.order.iter_mut().find(|(k, _)| *k == id) {
            entry.1 = path;
        } else {
            self.order.push((id, path));
        }
    }
}

fn find_outside_library(
    db: &Arc<Db>,
    api: &Arc<HydraApi>,
    catalogue: &HashMap<String, Vec<Known>>,
    scanned: &[Scanned],
    library_ids: &HashSet<String>,
    claimed: &HashSet<String>,
    cancel: &AtomicBool,
) -> (PathMap, Vec<Ambiguous>) {
    // Group the catalogue's games by the path they resolve to.
    let mut by_path: Vec<(String, Vec<String>)> = Vec::new();
    for id in sorted_ids(catalogue.keys()) {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let Some(path) = resolve_path(&catalogue[&id], "", scanned) else {
            continue;
        };
        match by_path.iter_mut().find(|(p, _)| *p == path) {
            Some((_, ids)) => ids.push(id),
            None => by_path.push((path, vec![id])),
        }
    }
    let mut paths = PathMap::default();
    let mut undecided: Vec<(String, Vec<String>)> = Vec::new();
    for (path, ids) in by_path {
        if claimed.contains(&normalize(&path)) {
            log::info!("[ScanInstalledGames] Skipping {path}, another game already uses it");
            continue;
        }
        let owner = if ids.len() == 1 {
            Some(ids[0].clone())
        } else {
            // The one game whose catalogue folder ends the path.
            let matching: Vec<&String> = ids
                .iter()
                .filter(|id| {
                    catalogue[*id]
                        .iter()
                        .any(|e| ends_with_known_folder(&path, &e.name))
                })
                .collect();
            (matching.len() == 1).then(|| matching[0].clone())
        };
        if let Some(id) = owner {
            if library_ids.contains(&id) {
                log::info!("[ScanInstalledGames] Skipping {path}, {id} is already in the library");
                continue;
            }
            paths.set(id, path);
            continue;
        }
        let candidates = sorted_ids(ids.iter());
        if !candidates.is_empty() {
            undecided.push((path, candidates));
        }
    }

    let choices = Choices::new();
    choices.prefetch(
        db,
        api,
        undecided
            .iter()
            .flat_map(|(_, ids)| ids.iter().cloned())
            .collect(),
    );
    let mut ambiguous: Vec<Ambiguous> = Vec::new();
    for (path, ids) in &undecided {
        let (found, failed) = choices.read(ids);
        if failed {
            log::info!(
                "[ScanInstalledGames] Skipping {path}, some of its {} candidate lookups failed",
                ids.len()
            );
            continue;
        }
        if found.is_empty() {
            continue;
        }
        let external: Vec<Choice> = found
            .iter()
            .filter(|c| !library_ids.contains(&c.object_id))
            .cloned()
            .collect();
        if external.is_empty() {
            continue;
        }
        if found.len() == 1 {
            let choice = &external[0];
            if !paths.has(&choice.object_id) {
                paths.set(choice.object_id.clone(), path.clone());
            }
            continue;
        }
        ambiguous.push(Ambiguous {
            executable_path: path.clone(),
            choices: external,
        });
    }

    // Name by their folder the paths no catalogue entry could name alone.
    let mut taken: HashSet<String> = claimed.clone();
    taken.extend(paths.order.iter().map(|(_, p)| normalize(p)));
    taken.extend(ambiguous.iter().map(|a| normalize(&a.executable_path)));
    let mut ids_by_name: HashMap<String, Vec<String>> = HashMap::new();
    for id in sorted_ids(catalogue.keys()) {
        let mut names: Vec<String> = catalogue[&id]
            .iter()
            .map(|e| e.exe.to_lowercase())
            .collect();
        names.dedup();
        let mut seen = HashSet::new();
        for name in names {
            if seen.insert(name.clone()) {
                ids_by_name.entry(name).or_default().push(id.clone());
            }
        }
    }
    let mut unnamed: Vec<(String, Vec<String>)> = Vec::new();
    let mut skipped: Vec<String> = Vec::new();
    for scanned_dir in scanned {
        let mut names: Vec<&String> = scanned_dir.by_name.keys().collect();
        names.sort();
        for name in names {
            let ids: Vec<String> = ids_by_name
                .get(name)
                .map(|ids| {
                    ids.iter()
                        .filter(|id| !library_ids.contains(*id))
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            if ids.is_empty() {
                continue;
            }
            if ids.len() > UNNAMED_PATH_CANDIDATE_LIMIT {
                skipped.push(name.clone());
                continue;
            }
            for relative in &scanned_dir.by_name[name] {
                let path = display(&scanned_dir.directory.join(relative));
                if !taken.contains(&normalize(&path)) {
                    unnamed.push((path, ids.clone()));
                }
            }
        }
    }
    if !skipped.is_empty() {
        log::info!(
            "[ScanInstalledGames] Not naming {} executable names claimed by more than {UNNAMED_PATH_CANDIDATE_LIMIT} games: {}",
            skipped.len(),
            skipped.join(", ")
        );
    }
    choices.prefetch(
        db,
        api,
        unnamed
            .iter()
            .flat_map(|(_, ids)| ids.iter().cloned())
            .collect(),
    );
    for (path, ids) in &unnamed {
        let (named, failed) = choices.read(ids);
        if failed {
            continue;
        }
        let matching: Vec<Choice> = named
            .into_iter()
            .filter(|c| names_the_folder(path, &c.title))
            .collect();
        match matching.len() {
            0 => {}
            1 => {
                if !paths.has(&matching[0].object_id) {
                    log::info!(
                        "[ScanInstalledGames] {path} sits in a folder named after {}",
                        matching[0].title
                    );
                    paths.set(matching[0].object_id.clone(), path.clone());
                }
            }
            n => {
                log::info!("[ScanInstalledGames] {path} sits in a folder naming {n} games");
                ambiguous.push(Ambiguous {
                    executable_path: path.clone(),
                    choices: matching,
                });
            }
        }
    }

    // Don't ask about a folder that already holds a game.
    let roots: Vec<String> = scanned
        .iter()
        .map(|s| normalize(&display(&s.directory)))
        .collect();
    let occupied: HashSet<String> = claimed
        .iter()
        .cloned()
        .chain(paths.order.iter().map(|(_, p)| normalize(p)))
        .filter_map(|c| installation_folder(&c, &roots))
        .collect();
    let mut unoccupied: Vec<Ambiguous> = ambiguous
        .into_iter()
        .filter(|m| {
            installation_folder(&normalize(&m.executable_path), &roots)
                .is_none_or(|f| !occupied.contains(&f))
        })
        .collect();
    unoccupied.sort_by(|a, b| a.executable_path.cmp(&b.executable_path));
    (paths, unoccupied)
}

/// The game with `path` as its executable.
fn with_executable(mut game: Obj, path: &str) -> Obj {
    if game.get("executablePath").and_then(Value::as_str) != Some(path) {
        game.insert("executablePath".into(), json!(path));
        game.insert("executablePathUpdatedAt".into(), json!(now_iso()));
    }
    game
}

/// Adds a game from its shop assets, with the found executable, registered
/// with the API.
pub fn add_outside_library(
    db: &Db,
    api: &HydraApi,
    object_id: &str,
    executable_path: &str,
) -> Option<FoundGame> {
    let assets = match game_assets(db, api, object_id) {
        Ok(assets) => assets,
        Err(error) => {
            log::error!("[ScanInstalledGames] Failed to fetch assets for {object_id}: {error}");
            None
        }
    }?;
    let title = str_of(&assets, "title")?;
    let key = format!("{SHOP}:{object_id}");
    let existing: Option<Obj> = db.get_in(keys::GAMES, &key);
    let mut game = existing.clone().unwrap_or_default();
    let keep = |field: &str, fallback: Value| {
        existing
            .as_ref()
            .and_then(|e| e.get(field))
            .filter(|v| !v.is_null())
            .cloned()
            .unwrap_or(fallback)
    };
    game.insert("title".into(), keep("title", json!(title)));
    for field in ["iconUrl", "libraryHeroImageUrl", "logoImageUrl"] {
        game.insert(
            field.into(),
            assets.get(field).cloned().unwrap_or(Value::Null),
        );
    }
    game.insert("objectId".into(), json!(object_id));
    game.insert("shop".into(), json!(SHOP));
    game.insert("remoteId".into(), keep("remoteId", Value::Null));
    game.insert("isDeleted".into(), json!(false));
    game.insert(
        "playTimeInMilliseconds".into(),
        keep("playTimeInMilliseconds", json!(0)),
    );
    game.insert("lastTimePlayed".into(), keep("lastTimePlayed", Value::Null));
    game.insert(
        "addedToLibraryAt".into(),
        keep("addedToLibraryAt", json!(now_iso())),
    );
    game.insert("platform".into(), keep("platform", Value::Null));
    let game = with_executable(game, executable_path);
    db.put_in(keys::GAMES, &key, &game).ok()?;
    let _ = library_actions::create_game(db, api, &game);
    // The caller's batch runs the first achievement sync for `added`
    // (achievement_watcher::run_scan_batch).
    log::info!("[ScanInstalledGames] Added {object_id} to the library: {executable_path}");
    Some(FoundGame {
        title: str_of(&game, "title").unwrap_or(title),
        executable_path: executable_path.to_string(),
        icon_url: str_of(&game, "iconUrl"),
        shop: SHOP.to_string(),
        object_id: object_id.to_string(),
    })
}

/// Adds the picked choices.
pub fn add_picks(db: &Db, api: &HydraApi, picks: &[(String, String)]) -> Vec<FoundGame> {
    picks
        .iter()
        .filter_map(|(object_id, path)| add_outside_library(db, api, object_id, path))
        .collect()
}

/// The executable is gone from a drive or Steam library that is there (an
/// unplugged drive keeps its paths).
pub(crate) fn executable_gone(path: &str, steam_libraries: &[PathBuf]) -> bool {
    let file = Path::new(path);
    if !file.is_absolute() || file.exists() {
        return false;
    }
    if let Some(library) = steam_libraries
        .iter()
        .find(|l| steam_apps::is_inside(file, &l.join("steamapps").join("common")))
    {
        return library.join("steamapps").exists();
    }
    if cfg!(windows) {
        return file.ancestors().last().is_some_and(Path::exists);
    }
    // The nearest existing folder, unless it is a mount container or empty
    // (an unplugged drive).
    let Some(ancestor) = file.ancestors().skip(1).find(|a| a.exists()) else {
        return false;
    };
    let text = display(ancestor);
    let container = text == "/"
        || ["/media", "/mnt", "/Volumes", "/run/media"].contains(&text.as_str())
        || (text.starts_with("/media/") && text[7..].split('/').count() == 1)
        || (text.starts_with("/run/media/") && text[11..].split('/').count() == 1);
    if container {
        return false;
    }
    std::fs::read_dir(ancestor).is_ok_and(|mut e| e.next().is_some())
}

/// Clears the executables that are gone (not custom or classics games).
fn clear_missing(db: &Db, games: &mut [(String, Obj)]) {
    let libraries = steam_apps::steam_location()
        .map(|s| steam_apps::library_folders(&s))
        .unwrap_or_default();
    let mut cleared = 0;
    for (key, game) in games.iter_mut() {
        let shop = game.get("shop").and_then(Value::as_str).unwrap_or_default();
        if shop == "custom" || shop == "launchbox" {
            continue;
        }
        let Some(path) = str_of(game, "executablePath") else {
            continue;
        };
        if !executable_gone(&path, &libraries) {
            continue;
        }
        let updated = library_actions::update_game_record(db, key, |current| {
            if current.get("executablePath").and_then(Value::as_str) == Some(path.as_str()) {
                current.insert("executablePath".into(), Value::Null);
                current.insert("executablePathUpdatedAt".into(), Value::Null);
                current.insert("installedSizeInBytes".into(), Value::Null);
            }
        });
        if let Ok(Some(updated)) = updated
            && updated.get("executablePath").is_none_or(Value::is_null)
        {
            log::info!("[ClearMissingExecutables] Cleared missing executable for {key}: {path}");
            *game = updated;
            cleared += 1;
        }
    }
    if cleared > 0 {
        log::info!("[ScanInstalledGames] Cleared {cleared} missing executables");
    }
}

/// The installed-games scan.
pub fn run(
    db: &Arc<Db>,
    api: &Arc<HydraApi>,
    additional: &[PathBuf],
    include_defaults: bool,
    add_to_library: bool,
    downloads_path: Option<PathBuf>,
    cancel: &AtomicBool,
) -> Result<ScanResult, ScanError> {
    let catalogue = if add_to_library {
        executables::load_catalogue(api).ok_or(ScanError::CatalogueUnavailable)?
    } else {
        HashMap::new()
    };
    let steam = if include_defaults {
        steam_apps::installed_games()
    } else {
        steam_apps::InstalledGames {
            executables: HashMap::new(),
            unresolved_directories: Vec::new(),
        }
    };
    let mut directories: Vec<PathBuf> = Vec::new();
    if include_defaults {
        directories.extend(WINDOWS_GAME_DIRECTORIES.iter().map(PathBuf::from));
        directories.extend(steam.unresolved_directories.iter().cloned());
        directories.extend(downloads_path);
    }
    directories.extend(additional.iter().cloned());

    let steam_linked: Vec<FoundGame> = crate::steam_link::link_installed(
        db,
        api,
        &crate::steam_link::SteamPaths::detect(),
        &|_, _| {},
        &|| cancel.load(Ordering::Relaxed),
    )
    .linked
    .into_iter()
    .filter_map(|object_id| {
        let game: Obj = db.get_in(keys::GAMES, &keys::game(SHOP, &object_id))?;
        let executable_path = str_of(&game, "executablePath")?;
        log::info!(
            "[ScanInstalledGames] Linked Steam's executable for {object_id}: {executable_path}"
        );
        Some(FoundGame {
            title: str_of(&game, "title").unwrap_or_default(),
            executable_path,
            icon_url: str_of(&game, "iconUrl"),
            shop: SHOP.to_string(),
            object_id,
        })
    })
    .collect();

    // The library: stored, not deleted, not custom; missing executables cleared.
    let mut games: Vec<(String, Obj)> = db
        .entries_where::<Obj>(keys::GAMES, |_, g| {
            g.get("isDeleted").and_then(Value::as_bool) == Some(false)
                && g.get("shop").and_then(Value::as_str) != Some("custom")
        })
        .unwrap_or_default();
    clear_missing(db, &mut games);

    // Link library games without an executable.
    let to_scan: Vec<&(String, Obj)> = games
        .iter()
        .filter(|(_, g)| str_of(g, "executablePath").is_none())
        .collect();
    let steam_ids = to_scan
        .iter()
        .filter(|(_, g)| g.get("shop").and_then(Value::as_str) == Some(SHOP))
        .filter_map(|(_, g)| g.get("objectId").and_then(Value::as_str));
    let has_all_names = executables::ensure_games(api, steam_ids, true);
    let library_names: Vec<Vec<Known>> = to_scan
        .iter()
        .map(|(_, game)| {
            let shop = str_of(game, "shop").unwrap_or_default();
            let object_id = str_of(game, "objectId").unwrap_or_default();
            executables::for_game(&shop, &object_id).unwrap_or_default()
        })
        .collect();
    if !has_all_names
        && steam_linked.is_empty()
        && steam.executables.is_empty()
        && library_names.iter().all(Vec::is_empty)
    {
        return Err(ScanError::CatalogueUnavailable);
    }
    let names: HashSet<String> = catalogue
        .values()
        .chain(&library_names)
        .flatten()
        .map(|e| e.exe.to_lowercase())
        .collect();
    let mut scanned: Vec<Scanned> = Vec::new();
    for root in resolve_roots(&directories) {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        scanned.push(scan_directory(root, &names, cancel));
    }
    for s in &scanned {
        log::info!(
            "[ScanInstalledGames] Scanned {}: {} files, {} known executable names",
            s.directory.display(),
            s.relative.len(),
            s.by_name.len()
        );
    }

    let mut claimed: HashSet<String> = games
        .iter()
        .filter_map(|(_, g)| str_of(g, "executablePath"))
        .map(|p| normalize(&p))
        .collect();
    let steam_linked_count = steam_linked.len();
    let mut linked = steam_linked;
    for ((key, game), known) in to_scan.iter().zip(&library_names) {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let shop = game.get("shop").and_then(Value::as_str).unwrap_or_default();
        let object_id = game
            .get("objectId")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let steam_path = (shop == SHOP)
            .then(|| steam.executables.get(object_id))
            .flatten()
            .filter(|p| !claimed.contains(&normalize(p)))
            .cloned();
        let title = str_of(game, "title").unwrap_or_default();
        let found = steam_path.or_else(|| resolve_path(known, &title, &scanned));
        let Some(found) = found else {
            continue;
        };
        let _ = library_actions::update_game_record(db, key, |current| {
            if current.get("executablePath").and_then(Value::as_str) != Some(found.as_str()) {
                current.insert("executablePath".into(), json!(found));
                current.insert("executablePathUpdatedAt".into(), json!(now_iso()));
            }
        });
        // The caller runs the achievement batch and the automatic cloud save
        // sync ("environment-changed") for `linked`.
        log::info!("[ScanInstalledGames] Found executable for {object_id}: {found}");
        linked.push(FoundGame {
            title: str_of(game, "title").unwrap_or_default(),
            executable_path: found.clone(),
            icon_url: str_of(game, "iconUrl"),
            shop: shop.to_string(),
            object_id: object_id.to_string(),
        });
        claimed.insert(normalize(&found));
    }

    let mut library_ids: HashSet<String> = games
        .iter()
        .filter(|(_, g)| g.get("shop").and_then(Value::as_str) == Some(SHOP))
        .filter_map(|(_, g)| str_of(g, "objectId"))
        .collect();
    // Installed Steam games outside the library.
    let mut to_add = PathMap::default();
    if add_to_library {
        let mut steam_ids: Vec<&String> = steam.executables.keys().collect();
        steam_ids.sort();
        for id in steam_ids {
            let path = &steam.executables[id];
            if library_ids.contains(id) || claimed.contains(&normalize(path)) {
                continue;
            }
            to_add.set(id.clone(), path.clone());
            library_ids.insert(id.clone());
            claimed.insert(normalize(path));
        }
    }
    let (outside, ambiguous) = if add_to_library && !cancel.load(Ordering::Relaxed) {
        find_outside_library(
            db,
            api,
            &catalogue,
            &scanned,
            &library_ids,
            &claimed,
            cancel,
        )
    } else {
        (PathMap::default(), Vec::new())
    };
    for (id, path) in outside.order {
        to_add.set(id, path);
    }
    let added = if cancel.load(Ordering::Relaxed) {
        Vec::new()
    } else {
        to_add
            .order
            .iter()
            .filter_map(|(id, path)| add_outside_library(db, api, id, path))
            .collect()
    };
    log::info!(
        "[ScanInstalledGames] Linked {} of {} games in the library, added {} new ones, {} need a choice",
        linked.len(),
        to_scan.len() + steam_linked_count,
        added.len(),
        ambiguous.len()
    );
    Ok(ScanResult {
        linked,
        added,
        ambiguous,
        total: to_scan.len() + steam_linked_count,
    })
}

/// The scan notification's (title, description) keys in `notifications`.
pub fn notification_keys(
    added: usize,
    linked: usize,
    pending: usize,
) -> (&'static str, &'static str) {
    if added + linked > 0 {
        let description = if added > 0 && linked > 0 {
            "scan_games_complete_added_and_linked_description"
        } else if added > 0 {
            "scan_games_complete_added_description"
        } else {
            "scan_games_complete_linked_description"
        };
        return ("scan_games_complete_title", description);
    }
    if pending > 0 {
        return (
            "scan_games_complete_title",
            "scan_games_complete_pending_description",
        );
    }
    (
        "scan_games_no_results_title",
        "scan_games_no_results_description",
    )
}

#[derive(Debug, PartialEq, Eq)]
pub enum CustomGameError {
    /// "A game with this executable path already exists in your library"
    Duplicate,
    Db(String),
}

impl std::fmt::Display for CustomGameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CustomGameError::Duplicate => {
                f.write_str("A game with this executable path already exists in your library")
            }
            CustomGameError::Db(e) => f.write_str(e),
        }
    }
}

/// Adds a custom game, without artwork. The executable can come later, once
/// the game is downloaded. Returns (objectId, title).
pub fn add_custom_game(
    db: &Db,
    title: &str,
    executable_path: Option<&str>,
) -> Result<(String, String), CustomGameError> {
    let duplicate = executable_path.is_some_and(|path| {
        db.entries::<Obj>(keys::GAMES)
            .unwrap_or_default()
            .into_iter()
            .any(|(_, g)| {
                g.get("executablePath").and_then(Value::as_str) == Some(path)
                    && g.get("isDeleted").and_then(Value::as_bool) != Some(true)
            })
    });
    if duplicate {
        return Err(CustomGameError::Duplicate);
    }
    let object_id = uuid::Uuid::new_v4().to_string();
    put_custom_game(db, &object_id, title, executable_path, None)?;
    crate::custom_games_sync::changed("custom");
    Ok((object_id, title.to_string()))
}

/// Writes a new custom game's record and its shop assets.
pub(crate) fn put_custom_game(
    db: &Db,
    object_id: &str,
    title: &str,
    executable_path: Option<&str>,
    added_at: Option<&str>,
) -> Result<(), CustomGameError> {
    let key = format!("custom:{object_id}");
    let assets = json!({
        "updatedAt": now_ms(),
        "objectId": object_id,
        "shop": "custom",
        "title": title,
        "iconUrl": null,
        "libraryHeroImageUrl": "",
        "libraryImageUrl": "",
        "logoImageUrl": "",
        "logoPosition": null,
        "coverImageUrl": "",
        "downloadSources": [],
    });
    db.put_in(keys::GAME_SHOP_ASSETS, &key, &assets)
        .map_err(|e| CustomGameError::Db(e.to_string()))?;
    let now = now_iso();
    let game = json!({
        "title": title,
        "iconUrl": null,
        "logoImageUrl": null,
        "libraryHeroImageUrl": null,
        "objectId": object_id,
        "shop": "custom",
        "remoteId": null,
        "isDeleted": false,
        "playTimeInMilliseconds": 0,
        "lastTimePlayed": null,
        "addedToLibraryAt": added_at.unwrap_or(&now),
        "executablePath": executable_path,
        "executablePathUpdatedAt": executable_path.map(|_| &now),
        "launchOptions": null,
        "favorite": false,
        "hasManuallyUpdatedPlaytime": false,
    });
    db.put_in(keys::GAMES, &key, &game)
        .map_err(|e| CustomGameError::Db(e.to_string()))
}

/// What [`update_custom_game`] writes (`custom_cover_image_url`: None keeps
/// the cover, `Some(None)` clears it, `Some(Some(url))` sets it).
#[derive(Clone, Debug, Default)]
pub struct CustomGameUpdate {
    pub title: String,
    pub icon_url: Option<String>,
    pub logo_image_url: Option<String>,
    pub library_hero_image_url: Option<String>,
    pub custom_cover_image_url: Option<Option<String>>,
    pub original_icon_path: Option<String>,
    pub original_logo_path: Option<String>,
    pub original_hero_path: Option<String>,
    pub custom_original_cover_path: Option<String>,
}

/// The custom game's title and artwork, its shop assets, and the `local:`
/// files it no longer uses deleted. Returns the record.
pub fn update_custom_game(db: &Db, key: &str, update: &CustomGameUpdate) -> Result<Obj, String> {
    let game = store_custom_game(db, key, update)?;
    crate::custom_games_sync::changed("custom");
    Ok(game)
}

/// [`update_custom_game`] without a sync, for changes that come from one.
pub(crate) fn store_custom_game(
    db: &Db,
    key: &str,
    update: &CustomGameUpdate,
) -> Result<Obj, String> {
    library_actions::with_write_lock(|| update_custom_game_locked(db, key, update))
}

fn update_custom_game_locked(db: &Db, key: &str, update: &CustomGameUpdate) -> Result<Obj, String> {
    let mut game: Obj = db
        .get_in(keys::GAMES, key)
        .ok_or_else(|| "Game not found".to_string())?;
    let text = |obj: &Obj, field: &str| str_of(obj, field);
    // Empty strings count as none.
    let filled = |value: &Option<String>| value.clone().filter(|v| !v.is_empty());
    let next_cover = match &update.custom_cover_image_url {
        None => text(&game, "customCoverImageUrl"),
        Some(cover) => filled(cover),
    };
    let mut pairs = vec![
        (text(&game, "iconUrl"), filled(&update.icon_url)),
        (text(&game, "logoImageUrl"), filled(&update.logo_image_url)),
        (
            text(&game, "libraryHeroImageUrl"),
            filled(&update.library_hero_image_url),
        ),
    ];
    if let Some(cover) = &update.custom_cover_image_url {
        pairs.push((text(&game, "customCoverImageUrl"), filled(cover)));
    }
    let old_files: Vec<String> = pairs
        .into_iter()
        .filter_map(|(existing, next)| {
            let existing = existing?;
            let path = existing.strip_prefix("local:")?.to_string();
            (next.as_deref() != Some(existing.as_str())).then_some(path)
        })
        .collect();
    let or_null = |value: Option<String>| value.map_or(Value::Null, |v| json!(v));
    let original = |given: &Option<String>, field: &str, game: &Obj| {
        or_null(filled(given).or_else(|| text(game, field)))
    };
    let originals = [
        (
            "originalIconPath",
            original(&update.original_icon_path, "originalIconPath", &game),
        ),
        (
            "originalLogoPath",
            original(&update.original_logo_path, "originalLogoPath", &game),
        ),
        (
            "originalHeroPath",
            original(&update.original_hero_path, "originalHeroPath", &game),
        ),
        (
            "customOriginalCoverPath",
            original(
                &update.custom_original_cover_path,
                "customOriginalCoverPath",
                &game,
            ),
        ),
    ];
    game.insert("title".into(), json!(update.title));
    game.insert("iconUrl".into(), or_null(filled(&update.icon_url)));
    game.insert(
        "logoImageUrl".into(),
        or_null(filled(&update.logo_image_url)),
    );
    game.insert(
        "libraryHeroImageUrl".into(),
        or_null(filled(&update.library_hero_image_url)),
    );
    game.insert("customCoverImageUrl".into(), or_null(next_cover.clone()));
    for (field, value) in originals {
        game.insert(field.into(), value);
    }
    db.put_in(keys::GAMES, key, &game)
        .map_err(|e| e.to_string())?;
    if let Some(mut assets) = db.get_in::<Obj>(keys::GAME_SHOP_ASSETS, key) {
        let icon = filled(&update.icon_url);
        let blank = |value: Option<String>| json!(value.unwrap_or_default());
        assets.insert("title".into(), json!(update.title));
        assets.insert("iconUrl".into(), or_null(icon.clone()));
        assets.insert(
            "libraryHeroImageUrl".into(),
            blank(filled(&update.library_hero_image_url)),
        );
        assets.insert("libraryImageUrl".into(), blank(icon.clone()));
        assets.insert("logoImageUrl".into(), blank(filled(&update.logo_image_url)));
        assets.insert("coverImageUrl".into(), blank(next_cover.or(icon)));
        db.put_in(keys::GAME_SHOP_ASSETS, key, &assets)
            .map_err(|e| e.to_string())?;
    }
    for path in old_files {
        if Path::new(&path).exists()
            && let Err(error) = std::fs::remove_file(&path)
        {
            log::warn!("Failed to delete old asset {path}: {error}");
        }
    }
    Ok(game)
}

/// The file name without its last extension (a trailing dot stays).
pub fn title_from_executable(path: &str) -> String {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    match name.rfind('.') {
        Some(dot) if dot + 1 < name.len() => name[..dot].to_string(),
        _ => name.to_string(),
    }
}
