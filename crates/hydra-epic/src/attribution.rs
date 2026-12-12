//! Whether an executable the process watcher matched belongs to an Epic
//! installation of the game: the process watcher's policy for Epic games
//! launched outside Hydra only trusts an executable inside a verified
//! install of the imported artifacts.
//!
//! The installs come from, in order:
//! 1. Legendary's `installed.json` in Hydra's managed workspace of the game
//!    (only with the exact identity in `metadata/<artifact>.json`) and in an
//!    explicitly configured `LEGENDARY_CONFIG_PATH` (never its credentials);
//! 2. the Epic Games Store's `.item` manifests: `%PROGRAMDATA%` on Windows,
//!    the game's Wine prefix on Linux. macOS installs are never inferred.
//!
//! An executable counts when it is strictly inside the install folder, both
//! as written and after resolving links (a junction out of the folder
//! doesn't count). Unreadable or unverifiable records count as no install.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::cancel::Cancel;
use crate::installation::is_safe_artifact;
use crate::paths;
use crate::runner::{EPIC_SESSION_MAX_FILE_BYTES, EPIC_SYNC_MAX_OUTPUT_BYTES};
use crate::store_installs::{StoreInstall, read_items, small_file};

/// Where the installs are looked for besides the managed workspaces.
#[derive(Clone, Debug, Default)]
pub struct Roots {
    /// The `LEGENDARY_CONFIG_PATH` environment variable.
    pub legendary_config: Option<PathBuf>,
    /// The `PROGRAMDATA` environment variable (Windows).
    pub program_data: Option<PathBuf>,
}

