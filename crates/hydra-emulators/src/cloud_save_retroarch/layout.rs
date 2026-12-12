//! Where RetroArch keeps a ROM's saves: its save configuration, the files
//! a ROM saves as and the locations two ROMs share.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use hydra_cloud_save::emulator::{canonical_target_key, resolve};

pub type SaveConfig = BTreeMap<String, String>;

/// `key = value` lines; a quoted value is kept as is, an unquoted one stops
/// at ` #`.
pub fn parse_config(content: &str) -> SaveConfig {
    let mut values = SaveConfig::new();
    for line in content.lines() {
        let line = line.trim_start();
        let key_len = line
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
            .count();
        if key_len == 0 {
            continue;
        }
        let (key, rest) = line.split_at(key_len);
        let Some(raw) = rest.trim_start().strip_prefix('=') else {
            continue;
        };
        let raw = raw.trim();
        let value = if raw.len() >= 2 && raw.starts_with('"') && raw.ends_with('"') {
            raw[1..raw.len() - 1].to_string()
        } else {
            // up to the first `#` after whitespace, trimmed
            let mut end = raw.len();
            let bytes = raw.as_bytes();
            for (i, b) in bytes.iter().enumerate() {
                if *b == b'#' && i > 0 && bytes[i - 1].is_ascii_whitespace() {
                    end = i;
                    break;
                }
            }
            raw[..end].trim().to_string()
        };
        values.insert(key.to_string(), value);
    }
    values
}

fn enabled(value: Option<&String>, default: bool) -> bool {
    value.map_or(default, |v| v.eq_ignore_ascii_case("true"))
}

fn parent(path: &Path) -> PathBuf {
    path.parent().map(Path::to_path_buf).unwrap_or_default()
}

pub fn resolve_configured_path(value: &str, config_path: &Path, home: &Path) -> PathBuf {
    if let Some(rest) = value
        .strip_prefix(":/")
        .or_else(|| value.strip_prefix(":\\"))
    {
        return resolve(&parent(config_path).join(rest));
    }
    if value == "~" {
        return home.to_path_buf();
    }
    if let Some(rest) = value
        .strip_prefix("~/")
        .or_else(|| value.strip_prefix("~\\"))
    {
        return resolve(&home.join(rest));
    }
    let path = Path::new(value);
    if path.is_absolute() {
        resolve(path)
    } else {
        resolve(&parent(config_path).join(path))
    }
}

pub fn override_directory(values: &SaveConfig, config_path: &Path, home: &Path) -> PathBuf {
    match values.get("rgui_config_directory") {
        Some(dir) if dir != "default" => resolve_configured_path(dir, config_path, home),
        _ => {
            let folder = parent(config_path);
            let is_config = folder
                .file_name()
                .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("config"));
            if is_config {
                folder
            } else {
                folder.join("config")
            }
        }
    }
}

pub fn should_load_overrides(values: &SaveConfig) -> bool {
    !values
        .get("auto_overrides_enable")
        .is_some_and(|v| v.eq_ignore_ascii_case("false"))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Save,
    State,
}

pub fn save_directory(
    values: &SaveConfig,
    config_path: &Path,
    home: &Path,
    rom_path: &Path,
    core_name: &str,
    kind: Kind,
) -> Option<PathBuf> {
    let content_dir = parent(rom_path);
    let (configured, in_content, by_content, by_core) = match kind {
        Kind::Save => (
            "savefile_directory",
            "savefiles_in_content_dir",
            "sort_savefiles_by_content_enable",
            "sort_savefiles_enable",
        ),
        Kind::State => (
            "savestate_directory",
            "savestates_in_content_dir",
            "sort_savestates_by_content_enable",
            "sort_savestates_enable",
        ),
    };
    let configured = values.get(configured).filter(|v| !v.is_empty());
    let in_content_dir = enabled(values.get(in_content), false);
    if !in_content_dir && configured.is_none_or(|c| c == "default") {
        return None;
    }
    let mut base = if in_content_dir {
        content_dir.clone()
    } else {
        resolve_configured_path(configured?, config_path, home)
    };
    if enabled(values.get(by_content), false) {
        if let Some(name) = content_dir.file_name() {
            base = base.join(name);
        }
    }
    if enabled(values.get(by_core), true) {
        base = base.join(core_name);
    }
    Some(base)
}

pub const SAVE_SUFFIXES: [&str; 7] = [".srm", ".rtc", ".sav", ".eep", ".sra", ".fla", ".mpk"];
pub const LEGACY_EXTRA_SUFFIXES: [&str; 4] = [".eep", ".sra", ".fla", ".mpk"];

