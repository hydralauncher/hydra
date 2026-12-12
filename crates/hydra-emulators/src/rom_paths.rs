//! The ROM folders the emulators already search: DuckStation's and PCSX2's
//! (`[GameList] RecursivePaths`) and RPCS3's default sources (its `games/`
//! folder and the title ids in games.yml).

use std::fs;
use std::path::{Path, PathBuf};

use crate::paths;

/// The settings file of the system's emulator.
fn config_candidates(system: &str, executable_path: Option<&str>) -> Vec<PathBuf> {
    match system {
        "ps1" => paths::duckstation_config_candidates(),
        "ps2" => paths::pcsx2_config_candidates(executable_path),
        _ => Vec::new(),
    }
}

/// content.split(/\r?\n/)
fn lines(content: &str) -> Vec<&str> {
    content
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect()
}

/// A `[section]` line: the section's name.
fn section(line: &str) -> Option<&str> {
    let inner = line.trim().strip_prefix('[')?.strip_suffix(']')?;
    (!inner.is_empty()).then_some(inner)
}

/// A `RecursivePaths = <path>` line (the key in any case): the path.
fn recursive_path(line: &str) -> Option<&str> {
    let line = line.trim_start();
    let key = line.get(..14)?;
    if !key.eq_ignore_ascii_case("RecursivePaths") {
        return None;
    }
    let value = line[14..].trim_start().strip_prefix('=')?.trim();
    (!value.is_empty()).then_some(value)
}

/// `[GameList]`'s RecursivePaths, once each.
pub fn parse_recursive_paths(content: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut in_game_list = false;
    for line in lines(content) {
        if let Some(name) = section(line) {
            in_game_list = name.eq_ignore_ascii_case("gamelist");
            continue;
        }
        if !in_game_list {
            continue;
        }
        if let Some(path) = recursive_path(line)
            && !out.iter().any(|p| p == path)
        {
            out.push(path.to_string());
        }
    }
    out
}

/// Adds the path: the line goes after `[GameList]`'s last line, or a new
/// `[GameList]` at the end; None when the path is already there.
pub fn insert_recursive_path(content: &str, folder: &str) -> Option<String> {
    let entry = format!("RecursivePaths = {folder}");
    let mut out: Vec<String> = Vec::new();
    let mut in_game_list = false;
    let mut inserted = false;
    let mut already_present = false;
    let mut last_game_list_index: isize = -1;
    for line in lines(content) {
        if let Some(name) = section(line) {
            if in_game_list && !inserted && !already_present {
                out.insert((last_game_list_index + 1) as usize, entry.clone());
                inserted = true;
            }
            in_game_list = name.eq_ignore_ascii_case("gamelist");
            out.push(line.to_string());
            if in_game_list {
                last_game_list_index = out.len() as isize - 1;
            }
            continue;
        }
        if in_game_list {
            if recursive_path(line) == Some(folder) {
                already_present = true;
            }
            last_game_list_index = out.len() as isize;
        }
        out.push(line.to_string());
    }
    if in_game_list && !inserted && !already_present {
        out.insert((last_game_list_index + 1) as usize, entry.clone());
        inserted = true;
    }
    if already_present {
        return None;
    }
    if !inserted {
        if out.last().is_some_and(|l| !l.is_empty()) {
            out.push(String::new());
        }
        out.push("[GameList]".into());
        out.push(entry);
    }
    Some(out.join("\n"))
}

/// The folders the emulator already searches.
pub fn read_recursive_paths(system: &str, executable_path: Option<&str>) -> Vec<String> {
    let Some(config) = paths::find_existing(&config_candidates(system, executable_path)) else {
        return Vec::new();
    };
    fs::read_to_string(config)
        .map(|content| parse_recursive_paths(&content))
        .unwrap_or_default()
}

/// The game folders the emulator already knows: shadPS4's install folders for
/// PS4, else the recursive paths DuckStation and PCSX2 search.
pub fn emulator_rom_paths(system: &str, executable_path: Option<&str>) -> Vec<String> {
    if system == "ps4" {
        return crate::shadps4::read_install_dirs(executable_path);
    }
    read_recursive_paths(system, executable_path)
}

/// Adds the path to one settings file: true once the folder is in it.
pub fn add_recursive_path_to_file(config: &Path, folder: &str) -> bool {
    let Ok(content) = fs::read_to_string(config) else {
        return false;
    };
    match insert_recursive_path(&content, folder) {
        None => true,
        Some(next) => fs::write(config, next).is_ok(),
    }
}

/// The emulator searches the folder too; false without a settings file.
pub fn add_recursive_path(system: &str, executable_path: Option<&str>, folder: &str) -> bool {
    paths::find_existing(&config_candidates(system, executable_path))
        .is_some_and(|config| add_recursive_path_to_file(&config, folder))
}

