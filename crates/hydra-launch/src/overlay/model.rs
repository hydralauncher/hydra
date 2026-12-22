use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) struct ProcessId {
    pub(crate) pid: u32,
    pub(crate) start_time: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    Launching,
    Running,
    Lingering,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct Anchor {
    pub(crate) roots: Vec<ProcessId>,
    pub(crate) install_roots: Vec<PathBuf>,
    #[serde(default)]
    pub(crate) executables: Vec<PathBuf>,
    pub(crate) app_id: Option<String>,
    #[serde(default)]
    pub(crate) compat_prefix: Option<PathBuf>,
    #[serde(default)]
    pub(crate) shared_since: Option<u64>,
}

impl Anchor {
    pub(crate) fn from_game(
        executable: &str,
        game: Option<&Map<String, Value>>,
        download: Option<&Map<String, Value>>,
        steam_install: Option<&Path>,
        app_id: Option<&str>,
        compat_prefix: Option<&Path>,
    ) -> Self {
        let mut install_roots = Vec::new();
        let mut add = |folder: Option<&Path>| {
            let Some(folder) = folder.filter(|folder| !folder.as_os_str().is_empty()) else {
                return;
            };
            let folder = anchor_path(folder);
            if dedicated_root(&folder) && !install_roots.contains(&folder) {
                install_roots.push(folder);
            }
        };
        add(steam_install);
        add(Path::new(executable).parent());
        let mut executables = vec![normalize(Path::new(executable))];
        if let Some(tracked) = game
            .and_then(|game| game.get("trackingExecutablePaths"))
            .and_then(Value::as_array)
        {
            for path in tracked.iter().filter_map(Value::as_str) {
                add(Path::new(path).parent());
                let path = normalize(Path::new(path));
                if !executables.contains(&path) {
                    executables.push(path);
                }
            }
        }
        if let Some(download) = download_folder(download).or_else(|| download_folder(game))
            && normalize(Path::new(executable)).starts_with(normalize(&download))
        {
            add(Some(&download));
        }
        Self {
            roots: Vec::new(),
            install_roots,
            executables,
            app_id: app_id.map(str::to_string),
            compat_prefix: compat_prefix.map(anchor_path),
            shared_since: None,
        }
    }

    pub(crate) fn shared(
        executable: &str,
        install: Option<&Path>,
        companions: &[PathBuf],
        compat_prefix: Option<&Path>,
        since: u64,
    ) -> Self {
        Self {
            install_roots: install
                .map(anchor_path)
                .filter(|root| dedicated_root(root))
                .into_iter()
                .collect(),
            executables: std::iter::once(Path::new(executable))
                .chain(companions.iter().map(PathBuf::as_path))
                .map(normalize)
                .collect(),
            compat_prefix: compat_prefix.map(anchor_path),
            shared_since: Some(since),
            ..Self::default()
        }
    }

    pub(crate) fn shares_program_with(&self, other: &Anchor) -> bool {
        self.shared_since.is_some()
            && other.shared_since.is_some()
            && self.executables.iter().any(|exe| other.contains(exe))
    }

    pub(crate) fn keep_known_processes_only(&mut self) {
        self.install_roots.clear();
        self.executables.clear();
    }

    pub(crate) fn owns(&self, exe: &Path, start_time: u64) -> bool {
        self.shared_since.is_none_or(|since| start_time >= since) && self.contains(exe)
    }

    pub(crate) fn merge(&mut self, fresh: Anchor) {
        for root in fresh.roots {
            if !self.roots.contains(&root) {
                self.roots.push(root);
            }
        }
        for root in fresh.install_roots {
            if !self.install_roots.contains(&root) {
                self.install_roots.push(root);
            }
        }
        for executable in fresh.executables {
            if !self.executables.contains(&executable) {
                self.executables.push(executable);
            }
        }
        self.app_id = fresh.app_id.or(self.app_id.take());
        self.compat_prefix = fresh.compat_prefix.or(self.compat_prefix.take());
        self.shared_since = fresh.shared_since.or(self.shared_since);
    }

    pub(crate) fn sanitize(&mut self) {
        self.install_roots.retain(|root| dedicated_root(root));
        self.roots.retain(|root| root.start_time != 0);
    }

    pub(crate) fn contains(&self, exe: &Path) -> bool {
        let exe = normalize(exe);
        self.executables.contains(&exe)
            || self.install_roots.iter().any(|root| exe.starts_with(root))
    }

    pub(crate) fn owns_prefix(&self, prefix: &Path) -> bool {
        self.compat_prefix.as_deref().is_some_and(|owned| {
            prefix.starts_with(owned)
                || crate::linux_match::steam_compat_matches_prefix_normalized(
                    prefix.to_str(),
                    owned.to_str(),
                )
                || {
                    let canonical = crate::linux_match::PathCache::global()
                        .canonical_directory(&owned.to_string_lossy());
                    crate::linux_match::steam_compat_matches_prefix_normalized(
                        prefix.to_str(),
                        Some(&canonical),
                    )
                }
        })
    }
}

fn download_folder(game: Option<&Map<String, Value>>) -> Option<PathBuf> {
    let game = game?;
    let path = game.get("downloadPath").and_then(Value::as_str)?;
    let folder = game.get("folderName").and_then(Value::as_str)?;
    (!path.is_empty() && !folder.is_empty()).then(|| Path::new(path).join(folder))
}

#[cfg(windows)]
pub(crate) fn normalize(path: &Path) -> PathBuf {
    let text = path.to_string_lossy().replace('/', "\\").to_lowercase();
    PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(&text))
}

