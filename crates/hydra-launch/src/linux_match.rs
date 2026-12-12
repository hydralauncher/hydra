//! How a running process is tied to a library game on Linux (for the
//! process watcher and for closing a game), where games run natively, from
//! AppImages, or under Wine/Proton (umu sets STEAM_COMPAT_DATA_PATH to the
//! prefix).

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// A Linux process as the matching sees it: process fields are lowercased;
/// the Steam compat and Wine prefix paths keep their canonical case.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LinuxProcess {
    pub name: String,
    pub cwd: String,
    pub exe: String,
    pub pid: u32,
    pub app_image_path: Option<String>,
    pub steam_compat_data_path: Option<String>,
    pub wine_prefix_path: Option<String>,
    pub pe_executable_path: Option<String>,
}

fn dirname(path: &str) -> &str {
    match path.trim_end_matches('/').rfind('/') {
        Some(0) => "/",
        Some(i) => &path[..i],
        None => ".",
    }
}

fn basename(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

pub(crate) fn canonical_path(path: &str) -> String {
    if !std::path::Path::new(path).is_absolute() {
        return path.to_string();
    }
    std::fs::canonicalize(path).map_or_else(
        |_| path.to_string(),
        |path| path.to_string_lossy().into_owned(),
    )
}

pub(crate) fn canonical_executable(path: &str) -> String {
    if !std::path::Path::new(path).is_absolute() {
        return path.to_string();
    }
    std::path::Path::new(&canonical_path(dirname(path)))
        .join(basename(path))
        .to_string_lossy()
        .into_owned()
}

pub(crate) fn same_path_or_canonical(left: &str, right: &str) -> bool {
    left == right || canonical_executable(left) == canonical_executable(right)
}

pub(crate) fn same_directory_or_canonical(left: &str, right: &str) -> bool {
    left == right || canonical_path(left) == canonical_path(right)
}

#[derive(Default)]
pub(crate) struct PathCache {
    directories: Mutex<HashMap<String, String>>,
}

fn resolve_directory(directory: &str) -> Option<String> {
    std::fs::canonicalize(directory)
        .ok()
        .map(|path| path.to_string_lossy().into_owned())
}

static PATHS: OnceLock<PathCache> = OnceLock::new();

impl PathCache {
    pub(crate) fn global() -> &'static Self {
        PATHS.get_or_init(Self::default)
    }

    /// Cached directory alias, without touching the filesystem.
    pub(crate) fn cached_directory(&self, directory: &str) -> Option<String> {
        if !std::path::Path::new(directory).is_absolute() {
            return Some(directory.to_string());
        }
        self.directories
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(directory)
            .cloned()
    }

    pub(crate) fn prefetch_executable(&self, executable: &str) {
        self.refresh_directory(dirname(executable));
    }

    pub(crate) fn prefetch_prefix(&self, prefix: &str) {
        self.refresh_directory(prefix);
    }

    /// Resolve a directory once and cache successful results.
    pub(crate) fn canonical_directory(&self, directory: &str) -> String {
        if !std::path::Path::new(directory).is_absolute() {
            return directory.to_string();
        }
        if let Some(canonical) = self.cached_directory(directory) {
            return canonical;
        }
        let key = directory.to_string();
        let Some(canonical) = resolve_directory(&key) else {
            return key;
        };
        self.directories
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key, canonical.clone());
        canonical
    }

    fn refresh_directory(&self, directory: &str) -> String {
        if !std::path::Path::new(directory).is_absolute() {
            return directory.to_string();
        }
        let key = directory.to_string();
        let resolved = resolve_directory(&key);
        let mut directories = self.directories.lock().unwrap_or_else(|e| e.into_inner());
        let Some(canonical) = resolved else {
            directories.remove(&key);
            return key;
        };
        directories.insert(key, canonical.clone());
        canonical
    }

    pub(crate) fn canonical_executable(&self, executable: &str) -> String {
        if !std::path::Path::new(executable).is_absolute() {
            return executable.to_string();
        }
        std::path::Path::new(&self.canonical_directory(dirname(executable)))
            .join(basename(executable))
            .to_string_lossy()
            .into_owned()
    }
}

