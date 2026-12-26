use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::Arc;

use windows_sys::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_INVALID_NAME, ERROR_INVALID_PARAMETER, ERROR_PATH_NOT_FOUND,
    INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    ExtendedFileIdType, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
    FILE_ATTRIBUTE_TAG_INFO, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_ID_128,
    FILE_ID_DESCRIPTOR, FILE_ID_DESCRIPTOR_0, FILE_ID_INFO, FILE_INFO_BY_HANDLE_CLASS,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_TRAVERSE, FileAttributeTagInfo,
    FileIdInfo, GetFileInformationByHandleEx, GetFinalPathNameByHandleW, GetLogicalDrives,
    OpenFileById, SYNCHRONIZE, VOLUME_NAME_DOS, VOLUME_NAME_GUID,
};
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::Win32::System::Ioctl::{
    FSCTL_QUERY_USN_JOURNAL, FSCTL_READ_UNPRIVILEGED_USN_JOURNAL, READ_USN_JOURNAL_DATA_V1,
    USN_JOURNAL_DATA_V0, USN_REASON_BASIC_INFO_CHANGE, USN_REASON_CLOSE, USN_REASON_DATA_EXTEND,
    USN_REASON_DATA_OVERWRITE, USN_REASON_DATA_TRUNCATION, USN_REASON_FILE_CREATE,
    USN_REASON_FILE_DELETE, USN_REASON_HARD_LINK_CHANGE, USN_REASON_RENAME_NEW_NAME,
    USN_REASON_RENAME_OLD_NAME, USN_REASON_REPARSE_POINT_CHANGE, USN_REASON_SECURITY_CHANGE,
};

use crate::file_notes::Note;

const STRUCTURE: u32 = USN_REASON_FILE_CREATE
    | USN_REASON_FILE_DELETE
    | USN_REASON_RENAME_OLD_NAME
    | USN_REASON_RENAME_NEW_NAME
    | USN_REASON_HARD_LINK_CHANGE
    | USN_REASON_REPARSE_POINT_CHANGE;
const ARRIVAL: u32 =
    USN_REASON_FILE_CREATE | USN_REASON_RENAME_NEW_NAME | USN_REASON_HARD_LINK_CHANGE;
const WATCHED: u32 = STRUCTURE
    | USN_REASON_DATA_EXTEND
    | USN_REASON_DATA_OVERWRITE
    | USN_REASON_DATA_TRUNCATION
    | USN_REASON_BASIC_INFO_CHANGE
    | USN_REASON_SECURITY_CHANGE;
const BUFFER_WORDS: usize = 8 * 1024;
const PATH_UNITS: usize = 1024;
const MAX_LINKS: usize = 8;
const MAX_CHAINS: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct FileId {
    volume: u64,
    id: [u8; 16],
}

#[derive(Hash)]
enum Key<'a> {
    Itself(FileId),
    Entries(FileId),
    Missing(FileId),
    MissingName(FileId, &'a str),
    Drives,
}

impl Key<'_> {
    fn hash(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        Hash::hash(self, &mut hasher);
        hasher.finish()
    }
}

enum Place {
    Found {
        id: FileId,
        link: Option<(FileId, PathBuf)>,
    },
    Missing,
    Unreadable,
}

struct Journal {
    id: u64,
    next: i64,
}

struct Volume {
    path: PathBuf,
    journal: Option<Journal>,
}

struct Event {
    id: FileId,
    parent: FileId,
    reason: u32,
    is_dir: bool,
}

struct Tree {
    volume: u64,
    root: String,
    name: &'static str,
}

#[derive(Clone, Default)]
struct Chain {
    keys: Vec<u64>,
    end: Option<FileId>,
    is_polled: bool,
}

struct Watched<U> {
    unit: U,
    keys: Vec<u64>,
    trees: Vec<Tree>,
    is_polled: bool,
}

