//! While a game runs, one trophy file is read every 2s and what it unlocked
//! merges into Hydra's achievements: the first read silently (what the game
//! had before), later ones with the notification. A game without a trophy
//! catalogue yet asks again 30s later. `finish` stops the reads and runs
//! the last one (without a souvenir).
//!
//! After a reset while the game runs, `forget` marks what the file has now
//! as ignored for the rest of the session (the game may write it back from
//! memory), so only trophies earned from then on count; `ignore` leaves
//! names out of every read (a reset not cleaned up yet).
//!
//! The PS4 ports' watcher (`recompilation_trophy_watcher`) runs on it;
//! `shadps4_trophies` keeps its own loop.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

use hydra_core::achievement_store::{self, StoredUnlock};
use hydra_core::achievement_watcher::MergeOptions;
use hydra_core::api::HydraApi;
use hydra_db::{Db, keys};
use serde_json::Value;

/// Like the achievement watcher.
const READ_INTERVAL: Duration = Duration::from_secs(2);
const CATALOGUE_RETRY_INTERVAL: Duration = Duration::from_secs(30);

/// What a watcher reads.
pub trait Reader: Send {
    /// The trophy file, asked again on each read until known.
    fn resolve_file(&mut self) -> Option<PathBuf>;
    /// None while the file can't be read whole.
    fn read_unlocks(&mut self, file: &Path) -> Option<Vec<StoredUnlock>>;
    /// The unlocks against the catalogue's names.
    fn complete_unlocks(
        &mut self,
        unlocks: Vec<StoredUnlock>,
        _catalogue: &[String],
        _game: &Value,
    ) -> Vec<StoredUnlock> {
        unlocks
    }
    /// The file changed for the first time this session.
    fn on_first_change(&mut self, _game: &Value) {}
    /// Clears what `read_unlocks` keeps between reads, at a reset.
    fn on_forget(&mut self, _file: Option<&Path>) {}
}

/// A watcher's handles.
pub struct Options {
    pub db: Arc<Db>,
    pub api: Arc<HydraApi>,
    pub game_key: String,
    /// The name in the log lines.
    pub label: String,
    pub skip_souvenir_capture: bool,
}

struct Inner<R> {
    reader: R,
    trophy_file: Option<PathBuf>,
    last_modified: Option<SystemTime>,
    has_imported_existing_unlocks: bool,
    has_seen_change: bool,
    next_catalogue_attempt: Option<Instant>,
    ignored: HashSet<String>,
}

struct Shared<R> {
    options: Options,
    /// Bumped by `forget`, so a read that started before it changes nothing.
    generation: AtomicU64,
    /// Reads and resets take turns.
    inner: Mutex<Inner<R>>,
}

pub struct TrophyFileWatcher<R> {
    shared: Arc<Shared<R>>,
    stop: Mutex<Option<Sender<()>>>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

fn text<'a>(game: &'a Value, key: &str) -> &'a str {
    game.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// The memory's definitions, else the API's.
fn load_catalogue(api: &HydraApi, db: &Db, game: &Value) -> Result<Vec<String>, String> {
    let (shop, object_id) = (text(game, "shop"), text(game, "objectId"));
    let memory = achievement_store::memory();
    let definitions = match memory
        .get(shop, object_id)
        .filter(|entry| !entry.definitions.is_empty())
    {
        Some(entry) => entry.definitions,
        None => achievement_store::game_achievement_data(api, db, memory, shop, object_id, false)
            .map_err(|e| e.to_string())?,
    };
    Ok(definitions
        .iter()
        .filter_map(|d| d.get("name").and_then(Value::as_str).map(str::to_string))
        .collect())
}

