//! While RPCS3 runs a PS3 game, its TROPUSR.DAT files are read every 2s
//! and what they unlocked merges into Hydra's achievements: the first read
//! silently (the unlocks the game had before), later ones with the
//! notification and the souvenir. A game without a trophy catalogue yet
//! asks the API again 30s later. When the session ends a last read runs
//! without a souvenir.
//!
//! Linux's window share for the souvenirs is asked for when the session
//! starts (the screenshot capture covers emulator sessions), so the
//! watcher doesn't ask again.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, UNIX_EPOCH};

use hydra_core::achievement_watcher::MergeOptions;
use hydra_core::api::HydraApi;
use hydra_db::{Db, keys};
use serde_json::Value;

use crate::emulator_trophies::{self, TrophyWatcher};
use crate::rpcs3_trophies::{self, CATALOGUE_RETRY_INTERVAL, Sources};

const READ_INTERVAL: Duration = Duration::from_secs(2);

pub struct Options {
    pub db: Arc<Db>,
    pub api: Arc<HydraApi>,
    pub game_key: String,
    pub disc_path: String,
}

/// What the reads remember between ticks.
struct State {
    options: Options,
    sources: Option<Sources>,
    last_version: Option<String>,
    has_found_trophies: bool,
    has_imported_existing_unlocks: bool,
    next_catalogue_attempt_at: Option<Instant>,
}

/// Each file's path, modification time and size.
fn files_version(files: &[PathBuf]) -> String {
    files
        .iter()
        .map(|file| {
            let meta = std::fs::metadata(file).ok();
            let modified = meta
                .as_ref()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos());
            let size = meta.map_or(0, |m| m.len());
            format!("{}:{modified}:{size}", file.display())
        })
        .collect::<Vec<_>>()
        .join("|")
}

impl State {
    fn read(&mut self, is_final_read: bool) -> Result<(), String> {
        let (db, api) = (self.options.db.clone(), self.options.api.clone());
        if !api.is_logged_in() {
            return Ok(());
        }
        let Some(game) = db.get_in::<Value>(keys::GAMES, &self.options.game_key) else {
            return Ok(());
        };
        if self.sources.is_none() {
            self.sources = rpcs3_trophies::resolve_sources(
                &db,
                Some(&api),
                &game,
                Some(&self.options.disc_path),
            );
        }
        let Some(sources) = &self.sources else {
            return Ok(());
        };
        let files = rpcs3_trophies::list_tropusr_files(&sources.home_roots, &sources.np_comm_ids);
        if files.is_empty() {
            return Ok(());
        }
        let version = files_version(&files);
        if self.last_version.as_deref() == Some(version.as_str()) {
            return Ok(());
        }
        self.has_found_trophies = true;
        let Some(unlocked) = rpcs3_trophies::read_unlocked_trophies(&files) else {
            return Ok(());
        };
        if !unlocked.is_empty() {
            if !is_final_read
                && self
                    .next_catalogue_attempt_at
                    .is_some_and(|at| Instant::now() < at)
            {
                return Ok(());
            }
            if !emulator_trophies::has_catalogue(&api, &db, &game).map_err(|e| e.to_string())? {
                self.next_catalogue_attempt_at = Some(Instant::now() + CATALOGUE_RETRY_INTERVAL);
                return Ok(());
            }
            emulator_trophies::merge(
                &game,
                unlocked,
                self.has_imported_existing_unlocks,
                MergeOptions {
                    skip_souvenir_capture: is_final_read,
                    always_update_interface: true,
                },
            )
            .map_err(|e| e.to_string())?;
        }
        self.has_imported_existing_unlocks = true;
        self.last_version = Some(version);
        Ok(())
    }

    /// A failed read is logged and tried again on the next tick.
    fn run_read(&mut self, is_final_read: bool) {
        if let Err(error) = self.read(is_final_read) {
            log::error!(
                target: "achievements",
                "Failed to read RPCS3 trophies {}: {error}",
                self.options.game_key
            );
        }
    }
}

pub struct Watcher {
    stop: Sender<()>,
    /// None when the thread couldn't start (logged; the session plays on
    /// without trophy reads)
    thread: Option<JoinHandle<State>>,
}

pub fn start(options: Options) -> Watcher {
    let (stop, stopped) = mpsc::channel::<()>();
    let mut state = State {
        options,
        sources: None,
        last_version: None,
        has_found_trophies: false,
        has_imported_existing_unlocks: false,
        next_catalogue_attempt_at: None,
    };
    let game_key = state.options.game_key.clone();
    let thread = std::thread::Builder::new()
        .name("rpcs3-trophies".into())
        .spawn(move || {
            while let Err(RecvTimeoutError::Timeout) = stopped.recv_timeout(READ_INTERVAL) {
                state.run_read(false);
            }
            state
        })
        .inspect_err(|error| {
            log::error!(
                target: "achievements",
                "Failed to start the RPCS3 trophy watcher {game_key}: {error}"
            );
        })
        .ok();
    Watcher { stop, thread }
}

impl TrophyWatcher for Watcher {
    /// finish: the timer stops, the read in flight ends, then the last read.
    fn finish(self: Box<Self>) {
        let _ = self.stop.send(());
        let Some(Ok(mut state)) = self.thread.map(JoinHandle::join) else {
            return;
        };
        state.run_read(true);
        if !state.has_found_trophies && state.options.api.is_logged_in() {
            log::warn!(
                target: "achievements",
                "No RPCS3 trophy file for this session {}",
                state.options.game_key
            );
        }
    }
}
