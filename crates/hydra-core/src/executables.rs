//! Finding a game's executable: the names the API knows for each game, the
//! ranking that picks one file among the candidates, the folder walk and
//! binding the result to the game.
//!
//! Names of library games come with the library (`remember_library`), else
//! from `POST /catalogue/executables` (`ensure_games`): signed out, or for a
//! game added since the last sync. Only the installed-games scan reads a whole
//! catalogue (`load_catalogue`).

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use hydra_db::{Db, keys};
use serde::de::{Deserialize, Deserializer, IgnoredAny, MapAccess, Visitor};
use serde_json::{Value, json};

use crate::api::{HydraApi, Options};
use crate::api_rows::Row;
use crate::library_actions;

/// An executable the API knows for a game: `name` is the lowercased path
/// suffix from the catalogue (backslashes on Windows), `exe` its file name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Known {
    pub exe: String,
    pub name: String,
    /// Other games use this file name too: the file is this game's only in
    /// its folder or a folder named after it (`is_at`).
    pub shared: bool,
    pub folder: Option<String>,
}

impl Known {
    pub fn new(name: &str) -> Known {
        let lowered = name.to_lowercase();
        let name = lowered.strip_prefix('>').unwrap_or(&lowered).to_string();
        let exe = name.rsplit('/').next().unwrap_or(&name).to_string();
        let name = if cfg!(windows) {
            name.replace('/', "\\")
        } else {
            name
        };
        Known {
            exe,
            name,
            shared: false,
            folder: None,
        }
    }

    fn from_api(entry: &Value) -> Option<Known> {
        let known = Known::new(entry.get("exe")?.as_str()?);
        let folder = entry.get("folder");
        Some(Known {
            shared: folder.is_some(),
            folder: folder.and_then(Value::as_str).map(str::to_string),
            ..known
        })
    }

    /// Whether a file with this name at `path` can be told to be the game's.
    pub fn is_at(&self, path: &str, title: &str) -> bool {
        if !self.shared {
            return true;
        }
        let mut folders = comparable_segments(path);
        folders.pop();
        let has = |wanted: &[String]| {
            !wanted.is_empty() && folders.windows(wanted.len()).any(|w| w == wanted)
        };
        has(&comparable_segments(
            self.folder.as_deref().unwrap_or_default(),
        )) || has(&comparable_name(title).map_or(Vec::new(), |t| vec![t]))
    }
}

/// Whether the file can be told to be the game's, when its folder may hold
/// another game. Files without one of the names pass: `rank` skips them.
pub(crate) fn may_be_own(path: &str, executables: &[Known], title: &str) -> bool {
    let name = path
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(path)
        .to_lowercase();
    let mut named = executables.iter().filter(|e| e.exe == name).peekable();
    named.peek().is_none() || named.any(|e| e.is_at(path, title))
}

/// The path's folder and file names, each as [`comparable_name`] makes it.
pub(crate) fn comparable_segments(value: &str) -> Vec<String> {
    value
        .split(['\\', '/'])
        .filter_map(comparable_name)
        .collect()
}

/// The lowercased ASCII letters and digits of `value`, None when nothing is
/// left to compare.
pub(crate) fn comparable_name(value: &str) -> Option<String> {
    let name: String = value
        .to_lowercase()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect();
    (!name.is_empty()).then_some(name)
}

/// The `executables` of one game: Windows keeps the Windows names, Linux has
/// the Linux and Windows (Wine) ones, other platforms none.
fn known_from_api(executables: &Value) -> Vec<Known> {
    let systems: &[&str] = if cfg!(windows) {
        &["windows"]
    } else if cfg!(target_os = "linux") {
        &["linux", "windows"]
    } else {
        &[]
    };
    systems
        .iter()
        .filter_map(|system| executables.get(system)?.as_array())
        .flatten()
        .filter_map(Known::from_api)
        .collect()
}

