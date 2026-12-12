//! The grouped souvenir worker: the upload queue, its stores, the sync
//! payload and the cleanup of old souvenir screenshots.
//!
//! Each queued record (`pending-grouped-achievement-souvenirs`, keyed by
//! its client id) is one screenshot taken when achievements unlocked. A run
//! uploads the due ones: reserve the upload (POST
//! /presigned-urls/achievement-image), PUT the JPEG to the presigned URL,
//! then send the achievements with the souvenir (PUT
//! /profile/games/achievements); the acknowledged record becomes a local
//! souvenir asset. Failures back off (10s doubling to 15 min) or recover as
//! the retry policy says (`policy.rs`); terminal records stay 7 days, paused
//! ones (no subscription) 30 days, then their screenshot is removed.
//!
//! One worker thread runs the queue (`trigger`, and a timer for the next
//! retry); the queue's other changes (Retry, Clean up, cancellations) hold
//! the same lock. The network and the clock go through [`Host`], so the
//! tests drive the worker without either.
//!
//! `HYDRA_SOUVENIR_DRY_RUN=1` answers every upload locally (see
//! [`crate::dry_run::souvenirs`] and `host.rs`).

pub mod host;
pub mod policy;

use std::collections::HashSet;
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, SystemTime};

use hydra_db::{Db, keys};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::souvenir_sync::{self, SyncStatus};
pub use policy::{Action, Failure, SouvenirError, Stage};

pub const RETRY_BASE_DELAY_MS: i64 = 10_000;
pub const RETRY_MAX_DELAY_MS: i64 = 15 * 60_000;
pub const TERMINAL_RETENTION_MS: i64 = 7 * 24 * 60 * 60_000;
pub const PAUSED_RETENTION_MS: i64 = 30 * 24 * 60 * 60_000;
pub const MAX_ACHIEVEMENTS_PER_SOUVENIR: usize = 50;
/// How many uploaded souvenir screenshots stay on disk.
pub const MAX_STORED_SCREENSHOTS: usize = 50;

const CONCURRENT_UPDATE_ATTEMPTS: u64 = 3;
const CONCURRENT_UPDATE_RETRY_DELAY_MS: u64 = 250;
const INCOMPLETE_UPLOAD_REAUTHORIZE_ATTEMPTS: i64 = 3;
const REJECTED_REQUEST_ATTEMPTS: i64 = 20;
const AUTOMATIC_RETRY_ATTEMPTS: i64 = 200;
const RECOVERY_MODE: &str = "sync_achievements_only";
const CONTEXT_CHANGED: &str = "achievement-sync-context-changed";

// ---- the records ------------------------------------------------------------------

/// A queued record's status.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    #[default]
    Pending,
    Paused,
    Terminal,
}

/// A queued souvenir record (unknown fields are kept as they are).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pending {
    pub client_id: String,
    pub owner_id: String,
    #[serde(default)]
    pub remote_game_id: String,
    pub game_key: String,
    pub screenshot_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uploaded_at: Option<i64>,
    #[serde(default)]
    pub captured_at: i64,
    /// Each one `{ name, unlockTime, hardcore? }`.
    #[serde(default)]
    pub achievements: Vec<Value>,
    #[serde(default)]
    pub status: Status,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paused_subscription_expires_at: Option<i64>,
    #[serde(default)]
    pub attempt_count: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rejected_attempt_count: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answered_failure_count: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_attempt_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error_count: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recovery_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recovery_achievements: Option<Vec<Value>>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

impl Pending {
    fn in_recovery(&self) -> bool {
        self.recovery_mode.as_deref() == Some(RECOVERY_MODE)
    }
}

/// An uploaded souvenir's local screenshot.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalAsset {
    pub souvenir_id: String,
    pub client_id: String,
    pub owner_id: String,
    pub game_key: String,
    pub screenshot_path: String,
}

/// The queued records and the uploaded souvenirs' local assets.
pub trait Store: Send + Sync {
    fn list(&self) -> Vec<Pending>;
    fn get(&self, client_id: &str) -> Option<Pending>;
    fn put(&self, souvenir: &Pending);
    fn delete(&self, client_id: &str);
    /// The old key goes, the record comes back under its new id.
    fn replace(&self, previous_client_id: &str, souvenir: &Pending);
    /// The record becomes the local asset of `souvenir_id`.
    fn acknowledge(&self, souvenir: &Pending, souvenir_id: &str);
    fn assets(&self) -> Vec<LocalAsset>;
    fn asset(&self, souvenir_id: &str) -> Option<LocalAsset>;
    fn delete_asset(&self, souvenir_id: &str);
}

/// The stores in LevelDB, with the Electron app's sublevels and keys.
pub struct DbStore(pub Arc<Db>);

const PENDING: &str = keys::PENDING_GROUPED_ACHIEVEMENT_SOUVENIRS;
const ASSETS: &str = keys::LOCAL_SOUVENIR_ASSETS;

fn parse<T: serde::de::DeserializeOwned>(key: &str, value: Value) -> Option<T> {
    serde_json::from_value(value)
        .map_err(|e| log::error!(target: "achievements", "unreadable souvenir record {key}: {e}"))
        .ok()
}