pub(crate) struct ResolvedExecutable {
    path: String,
    raw: String,
    directory: String,
    canonical: OnceLock<String>,
    canonical_directory: OnceLock<String>,
}

impl ResolvedExecutable {
    pub(crate) fn new(executable: &str) -> Self {
        Self {
            path: executable.to_string(),
            raw: executable.to_lowercase(),
            directory: dirname(executable).to_lowercase(),
            canonical: OnceLock::new(),
            canonical_directory: OnceLock::new(),
        }
    }

    fn canonical(&self) -> &str {
        self.canonical.get_or_init(|| {
            std::path::Path::new(self.canonical_directory())
                .join(basename(&self.path))
                .to_string_lossy()
                .to_lowercase()
        })
    }

    pub(crate) fn canonical_directory(&self) -> &str {
        self.canonical_directory
            .get_or_init(|| canonical_path(dirname(&self.path)).to_lowercase())
    }

    pub(crate) fn references_pe(&self, pe: &str) -> bool {
        let pe = pe.to_lowercase();
        pe == self.raw || pe == self.canonical()
    }

    pub(crate) fn matches_raw_pe(&self, pe: &str) -> bool {
        pe.to_lowercase() == self.raw
    }

    pub(crate) fn matches_raw_executable(
        &self,
        exe: Option<&str>,
        app_image_path: Option<&str>,
    ) -> bool {
        let exe = exe.unwrap_or_default().to_lowercase();
        let app_image_path = app_image_path.unwrap_or_default().to_lowercase();
        exe == self.raw || app_image_path == self.raw
    }

    pub(crate) fn matches_raw_process(
        &self,
        exe: Option<&str>,
        app_image_path: Option<&str>,
        pe: Option<&str>,
    ) -> bool {
        self.matches_raw_executable(exe, app_image_path)
            || pe.is_some_and(|pe| self.matches_raw_pe(pe))
    }

    pub(crate) fn matches_canonical_executable(
        &self,
        exe: Option<&str>,
        app_image_path: Option<&str>,
    ) -> bool {
        let exe = exe.unwrap_or_default().to_lowercase();
        let app_image_path = app_image_path.unwrap_or_default();
        let canonical = self.canonical();
        exe == canonical
            || (!app_image_path.is_empty()
                && PathCache::global()
                    .canonical_executable(app_image_path)
                    .to_lowercase()
                    == canonical)
    }

    pub(crate) fn is_broad_directory(&self, home: &str) -> bool {
        let directory = self.canonical_directory();
        directory == home || directory == "/"
    }
}

/// Normalize `/` paths: duplicate slashes, `.` and `..` folded, a trailing
/// slash kept.
pub fn normalize(path: &str) -> String {
    if path.is_empty() {
        return ".".into();
    }
    let absolute = path.starts_with('/');
    let trailing = path.ends_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.last().is_some_and(|p| *p != "..") {
                    parts.pop();
                } else if !absolute {
                    parts.push("..");
                }
            }
            other => parts.push(other),
        }
    }
    let mut out = parts.join("/");
    if absolute {
        out.insert(0, '/');
    }
    if out.is_empty() {
        out.push('.');
    }
    if trailing && !out.ends_with('/') {
        out.push('/');
    }
    out
}

pub(crate) fn has_native_or_appimage_match(executable: &str, processes: &[LinuxProcess]) -> bool {
    let paths = PathCache::global();
    let target = executable.to_lowercase();
    let target_name = basename(&target);
    let name_matches = |name: &str| {
        processes.iter().any(|p| {
            basename(&p.exe) == name
                || p.app_image_path
                    .as_deref()
                    .is_some_and(|path| basename(path) == name)
        })
    };
    if !name_matches(target_name) {
        return false;
    }
    let matches = |target: &str| {
        processes
            .iter()
            .any(|p| p.exe == target || p.app_image_path.as_deref() == Some(target))
    };
    if matches(&target) {
        return true;
    }
    let canonical = paths.canonical_executable(executable).to_lowercase();
    canonical != target && matches(&canonical)
}