/// The catalogue by object id: Windows keeps win32 entries, Linux keeps
/// linux and win32 (Wine), other platforms none.
pub fn normalize_catalog(response: &Value) -> HashMap<String, Vec<Known>> {
    let Some(map) = response.as_object() else {
        return HashMap::new();
    };
    map.iter()
        .map(|(object_id, list)| {
            let executables = list
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter(|e| {
                            let os = e.get("os").and_then(Value::as_str).unwrap_or_default();
                            if cfg!(windows) {
                                os == "win32"
                            } else if cfg!(target_os = "linux") {
                                os == "linux" || os == "win32"
                            } else {
                                false
                            }
                        })
                        .filter_map(|e| e.get("name").and_then(Value::as_str).map(Known::new))
                        .collect()
                })
                .unwrap_or_default();
            (object_id.clone(), executables)
        })
        .collect()
}

/// The games the installed-games scan can add. Not the names of every game
/// (`GET /catalogue/executables`): those include tools, and the scan adds what
/// it finds without asking.
pub fn load_catalogue(api: &HydraApi) -> Option<HashMap<String, Vec<Known>>> {
    api.get("/catalogue/steam/executables", &[], Options::public())
        .map(|response| normalize_catalog(&response))
        .inspect_err(|e| log::error!("Failed to load game executable catalogue: {e}"))
        .ok()
        .filter(|catalogue| !catalogue.is_empty())
}

const RETRY_DELAY: Duration = Duration::from_secs(30);
/// How long the names of a signed-in player wait for the first library sync.
const LIBRARY_WAIT: Duration = Duration::from_secs(60);
/// MAX_EXECUTABLES_GAMES in the API
const MAX_GAMES_PER_REQUEST: usize = 1000;
/// The API's limit.
const MAX_OBJECT_ID_LENGTH: usize = 255;
const SHOP: &str = "steam";

#[derive(Default)]
struct Store {
    /// By game key. An empty list: the API knows none.
    known: HashMap<String, Vec<Known>>,
    has_library: bool,
    first_wait: Option<Instant>,
    retry_after: Option<Instant>,
}

static STORE: Mutex<Option<Store>> = Mutex::new(None);
static REVISION: AtomicU64 = AtomicU64::new(0);

pub fn revision() -> u64 {
    REVISION.load(Ordering::Acquire)
}

fn with_store<R>(f: impl FnOnce(&mut Store) -> R) -> R {
    let mut store = STORE.lock().unwrap_or_else(|e| e.into_inner());
    f(store.get_or_insert_default())
}

fn remember<'a>(store: &mut Store, games: impl IntoIterator<Item = &'a Value>) {
    for game in games {
        let text = |field: &str| game.get(field).and_then(Value::as_str);
        // an API before this field: the games stay unknown
        let Some(executables) = game.get("executables") else {
            continue;
        };
        if let (Some(shop), Some(object_id)) = (text("shop"), text("objectId")) {
            store
                .known
                .insert(keys::game(shop, object_id), known_from_api(executables));
        }
    }
    REVISION.fetch_add(1, Ordering::AcqRel);
}

/// The names that came with the account's library.
pub fn remember_library(games: &[Row]) {
    let known: Vec<Value> = games
        .iter()
        .filter_map(|game| serde_json::from_str::<Named>(game.get()).ok())
        .map(|Named(game)| game)
        .collect();
    with_store(|store| {
        remember(store, &known);
        store.has_library = true;
    });
}

struct Named(Value);

impl<'de> Deserialize<'de> for Named {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Fields;

        impl<'de> Visitor<'de> for Fields {
            type Value = Named;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("a game")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Named, A::Error> {
                let mut game = serde_json::Map::new();
                while let Some(key) = map.next_key::<String>()? {
                    if matches!(key.as_str(), "shop" | "objectId" | "executables") {
                        game.insert(key, map.next_value()?);
                    } else {
                        map.next_value::<IgnoredAny>()?;
                    }
                }
                Ok(Named(Value::Object(game)))
            }
        }

        deserializer.deserialize_map(Fields)
    }
}

