//! The process watcher: every 2 seconds, match library games' executables
//! against the running processes; count playtime while they run, save it
//! locally every tick and send it to the API every 3 minutes and when the
//! game closes.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use hydra_core::api::{HydraApi, Options};
use hydra_core::executables;
use hydra_core::game_requests::{self, AuthScope};
use hydra_core::library_actions;
use hydra_db::{Db, SublevelCache, keys};
use serde_json::{Map, Value, json};

use crate::handoff;
use crate::linux_match::{self, LinuxProcess};
use crate::overlay::model::Anchor;
use crate::{processes, wine};

/// How often the watcher looks at the running processes.
pub const INTERVAL_MS: u64 = 2_000;
/// Ticks between playtime uploads: 3 minutes.
const TICKS_TO_UPDATE_API: u64 = 3 * 60 * 1000 / INTERVAL_MS;

/// A running game's playtime session.
#[derive(Clone, Copy, Debug)]
struct Session {
    first_tick: Instant,
    /// When the game's first program started (seconds since the Unix epoch).
    started_at: u64,
    last_tick: Instant,
    last_sync_tick: Instant,
    count_hydra_playtime: bool,
    /// Sync with Steam on exit: a Steam import launched from its Steam
    /// install.
    sync_steam_on_exit: bool,
}

/// What happens when a Steam import opens and exits, from the app.
pub trait SteamSessions: Send + Sync {
    /// Cancels a pending exit sync, looks up the active import and picks
    /// the session's playtime policy: (count Hydra playtime, sync Steam on
    /// exit). Called on the watcher's thread; may block briefly.
    fn on_open(&self, key: &str, game: &Map<String, Value>, matched: &str) -> (bool, bool);
    /// Schedules the Steam sync after the game exits.
    fn on_exit(&self, key: &str, game: &Map<String, Value>);
}

static STEAM_SESSIONS: std::sync::OnceLock<Arc<dyn SteamSessions>> = std::sync::OnceLock::new();

pub fn set_steam_sessions(hooks: Arc<dyn SteamSessions>) {
    let _ = STEAM_SESSIONS.set(hooks);
}

/// A running game, as the app's windows get it.
#[derive(Clone, Debug, PartialEq)]
pub struct Running {
    pub id: String,
    pub session_millis: u64,
    /// The base game runs as this port.
    pub recompilation_slug: Option<String>,
}

/// Launches that own their process proof (managed Epic sessions): the app
/// installs one; the watcher asks it about games it knows before using the
/// generic executable match.
pub trait ManagedLaunches: Send + Sync {
    /// `None` when the game has no managed
    /// session; else (complete, the verified game executable).
    fn process_match(
        &self,
        key: &str,
        processes: &[processes::ProcessInfo],
    ) -> Option<(bool, Option<String>)>;
    /// A managed game was detected: `Some(count Hydra playtime)`, per the
    /// Epic playtime policy.
    fn on_open(&self, key: &str, game: &Map<String, Value>, matched: &str) -> Option<bool>;
    /// A managed game closed (the Epic exit sync is scheduled).
    fn on_close(&self, key: &str, game: &Map<String, Value>);
}

static MANAGED: std::sync::OnceLock<Arc<dyn ManagedLaunches>> = std::sync::OnceLock::new();

pub fn set_managed_launches(hooks: Arc<dyn ManagedLaunches>) {
    let _ = MANAGED.set(hooks);
}

static LAUNCHED_PIDS: Mutex<Option<HashMap<String, u32>>> = Mutex::new(None);

/// Emulator and recompilation sessions: games Hydra started itself and
/// follows through their child process instead of matching executables.
/// Keyed by the session's own key (the game key for emulators,
/// `objectId/slug` for recompilations).
struct External {
    game_key: String,
    started: Instant,
    recompilation_slug: Option<String>,
}

static EXTERNAL: Mutex<Vec<(String, External)>> = Mutex::new(Vec::new());

/// An emulator or recompilation session started.
pub fn set_external_running(session_key: &str, game_key: &str, recompilation_slug: Option<&str>) {
    let mut external = EXTERNAL.lock().unwrap_or_else(|e| e.into_inner());
    external.retain(|(k, _)| k != session_key);
    external.push((
        session_key.to_string(),
        External {
            game_key: game_key.to_string(),
            started: Instant::now(),
            recompilation_slug: recompilation_slug.map(str::to_string),
        },
    ));
}

/// An emulator or recompilation session ended.
pub fn clear_external_running(session_key: &str) {
    EXTERNAL
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain(|(k, _)| k != session_key);
}

/// Whether an emulator or recompilation session runs this game.
pub fn is_external_running(game_key: &str) -> bool {
    EXTERNAL
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .any(|(_, e)| e.game_key == game_key)
}

fn external_running(now: Instant) -> Vec<Running> {
    EXTERNAL
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .map(|(_, e)| Running {
            id: e.game_key.clone(),
            session_millis: now.duration_since(e.started).as_millis() as u64,
            recompilation_slug: e.recompilation_slug.clone(),
        })
        .collect()
}

/// A game session started or ended (the automatic cloud saves run at these
/// points).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lifecycle {
    Opened,
    Closed,
}

type LifecycleHook = Box<dyn Fn(Lifecycle, &str, &Map<String, Value>) + Send + Sync>;

static LIFECYCLE_HOOKS: Mutex<Vec<Arc<LifecycleHook>>> = Mutex::new(Vec::new());

