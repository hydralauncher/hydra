//! shadPS4's cloud saves v2 provider: the data folder (its status and its
//! picker), the save scanner, the savedata restore rule, the catalogue's
//! title ids, the game folders' ids and save title ids, and the game
//! identity checks. The game folder identity, the save title ids and the
//! data folder status reach the generic disc path through the provider.
//!
//! shadPS4 keeps its config in a data folder (`<launcher dir>/user` for a
//! portable install, else `%APPDATA%\shadPS4` / `$XDG_DATA_HOME/shadPS4`)
//! and every user's saves in its home folder (`config.json`'s
//! `General.home_dir`, relative to the launcher's folder as shadPS4 reads
//! it, else `<data>/home`): `<home>/<user>/savedata/<save title id>/<save>`.
//! The rules that don't need the configuration are `hydra_cloud_save::shadps4`.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use hydra_cloud_save::emulator::{
    self, CloudSaveRule, DiscoveredFile, Discovery, Provider, is_safe_restore_target,
    parse_shadps4_save_raw_path, safe_relative_segments,
};
use hydra_cloud_save::emulator_disc_identity::{
    DiscIdentityStatus, SaveIdentity, SaveLocationStatus,
};
use hydra_cloud_save::error::{Error, Result};
use hydra_cloud_save::model::{Coverage, SnapshotFile};
use hydra_cloud_save::shadps4::{self as policy, DiscIds};
use hydra_cloud_save::util::sha256_hex;
use hydra_core::api::HydraApi;
use hydra_db::Db;
use serde_json::{Value, json};

use crate::save_scan_fs::{list_safe_files, read_dir_typed};
use crate::{cloud_save_catalogue, config, param_sfo, shadps4};

const REVISION: &str = "shadps4-v1";
/// A game the catalogue answered with no title ids is not asked again for
/// a while.
const EMPTY_ANSWER_RETRY: Duration = Duration::from_secs(10 * 60);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveLocation {
    pub data_dir: PathBuf,
    pub home_root: PathBuf,
}

fn lossy(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn is_directory(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|m| m.is_dir())
}

/// `General.home_dir` (`Ok(None)`: the default `<data>/home`); `Err` for a
/// config that isn't an object, or a `General` or `home_dir` of the wrong
/// type.
fn read_home_dir(content: &str) -> std::result::Result<Option<String>, ()> {
    let Ok(Value::Object(config)) = serde_json::from_str::<Value>(content) else {
        return Err(());
    };
    match config.get("General") {
        None => Ok(None),
        Some(Value::Object(general)) => match general.get("home_dir") {
            None => Ok(None),
            Some(Value::String(dir)) if dir.is_empty() => Ok(None),
            Some(Value::String(dir)) => Ok(Some(dir.clone())),
            Some(_) => Err(()),
        },
        Some(_) => Err(()),
    }
}

/// An absolute folder with shadPS4's `config.json` whose home folder exists
/// (a relative `home_dir` is resolved against the launcher's folder,
/// `working_dir`, as shadPS4 does; without one it isn't valid). Both are
/// returned with links resolved.
pub fn validate_data_dir(dir: &Path, working_dir: Option<&Path>) -> Option<SaveLocation> {
    if !dir.is_absolute() {
        return None;
    }
    let data_dir = emulator::real_path(dir)?;
    if !is_directory(&data_dir) {
        return None;
    }
    let content = fs::read(data_dir.join("config.json")).ok()?;
    let home_dir = read_home_dir(&String::from_utf8_lossy(&content)).ok()?;
    if home_dir
        .as_deref()
        .is_some_and(|h| !Path::new(h).is_absolute())
        && working_dir.is_none()
    {
        return None;
    }
    let target = match home_dir {
        None => data_dir.join("home"),
        Some(home) => shadps4::resolve_against(working_dir.unwrap_or(&data_dir), &home),
    };
    let home_root = emulator::real_path(&target)?;
    if !is_directory(&home_root) {
        return None;
    }
    Some(SaveLocation {
        data_dir,
        home_root,
    })
}

/// The portable folder of the install, then the default one.
pub fn data_dir_candidates(executable: Option<&str>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = executable
        .filter(|e| !e.is_empty())
        .map(shadps4::portable_user_dir)
        .into_iter()
        .collect();
    out.push(shadps4::default_user_dir());
    out
}

fn path_key(path: &Path) -> String {
    if cfg!(windows) {
        lossy(path).to_lowercase()
    } else {
        lossy(path)
    }
}

