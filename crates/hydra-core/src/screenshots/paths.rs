//! Where screenshots go: the screenshots folders and the file paths of
//! manual and achievement screenshots.

use std::path::{Component, Path, PathBuf};

use chrono::{Datelike, Local, TimeZone, Timelike};
use sha2::{Digest, Sha256};

use super::preferences::truncate_utf16;

/// The default screenshots folder: <Pictures>/Hydra.
pub const SCREENSHOTS_FOLDER_NAME: &str = "Hydra";
const MANUAL_SCREENSHOT_EXTENSION: &str = "jpeg";
const ACHIEVEMENT_SCREENSHOT_EXTENSION: &str = "jpeg";
const MAX_SEGMENT_UTF16: usize = 120;

fn strip_trailing_dots_and_spaces(value: &str) -> &str {
    value.trim_end_matches(['.', ' '])
}

/// One path segment: no control characters, no `<>:"/\|?*`, at most 120
/// UTF-16 units, no trailing dots or spaces; "unknown" when nothing is left.
pub fn sanitize_path_segment(value: &str) -> String {
    let sanitized: String = value
        .chars()
        .filter(|c| (*c as u32) > 31)
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            other => other,
        })
        .collect();
    let first = strip_trailing_dots_and_spaces(&sanitized);
    let cut = truncate_utf16(first, MAX_SEGMENT_UTF16).trim();
    let result = strip_trailing_dots_and_spaces(cut);
    if result.is_empty() {
        "unknown".to_string()
    } else {
        result.to_string()
    }
}

/// Windows device names (CON, PRN, AUX, NUL, CONIN$, CONOUT$, CLOCK$,
/// COM1-9 and LPT1-9, plus the superscript digits), alone or before an
/// extension, get a trailing `_`.
fn reserved_device_prefix(name: &str) -> Option<usize> {
    let lower = name.to_lowercase();
    let mut candidates: Vec<String> = ["con", "prn", "aux", "nul", "conin$", "conout$", "clock$"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    for base in ["com", "lpt"] {
        for digit in ['1', '2', '3', '4', '5', '6', '7', '8', '9', '¹', '²', '³'] {
            candidates.push(format!("{base}{digit}"));
        }
    }
    // longest first, so `conin$` wins over `con`
    candidates.sort_by_key(|c| std::cmp::Reverse(c.len()));
    for candidate in candidates {
        if !lower.starts_with(&candidate) {
            continue;
        }
        // lowercasing keeps byte lengths for these ASCII/superscript names
        let rest = &name[candidate.len()..];
        let after_spaces = rest.trim_start_matches(' ');
        if after_spaces.is_empty() || after_spaces.starts_with('.') {
            return Some(candidate.len());
        }
    }
    None
}

/// The folder of a game's screenshots: the sanitized title, with `#` and `%`
/// as `_` and Windows device names escaped.
pub fn screenshot_folder_name(game_title: &str) -> String {
    let replaced: String = game_title
        .chars()
        .map(|c| if c == '#' || c == '%' { '_' } else { c })
        .collect();
    let sanitized = sanitize_path_segment(&replaced);
    match reserved_device_prefix(&sanitized) {
        Some(end) => format!("{}_{}", &sanitized[..end], &sanitized[end..]),
        None => sanitized,
    }
}

/// The file name timestamp: local time, `2026-11-08_14-03-09-042`.
pub fn format_timestamp(captured_at_ms: i64) -> String {
    let date = Local
        .timestamp_millis_opt(captured_at_ms)
        .single()
        .unwrap_or_else(Local::now);
    format!(
        "{:04}-{:02}-{:02}_{:02}-{:02}-{:02}-{:03}",
        date.year(),
        date.month(),
        date.day(),
        date.hour(),
        date.minute(),
        date.second(),
        date.timestamp_subsec_millis()
    )
}

/// A manual screenshot: <root>/<game>/<timestamp>[-<suffix>].jpeg
pub fn manual_screenshot_path(
    root: &Path,
    game_title: &str,
    captured_at_ms: i64,
    suffix: Option<&str>,
) -> PathBuf {
    let suffix = suffix
        .filter(|s| !s.is_empty() && *s != "0")
        .map(|s| format!("-{s}"))
        .unwrap_or_default();
    root.join(screenshot_folder_name(game_title)).join(format!(
        "{}{suffix}.{MANUAL_SCREENSHOT_EXTENSION}",
        format_timestamp(captured_at_ms)
    ))
}

fn stable_suffix(value: &str) -> String {
    let digest = Sha256::digest(value.as_bytes());
    digest.iter().take(6).map(|b| format!("{b:02x}")).collect()
}

/// An achievement screenshot:
/// <root>/<game>-<sha256(gameId)[..12]>/<achievement>-<sha256(achievementId)[..12]>.jpeg
pub fn achievement_screenshot_path(
    root: &Path,
    game_title: &str,
    achievement_display_name: &str,
    game_id: &str,
    achievement_id: &str,
) -> PathBuf {
    root.join(format!(
        "{}-{}",
        sanitize_path_segment(game_title),
        stable_suffix(game_id)
    ))
    .join(format!(
        "{}-{}.{ACHIEVEMENT_SCREENSHOT_EXTENSION}",
        sanitize_path_segment(achievement_display_name),
        stable_suffix(achievement_id)
    ))
}

/// Normalizes a path without touching the disk: drop `.`, fold `..`, keep
/// the root.
pub fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// The achievement screenshots folder (and the screenshots folder): a
/// trimmed absolute preference, normalized; else the default.
pub fn resolve_directory(preferred: Option<&str>, default: &Path) -> PathBuf {
    match preferred.map(str::trim).filter(|p| !p.is_empty()) {
        Some(path) if Path::new(path).is_absolute() => normalize(Path::new(path)),
        _ => default.to_path_buf(),
    }
}

/// The screenshots root of a screenshot: the folder above its game folder.
pub fn screenshots_root(screenshot_path: &Path) -> PathBuf {
    screenshot_path
        .parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .unwrap_or_default()
}
