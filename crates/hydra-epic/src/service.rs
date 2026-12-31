//! The Epic installation service: ownership checks, the install options the
//! modal shows (cached 5 minutes), preparing a target with Legendary's
//! `info`, DLCs, binding the installed executable to the game, and adopting
//! an Epic Games Store installation.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::cancel::Cancel;
use crate::error::{EpicError, Result, err};
use crate::installation::{
    self, Dlc, Installed, Target, folder_name_from_metadata, is_safe_artifact, owner_matches,
    parse_dlc_install_info, parse_install_info, parse_owner, parse_selective,
    validate_dlc_metadata, validate_metadata,
};
use crate::library::{EPIC_MAX_ARTIFACTS, compare_epic_strings, is_epic_object_id};
use crate::managed::Owner;
use crate::paths;
use crate::runtime::{Runtime, assert_succeeded};
use crate::selection::{Prepared, PreparedDlc};
use crate::session::Context;

pub const OPTIONS_CACHE: Duration = Duration::from_secs(5 * 60);
const CACHE_MAX_ENTRIES: usize = 32;
pub const OPTIONS_TIMEOUT: Duration = Duration::from_secs(90);
const DLC_RESERVE: Duration = Duration::from_secs(30);
const IMPORT_VERIFY_TIMEOUT: Duration = Duration::from_secs(60 * 60);

/// `/profile/games/epic/:objectId`'s epicImport.
#[derive(Clone, Debug, PartialEq)]
pub struct OwnedImport {
    pub connection_id: String,
    pub artifact_ids: Vec<String>,
    pub dlcs: Vec<Dlc>,
}

/// What the service needs from the app's library and Epic link.
pub trait Library: Send + Sync {
    /// The confirmed link, read fresh.
    fn capture(&self, cancel: &Cancel) -> Result<Context>;
    /// The cached link, no network.
    fn capture_local(&self) -> Option<Context>;
    /// Whether `context` is still current.
    fn current(&self, context: &Context) -> bool;
    /// GET /profile/games/epic/:objectId
    fn own_game(
        &self,
        context: &Context,
        object_id: &str,
        cancel: &Cancel,
    ) -> Result<Option<OwnedImport>>;
    /// The `epic:<objectId>` game record.
    fn get_game(&self, object_id: &str) -> Option<Map<String, Value>>;
    /// Updates the game record with a patch merged into the game.
    fn update_game(
        &self,
        object_id: &str,
        patch: &mut dyn FnMut(&Map<String, Value>) -> Result<Map<String, Value>>,
    ) -> Result<Option<Map<String, Value>>>;
}

#[derive(Clone, Debug, PartialEq)]
pub struct Owned {
    pub context: Context,
    pub game: Map<String, Value>,
    pub owner: Owner,
    pub artifact_ids: Vec<String>,
    pub dlcs: Vec<Dlc>,
}

impl Owned {
    pub fn object_id(&self) -> &str {
        self.game
            .get("objectId")
            .and_then(Value::as_str)
            .unwrap_or_default()
    }

