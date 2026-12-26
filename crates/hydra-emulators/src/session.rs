//! An emulator Hydra started is followed through its child process.
//! Playtime comes from the emulator's own playtime file when the disc has a
//! serial, else from the wall clock; a presence ping goes out every minute
//! while it runs.
//!
//! A LaunchBox game's achievement log is watched while it runs
//! (`crate::souvenir_watcher`: realtime unlocks and souvenirs), and a PS3
//! game's RPCS3 trophy files (`crate::rpcs3_trophy_watcher`); when the
//! session ends its souvenir session is cleaned up, the cloud save the
//! launch guarded is uploaded and its RetroAchievements progress is synced
//! (`crate::ra_sync`); a changed list goes out as
//! [`Event::AchievementsUpdated`].
//!
//! Screenshots' game start/close hooks follow the running games the
//! process watcher reports (the session is one of its external sessions);
//! [`running`] gives the screenshots service each session's process.
//! There is no Linux (Wayland) capture session yet.
//!
//! A PS4 session (shadPS4) runs the Qt launcher, which starts the core: the
//! core's process is found every 2s (screenshots and souvenirs use it), a
//! core that restarts itself after the launcher is gone is followed (only
//! the install's own core, on Windows only the old core's child), closing
//! kills the launcher's process tree on Windows, the trophy watcher runs
//! beside it (`crate::shadps4_trophies`), and the version shadPS4 logged is
//! stored when it ends.

use std::collections::{HashMap, HashSet};
use std::process::Child;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hydra_core::api::HydraApi;
use hydra_db::{Db, keys};
use hydra_launch::watcher;
use serde_json::{Map, Value, json};

use crate::bios;
use crate::emulator_trophies::TrophyWatcher;
use crate::souvenir_config::{self, SouvenirSession};

const PRESENCE_HEARTBEAT: Duration = Duration::from_secs(60);
const EXIT_POLL: Duration = Duration::from_millis(500);
const SHADPS4_CORE_POLL: Duration = Duration::from_secs(2);

struct Session {
    id: u64,
    child: Arc<Mutex<Child>>,
    pid: u32,
    executable_path: String,
    system: String,
    /// The game's save on the emulator's memory card and the playtime it held
    /// at the launch.
    sku: Option<String>,
    before: Option<f64>,
    started: Instant,
    souvenir: Option<SouvenirSession>,
    /// shadPS4's or RPCS3's trophy watcher.
    trophy_watcher: Option<Box<dyn TrophyWatcher>>,
    /// PS4: the launcher's core and its relaunches.
    shadps4: Option<Shadps4>,
}

/// A session's shadPS4 fields.
struct Shadps4 {
    /// The shadPS4 processes running before the launch, the launcher and
    /// every core adopted since.
    known_pids: HashSet<u32>,
    core_path: Option<String>,
    core_pid: Option<u32>,
    /// The session follows a relaunched core.
    relaunched: bool,
}

/// The session's options beyond its process.
#[derive(Clone, Debug, Default)]
pub struct StartOptions {
    /// The shadPS4 processes running before the spawn.
    pub existing_emulator_pids: Vec<u32>,
    /// The game folder the emulator boots (the PS4 trophy watcher).
    pub disc_path: Option<String>,
}

/// An emulator session as the screenshots service sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Running {
    pub game_key: String,
    pub process_id: u32,
    pub executable_path: String,
    /// The emulated system ("ps3", "gba", ...).
    pub system: String,
}

static SESSIONS: Mutex<Option<HashMap<String, Session>>> = Mutex::new(None);
static NEXT_ID: Mutex<u64> = Mutex::new(1);
type Listener = Box<dyn Fn(&Event) + Send + Sync>;

static LISTENERS: Mutex<Vec<Listener>> = Mutex::new(Vec::new());