/// Signed in, the names come with the library: don't ask for them while the
/// first sync runs.
pub fn is_waiting_for_library(api: &HydraApi) -> bool {
    api.is_logged_in()
        && with_store(|store| {
            !store.has_library
                && store.first_wait.get_or_insert_with(Instant::now).elapsed() < LIBRARY_WAIT
        })
}

fn is_steam_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= MAX_OBJECT_ID_LENGTH && id.bytes().all(|b| b.is_ascii_digit())
}

/// Asks the API for the names of the Steam games it wasn't asked about yet.
/// After a failure, waits 30s before trying again unless forced. True when
/// every game is answered.
pub fn ensure_games<'a>(
    api: &HydraApi,
    object_ids: impl IntoIterator<Item = &'a str>,
    force_retry: bool,
) -> bool {
    let missing: Vec<&str> = with_store(|store| {
        let mut seen = HashSet::new();
        object_ids
            .into_iter()
            // one id the API rejects would fail the whole request
            .filter(|id| is_steam_id(id))
            .filter(|id| seen.insert(*id) && !store.known.contains_key(&keys::game(SHOP, id)))
            .collect()
    });
    if missing.is_empty() {
        return true;
    }
    if !force_retry
        && with_store(|store| store.retry_after).is_some_and(|retry| Instant::now() < retry)
    {
        return false;
    }
    for ids in missing.chunks(MAX_GAMES_PER_REQUEST) {
        let games: Vec<Value> = ids
            .iter()
            .map(|id| json!({ "shop": SHOP, "objectId": id }))
            .collect();
        match api.post(
            "/catalogue/executables",
            &json!({ "games": games }),
            Options::public(),
        ) {
            Ok(Value::Array(answer)) => with_store(|store| remember(store, &answer)),
            Ok(_) => log::error!("Failed to load game executables: unexpected answer"),
            Err(e) => log::error!("Failed to load game executables: {e}"),
        }
    }
    with_store(|store| {
        let answered = missing
            .iter()
            .all(|id| store.known.contains_key(&keys::game(SHOP, id)));
        store.retry_after = (!answered).then(|| Instant::now() + RETRY_DELAY);
        answered
    })
}

/// The game's known executables, from the names loaded so far.
pub fn for_game(shop: &str, object_id: &str) -> Option<Vec<Known>> {
    with_store(|store| {
        store
            .known
            .get(&keys::game(shop, object_id))
            .filter(|known| !known.is_empty())
            .cloned()
    })
}

/// The lowercase file names of the game's known executables, from the names
/// loaded so far.
pub fn file_names(shop: &str, object_id: &str) -> Vec<String> {
    with_store(|store| {
        store
            .known
            .get(&keys::game(shop, object_id))
            .map(|known| known.iter().map(|known| known.exe.clone()).collect())
            .unwrap_or_default()
    })
}

/// `for_game`, asking the API first.
pub fn fetch_game(api: &HydraApi, shop: &str, object_id: &str) -> Option<Vec<Known>> {
    if shop == SHOP {
        ensure_games(api, [object_id], false);
    }
    for_game(shop, object_id)
}

/// A redistributables folder (`_CommonRedist`, `DirectX`, ...).
pub fn is_redistributable_directory(name: &str) -> bool {
    REDIST_DIRECTORIES.contains(&name.to_lowercase().as_str())
}

// ---- Ranking the candidates

const REDIST_DIRECTORIES: &[&str] = &[
    "_commonredist",
    "commonredist",
    "steamworks shared",
    "redist",
    "redists",
    "_redist",
    "directx",
    "dotnet",
    "dotnetfx",
    "vcredist",
    "openal",
    "physx",
    "prerequisites",
    "prereq",
];
const REDIST_FILE_PREFIXES: &[&str] = &[
    "vcredist",
    "vc_redist",
    "dotnetfx",
    "dxsetup",
    "dxwebsetup",
    "directx",
    "oalinst",
    "xnafx",
    "physx",
    "ue3redist",
];
const SHARED_INSTALLER_PREFIXES: &[&str] = &[
    "uplayinstaller",
    "pbsvc",
    "pbsetup",
    "setup_battleye",
    "beservice",
    "social-club-setup",
    "easyanticheat",
    "dauservicesetup",
];
const SHARED_RUNTIME_FILES: &[&str] = &[
    "unitycrashhandler32.exe",
    "unitycrashhandler64.exe",
    "crashreportclient.exe",
    "crashpad_handler.exe",
    "unrealcefsubprocess.exe",
    "epicwebhelper.exe",
    "start_protected_game.exe",
    "javaw.exe",
    "java.exe",
    "dotnet.exe",
    "setup.exe",
];

