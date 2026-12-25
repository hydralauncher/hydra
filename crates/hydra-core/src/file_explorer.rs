//! Big Picture's own file explorer (a controller cannot drive the system
//! dialog): listing a folder, reading a path's kind, the drives, and the
//! explorer's start folder, parent folder and file filters.
//!
//! Everything here touches the disk: call it from a worker thread.

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// One entry of a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectoryEntry {
    pub name: String,
    pub path: String,
    pub is_directory: bool,
    pub is_file: bool,
    /// Lower case, without the dot; empty for a directory.
    pub extension: String,
    pub size: u64,
}

/// What a path is, if it exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PathInfo {
    pub exists: bool,
    pub is_directory: bool,
    pub is_file: bool,
}

/// Numbers compared by value, case and accents ignored.
fn name_collator() -> &'static icu_collator::CollatorBorrowed<'static> {
    static COLLATOR: OnceLock<icu_collator::CollatorBorrowed<'static>> = OnceLock::new();
    COLLATOR.get_or_init(|| {
        let mut preferences = icu_collator::CollatorPreferences::default();
        preferences.numeric_ordering =
            Some(icu_collator::preferences::CollationNumericOrdering::True);
        let mut options = icu_collator::options::CollatorOptions::default();
        options.strength = Some(icu_collator::options::Strength::Primary);
        icu_collator::Collator::try_new(preferences, options).expect("the root collation data")
    })
}

/// The order of the explorer's list: folders first, then by name the way a
/// file manager does (`file2` before `file10`, case and accents ignored).
pub fn compare_entries(a: &DirectoryEntry, b: &DirectoryEntry) -> Ordering {
    match (a.is_directory, b.is_directory) {
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        _ => name_collator().compare(&a.name, &b.name),
    }
}

/// `dir` joined with `name`, as text with the platform's separators.
fn join(dir: &Path, name: &str) -> String {
    let joined: PathBuf = dir.join(name);
    let text = joined.to_string_lossy().into_owned();
    if cfg!(windows) {
        text.replace('/', "\\")
    } else {
        text
    }
}