/// The valid candidates (once each); a selected folder is ready when valid
/// (else `invalid-selection`), and with none the folder shadPS4 itself uses
/// (the portable one when it exists, else the default) is ready or
/// `missing`.
pub fn data_dir_status(
    executable: Option<&str>,
    selected: Option<&str>,
    candidates: &[PathBuf],
) -> (SaveLocationStatus, Option<SaveLocation>) {
    let mut status = SaveLocationStatus {
        status: "not-configured",
        selected_root: selected.map(str::to_string),
        resolved_root: None,
        candidates: Vec::new(),
    };
    let Some(executable) = executable.filter(|e| !e.is_empty() && Path::new(e).exists()) else {
        return (status, None);
    };
    let working_dir = Path::new(executable)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    let mut seen = HashSet::new();
    for dir in candidates {
        if let Some(location) = validate_data_dir(&emulator::resolve(dir), Some(&working_dir))
            && seen.insert(path_key(&location.data_dir))
        {
            status.candidates.push(lossy(&location.data_dir));
        }
    }
    if let Some(selected) = selected.filter(|s| !s.is_empty()) {
        return match validate_data_dir(Path::new(selected), Some(&working_dir)) {
            Some(location) => {
                status.status = "ready";
                status.resolved_root = Some(lossy(&location.data_dir));
                (status, Some(location))
            }
            None => {
                status.status = "invalid-selection";
                (status, None)
            }
        };
    }
    let portable = shadps4::portable_user_dir(executable);
    let automatic = if is_directory(&portable) {
        portable
    } else {
        shadps4::default_user_dir()
    };
    let location = validate_data_dir(&automatic, Some(&working_dir));
    status.status = if location.is_some() {
        "ready"
    } else {
        "missing"
    };
    status.resolved_root = location.as_ref().map(|l| lossy(&l.data_dir));
    (status, location)
}

fn ps4_config(db: &Db) -> config::EmulatorConfig {
    config::get_emulator_config(db, "ps4")
}

fn selected_dir(config: &config::EmulatorConfig) -> Option<String> {
    config.shadps4_data_dir.clone().flatten()
}

pub fn get_data_dir_status(db: &Db) -> SaveLocationStatus {
    let config = ps4_config(db);
    let executable = config.executable();
    data_dir_status(
        executable,
        selected_dir(&config).as_deref(),
        &data_dir_candidates(executable),
    )
    .0
}

/// A valid data folder becomes the PS4 emulator's (`None` goes back to the
/// folder shadPS4 uses); refused without an executable, or when the
/// executable changed meanwhile.
pub fn set_data_dir(db: &Db, dir: Option<&str>) -> Result<config::EmulatorConfig> {
    let current = ps4_config(db);
    let Some(executable) = current.executable().map(str::to_string) else {
        return Err(Error::new("cloud_save_shadps4_not_configured"));
    };
    let working_dir = Path::new(&executable).parent().map(Path::to_path_buf);
    let location = match dir.filter(|d| !d.is_empty()) {
        Some(dir) => Some(
            validate_data_dir(Path::new(dir), working_dir.as_deref())
                .ok_or_else(|| Error::new("cloud_save_shadps4_config_invalid_selection"))?,
        ),
        None => None,
    };
    let mut next = ps4_config(db);
    if next.executable_path != current.executable_path {
        return Err(Error::new("cloud_save_shadps4_not_configured"));
    }
    next.shadps4_data_dir = Some(location.map(|l| lossy(&l.data_dir)));
    Ok(config::set_emulator_config(db, next))
}

pub fn resolve_save_location(db: &Db) -> Result<SaveLocation> {
    let config = ps4_config(db);
    let executable = config.executable();
    let candidates = data_dir_candidates(executable);
    let (status, location) =
        data_dir_status(executable, selected_dir(&config).as_deref(), &candidates);
    if let Some(location) = location {
        return Ok(location);
    }
    log::warn!(
        "[Cloud Save] shadPS4 data folder unavailable ({}, selected {:?}, checked {:?})",
        status.status,
        status.selected_root,
        candidates
    );
    Err(Error::new(match status.status {
        "not-configured" => "cloud_save_shadps4_not_configured",
        "ambiguous" => "cloud_save_shadps4_config_ambiguous",
        "invalid-selection" => "cloud_save_shadps4_config_invalid_selection",
        _ => "cloud_save_shadps4_config_missing",
    }))
}