fn parts(value: &str) -> impl DoubleEndedIterator<Item = &str> {
    value.split(['\\', '/']).filter(|s| !s.is_empty())
}

fn lowercase(value: &str) -> Cow<'_, str> {
    if value
        .bytes()
        .all(|b| b.is_ascii() && !b.is_ascii_uppercase())
    {
        Cow::Borrowed(value)
    } else {
        Cow::Owned(value.to_lowercase())
    }
}

fn segments(value: &str) -> Vec<String> {
    parts(&value.to_lowercase()).map(str::to_string).collect()
}

fn basename(path: &str) -> Option<Cow<'_, str>> {
    parts(path).next_back().map(lowercase)
}

/// A redistributable installer's file name, including `ue[345]prereqsetup`.
fn is_redist_file(name: &str) -> bool {
    REDIST_FILE_PREFIXES.iter().any(|p| name.starts_with(p))
        || (name.len() > 3
            && name.starts_with("ue")
            && matches!(name.as_bytes()[2], b'3' | b'4' | b'5')
            && name[3..].starts_with("prereqsetup"))
}

/// A redistributable or third-party installer (anti-cheat, launchers), or a
/// file in a redistributables folder.
pub fn is_third_party_installer_path(path: &str) -> bool {
    let path = lowercase(path);
    let mut segs = parts(&path);
    let name = segs.next_back().unwrap_or_default();
    is_redist_file(name)
        || SHARED_INSTALLER_PREFIXES
            .iter()
            .any(|p| name.starts_with(p))
        || segs.any(|s| REDIST_DIRECTORIES.contains(&s))
}

/// [`is_third_party_installer_path`], or a shared runtime file (crash
/// handlers, Java, `setup.exe`, ...).
pub fn is_redistributable_path(path: &str) -> bool {
    is_third_party_installer_path(path)
        || basename(path).is_some_and(|b| SHARED_RUNTIME_FILES.contains(&b.as_ref()))
}

fn directory_of(path: &str) -> Vec<String> {
    let mut segs = segments(path);
    segs.pop();
    segs
}

fn is_directly_in(path: &str, directory: &[String]) -> bool {
    let mut segs = parts(path);
    segs.next_back();
    segs.map(lowercase).eq(directory.iter().map(String::as_str))
}

fn ends_with_segments(path: &str, suffix: &str) -> bool {
    let p = segments(path);
    let s = segments(suffix);
    s.len() <= p.len() && p[p.len() - s.len()..] == s[..]
}

fn is_nested_copy_of(path: &str, other: &str) -> bool {
    if path == other {
        return false;
    }
    let p = segments(path);
    let o = segments(other);
    o.len() < p.len() && p[p.len() - o.len()..] == o[..]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Installation,
    Library,
}

