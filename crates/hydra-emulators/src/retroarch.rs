//! RetroArch: the cores Hydra manages, the library stats and the RetroArch
//! actions (detect, set executable, cores dir, remove, ROM folders).
//!
//! The ROM import lives in retroarch_import.rs, downloading RetroArch itself
//! in retroarch_install.rs.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use hydra_db::{Db, keys};
use serde_json::Value;

use crate::config::{self, RetroArchConfig, RetroArchCoreState, RomFolder};
use crate::detect::{self, DetectOptions};
use crate::known::{self, RETROARCH_CORES};

const BUILDBOT_BASE: &str = "https://buildbot.libretro.com";

/// <userData>/retroarch
pub fn managed_dir(user_data: &Path) -> PathBuf {
    user_data.join("retroarch")
}

pub fn managed_cores_dir(user_data: &Path) -> PathBuf {
    managed_dir(user_data).join("cores")
}

pub fn resolve_cores_dir(cores_dir: Option<&str>, user_data: &Path) -> PathBuf {
    cores_dir
        .map(PathBuf::from)
        .unwrap_or_else(|| managed_cores_dir(user_data))
}

fn library_extension() -> &'static str {
    if cfg!(windows) {
        "dll"
    } else if cfg!(target_os = "macos") {
        "dylib"
    } else {
        "so"
    }
}

pub fn core_library_file_name(core: &str) -> String {
    let buildbot = RETROARCH_CORES
        .iter()
        .find(|c| c.name == core)
        .map(|c| c.buildbot_name)
        .unwrap_or(core);
    format!("{buildbot}_libretro.{}", library_extension())
}

pub fn core_download_url(core: &str) -> Option<String> {
    let platform = if cfg!(windows) {
        (!cfg!(target_arch = "aarch64")).then_some("windows/x86_64")
    } else if cfg!(target_os = "linux") {
        (!cfg!(target_arch = "aarch64")).then_some("linux/x86_64")
    } else if cfg!(target_os = "macos") {
        Some(if cfg!(target_arch = "aarch64") {
            "apple/osx/arm64"
        } else {
            "apple/osx/x86_64"
        })
    } else {
        None
    }?;
    Some(format!(
        "{BUILDBOT_BASE}/nightly/{platform}/latest/{}.zip",
        core_library_file_name(core)
    ))
}

/// The cores found in a folder.
pub fn cores_state_for_dir(
    cores_dir: Option<&str>,
    current: &BTreeMap<String, RetroArchCoreState>,
    user_data: &Path,
) -> BTreeMap<String, RetroArchCoreState> {
    let dir = resolve_cores_dir(cores_dir, user_data);
    let mut cores = current.clone();
    for core in &RETROARCH_CORES {
        let library = dir.join(core_library_file_name(core.name));
        let library = library
            .exists()
            .then(|| library.to_string_lossy().into_owned());
        let previous = current.get(core.name);
        if library.is_some() && previous.and_then(|p| p.path.clone()) == library {
            continue;
        }
        cores.insert(
            core.name.to_string(),
            RetroArchCoreState {
                name: core.name.to_string(),
                installed: library.is_some(),
                version: None,
                installed_at: library.as_ref().map(|_| config::now_ms()),
                path: library,
            },
        );
    }
    cores
}

/// The RetroArch config: cores whose files went away are reset.
pub fn get_config(db: &Db) -> RetroArchConfig {
    let config = config::get_retroarch_config(db);
    let stale = |c: &RetroArchCoreState| {
        c.installed && c.path.as_deref().is_none_or(|p| !Path::new(p).exists())
    };
    if !config.cores.values().any(stale) {
        return config;
    }
    config::update_retroarch_config(db, |mut current| {
        for core in current.cores.values_mut() {
            if stale(core) {
                *core = RetroArchCoreState {
                    name: core.name.clone(),
                    ..Default::default()
                };
            }
        }
        current
    })
}

fn auto_cores_dir(
    mut next: RetroArchConfig,
    current: &RetroArchConfig,
    executable: &str,
    user_data: &Path,
) -> RetroArchConfig {
    if current.cores_dir.is_none()
        && !current.any_core_installed()
        && let Some(dir) = detect::detect_retroarch_cores_dir(executable)
    {
        next.cores = cores_state_for_dir(Some(&dir), &current.cores, user_data);
        next.cores_dir = Some(dir);
    }
    next
}

