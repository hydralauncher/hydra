//! Epic's own cloud saves for managed installs through `legendary
//! sync-saves`, always through a private staging folder (the real save
//! folder is only ever replaced from a verified snapshot, with a backup to
//! roll back to).
//!
//! The save anchor (`epicInstallation.saveAnchor`) remembers the remote
//! manifest and the local digest of the last agreement; a change on both
//! sides is a conflict the user resolves. Launches sync before starting
//! (`before_launch`) and upload after the game closes (`after_close`).
//!
//! On Linux (with the runtime set through `set_linux_runtime`) the save
//! folder lives in the game's Wine prefix: the session carries the prefix
//! and its generation, Epic's variables point inside its user profile, the
//! folder is remembered with the generation it was found in (a new prefix
//! drops the anchor), and file operations hold the prefix, under the
//! launch's lease when it has one.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::cancel::Cancel;
use crate::error::{EpicError, Result, err};
use crate::installation::{
    Installed, Target, owner_matches, read_managed_json, write_managed_json,
};
use crate::linux;
use crate::linux_runtime::{GameChoices, LinuxRuntime};
use crate::paths;
use crate::saves::{
    self, Decision, RemoteManifest, SaveMetadata, Snapshot, assert_command_succeeded, decide,
    parse_anchor, resolve_save_path, same_remote,
};
use crate::service::{InstallationService, installation_of};

const SYNC_TIMEOUT: Duration = Duration::from_secs(5 * 60);
const STABILITY_DELAY: Duration = Duration::from_secs(1);
const STABILITY_ATTEMPTS: usize = 5;

/// What the options modal's Epic section shows.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudSaveState {
    pub epic_object_id: String,
    pub status: String,
    pub supports_cloud_saves: bool,
    pub can_run_offline: Option<bool>,
    pub automatic_sync: bool,
    pub save_path: Option<String>,
    pub pending_upload: bool,
    pub remote_manifest: Option<String>,
    pub phase: Option<String>,
    pub local_modified_at: Option<String>,
    pub remote_modified_at: Option<String>,
    pub error: Option<String>,
}

impl CloudSaveState {
    pub fn unavailable(object_id: &str, error: &str) -> Self {
        CloudSaveState {
            epic_object_id: object_id.to_string(),
            status: "unavailable".into(),
            error: Some(error.to_string()),
            ..Default::default()
        }
    }
}

pub trait SaveHost: Send + Sync {
    /// Every game record (for the running checks across a canonical group).
    fn games(&self) -> Vec<Map<String, Value>>;
    fn is_game_running(&self, shop: &str, object_id: &str) -> bool;
    /// The state changed.
    fn emit(&self, state: &CloudSaveState);
}

pub struct SaveSession {
    pub object_id: String,
    pub target: Target,
    pub installed: Installed,
    pub metadata: SaveMetadata,
    pub save_path: Option<PathBuf>,
    automatic_sync: AtomicBool,
    generation: u64,
    pub save_path_source: Option<String>,
    /// Linux: the effective Wine prefix and its generation.
    pub wine_prefix_path: Option<PathBuf>,
    pub prefix_generation: Option<String>,
    /// The launch owns this lease until its post-exit save operation ends.
    linux_prefix_lease: Mutex<Option<String>>,
}

impl SaveSession {
    pub fn automatic_sync(&self) -> bool {
        self.automatic_sync.load(Ordering::SeqCst)
    }

    /// The Linux prefix lease the session holds.
    pub fn set_linux_prefix_lease(&self, id: &str) {
        *self
            .linux_prefix_lease
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(id.to_string());
    }

