//! RPCS3's cloud saves v2 provider: the config root (its status and its
//! picker), the save scanner, the three restore rules (savedata,
//! savestates, gamedata), the game identity and the savedata title ids
//! (the catalogue's ids through `cloud_save_catalogue`, shared with
//! shadPS4). The disc identity, the savedata title ids and the config
//! folder status reach the generic disc path through the provider.
//!
//! RPCS3 keeps savedata per PS3 user (`dev_hdd0/home/<8 digits>/savedata/
//! <slot>`), savestates per title in its config folder and the
//! `<TITLE>_USER<n>` gamedata folders under `dev_hdd0/game`. The rules that
//! don't need the configuration are `hydra_cloud_save::rpcs3`.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hydra_cloud_save::emulator::{
    self, CloudSaveRule, DiscoveredFile, Discovery, Provider, is_safe_restore_target,
    parse_rpcs3_gamedata_raw_path, parse_rpcs3_save_raw_path, parse_rpcs3_savestate_raw_path,
    safe_relative_segments,
};
use hydra_cloud_save::emulator_disc_identity::{SaveIdentity, SaveLocationStatus};
use hydra_cloud_save::error::{Error, Result};
use hydra_cloud_save::model::{Coverage, FileIdentity, SnapshotFile};
use hydra_cloud_save::restore_plan::PlanAction;
use hydra_cloud_save::rpcs3::{self as policy, DiscIdentityStatus};
use hydra_cloud_save::util::sha256_hex;
use hydra_core::api::HydraApi;
use hydra_db::Db;
use serde_json::{Value, json};

use crate::save_scan_fs::{list_safe_files, read_dir_typed};
use crate::{cloud_save_catalogue, config, paths, sku};

const REVISION: &str = "rpcs3-v4";
/// Smaller savestate files are half-written.
const SAVESTATE_MIN_BYTES: u64 = 1024;
const USERNAME_FILE: &str = "localusername";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveLocation {
    pub config_root: PathBuf,
    /// `<dev_hdd0>/home`
    pub home_root: PathBuf,
}

impl SaveLocation {
    pub fn hdd0_root(&self) -> PathBuf {
        self.home_root
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default()
    }
}

fn lossy(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn read_optional(path: &Path) -> std::result::Result<Option<String>, ()> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(()),
    }
}

/// An RPCS3 config folder (config.yml, the GUI settings or vfs.yml) whose
/// `/dev_hdd0/` mount exists.
pub fn validate_config_root(root: &Path) -> Option<SaveLocation> {
    if !root.is_absolute() {
        return None;
    }
    let config_root = emulator::real_path(root)?;
    if !config_root.is_dir() {
        return None;
    }
    let config = read_optional(&config_root.join("config.yml")).ok()?;
    let settings = read_optional(
        &config_root
            .join("GuiConfigs")
            .join("persistent_settings.dat"),
    )
    .ok()?;
    let vfs = read_optional(&config_root.join("vfs.yml")).ok()?;
    if config.is_none() && settings.is_none() && vfs.is_none() {
        return None;
    }
    if let Some(config) = &config {
        // the config must parse as YAML
        serde_yaml_ng::from_str::<serde_yaml_ng::Value>(config).ok()?;
    }
    let hdd0 = policy::resolve_vfs_hdd0(&config_root, vfs.as_deref()).ok()?;
    let real_hdd0 = emulator::real_path(&hdd0)?;
    if !real_hdd0.is_dir() {
        return None;
    }
    Some(SaveLocation {
        config_root,
        home_root: real_hdd0.join("home"),
    })
}

pub type ConfigRootStatus = SaveLocationStatus;