/// Called on the watcher thread when a game opens or closes, with its key
/// ("shop:objectId") and record. Hooks must not block; spawn work instead.
pub fn add_lifecycle_hook(
    hook: impl Fn(Lifecycle, &str, &Map<String, Value>) + Send + Sync + 'static,
) {
    LIFECYCLE_HOOKS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(Arc::new(Box::new(hook)));
}

fn run_lifecycle_hooks(event: Lifecycle, key: &str, game: &Map<String, Value>) {
    let hooks = LIFECYCLE_HOOKS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    for hook in hooks {
        hook(event, key, game);
    }
}

/// Remembers the pid Hydra started the game with.
pub fn remember_launched_pid(key: &str, pid: u32) {
    LAUNCHED_PIDS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(HashMap::new)
        .insert(key.to_string(), pid);
}

/// The pid Hydra started the game with.
pub fn launched_pid(key: &str) -> Option<u32> {
    LAUNCHED_PIDS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|map| map.get(key).copied())
}

/// Forgets the pid Hydra started the game with.
pub fn forget_launched_pid(key: &str) {
    if let Some(map) = LAUNCHED_PIDS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_mut()
    {
        map.remove(key);
    }
}

static RUNNING_PROGRAMS: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

fn set_running_program(key: &str, program: &str) {
    RUNNING_PROGRAMS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(HashMap::new)
        .insert(key.to_string(), program.to_string());
}

/// The program a running game runs as: one of its own executables, or the one
/// its launcher started.
pub fn running_program(key: &str) -> Option<String> {
    RUNNING_PROGRAMS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|programs| programs.get(key).cloned())
}

fn forget_running_program(key: &str) {
    if let Some(programs) = RUNNING_PROGRAMS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_mut()
    {
        programs.remove(key);
    }
}

const MATCHED_FIELDS: [&str; 10] = [
    "shop",
    "objectId",
    "title",
    "isDeleted",
    "executablePath",
    "trackingExecutablePaths",
    "winePrefixPath",
    "hasActiveSteamImport",
    "hasActiveEpicImport",
    crate::achievement_hook::ENABLED_FIELD,
];

fn matched_fields(mut game: Map<String, Value>) -> Map<String, Value> {
    MATCHED_FIELDS
        .into_iter()
        .filter_map(|field| {
            let value = game.remove(field).filter(|value| !value.is_null())?;
            Some((field.to_string(), value))
        })
        .collect()
}

#[derive(PartialEq)]
struct PathSearch {
    games: Option<u64>,
    executables: u64,
    processes: HashMap<String, HashSet<String>>,
    wine_prefixes: HashMap<String, String>,
}

struct LastSearch {
    search: PathSearch,
    list: Arc<[processes::ProcessInfo]>,
    found_nothing: bool,
}

pub struct Watcher {
    db: Arc<Db>,
    games: Mutex<SublevelCache<Map<String, Value>>>,
    last_search: Mutex<Option<LastSearch>>,
    named_games: Mutex<Option<u64>>,
    api: Option<Arc<HydraApi>>,
    sessions: Arc<Mutex<HashMap<String, Session>>>,
    tick: Mutex<u64>,
    last_broadcast_was_empty: Mutex<bool>,
    /// Called with the running games; repeated empty broadcasts are suppressed.
    listener: Box<dyn Fn(Vec<Running>) + Send + Sync>,
}

fn str_field<'a>(game: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    game.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

/// The executables the user added next to the game's own.
fn tracking_paths(game: &Map<String, Value>) -> impl Iterator<Item = &str> {
    game.get("trackingExecutablePaths")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|path| !path.is_empty())
}

/// Whether the program at `path` is another library game's: one of its
/// executables, or what it runs as. A second entry for the same executable is
/// the same game.
fn is_another_game(
    library: &BTreeMap<String, Map<String, Value>>,
    key: &str,
    executable: &str,
    path: &str,
) -> bool {
    library.iter().any(|(other, game)| {
        let own = str_field(game, "executablePath");
        other != key
            && game.get("isDeleted").and_then(Value::as_bool) == Some(false)
            && !own.is_some_and(|own| crate::same_path(own, executable))
            && (own
                .into_iter()
                .chain(tracking_paths(game))
                .any(|own| crate::same_path(own, path))
                || running_program(other).is_some_and(|program| crate::same_path(&program, path)))
    })
}

fn now_iso() -> String {
    library_actions::now_iso()
}

impl Watcher {
    pub fn new(
        db: Arc<Db>,
        api: Option<Arc<HydraApi>>,
        listener: Box<dyn Fn(Vec<Running>) + Send + Sync>,
    ) -> Arc<Watcher> {
        Arc::new(Watcher {
            db,
            games: Mutex::new(SublevelCache::new(keys::GAMES)),
            last_search: Mutex::new(None),
            named_games: Mutex::new(None),
            api,
            sessions: Arc::new(Mutex::new(HashMap::new())),
            tick: Mutex::new(1),
            last_broadcast_was_empty: Mutex::new(false),
            listener,
        })
    }