    pub fn target(&self, artifact_id: &str, platform: &str) -> Target {
        Target {
            context: self.context.clone(),
            owner: self.owner.clone(),
            artifact_id: artifact_id.to_string(),
            platform: platform.to_string(),
            local_only: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OptionComponent {
    pub id: String,
    pub name: String,
    pub download_size_in_bytes: u64,
    pub disk_size_in_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OptionDlc {
    pub artifact_id: String,
    pub name: String,
    pub download_size_in_bytes: u64,
    pub disk_size_in_bytes: u64,
    pub installed: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallOption {
    pub preparation_id: Option<String>,
    pub artifact_id: String,
    pub platform: String,
    pub download_size_in_bytes: Option<u64>,
    pub disk_size_in_bytes: Option<u64>,
    pub supports_cloud_saves: bool,
    pub installed: bool,
    pub published_version: Option<String>,
    pub installed_version: Option<String>,
    pub components: Option<Vec<OptionComponent>>,
    pub required_download_size_in_bytes: Option<u64>,
    pub required_disk_size_in_bytes: Option<u64>,
    pub dlcs: Option<Vec<OptionDlc>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallOptions {
    pub connection_id: Option<String>,
    pub options: Vec<InstallOption>,
    pub error: Option<String>,
}

impl InstallOptions {
    pub fn failed(code: &str) -> Self {
        InstallOptions {
            error: Some(code.to_string()),
            ..Default::default()
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StartPayload {
    pub preparation_id: Option<String>,
    pub epic_object_id: String,
    pub connection_id: String,
    pub artifact_id: String,
    pub platform: String,
    pub download_path: String,
    pub add_to_queue_only: bool,
    pub components: Option<Vec<String>>,
    pub dlcs: Option<Vec<String>>,
}

pub enum DlcScope {
    /// A download resuming: exactly these DLCs (the required ones must prepare).
    Needed {
        needed: HashSet<String>,
        required: HashSet<String>,
    },
    /// The modal: as many DLCs as fit before the deadline.
    Deadline(Instant),
}

struct Receipt {
    owned: Owned,
    prepared: Prepared,
    expires: Instant,
}

struct CachedOptions {
    context: Context,
    expires: Instant,
    value: InstallOptions,
}

/// Whether a game record is this account's active import of `object_id`.
pub fn game_in_scope(game: &Map<String, Value>, context: &Context, object_id: &str) -> bool {
    let text = |key: &str| game.get(key).and_then(Value::as_str);
    let scope = game.get("epicImportScope");
    let scoped = |key: &str| scope.and_then(|s| s.get(key)).and_then(Value::as_str);
    game.get("isDeleted").and_then(Value::as_bool) != Some(true)
        && text("shop") == Some("epic")
        && text("objectId") == Some(object_id)
        && game.get("hasActiveEpicImport").and_then(Value::as_bool) == Some(true)
        && scoped("environment") == Some(context.auth.environment.as_str())
        && scoped("userId") == Some(context.auth.user_id.as_str())
        && scoped("connectionId") == Some(context.connection.connection_id.as_str())
}

/// The game's `epicInstallation`: (owner, artifactId, platform).
pub fn installation_of(game: &Map<String, Value>) -> Option<(Owner, String, String)> {
    let installation = game.get("epicInstallation").filter(|i| i.is_object())?;
    Some((
        parse_owner(installation.get("owner"))?,
        installation.get("artifactId")?.as_str()?.to_string(),
        installation.get("platform")?.as_str()?.to_string(),
    ))
}

pub struct InstallationService {
    pub runtime: Arc<Runtime>,
    library: Arc<dyn Library>,
    preparations: Mutex<Vec<(String, Receipt)>>,
    options_cache: Mutex<Vec<(String, CachedOptions)>>,
}

impl InstallationService {
    pub fn new(runtime: Arc<Runtime>, library: Arc<dyn Library>) -> Self {
        InstallationService {
            runtime,
            library,
            preparations: Mutex::new(Vec::new()),
            options_cache: Mutex::new(Vec::new()),
        }
    }

    pub fn library(&self) -> &Arc<dyn Library> {
        &self.library
    }

    fn user_data(&self) -> &Path {
        self.runtime.user_data()
    }

    fn owner(context: &Context) -> Owner {
        context.auth.owner(&context.connection)
    }

    pub fn assert_platform(&self, platform: &str) -> Result<()> {
        if let Some(reason) = crate::legendary::managed_installation_support() {
            return err(reason);
        }
        if platform != "Windows" {
            return err("unsupported-platform");
        }
        Ok(())
    }

    /// The installed game for an offline launch.
    pub fn capture_local(&self, object_id: &str, cancel: &Cancel) -> Result<Owned> {
        if !is_epic_object_id(object_id) {
            return err("invalid-artifact");
        }
        let Some(context) = self
            .library
            .capture_local()
            .filter(|_| !cancel.is_cancelled())
        else {
            return err("stale-connection");
        };
        let owner = Self::owner(&context);
        let game = self
            .library
            .get_game(object_id)
            .filter(|g| game_in_scope(g, &context, object_id))
            .ok_or_else(|| EpicError::new("game-not-owned"))?;
        let Some((installed_owner, artifact, platform)) = installation_of(&game)
            .filter(|(o, a, _)| owner_matches(o, &owner) && is_safe_artifact(a))
        else {
            return err("game-not-owned");
        };
        let owned = Owned {
            context,
            game,
            owner: installed_owner,
            artifact_ids: vec![artifact.clone()],
            dlcs: Vec::new(),
        };
        let mut target = owned.target(&artifact, &platform);
        target.local_only = true;
        self.assert_platform(&target.platform)?;
        self.metadata(&target, Some(object_id))?;
        self.runtime.assert_current(&target, cancel)?;
        Ok(owned)
    }

    /// capture: ownership confirmed by the API for the current link.
    pub fn capture(&self, object_id: &str, cancel: &Cancel) -> Result<Owned> {
        if !is_epic_object_id(object_id) {
            return err("invalid-artifact");
        }
        let context = self.library.capture(cancel)?;
        if cancel.is_cancelled() || !self.library.current(&context) {
            return Err(EpicError::cancelled());
        }
        let game = self
            .library
            .get_game(object_id)
            .filter(|g| game_in_scope(g, &context, object_id))
            .ok_or_else(|| EpicError::new("game-not-owned"))?;
        let owned = self.library.own_game(&context, object_id, cancel)?;
        if cancel.is_cancelled() || !self.library.current(&context) {
            return Err(EpicError::cancelled());
        }
        let Some(owned) = owned.filter(|o| {
            o.connection_id == context.connection.connection_id
                && !o.artifact_ids.is_empty()
                && o.artifact_ids.len() <= EPIC_MAX_ARTIFACTS
                && o.artifact_ids.iter().all(|a| is_safe_artifact(a))
        }) else {
            return err("game-not-owned");
        };
        let mut artifact_ids = owned.artifact_ids.clone();
        artifact_ids.sort_by(|a, b| compare_epic_strings(a, b));
        artifact_ids.dedup();
        Ok(Owned {
            owner: Self::owner(&context),
            context,
            game,
            artifact_ids,
            dlcs: owned.dlcs,
        })
    }

    fn assert_alias(&self, owned: &Owned, target: &Target) -> Result<()> {
        self.assert_platform(&target.platform)?;
        if !owned.artifact_ids.contains(&target.artifact_id)
            || !is_safe_artifact(&target.artifact_id)
            || !owner_matches(&owned.owner, &target.owner)
        {
            return err("invalid-artifact");
        }
        Ok(())
    }

    pub fn metadata(&self, target: &Target, object_id: Option<&str>) -> Result<Value> {
        installation::read_metadata(self.user_data(), target, object_id)
    }

    fn options_key(context: &Context, object_id: &str) -> String {
        json!([
            context.auth.environment,
            context.auth.user_id,
            context.auth.generation,
            context.connection.epic_account_id,
            context.connection.connection_id,
            object_id,
            "Windows"
        ])
        .to_string()
    }

    fn preparation_key(
        context: &Context,
        object_id: &str,
        artifact: &str,
        platform: &str,
    ) -> String {
        json!([Self::options_key(context, object_id), artifact, platform]).to_string()
    }

    fn prune_preparations(&self, list: &mut Vec<(String, Receipt)>) {
        let now = Instant::now();
        list.retain(|(_, r)| r.expires > now && self.library.current(&r.owned.context));
    }

    /// prepare: Legendary's `info` (through the adapter) for one artifact.
    pub fn prepare(
        &self,
        owned: &Owned,
        artifact_id: &str,
        platform: &str,
        cancel: &Cancel,
        scope: DlcScope,
    ) -> Result<Prepared> {
        let target = owned.target(artifact_id, platform);
        self.assert_alias(owned, &target)?;
        let key = Self::preparation_key(&owned.context, owned.object_id(), artifact_id, platform);
        let cached = {
            let mut list = self.preparations.lock().unwrap_or_else(|e| e.into_inner());
            self.prune_preparations(&mut list);
            list.iter()
                .find(|(k, _)| *k == key)
                .map(|(_, r)| r.prepared.clone())
        };
        let inspection = self.runtime.inspect(
            &target,
            owned.object_id(),
            cancel,
            cached.as_ref().and_then(|c| c.manifest.as_ref()),
            None,
        )?;
        self.runtime.assert_current(&target, cancel)?;
        let selective = parse_selective(inspection.info.get("sdl"));
        let info = parse_install_info(&inspection.info, artifact_id)?;
        let mut prepared = Prepared {
            metadata: validate_metadata(&inspection.metadata, &target, Some(owned.object_id()))?,
            target: target.clone(),
            download_size: info.download_size,
            disk_size: info.disk_size,
            supports_cloud_saves: info.supports_cloud_saves,
            version: info.version,
            manifest: inspection.manifest,
            preparation_id: uuid::Uuid::new_v4().to_string(),
            selective,
            dlcs: Vec::new(),
        };
        let needed = matches!(scope, DlcScope::Needed { .. });
        prepared.dlcs = self.prepare_dlcs(owned, &target, cancel, cached.as_ref(), scope)?;
        if needed {
            folder_name_from_metadata(&prepared.metadata, &target)?;
            return Ok(prepared);
        }
        if let Some(cached) = cached.as_ref() {
            let versions = |p: &Prepared| {
                p.dlcs
                    .iter()
                    .map(|d| (d.artifact_id.clone(), d.version.clone()))
                    .collect::<Vec<_>>()
            };
            if cached.version == prepared.version
                && cached.download_size == prepared.download_size
                && cached.disk_size == prepared.disk_size
                && cached.supports_cloud_saves == prepared.supports_cloud_saves
                && cached.metadata == prepared.metadata
                && cached.selective == prepared.selective
                && versions(cached) == versions(&prepared)
            {
                prepared.preparation_id = cached.preparation_id.clone();
            } else {
                let options_key = Self::options_key(&owned.context, owned.object_id());
                self.options_cache
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .retain(|(k, _)| *k != options_key);
            }
        }
        // Validate the eventual folder before advertising an installable choice.
        folder_name_from_metadata(&prepared.metadata, &target)?;
        let mut list = self.preparations.lock().unwrap_or_else(|e| e.into_inner());
        list.retain(|(k, _)| *k != key);
        list.push((
            key,
            Receipt {
                owned: owned.clone(),
                prepared: prepared.clone(),
                expires: Instant::now() + OPTIONS_CACHE,
            },
        ));
        while list.len() > CACHE_MAX_ENTRIES {
            list.remove(0);
        }
        Ok(prepared)
    }

    fn prepare_dlcs(
        &self,
        owned: &Owned,
        base: &Target,
        cancel: &Cancel,
        cached: Option<&Prepared>,
        scope: DlcScope,
    ) -> Result<Vec<PreparedDlc>> {
        cancel.check()?;
        let cached_dlcs = cached.map(|c| c.dlcs.as_slice()).unwrap_or_default();
        match scope {
            DlcScope::Needed { needed, required } => {
                if required
                    .iter()
                    .any(|r| !owned.dlcs.iter().any(|d| &d.artifact_id == r))
                {
                    return err("not-installable");
                }
                let mut prepared = Vec::new();
                for dlc in owned
                    .dlcs
                    .iter()
                    .filter(|d| needed.contains(&d.artifact_id))
                {
                    if let Some(item) = self.prepare_dlc(
                        owned,
                        base,
                        dlc,
                        cancel,
                        cached_dlcs,
                        required.contains(&dlc.artifact_id),
                    )? {
                        prepared.push(item);
                    }
                }
                Ok(prepared)
            }
            DlcScope::Deadline(deadline) => {
                let budget =
                    cancel.with_timeout(deadline.saturating_duration_since(Instant::now()));
                let mut prepared = Vec::new();
                for dlc in &owned.dlcs {
                    match self.prepare_dlc(owned, base, dlc, &budget, cached_dlcs, false) {
                        Ok(Some(item)) => prepared.push(item),
                        Ok(None) => {}
                        Err(_) if !cancel.is_cancelled() && budget.is_cancelled() => break,
                        Err(error) => return Err(error),
                    }
                }
                Ok(prepared)
            }
        }
    }

    fn prepare_dlc(
        &self,
        owned: &Owned,
        base: &Target,
        dlc: &Dlc,
        cancel: &Cancel,
        cached: &[PreparedDlc],
        required: bool,
    ) -> Result<Option<PreparedDlc>> {
        cancel.check()?;
        let target = owned.target(&dlc.artifact_id, &base.platform);
        let object_id = format!("{}:{}", dlc.namespace, dlc.catalog_item_id);
        if !is_safe_artifact(&dlc.artifact_id)
            || !is_epic_object_id(&object_id)
            || owned.artifact_ids.contains(&dlc.artifact_id)
        {
            return Ok(None);
        }
        let result = (|| -> Result<PreparedDlc> {
            let previous = cached.iter().find(|c| c.artifact_id == dlc.artifact_id);
            let inspection = self.runtime.inspect(
                &target,
                &object_id,
                cancel,
                previous.and_then(|p| p.manifest.as_ref()),
                Some((base, owned.object_id())),
            )?;
            self.runtime.assert_current(&target, cancel)?;
            let (download_size, disk_size, version) =
                parse_dlc_install_info(&inspection.info, &dlc.artifact_id)?;
            let metadata = validate_dlc_metadata(
                &inspection.metadata,
                &target,
                dlc,
                &base.artifact_id,
                owned.object_id(),
            )?;
            Ok(PreparedDlc {
                target: target.clone(),
                object_id: object_id.clone(),
                artifact_id: dlc.artifact_id.clone(),
                name: dlc.name.clone(),
                version,
                download_size,
                disk_size,
                metadata,
                manifest: inspection.manifest,
            })
        })();
        match result {
            Ok(item) => Ok(Some(item)),
            Err(error)
                if required
                    || cancel.is_cancelled()
                    || error.is("operation-cancelled")
                    || error.is("stale-connection") =>
            {
                Err(error)
            }
            Err(_) => Ok(None),
        }
    }

    /// The modal's preparation, or one fresh targeted one.
    pub fn resolve_preparation(
        &self,
        payload: &StartPayload,
        cancel: &Cancel,
    ) -> Result<(Owned, Prepared)> {
        cancel.check()?;
        self.assert_platform(&payload.platform)?;
        let local = self.library.capture_local();
        let found = {
            let mut list = self.preparations.lock().unwrap_or_else(|e| e.into_inner());
            self.prune_preparations(&mut list);
            list.iter()
                .find(|(_, r)| {
                    r.owned.object_id() == payload.epic_object_id
                        && r.owned.context.connection.connection_id == payload.connection_id
                        && r.prepared.target.artifact_id == payload.artifact_id
                        && r.prepared.target.platform == payload.platform
                        && payload
                            .preparation_id
                            .as_ref()
                            .is_none_or(|id| *id == r.prepared.preparation_id)
                        && local.as_ref().is_none_or(|l| {
                            Self::options_key(l, &payload.epic_object_id)
                                == Self::options_key(&r.owned.context, &payload.epic_object_id)
                        })
                })
                .map(|(_, r)| (r.owned.clone(), r.prepared.clone()))
        };
        if let Some((mut owned, prepared)) = found {
            let game = self
                .library
                .get_game(&payload.epic_object_id)
                .filter(|g| game_in_scope(g, &owned.context, &payload.epic_object_id))
                .ok_or_else(|| EpicError::new("game-not-owned"))?;
            self.runtime.assert_current(&prepared.target, cancel)?;
            owned.game = game;
            return Ok((owned, prepared));
        }
        // Expired previews perform one targeted preparation only.
        let owned = self.capture(&payload.epic_object_id, cancel)?;
        if owned.context.connection.connection_id != payload.connection_id {
            return err("stale-connection");
        }
        let prepared = self.prepare(
            &owned,
            &payload.artifact_id,
            &payload.platform,
            cancel,
            DlcScope::Deadline(Instant::now() + OPTIONS_TIMEOUT - DLC_RESERVE),
        )?;
        Ok((owned, prepared))
    }

    /// The metadata Legendary installs from.
    pub fn persist_preparation(
        &self,
        prepared: &Prepared,
        object_id: &str,
        cancel: &Cancel,
    ) -> Result<()> {
        let metadata = validate_metadata(&prepared.metadata, &prepared.target, Some(object_id))?;
        self.runtime
            .serialize_workspace(&prepared.target, cancel, |directory| {
                self.runtime.assert_current(&prepared.target, cancel)?;
                let folder = directory.join("metadata");
                std::fs::create_dir_all(&folder).map_err(|_| EpicError::new("invalid-path"))?;
                crate::store::restrict_directory(&folder);
                self.runtime.assert_current(&prepared.target, cancel)?;
                installation::write_managed_json(
                    &folder.join(format!("{}.json", prepared.target.artifact_id)),
                    &metadata,
                )
            })
    }

    pub fn invalidate_options(&self, object_id: &str) {
        let Some(context) = self.library.capture_local() else {
            return;
        };
        let key = Self::options_key(&context, object_id);
        self.options_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|(k, _)| *k != key);
    }

    /// The install modal's builds, never an Err (the error is in the result).
    pub fn get_options(&self, object_id: &str, cancel: &Cancel) -> InstallOptions {
        let cancel = cancel.with_timeout(OPTIONS_TIMEOUT);
        let deadline = Instant::now() + OPTIONS_TIMEOUT;
        match self.get_options_inner(object_id, &cancel, deadline) {
            Ok(options) => options,
            Err(error) => InstallOptions::failed(error.code()),
        }
    }

    fn get_options_inner(
        &self,
        object_id: &str,
        cancel: &Cancel,
        deadline: Instant,
    ) -> Result<InstallOptions> {
        cancel.check()?;
        self.assert_platform("Windows")?;
        if !is_epic_object_id(object_id) {
            return err("invalid-artifact");
        }
        let context = match self
            .library
            .capture_local()
            .filter(|c| self.library.current(c))
        {
            Some(context) => context,
            None => self.library.capture(cancel)?,
        };
        if !self.library.current(&context) || cancel.is_cancelled() {
            return Err(EpicError::cancelled());
        }
        if !self
            .library
            .get_game(object_id)
            .is_some_and(|g| game_in_scope(&g, &context, object_id))
        {
            return err("game-not-owned");
        }
        let key = Self::options_key(&context, object_id);
        let cached = {
            let mut cache = self.options_cache.lock().unwrap_or_else(|e| e.into_inner());
            let now = Instant::now();
            cache.retain(|(_, c)| c.expires > now && self.library.current(&c.context));
            cache
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, c)| c.value.clone())
        };
        let reused = cached.is_some();
        let result = match cached {
            Some(value) => value,
            None => {
                let value = self.load_options(object_id, cancel, deadline, &context);
                if value.error.is_none() && !value.options.is_empty() && !cancel.is_cancelled() {
                    let mut cache = self.options_cache.lock().unwrap_or_else(|e| e.into_inner());
                    cache.retain(|(k, _)| *k != key);
                    cache.push((
                        key.clone(),
                        CachedOptions {
                            context: context.clone(),
                            expires: Instant::now() + OPTIONS_CACHE,
                            value: value.clone(),
                        },
                    ));
                    while cache.len() > CACHE_MAX_ENTRIES {
                        cache.remove(0);
                    }
                }
                value
            }
        };
        if !self.library.current(&context) || cancel.is_cancelled() {
            return Err(EpicError::cancelled());
        }
        if result.error.is_some() || result.options.is_empty() || !reused {
            return Ok(result);
        }
        // Installation status may change while the preview is warm.
        let mut result = result;
        for option in &mut result.options {
            let target = Target::new(&context, &option.artifact_id, &option.platform);
            let installed = self.read_installed_for_repair(&target, Some(object_id), None)?;
            let installed_dlcs = installed
                .as_ref()
                .map(|i| self.read_installed_dlcs(&target, &i.install_path))
                .unwrap_or_default();
            option.installed = installed.is_some();
            option.installed_version = installed.map(|i| i.version);
            if let Some(dlcs) = option.dlcs.as_mut() {
                for dlc in dlcs {
                    dlc.installed = installed_dlcs.iter().any(|(a, _)| *a == dlc.artifact_id);
                }
            }
        }
        Ok(result)
    }

    fn load_options(
        &self,
        object_id: &str,
        cancel: &Cancel,
        deadline: Instant,
        expected: &Context,
    ) -> InstallOptions {
        let result = (|| -> Result<InstallOptions> {
            self.assert_platform("Windows")?;
            let owned = self.capture(object_id, cancel)?;
            if !self.library.current(expected)
                || Self::options_key(expected, object_id)
                    != Self::options_key(&owned.context, object_id)
            {
                return Err(EpicError::cancelled());
            }
            let mut options = Vec::new();
            let mut invalid: Option<EpicError> = None;
            let dlc_deadline = deadline
                .checked_sub(DLC_RESERVE)
                .unwrap_or_else(Instant::now);
            for artifact in &owned.artifact_ids {
                let attempt = (|| -> Result<InstallOption> {
                    let prepared = self.prepare(
                        &owned,
                        artifact,
                        "Windows",
                        cancel,
                        DlcScope::Deadline(dlc_deadline),
                    )?;
                    let installed =
                        self.read_installed_for_repair(&prepared.target, Some(object_id), None)?;
                    let installed_dlcs = installed
                        .as_ref()
                        .map(|i| self.read_installed_dlcs(&prepared.target, &i.install_path))
                        .unwrap_or_default();
                    Ok(option_of(&prepared, installed.as_ref(), &installed_dlcs))
                })();
                match attempt {
                    Ok(option) => options.push(option),
                    Err(error)
                        if [
                            "invalid-artifact",
                            "not-installable",
                            "external-launcher-required",
                        ]
                        .contains(&error.code()) =>
                    {
                        if !invalid
                            .as_ref()
                            .is_some_and(|i| i.is("external-launcher-required"))
                        {
                            invalid = Some(error);
                        }
                    }
                    Err(error) => return Err(error),
                }
            }
            let error = options
                .is_empty()
                .then(|| invalid.map_or("not-installable".to_string(), |i| i.code().to_string()));
            Ok(InstallOptions {
                connection_id: Some(owned.context.connection.connection_id.clone()),
                options,
                error,
            })
        })();
        result.unwrap_or_else(|error| InstallOptions::failed(error.code()))
    }

    pub fn read_installed(
        &self,
        target: &Target,
        object_id: Option<&str>,
        install_path: Option<&Path>,
    ) -> Result<Option<Installed>> {
        installation::read_installed(self.user_data(), target, object_id, install_path)
    }

    pub fn read_installed_for_repair(
        &self,
        target: &Target,
        object_id: Option<&str>,
        install_path: Option<&Path>,
    ) -> Result<Option<Installed>> {
        installation::read_installed_for_repair(self.user_data(), target, object_id, install_path)
    }

    pub fn read_installed_dlcs(
        &self,
        target: &Target,
        install_path: &Path,
    ) -> Vec<(String, String)> {
        installation::read_installed_dlcs(self.user_data(), target, install_path)
    }

    /// Confirm the prerequisites (Linux launches; Windows marks them in
    /// download.rs)
    pub fn confirm_prerequisites(
        &self,
        target: &Target,
        installed: &Installed,
        cancel: &Cancel,
    ) -> Result<()> {
        if installed.prereq_info().is_none() {
            return Ok(());
        }
        self.runtime
            .serialize_workspace(target, cancel, |directory| {
                self.runtime.assert_current(target, cancel)?;
                installation::patch_installed_entry(directory, &target.artifact_id, |entry| {
                    if entry.get("version").and_then(Value::as_str)
                        != Some(installed.version.as_str())
                        || entry.get("install_path").and_then(Value::as_str)
                            != Some(installed.install_path_raw.as_str())
                    {
                        return err("installation-incomplete");
                    }
                    let info = entry
                        .get_mut("prereq_info")
                        .and_then(Value::as_object_mut)
                        .ok_or_else(|| EpicError::new("installation-incomplete"))?;
                    info.insert("installed".into(), json!(true));
                    Ok(())
                })
            })
    }

    pub fn folder_name(&self, target: &Target, object_id: &str) -> Result<String> {
        folder_name_from_metadata(&self.metadata(target, Some(object_id))?, target)
    }

    /// The game's executable, size and epicInstallation from installed.json.
    pub fn bind(
        &self,
        owned: &Owned,
        target: &Target,
        installed: &Installed,
        cancel: &Cancel,
    ) -> Result<Map<String, Value>> {
        self.runtime.assert_current(target, cancel)?;
        let object_id = owned.object_id().to_string();
        let updated = self.library.update_game(&object_id, &mut |latest| {
            self.runtime.assert_current(target, cancel)?;
            let text = |key: &str| latest.get(key).and_then(Value::as_str);
            if latest.get("isDeleted").and_then(Value::as_bool) == Some(true)
                || text("shop") != Some("epic")
                || text("objectId") != Some(object_id.as_str())
            {
                return err("game-not-owned");
            }
            let scope = latest.get("epicImportScope");
            let scoped = |key: &str| scope.and_then(|s| s.get(key)).and_then(Value::as_str);
            if latest.get("hasActiveEpicImport").and_then(Value::as_bool) != Some(true)
                || scoped("connectionId") != Some(target.context.connection.connection_id.as_str())
                || scoped("environment") != Some(target.context.auth.environment.as_str())
                || scoped("userId") != Some(target.context.auth.user_id.as_str())
            {
                return err("stale-connection");
            }
            let same = installation_of(latest).is_some_and(|(o, a, p)| {
                owner_matches(&o, &target.owner) && a == target.artifact_id && p == target.platform
            });
            let mut installation = if same {
                latest
                    .get("epicInstallation")
                    .and_then(Value::as_object)
                    .cloned()
                    .unwrap_or_default()
            } else {
                Map::new()
            };
            installation.insert("owner".into(), target.owner.to_json());
            installation.insert("artifactId".into(), json!(target.artifact_id));
            installation.insert("platform".into(), json!(target.platform));
            let mut patch = Map::new();
            patch.insert(
                "executablePath".into(),
                json!(installed.executable_path.to_string_lossy()),
            );
            patch.insert(
                "executablePathUpdatedAt".into(),
                json!(hydra_core::library_actions::now_iso()),
            );
            patch.insert("installedSizeInBytes".into(), json!(installed.install_size));
            patch.insert("epicInstallation".into(), Value::Object(installation));
            Ok(patch)
        })?;
        updated.ok_or_else(|| EpicError::new("game-not-owned"))
    }

    /// Register an Epic Games Store install in the managed workspace instead
    /// of downloading again. Game files are only read.
    pub fn import_existing(
        &self,
        object_id: &str,
        artifact_id: &str,
        install_location: &str,
        cancel: &Cancel,
    ) -> Result<(Owned, Target, Installed)> {
        let owned = self.capture(object_id, cancel)?;
        if owned
            .game
            .get("epicInstallation")
            .is_some_and(|i| !i.is_null())
        {
            return err("operation-in-progress");
        }
        let target = owned.target(artifact_id, "Windows");
        self.assert_alias(&owned, &target)?;
        let install_path = paths::realpath(Path::new(install_location))
            .ok_or_else(|| EpicError::new("installation-missing"))?;
        let meta =
            std::fs::symlink_metadata(&install_path).map_err(|_| EpicError::new("invalid-path"))?;
        if !meta.is_dir()
            || meta.file_type().is_symlink()
            || !install_path.join(".egstore").is_dir()
        {
            return err("invalid-path");
        }
        let result = (|| {
            self.import_artifact(
                &target,
                &target.artifact_id,
                &install_path,
                IMPORT_VERIFY_TIMEOUT,
                cancel,
            )?;
            let installed = self
                .read_installed(&target, Some(object_id), Some(&install_path))?
                .ok_or_else(|| EpicError::new("installation-incomplete"))?;
            self.bind(&owned, &target, &installed, cancel)?;
            Ok(installed)
        })();
        match result {
            Ok(installed) => Ok((owned, target, installed)),
            Err(error) => {
                // An unverifiable store install stays a normal download in Hydra.
                let _ = self.forget_installation(&target);
                Err(error)
            }
        }
    }

    /// The DLCs of an adopted game that the Epic Games Store installed with
    /// it; the ones it didn't are skipped.
    pub fn import_dlcs(
        &self,
        owned: &Owned,
        target: &Target,
        install_path: &Path,
        verify_timeout: Duration,
        cancel: &Cancel,
    ) {
        for dlc in &owned.dlcs {
            let imported = self.import_artifact(
                target,
                &dlc.artifact_id,
                install_path,
                verify_timeout,
                cancel,
            );
            if let Err(error) = imported {
                let _ = self.forget_unverified_dlc(target, &dlc.artifact_id);
                if error.is("operation-cancelled") {
                    return;
                }
            }
        }
    }

    /// Legendary's `import` of one artifact, verified when Legendary asks for
    /// it. It also writes the metadata that `read_installed` validates.
    fn import_artifact(
        &self,
        target: &Target,
        artifact_id: &str,
        install_path: &Path,
        verify_timeout: Duration,
        cancel: &Cancel,
    ) -> Result<()> {
        let location = install_path.to_string_lossy();
        assert_succeeded(&self.runtime.run_raw(
            target,
            &[
                "-y",
                "import",
                artifact_id,
                &location,
                "--platform",
                "Windows",
                // an owned DLC that isn't installed logs an error, which
                // `assert_succeeded` takes for a failed import
                "--skip-dlcs",
            ],
            cancel,
            Some(OPTIONS_TIMEOUT),
        )?)?;
        self.runtime.assert_current(target, cancel)?;
        if !self.needs_verification(target, artifact_id) {
            return Ok(());
        }
        let verified = self.runtime.run_raw(
            target,
            &["verify", artifact_id],
            cancel,
            Some(verify_timeout),
        )?;
        assert_succeeded(&verified)?;
        if !format!("{}\n{}", verified.stdout, verified.stderr)
            .contains("Verification finished successfully.")
        {
            return err("installation-incomplete");
        }
        self.mark_verified(target, artifact_id, install_path, cancel)
    }

    fn needs_verification(&self, target: &Target, artifact_id: &str) -> bool {
        installation::read_managed_json(&self.runtime.workspace(target).join("installed.json"))
            .ok()
            .flatten()
            .and_then(|v| v.get(artifact_id).cloned())
            .is_some_and(|e| e.get("needs_verification") == Some(&json!(true)))
    }

    /// A clean verification clears the flag, like Legendary's repair.
    fn mark_verified(
        &self,
        target: &Target,
        artifact_id: &str,
        install_path: &Path,
        cancel: &Cancel,
    ) -> Result<()> {
        self.runtime
            .serialize_workspace(target, cancel, |directory| {
                installation::patch_installed_entry(directory, artifact_id, |entry| {
                    let same = entry
                        .get("install_path")
                        .and_then(Value::as_str)
                        .and_then(|p| paths::realpath(Path::new(p)))
                        .is_some_and(|p| paths::same(&p, install_path));
                    if !same {
                        return err("installation-incomplete");
                    }
                    entry.insert("needs_verification".into(), json!(false));
                    Ok(())
                })
            })
    }

    fn forget_unverified_dlc(&self, target: &Target, artifact_id: &str) -> Result<()> {
        self.runtime
            .serialize_local_workspace(target, &Cancel::new(), |directory| {
                let file = directory.join("installed.json");
                let Some(mut value) = installation::read_managed_json(&file)? else {
                    return Ok(());
                };
                let map = value
                    .as_object_mut()
                    .ok_or_else(|| EpicError::new("invalid-response"))?;
                let unverified = map
                    .get(artifact_id)
                    .is_some_and(|e| e.get("needs_verification") == Some(&json!(true)));
                if !unverified {
                    return Ok(());
                }
                map.remove(artifact_id);
                installation::write_managed_json(&file, &value)
            })
    }

    pub fn forget_installation(&self, target: &Target) -> Result<()> {
        self.runtime
            .serialize_workspace(target, &Cancel::new(), |directory| {
                let file = directory.join("installed.json");
                let Some(mut value) = installation::read_managed_json(&file)? else {
                    return Ok(());
                };
                let map = value
                    .as_object_mut()
                    .ok_or_else(|| EpicError::new("invalid-response"))?;
                installation::forget_installed_entries(map, &target.artifact_id);
                installation::write_managed_json(&file, &value)
            })
    }
}

/// The install option the modal lists.
pub fn option_of(
    prepared: &Prepared,
    installed: Option<&Installed>,
    installed_dlcs: &[(String, String)],
) -> InstallOption {
    InstallOption {
        preparation_id: Some(prepared.preparation_id.clone()),
        artifact_id: prepared.target.artifact_id.clone(),
        platform: prepared.target.platform.clone(),
        download_size_in_bytes: Some(prepared.download_size),
        disk_size_in_bytes: Some(prepared.disk_size),
        supports_cloud_saves: prepared.supports_cloud_saves,
        installed: installed.is_some(),
        published_version: Some(prepared.version.clone()),
        installed_version: installed.map(|i| i.version.clone()),
        components: prepared.selective.as_ref().map(|s| {
            s.packs
                .iter()
                .map(|p| OptionComponent {
                    id: p.id.clone(),
                    name: p.name.clone(),
                    download_size_in_bytes: p.download_size,
                    disk_size_in_bytes: p.disk_size,
                })
                .collect()
        }),
        required_download_size_in_bytes: prepared.selective.as_ref().map(|s| s.download_size),
        required_disk_size_in_bytes: prepared.selective.as_ref().map(|s| s.disk_size),
        dlcs: (!prepared.dlcs.is_empty()).then(|| {
            prepared
                .dlcs
                .iter()
                .map(|d| OptionDlc {
                    artifact_id: d.artifact_id.clone(),
                    name: d.name.clone(),
                    download_size_in_bytes: d.download_size,
                    disk_size_in_bytes: d.disk_size,
                    installed: installed_dlcs.iter().any(|(a, _)| *a == d.artifact_id),
                })
                .collect()
        }),
    }
}

/// The install folder a download record names.
pub fn destination(download_path: &str, folder_name: &str) -> PathBuf {
    paths::resolve(Path::new(download_path), folder_name)
}

/// What the modal's current choice downloads and needs on disk.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choice {
    pub components: Option<Vec<String>>,
    pub dlcs: Vec<String>,
    pub download_size: Option<u64>,
    pub disk_size: Option<u64>,
}

pub fn install_choice(
    option: Option<&InstallOption>,
    excluded_components: &HashSet<String>,
    excluded_dlcs: &HashSet<String>,
) -> Choice {
    let Some(option) = option else {
        return Choice::default();
    };
    let packs: Vec<&OptionComponent> = option
        .components
        .iter()
        .flatten()
        .filter(|c| !excluded_components.contains(&c.id))
        .collect();
    let dlcs: Vec<&OptionDlc> = option
        .dlcs
        .iter()
        .flatten()
        .filter(|d| !d.installed && !excluded_dlcs.contains(&d.artifact_id))
        .collect();
    let partial = option
        .components
        .as_ref()
        .is_some_and(|c| packs.len() < c.len());
    let game_installed = option.installed
        && option
            .installed_version
            .as_ref()
            .is_some_and(|v| !v.is_empty() && Some(v) == option.published_version.as_ref());
    let game_bytes = |required: Option<u64>, pack_bytes: u64, full: Option<u64>| {
        if game_installed {
            Some(0)
        } else if partial {
            Some(required.unwrap_or(0) + pack_bytes)
        } else {
            full
        }
    };
    let download = game_bytes(
        option.required_download_size_in_bytes,
        packs.iter().map(|p| p.download_size_in_bytes).sum(),
        option.download_size_in_bytes,
    );
    let disk = game_bytes(
        option.required_disk_size_in_bytes,
        packs.iter().map(|p| p.disk_size_in_bytes).sum(),
        option.disk_size_in_bytes,
    );
    Choice {
        components: option
            .components
            .as_ref()
            .map(|_| packs.iter().map(|p| p.id.clone()).collect()),
        dlcs: dlcs.iter().map(|d| d.artifact_id.clone()).collect(),
        download_size: download
            .map(|d| d + dlcs.iter().map(|d| d.download_size_in_bytes).sum::<u64>()),
        disk_size: disk.map(|d| d + dlcs.iter().map(|d| d.disk_size_in_bytes).sum::<u64>()),
    }
}

#[cfg(all(test, target_os = "linux", target_arch = "x86_64"))]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;
    use std::sync::Once;

    use super::*;
    use crate::download::{Download, DownloadHost, DownloadService};
    use crate::protocol::Connection;
    use crate::runtime::Host;
    use crate::session::{AuthContext, SessionProvider};
    use crate::store::{Store, scope_key};

    const OBJECT_ID: &str = "ns:item";
    const SLOW_DLC_TIMEOUT: Duration = Duration::from_secs(2);
    const SLOW_DLC_START_TIMEOUT: Duration = Duration::from_secs(20);
    const SLOW_DLC_POLL_INTERVAL: Duration = Duration::from_millis(20);

    /// Legendary's `import` and `verify`: what they log and write to
    /// installed.json, chosen by the artifact's name.
    const LEGENDARY: &str = r#"#!/bin/sh
cfg=$LEGENDARY_CONFIG_PATH
for last; do :; done
case " $* " in
*" verify "*)
    case $last in
    dlc-broken) echo '[cli] ERROR: File does not match hash: "x"' >&2 ;;
    dlc-slow) : >"$cfg/verifying"; exec sleep 60 ;;
    *) echo '[cli] INFO: Verification finished successfully.' >&2 ;;
    esac
    exit ;;
esac
while [ "$1" != import ]; do shift; done
id=$2 dir=$3 dlc=false
case " $* " in *" --skip-dlcs "*) ;; *) id=dlc-missing ;; esac
case $id in
dlc-missing) echo '[cli] ERROR: No files belonging to DLC' >&2; exit ;;
dlc-*) dlc=true ;;
esac
entry="\"$id\":{\"app_name\":\"$id\",\"install_path\":\"$dir\",\"version\":\"1\",\"executable\":\"game.exe\",\"install_size\":1,\"platform\":\"Windows\",\"is_dlc\":$dlc,\"needs_verification\":true}"
if [ -f "$cfg/installed.json" ]; then
    rest=$(cat "$cfg/installed.json")
    entry="$entry,${rest#?}"