pub struct Tracker<U> {
    volumes: HashMap<u64, Volume>,
    drives: u32,
    chains: HashMap<PathBuf, Arc<Chain>>,
    watchers: HashMap<u64, Vec<u32>>,
    numbers: HashMap<U, u32>,
    units: HashMap<u32, Watched<U>>,
    next_number: u32,
    open: HashSet<FileId>,
    again: HashSet<U>,
}

impl<U: Clone + Eq + Hash> Tracker<U> {
    pub const SEES_TREES: bool = true;

    pub fn new() -> Self {
        Tracker {
            volumes: HashMap::new(),
            drives: drives(),
            chains: HashMap::new(),
            watchers: HashMap::new(),
            numbers: HashMap::new(),
            units: HashMap::new(),
            next_number: 0,
            open: HashSet::new(),
            again: HashSet::new(),
        }
    }

    pub fn has_journal(&mut self, folder: &Path) -> bool {
        folder
            .ancestors()
            .find_map(|path| self.follow(path, 0).end)
            .is_some_and(|id| self.is_journaled(id))
    }

    pub fn changed(&mut self) -> io::Result<HashSet<U>> {
        self.chains = HashMap::new();
        let mut hits = std::mem::take(&mut self.again);
        let drives = drives();
        if std::mem::replace(&mut self.drives, drives) != drives {
            self.hit(Key::Drives, &mut hits);
        }
        for id in &self.open {
            self.hit(Key::Itself(*id), &mut hits);
        }
        let serials: Vec<u64> = self.volumes.keys().copied().collect();
        for serial in serials {
            let Some(volume) = self.volumes.get_mut(&serial) else {
                continue;
            };
            let Some(journal) = &mut volume.journal else {
                continue;
            };
            let handle = open_volume(&volume.path)?;
            let events = journal.read(&handle, serial)?;
            self.apply(&handle, events, &mut hits);
        }
        Ok(hits)
    }

    pub fn polled(&self) -> impl Iterator<Item = &U> {
        self.units
            .values()
            .filter(|watched| watched.is_polled)
            .map(|watched| &watched.unit)
    }

    pub fn watch(&mut self, unit: &U, notes: &[Note]) -> bool {
        let mut watched = Watched {
            unit: unit.clone(),
            keys: Vec::new(),
            trees: Vec::new(),
            is_polled: false,
        };
        let known = self.volumes.len();
        for note in notes {
            let (Note::Path(path) | Note::List(path) | Note::Tree { root: path, .. }) = note;
            let chain = self.follow(path, 0);
            watched.keys.extend(&chain.keys);
            watched.is_polled |= chain.is_polled;
            let Some(id) = chain.end else {
                continue;
            };
            match note {
                Note::Path(_) => {}
                Note::List(_) => watched.keys.push(Key::Entries(id).hash()),
                Note::Tree { root, name } => {
                    let mut root = root.to_string_lossy().to_lowercase();
                    if !root.ends_with('\\') {
                        root.push('\\');
                    }
                    watched.trees.push(Tree {
                        volume: id.volume,
                        root,
                        name,
                    });
                }
            }
        }
        if self.volumes.len() != known {
            self.again.insert(unit.clone());
        }
        watched.keys.sort_unstable();
        watched.keys.dedup();
        watched.keys.shrink_to_fit();
        let is_polled = watched.is_polled;
        let number = *self.numbers.entry(unit.clone()).or_insert_with(|| {
            self.next_number += 1;
            self.next_number
        });
        let previous = self.units.get(&number).map(|current| &current.keys);
        if previous != Some(&watched.keys) {
            self.drop_keys(number);
            for key in &watched.keys {
                self.watchers.entry(*key).or_default().push(number);
            }
        }
        self.units.insert(number, watched);
        !is_polled
    }

    pub fn forget(&mut self, unit: &U) {
        if let Some(number) = self.numbers.remove(unit) {
            self.drop_keys(number);
        }
    }

    fn drop_keys(&mut self, number: u32) {
        let Some(watched) = self.units.remove(&number) else {
            return;
        };
        for key in watched.keys {
            if let Some(units) = self.watchers.get_mut(&key) {
                units.retain(|watcher| *watcher != number);
                if units.is_empty() {
                    self.watchers.remove(&key);
                }
            }
        }
    }