/// Detects RetroArch and saves what it finds.
pub fn detect_and_save(
    db: &Db,
    include_drive_roots: bool,
    downloads: Option<&Path>,
    user_data: &Path,
) -> RetroArchConfig {
    let options = DetectOptions {
        resolve_version: true,
        include_drive_roots,
        download_directories: Vec::new(),
    };
    let Some(found) = detect::detect_retroarch(&options, downloads, user_data) else {
        return get_config(db);
    };
    config::update_retroarch_config(db, |current| {
        let next = RetroArchConfig {
            executable_path: Some(found.executable_path.clone()),
            detected_version: found.detected_version.clone(),
            detected_at: Some(config::now_ms()),
            ..current.clone()
        };
        auto_cores_dir(next, &current, &found.executable_path, user_data)
    })
}

/// None when the file isn't RetroArch.
pub fn set_executable(
    db: &Db,
    executable: Option<&str>,
    user_data: &Path,
) -> Option<RetroArchConfig> {
    let resolved =
        executable.map(|e| detect::find_mac_app_bundle_root(e).unwrap_or_else(|| e.to_string()));
    if let Some(path) = &resolved
        && (!detect::is_valid_executable(path) || !detect::is_likely_retroarch(path))
    {
        return None;
    }
    let version = resolved
        .as_deref()
        .and_then(|p| detect::emulator_version(p, &known::RETROARCH));
    let saved = config::update_retroarch_config(db, |current| {
        let next = RetroArchConfig {
            executable_path: resolved.clone(),
            detected_version: version.clone(),
            detected_at: resolved.as_ref().map(|_| config::now_ms()),
            ..current.clone()
        };
        match &resolved {
            Some(path) => auto_cores_dir(next, &current, path, user_data),
            None => next,
        }
    });
    if resolved.is_some() {
        crate::ra_credentials::sync(
            db,
            crate::ra_credentials::Only::One(crate::ra_credentials::Emulator::RetroArch),
        );
    }
    Some(saved)
}

pub fn set_cores_dir(db: &Db, cores_dir: Option<&str>, user_data: &Path) -> RetroArchConfig {
    config::update_retroarch_config(db, |current| RetroArchConfig {
        cores: cores_state_for_dir(cores_dir, &current.cores, user_data),
        cores_dir: cores_dir.map(str::to_string),
        ..current
    })
}

/// Removes RetroArch (the games are removed by the caller).
pub fn remove(db: &Db) -> RetroArchConfig {
    config::update_retroarch_config(db, |current| RetroArchConfig {
        executable_path: None,
        detected_version: None,
        detected_at: None,
        rom_folders: Vec::new(),
        per_platform_counts: known::RETROARCH_PLATFORMS
            .iter()
            .map(|p| (p.to_string(), 0.0))
            .collect(),
        last_scan_at: None,
        total_files: 0.0,
        total_size_bytes: 0.0,
        ..current
    })
}

pub fn add_rom_folder(db: &Db, path: &str, scan_subfolders: bool) -> RetroArchConfig {
    config::update_retroarch_config(db, |mut current| {
        if !current.rom_folders.iter().any(|f| f.path == path) {
            current.rom_folders.push(RomFolder {
                id: uuid::Uuid::new_v4().to_string(),
                path: path.to_string(),
                scan_subfolders,
                ..Default::default()
            });
        }
        current
    })
}

pub fn toggle_subfolders(db: &Db, id: &str, scan_subfolders: bool) -> RetroArchConfig {
    config::update_retroarch_config(db, |mut current| {
        for folder in current.rom_folders.iter_mut().filter(|f| f.id == id) {
            folder.scan_subfolders = scan_subfolders;
        }
        current
    })
}