    pub fn spawn(self: &Arc<Self>) {
        let this = self.clone();
        std::thread::Builder::new()
            .name("process-watcher".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(std::time::Duration::from_millis(INTERVAL_MS));
                    this.watch();
                    hydra_core::achievement_wake::set_running(this.session_keys());
                }
            })
            .expect("process watcher");
    }

    /// Tracked games, then emulator and recompilation sessions.
    pub fn running(&self) -> Vec<Running> {
        let now = Instant::now();
        let mut running: Vec<Running> = self
            .sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .map(|(id, s)| Running {
                id: id.clone(),
                session_millis: now.duration_since(s.first_tick).as_millis() as u64,
                recompilation_slug: None,
            })
            .collect();
        running.extend(external_running(now));
        running
    }

    /// Send the running games now; a repeated empty state is suppressed.
    pub fn notify(&self) {
        // Deliberately held across running() and the listener: it keeps tick
        // and refresh broadcasts ordered, and the listener only queues
        // ui_thread::invoke without calling back into the watcher.
        let mut last_empty = self
            .last_broadcast_was_empty
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let running = self.running();
        let empty = running.is_empty();
        if empty && *last_empty {
            return;
        }
        *last_empty = empty;
        (self.listener)(running);
    }

    fn session_keys(&self) -> std::collections::HashSet<String> {
        self.sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .keys()
            .cloned()
            .collect()
    }

    pub fn is_running(&self, key: &str) -> bool {
        self.sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key(key)
    }

    /// A running session that wasn't counting Hydra playtime starts now.
    /// False when the game isn't running.
    pub fn enable_hydra_playtime(&self, key: &str) -> bool {
        let mut sessions = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = sessions.get_mut(key) else {
            return false;
        };
        if !session.count_hydra_playtime {
            let now = Instant::now();
            session.count_hydra_playtime = true;
            session.last_tick = now;
            session.last_sync_tick = now;
        }
        true
    }

    /// After the playtime was changed or reset, a running session counts
    /// (and syncs) only the time from now on.
    pub fn reset_hydra_playtime_ticks(&self, key: &str) {
        let mut sessions = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(session) = sessions.get_mut(key) {
            let now = Instant::now();
            session.last_tick = now;
            session.last_sync_tick = now;
        }
    }

    /// One tick: matches the games against the running processes.
    pub fn watch(&self) {
        let mut library = self
            .games
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let refreshed = library.refresh(&self.db, |_, game| Some(matched_fields(game)));
        if refreshed.is_err() {
            return;
        }
        let mut games: Vec<(&String, &Map<String, Value>)> = library
            .entries()
            .iter()
            .filter(|(key, game)| {
                game.get("isDeleted").and_then(Value::as_bool) == Some(false)
                    || self
                        .sessions
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .contains_key(*key)
            })
            .collect();
        if games.is_empty() {
            return;
        }
        let generation = library.generation();
        let mut named_games = self
            .named_games
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(api) = &self.api
            && (generation.is_none() || *named_games != generation)
            && !executables::is_waiting_for_library(api)
        {
            // Only the games to look for: the others keep their path.
            let unlocated = games.iter().filter_map(|(_, game)| {
                let is_steam = str_field(game, "shop") == Some("steam");
                (is_steam && str_field(game, "executablePath").is_none())
                    .then(|| str_field(game, "objectId"))
                    .flatten()
            });
            let is_answered = executables::ensure_games(api, unlocated, false);
            *named_games = generation.filter(|_| is_answered);
        }
        drop(named_games);
        let list = processes::shared_list();
        let revision = executables::revision();
        let mut last_search = self
            .last_search
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut found_nothing = true;
        let (search, searched) = match last_search.take() {
            Some(last)
                if last.found_nothing
                    && last.search.games == generation
                    && last.search.executables == revision
                    && Arc::ptr_eq(&last.list, &list) =>
            {
                games.retain(|(_, game)| str_field(game, "shop") == Some("epic"));
                (last.search, true)
            }
            last => {
                #[cfg(windows)]
                {
                    found_nothing =
                        !crate::achievement_hook::attach_running(&list, library.entries());
                }
                let search = PathSearch {
                    games: generation,
                    executables: revision,
                    processes: processes::process_map(&list),
                    wine_prefixes: processes::wine_prefix_map(&list),
                };
                let searched = last.is_some_and(|last| last.search == search);
                (search, searched)
            }
        };
        let mut saved = true;
        let map = &search.processes;
        let linux = cfg!(target_os = "linux");
        let programs = handoff::Programs::new(&list);
        let linux_processes = processes::linux_processes(&list);
        let by_pid: HashMap<u32, &LinuxProcess> =
            linux_processes.iter().map(|p| (p.pid, p)).collect();
        let roots = if linux { wine::Roots::current() } else { None };
        let prefs: Option<Value> = if linux {
            self.db.get(keys::USER_PREFERENCES)
        } else {
            None
        };
        for (key, game) in games {
            let Some(executable) = str_field(game, "executablePath") else {
                if !searched {
                    saved &= self.find_game_path_by_process(map, &search.wine_prefixes, key, game);
                }
                continue;
            };
            let tracking: Vec<String> = tracking_paths(game).map(str::to_string).collect();
            let lower = executable.to_lowercase();
            let is_batch = lower.ends_with(".bat") || lower.ends_with(".cmd");
            let candidates: Vec<String> = if let Some(targets) =
                crate::windows_launcher_targets(key, executable, &tracking)
            {
                targets
            } else if is_batch {
                if tracking.is_empty() {
                    vec![executable.to_string()]
                } else {
                    tracking
                }
            } else {
                std::iter::once(executable.to_string())
                    .chain(tracking)
                    .collect()
            };
            let separator = if cfg!(windows) { '\\' } else { '/' };
            // The game's effective Wine prefix, canonical-cased
            let expected_prefix = roots
                .as_ref()
                .and_then(|roots| {
                    wine::effective_prefix(
                        roots,
                        prefs.as_ref().and_then(Value::as_object),
                        str_field(game, "winePrefixPath"),
                        str_field(game, "objectId"),
                    )
                })
                .map(|p| p.to_string_lossy().to_string());
            let mut matched = candidates
                .iter()
                .find(|path| {
                    let name = path.rsplit(separator).next().unwrap_or(path).to_lowercase();
                    let known = map.get(&name);
                    let exact = known.is_some_and(|paths| {
                        if linux {
                            paths
                                .iter()
                                .any(|candidate| candidate.as_str() == path.as_str())
                        } else {
                            paths
                                .iter()
                                .any(|candidate| crate::same_path(candidate, path))
                        }
                    });
                    if exact {
                        return true;
                    }
                    if linux
                        && known.is_some_and(|paths| {
                            let canonical =
                                linux_match::PathCache::global().canonical_executable(path);
                            paths
                                .iter()
                                .any(|candidate| candidate.as_str() == canonical)
                        })
                    {
                        return true;
                    }
                    linux
                        && (linux_match::has_native_or_appimage_match(path, &linux_processes)
                            || linux_match::has_compatibility_match(
                                path,
                                expected_prefix.as_deref(),
                                &linux_processes,
                            ))
                })
                .cloned();
            if matched.is_none()
                && linux
                && linux_match::has_launched_pid_match(launched_pid(key), executable, &by_pid)
            {
                matched = Some(executable.to_string());
            }
            // Managed launches own their process proof: a filename match may be
            // another game or another invocation.
            if str_field(game, "shop") == Some("epic")
                && let Some((complete, path)) = MANAGED
                    .get()
                    .and_then(|hooks| hooks.process_match(key, &list))
            {
                matched = path;
                // Missing ancestry or a failed inspection can't prove a close.
                if matched.is_none() && !complete {
                    continue;
                }
            } else if matched.is_none() {
                matched = self.follow_launcher(key, game, executable, &programs, library.entries());
            }
            let matched = matched.as_ref();
            let tracked = self
                .sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .contains_key(key);
            if matched.is_none() && !tracked {
                continue;
            }
            found_nothing = false;
            let Some(game) = self.db.get_in::<Map<String, Value>>(keys::GAMES, key) else {
                continue;
            };
            match (matched, tracked) {
                (Some(path), true) => {
                    if running_program(key).as_ref() != Some(path) {
                        log::info!("[ProcessWatcher] {key} goes on as {path}");
                        set_running_program(key, path);
                    }
                    self.on_tick(key, &game);
                }
                (Some(path), false) => {
                    // the look that finds a program comes up to a tick late
                    let started_at = programs.started_at(path).unwrap_or_else(|| {
                        handoff::now_seconds().saturating_sub(INTERVAL_MS.div_ceil(1000))
                    });
                    self.on_open(key, &game, path, started_at);
                }
                (None, _) => self.on_close(key, &game),
            }
        }
        *last_search = saved.then_some(LastSearch {
            search,
            list,
            found_nothing,
        });
        drop(last_search);
        drop(library);
        *self.tick.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        self.notify();
    }

    /// The program a game goes on with when none of its own executables run
    /// (handoff.rs).
    fn follow_launcher(
        &self,
        key: &str,
        game: &Map<String, Value>,
        executable: &str,
        programs: &handoff::Programs<'_>,
        library: &BTreeMap<String, Map<String, Value>>,
    ) -> Option<String> {
        let shop = str_field(game, "shop").unwrap_or_default();
        let object_id = str_field(game, "objectId").unwrap_or_default();
        let session = self
            .sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(key)
            .copied()
            .map(|session| handoff::Session {
                opened: session.first_tick,
                started_at: session.started_at,
                program: running_program(key).unwrap_or_else(|| executable.to_string()),
            });
        let followed = handoff::Game {
            executable,
            known: &executables::file_names(shop, object_id),
            session,
            launched_at: handoff::recent_launch(key),
        };
        let folder = || {
            let game: Option<Map<String, Value>> = self.db.get_in(keys::GAMES, key);
            let download: Option<Map<String, Value>> = self.db.get_in(keys::DOWNLOADS, key);
            let steam = (shop == "steam")
                .then(|| {
                    hydra_core::steam_apps::install_directory_for_executable(
                        object_id,
                        executable.as_ref(),
                        &hydra_core::steam_link::SteamPaths::detect().libraries,
                    )
                })
                .flatten();
            Anchor::from_game(
                executable,
                game.as_ref(),
                download.as_ref(),
                steam.as_deref(),
                None,
                None,
            )
        };
        handoff::follow(&followed, programs, folder, |path| {
            is_another_game(library, key, executable, path)
        })
    }

    /// A game without an executable gets the path of a running process that
    /// has one of its names. A name that several games use must also be in
    /// this game's folder.
    fn find_game_path_by_process(
        &self,
        map: &HashMap<String, HashSet<String>>,
        wine_map: &HashMap<String, String>,
        key: &str,
        game: &Map<String, Value>,
    ) -> bool {
        let (Some(shop), Some(object_id)) = (str_field(game, "shop"), str_field(game, "objectId"))
        else {
            return true;
        };
        let title = str_field(game, "title").unwrap_or_default();
        let mut saved = true;
        for executable in executables::for_game(shop, object_id).unwrap_or_default() {
            let lower = executable.exe.to_lowercase();
            let without_extension = lower.strip_suffix(".exe").unwrap_or(&lower).to_string();
            let Some(paths) = map
                .get(&executable.exe)
                .or_else(|| map.get(&without_extension))
            else {
                continue;
            };
            for path in paths {
                let lowered = path.to_lowercase();
                if !(lowered.ends_with(&executable.name) || lowered.ends_with(&without_extension))
                    || !executable.is_at(path, title)
                {
                    continue;
                }
                let updated = library_actions::update_game_record(&self.db, key, |game| {
                    if game.get("executablePath").and_then(Value::as_str) != Some(path.as_str()) {
                        game.insert("executablePath".into(), json!(path));
                        game.insert("executablePathUpdatedAt".into(), json!(now_iso()));
                    }
                    // A Proton game: its prefix is Steam's compatdata folder.
                    if cfg!(target_os = "linux")
                        && let Some(prefix) = wine_map.get(path)
                    {
                        game.insert("winePrefixPath".into(), json!(prefix));
                    }
                });
                match updated {
                    Ok(Some(_)) => log::info!("Set game path {key} {path}"),
                    Ok(None) => {}
                    Err(_) => saved = false,
                }
            }
        }
        saved
    }

    fn on_open(&self, key: &str, game: &Map<String, Value>, matched: &str, started_at: u64) {
        let scope = PlaytimeScope::capture(self.api.as_deref(), key);
        let now = Instant::now();
        // TODO(launch): the Epic playtime policy for unmanaged Epic games.
        let mut count_hydra_playtime = MANAGED
            .get()
            .and_then(|hooks| hooks.on_open(key, game, matched))
            .unwrap_or(true);
        let mut sync_steam_on_exit = false;
        if str_field(game, "shop") == Some("steam")
            && let Some(steam) = STEAM_SESSIONS.get()
        {
            (count_hydra_playtime, sync_steam_on_exit) = steam.on_open(key, game, matched);
        }
        self.sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(
                key.to_string(),
                Session {
                    first_tick: now,
                    started_at,
                    last_tick: now,
                    last_sync_tick: now,
                    count_hydra_playtime,
                    sync_steam_on_exit,
                },
            );
        set_running_program(key, matched);
        log::info!("[ProcessWatcher] {key} opened ({matched})");
        // The launcher window, hiding to the tray (`hideToTrayOnGameStart`),
        // the achievement files and screenshots follow in the app
        // (services/games.rs on_running).
        if str_field(game, "shop") == Some("custom") {
            return;
        }
        // The automatic cloud save on open (only for games the API knows).
        if game.get("remoteId").is_some_and(|v| !v.is_null()) {
            run_lifecycle_hooks(Lifecycle::Opened, key, game);
        }
        let (db, api, key, game) = (
            self.db.clone(),
            self.api.clone(),
            key.to_string(),
            game.clone(),
        );
        std::thread::spawn(move || {
            let Some(api) = api else { return };
            if game.get("remoteId").is_some_and(|v| !v.is_null()) {
                let delta = game
                    .get("unsyncedDeltaPlayTimeInMilliseconds")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0);
                if track_playtime_in(&db, &api, &game, delta, &now_iso(), scope).is_ok() {
                    persist_playtime(&db, Some(&api), &key, scope, None, |g| {
                        g.insert("unsyncedDeltaPlayTimeInMilliseconds".into(), json!(0));
                    });
                }
            } else {
                let mut payload = game.clone();
                payload.insert("lastTimePlayed".into(), json!(now_iso()));
                if !hydra_core::test_mode::skip("watcher: POST /profile/games") {
                    let _ =
                        library_actions::create_game_in(&db, &api, &payload, scope.account(&api));
                }
            }
        });
    }

    /// The deltas since the last tick and the last API sync.
    fn deltas(&self, key: &str, now: Instant, pending: f64) -> Option<(f64, f64, Session)> {
        let sessions = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        let s = *sessions.get(key)?;
        let local = if s.count_hydra_playtime {
            now.duration_since(s.last_tick).as_millis() as f64
        } else {
            0.0
        };
        let sync = if s.count_hydra_playtime {
            now.duration_since(s.last_sync_tick).as_millis() as f64
        } else {
            0.0
        } + pending;
        Some((local, sync, s))
    }

    fn on_tick(&self, key: &str, game: &Map<String, Value>) {
        let scope = PlaytimeScope::capture(self.api.as_deref(), key);
        let now = Instant::now();
        let pending = game
            .get("unsyncedDeltaPlayTimeInMilliseconds")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        let Some((delta, delta_to_sync, session)) = self.deltas(key, now, pending) else {
            return;
        };
        let last_played = now_iso();
        persist_playtime(
            &self.db,
            self.api.as_deref(),
            key,
            scope,
            Some(delta),
            |g| {
                g.insert("lastTimePlayed".into(), json!(last_played));
            },
        );
        if let Some(s) = self
            .sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_mut(key)
        {
            s.last_tick = now;
        }
        let tick = *self.tick.lock().unwrap_or_else(|e| e.into_inner());
        if tick % TICKS_TO_UPDATE_API != 0 || str_field(game, "shop") == Some("custom") {
            return;
        }
        let (db, api, key, game) = (
            self.db.clone(),
            self.api.clone(),
            key.to_string(),
            game.clone(),
        );
        let first_tick = session.first_tick;
        let sessions = self.sessions.clone();
        std::thread::spawn(move || {
            let Some(api) = api else { return };
            let ok = if game.get("remoteId").is_some_and(|v| !v.is_null()) {
                let last = str_field(&game, "lastTimePlayed")
                    .map(str::to_string)
                    .unwrap_or_else(now_iso);
                track_playtime_in(&db, &api, &game, delta_to_sync, &last, scope).is_ok()
            } else {
                !hydra_core::test_mode::skip("watcher: POST /profile/games")
                    && library_actions::create_game_in(&db, &api, &game, scope.account(&api))
                        .is_ok()
            };
            if ok {
                notify_synced(Synced::Playtime);
            }
            persist_playtime(&db, Some(&api), &key, scope, None, |g| {
                g.insert(
                    "unsyncedDeltaPlayTimeInMilliseconds".into(),
                    json!(if ok { 0.0 } else { delta_to_sync }),
                );
            });
            // a manual change meanwhile restarted the session's count
            if library_actions::hydra_playtime_revision(Some(&key)) != scope.revision {
                return;
            }
            if let Some(s) = sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get_mut(&key)
                && s.first_tick == first_tick
            {
                s.last_sync_tick = now;
            }
        });
    }

    fn on_close(&self, key: &str, game: &Map<String, Value>) {
        let scope = PlaytimeScope::capture(self.api.as_deref(), key);
        let now = Instant::now();
        let pending = game
            .get("unsyncedDeltaPlayTimeInMilliseconds")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        let Some((delta, delta_to_sync, session)) = self.deltas(key, now, pending) else {
            return;
        };
        self.sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(key);
        forget_launched_pid(key);
        forget_running_program(key);
        handoff::forget_launch(key);
        crate::power_save::mark_game_closed(key);
        if let Some(hooks) = MANAGED.get() {
            hooks.on_close(key, game);
        }
        // The Steam sync after exit, for Steam imports launched from Steam
        if session.sync_steam_on_exit
            && str_field(game, "shop") == Some("steam")
            && let Some(steam) = STEAM_SESSIONS.get()
        {
            steam.on_exit(key, game);
        }
        log::info!("[ProcessWatcher] {key} closed (+{:.0}s)", delta / 1000.0);
        let last_played = now_iso();
        persist_playtime(
            &self.db,
            self.api.as_deref(),
            key,
            scope,
            Some(delta),
            |g| {
                g.insert("lastTimePlayed".into(), json!(last_played));
            },
        );
        if str_field(game, "shop") == Some("custom") {
            hydra_core::custom_games_sync::changed("custom");
            run_lifecycle_hooks(Lifecycle::Closed, key, game);
            return;
        }
        // The automatic cloud save on close
        run_lifecycle_hooks(Lifecycle::Closed, key, game);
        // TODO(launch): the Epic exit sync of unmanaged games, screenshots.
        let (db, api, key, game) = (
            self.db.clone(),
            self.api.clone(),
            key.to_string(),
            game.clone(),
        );
        track_close_sync(std::thread::spawn(move || {
            let Some(api) = api else { return };
            if game.get("remoteId").is_some_and(|v| !v.is_null()) {
                let ok =
                    track_playtime_in(&db, &api, &game, delta_to_sync, &last_played, scope).is_ok();
                if ok {
                    notify_synced(Synced::Session);
                }
                persist_playtime(&db, Some(&api), &key, scope, None, |g| {
                    g.insert(
                        "unsyncedDeltaPlayTimeInMilliseconds".into(),
                        json!(if ok { 0.0 } else { delta_to_sync }),
                    );
                });
            } else if !hydra_core::test_mode::skip("watcher: POST /profile/games") {
                let _ = library_actions::create_game_in(&db, &api, &game, scope.account(&api));
            }
        }));
    }

    /// Before quitting: closes every running session as if its game had
    /// exited (playtime saved locally, then sent to the API), and waits up
    /// to `timeout` for those uploads.
    pub fn close_all_for_quit(&self, timeout: std::time::Duration) {
        let running: Vec<String> = self
            .sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .keys()
            .cloned()
            .collect();
        for key in running {
            if let Some(Value::Object(game)) = self.db.get_in::<Value>(keys::GAMES, &key) {
                self.on_close(&key, &game);
            }
        }
        let deadline = Instant::now() + timeout;
        let pending = std::mem::take(&mut *CLOSE_SYNCS.lock().unwrap_or_else(|e| e.into_inner()));
        for handle in pending {
            while !handle.is_finished() && Instant::now() < deadline {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }
    }
}

