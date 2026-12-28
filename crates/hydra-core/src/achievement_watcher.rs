//! The achievement watcher: the pre-search at startup, the 2s watch loop and
//! the first syncs from the pages; each merge's dedupe, notification and
//! upload; and the sync worker (PUT /profile/games/achievements with the
//! fingerprint dedupe, retries kept in LevelDB, the API's answer merged back
//! into memory).
//!
//! Two threads: the watcher (pre-search, then a tick every 2s) and the sync
//! worker. Merges are serialized by one lock.
//!
//! Dev switches, for tests that must never reach the real account:
//! - `HYDRA_DEV_ACHIEVEMENT_ROOT=<dir>`: read the shared folders from a fake
//!   Wine prefix at `<dir>` (`drive_c/users/user/AppData/Roaming/…`) instead of
//!   this machine's, and skip Steam's library cache. Implies the next switch.
//! - `HYDRA_DEV_NO_ACHIEVEMENT_SYNC=1`: never PUT unlocks; log them instead.
//!
//! An emulator's own trophy files (RPCS3's TROPUSR.DAT) join a game's files
//! in the first sync and the pre-search through
//! [`Events::emulator_trophy_unlocks`]; the emulator sessions' trophy
//! watchers merge through the app's watcher ([`install`], [`shared`],
//! [`Watcher::merge_unlocks`]).
//!
//! Not supported yet: a batch around library imports like the one around
//! library scans ([`Watcher::run_scan_batch`]), and a cache of the pages'
//! unlocked lists.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use hydra_db::{Db, SublevelCache, keys};
use serde_json::{Value, json};

use crate::achievement_epic;
use crate::achievement_files::{self, AchievementFile, AchievementSource, Folders};
use crate::achievement_formats;
use crate::achievement_game_files::{
    self, GameFilesQuery, LocationsCache, SteamInstall, SteamListing, collect_game_files,
};
use crate::achievement_store::{self, Memory, StoredUnlock, definition_key, merge_unlocked_lists};
use crate::achievements::{self, Achievement};
use crate::api::{ApiError, AuthContext, HydraApi, Options};
use crate::{file_notes, wine, work_pace};

#[cfg(any(windows, target_os = "linux"))]
mod tracked;

/// How often the watcher looks at the files.
pub const WATCH_INTERVAL: Duration = Duration::from_secs(2);
/// The pre-search waits this long before the combined notification.
const PRE_SEARCH_NOTIFICATION_DELAY: Duration = Duration::from_secs(4);
const PRE_SEARCH_FETCHES: usize = 8;
const FAILED_READ_RETRY: Duration = Duration::from_secs(5);
const FAILED_READ_MAX_RETRY: Duration = Duration::from_secs(60);
const FAILED_READ_MAX_DOUBLINGS: u32 = 4;

/// The sync worker's request timeout, retries and backoff.
pub const SYNC_REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
const SYNC_RETRY_DELAY_MS: i64 = 1_000;
const SYNC_MAX_RETRY_DELAY_MS: i64 = 60_000;
const SYNC_MAX_RETRY_EXPONENT: u32 = 6;
const SYNC_RETRY_JITTER_DIVISOR: i64 = 4;
const SYNC_RETRYABLE_CLIENT_STATUSES: [u16; 3] = [408, 409, 429];
const SYNC_COALESCE_WINDOW_MS: i64 = 5_000;
const SYNC_MAX_SERVER_ERRORS: i64 = 10;

/// The LevelDB sublevel of unsent unlocks (in the Electron app's layout).
pub const PENDING_SYNC: &str = "pending-achievement-sync";

/// One PUT /profile/games/achievements at a time (this worker's and the
/// grouped souvenir worker's).
pub fn request_lock() -> std::sync::MutexGuard<'static, ()> {
    static REQUESTS: Mutex<()> = Mutex::new(());
    REQUESTS.lock().unwrap_or_else(|e| e.into_inner())
}

/// An achievement is rare below this unlock percentage.
const RARE_MAX_UNLOCK_PERCENTAGE: f64 = 10.0;

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

// ---- notifications ------------------------------------------------------

/// One achievement in an unlock notification.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct NotificationInfo {
    pub title: String,
    pub description: Option<String>,
    pub icon_url: String,
    pub hidden: bool,
    pub rare: bool,
    pub platinum: bool,
    pub points: Option<i64>,
}

/// An unlock notification: the game and its newly unlocked achievements.
#[derive(Clone, Debug, PartialEq)]
pub struct UnlockNotice {
    pub game_title: String,
    pub game_icon: Option<String>,
    pub achievements: Vec<NotificationInfo>,
    pub unlocked_count: usize,
    pub total_count: usize,
    pub shop: String,
    pub object_id: String,
    pub unlock_percentages: Vec<Option<f64>>,
    pub other_icons: Vec<String>,
}

const OTHER_ICONS_MAX: usize = 120;
const COMBINED_ICONS_MAX: usize = 3;

pub fn unlock_percentages(definitions: &[&Value]) -> Vec<Option<f64>> {
    definitions
        .iter()
        .map(|d| d.get("globalUnlockPercentage").and_then(Value::as_f64))
        .collect()
}

pub fn other_icons<'a>(
    definitions: impl IntoIterator<Item = &'a Value>,
    platinum: Option<&Value>,
) -> Vec<String> {
    let platinum = platinum.map(definition_key);
    definitions
        .into_iter()
        .filter(|d| platinum.as_ref() != Some(&definition_key(d)))
        .map(|d| text(d, "icon"))
        .filter(|icon| !icon.is_empty())
        .take(OTHER_ICONS_MAX)
        .collect()
}

/// Whether points mark a rare achievement: (50 - sqrt(points)) * 2 below 10%.
pub fn is_rare(points: i64) -> bool {
    (50.0 - (points as f64).sqrt()) * 2.0 < RARE_MAX_UNLOCK_PERCENTAGE
}

/// A notification's achievements; the last one is platinum when it completes
/// the game.
pub fn notification_info(definitions: &[&Value], completes_game: bool) -> Vec<NotificationInfo> {
    let last = definitions.len().saturating_sub(1);
    definitions
        .iter()
        .enumerate()
        .map(|(index, d)| {
            let points = d.get("points").and_then(Value::as_f64).map(|p| p as i64);
            NotificationInfo {
                title: text(d, "displayName"),
                description: d
                    .get("description")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                icon_url: text(d, "icon"),
                hidden: d.get("hidden").and_then(Value::as_bool).unwrap_or(false)
                    || d.get("hidden").and_then(Value::as_i64) == Some(1),
                rare: points.is_some_and(|p| p != 0 && is_rare(p)),
                platinum: completes_game && index == last,
                points,
            }
        })
        .collect()
}

/// What the app does with the watcher's findings.
pub trait Events: Send + Sync + 'static {
    /// New unlocks to announce.
    fn unlocked(&self, notice: UnlockNotice);
    /// One notification for many unlocks ("X achievements in Y games").
    fn combined(&self, games: usize, achievements: usize);
    fn combined_with_icons(&self, games: usize, achievements: usize, _icons: Vec<String>) {
        self.combined(games, achievements);
    }
    /// A game's new achievement list, for the pages that show it.
    fn updated(&self, shop: &str, object_id: &str, list: Vec<Achievement>);
    /// Whether a page shows this game (skips the refresh requests otherwise).
    fn wants_updates(&self, _shop: &str, _object_id: &str) -> bool {
        true
    }
    /// Captures a souvenir, on the merging thread before the notification: a
    /// screenshot of the game queued for the grouped souvenir worker; true
    /// when one was queued. `current` is false once the account changed.
    fn capture_souvenir(&self, _request: SouvenirRequest, _current: &dyn Fn() -> bool) -> bool {
        false
    }
    /// Wakes the grouped souvenir worker, after the merge queued a souvenir.
    fn souvenir_queued(&self) {}
    /// What an emulator's own trophy files unlocked for this game record
    /// (RPCS3's TROPUSR.DAT; failures are logged and give none). Blocking,
    /// on the watcher's threads.
    fn emulator_trophy_unlocks(&self, _game: &Value) -> Vec<StoredUnlock> {
        Vec::new()
    }
}

/// How a merge treats its unlocks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MergeOptions {
    /// No souvenir for these unlocks (the last read after a session).
    pub skip_souvenir_capture: bool,
    /// Refresh the pages' lists even when nothing is announced.
    pub always_update_interface: bool,
}

static SHARED: std::sync::OnceLock<Arc<Watcher>> = std::sync::OnceLock::new();

