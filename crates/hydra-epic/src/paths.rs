//! The path rules the Epic installation checks rely on, and the resolution
//! of Windows manifest paths.
//!
//! On Windows, paths compare case-insensitively, and canonical paths are
//! plain drive paths (no `\\?\` prefix); the helpers here keep both
//! behaviors.

use std::path::{Component, Path, PathBuf};

use crate::error::{EpicError, Result};

/// Absolute and lexically normalized (no `.`/`..`).
pub fn normalize(path: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(path)
    };
    let mut out = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !matches!(
                    out.components().next_back(),
                    Some(Component::RootDir | Component::Prefix(_)) | None
                ) {
                    out.pop();
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// `relative` resolved against `root`, normalized.
pub fn resolve(root: &Path, relative: &str) -> PathBuf {
    normalize(&root.join(relative))
}

/// The comparable segments of a path: `\\?\C:\x` and `C:\x` are the same,
/// and Windows compares case-insensitively.
fn segments(path: &Path) -> Vec<String> {
    use std::path::Prefix;
    normalize(path)
        .components()
        .filter(|c| !matches!(c, Component::RootDir))
        .map(|c| {
            let text = match c {
                Component::Prefix(prefix) => match prefix.kind() {
                    Prefix::Disk(d) | Prefix::VerbatimDisk(d) => format!("{}:", d as char),
                    Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => format!(
                        r"\\{}\{}",
                        server.to_string_lossy(),
                        share.to_string_lossy()
                    ),
                    _ => c.as_os_str().to_string_lossy().into_owned(),
                },
                _ => c.as_os_str().to_string_lossy().into_owned(),
            };
            if cfg!(windows) {
                text.to_lowercase()
            } else {
                text
            }
        })
        .collect()
}

/// Both name the same path.
pub fn same(a: &Path, b: &Path) -> bool {
    segments(a) == segments(b)
}

/// `file` is inside `root` (`root` itself only with `allow_root`).
pub fn contained(root: &Path, file: &Path, allow_root: bool) -> bool {
    if !file.is_absolute() && !root.is_absolute() {
        return false;
    }
    let root = segments(root);
    let file = segments(file);
    if file.len() < root.len() || file[..root.len()] != root[..] {
        return false;
    }
    allow_root || file.len() > root.len()
}

/// Canonical, without the `\\?\` prefix Rust adds on Windows.
pub fn realpath(path: &Path) -> Option<PathBuf> {
    dunce::canonicalize(path).ok()
}

/// Absolute in either platform's style (POSIX or Windows).
pub fn is_absolute_any(text: &str) -> bool {
    let bytes = text.as_bytes();
    text.starts_with('/')
        || text.starts_with('\\')
        || (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
}

/// The exact name, or the only case-insensitive match.
pub fn select_segment(entries: &[String], segment: &str) -> Result<Option<String>> {
    if entries.iter().any(|e| e == segment) {
        return Ok(Some(segment.to_string()));
    }
    let lower = segment.to_lowercase();
    let matches: Vec<&String> = entries
        .iter()
        .filter(|e| e.to_lowercase() == lower)
        .collect();
    if matches.len() > 1 {
        return Err(EpicError::new("invalid-path"));
    }
    Ok(matches.first().map(|s| s.to_string()))
}

/// Resolve a Windows manifest reference below `root`, segment by segment
/// (exact, then case-insensitive), following links only while they stay
/// inside `root`. `Ok(None)` when a segment doesn't exist.
pub fn resolve_windows_path(root: &Path, reference: &str) -> Result<Option<PathBuf>> {
    let invalid = || EpicError::new("invalid-path");
    let bytes = reference.as_bytes();
    if reference.contains('\0')
        || (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
        || reference.starts_with("//")
        || reference.starts_with("\\\\")
        || reference.starts_with("/\\")
        || reference.starts_with("\\/")
    {
        return Err(invalid());
    }
    let relative = reference.replace('\\', "/");
    let relative = relative.trim_start_matches('/');
    let candidate = resolve(root, relative);
    if !contained(root, &candidate, true) {
        return Err(invalid());
    }
    let root_segments = segments(root).len();
    let wanted: Vec<String> = normalize(&candidate)
        .components()
        .filter(|c| !matches!(c, Component::RootDir))
        .skip(root_segments)
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    let mut current = root.to_path_buf();
    for segment in wanted {
        let entries: Vec<String> = match std::fs::read_dir(&current) {
            Ok(entries) => entries
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect(),
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                ) =>
            {
                return Ok(None);
            }
            // ENOTDIR reads as "other" on some platforms
            Err(_) if current.is_file() => return Ok(None),
            Err(_) => return Err(invalid()),
        };
        let Some(selected) = select_segment(&entries, &segment)? else {
            return Ok(None);
        };
        current = realpath(&current.join(selected)).ok_or_else(invalid)?;
        if !contained(root, &current, true) {
            return Err(invalid());
        }
    }
    Ok(Some(current))
}
