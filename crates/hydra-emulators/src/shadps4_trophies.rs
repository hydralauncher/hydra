//! PS4 trophies through shadPS4.
//!
//! With a trophy key from the user's own console, shadPS4 keeps each user's
//! earned trophies in `<home>/<user id>/trophy/<NP comm id>.xml` (the comm
//! id comes from the dump's `sce_sys/npbind.dat`); a trophy unlocked by any
//! user counts, at its earliest time. Without a key that file is never
//! written, but shadPS4 still logs `[Lib.NpTrophy] ... Unlocking trophy id
//! N` (in `log/shad_log.txt`, or the per-game `log/<TITLEID>.log`), so the
//! log is read instead, from the session's start, only after a `Game id`
//! line for this game.
//!
//! A watcher polls during a PS4 session (every 2s, like the achievement
//! watcher) and merges what it finds (`crate::trophy_merge`): the unlocks
//! already in the file go in silently on the first read, later ones are
//! announced; a final read when the session ends takes the last unlocks
//! without a souvenir. Nothing merges until the game's trophy catalogue is
//! known (asked again every 30s). Being file-based, it isn't affected by the
//! emulator relaunching itself.

use std::collections::HashMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use hydra_core::achievement_store::{self, StoredUnlock};
use hydra_core::api::HydraApi;
use hydra_db::{Db, keys};
use regex::Regex;
use serde_json::Value;

use crate::trophy_merge::{self, MergeOptions};

const LOG_DIRECTORY: &str = "log";
const SHARED_LOG_FILE: &str = "shad_log.txt";
const TROPHY_FILE_END: &str = "</trophyconf>";
/// Like the achievement watcher.
const POLL_INTERVAL: Duration = Duration::from_millis(2_000);
const CATALOGUE_RETRY_INTERVAL: Duration = Duration::from_secs(30);

fn regex(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("a valid pattern"))
}

fn np_comm_id_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    regex(&RE, r"NPWR\d{5}_\d{2}")
}

fn trophy_tag_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    regex(&RE, r"<trophy\s[^>]*>")
}

fn trophy_id_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    regex(&RE, r#"\sid="(\d+)""#)
}

fn trophy_unlocked_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    regex(&RE, r#"\sunlockstate="true""#)
}

fn trophy_timestamp_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    regex(&RE, r#"\stimestamp="(\d+)""#)
}

fn log_game_id_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    regex(&RE, r"\bGame id: (\S+)")
}

fn log_trophy_unlock_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    regex(&RE, r"\[Lib\.NpTrophy\].*\bUnlocking trophy id (\d+)")
}

/// A digit string as a number: no leading zeros.
fn trophy_name(digits: &str) -> String {
    let trimmed = digits.trim_start_matches('0');
    if trimmed.is_empty() {
        "0".into()
    } else {
        trimmed.to_string()
    }
}

/// The game's NP comm id from `sce_sys/npbind.dat`.
pub fn read_np_comm_id(disc_path: &str) -> Option<String> {
    let data = fs::read(Path::new(disc_path).join("sce_sys").join("npbind.dat")).ok()?;
    let text: String = data.iter().map(|&b| b as char).collect();
    np_comm_id_re().find(&text).map(|m| m.as_str().to_string())
}

/// The dump's TITLE_ID, normalized (`CUSA-00552`).
pub fn read_title_id(disc_path: &str) -> Option<String> {
    crate::param_sfo::read_value(
        &Path::new(disc_path).join("sce_sys").join("param.sfo"),
        "TITLE_ID",
    )
}

/// Each shadPS4 user's trophy file for the game (`home_dir` from config.json,
/// else `<user>/home`; users are the all-digit folders).
pub fn trophy_files(executable_path: &str, disc_path: &str) -> Vec<PathBuf> {
    let Some(np_comm_id) = read_np_comm_id(disc_path) else {
        return Vec::new();
    };
    let home = crate::shadps4::read_configured_directory(Some(executable_path), "home_dir")
        .unwrap_or_else(|| crate::shadps4::resolve_user_dir(Some(executable_path)).join("home"));
    let Ok(entries) = fs::read_dir(&home) else {
        return Vec::new();
    };
    let mut users: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            !name.is_empty() && name.bytes().all(|b| b.is_ascii_digit())
        })
        .map(|entry| {
            entry
                .path()
                .join("trophy")
                .join(format!("{np_comm_id}.xml"))
        })
        .collect();
    users.sort();
    users
}