/// Makes the app's watcher the one the emulator sessions' trophy watchers
/// merge through.
pub fn install(watcher: Arc<Watcher>) {
    let _ = SHARED.set(watcher);
}

/// The app's watcher (`None` before it started).
pub fn shared() -> Option<Arc<Watcher>> {
    SHARED.get().cloned()
}

/// What a souvenir capture needs from a merge with new unlocks.
#[derive(Clone, Debug, PartialEq)]
pub struct SouvenirRequest {
    pub shop: String,
    pub object_id: String,
    /// the game's LevelDB key (`keys::game`)
    pub game_key: String,
    pub title: String,
    pub remote_id: String,
    /// the first new unlock's displayName, else its name
    pub display_name: String,
    /// each new unlock as a sync entry
    pub achievements: Vec<Value>,
}

/// The souvenir request for a merge's new unlocks (None without a remote
/// id or new unlocks).
fn souvenir_request(
    game: &Game,
    new: &[StoredUnlock],
    definitions: &[Value],
) -> Option<SouvenirRequest> {
    let remote_id = game.remote_id.clone()?;
    let primary = new.first()?;
    let display_name = definitions
        .iter()
        .find(|d| definition_key(d) == primary.name.to_uppercase())
        .and_then(|d| d.get("displayName").and_then(Value::as_str))
        .filter(|s| !s.is_empty())
        .map_or_else(|| primary.name.clone(), str::to_string);
    Some(SouvenirRequest {
        shop: game.shop.clone(),
        object_id: game.object_id.clone(),
        game_key: game.key(),
        title: game.title.clone(),
        remote_id,
        display_name,
        achievements: new.iter().map(sync_entry).collect(),
    })
}

// ---- configuration ------------------------------------------------------

/// Where the shared folders are.
#[derive(Clone, Debug)]
pub enum Layout {
    /// Windows: this machine's folders.
    Windows(Folders),
    Wine {
        roots: Option<wine::Roots>,
        user: String,
    },
}

#[derive(Clone, Debug)]
pub struct Config {
    pub layout: Layout,
    /// The Steam install, for its library cache (when the
    /// `enableSteamAchievements` preference is on).
    pub steam: SteamInstall,
    /// Never PUT unlocks (dev).
    pub sync_disabled: bool,
}

impl Config {
    /// This machine's layout, honoring the dev switches.
    pub fn detect(steam_path: Option<PathBuf>) -> Self {
        let no_sync = std::env::var_os("HYDRA_DEV_NO_ACHIEVEMENT_SYNC").is_some();
        if let Some(root) = std::env::var_os("HYDRA_DEV_ACHIEVEMENT_ROOT") {
            eprintln!(
                "achievements: dev root {} (no uploads)",
                PathBuf::from(&root).display()
            );
            return Self {
                layout: Layout::Windows(Folders::wine(Path::new(&root), "user")),
                steam: SteamInstall::default(),
                sync_disabled: true,
            };
        }
        let layout = if cfg!(windows) {
            Folders::windows().map(Layout::Windows)
        } else {
            None
        }
        .unwrap_or_else(|| Layout::Wine {
            roots: cfg!(target_os = "linux")
                .then(wine::Roots::current)
                .flatten(),
            user: std::env::var("HOME")
                .ok()
                .and_then(|h| h.rsplit('/').next().map(str::to_string))
                .unwrap_or_default(),
        });
        Self {
            layout,
            steam: SteamInstall::at(steam_path),
            sync_disabled: no_sync,
        }
    }
}

// ---- games --------------------------------------------------------------

fn text(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// The `Game` fields the watcher reads.
#[derive(Clone, Debug)]
struct Game {
    shop: String,
    object_id: String,
    title: String,
    icon_url: Option<String>,
    remote_id: Option<String>,
    executable: Option<String>,
    wine_prefix: Option<String>,
    source: Option<String>,
    unlocked_count: i64,
    reported_count: i64,
}

impl Game {
    fn from_json(value: &Value) -> Option<Self> {
        let field = |k: &str| {
            value
                .get(k)
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        };
        let count = |k: &str| value.get(k).and_then(Value::as_f64).unwrap_or(0.0) as i64;
        Some(Self {
            shop: field("shop")?,
            object_id: field("objectId")?,
            title: text(value, "title"),
            icon_url: field("iconUrl"),
            remote_id: field("remoteId"),
            executable: field("executablePath"),
            wine_prefix: field("winePrefixPath"),
            source: field("source"),
            unlocked_count: count("unlockedAchievementCount"),
            reported_count: count("reportedUnlockedAchievementCount"),
        })
    }

    fn key(&self) -> String {
        keys::game(&self.shop, &self.object_id)
    }
}

// ---- merging ------------------------------------------------------------

/// A merge's pure half: the unlocks that are new (first occurrence per name
/// wins, names uppercased) and the merged list.
pub fn compute_merge(
    existing: &[StoredUnlock],
    incoming: &[StoredUnlock],
) -> (Vec<StoredUnlock>, Vec<StoredUnlock>) {
    // keyed by uppercase name over the reversed list (the first occurrence wins)
    let mut order: Vec<String> = Vec::new();
    let mut by_name: HashMap<String, &StoredUnlock> = HashMap::new();
    for unlock in incoming.iter().rev() {
        let key = unlock.name.to_uppercase();
        if !by_name.contains_key(&key) {
            order.push(key.clone());
        }
        by_name.insert(key, unlock);
    }
    let known: HashSet<String> = existing.iter().map(|a| a.name.to_uppercase()).collect();
    let new: Vec<StoredUnlock> = order
        .into_iter()
        .filter(|name| !known.contains(name))
        .map(|name| {
            let unlock = by_name[&name];
            StoredUnlock {
                name,
                unlock_time: unlock.unlock_time,
                hardcore_unlock_time: unlock.hardcore_unlock_time,
            }
        })
        .collect();
    let merged = existing
        .iter()
        .cloned()
        .chain(new.iter().cloned())
        .collect();
    (new, merged)
}

/// The notification for newly merged unlocks (oldest first; unknown names dropped).
fn build_notice(
    game: &Game,
    new: &[StoredUnlock],
    definitions: &[Value],
    existing_count: usize,
) -> UnlockNotice {
    let mut sorted: Vec<&StoredUnlock> = new.iter().collect();
    sorted.sort_by_key(|a| a.unlock_time);
    let found: Vec<&Value> = sorted
        .iter()
        .filter_map(|a| definitions.iter().find(|d| definition_key(d) == a.name))
        .collect();
    let completes = new.len() + existing_count == definitions.len();
    UnlockNotice {
        game_title: game.title.clone(),
        game_icon: game.icon_url.clone(),
        achievements: notification_info(&found, completes),
        unlocked_count: existing_count + new.len(),
        total_count: definitions.len(),
        shop: game.shop.clone(),
        object_id: game.object_id.clone(),
        unlock_percentages: unlock_percentages(&found),
        other_icons: if completes {
            other_icons(definitions, found.last().copied())
        } else {
            Vec::new()
        },
    }
}

/// The detected unlocks, one per lowercase name (the last one wins).
fn dedupe_detected(unlocks: Vec<StoredUnlock>) -> Vec<StoredUnlock> {
    let mut order: Vec<String> = Vec::new();
    let mut by_name: HashMap<String, StoredUnlock> = HashMap::new();
    for unlock in unlocks {
        let key = unlock.name.to_lowercase();
        if !by_name.contains_key(&key) {
            order.push(key.clone());
        }
        by_name.insert(key, unlock);
    }
    order
        .into_iter()
        .filter_map(|k| by_name.remove(&k))
        .collect()
}

fn resolve_names(achievements: Vec<StoredUnlock>, definitions: &[Value]) -> Vec<StoredUnlock> {
    let names: Vec<&str> = definitions
        .iter()
        .filter_map(|d| d.get("name").and_then(Value::as_str))
        .filter(|n| !n.is_empty())
        .collect();
    let exact: HashSet<String> = names.iter().map(|n| n.to_uppercase()).collect();
    let crc: HashMap<String, &str> = names
        .iter()
        .map(|n| (achievement_formats::crc32_name(n), *n))
        .collect();
    let mut numbered: HashMap<(String, u64), Option<&str>> = HashMap::new();
    let mut by_number: HashMap<u64, Option<&str>> = HashMap::new();
    for name in &names {
        if let Some((prefix, id)) = achievement_formats::split_trailing_number(name) {
            numbered
                .entry((prefix.to_uppercase(), id))
                .and_modify(|n| *n = None)
                .or_insert(Some(*name));
            by_number
                .entry(id)
                .and_modify(|n| *n = None)
                .or_insert(Some(*name));
        }
    }
    achievements
        .into_iter()
        .filter_map(|mut unlock| {
            if unlock.name.starts_with(achievement_formats::CRC32_PREFIX) {
                unlock.name = (*crc.get(&unlock.name.to_lowercase())?).to_string();
                return Some(unlock);
            }
            if exact.is_empty() || exact.contains(&unlock.name.to_uppercase()) {
                return Some(unlock);
            }
            if let Some((prefix, id)) = achievement_formats::split_trailing_number(&unlock.name)
                && let Some(Some(name)) = numbered.get(&(prefix.to_uppercase(), id))
            {
                unlock.name = (*name).to_string();
            } else if let Ok(id) = unlock.name.parse::<u64>()
                && let Some(Some(name)) = by_number.get(&id)
            {
                unlock.name = (*name).to_string();
            }
            Some(unlock)
        })
        .collect()
}

fn parse_all(files: &[AchievementFile]) -> Vec<StoredUnlock> {
    files
        .iter()
        .flat_map(|f| achievement_files::parse(&f.path, f.source))
        .map(|u| StoredUnlock::new(u.name, u.unlock_time))
        .collect()
}

// ---- the sync worker's records -----------------------------------------

/// An unlock as the sync sends it (a hardcore unlock with its hardcore time).
fn sync_entry(unlock: &StoredUnlock) -> Value {
    match unlock.hardcore_unlock_time {
        None => json!({ "name": unlock.name, "unlockTime": unlock.unlock_time }),
        Some(hardcore) => json!({ "name": unlock.name, "unlockTime": hardcore, "hardcore": true }),
    }
}

/// The PUT /profile/games/achievements body.
pub fn sync_payload(remote_id: &str, achievements: &[StoredUnlock]) -> Value {
    json!({
        "id": remote_id,
        "achievements": achievements.iter().map(sync_entry).collect::<Vec<_>>(),
    })
}

/// What a sync sends, so the same unlocks aren't sent twice: the remote id
/// and the entries by uppercase name.
pub fn fingerprint(remote_id: &str, achievements: &[StoredUnlock]) -> String {
    let mut entries: Vec<Value> = achievements
        .iter()
        .map(|a| {
            let mut entry = sync_entry(a);
            entry["name"] = json!(a.name.to_uppercase());
            entry
        })
        .collect();
    entries.sort_by_key(|a| text(a, "name"));
    serde_json::to_string(&json!([remote_id, entries])).unwrap_or_default()
}

/// Server errors, 408, 409 and 429 are retried.
pub fn is_retryable(status: u16) -> bool {
    status >= 500 || SYNC_RETRYABLE_CLIENT_STATUSES.contains(&status)
}

/// The retry delay: exponential backoff with jitter (no Retry-After: the API
/// client drops headers).
pub fn retry_delay(attempts: i64, jitter: impl FnOnce(i64) -> i64) -> i64 {
    let exponent = attempts.clamp(0, SYNC_MAX_RETRY_EXPONENT as i64) as u32;
    let backoff = SYNC_MAX_RETRY_DELAY_MS.min(SYNC_RETRY_DELAY_MS * 2i64.pow(exponent));
    backoff + jitter(backoff / SYNC_RETRY_JITTER_DIVISOR + 1)
}

/// A number below `max`: xorshift over the clock (no rand dependency).
fn random_below(max: i64) -> i64 {
    if max <= 0 {
        return 0;
    }
    let mut x = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64)
        | 1;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    (x % max as u64) as i64
}

