//! Managed Epic launches and their place in the process watcher (the
//! process match, the open and close hooks, the Epic playtime policy and
//! the exit sync), with the playtime reporter that sends a managed
//! session's playtime to Epic.
//!
//! A launch captures the install's save session, checks that the library's
//! executable is the install's, syncs Epic's cloud saves (before_launch),
//! asks Legendary for the launch parameters (`launch <app> --json
//! --no-wine`, or `--offline`), checks them against the install and starts
//! the game itself with them. The watcher then follows that process tree
//! only: a file name match elsewhere is no proof.
//!
//! On Linux (`epic_linux`) the launch first prepares the compatibility
//! runtime and the build's prerequisites in the game's prefix, takes the
//! prefix's lease, captures the save session inside the prefix and maps the
//! ownership token into it; Legendary's parameters are then found again in
//! the install, the token translated, and the game started through umu.
//! The watcher follows the launch's invocation marker; the lease and the
//! token go once the game's tree is gone and its saves settled.
//!
//! `HYDRA_EPIC_DRY_RUN=1` stops every launch at Legendary (`epic-dry-run`),
//! so test runs never start a game or touch the account.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use hydra_db::{Db, keys};
use hydra_epic::cloud_saves::SaveSession;
use hydra_epic::launch::{
    LaunchParameters, ProcessNode, ProcessTracker, parse_launch_parameters_with,
};
use hydra_epic::playtime::{PlaySession, PlaytimeHost, PlaytimeReporter};
use hydra_epic::session::{Context, SessionProvider};
use hydra_epic::{Cancel, EpicError, paths};
use hydra_launch::processes::ProcessInfo;
use serde_json::{Map, Value};

use super::epic::{self, Shared};
use super::epic_linux::{self, Resources};
use super::epic_managed;

/// An undetected launch's session goes after this long.
const DETECTION_TIMEOUT: Duration = Duration::from_secs(60);

/// The options a launch takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EpicLaunch {
    /// Keep local saves this time.
    pub local_once: bool,
    /// Epic's offline mode.
    pub offline: bool,
    /// "Play without updating".
    pub skip_update_check: bool,
}

/// A managed launch's session.
struct Managed {
    session: Arc<SaveSession>,
    detected: bool,
    tracker: Option<ProcessTracker>,
    verified: HashSet<PathBuf>,
    process_observed: bool,
    process_state: Option<String>,
    playtime: Option<Arc<PlaySession>>,
    complete: bool,
    /// Linux: the prefix, lease and token of the launch.
    resources: Option<Arc<Resources>>,
}

/// The launches being prepared ([`clear_sessions`] cancels them).
static PREPARING: Mutex<Vec<Cancel>> = Mutex::new(Vec::new());

static SESSIONS: Mutex<Option<HashMap<String, Managed>>> = Mutex::new(None);
/// The watcher's open sessions that sync Epic's playtime on exit.
static SYNC_ON_EXIT: Mutex<Option<HashSet<String>>> = Mutex::new(None);
static PLAYTIME: OnceLock<Arc<PlaytimeReporter>> = OnceLock::new();

fn with_sessions<R>(f: impl FnOnce(&mut HashMap<String, Managed>) -> R) -> R {
    let mut sessions = SESSIONS.lock().unwrap_or_else(|e| e.into_inner());
    f(sessions.get_or_insert_with(HashMap::new))
}

/// The system suspends: the running playtime segments end.
pub fn suspend_playtime() {
    if let Some(playtime) = PLAYTIME.get() {
        playtime.suspend();
    }
}

/// The system resumed: the playtime segments start again.
pub fn resume_playtime() {
    if let Some(playtime) = PLAYTIME.get() {
        playtime.resume();
    }
}

/// On quit: flush the playtime observed so far.
pub fn drain_playtime() {
    if let Some(playtime) = PLAYTIME.get() {
        playtime.drain();
    }
}