// ---- RPCS3

/// `<config root>/games`.
pub fn rpcs3_default_games_dirs(executable_path: Option<&str>) -> Vec<PathBuf> {
    paths::rpcs3_config_roots(executable_path)
        .into_iter()
        .map(|root| root.join("games"))
        .collect()
}

/// `<config root>/games.yml`.
pub fn rpcs3_games_yml_candidates(executable_path: Option<&str>) -> Vec<PathBuf> {
    paths::rpcs3_config_roots(executable_path)
        .into_iter()
        .map(|root| root.join("games.yml"))
        .collect()
}

/// Four letters and five digits (any case).
fn is_title_id(key: &str) -> bool {
    let bytes = key.as_bytes();
    bytes.len() == 9
        && bytes[..4].iter().all(u8::is_ascii_alphabetic)
        && bytes[4..].iter().all(u8::is_ascii_digit)
}

/// A YAML scalar at the start of `text`: (the value, a string?, the rest).
/// Double-quoted (with escapes), single-quoted ('' for ') or plain (up to
/// `stop`, a ` #` comment or the end).
fn scalar<'a>(text: &'a str, stop: Option<char>) -> Option<(String, bool, &'a str)> {
    let mut chars = text.char_indices();
    match text.chars().next() {
        Some('"') => {
            chars.next();
            let mut out = String::new();
            while let Some((i, c)) = chars.next() {
                match c {
                    '"' => return Some((out, true, &text[i + 1..])),
                    '\\' => {
                        let (_, e) = chars.next()?;
                        match e {
                            'n' => out.push('\n'),
                            't' => out.push('\t'),
                            'r' => out.push('\r'),
                            '0' => out.push('\0'),
                            'x' | 'u' | 'U' => {
                                let len = match e {
                                    'x' => 2,
                                    'u' => 4,
                                    _ => 8,
                                };
                                let hex: String = (0..len)
                                    .filter_map(|_| chars.next().map(|(_, h)| h))
                                    .collect();
                                out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                            }
                            other => out.push(other),
                        }
                    }
                    c => out.push(c),
                }
            }
            None
        }
        Some('\'') => {
            chars.next();
            let mut out = String::new();
            while let Some((i, c)) = chars.next() {
                if c == '\'' {
                    if text[i + 1..].starts_with('\'') {
                        chars.next();
                        out.push('\'');
                        continue;
                    }
                    return Some((out, true, &text[i + 1..]));
                }
                out.push(c);
            }
            None
        }
        _ => {
            let mut end = text.len();
            let mut previous = ' ';
            for (i, c) in text.char_indices() {
                // a key ends at ": " or a ':' ending the line
                if Some(c) == stop
                    && text[i + c.len_utf8()..]
                        .chars()
                        .next()
                        .is_none_or(|n| n == ' ' || n == '\t')
                {
                    end = i;
                    break;
                }
                if c == '#' && previous.is_whitespace() {
                    end = i;
                    break;
                }
                previous = c;
            }
            let value = text[..end].trim();
            // the core schema's null, booleans and numbers aren't strings
            let lower = value.to_ascii_lowercase();
            let typed = value.is_empty()
                || value == "~"
                || ["null", "true", "false", ".inf", "-.inf", ".nan"].contains(&lower.as_str())
                || value.parse::<f64>().is_ok()
                || value.starts_with("0x") && i64::from_str_radix(&value[2..], 16).is_ok()
                || value.starts_with("0o") && i64::from_str_radix(&value[2..], 8).is_ok();
            Some((value.to_string(), !typed, &text[end..]))
        }
    }
}

/// RPCS3's flat `TITLEID: path` map, in file order, the title ids
/// upper-cased; empty when the file isn't one (invalid YAML, duplicate keys
/// included).
pub fn parse_games_yml(content: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut keys: Vec<String> = Vec::new();
    for raw in lines(content) {
        let line = raw.trim_end();
        let bare = line.trim_start();
        if bare.is_empty()
            || bare.starts_with('#')
            || bare == "---"
            || bare == "..."
            || line.len() != bare.len()
        {
            // blank, comments, document markers and nested lines
            continue;
        }
        let Some((key, _, rest)) = scalar(line, Some(':')) else {
            return Vec::new();
        };
        let Some(rest) = rest.trim_start().strip_prefix(':') else {
            // `{}` (an empty map) and anything else that isn't `key: value`
            if bare == "{}" {
                continue;
            }
            return Vec::new();
        };
        if keys.contains(&key) {
            return Vec::new();
        }
        keys.push(key.clone());
        let Some((value, is_string, _)) = scalar(rest.trim(), None) else {
            return Vec::new();
        };
        if !is_string || !is_title_id(&key) {
            continue;
        }
        let key = key.to_ascii_uppercase();
        match out.iter_mut().find(|(k, _)| *k == key) {
            Some(entry) => entry.1 = value,
            None => out.push((key, value)),
        }
    }
    out
}

