//! The files in the analytics folder. Every write is a new file renamed
//! over the old one, so a crash or power cut leaves the old or the new.

use std::fs::File;
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Nothing this crate writes is bigger.
const MAX_READ: u64 = 1024 * 1024;
const BUCKETS: u64 = 10_000;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    /// 0..10000, drawn once, never sent.
    pub bucket: u16,
    pub anonymous_id: String,
    /// The signed-in user's public id.
    #[serde(default)]
    pub user: Option<String>,
    /// `$identify` was queued for `user`.
    #[serde(default)]
    pub identified: bool,
    /// The day (since 1970) the counts below are of.
    #[serde(default)]
    pub day: i64,
    #[serde(default)]
    pub events: u32,
    #[serde(default)]
    pub errors: u32,
    /// The day the daily event went last (`once.rs`).
    #[serde(default)]
    pub active_day: i64,
}

impl State {
    pub fn draw() -> Self {
        // the low 48 bits of a v4 UUID are all random
        let random = Uuid::new_v4().as_u128() as u64 & 0xffff_ffff_ffff;
        State {
            bucket: (random % BUCKETS) as u16,
            anonymous_id: Uuid::new_v4().to_string(),
            user: None,
            identified: false,
            day: 0,
            events: 0,
            errors: 0,
            active_day: 0,
        }
    }

    fn is_valid(&self) -> bool {
        u64::from(self.bucket) < BUCKETS && Uuid::parse_str(&self.anonymous_id).is_ok()
    }
}

/// What to write; `None` leaves a file as it is.
#[derive(Default)]
pub struct Snapshot {
    pub state: Option<String>,
    pub queue: Option<String>,
    /// Empty removes the file.
    pub counters: Option<String>,
    /// The crash file's lines are in the queue now.
    pub remove_crashes: bool,
}

pub struct Files {
    dir: PathBuf,
}

impl Files {
    pub fn new(dir: PathBuf) -> Self {
        Files { dir }
    }

    pub fn crashes(&self) -> PathBuf {
        self.dir.join("crash.jsonl")
    }

    fn state(&self) -> PathBuf {
        self.dir.join("state.json")
    }

    fn queue(&self) -> PathBuf {
        self.dir.join("queue.jsonl")
    }

    fn counters(&self) -> PathBuf {
        self.dir.join("counters.json")
    }

    fn kept(&self) -> PathBuf {
        self.dir.join("kept.json")
    }

    /// What earlier runs of a program that runs once per request left
    /// (`once.rs`).
    pub fn load_kept(&self) -> Option<String> {
        read(&self.kept()).ok()
    }

    /// False when it can't be written (a full disk). The old copy goes then:
    /// what it holds may be sent already, and would be again in every run.
    pub fn save_kept(&self, text: &str) -> bool {
        self.create();
        let written = write(&self.kept(), text).is_ok();
        if !written {
            let _ = std::fs::remove_file(self.kept());
        }
        written
    }

    /// Held by a run that sends, and by one that wipes: a wipe comes before
    /// the send's last look at the folder, or after the send. The file is
    /// beside the folder, which a wipe deletes. `None` when it can't be made.
    pub fn lock(&self) -> Option<File> {
        let file = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.dir.with_extension("lock"))
            .ok()?;
        file.lock().ok()?;
        Some(file)
    }

    pub fn has_kept(&self) -> bool {
        self.kept().exists()
    }

    /// The stored state, or a new one, stored. `None` when the folder can't be
    /// used: an install that can't keep its bucket is never tracked.
    pub fn load_state(&self) -> Option<State> {
        match read(&self.state()) {
            Ok(text) => {
                if let Some(state) = serde_json::from_str::<State>(&text)
                    .ok()
                    .filter(State::is_valid)
                {
                    return Some(state);
                }
            }
            // not text: what a failing disk left
            Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::InvalidData) => {}
            Err(_) => return None,
        }
        let state = State::draw();
        std::fs::create_dir_all(&self.dir).ok()?;
        let text = serde_json::to_string(&state).ok()?;
        write(&self.state(), &text).ok()?;
        Some(state)
    }

    /// The queue's lines, the last session's summary, and its crashes.
    pub fn load_leftovers(&self) -> (String, String, String) {
        let text = |path: &Path| read(path).unwrap_or_default();
        (
            text(&self.queue()),
            text(&self.counters()),
            text(&self.crashes()),
        )
    }

    /// The queue first: a crash in between sends something twice rather than
    /// never. False when the queue can't be written (a full disk).
    pub fn save(&self, snapshot: &Snapshot) -> bool {
        let put = |path: &Path, text: &Option<String>| match text.as_deref() {
            None => true,
            Some("") => {
                let _ = std::fs::remove_file(path);
                true
            }
            Some(text) => write(path, text).is_ok(),
        };
        let queued = put(&self.queue(), &snapshot.queue);
        put(&self.counters(), &snapshot.counters);
        put(&self.state(), &snapshot.state);
        if snapshot.remove_crashes {
            let _ = std::fs::remove_file(self.crashes());
        }
        queued
    }

    /// Everything but the state.
    pub fn remove_events(&self) {
        for path in [self.queue(), self.counters(), self.kept(), self.crashes()] {
            let _ = std::fs::remove_file(path);
        }
    }

    /// The folder: a crash handler can't make it.
    pub fn create(&self) {
        let _ = std::fs::create_dir_all(&self.dir);
    }

    pub fn exists(&self) -> bool {
        self.dir.exists()
    }

    /// Opting out: nothing stays.
    pub fn wipe(&self) {
        self.remove_events();
        for path in [self.state(), self.queue(), self.counters(), self.kept()] {
            let _ = std::fs::remove_file(temporary(&path));
        }
        let _ = std::fs::remove_file(self.state());
        let _ = std::fs::remove_dir(&self.dir);
    }
}

fn temporary(path: &Path) -> PathBuf {
    path.with_extension("tmp")
}

fn read(path: &Path) -> std::io::Result<String> {
    let mut text = String::new();
    std::fs::File::open(path)?
        .take(MAX_READ)
        .read_to_string(&mut text)?;
    Ok(text)
}

fn write(path: &Path, text: &str) -> std::io::Result<()> {
    let temporary = temporary(path);
    let mut file = std::fs::File::create(&temporary)?;
    file.write_all(text.as_bytes())?;
    // on the disk before its name is
    file.sync_all()?;
    drop(file);
    std::fs::rename(&temporary, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_cannot_be_written_leaves_no_old_copy() {
        let dir = std::env::temp_dir().join(format!("hydra-analytics-{}", Uuid::new_v4()));
        let files = Files::new(dir.clone());
        assert!(files.save_kept("old"));
        // a folder in the way of the temporary file, for a full disk
        std::fs::create_dir(temporary(&files.kept())).unwrap();
        assert!(!files.save_kept("new"));
        assert_eq!(files.load_kept(), None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_queue_that_cannot_be_written_is_told() {
        let dir = std::env::temp_dir().join(format!("hydra-analytics-{}", Uuid::new_v4()));
        let files = Files::new(dir.clone());
        files.create();
        let lines = Snapshot {
            queue: Some("{}\n".into()),
            ..Snapshot::default()
        };
        assert!(files.save(&lines));
        std::fs::create_dir(temporary(&files.queue())).unwrap();
        assert!(!files.save(&lines));
        // nothing of the queue to write
        assert!(files.save(&Snapshot::default()));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