impl Store for DbStore {
    fn list(&self) -> Vec<Pending> {
        self.0
            .entries::<Value>(PENDING)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(key, value)| parse(&key, value))
            .collect()
    }

    fn get(&self, client_id: &str) -> Option<Pending> {
        parse(client_id, self.0.get_in::<Value>(PENDING, client_id)?)
    }

    fn put(&self, souvenir: &Pending) {
        if let Err(error) = self.0.put_in(PENDING, &souvenir.client_id, souvenir) {
            log::error!(target: "achievements", "souvenir queue write: {}", error.0);
        }
    }

    fn delete(&self, client_id: &str) {
        let _ = self.0.delete_in(PENDING, client_id);
    }

    fn replace(&self, previous_client_id: &str, souvenir: &Pending) {
        let mut batch = hydra_db::Batch::default();
        batch.delete_in(PENDING, previous_client_id);
        if batch.put_in(PENDING, &souvenir.client_id, souvenir).is_ok() {
            let _ = self.0.write(batch);
        }
    }

    fn acknowledge(&self, souvenir: &Pending, souvenir_id: &str) {
        let asset = LocalAsset {
            souvenir_id: souvenir_id.to_string(),
            client_id: souvenir.client_id.clone(),
            owner_id: souvenir.owner_id.clone(),
            game_key: souvenir.game_key.clone(),
            screenshot_path: souvenir.screenshot_path.clone(),
        };
        let mut batch = hydra_db::Batch::default();
        if batch.put_in(ASSETS, souvenir_id, &asset).is_ok() {
            batch.delete_in(PENDING, &souvenir.client_id);
            let _ = self.0.write(batch);
        }
    }

    fn assets(&self) -> Vec<LocalAsset> {
        self.0
            .entries::<Value>(ASSETS)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(key, value)| parse(&key, value))
            .collect()
    }

    fn asset(&self, souvenir_id: &str) -> Option<LocalAsset> {
        parse(souvenir_id, self.0.get_in::<Value>(ASSETS, souvenir_id)?)
    }

    fn delete_asset(&self, souvenir_id: &str) {
        let _ = self.0.delete_in(ASSETS, souvenir_id);
    }
}

/// The stores in memory (the dev mock, `HYDRA_DEV_SOUVENIR_SYNC_MOCK`).
#[derive(Default)]
pub struct MemoryStore {
    pending: Mutex<Vec<Pending>>,
    assets: Mutex<Vec<LocalAsset>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

impl MemoryStore {
    pub fn with(records: Vec<Pending>) -> Self {
        MemoryStore {
            pending: Mutex::new(records),
            assets: Mutex::default(),
        }
    }
}

impl Store for MemoryStore {
    fn list(&self) -> Vec<Pending> {
        let mut list = lock(&self.pending).clone();
        // LevelDB lists by key
        list.sort_by(|a, b| a.client_id.cmp(&b.client_id));
        list
    }

    fn get(&self, client_id: &str) -> Option<Pending> {
        lock(&self.pending)
            .iter()
            .find(|p| p.client_id == client_id)
            .cloned()
    }

    fn put(&self, souvenir: &Pending) {
        let mut pending = lock(&self.pending);
        match pending
            .iter_mut()
            .find(|p| p.client_id == souvenir.client_id)
        {
            Some(slot) => *slot = souvenir.clone(),
            None => pending.push(souvenir.clone()),
        }
    }

    fn delete(&self, client_id: &str) {
        lock(&self.pending).retain(|p| p.client_id != client_id);
    }

    fn replace(&self, previous_client_id: &str, souvenir: &Pending) {
        self.delete(previous_client_id);
        self.put(souvenir);
    }

    fn acknowledge(&self, souvenir: &Pending, souvenir_id: &str) {
        lock(&self.assets).push(LocalAsset {
            souvenir_id: souvenir_id.to_string(),
            client_id: souvenir.client_id.clone(),
            owner_id: souvenir.owner_id.clone(),
            game_key: souvenir.game_key.clone(),
            screenshot_path: souvenir.screenshot_path.clone(),
        });
        self.delete(&souvenir.client_id);
    }

    fn assets(&self) -> Vec<LocalAsset> {
        lock(&self.assets).clone()
    }

    fn asset(&self, souvenir_id: &str) -> Option<LocalAsset> {
        lock(&self.assets)
            .iter()
            .find(|a| a.souvenir_id == souvenir_id)
            .cloned()
    }

    fn delete_asset(&self, souvenir_id: &str) {
        lock(&self.assets).retain(|a| a.souvenir_id != souvenir_id);
    }
}

// ---- what the worker needs from the app ------------------------------------------

/// What the worker tells the app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The owner's queue status.
    Status(SyncStatus),
    /// Souvenirs synced in a run.
    Completed(u32),
    /// Records dropped for a missing screenshot.
    ScreenshotsMissing(u32),
}

