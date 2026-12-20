//! What the engine remembers between runs, in one folder: the DHT's nodes
//! (`session.state`) and, per torrent, its resume data (`<info hash>.resume`):
//! the metadata, the peers and the downloaded pieces. With it a download
//! continues after a restart without asking the swarm for the metadata again
//! or checking every file.
//!
//! Resume data says which pieces are on the disk, so the files are flushed
//! before it is written: after a power cut it never claims a piece the disk
//! lost. The writes happen on a thread of their own, in order.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, SystemTime};

const SESSION_FILE: &str = "session.state";
const RESUME_EXTENSION: &str = "resume";
/// Resume data nobody used for this long belongs to a torrent that is gone.
const MAX_AGE: Duration = Duration::from_secs(90 * 24 * 60 * 60);
/// File times are coarse on some disks.
const CLOCK_SLACK: Duration = Duration::from_secs(5);

enum Work {
    Save {
        hash: String,
        data: Vec<u8>,
        files: Vec<PathBuf>,
        /// Files written since then are flushed (None: all of them)
        since: Option<SystemTime>,
    },
    Forget {
        hash: String,
    },
}

pub struct Store {
    dir: PathBuf,
    sender: Option<mpsc::Sender<Work>>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Store {
    pub fn open(dir: PathBuf) -> std::io::Result<Self> {
        std::fs::create_dir_all(&dir)?;
        let (sender, receiver) = mpsc::channel();
        let folder = dir.clone();
        let thread = thread::Builder::new()
            .name("hydra-torrent-store".into())
            .spawn(move || {
                prune(&folder);
                for work in receiver {
                    run(&folder, work);
                }
            })?;
        Ok(Store {
            dir,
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

    pub fn resume(&self, hash: &str) -> Option<Vec<u8>> {
        std::fs::read(resume_path(&self.dir, hash)).ok()
    }

    pub fn save_resume(
        &self,
        hash: &str,
        data: Vec<u8>,
        files: Vec<PathBuf>,
        since: Option<SystemTime>,
    ) {
        self.send(Work::Save {
            hash: hash.to_string(),
            data,
            files,
            since,
        });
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

fn run(dir: &Path, work: Work) {
    match work {
        Work::Save {
            hash,
            data,
            files,
            since,
        } => {
            let result = files
                .iter()
                .try_for_each(|file| flush(file, since))
                .and_then(|_| write(&resume_path(dir, &hash), &data));
            if let Err(error) = result {
                log::warn!("Torrent resume data: {error}");
            }
        }
        Work::Forget { hash } => {
            let _ = std::fs::remove_file(resume_path(dir, &hash));
        }
    }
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

    #[test]
    fn saves_survive_a_reopen_and_a_forget_removes_them() {
        let dir = folder("reopen");
        let store = Store::open(dir.join("state")).unwrap();
        assert!(store.resume("aa").is_none());
        let download = dir.join("game.bin");
        std::fs::write(&download, b"piece").unwrap();
        let files = vec![download, dir.join("not-there-yet.bin")];
        store.save_resume("aa", b"first".to_vec(), files.clone(), None);
        store.save_resume("aa", b"second".to_vec(), files, Some(SystemTime::now()));
        store.save_resume("bb", b"other".to_vec(), vec![], None);
        store.save_session(b"nodes");
        drop(store);

        let store = Store::open(dir.join("state")).unwrap();
        assert_eq!(store.session().as_deref(), Some(b"nodes".as_slice()));
        assert_eq!(store.resume("aa").as_deref(), Some(b"second".as_slice()));
        store.forget("aa");
        drop(store);

        let store = Store::open(dir.join("state")).unwrap();
        assert!(store.resume("aa").is_none());
        assert!(store.resume("bb").is_some());
        drop(store);
        let _ = std::fs::remove_dir_all(dir);
    }
}