/// The relative path of the game's executable among `files`, or None when
/// nothing (or a tie) matches.
pub fn rank<F: AsRef<str>>(files: &[F], executables: &[Known], scope: Scope) -> Option<String> {
    if scope == Scope::Library {
        return rank_across_installations(files, executables);
    }
    let mut indexes: HashMap<String, usize> = HashMap::new();
    for (i, e) in executables.iter().enumerate() {
        indexes.entry(e.exe.to_lowercase()).or_insert(i);
    }
    let candidates: Vec<&str> = files
        .iter()
        .map(AsRef::as_ref)
        .filter(|f| {
            basename(f).is_some_and(|b| indexes.contains_key(b.as_ref()))
                && !is_redistributable_path(f)
        })
        .collect();
    if candidates.len() <= 1 {
        return candidates.first().map(|s| s.to_string());
    }
    let suffixes: Vec<&str> = executables
        .iter()
        .map(|e| e.name.as_str())
        .filter(|n| segments(n).len() > 1)
        .collect();
    let preferred: Vec<&str> = candidates
        .iter()
        .copied()
        .filter(|c| suffixes.iter().any(|s| ends_with_segments(c, s)))
        .collect();
    let pool = if preferred.is_empty() {
        candidates
    } else {
        preferred
    };
    if pool.len() == 1 {
        return Some(pool[0].to_string());
    }
    let originals: Vec<&str> = pool
        .iter()
        .copied()
        .filter(|c| !pool.iter().any(|o| is_nested_copy_of(c, o)))
        .collect();
    let remaining = if originals.is_empty() {
        pool
    } else {
        originals
    };
    if remaining.len() == 1 {
        return Some(remaining[0].to_string());
    }
    let mut counts: HashMap<Cow<str>, usize> = HashMap::new();
    for f in files {
        if let Some(b) = basename(f.as_ref()) {
            *counts.entry(b).or_default() += 1;
        }
    }
    let unshared_siblings = |path: &str| {
        let dir = directory_of(path);
        files
            .iter()
            .map(AsRef::as_ref)
            .filter(|f| {
                is_directly_in(f, &dir) && basename(f).is_some_and(|b| counts.get(&b) == Some(&1))
            })
            .count() as i64
    };
    let score = |path: &str| -> [i64; 3] {
        [
            -unshared_siblings(path),
            segments(path).len() as i64,
            basename(path)
                .and_then(|b| indexes.get(b.as_ref()).copied())
                .map_or(i64::MAX, |i| i as i64),
        ]
    };
    let mut ranked: Vec<(&str, [i64; 3])> = remaining.iter().map(|p| (*p, score(p))).collect();
    ranked.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(b.0)));
    if ranked[0].1 == ranked[1].1 {
        return None;
    }
    Some(ranked[0].0.to_string())
}

fn installation_of(path: &str) -> Cow<'_, str> {
    let mut segs = parts(path);
    match (segs.next(), segs.next()) {
        (Some(first), Some(_)) => lowercase(first),
        _ => Cow::Borrowed(""),
    }
}

fn strip_installation<'a>(path: &'a str, installation: &str) -> &'a str {
    if installation.is_empty() {
        return path;
    }
    match path.find(['\\', '/']) {
        Some(i) => &path[i + 1..],
        None => path,
    }
}

fn rank_across_installations<F: AsRef<str>>(files: &[F], executables: &[Known]) -> Option<String> {
    let names: HashSet<String> = executables.iter().map(|e| e.exe.to_lowercase()).collect();
    let candidates: Vec<&str> = files
        .iter()
        .map(AsRef::as_ref)
        .filter(|f| {
            basename(f).is_some_and(|b| names.contains(b.as_ref())) && !is_redistributable_path(f)
        })
        .collect();
    if candidates.is_empty() {
        return None;
    }
    let suffixes: Vec<&str> = executables
        .iter()
        .map(|e| e.name.as_str())
        .filter(|n| segments(n).len() > 1)
        .collect();
    let named: HashSet<Cow<str>> = candidates
        .iter()
        .filter(|c| suffixes.iter().any(|s| ends_with_segments(c, s)))
        .map(|c| installation_of(c))
        .collect();
    let installations: HashSet<Cow<str>> = if named.len() == 1 {
        named
    } else {
        candidates.iter().map(|c| installation_of(c)).collect()
    };
    if installations.len() != 1 {
        return None;
    }
    let installation = installations.into_iter().next().unwrap_or_default();
    let within = || {
        files
            .iter()
            .map(AsRef::as_ref)
            .filter(|f| installation_of(f) == installation)
    };
    let scoped: Vec<&str> = within()
        .map(|f| strip_installation(f, &installation))
        .collect();
    let matched = rank(&scoped, executables, Scope::Installation)?;
    within()
        .find(|f| strip_installation(f, &installation) == matched)
        .map(str::to_string)
}