    fn hit(&self, key: Key, hits: &mut HashSet<U>) -> bool {
        let numbers = self.watchers.get(&key.hash());
        let units = numbers.into_iter().flatten();
        hits.extend(units.filter_map(|number| Some(self.units.get(number)?.unit.clone())));
        numbers.is_some()
    }

    fn apply(&mut self, volume: &File, events: Vec<Event>, hits: &mut HashSet<U>) {
        let mut arrived = HashSet::new();
        let mut arrived_dirs = HashMap::new();
        let mut touched = HashSet::new();
        for event in events {
            let is_structural = event.reason & STRUCTURE != 0;
            if (is_structural || !event.is_dir) && self.hit(Key::Itself(event.id), hits) {
                touched.insert(event.id);
            }
            if is_structural {
                self.hit(Key::Entries(event.parent), hits);
            }
            if event.reason & ARRIVAL != 0 {
                if self
                    .watchers
                    .contains_key(&Key::Missing(event.parent).hash())
                {
                    arrived.insert((event.id, event.parent));
                }
                if event.is_dir {
                    *arrived_dirs.entry(event.id).or_insert(0) |= event.reason;
                }
            }
            if event.is_dir || event.reason & USN_REASON_CLOSE != 0 {
                self.open.remove(&event.id);
            } else {
                self.open.insert(event.id);
            }
        }
        for (id, parent) in arrived {
            match path_by_id(volume, id) {
                Ok(path) => {
                    let name = path.rsplit('\\').next().unwrap_or_default();
                    if self.hit(Key::MissingName(parent, name), hits) {
                        touched.insert(id);
                    }
                }
                Err(error) if is_gone(&error) => {}
                Err(_) => {
                    self.hit(Key::Missing(parent), hits);
                    touched.insert(id);
                }
            }
        }
        if !arrived_dirs.is_empty() {
            self.hit_trees(volume, arrived_dirs, hits);
        }
        let watchers = &self.watchers;
        self.open
            .retain(|id| touched.contains(id) || watchers.contains_key(&Key::Itself(*id).hash()));
    }

    fn hit_trees(&self, volume: &File, dirs: HashMap<FileId, u32>, hits: &mut HashSet<U>) {
        let trees: Vec<(&U, &Tree)> = self
            .units
            .values()
            .flat_map(|watched| watched.trees.iter().map(|tree| (&watched.unit, tree)))
            .collect();
        for (id, reason) in dirs {
            if !trees.iter().any(|(_, tree)| tree.volume == id.volume) {
                continue;
            }
            let Ok(path) = path_by_id(volume, id) else {
                continue;
            };
            let name = path.rsplit('\\').next().unwrap_or_default();
            let was_moved = reason & USN_REASON_RENAME_NEW_NAME != 0;
            for (unit, tree) in &trees {
                if path.starts_with(&tree.root) && (was_moved || name == tree.name) {
                    hits.insert((*unit).clone());
                }
            }
        }
    }

    fn follow(&mut self, path: &Path, links: usize) -> Arc<Chain> {
        if let Some(chain) = self.chains.get(path) {
            return chain.clone();
        }
        let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        let folder = absolute.parent().map(|parent| self.follow(parent, links));
        let chain = match folder {
            Some(folder) if folder.end.is_none() => folder,
            folder => Arc::new(self.extend(&absolute, folder.as_deref(), links)),
        };
        if self.chains.len() >= MAX_CHAINS {
            self.chains = HashMap::new();
        }
        self.chains.insert(path.to_path_buf(), chain.clone());
        chain
    }