/// What the session tracker tells the app.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Started(String),
    Ended(String),
    /// The session's playtime was synced.
    Synced(String),
    /// The game's list, after the RetroAchievements sync changed it.
    AchievementsUpdated {
        shop: String,
        object_id: String,
        achievements: Vec<hydra_core::achievements::Achievement>,
    },
    /// Unlock notifications for unlocks an emulator logged (the realtime
    /// unlocks).
    AchievementsUnlocked(hydra_core::achievement_watcher::UnlockNotice),
}

/// Listen for session starts, ends and syncs (called on worker threads);
/// every listener hears every event.
pub fn set_listener(listener: Box<dyn Fn(&Event) + Send + Sync>) {
    LISTENERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(listener);
}

pub(crate) fn emit(event: Event) {
    for listener in LISTENERS.lock().unwrap_or_else(|e| e.into_inner()).iter() {
        listener(&event);
    }
}

fn with_sessions<R>(f: impl FnOnce(&mut HashMap<String, Session>) -> R) -> R {
    let mut guard = SESSIONS.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(HashMap::new))
}

fn is_emulator_system(system: &str) -> bool {
    crate::known::SYSTEMS.contains(&system)
}

fn game_record(db: &Db, key: &str) -> Option<Map<String, Value>> {
    match db.get_in::<Value>(keys::GAMES, key) {
        Some(Value::Object(map)) => Some(map),
        _ => None,
    }
}

/// A zero-delta playtime update.
fn presence_ping(db: &Db, api: &HydraApi, key: &str) {
    let Some(game) = game_record(db, key) else {
        return;
    };
    if game.get("shop").and_then(Value::as_str) == Some("custom") {
        return;
    }
    if crate::dry_run() {
        eprintln!("[dry-run] presence ping for {key}");
        return;
    }
    if let Err(e) =
        watcher::track_playtime(db, api, &game, 0.0, &hydra_core::library_actions::now_iso())
    {
        log::warn!("Failed to send emulator presence ping: {e}");
    }
}

/// The session's disc reads the trophies of a PS4 game from shadPS4, or of a
/// PS3 game from RPCS3 (none without a disc; RPCS3's also needs a signed-in
/// API).
fn start_trophy_watcher(
    db: &Arc<Db>,
    api: Option<&Arc<HydraApi>>,
    system: &str,
    key: &str,
    executable_path: &str,
    disc_path: Option<&str>,
) -> Option<Box<dyn TrophyWatcher>> {
    let disc_path = disc_path?;
    match system {
        "ps4" => Some(Box::new(crate::shadps4_trophies::start(
            db.clone(),
            api.cloned(),
            key,
            executable_path,
            disc_path,
        ))),
        "ps3" => Some(Box::new(crate::rpcs3_trophy_watcher::start(
            crate::rpcs3_trophy_watcher::Options {
                db: db.clone(),
                api: api?.clone(),
                game_key: key.to_string(),
                disc_path: disc_path.to_string(),
            },
        ))),
        _ => None,
    }
}

/// Starts an emulator session. `disc_path`: what the emulator boots (the
/// session's trophies).
#[allow(clippy::too_many_arguments)]
pub fn start(
    db: &Arc<Db>,
    api: Option<&Arc<HydraApi>>,
    key: &str,
    system: &str,
    executable_path: &str,
    sku: Option<String>,
    child: Child,
    souvenir: Option<SouvenirSession>,
    disc_path: Option<&str>,
) {
    start_with(
        db,
        api,
        key,
        system,
        executable_path,
        sku,
        child,
        souvenir,
        StartOptions {
            disc_path: disc_path.map(str::to_string),
            ..StartOptions::default()
        },
    );
}