/// The quit failed: the playtime reporter is restored.
pub fn restore_playtime_after_failed_shutdown() {
    if let Some(playtime) = PLAYTIME.get() {
        playtime.restore_after_failed_shutdown();
    }
}

/// A managed session exists for the game.
pub fn has_session(key: &str) -> bool {
    with_sessions(|s| s.contains_key(key))
}

fn code(error: EpicError) -> String {
    error.0
}

// ---- the playtime reporter -----------------------------------------------

struct Playtime {
    shared: Arc<Shared>,
}

impl PlaytimeHost for Playtime {
    fn provider(&self) -> &SessionProvider {
        &self.shared.provider
    }

    fn current(&self, context: &Context) -> bool {
        epic::sync_current(context)
    }

    /// The write went through: Epic's number for the game again (fresh).
    fn confirmed(&self, object_id: &str, context: &Context) {
        log::info!("[epic] session playtime submission confirmed {object_id}");
        if epic::sync_current(context) {
            self.shared.playtime.clear_cache();
            epic::sync_game_fresh(object_id);
        }
    }

    fn error(&self, object_id: &str, code: &str) {
        log::warn!("[epic] session playtime was not reconciled {object_id}: {code}");
    }
}

fn playtime() -> Option<&'static Arc<PlaytimeReporter>> {
    if PLAYTIME.get().is_none() {
        let shared = epic::shared()?;
        let _ = PLAYTIME.set(PlaytimeReporter::new(Arc::new(Playtime { shared })));
    }
    PLAYTIME.get()
}

// ---- the launch ----------------------------------------------------------

/// The Legendary arguments of a launch (offline launches use
/// `run_offline_launch` instead).
pub fn legendary_launch_args(artifact_id: &str, skip_update_check: bool) -> Vec<&str> {
    let mut args = vec!["launch", artifact_id, "--json", "--no-wine"];
    if skip_update_check {
        args.push("--skip-version-check");
    }
    args
}

/// The game's command: Legendary's parameters plus the game's launch
/// options; None for a batch file (never run through a shell).
pub fn game_command(
    parameters: &LaunchParameters,
    launch_options: Option<&str>,
) -> Option<hydra_launch::args::LaunchCommand> {
    let resolved = hydra_launch::args::resolve_launch_command(
        &parameters.executable.to_string_lossy(),
        &parameters.args,
        launch_options,
        &[],
    );
    let lower = resolved.command.to_lowercase();
    (!lower.ends_with(".bat") && !lower.ends_with(".cmd")).then_some(resolved)
}

/// Spawn the game detached; its pid.
fn spawn(parameters: &LaunchParameters, launch_options: Option<&str>) -> Result<u32, String> {
    if hydra_core::test_mode::block("Epic game launch") {
        return Err("Big Picture test run: no launch".into());
    }
    let resolved = game_command(parameters, launch_options).ok_or("invalid-path")?;
    let mut command = hydra_core::process::command(&resolved.command);
    // Hydra's own SSL_CERT_FILE stays with Hydra
    hydra_launch::restore_startup_environment(&mut command);
    command
        .args(&resolved.args)
        .current_dir(&parameters.working_directory)
        .envs(parameters.environment.iter().map(|(k, v)| (k, v)))
        .envs(&resolved.env)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
        command.creation_flags(0x0000_0008 | 0x0000_0200);
    }
    // Never log the spawn error: the arguments carry the Epic credentials.
    let mut child = command.spawn().map_err(|_| "process-failed".to_string())?;
    let pid = child.id();
    std::thread::spawn(move || child.wait());
    Ok(pid)
}

