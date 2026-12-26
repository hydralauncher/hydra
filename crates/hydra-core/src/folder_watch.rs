use std::collections::{HashMap, HashSet};
use std::ffi::{CString, OsStr, OsString};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use inotify::{EventMask, Inotify, WatchDescriptor, WatchMask};

use crate::file_notes::Note;

const MAX_FOLDERS: usize = 4096;
const MAX_LINKS: usize = 16;
const MAX_CHAINS: usize = 4096;
const BUFFER_BYTES: usize = 16 * 1024;
const MOUNTS: &str = "/proc/self/mounts";

const LOCAL_FILESYSTEMS: [u32; 12] = [
    0xEF53,
    0x9123_683E,
    0x5846_5342,
    0x0102_1994,
    0xF2F5_2010,
    0x2FC1_2FC1,
    0x794C_7630,
    0xCA45_1A4E,
    0x7366_746E,
    0x4D44,
    0x2011_BAB0,
    0x3153_464A,
];

fn hash_of(key: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    hasher.finish()
}

#[derive(Hash)]
enum Key<'a> {
    Folder(u32),
    Entries(u32),
    Name(u32, &'a OsStr),
}

struct Folder {
    descriptor: WatchDescriptor,
    path: PathBuf,
    units: u32,
}

#[derive(Default)]
struct Folders {
    by_number: HashMap<u32, Folder>,
    by_path: HashMap<PathBuf, u32>,
    by_descriptor: HashMap<WatchDescriptor, u32>,
    last_number: u32,
    is_changed: bool,
}

#[derive(Clone, Default)]
struct Chain {
    keys: Vec<u64>,
    folders: Vec<u32>,
    end: Option<PathBuf>,
    is_polled: bool,
}

impl Chain {
    fn add(&mut self, other: &Chain) {
        self.keys.extend(&other.keys);
        self.folders.extend(&other.folders);
        self.is_polled |= other.is_polled;
    }
}

struct Watched<U> {
    unit: U,
    keys: Vec<u64>,
    folders: Vec<u32>,
    is_polled: bool,
}

pub struct Tracker<U> {
    inotify: Option<Inotify>,
    mounts: Vec<u8>,
    folders: Folders,
    chains: HashMap<PathBuf, Arc<Chain>>,
    watchers: HashMap<u64, Vec<u32>>,
    numbers: HashMap<U, u32>,
    units: HashMap<u32, Watched<U>>,
    last_number: u32,
    again: HashSet<U>,
}

struct Event {
    descriptor: WatchDescriptor,
    mask: EventMask,
    name: Option<OsString>,
}

impl<U: Clone + Eq + Hash> Tracker<U> {
    pub const SEES_TREES: bool = false;

    pub fn new() -> Self {
        Tracker {
            inotify: Inotify::init().ok(),
            mounts: std::fs::read(MOUNTS).unwrap_or_default(),
            folders: Folders::default(),
            chains: HashMap::new(),
            watchers: HashMap::new(),
            numbers: HashMap::new(),
            units: HashMap::new(),
            last_number: 0,
            again: HashSet::new(),
        }
    }

    pub fn has_journal(&mut self, _folder: &Path) -> bool {
        self.inotify.is_some()
    }