/// What a playtime upload tells the app's windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Synced {
    /// A closed game's session reached the API
    Session,
    /// A running game's periodic upload did
    Playtime,
}

type SyncListener = Box<dyn Fn(Synced) + Send + Sync>;
static SYNC_LISTENERS: Mutex<Vec<SyncListener>> = Mutex::new(Vec::new());

/// Hear every session and periodic playtime sync (on worker threads).
pub fn on_synced(listener: impl Fn(Synced) + Send + Sync + 'static) {
    SYNC_LISTENERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(Box::new(listener));
}

/// Tells every listener about a sync; the emulator and recompilation
/// sessions send it too.
pub fn notify_synced(kind: Synced) {
    for listener in SYNC_LISTENERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
    {
        listener(kind);
    }
}

/// The playtime uploads started by closed games, so quitting can wait for them.
static CLOSE_SYNCS: Mutex<Vec<std::thread::JoinHandle<()>>> = Mutex::new(Vec::new());

fn track_close_sync(handle: std::thread::JoinHandle<()>) {
    let mut syncs = CLOSE_SYNCS.lock().unwrap_or_else(|e| e.into_inner());
    syncs.retain(|h| !h.is_finished());
    syncs.push(handle);
}

/// A playtime write without the guards of [`persist_playtime`] (the
/// emulator sessions' local writes).
pub fn persist(db: &Db, key: &str, update: impl FnOnce(&mut Map<String, Value>)) {
    let _ = library_actions::update_game_record(db, key, update);
}