/// A game folder's ids from its `sce_sys/param.sfo`.
pub fn read_disc_ids(disc_path: &str) -> Option<DiscIds> {
    let data = fs::read(Path::new(disc_path).join("sce_sys").join("param.sfo")).ok()?;
    policy::disc_ids(
        param_sfo::raw_value(&data, "TITLE_ID").as_deref(),
        param_sfo::raw_value(&data, "INSTALL_DIR_SAVEDATA").as_deref(),
        param_sfo::raw_value(&data, "CONTENT_ID").as_deref(),
    )
}

// ---- the scanner

fn coverage(raw_path: &str, variant_id: &str, complete: bool) -> Coverage {
    emulator::root_coverage(raw_path, variant_id, complete, "emulator-location-partial")
}

fn missing_coverage(raw_path: &str, variant_id: &str) -> Coverage {
    Coverage {
        selected_root: false,
        outcome: "confirmed-missing".into(),
        ..coverage(raw_path, variant_id, true)
    }
}

fn unresolved_coverage(reason: &str) -> Coverage {
    Coverage {
        candidate_id: sha256_hex(reason),
        rule_id: sha256_hex("emulator:shadps4"),
        variant_id: None,
        raw_path: Some("<emulator>/shadps4/unresolved".into()),
        relative_path: None,
        selected_root: false,
        authority: "inferred".into(),
        outcome: "unresolved".into(),
        enumerated_completely: false,
        warning_codes: vec![reason.into()],
    }
}

/// A link's own metadata: a missing file is `Ok(None)`, other errors `Err`.
fn lstat(path: &Path) -> std::result::Result<Option<fs::Metadata>, ()> {
    match fs::symlink_metadata(path) {
        Ok(meta) => Ok(Some(meta)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(()),
    }
}

fn plain_dir(meta: &fs::Metadata) -> bool {
    meta.is_dir() && !meta.file_type().is_symlink()
}

/// `file` relative to `root`, with `/` separators.
fn relative_slash(root: &Path, file: &Path) -> String {
    file.strip_prefix(root)
        .map(|r| {
            r.components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/")
        })
        .unwrap_or_default()
}

struct Scan<'a> {
    environment_id: &'a str,
    variant_id: &'a str,
}

impl Scan<'_> {
    /// Each user's `savedata/<save title id>` of the game's save title ids.
    fn save_root(&self, save_title_ids: &[String], home_root: &Path, out: &mut Discovery) {
        if save_title_ids.is_empty() {
            out.coverage
                .push(unresolved_coverage("shadps4-title-id-unresolved"));
            return;
        }
        let Some(users) = read_dir_typed(home_root) else {
            out.coverage
                .push(unresolved_coverage("shadps4-users-unresolved"));
            return;
        };
        for (user, kind) in users.iter().filter(|(name, _)| policy::is_user_id(name)) {
            self.user(home_root, user, *kind, save_title_ids, out);
        }
    }

    /// A user folder that is a link, or a `savedata` that is a link, isn't a
    /// folder or can't be read, is partial (never followed).
    fn user(
        &self,
        home_root: &Path,
        user: &str,
        kind: fs::FileType,
        save_title_ids: &[String],
        out: &mut Discovery,
    ) {
        let partial = |out: &mut Discovery| {
            for id in save_title_ids {
                out.coverage.push(coverage(
                    &emulator::shadps4_save_raw_path(id, user),
                    self.variant_id,
                    false,
                ));
            }
        };
        if !kind.is_dir() || kind.is_symlink() {
            partial(out);
            return;
        }
        let savedata_root = home_root.join(user).join("savedata");
        match lstat(&savedata_root) {
            Err(()) => return partial(out),
            Ok(Some(meta)) if !plain_dir(&meta) => return partial(out),
            _ => {}
        }
        for id in save_title_ids {
            self.save_title(
                &savedata_root.join(id),
                &emulator::shadps4_save_raw_path(id, user),
                user,
                out,
            );
        }
    }

    /// The files of each save folder of a save title id (backups and the mount
    /// marker left out).
    fn save_title(&self, title_root: &Path, raw_path: &str, user: &str, out: &mut Discovery) {
        match lstat(title_root) {
            Ok(None) => {
                out.coverage
                    .push(missing_coverage(raw_path, self.variant_id));
                return;
            }
            Ok(Some(meta)) if plain_dir(&meta) => {}
            _ => {
                out.coverage
                    .push(coverage(raw_path, self.variant_id, false));
                return;
            }
        }
        let Some(saves) = read_dir_typed(title_root) else {
            out.coverage
                .push(coverage(raw_path, self.variant_id, false));
            return;
        };
        let root_text = lossy(title_root);
        let root_id = sha256_hex(
            &serde_json::to_string(&[self.environment_id, root_text.as_str()]).unwrap_or_default(),
        );
        let mut complete = true;
        for (save, kind) in saves {
            if policy::is_backup_dir(&save) {
                continue;
            }
            if kind.is_symlink() {
                complete = false;
                continue;
            }
            if !kind.is_dir() {
                continue;
            }
            let (files, scanned_complete) = list_safe_files(&title_root.join(&save));
            complete &= scanned_complete;
            for absolute in files {
                let relative_path = relative_slash(title_root, &absolute);
                let Some(segments) = safe_relative_segments(&relative_path) else {
                    complete = false;
                    continue;
                };
                if policy::is_mount_marker(&segments) {
                    continue;
                }
                out.files.push(DiscoveredFile {
                    variant_id: self.variant_id.into(),
                    rule_id: emulator::rule_id(raw_path),
                    raw_path: raw_path.into(),
                    absolute_path: lossy(&absolute),
                    relative_path,
                    environment_id: self.environment_id.into(),
                    root_id: root_id.clone(),
                    concrete_path: root_text.clone(),
                    provenance: vec!["emulator:shadps4".into()],
                    state_metadata: None,
                    concrete_user_segment: Some(user.to_string()),
                });
            }
        }
        out.coverage
            .push(coverage(raw_path, self.variant_id, complete));
    }
}