/// [`start`] with its options (a PS4 launch's known processes and game
/// folder).
#[allow(clippy::too_many_arguments)]
pub fn start_with(
    db: &Arc<Db>,
    api: Option<&Arc<HydraApi>>,
    key: &str,
    system: &str,
    executable_path: &str,
    sku: Option<String>,
    child: Child,
    souvenir: Option<SouvenirSession>,
    options: StartOptions,
) {
    let before = sku
        .as_deref()
        .filter(|_| is_emulator_system(system))
        .and_then(|sku| bios::read_playtime_seconds(system, executable_path, sku));
    let id = {
        let mut next = NEXT_ID.lock().unwrap_or_else(|e| e.into_inner());
        *next += 1;
        *next
    };
    let pid = child.id();
    let log_path = souvenir.as_ref().and_then(|s| s.log_path.clone());
    let log_offset = souvenir.as_ref().and_then(|s| s.log_offset);
    let child = Arc::new(Mutex::new(child));
    let trophy_watcher = start_trophy_watcher(
        db,
        api,
        system,
        key,
        executable_path,
        options.disc_path.as_deref(),
    );
    let ps4 = system == "ps4";
    let shadps4 = ps4.then(|| Shadps4 {
        known_pids: options
            .existing_emulator_pids
            .iter()
            .copied()
            .chain([pid])
            .collect(),
        core_path: crate::shadps4::find_core_path(executable_path),
        core_pid: None,
        relaunched: false,
    });
    let started = Instant::now();
    let replaced = with_sessions(|s| {
        s.insert(
            key.to_string(),
            Session {
                id,
                child: child.clone(),
                pid,
                executable_path: executable_path.to_string(),
                system: system.to_string(),
                sku,
                before,
                started,
                souvenir,
                trophy_watcher,
                shadps4,
            },
        )
    });
    if let Some(replaced) = replaced {
        souvenir_config::cleanup_session(replaced.souvenir.as_ref());
    }
    // the launched game's process: shadPS4's launcher until its core is
    // found, RPCS3's own window
    if ps4 || system == "ps3" {
        watcher::remember_launched_pid(key, pid);
    }
    watcher::set_external_running(key, key, None);
    emit(Event::Started(key.to_string()));
    let db = db.clone();
    let api = api.cloned();
    let game = game_record(&db, key);
    let shop = game
        .as_ref()
        .and_then(|g| g.get("shop").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_default();
    // the presence heartbeat
    if shop != "custom"
        && let Some(api) = api.clone()
    {
        let (db, key) = (db.clone(), key.to_string());
        std::thread::spawn(move || {
            loop {
                if !is_current(&key, id) {
                    break;
                }
                presence_ping(&db, &api, &key);
                let until = Instant::now() + PRESENCE_HEARTBEAT;
                while Instant::now() < until {
                    if !is_current(&key, id) {
                        return;
                    }
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
        });
    }
    if shop == "launchbox"
        && let Some(game) = game
    {
        let options = crate::souvenir_watcher::Options {
            db: db.clone(),
            api: api.clone(),
            game_key: key.to_string(),
            game,
            system: system.to_string(),
            executable_path: executable_path.to_string(),
            process_id: pid,
            token: id,
            log_path,
            log_offset,
        };
        let key = key.to_string();
        std::thread::spawn(move || {
            crate::souvenir_watcher::start(options);
            if !is_current(&key, id) {
                crate::souvenir_watcher::stop(&key, Some(id));
            }
        });
    }
    let (key, system, executable_path) = (
        key.to_string(),
        system.to_string(),
        executable_path.to_string(),
    );
    std::thread::Builder::new()
        .name("emulator-session".into())
        .spawn(move || {
            let mut core_polled = Instant::now();
            loop {
                let exited = child
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .try_wait()
                    .map_or(true, |status| status.is_some());
                if exited {
                    break;
                }
                // the launcher's core
                if ps4 && core_polled.elapsed() >= SHADPS4_CORE_POLL {
                    core_polled = Instant::now();
                    refresh_shadps4_core_pid(&key, id, pid);
                }
                std::thread::sleep(EXIT_POLL);
            }
            if ps4 {
                follow_shadps4_relaunches(&key, id);
            }
            finalize(&db, api.as_deref(), &key, id, &system, &executable_path);
        })
        .expect("emulator session thread");
}

fn is_current(key: &str, id: u64) -> bool {
    with_sessions(|s| s.get(key).is_some_and(|session| session.id == id))
}

/// The launchers and cores of the other sessions.
fn other_session_pids(sessions: &HashMap<String, Session>, key: &str) -> Vec<u32> {
    sessions
        .iter()
        .filter(|(other, _)| *other != key)
        .flat_map(|(_, session)| {
            [
                Some(session.pid),
                session.shadps4.as_ref().and_then(|s| s.core_pid),
            ]
        })
        .flatten()
        .collect()
}

/// A core process this session hasn't seen, not another session's, whose
/// parent (Windows) is `parent_pid`.
fn find_unseen_shadps4_core_pid(key: &str, id: u64, parent_pid: u32) -> Option<u32> {
    let (known, core_path) = with_sessions(|s| {
        let session = s.get(key).filter(|session| session.id == id)?;
        let shadps4 = session.shadps4.as_ref()?;
        let mut known = shadps4.known_pids.clone();
        known.extend(other_session_pids(s, key));
        Some((known, shadps4.core_path.clone()))
    })?;
    let processes = crate::shadps4::processes();
    crate::shadps4::find_core_pid(&processes, parent_pid, &known, core_path.as_deref())
}

fn adopt_shadps4_core_pid(key: &str, id: u64, core_pid: u32, relaunched: bool) -> bool {
    let adopted = with_sessions(|s| {
        let Some(shadps4) = s
            .get_mut(key)
            .filter(|session| session.id == id)
            .and_then(|session| session.shadps4.as_mut())
        else {
            return false;
        };
        shadps4.core_pid = Some(core_pid);
        shadps4.known_pids.insert(core_pid);
        shadps4.relaunched |= relaunched;
        true
    });
    if adopted {
        watcher::remember_launched_pid(key, core_pid);
    }
    adopted
}

/// The launcher's core, once it appears.
fn refresh_shadps4_core_pid(key: &str, id: u64, launcher_pid: u32) {
    if let Some(core_pid) = find_unseen_shadps4_core_pid(key, id, launcher_pid) {
        adopt_shadps4_core_pid(key, id, core_pid, false);
    }
}

/// The pid is still a shadPS4 process (Windows reuses pids).
fn is_relaunched_process_running(pid: u32) -> bool {
    let processes = hydra_launch::processes::list();
    processes.is_empty()
        || processes
            .iter()
            .any(|p| p.pid == pid && crate::shadps4::is_process_name(&p.name))
}

/// After the launcher exits, a core the last core started keeps the session
/// going until it exits too (and its own relaunches after it).
fn follow_shadps4_relaunches(key: &str, id: u64) {
    loop {
        let core_pid = with_sessions(|s| {
            s.get(key)
                .filter(|session| session.id == id)
                .and_then(|session| session.shadps4.as_ref())
                .and_then(|shadps4| shadps4.core_pid)
        });
        let Some(core_pid) = core_pid else {
            return;
        };
        let Some(relaunched) = find_unseen_shadps4_core_pid(key, id, core_pid) else {
            return;
        };
        if !adopt_shadps4_core_pid(key, id, relaunched, true) {
            return;
        }
        log::info!("[EmulatorSession] {key}: following shadPS4's relaunch ({relaunched})");
        loop {
            std::thread::sleep(SHADPS4_CORE_POLL);
            if !is_current(key, id) {
                return;
            }
            if !is_relaunched_process_running(relaunched) {
                break;
            }
        }
    }
}

/// A hard kill (TerminateProcess on Windows), never retried elevated; a
/// failure is only logged.
fn kill_relaunched_process(pid: u32) {
    if let Err(error) = hydra_launch::processes::kill_hard(pid) {
        log::error!("Failed to close relaunched shadPS4 process {error}");
    }
}

/// Whether Hydra runs this game through an emulator.
pub fn is_running(key: &str) -> bool {
    with_sessions(|s| s.contains_key(key))
}

/// The emulated system ("ps3", "gba", ...) of the game's running session.
pub fn system(key: &str) -> Option<String> {
    with_sessions(|s| s.get(key).map(|session| session.system.clone()))
}

/// The running emulator sessions (the screenshots service's emulator
/// candidates).
pub fn running() -> Vec<Running> {
    with_sessions(|s| {
        s.iter()
            .map(|(key, session)| Running {
                game_key: key.clone(),
                // the core's process once a PS4 session found it
                process_id: session
                    .shadps4
                    .as_ref()
                    .and_then(|s| s.core_pid)
                    .unwrap_or(session.pid),
                executable_path: session.executable_path.clone(),
                system: session.system.clone(),
            })
            .collect()
    })
}

/// Tracking stopped, so every session's watcher stops and its souvenir
/// session is removed.
pub fn stop_all_souvenir_capture_sessions() {
    let sessions: Vec<(String, Option<SouvenirSession>)> = with_sessions(|s| {
        s.iter_mut()
            .map(|(key, session)| (key.clone(), session.souvenir.take()))
            .collect()
    });
    for (key, souvenir) in sessions {
        crate::souvenir_watcher::stop(&key, None);
        souvenir_config::cleanup_session(souvenir.as_ref());
    }
}

/// Kill the emulator; false when there is none. A relaunched shadPS4 core is
/// killed directly (it may have left the launcher's process group); on
/// Windows a PS4 launcher goes with its process tree.
pub fn close(key: &str) -> bool {
    let Some((child, pid, system, relaunched_core)) = with_sessions(|s| {
        s.get(key).map(|session| {
            let relaunched = session
                .shadps4
                .as_ref()
                .filter(|shadps4| shadps4.relaunched)
                .and_then(|shadps4| shadps4.core_pid);
            (
                session.child.clone(),
                session.pid,
                session.system.clone(),
                relaunched,
            )
        })
    }) else {
        return false;
    };
    if let Some(core) = relaunched_core {
        kill_relaunched_process(core);
    } else if system == "ps4" && cfg!(windows) {
        crate::process_tree::kill_windows_process_tree(pid, "shadPS4");
        return true;
    }
    let mut child = child.lock().unwrap_or_else(|e| e.into_inner());
    #[cfg(unix)]
    {
        // detached: the emulator leads its own process group
        let pid = child.id();
        let killed = hydra_core::process::command("kill")
            .args(["-KILL", &format!("-{pid}")])
            .status()
            .is_ok_and(|s| s.success());
        if killed {
            return true;
        }
    }
    if let Err(e) = child.kill() {
        log::error!("Failed to close emulator session: {e}");
        return false;
    }
    true
}

/// The playtime this session adds, in seconds.
pub fn session_delta_seconds(before: Option<f64>, after: Option<f64>, wall_seconds: f64) -> f64 {
    let from_file = match (before, after) {
        (None, Some(after)) if after > 0.0 => after,
        (Some(before), Some(after)) if after > before => after - before,
        _ => 0.0,
    };
    if from_file > 0.0 {
        from_file
    } else {
        wall_seconds.max(0.0)
    }
}

impl Session {
    /// The playtime this session adds so far, in milliseconds.
    fn delta_ms(&self) -> f64 {
        let after = self
            .sku
            .as_deref()
            .filter(|_| is_emulator_system(&self.system))
            .and_then(|sku| bios::read_playtime_seconds(&self.system, &self.executable_path, sku));
        session_delta_seconds(self.before, after, self.started.elapsed().as_secs_f64()) * 1000.0
    }
}

/// The running sessions' time is saved as unsynced: the emulators keep running
/// after Hydra quits, and nothing would count it.
pub fn save_playtime_on_quit(db: &Db) {
    let sessions = with_sessions(std::mem::take);
    for (key, session) in sessions {
        let delta_ms = session.delta_ms();
        let last_played = hydra_core::library_actions::now_iso();
        watcher::persist(db, &key, |g| {
            let number =
                |g: &Map<String, Value>, field| g.get(field).and_then(Value::as_f64).unwrap_or(0.0);
            let playtime = number(g, "playTimeInMilliseconds") + delta_ms;
            g.insert("playTimeInMilliseconds".into(), json!(playtime));
            g.insert("lastTimePlayed".into(), json!(last_played));
            // a custom game's playtime is only local
            if g.get("shop").and_then(Value::as_str) != Some("custom") {
                let pending = number(g, "unsyncedDeltaPlayTimeInMilliseconds") + delta_ms;
                g.insert("unsyncedDeltaPlayTimeInMilliseconds".into(), json!(pending));
            }
        });
        log::info!(
            "[EmulatorSession] {key} still running at quit (+{:.0}s)",
            delta_ms / 1000.0
        );
    }
}

fn finalize(
    db: &Db,
    api: Option<&HydraApi>,
    key: &str,
    id: u64,
    system: &str,
    executable_path: &str,
) {
    let removed = with_sessions(|s| {
        if s.get(key).is_some_and(|session| session.id == id) {
            s.remove(key)
        } else {
            None
        }
    });
    let Some(mut removed) = removed else {
        return;
    };
    watcher::clear_external_running(key);
    emit(Event::Ended(key.to_string()));
    crate::souvenir_watcher::stop(key, None);
    if system == "ps3" || removed.shadps4.is_some() {
        watcher::forget_launched_pid(key);
    }
    let trophy_watcher = removed.trophy_watcher.take();
    souvenir_config::cleanup_session(removed.souvenir.as_ref());
    let Some(game) = game_record(db, key) else {
        // the last trophy read finds no game either
        if let Some(trophy_watcher) = trophy_watcher {
            trophy_watcher.finish();
        }
        return;
    };
    let delta_ms = removed.delta_ms();
    let last_played = hydra_core::library_actions::now_iso();
    let mut updated = game.clone();
    let current = game
        .get("playTimeInMilliseconds")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    updated.insert("playTimeInMilliseconds".into(), json!(current + delta_ms));
    updated.insert("lastTimePlayed".into(), json!(last_played));
    watcher::persist(db, key, |g| {
        g.insert("playTimeInMilliseconds".into(), json!(current + delta_ms));
        g.insert("lastTimePlayed".into(), json!(last_played));
    });
    // the trophy watcher's last read, before the playtime sync
    if let Some(trophy_watcher) = trophy_watcher {
        trophy_watcher.finish();
    }
    log::info!(
        "[EmulatorSession] {key} closed (+{:.0}s)",
        delta_ms / 1000.0
    );
    // the trophy watcher finished above; then the version shadPS4 ran
    if system == "ps4" {
        refresh_shadps4_detected_version(db, executable_path);
    }
    if game.get("shop").and_then(Value::as_str) == Some("custom") {
        return;
    }
    let pending = delta_ms
        + game
            .get("unsyncedDeltaPlayTimeInMilliseconds")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
    let ok = if crate::dry_run() {
        eprintln!("[dry-run] playtime sync for {key}: +{pending:.0}ms");
        false
    } else {
        api.is_some_and(|api| {
            watcher::track_playtime(db, api, &updated, pending, &last_played).is_ok()
        })
    };
    watcher::persist(db, key, |g| {
        g.insert(
            "unsyncedDeltaPlayTimeInMilliseconds".into(),
            json!(if ok { 0.0 } else { pending }),
        );
    });
    if ok {
        emit(Event::Synced(key.to_string()));
        watcher::notify_synced(watcher::Synced::Session);
    } else {
        log::warn!("Failed to sync emulator playtime for {key}");
    }
    if game.get("shop").and_then(Value::as_str) == Some("launchbox") {
        let object_id = game
            .get("objectId")
            .and_then(Value::as_str)
            .unwrap_or_default();
        run_cloud_save_post_exit(object_id);
        if let Some(api) = api {
            sync_retro_achievements(db, api, &game);
        }
    }
}

/// The version the session's log (or the install's record) shows, stored
/// while that executable is still set.
fn refresh_shadps4_detected_version(db: &Db, executable_path: &str) {
    let Some(version) = crate::shadps4::version_after_session(executable_path) else {
        return;
    };
    crate::config::update_emulator_config(db, "ps4", |current| {
        if current.executable_path.as_deref() == Some(executable_path) {
            crate::config::EmulatorConfig {
                detected_version: Some(version),
                ..current
            }
        } else {
            current
        }
    });
}

/// The automatic cloud save upload, when the launch set a cloud save guard
/// (in the background; `HYDRA_CLOUD_SAVE_DRY_RUN` keeps it local).
fn run_cloud_save_post_exit(object_id: &str) {
    use hydra_cloud_save::automatic;
    let game = hydra_cloud_save::model::GameId::new("launchbox", object_id);
    if !automatic::has_launch_guard(&game) {
        return;
    }
    let Some(ctx) = hydra_cloud_save::ctx::try_ctx() else {
        return;
    };
    std::thread::spawn(move || {
        if automatic::run_post_exit(&ctx, &game).is_none() {
            log::info!(
                "[Cloud Save] No post-exit upload for the emulator session of {}",
                game.object_id
            );
        }
    });
}

/// The RetroAchievements sync after the session; a changed list reaches the
/// app.
fn sync_retro_achievements(db: &Db, api: &HydraApi, game: &Map<String, Value>) {
    let field = |k: &str| {
        game.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let (shop, object_id) = (field("shop"), field("objectId"));
    let http = crate::ra_sync::client();
    let result = crate::ra_sync::sync(api, db, &http, &shop, &object_id, None);
    if result.did_change {
        emit(Event::AchievementsUpdated {
            shop,
            object_id,
            achievements: result.achievements,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quitting_keeps_the_running_sessions_playtime() {
        let dir = std::env::temp_dir().join(format!("hydra-session-quit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = Db::open(&dir).unwrap();
        for (key, shop) in [("launchbox:1", "launchbox"), ("custom:1", "custom")] {
            let game = json!({
                "shop": shop,
                "playTimeInMilliseconds": 60_000,
                "unsyncedDeltaPlayTimeInMilliseconds": 5_000,
            });
            db.put_in(keys::GAMES, key, &game).unwrap();
            // any process: this test binary, which lists its tests and exits
            let child = std::process::Command::new(std::env::current_exe().unwrap())
                .arg("--list")
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap();
            let session = Session {
                id: 0,
                pid: child.id(),
                child: Arc::new(Mutex::new(child)),
                executable_path: String::new(),
                system: "gba".into(),
                sku: None,
                before: None,
                started: Instant::now().checked_sub(Duration::from_secs(30)).unwrap(),
                souvenir: None,
                trophy_watcher: None,
                shadps4: None,
            };
            with_sessions(|s| s.insert(key.into(), session));
        }

        save_playtime_on_quit(&db);
        // a second call finds no session to count again
        save_playtime_on_quit(&db);

        let field = |key: &str, field: &str| {
            let game: Value = db.get_in(keys::GAMES, key).unwrap();
            game[field].as_f64().unwrap()
        };
        let near = |value: f64, expected: f64| (0.0..5_000.0).contains(&(value - expected));
        assert!(near(
            field("launchbox:1", "playTimeInMilliseconds"),
            90_000.0
        ));
        assert!(near(
            field("launchbox:1", "unsyncedDeltaPlayTimeInMilliseconds"),
            35_000.0
        ));
        assert!(near(field("custom:1", "playTimeInMilliseconds"), 90_000.0));
        assert_eq!(
            field("custom:1", "unsyncedDeltaPlayTimeInMilliseconds"),
            5_000.0
        );
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