    fn extend(&mut self, path: &Path, folder: Option<&Chain>, links: usize) -> Chain {
        let mut chain = folder.cloned().unwrap_or_default();
        let parent = chain.end.take();
        let place = self.look(path).unwrap_or_else(|error| {
            if is_missing(&error) {
                Place::Missing
            } else {
                Place::Unreadable
            }
        });
        match place {
            Place::Found { id, link } => {
                chain.is_polled |= !self.is_journaled(id);
                chain.keys.push(Key::Itself(id).hash());
                chain.end = Some(id);
                if let Some((target, target_path)) = link {
                    chain.is_polled |= !self.is_journaled(target);
                    chain.keys.push(Key::Itself(target).hash());
                    chain.end = Some(target);
                    if links < MAX_LINKS {
                        let followed = self.follow(&target_path, links + 1);
                        chain.keys.extend(&followed.keys);
                        chain.is_polled |= followed.is_polled;
                    }
                }
            }
            Place::Missing => match (parent, path.file_name()) {
                (Some(parent), Some(name)) => {
                    let name = name.to_string_lossy().to_lowercase();
                    chain.keys.push(Key::Missing(parent).hash());
                    chain.keys.push(Key::MissingName(parent, &name).hash());
                }
                _ if is_drive(path) => chain.keys.push(Key::Drives.hash()),
                _ => chain.is_polled = true,
            },
            Place::Unreadable => chain.is_polled = true,
        }
        chain
    }

    fn is_journaled(&self, id: FileId) -> bool {
        self.volumes
            .get(&id.volume)
            .is_some_and(|volume| volume.journal.is_some())
    }

    fn look(&mut self, path: &Path) -> io::Result<Place> {
        let file = open(path, FILE_FLAG_OPEN_REPARSE_POINT)?;
        let id = self.identify(&file)?;
        let mut tag = FILE_ATTRIBUTE_TAG_INFO::default();
        query(&file, FileAttributeTagInfo, &mut tag)?;
        if tag.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT == 0 {
            return Ok(Place::Found { id, link: None });
        }
        let Ok(file) = open(path, 0) else {
            return Ok(Place::Unreadable);
        };
        let target = self.identify(&file)?;
        let link = (target != id)
            .then(|| final_path(&file, VOLUME_NAME_DOS))
            .transpose()?
            .map(|target_path| (target, PathBuf::from(target_path)));
        Ok(Place::Found { id, link })
    }

    fn identify(&mut self, file: &File) -> io::Result<FileId> {
        let mut info = FILE_ID_INFO::default();
        query(file, FileIdInfo, &mut info)?;
        self.volumes
            .entry(info.VolumeSerialNumber)
            .or_insert_with(|| Volume::of(file));
        Ok(FileId {
            volume: info.VolumeSerialNumber,
            id: info.FileId.Identifier,
        })
    }
}

impl Volume {
    fn of(file: &File) -> Volume {
        let path = final_path(file, VOLUME_NAME_GUID)
            .ok()
            .and_then(|path| Some(PathBuf::from(&path[..=path.find('}')?])))
            .unwrap_or_default();
        let journal = Journal::open(&path)
            .inspect_err(|error| {
                log::info!(
                    target: "achievements",
                    "no change journal for {}, polling it: {error}",
                    path.display()
                )
            })
            .ok();
        Volume { path, journal }
    }
}

impl Journal {
    fn open(volume: &Path) -> io::Result<Journal> {
        let handle = open_volume(volume)?;
        let mut data = USN_JOURNAL_DATA_V0::default();
        control(
            &handle,
            FSCTL_QUERY_USN_JOURNAL,
            std::ptr::null(),
            0,
            (&raw mut data).cast(),
            size_of_val(&data),
        )?;
        let mut journal = Journal {
            id: data.UsnJournalID,
            next: data.NextUsn,
        };
        journal.read(&handle, 0)?;
        Ok(journal)
    }