// ---- Searching a folder

fn walk(root: &Path, dir: &Path, depth_left: Option<usize>, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_file() {
            if let Ok(relative) = path.strip_prefix(root) {
                out.push(relative.to_string_lossy().into_owned());
            }
        } else if kind.is_dir() && depth_left != Some(0) {
            walk(root, &path, depth_left.map(|d| d - 1), out);
        }
    }
}

/// The game's executable in `folder` and its subfolders (down to
/// `max_depth`).
pub fn find_in_folder(
    folder: &Path,
    executables: &[Known],
    scope: Scope,
    max_depth: Option<usize>,
) -> Option<PathBuf> {
    if executables.is_empty() || !folder.is_dir() {
        return None;
    }
    let mut files = Vec::new();
    walk(folder, folder, max_depth, &mut files);
    rank(&files, executables, scope).map(|relative| folder.join(relative))
}

/// `find_in_folder` for a folder that may be another game's.
pub fn find_in_unknown_folder(
    folder: &Path,
    executables: &[Known],
    title: &str,
    scope: Scope,
    max_depth: Option<usize>,
) -> Option<PathBuf> {
    if executables.is_empty() || !folder.is_dir() {
        return None;
    }
    let mut files = Vec::new();
    walk(folder, folder, max_depth, &mut files);
    files.retain(|file| may_be_own(&folder.join(file).to_string_lossy(), executables, title));
    rank(&files, executables, scope).map(|relative| folder.join(relative))
}

/// When the game has no executable yet, look for a known one in
/// `<downloadPath>/<folderName>` and save it. Returns the bound path.
pub fn search_and_bind(db: &Db, api: &HydraApi, shop: &str, object_id: &str) -> Option<String> {
    let key = format!("{shop}:{object_id}");
    let download: Value = db.get_in(keys::DOWNLOADS, &key)?;
    let game: Value = db.get_in(keys::GAMES, &key)?;
    if let Some(existing) = game
        .get("executablePath")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        return Some(existing.to_string());
    }
    let executables = fetch_game(api, shop, object_id)?;
    let folder_name = download
        .get("folderName")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())?;
    let download_path = download
        .get("downloadPath")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let folder = Path::new(download_path).join(folder_name);
    let found = find_in_folder(&folder, &executables, Scope::Installation, None)?;
    bind(db, &key, &found.to_string_lossy())
}

type BoundHook = Box<dyn Fn(&str, &serde_json::Map<String, Value>) + Send + Sync>;

static ON_BOUND: std::sync::OnceLock<BoundHook> = std::sync::OnceLock::new();

/// What [`bind`] starts after it set a path (the app's automatic cloud save
/// sync, achievement metadata export and the desktop / Start Menu
/// shortcuts): called with the game's key and updated record on the binding
/// thread; spawn longer work.
pub fn set_on_bound(hook: impl Fn(&str, &serde_json::Map<String, Value>) + Send + Sync + 'static) {
    let _ = ON_BOUND.set(Box::new(hook));
}

/// Sets `executablePath` unless one appeared meanwhile.
pub fn bind(db: &Db, key: &str, executable: &str) -> Option<String> {
    let mut bound = None;
    let updated = library_actions::update_game_record(db, key, |game| {
        if game
            .get("executablePath")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.is_empty())
        {
            return;
        }
        game.insert("executablePath".into(), json!(executable));
        game.insert(
            "executablePathUpdatedAt".into(),
            json!(library_actions::now_iso()),
        );
        bound = Some(executable.to_string());
    })
    .ok()
    .flatten()?;
    if bound.is_some() {
        log::info!("[GameFilesManager] Auto-detected executable for {key}: {executable}");
        if let Some(hook) = ON_BOUND.get() {
            hook(key, &updated);
        }
        return bound;
    }
    updated
        .get("executablePath")
        .and_then(Value::as_str)
        .map(str::to_string)
}
