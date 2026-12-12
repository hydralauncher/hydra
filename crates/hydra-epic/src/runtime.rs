//! The managed runtime: the operations that install and launch games, each
//! in its private workspace.
//!
//! - `inspect`: the managed adapter's `inspect` in the preview workspace with
//!   an access-only snapshot (no refresh token), returning Legendary's `info`,
//!   the metadata and a manifest receipt.
//! - `stream_install`: the adapter's `install` in the game's workspace,
//!   streaming Legendary's progress lines; the credential lease ends once the
//!   transfer is prepared ("Download size: …"), not after hours of download.
//! - `run_raw` / `run_json`: plain Legendary commands (`launch`, `import`,
//!   `verify`, `sync-saves`) with the session written for the command.
//! - `run_offline_launch`: `launch --offline` with only the account identity.
//!
//! Operations on one workspace run one at a time.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::cancel::Cancel;
use crate::error::{EpicError, Result, err};
use crate::installation::{Target, is_safe_artifact};
use crate::legendary;
use crate::library::is_epic_object_id;
use crate::managed::{self, ExecuteOptions, MANAGED_DIRECTORY, PREVIEWS_DIRECTORY};
use crate::protocol::{is_record, validate_legendary_session, validate_legendary_version};
use crate::runner::{
    EPIC_LEGENDARY_API_TIMEOUT_SECONDS, EPIC_SYNC_MAX_OUTPUT_BYTES, EPIC_SYNC_TIMEOUT,
};
use crate::session::SessionProvider;
use crate::store::Bundle;
use crate::time::now_ms;

const AUTH_ATTEMPTS: usize = 2;

/// The error a Legendary operation skipped by a dry run fails with.
pub const DRY_RUN_ERROR: &str = "epic-dry-run";

/// `HYDRA_EPIC_DRY_RUN` is on: set, not empty and not `0`.
pub fn dry_run() -> bool {
    std::env::var_os("HYDRA_EPIC_DRY_RUN").is_some_and(|v| !v.is_empty() && v != "0")
}

/// The test switches for the managed runtime: `HYDRA_EPIC_DRY_RUN=1` skips
/// every Legendary install and command (downloads from Epic, `import`,
/// `verify`, `launch`, `sync-saves`), and `HYDRA_CLOUD_SAVE_DRY_RUN=1` skips
/// `sync-saves` (it uploads to and restores from Epic's cloud). The skip is
/// logged and fails with [`DRY_RUN_ERROR`], so nothing records an install,
/// an import or a save sync that didn't happen. `inspect` (Legendary's
/// read-only `info`) still runs.
fn skip_dry_run(what: &str, args: &[String]) -> bool {
    let epic = dry_run();
    let saves = args.iter().any(|a| a == "sync-saves") && hydra_core::dry_run::cloud_save();
    if !epic && !saves {
        return false;
    }
    let verb = args
        .iter()
        .find(|a| !a.starts_with('-') && a.parse::<u64>().is_err())
        .map_or("", String::as_str);
    eprintln!("[epic] dry run: skipped legendary {what} {verb}");
    true
}

/// What the runtime needs from the app.
pub trait Host: Send + Sync {
    fn user_data(&self) -> &Path;
    fn provider(&self) -> &SessionProvider;
    /// The app isn't stopping and the target's account and link are still the
    /// current ones (the cached link for `local_only` targets).
    fn target_current(&self, target: &Target) -> bool;
}

/// One operation per workspace directory.
#[derive(Default)]
struct Queues {
    busy: Mutex<HashSet<PathBuf>>,
    changed: Condvar,
}

struct QueueGuard<'a> {
    queues: &'a Queues,
    directory: PathBuf,
}

impl Drop for QueueGuard<'_> {
    fn drop(&mut self) {
        let mut busy = self.queues.busy.lock().unwrap_or_else(|e| e.into_inner());
        busy.remove(&self.directory);
        self.queues.changed.notify_all();
    }
}

