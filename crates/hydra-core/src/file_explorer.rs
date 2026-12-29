//! Big Picture's own file explorer (a controller cannot drive the system
//! dialog): listing a folder, reading a path's kind, the places to browse,
//! and the explorer's start folder, parent folder, file filters and jumps
//! between letters.
//!
//! What touches the disk says so: call it from a worker thread.

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::SystemTime;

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
    /// When a file last changed.
    pub modified: Option<SystemTime>,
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

    let stats = is_file
        .then(|| stats.or_else(|| stat(&full_path)))
        .flatten();

    DirectoryEntry {
        path: join(dir, &name),
        name,
        is_directory,
        is_file,
        extension,
        size: stats.as_ref().map_or(0, fs::Metadata::len),
        modified: stats.and_then(|stats| stats.modified().ok()),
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
        // the listing already read a plain entry (on Windows); only a link
        // has to be followed
        result.push(describe(dir, name, kind, &|path| {
            if kind.is_symlink {
                fs::metadata(path).ok()
            } else {
                entry.metadata().ok()
            }
        }));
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

/// A place the explorer starts from: the player's folders, a drive, a card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub kind: PlaceKind,
    /// The folder's own name, for a drive or an opener's folder.
    pub name: String,
    pub path: String,
    /// A drive's free space.
    pub free: Option<u64>,
}

/// In the order the explorer lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PlaceKind {
    /// The opener's own folder (an emulator's memory cards).
    Own,
    Home,
    Downloads,
    Drive,
}

/// The drives: on Windows the drive roots (`C:\\`, ...), on Linux the mounted
/// cards and drives, then `/`; elsewhere `/`. Windows answers from memory and
/// Linux from `/proc`, so a drive that doesn't answer can't hold this up.
pub fn drives() -> Vec<String> {
    #[cfg(windows)]
    {
        // SAFETY: no arguments; it only returns a bit per letter.
        let letters = unsafe { windows_sys::Win32::Storage::FileSystem::GetLogicalDrives() };
        windows_drives(letters)
    }
    #[cfg(not(windows))]
    {
        let mounts = if cfg!(target_os = "linux") {
            fs::read_to_string("/proc/self/mounts").unwrap_or_default()
        } else {
            String::new()
        };
        let mut drives = removable_mounts(&mounts);
        drives.push("/".to_string());
        drives
    }
}

/// The drive roots of `GetLogicalDrives`' bits: A is the lowest one.
#[cfg(any(windows, test))]
fn windows_drives(letters: u32) -> Vec<String> {
    (b'A'..=b'Z')
        .enumerate()
        .filter(|(bit, _)| letters & (1 << bit) != 0)
        .map(|(_, letter)| format!("{}:\\", letter as char))
        .collect()
}

/// The places, in the order they are listed. A folder that is already one
/// isn't repeated.
pub fn places(
    own: Option<(String, String)>,
    home: Option<String>,
    downloads: Option<String>,
    drives: Vec<String>,
) -> Vec<Place> {
    let own = own.map(|(name, path)| (PlaceKind::Own, name, path));
    let folder = |kind, path: Option<String>| {
        path.filter(|path| !path.is_empty())
            .map(|path| (kind, file_name(&path).to_string(), path))
    };
    let mut places: Vec<Place> = Vec::new();
    for (kind, name, path) in own
        .into_iter()
        .chain(folder(PlaceKind::Home, home))
        .chain(folder(PlaceKind::Downloads, downloads))
        .chain(
            drives
                .into_iter()
                .filter_map(|path| folder(PlaceKind::Drive, Some(path))),
        )
    {
        if !places.iter().any(|place| same_path(&place.path, &path)) {
            places.push(Place {
                kind,
                name,
                path,
                free: None,
            });
        }
    }
    places
}

/// The place `folder` is reached through: the closest one above it.
pub fn place_of<'a>(places: &'a [Place], folder: &str) -> Option<&'a Place> {
    places
        .iter()
        .filter(|place| is_inside(folder, &place.path))
        .max_by_key(|place| comparable(&place.path).len())
}