/// A complete base-game install.
pub fn parse_legendary_installed_game(input: &Value) -> Option<StoreInstall> {
    let text = |key: &str| {
        input
            .get(key)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    let flag = |key: &str| input.get(key) == Some(&Value::Bool(true));
    if !input.is_object() || flag("is_dlc") || flag("needs_verification") || flag("is_preloaded") {
        return None;
    }
    Some(StoreInstall {
        artifact_id: text("app_name")?,
        install_location: text("install_path")?,
        namespace: None,
        item_id: None,
    })
}

/// `candidate` strictly inside `root`, both absolute.
fn inside(root: &Path, candidate: &Path) -> bool {
    root.is_absolute() && candidate.is_absolute() && paths::contained(root, candidate, false)
}

/// Verifies a store install. `Err` is a record that couldn't be verified (a
/// path that doesn't resolve).
fn verify_install(
    manifest: &StoreInstall,
    object_id: &str,
    artifact_ids: &[String],
    matched: &Path,
    wine_prefix: Option<&Path>,
    cancel: &Cancel,
) -> Result<bool, ()> {
    if !artifact_ids.contains(&manifest.artifact_id) || cancel.is_cancelled() {
        return Ok(false);
    }
    let mut parts = object_id.split(':');
    let (namespace, item_id) = (parts.next(), parts.next());
    if manifest
        .namespace
        .as_deref()
        .is_some_and(|n| Some(n) != namespace)
        || manifest
            .item_id
            .as_deref()
            .is_some_and(|i| Some(i) != item_id)
    {
        return Ok(false);
    }
    let mut install = PathBuf::from(&manifest.install_location);
    let location = manifest.install_location.as_bytes();
    if !cfg!(windows)
        && let Some(prefix) = wine_prefix
        && location.len() >= 3
        && matches!(location[0], b'c' | b'C')
        && location[1] == b':'
        && matches!(location[2], b'\\' | b'/')
    {
        install = prefix.join("drive_c");
        for segment in manifest.install_location[3..].split(['\\', '/']) {
            install.push(segment);
        }
    }
    if !inside(&install, matched) {
        return Ok(false);
    }
    let real_install = paths::realpath(&install).ok_or(())?;
    let real_executable = paths::realpath(matched).ok_or(())?;
    Ok(inside(&real_install, &real_executable) && !cancel.is_cancelled())
}

/// `${value}` for the metadata identity check.
fn js_text(value: Option<&Value>) -> String {
    match value {
        None => "undefined".into(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    }
}

/// One Legendary config folder's installs (the try block of the loop: the
/// first unreadable record ends the folder).
#[allow(clippy::too_many_arguments)]
fn config_has_executable(
    config: &Path,
    managed: bool,
    object_id: &str,
    artifact_ids: &[String],
    matched: &Path,
    wine_prefix: Option<&Path>,
    cancel: &Cancel,
) -> Result<bool, ()> {
    let Some(content) = small_file(&config.join("installed.json"), EPIC_SESSION_MAX_FILE_BYTES)
    else {
        return Ok(false);
    };
    let installed: Value = serde_json::from_str(&content).map_err(|_| ())?;
    let Some(installed) = installed.as_object() else {
        return Ok(false);
    };
    for value in installed.values() {
        let Some(manifest) = parse_legendary_installed_game(value) else {
            continue;
        };
        if managed {
            if !artifact_ids.contains(&manifest.artifact_id)
                || !is_safe_artifact(&manifest.artifact_id)
            {
                continue;
            }
            // Hydra-managed state must keep the exact library identity, not ownership alone.
            let file = config
                .join("metadata")
                .join(format!("{}.json", manifest.artifact_id));
            let meta = std::fs::symlink_metadata(&file).map_err(|_| ())?;
            if !meta.is_file()
                || meta.file_type().is_symlink()
                || meta.len() > EPIC_SYNC_MAX_OUTPUT_BYTES as u64
            {
                continue;
            }
            let entry: Value =
                serde_json::from_str(&std::fs::read_to_string(&file).map_err(|_| ())?)
                    .map_err(|_| ())?;
            let Some(metadata) = entry.get("metadata").filter(|m| m.is_object()) else {
                continue;
            };
            let identity = format!(
                "{}:{}",
                js_text(metadata.get("namespace")),
                js_text(metadata.get("id"))
            );
            if identity != object_id
                || entry.get("app_name").and_then(Value::as_str)
                    != Some(manifest.artifact_id.as_str())
            {
                continue;
            }
        }
        if verify_install(
            &manifest,
            object_id,
            artifact_ids,
            matched,
            wine_prefix,
            cancel,
        )? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// `matched` runs from an install of one of the game's `artifact_ids`.
/// `managed_directories` are Hydra's own workspaces for the game (their
/// records need the exact metadata identity).
pub fn is_install_executable(
    object_id: &str,
    artifact_ids: &[String],
    matched: &Path,
    wine_prefix: Option<&Path>,
    cancel: &Cancel,
    managed_directories: &[PathBuf],
    roots: &Roots,
) -> bool {
    let configurations = managed_directories
        .iter()
        .cloned()
        .chain(roots.legendary_config.clone())
        .filter(|c| c.is_absolute());
    for config in configurations {
        let managed = managed_directories.contains(&config);
        if config_has_executable(
            &config,
            managed,
            object_id,
            artifact_ids,
            matched,
            wine_prefix,
            cancel,
        ) == Ok(true)
        {
            return true;
        }
    }
    let mut stores = Vec::new();
    if cfg!(windows)
        && let Some(program_data) = roots.program_data.as_ref()
    {
        stores.push(program_data.join("Epic/EpicGamesLauncher/Data/Manifests"));
    }
    if cfg!(target_os = "linux")
        && let Some(prefix) = wine_prefix.filter(|p| p.is_absolute())
    {
        stores.push(prefix.join("drive_c/ProgramData/Epic/EpicGamesLauncher/Data/Manifests"));
    }
    for root in stores {
        for manifest in read_items(&root, cancel) {
            if cancel.is_cancelled() {
                return false;
            }
            if verify_install(
                &manifest,
                object_id,
                artifact_ids,
                matched,
                wine_prefix,
                cancel,
            ) == Ok(true)
            {
                return true;
            }
        }
    }
    false
}