/// The clock, the session, the network and the files.
pub trait Host: Send + Sync {
    fn now(&self) -> i64;
    fn sleep(&self, ms: u64);
    /// The stored user's id, when signed in.
    fn owner(&self) -> Option<String>;
    /// Whether the API session belongs to `owner`.
    fn is_session_of(&self, owner: &str) -> bool;
    /// The stored user's subscription expiry, when the user is `owner`.
    fn subscription_expires_at(&self, owner: &str) -> Option<i64>;
    /// Fetches the user again: their id and whether their subscription is
    /// active (None when the request failed).
    fn refresh_user(&self) -> Option<(String, bool)>;
    /// The game in the `games` sublevel.
    fn game(&self, game_key: &str) -> Option<Value>;
    /// The game's achievement catalogue: None when it couldn't be read.
    fn catalogue(&self, game_key: &str) -> Option<Vec<Value>>;
    fn read_screenshot(&self, path: &str) -> Result<Vec<u8>, SouvenirError>;
    /// Removes a file: a missing file is fine.
    fn remove_file(&self, path: &str) -> std::io::Result<()>;
    fn modified(&self, path: &str) -> Option<SystemTime>;
    /// POST /presigned-urls/achievement-image
    fn authorize(&self, body: &Value) -> Result<Value, SouvenirError>;
    /// PUT the image to the presigned URL.
    fn upload(&self, url: &str, image: Vec<u8>) -> Result<(), SouvenirError>;
    /// PUT /profile/games/achievements (one achievement request at a time).
    fn synchronize(&self, game_key: &str, body: &Value) -> Result<Value, SouvenirError>;
    /// Merges the API's answer into the achievements in memory (and
    /// refreshes the pages).
    fn synced(&self, response: &Value);
    fn publish(&self, event: Event);
}

// ---- results ----------------------------------------------------------------------

/// What a run did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RunResult {
    pub synced: u32,
    pub missing_screenshots: u32,
}

/// What a manual retry did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RetryResult {
    pub status: SyncStatus,
    pub attempted: u32,
    pub synced: u32,
    pub missing_screenshots: u32,
}

/// What a cleanup did, and the screenshots it couldn't remove.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CleanupResult {
    pub status: SyncStatus,
    pub deleted: u32,
    pub failed_file_paths: Vec<String>,
}

enum Outcome {
    Synced,
    MissingScreenshot,
    Failed,
}

/// The failure counters a failed attempt leaves on the record.
#[derive(Clone, Debug, PartialEq, Eq)]
struct FailureState {
    last_error_code: String,
    last_error_count: i64,
    rejected_attempt_count: i64,
    answered_failure_count: i64,
}

impl FailureState {
    fn of(pending: &Pending, code: &str, error: &SouvenirError) -> Self {
        FailureState {
            last_error_code: code.to_string(),
            last_error_count: if pending.last_error_code.as_deref() == Some(code) {
                pending.last_error_count.unwrap_or(0) + 1
            } else {
                1
            },
            rejected_attempt_count: pending.rejected_attempt_count.unwrap_or(0)
                + i64::from(policy::is_rejected(error)),
            answered_failure_count: pending.answered_failure_count.unwrap_or(0)
                + i64::from(!policy::is_network_failure(error)),
        }
    }

    /// The record with these counters.
    fn applied(&self, pending: &Pending) -> Pending {
        Pending {
            last_error_code: Some(self.last_error_code.clone()),
            last_error_count: Some(self.last_error_count),
            rejected_attempt_count: Some(self.rejected_attempt_count),
            answered_failure_count: Some(self.answered_failure_count),
            ..pending.clone()
        }
    }
}

/// The delay before the next retry: 10 s, doubling per attempt, at most 15
/// minutes.
pub fn retry_delay(attempt_count: i64) -> i64 {
    let exponent = (attempt_count - 1).clamp(0, 30) as u32;
    (RETRY_BASE_DELAY_MS << exponent).min(RETRY_MAX_DELAY_MS)
}

/// Pending, and its retry delay is over.
fn is_retry_due(souvenir: &Pending, now: i64) -> bool {
    if souvenir.status != Status::Pending {
        return false;
    }
    match souvenir.last_attempt_at {
        None => true,
        Some(at) => now - at >= retry_delay(souvenir.attempt_count),
    }
}

/// When a terminal or paused record expires.
fn retention_expires_at(souvenir: &Pending) -> Option<i64> {
    let retention = match souvenir.status {
        Status::Terminal => TERMINAL_RETENTION_MS,
        Status::Paused => PAUSED_RETENTION_MS,
        Status::Pending => return None,
    };
    Some(souvenir.last_attempt_at? + retention)
}

/// The PUT /profile/games/achievements body, with the souvenir when
/// `include_souvenir`.
pub fn sync_payload(pending: &Pending, achievements: &[Value], include_souvenir: bool) -> Value {
    let mut payload = json!({ "id": pending.remote_game_id, "achievements": achievements });
    if include_souvenir {
        let names: Vec<Value> = achievements
            .iter()
            .take(MAX_ACHIEVEMENTS_PER_SOUVENIR)
            .map(|a| a.get("name").cloned().unwrap_or(Value::Null))
            .collect();
        let mut souvenir = json!({
            "clientId": pending.client_id,
            "capturedAt": pending.captured_at,
            "achievementNames": names,
        });
        if let Some(key) = &pending.image_key {
            souvenir["imageKey"] = json!(key);
        }
        payload["souvenirs"] = json!([souvenir]);
    }
    payload
}

fn achievement_name(achievement: &Value) -> String {
    achievement
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_uppercase()
}

fn is_deleted(game: &Value) -> bool {
    game.get("isDeleted").and_then(Value::as_bool) == Some(true)
}

fn log_warn(message: &str, client_id: &str, detail: &str) {
    log::warn!(target: "achievements", "{message} {{\"clientId\":\"{client_id}\"{detail}}}");
}

// ---- the worker -------------------------------------------------------------------

#[derive(Default)]
struct Timer {
    woken: bool,
    /// the next run, in the host's clock
    deadline: Option<i64>,
}