pub fn battery_suffixes(platform: &str) -> &'static [&'static str] {
    if matches!(platform, "snes" | "gb" | "gbc") {
        &[".srm", ".rtc"]
    } else {
        &[".srm"]
    }
}

/// `.state`, `.state<n>` or `.state.auto`.
pub fn is_state_suffix(suffix: &str) -> bool {
    let Some(rest) = suffix.strip_prefix(".state") else {
        return false;
    };
    rest.is_empty() || rest == ".auto" || rest.bytes().all(|b| b.is_ascii_digit())
}

pub fn state_suffix<'a>(file_name: &'a str, stem: &str) -> Option<&'a str> {
    file_name.strip_prefix(stem).filter(|s| is_state_suffix(s))
}

pub fn logical_state_name(suffix: &str) -> Option<String> {
    is_state_suffix(suffix.strip_suffix(".png").unwrap_or(suffix)).then(|| format!("state{suffix}"))
}

pub fn logical_save_name(suffix: &str) -> Option<String> {
    SAVE_SUFFIXES
        .contains(&suffix)
        .then(|| format!("battery{suffix}"))
}

/// The file name without its extension.
pub fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn base_name(path: &Path) -> String {
    path.file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub fn save_stem(rom_path: &Path) -> String {
    stem(rom_path).to_lowercase()
}

pub fn physical_save_name(rom_path: &Path, logical_name: &str) -> Option<String> {
    if let Some(suffix) = logical_name.strip_prefix("battery") {
        let ok = suffix.starts_with('.')
            && suffix.len() > 1
            && suffix[1..]
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
        if ok && logical_save_name(suffix).is_some() {
            return Some(format!("{}{suffix}", stem(rom_path)));
        }
    }
    let suffix = logical_name.strip_prefix("state")?;
    is_state_suffix(suffix.strip_suffix(".png").unwrap_or(suffix))
        .then(|| format!("{}{suffix}", stem(rom_path)))
}

pub fn transfer_pak_save_name(rom_path: &Path) -> String {
    format!("{}.sav", base_name(rom_path))
}

pub fn logical_name_for_physical_file(
    rom_path: &Path,
    file_name: &str,
    platform: &str,
    state_partner_exists: bool,
    transfer_pak_companion_exists: bool,
) -> Option<String> {
    let stem = stem(rom_path);
    for suffix in battery_suffixes(platform) {
        if file_name == format!("{stem}{suffix}") {
            return logical_save_name(suffix);
        }
    }
    if let Some(suffix) = state_suffix(file_name, &stem) {
        return logical_state_name(suffix);
    }
    if state_partner_exists {
        if let Some(state) = file_name.strip_suffix(".png") {
            if let Some(suffix) = state_suffix(state, &stem) {
                return logical_state_name(&format!("{suffix}.png"));
            }
        }
    }
    if platform == "n64"
        && transfer_pak_companion_exists
        && file_name == transfer_pak_save_name(rom_path)
    {
        return Some("transfer-pak.sav".into());
    }
    None
}

/// A regular file that isn't a link.
pub fn is_plain_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && !m.file_type().is_symlink())
}

pub fn is_plain_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink())
}