/// What a playtime write was asked for: the account and the game's Hydra
/// playtime revision when the tick that asked for it started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlaytimeScope {
    /// None without an API client (nothing to compare).
    pub auth: Option<AuthScope>,
    pub revision: u64,
}

impl PlaytimeScope {
    pub fn capture(api: Option<&HydraApi>, key: &str) -> Self {
        PlaytimeScope {
            auth: api.map(AuthScope::capture),
            revision: library_actions::hydra_playtime_revision(Some(key)),
        }
    }

    /// The account for a write made with `api`.
    pub fn account(self, api: &HydraApi) -> AuthScope {
        self.auth.unwrap_or_else(|| AuthScope::capture(api))
    }

    fn account_current(self, api: Option<&HydraApi>) -> bool {
        match (self.auth, api) {
            (Some(scope), Some(api)) => scope.is_current(api),
            _ => true,
        }
    }
}

/// Writes a game's playtime. Nothing is written once the account changed or
/// the game's playtime was changed by hand since `scope` was taken. With
/// `delta`, the record's latest playtime grows by it, and an Epic import
/// played in Hydra becomes a Hydra entry.
pub fn persist_playtime(
    db: &Db,
    api: Option<&HydraApi>,
    key: &str,
    scope: PlaytimeScope,
    delta: Option<f64>,
    update: impl FnOnce(&mut Map<String, Value>),
) {
    if !scope.account_current(api) {
        return;
    }
    let _ = library_actions::update_game_record(db, key, |game| {
        if !scope.account_current(api)
            || library_actions::hydra_playtime_revision(Some(key)) != scope.revision
        {
            return;
        }
        update(game);
        if let Some(delta) = delta {
            if delta > 0.0
                && str_field(game, "shop") == Some("epic")
                && str_field(game, "source") == Some("epic")
            {
                game.insert("source".into(), json!("hydra"));
                game.insert("remoteId".into(), Value::Null);
            }
            let current = game
                .get("playTimeInMilliseconds")
                .and_then(Value::as_f64)
                .unwrap_or(0.0);
            game.insert("playTimeInMilliseconds".into(), json!(current + delta));
        }
    });
}