/// The souvenir upload queue's worker.
pub struct Worker {
    store: Arc<dyn Store>,
    host: Box<dyn Host>,
    /// runs and every other queue change, one at a time
    queue: Mutex<()>,
    timer: Mutex<Timer>,
    wake: Condvar,
}

impl Worker {
    pub fn new(store: Arc<dyn Store>, host: Box<dyn Host>) -> Arc<Self> {
        Arc::new(Worker {
            store,
            host,
            queue: Mutex::new(()),
            timer: Mutex::new(Timer::default()),
            wake: Condvar::new(),
        })
    }

    pub fn store(&self) -> &Arc<dyn Store> {
        &self.store
    }

    /// The worker thread: a run on every trigger and when the timer is due.
    pub fn start(self: &Arc<Self>) {
        let worker = self.clone();
        std::thread::Builder::new()
            .name("souvenir-worker".into())
            .spawn(move || {
                loop {
                    worker.wait_for_run();
                    // a Big Picture test run uploads no souvenir (the
                    // records stay for the next normal run)
                    if crate::test_mode::skip("souvenir uploads (presigned URL, PUT achievements)")
                    {
                        continue;
                    }
                    worker.run_now();
                }
            })
            .ok();
    }

    fn wait_for_run(&self) {
        let mut timer = lock(&self.timer);
        loop {
            if timer.woken {
                timer.woken = false;
                return;
            }
            match timer.deadline {
                Some(at) => {
                    let now = self.host.now();
                    if now >= at {
                        timer.deadline = None;
                        return;
                    }
                    let wait = Duration::from_millis((at - now) as u64);
                    timer = match self.wake.wait_timeout(timer, wait) {
                        Ok((guard, _)) => guard,
                        Err(e) => e.into_inner().0,
                    };
                }
                None => {
                    timer = self.wake.wait(timer).unwrap_or_else(|e| e.into_inner());
                }
            }
        }
    }

    /// Runs now (on the worker thread; a run in progress finishes first).
    pub fn trigger(&self) {
        let mut timer = lock(&self.timer);
        timer.deadline = None;
        timer.woken = true;
        self.wake.notify_all();
    }

    /// No timer until the next trigger (sign-out, Clean up).
    pub fn stop(&self) {
        lock(&self.timer).deadline = None;
    }

    /// When the timer will run the queue next (None: no timer).
    pub fn next_run_at(&self) -> Option<i64> {
        lock(&self.timer).deadline
    }