fn pending_key(context: &AuthContext, game_key: &str) -> String {
    serde_json::to_string(&json!([context.environment, context.user_id, game_key]))
        .unwrap_or_default()
}

fn unlocks_of(record: &Value) -> Vec<StoredUnlock> {
    record
        .get("achievements")
        .and_then(Value::as_array)
        .map(|list| list.iter().filter_map(StoredUnlock::from_json).collect())
        .unwrap_or_default()
}

fn int(record: &Value, key: &str) -> i64 {
    record.get(key).and_then(Value::as_f64).unwrap_or(0.0) as i64
}

fn is_terminal(record: &Value) -> bool {
    record.get("terminal").and_then(Value::as_bool) == Some(true)
}

// ---- the watcher --------------------------------------------------------

/// Achievement files by object id.
type FilesById = HashMap<String, Vec<AchievementFile>>;

#[derive(Default)]
struct Scans {
    static_files: Option<FilesById>,
    nested_files: Option<FilesById>,
    steam: Option<SteamListing>,
}

#[derive(Default)]
struct FileState {
    /// the last mtime per file (None: it could not be read)
    stats: HashMap<PathBuf, Option<SystemTime>>,
    /// the entries of each file-per-unlock folder
    flt: HashMap<PathBuf, HashSet<String>>,
    retried: HashMap<PathBuf, (u32, Instant)>,
}

impl FileState {
    fn failed_read(&mut self, path: &Path) {
        let now = Instant::now();
        let (attempts, due) = self.retried.entry(path.to_path_buf()).or_insert((0, now));
        *attempts = attempts.saturating_add(1);
        let delay = FAILED_READ_RETRY
            .saturating_mul(1 << (*attempts - 1).min(FAILED_READ_MAX_DOUBLINGS))
            .min(FAILED_READ_MAX_RETRY);
        *due = now + delay;
    }

    #[cfg(any(windows, target_os = "linux"))]
    fn due_retries(&self) -> Vec<PathBuf> {
        let now = Instant::now();
        self.retried
            .iter()
            .filter(|(_, (_, due))| now >= *due)
            .map(|(path, _)| path.clone())
            .collect()
    }

    fn retry_due(&self, path: &Path) -> bool {
        self.retried
            .get(path)
            .is_some_and(|(_, due)| Instant::now() >= *due)
    }

    /// Whether the file changed since the last look (the first sighting
    /// counts as a change)
    fn changed(&mut self, file: &AchievementFile) -> bool {
        if file.source == AchievementSource::FilePerUnlock {
            return self.flt_changed(&file.path);
        }
        match std::fs::metadata(&file.path).and_then(|m| m.modified()) {
            Ok(modified) => {
                let previous = self.stats.insert(file.path.clone(), Some(modified));
                let changed = previous != Some(Some(modified));
                if changed && previous.is_some_and(|previous| previous.is_some()) {
                    self.retried.remove(&file.path);
                }
                changed || self.retry_due(&file.path)
            }
            Err(_) => {
                self.stats.insert(file.path.clone(), None);
                false
            }
        }
    }

    /// True when entries were added since the last look.
    fn flt_changed(&mut self, path: &Path) -> bool {
        match std::fs::read_dir(path) {
            Ok(entries) => {
                let current: HashSet<String> = entries
                    .flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect();
                let previous = self.flt.insert(path.to_path_buf(), current.clone());
                previous.is_some_and(|p| current.difference(&p).next().is_some())
            }
            Err(_) => {
                self.flt.insert(path.to_path_buf(), HashSet::new());
                false
            }
        }
    }

    /// The pre-search records the mtime it parsed.
    fn record(&mut self, path: &Path) {
        let modified = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        self.stats.insert(path.to_path_buf(), modified);
    }
}

#[derive(Default)]
struct State {
    files: FileState,
    locations: LocationsCache,
    processing: HashSet<String>,
    /// the games whose files had their first sync
    already_synced: HashSet<String>,
}

#[derive(Default)]
struct SyncState {
    /// acknowledged fingerprints per pending key
    acknowledged: HashMap<String, String>,
    dispatched_at: HashMap<String, i64>,
    woken: bool,
}

type Live = (Arc<Game>, Vec<AchievementFile>);

fn in_parallel<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let mut done: Vec<(usize, R)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..PRE_SEARCH_FETCHES.min(items.len()))
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(item) = items.get(index) else {
                            return done;
                        };
                        done.push((index, work(item)));
                    }
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| {
                worker
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    });
    done.sort_unstable_by_key(|(index, _)| *index);
    done.into_iter().map(|(_, result)| result).collect()
}

struct Found {
    game: Arc<Game>,
    unlocks: Vec<StoredUnlock>,
    generation: u64,
}

pub struct Watcher {
    api: Arc<HydraApi>,
    db: Arc<Db>,
    memory: &'static Memory,
    config: Config,
    events: Arc<dyn Events>,
    state: Mutex<State>,
    games: Mutex<SublevelCache<Arc<Game>>>,
    /// one merge at a time
    merge: Mutex<()>,
    pre_searched: AtomicBool,
    sync: Mutex<SyncState>,
    sync_wake: Condvar,
    sync_seen: Mutex<(Option<AuthContext>, SublevelCache<()>)>,
    #[cfg(any(windows, target_os = "linux"))]
    tracked: Mutex<tracked::Slot>,
    #[cfg(any(windows, target_os = "linux"))]
    touched: Mutex<HashSet<String>>,
}