/// The unlocked trophies (id, timestamp in seconds); None while the file
/// isn't complete (shadPS4 is writing it).
pub fn parse_unlocked_trophies(xml: &str) -> Option<Vec<StoredUnlock>> {
    if !xml.contains(TROPHY_FILE_END) {
        return None;
    }
    let mut unlocked = Vec::new();
    for tag in trophy_tag_re().find_iter(xml) {
        let tag = tag.as_str();
        if !trophy_unlocked_re().is_match(tag) {
            continue;
        }
        let Some(id) = trophy_id_re().captures(tag).and_then(|c| c.get(1)) else {
            continue;
        };
        let timestamp = trophy_timestamp_re()
            .captures(tag)
            .and_then(|c| c.get(1))
            .and_then(|t| t.as_str().parse::<f64>().ok())
            .unwrap_or(0.0);
        if timestamp == 0.0 {
            continue;
        }
        unlocked.push(StoredUnlock::new(
            trophy_name(id.as_str()),
            (timestamp * 1000.0) as i64,
        ));
    }
    Some(unlocked)
}

/// One per trophy, at its earliest time.
pub fn merge_trophy_unlocks(lists: Vec<Vec<StoredUnlock>>) -> Vec<StoredUnlock> {
    let mut order: Vec<String> = Vec::new();
    let mut earliest: HashMap<String, StoredUnlock> = HashMap::new();
    for unlock in lists.into_iter().flatten() {
        match earliest.get(&unlock.name) {
            Some(known) if known.unlock_time <= unlock.unlock_time => {}
            Some(_) => {
                earliest.insert(unlock.name.clone(), unlock);
            }
            None => {
                order.push(unlock.name.clone());
                earliest.insert(unlock.name.clone(), unlock);
            }
        }
    }
    order
        .into_iter()
        .filter_map(|name| earliest.remove(&name))
        .collect()
}

/// The per-game log, then the shared one.
pub fn log_files(executable_path: &str, title_id: &str) -> Vec<PathBuf> {
    let dir = crate::shadps4::resolve_user_dir(Some(executable_path)).join(LOG_DIRECTORY);
    vec![
        dir.join(format!("{}.log", title_id.replace('-', ""))),
        dir.join(SHARED_LOG_FILE),
    ]
}

/// How far a log was read, its half line, and whether the last `Game id` line
/// was this game's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LogScan {
    pub offset: u64,
    pub pending: String,
    pub matches_game: bool,
}

/// The trophy ids unlocked in whole lines, after this game's `Game id` line.
pub fn scan_log_text(scan: &mut LogScan, text: &str, title_id: &str) -> Vec<String> {
    let joined = format!("{}{text}", scan.pending);
    let mut lines: Vec<&str> = joined.split('\n').collect();
    scan.pending = lines.pop().unwrap_or_default().to_string();
    let mut unlocked = Vec::new();
    for line in lines {
        if let Some(game_id) = log_game_id_re().captures(line).and_then(|c| c.get(1)) {
            scan.matches_game = crate::sku::normalize(game_id.as_str()) == title_id;
            continue;
        }
        if !scan.matches_game {
            continue;
        }
        if let Some(id) = log_trophy_unlock_re().captures(line).and_then(|c| c.get(1)) {
            unlocked.push(trophy_name(id.as_str()));
        }
    }
    unlocked
}

/// What the log gained since the last read; a log older than the session
/// counts for nothing, a shorter one starts over.
pub fn read_new_log_unlocks(
    scan: &mut LogScan,
    log_file: &Path,
    title_id: &str,
    session_started_at: SystemTime,
) -> Vec<String> {
    let Ok(meta) = fs::metadata(log_file) else {
        return Vec::new();
    };
    if meta.modified().is_ok_and(|m| m < session_started_at) {
        return Vec::new();
    }
    let size = meta.len();
    if size < scan.offset {
        *scan = LogScan::default();
    }
    if size == scan.offset {
        return Vec::new();
    }
    let Ok(mut file) = fs::File::open(log_file) else {
        return Vec::new();
    };
    if file.seek(SeekFrom::Start(scan.offset)).is_err() {
        return Vec::new();
    }
    let mut buffer = Vec::new();
    let Ok(read) = file.take(size - scan.offset).read_to_end(&mut buffer) else {
        return Vec::new();
    };
    scan.offset += read as u64;
    scan_log_text(scan, &String::from_utf8_lossy(&buffer), title_id)
}

