//! Path handling where the identity of a save location depends on it: the
//! environment id hashes these paths, so they must resolve exactly as in the
//! Electron app.

use std::path::{Component, Path, PathBuf};

/// `"windows" | "mac" | "linux"`
pub fn platform() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "mac"
    } else {
        "linux"
    }
}

/// Strips the `\\?\` prefix that `GetFinalPathNameByHandleW` (and
/// `std::fs::canonicalize`) return.
fn strip_verbatim(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        return PathBuf::from(rest);
    }
    path
}

/// The real path, links resolved.
pub fn realpath(value: &str) -> Option<String> {
    std::fs::canonicalize(value)
        .ok()
        .map(strip_verbatim)
        .map(|p| p.to_string_lossy().into_owned())
}

/// Absolute, `.`/`..` folded, no trailing separator, separators in the
/// platform style.
pub fn resolve(value: &str) -> String {
    let normalized = if cfg!(windows) {
        value.replace('/', "\\")
    } else {
        value.to_string()
    };
    let path = Path::new(&normalized);
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(path)
    };
    let mut parts: Vec<Component> = Vec::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(parts.last(), Some(Component::Normal(_))) {
                    parts.pop();
                }
            }
            other => parts.push(other),
        }
    }
    let mut out = PathBuf::new();
    for part in parts {
        out.push(part.as_os_str());
    }
    out.to_string_lossy().into_owned()
}

/// The real path, else the resolved path; `None` for no input.
pub fn canonicalize(value: Option<&str>) -> Option<String> {
    let value = value.filter(|v| !v.is_empty())?;
    Some(realpath(value).unwrap_or_else(|| resolve(value)))
}

/// The parent folder, for the current platform.
pub fn dirname(value: &str) -> String {
    match Path::new(value).parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_string_lossy().into_owned(),
        _ => value.to_string(),
    }
}

/// The home folder.
pub fn home_dir() -> String {
    dirs::home_dir()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The documents folder.
pub fn documents_dir() -> Option<String> {
    dirs::document_dir()
        .map(|p| p.to_string_lossy().into_owned())
        .filter(|p| !p.is_empty())
}

/// The app data folder.
pub fn app_data_dir() -> Option<String> {
    dirs::config_dir()
        .map(|p| p.to_string_lossy().into_owned())
        .filter(|p| !p.is_empty())
}