impl Watcher {
    pub fn new(
        api: Arc<HydraApi>,
        db: Arc<Db>,
        config: Config,
        events: Arc<dyn Events>,
    ) -> Arc<Self> {
        Self::with_memory(api, db, config, events, achievement_store::memory())
    }

    fn with_memory(
        api: Arc<HydraApi>,
        db: Arc<Db>,
        config: Config,
        events: Arc<dyn Events>,
        memory: &'static Memory,
    ) -> Arc<Self> {
        Arc::new(Self {
            api,
            db,
            memory,
            config,
            events,
            state: Mutex::new(State::default()),
            games: Mutex::new(SublevelCache::new(keys::GAMES)),
            merge: Mutex::new(()),
            pre_searched: AtomicBool::new(false),
            sync: Mutex::new(SyncState::default()),
            sync_wake: Condvar::new(),
            sync_seen: Mutex::new((None, SublevelCache::new(PENDING_SYNC))),
            #[cfg(any(windows, target_os = "linux"))]
            tracked: Mutex::default(),
            #[cfg(any(windows, target_os = "linux"))]
            touched: Mutex::default(),
        })
    }

    /// Starts the watch loop and the sync worker. `pre_search` runs first
    /// when signed in.
    pub fn start(self: &Arc<Self>, pre_search: bool) {
        achievement_files::steam_live_since();
        let watcher = self.clone();
        std::thread::Builder::new()
            .name("achievement-watcher".into())
            .spawn(move || {
                if pre_search {
                    watcher.pre_search();
                }
                let mut waiter = crate::achievement_wake::Waiter::new();
                loop {
                    let live = watcher.watch_pass();
                    waiter.watch_folders(&crate::achievement_wake::folders_of(
                        live.iter()
                            .flat_map(|(_, files)| files.iter().map(|file| file.path.clone()))
                            .filter(|path| !crate::achievement_games::is_silksong_log(path)),
                    ));
                    let deadline = std::time::Instant::now() + WATCH_INTERVAL;
                    loop {
                        let left = deadline.saturating_duration_since(std::time::Instant::now());
                        if left.is_zero() {
                            break;
                        }
                        match waiter.wait(left) {
                            crate::achievement_wake::Wake::Timeout => break,
                            crate::achievement_wake::Wake::Signaled => {
                                watcher.watch_pass();
                            }
                            crate::achievement_wake::Wake::FolderChanged => {
                                watcher.watch_live(&live)
                            }
                        }
                    }
                }
            })
            .ok();
        let worker = self.clone();
        std::thread::Builder::new()
            .name("achievement-sync".into())
            .spawn(move || worker.sync_loop())
            .ok();
    }

    pub fn has_finished_pre_search(&self) -> bool {
        self.pre_searched.load(Ordering::SeqCst)
    }