else
    entry="$entry}"
fi
echo "{$entry" >"$cfg/installed.json"
mkdir -p "$cfg/metadata"
echo "{\"app_name\":\"$id\",\"metadata\":{\"namespace\":\"ns\",\"id\":\"item\",\"categories\":[{\"path\":\"games\"}]},\"asset_infos\":{\"Windows\":{\"app_name\":\"$id\",\"namespace\":\"ns\",\"catalog_item_id\":\"item\"}}}" >"$cfg/metadata/$id.json"
"#;

    struct TestHost {
        user_data: PathBuf,
        provider: SessionProvider,
    }

    impl Host for TestHost {
        fn user_data(&self) -> &Path {
            &self.user_data
        }
        fn provider(&self) -> &SessionProvider {
            &self.provider
        }
        fn target_current(&self, _: &Target) -> bool {
            true
        }
    }

    struct TestLibrary {
        context: Context,
        dlcs: Vec<Dlc>,
        game: Mutex<Map<String, Value>>,
    }

    impl Library for TestLibrary {
        fn capture(&self, _: &Cancel) -> Result<Context> {
            Ok(self.context.clone())
        }
        fn capture_local(&self) -> Option<Context> {
            Some(self.context.clone())
        }
        fn current(&self, _: &Context) -> bool {
            true
        }
        fn own_game(&self, _: &Context, _: &str, _: &Cancel) -> Result<Option<OwnedImport>> {
            Ok(Some(OwnedImport {
                connection_id: self.context.connection.connection_id.clone(),
                artifact_ids: vec!["base".into()],
                dlcs: self.dlcs.clone(),
            }))
        }
        fn get_game(&self, _: &str) -> Option<Map<String, Value>> {
            Some(self.game.lock().unwrap().clone())
        }
        fn update_game(
            &self,
            _: &str,
            patch: &mut dyn FnMut(&Map<String, Value>) -> Result<Map<String, Value>>,
        ) -> Result<Option<Map<String, Value>>> {
            let mut game = self.game.lock().unwrap();
            let patch = patch(&game)?;
            game.extend(patch);
            Ok(Some(game.clone()))
        }
    }

    struct TestDownloads(Mutex<Option<Download>>);

    impl DownloadHost for TestDownloads {
        fn get_download(&self, _: &str) -> Option<Download> {
            self.0.lock().unwrap().clone()
        }
        fn put_download(&self, _: &str, download: &Download) {
            *self.0.lock().unwrap() = Some(download.clone());
        }
        fn start_prepared(&self, _: Download) -> Result<()> {
            unreachable!()
        }
        fn enqueue_prepared(&self, _: Download) -> Result<()> {
            unreachable!()
        }
        fn is_game_running(&self, _: &str) -> bool {
            false
        }
        fn free_space(&self, _: &Path) -> Option<u64> {
            None
        }
        fn after_game_updated(&self) {}
    }

    struct Fixture {
        root: PathBuf,
        service: Arc<InstallationService>,
        target: Target,
        game: PathBuf,
    }

    impl Fixture {
        fn import_game(&self) -> Owned {
            self.service
                .import_existing(
                    OBJECT_ID,
                    "base",
                    &self.game.to_string_lossy(),
                    &Cancel::new(),
                )
                .unwrap()
                .0
        }

        fn wait_for_slow_dlc(&self) {
            let verifying = self.workspace().join("verifying");
            let deadline = Instant::now() + SLOW_DLC_START_TIMEOUT;
            while !verifying.exists() && Instant::now() < deadline {
                std::thread::sleep(SLOW_DLC_POLL_INTERVAL);
            }
            assert!(verifying.exists());
        }

        fn workspace(&self) -> PathBuf {
            self.service.runtime.workspace(&self.target)
        }

        fn entries(&self) -> Vec<String> {
            let file = self.workspace().join("installed.json");
            let value = installation::read_managed_json(&file).unwrap().unwrap();
            let mut entries: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
            entries.sort();
            entries
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn use_test_legendary() {
        static WRITTEN: Once = Once::new();
        WRITTEN.call_once(|| {
            let dir = std::env::temp_dir().join(format!("hydra-legendary-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let file = dir.join("legendary");
            std::fs::write(&file, LEGENDARY).unwrap();
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
            unsafe { std::env::set_var("HYDRA_LEGENDARY_DIR", dir) };
        });
    }

    /// An installed game of an account that owns `dlcs`.
    fn fixture(name: &str, dlcs: &[&str]) -> Fixture {
        use_test_legendary();
        let root = std::env::temp_dir().join(format!("hydra-epic-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (user_data, game) = (root.join("data"), root.join("Game"));
        std::fs::create_dir_all(&user_data).unwrap();
        std::fs::create_dir_all(game.join(".egstore")).unwrap();
        std::fs::write(game.join("game.exe"), "").unwrap();

        let account = "a".repeat(32);
        let context = Context {
            auth: AuthContext {
                environment: "https://hydra.test".into(),
                user_id: "user".into(),
                generation: 1,
            },
            connection: Connection {
                connection_id: "connection1".into(),
                epic_account_id: account.clone(),
                display_name: "name".into(),
                connected_at: "2026-01-01T00:00:00Z".into(),
                achievements_snapshot_version: false,
                dlc_snapshot_version: true,
                last_synced_at: None,
                latest_sync_run: None,
            },
        };
        let expires = "2999-01-01T00:00:00Z";
        let store = Store::new(&user_data);
        let session = json!({
            "schemaVersion": 1,
            "connection": context.connection.to_json(),
            "bundle": {
                "user": {
                    "account_id": account,
                    "displayName": "name",
                    "access_token": "access",
                    "refresh_token": "refresh",
                    "expires_at": expires,
                    "refresh_expires_at": expires,
                },
                "version": { "data": {} },
            },
        });
        let key = scope_key(&context.auth.scope()).unwrap();
        store.open().unwrap().put(&key, &session).unwrap();
        let target = Target::new(&context, "base", "Windows");
        let record = json!({
            "shop": "epic",
            "objectId": OBJECT_ID,
            "hasActiveEpicImport": true,
            "epicImportScope": {
                "environment": context.auth.environment,
                "userId": context.auth.user_id,
                "connectionId": context.connection.connection_id,
            },
        });
        let library = TestLibrary {
            context,
            dlcs: dlcs
                .iter()
                .map(|id| Dlc {
                    artifact_id: id.to_string(),
                    namespace: "ns".into(),
                    catalog_item_id: id.to_string(),
                    name: id.to_string(),
                })
                .collect(),
            game: Mutex::new(record.as_object().unwrap().clone()),
        };
        let provider = SessionProvider::new(store, user_data.clone());
        let runtime = Runtime::new(Arc::new(TestHost {
            user_data,
            provider,
        }));
        Fixture {
            root,
            service: Arc::new(InstallationService::new(
                Arc::new(runtime),
                Arc::new(library),
            )),
            target,
            game,
        }
    }

    #[test]
    fn only_installed_dlcs_are_kept_with_an_imported_game() {
        let game = fixture(
            "dlcs",
            &["dlc-missing", "dlc-broken", "dlc-slow", "dlc-good"],
        );
        let owned = game.import_game();
        game.service.import_dlcs(
            &owned,
            &game.target,
            &game.game,
            SLOW_DLC_TIMEOUT,
            &Cancel::new(),
        );
        assert_eq!(game.entries(), ["base", "dlc-good"]);
        assert_eq!(
            game.service.read_installed_dlcs(&game.target, &game.game),
            [("dlc-good".to_string(), "1".to_string())]
        );
    }

    #[test]
    fn a_removal_waits_for_the_dlc_import_it_cancels() {
        let game = fixture("removal", &["dlc-slow", "dlc-good"]);
        let host = Arc::new(TestDownloads(Mutex::new(None)));
        let downloads = DownloadService::new(game.service.clone(), host);
        std::thread::scope(|scope| {
            let import = scope.spawn(|| {
                downloads.import_store_installation(
                    OBJECT_ID,
                    "base",
                    &game.game.to_string_lossy(),
                    &Cancel::new(),
                )
            });
            game.wait_for_slow_dlc();
            downloads.stop_dlc_import(OBJECT_ID);
            assert_eq!(game.entries(), ["base"]);
            assert_eq!(import.join().unwrap(), Ok(()));
        });
        assert_eq!(game.entries(), ["base"]);
    }
}
