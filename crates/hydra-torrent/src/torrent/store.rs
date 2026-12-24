//! What the engine remembers between runs, in one folder: the DHT's nodes
//! (`session.state`) and, per torrent, its resume data (`<info hash>.resume`):
//! the metadata, the peers and the downloaded pieces. With it a download
//! continues after a restart without asking the swarm for the metadata again
//! or, when nothing changed its files meanwhile, checking them.
//!
//! Resume data says which pieces are on the disk, so the files are flushed
//! before it is written: after a power cut it never claims a piece the disk
//! lost. A first line of JSON holds the files' sizes and times: files that
//! differ later (a crash, an edit) are checked. The writes happen on a thread
//! of their own, in order.

use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

const SESSION_FILE: &str = "session.state";
const RESUME_EXTENSION: &str = "resume";
/// Resume data nobody used for this long belongs to a torrent that is gone.
const MAX_AGE: Duration = Duration::from_secs(90 * 24 * 60 * 60);
/// File times are coarse on some disks.
const CLOCK_SLACK: Duration = Duration::from_secs(5);
/// Looking at the files holds up every torrent. Past this they are checked,
/// which does not.
const LOOK_LIMIT: Duration = Duration::from_secs(2);

/// A torrent's resume data to save.
#[derive(Clone)]
pub struct Record {
    pub hash: String,
    pub data: Vec<u8>,
    pub folder: String,
    pub finished: bool,
    pub files: Vec<PathBuf>,
    /// Files written since then are flushed (None: all of them)
    pub since: Option<SystemTime>,
}

/// A torrent's saved resume data.
pub struct StoredResume {
    pub data: Vec<u8>,
    finished: bool,
    folder: Value,
    files: Value,
}

impl StoredResume {
    fn read(mut bytes: Vec<u8>) -> Self {
        let line = bytes.iter().position(|b| *b == b'\n').unwrap_or(0);
        // without the line it is plain resume data
        let header = serde_json::from_slice::<Value>(&bytes[..line]).unwrap_or_default();
        if header.is_object() {
            bytes.drain(..=line);
        }
        StoredResume {
            data: bytes,
            finished: header["finished"] == true,
            folder: header["folder"].clone(),
            files: header["files"].clone(),
        }
    }

    /// Whether the files in `folder` need no check. Downloading a finished
    /// torrent again checks them: the user may be repairing them.
    pub fn is_trusted_in(&self, folder: &str, seed: bool) -> bool {
        (seed || !self.finished) && self.is_untouched_in(folder)
    }

    fn is_untouched_in(&self, folder: &str) -> bool {
        self.folder == folder
            && self.files.as_array().is_some_and(|files| {
                all_within(LOOK_LIMIT, files, |file| {
                    file[0]
                        .as_str()
                        .is_some_and(|p| *file == stamp(Path::new(p)))
                })
            })
    }
}

/// Whether every file passes `look` before `limit` is over. The time starts
/// after the first one, which may have to wake the disk up.
fn all_within(limit: Duration, files: &[Value], look: impl Fn(&Value) -> bool) -> bool {
    let Some((first, rest)) = files.split_first() else {
        return true;
    };
    if !look(first) {
        return false;
    }
    let start = Instant::now();
    rest.iter()
        .all(|file| start.elapsed() < limit && look(file))
}

/// A file's path, size and time (null when it is missing).
fn stamp(file: &Path) -> Value {
    let found = std::fs::metadata(file).ok().map(|metadata| {
        let modified = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        let since_epoch = modified.duration_since(SystemTime::UNIX_EPOCH);
        let nanos = since_epoch.map_or(0, |time| time.as_nanos() as u64);
        json!([metadata.len(), nanos])
    });
    json!([file.to_string_lossy(), found])
}

enum Work {
    Save(Record),
    Forget { hash: String },
}

/// The hashes whose last save failed.
type Failed = Arc<Mutex<HashSet<String>>>;