impl<R: Reader> Shared<R> {
    fn read(&self, inner: &mut Inner<R>, is_final_read: bool) -> Result<(), String> {
        let (db, api) = (&self.options.db, &self.options.api);
        if !api.is_logged_in() {
            return Ok(());
        }
        let started_at = self.generation.load(Ordering::SeqCst);
        let is_stale = || self.generation.load(Ordering::SeqCst) != started_at;

        if inner.trophy_file.is_none() {
            inner.trophy_file = inner.reader.resolve_file();
        }
        let Some(file) = inner.trophy_file.clone() else {
            return Ok(());
        };
        let Some(modified) = std::fs::metadata(&file)
            .ok()
            .and_then(|m| m.modified().ok())
        else {
            inner.has_imported_existing_unlocks = true;
            return Ok(());
        };
        if inner.last_modified == Some(modified) {
            return Ok(());
        }
        let Some(game) = db.get_in::<Value>(keys::GAMES, &self.options.game_key) else {
            return Ok(());
        };
        if !inner.has_seen_change && !is_final_read {
            inner.has_seen_change = true;
            inner.reader.on_first_change(&game);
        }
        let Some(unlocks) = inner.reader.read_unlocks(&file) else {
            return Ok(());
        };
        if is_stale() {
            return Ok(());
        }
        let mut unlocks: Vec<StoredUnlock> = unlocks
            .into_iter()
            .filter(|u| !inner.ignored.contains(&u.name.to_uppercase()))
            .collect();
        if !unlocks.is_empty() {
            if !is_final_read
                && inner
                    .next_catalogue_attempt
                    .is_some_and(|at| Instant::now() < at)
            {
                return Ok(());
            }
            let catalogue = load_catalogue(api, db, &game)?;
            if catalogue.is_empty() {
                inner.next_catalogue_attempt = Some(Instant::now() + CATALOGUE_RETRY_INTERVAL);
                return Ok(());
            }
            unlocks = inner.reader.complete_unlocks(unlocks, &catalogue, &game);
            if is_stale() {
                return Ok(());
            }
            if !unlocks.is_empty() {
                crate::emulator_trophies::merge(
                    &game,
                    unlocks,
                    inner.has_imported_existing_unlocks,
                    MergeOptions {
                        skip_souvenir_capture: self.options.skip_souvenir_capture || is_final_read,
                        always_update_interface: true,
                    },
                )
                .map_err(|e| e.to_string())?;
            }
        }
        if is_stale() {
            return Ok(());
        }
        inner.has_imported_existing_unlocks = true;
        inner.last_modified = Some(modified);
        Ok(())
    }

    /// A failed read is logged and tried again on the next tick.
    fn run_read(&self, is_final_read: bool) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Err(error) = self.read(&mut inner, is_final_read) {
            log::error!(
                target: "achievements",
                "Failed to read {} trophies {}: {error}",
                self.options.label,
                self.options.game_key
            );
        }
    }
}

impl<R: Reader + 'static> TrophyFileWatcher<R> {
    pub fn start(options: Options, reader: R) -> Self {
        let label = options.label.clone();
        let shared = Arc::new(Shared {
            options,
            generation: AtomicU64::new(0),
            inner: Mutex::new(Inner {
                reader,
                trophy_file: None,
                last_modified: None,
                has_imported_existing_unlocks: false,
                has_seen_change: false,
                next_catalogue_attempt: None,
                ignored: HashSet::new(),
            }),
        });
        let (stop, stopped) = mpsc::channel::<()>();
        let thread = {
            let shared = shared.clone();
            std::thread::Builder::new()
                .name(format!("{label}-trophies"))
                .spawn(move || {
                    while let Err(RecvTimeoutError::Timeout) = stopped.recv_timeout(READ_INTERVAL) {
                        shared.run_read(false);
                    }
                })
                .map_err(|e| log::error!("Failed to start the {label} trophy watcher: {e}"))
                .ok()
        };
        TrophyFileWatcher {
            shared,
            stop: Mutex::new(Some(stop)),
            thread: Mutex::new(thread),
        }
    }

    /// ignore: these trophies are left out of every read.
    pub fn ignore(&self, names: &[String]) {
        let mut inner = self.shared.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.ignored.extend(names.iter().map(|n| n.to_uppercase()));
    }

    /// forget: once the read in flight is done, what the file has now is
    /// ignored for the rest of the session; the ignored names.
    pub fn forget(&self) -> Vec<String> {
        self.shared.generation.fetch_add(1, Ordering::SeqCst);
        let mut inner = self.shared.inner.lock().unwrap_or_else(|e| e.into_inner());
        if inner.trophy_file.is_none() {
            inner.trophy_file = inner.reader.resolve_file();
        }
        let file = inner.trophy_file.clone();
        inner.reader.on_forget(file.as_deref());
        let current = file
            .as_deref()
            .and_then(|f| inner.reader.read_unlocks(f))
            .unwrap_or_default();
        inner
            .ignored
            .extend(current.into_iter().map(|u| u.name.to_uppercase()));
        inner.last_modified = None;
        inner.has_imported_existing_unlocks = true;
        inner.ignored.iter().cloned().collect()
    }

    /// The reader, between reads (what the session's clean-up needs).
    pub fn with_reader<T>(&self, f: impl FnOnce(&mut R) -> T) -> T {
        let mut inner = self.shared.inner.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut inner.reader)
    }

    /// finish: the reads stop, the one in flight ends, then the last read.
    /// Blocking; a second call does nothing.
    pub fn finish(&self) {
        let Some(stop) = self.stop.lock().unwrap_or_else(|e| e.into_inner()).take() else {
            return;
        };
        let _ = stop.send(());
        if let Some(thread) = self.thread.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = thread.join();
        }
        self.shared.run_read(true);
        let found = self
            .shared
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .trophy_file
            .is_some();
        if !found && self.shared.options.api.is_logged_in() {
            log::warn!(
                target: "achievements",
                "No {} trophy file for this session {}",
                self.shared.options.label,
                self.shared.options.game_key
            );
        }
    }
}