    /// On sign-in and sign-out: forget what this account merged.
    pub fn reset_session(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.already_synced.clear();
        }
        achievement_epic::clear();
        self.memory.clear();
        self.pre_searched.store(false, Ordering::SeqCst);
        self.trigger_sync();
    }

    /// A game's files for an achievements reset, without Steam's library
    /// cache: the shared folders' files (Windows', or the game's effective
    /// Wine prefix's), the nested Goldberg / GSE save folders and the game
    /// directory's (its executable resolved inside the prefix). Steam games
    /// only; none for a game that isn't in the library.
    pub fn reset_files(&self, shop: &str, object_id: &str) -> Vec<AchievementFile> {
        let Some(game) = self.game(shop, object_id) else {
            return Vec::new();
        };
        let prefs = self.preferences();
        let prefix = self.prefix_of(&game, prefs.as_ref());
        let Some(folders) = self.folders_of(prefix.as_deref()) else {
            return Vec::new();
        };
        let executable = Self::executable_of(&game, prefix.as_deref());
        let query = GameFilesQuery {
            shop: &game.shop,
            object_id: &game.object_id,
            executable: executable.as_deref(),
            folders: &folders,
            steam: None,
            steam_listing: None,
            steam_install: Some(&self.config.steam),
            static_files: None,
            nested_files: None,
            all_profiles: true,
        };
        let Ok(mut state) = self.state.lock() else {
            return Vec::new();
        };
        let mut files = collect_game_files(&query, &mut state.locations);
        crate::achievement_games::mark_reset(&files);
        files.retain(|f| !crate::achievement_games::holds_game_progress(f.source));
        drop(state);
        #[cfg(any(windows, target_os = "linux"))]
        self.touch(&game.key());
        files
    }

    /// The next look at these files counts as a change.
    pub fn forget_files(&self, game_key: &str, paths: &[PathBuf]) {
        achievement_epic::forget(game_key);
        if let Ok(mut state) = self.state.lock() {
            state.already_synced.remove(game_key);
            for path in paths {
                state.files.stats.remove(path);
                state.files.flt.remove(path);
            }
        }
        #[cfg(any(windows, target_os = "linux"))]
        self.touch(game_key);
    }

    pub fn forget_locations(&self, shop: &str, object_id: &str) {
        let Some(game) = self.game(shop, object_id) else {
            return;
        };
        let prefs = self.preferences();
        let prefix = self.prefix_of(&game, prefs.as_ref());
        let Some(executable) = Self::executable_of(&game, prefix.as_deref()) else {
            return;
        };
        if let Ok(mut state) = self.state.lock() {
            state.locations.forget(&executable);
        }
        #[cfg(any(windows, target_os = "linux"))]
        self.touch(&game.key());
    }

    fn refreshed_games(&self) -> Option<MutexGuard<'_, SublevelCache<Arc<Game>>>> {
        let mut games = self
            .games
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let refreshed = games.refresh(&self.db, |_, game: Value| {
            if game.get("isDeleted").and_then(Value::as_bool) == Some(true) {
                return None;
            }
            Game::from_json(&game).map(Arc::new)
        });
        refreshed.is_ok().then_some(games)
    }

    fn games(&self) -> Vec<Arc<Game>> {
        self.refreshed_games()
            .map(|games| games.entries().values().cloned().collect())
            .unwrap_or_default()
    }

    fn preferences(&self) -> Option<Value> {
        self.db.get(keys::USER_PREFERENCES)
    }

    fn game(&self, shop: &str, object_id: &str) -> Option<Game> {
        let value: Value = self.db.get_in(keys::GAMES, &keys::game(shop, object_id))?;
        if value.get("isDeleted").and_then(Value::as_bool) == Some(true) {
            return None;
        }
        Game::from_json(&value)
    }

    /// The game's effective Wine prefix.
    fn prefix_of(&self, game: &Game, prefs: Option<&Value>) -> Option<PathBuf> {
        let Layout::Wine { roots, .. } = &self.config.layout else {
            return None;
        };
        let Some(roots) = roots else {
            return game.wine_prefix.as_ref().map(PathBuf::from);
        };
        let prefix = wine::effective_prefix(
            roots,
            prefs.and_then(Value::as_object),
            game.wine_prefix.as_deref(),
            Some(&game.object_id),
        )?;
        Some(wine::resolve_prefix_path(
            &prefix.to_string_lossy(),
            &wine::home(),
        ))
    }

    fn folders_of(&self, prefix: Option<&Path>) -> Option<Folders> {
        match &self.config.layout {
            Layout::Windows(folders) => Some(folders.clone()),
            Layout::Wine { user, .. } => prefix.map(|prefix| Folders::wine(prefix, user)),
        }
    }

    /// The game's executable: inside the Wine prefix when the file is there.
    fn executable_of(game: &Game, prefix: Option<&Path>) -> Option<PathBuf> {
        let executable = game.executable.as_ref()?;
        if let Some(prefix) = prefix {
            let prefixed = prefix.join(executable.trim_start_matches(['/', '\\']));
            if file_notes::metadata(&prefixed).is_ok() {
                return Some(prefixed);
            }
        }
        Some(PathBuf::from(executable))
    }

    fn is_steam_enabled(prefs: Option<&Value>) -> bool {
        prefs
            .and_then(|p| p.get("enableSteamAchievements"))
            .and_then(Value::as_bool)
            .unwrap_or(true)
    }

    /// One game's achievement files.
    fn files_of(&self, game: &Game, prefs: Option<&Value>, scans: &Scans) -> Vec<AchievementFile> {
        let prefix = self.prefix_of(game, prefs);
        let Some(folders) = self.folders_of(prefix.as_deref()) else {
            return Vec::new();
        };
        let steam = Self::is_steam_enabled(prefs).then_some(&self.config.steam);
        let executable = Self::executable_of(game, prefix.as_deref());
        let query = GameFilesQuery {
            shop: &game.shop,
            object_id: &game.object_id,
            executable: executable.as_deref(),
            folders: &folders,
            steam,
            steam_listing: scans.steam.as_ref(),
            steam_install: Some(&self.config.steam),
            static_files: scans.static_files.as_ref(),
            nested_files: scans.nested_files.as_ref(),
            all_profiles: false,
        };
        let Ok(mut state) = self.state.lock() else {
            return Vec::new();
        };
        collect_game_files(&query, &mut state.locations)
    }

    /// The scans done once per pass: Steam's folders, and on Windows the
    /// shared ones.
    fn shared_scans(&self) -> Scans {
        let steam = self.config.steam.listing();
        match &self.config.layout {
            Layout::Windows(folders) => Scans {
                static_files: Some(achievement_files::find_all(folders)),
                nested_files: Some(achievement_game_files::find_nested(folders)),
                steam,
            },
            Layout::Wine { .. } => Scans {
                steam,
                ..Scans::default()
            },
        }
    }

    /// One look at every game's files, every 2s once the pre-search is done.
    pub fn watch(&self) {
        self.watch_pass();
    }

    fn watch_live(&self, live: &[Live]) {
        for (game, files) in live {
            if let Err(error) = self.process_changed(game, files) {
                log::error!(target: "achievements", "{} {}: {error}", game.shop, game.object_id);
            }
        }
    }

    fn watch_pass(&self) -> Vec<Live> {
        self.trigger_changed_sync();
        if !self.has_finished_pre_search() {
            return Vec::new();
        }
        #[cfg(any(windows, target_os = "linux"))]
        if let Some(live) = self.tracked_pass() {
            return live;
        }
        let games = self.games();
        if games.is_empty() {
            return Vec::new();
        }
        let prefs = self.preferences();
        let scans = self.shared_scans();
        games
            .into_iter()
            .filter_map(|game| {
                let files = self.files_of(&game, prefs.as_ref(), &scans);
                self.look(game, files)
            })
            .collect()
    }

    fn look(&self, game: Arc<Game>, files: Vec<AchievementFile>) -> Option<Live> {
        if files.is_empty() && game.shop != "epic" {
            return None;
        }
        let running = crate::achievement_wake::is_running(&game.key());
        let released = crate::achievement_games::release_on_launch(&files, running);
        if !released.is_empty()
            && let Ok(mut state) = self.state.lock()
        {
            for path in &released {
                state.files.stats.remove(path);
            }
        }
        if let Err(error) = self.process_changed(&game, &files) {
            log::error!(target: "achievements", "{} {}: {error}", game.shop, game.object_id);
        }
        running.then_some((game, files))
    }

    /// Merges the unlocks of the files that changed.
    fn process_changed(&self, game: &Game, files: &[AchievementFile]) -> Result<usize, ApiError> {
        let generation = self.memory.reset_generation(&game.shop, &game.object_id);
        let key = game.key();
        let changed: Vec<AchievementFile> = {
            let Ok(mut state) = self.state.lock() else {
                return Ok(0);
            };
            if !state.processing.insert(key.clone()) {
                drop(state);
                #[cfg(any(windows, target_os = "linux"))]
                self.touch(&key);
                return Ok(0);
            }
            files
                .iter()
                .filter(|f| state.files.changed(f))
                .cloned()
                .collect()
        };
        let result = if changed.is_empty() {
            if game.shop == "epic" && achievement_epic::should_retry_unresolved(&key) {
                self.merge(game, Vec::new(), true, generation)
            } else {
                Ok(0)
            }
        } else {
            for file in &changed {
                log::info!(target: "achievements", "change in {}", file.path.display());
            }
            let mut parsed = Vec::new();
            for file in &changed {
                match achievement_files::parse_checked(&file.path, file.source) {
                    Some(list) => {
                        if let Ok(mut state) = self.state.lock() {
                            state.files.retried.remove(&file.path);
                        }
                        parsed.extend(
                            list.into_iter()
                                .map(|u| StoredUnlock::new(u.name, u.unlock_time)),
                        )
                    }
                    None => {
                        if let Ok(mut state) = self.state.lock() {
                            state.files.failed_read(&file.path);
                        }
                    }
                }
            }
            let unique = dedupe_detected(parsed);
            if unique.is_empty() {
                Ok(0)
            } else {
                self.merge(game, unique, true, generation)
            }
        };
        if let Ok(mut state) = self.state.lock() {
            state.processing.remove(&key);
        }
        result
    }

    /// The emulator trophy unlocks of a game (its stored record).
    fn emulator_trophies(&self, game: &Game) -> Vec<StoredUnlock> {
        match self.db.get_in::<Value>(keys::GAMES, &game.key()) {
            Some(record) => self.events.emulator_trophy_unlocks(&record),
            None => Vec::new(),
        }
    }

    /// Merges the unlocks an emulator's trophy files have (the sessions'
    /// trophy watchers): how many were new. Blocking.
    pub fn merge_unlocks(
        &self,
        shop: &str,
        object_id: &str,
        achievements: Vec<StoredUnlock>,
        publish: bool,
        options: MergeOptions,
    ) -> Result<usize, ApiError> {
        let Some(game) = self.game(shop, object_id) else {
            return Ok(0);
        };
        let generation = self.memory.reset_generation(shop, object_id);
        self.merge_with(&game, achievements, publish, generation, options)
    }

    /// Merges unlocks into memory: returns how many were new.
    fn merge(
        &self,
        game: &Game,
        achievements: Vec<StoredUnlock>,
        publish: bool,
        generation: u64,
    ) -> Result<usize, ApiError> {
        self.merge_with(
            game,
            achievements,
            publish,
            generation,
            MergeOptions::default(),
        )
    }

    fn merge_with(
        &self,
        game: &Game,
        achievements: Vec<StoredUnlock>,
        publish: bool,
        generation: u64,
        options: MergeOptions,
    ) -> Result<usize, ApiError> {
        let epic = game.shop == "epic";
        let new_count;
        let refresh;
        {
            let _merge = self.merge.lock().unwrap_or_else(|e| e.into_inner());
            if self.memory.reset_generation(&game.shop, &game.object_id) != generation {
                return Ok(0);
            }
            let fetch = || {
                achievement_store::game_achievement_data(
                    &self.api,
                    &self.db,
                    self.memory,
                    &game.shop,
                    &game.object_id,
                    false,
                )
            };
            if self.memory.get(&game.shop, &game.object_id).is_none() {
                fetch()?;
            } else if epic
                && achievement_epic::should_retry_unresolved(&game.key())
                && let Err(error) = fetch()
            {
                log::warn!(
                    target: "achievements",
                    "Could not refresh the Epic catalogue for {}: {error}",
                    game.object_id
                );
            }
            let entry = self
                .memory
                .get(&game.shop, &game.object_id)
                .unwrap_or_default();
            let (achievements, upload) = if epic {
                let key = game.key();
                let pending: Vec<StoredUnlock> = achievements
                    .into_iter()
                    .chain(achievement_epic::unresolved(&key))
                    .collect();
                if !pending.is_empty() {
                    let (resolved, unresolved) =
                        achievement_epic::resolve_names(pending, &entry.definitions);
                    if !unresolved.is_empty() {
                        log::info!(
                            target: "achievements",
                            "Epic achievement ids missing from the catalogue {}: {:?}",
                            game.object_id,
                            unresolved.iter().map(|u| u.name.as_str()).collect::<Vec<_>>()
                        );
                    }
                    achievement_epic::add_resolved(&key, resolved);
                    achievement_epic::set_unresolved(&key, unresolved);
                }
                let local = achievement_epic::resolved(&key);
                if local.is_empty() {
                    return Ok(0);
                }
                (local.clone(), Some(local))
            } else {
                (resolve_names(achievements, &entry.definitions), None)
            };
            let (new, merged) = compute_merge(&entry.unlocked, &achievements);
            // the souvenir is taken before the notification shows
            let souvenir = publish
                && !options.skip_souvenir_capture
                && souvenir_request(game, &new, &entry.definitions).is_some_and(|request| {
                    let context = self.api.auth_context();
                    let current = || match &context {
                        Some(context) => self.is_current(context),
                        None => self.api.auth_context().is_none(),
                    };
                    self.events.capture_souvenir(request, &current)
                });
            if publish && !new.is_empty() {
                let notice = build_notice(game, &new, &entry.definitions, entry.unlocked.len());
                if !notice.achievements.is_empty() {
                    log::info!(
                        target: "achievements",
                        "publishing notification for {} {}",
                        game.object_id, game.title
                    );
                    self.events.unlocked(notice);
                }
            }
            let should_sync = game.remote_id.is_some()
                && self.has_finished_pre_search()
                && !(epic && game.source.as_deref() == Some("epic"))
                && upload.as_ref().is_none_or(|u| !u.is_empty());
            self.memory
                .set_unlocked(&game.shop, &game.object_id, merged.clone());
            if should_sync
                && let (Some(context), Some(remote_id)) =
                    (self.api.auth_context(), game.remote_id.as_deref())
            {
                self.enqueue(
                    &context,
                    &game.key(),
                    remote_id,
                    &game.shop,
                    &game.object_id,
                    upload.unwrap_or(merged),
                );
            }
            new_count = new.len();
            refresh = publish || options.always_update_interface;
            if souvenir {
                self.events.souvenir_queued();
            }
        }
        if refresh {
            self.send_update(&game.shop, &game.object_id);
        }
        self.trigger_sync();
        Ok(new_count)
    }

    /// The game's list (cached definitions) sent to the pages.
    fn send_update(&self, shop: &str, object_id: &str) {
        if !self.events.wants_updates(shop, object_id) {
            return;
        }
        let generation = self.memory.reset_generation(shop, object_id);
        match achievements::unlocked_achievements_with(
            &self.api,
            &self.db,
            self.memory,
            shop,
            object_id,
            true,
        ) {
            Ok(_) if self.memory.reset_generation(shop, object_id) != generation => {}
            Ok(list) => self.events.updated(shop, object_id, list),
            Err(error) => {
                log::error!(target: "achievements", "refresh {shop} {object_id}: {error}")
            }
        }
    }

    /// Merges a game's files once (no notification per achievement; a
    /// combined one after the pre-search).
    pub fn first_sync_if_needed(&self, shop: &str, object_id: &str) -> Result<(), ApiError> {
        let new = self.first_sync_counting(shop, object_id)?;
        if new > 0 && self.has_finished_pre_search() {
            let icons = self
                .game(shop, object_id)
                .and_then(|game| game.icon_url)
                .into_iter()
                .collect();
            self.events.combined_with_icons(1, new, icons);
        }
        Ok(())
    }

    /// The batch around a library scan: the games whose executable it found
    /// (files with unlocks the memory doesn't have are merged silently and
    /// uploaded when the API is behind) and the games it added (their first
    /// sync), then one combined notification for the whole batch. Blocking:
    /// call it from the scan's worker.
    pub fn run_scan_batch(&self, linked: &[(String, String)], added: &[(String, String)]) {
        // the most new unlocks per game
        let mut counts: HashMap<String, usize> = HashMap::new();
        let mut count = |key: String, new: usize| {
            if new > 0 {
                let entry = counts.entry(key).or_insert(0);
                *entry = (*entry).max(new);
            }
        };
        if !linked.is_empty() && self.api.is_logged_in() {
            let mut synced = 0;
            for (shop, object_id) in linked {
                let Some(game) = self.game(shop, object_id).map(Arc::new) else {
                    continue;
                };
                let files = self.files_of(&game, self.preferences().as_ref(), &Scans::default());
                // any unlock the memory doesn't have
                let merged: HashSet<String> = self
                    .memory
                    .unlocked(shop, object_id)
                    .into_iter()
                    .map(|u| u.name.to_uppercase())
                    .collect();
                let unmerged = files.iter().any(|file| {
                    achievement_files::parse(&file.path, file.source)
                        .iter()
                        .any(|u| !merged.contains(&u.name.to_uppercase()))
                });
                if !unmerged {
                    continue;
                }
                synced += 1;
                let (new, behind) = self.pre_process(self.pre_read(game.clone(), &files));
                // upload when the API is behind
                if behind
                    && game.remote_id.is_some()
                    && let Err(error) = self.merge(
                        &game,
                        Vec::new(),
                        false,
                        self.memory.reset_generation(&game.shop, &game.object_id),
                    )
                {
                    log::error!(
                        target: "achievements",
                        "failed to upload batch achievements {} {}: {error}",
                        game.object_id, game.title
                    );
                }
                count(game.key(), new);
            }
            if synced > 0 {
                log::info!(target: "achievements", "Batch achievements synced {synced} games");
            }
        }
        // the added games' first sync
        for (shop, object_id) in added {
            match self.first_sync_counting(shop, object_id) {
                Ok(new) if self.has_finished_pre_search() => {
                    count(keys::game(shop, object_id), new)
                }
                Ok(_) => {}
                Err(error) => log::error!(
                    target: "achievements",
                    "Error syncing batch game achievements {object_id}: {error}"
                ),
            }
        }
        let total: usize = counts.values().sum();
        if total > 0 {
            let icons = linked
                .iter()
                .chain(added)
                .filter(|(shop, object_id)| counts.contains_key(&keys::game(shop, object_id)))
                .filter_map(|(shop, object_id)| self.game(shop, object_id)?.icon_url)
                .take(COMBINED_ICONS_MAX)
                .collect();
            self.events.combined_with_icons(counts.len(), total, icons);
        }
    }

    /// The first sync inside a batch: the new count instead of a
    /// notification.
    fn first_sync_counting(&self, shop: &str, object_id: &str) -> Result<usize, ApiError> {
        if shop == "custom" {
            return Ok(0);
        }
        let key = keys::game(shop, object_id);
        {
            let Ok(mut state) = self.state.lock() else {
                return Ok(0);
            };
            if !state.already_synced.insert(key.clone()) {
                return Ok(0);
            }
        }
        let forget = || {
            if let Ok(mut state) = self.state.lock() {
                state.already_synced.remove(&key);
            }
        };
        let Some(game) = self.game(shop, object_id) else {
            return Ok(0);
        };
        let generation = self.memory.reset_generation(&game.shop, &game.object_id);
        let files = self.files_of(&game, self.preferences().as_ref(), &Scans::default());
        let mut unlocks = parse_all(&files);
        unlocks.extend(self.emulator_trophies(&game));
        let new = match self.merge(&game, unlocks, false, generation) {
            Ok(n) => n,
            Err(error) => {
                forget();
                return Err(error);
            }
        };
        if game.remote_id.is_none() {
            forget();
        }
        Ok(new)
    }

    /// A game's first sync again (game launch, executable change, add to
    /// library).
    pub fn sync_game_files(&self, shop: &str, object_id: &str) -> Result<(), ApiError> {
        if let Ok(mut state) = self.state.lock() {
            state.already_synced.remove(&keys::game(shop, object_id));
        }
        self.first_sync_if_needed(shop, object_id)
    }

    /// The page's list after merging local files.
    pub fn sync_and_get(
        &self,
        shop: &str,
        object_id: &str,
    ) -> Result<achievements::UnlockedAchievements, ApiError> {
        if let Err(error) = self.first_sync_if_needed(shop, object_id) {
            log::error!(target: "achievements", "first sync {shop} {object_id}: {error}");
        }
        achievements::unlocked_achievements_with_revision(
            &self.api,
            &self.db,
            self.memory,
            shop,
            object_id,
            false,
        )
    }

    fn pre_read(&self, game: Arc<Game>, files: &[AchievementFile]) -> Found {
        let generation = self.memory.reset_generation(&game.shop, &game.object_id);
        let mut unlocks = Vec::new();
        for file in files {
            if let Ok(mut state) = self.state.lock() {
                state.files.record(&file.path);
            }
            let parsed = achievement_files::parse(&file.path, file.source);
            if !parsed.is_empty() {
                log::info!(
                    target: "achievements",
                    "file for {}: {} ({} unlocked)",
                    game.title,
                    file.path.display(),
                    parsed.len()
                );
            }
            unlocks.extend(
                parsed
                    .into_iter()
                    .map(|u| StoredUnlock::new(u.name, u.unlock_time)),
            );
        }
        unlocks.extend(self.emulator_trophies(&game));
        Found {
            game,
            unlocks,
            generation,
        }
    }

    fn fetch_definitions(&self, found: &[Found]) {
        let missing: Vec<&Game> = found
            .iter()
            .filter(|found| !found.unlocks.is_empty())
            .map(|found| &*found.game)
            .filter(|game| self.memory.get(&game.shop, &game.object_id).is_none())
            .collect();
        in_parallel(&missing, |game| {
            if let Err(error) = achievement_store::game_achievement_data(
                &self.api,
                &self.db,
                self.memory,
                &game.shop,
                &game.object_id,
                false,
            ) {
                log::warn!(
                    target: "achievements",
                    "pre-search definitions {}: {error}",
                    game.object_id
                );
            }
        });
    }

    /// Merges silently, then counts what is new against the remote and the
    /// already reported counts.
    fn pre_process(&self, found: Found) -> (usize, bool) {
        let Found {
            game,
            unlocks,
            generation,
        } = found;
        let game = &*game;
        if unlocks.is_empty() {
            return (0, false);
        }
        match self.merge(game, unlocks, false, generation) {
            Ok(0) => {}
            Ok(_) => self.send_update(&game.shop, &game.object_id),
            Err(error) => {
                log::error!(target: "achievements", "pre-search {}: {error}", game.object_id);
            }
        }
        let merged = self.memory.unlocked(&game.shop, &game.object_id).len() as i64;
        let already = game.unlocked_count.max(game.reported_count);
        self.persist_reported_count(game, merged);
        (
            (merged - already).max(0) as usize,
            merged > game.unlocked_count,
        )
    }

    fn persist_reported_count(&self, game: &Game, count: i64) {
        let key = game.key();
        let Some(mut current) = self.db.get_in::<Value>(keys::GAMES, &key) else {
            return;
        };
        if current
            .get("reportedUnlockedAchievementCount")
            .and_then(Value::as_f64)
            == Some(count as f64)
        {
            return;
        }
        current["reportedUnlockedAchievementCount"] = json!(count);
        if let Err(error) = self.db.put_in(keys::GAMES, &key, &current) {
            log::error!(
                target: "achievements",
                "failed to persist reported count for {}: {error}",
                game.object_id
            );
        }
    }

    fn files_of_every_game(&self) -> Vec<Live> {
        #[cfg(any(windows, target_os = "linux"))]
        if let Some(live) = self.tracked_start() {
            return live;
        }
        let games = self.games();
        let prefs = self.preferences();
        let scans = self.shared_scans();
        games
            .into_iter()
            .map(|game| {
                let files = self.files_of(&game, prefs.as_ref(), &scans);
                (game, files)
            })
            .collect()
    }

    /// The pre-search: merges every game's files without notifications,
    /// uploads what the API is missing, then one combined notification.
    pub fn pre_search(&self) {
        work_pace::calmly(crate::achievement_wake::is_any_running, || {
            self.search_every_game()
        });
    }

    fn search_every_game(&self) {
        let live = self.files_of_every_game();
        let found: Vec<Found> = live
            .iter()
            .map(|(game, files)| {
                work_pace::rest();
                self.pre_read(game.clone(), files)
            })
            .collect();
        let games: Vec<Arc<Game>> = live.iter().map(|(game, _)| game.clone()).collect();
        self.fetch_definitions(&found);
        let results: Vec<(usize, bool)> = found
            .into_iter()
            .map(|found| self.pre_process(found))
            .collect();
        let games_with_new = results.iter().filter(|(new, _)| *new > 0).count();
        let total_new: usize = results.iter().map(|(new, _)| new).sum();
        let icons: Vec<String> = games
            .iter()
            .zip(&results)
            .filter(|(_, (new, _))| *new > 0)
            .filter_map(|(game, _)| game.icon_url.clone())
            .take(COMBINED_ICONS_MAX)
            .collect();
        self.pre_searched.store(true, Ordering::SeqCst);
        // upload what the API is missing
        for (game, (_, behind)) in games.iter().zip(&results) {
            if *behind
                && game.remote_id.is_some()
                && let Err(error) = self.merge(
                    game,
                    Vec::new(),
                    false,
                    self.memory.reset_generation(&game.shop, &game.object_id),
                )
            {
                log::error!(
                    target: "achievements",
                    "failed to upload achievements found on startup {} {}: {error}",
                    game.object_id, game.title
                );
            }
        }
        #[cfg(any(windows, target_os = "linux"))]
        for (game, files) in live {
            self.look(game, files);
        }
        log::info!(
            target: "achievements",
            "pre-search done, {total_new} new in {games_with_new} games ({} games)",
            games.len()
        );
        if total_new > 0 {
            let events = self.events.clone();
            std::thread::spawn(move || {
                std::thread::sleep(PRE_SEARCH_NOTIFICATION_DELAY);
                events.combined_with_icons(games_with_new, total_new, icons);
            });
        }
    }

    /// The game's queued achievement sync dropped (resetting its achievements).
    fn cancel_game_sync(&self, game_key: &str) {
        let Some(context) = self.api.auth_context() else {
            return;
        };
        let key = pending_key(&context, game_key);
        if let Ok(mut sync) = self.sync.lock() {
            sync.acknowledged.remove(&key);
            sync.dispatched_at.remove(&key);
        }
        let _ = self.db.delete_in(PENDING_SYNC, &key);
    }

    pub fn reset_game(
        &self,
        shop: &str,
        object_id: &str,
        remote: impl FnOnce() -> Result<(), ApiError>,
    ) -> Result<(), ApiError> {
        {
            let _request = request_lock();
            remote()?;
            let _merge = self.merge.lock().unwrap_or_else(|e| e.into_inner());
            self.cancel_game_sync(&keys::game(shop, object_id));
            self.memory.reset_unlocked(shop, object_id);
        }
        match achievements::unlocked_achievements_with(
            &self.api,
            &self.db,
            self.memory,
            shop,
            object_id,
            false,
        ) {
            Ok(list) => self.events.updated(shop, object_id, list),
            Err(error) => {
                log::error!(target: "achievements", "refresh {shop} {object_id}: {error}")
            }
        }
        self.trigger_sync();
        Ok(())
    }

    // ---- sync worker ----------------------------------------------------

    fn trigger_changed_sync(&self) {
        let context = self.api.auth_context();
        let mut seen = self
            .sync_seen
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let generation = seen.1.generation();
        let refreshed = seen
            .1
            .refresh(&self.db, |_, record| (!is_terminal(&record)).then_some(()));
        let is_idle = refreshed.is_ok()
            && seen.1.generation() == generation
            && seen.1.entries().is_empty()
            && seen.0 == context;
        seen.0 = context;
        drop(seen);
        if !is_idle {
            self.trigger_sync();
        }
    }

    /// Wakes the sync worker.
    pub fn trigger_sync(&self) {
        if let Ok(mut sync) = self.sync.lock() {
            sync.woken = true;
            self.sync_wake.notify_all();
        }
    }

    fn is_current(&self, context: &AuthContext) -> bool {
        self.api.auth_context().as_ref() == Some(context)
    }

    fn synced_fingerprint(&self, key: &str, previous: Option<&Value>) -> Option<String> {
        let sync = self.sync.lock().ok()?;
        match previous {
            None => sync.acknowledged.get(key).cloned(),
            Some(record) if is_terminal(record) && !sync.dispatched_at.contains_key(key) => None,
            Some(record) => Some(fingerprint(&text(record, "remoteId"), &unlocks_of(record))),
        }
    }

    /// Queues a game's unlocks for upload, merged with what is already
    /// pending.
    fn enqueue(
        &self,
        context: &AuthContext,
        game_key: &str,
        remote_id: &str,
        shop: &str,
        object_id: &str,
        achievements: Vec<StoredUnlock>,
    ) {
        if self.config.sync_disabled {
            eprintln!(
                "achievements: dev, not uploading {} unlocks for {game_key}",
                achievements.len()
            );
            return;
        }
        if !self.is_current(context) {
            return;
        }
        let key = pending_key(context, game_key);
        let previous: Option<Value> = self.db.get_in(PENDING_SYNC, &key);
        let retry = previous.as_ref().filter(|p| !is_terminal(p));
        let achievements = merge_unlocked_lists(
            &achievements,
            &previous.as_ref().map(unlocks_of).unwrap_or_default(),
        );
        if self.synced_fingerprint(&key, previous.as_ref())
            == Some(fingerprint(remote_id, &achievements))
        {
            return;
        }
        let dispatched = self
            .sync
            .lock()
            .ok()
            .and_then(|s| s.dispatched_at.get(&key).copied())
            .unwrap_or(0);
        let record = json!({
            "context": { "environment": context.environment, "userId": context.user_id, "generation": 0 },
            "gameKey": game_key,
            "remoteId": remote_id,
            "shop": shop,
            "objectId": object_id,
            "achievements": achievements.iter().map(StoredUnlock::to_json).collect::<Vec<_>>(),
            "revision": revision(),
            "attempts": retry.map_or(0, |r| int(r, "attempts")),
            "serverErrors": retry.map_or(0, |r| int(r, "serverErrors")),
            "nextAttemptAt": retry
                .map_or(0, |r| int(r, "nextAttemptAt"))
                .max(dispatched + SYNC_COALESCE_WINDOW_MS),
        });
        if let Err(error) = self.db.put_in(PENDING_SYNC, &key, &record) {
            log::error!(target: "achievements", "failed to queue the sync for {game_key}: {error}");
        }
    }

    /// The pending records of this account, in key order.
    fn records(&self, context: &AuthContext) -> Vec<(String, Value)> {
        self.db
            .entries::<Value>(PENDING_SYNC)
            .unwrap_or_default()
            .into_iter()
            .filter(|(_, r)| {
                r.get("context").is_some_and(|c| {
                    text(c, "environment") == context.environment
                        && text(c, "userId") == context.user_id
                })
            })
            .collect()
    }

    fn sync_loop(&self) {
        loop {
            self.sync_run();
            let wait = self.next_sync_wait();
            let Ok(mut sync) = self.sync.lock() else {
                return;
            };
            if !sync.woken {
                sync = match wait {
                    Some(wait) => match self.sync_wake.wait_timeout(sync, wait) {
                        Ok((guard, _)) => guard,
                        Err(_) => return,
                    },
                    None => match self.sync_wake.wait(sync) {
                        Ok(guard) => guard,
                        Err(_) => return,
                    },
                };
            }
            sync.woken = false;
        }
    }

    /// How long to wait: until the earliest retry, at least 1s.
    fn next_sync_wait(&self) -> Option<Duration> {
        let context = self.api.auth_context()?;
        let at = self
            .records(&context)
            .iter()
            .filter(|(_, r)| !is_terminal(r))
            .map(|(_, r)| int(r, "nextAttemptAt"))
            .min()?;
        Some(Duration::from_millis(
            (at - now_ms()).max(SYNC_RETRY_DELAY_MS) as u64,
        ))
    }

    /// Sends due records one at a time.
    fn sync_run(&self) {
        // a Big Picture test run keeps the queue for the next normal run
        if crate::test_mode::skip("achievement sync (PUT /profile/games/achievements)") {
            return;
        }
        while let Some(context) = self.api.auth_context() {
            let now = now_ms();
            let Some((key, item)) = self
                .records(&context)
                .into_iter()
                .find(|(_, r)| !is_terminal(r) && int(r, "nextAttemptAt") <= now)
            else {
                return;
            };
            if !self.synchronize(&context, &key, &item) {
                return;
            }
        }
    }

    fn synchronize(&self, context: &AuthContext, key: &str, item: &Value) -> bool {
        let latest: Option<Value> = self.db.get_in(PENDING_SYNC, key);
        if !self.is_current(context)
            || latest.as_ref().map(|l| text(l, "revision")) != Some(text(item, "revision"))
        {
            return false;
        }
        if let Ok(mut sync) = self.sync.lock() {
            sync.dispatched_at.insert(key.to_string(), now_ms());
        }
        let remote_id = text(item, "remoteId");
        let achievements = unlocks_of(item);
        let (shop, object_id) = (text(item, "shop"), text(item, "objectId"));
        let (generation, result) = {
            let _request = request_lock();
            let generation = self.memory.reset_generation(&shop, &object_id);
            let current: Option<Value> = self.db.get_in(PENDING_SYNC, key);
            match current {
                None => return true,
                Some(current) if text(&current, "revision") != text(item, "revision") => {
                    return false;
                }
                Some(_) => {}
            }
            (
                generation,
                self.api.put(
                    "/profile/games/achievements",
                    &sync_payload(&remote_id, &achievements),
                    Options {
                        needs_auth: true,
                        timeout: Some(SYNC_REQUEST_TIMEOUT),
                    },
                ),
            )
        };
        match result {
            Ok(response) => {
                let response = response.is_object().then_some(response);
                let reconciled = {
                    let _merge = self.merge.lock().unwrap_or_else(|e| e.into_inner());
                    if self.memory.reset_generation(&shop, &object_id) != generation
                        || self.db.get_in::<Value>(PENDING_SYNC, key).is_none()
                    {
                        return true;
                    }
                    let reconciled = response.as_ref().and_then(|r| self.reconcile(r));
                    if !self.is_current(context) {
                        return false;
                    }
                    let acknowledged = match &response {
                        Some(r) => merge_unlocked_lists(&unlocks_of(r), &achievements),
                        None => achievements.clone(),
                    };
                    if let Ok(mut sync) = self.sync.lock() {
                        sync.acknowledged
                            .insert(key.to_string(), fingerprint(&remote_id, &acknowledged));
                    }
                    let latest: Option<Value> = self.db.get_in(PENDING_SYNC, key);
                    match latest {
                        Some(latest) if text(&latest, "revision") == text(item, "revision") => {
                            let _ = self.db.delete_in(PENDING_SYNC, key);
                        }
                        Some(mut latest) if !is_terminal(&latest) => {
                            latest["attempts"] = json!(0);
                            latest["serverErrors"] = json!(0);
                            let _ = self.db.put_in(PENDING_SYNC, key, &latest);
                        }
                        _ => {}
                    }
                    reconciled
                };
                log::info!(
                    target: "achievements",
                    "synced {} unlocks for {}",
                    achievements.len(),
                    text(item, "gameKey")
                );
                if let Some((shop, object_id)) = reconciled {
                    self.send_update(&shop, &object_id);
                }
                true
            }
            Err(error) => {
                if !self.is_current(context) {
                    return false;
                }
                self.retain_for_retry(key, item, &error);
                true
            }
        }
    }

    /// Another worker's PUT response (the grouped souvenir worker): merged
    /// into memory, then the pages refreshed.
    pub fn reconcile_response(&self, response: &Value, generation: Option<u64>) {
        let reconciled = {
            let _merge = self.merge.lock().unwrap_or_else(|e| e.into_inner());
            let current = self
                .memory
                .reset_generation(&text(response, "shop"), &text(response, "objectId"));
            if generation.is_some_and(|g| g != current) {
                return;
            }
            self.reconcile(response)
        };
        if let Some((shop, object_id)) = reconciled {
            self.send_update(&shop, &object_id);
        }
    }

    /// The API's list merged into memory.
    fn reconcile(&self, response: &Value) -> Option<(String, String)> {
        let shop = text(response, "shop");
        let object_id = text(response, "objectId");
        if shop.is_empty() || object_id.is_empty() {
            return None;
        }
        let stored = self.memory.get(&shop, &object_id).unwrap_or_default();
        let unlocked = merge_unlocked_lists(&unlocks_of(response), &stored.unlocked);
        self.memory.set(
            &shop,
            &object_id,
            achievement_store::Entry { unlocked, ..stored },
        );
        Some((shop, object_id))
    }

    /// Backs off; parks the record after repeated 5xx or a rejection.
    fn retain_for_retry(&self, key: &str, item: &Value, error: &ApiError) {
        let _merge = self.merge.lock().unwrap_or_else(|e| e.into_inner());
        let Some(mut latest) = self.db.get_in::<Value>(PENDING_SYNC, key) else {
            return;
        };
        let attempts = int(&latest, "attempts").max(int(item, "attempts"));
        let status = match error {
            ApiError::Status { status, .. } => Some(*status),
            _ => None,
        };
        let rejected = status.is_some_and(|s| !is_retryable(s));
        let server_errors =
            int(&latest, "serverErrors") + i64::from(status.is_some_and(|s| s >= 500));
        let same = text(&latest, "revision") == text(item, "revision");
        let parked = same && server_errors >= SYNC_MAX_SERVER_ERRORS;
        let next =
            int(&latest, "nextAttemptAt").max(now_ms() + retry_delay(attempts, random_below));
        latest["terminal"] = json!(parked || (same && rejected));
        latest["serverErrors"] = json!(server_errors);
        latest["attempts"] = json!(attempts + 1);
        latest["nextAttemptAt"] = json!(next);
        let _ = self.db.put_in(PENDING_SYNC, key, &latest);
        log::error!(
            target: "achievements",
            "{} {}: {error}",
            if parked {
                "sync parked after repeated server errors"
            } else {
                "sync retained for retry"
            },
            text(item, "gameKey")
        );
    }
}

/// A record's revision: 128 random-ish bits, formatted like a v4 UUID.
fn revision() -> String {
    let a = random_below(i64::MAX) as u64;
    std::thread::sleep(Duration::from_nanos(1));
    let b = random_below(i64::MAX) as u64 ^ (now_ms() as u64).rotate_left(17);
    format!(
        "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
        (a >> 32) as u32,
        (a >> 16) as u16,
        (a & 0xfff) as u16,
        ((b >> 48) as u16 & 0x3fff) | 0x8000,
        b & 0xffff_ffff_ffff
    )
}
