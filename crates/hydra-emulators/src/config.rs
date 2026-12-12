//! The `emulators` (one EmulatorConfig per system) and `retroarch`
//! ("config") sublevels.
//!
//! Numbers are f64 (the Electron app's records store `0.0` as often as
//! `0`), and fields this module doesn't know about are kept.

use std::collections::BTreeMap;

use hydra_db::{Db, keys};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::known::{self, RETROARCH_CORES, RETROARCH_PLATFORMS};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RomFolder {
    pub id: String,
    pub path: String,
    #[serde(default)]
    pub scan_subfolders: bool,
    #[serde(default)]
    pub file_count: f64,
    #[serde(default)]
    pub size_bytes: f64,
    #[serde(default)]
    pub last_scan_at: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmulatorConfig {
    pub system: String,
    pub binary: String,
    #[serde(default)]
    pub executable_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rpcs3_config_root: Option<Option<String>>,
    /// The shadPS4 data folder picked for cloud saves (`shadps4DataDir`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadps4_data_dir: Option<Option<String>>,
    #[serde(default)]
    pub detected_version: Option<String>,
    #[serde(default)]
    pub detected_at: Option<f64>,
    #[serde(default)]
    pub bios_path: Option<String>,
    #[serde(default)]
    pub rom_folders: Vec<RomFolder>,
    #[serde(default)]
    pub last_scan_at: Option<f64>,
    #[serde(default)]
    pub total_files: f64,
    #[serde(default)]
    pub total_size_bytes: f64,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl EmulatorConfig {
    pub fn empty(system: &str) -> EmulatorConfig {
        EmulatorConfig {
            system: system.to_string(),
            binary: known::known_binary(system)
                .map(|b| b.binary)
                .unwrap_or_default()
                .to_string(),
            ..Default::default()
        }
    }

    pub fn executable(&self) -> Option<&str> {
        self.executable_path.as_deref().filter(|p| !p.is_empty())
    }
}

/// The current time in milliseconds since the Unix epoch.
pub fn now_ms() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as f64)
        .unwrap_or_default()
}

/// The stored config, or an empty one; an unconfigured system borrows the
/// executable of a sibling that shares its binary.
pub fn get_emulator_config(db: &Db, system: &str) -> EmulatorConfig {
    let config: EmulatorConfig = db
        .get_in(keys::EMULATORS, system)
        .unwrap_or_else(|| EmulatorConfig::empty(system));
    if config.executable().is_some() {
        return config;
    }
    for sibling in known::systems_for_binary(&config.binary) {
        if sibling == system {
            continue;
        }
        let Some(sibling_config) = db.get_in::<EmulatorConfig>(keys::EMULATORS, sibling) else {
            continue;
        };
        if sibling_config.executable().is_none() {
            continue;
        }
        return EmulatorConfig {
            executable_path: sibling_config.executable_path,
            detected_version: sibling_config.detected_version,
            detected_at: sibling_config.detected_at,
            ..config
        };
    }
    config
}

pub fn get_all_emulator_configs(db: &Db) -> BTreeMap<String, EmulatorConfig> {
    known::SYSTEMS
        .iter()
        .map(|s| (s.to_string(), get_emulator_config(db, s)))
        .collect()
}

/// Stores the config, and its executable for the sibling systems that
/// share its binary; a new PS3 or PS4 executable forgets the save location
/// picked for the old one.
pub fn set_emulator_config(db: &Db, config: EmulatorConfig) -> EmulatorConfig {
    let mut next = config;
    if next.system == "ps3" || next.system == "ps4" {
        let stored: Option<EmulatorConfig> = db.get_in(keys::EMULATORS, &next.system);
        if stored.and_then(|s| s.executable_path) != next.executable_path {
            if next.system == "ps3" {
                next.rpcs3_config_root = Some(None);
            } else {
                next.shadps4_data_dir = Some(None);
            }
        }
    }
    let _ = db.put_in(keys::EMULATORS, &next.system, &next);
    for sibling in known::systems_for_binary(&next.binary) {
        if sibling == next.system {
            continue;
        }
        let mut sibling_config: EmulatorConfig = db
            .get_in(keys::EMULATORS, sibling)
            .unwrap_or_else(|| EmulatorConfig::empty(sibling));
        sibling_config.executable_path = next.executable_path.clone();
        sibling_config.detected_version = next.detected_version.clone();
        sibling_config.detected_at = next.detected_at;
        let _ = db.put_in(keys::EMULATORS, sibling, &sibling_config);
    }
    next
}

pub fn update_emulator_config(
    db: &Db,
    system: &str,
    patch: impl FnOnce(EmulatorConfig) -> EmulatorConfig,
) -> EmulatorConfig {
    let current = get_emulator_config(db, system);
    set_emulator_config(db, patch(current))
}