/// PUT /profile/games/{shop}/{objectId}, for the account and playtime
/// revision of now.
pub fn track_playtime(
    db: &Db,
    api: &HydraApi,
    game: &Map<String, Value>,
    delta_millis: f64,
    last_time_played: &str,
) -> Result<(), String> {
    let key = format!(
        "{}:{}",
        str_field(game, "shop").unwrap_or_default(),
        str_field(game, "objectId").unwrap_or_default()
    );
    let scope = PlaytimeScope::capture(Some(api), &key);
    track_playtime_in(db, api, game, delta_millis, last_time_played, scope)
}

/// The playtime upload with its guards: queued behind the game's other
/// Hydra writes (`game_requests::queue`), skipped when the playtime was
/// changed by hand since `scope` was taken, refused once the account
/// changed, sent with the 20 s timeout; a delta of a second or more claims
/// the game (`with_hydra_claim`) and marks it a Hydra entry first.
pub fn track_playtime_in(
    db: &Db,
    api: &HydraApi,
    game: &Map<String, Value>,
    delta_millis: f64,
    last_time_played: &str,
    scope: PlaytimeScope,
) -> Result<(), String> {
    if hydra_core::test_mode::skip("playtime upload (PUT /profile/games/{shop}/{id})") {
        return Err("Big Picture test run: playtime not sent".into());
    }
    let shop = str_field(game, "shop").unwrap_or_default();
    let object_id = str_field(game, "objectId").unwrap_or_default();
    if shop == "custom" {
        return Ok(());
    }
    let key = format!("{shop}:{object_id}");
    let current = || scope.account_current(Some(api));
    let task = || {
        game_requests::queue()
            .run(&[&key], current, || {
                if library_actions::hydra_playtime_revision(Some(&key)) != scope.revision {
                    return Ok(());
                }
                if delta_millis >= 1000.0 {
                    library_actions::with_write_lock(|| {
                        if !current() {
                            return Err(game_requests::ContextChanged.to_string());
                        }
                        if let Some(mut latest) = db.get_in::<Map<String, Value>>(keys::GAMES, &key)
                        {
                            latest.insert("source".into(), json!("hydra"));
                            db.put_in(keys::GAMES, &key, &latest)
                                .map_err(|e| e.to_string())?;
                        }
                        Ok(())
                    })?;
                }
                let path = format!(
                    "/profile/games/{shop}/{}",
                    hydra_core::library_sync::encode_component(object_id)
                );
                let body = json!({
                    "playTimeDeltaInSeconds": (delta_millis / 1000.0).trunc() as i64,
                    "lastTimePlayed": last_time_played,
                });
                let options = Options {
                    needs_auth: true,
                    timeout: Some(game_requests::TIMEOUT),
                };
                let send = || api.put(&path, &body, options);
                let answer = match scope.auth {
                    Some(auth) => auth.request(api, send),
                    None => send(),
                };
                answer.map(|_| ()).map_err(|e| e.to_string())
            })
            .map_err(|e| e.to_string())?
    };
    if delta_millis >= 1000.0 {
        library_actions::with_hydra_claim(&key, task)
    } else {
        task()
    }
}

