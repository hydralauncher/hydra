//! While a LaunchBox game runs in an emulator, its achievement log is read
//! every 500ms. New unlocks go to the realtime unlocks (a linked
//! RetroAchievements account) and, for a subscriber with souvenirs on, the
//! game's window is captured and queued as one grouped souvenir for the
//! souvenir worker (`hydra_core::souvenir_worker`).
//!
//! The capture itself lives in the app (`set_capturer`, the screenshots
//! service's game capture). There is no Linux Wayland capture session yet,
//! so on Wayland the capture takes what the app's capture can reach.

use std::collections::HashMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hydra_core::api::HydraApi;
use hydra_core::souvenir_worker::{self, DbStore, Pending, Store};
use hydra_db::{Db, keys};
use serde_json::{Map, Value, json};

use crate::achievement_log::{self, Format, Unlock};
use crate::realtime_unlocks::{self, RealtimeUnlocks};
use crate::souvenir_config;

/// How often the log is read.
pub const INTERVAL: Duration = Duration::from_millis(500);

/// What the app's capture gets for one souvenir.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaptureRequest {
    pub game_title: String,
    /// The first unlock's title (the file name).
    pub achievement_title: String,
    pub remote_game_id: String,
    pub client_id: String,
    pub process_id: u32,
    pub game_key: String,
    /// RetroArch's games: the client area; standalone emulators: the window.
    pub crop_to_client_area: bool,
}

/// Captures the game's window into a souvenir file and returns its path.
pub type Capturer = Box<dyn Fn(&CaptureRequest) -> Result<PathBuf, String> + Send + Sync>;

static CAPTURER: Mutex<Option<Arc<Capturer>>> = Mutex::new(None);

/// The app's souvenir capture.
pub fn set_capturer(capturer: Capturer) {
    *CAPTURER.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(capturer));
}