/// What the explorer shows for one directory entry. `kind` is what the
/// directory listing said; `stat` follows a link (None when the target
/// cannot be read).
fn describe(
    dir: &Path,
    name: String,
    kind: EntryKind,
    stat: &dyn Fn(&Path) -> Option<fs::Metadata>,
) -> DirectoryEntry {
    let full_path = dir.join(&name);

    let stats = if kind.is_symlink || kind.is_file {
        stat(&full_path)
    } else {
        None
    };

    let is_directory_candidate = stats.as_ref().map_or(kind.is_dir, fs::Metadata::is_dir);
    // A macOS application bundle is picked like a file, on every platform.
    let is_mac_app = is_directory_candidate && name.to_lowercase().ends_with(".app");
    let is_directory = is_directory_candidate && !is_mac_app;
    let is_file = stats.as_ref().map_or(kind.is_file, fs::Metadata::is_file) || is_mac_app;

    let extension = if is_file && name.contains('.') {
        name.rsplit('.').next().unwrap_or_default().to_lowercase()
    } else {
        String::new()
    };

    let size = if is_file {
        match &stats {
            Some(stats) => stats.len(),
            None => stat(&full_path).map_or(0, |stats| stats.len()),
        }
    } else {
        0
    };

    DirectoryEntry {
        path: join(dir, &name),
        name,
        is_directory,
        is_file,
        extension,
        size,
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct EntryKind {
    is_dir: bool,
    is_file: bool,
    is_symlink: bool,
}

/// The entries of a folder, folders first. Fails when the folder is
/// missing, can't be read or isn't a folder; Big Picture shows a message
/// for each of these error kinds.
pub fn read_directory(dir_path: impl AsRef<Path>) -> io::Result<Vec<DirectoryEntry>> {
    let dir = dir_path.as_ref();
    let mut result = Vec::new();

    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let kind = entry
            .file_type()
            .map(|file_type| EntryKind {
                is_dir: file_type.is_dir(),
                is_file: file_type.is_file(),
                is_symlink: file_type.is_symlink(),
            })
            .unwrap_or_default();
        result.push(describe(dir, name, kind, &|path| fs::metadata(path).ok()));
    }

    result.sort_by(compare_entries);
    Ok(result)
}

/// What `file_path` is: a path that cannot be read does not exist.
pub fn path_info(file_path: impl AsRef<Path>) -> PathInfo {
    match fs::metadata(file_path) {
        Ok(stats) => PathInfo {
            exists: true,
            is_directory: stats.is_dir(),
            is_file: stats.is_file(),
        },
        Err(_) => PathInfo::default(),
    }
}

/// The drives: on Windows the drive roots that answer (`C:\`, ...); on
/// Linux the home folder, the mounted cards and drives, then `/`; elsewhere
/// `/`.
pub fn list_drives() -> Vec<String> {
    if cfg!(windows) {
        return list_drives_with(|root| fs::metadata(root).is_ok());
    }
    let mut places = Vec::new();
    if cfg!(target_os = "linux") {
        let home = std::env::var("HOME").unwrap_or_default();
        if path_info(&home).is_directory {
            places.push(home.trim_end_matches('/').to_string());
        }
        let mounts = fs::read_to_string("/proc/self/mounts").unwrap_or_default();
        places.extend(removable_mounts(&mounts));
    }
    places.retain(|place| !place.is_empty());
    places.push("/".to_string());
    places
}

/// Where cards and drives are mounted, from `/proc/self/mounts`: the folders
/// under `/run/media`, `/media` and `/mnt`.
pub fn removable_mounts(mounts: &str) -> Vec<String> {
    let mut folders: Vec<String> = mounts
        .lines()
        .filter_map(|line| {
            let mut fields = line.split(' ').skip(1);
            let (folder, kind) = (fields.next()?, fields.next()?);
            // autofs only waits for the real mount
            (kind != "autofs").then(|| unescape_mount(folder))
        })
        .filter(|folder| {
            ["/run/media/", "/media/", "/mnt/"]
                .iter()
                .any(|parent| folder.starts_with(parent))
        })
        .collect();
    folders.sort();
    folders.dedup();
    folders
}

/// `/proc/self/mounts` writes a space, a tab, a newline and a backslash as
/// three octal digits after a backslash.
fn unescape_mount(folder: &str) -> String {
    [
        ("\\040", " "),
        ("\\011", "\t"),
        ("\\012", "\n"),
        ("\\134", "\\"),
    ]
    .into_iter()
    .fold(folder.to_string(), |text, (from, to)| {
        text.replace(from, to)
    })
}

/// The Windows half of [`list_drives`], with the access check as a
/// parameter.
pub fn list_drives_with(accessible: impl Fn(&str) -> bool) -> Vec<String> {
    (b'A'..=b'Z')
        .map(|letter| format!("{}:\\", letter as char))
        .filter(|root| accessible(root))
        .collect()
}

/// The explorer's start folder: the given path, or its folder when it is a
/// file, or the nearest folder above it that exists; without one, the
/// `downloadsPath` preference, else the default downloads folder.
pub fn resolve_start_path(
    initial_path: Option<&str>,
    downloads_path_preference: Option<&str>,
    default_downloads_path: &str,
) -> String {
    let mut folder = initial_path
        .filter(|path| !path.is_empty())
        .map(str::to_string);
    while let Some(path) = folder {
        let info = path_info(&path);
        if info.exists && !info.is_file {
            return path;
        }
        folder = parent_path(&path);
    }
    downloads_path_preference
        .unwrap_or(default_downloads_path)
        .to_string()
}

fn is_drive(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

/// `/^[A-Za-z]:[\\/]?$/`.
fn is_windows_root(text: &str) -> bool {
    is_drive(text)
        || (text.len() == 3 && is_drive(&text[..2]) && matches!(text.as_bytes()[2], b'\\' | b'/'))
}

/// The folder above, or None at a root. Windows and POSIX paths are both
/// understood whatever the platform.
pub fn parent_path(path: &str) -> Option<String> {
    if path.is_empty() {
        return None;
    }

    let bytes = path.as_bytes();
    let starts_with_drive = bytes.len() >= 2
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes.len() == 2 || matches!(bytes[2], b'\\' | b'/'));
    let is_windows_path = path.contains('\\') || starts_with_drive;

    if is_windows_path {
        let trimmed = path.trim_end_matches(['\\', '/']);
        if is_windows_root(path) || is_drive(trimmed) {
            return None;
        }
        let last_separator = trimmed.rfind(['\\', '/'])?;
        let parent = trimmed[..last_separator].replace('/', "\\");
        if is_drive(&parent) {
            return Some(format!("{parent}\\"));
        }
        return (!parent.is_empty()).then_some(parent);
    }

    let normalized = path.strip_suffix('/').unwrap_or(path);
    if normalized == "/" {
        return None;
    }
    let last_slash = normalized.rfind('/')?;
    let parent = &normalized[..last_slash];
    Some(if parent.is_empty() {
        "/".to_string()
    } else {
        parent.to_string()
    })
}

/// A named list of file extensions the explorer may show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileFilter {
    pub name: String,
    pub extensions: Vec<String>,
}

