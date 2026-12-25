//! The Linux runtime's operations: preparing the compatibility runtime of a
//! Windows Epic build on Linux (the umu probe through
//! `epic-prerequisite-runner.exe --probe`, the effective Proton and its
//! fingerprint, the prefix generation, the receipt), the prerequisites
//! inside the prefix, path mapping through umu's `getcompatpath` /
//! `getnativepath`, the prefix leases and their per-prefix queue (with the
//! retained cleanups), the launch's checks and environment and winetricks.
//!
//! Everything that touches the machine beyond files goes through `Host`
//! (the bundled umu-run and Legendary's Python, Wine's prefix rules, the
//! `/proc` scan and the supervised tool runs), so the logic is tested with
//! fixtures and a fake host; nothing here downloads a runtime by itself.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::cancel::Cancel;
use crate::error::{EpicError, Result, err};
use crate::installation::Installed;
use crate::linux::{
    self, Context, PATH_TIMEOUT, PREPARE_TIMEOUT, ProtonPathDecoder, Receipt, prefix_ready,
};
use crate::managed::{self, Owner};
use crate::prerequisites::{PREREQUISITE_TIMEOUT, parse_arguments};
use crate::supervised;

/// The umu-run managed integrations may use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SupervisedUmu {
    pub binary: PathBuf,
    pub version: String,
    pub sha256: String,
}

/// The game record's own compatibility choices.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GameChoices {
    pub wine_prefix_path: Option<String>,
    pub proton_path: Option<String>,
}

/// A supervised tool run.
pub trait Tool: Send + Sync {
    /// The wrapper's exit: `Some(code)`, `None` for a signal.
    fn wait_exit(&self) -> Option<i32>;
    /// (stdout, stderr) once it closed, or its failure.
    fn output(&self) -> Result<(String, String)>;
    fn wait_tree_exit(&self) -> Result<()>;
    fn terminate(&self) -> Result<()>;
    /// The wrapper's pid (`handle.pid`).
    fn pid(&self) -> u32 {
        0
    }
    /// The `HYDRA_EPIC_INVOCATION_ID` of the run.
    fn invocation_id(&self) -> String {
        String::new()
    }
    /// The wrapper's kernel start ticks.
    fn root_start_time(&self) -> Option<String> {
        None
    }
    /// The wrapper's exit when it comes within `timeout`: `Some(Some(code))`,
    /// `Some(None)` for a signal, `None` while it still runs.
    fn exit_within(&self, timeout: Duration) -> Option<Option<i32>> {
        let _ = timeout;
        Some(self.wait_exit())
    }
}

impl Tool for supervised::Handle {
    fn wait_exit(&self) -> Option<i32> {
        supervised::Handle::wait_exit(self, None).flatten()
    }

    fn pid(&self) -> u32 {
        self.pid
    }

    fn invocation_id(&self) -> String {
        self.invocation_id.clone()
    }

    fn root_start_time(&self) -> Option<String> {
        self.root_start_time.clone()
    }

    fn exit_within(&self, timeout: Duration) -> Option<Option<i32>> {
        supervised::Handle::wait_exit(self, Some(timeout))
    }

    fn output(&self) -> Result<(String, String)> {
        supervised::Handle::output(self)
    }

    fn wait_tree_exit(&self) -> Result<()> {
        supervised::Handle::wait_tree_exit(self)
    }

    fn terminate(&self) -> Result<()> {
        supervised::Handle::terminate(self)
    }
}

/// What the runtime needs from the app and the machine.
pub trait Host: Send + Sync {
    /// The app's data folder (the managed workspaces' root).
    fn user_data(&self) -> PathBuf;
    /// Legendary's private Python (`python-runner`).
    fn python_runner(&self) -> Option<PathBuf>;
    fn supervised_umu(&self) -> SupervisedUmu;
    /// `epic-prerequisite-runner.exe`.
    fn prerequisite_helper(&self) -> PathBuf;
    /// The `defaultWinePrefixPath` preference, else Wine's default prefix
    /// folder.
    fn default_prefix_root(&self) -> Option<PathBuf>;
    /// The `defaultProtonPath` preference.
    fn default_proton_path(&self) -> Option<PathBuf>;
    /// A prefix path, resolved by Wine's rules.
    fn resolve_prefix(&self, path: &Path) -> Option<PathBuf>;
    /// The folder is a valid Proton.
    fn valid_proton(&self, path: &Path) -> bool;
    /// Something runs in the prefix.
    fn prefix_busy(&self, prefix: &Path) -> bool;
    /// Starts a supervised tool run.
    fn spawn(&self, options: supervised::Options) -> Result<Arc<dyn Tool>>;
}

pub struct Lease {
    pub id: String,
    prefix: PathBuf,
    state: Arc<Shared>,
}

impl Lease {
    pub fn prefix(&self) -> &Path {
        &self.prefix
    }

    /// release(): the prefix is free again (when this lease still holds it).
    pub fn release(&self) {
        release(&self.state, &self.prefix, &self.id);
    }
}

fn release(state: &Shared, prefix: &Path, id: &str) {
    let mut s = state.lock();
    if s.active.get(prefix).is_some_and(|a| a == id) {
        s.active.remove(prefix);
    }
}

/// Tool trees that didn't stop, and the lease they hold.
#[derive(Default)]
struct Pending {
    handles: Vec<Arc<dyn Tool>>,
    release: Option<String>,
}

#[derive(Default)]
struct State {
    /// The waiters of each prefix, the first one runs.
    queues: HashMap<PathBuf, VecDeque<u64>>,
    next_ticket: u64,
    /// Each busy prefix and its lease.
    active: HashMap<PathBuf, String>,
    pending: HashMap<PathBuf, Pending>,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    turn: Condvar,
}