#[cfg(test)]
mod other_game_tests {
    use super::*;

    #[test]
    fn a_program_of_another_library_game_is_told_apart() {
        let record = |executable: &str, tracking: &[&str], is_deleted: bool| {
            let Value::Object(game) = json!({
                "executablePath": executable, "trackingExecutablePaths": tracking,
                "isDeleted": is_deleted,
            }) else {
                unreachable!()
            };
            game
        };
        let library = BTreeMap::from([
            ("steam:1".to_string(), record("/games/launcher", &[], false)),
            (
                "custom:same".to_string(),
                record("/games/launcher", &["/games/one"], false),
            ),
            (
                "steam:2".to_string(),
                record("/games/two", &["/games/two-dx12"], false),
            ),
            ("steam:3".to_string(), record("/games/three", &[], true)),
        ]);
        let is_another = |path| is_another_game(&library, "steam:1", "/games/launcher", path);
        assert!(is_another("/games/two"));
        assert!(is_another("/games/two-dx12"));
        assert!(!is_another("/games/one"));
        assert!(!is_another("/games/three"));
        assert!(!is_another("/games/two-vulkan"));
        set_running_program("steam:2", "/games/two-vulkan");
        assert!(is_another("/games/two-vulkan"));
        forget_running_program("steam:2");
    }
}

