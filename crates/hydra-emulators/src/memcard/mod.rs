//! PS1 and PS2 memory cards: the readers, the `.mcs` / `.psu` exports, the
//! writers, where the emulators keep their cards and the card scan.

pub mod ps1;
pub mod ps2;
pub mod records;
pub mod save_sku;
pub mod scan;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::paths;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormatState {
    Formatted,
    Unformatted,
    Unreadable,
}

/// "ps1" or "ps2"
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Console {
    Ps1,
    Ps2,
}

impl Console {
    pub fn from_platform(platform: &str) -> Option<Console> {
        match platform {
            "ps1" => Some(Console::Ps1),
            "ps2" => Some(Console::Ps2),
            _ => None,
        }
    }

    pub fn platform(self) -> &'static str {
        match self {
            Console::Ps1 => "ps1",
            Console::Ps2 => "ps2",
        }
    }

    /// The manual pick's and the folder scan's extensions (the folder scan
    /// also takes `.ps1` for PS1).
    pub fn pick_extensions(self) -> &'static [&'static str] {
        match self {
            Console::Ps1 => &["mcd", "mcr", "mc", "gme", "vgs", "vmp"],
            Console::Ps2 => &["ps2", "mcd", "mc2"],
        }
    }

    /// The file picker filter's name.
    pub fn pick_filter_name(self) -> &'static str {
        match self {
            Console::Ps1 => "PS1 Memory Card",
            Console::Ps2 => "PS2 Memory Card",
        }
    }

    pub fn inspect(self, card: &Path) -> FormatState {
        match self {
            Console::Ps1 => ps1::inspect(card),
            Console::Ps2 => ps2::inspect(card),
        }
    }

    /// The exported save (`.mcs` / `.psu`) and its extension.
    pub fn export(self, card: &Path, name: &str) -> Option<(Vec<u8>, &'static str)> {
        match self {
            Console::Ps1 => {
                ps1::read_save_contents(card, name).map(|c| (ps1::build_mcs(&c), "mcs"))
            }
            Console::Ps2 => {
                ps2::read_save_contents(card, name).map(|c| (ps2::build_psu(&c), "psu"))
            }
        }
    }

    /// Writes an `.mcs` / `.psu` export into the card.
    pub fn import(self, card: &Path, bytes: &[u8]) -> ImportResult {
        match self {
            Console::Ps1 => ps1::import_mcs(card, bytes),
            Console::Ps2 => ps2::import_psu(card, bytes),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImportResult {
    pub ok: bool,
    pub error: Option<String>,
    /// "unformatted"
    pub reason: Option<&'static str>,
    /// the imported save's identifier / folder name
    pub identifier: Option<String>,
}

impl ImportResult {
    fn ok(identifier: String) -> ImportResult {
        ImportResult {
            ok: true,
            identifier: Some(identifier),
            ..Default::default()
        }
    }

    fn error(error: impl Into<String>) -> ImportResult {
        ImportResult {
            error: Some(error.into()),
            ..Default::default()
        }
    }

    fn unformatted(error: &str) -> ImportResult {
        ImportResult {
            reason: Some("unformatted"),
            ..ImportResult::error(error)
        }
    }
}

/// `<card>.hydra-bak`
fn backup_path(card: &Path) -> PathBuf {
    let mut name = card.as_os_str().to_owned();
    name.push(".hydra-bak");
    PathBuf::from(name)
}

/// Bytes as latin1.
fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| b as char).collect()
}

/// Trims whitespace from both ends: ASCII whitespace, NBSP, the BOM and
/// the Unicode spaces past latin1.
fn js_trim(s: &str) -> &str {
    s.trim_matches(|c: char| {
        matches!(
            c,
            '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{feff}'
        ) || (c as u32 > 0xff && c.is_whitespace())
    })
}

/// `[^A-Za-z0-9._-]` -> "_", "save" when empty.
pub fn sanitize_file_name(name: &str) -> String {
    let out: String = name
        .encode_utf16()
        .map(|u| match char::from_u32(u as u32) {
            Some(c) if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') => c,
            _ => '_',
        })
        .collect();
    if out.is_empty() { "save".into() } else { out }
}