pub fn config_root_status(
    executable: Option<&str>,
    selected: Option<&str>,
    roots: &[PathBuf],
) -> (ConfigRootStatus, Option<SaveLocation>) {
    let mut status = ConfigRootStatus {
        status: "not-configured",
        selected_root: selected.map(str::to_string),
        resolved_root: None,
        candidates: Vec::new(),
    };
    if !executable.is_some_and(|e| !e.is_empty() && Path::new(e).exists()) {
        return (status, None);
    }
    let mut seen = HashSet::new();
    let mut locations: Vec<SaveLocation> = Vec::new();
    let mut seen_roots = HashSet::new();
    for root in roots {
        let root = emulator::resolve(root);
        if !seen_roots.insert(root.clone()) {
            continue;
        }
        let Some(location) = validate_config_root(&root) else {
            continue;
        };
        let key = if cfg!(windows) {
            lossy(&location.config_root).to_lowercase()
        } else {
            lossy(&location.config_root)
        };
        if seen.insert(key) {
            locations.push(location);
        }
    }
    status.candidates = locations.iter().map(|l| lossy(&l.config_root)).collect();
    if let Some(selected) = selected.filter(|s| !s.is_empty()) {
        return match validate_config_root(Path::new(selected)) {
            None => {
                status.status = "invalid-selection";
                (status, None)
            }
            Some(location) => {
                status.status = "ready";
                status.resolved_root = Some(lossy(&location.config_root));
                (status, Some(location))
            }
        };
    }
    if locations.len() == 1 {
        let location = locations.remove(0);
        status.status = "ready";
        status.resolved_root = Some(lossy(&location.config_root));
        return (status, Some(location));
    }
    status.status = if locations.is_empty() {
        "missing"
    } else {
        "ambiguous"
    };
    (status, None)
}

fn ps3_config(db: &Db) -> config::EmulatorConfig {
    config::get_emulator_config(db, "ps3")
}

pub fn get_config_root_status(db: &Db) -> ConfigRootStatus {
    let config = ps3_config(db);
    let selected = config.rpcs3_config_root.clone().flatten();
    config_root_status(
        config.executable(),
        selected.as_deref(),
        &paths::rpcs3_config_roots(config.executable()),
    )
    .0
}

/// A valid config folder becomes the PS3 emulator's (`None` goes back to
/// detection).
pub fn set_config_root(db: &Db, root: Option<&str>) -> Result<ConfigRootStatus> {
    let mut current = ps3_config(db);
    if current.executable().is_none() {
        return Err(Error::new("cloud_save_rpcs3_not_configured"));
    }
    let next_root = match root {
        Some(root) => {
            let location = validate_config_root(Path::new(root))
                .ok_or_else(|| Error::new("cloud_save_rpcs3_config_invalid_selection"))?;
            Some(lossy(&location.config_root))
        }
        None => None,
    };
    current.rpcs3_config_root = Some(next_root);
    config::set_emulator_config(db, current);
    Ok(get_config_root_status(db))
}

pub fn resolve_save_location(db: &Db) -> Result<SaveLocation> {
    let config = ps3_config(db);
    let selected = config.rpcs3_config_root.clone().flatten();
    let roots = paths::rpcs3_config_roots(config.executable());
    let (status, location) = config_root_status(config.executable(), selected.as_deref(), &roots);
    if let Some(location) = location {
        return Ok(location);
    }
    log::warn!(
        "[Cloud Save] RPCS3 config root unavailable ({}, selected {:?}, checked {:?})",
        status.status,
        status.selected_root,
        roots
    );
    Err(Error::new(match status.status {
        "not-configured" => "cloud_save_rpcs3_not_configured",
        "ambiguous" => "cloud_save_rpcs3_config_ambiguous",
        "invalid-selection" => "cloud_save_rpcs3_config_invalid_selection",
        _ => "cloud_save_rpcs3_config_missing",
    }))
}

// ---- the scanner

fn is_profile_id(name: &str) -> bool {
    name.len() == 8 && name.bytes().all(|b| b.is_ascii_digit())
}

fn plain_dir(meta: &fs::Metadata) -> bool {
    meta.is_dir() && !meta.file_type().is_symlink()
}

/// A link's own metadata: a missing file is `Ok(None)`, other errors `Err`.
fn lstat(path: &Path) -> std::result::Result<Option<fs::Metadata>, ()> {
    match fs::symlink_metadata(path) {
        Ok(meta) => Ok(Some(meta)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(()),
    }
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
        rule_id: sha256_hex("emulator:rpcs3"),
        variant_id: None,
        raw_path: Some("<emulator>/rpcs3/unresolved".into()),
        relative_path: None,
        selected_root: false,
        authority: "inferred".into(),
        outcome: "unresolved".into(),
        enumerated_completely: false,
        warning_codes: vec![reason.into()],
    }
}

struct Scan<'a> {
    environment_id: &'a str,
    variant_id: &'a str,
}