/// The title ids games.yml registers and their paths.
pub fn read_games_yml(executable_path: Option<&str>) -> Vec<(String, String)> {
    let Some(yml) = paths::find_existing(&rpcs3_games_yml_candidates(executable_path)) else {
        return Vec::new();
    };
    fs::read_to_string(yml)
        .map(|content| parse_games_yml(&content))
        .unwrap_or_default()
}

/// The path normalized, without trailing separators.
fn normalize_yml_path(raw: &str) -> String {
    // components() folds `.` and repeated separators, with the platform's
    // separator between them
    let normalized: PathBuf = Path::new(raw).components().collect();
    let normalized = normalized.to_string_lossy();
    normalized.trim_end_matches(['/', '\\']).to_string()
}

fn base_name(path: &str) -> String {
    path.rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .to_string()
}

/// The paths in games.yml (normalized, and their base names when not taken)
/// mapped to their title ids.
pub fn path_to_title_id_index(
    entries: &[(String, String)],
) -> std::collections::HashMap<String, String> {
    let mut index = std::collections::HashMap::new();
    for (title_id, raw) in entries {
        let normalized = normalize_yml_path(raw);
        index.insert(normalized.clone(), title_id.clone());
        let base = base_name(&normalized);
        if !base.is_empty() {
            index.entry(base).or_insert_with(|| title_id.clone());
        }
    }
    index
}

/// The scanned path, its name or its folder's name.
pub fn lookup_yml_sku(
    index: &std::collections::HashMap<String, String>,
    primary_path: &str,
) -> Option<String> {
    let normalized = normalize_yml_path(primary_path);
    let parent = Path::new(&normalized)
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    index
        .get(&normalized)
        .or_else(|| index.get(&base_name(&normalized)))
        .or_else(|| index.get(&base_name(&parent)))
        .cloned()
}

/// A PS3_GAME folder registers its parent.
pub fn yml_value_for_game(primary_path: &str) -> String {
    let path = Path::new(primary_path);
    if path
        .file_name()
        .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("PS3_GAME"))
    {
        return path
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
    }
    primary_path.to_string()
}

/// The new title ids are added to games.yml (an existing key is never
/// touched), the old file kept as `.hydra-bak`; nothing is written when
/// nothing is new. `HYDRA_CLASSICS_DRY_RUN` logs instead.
pub fn merge_write_games_yml(executable_path: Option<&str>, entries: &[(String, String)]) -> bool {
    if entries.is_empty() {
        return false;
    }
    let candidates = rpcs3_games_yml_candidates(executable_path);
    let Some(target) = paths::find_existing(&candidates).or_else(|| candidates.first().cloned())
    else {
        return false;
    };
    if !target.parent().is_some_and(Path::exists) {
        return false;
    }
    let mut existing = serde_yaml_ng::Mapping::new();
    let mut content = None;
    if target.exists() {
        let Ok(text) = fs::read_to_string(&target) else {
            return false;
        };
        match serde_yaml_ng::from_str::<serde_yaml_ng::Value>(&text) {
            Ok(serde_yaml_ng::Value::Mapping(map)) => existing = map,
            Ok(_) => {}
            Err(_) => return false,
        }
        content = Some(text);
    }
    let mut added = 0;
    for (title_id, game_path) in entries {
        let key = serde_yaml_ng::Value::String(title_id.clone());
        if existing.contains_key(&key) {
            continue;
        }
        existing.insert(key, serde_yaml_ng::Value::String(game_path.clone()));
        added += 1;
    }
    if added == 0 {
        return false;
    }
    let Ok(text) = serde_yaml_ng::to_string(&existing) else {
        return false;
    };
    if crate::dry_run() {
        eprintln!(
            "[classics dry run] games.yml: {added} title ids into {}",
            target.display()
        );
        return false;
    }
    if let Some(content) = content {
        let _ = fs::write(target.with_file_name("games.yml.hydra-bak"), content);
    }
    fs::write(&target, text).is_ok()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rpcs3DefaultSources {
    pub games_dir: Option<PathBuf>,
    pub games_yml_path: Option<PathBuf>,
    /// (title id, path)
    pub games_yml_entries: Vec<(String, String)>,
}

/// The config root's `games/` folder and the title ids games.yml already
/// registers.
pub fn rpcs3_default_sources(executable_path: Option<&str>) -> Rpcs3DefaultSources {
    Rpcs3DefaultSources {
        games_dir: paths::find_existing(&rpcs3_default_games_dirs(executable_path)),
        games_yml_path: paths::find_existing(&rpcs3_games_yml_candidates(executable_path)),
        games_yml_entries: read_games_yml(executable_path),
    }
}