pub struct Store {
    dir: PathBuf,
    failed: Failed,
    sender: Option<mpsc::Sender<Work>>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Store {
    pub fn open(dir: PathBuf) -> std::io::Result<Self> {
        std::fs::create_dir_all(&dir)?;
        let (sender, receiver) = mpsc::channel();
        let folder = dir.clone();
        let failed = Failed::default();
        let failures = failed.clone();
        let thread = thread::Builder::new()
            .name("hydra-torrent-store".into())
            .spawn(move || {
                prune(&folder);
                for work in receiver {
                    run(&folder, work, &failures);
                }
            })?;
        Ok(Store {
            dir,
            failed,
            sender: Some(sender),
            thread: Some(thread),
        })
    }

    pub fn session(&self) -> Option<Vec<u8>> {
        std::fs::read(self.dir.join(SESSION_FILE)).ok()
    }

    pub fn save_session(&self, data: &[u8]) {
        if let Err(error) = write(&self.dir.join(SESSION_FILE), data) {
            log::warn!("Torrent session state: {error}");
        }
    }

    pub fn resume(&self, hash: &str) -> Option<StoredResume> {
        std::fs::read(resume_path(&self.dir, hash))
            .ok()
            .map(StoredResume::read)
    }

    pub fn save_resume(&self, record: Record) {
        self.send(Work::Save(record));
    }

    /// True once after a save of `hash` failed: it has to be saved again, its
    /// files flushed as if never before.
    pub fn take_failure(&self, hash: &str) -> bool {
        lock(&self.failed).remove(hash)
    }

    pub fn forget(&self, hash: &str) {
        self.send(Work::Forget {
            hash: hash.to_string(),
        });
    }

    fn send(&self, work: Work) {
        if let Some(sender) = &self.sender {
            let _ = sender.send(work);
        }
    }
}

impl Drop for Store {
    /// Waits for the pending writes.
    fn drop(&mut self) {
        self.sender = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn resume_path(dir: &Path, hash: &str) -> PathBuf {
    dir.join(format!("{hash}.{RESUME_EXTENSION}"))
}

fn lock(failed: &Failed) -> std::sync::MutexGuard<'_, HashSet<String>> {
    failed.lock().unwrap_or_else(|e| e.into_inner())
}

fn run(dir: &Path, work: Work, failed: &Failed) {
    match work {
        Work::Save(record) => {
            let result = save(dir, &record);
            let hash = record.hash;
            if let Err(error) = result {
                log::warn!("Torrent resume data: {error}");
                lock(failed).insert(hash);
            } else {
                lock(failed).remove(&hash);
            }
        }
        Work::Forget { hash } => {
            let _ = std::fs::remove_file(resume_path(dir, &hash));
            lock(failed).remove(&hash);
        }
    }
}

fn save(dir: &Path, record: &Record) -> std::io::Result<()> {
    for file in &record.files {
        flush(file, record.since)?;
    }
    let files: Vec<Value> = record.files.iter().map(|file| stamp(file)).collect();
    let header = json!({"folder": record.folder, "finished": record.finished, "files": files});
    let mut bytes = format!("{header}\n").into_bytes();
    bytes.extend_from_slice(&record.data);
    write(&resume_path(dir, &record.hash), &bytes)
}

fn flush(file: &Path, since: Option<SystemTime>) -> std::io::Result<()> {
    // a file the download did not reach yet has nothing to flush
    let Ok(metadata) = std::fs::metadata(file) else {
        return Ok(());
    };
    if let (Some(since), Ok(modified)) = (since, metadata.modified()) {
        if modified + CLOCK_SLACK < since {
            return Ok(());
        }
    }
    std::fs::OpenOptions::new()
        .write(true)
        .open(file)?
        .sync_data()
}

/// Whole or not at all.
fn write(path: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let temporary = path.with_extension("tmp");
    let mut file = std::fs::File::create(&temporary)?;
    file.write_all(data)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&temporary, path)
}

fn prune(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|modified| modified.elapsed().ok())
            .is_some_and(|age| age > MAX_AGE);
        if old && path.extension().is_some_and(|e| e == RESUME_EXTENSION) {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hydra-store-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn record(hash: &str, data: &[u8], files: Vec<PathBuf>) -> Record {
        Record {
            hash: hash.into(),
            data: data.to_vec(),
            folder: "downloads".into(),
            finished: false,
            files,
            since: None,
        }
    }

    #[test]
    fn saves_survive_a_reopen_and_a_forget_removes_them() {
        let dir = folder("reopen");
        let store = Store::open(dir.join("state")).unwrap();
        assert!(store.resume("aa").is_none());
        let download = dir.join("game.bin");
        std::fs::write(&download, b"piece").unwrap();
        let files = vec![download, dir.join("not-there-yet.bin")];
        store.save_resume(record("aa", b"first", files.clone()));
        store.save_resume(Record {
            since: Some(SystemTime::now()),
            ..record("aa", b"second", files)
        });
        store.save_resume(record("bb", b"other", vec![]));
        store.save_session(b"nodes");
        drop(store);

        let store = Store::open(dir.join("state")).unwrap();
        assert_eq!(store.session().as_deref(), Some(b"nodes".as_slice()));
        assert_eq!(store.resume("aa").unwrap().data, b"second");
        store.forget("aa");
        drop(store);

        let store = Store::open(dir.join("state")).unwrap();
        assert!(store.resume("aa").is_none());
        assert!(store.resume("bb").is_some());
        drop(store);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn only_untouched_files_are_trusted() {
        let dir = folder("untouched");
        let (first, second) = (dir.join("first.bin"), dir.join("second.bin"));
        let saved = || {
            let store = Store::open(dir.join("state")).unwrap();
            store.save_resume(record("aa", b"data", vec![first.clone(), second.clone()]));
            drop(store);
            Store::open(dir.join("state"))
                .unwrap()
                .resume("aa")
                .unwrap()
        };
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&first, b"piece").unwrap();
        assert!(saved().is_untouched_in("downloads"));
        assert!(!saved().is_untouched_in("elsewhere"));

        let before = saved();
        std::fs::write(&second, b"new").unwrap();
        assert!(!before.is_untouched_in("downloads"));

        let before = saved();
        let file = std::fs::File::options().write(true).open(&first).unwrap();
        file.set_modified(SystemTime::now() + Duration::from_secs(9))
            .unwrap();
        assert!(!before.is_untouched_in("downloads"));

        let before = saved();
        std::fs::remove_file(&first).unwrap();
        assert!(!before.is_untouched_in("downloads"));

        let plain = StoredResume::read(b"d4:infoe\n".to_vec());
        assert_eq!(plain.data, b"d4:infoe\n");
        assert!(!plain.is_untouched_in("downloads"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_first_look_is_not_timed() {
        let look = |count| all_within(Duration::ZERO, &vec![Value::Null; count], |_| true);
        assert!(look(0));
        assert!(look(1));
        assert!(!look(2));
    }

    #[test]
    fn only_a_repeated_download_of_a_finished_torrent_is_checked() {
        let dir = folder("trusted");
        let store = Store::open(dir.join("state")).unwrap();
        for finished in [false, true] {
            store.save_resume(Record {
                finished,
                ..record(&finished.to_string(), b"data", vec![])
            });
        }
        drop(store);
        let store = Store::open(dir.join("state")).unwrap();
        for (finished, seed, trusted) in [
            (false, false, true),
            (false, true, true),
            (true, false, false),
            (true, true, true),
        ] {
            let saved = store.resume(&finished.to_string()).unwrap();
            assert_eq!(saved.is_trusted_in("downloads", seed), trusted);
            assert!(!saved.is_trusted_in("elsewhere", seed));
        }
        drop(store);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_failed_save_is_reported_once() {
        let dir = folder("failed");
        let store = Store::open(dir.clone()).unwrap();
        // a folder where the file belongs: the save can't replace it
        let blocked = resume_path(&dir, "aa");
        std::fs::create_dir_all(blocked.join("inside")).unwrap();
        store.save_resume(record("aa", b"data", vec![]));
        store.save_resume(record("bb", b"data", vec![]));
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while store.resume("bb").is_none() && std::time::Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        assert!(store.take_failure("aa"));
        assert!(!store.take_failure("aa"));
        assert!(!store.take_failure("bb"));
        drop(store);
        let _ = std::fs::remove_dir_all(dir);
    }
}