impl Scan<'_> {
    fn file(
        &self,
        raw_path: &str,
        root: &Path,
        absolute: &Path,
        relative_path: String,
        user_segment: Option<&str>,
    ) -> DiscoveredFile {
        let root_text = lossy(root);
        DiscoveredFile {
            variant_id: self.variant_id.into(),
            rule_id: emulator::rule_id(raw_path),
            raw_path: raw_path.into(),
            absolute_path: lossy(absolute),
            relative_path,
            environment_id: self.environment_id.into(),
            root_id: sha256_hex(
                &serde_json::to_string(&[self.environment_id, root_text.as_str()])
                    .unwrap_or_default(),
            ),
            concrete_path: root_text,
            provenance: vec!["emulator:rpcs3".into()],
            state_metadata: None,
            concrete_user_segment: user_segment.map(str::to_string),
        }
    }

    /// `home/<profile>/savedata/<slot>` of each title.
    fn savedata(&self, title_ids: &[String], home_root: &Path, out: &mut Discovery) {
        if title_ids.is_empty() {
            out.coverage
                .push(unresolved_coverage("rpcs3-title-id-unresolved"));
            return;
        }
        let Some(entries) = read_dir_typed(home_root) else {
            out.coverage
                .push(unresolved_coverage("rpcs3-profiles-unresolved"));
            return;
        };
        let profiles: Vec<(String, fs::FileType)> = entries
            .into_iter()
            .filter(|(name, _)| is_profile_id(name))
            .collect();
        if profiles.is_empty() {
            out.coverage
                .push(unresolved_coverage("rpcs3-profiles-missing"));
            return;
        }
        for (profile, kind) in profiles {
            let partial = |out: &mut Discovery| {
                for title in title_ids {
                    out.coverage.push(coverage(
                        &emulator::rpcs3_save_raw_path(title, &profile),
                        self.variant_id,
                        false,
                    ));
                }
            };
            if !kind.is_dir() || kind.is_symlink() {
                partial(out);
                continue;
            }
            let save_root = home_root.join(&profile).join("savedata");
            let Some(slots) = read_dir_typed(&save_root) else {
                partial(out);
                continue;
            };
            for title in title_ids {
                let raw_path = emulator::rpcs3_save_raw_path(title, &profile);
                let mut complete = true;
                for (slot, kind) in &slots {
                    if !policy::slot_belongs_to_title(slot, title) {
                        continue;
                    }
                    if !kind.is_dir() || kind.is_symlink() {
                        complete = false;
                        continue;
                    }
                    let slot_root = save_root.join(slot);
                    let sfo = fs::read(slot_root.join("PARAM.SFO")).ok();
                    let directory = sfo
                        .as_deref()
                        .and_then(|d| sku::param_sfo_value(d, "SAVEDATA_DIRECTORY"));
                    if sfo.is_some() && directory.is_none() {
                        complete = false;
                        continue;
                    }
                    let squash = |v: &str| {
                        v.chars()
                            .filter(char::is_ascii_alphanumeric)
                            .collect::<String>()
                            .to_ascii_uppercase()
                    };
                    if directory
                        .as_deref()
                        .is_some_and(|d| squash(d) != squash(slot))
                    {
                        complete = false;
                        continue;
                    }
                    let (files, scanned_complete) = list_safe_files(&slot_root);
                    complete &= scanned_complete;
                    for absolute in files {
                        let relative = relative_slash(&save_root, &absolute);
                        if safe_relative_segments(&relative).is_none() {
                            complete = false;
                            continue;
                        }
                        out.files.push(self.file(
                            &raw_path,
                            &save_root,
                            &absolute,
                            relative,
                            Some(&profile),
                        ));
                    }
                }
                out.coverage
                    .push(coverage(&raw_path, self.variant_id, complete));
            }
        }
    }

    /// `<config>/savestates/<TITLE>/<TITLE>_…SAVESTAT` (shared by every PS3
    /// user).
    fn savestates(&self, title_ids: &[String], config_root: &Path, out: &mut Discovery) {
        if title_ids.is_empty() {
            out.coverage
                .push(unresolved_coverage("rpcs3-title-id-unresolved"));
            return;
        }
        let states_root = config_root.join("savestates");
        let root_stat = lstat(&states_root);
        for title in title_ids {
            let raw_path = emulator::rpcs3_savestate_raw_path(title);
            match &root_stat {
                Ok(None) => {
                    out.coverage
                        .push(missing_coverage(&raw_path, self.variant_id));
                    continue;
                }
                Ok(Some(meta)) if plain_dir(meta) => {}
                _ => {
                    out.coverage
                        .push(coverage(&raw_path, self.variant_id, false));
                    continue;
                }
            }
            let title_root = states_root.join(title);
            match lstat(&title_root) {
                Ok(None) => {
                    out.coverage
                        .push(missing_coverage(&raw_path, self.variant_id));
                    continue;
                }
                Ok(Some(meta)) if plain_dir(&meta) => {}
                _ => {
                    out.coverage
                        .push(coverage(&raw_path, self.variant_id, false));
                    continue;
                }
            }
            let Some(entries) = read_dir_typed(&title_root) else {
                out.coverage
                    .push(coverage(&raw_path, self.variant_id, false));
                continue;
            };
            let names = entries.into_iter().map(|(name, _)| name);
            let mut complete = true;
            for name in names {
                if !name.starts_with(&format!("{title}_")) {
                    continue;
                }
                if !policy::has_savestate_suffix(&name)
                    || !policy::savestate_file_belongs_to_title(&name, title)
                {
                    complete = false;
                    continue;
                }
                let absolute = title_root.join(&name);
                let plain = fs::symlink_metadata(&absolute).ok().filter(|m| {
                    m.is_file() && !m.file_type().is_symlink() && m.len() > SAVESTATE_MIN_BYTES
                });
                if plain.is_none() {
                    complete = false;
                    continue;
                }
                out.files
                    .push(self.file(&raw_path, &title_root, &absolute, name, None));
            }
            out.coverage
                .push(coverage(&raw_path, self.variant_id, complete));
        }
    }

    /// `dev_hdd0/game/<TITLE>_USER<n>` folders whose PARAM.SFO says they are
    /// the title's game data.
    fn gamedata(&self, title_ids: &[String], hdd0_root: &Path, out: &mut Discovery) {
        if title_ids.is_empty() {
            out.coverage
                .push(unresolved_coverage("rpcs3-title-id-unresolved"));
            return;
        }
        let game_root = hdd0_root.join("game");
        let root_stat = lstat(&game_root);
        let entries: Option<Vec<(String, fs::FileType)>> = match &root_stat {
            Ok(Some(meta)) if plain_dir(meta) => read_dir_typed(&game_root),
            _ => None,
        };
        for title in title_ids {
            let raw_path = emulator::rpcs3_gamedata_raw_path(title);
            let folders: Option<Vec<&(String, fs::FileType)>> = entries.as_ref().map(|e| {
                e.iter()
                    .filter(|(name, _)| policy::gamedata_folder_belongs_to_title(name, title))
                    .collect()
            });
            if matches!(root_stat, Ok(None)) || folders.as_ref().is_some_and(Vec::is_empty) {
                out.coverage
                    .push(missing_coverage(&raw_path, self.variant_id));
                continue;
            }
            let Some(folders) = folders else {
                out.coverage
                    .push(coverage(&raw_path, self.variant_id, false));
                continue;
            };
            let mut complete = true;
            for (folder, kind) in folders {
                if !kind.is_dir() || kind.is_symlink() {
                    complete = false;
                    continue;
                }
                let folder_root = game_root.join(folder);
                if !is_gamedata_profile(&folder_root, title) {
                    complete = false;
                    continue;
                }
                let (files, scanned_complete) = list_safe_files(&folder_root);
                let mut all_safe = true;
                for absolute in files {
                    let relative = relative_slash(&game_root, &absolute);
                    if safe_relative_segments(&relative).is_none() {
                        all_safe = false;
                        continue;
                    }
                    out.files
                        .push(self.file(&raw_path, &game_root, &absolute, relative, None));
                }
                complete &= scanned_complete && all_safe;
            }
            out.coverage
                .push(coverage(&raw_path, self.variant_id, complete));
        }
    }
}

