//! BIOS and firmware detection, and the emulators' playtime files.
//!
//! Hydra never bundles or downloads BIOS files; it only checks whether the
//! user has provided one: an explicit folder wins, then the emulator's
//! `<dataroot>/bios`, then a portable `<dirname(exe)>/bios`.

use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use crate::paths;

fn read_ini_dir(ini: &Path, section: &str, key: &str, root: &Path) -> Option<PathBuf> {
    let content = fs::read_to_string(ini).ok()?;
    let mut in_section = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_section = trimmed[1..trimmed.len() - 1].to_lowercase() == section;
            continue;
        }
        if !in_section {
            continue;
        }
        // `Key = value`, the key matched case-insensitively
        let Some(eq) = line.find('=') else { continue };
        if !line[..eq].trim().eq_ignore_ascii_case(key) {
            continue;
        }
        let value = line[eq + 1..].trim();
        if value.is_empty() {
            return None;
        }
        let path = Path::new(value);
        let path = if path.is_absolute() {
            path.to_path_buf()
        } else {
            root.join(path)
        };
        return Some(resolve(&path));
    }
    None
}

fn resolve(path: &Path) -> PathBuf {
    if !path.components().any(|part| part == Component::ParentDir) {
        return path.to_path_buf();
    }
    match fs::canonicalize(path) {
        Ok(real) => without_verbatim_prefix(real),
        Err(_) => normalize(path),
    }
}

#[cfg(windows)]
fn without_verbatim_prefix(path: PathBuf) -> PathBuf {
    use std::ffi::OsString;
    use std::path::Prefix;

    let mut parts = path.components();
    let Some(Component::Prefix(prefix)) = parts.next() else {
        return path;
    };
    let mut drive_or_share = match prefix.kind() {
        Prefix::VerbatimDisk(drive) => OsString::from(format!("{}:\\", char::from(drive))),
        Prefix::VerbatimUNC(server, share) => {
            let mut unc = OsString::from(r"\\");
            unc.push(server);
            unc.push(r"\");
            unc.push(share);
            unc.push(r"\");
            unc
        }
        _ => return path,
    };
    if parts.next() != Some(Component::RootDir) {
        return path;
    }
    drive_or_share.push(parts.as_path());
    PathBuf::from(drive_or_share)
}

#[cfg(not(windows))]
fn without_verbatim_prefix(path: PathBuf) -> PathBuf {
    path
}

fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(out.components().next_back(), Some(Component::Normal(_))) {
                    out.pop();
                } else if !out.has_root() {
                    out.push(component);
                }
            }
            other => out.push(other),
        }
    }
    out
}

fn unique_existing(dirs: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for dir in dirs {
        if !out.contains(&dir) {
            out.push(dir);
        }
    }
    out.into_iter().filter(|d| d.exists()).collect()
}

pub fn ps1_bios_dirs(executable_path: Option<&str>, manual: Option<&str>) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = manual
        .map(|path| resolve(Path::new(path)))
        .into_iter()
        .collect();
    let candidates = paths::duckstation_config_candidates();
    for ini in candidates.iter().filter(|c| c.exists()) {
        let root = ini.parent().unwrap_or(Path::new(""));
        if let Some(dir) = read_ini_dir(ini, "bios", "SearchDirectory", root) {
            dirs.push(dir);
        }
    }
    for candidate in &candidates {
        dirs.push(candidate.parent().unwrap_or(Path::new("")).join("bios"));
    }
    if let Some(exe) = executable_path {
        dirs.push(
            Path::new(exe)
                .parent()
                .unwrap_or(Path::new(""))
                .join("bios"),
        );
    }
    unique_existing(dirs)
}

pub fn ps2_bios_dirs(executable_path: Option<&str>, manual: Option<&str>) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = manual
        .map(|path| resolve(Path::new(path)))
        .into_iter()
        .collect();
    let candidates = paths::pcsx2_config_candidates(executable_path);
    let data_root = |ini: &Path| {
        ini.parent()
            .and_then(Path::parent)
            .unwrap_or(Path::new(""))
            .to_path_buf()
    };
    for ini in candidates.iter().rev().filter(|c| c.exists()) {
        if let Some(dir) = read_ini_dir(ini, "folders", "Bios", &data_root(ini)) {
            dirs.push(dir);
        }
    }
    for candidate in &candidates {
        dirs.push(data_root(candidate).join("bios"));
    }
    unique_existing(dirs)
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

fn looks_like_bios(path: &Path, system: &str) -> bool {
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    let length = if system == "ps2" { 0x80000 } else { 0x10000 };
    let mut head = Vec::with_capacity(length);
    if file
        .by_ref()
        .take(length as u64)
        .read_to_end(&mut head)
        .is_err()
    {
        return false;
    }
    if system == "ps1" {
        return contains(&head, b"Sony Computer Entertainment");
    }
    contains(&head, b"RESET") && contains(&head, b"ROMVER")
}

/// A file inside the size band with the console's signature.
fn has_plausible_bios(dir: &Path, system: &str) -> bool {
    let (min, max) = if system == "ps2" {
        (4 * 1024 * 1024, 8 * 1024 * 1024)
    } else {
        (256 * 1024, 16 * 1024 * 1024)
    };
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let Ok(meta) = fs::metadata(entry.path()) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let size = meta.len();
        if size < min || size > max {
            continue;
        }
        if looks_like_bios(&entry.path(), system) {
            return true;
        }
    }
    false
}

