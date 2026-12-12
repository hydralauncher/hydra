//! The emulator settings' actions, for any window: an emulator's
//! executable, its ROM folders, removing an emulator or RetroArch (and
//! their games), and installing every RetroArch core.
//!
//! They block (version probes, folder scans, downloads): call them from a
//! worker. When one reports removed games, the caller reloads the library.

use std::path::{Component, Path, PathBuf};

use hydra_core::api::HydraApi;
use hydra_db::{Db, keys};
use serde_json::Value;

use crate::config::{self, EmulatorConfig, RetroArchConfig};
use crate::{detect, known, ra_credentials, retroarch, scan};

/// `.` and `..` resolved, separators made the platform's.
fn normalize(path: &str) -> String {
    let mut out = PathBuf::new();
    for component in Path::new(path).components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(out.components().next_back(), Some(Component::Normal(_))) {
                    out.pop();
                } else if !out.has_root() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    if out.as_os_str().is_empty() {
        ".".into()
    } else {
        out.to_string_lossy().into_owned()
    }
}

/// `None` when the file is not that emulator's executable (also when it
/// went away while its version was probed). `None` as the path clears it.
pub fn set_emulator_executable_path(
    db: &Db,
    system: &str,
    executable_path: Option<&str>,
) -> Option<EmulatorConfig> {
    let binary = known::known_binary(system)?;
    let resolved = executable_path.filter(|p| !p.is_empty()).map(|path| {
        let normalized = normalize(path);
        detect::find_mac_app_bundle_root(&normalized).unwrap_or(normalized)
    });
    if let Some(path) = &resolved
        && !detect::is_valid_for_binary(path, binary.binary)
    {
        return None;
    }
    let version = resolved
        .as_deref()
        .and_then(|path| detect::emulator_version(path, binary));
    // The probe can take seconds and the file may move meanwhile.
    if let Some(path) = &resolved
        && !detect::is_valid_for_binary(path, binary.binary)
    {
        return None;
    }
    let detected_at = resolved.as_ref().map(|_| config::now_ms());
    let next = config::update_emulator_config(db, system, |current| EmulatorConfig {
        executable_path: resolved.clone(),
        detected_version: version,
        detected_at,
        ..current
    });
    if resolved.is_some() {
        ra_credentials::sync(db, ra_credentials::Only::for_system(system));
    }
    Some(next)
}

pub fn remove_rom_folder(db: &Db, system: &str, folder_id: &str) -> EmulatorConfig {
    config::update_emulator_config(db, system, |mut current| {
        current.rom_folders.retain(|f| f.id != folder_id);
        config::recompute_totals(current)
    })
}

/// The folder is scanned again with the new setting for its counts.
pub fn toggle_rom_folder_subfolders(
    db: &Db,
    system: &str,
    folder_id: &str,
    scan_subfolders: bool,
) -> EmulatorConfig {
    let current = config::get_emulator_config(db, system);
    let (Some(folder), Some(binary)) = (
        current
            .rom_folders
            .iter()
            .find(|f| f.id == folder_id)
            .cloned(),
        known::known_binary(system),
    ) else {
        return current;
    };
    let result = scan::scan_rom_folder(
        Path::new(&folder.path),
        binary,
        scan_subfolders,
        None,
        |_| {},
    );
    let scanned_at = config::now_ms();
    config::update_emulator_config(db, system, |mut current| {
        for f in current.rom_folders.iter_mut().filter(|f| f.id == folder_id) {
            f.scan_subfolders = scan_subfolders;
            f.file_count = result.file_count;
            f.size_bytes = result.size_bytes;
            f.last_scan_at = Some(scanned_at);
        }
        config::recompute_totals(current)
    })
}

/// The setup is forgotten; with `remove_games` its games leave the
/// library. Returns the config and how many games were removed.
pub fn remove_emulator(
    db: &Db,
    api: &HydraApi,
    system: &str,
    remove_games: bool,
) -> (EmulatorConfig, usize) {
    let next = config::update_emulator_config(db, system, |current| EmulatorConfig {
        executable_path: None,
        detected_version: None,
        detected_at: None,
        bios_path: None,
        rom_folders: Vec::new(),
        last_scan_at: None,
        total_files: 0.0,
        total_size_bytes: 0.0,
        ..current
    });
    let removed = if remove_games {
        remove_classics_emulator_games(db, api, system)
    } else {
        0
    };
    (next, removed)
}

pub fn remove_retroarch(db: &Db, api: &HydraApi, remove_games: bool) -> (RetroArchConfig, usize) {
    let next = retroarch::remove(db);
    let removed = if remove_games {
        remove_classics_emulator_games(db, api, "retroarch")
    } else {
        0
    };
    (next, removed)
}

/// The games of `target` (a system, or "retroarch"): LaunchBox games of
/// that platform, not deleted.
pub fn classics_games_for(db: &Db, target: &str) -> Vec<(String, String)> {
    db.values::<Value>(keys::GAMES)
        .unwrap_or_default()
        .iter()
        .filter(|game| game.get("isDeleted").and_then(Value::as_bool) != Some(true))
        .filter(|game| {
            known::is_classics_game_for(
                game.get("platform").and_then(Value::as_str),
                game.get("shop").and_then(Value::as_str).unwrap_or_default(),
                target,
            )
        })
        .map(|game| {
            let text = |key: &str| {
                game.get(key)
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            (text("shop"), text("objectId"))
        })
        .collect()
}

/// Each game of `target` leaves the library (marked deleted, custom art
/// dropped, the profile entry deleted when it has one). Returns how many
/// matched.
pub fn remove_classics_emulator_games(db: &Db, api: &HydraApi, target: &str) -> usize {
    let games = classics_games_for(db, target);
    for (shop, object_id) in &games {
        if let Err(error) =
            hydra_core::library_actions::remove_from_library(db, api, shop, object_id)
        {
            log::error!("Could not remove {shop}:{object_id} from the library: {error}");
        }
    }
    games.len()
}

#[derive(Clone, Debug, PartialEq)]
pub struct CoreInstallResult {
    pub core: String,
    pub ok: bool,
    pub path: Option<String>,
    /// "invalid_core", "unsupported_platform", "extract_failed" or
    /// "install_failed"
    pub reason: Option<&'static str>,
}

/// Every core in turn, in `known::RETROARCH_CORES` order. `on_progress`
/// gets each core's progress.
pub fn install_all_retroarch_cores(
    db: &Db,
    client: &reqwest::blocking::Client,
    user_data: &Path,
    temp: &Path,
    mut on_progress: impl FnMut(retroarch::CoreProgress),
) -> Vec<CoreInstallResult> {
    known::RETROARCH_CORES
        .iter()
        .map(|core| {
            let result =
                retroarch::install_core(db, client, core.name, user_data, temp, &mut on_progress);
            CoreInstallResult {
                core: core.name.to_string(),
                ok: result.is_ok(),
                path: result.as_ref().ok().cloned(),
                reason: result.err(),
            }
        })
        .collect()
}