    /// Hold this while changing the queue.
    pub fn queue_lock(&self) -> MutexGuard<'_, ()> {
        lock(&self.queue)
    }

    /// One run on this thread (after any run in progress), then the timer.
    pub fn run_now(&self) -> RunResult {
        lock(&self.timer).deadline = None;
        let result = {
            let _queue = lock(&self.queue);
            self.run()
        };
        self.schedule_next_run();
        result
    }

    /// The signed-in owner's queue status.
    pub fn status(&self) -> SyncStatus {
        let Some(owner) = self.host.owner() else {
            return SyncStatus::default();
        };
        status_of(&self.store.list(), &owner)
    }

    fn publish_status(&self) -> SyncStatus {
        let status = self.status();
        self.host.publish(Event::Status(status.clone()));
        status
    }

    fn run(&self) -> RunResult {
        let Some(owner) = self.host.owner() else {
            return RunResult::default();
        };
        let now = self.host.now();
        let pending = self.remove_expired(self.store.list(), now);
        let mut result = RunResult::default();
        for souvenir in pending {
            if souvenir.owner_id != owner || souvenir.status == Status::Terminal {
                continue;
            }
            if self
                .host
                .game(&souvenir.game_key)
                .is_some_and(|g| is_deleted(&g))
            {
                self.mark_terminal(souvenir, policy::GAME_NOT_FOUND_ERROR_CODE);
                continue;
            }
            if !is_retry_due(&souvenir, now) {
                continue;
            }
            match self.process(souvenir) {
                Outcome::Synced => result.synced += 1,
                Outcome::MissingScreenshot => result.missing_screenshots += 1,
                Outcome::Failed => {}
            }
        }
        self.publish_status();
        if result.synced > 0 {
            self.host.publish(Event::Completed(result.synced));
        }
        if result.missing_screenshots > 0 {
            self.host
                .publish(Event::ScreenshotsMissing(result.missing_screenshots));
        }
        result
    }

    /// Sets the timer to the earliest retry or terminal cleanup.
    fn schedule_next_run(&self) {
        let next = self.next_run_time();
        let mut timer = lock(&self.timer);
        timer.deadline = next;
        self.wake.notify_all();
    }

    fn next_run_time(&self) -> Option<i64> {
        let owner = self.host.owner()?;
        let now = self.host.now();
        let records = self.store.list();
        let owned = || records.iter().filter(|s| s.owner_id == owner);
        let next_retry = owned()
            .filter(|s| s.status == Status::Pending)
            .map(|s| s.last_attempt_at.unwrap_or(0) + retry_delay(s.attempt_count))
            .min();
        let next_cleanup = owned()
            .filter(|s| s.status == Status::Terminal)
            .filter_map(|s| s.last_attempt_at)
            .map(|at| at + TERMINAL_RETENTION_MS)
            .filter(|at| *at > now)
            .min();
        [next_retry, next_cleanup].into_iter().flatten().min()
    }

    /// Drops the expired records whose screenshot could be removed; returns
    /// the others.
    fn remove_expired(&self, pending: Vec<Pending>, now: i64) -> Vec<Pending> {
        let (expired, kept): (Vec<_>, Vec<_>) = pending
            .into_iter()
            .partition(|s| retention_expires_at(s).is_some_and(|at| now >= at));
        for souvenir in expired {
            match self.host.remove_file(&souvenir.screenshot_path) {
                Ok(()) => self.store.delete(&souvenir.client_id),
                Err(error) => log::error!(
                    target: "achievements",
                    "Failed to delete expired grouped souvenir screenshot {{\"clientId\":\"{}\"}}: {error}",
                    souvenir.client_id
                ),
            }
        }
        kept
    }

    fn mark_terminal(&self, pending: Pending, error_code: &str) {
        let record = Pending {
            status: Status::Terminal,
            recovery_mode: None,
            recovery_achievements: None,
            paused_subscription_expires_at: None,
            last_error_code: Some(error_code.to_string()),
            last_attempt_at: Some(self.host.now()),
            ..pending
        };
        self.store.put(&record);
        log_warn(
            "Stopped grouped souvenir synchronization",
            &record.client_id,
            &format!(",\"errorCode\":\"{error_code}\""),
        );
    }

    fn pause(&self, pending: Pending, error_code: &str) {
        let record = Pending {
            status: Status::Paused,
            last_error_code: Some(error_code.to_string()),
            ..pending
        };
        self.store.put(&record);
        log_warn(
            "Paused grouped souvenir synchronization",
            &record.client_id,
            &format!(",\"errorCode\":\"{error_code}\""),
        );
    }

    /// The achievements PUT, for this session's account only.
    fn synchronize(
        &self,
        pending: &Pending,
        achievements: &[Value],
        include_souvenir: bool,
    ) -> Result<Value, SouvenirError> {
        if !self.host.is_session_of(&pending.owner_id) {
            return Err(SouvenirError::Other(CONTEXT_CHANGED.into()));
        }
        let response = self.host.synchronize(
            &pending.game_key,
            &sync_payload(pending, achievements, include_souvenir),
        )?;
        if !self.host.is_session_of(&pending.owner_id) {
            return Err(SouvenirError::Other(CONTEXT_CHANGED.into()));
        }
        Ok(response)
    }

    /// Sends the achievements with the souvenir: a concurrent achievement
    /// update is retried twice, 250ms then 500ms later.
    fn synchronize_pending(&self, pending: &Pending) -> Result<Value, SouvenirError> {
        let mut attempt = 1;
        loop {
            match self.synchronize(pending, &pending.achievements, true) {
                Ok(response) => return Ok(response),
                Err(error) => {
                    let failure =
                        policy::failure(&error, &pending.client_id, Stage::Synchronization);
                    if failure.code != policy::CONCURRENT_UPDATE_CODE
                        || attempt == CONCURRENT_UPDATE_ATTEMPTS
                    {
                        return Err(error);
                    }
                    log_warn(
                        "Retrying grouped souvenir after a concurrent achievement update",
                        &pending.client_id,
                        &format!(",\"attempt\":{attempt}"),
                    );
                    self.host
                        .sleep(CONCURRENT_UPDATE_RETRY_DELAY_MS * attempt.max(1));
                    attempt += 1;
                }
            }
        }
    }

    /// Reserves the upload, then sends the picture unless this reservation
    /// already has it.
    fn authorize(&self, attempted: &Pending) -> Result<Pending, SouvenirError> {
        let image = self.host.read_screenshot(&attempted.screenshot_path)?;
        let extension = Path::new(&attempted.screenshot_path)
            .extension()
            .map(|e| e.to_string_lossy().to_string())
            .unwrap_or_default();
        let authorization = self.host.authorize(&json!({
            "imageExt": extension,
            "imageLength": image.len(),
            "remoteGameId": attempted.remote_game_id,
            "clientId": attempted.client_id,
        }))?;
        let image_key = authorization
            .get("imageKey")
            .and_then(Value::as_str)
            .map(str::to_string);
        let changed = image_key != attempted.image_key;
        let mut authorized = Pending {
            image_key,
            ..attempted.clone()
        };
        if changed {
            authorized.uploaded_at = None;
        }
        self.store.put(&authorized);
        let pending = authorization.get("status").and_then(Value::as_str) == Some("pending");
        if authorized.uploaded_at.is_none() && pending {
            let url = authorization
                .get("presignedUrl")
                .and_then(Value::as_str)
                .filter(|u| !u.is_empty())
                .ok_or_else(|| {
                    SouvenirError::Other("Souvenir upload authorization has no upload URL".into())
                })?;
            self.host.upload(url, image)?;
            authorized.uploaded_at = Some(self.host.now());
            self.store.put(&authorized);
        }
        Ok(authorized)
    }

    /// The policy's action under the rejection cap (20) and the
    /// answered-failure cap (200, then paused).
    fn limited_action(
        pending: &Pending,
        failure: &Failure,
        state: &FailureState,
        error: &SouvenirError,
    ) -> Action {
        let starts_recovery = failure.action == Action::Abandon && pending.recovery_mode.is_none();
        if matches!(failure.action, Action::Terminal | Action::Pause) || starts_recovery {
            return failure.action;
        }
        if policy::is_rejected(error) && state.rejected_attempt_count >= REJECTED_REQUEST_ATTEMPTS {
            return Action::Terminal;
        }
        if !policy::is_network_failure(error)
            && state.answered_failure_count >= AUTOMATIC_RETRY_ATTEMPTS
        {
            return Action::Pause;
        }
        failure.action
    }

    fn classify(pending: &Pending, error: &SouvenirError, stage: Stage) -> (Failure, FailureState) {
        let failure = policy::failure(error, &pending.client_id, stage);
        let state = FailureState::of(pending, &failure.code, error);
        let action = Self::limited_action(pending, &failure, &state, error);
        (Failure { action, ..failure }, state)
    }

    /// Sends the achievements without the abandoned souvenir; the record
    /// then stays as a failure.
    fn complete_recovery(&self, pending: Pending) {
        let achievements = pending
            .recovery_achievements
            .clone()
            .unwrap_or_else(|| pending.achievements.clone());
        let response = match self.synchronize(&pending, &achievements, false) {
            Ok(response) => response,
            Err(error) => {
                let (failure, state) = Self::classify(&pending, &error, Stage::Synchronization);
                let failed = state.applied(&pending);
                match failure.action {
                    Action::Terminal => self.mark_terminal(failed, &failure.code),
                    Action::Pause => self.pause(failed, &failure.code),
                    _ => {
                        self.store.put(&Pending {
                            status: Status::Pending,
                            last_attempt_at: Some(self.host.now()),
                            ..failed
                        });
                        log::error!(
                            target: "achievements",
                            "Failed to synchronize achievements without an abandoned souvenir {{\"clientId\":\"{}\"}}: {error}",
                            pending.client_id
                        );
                    }
                }
                return;
            }
        };
        let finished = Pending {
            status: Status::Terminal,
            recovery_mode: None,
            recovery_achievements: None,
            paused_subscription_expires_at: None,
            last_attempt_at: Some(self.host.now()),
            ..pending
        };
        self.store.put(&finished);
        log_warn(
            "Synchronized achievements without an abandoned souvenir",
            &finished.client_id,
            &format!(
                ",\"errorCode\":{}",
                json!(finished.last_error_code.as_deref())
            ),
        );
        self.host.synced(&response);
    }

    /// Switches the record to sending its achievements only, then sends
    /// them.
    fn start_recovery(&self, pending: Pending, error_code: &str, achievements: Vec<Value>) {
        let recovery = Pending {
            status: Status::Pending,
            last_error_code: Some(error_code.to_string()),
            recovery_mode: Some(RECOVERY_MODE.into()),
            recovery_achievements: Some(achievements),
            ..pending
        };
        self.store.put(&recovery);
        self.complete_recovery(recovery);
    }

    /// The record's achievements the game still has (None: the catalogue
    /// couldn't be read).
    fn current_catalogue_achievements(&self, pending: &Pending) -> Option<Vec<Value>> {
        self.host.game(&pending.game_key)?;
        let Some(catalogue) = self.host.catalogue(&pending.game_key) else {
            log::error!(
                target: "achievements",
                "Failed to refresh the achievement catalogue for souvenir recovery {{\"clientId\":\"{}\"}}",
                pending.client_id
            );
            return None;
        };
        let names: HashSet<String> = catalogue.iter().map(achievement_name).collect();
        Some(
            pending
                .achievements
                .iter()
                .filter(|a| names.contains(&achievement_name(a)))
                .cloned()
                .collect(),
        )
    }

    /// Stores a failed attempt and applies its action.
    fn persist_failure(&self, pending: Pending, error: &SouvenirError, stage: Stage) {
        let (failure, state) = Self::classify(&pending, error, stage);
        let failed = state.applied(&pending);
        let requeued = |record: Pending| Pending {
            status: Status::Pending,
            ..record
        };
        match failure.action {
            Action::Terminal => return self.mark_terminal(failed, &failure.code),
            Action::Pause => return self.pause(failed, &failure.code),
            Action::ReauthorizeSameId => self.store.put(&requeued(Pending {
                image_key: None,
                uploaded_at: None,
                ..failed
            })),
            Action::RotateIdAndReupload => {
                let rotated = requeued(Pending {
                    client_id: uuid::Uuid::new_v4().to_string(),
                    image_key: None,
                    uploaded_at: None,
                    ..failed
                });
                self.store.replace(&pending.client_id, &rotated);
            }
            Action::Rebuild => match self.current_catalogue_achievements(&pending) {
                None => self.store.put(&requeued(failed)),
                Some(valid) if valid.is_empty() => {
                    return self.start_recovery(failed, &failure.code, Vec::new());
                }
                Some(valid) => self.store.put(&requeued(Pending {
                    achievements: valid,
                    ..failed
                })),
            },
            Action::Abandon => {
                let achievements = pending.achievements.clone();
                return self.start_recovery(failed, &failure.code, achievements);
            }
            Action::Retry => {
                let reauthorize = failure.code == policy::UPLOAD_INCOMPLETE_CODE
                    && state.last_error_count >= INCOMPLETE_UPLOAD_REAUTHORIZE_ATTEMPTS;
                let mut record = requeued(failed);
                if reauthorize {
                    record.image_key = None;
                    record.uploaded_at = None;
                }
                self.store.put(&record);
            }
        }
        log::error!(
            target: "achievements",
            "Failed to synchronize grouped souvenir {{\"clientId\":\"{}\",\"action\":\"{:?}\",\"errorCode\":\"{}\"}}: {error}",
            pending.client_id,
            failure.action,
            failure.code
        );
    }

    /// One attempt at a record.
    fn process(&self, pending: Pending) -> Outcome {
        let attempted = Pending {
            attempt_count: pending.attempt_count + 1,
            last_attempt_at: Some(self.host.now()),
            paused_subscription_expires_at: self.host.subscription_expires_at(&pending.owner_id),
            ..pending.clone()
        };
        self.store.put(&attempted);
        if attempted.in_recovery() {
            self.complete_recovery(attempted);
            return Outcome::Failed;
        }
        let mut stage = Stage::Authorization;
        let result = self.authorize(&attempted).and_then(|authorized| {
            stage = Stage::Synchronization;
            let response = self.synchronize_pending(&authorized)?;
            let acknowledgement = response
                .get("souvenirs")
                .and_then(Value::as_array)
                .and_then(|list| {
                    list.iter().find(|s| {
                        s.get("clientId").and_then(Value::as_str) == Some(&authorized.client_id)
                    })
                })
                .and_then(|s| match s.get("id") {
                    Some(Value::String(id)) => Some(id.clone()),
                    Some(Value::Number(id)) => Some(id.to_string()),
                    _ => None,
                })
                .ok_or_else(|| {
                    SouvenirError::Other(
                        "Grouped souvenir response did not acknowledge client ID".into(),
                    )
                })?;
            Ok((authorized, response, acknowledgement))
        });
        match result {
            Ok((authorized, response, souvenir_id)) => {
                self.store.acknowledge(&authorized, &souvenir_id);
                self.host.synced(&response);
                self.cleanup_old_screenshots();
                Outcome::Synced
            }
            Err(error) => {
                let Some(failed) = self.store.get(&pending.client_id) else {
                    return Outcome::Failed;
                };
                if matches!(error, SouvenirError::MissingScreenshot) {
                    self.store.delete(&pending.client_id);
                    log_warn(
                        "Removed grouped souvenir because its screenshot is missing",
                        &pending.client_id,
                        &format!(",\"screenshotPath\":{}", json!(pending.screenshot_path)),
                    );
                    return Outcome::MissingScreenshot;
                }
                self.persist_failure(failed, &error, stage);
                Outcome::Failed
            }
        }
    }

    /// The uploaded souvenirs keep their 50 newest screenshots (queued ones
    /// are never removed).
    fn cleanup_old_screenshots(&self) {
        let protected: HashSet<String> = self
            .store
            .list()
            .into_iter()
            .map(|s| s.screenshot_path)
            .collect();
        let mut screenshots: Vec<(LocalAsset, SystemTime)> = self
            .store
            .assets()
            .into_iter()
            .filter_map(|asset| {
                let modified = self.host.modified(&asset.screenshot_path)?;
                Some((asset, modified))
            })
            .filter(|(asset, _)| !protected.contains(&asset.screenshot_path))
            .collect();
        screenshots.sort_by(|a, b| b.1.cmp(&a.1));
        let mut removed: HashSet<String> = HashSet::new();
        for (asset, _) in screenshots.into_iter().skip(MAX_STORED_SCREENSHOTS) {
            match self.host.remove_file(&asset.screenshot_path) {
                Ok(()) => {
                    removed.insert(asset.screenshot_path);
                }
                Err(error) => {
                    log::error!(target: "achievements", "Failed to delete an old screenshot: {error}")
                }
            }
        }
        if removed.is_empty() {
            return;
        }
        for asset in self.store.assets() {
            if removed.contains(&asset.screenshot_path) {
                self.store.delete_asset(&asset.souvenir_id);
            }
        }
    }

    /// A fresh subscription puts the paused records back in the queue (not
    /// those rejected under this same expiry).
    pub fn resume_after_subscription_refresh(&self, owner: &str, expires_at: Option<i64>) -> bool {
        let expiration = expires_at.unwrap_or(0);
        if self.host.owner().is_none() || expiration <= self.host.now() {
            return false;
        }
        let can_run = {
            let _queue = lock(&self.queue);
            if self.host.owner().as_deref() != Some(owner) || expiration <= self.host.now() {
                false
            } else {
                for souvenir in self.store.list() {
                    if souvenir.owner_id != owner
                        || souvenir.status != Status::Paused
                        || souvenir.paused_subscription_expires_at == Some(expiration)
                    {
                        continue;
                    }
                    self.store.put(&Pending {
                        status: Status::Pending,
                        paused_subscription_expires_at: None,
                        last_attempt_at: None,
                        ..souvenir
                    });
                }
                true
            }
        };
        if can_run {
            self.trigger();
        }
        can_run
    }

    /// Retry: the owner's records back in the queue (paused ones only with a
    /// fresh active subscription), then a run here.
    pub fn retry(&self) -> RetryResult {
        log::info!(target: "achievements", "Manual grouped souvenir synchronization retry requested");
        let Some(owner) = self.host.owner() else {
            return RetryResult::default();
        };
        // wait for a run in progress
        drop(lock(&self.queue));
        let souvenirs = self.store.list();
        let initial = status_of(&souvenirs, &owner);
        log::info!(
            target: "achievements",
            "Manual grouped souvenir synchronization retry started {initial:?}"
        );
        let can_resume = souvenirs
            .iter()
            .any(|s| s.owner_id == owner && s.status == Status::Paused)
            && self
                .host
                .refresh_user()
                .is_some_and(|(id, active)| id == owner && active);
        let mut attempted = 0;
        {
            let _queue = lock(&self.queue);
            if self.host.owner().as_deref() == Some(owner.as_str()) {
                for souvenir in self.store.list() {
                    if souvenir.owner_id != owner
                        || souvenir.status == Status::Terminal
                        || (souvenir.status == Status::Paused && !can_resume)
                    {
                        continue;
                    }
                    attempted += 1;
                    self.store.put(&Pending {
                        status: Status::Pending,
                        paused_subscription_expires_at: None,
                        last_attempt_at: None,
                        ..souvenir
                    });
                }
                self.publish_status();
            }
        }
        let run = self.run_now();
        let status = self.status();
        log::info!(
            target: "achievements",
            "Manual grouped souvenir synchronization retry completed {status:?}"
        );
        RetryResult {
            status,
            attempted,
            synced: run.synced,
            missing_screenshots: run.missing_screenshots,
        }
    }

    /// Clean up: every record of the owner and its screenshot go away.
    pub fn cleanup(&self) -> CleanupResult {
        log::info!(target: "achievements", "Grouped souvenir synchronization cleanup requested");
        let Some(owner) = self.host.owner() else {
            return CleanupResult::default();
        };
        let _queue = lock(&self.queue);
        self.stop();
        let mut deleted = 0;
        let mut failed_file_paths = Vec::new();
        for souvenir in self.store.list() {
            if souvenir.owner_id != owner {
                continue;
            }
            if let Err(error) = self.host.remove_file(&souvenir.screenshot_path) {
                log::error!(
                    target: "achievements",
                    "Failed to delete grouped souvenir screenshot during cleanup {{\"clientId\":\"{}\"}}: {error}",
                    souvenir.client_id
                );
                failed_file_paths.push(souvenir.screenshot_path.clone());
            }
            self.store.delete(&souvenir.client_id);
            deleted += 1;
        }
        let status = self.publish_status();
        log::info!(
            target: "achievements",
            "Grouped souvenir synchronization cleanup completed {{\"deletedCount\":{deleted},\"failedCount\":{}}}",
            failed_file_paths.len()
        );
        CleanupResult {
            status,
            deleted,
            failed_file_paths,
        }
    }

    /// Cancels the matching records and removes their screenshots.
    fn cancel_where(&self, matches: impl Fn(&Pending) -> bool) {
        let _queue = lock(&self.queue);
        for souvenir in self.store.list() {
            if !matches(&souvenir) {
                continue;
            }
            self.store.delete(&souvenir.client_id);
            if let Err(error) = self.host.remove_file(&souvenir.screenshot_path) {
                log::error!(
                    target: "achievements",
                    "Failed to delete cancelled grouped souvenir screenshot {{\"clientId\":\"{}\"}}: {error}",
                    souvenir.client_id
                );
            }
        }
    }

    /// Cancels a game's records (resetting its achievements).
    pub fn cancel_for_game(&self, game_key: &str) {
        self.cancel_where(|s| s.game_key == game_key);
    }

    /// Cancels a shop's records (resetting an integration's achievements).
    pub fn cancel_for_shop(&self, shop: &str) {
        let prefix = format!("{shop}:");
        self.cancel_where(|s| s.game_key.starts_with(&prefix));
    }

    /// Deletes an uploaded souvenir's screenshot, then its record.
    pub fn delete_local_asset(&self, souvenir_id: &str) -> std::io::Result<()> {
        let Some(asset) = self.store.asset(souvenir_id) else {
            return Ok(());
        };
        self.host.remove_file(&asset.screenshot_path)?;
        self.store.delete_asset(souvenir_id);
        Ok(())
    }

    fn delete_local_assets_where(&self, matches: impl Fn(&LocalAsset) -> bool) {
        for asset in self.store.assets() {
            if !matches(&asset) {
                continue;
            }
            if let Err(error) = self.delete_local_asset(&asset.souvenir_id) {
                log::error!(
                    target: "achievements",
                    "Failed to delete local grouped souvenir asset during reset {{\"souvenirId\":\"{}\"}}: {error}",
                    asset.souvenir_id
                );
            }
        }
    }

    pub fn delete_local_assets_for_game(&self, game_key: &str) {
        self.delete_local_assets_where(|a| a.game_key == game_key);
    }

    pub fn delete_local_assets_for_shop(&self, shop: &str) {
        let prefix = format!("{shop}:");
        self.delete_local_assets_where(|a| a.game_key.starts_with(&prefix));
    }
}

/// [`souvenir_sync::status_for_owner`] over typed records.
pub fn status_of(records: &[Pending], owner: &str) -> SyncStatus {
    let values: Vec<Value> = records
        .iter()
        .filter_map(|r| serde_json::to_value(r).ok())
        .collect();
    souvenir_sync::status_for_owner(&values, owner)
}

// ---- the app's worker -----------------------------------------------------------

static WORKER: OnceLock<Arc<Worker>> = OnceLock::new();

/// Makes `worker` the app's worker (once) and starts its thread.
pub fn install(worker: Arc<Worker>) {
    if WORKER.set(worker.clone()).is_ok() {
        worker.start();
    }
}

pub fn get() -> Option<Arc<Worker>> {
    WORKER.get().cloned()
}

/// Triggers the app's worker, when there is one.
pub fn trigger() {
    if let Some(worker) = WORKER.get() {
        worker.trigger();
    }
}

/// Stops the app's worker's timer, when there is one.
pub fn stop() {
    if let Some(worker) = WORKER.get() {
        worker.stop();
    }
}