/// The last part of a path; the whole path of a root.
pub fn file_name(path: &str) -> &str {
    let separators: &[char] = if is_windows_path(path) {
        &['\\', '/']
    } else {
        &['/']
    };
    let trimmed = path.trim_end_matches(separators);
    if trimmed.is_empty() || is_drive(trimmed) {
        return path;
    }
    trimmed.rsplit(separators).next().unwrap_or(trimmed)
}

/// A path as it is compared: without the separators at its end, and on
/// Windows without the case.
fn comparable(path: &str) -> String {
    if is_windows_path(path) {
        path.replace('/', "\\")
            .trim_end_matches('\\')
            .to_lowercase()
    } else {
        path.trim_end_matches('/').to_string()
    }
}

pub fn same_path(a: &str, b: &str) -> bool {
    comparable(a) == comparable(b)
}

/// `path` is `folder`, or something in it.
pub fn is_inside(path: &str, folder: &str) -> bool {
    let separator = if is_windows_path(folder) { '\\' } else { '/' };
    comparable(path)
        .strip_prefix(&comparable(folder))
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(separator))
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

/// The explorer's start folder: the given path, or its folder when it is a
/// file, or the nearest folder above it that exists; without one, the
/// `downloadsPath` preference, else the default downloads folder. Reads the
/// disk.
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

/// Windows and POSIX paths are both understood whatever the platform: a
/// drive or a `\\` makes a Windows path, unless it starts at a POSIX root
/// (where a name may hold a `\\`).
fn is_windows_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    let starts_with_drive = bytes.len() >= 2
        && is_drive(path.get(..2).unwrap_or_default())
        && (bytes.len() == 2 || matches!(bytes[2], b'\\' | b'/'));
    starts_with_drive || (path.contains('\\') && !path.starts_with('/'))
}

