//! RPCS3 in cloud saves v2: the rules that don't need the emulator's
//! configuration (the provider itself is `hydra_emulators::cloud_save_rpcs3`).
//!
//! - Title ids: the ones a game's discs and the catalogue give, and the
//!   savedata aliases.
//! - The save layout: which slots, savestates and gamedata folders belong
//!   to a title, the save file filter, [`resolve_vfs_hdd0`].
//! - The game identity: the disc identity check and
//!   [`assert_snapshot_identity`] (the provider runs them through
//!   `emulator_disc_identity`).
//!
//! The catalogue's title ids (and this run's memory of them) are shared with
//! shadPS4: `crate::catalogue_title_ids`.

use std::collections::HashSet;
use std::path::{Path, PathBuf, MAIN_SEPARATOR};

use serde_json::Value;

pub use crate::catalogue_title_ids::normalize_catalogue_title_id;
use crate::emulator::{
    parse_rpcs3_gamedata_raw_path, parse_rpcs3_save_raw_path, parse_rpcs3_savestate_raw_path,
    resolve, safe_relative_segments,
};
use crate::error::{fail, Result};
use crate::model::{CustomPath, FileIdentity};

/// `[A-Z]{4}\d{5}` at the start of `value` (its length if it matches).
fn title_id_prefix(value: &str) -> Option<&str> {
    let b = value.as_bytes();
    (b.len() >= 9
        && b[..4].iter().all(u8::is_ascii_uppercase)
        && b[4..9].iter().all(u8::is_ascii_digit))
    .then(|| &value[..9])
}

fn alphanumeric_upper(value: &str) -> String {
    value
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_uppercase()
}

pub fn normalize_title_id(value: &str) -> Option<String> {
    let normalized = alphanumeric_upper(value);
    crate::emulator::is_rpcs3_title_id(&normalized).then_some(normalized)
}

/// Some editions keep the original release's savedata folder id (savedata
/// only, never media or savestates).
const SAVEDATA_ALIASES: &[(&str, &[&str])] = &[("BLUS30902", &["BLUS30522"])];