    pub fn changed(&mut self) -> io::Result<HashSet<U>> {
        self.chains = HashMap::new();
        let mut hits = std::mem::take(&mut self.again);
        let mounts = std::fs::read(MOUNTS).unwrap_or_default();
        if mounts != self.mounts {
            self.mounts = mounts;
            self.start_over(&mut hits);
        }
        let mut is_overflowed = false;
        for event in self.events()? {
            is_overflowed |= event.mask.contains(EventMask::Q_OVERFLOW);
            self.apply(event, &mut hits);
        }
        if is_overflowed {
            self.start_over(&mut hits);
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
        let mut found = Chain::default();
        self.folders.is_changed = false;
        for note in notes {
            let (Note::Path(path) | Note::List(path) | Note::Tree { root: path, .. }) = note;
            let chain = self.follow(path, 0);
            found.add(&chain);
            if let (Note::List(_), Some(folder)) = (note, &chain.end) {
                match self.folder(folder) {
                    Ok(Some(number)) => {
                        found.folders.push(number);
                        found.keys.push(hash_of(Key::Entries(number)));
                    }
                    Ok(None) => {}
                    Err(_) => found.is_polled = true,
                }
            }
        }
        if self.folders.is_changed {
            self.again.insert(unit.clone());
        }
        let Chain {
            mut keys,
            mut folders,
            is_polled,
            ..
        } = found;
        folders.sort_unstable();
        folders.dedup();
        keys.extend(folders.iter().map(|&number| hash_of(Key::Folder(number))));
        keys.sort_unstable();
        keys.dedup();
        keys.shrink_to_fit();
        let number = *self.numbers.entry(unit.clone()).or_insert_with(|| {
            self.last_number += 1;
            self.last_number
        });
        for folder in &folders {
            if let Some(folder) = self.folders.by_number.get_mut(folder) {
                folder.units += 1;
            }
        }
        self.drop_keys(number);
        for key in &keys {
            self.watchers.entry(*key).or_default().push(number);
        }
        self.units.insert(
            number,
            Watched {
                unit: unit.clone(),
                keys,
                folders,
                is_polled,
            },
        );
        !is_polled
    }

    pub fn forget(&mut self, unit: &U) {
        if let Some(number) = self.numbers.remove(unit) {
            self.drop_keys(number);
        }
        self.again.remove(unit);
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
        for number in watched.folders {
            let Some(folder) = self.folders.by_number.get_mut(&number) else {
                continue;
            };
            folder.units -= 1;
            if folder.units == 0 {
                self.stop_watching(number);
            }
        }
    }

    fn stop_watching(&mut self, number: u32) {
        let Some(folder) = self.folders.by_number.remove(&number) else {
            return;
        };
        if self.folders.by_path.get(&folder.path) == Some(&number) {
            self.folders.by_path.remove(&folder.path);
        }
        if self.folders.by_descriptor.get(&folder.descriptor) == Some(&number) {
            self.folders.by_descriptor.remove(&folder.descriptor);
            if let Some(inotify) = &self.inotify {
                let _ = inotify.watches().remove(folder.descriptor);
            }
        }
        self.chains = HashMap::new();
    }

    fn hit(&self, key: Key, hits: &mut HashSet<U>) {
        let units = self.watchers.get(&hash_of(key)).into_iter().flatten();
        hits.extend(units.filter_map(|number| Some(self.units.get(number)?.unit.clone())));
    }

    fn start_over(&mut self, hits: &mut HashSet<U>) {
        hits.extend(self.units.values().map(|watched| watched.unit.clone()));
        self.folders.by_path = HashMap::new();
    }

    fn events(&mut self) -> io::Result<Vec<Event>> {
        let Some(inotify) = &mut self.inotify else {
            return Err(io::ErrorKind::Unsupported.into());
        };
        let mut buffer = vec![0; BUFFER_BYTES];
        let mut events = Vec::new();
        loop {
            match inotify.read_events(&mut buffer) {
                Ok(read) => {
                    let before = events.len();
                    events.extend(read.map(|event| Event {
                        descriptor: event.wd,
                        mask: event.mask,
                        name: event.name.map(OsStr::to_os_string),
                    }));
                    if events.len() == before {
                        return Ok(events);
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(events),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(error),
            }
        }
    }

    fn apply(&mut self, event: Event, hits: &mut HashSet<U>) {
        let Some(&number) = self.folders.by_descriptor.get(&event.descriptor) else {
            return;
        };
        if event.mask.contains(EventMask::IGNORED) {
            self.hit(Key::Folder(number), hits);
            self.folders.by_descriptor.remove(&event.descriptor);
            self.folders.by_path.retain(|_, known| *known != number);
            return;
        }
        let Some(name) = &event.name else {
            return;
        };
        self.hit(Key::Name(number, name), hits);
        let is_structural = event.mask.intersects(
            EventMask::CREATE | EventMask::DELETE | EventMask::MOVED_FROM | EventMask::MOVED_TO,
        );
        if !is_structural {
            return;
        }
        self.hit(Key::Entries(number), hits);
        if event.mask.contains(EventMask::ISDIR)
            && let Some(folder) = self.folders.by_number.get(&number)
        {
            let moved = folder.path.join(name);
            let by_path = &mut self.folders.by_path;
            by_path.retain(|path, _| !path.starts_with(&moved));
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
            Some(folder) => Arc::new(self.extend(&absolute, &folder, links)),
            None => Arc::new(Chain {
                end: Some(absolute),
                ..Chain::default()
            }),
        };
        if self.chains.len() >= MAX_CHAINS {
            self.chains = HashMap::new();
        }
        self.chains.insert(path.to_path_buf(), chain.clone());
        chain
    }

    fn extend(&mut self, path: &Path, folder: &Chain, links: usize) -> Chain {
        let mut chain = folder.clone();
        let Some(parent) = chain.end.take() else {
            return chain;
        };
        let Some(name) = path.file_name() else {
            chain.end = Some(parent.parent().map_or(parent.clone(), Path::to_path_buf));
            return chain;
        };
        match self.folder(&parent) {
            Ok(Some(number)) => {
                chain.folders.push(number);
                chain.keys.push(hash_of(Key::Name(number, name)));
            }
            Ok(None) => return chain,
            Err(_) => chain.is_polled = true,
        }
        let place = parent.join(name);
        let kind = match std::fs::symlink_metadata(&place) {
            Ok(metadata) => metadata.file_type(),
            Err(error) => {
                chain.is_polled |= !is_missing(&error);
                return chain;
            }
        };
        if !kind.is_symlink() {
            chain.end = Some(place);
            return chain;
        }
        match std::fs::read_link(&place) {
            Ok(target) if links < MAX_LINKS => {
                let followed = self.follow(&parent.join(target), links + 1);
                chain.add(&followed);
                chain.end.clone_from(&followed.end);
            }
            _ => chain.is_polled = true,
        }
        chain
    }

    fn folder(&mut self, path: &Path) -> io::Result<Option<u32>> {
        if let Some(number) = self.folders.by_path.get(path) {
            return Ok(Some(*number));
        }
        let Some(inotify) = &self.inotify else {
            return Err(io::ErrorKind::Unsupported.into());
        };
        if self.folders.by_number.len() >= MAX_FOLDERS || !is_local(path) {
            return Err(io::ErrorKind::Unsupported.into());
        }
        let mask = WatchMask::CREATE
            | WatchMask::DELETE
            | WatchMask::MOVED_FROM
            | WatchMask::MOVED_TO
            | WatchMask::MODIFY
            | WatchMask::CLOSE_WRITE
            | WatchMask::ATTRIB
            | WatchMask::ONLYDIR
            | WatchMask::EXCL_UNLINK;
        let descriptor = match inotify.watches().add(path, mask) {
            Ok(descriptor) => descriptor,
            Err(error) if is_missing(&error) => return Ok(None),
            Err(error) => return Err(error),
        };
        self.folders.is_changed = true;
        let known = self.folders.by_descriptor.get(&descriptor).copied();
        let number = known.unwrap_or_else(|| {
            self.folders.last_number += 1;
            self.folders.last_number
        });
        self.folders
            .by_descriptor
            .insert(descriptor.clone(), number);
        let units = self.folders.by_number.get(&number).map_or(0, |f| f.units);
        let folder = Folder {
            descriptor,
            path: path.to_path_buf(),
            units,
        };
        self.folders.by_number.insert(number, folder);
        self.folders.by_path.insert(path.to_path_buf(), number);
        Ok(Some(number))
    }
}

fn is_missing(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
    )
}

fn is_local(path: &Path) -> bool {
    let Ok(path) = CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    let mut status = std::mem::MaybeUninit::<libc::statfs>::uninit();
    if unsafe { libc::statfs(path.as_ptr(), status.as_mut_ptr()) } != 0 {
        return io::Error::last_os_error().kind() == io::ErrorKind::NotFound;
    }
    let kind = unsafe { status.assume_init() }.f_type as u32;
    LOCAL_FILESYSTEMS.contains(&kind)
}

#[cfg(test)]
mod tests {
    use std::fs::{File, OpenOptions};
    use std::io::Write;
    use std::os::unix::fs::symlink;

    use super::*;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let path =
                std::env::temp_dir().join(format!("hydra-watch-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Scratch(path.canonicalize().unwrap())
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn assert_hit(tracker: &mut Tracker<u32>, expected: &[u32], what: &str) {
        let mut hits: Vec<u32> = tracker.changed().unwrap().into_iter().collect();
        hits.sort_unstable();
        assert_eq!(hits, expected, "{what}");
    }

    fn watch(tracker: &mut Tracker<u32>, unit: u32, path: &Path) {
        tracker.watch(&unit, &[Note::Path(path.to_path_buf())]);
        assert!(tracker.watch(&unit, &[Note::Path(path.to_path_buf())]));
        tracker.again.clear();
    }

    #[test]
    fn a_missing_file_is_seen_through_its_whole_life() {
        let folder = Scratch::new("life");
        let file = folder.0.join("achievements.json");
        let other = folder.0.join("other.json");
        let mut tracker = Tracker::new();
        watch(&mut tracker, 1, &file);
        watch(&mut tracker, 2, &other);
        std::fs::write(folder.0.join("noise.txt"), "x").unwrap();
        assert_hit(&mut tracker, &[], "an unrelated file");
        std::fs::write(&file, "a").unwrap();
        assert_hit(&mut tracker, &[1], "created");
        assert_hit(&mut tracker, &[], "nothing happened");
        std::fs::write(&file, "ab").unwrap();
        assert_hit(&mut tracker, &[1], "rewritten");
        let temporary = folder.0.join("achievements.tmp");
        std::fs::write(&temporary, "abc").unwrap();
        assert_hit(&mut tracker, &[], "a temporary file");
        std::fs::rename(&temporary, &file).unwrap();
        assert_hit(&mut tracker, &[1], "renamed over");
        std::fs::write(&file, "abcd").unwrap();
        assert_hit(&mut tracker, &[1], "written after the rename");
        std::fs::rename(&file, &other).unwrap();
        assert_hit(&mut tracker, &[1, 2], "renamed to the other path");
        std::fs::remove_file(&other).unwrap();
        assert_hit(&mut tracker, &[2], "deleted");
    }

    #[test]
    fn writes_to_an_open_file_are_seen() {
        let folder = Scratch::new("open");
        let path = folder.0.join("achievements.ini");
        let mut tracker = Tracker::new();
        watch(&mut tracker, 1, &path);
        let mut writer = File::create(&path).unwrap();
        assert_hit(&mut tracker, &[1], "created");
        for _ in 0..3 {
            writer.write_all(b"b").unwrap();
            assert_hit(&mut tracker, &[1], "written");
            assert_hit(&mut tracker, &[], "idle");
        }
        drop(writer);
        assert_hit(&mut tracker, &[1], "closed");
        drop(OpenOptions::new().read(true).open(&path).unwrap());
        assert_hit(&mut tracker, &[], "read");
    }

    #[test]
    fn missing_folders_are_followed_as_they_appear() {
        let folder = Scratch::new("appears");
        let saves = folder.0.join("GSE Saves");
        let path = saves.join("400").join("a.json");
        let mut tracker = Tracker::new();
        watch(&mut tracker, 1, &path);
        std::fs::create_dir(&saves).unwrap();
        assert_hit(&mut tracker, &[1], "the first folder");
        watch(&mut tracker, 1, &path);
        std::fs::create_dir(saves.join("620")).unwrap();
        assert_hit(&mut tracker, &[], "another game's folder");
        std::fs::create_dir(saves.join("400")).unwrap();
        std::fs::write(&path, "a").unwrap();
        assert_hit(&mut tracker, &[1], "the folder and its file");
        watch(&mut tracker, 1, &path);
        std::fs::rename(&saves, folder.0.join("moved")).unwrap();
        assert_hit(&mut tracker, &[1], "an ancestor renamed");
        watch(&mut tracker, 1, &path);
        std::fs::rename(folder.0.join("moved"), &saves).unwrap();
        assert_hit(&mut tracker, &[1], "an ancestor renamed back");
        watch(&mut tracker, 1, &path);
        std::fs::write(&path, "ab").unwrap();
        assert_hit(&mut tracker, &[1], "written after both");
        std::fs::remove_dir_all(&saves).unwrap();
        assert_hit(&mut tracker, &[1], "deleted");
        watch(&mut tracker, 1, &path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        assert_hit(&mut tracker, &[1], "made again");
    }

    #[test]
    fn a_file_made_before_its_folder_was_watched_is_looked_at_again() {
        let folder = Scratch::new("race");
        let path = folder.0.join("a.json");
        let mut tracker = Tracker::new();
        std::fs::write(&path, "a").unwrap();
        assert!(tracker.watch(&1, &[Note::Path(path)]));
        assert_hit(&mut tracker, &[1], "a new watch");
        assert_hit(&mut tracker, &[], "settled");
    }

    #[test]
    fn lists_see_new_entries_only() {
        let folder = Scratch::new("lists");
        let mut tracker = Tracker::new();
        let notes = [Note::List(folder.0.clone())];
        tracker.watch(&1, &notes);
        tracker.changed().unwrap();
        std::fs::write(folder.0.join("a"), "a").unwrap();
        assert_hit(&mut tracker, &[1], "an entry");
        std::fs::write(folder.0.join("a"), "ab").unwrap();
        assert_hit(&mut tracker, &[], "its contents");
        std::fs::remove_file(folder.0.join("a")).unwrap();
        assert_hit(&mut tracker, &[1], "deleted");
    }

    #[test]
    fn links_are_followed_to_their_targets() {
        let folder = Scratch::new("links");
        let (target, link) = (folder.0.join("target"), folder.0.join("link"));
        std::fs::create_dir(&target).unwrap();
        symlink("./target", &link).unwrap();
        let mut tracker = Tracker::new();
        let path = link.join("a.ini");
        watch(&mut tracker, 1, &path);
        std::fs::write(target.join("a.ini"), "b").unwrap();
        assert_hit(&mut tracker, &[1], "written in the target");
        std::fs::remove_file(&link).unwrap();
        assert_hit(&mut tracker, &[1], "the link removed");
        symlink(&link, &link).unwrap();
        tracker.changed().unwrap();
        assert!(!tracker.watch(&1, &[Note::Path(path)]));
    }

    #[test]
    fn places_without_events_are_polled() {
        let mut tracker = Tracker::new();
        assert!(!tracker.watch(&1, &[Note::Path(PathBuf::from("/proc/self/none"))]));
        assert_eq!(tracker.polled().collect::<Vec<_>>(), [&1]);
        tracker.forget(&1);
        assert_eq!(tracker.polled().count(), 0);
    }

    #[test]
    fn forgotten_units_leave_nothing_behind() {
        let folder = Scratch::new("forget");
        let mut tracker = Tracker::new();
        watch(&mut tracker, 1, &folder.0.join("a.ini"));
        tracker.forget(&1);
        assert!(tracker.watchers.is_empty() && tracker.units.is_empty());
        assert!(tracker.numbers.is_empty() && tracker.folders.by_number.is_empty());
        assert!(tracker.folders.by_path.is_empty() && tracker.folders.by_descriptor.is_empty());
        std::fs::write(folder.0.join("a.ini"), "a").unwrap();
        assert_hit(&mut tracker, &[], "nobody is watching");
    }
}