// ---- the restore rule

/// A synced file of an allowed save title id goes back to
/// `<home>/<user>/savedata/<save title id>`, when nothing on the way is a
/// link.
fn savedata_rule(
    file: &SnapshotFile,
    allowed: &HashSet<String>,
    home_root: &Path,
) -> Option<CloudSaveRule> {
    let (save_title_id, user) = parse_shadps4_save_raw_path(&file.raw_path)?;
    let segments = safe_relative_segments(&file.relative_path)?;
    if !allowed.contains(save_title_id) || !policy::is_synced_save_file(&segments) {
        return None;
    }
    let home = fs::symlink_metadata(home_root).ok()?;
    if !plain_dir(&home) {
        return None;
    }
    let title_root = home_root.join(user).join("savedata").join(save_title_id);
    if !is_safe_restore_target(home_root, &[user, "savedata", save_title_id])
        || !is_safe_restore_target(&title_root, &segments)
    {
        return None;
    }
    Some(emulator::restore_rule(
        &file.raw_path,
        &lossy(&title_root),
        "dir",
    ))
}

// ---- the catalogue's other versions

type Pending = Arc<(Mutex<Option<Vec<String>>>, Condvar)>;

#[derive(Default)]
struct Lookups {
    /// When the catalogue answered a game with no title ids.
    empty_answers: HashMap<String, Instant>,
    /// The request running for a game.
    running: HashMap<String, Pending>,
}

fn lookups() -> &'static Mutex<Lookups> {
    static LOOKUPS: OnceLock<Mutex<Lookups>> = OnceLock::new();
    LOOKUPS.get_or_init(Default::default)
}

/// The caller running a shared catalogue request. Dropped (when it
/// returns, or unwinds), the request leaves `running` and the callers
/// waiting on it are handed its title ids (none unless it answered).
struct Leader {
    key: String,
    pending: Pending,
    ids: Vec<String>,
}

impl Drop for Leader {
    fn drop(&mut self) {
        lookups()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .running
            .remove(&self.key);
        let (slot, ready) = &*self.pending;
        *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(std::mem::take(&mut self.ids));
        ready.notify_all();
    }
}

fn game_str<'a>(game: &'a Value, key: &str) -> &'a str {
    game.get(key).and_then(Value::as_str).unwrap_or_default()
}

// ---- the provider

pub struct Shadps4Saves {
    db: Arc<Db>,
    api: Arc<HydraApi>,
}

impl Shadps4Saves {
    pub fn new(db: Arc<Db>, api: Arc<HydraApi>) -> Self {
        Self { db, api }
    }