/// The extensions every filter allows together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectiveFilters {
    pub allow_all: bool,
    pub extensions: BTreeSet<String>,
}

/// The extensions of every filter together, lower cased. `*` only counts
/// when no real extension is listed. None: no filtering.
pub fn normalize_filters(filters: &[FileFilter]) -> Option<EffectiveFilters> {
    let normalized: BTreeSet<String> = filters
        .iter()
        .flat_map(|filter| filter.extensions.iter())
        .map(|extension| extension.trim().to_lowercase())
        .filter(|extension| !extension.is_empty())
        .collect();

    let specific: BTreeSet<String> = normalized
        .iter()
        .filter(|extension| *extension != "*")
        .cloned()
        .collect();

    if !specific.is_empty() {
        return Some(EffectiveFilters {
            allow_all: false,
            extensions: specific,
        });
    }
    if normalized.contains("*") {
        return Some(EffectiveFilters {
            allow_all: true,
            extensions: BTreeSet::new(),
        });
    }
    None
}

/// Folders always show (to walk into); files show when their extension is
/// wanted, and never when only a folder can be picked.
pub fn matches_filters(
    entry: &DirectoryEntry,
    filters: Option<&EffectiveFilters>,
    directory_only: bool,
) -> bool {
    if directory_only && !entry.is_directory {
        return false;
    }
    if entry.is_directory {
        return true;
    }
    match filters {
        None => true,
        Some(filters) => filters.allow_all || filters.extensions.contains(&entry.extension),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_and_drives_come_from_the_mounts() {
        let mounts = "\
/dev/nvme0n1p8 / btrfs rw 0 0
/dev/nvme0n1p8 /home ext4 rw 0 0
systemd-1 /mnt/auto autofs rw 0 0
/dev/sda1 /run/media/deck/USB exfat rw 0 0
/dev/mmcblk0p1 /run/media/deck/Games\\040SD ext4 rw 0 0
/dev/mmcblk0p1 /run/media/deck/Games\\040SD ext4 rw 0 0
";
        assert_eq!(
            removable_mounts(mounts),
            ["/run/media/deck/Games SD", "/run/media/deck/USB"]
        );
    }

    #[test]
    fn a_missing_folder_starts_at_the_nearest_one_above_it() {
        let here = std::env::temp_dir();
        let here = here.to_str().unwrap().trim_end_matches(['\\', '/']);
        let missing = std::path::Path::new(here).join("hydra-no-such-folder/old-pc");
        let start = |path: Option<&str>| resolve_start_path(path, Some("preferred"), "default");
        assert_eq!(start(missing.to_str()), here);
        assert_eq!(start(Some(here)), here);
        assert_eq!(start(None), "preferred");
        assert_eq!(resolve_start_path(None, None, "default"), "default");
    }
}