/// The launch of a managed Epic install (blocks; a worker). `Ok(None)`:
/// Hydra's own cloud save gate held it.
pub fn launch(
    db: &Db,
    object_id: &str,
    executable: &str,
    launch_options: Option<&str>,
    options: EpicLaunch,
) -> Result<Option<u32>, String> {
    if !(cfg!(windows) || cfg!(target_os = "linux")) {
        return Err("unsupported-platform".into());
    }
    let managed = epic_managed::managed().ok_or("legendary-unavailable")?;
    let key = keys::game("epic", object_id);
    // skip the update check only while no update is interrupted
    let interrupted = hydra_downloads::layout::get(db, &key)
        .is_some_and(|d| crate::game::epic_update_interrupted(Some(&d)));
    let options = EpicLaunch {
        skip_update_check: options.skip_update_check && !interrupted,
        ..options
    };
    managed.saves.run_launch_gate(object_id, || {
        let cancel = Cancel::new();
        PREPARING
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(cancel.clone());
        let result = prepare_and_run(
            db,
            managed,
            &key,
            object_id,
            executable,
            launch_options,
            options,
            &cancel,
        );
        PREPARING
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|c| !c.same(&cancel));
        result
    })
}

/// The launch's preparation, then the launch (inside the Epic launch gate).
#[allow(clippy::too_many_arguments)]
fn prepare_and_run(
    db: &Db,
    managed: &epic_managed::Managed,
    key: &str,
    object_id: &str,
    executable: &str,
    launch_options: Option<&str>,
    options: EpicLaunch,
    cancel: &Cancel,
) -> Result<Option<u32>, String> {
    let session = managed
        .saves
        .capture(object_id, cancel, options.offline)
        .map_err(code)?;
    let actual = paths::realpath(Path::new(executable));
    if actual
        .as_deref()
        .is_none_or(|a| !paths::same(&session.installed.executable_path, a))
    {
        return Err("invalid-path".into());
    }
    if has_session(key) {
        return Err("game-running".into());
    }
    if options.offline && !session.installed.can_run_offline() {
        return Err("not-installable".into());
    }
    // Linux: the runtime, the prefix's lease and the session inside it
    let (session, resources) = if cfg!(target_os = "linux") {
        let (session, resources) =
            epic_linux::prepare(managed, key, object_id, &session, options.offline, cancel)?;
        (session, Some(resources))
    } else {
        (session, None)
    };
    // Hydra's pre-launch cloud save sync, then Epic's own sync
    let mut outcome: Option<Result<Option<u32>, String>> = None;
    super::cloud_saves::gate_launch("epic", object_id, executable, || {
        outcome = Some(run(
            db,
            managed,
            key,
            &session,
            resources.as_ref(),
            launch_options,
            options,
            cancel,
        ));
    });
    let result = outcome.unwrap_or(Ok(None));
    // a failed or held launch frees the prefix again
    if let Some(resources) = resources.as_ref()
        && !matches!(result, Ok(Some(_)))
        && let Err(error) = resources.release(false)
    {
        log::warn!("[epic] Epic launch cleanup remains pending {key}: {error}");
    }
    result
}