/// PARAM.SFO with `CATEGORY: GD` and the title.
fn is_gamedata_profile(folder_root: &Path, title: &str) -> bool {
    let sfo = folder_root.join("PARAM.SFO");
    if !fs::symlink_metadata(&sfo).is_ok_and(|m| m.is_file() && !m.file_type().is_symlink()) {
        return false;
    }
    let Ok(data) = fs::read(&sfo) else {
        return false;
    };
    sku::param_sfo_value(&data, "CATEGORY").as_deref() == Some("GD")
        && sku::param_sfo_value(&data, "TITLE_ID")
            .as_deref()
            .and_then(policy::normalize_title_id)
            .as_deref()
            == Some(title)
}

// ---- restore rules

fn savedata_rule(
    file: &SnapshotFile,
    allowed: &HashSet<String>,
    home_root: &Path,
) -> Option<CloudSaveRule> {
    let (title, profile) = parse_rpcs3_save_raw_path(&file.raw_path)?;
    let segments = safe_relative_segments(&file.relative_path)?;
    if !allowed.contains(title)
        || segments.len() < 2
        || !policy::slot_belongs_to_title(segments[0], title)
    {
        return None;
    }
    let home = fs::symlink_metadata(home_root).ok()?;
    if !plain_dir(&home) {
        return None;
    }
    let profile_root = home_root.join(profile);
    if let Ok(meta) = fs::symlink_metadata(&profile_root) {
        if !meta.is_dir() {
            return None;
        }
    }
    if !is_safe_restore_target(home_root, &[profile, "savedata"]) {
        return None;
    }
    let save_root = profile_root.join("savedata");
    if !is_safe_restore_target(&save_root, &segments) {
        return None;
    }
    Some(emulator::restore_rule(
        &file.raw_path,
        &lossy(&save_root),
        "dir",
    ))
}