    fn linux_prefix_lease(&self) -> Option<String> {
        self.linux_prefix_lease
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

/// The game record's own Wine prefix and Proton.
pub fn game_choices(game: &Map<String, Value>) -> GameChoices {
    let text = |key: &str| {
        game.get(key)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    GameChoices {
        wine_prefix_path: text("winePrefixPath"),
        proton_path: text("protonPath"),
    }
}

/// The cross-provider save file gate: Epic's save operations and Hydra's
/// never overlap. It lives in hydra-core so Hydra's cloud saves take the same
/// one.
pub use hydra_core::save_gate::{is_save_operation_active, with_save_gate};

#[derive(Default)]
struct Slot {
    result: Mutex<Option<CloudSaveState>>,
    done: Condvar,
}

impl Slot {
    fn wait(&self) -> CloudSaveState {
        let mut result = self.result.lock().unwrap_or_else(|e| e.into_inner());
        while result.is_none() {
            result = self.done.wait(result).unwrap_or_else(|e| e.into_inner());
        }
        result.clone().unwrap_or_default()
    }

    fn finish(&self, state: CloudSaveState) {
        *self.result.lock().unwrap_or_else(|e| e.into_inner()) = Some(state);
        self.done.notify_all();
    }
}

struct PostExit {
    cancel: Cancel,
    command_started: AtomicBool,
    slot: Slot,
}

pub struct ConflictChoice {
    pub remote_manifest: Option<String>,
    pub remote_modified_at: Option<String>,
    /// "local" or "remote"
    pub value: String,
}

pub struct CloudSaves {
    installation: Arc<InstallationService>,
    host: Arc<dyn SaveHost>,
    states: Mutex<HashMap<String, CloudSaveState>>,
    operations: Mutex<HashMap<String, Arc<Slot>>>,
    post_exits: Mutex<HashMap<String, Arc<PostExit>>>,
    sessions: Mutex<HashMap<String, Arc<SaveSession>>>,
    launching: Mutex<HashSet<String>>,
    cancels: Mutex<Vec<Cancel>>,
    generation: AtomicU64,
    linux: Mutex<Option<Arc<LinuxRuntime>>>,
}

fn error_code(error: &EpicError) -> String {
    if error.is("process-failed") {
        "save-sync-failed".into()
    } else {
        error.code().to_string()
    }
}

impl CloudSaves {
    pub fn new(installation: Arc<InstallationService>, host: Arc<dyn SaveHost>) -> Arc<Self> {
        Arc::new(CloudSaves {
            installation,
            host,
            states: Mutex::new(HashMap::new()),
            operations: Mutex::new(HashMap::new()),
            post_exits: Mutex::new(HashMap::new()),
            sessions: Mutex::new(HashMap::new()),
            launching: Mutex::new(HashSet::new()),
            cancels: Mutex::new(Vec::new()),
            generation: AtomicU64::new(0),
            linux: Mutex::new(None),
        })
    }

    /// The Linux compatibility runtime (Linux only): sessions then live in
    /// the game's prefix.
    pub fn set_linux_runtime(&self, runtime: Arc<LinuxRuntime>) {
        *self.linux.lock().unwrap_or_else(|e| e.into_inner()) = Some(runtime);
    }

    fn linux(&self) -> Option<Arc<LinuxRuntime>> {
        self.linux.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The prefix is still the game's, of the same generation.
    fn assert_prefix_current(&self, session: &SaveSession) -> Result<()> {
        let Some(prefix) = session.wine_prefix_path.as_ref() else {
            return Ok(());
        };
        let invalid = || EpicError::new("compatibility-prefix-invalid");
        let linux = self.linux().ok_or_else(invalid)?;
        let game = self.game(&session.object_id).ok_or_else(invalid)?;
        let generation = linux::read_prefix_generation(prefix);
        if session.prefix_generation.is_none()
            || generation != session.prefix_generation
            || linux
                .resolve_prefix_path(
                    &game_choices(&game),
                    &session.target.owner,
                    &session.target.artifact_id,
                )
                .ok()
                .as_ref()
                != Some(prefix)
        {
            return Err(invalid());
        }
        self.assert_current(session, None)
    }

    /// A file operation of the session, holding the prefix.
    fn in_prefix<T>(
        &self,
        session: &SaveSession,
        cancel: &Cancel,
        task: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        match (session.wine_prefix_path.as_ref(), self.linux()) {
            (Some(prefix), Some(linux)) => linux.with_prefix_mutation(
                prefix,
                session.linux_prefix_lease().as_deref(),
                cancel,
                task,
            ),
            _ => task(),
        }
    }

    fn runtime(&self) -> &crate::runtime::Runtime {
        &self.installation.runtime
    }

    fn assert_current(&self, session: &SaveSession, cancel: Option<&Cancel>) -> Result<()> {
        if session.generation != self.generation.load(Ordering::SeqCst) {
            return Err(EpicError::cancelled());
        }
        self.runtime()
            .assert_current(&session.target, cancel.unwrap_or(&Cancel::new()))
    }

    pub fn assert_session_current(&self, session: &SaveSession) -> Result<()> {
        self.assert_current(session, None)
    }

    fn assert_stopped(&self, session: &SaveSession) -> Result<()> {
        self.assert_current(session, None)?;
        self.assert_prefix_current(session)?;
        let games = self.host.games();
        let text =
            |g: &Map<String, Value>, k: &str| g.get(k).and_then(Value::as_str).map(str::to_string);
        let canonical = games
            .iter()
            .find(|g| {
                text(g, "shop").as_deref() == Some("epic")
                    && text(g, "objectId").as_deref() == Some(session.object_id.as_str())
            })
            .and_then(|g| text(g, "canonicalId"));
        let sessions = self
            .sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let running = games.iter().any(|g| {
            let (shop, object) = (
                text(g, "shop").unwrap_or_default(),
                text(g, "objectId").unwrap_or_default(),
            );
            g.get("isDeleted").and_then(Value::as_bool) != Some(true)
                && (self.host.is_game_running(&shop, &object)
                    || (shop == "epic" && sessions.contains_key(&object)))
                && ((shop == "epic" && object == session.object_id)
                    || canonical
                        .as_ref()
                        .is_some_and(|c| text(g, "canonicalId").as_ref() == Some(c)))
        });
        if running {
            return err("game-running");
        }
        Ok(())
    }

    fn publish(
        &self,
        session: &SaveSession,
        patch: impl FnOnce(&mut CloudSaveState),
    ) -> Result<CloudSaveState> {
        self.assert_current(session, None)?;
        let mut states = self.states.lock().unwrap_or_else(|e| e.into_inner());
        let mut state = states
            .get(&session.object_id)
            .cloned()
            .unwrap_or_else(|| CloudSaveState {
                epic_object_id: session.object_id.clone(),
                status: "idle".into(),
                can_run_offline: Some(session.installed.can_run_offline()),
                ..Default::default()
            });
        state.supports_cloud_saves = session.metadata.folder.is_some();
        state.automatic_sync = session.automatic_sync();
        state.save_path = session
            .save_path
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned());
        patch(&mut state);
        states.insert(session.object_id.clone(), state.clone());
        drop(states);
        self.host.emit(&state);
        Ok(state)
    }

    /// Merge into the game's epicInstallation (`Value::Null` removes a key).
    fn persist(&self, session: &SaveSession, patch: Map<String, Value>) -> Result<()> {
        self.assert_current(session, None)?;
        let library = self.installation.library().clone();
        library.update_game(&session.object_id, &mut |game| {
            self.assert_current(session, None)?;
            let Some((owner, artifact, _)) = installation_of(game) else {
                return Err(EpicError::cancelled());
            };
            if !owner_matches(&owner, &session.target.owner)
                || artifact != session.target.artifact_id
            {
                return Err(EpicError::cancelled());
            }
            let mut installation = game
                .get("epicInstallation")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            for (key, value) in &patch {
                if value.is_null() && key != "savePath" {
                    installation.remove(key);
                } else {
                    installation.insert(key.clone(), value.clone());
                }
            }
            let mut out = Map::new();
            out.insert("epicInstallation".into(), Value::Object(installation));
            Ok(out)
        })?;
        Ok(())
    }

    fn game(&self, object_id: &str) -> Option<Map<String, Value>> {
        self.installation.library().get_game(object_id)
    }

    fn installation_field(&self, object_id: &str, key: &str) -> Option<Value> {
        self.game(object_id)
            .and_then(|g| g.get("epicInstallation").cloned())
            .and_then(|i| i.get(key).cloned())
    }

    fn pending_upload(&self, object_id: &str) -> bool {
        self.installation_field(object_id, "pendingSaveUpload") == Some(json!(true))
    }

    /// variables(): the Windows save path tokens.
    fn variables(&self, owner_account: &str, installed: &Installed) -> Vec<(String, String)> {
        let home = dirs::home_dir()
            .map(|h| h.to_string_lossy().into_owned())
            .unwrap_or_default();
        let documents = dirs::document_dir()
            .map(|d| d.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut vars = vec![
            (
                "{installdir}".to_string(),
                installed.install_path.to_string_lossy().into_owned(),
            ),
            ("{epicid}".to_string(), owner_account.to_string()),
            ("{userprofile}".to_string(), home.clone()),
            ("{userdir}".to_string(), documents),
            (
                "{usersavedgames}".to_string(),
                if home.is_empty() {
                    String::new()
                } else {
                    Path::new(&home)
                        .join("Saved Games")
                        .to_string_lossy()
                        .into_owned()
                },
            ),
        ];
        if cfg!(windows) {
            vars.push((
                "{appdata}".into(),
                std::env::var("LOCALAPPDATA").unwrap_or_default(),
            ));
        } else if cfg!(target_os = "macos") {
            vars.push((
                "{appdata}".into(),
                Path::new(&home)
                    .join("Library")
                    .join("Application Support")
                    .to_string_lossy()
                    .into_owned(),
            ));
            vars.push((
                "{userlibrary}".into(),
                Path::new(&home)
                    .join("Library")
                    .to_string_lossy()
                    .into_owned(),
            ));
        }
        vars
    }

    /// The variables on Linux: `{installdir}`, `{epicid}`, and the profile's
    /// folders inside a ready prefix.
    fn linux_variables(
        &self,
        owner_account: &str,
        installed: &Installed,
        prefix: &Path,
    ) -> Result<Vec<(String, String)>> {
        let mut vars = vec![
            (
                "{installdir}".to_string(),
                installed.install_path.to_string_lossy().into_owned(),
            ),
            ("{epicid}".to_string(), owner_account.to_string()),
        ];
        let profile = (!prefix.as_os_str().is_empty() && linux::prefix_ready(prefix))
            .then(|| linux::prefix_user_profile(prefix))
            .flatten();
        if let Some((profile, windows)) = profile {
            for (key, value) in linux::linux_save_variables(prefix, &profile, Some(&windows))? {
                vars.retain(|(k, _)| *k != key);
                vars.push((key, value.to_string_lossy().into_owned()));
            }
        }
        Ok(vars)
    }

    /// capture: the installed game's save session.
    pub fn capture(
        &self,
        object_id: &str,
        cancel: &Cancel,
        local_only: bool,
    ) -> Result<Arc<SaveSession>> {
        self.capture_in_prefix(object_id, cancel, None, local_only)
    }

    /// capture with the prefix a Linux launch prepared (it must be the
    /// game's effective one).
    pub fn capture_in_prefix(
        &self,
        object_id: &str,
        cancel: &Cancel,
        wine_prefix_path: Option<&Path>,
        local_only: bool,
    ) -> Result<Arc<SaveSession>> {
        let generation = self.generation.load(Ordering::SeqCst);
        let cancel = cancel.child();
        self.cancels
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(cancel.clone());
        let result =
            self.capture_current(object_id, &cancel, generation, wine_prefix_path, local_only);
        self.cancels
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|c| !c.is_cancelled());
        result
    }

    fn capture_current(
        &self,
        object_id: &str,
        cancel: &Cancel,
        generation: u64,
        wine_prefix_path: Option<&Path>,
        local_only: bool,
    ) -> Result<Arc<SaveSession>> {
        let check = || -> Result<()> {
            if cancel.is_cancelled() || generation != self.generation.load(Ordering::SeqCst) {
                return Err(EpicError::cancelled());
            }
            Ok(())
        };
        check()?;
        let owned = if local_only {
            self.installation.capture_local(object_id, cancel)?
        } else {
            self.installation.capture(object_id, cancel)?
        };
        check()?;
        let Some((owner, artifact, platform)) =
            installation_of(&owned.game).filter(|(o, _, _)| owner_matches(o, &owned.owner))
        else {
            return err("installation-missing");
        };
        let mut target = owned.target(&artifact, &platform);
        target.owner = owner;
        target.local_only = local_only;
        self.installation.assert_platform(&target.platform)?;
        let installation = owned
            .game
            .get("epicInstallation")
            .cloned()
            .unwrap_or(Value::Null);
        self.runtime()
            .serialize_workspace(&target, cancel, |workspace| {
                check()?;
                let installed = self
                    .installation
                    .read_installed(&target, Some(object_id), None)?
                    .ok_or_else(|| EpicError::new("installation-missing"))?;
                let metadata =
                    saves::parse_metadata(&self.installation.metadata(&target, None)?, &platform);
                let linux = self.linux();
                let mut effective_prefix: Option<PathBuf> = None;
                let mut prefix_generation: Option<String> = None;
                if let Some(linux) = linux.as_ref() {
                    let prefix = linux.resolve_prefix_path(
                        &game_choices(&owned.game),
                        &target.owner,
                        &artifact,
                    )?;
                    if let Some(given) = wine_prefix_path
                        && linux.resolve_prefix(given).as_ref() != Some(&prefix)
                    {
                        return err("compatibility-prefix-invalid");
                    }
                    prefix_generation = linux::read_prefix_generation(&prefix);
                    effective_prefix = Some(prefix);
                }
                let variables = match effective_prefix.as_ref() {
                    Some(prefix) => {
                        self.linux_variables(&target.owner.epic_account_id, &installed, prefix)?
                    }
                    None if linux.is_some() => self.linux_variables(
                        &target.owner.epic_account_id,
                        &installed,
                        Path::new(""),
                    )?,
                    None => self.variables(&target.owner.epic_account_id, &installed),
                };
                let interrupted = installed.save_path().is_some_and(|p| {
                    Path::new(p)
                        .strip_prefix(workspace)
                        .ok()
                        .and_then(|r| r.components().next())
                        .is_some_and(|c| {
                            c.as_os_str()
                                .to_string_lossy()
                                .starts_with("save-transfer-")
                        })
                });
                let configured = installation
                    .get("savePath")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .or_else(|| {
                        (!interrupted)
                            .then(|| installed.save_path().map(str::to_string))
                            .flatten()
                    });
                let automatic = resolve_save_path(
                    metadata
                        .folder
                        .as_ref()
                        .map(|f| f.replace('\\', "/"))
                        .as_deref(),
                    &variables,
                );
                let recorded_source = installation
                    .get("savePathSource")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                let mut source = recorded_source.clone();
                let mut resolved = if source.as_deref() == Some("automatic") || configured.is_none()
                {
                    automatic.clone()
                } else {
                    resolve_save_path(configured.as_deref(), &variables)
                };
                let mut clear_anchor = false;
                let mut needs_path_choice = false;
                let recorded_generation = installation
                    .get("savePathPrefixGeneration")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                if linux.is_some() {
                    let has_profile = variables
                        .iter()
                        .any(|(k, v)| k == "{userprofile}" && !v.is_empty());
                    if prefix_generation.is_none() || !has_profile {
                        resolved = None;
                    } else {
                        let automatic_path = automatic
                            .as_ref()
                            .and_then(|a| linux::resolve_linux_save_path(a).ok());
                        let configured_path = resolved
                            .as_ref()
                            .and_then(|r| linux.as_ref().and_then(|l| l.resolve_prefix(r)));
                        if source.is_none()
                            && (configured.is_none() || configured_path == automatic_path)
                        {
                            source = Some("automatic".into());
                        }
                        let changed_generation = recorded_generation != prefix_generation;
                        // a legacy absolute path has no proven provenance: it may
                        // belong to an older prefix
                        needs_path_choice = source.is_none()
                            && configured.is_some()
                            && configured_path != automatic_path;
                        let recorded_path = installation
                            .get("savePath")
                            .and_then(Value::as_str)
                            .map(PathBuf::from);
                        clear_anchor = changed_generation
                            || (source.as_deref() == Some("automatic")
                                && recorded_path != automatic_path);
                        resolved = if needs_path_choice {
                            None
                        } else if source.as_deref() == Some("automatic") {
                            automatic_path
                        } else {
                            configured_path
                        };
                    }
                }
                let home = dirs::home_dir().map(|h| paths::normalize(&h));
                let save_path =
                    resolved.filter(|r| !home.as_ref().is_some_and(|h| paths::same(h, r)));
                let session = SaveSession {
                    object_id: object_id.to_string(),
                    automatic_sync: AtomicBool::new(
                        installation.get("automaticSaveSync") != Some(&json!(false))
                            && metadata.folder.is_some(),
                    ),
                    target: target.clone(),
                    installed,
                    metadata,
                    save_path,
                    generation,
                    save_path_source: source.clone(),
                    prefix_generation: effective_prefix.as_ref().and(prefix_generation.clone()),
                    wine_prefix_path: effective_prefix,
                    linux_prefix_lease: Mutex::new(None),
                };
                self.assert_current(&session, Some(cancel))?;
                if let Some(generation) = prefix_generation.as_ref()
                    && linux.is_some()
                    && (clear_anchor
                        || source != recorded_source
                        || (!needs_path_choice && recorded_generation.as_ref() != Some(generation)))
                {
                    let mut patch = Map::new();
                    if let Some(source) = source.as_ref() {
                        patch.insert("savePathSource".into(), json!(source));
                    }
                    if !needs_path_choice {
                        patch.insert("savePathPrefixGeneration".into(), json!(generation));
                    }
                    if source.as_deref() == Some("automatic") {
                        patch.insert(
                            "savePath".into(),
                            session
                                .save_path
                                .as_ref()
                                .map(|p| p.to_string_lossy().into_owned())
                                .into(),
                        );
                    }
                    if clear_anchor {
                        patch.insert("saveAnchor".into(), Value::Null);
                    }
                    self.persist(&session, patch)?;
                    self.assert_current(&session, Some(cancel))?;
                    self.states
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .remove(object_id);
                }
                if interrupted {
                    // an unresolved Linux prefix or legacy path still needs a choice
                    if linux.is_none() || session.save_path.is_some() {
                        let mut patch = Map::new();
                        patch.insert(
                            "savePath".into(),
                            session
                                .save_path
                                .as_ref()
                                .map(|p| p.to_string_lossy().into_owned())
                                .into(),
                        );
                        self.persist(&session, patch)?;
                    }
                    self.assert_current(&session, Some(cancel))?;
                    self.restore_real_save_path(&session, &workspace.join("installed.json"))?;
                }
                self.assert_current(&session, Some(cancel))?;
                Ok(Arc::new(session))
            })
    }

    pub fn get_state(&self, object_id: &str) -> CloudSaveState {
        let retained = self
            .states
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(object_id)
            .cloned();
        let on_linux = self.linux().is_some();
        if let Some(retained) = retained.as_ref()
            && !on_linux
        {
            return retained.clone();
        }
        let fallback = |error: &EpicError| match self.capture(object_id, &Cancel::new(), true) {
            Ok(local) => self
                .publish(&local, |s| {
                    s.status = "unavailable".into();
                    s.pending_upload = self.pending_upload(object_id);
                    s.remote_manifest = self.anchor_field(object_id, "remoteManifest");
                    s.remote_modified_at = self.anchor_field(object_id, "remoteModifiedAt");
                    s.error = Some(error_code(error));
                })
                .unwrap_or_else(|_| CloudSaveState::unavailable(object_id, &error_code(error))),
            Err(_) => CloudSaveState::unavailable(object_id, &error_code(error)),
        };
        let session = match self.capture(object_id, &Cancel::new(), on_linux && retained.is_some())
        {
            Ok(session) => session,
            Err(error) => return fallback(&error),
        };
        let error = if session.metadata.folder.is_none() {
            Some("saves-unsupported")
        } else if session.save_path.is_none() {
            Some("save-path-required")
        } else {
            None
        };
        // the state the section already shows, for the same folder (Linux
        // reads again instead of returning it)
        let current = self
            .states
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(object_id)
            .cloned();
        if error.is_none()
            && current.as_ref().is_some_and(|c| {
                c.save_path
                    == session
                        .save_path
                        .as_ref()
                        .map(|p| p.to_string_lossy().into_owned())
            })
            && let Ok(state) = self.publish(&session, |_| ())
        {
            return state;
        }
        let pending = self.pending_upload(object_id);
        let published = self.publish(&session, |s| {
            s.status = if error.is_some() {
                "unavailable"
            } else if pending {
                "pending-upload"
            } else {
                "idle"
            }
            .into();
            s.pending_upload = pending;
            s.remote_manifest = self.anchor_field(object_id, "remoteManifest");
            s.remote_modified_at = self.anchor_field(object_id, "remoteModifiedAt");
            s.error = error.map(str::to_string);
        });
        published.unwrap_or_else(|e| fallback(&e))
    }

    fn anchor_field(&self, object_id: &str, key: &str) -> Option<String> {
        self.installation_field(object_id, "saveAnchor")
            .and_then(|a| a.get(key).and_then(Value::as_str).map(str::to_string))
    }

    /// Automatic sync, and the save folder (None keeps it, Some(None) goes
    /// back to the automatic folder).
    pub fn set_settings(
        self: &Arc<Self>,
        object_id: &str,
        automatic_sync: bool,
        save_path: Option<Option<String>>,
    ) -> Result<()> {
        let session = self.capture(object_id, &Cancel::new(), true)?;
        self.assert_stopped(&session)?;
        if self
            .operations
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key(object_id)
            || self
                .post_exits
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .contains_key(object_id)
            || self
                .launching
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .contains(object_id)
        {
            return err("save-operation-active");
        }
        if let Some(Some(path)) = save_path.as_ref()
            && resolve_save_path(Some(path), &[]).is_none()
        {
            return err("invalid-path");
        }
        let mut patch = Map::new();
        patch.insert("automaticSaveSync".into(), json!(automatic_sync));
        if let Some(path) = save_path {
            patch.insert(
                "savePathSource".into(),
                json!(if path.is_none() {
                    "automatic"
                } else {
                    "custom"
                }),
            );
            patch.insert("savePath".into(), path.into());
            if let Some(generation) = session.prefix_generation.as_ref() {
                patch.insert("savePathPrefixGeneration".into(), json!(generation));
            }
            patch.insert("saveAnchor".into(), Value::Null);
        }
        with_save_gate(|| {
            self.in_prefix(&session, &Cancel::new(), || self.persist(&session, patch))
        })?;
        self.states
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(object_id);
        // Refresh open views.
        let (this, id) = (self.clone(), object_id.to_string());
        std::thread::spawn(move || {
            let state = this.get_state(&id);
            this.host.emit(&state);
        });
        Ok(())
    }

    fn list_remote(
        &self,
        session: &SaveSession,
        cancel: &Cancel,
    ) -> Result<Option<RemoteManifest>> {
        let current = || self.runtime().current(&session.target);
        let manifest = saves::latest_remote(
            self.runtime().host().provider(),
            &session.target,
            cancel,
            &current,
        )?;
        self.assert_current(session, Some(cancel))?;
        self.publish(session, |s| {
            s.remote_manifest = manifest.as_ref().map(|m| m.name.clone());
            s.remote_modified_at = manifest.as_ref().map(|m| m.last_modified.clone());
        })?;
        Ok(manifest)
    }

    fn restore_real_save_path(&self, session: &SaveSession, installed_file: &Path) -> Result<()> {
        let mut input = read_managed_json(installed_file)?
            .ok_or_else(|| EpicError::new("installation-incomplete"))?;
        let entry = input
            .get_mut(&session.target.artifact_id)
            .and_then(Value::as_object_mut)
            .ok_or_else(|| EpicError::new("installation-incomplete"))?;
        entry.insert(
            "save_path".into(),
            session
                .save_path
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned())
                .into(),
        );
        write_managed_json(installed_file, &input)
    }

    fn transfer(
        &self,
        session: &SaveSession,
        cancel: &Cancel,
        directory: &Path,
        upload: bool,
    ) -> Result<()> {
        let workspace = self.runtime().workspace(&session.target);
        let mut patch = Map::new();
        patch.insert(
            "savePath".into(),
            session
                .save_path
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned())
                .into(),
        );
        // This durable path survives a crash before the staging path is restored.
        self.persist(session, patch)?;
        let directory = directory.to_string_lossy().into_owned();
        let result = self
            .runtime()
            .run_raw_unlocked(
                &session.target,
                &[
                    "-y",
                    "sync-saves",
                    &session.target.artifact_id,
                    if upload {
                        "--skip-download"
                    } else {
                        "--skip-upload"
                    },
                    if upload {
                        "--force-upload"
                    } else {
                        "--force-download"
                    },
                    "--save-path",
                    &directory,
                ],
                cancel,
                Some(SYNC_TIMEOUT),
            )
            .and_then(|r| {
                assert_command_succeeded(
                    &r.stdout,
                    &r.stderr,
                    Some(if upload { "upload" } else { "download" }),
                )
            })
            .and_then(|()| self.assert_current(session, Some(cancel)));
        // The CLI persists --save-path: never leave the staging folder as the real one.
        let restored = self.restore_real_save_path(session, &workspace.join("installed.json"));
        result?;
        restored
    }

    fn commit_anchor(
        &self,
        session: &SaveSession,
        snapshot: &Snapshot,
        remote: Option<&RemoteManifest>,
    ) -> Result<CloudSaveState> {
        self.assert_prefix_current(session)?;
        let mut patch = Map::new();
        patch.insert(
            "savePath".into(),
            session
                .save_path
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned())
                .into(),
        );
        if let Some(source) = session.save_path_source.as_ref() {
            patch.insert("savePathSource".into(), json!(source));
        }
        if let Some(generation) = session.prefix_generation.as_ref() {
            patch.insert("savePathPrefixGeneration".into(), json!(generation));
        }
        patch.insert("saveAnchor".into(), saves::anchor_json(snapshot, remote));
        patch.insert("pendingSaveUpload".into(), json!(false));
        self.persist(session, patch)?;
        self.publish(session, |s| {
            s.status = "up-to-date".into();
            s.local_modified_at = snapshot.modified_at();
            s.phase = None;
            s.pending_upload = false;
            s.remote_manifest = remote.map(|r| r.name.clone());
            s.remote_modified_at = remote.map(|r| r.last_modified.clone());
            s.error = None;
        })
    }

