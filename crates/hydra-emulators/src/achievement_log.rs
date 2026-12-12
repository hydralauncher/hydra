//! The emulators' achievement log lines and where the logs are.
//!
//! DuckStation, PCSX2 and PPSSPP write their own lines; RetroArch and
//! Dolphin log rcheevos' "Awarding achievement" line.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;

use crate::{paths, ra_credentials};

/// An unlock in the log: the achievement id and its title.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unlock {
    pub id: String,
    pub title: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    DuckStation,
    Pcsx2,
    Ppsspp,
    /// rcheevos' award line (Dolphin, RetroArch)
    Rcheevos,
}

impl Format {
    fn pattern(self) -> &'static Regex {
        static PATTERNS: OnceLock<[Regex; 4]> = OnceLock::new();
        let patterns = PATTERNS.get_or_init(|| {
            [
                Regex::new(r"Achievement (\d+) \((.*?)\) for game \d+ unlocked").unwrap(),
                Regex::new(r"Achievements: Achievement (.*?) \((\d+)\) for game \d+ unlocked")
                    .unwrap(),
                Regex::new(r"Achievement unlocked: '(.*)' \((\d+)\)").unwrap(),
                Regex::new(r"Awarding achievement (\d+): (.+)$").unwrap(),
            ]
        });
        &patterns[self as usize]
    }

    fn title_first(self) -> bool {
        matches!(self, Format::Pcsx2 | Format::Ppsspp)
    }
}

/// The log format of a system's emulator: none for PS3.
pub fn format_for(system: &str) -> Option<Format> {
    match system {
        "ps1" => Some(Format::DuckStation),
        "ps2" => Some(Format::Pcsx2),
        "psp" => Some(Format::Ppsspp),
        "dolphin" | "nes" | "snes" | "n64" | "gb" | "gbc" | "gba" => Some(Format::Rcheevos),
        _ => None,
    }
}

pub fn parse_line(line: &str, format: Format) -> Option<Unlock> {
    let captures = format.pattern().captures(line)?;
    let (id, title) = if format.title_first() { (2, 1) } else { (1, 2) };
    Some(Unlock {
        id: captures.get(id)?.as_str().to_string(),
        title: captures.get(title)?.as_str().trim().to_string(),
    })
}

/// duckstation.log beside the settings file.
pub fn duckstation_log_path() -> Option<PathBuf> {
    let config = paths::find_existing(&paths::duckstation_config_candidates())?;
    Some(config.parent()?.join("duckstation.log"))
}

/// `logs/emulog.txt` in PCSX2's data folder.
pub fn pcsx2_log_path(executable_path: Option<&str>) -> Option<PathBuf> {
    let config = paths::find_existing(&paths::pcsx2_config_candidates(executable_path))?;
    Some(config.parent()?.parent()?.join("logs").join("emulog.txt"))
}

/// The existing `Logs/dolphin.log`, else the first user folder that
/// exists, else the first candidate.
pub fn dolphin_log_path(executable_path: &str) -> Option<PathBuf> {
    let candidates: Vec<PathBuf> =
        ra_credentials::dolphin_user_directory_candidates(executable_path)
            .into_iter()
            .map(|dir| dir.join("Logs").join("dolphin.log"))
            .collect();
    let grandparent_exists = |p: &Path| p.parent().and_then(Path::parent).is_some_and(Path::exists);
    candidates
        .iter()
        .find(|p| p.exists())
        .or_else(|| candidates.iter().find(|p| grandparent_exists(p)))
        .or(candidates.first())
        .cloned()
}

/// The logs DuckStation and PCSX2 keep themselves (the other emulators log
/// where the souvenir session says).
pub fn configured_log_path(system: &str, executable_path: &str) -> Option<PathBuf> {
    match system {
        "ps1" => duckstation_log_path(),
        "ps2" => pcsx2_log_path(Some(executable_path)),
        _ => None,
    }
}