    fn read(&mut self, handle: &File, volume: u64) -> io::Result<Vec<Event>> {
        let mut buffer = vec![0u64; BUFFER_WORDS];
        let mut events = Vec::new();
        loop {
            let request = READ_USN_JOURNAL_DATA_V1 {
                StartUsn: self.next,
                ReasonMask: WATCHED,
                ReturnOnlyOnClose: 0,
                Timeout: 0,
                BytesToWaitFor: 0,
                UsnJournalID: self.id,
                MinMajorVersion: 2,
                MaxMajorVersion: 3,
            };
            let read = control(
                handle,
                FSCTL_READ_UNPRIVILEGED_USN_JOURNAL,
                (&raw const request).cast(),
                size_of_val(&request),
                buffer.as_mut_ptr().cast(),
                size_of_val(buffer.as_slice()),
            )?;
            let bytes = unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), read) };
            let (next, records) = bytes
                .split_first_chunk()
                .ok_or(io::ErrorKind::UnexpectedEof)?;
            let next = i64::from_le_bytes(*next);
            if records.is_empty() || next == self.next {
                self.next = next;
                return Ok(events);
            }
            self.next = next;
            parse(records, volume, &mut events)?;
        }
    }
}

fn parse(mut records: &[u8], volume: u64, events: &mut Vec<Event>) -> io::Result<()> {
    fn field<const N: usize>(record: &[u8], at: usize) -> io::Result<[u8; N]> {
        record
            .get(at..)
            .and_then(<[u8]>::first_chunk)
            .copied()
            .ok_or_else(|| io::ErrorKind::InvalidData.into())
    }
    while !records.is_empty() {
        let length = u32::from_le_bytes(field(records, 0)?) as usize;
        if length == 0 || length > records.len() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let (record, rest) = records.split_at(length);
        records = rest;
        let id_bytes = match u16::from_le_bytes(field(record, 4)?) {
            2 => 8,
            3 => 16,
            _ => return Err(io::ErrorKind::InvalidData.into()),
        };
        let id = |at: usize| -> io::Result<FileId> {
            let mut id = [0; 16];
            id[..8].copy_from_slice(&field::<8>(record, at)?);
            if id_bytes == 16 {
                id[8..].copy_from_slice(&field::<8>(record, at + 8)?);
            }
            Ok(FileId { volume, id })
        };
        let after_ids = 8 + 2 * id_bytes;
        events.push(Event {
            id: id(8)?,
            parent: id(8 + id_bytes)?,
            reason: u32::from_le_bytes(field(record, after_ids + 16)?),
            is_dir: u32::from_le_bytes(field(record, after_ids + 28)?) & FILE_ATTRIBUTE_DIRECTORY
                != 0,
        });
    }
    Ok(())
}

fn drives() -> u32 {
    unsafe { GetLogicalDrives() }
}

fn is_drive(path: &Path) -> bool {
    matches!(
        path.components().next(),
        Some(Component::Prefix(prefix))
            if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
    )
}

fn is_missing(error: &io::Error) -> bool {
    error.raw_os_error().is_some_and(|code| {
        [
            ERROR_FILE_NOT_FOUND,
            ERROR_PATH_NOT_FOUND,
            ERROR_INVALID_NAME,
        ]
        .contains(&(code as u32))
    })
}

fn is_gone(error: &io::Error) -> bool {
    is_missing(error) || error.raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32)
}

fn open(path: &Path, flags: u32) -> io::Result<File> {
    OpenOptions::new()
        .access_mode(0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | flags)
        .open(path)
}

fn open_volume(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .access_mode(FILE_TRAVERSE | SYNCHRONIZE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)
}