/// A process runs in the game's folder, or is its executable / AppImage.
pub fn process_references_executable(
    cwd: Option<&str>,
    exe: Option<&str>,
    app_image_path: Option<&str>,
    executable: &str,
) -> bool {
    let target = ResolvedExecutable::new(executable);
    process_references_executable_resolved(cwd, exe, app_image_path, &target, true)
}

pub(crate) fn process_references_executable_resolved(
    cwd: Option<&str>,
    exe: Option<&str>,
    app_image_path: Option<&str>,
    target: &ResolvedExecutable,
    match_cwd: bool,
) -> bool {
    let cwd = cwd.unwrap_or_default().to_lowercase();
    let exe = exe.unwrap_or_default().to_lowercase();
    let app_image_path = app_image_path.unwrap_or_default();
    let app_image_lower = app_image_path.to_lowercase();
    if (match_cwd && cwd == target.directory) || exe == target.raw || app_image_lower == target.raw
    {
        return true;
    }
    if match_cwd && cwd == target.canonical_directory() {
        return true;
    }
    let canonical = target.canonical();
    if exe == canonical || app_image_lower == canonical {
        return true;
    }
    !app_image_path.is_empty()
        && PathCache::global()
            .canonical_executable(app_image_path)
            .to_lowercase()
            == canonical
}

pub(crate) fn has_launched_pid_match(
    launched_pid: Option<u32>,
    executable: &str,
    by_pid: &HashMap<u32, &LinuxProcess>,
) -> bool {
    let paths = PathCache::global();
    let Some(process) = launched_pid.and_then(|pid| by_pid.get(&pid)) else {
        return false;
    };
    let cwd = process.cwd.to_lowercase();
    let exe = process.exe.to_lowercase();
    let app_image_path = process
        .app_image_path
        .as_deref()
        .unwrap_or_default()
        .to_lowercase();
    let target = executable.to_lowercase();
    if cwd == dirname(executable).to_lowercase() || exe == target || app_image_path == target {
        return true;
    }
    let canonical = paths.canonical_executable(executable).to_lowercase();
    let directory = paths
        .canonical_directory(dirname(executable))
        .to_lowercase();
    cwd == directory || exe == canonical || app_image_path == canonical
}

pub(crate) fn steam_compat_matches_prefix_normalized(
    compat_data: Option<&str>,
    prefix: Option<&str>,
) -> bool {
    let (Some(compat_data), Some(prefix)) = (
        compat_data.filter(|s| !s.is_empty()),
        prefix.filter(|s| !s.is_empty()),
    ) else {
        return false;
    };
    let normalized = |path: &str| normalize(path).to_lowercase();
    let compat_normalized = normalized(compat_data);
    let prefix_normalized = normalized(prefix);
    compat_normalized == prefix_normalized
        || normalize(&format!("{compat_normalized}/pfx")) == prefix_normalized
}

fn steam_compat_matches_prefix_with(
    compat_data: Option<&str>,
    prefix: Option<&str>,
    canonical: impl Fn(&str) -> String,
) -> bool {
    if steam_compat_matches_prefix_normalized(compat_data, prefix) {
        return true;
    }
    let (Some(compat_data), Some(prefix)) = (
        compat_data.filter(|s| !s.is_empty()),
        prefix.filter(|s| !s.is_empty()),
    ) else {
        return false;
    };
    let normalized = |path: &str| normalize(path).to_lowercase();
    let compat_data_canonical = canonical(compat_data);
    let prefix_canonical = canonical(prefix);
    let compat_data = normalized(&compat_data_canonical);
    let prefix = normalized(&prefix_canonical);
    if compat_data == prefix {
        return true;
    }
    let pfx = normalized(&format!("{compat_data_canonical}/pfx"));
    if pfx == prefix {
        return true;
    }
    normalized(&canonical(&format!("{compat_data_canonical}/pfx"))) == prefix
}

/// Whether a Steam compat data path is the Wine prefix: the prefix itself,
/// or Proton's `<compatdata>/pfx`.
pub fn steam_compat_matches_prefix(compat_data: Option<&str>, prefix: Option<&str>) -> bool {
    steam_compat_matches_prefix_with(compat_data, prefix, canonical_path)
}