/// The folder above, or None at a root (a drive, `/` or a network share).
pub fn parent_path(path: &str) -> Option<String> {
    if path.is_empty() {
        return None;
    }

    if is_windows_path(path) {
        let trimmed = path.trim_end_matches(['\\', '/']);
        if is_windows_root(path) || is_drive(trimmed) {
            return None;
        }
        let last_separator = trimmed.rfind(['\\', '/'])?;
        let parent = trimmed[..last_separator].replace('/', "\\");
        // a server alone can't be listed: its share is the root
        if let Some(server) = parent.strip_prefix("\\\\")
            && !server.contains('\\')
        {
            return None;
        }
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
    /// Every file is wanted (`*` alone).
    pub allow_all: bool,
    /// `*` beside real extensions: the player may ask for the other files.
    pub offers_all: bool,
    pub extensions: BTreeSet<String>,
}

/// The extensions of every filter together, lower cased. None: no filtering.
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
            offers_all: normalized.contains("*"),
            extensions: specific,
        });
    }
    if normalized.contains("*") {
        return Some(EffectiveFilters {
            allow_all: true,
            offers_all: false,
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

/// Where another first letter starts in the list, and where the files do.
/// Digits are one group; case and accents don't count, as in the list's
/// order.
pub fn letter_starts(entries: &[&DirectoryEntry]) -> Vec<usize> {
    let letter = |entry: &DirectoryEntry| entry.name.chars().next().unwrap_or(' ');
    let same = |a: &DirectoryEntry, b: &DirectoryEntry| {
        let (x, y) = (letter(a), letter(b));
        a.is_directory == b.is_directory
            && ((x.is_numeric() && y.is_numeric())
                || name_collator()
                    .compare(x.encode_utf8(&mut [0; 4]), y.encode_utf8(&mut [0; 4]))
                    .is_eq())
    };
    (0..entries.len())
        .filter(|&at| at == 0 || !same(entries[at - 1], entries[at]))
        .collect()
}

/// The row LB (`!forward`) or RB goes to from row `at` of `count`, `starts`
/// being the rows where a letter starts: the next start, or the last row; the
/// one before (the start of this letter first), or the first row.
pub fn letter_jump(starts: &[usize], count: usize, at: usize, forward: bool) -> usize {
    if forward {
        let next = starts.iter().find(|start| **start > at);
        next.copied().unwrap_or(count.saturating_sub(1))
    } else {
        let before = starts.iter().rev().find(|start| **start < at);
        before.copied().unwrap_or(0)
    }
}

/// Makes `stem.extension` in `folder`, or `stem (2).extension` and so on when
/// the name is taken. Another program can take a name at any moment, so the
/// system is asked to make a new file, never whether one is there: no file is
/// ever replaced.
pub fn create_numbered(
    folder: &Path,
    stem: &str,
    extension: &str,
) -> io::Result<(fs::File, PathBuf)> {
    let mut number = 1u32;
    loop {
        let name = match number {
            1 => format!("{stem}.{extension}"),
            _ => format!("{stem} ({number}).{extension}"),
        };
        let path = folder.join(name);
        match fs::File::create_new(&path) {
            Ok(file) => return Ok((file, path)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists && number < u32::MAX => {
                number += 1;
            }
            Err(error) => return Err(error),
        }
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

    fn entry(name: &str, is_directory: bool) -> DirectoryEntry {
        DirectoryEntry {
            name: name.into(),
            path: name.into(),
            is_directory,
            is_file: !is_directory,
            extension: name
                .rsplit_once('.')
                .map_or(String::new(), |(_, extension)| extension.into()),
            size: 0,
            modified: None,
        }
    }

    fn filter(extensions: &[&str]) -> FileFilter {
        FileFilter {
            name: String::new(),
            extensions: extensions.iter().map(|e| e.to_string()).collect(),
        }
    }

    #[test]
    fn all_files_beside_other_filters_can_be_asked_for() {
        let filters = normalize_filters(&[filter(&["AppImage", "sh"]), filter(&["*"])]).unwrap();
        assert!(filters.offers_all && !filters.allow_all);
        assert!(matches_filters(
            &entry("a.sh", false),
            Some(&filters),
            false
        ));
        assert!(!matches_filters(
            &entry("pcsx2", false),
            Some(&filters),
            false
        ));

        let cards = normalize_filters(&[filter(&["ps2", "mcd"])]).unwrap();
        assert!(!cards.offers_all && !cards.allow_all);
        let any = normalize_filters(&[filter(&["*"]), filter(&["*"])]).unwrap();
        assert!(any.allow_all && !any.offers_all);
        assert_eq!(normalize_filters(&[]), None);
    }

    #[test]
    fn the_folder_above_stops_at_a_root() {
        let above = |path: &str| parent_path(path);
        assert_eq!(above("D:\\ROMs\\PS2").as_deref(), Some("D:\\ROMs"));
        assert_eq!(above("D:\\ROMs").as_deref(), Some("D:\\"));
        assert_eq!(above("D:/ROMs/").as_deref(), Some("D:\\"));
        assert_eq!(above("D:\\"), None);
        assert_eq!(above("D:"), None);
        assert_eq!(
            above("\\\\nas\\games\\PS2").as_deref(),
            Some("\\\\nas\\games")
        );
        assert_eq!(above("\\\\nas\\games"), None);
        assert_eq!(above("/run/media/deck").as_deref(), Some("/run/media"));
        assert_eq!(above("/run").as_deref(), Some("/"));
        assert_eq!(above("/"), None);
        // a POSIX name may hold a backslash
        assert_eq!(above("/home/a\\b/c").as_deref(), Some("/home/a\\b"));
    }

    #[test]
    fn a_folder_belongs_to_the_closest_place_above_it() {
        let linux = places(
            Some(("PCSX2".into(), "/home/deck/.config/PCSX2/memcards".into())),
            Some("/home/deck".into()),
            Some("/home/deck/Downloads".into()),
            vec!["/run/media/deck/Games SD".into(), "/".into()],
        );
        let place = |folder: &str| place_of(&linux, folder).map(|place| place.path.as_str());
        assert_eq!(place("/home/deck/Games"), Some("/home/deck"));
        assert_eq!(
            place("/home/deck/Downloads/x"),
            Some("/home/deck/Downloads")
        );
        assert_eq!(place("/home/decker"), Some("/"));
        assert_eq!(
            place("/run/media/deck/Games SD"),
            Some("/run/media/deck/Games SD")
        );
        assert_eq!(place("/run/media/deck/USB"), Some("/"));

        let windows = places(
            None,
            Some("C:\\Users\\Player".into()),
            None,
            windows_drives(0b1100),
        );
        let place = |folder: &str| place_of(&windows, folder).map(|place| place.path.as_str());
        assert_eq!(place("c:/users/player/Videos"), Some("C:\\Users\\Player"));
        assert_eq!(place("C:\\Users"), Some("C:\\"));
        assert_eq!(place("D:\\"), Some("D:\\"));
        assert_eq!(place("E:\\ROMs"), None);
    }

    #[test]
    fn a_place_is_listed_once_and_named_after_its_folder() {
        let list = places(
            None,
            Some("/home/deck/".into()),
            Some("/home/deck".into()),
            vec!["/run/media/deck/Games SD".into(), "/".into(), "/".into()],
        );
        let names: Vec<_> = list.iter().map(|p| (p.kind, p.name.as_str())).collect();
        assert_eq!(
            names,
            [
                (PlaceKind::Home, "deck"),
                (PlaceKind::Drive, "Games SD"),
                (PlaceKind::Drive, "/")
            ]
        );
        assert_eq!(windows_drives(0b1101), ["A:\\", "C:\\", "D:\\"]);
        assert_eq!(file_name("D:\\"), "D:\\");
        assert_eq!(file_name("D:\\ROMs\\"), "ROMs");
    }

    #[test]
    fn letters_group_digits_case_and_accents() {
        let list: Vec<DirectoryEntry> = [
            ("12 Minutes", true),
            ("7 Days", true),
            ("eFootball", true),
            ("\u{c9}tranger", true),
            ("Hades", true),
            ("hades.exe", false),
            ("\u{0418}\u{0433}\u{0440}\u{0430}.exe", false),
        ]
        .into_iter()
        .map(|(name, folder)| entry(name, folder))
        .collect();
        let starts = letter_starts(&list.iter().collect::<Vec<_>>());
        assert_eq!(starts, [0, 2, 4, 5, 6]);
        let jump = |at, forward| letter_jump(&starts, list.len(), at, forward);
        assert_eq!((jump(0, true), jump(3, true)), (2, 4));
        assert_eq!((jump(3, false), jump(2, false), jump(0, false)), (2, 0, 0));
        assert_eq!(jump(6, true), 6);
        assert_eq!(letter_jump(&[], 0, 0, true), 0);
    }

    #[test]
    fn a_new_file_never_replaces_another() {
        let folder = std::env::temp_dir().join(format!("hydra-numbered-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("BASLUS-21134.psu"), "mine").unwrap();
        let name = |path: PathBuf| path.file_name().unwrap().to_string_lossy().into_owned();
        let make = || create_numbered(&folder, "BASLUS-21134", "psu").map(|(_, path)| name(path));
        assert_eq!(make().unwrap(), "BASLUS-21134 (2).psu");
        assert_eq!(make().unwrap(), "BASLUS-21134 (3).psu");
        let mine = std::fs::read_to_string(folder.join("BASLUS-21134.psu")).unwrap();
        assert_eq!(mine, "mine");
        assert!(create_numbered(&folder.join("missing"), "a", "psu").is_err());

        let list = read_directory(&folder).unwrap();
        assert!(list.iter().all(|entry| entry.modified.is_some()));
        assert_eq!(list.iter().map(|entry| entry.size).sum::<u64>(), 4);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