/// Its games lose the discs no other folder covers.
pub fn remove_rom_folder(db: &Db, id: &str) -> RetroArchConfig {
    let before = config::get_retroarch_config(db);
    config::update_retroarch_config(db, |mut current| {
        current.rom_folders.retain(|f| f.id != id);
        config::recompute_retroarch_totals(current)
    });
    if let Some(removed) = before.rom_folders.iter().find(|f| f.id == id) {
        let remaining: Vec<String> = before
            .rom_folders
            .iter()
            .filter(|f| f.id != id)
            .map(|f| f.path.clone())
            .collect();
        crate::retroarch_import::reconcile_removed_folder(db, &removed.path, &remaining);
    }
    crate::retroarch_import::recompute_platform_counts(db);
    config::get_retroarch_config(db)
}

pub fn change_rom_folder(db: &Db, id: &str, path: &str) -> RetroArchConfig {
    let previous = config::get_retroarch_config(db)
        .rom_folders
        .into_iter()
        .find(|f| f.id == id);
    let next = change_rom_folder_config(db, id, path);
    let changed = next
        .rom_folders
        .iter()
        .any(|f| f.id == id && f.path == path);
    match previous {
        Some(previous) if changed && previous.path != path => {
            let paths: Vec<String> = next.rom_folders.iter().map(|f| f.path.clone()).collect();
            crate::retroarch_import::reconcile_removed_folder(db, &previous.path, &paths);
            crate::retroarch_import::recompute_platform_counts(db);
            config::get_retroarch_config(db)
        }
        _ => next,
    }
}

fn change_rom_folder_config(db: &Db, id: &str, path: &str) -> RetroArchConfig {
    config::update_retroarch_config(db, |mut current| {
        if current
            .rom_folders
            .iter()
            .any(|f| f.path == path && f.id != id)
        {
            return current;
        }
        for folder in current.rom_folders.iter_mut().filter(|f| f.id == id) {
            folder.path = path.to_string();
            folder.file_count = 0.0;
            folder.size_bytes = 0.0;
            folder.last_scan_at = None;
        }
        config::recompute_retroarch_totals(current)
    })
}

/// The library stats, rebuilt and saved.
pub fn refresh_library_stats(db: &Db) -> RetroArchConfig {
    let current = config::get_retroarch_config(db);
    if current.rom_folders.is_empty() {
        return current;
    }
    let games = db.values::<Value>(keys::GAMES).unwrap_or_default();
    let mut counts: BTreeMap<String, f64> = known::RETROARCH_PLATFORMS
        .iter()
        .map(|p| (p.to_string(), 0.0))
        .collect();
    let mut rollups: Vec<(String, f64, f64)> = current
        .rom_folders
        .iter()
        .map(|f| (f.path.clone(), 0.0, 0.0))
        .collect();
    for game in &games {
        if game.get("isDeleted").and_then(Value::as_bool) == Some(true)
            || game.get("shop").and_then(Value::as_str) != Some("launchbox")
        {
            continue;
        }
        let Some(platform) =
            known::platform_to_retroarch_platform(game.get("platform").and_then(Value::as_str))
        else {
            continue;
        };
        let discs: Vec<&str> = game
            .get("discs")
            .and_then(Value::as_array)
            .map(|d| {
                d.iter()
                    .filter_map(|d| d.get("path").and_then(Value::as_str))
                    .collect()
            })
            .unwrap_or_default();
        let Some(folder) = current
            .rom_folders
            .iter()
            .find(|f| discs.iter().any(|d| crate::import::is_within(d, &f.path)))
        else {
            continue;
        };
        *counts.entry(platform.to_string()).or_default() += 1.0;
        if let Some(rollup) = rollups.iter_mut().find(|r| r.0 == folder.path) {
            rollup.1 += 1.0;
            rollup.2 += game
                .get("romSizeBytes")
                .and_then(Value::as_f64)
                .unwrap_or(0.0);
        }
    }
    config::update_retroarch_config(db, |mut current| {
        current.per_platform_counts = counts;
        for folder in current.rom_folders.iter_mut() {
            if let Some(r) = rollups.iter().find(|r| r.0 == folder.path) {
                folder.file_count = r.1;
                folder.size_bytes = r.2;
            }
        }
        config::recompute_retroarch_totals(current)
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct CoreProgress {
    pub core: String,
    /// "downloading", "extracting", "done" or "error".
    pub phase: &'static str,
    pub loaded: u64,
    pub total: Option<u64>,
    pub reason: Option<&'static str>,
}

/// Stream to `dest`, reporting bytes; the Last-Modified header.
pub fn download_to_file(
    client: &reqwest::blocking::Client,
    url: &str,
    dest: &Path,
    mut on_progress: impl FnMut(u64, Option<u64>),
) -> Result<Option<String>, String> {
    let mut response = client
        .get(url)
        .header("User-Agent", "HydraLauncher")
        .send()
        .map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status()));
    }
    let total = response.content_length();
    let last_modified = response
        .headers()
        .get("last-modified")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut file = fs::File::create(dest).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; 64 * 1024];
    let mut loaded = 0u64;
    loop {
        let read = response.read(&mut buf).map_err(|e| e.to_string())?;
        if read == 0 {
            break;
        }
        file.write_all(&buf[..read]).map_err(|e| e.to_string())?;
        loaded += read as u64;
        on_progress(loaded, total);
    }
    file.flush().map_err(|e| e.to_string())?;
    Ok(last_modified)
}