/// The value of `key` in an INI's `[section]` (both case-insensitive,
/// trimmed); None when it is blank.
fn ini_value(content: &str, section: &str, key: &str) -> Option<String> {
    let mut inside = false;
    for line in content.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let trimmed = line.trim();
        if trimmed.len() > 2 && trimmed.starts_with('[') && trimmed.ends_with(']') {
            inside = trimmed[1..trimmed.len() - 1].eq_ignore_ascii_case(section);
            continue;
        }
        if !inside {
            continue;
        }
        let Some((name, value)) = trimmed.split_once('=') else {
            continue;
        };
        // a key with nothing after `=` is skipped; a blank value ends the
        // search
        if name.trim_end().eq_ignore_ascii_case(key) && !value.is_empty() {
            let value = value.trim();
            return (!value.is_empty()).then(|| value.to_string());
        }
    }
    None
}

/// `value` when absolute, else joined to `root`.
fn resolve_against(root: &Path, value: &str) -> PathBuf {
    let p = Path::new(value);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        root.join(p)
    }
}

fn dedupe(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = BTreeSet::new();
    paths
        .into_iter()
        .filter(|p| seen.insert(p.clone()))
        .collect()
}

/// `memcards/` beside each settings.ini, then beside the executable
/// (portable installs).
pub fn duckstation_memcard_dir_candidates(executable: Option<&str>) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = paths::duckstation_config_candidates()
        .iter()
        .filter_map(|ini| ini.parent().map(|d| d.join("memcards")))
        .collect();
    if let Some(exe) = executable {
        dirs.push(
            Path::new(exe)
                .parent()
                .unwrap_or(Path::new(""))
                .join("memcards"),
        );
    }
    dedupe(dirs)
}

/// `[MemoryCards] Directory =`.
pub fn duckstation_memcard_dir_from_ini() -> Option<PathBuf> {
    let ini = paths::find_existing(&paths::duckstation_config_candidates())?;
    let content = std::fs::read_to_string(&ini).ok()?;
    let value = ini_value(&content, "memorycards", "directory")?;
    Some(resolve_against(ini.parent()?, &value))
}

/// `memcards/` beside each `inis/` folder.
pub fn pcsx2_memcard_dir_candidates(executable: Option<&str>) -> Vec<PathBuf> {
    dedupe(
        paths::pcsx2_config_candidates(executable)
            .iter()
            .filter_map(|ini| ini.parent()?.parent().map(|root| root.join("memcards")))
            .collect(),
    )
}

/// `[Folders] MemoryCards =`.
pub fn pcsx2_memcard_dir_from_ini(executable: Option<&str>) -> Option<PathBuf> {
    let ini = paths::find_existing(&paths::pcsx2_config_candidates(executable))?;
    let content = std::fs::read_to_string(&ini).ok()?;
    let value = ini_value(&content, "folders", "memorycards")?;
    Some(resolve_against(ini.parent()?.parent()?, &value))
}

/// The INI's folder first, then the defaults, those that exist.
pub fn memcard_dirs(console: Console, executable: Option<&str>) -> Vec<PathBuf> {
    // test runs never read the user's emulator folders: only the fixture
    // folder `HYDRA_DEV_MEMCARD_DIR` names
    if hydra_core::test_mode::account_writes_blocked() {
        let fixture = std::env::var_os("HYDRA_DEV_MEMCARD_DIR")
            .map(PathBuf::from)
            .filter(|d| d.components().any(|c| c.as_os_str() == "hydra-bp-fixtures"));
        log::info!("test mode: memory card folders = {fixture:?}");
        return fixture.into_iter().filter(|d| d.is_dir()).collect();
    }
    let mut dirs = Vec::new();
    match console {
        Console::Ps1 => {
            dirs.extend(duckstation_memcard_dir_from_ini());
            dirs.extend(duckstation_memcard_dir_candidates(executable));
        }
        Console::Ps2 => {
            dirs.extend(pcsx2_memcard_dir_from_ini(executable));
            dirs.extend(pcsx2_memcard_dir_candidates(executable));
        }
    }
    dedupe(dirs).into_iter().filter(|d| d.exists()).collect()
}

fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| extensions.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// Every card file in those folders.
pub fn memcard_files(console: Console, executable: Option<&str>) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for dir in memcard_dirs(console, executable) {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|t| t.is_file())
                && has_extension(&path, console.pick_extensions())
            {
                files.push(path);
            }
        }
    }
    dedupe(files)
}