#[allow(clippy::too_many_arguments)]
fn run(
    db: &Db,
    managed: &epic_managed::Managed,
    key: &str,
    session: &Arc<SaveSession>,
    resources: Option<&Arc<Resources>>,
    launch_options: Option<&str>,
    options: EpicLaunch,
    cancel: &Cancel,
) -> Result<Option<u32>, String> {
    managed
        .saves
        .before_launch(session, options.local_once || options.offline)
        .map_err(code)?;
    let target = &session.target;
    let result = if options.offline {
        managed.runtime.run_offline_launch(target, cancel)
    } else {
        let args = legendary_launch_args(&target.artifact_id, options.skip_update_check);
        managed.runtime.run_json(target, &args, cancel, None)
    }
    .map_err(code)?;
    let mut parameters = parse_launch_parameters_with(
        &result,
        &session.installed.install_path,
        &session.installed.executable_path,
        resources.is_some(),
    )
    .map_err(code)?;
    if let Some(resources) = resources {
        parameters = epic_linux::translate(resources, session, parameters)?;
    }
    let (Some(real_executable), Some(real_directory)) = (
        paths::realpath(&parameters.executable),
        paths::realpath(&parameters.working_directory),
    ) else {
        return Err("invalid-path".into());
    };
    if !paths::same(&session.installed.executable_path, &real_executable)
        || !paths::contained(&session.installed.install_path, &real_directory, true)
    {
        return Err("invalid-path".into());
    }
    managed
        .runtime
        .assert_current(target, cancel)
        .map_err(code)?;
    let parameters = LaunchParameters {
        executable: real_executable,
        working_directory: real_directory,
        ..parameters
    };
    // the common redistributables' preflight (the launch goes on either way)
    super::common_redist::run_preflight(db);
    mark_launched(key, session, resources.cloned()).map_err(code)?;
    let started = managed
        .saves
        .assert_session_current(session)
        .map_err(code)
        .and_then(|()| match resources {
            Some(resources) => {
                launch_linux(db, key, session, resources, &parameters, launch_options)
            }
            None => {
                spawn(&parameters, launch_options).inspect(|pid| record_process(key, session, *pid))
            }
        });
    match started {
        Ok(pid) => {
            hydra_launch::watcher::remember_launched_pid(key, pid);
            Ok(Some(pid))
        }
        Err(error) => {
            cancel_launch(key, session, resources);
            Err(error)
        }
    }
}

/// The Linux launch, with the game's MangoHud / GameMode choices.
fn launch_linux(
    db: &Db,
    key: &str,
    session: &Arc<SaveSession>,
    resources: &Arc<Resources>,
    parameters: &LaunchParameters,
    launch_options: Option<&str>,
) -> Result<u32, String> {
    let game: Option<Value> = db.get_in(keys::GAMES, key);
    let prefs: Option<Value> = db.get(keys::USER_PREFERENCES);
    let flag = |name: &str| {
        [&game, &prefs].iter().any(|m| {
            m.as_ref()
                .and_then(|m| m.get(name))
                .and_then(Value::as_bool)
                == Some(true)
        })
    };
    let use_gamemode = flag("autoRunGamemode") && hydra_launch::tools::gamemode_available();
    let use_mangohud = flag("autoRunMangohud") && hydra_launch::tools::mangohud_available();
    let detected = {
        let (key, session) = (key.to_string(), session.clone());
        Arc::new(move || {
            with_sessions(|s| {
                s.get(&key).is_some_and(|m| {
                    Arc::ptr_eq(&m.session, &session) && (m.detected || m.process_observed)
                })
            })
        })
    };
    let handle = epic_linux::launch(
        resources,
        key,
        parameters,
        launch_options,
        use_gamemode,
        use_mangohud,
        |handle| record_linux_process(key, session, resources, handle),
        detected,
    )?;
    Ok(handle.pid())
}

/// The session counts; undetected after 60 s it goes again.
fn mark_launched(
    key: &str,
    session: &Arc<SaveSession>,
    resources: Option<Arc<Resources>>,
) -> hydra_epic::error::Result<()> {
    let managed = epic_managed::managed().ok_or_else(|| EpicError::new("legendary-unavailable"))?;
    managed.saves.mark_session_started(session)?;
    let verified = HashSet::from([session.installed.executable_path.clone()]);
    with_sessions(|s| {
        s.insert(
            key.to_string(),
            Managed {
                session: session.clone(),
                detected: false,
                tracker: None,
                verified,
                process_observed: false,
                process_state: None,
                playtime: None,
                complete: false,
                resources,
            },
        )
    });
    let (key, session) = (key.to_string(), session.clone());
    std::thread::spawn(move || {
        std::thread::sleep(DETECTION_TIMEOUT);
        let undetected = with_sessions(|s| {
            s.get(&key)
                .is_some_and(|m| Arc::ptr_eq(&m.session, &session) && !m.detected)
        });
        if undetected {
            log::warn!("[epic] managed launch never detected {key}");
            cancel_launch(&key, &session, None);
        }
    });
    Ok(())
}