#[cfg(all(test, windows))]
mod idle_tests {
    use super::*;

    fn put(db: &Db, executable: &std::path::Path) {
        let game = json!({
            "shop": "custom", "objectId": "ping", "title": "Ping",
            "executablePath": executable, "isDeleted": false,
        });
        db.put_in(keys::GAMES, "custom:ping", &game).unwrap();
    }

    #[test]
    fn games_are_found_after_idle_looks() {
        let root = std::env::temp_dir().join(format!("hydra-idle-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let ping = root.join("hydra-idle-ping.exe");
        let system = std::env::var_os("SystemRoot").unwrap();
        std::fs::copy(
            std::path::Path::new(&system)
                .join("System32")
                .join("PING.EXE"),
            &ping,
        )
        .unwrap();
        let db = Arc::new(Db::open(root.join("db")).unwrap());
        put(&db, &ping);
        let watcher = Watcher::new(db.clone(), None, Box::new(|_| {}));
        let is_running_after = |looks: usize| {
            (0..looks).for_each(|_| watcher.watch());
            watcher.is_running("custom:ping")
        };
        let start = || {
            let child = std::process::Command::new(&ping)
                .args(["-n", "60", "127.0.0.1"])
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap();
            std::thread::sleep(std::time::Duration::from_millis(300));
            child
        };
        assert!(!is_running_after(3));
        let mut child = start();
        assert!(is_running_after(1));
        assert!(is_running_after(2));
        child.kill().unwrap();
        child.wait().unwrap();
        drop(child);
        assert!(!is_running_after(1));
        put(&db, &root.join("other.exe"));
        let mut child = start();
        assert!(!is_running_after(3));
        put(&db, &ping);
        assert!(is_running_after(1));
        child.kill().unwrap();
        child.wait().unwrap();
        drop(child);
        assert!(!is_running_after(1));
        drop(watcher);
        drop(db);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_session_outlives_its_launcher() {
        use std::io::Write;
        const KEY: &str = "custom:handoff";
        let root = std::env::temp_dir().join(format!("hydra-handoff-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let folder = root.join("game");
        std::fs::create_dir_all(&folder).unwrap();
        let system = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap());
        let (launcher, program) = (folder.join("launcher.exe"), folder.join("handoff.exe"));
        std::fs::copy(system.join("System32").join("cmd.exe"), &launcher).unwrap();
        std::fs::copy(system.join("System32").join("PING.EXE"), &program).unwrap();
        let program = program.to_string_lossy().into_owned();
        let db = Arc::new(Db::open(root.join("db")).unwrap());
        let game = json!({
            "shop": "custom", "objectId": "handoff", "title": "Handoff",
            "executablePath": launcher, "isDeleted": false,
        });
        db.put_in(keys::GAMES, KEY, &game).unwrap();
        // what the app's windows show as playing, one entry per broadcast
        let shown: Arc<Mutex<Vec<Vec<String>>>> = Arc::default();
        let broadcasts = shown.clone();
        let watcher = Watcher::new(
            db.clone(),
            None,
            Box::new(move |running| {
                let ids = running.into_iter().map(|game| game.id).collect();
                broadcasts.lock().unwrap().push(ids);
            }),
        );
        let is_running = || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            watcher.watch();
            watcher.is_running(KEY)
        };
        let quit = || {
            let running = processes::list()
                .into_iter()
                .find(|p| p.exe.as_deref() == Some(program.as_str()))
                .unwrap();
            processes::kill_hard(running.pid).unwrap();
        };
        let start = || {
            std::process::Command::new(&program)
                .args(["-n", "60", "127.0.0.1"])
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap()
        };

        let mut started = std::process::Command::new(&launcher)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        assert!(is_running());
        let mut input = started.stdin.take().unwrap();
        writeln!(input, "start /b \"\" \"{program}\" -n 60 127.0.0.1").unwrap();
        writeln!(input, "exit").unwrap();
        started.wait().unwrap();
        assert!(is_running());
        assert_eq!(running_program(KEY).as_deref(), Some(program.as_str()));
        assert_eq!(*shown.lock().unwrap(), [[KEY], [KEY]]);
        quit();
        assert!(!is_running());
        assert_eq!(shown.lock().unwrap().last(), Some(&Vec::new()));
        assert_eq!(running_program(KEY), None);

        let mut unseen = start();
        assert!(!is_running());
        unseen.kill().unwrap();
        unseen.wait().unwrap();
        handoff::remember_launch(KEY);
        let mut launched = start();
        assert!(is_running());
        launched.kill().unwrap();
        launched.wait().unwrap();
        assert!(!is_running());
        let mut left = start();
        assert!(!is_running());
        left.kill().unwrap();
        left.wait().unwrap();
        drop((unseen, launched, left, watcher, db));
        let _ = std::fs::remove_dir_all(&root);
    }
}