fn totals(folders: &[RomFolder]) -> (f64, f64, Option<f64>) {
    let files = folders.iter().map(|f| f.file_count).sum();
    let size = folders.iter().map(|f| f.size_bytes).sum();
    let last = folders
        .iter()
        .filter_map(|f| f.last_scan_at)
        .fold(None, |acc: Option<f64>, t| {
            Some(acc.map_or(t, |a| a.max(t)))
        });
    (files, size, last)
}

pub fn recompute_totals(mut config: EmulatorConfig) -> EmulatorConfig {
    let (files, size, last) = totals(&config.rom_folders);
    config.total_files = files;
    config.total_size_bytes = size;
    config.last_scan_at = last;
    config
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RetroArchCoreState {
    pub name: String,
    #[serde(default)]
    pub installed: bool,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub installed_at: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RetroArchConfig {
    #[serde(default)]
    pub executable_path: Option<String>,
    #[serde(default)]
    pub detected_version: Option<String>,
    #[serde(default)]
    pub detected_at: Option<f64>,
    #[serde(default)]
    pub cores_dir: Option<String>,
    #[serde(default)]
    pub cores: BTreeMap<String, RetroArchCoreState>,
    #[serde(default)]
    pub rom_folders: Vec<RomFolder>,
    #[serde(default)]
    pub per_platform_counts: BTreeMap<String, f64>,
    #[serde(default)]
    pub total_files: f64,
    #[serde(default)]
    pub total_size_bytes: f64,
    #[serde(default)]
    pub last_scan_at: Option<f64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl RetroArchConfig {
    pub fn executable(&self) -> Option<&str> {
        self.executable_path.as_deref().filter(|p| !p.is_empty())
    }

    /// Fill in the cores and platform counts.
    fn with_defaults(mut self) -> RetroArchConfig {
        for core in &RETROARCH_CORES {
            self.cores
                .entry(core.name.to_string())
                .or_insert_with(|| RetroArchCoreState {
                    name: core.name.to_string(),
                    ..Default::default()
                });
        }
        for platform in RETROARCH_PLATFORMS {
            self.per_platform_counts
                .entry(platform.to_string())
                .or_insert(0.0);
        }
        self
    }

    pub fn any_core_installed(&self) -> bool {
        self.cores.values().any(|c| c.installed)
    }
}

const RETROARCH_KEY: &str = "config";

pub fn get_retroarch_config(db: &Db) -> RetroArchConfig {
    db.get_in::<RetroArchConfig>(keys::RETROARCH, RETROARCH_KEY)
        .unwrap_or_default()
        .with_defaults()
}

fn clear_folder_scans(folders: &mut [RomFolder]) {
    for folder in folders {
        folder.file_count = 0.0;
        folder.size_bytes = 0.0;
        folder.last_scan_at = None;
    }
}

/// On sign-out: the stored configs keep their folders, executables and
/// settings; the scan counts, sizes and times (the old account's library)
/// go.
pub fn reset_scan_data(db: &Db) {
    for system in known::SYSTEMS {
        let Some(mut config) = db.get_in::<EmulatorConfig>(keys::EMULATORS, system) else {
            continue;
        };
        clear_folder_scans(&mut config.rom_folders);
        config.total_files = 0.0;
        config.total_size_bytes = 0.0;
        config.last_scan_at = None;
        let _ = db.put_in(keys::EMULATORS, system, &config);
    }
    if let Some(mut config) = db.get_in::<RetroArchConfig>(keys::RETROARCH, RETROARCH_KEY) {
        clear_folder_scans(&mut config.rom_folders);
        // every platform's count back to zero
        config.per_platform_counts = known::RETROARCH_PLATFORMS
            .iter()
            .map(|p| (p.to_string(), 0.0))
            .collect();
        config.total_files = 0.0;
        config.total_size_bytes = 0.0;
        config.last_scan_at = None;
        let _ = db.put_in(keys::RETROARCH, RETROARCH_KEY, &config);
    }
}

pub fn set_retroarch_config(db: &Db, config: RetroArchConfig) -> RetroArchConfig {
    let _ = db.put_in(keys::RETROARCH, RETROARCH_KEY, &config);
    config
}

pub fn update_retroarch_config(
    db: &Db,
    patch: impl FnOnce(RetroArchConfig) -> RetroArchConfig,
) -> RetroArchConfig {
    let current = get_retroarch_config(db);
    set_retroarch_config(db, patch(current))
}

pub fn recompute_retroarch_totals(mut config: RetroArchConfig) -> RetroArchConfig {
    let (files, size, last) = totals(&config.rom_folders);
    config.total_files = files;
    config.total_size_bytes = size;
    config.last_scan_at = last;
    config
}