impl Queues {
    fn acquire(&self, directory: &Path, cancel: &Cancel) -> Result<QueueGuard<'_>> {
        let mut busy = self.busy.lock().unwrap_or_else(|e| e.into_inner());
        while busy.contains(directory) {
            cancel.check()?;
            busy = self
                .changed
                .wait_timeout(busy, Duration::from_millis(100))
                .map(|(g, _)| g)
                .unwrap_or_else(|e| e.into_inner().0);
        }
        cancel.check()?;
        busy.insert(directory.to_path_buf());
        Ok(QueueGuard {
            queues: self,
            directory: directory.to_path_buf(),
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Inspection {
    pub info: Value,
    pub metadata: Value,
    pub manifest: Option<Value>,
}

/// The JSON identity the adapter checks (`target` / `base`).
pub fn identity(target: &Target, object_id: &str) -> Result<Value> {
    if !is_epic_object_id(object_id) || !is_safe_artifact(&target.artifact_id) {
        return err("invalid-artifact");
    }
    let (namespace, item) = object_id.split_once(':').unwrap_or_default();
    Ok(json!({
        "namespace": namespace,
        "catalogItemId": item,
        "artifactId": target.artifact_id,
        "platform": target.platform,
    }))
}

fn hex(value: Option<&Value>, len: usize) -> bool {
    value.and_then(Value::as_str).is_some_and(|s| {
        s.len() == len
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

fn private_file(file: &Path, max: u64) -> Result<()> {
    let meta = std::fs::symlink_metadata(file).map_err(|_| EpicError::new("invalid-response"))?;
    if !meta.is_file() || meta.file_type().is_symlink() || meta.len() > max {
        return err("invalid-response");
    }
    Ok(())
}

/// The cached manifest lives in the preview workspace, its sidecar names this
/// target and version, and its bytes hash to the receipt.
pub fn validate_receipt(directory: &Path, receipt: &Value, identity: &Value) -> Result<()> {
    let invalid = || EpicError::new("invalid-response");
    let manifest = receipt
        .get("manifestPath")
        .and_then(Value::as_str)
        .ok_or_else(invalid)?;
    let manifest_path = Path::new(manifest);
    if !manifest_path.is_absolute()
        || !crate::paths::contained(directory, manifest_path, false)
        || !hex(receipt.get("sha256"), 64)
        || !hex(receipt.get("sourceHash"), 40)
        || receipt
            .get("version")
            .and_then(Value::as_str)
            .is_none_or(str::is_empty)
    {
        return Err(invalid());
    }
    let canonical = crate::paths::realpath(directory).ok_or_else(invalid)?;
    let sidecar = PathBuf::from(format!("{manifest}.json"));
    for file in [manifest_path, sidecar.as_path()] {
        private_file(file, EPIC_SYNC_MAX_OUTPUT_BYTES as u64)?;
        let real = crate::paths::realpath(file).ok_or_else(invalid)?;
        if !crate::paths::contained(&canonical, &real, false) {
            return Err(invalid());
        }
    }
    let state: Value = std::fs::read_to_string(&sidecar)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .ok_or_else(invalid)?;
    let matches = state
        .get("target")
        .filter(|t| is_record(t))
        .is_some_and(|t| {
            identity
                .as_object()
                .is_some_and(|id| id.iter().all(|(k, v)| t.get(k) == Some(v)))
        })
        && state.get("sourceHash") == receipt.get("sourceHash")
        && state.get("version") == receipt.get("version");
    if !matches {
        return err("invalid-artifact");
    }
    let contents = std::fs::read(manifest_path).map_err(|_| invalid())?;
    if Some(format!("{:x}", Sha256::digest(&contents)).as_str())
        != receipt.get("sha256").and_then(Value::as_str)
    {
        return Err(invalid());
    }
    Ok(())
}

struct Boundary {
    state: Mutex<(bool, bool)>,
    changed: Condvar,
}

impl Boundary {
    fn new() -> Arc<Self> {
        Arc::new(Boundary {
            state: Mutex::new((false, false)),
            changed: Condvar::new(),
        })
    }

    fn set(&self, prepared: bool) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if prepared {
            state.0 = true;
        } else {
            state.1 = true;
        }
        self.changed.notify_all();
    }

    /// Wait until the transfer is prepared or the process ended.
    fn wait(&self) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        while !state.0 && !state.1 {
            state = self.changed.wait(state).unwrap_or_else(|e| e.into_inner());
        }
    }
}

/// `\bDownload size(?::| is 0\b)`: the transfer is prepared.
pub fn is_transfer_boundary(line: &str) -> bool {
    let Some(index) = line.find("Download size") else {
        return false;
    };
    let before_ok = index == 0
        || !line[..index]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == '_');
    let rest = &line[index + "Download size".len()..];
    before_ok
        && (rest.starts_with(':')
            || (rest.starts_with(" is 0")
                && !rest[" is 0".len()..]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_')))
}

pub type LineSink = Arc<dyn Fn(&str) + Send + Sync>;

pub struct Runtime {
    host: Arc<dyn Host>,
    queues: Queues,
    active: Mutex<HashMap<u64, Cancel>>,
    active_changed: Condvar,
    ids: AtomicU64,
}

struct ActiveGuard<'a> {
    runtime: &'a Runtime,
    id: u64,
}

impl Drop for ActiveGuard<'_> {
    fn drop(&mut self) {
        let mut active = self
            .runtime
            .active
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        active.remove(&self.id);
        self.runtime.active_changed.notify_all();
    }
}

impl Runtime {
    pub fn new(host: Arc<dyn Host>) -> Self {
        Runtime {
            host,
            queues: Queues::default(),
            active: Mutex::new(HashMap::new()),
            active_changed: Condvar::new(),
            ids: AtomicU64::new(0),
        }
    }

    pub fn host(&self) -> &Arc<dyn Host> {
        &self.host
    }

    pub fn user_data(&self) -> &Path {
        self.host.user_data()
    }

    pub fn workspace(&self, target: &Target) -> PathBuf {
        target.workspace(self.host.user_data())
    }

    pub fn current(&self, target: &Target) -> bool {
        self.host.target_current(target)
    }

    pub fn assert_current(&self, target: &Target, cancel: &Cancel) -> Result<()> {
        if cancel.is_cancelled() || !self.current(target) {
            return Err(EpicError::cancelled());
        }
        Ok(())
    }

    /// A cancel token `stop()` reaches, registered while the guard lives.
    fn track(&self, cancel: &Cancel) -> (Cancel, ActiveGuard<'_>) {
        let token = cancel.child();
        let id = self.ids.fetch_add(1, Ordering::SeqCst);
        self.active
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id, token.clone());
        (token, ActiveGuard { runtime: self, id })
    }

    /// stop(): cancel every operation and wait for their process trees.
    pub fn stop(&self) {
        let mut active = self.active.lock().unwrap_or_else(|e| e.into_inner());
        for token in active.values() {
            token.cancel();
        }
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        while !active.is_empty() && std::time::Instant::now() < deadline {
            active = self
                .active_changed
                .wait_timeout(active, Duration::from_millis(100))
                .map(|(g, _)| g)
                .unwrap_or_else(|e| e.into_inner().0);
        }
    }

    /// The game's workspace, prepared, one task at a time.
    pub fn serialize_workspace<T>(
        &self,
        target: &Target,
        cancel: &Cancel,
        task: impl FnOnce(&Path) -> Result<T>,
    ) -> Result<T> {
        self.serialize_local_workspace(target, cancel, |directory| {
            self.assert_current(target, cancel)?;
            task(directory)
        })
    }

    /// Local metadata work that needs no session.
    pub fn serialize_local_workspace<T>(
        &self,
        target: &Target,
        cancel: &Cancel,
        task: impl FnOnce(&Path) -> Result<T>,
    ) -> Result<T> {
        let directory = self.workspace(target);
        let _guard = self.queues.acquire(&directory, cancel)?;
        managed::prepare_workspace(&self.user_data().join(MANAGED_DIRECTORY), &directory)?;
        cancel.check()?;
        task(&directory)
    }

    fn preview_directory(&self, target: &Target) -> PathBuf {
        managed::preview_path(
            self.user_data(),
            &target.owner,
            target.context.auth.generation,
            &target.context.connection.connection_id,
            &target.artifact_id,
            &target.platform,
        )
    }

    /// The managed adapter's `inspect` in the preview workspace.
    pub fn inspect(
        &self,
        target: &Target,
        object_id: &str,
        cancel: &Cancel,
        cached_manifest: Option<&Value>,
        base: Option<(&Target, &str)>,
    ) -> Result<Inspection> {
        let directory = self.preview_directory(target);
        let base_identity = base.map(|(t, o)| identity(t, o)).transpose()?;
        let (cancel, _active) = self.track(cancel);
        let _guard = self.queues.acquire(&directory, &cancel)?;
        self.assert_current(target, &cancel)?;
        managed::prepare_workspace(&self.user_data().join(PREVIEWS_DIRECTORY), &directory)?;
        self.assert_current(target, &cancel)?;
        let command = legendary::managed_command()?;
        let provider = self.host.provider();
        let current = || self.current(target);
        let result = (|| {
            for attempt in 0..AUTH_ATTEMPTS {
                let access =
                    provider.access_snapshot(&target.context, &cancel, &current, attempt > 0)?;
                self.assert_current(target, &cancel)?;
                managed::private_json(&directory.join("user.json"), &access)?;
                self.assert_current(target, &cancel)?;
                let mut request = json!({
                    "operation": "inspect",
                    "target": identity(target, object_id)?,
                });
                if let Some(base) = &base_identity {
                    request["base"] = base.clone();
                }
                if let Some(receipt) = cached_manifest.filter(|m| !m.is_null()) {
                    request["receipt"] = receipt.clone();
                }
                let response = managed::invoke(
                    &command,
                    &directory,
                    request,
                    ExecuteOptions {
                        cancel: &cancel,
                        timeout: None,
                        on_line: None,
                        success_codes: &[0],
                    },
                );
                let inspected = response.and_then(|response| {
                    self.assert_current(target, &cancel)?;
                    self.parse_inspection(&directory, &response.stdout, target, object_id)
                });
                match inspected {
                    Err(error) if attempt == 0 && error.is("session-expired") => continue,
                    other => return other,
                }
            }
            err("session-expired")
        })();
        let cleaned = managed::clear_credentials(&directory);
        let inspection = result?;
        cleaned?;
        Ok(inspection)
    }

    fn parse_inspection(
        &self,
        directory: &Path,
        stdout: &str,
        target: &Target,
        object_id: &str,
    ) -> Result<Inspection> {
        let value: Value =
            serde_json::from_str(stdout).map_err(|_| EpicError::new("invalid-response"))?;
        let (Some(metadata_entry), Some(receipt)) = (
            value.get("metadata").filter(|m| is_record(m)),
            value.get("receipt").filter(|r| is_record(r)),
        ) else {
            return err("invalid-response");
        };
        if value.get("protocolVersion") != Some(&json!(1)) {
            return err("invalid-response");
        }
        let identity = identity(target, object_id)?;
        let (namespace, item) = object_id.split_once(':').unwrap_or_default();
        let metadata = metadata_entry.get("metadata");
        let asset = metadata_entry
            .get("asset_infos")
            .filter(|a| is_record(a))
            .and_then(|a| a.get(&target.platform));
        let info = value.get("info").filter(|i| is_record(i));
        let game = info.and_then(|i| i.get("game")).filter(|g| is_record(g));
        let text = |v: Option<&Value>, key: &str| {
            v.and_then(|v| v.get(key))
                .and_then(Value::as_str)
                .map(str::to_string)
        };
        let artifact = Some(target.artifact_id.clone());
        let valid = text(Some(metadata_entry), "app_name") == artifact
            && metadata.is_some_and(is_record)
            && text(metadata, "namespace").as_deref() == Some(namespace)
            && text(metadata, "id").as_deref() == Some(item)
            && asset.is_some_and(is_record)
            && text(asset, "app_name") == artifact
            && text(asset, "namespace").as_deref() == Some(namespace)
            && text(asset, "catalog_item_id").as_deref() == Some(item)
            && game.is_some()
            && text(game, "app_name") == artifact
            && game.and_then(|g| g.get("version")) == receipt.get("version");
        if !valid {
            return err("invalid-artifact");
        }
        validate_receipt(directory, receipt, &identity)?;
        Ok(Inspection {
            info: info.cloned().unwrap_or(Value::Null),
            metadata: metadata_entry.clone(),
            manifest: Some(receipt.clone()),
        })
    }

    /// Keep the rotated session the command left.
    fn save_rotated(
        &self,
        directory: &Path,
        target: &Target,
        save: &mut dyn FnMut(Bundle) -> Result<()>,
    ) -> Result<()> {
        if let Some(bundle) = managed::read_rotated(directory, &target.owner.epic_account_id)? {
            save(bundle)?;
        }
        Ok(())
    }

    fn write_session(&self, directory: &Path, bundle: &Bundle) -> Result<()> {
        validate_legendary_session(&bundle.user)?;
        validate_legendary_version(&bundle.version)?;
        managed::private_json(&directory.join("user.json"), &bundle.user)?;
        managed::private_json(&directory.join("version.json"), &bundle.version)
    }

    /// The game (or, with `dlc`, one of its DLCs) through the adapter's
    /// `install`.
    #[allow(clippy::too_many_arguments)]
    pub fn stream_install(
        &self,
        target: &Target,
        object_id: &str,
        manifest: Option<&Value>,
        args: Vec<String>,
        cancel: &Cancel,
        on_line: LineSink,
        dlc: Option<(&Target, &str)>,
    ) -> Result<()> {
        if skip_dry_run("install (download)", &args) {
            return err(DRY_RUN_ERROR);
        }
        let (item_target, item_object) = dlc.unwrap_or((target, object_id));
        let item_identity = identity(item_target, item_object)?;
        let base_identity = dlc.map(|_| identity(target, object_id)).transpose()?;
        let (cancel, _active) = self.track(cancel);
        let preview = self.preview_directory(item_target);
        self.serialize_workspace(target, &cancel, |directory| {
            let mut receipt = None;
            if let Some(manifest) = manifest.filter(|m| is_record(m)) {
                validate_receipt(&preview, manifest, &item_identity)?;
                self.assert_current(target, &cancel)?;
                let from = manifest
                    .get("manifestPath")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let manifests = directory.join("managed-manifests");
                std::fs::create_dir_all(&manifests).map_err(|_| EpicError::new("invalid-path"))?;
                let meta = std::fs::symlink_metadata(&manifests)
                    .map_err(|_| EpicError::new("invalid-path"))?;
                if !meta.is_dir() || meta.file_type().is_symlink() {
                    return err("invalid-path");
                }
                crate::store::restrict_directory(&manifests);
                let sha = manifest
                    .get("sha256")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let destination = manifests.join(format!("{sha}.manifest"));
                let sidecar = PathBuf::from(format!("{}.json", destination.display()));
                self.assert_current(target, &cancel)?;
                let _ = std::fs::remove_file(&destination);
                let _ = std::fs::remove_file(&sidecar);
                std::fs::copy(from, &destination)
                    .map_err(|_| EpicError::new("invalid-response"))?;
                std::fs::copy(format!("{from}.json"), &sidecar)
                    .map_err(|_| EpicError::new("invalid-response"))?;
                let mut copied = manifest.clone();
                copied["manifestPath"] = json!(destination.to_string_lossy());
                receipt = Some(copied);
            }
            let result = self.install_attempts(
                target,
                directory,
                &cancel,
                &item_identity,
                base_identity.as_ref(),
                &args,
                receipt.as_ref(),
                &on_line,
            );
            let cleaned = managed::clear_credentials(directory);
            result?;
            cleaned
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn install_attempts(
        &self,
        target: &Target,
        directory: &Path,
        cancel: &Cancel,
        item_identity: &Value,
        base_identity: Option<&Value>,
        args: &[String],
        receipt: Option<&Value>,
        on_line: &LineSink,
    ) -> Result<()> {
        let provider = self.host.provider();
        let current = || self.current(target);
        let command = legendary::managed_command()?;
        for attempt in 0..AUTH_ATTEMPTS {
            self.assert_current(target, cancel)?;
            // Refresh outside `use_bundle`: refreshing inside the same
            // credential lease would deadlock behind itself.
            provider.access_snapshot(&target.context, cancel, &current, attempt > 0)?;
            self.assert_current(target, cancel)?;
            let prepared = Arc::new(AtomicBool::new(false));
            let process_cancel = cancel.child();
            let leased = provider.use_bundle(&target.context, cancel, &current, |bundle, save| {
                let mut credentials_written = false;
                let started = (|| {
                    self.assert_current(target, cancel)?;
                    if bundle.expires_at().is_none_or(|at| at <= now_ms()) {
                        return err("session-expired");
                    }
                    self.write_session(directory, bundle)?;
                    credentials_written = true;
                    self.assert_current(target, cancel)?;
                    let mut request = json!({
                        "operation": "install",
                        "target": item_identity,
                        "args": args,
                    });
                    if let Some(base) = base_identity {
                        request["base"] = base.clone();
                    }
                    if let Some(receipt) = receipt {
                        request["receipt"] = receipt.clone();
                    }
                    let boundary = Boundary::new();
                    let handle = {
                        let (command, directory) = (command.clone(), directory.to_path_buf());
                        let (boundary, prepared) = (boundary.clone(), prepared.clone());
                        let (sink, cancel) = (on_line.clone(), process_cancel.clone());
                        std::thread::Builder::new()
                            .name("epic-install".into())
                            .spawn(move || {
                                let mut lines = |line: &str| {
                                    if !prepared.load(Ordering::SeqCst)
                                        && is_transfer_boundary(line)
                                    {
                                        prepared.store(true, Ordering::SeqCst);
                                        boundary.set(true);
                                    }
                                    sink(line);
                                };
                                let result = managed::invoke(
                                    &command,
                                    &directory,
                                    request,
                                    ExecuteOptions {
                                        cancel: &cancel,
                                        timeout: None,
                                        on_line: Some(&mut lines),
                                        success_codes: &[0],
                                    },
                                );
                                boundary.set(false);
                                result.map(|_| ())
                            })
                            .map_err(|_| EpicError::new("process-failed"))?
                    };
                    boundary.wait();
                    Ok(handle)
                })();
                match started {
                    Ok(handle) => {
                        // The lease ends after preparation; keep a rotated session.
                        let saved = self.save_rotated(directory, target, save);
                        let cleaned = managed::clear_credentials(directory);
                        if let Err(error) = saved.and(cleaned) {
                            process_cancel.cancel();
                            let _ = handle.join();
                            return Err(error);
                        }
                        Ok(handle)
                    }
                    Err(error) => {
                        if credentials_written {
                            let _ = self.save_rotated(directory, target, save);
                        }
                        let _ = managed::clear_credentials(directory);
                        Err(error)
                    }
                }
            });
            let outcome = leased.and_then(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|_| Err(EpicError::new("process-failed")))
            });
            let outcome = outcome.and_then(|()| self.assert_current(target, cancel));
            match outcome {
                Err(error)
                    if attempt == 0
                        && !prepared.load(Ordering::SeqCst)
                        && !cancel.is_cancelled()
                        && self.current(target)
                        && error.is("session-expired") =>
                {
                    continue;
                }
                other => return other,
            }
        }
        err("session-expired")
    }

    /// A Legendary command in the game's workspace.
    pub fn run_raw(
        &self,
        target: &Target,
        args: &[&str],
        cancel: &Cancel,
        timeout: Option<Duration>,
    ) -> Result<managed::Executed> {
        self.serialize_workspace(target, cancel, |_| {
            self.run_raw_unlocked(target, args, cancel, timeout)
        })
    }

    /// For callers already inside [`Self::serialize_workspace`].
    pub fn run_raw_unlocked(
        &self,
        target: &Target,
        args: &[&str],
        cancel: &Cancel,
        timeout: Option<Duration>,
    ) -> Result<managed::Executed> {
        let command: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        if skip_dry_run("command", &command) {
            return err(DRY_RUN_ERROR);
        }
        self.assert_current(target, cancel)?;
        let (cancel, _active) = self.track(cancel);
        let provider = self.host.provider();
        let current = || self.current(target);
        let directory = self.workspace(target);
        let result = provider.use_bundle(&target.context, &cancel, &current, |bundle, save| {
            let executed = (|| {
                self.write_session(&directory, bundle)?;
                self.assert_current(target, &cancel)?;
                let binary = legendary::check_binary()?;
                let mut full: Vec<OsString> = vec![
                    "--api-timeout".into(),
                    EPIC_LEGENDARY_API_TIMEOUT_SECONDS.to_string().into(),
                ];
                full.extend(args.iter().map(OsString::from));
                managed::execute(
                    &binary,
                    full,
                    &directory,
                    ExecuteOptions {
                        cancel: &cancel,
                        timeout: Some(timeout.unwrap_or(EPIC_SYNC_TIMEOUT)),
                        on_line: None,
                        success_codes: &[0],
                    },
                )
            })();
            // the session is saved, then the credentials cleared: later failures win.
            let saved = self.save_rotated(&directory, target, save);
            let cleaned = managed::clear_credentials(&directory);
            let executed = executed?;
            saved?;
            cleaned?;
            Ok(executed)
        })?;
        self.assert_current(target, &cancel)?;
        Ok(result)
    }

    pub fn run_json(
        &self,
        target: &Target,
        args: &[&str],
        cancel: &Cancel,
        timeout: Option<Duration>,
    ) -> Result<Value> {
        let result = self.run_raw(target, args, cancel, timeout)?;
        serde_json::from_str(&result.stdout).map_err(|_| EpicError::new("invalid-response"))
    }

    /// `launch --offline` with only the account identity.
    pub fn run_offline_launch(&self, target: &Target, cancel: &Cancel) -> Result<Value> {
        if !target.local_only {
            return err("invalid-operation");
        }
        let (cancel, _active) = self.track(cancel);
        self.serialize_workspace(target, &cancel, |directory| {
            let current = || self.current(target);
            let identity = self
                .host
                .provider()
                .local_identity(&target.context, &current)?;
            let result = (|| {
                managed::clear_credentials(directory)?;
                managed::private_json(&directory.join("user.json"), &identity)?;
                self.assert_current(target, &cancel)?;
                let binary = legendary::check_binary()?;
                let args: Vec<OsString> = vec![
                    "--api-timeout".into(),
                    EPIC_LEGENDARY_API_TIMEOUT_SECONDS.to_string().into(),
                    "launch".into(),
                    target.artifact_id.clone().into(),
                    "--offline".into(),
                    "--json".into(),
                    "--no-wine".into(),
                ];
                let executed = managed::execute(
                    &binary,
                    args,
                    directory,
                    ExecuteOptions {
                        cancel: &cancel,
                        timeout: Some(EPIC_SYNC_TIMEOUT),
                        on_line: None,
                        success_codes: &[0],
                    },
                )?;
                self.assert_current(target, &cancel)?;
                serde_json::from_str::<Value>(&executed.stdout)
                    .map_err(|_| EpicError::new("invalid-response"))
            })();
            let cleaned = managed::clear_credentials(directory);
            let value = result?;
            cleaned?;
            Ok(value)
        })
    }
}

/// Legendary can exit 0 after logging an error.
pub fn assert_succeeded(result: &managed::Executed) -> Result<()> {
    let text = format!("{}\n{}", result.stdout, result.stderr).to_ascii_uppercase();
    let failed = ["ERROR:", "FATAL:", "CRITICAL:"].iter().any(|needle| {
        text.match_indices(needle).any(|(index, _)| {
            index == 0
                || !text[..index]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_')
        })
    });
    if failed {
        return err("process-failed");
    }
    Ok(())
}