fn savestate_rule(game: &Value, file: &SnapshotFile, config_root: &Path) -> Option<CloudSaveRule> {
    let title = parse_rpcs3_savestate_raw_path(&file.raw_path)?;
    if !policy::title_ids_for_game(game).iter().any(|t| t == title) {
        return None;
    }
    let segments = safe_relative_segments(&file.relative_path)?;
    if segments.len() != 1 || !policy::savestate_file_belongs_to_title(segments[0], title) {
        return None;
    }
    let states_root = config_root.join("savestates");
    let title_root = states_root.join(title);
    let states = lstat(&states_root).ok()?;
    let title_stat = lstat(&title_root).ok()?;
    let target = lstat(&title_root.join(segments[0])).ok()?;
    if states.is_some_and(|m| !plain_dir(&m))
        || title_stat.is_some_and(|m| !plain_dir(&m))
        || target.is_some_and(|m| !m.is_file() || m.file_type().is_symlink())
    {
        return None;
    }
    Some(emulator::restore_rule(
        &file.raw_path,
        &lossy(&title_root),
        "dir",
    ))
}

fn gamedata_rule(
    file: &SnapshotFile,
    allowed: &HashSet<String>,
    hdd0_root: &Path,
) -> Option<CloudSaveRule> {
    let title = parse_rpcs3_gamedata_raw_path(&file.raw_path)?;
    let segments = safe_relative_segments(&file.relative_path)?;
    if !allowed.contains(title)
        || segments.len() < 2
        || !policy::gamedata_folder_belongs_to_title(segments[0], title)
    {
        return None;
    }
    let hdd0 = fs::symlink_metadata(hdd0_root).ok()?;
    if !plain_dir(&hdd0) {
        return None;
    }
    let game_root = hdd0_root.join("game");
    if !is_safe_restore_target(&game_root, &segments) {
        return None;
    }
    if lstat(&game_root).ok()?.is_some_and(|m| !plain_dir(&m)) {
        return None;
    }
    Some(emulator::restore_rule(
        &file.raw_path,
        &lossy(&game_root),
        "dir",
    ))
}

/// RPCS3's default user name.
pub fn default_username(profile_id: &str) -> String {
    format!("User {}", profile_id.parse::<u64>().unwrap_or_default())
}

/// A restored profile gets RPCS3's default user name unless it has one.
pub fn ensure_restored_user_names(actions: &[(String, String)]) {
    let mut profiles: HashMap<PathBuf, String> = HashMap::new();
    for (raw_path, restore_root) in actions {
        let Some((_, profile)) = parse_rpcs3_save_raw_path(raw_path) else {
            continue;
        };
        let restore_root = Path::new(restore_root);
        if restore_root.file_name().is_none_or(|n| n != "savedata") {
            continue;
        }
        let Some(profile_root) = restore_root.parent() else {
            continue;
        };
        if profile_root.file_name().is_none_or(|n| n != profile) {
            continue;
        }
        profiles.insert(profile_root.to_path_buf(), profile.to_string());
    }
    for (profile_root, profile) in profiles {
        if !fs::symlink_metadata(&profile_root).is_ok_and(|m| plain_dir(&m)) {
            continue;
        }
        let target = profile_root.join(USERNAME_FILE);
        // never over an existing name
        let written = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
            .and_then(|mut f| {
                std::io::Write::write_all(&mut f, default_username(&profile).as_bytes())
            });
        if let Err(error) = written {
            if error.kind() != std::io::ErrorKind::AlreadyExists {
                log::warn!(
                    "[Cloud Save] RPCS3 user name for {}: {error}",
                    profile_root.display()
                );
            }
        }
    }
}