impl Shared {
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The runtime is being prepared (with umu's message), ready, or the launch
/// failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Progress(Option<String>),
    Ready,
    Failed(String),
}

/// data/epic-linux-runtime-manifest.json: the umu-run the protocol was
/// checked with, and the managed (updater) versions also allowed.
const RUNTIME_MANIFEST: &str = include_str!("../data/epic-linux-runtime-manifest.json");

/// The umu updater's copy when the manifest lists its version and it hashes
/// to it (20 MiB at most), else the bundled one.
pub fn supervised_umu(managed: Option<&Path>, bundled: PathBuf) -> SupervisedUmu {
    let manifest: Value = serde_json::from_str(RUNTIME_MANIFEST).unwrap_or(Value::Null);
    let umu = &manifest["umu"];
    if let Some(managed) = managed {
        let version = managed
            .parent()
            .and_then(Path::file_name)
            .map(|v| v.to_string_lossy().into_owned())
            .unwrap_or_default();
        let contract = umu["compatibleManagedRuntimes"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|entry| entry["version"].as_str() == Some(version.as_str()));
        if let Some(sha256) = contract.and_then(|c| c["sha256"].as_str()) {
            let fits = std::fs::metadata(managed)
                .is_ok_and(|m| m.is_file() && m.len() <= linux::MANAGED_UMU_MAX_BYTES);
            if fits && file_hash(managed, None).ok().as_deref() == Some(sha256) {
                return SupervisedUmu {
                    binary: managed.to_path_buf(),
                    version,
                    sha256: sha256.to_string(),
                };
            }
        }
        // ("Using bundled UMU for managed integrations": the caller logs it)
    }
    SupervisedUmu {
        binary: bundled,
        version: umu["version"]
            .as_str()
            .unwrap_or(linux::UMU_VERSION)
            .to_string(),
        sha256: umu["sha256"]
            .as_str()
            .unwrap_or(linux::SUPERVISED_UMU_SHA256)
            .to_string(),
    }
}

/// A Linux game launch: the resolved command
/// (`<python-runner> <umu-run> <game.exe> <Epic args> [options]`, wrapped
/// in gamemoderun when asked), its environment, and the launch options'
/// tokens for the Epic argument guard.
pub struct GameLaunch {
    pub command: PathBuf,
    pub args: Vec<String>,
    pub working_directory: PathBuf,
    /// Epic's environment, then the launch options' (the runtime's wins).
    pub epic_environment: Vec<(String, String)>,
    pub options_environment: Vec<(String, String)>,
    pub launch_options: Vec<String>,
    pub mangohud: bool,
    pub cancel: Cancel,
    pub on_status: Option<StatusListener>,
    /// The process watcher already saw the game (the launch can't fail then).
    pub was_game_detected: Arc<dyn Fn() -> bool + Send + Sync>,
}

/// A wrapper that exits within 2 s without a clean exit, before the game was
/// detected and with nothing left in the prefix, is a failed launch; a later
/// such exit only reports the failure status.
pub fn observe_launch(
    tool: &Arc<dyn Tool>,
    cancel: &Cancel,
    on_status: Option<StatusListener>,
    was_game_detected: Arc<dyn Fn() -> bool + Send + Sync>,
    has_game_processes: Arc<dyn Fn() -> bool + Send + Sync>,
    observation: Duration,
) -> Result<()> {
    cancel.check()?;
    let report = {
        let cancel = cancel.clone();
        move |exit: Option<i32>| -> bool {
            if cancel.is_cancelled() || was_game_detected() || exit == Some(0) {
                return false;
            }
            // a wrapper failure alone doesn't prove the game failed
            if has_game_processes() || cancel.is_cancelled() || was_game_detected() {
                return false;
            }
            if let Some(status) = &on_status {
                status(Status::Failed("compatibility-launch-failed".into()));
            }
            true
        }
    };
    let deadline = std::time::Instant::now() + observation;
    let mut early = None;
    while !cancel.is_cancelled() {
        let now = std::time::Instant::now();
        if now >= deadline {
            break;
        }
        if let Some(exit) = tool.exit_within((deadline - now).min(Duration::from_millis(100))) {
            early = Some(exit);
            break;
        }
    }
    cancel.check()?;
    match early {
        Some(exit) if report(exit) => err("compatibility-launch-failed"),
        Some(_) => Ok(()),
        None => {
            let tool = tool.clone();
            std::thread::spawn(move || {
                let exit = tool.wait_exit();
                report(exit);
            });
            Ok(())
        }
    }
}

pub type StatusListener = Arc<dyn Fn(Status) + Send + Sync>;

#[derive(Clone, Default)]
pub struct Preparation {
    pub cancel: Cancel,
    pub offline: bool,
    pub build_version: Option<String>,
    pub install_path: PathBuf,
    pub on_status: Option<StatusListener>,
}

/// The target of a preparation (owner, artifact, platform).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeTarget {
    pub owner: Owner,
    pub artifact_id: String,
    pub platform: String,
}

/// Where a run's tool output goes.
#[derive(Default)]
struct RunOptions {
    cwd: Option<PathBuf>,
    verb: Option<&'static str>,
    capture: bool,
    on_line: Option<Box<dyn FnMut(&str) + Send>>,
    timeout: Option<Duration>,
    debug: bool,
}

pub struct LinuxRuntime {
    host: Arc<dyn Host>,
    shared: Arc<Shared>,
}

fn file_hash(file: &Path, cancel: Option<&Cancel>) -> Result<String> {
    use std::io::Read;
    let mut input = std::fs::File::open(file).map_err(|_| EpicError::new("invalid-path"))?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        if let Some(cancel) = cancel {
            cancel.check()?;
        }
        let read = input
            .read(&mut buffer)
            .map_err(|_| EpicError::new("invalid-path"))?;
        if read == 0 {
            break;
        }
        hash.update(&buffer[..read]);
    }
    Ok(format!("{:x}", hash.finalize()))
}