    fn temporary(workspace: &Path) -> Result<PathBuf> {
        let directory = workspace.join(format!("save-transfer-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir(&directory).map_err(|_| EpicError::new("save-sync-failed"))?;
        crate::store::restrict_directory(&directory);
        Ok(directory)
    }

    /// Identical content is not a conflict.
    fn remote_matches_local(
        &self,
        session: &SaveSession,
        cancel: &Cancel,
        workspace: &Path,
        remote: &RemoteManifest,
        local_digest: &str,
    ) -> Result<bool> {
        let temporary = Self::temporary(workspace)?;
        let result = (|| -> Result<bool> {
            let staging = temporary.join("staging");
            std::fs::create_dir(&staging).map_err(|_| EpicError::new("save-sync-failed"))?;
            self.assert_stopped(session)?;
            self.publish(session, |s| s.phase = Some("downloading".into()))?;
            self.transfer(session, cancel, &staging, false)?;
            let incoming = saves::inspect(&staging, &session.metadata, cancel)?;
            if incoming.digest != local_digest {
                return Ok(false);
            }
            if !same_remote(self.list_remote(session, cancel)?.as_ref(), Some(remote)) {
                return Ok(false);
            }
            let save_path = session
                .save_path
                .as_ref()
                .ok_or_else(|| EpicError::new("save-path-required"))?;
            if saves::inspect(save_path, &session.metadata, cancel)?.digest != local_digest {
                return Ok(false);
            }
            self.assert_stopped(session)?;
            Ok(true)
        })();
        let _ = std::fs::remove_dir_all(&temporary);
        match result {
            Ok(value) => Ok(value),
            Err(error) => {
                self.assert_current(session, Some(cancel))?;
                if [
                    "operation-cancelled",
                    "game-running",
                    "installation-incomplete",
                ]
                .contains(&error.code())
                {
                    return Err(error);
                }
                log::error!("[epic] Epic save comparison failed; reporting a conflict: {error}");
                Ok(false)
            }
        }
    }

    fn conflict(
        &self,
        session: &SaveSession,
        remote: Option<&RemoteManifest>,
    ) -> Result<CloudSaveState> {
        self.publish(session, |s| {
            s.status = "conflict".into();
            s.phase = None;
            s.remote_manifest = remote.map(|r| r.name.clone());
            s.error = Some("save-conflict".into());
        })
    }

    fn synchronize(
        &self,
        session: &SaveSession,
        cancel: &Cancel,
        choice: Option<&ConflictChoice>,
        post_exit: Option<&PostExit>,
    ) -> Result<CloudSaveState> {
        if session.metadata.folder.is_none() {
            return self.publish(session, |s| {
                s.status = "unavailable".into();
                s.error = Some("saves-unsupported".into());
            });
        }
        let Some(save_path) = session.save_path.clone() else {
            return self.publish(session, |s| {
                s.status = "unavailable".into();
                s.error = Some("save-path-required".into());
            });
        };
        self.assert_stopped(session)?;
        with_save_gate(|| {
            self.in_prefix(session, cancel, || {
                self.runtime()
                    .serialize_workspace(&session.target, cancel, |workspace| {
                        self.assert_stopped(session)?;
                        self.publish(session, |s| {
                            s.status = "syncing".into();
                            s.phase = Some("checking".into());
                            s.error = None;
                            s.local_modified_at = None;
                            s.remote_modified_at = None;
                        })?;
                        let before = saves::inspect(&save_path, &session.metadata, cancel)?;
                        self.assert_current(session, Some(cancel))?;
                        self.publish(session, |s| s.local_modified_at = before.modified_at())?;
                        // Once a command is requested, its captured task must finish before launch.
                        if let Some(post_exit) = post_exit {
                            post_exit.command_started.store(true, Ordering::SeqCst);
                        }
                        let remote = self.list_remote(session, cancel)?;
                        let game = self.game(&session.object_id);
                        self.assert_current(session, Some(cancel))?;
                        if let Some(choice) = choice
                            && (choice.remote_manifest != remote.as_ref().map(|r| r.name.clone())
                                || choice.remote_modified_at
                                    != remote.as_ref().map(|r| r.last_modified.clone()))
                        {
                            return self.conflict(session, remote.as_ref());
                        }
                        let installation = game.as_ref().and_then(|g| g.get("epicInstallation"));
                        let action = match choice {
                            Some(choice) if choice.value == "local" => Decision::Upload,
                            Some(_) => Decision::Download,
                            None => decide(
                                parse_anchor(installation.and_then(|i| i.get("saveAnchor")))
                                    .as_ref(),
                                &before.digest,
                                before.files.len(),
                                remote.as_ref(),
                                installation.and_then(|i| i.get("pendingSaveUpload"))
                                    == Some(&json!(true)),
                            ),
                        };
                        match action {
                            Decision::Conflict => {
                                if let Some(remote) = remote.as_ref()
                                    && !before.files.is_empty()
                                    && self.remote_matches_local(
                                        session,
                                        cancel,
                                        workspace,
                                        remote,
                                        &before.digest,
                                    )?
                                {
                                    return self.commit_anchor(session, &before, Some(remote));
                                }
                                return self.conflict(session, remote.as_ref());
                            }
                            Decision::Same => {
                                return self.commit_anchor(session, &before, remote.as_ref());
                            }
                            _ => {}
                        }
                        let temporary = Self::temporary(workspace)?;
                        let mut preserve = false;
                        let result = (|| -> Result<CloudSaveState> {
                            let staging = temporary.join("staging");
                            std::fs::create_dir(&staging)
                                .map_err(|_| EpicError::new("save-sync-failed"))?;
                            if action == Decision::Download {
                                let Some(remote) = remote.as_ref() else {
                                    return self.conflict(session, None);
                                };
                                self.publish(session, |s| s.phase = Some("downloading".into()))?;
                                self.transfer(session, cancel, &staging, false)?;
                                if !same_remote(
                                    self.list_remote(session, cancel)?.as_ref(),
                                    Some(remote),
                                ) {
                                    return err("save-conflict");
                                }
                                self.assert_stopped(session)?;
                                self.publish(session, |s| s.phase = Some("restoring".into()))?;
                                let mut patch = Map::new();
                                patch.insert("pendingSaveUpload".into(), json!(true));
                                self.persist(session, patch)?;
                                let restored = saves::apply_snapshot(
                                    &staging,
                                    &save_path,
                                    &temporary.join("backup"),
                                    &session.metadata,
                                    &before.digest,
                                    &|| self.assert_current(session, Some(cancel)),
                                )
                                .map_err(|(error, keep)| {
                                    preserve = keep;
                                    error
                                })?;
                                return self.commit_anchor(session, &restored, Some(remote));
                            }
                            // An upload starts from a stable private copy, never from live files.
                            let mut patch = Map::new();
                            patch.insert("pendingSaveUpload".into(), json!(true));
                            self.persist(session, patch)?;
                            saves::copy_snapshot(&save_path, &staging, &before)?;
                            let stable = saves::inspect(&staging, &session.metadata, cancel)?;
                            if stable.digest != before.digest
                                || saves::inspect(&save_path, &session.metadata, cancel)?.digest
                                    != before.digest
                            {
                                return err("save-operation-active");
                            }
                            if stable.files.is_empty() {
                                return err("save-verification-failed");
                            }
                            if !same_remote(
                                self.list_remote(session, cancel)?.as_ref(),
                                remote.as_ref(),
                            ) {
                                return err("save-conflict");
                            }
                            self.assert_stopped(session)?;
                            self.publish(session, |s| {
                                s.phase = Some("uploading".into());
                                s.pending_upload = true;
                            })?;
                            self.transfer(session, cancel, &staging, true)?;
                            let uploaded = self
                                .list_remote(session, cancel)?
                                .ok_or_else(|| EpicError::new("save-verification-failed"))?;
                            self.publish(session, |s| s.phase = Some("verifying".into()))?;
                            let verification = temporary.join("verification");
                            std::fs::create_dir(&verification)
                                .map_err(|_| EpicError::new("save-sync-failed"))?;
                            self.transfer(session, cancel, &verification, false)?;
                            let readback =
                                saves::inspect(&verification, &session.metadata, cancel)?;
                            if readback.digest != stable.digest
                                || !same_remote(
                                    self.list_remote(session, cancel)?.as_ref(),
                                    Some(&uploaded),
                                )
                            {
                                return err("save-verification-failed");
                            }
                            // The anchor records what was uploaded, so a later local edit stays detectable.
                            self.commit_anchor(session, &stable, Some(&uploaded))
                        })();
                        if !preserve {
                            let _ = std::fs::remove_dir_all(&temporary);
                        }
                        result
                    })
            })
        })
    }

    /// operation(): one save operation per game; a second caller waits for it.
    fn operation(
        &self,
        session: &Arc<SaveSession>,
        choice: Option<&ConflictChoice>,
        post_exit: Option<&PostExit>,
    ) -> Result<CloudSaveState> {
        if self
            .launching
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(&session.object_id)
            && !hydra_core::save_gate::inside()
        {
            return err("save-operation-active");
        }
        let (slot, owner) = {
            let mut operations = self.operations.lock().unwrap_or_else(|e| e.into_inner());
            match operations.get(&session.object_id) {
                Some(slot) => (slot.clone(), false),
                None => {
                    let slot = Arc::new(Slot::default());
                    operations.insert(session.object_id.clone(), slot.clone());
                    (slot, true)
                }
            }
        };
        if !owner {
            return Ok(slot.wait());
        }
        let cancel = match post_exit {
            Some(task) => task.cancel.with_timeout(SYNC_TIMEOUT),
            None => Cancel::new().with_timeout(SYNC_TIMEOUT),
        };
        self.cancels
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(cancel.clone());
        let result = self.synchronize(session, &cancel, choice, post_exit);
        let state = match result {
            Ok(state) => Ok(state),
            Err(error) => self.assert_current(session, None).and_then(|()| {
                let pending = self.pending_upload(&session.object_id);
                let silent = post_exit.is_some_and(|t| {
                    t.cancel.is_cancelled() && !t.command_started.load(Ordering::SeqCst)
                });
                self.publish(session, |s| {
                    s.status = if error.is("save-conflict") {
                        "conflict"
                    } else if pending {
                        "pending-upload"
                    } else {
                        "unavailable"
                    }
                    .into();
                    s.phase = None;
                    s.pending_upload = pending;
                    s.error = (!silent).then(|| error_code(&error));
                })
            }),
        };
        self.operations
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&session.object_id);
        slot.finish(
            state.clone().unwrap_or_else(|e| {
                CloudSaveState::unavailable(&session.object_id, &error_code(&e))
            }),
        );
        state
    }

    /// sync: the section's Sync now.
    pub fn sync(&self, object_id: &str) -> Result<CloudSaveState> {
        let post_exit = self
            .post_exits
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(object_id)
            .cloned();
        if let Some(post_exit) = post_exit {
            post_exit.slot.wait();
        }
        let session = self.capture(object_id, &Cancel::new(), false)?;
        self.operation(&session, None, None)
    }

    /// Keep the local or the remote saves.
    pub fn resolve_conflict(
        &self,
        object_id: &str,
        choice: ConflictChoice,
    ) -> Result<CloudSaveState> {
        let session = self.capture(object_id, &Cancel::new(), false)?;
        if self
            .states
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(object_id)
            .map(|s| s.status.as_str())
            != Some("conflict")
        {
            return err("save-conflict");
        }
        self.operation(&session, Some(&choice), None)
    }

    /// Sync first; `local_once` (and offline) keeps local saves this time.
    pub fn before_launch(&self, session: &Arc<SaveSession>, local_once: bool) -> Result<()> {
        self.assert_current(session, None)?;
        if session.metadata.folder.is_none() || !session.automatic_sync() {
            return Ok(());
        }
        if local_once {
            let mut patch = Map::new();
            patch.insert("pendingSaveUpload".into(), json!(true));
            self.persist(session, patch)?;
            self.publish(session, |s| {
                s.status = "pending-upload".into();
                s.pending_upload = true;
            })?;
            session.automatic_sync.store(false, Ordering::SeqCst);
            return Ok(());
        }
        let state = self.operation(session, None, None)?;
        if state.status != "up-to-date" {
            return err(state.error.as_deref().unwrap_or("save-sync-failed"));
        }
        Ok(())
    }

    /// Wait for save work on this game, then launch inside the save gate.
    pub fn run_launch_gate<T>(&self, object_id: &str, task: impl FnOnce() -> T) -> T {
        let mut task = Some(task);
        loop {
            let post_exit = self
                .post_exits
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(object_id)
                .cloned();
            if let Some(post_exit) = post_exit {
                if !post_exit.command_started.load(Ordering::SeqCst) {
                    post_exit.cancel.cancel();
                }
                post_exit.slot.wait();
            }
            let operation = self
                .operations
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(object_id)
                .cloned();
            if let Some(operation) = operation {
                operation.wait();
            }
            let result = with_save_gate(|| {
                if self
                    .post_exits
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .contains_key(object_id)
                    || self
                        .operations
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .contains_key(object_id)
                {
                    return None;
                }
                self.launching
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(object_id.to_string());
                let value = (task.take().expect("launch task"))();
                self.launching
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(object_id);
                Some(value)
            });
            if let Some(value) = result {
                return value;
            }
        }
    }

    /// The launch counts as a pending upload until it syncs.
    pub fn mark_session_started(&self, session: &Arc<SaveSession>) -> Result<()> {
        self.assert_current(session, None)?;
        self.assert_prefix_current(session)?;
        if session.metadata.folder.is_some() && session.automatic_sync() {
            let mut patch = Map::new();
            patch.insert("pendingSaveUpload".into(), json!(true));
            self.persist(session, patch)?;
        }
        self.assert_current(session, None)?;
        self.sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(session.object_id.clone(), session.clone());
        Ok(())
    }

    pub fn end_session(&self, session: &Arc<SaveSession>) {
        let mut sessions = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        if sessions
            .get(&session.object_id)
            .is_some_and(|s| Arc::ptr_eq(s, session))
        {
            sessions.remove(&session.object_id);
        }
    }

    pub fn has_session(&self, object_id: &str) -> bool {
        self.sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key(object_id)
    }

    /// Once the files are stable, upload (on a worker thread).
    pub fn after_close(self: &Arc<Self>, session: &Arc<SaveSession>) {
        self.after_close_then(session, Box::new(|| ()));
    }

    /// [`Self::after_close`], then `done` once the upload settled (a Linux
    /// launch keeps its prefix lease until then).
    pub fn after_close_then(
        self: &Arc<Self>,
        session: &Arc<SaveSession>,
        done: Box<dyn FnOnce() + Send>,
    ) {
        self.end_session(session);
        if self
            .post_exits
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key(&session.object_id)
        {
            done();
            return;
        }
        let task = Arc::new(PostExit {
            cancel: Cancel::new(),
            command_started: AtomicBool::new(false),
            slot: Slot::default(),
        });
        self.post_exits
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(session.object_id.clone(), task.clone());
        let (this, session) = (self.clone(), session.clone());
        std::thread::spawn(move || {
            let state = this.after_close_stable(&session, &task).or_else(|error| {
                this.assert_current(&session, None)?;
                let mut patch = Map::new();
                patch.insert("pendingSaveUpload".into(), json!(true));
                this.persist(&session, patch)?;
                let silent =
                    task.cancel.is_cancelled() && !task.command_started.load(Ordering::SeqCst);
                this.publish(&session, |s| {
                    s.status = "pending-upload".into();
                    s.phase = None;
                    s.pending_upload = true;
                    s.error = (!silent).then(|| error_code(&error));
                })
            });
            if let Err(error) = state.as_ref() {
                log::warn!(
                    "[epic] Epic save upload remains pending after the game session: {error}"
                );
            }
            let mut post_exits = this.post_exits.lock().unwrap_or_else(|e| e.into_inner());
            if post_exits
                .get(&session.object_id)
                .is_some_and(|t| Arc::ptr_eq(t, &task))
            {
                post_exits.remove(&session.object_id);
            }
            drop(post_exits);
            task.slot.finish(state.unwrap_or_else(|e| {
                CloudSaveState::unavailable(&session.object_id, &error_code(&e))
            }));
            done();
        });
    }

    fn after_close_stable(
        &self,
        session: &Arc<SaveSession>,
        task: &PostExit,
    ) -> Result<CloudSaveState> {
        self.assert_current(session, Some(&task.cancel))?;
        self.assert_prefix_current(session)?;
        if session.metadata.folder.is_none() || !session.automatic_sync() {
            return Ok(self
                .states
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(&session.object_id)
                .cloned()
                .unwrap_or_default());
        }
        if let Some(save_path) = session.save_path.as_ref() {
            let mut previous = saves::inspect(save_path, &session.metadata, &task.cancel)?;
            let mut stable = false;
            for _ in 0..STABILITY_ATTEMPTS {
                task.cancel.sleep(STABILITY_DELAY)?;
                self.assert_current(session, Some(&task.cancel))?;
                let next = saves::inspect(save_path, &session.metadata, &task.cancel)?;
                if next.digest == previous.digest {
                    stable = true;
                    break;
                }
                previous = next;
            }
            if !stable {
                let mut patch = Map::new();
                patch.insert("pendingSaveUpload".into(), json!(true));
                self.persist(session, patch)?;
                return self.publish(session, |s| {
                    s.status = "pending-upload".into();
                    s.pending_upload = true;
                    s.error = Some("save-operation-active".into());
                });
            }
        }
        self.assert_current(session, Some(&task.cancel))?;
        self.operation(session, None, Some(task))
    }

    /// invalidate: an account or link change.
    pub fn invalidate(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        for cancel in self
            .cancels
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .drain(..)
        {
            cancel.cancel();
        }
        for task in self
            .post_exits
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
        {
            task.cancel.cancel();
        }
        self.states
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        self.sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        self.launching
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }
}