/// The library record's (shop, objectId, selected disc or first disc).
fn game_record(db: &Db, game_key: &str) -> Option<serde_json::Map<String, Value>> {
    match db.get_in::<Value>(keys::GAMES, game_key) {
        Some(Value::Object(game)) => Some(game),
        _ => None,
    }
}

fn text(game: &serde_json::Map<String, Value>, key: &str) -> String {
    game.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

struct State {
    session_started_at: SystemTime,
    log_scans: HashMap<PathBuf, LogScan>,
    /// trophy id -> when the log showed it (ms)
    pending_log_unlocks: Vec<(String, i64)>,
    title_id: Option<String>,
    found_trophy_file: bool,
    last_modified: Option<SystemTime>,
    imported_existing: bool,
    next_catalogue_attempt: Option<Instant>,
}

struct Shared {
    db: Arc<Db>,
    api: Option<Arc<HydraApi>>,
    game_key: String,
    executable_path: String,
    disc_path: String,
    state: Mutex<State>,
}

pub struct Watcher {
    shared: Arc<Shared>,
    /// dropped (or sent on) to stop the poll at once
    stop: Option<std::sync::mpsc::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default()
}

impl Shared {
    /// The game's trophies are known (in memory, else asked for).
    fn has_catalogue(&self, shop: &str, object_id: &str) -> bool {
        let memory = achievement_store::memory();
        if memory
            .get(shop, object_id)
            .is_some_and(|entry| !entry.definitions.is_empty())
        {
            return true;
        }
        let Some(api) = self.api.as_ref() else {
            return false;
        };
        achievement_store::game_achievement_data(api, &self.db, memory, shop, object_id, false)
            .is_ok_and(|definitions| !definitions.is_empty())
    }

    /// False while the catalogue is unknown or when the merge fails (they're
    /// kept for a later read).
    fn merge_unlocks(
        &self,
        state: &mut State,
        shop: &str,
        object_id: &str,
        unlocks: Vec<StoredUnlock>,
        final_read: bool,
        publish: bool,
    ) -> bool {
        if unlocks.is_empty() {
            return true;
        }
        if !final_read
            && state
                .next_catalogue_attempt
                .is_some_and(|at| Instant::now() < at)
        {
            return false;
        }
        if !self.has_catalogue(shop, object_id) {
            state.next_catalogue_attempt = Some(Instant::now() + CATALOGUE_RETRY_INTERVAL);
            return false;
        }
        let options = MergeOptions {
            skip_souvenir_capture: final_read,
            always_update_interface: true,
        };
        // a failed merge fails the read (which is logged): the unlocks aren't
        // marked read, so the next poll (2 s) merges again
        if let Err(error) = trophy_merge::merge(shop, object_id, unlocks, publish, options) {
            log::error!(
                target: "achievements",
                "Failed to read shadPS4 trophies {}: {error}",
                self.game_key
            );
            return false;
        }
        true
    }

    /// True when the game has a trophy file (the log is then not read).
    fn read_trophy_files(
        &self,
        state: &mut State,
        shop: &str,
        object_id: &str,
        final_read: bool,
    ) -> bool {
        let candidates = trophy_files(&self.executable_path, &self.disc_path);
        let found: Vec<(PathBuf, SystemTime)> = candidates
            .into_iter()
            .filter_map(|file| {
                let modified = fs::metadata(&file).ok()?.modified().ok()?;
                Some((file, modified))
            })
            .collect();
        if found.is_empty() {
            return false;
        }
        state.found_trophy_file = true;
        let modified = found.iter().map(|(_, m)| *m).max();
        if modified == state.last_modified {
            return true;
        }
        let mut lists = Vec::new();
        for (file, _) in &found {
            // a file shadPS4 is still writing: next time
            let Some(list) = fs::read_to_string(file)
                .ok()
                .and_then(|xml| parse_unlocked_trophies(&xml))
            else {
                return true;
            };
            lists.push(list);
        }
        let publish = state.imported_existing;
        if self.merge_unlocks(
            state,
            shop,
            object_id,
            merge_trophy_unlocks(lists),
            final_read,
            publish,
        ) {
            state.imported_existing = true;
            state.last_modified = modified;
        }
        true
    }

    fn read_log(&self, state: &mut State, shop: &str, object_id: &str, final_read: bool) {
        if state.title_id.is_none() {
            state.title_id = read_title_id(&self.disc_path);
        }
        let Some(title_id) = state.title_id.clone() else {
            return;
        };
        let started = state.session_started_at;
        let seen_at = now_ms();
        for file in log_files(&self.executable_path, &title_id) {
            let scan = state.log_scans.entry(file.clone()).or_default();
            for id in read_new_log_unlocks(scan, &file, &title_id, started) {
                if !state
                    .pending_log_unlocks
                    .iter()
                    .any(|(known, _)| *known == id)
                {
                    state.pending_log_unlocks.push((id, seen_at));
                }
            }
        }
        let unlocks: Vec<StoredUnlock> = state
            .pending_log_unlocks
            .iter()
            .map(|(name, time)| StoredUnlock::new(name.clone(), *time))
            .collect();
        if self.merge_unlocks(state, shop, object_id, unlocks, final_read, true) {
            state.pending_log_unlocks.clear();
        }
    }

    /// Signed in, the game still in the library; the trophy files, else the
    /// log.
    fn read(&self, final_read: bool) {
        if !self.api.as_ref().is_some_and(|api| api.is_logged_in()) {
            return;
        }
        let Some(game) = game_record(&self.db, &self.game_key) else {
            return;
        };
        let (shop, object_id) = (text(&game, "shop"), text(&game, "objectId"));
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if self.read_trophy_files(&mut state, &shop, &object_id, final_read) {
            return;
        }
        self.read_log(&mut state, &shop, &object_id, final_read);
    }
}

/// Polls until `finish`.
pub fn start(
    db: Arc<Db>,
    api: Option<Arc<HydraApi>>,
    game_key: &str,
    executable_path: &str,
    disc_path: &str,
) -> Watcher {
    let shared = Arc::new(Shared {
        db,
        api,
        game_key: game_key.to_string(),
        executable_path: executable_path.to_string(),
        disc_path: disc_path.to_string(),
        state: Mutex::new(State {
            session_started_at: SystemTime::now(),
            log_scans: HashMap::new(),
            pending_log_unlocks: Vec::new(),
            title_id: None,
            found_trophy_file: false,
            last_modified: None,
            imported_existing: false,
            next_catalogue_attempt: None,
        }),
    });
    let (stop, stopped) = std::sync::mpsc::channel::<()>();
    let thread = {
        let shared = shared.clone();
        std::thread::Builder::new()
            .name("shadps4-trophies".into())
            .spawn(move || {
                while let Err(std::sync::mpsc::RecvTimeoutError::Timeout) =
                    stopped.recv_timeout(POLL_INTERVAL)
                {
                    shared.read(false);
                }
            })
            .ok()
    };
    Watcher {
        shared,
        stop: Some(stop),
        thread,
    }
}

impl Watcher {
    /// finish: the poll stops (a read in flight completes), then the last
    /// read. Blocking: the session's thread calls it as the session ends.
    pub fn finish(mut self) {
        drop(self.stop.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        self.shared.read(true);
        let state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        let found_game_log = state.log_scans.values().any(|scan| scan.matches_game);
        let signed_in = self
            .shared
            .api
            .as_ref()
            .is_some_and(|api| api.is_logged_in());
        if !state.found_trophy_file && !found_game_log && signed_in {
            log::warn!(
                target: "achievements",
                "No shadPS4 trophy file or game log for this session {}",
                self.shared.game_key
            );
        }
    }
}

impl crate::emulator_trophies::TrophyWatcher for Watcher {
    fn finish(self: Box<Self>) {
        Watcher::finish(*self);
    }
}

/// Resetting a game's achievements: each user's trophy file for a PS4 game
/// goes (a file already gone is fine). Every file is tried, then the first
/// failure fails the reset before the remote achievements are deleted.
pub fn remove_trophy_files(db: &Db, game: &serde_json::Map<String, Value>) -> std::io::Result<()> {
    let platform = game.get("platform").and_then(Value::as_str);
    if crate::known::platform_to_system(platform) != Some("ps4") {
        return Ok(());
    }
    let disc = game
        .get("selectedDiscPath")
        .and_then(Value::as_str)
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .or_else(|| {
            game.get("discs")
                .and_then(Value::as_array)
                .and_then(|d| d.first())
                .and_then(|d| d.get("path"))
                .and_then(Value::as_str)
                .map(str::to_string)
        });
    let executable = crate::config::get_emulator_config(db, "ps4").executable_path;
    let (Some(disc), Some(executable)) = (disc, executable) else {
        return Ok(());
    };
    let mut failure = None;
    for file in trophy_files(&executable, &disc) {
        match fs::remove_file(&file) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                failure.get_or_insert(error);
            }
            _ => {}
        }
    }
    failure.map_or(Ok(()), Err)
}