pub fn installed_bios_dir(
    system: &str,
    executable_path: Option<&str>,
    manual: Option<&str>,
) -> Option<String> {
    let dirs = match system {
        "ps1" => ps1_bios_dirs(executable_path, manual),
        "ps2" => ps2_bios_dirs(executable_path, manual),
        _ => return None,
    };
    dirs.into_iter()
        .find(|d| has_plausible_bios(d, system))
        .map(|d| d.to_string_lossy().into_owned())
}

pub fn is_bios_installed(
    system: &str,
    executable_path: Option<&str>,
    manual: Option<&str>,
) -> bool {
    match system {
        "ps1" | "ps2" => installed_bios_dir(system, executable_path, manual).is_some(),
        _ => true,
    }
}

fn firmware_search_dirs(executable_path: Option<&str>) -> Vec<PathBuf> {
    let home = paths::home();
    let mut dirs = if cfg!(windows) {
        vec![paths::app_data().join("rpcs3").join("dev_flash")]
    } else {
        vec![
            home.join(".config").join("rpcs3").join("dev_flash"),
            home.join(".var")
                .join("app")
                .join("net.rpcs3.RPCS3")
                .join("config")
                .join("rpcs3")
                .join("dev_flash"),
        ]
    };
    if let Some(exe) = executable_path {
        dirs.push(
            Path::new(exe)
                .parent()
                .unwrap_or(Path::new(""))
                .join("dev_flash"),
        );
    }
    dirs
}

/// A dev_flash with something in sys/external.
pub fn ps3_firmware_dir(executable_path: Option<&str>) -> Option<String> {
    firmware_search_dirs(executable_path)
        .into_iter()
        .find(|dir| {
            fs::read_dir(dir.join("sys").join("external"))
                .is_ok_and(|mut entries| entries.next().is_some())
        })
        .map(|d| d.to_string_lossy().into_owned())
}

pub fn is_ps3_firmware_installed(executable_path: Option<&str>) -> bool {
    ps3_firmware_dir(executable_path).is_some()
}

/// shadPS4's `sys_modules_dir` setting, else `<user>/sys_modules`. Always a
/// folder: the setup step shows it even when it holds nothing yet.
pub fn ps4_sys_modules_dir(executable_path: Option<&str>) -> PathBuf {
    crate::shadps4::read_configured_directory(executable_path, "sys_modules_dir")
        .unwrap_or_else(|| crate::shadps4::resolve_user_dir(executable_path).join("sys_modules"))
}

/// A `.sprx` module in the folder.
fn has_ps4_sys_modules(dir: &Path) -> bool {
    fs::read_dir(dir).is_ok_and(|entries| {
        entries.flatten().any(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .to_lowercase()
                .ends_with(".sprx")
        })
    })
}

/// PS3's firmware (RPCS3), PS4's firmware modules (shadPS4, optional:
/// games run without them); (installed, folder).
pub fn firmware_status(system: &str, executable_path: Option<&str>) -> (bool, Option<String>) {
    match system {
        "ps3" => {
            let dir = ps3_firmware_dir(executable_path);
            (dir.is_some(), dir)
        }
        "ps4" => {
            let dir = ps4_sys_modules_dir(executable_path);
            (
                has_ps4_sys_modules(&dir),
                Some(dir.to_string_lossy().into_owned()),
            )
        }
        _ => (false, None),
    }
}

// ---- playtime files

pub fn playtime_file(system: &str, executable_path: &str) -> Option<PathBuf> {
    match system {
        "ps1" => paths::find_existing(&paths::duckstation_config_candidates())
            .map(|cfg| cfg.with_file_name("playtime.dat")),
        "ps2" => paths::find_existing(&paths::pcsx2_config_candidates(Some(executable_path)))
            .map(|cfg| cfg.with_file_name("playtime.dat")),
        "ps3" => paths::find_existing(&paths::rpcs3_gui_configs_candidates(Some(executable_path))),
        _ => None,
    }
}

fn normalize_playtime_key(key: &str) -> String {
    key.to_uppercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect()
}

/// playtime.dat's "SKU seconds ..." lines.
pub fn parse_playtime_dat(content: &str, sku: &str) -> Option<f64> {
    let mut found = None;
    for line in content.lines() {
        let mut parts = line.split_whitespace();
        let (Some(key), Some(seconds)) = (parts.next(), parts.next()) else {
            continue;
        };
        if key == sku
            && let Some(value) = parse_int_prefix(seconds)
        {
            found = Some(value as f64);
        }
    }
    found
}

/// The leading digits (with a sign) as a number.
fn parse_int_prefix(text: &str) -> Option<i64> {
    let text = text.trim_start();
    let (sign, rest) = match text.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, text.strip_prefix('+').unwrap_or(text)),
    };
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<i64>().ok().map(|v| v * sign)
}

/// RPCS3's [Playtime] section, in milliseconds.
pub fn parse_persistent_settings(content: &str, sku: &str) -> Option<f64> {
    let wanted = normalize_playtime_key(sku);
    let mut in_playtime = false;
    let mut found = None;
    for raw in content.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_playtime = &line[1..line.len() - 1] == "Playtime";
            continue;
        }
        if !in_playtime {
            continue;
        }
        let Some(eq) = line.find('=') else { continue };
        if normalize_playtime_key(line[..eq].trim()) != wanted {
            continue;
        }
        if let Some(ms) = parse_int_prefix(line[eq + 1..].trim()) {
            found = Some(ms as f64 / 1000.0);
        }
    }
    found
}

pub fn read_playtime_seconds(system: &str, executable_path: &str, sku: &str) -> Option<f64> {
    let file = playtime_file(system, executable_path)?;
    let content = fs::read_to_string(file).ok()?;
    if system == "ps3" {
        parse_persistent_settings(&content, sku)
    } else {
        parse_playtime_dat(&content, sku)
    }
}