// ---- the provider

pub struct Rpcs3Saves {
    db: Arc<Db>,
    api: Arc<HydraApi>,
}

impl Rpcs3Saves {
    pub fn new(db: Arc<Db>, api: Arc<HydraApi>) -> Self {
        Self { db, api }
    }

    /// The catalogue's title ids for the game (remembered for this run and
    /// written into the cached shop details); none, or a failed request, is
    /// `cloud_save_rpcs3_catalogue_unavailable`.
    pub fn catalogue_title_ids(&self, game: &Value) -> Result<HashSet<String>> {
        match cloud_save_catalogue::fetch_title_ids(&self.api, &self.db, game) {
            Some(ids) if !ids.is_empty() => Ok(ids.into_iter().collect()),
            _ => Err(Error::new("cloud_save_rpcs3_catalogue_unavailable")),
        }
    }

    /// The discs' ids plus the catalogue's (this run's, else the cached shop
    /// details'), with the savedata aliases.
    pub fn rpcs3_savedata_title_ids(&self, game: &Value) -> Vec<String> {
        if policy::title_ids_for_game(game).is_empty() {
            return Vec::new();
        }
        let catalogue = cloud_save_catalogue::read_cached_title_ids(&self.db, game);
        policy::savedata_title_ids_for_game(game, &catalogue)
    }

    pub fn rpcs3_disc_identity_status(&self, game: &Value) -> DiscIdentityStatus {
        if !policy::has_disc(game) {
            return DiscIdentityStatus::new("missing");
        }
        match self.catalogue_title_ids(game) {
            Ok(allowed) => policy::inspect_disc_identity(game, &allowed, |path| {
                sku::verified_ps3_title_id(Path::new(path))
            }),
            Err(_) => DiscIdentityStatus::new("catalogue-unavailable"),
        }
    }

    fn save_environment_key(&self) -> String {
        match resolve_save_location(&self.db) {
            Ok(location) => serde_json::to_string(&json!([
                "rpcs3-all-profiles-v1",
                {
                    "configRoot": lossy(&location.config_root),
                    "homeRoot": lossy(&location.home_root),
                }
            ]))
            .unwrap_or_default(),
            Err(_) => "rpcs3-save-root-unresolved".into(),
        }
    }
}