#[cfg(not(windows))]
pub(crate) fn normalize(path: &Path) -> PathBuf {
    path.to_path_buf()
}

#[cfg(windows)]
fn anchor_path(path: &Path) -> PathBuf {
    normalize(path)
}

#[cfg(not(windows))]
fn anchor_path(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

pub(crate) fn dedicated_root(root: &Path) -> bool {
    let root = normalize(root);
    if !root.is_absolute() || root.parent().is_none_or(|parent| parent.parent().is_none()) {
        return false;
    }
    !shared_roots().contains(&root)
}

#[cfg(windows)]
fn shared_roots() -> &'static Vec<PathBuf> {
    static ROOTS: std::sync::OnceLock<Vec<PathBuf>> = std::sync::OnceLock::new();
    ROOTS.get_or_init(|| {
        use std::os::windows::ffi::OsStringExt;
        use windows_sys::Win32::System::Com::CoTaskMemFree;
        use windows_sys::Win32::UI::Shell::{
            FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_ProgramFilesCommon,
            FOLDERID_ProgramFilesCommonX64, FOLDERID_ProgramFilesCommonX86, SHGetKnownFolderPath,
        };
        let mut roots = Vec::new();
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            roots.push(normalize(Path::new(&profile)));
        }
        for id in [
            FOLDERID_Desktop,
            FOLDERID_Documents,
            FOLDERID_Downloads,
            FOLDERID_ProgramFilesCommon,
            FOLDERID_ProgramFilesCommonX64,
            FOLDERID_ProgramFilesCommonX86,
        ] {
            let mut raw = std::ptr::null_mut();
            if unsafe { SHGetKnownFolderPath(&id, 0, std::ptr::null_mut(), &mut raw) } >= 0
                && !raw.is_null()
            {
                let mut length = 0;
                unsafe {
                    while *raw.add(length) != 0 {
                        length += 1;
                    }
                }
                let path = std::ffi::OsString::from_wide(unsafe {
                    std::slice::from_raw_parts(raw, length)
                });
                roots.push(normalize(Path::new(&path)));
                unsafe {
                    CoTaskMemFree(raw.cast());
                }
            }
        }
        roots
    })
}

#[cfg(not(windows))]
fn shared_roots() -> &'static Vec<PathBuf> {
    static ROOTS: std::sync::OnceLock<Vec<PathBuf>> = std::sync::OnceLock::new();
    ROOTS.get_or_init(Vec::new)
}