fn query<T>(file: &File, class: FILE_INFO_BY_HANDLE_CLASS, info: &mut T) -> io::Result<()> {
    let ok = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            class,
            (info as *mut T).cast(),
            size_of::<T>() as u32,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn control(
    file: &File,
    code: u32,
    input: *const c_void,
    input_bytes: usize,
    output: *mut c_void,
    output_bytes: usize,
) -> io::Result<usize> {
    let mut returned = 0;
    let ok = unsafe {
        DeviceIoControl(
            file.as_raw_handle(),
            code,
            input,
            input_bytes as u32,
            output,
            output_bytes as u32,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(returned as usize)
}

fn final_path(file: &File, flags: u32) -> io::Result<String> {
    let mut buffer = vec![0u16; PATH_UNITS];
    loop {
        let length = unsafe {
            GetFinalPathNameByHandleW(
                file.as_raw_handle(),
                buffer.as_mut_ptr(),
                buffer.len() as u32,
                flags,
            )
        } as usize;
        if length == 0 {
            return Err(io::Error::last_os_error());
        }
        if length < buffer.len() {
            let path = String::from_utf16_lossy(&buffer[..length]);
            if flags == VOLUME_NAME_GUID {
                return Ok(path);
            }
            return Ok(match path.strip_prefix(r"\\?\UNC\") {
                Some(rest) => format!(r"\\{rest}"),
                None => path.strip_prefix(r"\\?\").unwrap_or(&path).to_string(),
            });
        }
        buffer.resize(length + 1, 0);
    }
}

fn path_by_id(volume: &File, id: FileId) -> io::Result<String> {
    let descriptor = FILE_ID_DESCRIPTOR {
        dwSize: size_of::<FILE_ID_DESCRIPTOR>() as u32,
        Type: ExtendedFileIdType,
        Anonymous: FILE_ID_DESCRIPTOR_0 {
            ExtendedFileId: FILE_ID_128 { Identifier: id.id },
        },
    };
    let handle = unsafe {
        OpenFileById(
            volume.as_raw_handle(),
            &descriptor,
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    let file = unsafe { File::from_raw_handle(handle) };
    final_path(&file, VOLUME_NAME_DOS).map(|path| path.to_lowercase())
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let path =
                std::env::temp_dir().join(format!("hydra-watch-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Folder(path)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn tracker(notes: &[(u32, Note)]) -> Option<Tracker<u32>> {
        let mut tracker = Tracker::new();
        if !tracker.has_journal(&std::env::temp_dir()) {
            eprintln!("skipped: no change journal here");
            return None;
        }
        for (unit, note) in notes {
            assert!(tracker.watch(unit, std::slice::from_ref(note)));
        }
        assert!(tracker.changed().unwrap().is_empty());
        Some(tracker)
    }

    fn rewatch(tracker: &mut Tracker<u32>, unit: u32, path: &Path) {
        assert!(tracker.watch(&unit, &[Note::Path(path.to_path_buf())]));
    }

    fn assert_hit(tracker: &mut Tracker<u32>, expected: &[u32], what: &str) {
        let mut hits: Vec<u32> = tracker.changed().unwrap().into_iter().collect();
        hits.sort_unstable();
        assert_eq!(hits, expected, "{what}");
    }

    #[test]
    fn a_missing_file_is_seen_through_its_whole_life() {
        let folder = Folder::new("life");
        let file = folder.0.join("Achievements.json");
        let other = folder.0.join("other.json");
        let Some(mut tracker) = tracker(&[
            (1, Note::Path(file.clone())),
            (2, Note::Path(other.clone())),
        ]) else {
            return;
        };
        std::fs::write(folder.0.join("noise.txt"), "x").unwrap();
        assert_hit(&mut tracker, &[], "an unrelated file");
        std::fs::write(folder.0.join("achievements.JSON"), "a").unwrap();
        assert_hit(&mut tracker, &[1], "created with another case");
        rewatch(&mut tracker, 1, &file);
        assert_hit(&mut tracker, &[], "nothing happened");
        std::fs::write(&file, "ab").unwrap();
        assert_hit(&mut tracker, &[1], "rewritten");
        let temporary = folder.0.join("achievements.tmp");
        std::fs::write(&temporary, "abc").unwrap();
        assert_hit(&mut tracker, &[], "a temporary file");
        std::fs::rename(&temporary, &file).unwrap();
        assert_hit(&mut tracker, &[1], "renamed over");
        rewatch(&mut tracker, 1, &file);
        std::fs::write(&file, "abcd").unwrap();
        assert_hit(&mut tracker, &[1], "written after the rename");
        std::fs::rename(&file, &other).unwrap();
        assert_hit(&mut tracker, &[1, 2], "renamed to the other path");
        rewatch(&mut tracker, 1, &file);
        rewatch(&mut tracker, 2, &other);
        std::fs::remove_file(&other).unwrap();
        assert_hit(&mut tracker, &[2], "deleted");
    }

    #[test]
    fn a_file_held_open_is_looked_at_until_it_closes() {
        let folder = Folder::new("open");
        let path = folder.0.join("achievements.ini");
        std::fs::write(&path, "a").unwrap();
        let Some(mut tracker) = tracker(&[(1, Note::Path(path.clone()))]) else {
            return;
        };
        let mut writer = OpenOptions::new().append(true).open(&path).unwrap();
        assert_hit(&mut tracker, &[], "opened");
        for _ in 0..3 {
            writer.write_all(b"b").unwrap();
            assert_hit(&mut tracker, &[1], "appended");
            assert_hit(&mut tracker, &[1], "still open");
        }
        drop(writer);
        assert_hit(&mut tracker, &[1], "closed");
        assert_hit(&mut tracker, &[], "idle again");
    }

    #[test]
    fn a_file_created_and_held_open_is_followed() {
        let folder = Folder::new("held");
        let path = folder.0.join("achievements.ini");
        let Some(mut tracker) = tracker(&[(1, Note::Path(path.clone()))]) else {
            return;
        };
        let mut writer = File::create(&path).unwrap();
        assert_hit(&mut tracker, &[1], "created");
        rewatch(&mut tracker, 1, &path);
        writer.write_all(b"a").unwrap();
        assert_hit(&mut tracker, &[1], "first write");
        writer.write_all(b"b").unwrap();
        assert_hit(&mut tracker, &[1], "a write without a record");
        drop(writer);
        assert_hit(&mut tracker, &[1], "closed");
        assert_hit(&mut tracker, &[], "idle again");
    }

    #[test]
    fn a_closed_write_has_its_new_time_when_it_is_seen() {
        let folder = Folder::new("time");
        let path = folder.0.join("achievements.ini");
        std::fs::write(&path, "a").unwrap();
        let Some(mut tracker) = tracker(&[(1, Note::Path(path.clone()))]) else {
            return;
        };
        let modified = || std::fs::metadata(&path).unwrap().modified().unwrap();
        for round in 0..200 {
            let before = modified();
            std::thread::sleep(std::time::Duration::from_millis(1));
            std::fs::write(&path, round.to_string()).unwrap();
            assert_hit(&mut tracker, &[1], "written");
            assert!(modified() > before, "round {round}");
        }
    }

    #[test]
    fn missing_folders_are_followed_as_they_appear() {
        let folder = Folder::new("appears");
        let saves = folder.0.join("GSE Saves");
        let path = saves.join("400").join("a.json");
        let Some(mut tracker) = tracker(&[(1, Note::Path(path.clone()))]) else {
            return;
        };
        std::fs::create_dir(&saves).unwrap();
        assert_hit(&mut tracker, &[1], "the first folder");
        rewatch(&mut tracker, 1, &path);
        std::fs::create_dir(saves.join("620")).unwrap();
        assert_hit(&mut tracker, &[], "another game's folder");
        std::fs::create_dir(saves.join("400")).unwrap();
        std::fs::write(&path, "a").unwrap();
        assert_hit(&mut tracker, &[1], "the folder and its file");
        rewatch(&mut tracker, 1, &path);
        std::fs::rename(&saves, folder.0.join("moved")).unwrap();
        assert_hit(&mut tracker, &[1], "an ancestor renamed");
        rewatch(&mut tracker, 1, &path);
        std::fs::rename(folder.0.join("moved"), &saves).unwrap();
        assert_hit(&mut tracker, &[1], "an ancestor renamed back");
    }

    #[test]
    fn watched_folders_can_be_renamed_and_deleted() {
        let folder = Folder::new("delete");
        let game = folder.0.join("Game");
        let path = game.join("bin").join("user_stats.ini");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "a").unwrap();
        let Some(mut tracker) = tracker(&[(1, Note::Path(path.clone()))]) else {
            return;
        };
        std::fs::rename(&game, folder.0.join("Renamed")).unwrap();
        std::fs::rename(folder.0.join("Renamed"), &game).unwrap();
        assert_hit(&mut tracker, &[1], "renamed and back");
        std::fs::remove_dir_all(&game).unwrap();
        assert!(!game.exists());
        std::fs::remove_dir(&folder.0).unwrap();
        assert_hit(&mut tracker, &[1], "deleted");
    }

    #[test]
    fn lists_and_trees_see_new_entries() {
        let folder = Folder::new("lists");
        let root = folder.0.join("Game");
        let deep = root.join("a").join("b");
        std::fs::create_dir_all(&deep).unwrap();
        let tree = Note::Tree {
            root: crate::achievement_game_files::real_path(&root).unwrap(),
            name: "steam_settings",
        };
        let Some(mut tracker) = tracker(&[(1, Note::List(root.clone())), (2, tree)]) else {
            return;
        };
        std::fs::create_dir(root.join("c")).unwrap();
        assert_hit(&mut tracker, &[1], "an entry");
        std::fs::create_dir(deep.join("c")).unwrap();
        assert_hit(&mut tracker, &[], "a deep folder");
        std::fs::create_dir(deep.join("steam_settings")).unwrap();
        assert_hit(&mut tracker, &[2], "a deep steam_settings");
        std::fs::create_dir_all(folder.0.join("other").join("steam_settings")).unwrap();
        assert_hit(&mut tracker, &[], "outside");
        std::fs::rename(folder.0.join("other"), root.join("a").join("moved")).unwrap();
        assert_hit(&mut tracker, &[2], "moved in");
    }

    #[test]
    fn a_junction_is_followed_to_its_target() {
        let folder = Folder::new("junction");
        let target = folder.0.join("target");
        let link = folder.0.join("link");
        std::fs::create_dir(&target).unwrap();
        std::fs::write(target.join("a.ini"), "a").unwrap();
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args([&link, &target])
            .output()
            .unwrap();
        assert!(made.status.success());
        let Some(mut tracker) = tracker(&[(1, Note::Path(link.join("a.ini")))]) else {
            return;
        };
        std::fs::write(target.join("a.ini"), "b").unwrap();
        assert_hit(&mut tracker, &[1], "written in the target");
        std::fs::remove_dir(&link).unwrap();
        assert_hit(&mut tracker, &[1], "the junction removed");
    }

    #[test]
    fn paths_without_a_journal_are_polled() {
        let mut tracker = Tracker::new();
        let path = PathBuf::from(r"\\?\GLOBALROOT\Device\Null\a.ini");
        assert!(!tracker.watch(&1, &[Note::Path(path)]));
        assert_eq!(tracker.polled().collect::<Vec<_>>(), [&1]);
        tracker.forget(&1);
        assert_eq!(tracker.polled().count(), 0);
    }

    #[test]
    fn a_volume_that_loses_its_journal_is_polled() {
        let folder = Folder::new("lost");
        let path = folder.0.join("a.ini");
        let Some(mut tracker) = tracker(&[(1, Note::Path(path.clone()))]) else {
            return;
        };
        for volume in tracker.volumes.values_mut() {
            volume.journal.as_mut().unwrap().id ^= 1;
        }
        assert!(tracker.changed().is_err());
        for volume in tracker.volumes.values_mut() {
            volume.journal = None;
        }
        assert!(!tracker.watch(&1, &[Note::Path(path)]));
        assert_eq!(tracker.polled().collect::<Vec<_>>(), [&1]);
    }

    #[test]
    fn forgotten_units_leave_nothing_behind() {
        let folder = Folder::new("forget");
        let Some(mut tracker) = tracker(&[(1, Note::Path(folder.0.join("a.ini")))]) else {
            return;
        };
        tracker.forget(&1);
        assert!(tracker.watchers.is_empty() && tracker.units.is_empty());
        assert!(tracker.numbers.is_empty());
        std::fs::write(folder.0.join("a.ini"), "a").unwrap();
        assert_hit(&mut tracker, &[], "nobody is watching");
    }
}