pub(crate) fn steam_compat_matches_prefix_cached(
    compat_data: Option<&str>,
    prefix: Option<&str>,
    paths: &PathCache,
) -> bool {
    steam_compat_matches_prefix_with(compat_data, prefix, |path| paths.canonical_directory(path))
}

/// A Windows executable running under Wine in the game's folder (and, when
/// the process says, in its prefix).
pub(crate) fn has_compatibility_match(
    executable: &str,
    expected_prefix: Option<&str>,
    processes: &[LinuxProcess],
) -> bool {
    let paths = PathCache::global();
    let lower = executable.to_lowercase();
    if !lower.ends_with(".exe") {
        return false;
    }
    let name = basename(&lower).to_string();
    let name_without_extension = name.strip_suffix(".exe").unwrap_or(&name).to_string();
    let relevant = |p: &LinuxProcess| {
        p.name == name
            || p.name == name_without_extension
            || (p.exe.contains("wine") && !p.name.is_empty())
    };
    if !processes.iter().any(relevant) {
        return false;
    }
    let directory = dirname(executable);
    let directory_key = directory.to_lowercase();
    let normalized_raw = normalize(directory);
    let normalized = normalized_raw.to_lowercase();
    let directory_name = basename(normalized.trim_end_matches('/'));
    let directory_matches = |name: &str| {
        processes
            .iter()
            .any(|p| !p.cwd.is_empty() && basename(&p.cwd) == name && relevant(p))
    };
    let name_matches = |p: &LinuxProcess| {
        p.name == name
            || p.name == name_without_extension
            || p.pe_executable_path.as_deref().is_some_and(|path| {
                let path = basename(path);
                path == name || path.strip_suffix(".exe") == Some(name_without_extension.as_str())
            })
    };
    let cached_name_matches = paths.cached_directory(directory).is_some_and(|canonical| {
        let canonical_name = basename(canonical.trim_end_matches('/')).to_lowercase();
        directory_matches(canonical_name.as_str())
    });
    if !directory_matches(directory_name)
        && !processes.iter().any(name_matches)
        && !cached_name_matches
    {
        return false;
    }
    let matches = |directory: &str| {
        processes.iter().any(|p| {
            if p.cwd != directory {
                return false;
            }
            if let (Some(expected), Some(compat)) = (expected_prefix, &p.steam_compat_data_path)
                && !steam_compat_matches_prefix_cached(Some(compat), Some(expected), paths)
            {
                return false;
            }
            relevant(p)
        })
    };
    if matches(&directory_key) {
        return true;
    }
    let canonical = paths.canonical_directory(directory).to_lowercase();
    canonical != directory_key && matches(&canonical)
}

/// Fallback for a Windows executable with no direct match: a Wine process in
/// the game's folder (and prefix).
pub fn close_fallback<'a>(
    executable: &str,
    expected_prefix: Option<&str>,
    processes: &'a [LinuxProcess],
) -> Option<&'a LinuxProcess> {
    if !executable.to_lowercase().ends_with(".exe") {
        return None;
    }
    let expected = expected_prefix.map(canonical_path);
    let matches = |directory: &str| {
        processes.iter().find(|p| {
            if p.cwd.is_empty() || p.cwd != directory {
                return false;
            }
            if let Some(expected) = &expected {
                let has_prefix = p.steam_compat_data_path.is_some() || p.wine_prefix_path.is_some();
                let prefix_ok = p.steam_compat_data_path.as_deref().is_some_and(|compat| {
                    steam_compat_matches_prefix(Some(compat), Some(expected))
                }) || p.wine_prefix_path.as_deref().is_some_and(|prefix| {
                    steam_compat_matches_prefix(Some(prefix), Some(expected))
                });
                if has_prefix && !prefix_ok {
                    return false;
                }
            }
            p.exe.contains("wine")
        })
    };
    let directory = dirname(executable).to_lowercase();
    if let Some(process) = matches(&directory) {
        return Some(process);
    }
    let directory = canonical_path(dirname(executable)).to_lowercase();
    if directory == dirname(executable).to_lowercase() {
        return None;
    }
    matches(&directory)
}