/// From the libretro buildbot into the cores folder.
pub fn install_core(
    db: &Db,
    client: &reqwest::blocking::Client,
    core: &str,
    user_data: &Path,
    temp: &Path,
    mut on_progress: impl FnMut(CoreProgress),
) -> Result<String, &'static str> {
    let mut progress = |phase, loaded, total, reason| {
        on_progress(CoreProgress {
            core: core.to_string(),
            phase,
            loaded,
            total,
            reason,
        })
    };
    if !RETROARCH_CORES.iter().any(|c| c.name == core) {
        return Err("invalid_core");
    }
    let Some(url) = core_download_url(core) else {
        progress("error", 0, None, Some("unsupported_platform"));
        return Err("unsupported_platform");
    };
    let library = core_library_file_name(core);
    let archive = temp.join(format!("{library}.zip"));
    let staging = temp.join(format!("retroarch-core-{core}-staging"));
    let config = config::get_retroarch_config(db);
    let cores_dir = resolve_cores_dir(config.cores_dir.as_deref(), user_data);
    let target = cores_dir.join(&library);
    progress("downloading", 0, None, None);
    let result = (|| {
        let last_modified = download_to_file(client, &url, &archive, |loaded, total| {
            progress("downloading", loaded, total, None)
        })
        .map_err(|_| "install_failed")?;
        progress("extracting", 0, None, None);
        let _ = fs::remove_dir_all(&staging);
        fs::create_dir_all(&staging).map_err(|_| "install_failed")?;
        hydra_archive::seven_zip::extract(&archive, &staging, &[], &|_| {})
            .map_err(|_| "install_failed")?;
        let _ = fs::remove_file(&archive);
        let staged = staging.join(&library);
        if !staged.exists() {
            return Err("extract_failed");
        }
        // Replace the library, keeping the old one until the new one is in
        fs::create_dir_all(&cores_dir).map_err(|_| "install_failed")?;
        let backup = target.with_extension(format!("{}.old", library_extension()));
        let _ = fs::remove_file(&backup);
        if target.exists() {
            fs::rename(&target, &backup).map_err(|_| "install_failed")?;
        }
        if fs::rename(&staged, &target).is_err() && fs::copy(&staged, &target).is_err() {
            let _ = fs::rename(&backup, &target);
            return Err("install_failed");
        }
        let _ = fs::remove_file(&backup);
        let path = target.to_string_lossy().into_owned();
        config::update_retroarch_config(db, |mut current| {
            current.cores.insert(
                core.to_string(),
                RetroArchCoreState {
                    name: core.to_string(),
                    installed: true,
                    version: last_modified.clone(),
                    path: Some(path.clone()),
                    installed_at: Some(config::now_ms()),
                },
            );
            current
        });
        Ok(path)
    })();
    let _ = fs::remove_file(&archive);
    let _ = fs::remove_dir_all(&staging);
    match &result {
        Ok(_) => progress("done", 0, None, None),
        Err(reason) => {
            log::error!("Failed to install RetroArch core {core}: {reason}");
            progress("error", 0, None, Some(reason))
        }
    }
    result
}