    /// The title ids of every version of the game the catalogue lists, from
    /// the shop details already known (this run's, else the cache), else
    /// asked of the API; empty when neither has them. A game answered with
    /// none isn't asked again for 10 minutes; after a failed request the
    /// next call asks again; two callers at once share one request.
    pub fn catalogue_title_ids(&self, game: &Value) -> Vec<String> {
        use hydra_cloud_save::catalogue_title_ids::normalize_catalogue_title_ids;
        let cached = cloud_save_catalogue::read_cached_title_ids(&self.db, game);
        let cached = normalize_catalogue_title_ids(cached.iter().map(String::as_str));
        if !cached.is_empty() {
            return cached;
        }
        let key = format!("{}:{}", game_str(game, "shop"), game_str(game, "objectId"));
        let (pending, leader) = {
            let mut state = lookups().lock().unwrap_or_else(|e| e.into_inner());
            if state
                .empty_answers
                .get(&key)
                .is_some_and(|at| at.elapsed() < EMPTY_ANSWER_RETRY)
            {
                return Vec::new();
            }
            match state.running.get(&key) {
                Some(pending) => (pending.clone(), false),
                None => {
                    let pending: Pending = Default::default();
                    state.running.insert(key.clone(), pending.clone());
                    (pending, true)
                }
            }
        };
        let (slot, ready) = &*pending;
        if !leader {
            let mut answer = slot.lock().unwrap_or_else(|e| e.into_inner());
            while answer.is_none() {
                answer = ready.wait(answer).unwrap_or_else(|e| e.into_inner());
            }
            return answer.clone().unwrap_or_default();
        }
        // however the leader leaves (a panic too), the request is forgotten
        // and the callers sharing it get an answer
        let mut leader = Leader {
            key: key.clone(),
            pending: pending.clone(),
            ids: Vec::new(),
        };
        // a request that fails (or panics) is []
        let fetched = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            cloud_save_catalogue::fetch_title_ids(&self.api, &self.db, game)
                .map(|ids| normalize_catalogue_title_ids(ids.iter().map(String::as_str)))
        }))
        .unwrap_or_else(|_| {
            log::error!("[CloudSave] shadPS4 catalogue title ids request panicked {key}");
            None
        });
        // a failed request isn't remembered: the next sync asks again
        if let Some(ids) = fetched {
            let mut state = lookups().lock().unwrap_or_else(|e| e.into_inner());
            if ids.is_empty() {
                state.empty_answers.insert(key, Instant::now());
            } else {
                state.empty_answers.remove(&key);
            }
            leader.ids = ids;
        }
        leader.ids.clone()
    }

    /// The ids plus the other versions' ids; the catalogue is only read for
    /// a game with a readable folder.
    fn with_other_version_ids(&self, game: &Value, disc_ids: &[String]) -> Vec<String> {
        if disc_ids.is_empty() {
            return Vec::new();
        }
        policy::with_other_version_ids(disc_ids, &self.catalogue_title_ids(game))
    }

    /// The save title ids of the game's readable folders and of its other
    /// versions.
    pub fn shadps4_savedata_title_ids(&self, game: &Value) -> Vec<String> {
        let disc_ids: Vec<String> = policy::game_folders(game)
            .iter()
            .filter_map(|(path, _)| read_disc_ids(path))
            .map(|ids| ids.save_title_id)
            .collect();
        self.with_other_version_ids(game, &disc_ids)
    }

    pub fn shadps4_disc_identity_status(&self, game: &Value) -> DiscIdentityStatus {
        policy::inspect_disc_identity(game, || self.catalogue_title_ids(game), read_disc_ids).0
    }

    fn save_environment_key(&self) -> String {
        match resolve_save_location(&self.db) {
            Ok(location) => {
                serde_json::to_string(&json!(["shadps4-all-users-v1", lossy(&location.home_root)]))
                    .unwrap_or_default()
            }
            Err(_) => "shadps4-save-root-unresolved".into(),
        }
    }
}