fn capturer() -> Option<Arc<Capturer>> {
    CAPTURER.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The lines appended since the last read (from the end of the log when no
/// offset is given; a shorter log starts over).
pub struct LogTail {
    path: PathBuf,
    format: Format,
    offset: u64,
    remainder: String,
}

impl LogTail {
    pub fn new(path: &Path, format: Format, initial_offset: Option<u64>) -> Self {
        let offset = initial_offset.unwrap_or_else(|| fs::metadata(path).map_or(0, |m| m.len()));
        LogTail {
            path: path.to_path_buf(),
            format,
            offset,
            remainder: String::new(),
        }
    }

    pub fn read_new(&mut self) -> Vec<Unlock> {
        let Ok(size) = fs::metadata(&self.path).map(|m| m.len()) else {
            return Vec::new();
        };
        if size < self.offset {
            self.offset = 0;
            self.remainder.clear();
        }
        if size == self.offset {
            return Vec::new();
        }
        let mut buffer = vec![0; (size - self.offset) as usize];
        let read = fs::File::open(&self.path).and_then(|mut file| {
            file.seek(SeekFrom::Start(self.offset))?;
            file.read_exact(&mut buffer)
        });
        if read.is_err() {
            return Vec::new();
        }
        self.offset = size;
        let text = format!(
            "{}{}",
            std::mem::take(&mut self.remainder),
            String::from_utf8_lossy(&buffer)
        );
        let mut lines: Vec<&str> = text
            .split('\n')
            .map(|l| l.strip_suffix('\r').unwrap_or(l))
            .collect();
        self.remainder = lines.pop().unwrap_or_default().to_string();
        lines
            .into_iter()
            .filter_map(|line| achievement_log::parse_line(line, self.format))
            .collect()
    }
}

/// One per lower-cased id (in first-seen order, the last one's title).
pub fn unique_unlocks(unlocks: Vec<Unlock>) -> Vec<Unlock> {
    let mut out: Vec<Unlock> = Vec::new();
    for unlock in unlocks {
        let id = unlock.id.to_lowercase();
        match out.iter_mut().find(|u| u.id.to_lowercase() == id) {
            Some(existing) => *existing = unlock,
            None => out.push(unlock),
        }
    }
    out
}

struct Registration {
    token: u64,
    stop: Arc<AtomicBool>,
}

static WATCHERS: Mutex<Option<HashMap<String, Registration>>> = Mutex::new(None);

fn with_watchers<R>(f: impl FnOnce(&mut HashMap<String, Registration>) -> R) -> R {
    let mut guard = WATCHERS.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(HashMap::new))
}

fn is_registered(game_key: &str, token: u64) -> bool {
    with_watchers(|w| w.get(game_key).is_some_and(|r| r.token == token))
}

/// Any watcher of the game, or only the one with this token.
pub fn stop(game_key: &str, token: Option<u64>) {
    with_watchers(|w| {
        if let Some(registration) = w.get(game_key)
            && token.is_none_or(|t| t == registration.token)
        {
            registration.stop.store(true, Ordering::SeqCst);
            w.remove(game_key);
        }
    });
}

/// A watcher's arguments.
pub struct Options {
    pub db: Arc<Db>,
    pub api: Option<Arc<HydraApi>>,
    pub game_key: String,
    pub game: Map<String, Value>,
    pub system: String,
    /// The emulator's configured executable.
    pub executable_path: String,
    pub process_id: u32,
    pub token: u64,
    /// The souvenir session's log and where to start reading it.
    pub log_path: Option<PathBuf>,
    pub log_offset: Option<u64>,
}

fn text(game: &Map<String, Value>, key: &str) -> Option<String> {
    game.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Registers the watcher, then (while tracking is on and the emulator has a
/// log) reads the log on a thread of its own. Blocking (preferences, config
/// files): call it on a worker.
pub fn start(options: Options) {
    let stop_flag = Arc::new(AtomicBool::new(false));
    with_watchers(|w| {
        if let Some(previous) = w.insert(
            options.game_key.clone(),
            Registration {
                token: options.token,
                stop: stop_flag.clone(),
            },
        ) {
            previous.stop.store(true, Ordering::SeqCst);
        }
    });
    let tracking = souvenir_config::load_tracking(&options.db);
    if !tracking.active() {
        stop(&options.game_key, Some(options.token));
        return;
    }
    if !is_registered(&options.game_key, options.token) {
        return;
    }
    let object_id = text(&options.game, "objectId").unwrap_or_default();
    let format = achievement_log::format_for(&options.system);
    let log_path = options.log_path.clone().or_else(|| {
        achievement_log::configured_log_path(&options.system, &options.executable_path)
    });
    let (Some(format), Some(log_path)) = (format, log_path) else {
        if format.is_some() {
            log::warn!(
                target: "achievements",
                "Could not start emulator achievement watcher without a log path ({object_id}, {}, {})",
                options.system,
                options.executable_path
            );
        }
        stop(&options.game_key, Some(options.token));
        return;
    };
    let remote_id = text(&options.game, "remoteId");
    if tracking.souvenirs && remote_id.is_none() {
        log::warn!(
            target: "achievements",
            "Emulator souvenirs are unavailable because the remote game was not resolved ({object_id})"
        );
    }
    let realtime = options.api.clone().map(|api| {
        RealtimeUnlocks::new(realtime_unlocks::Game {
            db: options.db.clone(),
            api,
            shop: text(&options.game, "shop").unwrap_or_default(),
            object_id: object_id.clone(),
            title: text(&options.game, "title").unwrap_or_default(),
            icon_url: text(&options.game, "iconUrl"),
            system: options.system.clone(),
            executable_path: options.executable_path.clone(),
        })
    });
    if tracking.realtime_unlocks
        && let Some(realtime) = &realtime
    {
        realtime.prime();
    }
    let mut tail = LogTail::new(&log_path, format, options.log_offset);
    log::info!(
        target: "achievements",
        "Started emulator achievement watcher ({object_id}): {}",
        log_path.display()
    );
    std::thread::Builder::new()
        .name("emulator-souvenir-watcher".into())
        .spawn(move || {
            while !stop_flag.load(Ordering::SeqCst) {
                std::thread::sleep(INTERVAL);
                if stop_flag.load(Ordering::SeqCst) {
                    break;
                }
                let unlocks = unique_unlocks(tail.read_new());
                if unlocks.is_empty() {
                    continue;
                }
                handle_unlocks(&options, realtime.as_ref(), unlocks);
            }
        })
        .expect("souvenir watcher thread");
}

/// The watcher's tick with new unlocks.
fn handle_unlocks(options: &Options, realtime: Option<&RealtimeUnlocks>, unlocks: Vec<Unlock>) {
    let object_id = text(&options.game, "objectId").unwrap_or_default();
    log::info!(
        target: "achievements",
        "Detected emulator achievement unlocks ({object_id}): {:?}",
        unlocks.iter().map(|u| u.id.as_str()).collect::<Vec<_>>()
    );
    let tracking = souvenir_config::load_tracking(&options.db);
    if tracking.realtime_unlocks
        && let Some(realtime) = realtime
    {
        realtime.enqueue(unlocks.clone());
    }
    if tracking.souvenirs
        && text(&options.game, "remoteId").is_some()
        && let Err(e) = capture_souvenir(options, &unlocks)
    {
        log::error!(
            target: "achievements",
            "Failed to handle emulator achievement unlocks ({object_id}): {e}"
        );
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// The window captured, then queued; a souvenir that can't be queued loses
/// its screenshot.
fn capture_souvenir(options: &Options, unlocks: &[Unlock]) -> Result<(), String> {
    let captured_at = now_ms();
    let client_id = uuid::Uuid::new_v4().to_string();
    let capture = capturer().ok_or("No souvenir capture in this build")?;
    let path = capture(&CaptureRequest {
        game_title: text(&options.game, "title").unwrap_or_default(),
        achievement_title: unlocks.first().map(|u| u.title.clone()).unwrap_or_default(),
        remote_game_id: text(&options.game, "remoteId").unwrap_or_default(),
        client_id: client_id.clone(),
        process_id: options.process_id,
        game_key: options.game_key.clone(),
        crop_to_client_area: !crate::known::SYSTEMS.contains(&options.system.as_str()),
    })?;
    let queued = queue_grouped_souvenir(
        &options.db,
        &options.game_key,
        &options.game,
        unlocks,
        &path,
        &client_id,
        captured_at,
    );
    if queued.is_err() {
        let _ = fs::remove_file(&path);
    }
    queued
}

/// One pending souvenir for all the unlocks, then the souvenir worker woken.
pub fn queue_grouped_souvenir(
    db: &Arc<Db>,
    game_key: &str,
    game: &Map<String, Value>,
    unlocks: &[Unlock],
    screenshot_path: &Path,
    client_id: &str,
    captured_at: i64,
) -> Result<(), String> {
    let remote_game_id =
        text(game, "remoteId").ok_or("Cannot queue an emulator souvenir without a remote game")?;
    let owner_id = db
        .get::<Value>(keys::USER)
        .and_then(|user| user.get("id").and_then(Value::as_str).map(str::to_string))
        .filter(|id| !id.is_empty())
        .ok_or("Cannot queue an emulator souvenir without an owner")?;
    let pending = Pending {
        client_id: client_id.to_string(),
        owner_id,
        remote_game_id,
        game_key: game_key.to_string(),
        screenshot_path: screenshot_path.to_string_lossy().into_owned(),
        captured_at,
        achievements: unlocks
            .iter()
            .map(|u| json!({ "name": u.id, "unlockTime": captured_at }))
            .collect(),
        status: souvenir_worker::Status::Pending,
        attempt_count: 0,
        ..Default::default()
    };
    DbStore(db.clone()).put(&pending);
    souvenir_worker::trigger();
    Ok(())
}