/// The launched process (`pid`), followed by a tracker.
fn record_process(key: &str, session: &Arc<SaveSession>, pid: u32) {
    with_sessions(|s| {
        if let Some(m) = s.get_mut(key)
            && Arc::ptr_eq(&m.session, session)
        {
            m.tracker = Some(ProcessTracker::new(pid, &session.installed.install_path));
            log::info!("[epic] managed launch process captured {key} {pid}");
        }
    });
}

/// [`record_process`] for a Linux launch: the tracker follows the
/// launch's invocation in its prefix.
fn record_linux_process(
    key: &str,
    session: &Arc<SaveSession>,
    resources: &Resources,
    handle: &Arc<dyn hydra_epic::linux_runtime::Tool>,
) {
    let context = resources.process_context(handle);
    with_sessions(|s| {
        if let Some(m) = s.get_mut(key)
            && Arc::ptr_eq(&m.session, session)
        {
            m.tracker = Some(ProcessTracker::new_linux(
                handle.pid(),
                &session.installed.install_path,
                context,
            ));
            log::info!(
                "[epic] managed launch process captured {key} {}",
                handle.pid()
            );
        }
    });
}

/// An undetected launch goes, and what it started in the prefix with it.
fn cancel_launch(key: &str, session: &Arc<SaveSession>, resources: Option<&Arc<Resources>>) {
    let (removed, absent) = with_sessions(|s| {
        let ours = s
            .get(key)
            .is_some_and(|m| Arc::ptr_eq(&m.session, session) && !m.detected);
        (ours.then(|| s.remove(key)).flatten(), !s.contains_key(key))
    });
    let resources = removed
        .as_ref()
        .and_then(|m| m.resources.clone())
        .or_else(|| absent.then(|| resources.cloned()).flatten());
    if let Some(resources) = resources
        && let Err(error) = resources.release(true)
    {
        log::warn!("[epic] Epic managed launch cleanup remains pending {key}: {error}");
    }
    if removed.is_some()
        && let Some(managed) = epic_managed::managed()
    {
        managed.saves.end_session(session);
    }
}

/// The managed installs stop: launches being prepared stop, sessions whose
/// game runs keep only their process proof (a Linux one: a spawned game
/// that wasn't cancelled), the rest go with what they hold in the prefix.
pub fn clear_sessions() {
    if let Err(error) = epic_linux::retry_cleanups() {
        log::warn!("[epic] Linux prefix cleanup remains pending: {error}");
    }
    for cancel in PREPARING.lock().unwrap_or_else(|e| e.into_inner()).iter() {
        cancel.cancel();
    }
    let ended: Vec<Managed> = with_sessions(|s| {
        for m in s.values_mut() {
            if let (Some(playtime), Some(reporter)) = (m.playtime.take(), PLAYTIME.get()) {
                reporter.discard(&playtime);
            }
        }
        let gone: Vec<String> = s
            .iter()
            .filter(|(_, m)| match &m.resources {
                Some(r) => r.handle().is_none() || r.cancel.is_cancelled(),
                None => m.tracker.is_none(),
            })
            .map(|(k, _)| k.clone())
            .collect();
        gone.iter().filter_map(|k| s.remove(k)).collect()
    });
    for m in &ended {
        if let Some(resources) = &m.resources
            && let Err(error) = resources.release(true)
        {
            log::warn!("[epic] Epic session resource cleanup remains pending: {error}");
        }
    }
    if let Some(managed) = epic_managed::managed() {
        for m in ended {
            managed.saves.end_session(&m.session);
        }
    }
}