impl Provider for Shadps4Saves {
    fn kind(&self) -> &'static str {
        "shadps4"
    }

    fn executable_path(&self) -> Option<String> {
        ps4_config(&self.db).executable().map(str::to_string)
    }

    fn environment_key(&self, _game: &Value) -> String {
        self.save_environment_key()
    }

    fn discover(
        &self,
        game: &Value,
        environment_id: &str,
        variant_id: &str,
        _remote_files: &[SnapshotFile],
        savedata_title_ids: Option<&[String]>,
    ) -> Discovery {
        let mut out = Discovery {
            revision: REVISION.into(),
            ..Default::default()
        };
        let Ok(location) = resolve_save_location(&self.db) else {
            out.coverage
                .push(unresolved_coverage("shadps4-data-dir-unresolved"));
            return out;
        };
        // the ids the caller passed, else the game's
        let ids = savedata_title_ids
            .map(<[String]>::to_vec)
            .unwrap_or_else(|| self.shadps4_savedata_title_ids(game));
        Scan {
            environment_id,
            variant_id,
        }
        .save_root(&ids, &location.home_root, &mut out);
        out
    }

    fn restore_rules(
        &self,
        game: &Value,
        files: &[SnapshotFile],
        savedata_title_ids: Option<&[String]>,
    ) -> HashMap<String, CloudSaveRule> {
        let mut rules = HashMap::new();
        let allowed: HashSet<String> = match savedata_title_ids {
            Some(ids) => ids.iter().cloned().collect(),
            None => self.shadps4_savedata_title_ids(game).into_iter().collect(),
        };
        if allowed.is_empty() {
            return rules;
        }
        let Ok(location) = resolve_save_location(&self.db) else {
            return rules;
        };
        for file in files {
            if let Some(rule) = savedata_rule(file, &allowed, &location.home_root) {
                rules.insert(emulator::save_file_key(file), rule);
            }
        }
        rules
    }

    fn is_game_save_file(
        &self,
        game: &Value,
        savedata_title_ids: Option<&[String]>,
    ) -> Box<dyn Fn(&Path) -> bool + Send + Sync> {
        let ids = savedata_title_ids
            .map(<[String]>::to_vec)
            .unwrap_or_else(|| self.shadps4_savedata_title_ids(game));
        Box::new(move |path| policy::is_game_save_file(path, &ids))
    }

    /// The game folder itself is the generic path's check.
    fn assert_runtime_available(&self, _game: &Value) -> Result<()> {
        Ok(())
    }

    /// The game identity: every game folder reads and boots as its stored
    /// SKU (else `cloud_save_shadps4_disc_*`), the save title ids of the
    /// folders and of the game's other versions, and the snapshot identity
    /// check.
    fn assert_disc_identity(&self, game: &Value) -> Result<Option<SaveIdentity>> {
        let (status, disc_ids) =
            policy::inspect_disc_identity(game, || self.catalogue_title_ids(game), read_disc_ids);
        if status.status != "ready" {
            return Err(Error::new(policy::disc_error_code(status.status)));
        }
        // a save from another version of the game goes to its own folder
        let savedata_title_ids = self.with_other_version_ids(game, &disc_ids);
        let allowed: HashSet<String> = savedata_title_ids.iter().cloned().collect();
        Ok(Some(SaveIdentity::new(
            savedata_title_ids,
            move |files, custom_paths| {
                policy::assert_snapshot_identity(files, &allowed, custom_paths)
            },
        )))
    }

    fn disc_identity_status(&self, game: &Value) -> Option<DiscIdentityStatus> {
        Some(self.shadps4_disc_identity_status(game))
    }

    fn savedata_title_ids(&self, game: &Value) -> Option<Vec<String>> {
        Some(self.shadps4_savedata_title_ids(game))
    }

    /// The cloud save panel's config check.
    fn save_location_status(&self) -> Option<SaveLocationStatus> {
        Some(get_data_dir_status(&self.db))
    }

    /// The folder a save's restore rule points at.
    fn expected_destination(
        &self,
        game: &Value,
        raw_path: &str,
        kind: &str,
        relative_path: Option<&str>,
    ) -> Option<PathBuf> {
        let relative_path = relative_path.filter(|r| !r.is_empty())?;
        if kind != "save" || parse_shadps4_save_raw_path(raw_path).is_none() {
            return None;
        }
        let file = SnapshotFile {
            variant_id: "emulator-destination".into(),
            raw_path: raw_path.into(),
            relative_path: relative_path.into(),
            hash: String::new(),
            size_bytes: 0,
            last_modified_at: String::new(),
            state_metadata: None,
        };
        let rule = self
            .restore_rules(game, std::slice::from_ref(&file), None)
            .remove(&emulator::save_file_key(&file))?;
        let preferred = PathBuf::from(rule.preferred_path?);
        Some(if rule.kind == "dir" {
            preferred
        } else {
            preferred.parent()?.to_path_buf()
        })
    }
}

static PROVIDER: OnceLock<Arc<Shadps4Saves>> = OnceLock::new();

/// Registers the shadPS4 provider with cloud saves v2.
pub fn register(db: Arc<Db>, api: Arc<HydraApi>) -> Arc<Shadps4Saves> {
    let provider = PROVIDER
        .get_or_init(|| Arc::new(Shadps4Saves::new(db, api)))
        .clone();
    emulator::register(provider.clone());
    provider
}

/// The registered provider.
pub fn provider() -> Option<Arc<Shadps4Saves>> {
    PROVIDER.get().cloned()
}