fn discs(game: &Value) -> impl Iterator<Item = &Value> {
    game.get("discs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

/// The discs' SKUs, normalized, once each.
pub fn title_ids_for_game(game: &Value) -> Vec<String> {
    let mut ids = Vec::new();
    for disc in discs(game) {
        let Some(id) = disc
            .get("sku")
            .and_then(Value::as_str)
            .and_then(normalize_title_id)
        else {
            continue;
        };
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}

/// The title ids with their savedata aliases, sorted.
pub fn expand_savedata_title_ids<'a>(title_ids: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut ids: Vec<String> = title_ids
        .into_iter()
        .filter_map(normalize_catalogue_title_id)
        .collect();
    let originals = ids.clone();
    for id in &originals {
        for (from, aliases) in SAVEDATA_ALIASES {
            if from == id {
                ids.extend(aliases.iter().map(|a| a.to_string()));
            }
        }
    }
    ids.sort();
    ids.dedup();
    ids
}

pub fn savedata_title_ids_for_game(game: &Value, catalogue: &[String]) -> Vec<String> {
    let discs = title_ids_for_game(game);
    if discs.is_empty() {
        return Vec::new();
    }
    expand_savedata_title_ids(discs.iter().chain(catalogue).map(String::as_str))
}

// ---- save layout

pub fn slot_belongs_to_title(slot: &str, title_id: &str) -> bool {
    slot.starts_with(title_id)
}

/// `^([A-Z]{4}\d{5})_[A-Za-z0-9]_[0-9]+\.SAVESTAT(?:\.zst|\.gz)?$`
fn savestate_title(name: &str) -> Option<&str> {
    let title = title_id_prefix(name)?;
    let rest = name[9..].strip_prefix('_')?;
    let mut chars = rest.chars();
    if !chars.next()?.is_ascii_alphanumeric() {
        return None;
    }
    let rest = chars.as_str().strip_prefix('_')?;
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let suffix = &rest[digits..];
    matches!(suffix, ".SAVESTAT" | ".SAVESTAT.zst" | ".SAVESTAT.gz").then_some(title)
}

pub fn savestate_file_belongs_to_title(name: &str, title_id: &str) -> bool {
    savestate_title(name) == Some(title_id)
}

/// `\.SAVESTAT(?:\.zst|\.gz)?$`
pub fn has_savestate_suffix(name: &str) -> bool {
    name.ends_with(".SAVESTAT") || name.ends_with(".SAVESTAT.zst") || name.ends_with(".SAVESTAT.gz")
}

/// `^([A-Z]{4}\d{5})_USER\d+$`
fn gamedata_folder_title(folder: &str) -> Option<&str> {
    let title = title_id_prefix(folder)?;
    let digits = folder[9..].strip_prefix("_USER")?;
    (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())).then_some(title)
}

pub fn gamedata_folder_belongs_to_title(folder: &str, title_id: &str) -> bool {
    gamedata_folder_title(folder) == Some(title_id)
}

/// The absolute path's segments, split at the platform's separator.
fn resolved_segments(path: &Path) -> Vec<String> {
    resolve(path)
        .to_string_lossy()
        .split(MAIN_SEPARATOR)
        .map(str::to_string)
        .collect()
}

fn last_index(segments: &[String], name: &str) -> Option<usize> {
    segments.iter().rposition(|s| s == name)
}

pub fn is_game_save_file(game: &Value, path: &Path, savedata_title_ids: &[String]) -> bool {
    let titles = title_ids_for_game(game);
    if titles.is_empty() {
        return false;
    }
    let segments = resolved_segments(path);
    let file_name = segments.last().map(String::as_str).unwrap_or_default();
    if titles
        .iter()
        .any(|id| savestate_file_belongs_to_title(file_name, id))
    {
        return true;
    }
    if let Some(index) = last_index(&segments, "savedata") {
        if index + 2 < segments.len()
            && savedata_title_ids
                .iter()
                .any(|id| slot_belongs_to_title(&segments[index + 1], id))
        {
            return true;
        }
    }
    last_index(&segments, "game").is_some_and(|index| {
        index + 2 < segments.len()
            && savedata_title_ids
                .iter()
                .any(|id| gamedata_folder_belongs_to_title(&segments[index + 1], id))
    })
}

/// Where vfs.yml mounts `/dev_hdd0/`.
pub fn resolve_vfs_hdd0(config_root: &Path, vfs_content: Option<&str>) -> Result<PathBuf> {
    let Some(content) = vfs_content else {
        return Ok(config_root.join("dev_hdd0"));
    };
    let config: serde_yaml_ng::Value = serde_yaml_ng::from_str(content)
        .map_err(|_| crate::Error::new("cloud_save_rpcs3_vfs_invalid"))?;
    let Some(map) = config.as_mapping() else {
        return fail("cloud_save_rpcs3_vfs_invalid");
    };
    let field = |key: &str| -> Result<Option<String>> {
        match map.get(key) {
            None => Ok(None),
            Some(serde_yaml_ng::Value::String(s)) => Ok(Some(s.clone())),
            Some(_) => fail("cloud_save_rpcs3_vfs_invalid"),
        }
    };
    let emulator_dir = field("$(EmulatorDir)")?;
    if let Some(dir) = emulator_dir.as_deref().filter(|d| !d.is_empty()) {
        if !Path::new(dir).is_absolute() {
            return fail("cloud_save_rpcs3_vfs_unresolved");
        }
    }
    let base = match emulator_dir.as_deref().filter(|d| !d.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => config_root.to_path_buf(),
    };
    let value = field("/dev_hdd0/")?.unwrap_or_else(|| "$(EmulatorDir)dev_hdd0/".into());
    // `/\$\((?!EmulatorDir\))/`: any other variable can't be resolved
    let other_variable = value
        .match_indices("$(")
        .any(|(i, _)| !value[i..].starts_with("$(EmulatorDir)"));
    if value.is_empty() || other_variable {
        return fail("cloud_save_rpcs3_vfs_unresolved");
    }
    let expanded = value.replace(
        "$(EmulatorDir)",
        &format!("{}{MAIN_SEPARATOR}", base.to_string_lossy()),
    );
    let expanded = PathBuf::from(expanded);
    if !expanded.is_absolute() {
        return fail("cloud_save_rpcs3_vfs_unresolved");
    }
    Ok(resolve(&expanded))
}

// ---- game identity

pub use crate::emulator_disc_identity::DiscIdentityStatus;

fn disc_paths(game: &Value) -> Vec<String> {
    discs(game)
        .filter_map(|d| d.get("path").and_then(Value::as_str))
        .filter(|p| !p.trim().is_empty())
        .map(str::to_string)
        .collect()
}

/// Every disc must boot as a title the catalogue lists, with that title as
/// its stored SKU.
pub fn inspect_disc_identity(
    game: &Value,
    allowed: &HashSet<String>,
    read_title_id: impl Fn(&str) -> Option<String>,
) -> DiscIdentityStatus {
    let mut any = false;
    for disc in discs(game) {
        let Some(path) = disc
            .get("path")
            .and_then(Value::as_str)
            .filter(|p| !p.trim().is_empty())
        else {
            continue;
        };
        any = true;
        let found = |status| DiscIdentityStatus {
            status,
            path: Some(path.to_string()),
            title_id: None,
        };
        let Some(title_id) = read_title_id(path).as_deref().and_then(normalize_title_id) else {
            return found("unverified");
        };
        if !allowed.contains(&title_id) {
            return DiscIdentityStatus {
                title_id: Some(title_id),
                ..found("mismatch")
            };
        }
        let sku = disc
            .get("sku")
            .and_then(Value::as_str)
            .and_then(normalize_title_id);
        if sku.as_deref() != Some(title_id.as_str()) {
            return DiscIdentityStatus {
                title_id: Some(title_id),
                ..found("stale-sku")
            };
        }
    }
    DiscIdentityStatus::new(if any { "ready" } else { "missing" })
}

/// Whether the game has a disc with a path.
pub fn has_disc(game: &Value) -> bool {
    !disc_paths(game).is_empty()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Savedata,
    Savestate,
    Gamedata,
}

fn gamedata_identity(segments: &[String]) -> Option<(String, Kind)> {
    let index = last_index(segments, "game")?;
    let title = gamedata_folder_title(segments.get(index + 1)?)?;
    (index + 2 < segments.len()).then(|| (title.to_string(), Kind::Gamedata))
}

fn identity_for_local_path(path: &Path) -> Option<(String, Kind)> {
    let segments = resolved_segments(path);
    let file_name = segments.last().map(String::as_str).unwrap_or_default();
    if let Some(state) = title_id_prefix(file_name).filter(|_| file_name[9..].starts_with('_')) {
        if savestate_file_belongs_to_title(file_name, state) {
            return Some((state.to_string(), Kind::Savestate));
        }
    }
    if let Some(index) = last_index(&segments, "savedata") {
        if let Some(slot) = segments.get(index + 1) {
            if let Some(id) = title_id_prefix(slot) {
                if slot_belongs_to_title(slot, id) {
                    return Some((id.to_string(), Kind::Savedata));
                }
            }
        }
    }
    gamedata_identity(&segments)
}

fn identity_for_custom_raw_path(raw_path: &str, relative_path: &str) -> Option<(String, Kind)> {
    let relative = safe_relative_segments(relative_path)?;
    let normalized = raw_path.replace('\\', "/");
    let segments: Vec<String> = normalized
        .split('/')
        .chain(relative)
        .map(str::to_string)
        .collect();
    let last_ci = |name: &str| segments.iter().rposition(|s| s.eq_ignore_ascii_case(name));
    if let Some(index) = last_ci("savedata") {
        if let Some(id) = segments.get(index + 1).and_then(|s| title_id_prefix(s)) {
            return Some((id.to_string(), Kind::Savedata));
        }
    }
    if let Some(index) = last_ci("savestates") {
        let file_name = segments.last().map(String::as_str).unwrap_or_default();
        if let Some(state) = segments.get(index + 1) {
            if crate::emulator::is_rpcs3_title_id(state)
                && savestate_file_belongs_to_title(file_name, state)
            {
                return Some((state.clone(), Kind::Savestate));
            }
        }
    }
    gamedata_identity(&segments)
}

const WRONG_GAME: &str = "cloud_save_rpcs3_save_wrong_game";

/// Every file must belong to one of the game's titles before a merge can
/// restore or delete it. `savedata` defaults to the expanded `allowed` ids.
pub fn assert_snapshot_identity<F: FileIdentity>(
    files: &[F],
    allowed: &HashSet<String>,
    custom_paths: &[CustomPath],
    savedata: Option<&HashSet<String>>,
) -> Result<()> {
    let expanded;
    let savedata = match savedata {
        Some(ids) => ids,
        None => {
            expanded = expand_savedata_title_ids(allowed.iter().map(String::as_str))
                .into_iter()
                .collect::<HashSet<_>>();
            &expanded
        }
    };
    for file in files {
        let raw_path = file.raw_path();
        let relative_path = file.relative_path();
        if raw_path.starts_with("<custom>") {
            let binding = custom_paths.iter().find(|c| c.raw_path == raw_path);
            let destination = match (binding, safe_relative_segments(relative_path)) {
                (Some(binding), Some(segments)) => {
                    Some(if binding.kind.as_deref() == Some("file") {
                        PathBuf::from(&binding.path)
                    } else {
                        segments
                            .iter()
                            .fold(PathBuf::from(&binding.path), |p, s| p.join(s))
                    })
                }
                _ => None,
            };
            let local = destination.as_deref().and_then(identity_for_local_path);
            let raw = identity_for_custom_raw_path(raw_path, relative_path);
            if let (Some((local_id, local_kind)), Some((raw_id, raw_kind))) = (&local, &raw) {
                let ids = if *local_kind == Kind::Savestate {
                    allowed
                } else {
                    savedata
                };
                if ids.contains(local_id) && local_id == raw_id && local_kind == raw_kind {
                    continue;
                }
            }
            return fail(WRONG_GAME);
        }
        let save = parse_rpcs3_save_raw_path(raw_path).map(|(t, _)| t);
        let state = parse_rpcs3_savestate_raw_path(raw_path);
        let gamedata = parse_rpcs3_gamedata_raw_path(raw_path);
        let segments = safe_relative_segments(relative_path);
        let title = save.or(state).or(gamedata);
        let ids = if state.is_some() { allowed } else { savedata };
        let ok = match (title, &segments) {
            (Some(title), Some(segments)) if ids.contains(title) => {
                if save.is_some() {
                    segments.len() >= 2 && slot_belongs_to_title(segments[0], title)
                } else if gamedata.is_some() {
                    segments.len() >= 2 && gamedata_folder_belongs_to_title(segments[0], title)
                } else {
                    segments.len() == 1 && savestate_file_belongs_to_title(segments[0], title)
                }
            }
            _ => false,
        };
        if !ok {
            return fail(WRONG_GAME);
        }
    }
    Ok(())
}