/// The failures a launch reports by code.
const LAUNCH_ERROR_CODES: &[&str] = &[
    "hydra-auth-required",
    "unsupported-platform",
    "unsupported-architecture",
    "legendary-missing",
    "legendary-unavailable",
    "api-unavailable",
    "network",
    "different-account",
    "stale-connection",
    "invalid-response",
    "auth-failed",
    "timeout",
    "session-expired",
    "oauth-client-mismatch",
    "compatibility-runtime-unavailable",
    "compatibility-runtime-download-failed",
    "compatibility-prefix-invalid",
    "compatibility-prefix-busy",
    "compatibility-launch-failed",
    "save-path-required",
    "save-conflict",
    "save-sync-failed",
    "save-verification-failed",
    "save-operation-active",
    "saves-unsupported",
    "prerequisites-required",
    "update-required",
    "installation-missing",
    "game-not-owned",
    "invalid-artifact",
    "invalid-path",
    "game-running",
    "not-installable",
    "external-launcher-required",
    "process-failed",
];

/// The code when it is one a launch reports.
pub fn launch_error(code: &str) -> Option<&'static str> {
    LAUNCH_ERROR_CODES.iter().copied().find(|c| *c == code)
}

/// The launch failure's toast: the managed error's message for a known
/// code, else `epic_launch_failed`.
pub fn launch_error_key(code: &str) -> String {
    if LAUNCH_ERROR_CODES.contains(&code) {
        crate::game::epic_install::managed_error_key(code)
    } else {
        "game_details.epic_launch_failed".into()
    }
}

// ---- the process watcher's hooks ------------------------------------------

/// The watcher's process list as the tracker reads it.
fn nodes(processes: &[ProcessInfo]) -> Vec<ProcessNode> {
    processes
        .iter()
        .map(|p| ProcessNode {
            pid: p.pid,
            parent_pid: p.parent_pid,
            exe: p.exe.clone(),
            start_time: p.start_time.clone(),
            invocation_id: p.invocation_id.clone(),
            wine_prefix_path: p.wine_prefix_path.clone(),
            pe_executable_path: p.pe_executable_path.clone(),
            inspection_complete: p.inspection_complete,
        })
        .collect()
}

struct Hooks;

impl hydra_launch::watcher::ManagedLaunches for Hooks {
    /// A managed session's process among the watcher's processes.
    fn process_match(
        &self,
        key: &str,
        processes: &[ProcessInfo],
    ) -> Option<(bool, Option<String>)> {
        let reporter = PLAYTIME.get();
        with_sessions(|s| {
            let m = s.get_mut(key)?;
            let Some(tracker) = m.tracker.as_mut() else {
                m.process_observed = false;
                if let (Some(p), Some(r)) = (&m.playtime, reporter) {
                    r.interrupt(p);
                }
                return Some((false, None));
            };
            let scan = tracker.scan(&nodes(processes));
            m.complete = scan.complete && scan.paths.is_empty();
            m.verified.extend(scan.paths.iter().cloned());
            // a verified game process proves play even when an overlay keeps
            // the whole tree from proving its close
            m.process_observed = !scan.paths.is_empty();
            let state = format!("{}:{}", scan.complete, scan.paths.len());
            if m.process_state.as_ref() != Some(&state) {
                log::info!(
                    "[epic] managed process observation changed {key}: complete {} verified {}",
                    scan.complete,
                    scan.paths.len()
                );
                m.process_state = Some(state);
            }
            if m.detected && m.process_observed && m.playtime.is_none() {
                m.playtime = reporter.map(|r| {
                    r.begin(
                        &m.session.object_id,
                        &m.session.target.context,
                        &m.session.target.artifact_id,
                    )
                });
            }
            if let (Some(p), Some(r)) = (&m.playtime, reporter) {
                if m.process_observed {
                    r.observe(p);
                } else {
                    r.interrupt(p);
                }
            }
            Some((
                scan.complete,
                scan.paths.first().map(|p| p.to_string_lossy().into_owned()),
            ))
        })
    }