pub fn exists_no_follow(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// A file one of the ROMs (whose stem no other of them shares) would save
/// as.
pub fn game_save_file_filter(
    rom_paths: Vec<PathBuf>,
    platform: String,
) -> impl Fn(&Path) -> bool + Send + Sync {
    let mut stem_counts: HashMap<String, usize> = HashMap::new();
    for rom in &rom_paths {
        *stem_counts.entry(save_stem(rom)).or_default() += 1;
    }
    move |file_path: &Path| {
        if !is_plain_file(file_path) {
            return false;
        }
        let file_name = base_name(file_path);
        for rom in &rom_paths {
            if stem_counts.get(&save_stem(rom)) != Some(&1) {
                continue;
            }
            let state_partner = file_name.ends_with(".png")
                && is_plain_file(Path::new(
                    file_path
                        .to_string_lossy()
                        .strip_suffix(".png")
                        .unwrap_or_default(),
                ));
            let companion = platform == "n64"
                && file_path.parent() == rom.parent()
                && is_plain_file(&parent(rom).join(format!("{}.gb", base_name(rom))));
            if logical_name_for_physical_file(rom, &file_name, &platform, state_partner, companion)
                .is_some()
            {
                return true;
            }
        }
        false
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RomSaveLocation {
    pub raw_path: String,
    pub rom_path: PathBuf,
    pub save_directory: Option<PathBuf>,
    pub state_directory: Option<PathBuf>,
    pub stem: String,
    pub has_transfer_pak: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub directory: PathBuf,
    pub file_path: PathBuf,
    pub relative_path: String,
}

/// Directly in its folder, the folder not a link, the file not a link.
pub fn is_safe_file_target(directory: &Path, file_path: &Path) -> bool {
    if file_path.parent() != Some(directory) {
        return false;
    }
    if fs::symlink_metadata(directory).is_ok_and(|m| m.file_type().is_symlink()) {
        return false;
    }
    !fs::symlink_metadata(file_path).is_ok_and(|m| m.file_type().is_symlink())
}

pub fn target_for_file(location: &RomSaveLocation, relative_path: &str) -> Option<Target> {
    if relative_path == "transfer-pak.sav" {
        if !location.has_transfer_pak {
            return None;
        }
        let directory = parent(&location.rom_path);
        return Some(Target {
            file_path: directory.join(transfer_pak_save_name(&location.rom_path)),
            directory,
            relative_path: relative_path.into(),
        });
    }
    let file_name = physical_save_name(&location.rom_path, relative_path)?;
    let directory = if relative_path.starts_with("state.state") {
        location.state_directory.clone()
    } else {
        location.save_directory.clone()
    }?;
    Some(Target {
        file_path: directory.join(file_name),
        directory,
        relative_path: relative_path.into(),
    })
}

/// The files RetroArch may have written for a ROM, and whether both
/// folders could be read completely.
pub fn discover_targets(location: &RomSaveLocation, platform: &str) -> (Vec<Target>, bool) {
    let mut targets = Vec::new();
    let mut complete = location.save_directory.is_some() && location.state_directory.is_some();
    for directory in [&location.save_directory, &location.state_directory]
        .into_iter()
        .flatten()
    {
        if !is_plain_dir(directory) {
            complete = false;
        }
    }
    for suffix in battery_suffixes(platform) {
        if let Some(target) = logical_save_name(suffix).and_then(|n| target_for_file(location, &n))
        {
            targets.push(target);
        }
    }
    if location.save_directory.is_some() {
        for suffix in LEGACY_EXTRA_SUFFIXES {
            if let Some(target) =
                logical_save_name(suffix).and_then(|n| target_for_file(location, &n))
            {
                if exists_no_follow(&target.file_path) {
                    targets.push(target);
                }
            }
        }
        if target_for_file(location, "battery.sav").is_some_and(|t| exists_no_follow(&t.file_path))
        {
            complete = false;
        }
    }
    if let Some(state_directory) = &location.state_directory {
        let entries: Vec<String> = match fs::read_dir(state_directory) {
            Ok(read) => read
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect(),
            Err(_) => {
                complete = false;
                Vec::new()
            }
        };
        let names: std::collections::HashSet<&String> = entries.iter().collect();
        for name in &entries {
            let Some(suffix) = state_suffix(name, &location.stem) else {
                continue;
            };
            let Some(state) =
                logical_state_name(suffix).and_then(|n| target_for_file(location, &n))
            else {
                continue;
            };
            targets.push(state);
            if names.contains(&format!("{name}.png")) {
                if let Some(image) = logical_state_name(&format!("{suffix}.png"))
                    .and_then(|n| target_for_file(location, &n))
                {
                    targets.push(image);
                }
            }
        }
    }
    if let Some(pak) = target_for_file(location, "transfer-pak.sav") {
        targets.push(pak);
    }
    (targets, complete)
}

#[derive(Clone, Debug)]
pub struct SaveLayout {
    pub rom_path: PathBuf,
    pub save_directory: Option<PathBuf>,
    pub state_directory: Option<PathBuf>,
}

fn layout_keys(layout: &SaveLayout) -> Vec<String> {
    let case_sensitive = cfg!(target_os = "linux");
    [
        (&layout.save_directory, "battery.srm"),
        (&layout.state_directory, "state.state"),
    ]
    .into_iter()
    .filter_map(|(directory, logical)| {
        let directory = directory.as_ref()?;
        let name = physical_save_name(&layout.rom_path, logical)?;
        Some(canonical_target_key(&directory.join(name), case_sensitive))
    })
    .collect()
}

pub fn locations_overlap(left: &SaveLayout, right: &SaveLayout) -> bool {
    let left = layout_keys(left);
    layout_keys(right).iter().any(|k| left.contains(k))
}