fn realpath(path: &Path) -> Option<PathBuf> {
    dunce::canonicalize(path).ok()
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// A mapped folder and a file name joined as a Windows path.
fn win32_join(directory: &str, name: &str) -> String {
    format!("{}\\{name}", directory.trim_end_matches(['\\', '/']))
}

/// Absolute as on Linux (a native absolute path also counts, for tests on
/// Windows).
fn absolute(path: &str) -> bool {
    path.starts_with('/') || Path::new(path).is_absolute()
}

impl LinuxRuntime {
    pub fn new(host: Arc<dyn Host>) -> Self {
        LinuxRuntime {
            host,
            shared: Arc::default(),
        }
    }

    fn receipt_workspace(&self, target: &RuntimeTarget) -> PathBuf {
        managed::workspace_path(
            &self.host.user_data(),
            &target.owner,
            &target.artifact_id,
            &target.platform,
        )
    }

    fn load_receipt(&self, target: &RuntimeTarget) -> Result<Option<Receipt>> {
        linux::load_receipt(
            &self.receipt_workspace(target),
            &target.artifact_id,
            &target.platform,
        )
    }

    fn write_receipt(&self, target: &RuntimeTarget, receipt: &Receipt) -> Result<()> {
        linux::write_private_json(
            &linux::receipt_path(&self.receipt_workspace(target)),
            &receipt.to_json(),
        )
    }

    // ---- the prefix queue and leases ---------------------------------------

    /// One operation per prefix at a time, in order; a waiter cancelled
    /// before its turn leaves at once, a running one finishes.
    fn serialize<T>(
        &self,
        prefix: &Path,
        cancel: &Cancel,
        operation: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        let ticket = {
            let mut s = self.shared.lock();
            s.next_ticket += 1;
            let ticket = s.next_ticket;
            s.queues
                .entry(prefix.to_path_buf())
                .or_default()
                .push_back(ticket);
            ticket
        };
        let leave = |s: &mut State| {
            if let Some(queue) = s.queues.get_mut(prefix) {
                queue.retain(|t| *t != ticket);
                if queue.is_empty() {
                    s.queues.remove(prefix);
                }
            }
        };
        {
            let mut s = self.shared.lock();
            loop {
                if s.queues.get(prefix).and_then(|q| q.front()) == Some(&ticket) {
                    break;
                }
                if cancel.is_cancelled() {
                    leave(&mut s);
                    drop(s);
                    self.shared.turn.notify_all();
                    return Err(EpicError::cancelled());
                }
                s = self
                    .shared
                    .turn
                    .wait_timeout(s, Duration::from_millis(100))
                    .unwrap_or_else(|e| e.into_inner())
                    .0;
            }
        }
        let result = cancel.check().and_then(|()| operation());
        leave(&mut self.shared.lock());
        self.shared.turn.notify_all();
        result
    }

    /// Stop the retained trees, then free their lease.
    fn retry_cleanup(&self, prefix: &Path) -> Result<()> {
        let Some(pending) = self.shared.lock().pending.remove(prefix) else {
            return Ok(());
        };
        let mut left = Vec::new();
        for handle in pending.handles {
            if handle.terminate().is_err() {
                left.push(handle);
            }
        }
        if !left.is_empty() {
            self.shared.lock().pending.insert(
                prefix.to_path_buf(),
                Pending {
                    handles: left,
                    release: pending.release,
                },
            );
            return err("cleanup-failed");
        }
        if let Some(id) = pending.release {
            release(&self.shared, prefix, &id);
        }
        Ok(())
    }

    /// One prefix, or every one with retained trees.
    pub fn retry_cleanups(&self, prefix: Option<&Path>) -> Result<()> {
        let prefixes: Vec<PathBuf> = match prefix {
            Some(p) => vec![p.to_path_buf()],
            None => self.shared.lock().pending.keys().cloned().collect(),
        };
        let mut failed = false;
        for prefix in prefixes {
            failed |= self
                .serialize(&prefix, &Cancel::new(), || self.retry_cleanup(&prefix))
                .is_err();
        }
        if failed {
            err("cleanup-failed")
        } else {
            Ok(())
        }
    }

    /// The prefix for one caller, when nothing runs in it.
    fn reserve(&self, prefix: &Path) -> Result<Lease> {
        self.retry_cleanup(prefix)?;
        let id = uuid::Uuid::new_v4().to_string();
        {
            let mut s = self.shared.lock();
            if s.active.contains_key(prefix) {
                return err("compatibility-prefix-busy");
            }
            // reserved before the /proc scan so competing callers can't pass
            s.active.insert(prefix.to_path_buf(), id.clone());
        }
        let lease = Lease {
            id,
            prefix: prefix.to_path_buf(),
            state: self.shared.clone(),
        };
        if self.host.prefix_busy(prefix) {
            lease.release();
            return err("compatibility-prefix-busy");
        }
        Ok(lease)
    }

    pub fn is_active(&self, prefix: &Path) -> bool {
        self.shared.lock().active.contains_key(prefix)
    }

    fn holds(&self, prefix: &Path, id: &str) -> bool {
        self.shared
            .lock()
            .active
            .get(prefix)
            .is_some_and(|a| a == id)
    }

    /// The prefix for a launch or a tool.
    pub fn acquire_session(&self, context: &Context, cancel: &Cancel) -> Result<Lease> {
        self.serialize(&context.wine_prefix_path, cancel, || {
            let lease = self.reserve(&context.wine_prefix_path)?;
            if let Err(error) = cancel.check() {
                lease.release();
                return Err(error);
            }
            Ok(lease)
        })
    }

    /// `task` with the prefix reserved (or under `allowed_lease`, which must
    /// still hold it); never on a prefix something runs in.
    pub fn with_prefix_mutation<T>(
        &self,
        prefix: &Path,
        allowed_lease: Option<&str>,
        cancel: &Cancel,
        task: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        self.serialize(prefix, cancel, || {
            if let Some(id) = allowed_lease {
                if !self.holds(prefix, id) {
                    return err("compatibility-prefix-busy");
                }
                return task();
            }
            let lease = self.reserve(prefix)?;
            let result = cancel.check().and_then(|()| task());
            let mut s = self.shared.lock();
            match s.pending.get_mut(prefix) {
                // the retained trees keep the prefix until they are gone
                Some(pending) => pending.release = Some(lease.id.clone()),
                None => {
                    drop(s);
                    lease.release();
                }
            }
            result
        })
    }

    // ---- the runtime choices -------------------------------------------------

    /// The game's prefix, else `<root>/epic/<owner+artifact key>`.
    pub fn resolve_prefix_path(
        &self,
        game: &GameChoices,
        owner: &Owner,
        artifact_id: &str,
    ) -> Result<PathBuf> {
        let requested = match game.wine_prefix_path.as_deref().filter(|p| !p.is_empty()) {
            Some(path) => PathBuf::from(path),
            None => linux::default_prefix(
                &self
                    .host
                    .default_prefix_root()
                    .unwrap_or_else(|| self.host.user_data().join("wine-prefixes")),
                owner,
                artifact_id,
            ),
        };
        match self.host.resolve_prefix(&requested) {
            Some(resolved) if absolute(&text(&resolved)) => Ok(resolved),
            _ => err("compatibility-prefix-invalid"),
        }
    }

    /// The prefix path, resolved through the host.
    pub fn resolve_prefix(&self, path: &Path) -> Option<PathBuf> {
        self.host.resolve_prefix(path)
    }

    /// The game's, else the global one, else umu's own.
    fn selected_proton(&self, game: &GameChoices) -> Result<(PathBuf, &'static str)> {
        let unavailable = || EpicError::new("compatibility-runtime-unavailable");
        if let Some(path) = game.proton_path.as_deref().filter(|p| !p.is_empty())
            && self.host.valid_proton(Path::new(path))
        {
            return Ok((realpath(Path::new(path)).ok_or_else(unavailable)?, "game"));
        }
        if let Some(path) = self.host.default_proton_path()
            && self.host.valid_proton(&path)
        {
            return Ok((realpath(&path).ok_or_else(unavailable)?, "global"));
        }
        Ok((PathBuf::from("UMU-Proton"), "umu"))
    }

    /// (prefix, Proton name, source).
    pub fn compatibility(
        &self,
        game: &GameChoices,
        owner: &Owner,
        artifact_id: &str,
    ) -> Result<(PathBuf, String, &'static str)> {
        let (path, source) = self.selected_proton(game)?;
        let name = if source == "umu" {
            "UMU-Proton".to_string()
        } else {
            path.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        Ok((
            self.resolve_prefix_path(game, owner, artifact_id)?,
            name,
            source,
        ))
    }

    /// At Linux startup, each managed Windows install's leftover ownership
    /// token goes while its prefix is idle, unless the receipt says the
    /// install was last prepared in another prefix than the one chosen now (a
    /// game launched before the restart may still use the token) or anything
    /// can't be read. Returns (removed, preserved).
    pub fn reconcile_ownership_tokens(&self, games: &[Map<String, Value>]) -> (usize, usize) {
        let (mut removed, mut preserved) = (0, 0);
        for game in games {
            let Some(installation) = game
                .get("epicInstallation")
                .and_then(Value::as_object)
                .filter(|i| i.get("platform").and_then(Value::as_str) == Some("Windows"))
            else {
                continue;
            };
            if game.get("shop").and_then(Value::as_str) != Some("epic") {
                continue;
            }
            match self.reconcile_ownership_token(game, installation) {
                Ok(true) => removed += 1,
                Ok(false) => {}
                // unreadable paths or processes keep the token; a later
                // launch in a stopped prefix reserves it again
                Err(_) => preserved += 1,
            }
        }
        (removed, preserved)
    }

    fn reconcile_ownership_token(
        &self,
        game: &Map<String, Value>,
        installation: &Map<String, Value>,
    ) -> Result<bool> {
        let invalid = || EpicError::new("invalid-path");
        let target = RuntimeTarget {
            owner: crate::installation::parse_owner(installation.get("owner"))
                .ok_or_else(invalid)?,
            artifact_id: installation
                .get("artifactId")
                .and_then(Value::as_str)
                .ok_or_else(invalid)?
                .to_string(),
            platform: "Windows".into(),
        };
        let object_id = game
            .get("objectId")
            .and_then(Value::as_str)
            .ok_or_else(invalid)?;
        let prefix = self.resolve_prefix_path(
            &crate::cloud_saves::game_choices(game),
            &target.owner,
            &target.artifact_id,
        )?;
        // Preferences may choose another prefix now while a game launched
        // before the restart still uses this workspace's token: only the
        // durable receipt tells which context owns it.
        if self.last_prepared_prefix(&target).as_deref() != Some(prefix.as_path()) {
            return err("compatibility-prefix-busy");
        }
        self.with_prefix_mutation(&prefix, None, &Cancel::new(), || {
            // again under the prefix's lease: a preparation meanwhile could
            // have replaced the receipt
            if self.last_prepared_prefix(&target).as_deref() != Some(prefix.as_path()) {
                return err("compatibility-prefix-busy");
            }
            linux::dispose_ownership_token_if_stopped(
                &managed::workspace_path(
                    &self.host.user_data(),
                    &target.owner,
                    &target.artifact_id,
                    &target.platform,
                ),
                object_id,
            )
        })
    }

    /// The receipt's prefix, nothing selected.
    pub fn last_prepared_prefix(&self, target: &RuntimeTarget) -> Option<PathBuf> {
        if target.platform != "Windows" {
            return None;
        }
        let receipt = self.load_receipt(target).ok()??;
        absolute(&receipt.wine_prefix_path)
            .then(|| {
                self.host
                    .resolve_prefix(Path::new(&receipt.wine_prefix_path))
            })
            .flatten()
    }

    /// The real folder and its `proton` and `toolmanifest.vdf` hashes.
    pub fn proton_fingerprint(&self, directory: &Path) -> Result<String> {
        let unavailable = || EpicError::new("compatibility-runtime-unavailable");
        let real = realpath(directory).ok_or_else(unavailable)?;
        if !self.host.valid_proton(&real) {
            return Err(unavailable());
        }
        let proton = file_hash(&real.join("proton"), None).map_err(|_| unavailable())?;
        let manifest =
            file_hash(&real.join("toolmanifest.vdf"), None).map_err(|_| unavailable())?;
        Ok(linux::digest(&json!([text(&real), proton, manifest])))
    }

    // ---- tool runs -------------------------------------------------------------

    /// Runs `<python> <umu-run> <executable> <args>` in the prefix with the
    /// runtime environment; a failed exit is
    /// `compatibility-runtime-download-failed`; a tree that won't stop is
    /// retained for a later cleanup (`cleanup-failed`).
    fn run_tool(
        &self,
        context: &Context,
        executable: &str,
        args: &[String],
        cancel: &Cancel,
        options: RunOptions,
    ) -> Result<(String, String)> {
        cancel.check()?;
        let mut environment = linux::runtime_environment(context);
        for (key, value) in [
            ("PROTON_VERB", options.verb.unwrap_or("waitforexitandrun")),
            ("UMU_LOG", if options.debug { "debug" } else { "error" }),
        ] {
            if let Some(entry) = environment.iter_mut().find(|(k, _)| k == key) {
                entry.1 = value.to_string();
            }
        }
        let handle = self.host.spawn(supervised::Options {
            executable: context.python_runner_path.clone(),
            args: [text(&context.umu_binary_path), executable.to_string()]
                .into_iter()
                .chain(args.iter().cloned())
                .collect(),
            cwd: options
                .cwd
                .unwrap_or_else(|| context.wine_prefix_path.clone()),
            game_launch: false,
            environment,
            cancel: Some(cancel.clone()),
            timeout: Some(options.timeout.unwrap_or(PREPARE_TIMEOUT)),
            capture_output: options.capture,
            on_line: options.on_line,
        })?;
        let result = (|| {
            let exit = handle.wait_exit();
            let output = handle.output();
            handle.wait_tree_exit()?;
            cancel.check()?;
            let output = output?;
            if exit != Some(0) {
                return err("compatibility-runtime-download-failed");
            }
            Ok(output)
        })();
        if result.is_err() && handle.terminate().is_err() {
            self.shared
                .lock()
                .pending
                .entry(context.wine_prefix_path.clone())
                .or_default()
                .handles
                .push(handle);
            return err("cleanup-failed");
        }
        result
    }

    // ---- preparing the runtime ------------------------------------------------

    /// Prepares the compatibility runtime.
    pub fn prepare(
        &self,
        game: &GameChoices,
        target: &RuntimeTarget,
        options: &Preparation,
    ) -> Result<Context> {
        if !cfg!(all(target_os = "linux", target_arch = "x86_64")) || target.platform != "Windows" {
            return err("unsupported-platform");
        }
        let prefix = self.resolve_prefix_path(game, &target.owner, &target.artifact_id)?;
        self.with_prefix_mutation(&prefix, None, &options.cancel, || {
            self.prepare_unlocked(game, target, &prefix, options)
        })
    }

    fn prepare_unlocked(
        &self,
        game: &GameChoices,
        target: &RuntimeTarget,
        prefix: &Path,
        options: &Preparation,
    ) -> Result<Context> {
        options.cancel.check()?;
        let invalid = || EpicError::new("invalid-path");
        let unavailable = || EpicError::new("compatibility-runtime-unavailable");
        if !absolute(&text(&options.install_path)) {
            return Err(invalid());
        }
        let install_path = realpath(&options.install_path).ok_or_else(invalid)?;
        if !install_path.is_dir() {
            return Err(invalid());
        }
        if self.host.prefix_busy(prefix) {
            return err("compatibility-prefix-busy");
        }
        let python_runner_path = self.host.python_runner().ok_or_else(unavailable)?;
        let umu = self.host.supervised_umu();
        if file_hash(&umu.binary, None).ok().as_deref() != Some(umu.sha256.as_str()) {
            return Err(unavailable());
        }
        let (selected, source) = self.selected_proton(game)?;
        let receipt = self.load_receipt(target)?;
        if let Some(receipt) = receipt
            .as_ref()
            .filter(|r| Path::new(&r.wine_prefix_path) != prefix)
        {
            if !absolute(&receipt.wine_prefix_path) {
                return err("compatibility-prefix-invalid");
            }
            let previous = self
                .host
                .resolve_prefix(Path::new(&receipt.wine_prefix_path));
            let busy = previous
                .as_ref()
                .is_none_or(|p| self.is_active(p) || self.host.prefix_busy(p));
            if busy {
                return err("compatibility-prefix-busy");
            }
        }
        let had_prefix = prefix_ready(prefix);
        let mut context = Context {
            python_runner_path,
            umu_binary_path: umu.binary.clone(),
            umu_version: umu.version.clone(),
            umu_fingerprint: umu.sha256.clone(),
            install_path,
            proton_path: selected.clone(),
            proton_fingerprint: String::new(),
            wine_prefix_path: prefix.to_path_buf(),
            prefix_generation: String::new(),
            game_id: linux::umu_game_id(&target.artifact_id),
            offline: options.offline,
        };
        let build_version = options.build_version.clone();
        if context.offline {
            let Some(receipt) = receipt.as_ref() else {
                return Err(unavailable());
            };
            let matches = build_version.is_some()
                && receipt.build_version == build_version
                && receipt.umu_version == context.umu_version
                && receipt.umu_fingerprint == context.umu_fingerprint
                && Path::new(&receipt.install_path) == context.install_path
                && Path::new(&receipt.wine_prefix_path) == prefix
                && had_prefix
                && absolute(&receipt.proton_path)
                && (source == "umu" || selected == Path::new(&receipt.proton_path));
            if !matches {
                return Err(unavailable());
            }
            context.proton_path =
                realpath(Path::new(&receipt.proton_path)).ok_or_else(unavailable)?;
            context.proton_fingerprint = self.proton_fingerprint(&context.proton_path)?;
            context.prefix_generation = linux::read_prefix_generation(prefix).unwrap_or_default();
            if context.proton_fingerprint != receipt.proton_fingerprint
                || context.prefix_generation != receipt.prefix_generation
            {
                return Err(unavailable());
            }
            return Ok(context);
        }
        create_private_dir_all(prefix).map_err(|_| invalid())?;
        if let Some(status) = &options.on_status {
            status(Status::Progress(None));
        }
        let helper = self.host.prerequisite_helper();
        if !helper.is_file() {
            return Err(unavailable());
        }
        // UMU createprefix exits 1 on purpose: a shipped benign PE probe
        // proves both the prefix and real Windows execution instead.
        let decoder = Arc::new(Mutex::new(ProtonPathDecoder::default()));
        let sink = decoder.clone();
        self.run_tool(
            &context,
            &text(&helper),
            &["--probe".to_string()],
            &options.cancel,
            RunOptions {
                capture: true,
                debug: true,
                on_line: Some(Box::new(move |line| {
                    let _ = sink
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push(&format!("{line}\n"));
                })),
                ..RunOptions::default()
            },
        )
        .map_err(|error| {
            if error.is("cleanup-failed") {
                error
            } else if options.cancel.is_cancelled() {
                EpicError::cancelled()
            } else {
                EpicError::new("compatibility-runtime-download-failed")
            }
        })?;
        let decoder = std::mem::take(&mut *decoder.lock().unwrap_or_else(|e| e.into_inner()));
        let effective = decoder.finish().ok_or_else(unavailable)?;
        context.proton_path = realpath(Path::new(&effective)).ok_or_else(unavailable)?;
        context.proton_fingerprint = self.proton_fingerprint(&context.proton_path)?;
        context.prefix_generation = linux::prefix_generation(prefix, !had_prefix)?;
        options.cancel.check()?;
        let keep_prerequisite = receipt.as_ref().is_some_and(|r| {
            r.prefix_generation == context.prefix_generation
                && r.proton_fingerprint == context.proton_fingerprint
                && r.umu_version == context.umu_version
                && r.umu_fingerprint == context.umu_fingerprint
                && r.build_version == build_version
                && Path::new(&r.install_path) == context.install_path
        });
        self.write_receipt(
            target,
            &Receipt {
                umu_version: context.umu_version.clone(),
                umu_fingerprint: context.umu_fingerprint.clone(),
                artifact_id: target.artifact_id.clone(),
                platform: target.platform.clone(),
                build_version,
                install_path: text(&context.install_path),
                wine_prefix_path: text(prefix),
                prefix_generation: context.prefix_generation.clone(),
                proton_path: text(&context.proton_path),
                proton_fingerprint: context.proton_fingerprint.clone(),
                prerequisite: receipt
                    .filter(|_| keep_prerequisite)
                    .and_then(|r| r.prerequisite),
            },
        )?;
        if let Some(status) = &options.on_status {
            status(Status::Ready);
        }
        Ok(context)
    }

    // ---- path mapping -----------------------------------------------------------

    /// The prefix's Windows path for a Linux one, checked by mapping it back;
    /// a missing file maps its folder and appends a valid Windows name.
    pub fn map_path(&self, context: &Context, posix: &Path, cancel: &Cancel) -> Result<String> {
        let invalid = || EpicError::new("invalid-path");
        let Some(canonical) = realpath(posix) else {
            let name = posix
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if name.is_empty()
                || name == "."
                || name == ".."
                || name.contains(['<', '>', ':', '"', '|', '?', '*', '\\', '\0'])
            {
                return Err(invalid());
            }
            let parent = posix.parent().and_then(realpath).ok_or_else(invalid)?;
            return Ok(win32_join(&self.map_path(context, &parent, cancel)?, &name));
        };
        if text(&canonical).contains('\0') {
            return Err(invalid());
        }
        let run = |path: &str, verb: &'static str| {
            self.run_tool(
                context,
                path,
                &[],
                cancel,
                RunOptions {
                    verb: Some(verb),
                    capture: true,
                    timeout: Some(PATH_TIMEOUT),
                    ..RunOptions::default()
                },
            )
        };
        let mapped = linux::parse_mapped_path(&run(&text(&canonical), "getcompatpath")?.0, true)?;
        let roundtrip = linux::parse_mapped_path(&run(&mapped, "getnativepath")?.0, false)?;
        let roundtrip = PathBuf::from(roundtrip);
        let back = realpath(&roundtrip).unwrap_or_else(|| {
            let parent = roundtrip
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_default();
            crate::paths::normalize(&parent).join(roundtrip.file_name().unwrap_or_default())
        });
        if back != canonical {
            return Err(invalid());
        }
        Ok(mapped)
    }

    // ---- prerequisites --------------------------------------------------------------

    /// The prepared runtime, with the build's prerequisites (`prereq_info`)
    /// run inside the prefix through the helper once per build, executable,
    /// arguments, prefix generation and Proton (the receipt remembers the
    /// last run).
    pub fn ensure_prerequisites(
        &self,
        game: &GameChoices,
        target: &RuntimeTarget,
        installed: &Installed,
        cancel: &Cancel,
        offline: bool,
        on_status: Option<StatusListener>,
    ) -> Result<Context> {
        let prefix = self.resolve_prefix_path(game, &target.owner, &target.artifact_id)?;
        let options = Preparation {
            cancel: cancel.clone(),
            offline,
            build_version: Some(installed.version.clone()),
            install_path: installed.install_path.clone(),
            on_status,
        };
        self.with_prefix_mutation(&prefix, None, cancel, || {
            let context = self.prepare_unlocked(game, target, &prefix, &options)?;
            let required = || EpicError::new("prerequisites-required");
            let info = match installed.raw.get("prereq_info") {
                None | Some(Value::Null) | Some(Value::Bool(false)) => return Ok(context),
                Some(info) => info,
            };
            let (Some(path), Some(args)) = (
                info.get("path").and_then(Value::as_str),
                info.get("args").and_then(Value::as_str),
            ) else {
                return Err(required());
            };
            let executable = crate::paths::resolve_windows_path(&installed.install_path, path)
                .ok()
                .flatten()
                .filter(|e| {
                    let lower = text(e).to_lowercase();
                    lower.ends_with(".exe") || lower.ends_with(".msi")
                })
                .ok_or_else(required)?;
            let args = parse_arguments(args);
            let fingerprint = linux::prerequisite_identity(
                &installed.version,
                &file_hash(&executable, Some(cancel))?,
                &args,
                &context.prefix_generation,
                &context.proton_fingerprint,
            );
            let receipt = self.load_receipt(target)?;
            if receipt.as_ref().and_then(|r| r.prerequisite.as_deref())
                == Some(fingerprint.as_str())
            {
                return Ok(context);
            }
            if offline {
                return Err(required());
            }
            let helper = self.host.prerequisite_helper();
            if !helper.is_file() {
                return err("compatibility-runtime-unavailable");
            }
            let directory = make_temp_dir(&prefix, ".hydra-prerequisite-")
                .map_err(|_| EpicError::new("invalid-path"))?;
            let result =
                self.run_prerequisite(&context, &helper, &directory, &executable, &args, cancel);
            let result = result.and_then(|()| {
                cancel.check()?;
                if self.host.prefix_busy(&prefix) {
                    return err("compatibility-prefix-busy");
                }
                if !prefix_ready(&prefix)
                    || linux::read_prefix_generation(&prefix).as_deref()
                        != Some(context.prefix_generation.as_str())
                    || self.proton_fingerprint(&context.proton_path)? != context.proton_fingerprint
                {
                    return err("compatibility-runtime-unavailable");
                }
                self.write_receipt(
                    target,
                    &Receipt {
                        umu_version: context.umu_version.clone(),
                        umu_fingerprint: context.umu_fingerprint.clone(),
                        artifact_id: target.artifact_id.clone(),
                        platform: target.platform.clone(),
                        build_version: Some(installed.version.clone()),
                        install_path: text(&context.install_path),
                        wine_prefix_path: text(&prefix),
                        prefix_generation: context.prefix_generation.clone(),
                        proton_path: text(&context.proton_path),
                        proton_fingerprint: context.proton_fingerprint.clone(),
                        prerequisite: Some(fingerprint),
                    },
                )
            });
            // a retained tree may still use the request folder
            if !result.as_ref().is_err_and(|e| e.is("cleanup-failed")) {
                let _ = std::fs::remove_dir_all(&directory);
            }
            result.map(|()| context)
        })
    }

    /// The installer's request, then a reboot request when it asked for one
    /// (3010 / 1641).
    fn run_prerequisite(
        &self,
        context: &Context,
        helper: &Path,
        directory: &Path,
        executable: &Path,
        args: &[String],
        cancel: &Cancel,
    ) -> Result<()> {
        let required = || EpicError::new("prerequisites-required");
        let request_file = directory.join("request.json");
        let result_file = directory.join("result.json");
        // one mapping at a time: each one starts umu in the same prefix
        let windows_executable = self.map_path(context, executable, cancel)?;
        let cwd = self.map_path(context, executable.parent().unwrap_or(executable), cancel)?;
        let result_path = self.map_path(context, &result_file, cancel)?;
        let request_path = self.map_path(context, &request_file, cancel)?;
        let execute = |kind: &str, executable: &str, args: &[String]| -> Result<u32> {
            let nonce = uuid::Uuid::new_v4().to_string();
            let _ = std::fs::remove_file(&result_file);
            linux::write_private_json(
                &request_file,
                &json!({
                    "schemaVersion": 1,
                    "kind": kind,
                    "executable": executable,
                    "args": args,
                    "cwd": cwd,
                    "nonce": nonce,
                    "resultPath": result_path,
                }),
            )?;
            self.run_tool(
                context,
                &text(helper),
                std::slice::from_ref(&request_path),
                cancel,
                RunOptions {
                    timeout: Some(PREREQUISITE_TIMEOUT),
                    ..RunOptions::default()
                },
            )?;
            linux::read_private_json(&result_file)
                .ok()
                .and_then(|value| linux::parse_prerequisite_result(&value, &nonce).ok())
                .ok_or_else(required)
        };
        let msi = text(executable).to_lowercase().ends_with(".msi");
        let code = execute(if msi { "msi" } else { "exe" }, &windows_executable, args)?;
        if ![0, 3010, 1641].contains(&code) {
            return Err(required());
        }
        if code != 0 && execute("reboot", "", &[])? != 0 {
            return Err(required());
        }
        Ok(())
    }

    // ---- launching and winetricks -----------------------------------------------------

    /// The launch's checks before the spawn: the lease still holds the
    /// prefix, and the Proton and prefix are the prepared ones.
    pub fn verify_for_launch(&self, context: &Context, lease: &Lease) -> Result<()> {
        if !self.holds(&context.wine_prefix_path, &lease.id) {
            return err("compatibility-prefix-busy");
        }
        if self.proton_fingerprint(&context.proton_path)? != context.proton_fingerprint
            || linux::prefix_generation(&context.wine_prefix_path, false)?
                != context.prefix_generation
        {
            return err("compatibility-runtime-unavailable");
        }
        Ok(())
    }

    /// The prefix's lease still holds (the launch checks it again right
    /// before the spawn).
    pub fn lease_holds(&self, lease: &Lease) -> bool {
        self.holds(&lease.prefix, &lease.id)
    }

    /// With the launch's lease: the prepared Proton and prefix checked again,
    /// Epic's arguments refused in the launch options, the game started
    /// through umu in its own session, `on_spawn` told at once (the watcher's
    /// process proof), then the 2 s observation. A failure terminates what
    /// started (`cleanup-failed` when that fails) and is
    /// `compatibility-launch-failed` unless it was a cancel.
    pub fn launch_game(
        &self,
        context: &Context,
        lease: &Lease,
        launch: GameLaunch,
        on_spawn: impl FnOnce(&Arc<dyn Tool>),
    ) -> Result<Arc<dyn Tool>> {
        launch.cancel.check()?;
        if !self.holds(&context.wine_prefix_path, &lease.id) {
            return err("compatibility-prefix-busy");
        }
        let mut handle: Option<Arc<dyn Tool>> = None;
        let result = (|| {
            self.verify_for_launch(context, lease)?;
            if launch
                .launch_options
                .iter()
                .any(|a| linux::forbidden_launch_option(a))
            {
                return err("invalid-operation");
            }
            launch.cancel.check()?;
            if !self.holds(&context.wine_prefix_path, &lease.id) {
                return err("compatibility-prefix-busy");
            }
            let spawned = self.host.spawn(supervised::Options {
                executable: launch.command.clone(),
                args: launch.args.clone(),
                cwd: launch.working_directory.clone(),
                game_launch: true,
                environment: launch_environment(
                    &launch.epic_environment,
                    &launch.options_environment,
                    context,
                    launch.mangohud,
                ),
                cancel: Some(launch.cancel.clone()),
                timeout: None,
                capture_output: false,
                on_line: None,
            })?;
            handle = Some(spawned.clone());
            // the startup observation may fail: ownership goes out first
            on_spawn(&spawned);
            let host = self.host.clone();
            let prefix = context.wine_prefix_path.clone();
            observe_launch(
                &spawned,
                &launch.cancel,
                launch.on_status.clone(),
                launch.was_game_detected.clone(),
                Arc::new(move || host.prefix_busy(&prefix)),
                linux::LAUNCH_OBSERVATION,
            )?;
            Ok(spawned)
        })();
        match result {
            Ok(spawned) => Ok(spawned),
            Err(error) => {
                if let Some(handle) = handle
                    && handle.terminate().is_err()
                {
                    return err("cleanup-failed");
                }
                if error.is("operation-cancelled") || error.is("cleanup-failed") {
                    Err(error)
                } else {
                    err("compatibility-launch-failed")
                }
            }
        }
    }

    /// `umu-run winetricks --gui` in the prepared prefix (the caller holds
    /// the prefix's session lease until it exits).
    pub fn open_winetricks(&self, context: &Context) -> Result<Arc<dyn Tool>> {
        if !self.is_active(&context.wine_prefix_path) {
            return err("compatibility-prefix-busy");
        }
        if linux::read_prefix_generation(&context.wine_prefix_path).as_deref()
            != Some(context.prefix_generation.as_str())
            || self.proton_fingerprint(&context.proton_path)? != context.proton_fingerprint
        {
            return err("compatibility-runtime-unavailable");
        }
        self.host.spawn(supervised::Options {
            executable: context.python_runner_path.clone(),
            args: vec![
                text(&context.umu_binary_path),
                "winetricks".into(),
                "--gui".into(),
            ],
            cwd: context.wine_prefix_path.clone(),
            game_launch: false,
            environment: linux::runtime_environment(context),
            cancel: None,
            timeout: None,
            capture_output: false,
            on_line: None,
        })
    }
}

/// The game's environment on Linux: Epic's, the launch options', then the
/// runtime's (which wins), and MANGOHUD.
pub fn launch_environment(
    epic: &[(String, String)],
    options: &[(String, String)],
    context: &Context,
    mangohud: bool,
) -> Vec<(String, String)> {
    let mut environment: Vec<(String, String)> = Vec::new();
    let mut set = |key: &str, value: &str| match environment.iter_mut().find(|(k, _)| k == key) {
        Some(entry) => entry.1 = value.to_string(),
        None => environment.push((key.to_string(), value.to_string())),
    };
    for (key, value) in epic
        .iter()
        .chain(options)
        .chain(&linux::runtime_environment(context))
    {
        set(key, value);
    }
    if mangohud {
        set("MANGOHUD", "1");
    }
    environment
}

/// mkdir -p with 0700 folders.
fn create_private_dir_all(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(path)
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir_all(path)
    }
}

/// A new folder `<parent>/<prefix><6 random characters>`.
fn make_temp_dir(parent: &Path, prefix: &str) -> std::io::Result<PathBuf> {
    for _ in 0..16 {
        let suffix: String = uuid::Uuid::new_v4().simple().to_string()[..6].to_string();
        let path = parent.join(format!("{prefix}{suffix}"));
        match std::fs::create_dir(&path) {
            Ok(()) => {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700));
                }
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::ErrorKind::AlreadyExists.into())
}