    /// An Epic game opened, with its playtime policy: Some(count Hydra's
    /// playtime) for Epic games.
    fn on_open(&self, key: &str, game: &Map<String, Value>, matched: &str) -> Option<bool> {
        if game.get("shop").and_then(Value::as_str) != Some("epic") {
            return None;
        }
        let object_id = game
            .get("objectId")
            .and_then(Value::as_str)
            .unwrap_or_default();
        epic::cancel_exit_sync(object_id);
        let enable_hydra = game
            .get("enableHydraPlaytimeTracking")
            .and_then(Value::as_bool)
            == Some(true);
        // the captured launch already proved this install and account; else
        // the session policy: the import lookup and the install attribution
        // (up to 3 s, on the watcher's thread)
        let (count_hydra, sync_on_exit) = if detect(key, matched) {
            (enable_hydra, true)
        } else {
            epic::session_policy(game, matched)
        };
        let mut exit = SYNC_ON_EXIT.lock().unwrap_or_else(|e| e.into_inner());
        let exit = exit.get_or_insert_with(HashSet::new);
        if sync_on_exit {
            exit.insert(key.to_string());
        } else {
            exit.remove(key);
        }
        Some(count_hydra)
    }

    /// An Epic game closed: its exit sync, and a managed session's end.
    fn on_close(&self, key: &str, game: &Map<String, Value>) {
        let sync_on_exit = SYNC_ON_EXIT
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_or_insert_with(HashSet::new)
            .remove(key);
        if sync_on_exit && let Some(object_id) = game.get("objectId").and_then(Value::as_str) {
            epic::schedule_exit_sync(object_id);
        }
        let closed = with_sessions(|s| {
            let m = s.get(key)?;
            // a Linux launch closes once its whole tree is gone
            if !m.detected || (m.resources.is_some() && !m.complete) {
                return None;
            }
            s.remove(key)
        });
        let Some(m) = closed else { return };
        if let (Some(p), Some(r)) = (&m.playtime, PLAYTIME.get()) {
            r.finish(p);
        }
        log::info!("[epic] managed game session closed {key}");
        let release = m.resources.clone();
        let done: Box<dyn FnOnce() + Send> = {
            let key = key.to_string();
            Box::new(move || {
                // the prefix's resources go after the upload
                if let Some(resources) = release
                    && let Err(error) = resources.release(false)
                {
                    log::warn!(
                        "[epic] Epic session resource cleanup remains pending {key}: {error}"
                    );
                }
            })
        };
        match epic_managed::managed() {
            // the upload once the files settle (a worker)
            Some(managed) => managed.saves.after_close_then(&m.session, done),
            None => done(),
        }
    }
}

/// The matched executable is one the session proved.
fn detect(key: &str, matched: &str) -> bool {
    let executable = paths::realpath(Path::new(matched));
    let reporter = PLAYTIME.get();
    with_sessions(|s| {
        let Some(m) = s.get_mut(key) else {
            return false;
        };
        let current = epic_managed::managed()
            .is_some_and(|managed| managed.runtime.current(&m.session.target));
        if !current
            || executable
                .as_ref()
                .is_none_or(|e| !m.verified.iter().any(|v| paths::same(v, e)))
        {
            return false;
        }
        if !m.detected && m.process_observed {
            m.playtime = reporter.map(|r| {
                r.begin(
                    &m.session.object_id,
                    &m.session.target.context,
                    &m.session.target.artifact_id,
                )
            });
        }
        m.detected = true;
        log::info!(
            "[epic] managed game session detected {key} (reporting playtime: {})",
            m.playtime.is_some()
        );
        true
    })
}

/// Installs the watcher hooks and the playtime reporter (after `epic::init`).
pub fn init() {
    let _ = playtime();
    hydra_launch::watcher::set_managed_launches(Arc::new(Hooks));
}