impl Provider for Rpcs3Saves {
    fn kind(&self) -> &'static str {
        "rpcs3"
    }

    fn executable_path(&self) -> Option<String> {
        ps3_config(&self.db).executable().map(str::to_string)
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
                .push(unresolved_coverage("rpcs3-vfs-unresolved"));
            return out;
        };
        let scan = Scan {
            environment_id,
            variant_id,
        };
        // the ids the caller passed, else the game's
        let savedata = savedata_title_ids
            .map(<[String]>::to_vec)
            .unwrap_or_else(|| self.rpcs3_savedata_title_ids(game));
        scan.savedata(&savedata, &location.home_root, &mut out);
        scan.savestates(
            &policy::title_ids_for_game(game),
            &location.config_root,
            &mut out,
        );
        scan.gamedata(&savedata, &location.hdd0_root(), &mut out);
        out
    }

    fn restore_rules(
        &self,
        game: &Value,
        files: &[SnapshotFile],
        savedata_title_ids: Option<&[String]>,
    ) -> HashMap<String, CloudSaveRule> {
        let mut rules = HashMap::new();
        if policy::title_ids_for_game(game).is_empty() {
            return rules;
        }
        let allowed: HashSet<String> = match savedata_title_ids {
            Some(ids) => ids.iter().cloned().collect(),
            None => self.rpcs3_savedata_title_ids(game).into_iter().collect(),
        };
        let Ok(location) = resolve_save_location(&self.db) else {
            return rules;
        };
        let hdd0 = location.hdd0_root();
        for file in files {
            let rule = savestate_rule(game, file, &location.config_root)
                .or_else(|| gamedata_rule(file, &allowed, &hdd0))
                .or_else(|| savedata_rule(file, &allowed, &location.home_root));
            if let Some(rule) = rule {
                rules.insert(emulator::save_file_key(file), rule);
            }
        }
        rules
    }

    fn after_restore(&self, _game: &Value, actions: &[PlanAction]) {
        let pairs: Vec<(String, String)> = actions
            .iter()
            .map(|a| (a.file.raw_path().to_string(), a.restore_root_path.clone()))
            .collect();
        ensure_restored_user_names(&pairs);
    }

    fn is_game_save_file(
        &self,
        game: &Value,
        savedata_title_ids: Option<&[String]>,
    ) -> Box<dyn Fn(&Path) -> bool + Send + Sync> {
        let game = game.clone();
        let savedata = savedata_title_ids
            .map(<[String]>::to_vec)
            .unwrap_or_else(|| self.rpcs3_savedata_title_ids(&game));
        Box::new(move |path| policy::is_game_save_file(&game, path, &savedata))
    }

    /// The disc itself is the generic path's check.
    fn assert_runtime_available(&self, _game: &Value) -> Result<()> {
        Ok(())
    }

    /// The disc identity: the catalogue's title ids, once every disc boots
    /// as one of them, the savedata title ids they give and the snapshot
    /// identity check.
    fn assert_disc_identity(&self, game: &Value) -> Result<Option<SaveIdentity>> {
        if !policy::has_disc(game) {
            return Err(Error::new("cloud_save_rpcs3_disc_missing"));
        }
        let allowed = self.catalogue_title_ids(game)?;
        let status = policy::inspect_disc_identity(game, &allowed, |path| {
            sku::verified_ps3_title_id(Path::new(path))
        });
        if status.status != "ready" {
            return Err(Error::new(format!(
                "cloud_save_rpcs3_disc_{}",
                status.status.replace('-', "_")
            )));
        }
        let mut catalogue: Vec<String> = allowed.iter().cloned().collect();
        catalogue.sort();
        let savedata_title_ids = policy::savedata_title_ids_for_game(game, &catalogue);
        let allowed_savedata: HashSet<String> = savedata_title_ids.iter().cloned().collect();
        Ok(Some(SaveIdentity::new(
            savedata_title_ids,
            move |files, custom_paths| {
                policy::assert_snapshot_identity(
                    files,
                    &allowed,
                    custom_paths,
                    Some(&allowed_savedata),
                )
            },
        )))
    }

    fn disc_identity_status(&self, game: &Value) -> Option<DiscIdentityStatus> {
        Some(self.rpcs3_disc_identity_status(game))
    }

    fn savedata_title_ids(&self, game: &Value) -> Option<Vec<String>> {
        Some(self.rpcs3_savedata_title_ids(game))
    }

    /// The cloud save panel's config check.
    fn save_location_status(&self) -> Option<SaveLocationStatus> {
        Some(get_config_root_status(&self.db))
    }

    /// A title's savestates folder, or the folder a save's restore rule
    /// points at.
    fn expected_destination(
        &self,
        game: &Value,
        raw_path: &str,
        kind: &str,
        relative_path: Option<&str>,
    ) -> Option<PathBuf> {
        if kind == "state" {
            let title = parse_rpcs3_savestate_raw_path(raw_path)?;
            if !policy::title_ids_for_game(game).iter().any(|t| t == title) {
                return None;
            }
            let location = resolve_save_location(&self.db).ok()?;
            return Some(location.config_root.join("savestates").join(title));
        }
        let relative_path = relative_path?;
        if kind != "save"
            || (parse_rpcs3_save_raw_path(raw_path).is_none()
                && parse_rpcs3_gamedata_raw_path(raw_path).is_none())
        {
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

static PROVIDER: std::sync::OnceLock<Arc<Rpcs3Saves>> = std::sync::OnceLock::new();

/// Registers the RPCS3 provider with cloud saves v2.
pub fn register(db: Arc<Db>, api: Arc<HydraApi>) -> Arc<Rpcs3Saves> {
    let provider = PROVIDER
        .get_or_init(|| Arc::new(Rpcs3Saves::new(db, api)))
        .clone();
    emulator::register(provider.clone());
    provider
}

/// The registered provider (the cloud save panel's disc status).
pub fn provider() -> Option<Arc<Rpcs3Saves>> {
    PROVIDER.get().cloned()
}
