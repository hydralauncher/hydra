//! Verify files: a finished torrent's files are checked against the
//! torrent's hashes, and what the check finds damaged can be downloaded
//! again.
//!
//! The engine adds the torrent again without what it knew about its pieces,
//! so libtorrent reads every file. It only uploads meanwhile: nothing is
//! downloaded until the user asks for the repair, which is a normal resume
//! of the same torrent.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use hydra_core::repacks::Downloader;
use hydra_db::keys;
use serde_json::{Value, json};

use super::torrent::{
    DEFAULT_REQUEST_TIMEOUT, SELECTIVE_TORRENT_METADATA_TIMEOUT_MS,
    SELECTIVE_TORRENT_START_TIMEOUT, TORRENT_START_TIMEOUT, status,
};
use super::{Event, Manager, downloader_of};
use crate::layout::{self, Download};

/// Where a download's verification is. `run` tells it from an earlier
/// verification of the same download, whose late answers don't count.
#[derive(Clone, Debug, PartialEq)]
pub enum Verification {
    /// The engine has not taken it yet: its status is not this check's.
    Starting { run: u64 },
    /// The files are being read (0..1)
    Checking { run: u64, progress: f64 },
    /// The check found `bytes` of `size` missing or damaged.
    Damaged { bytes: f64, size: f64 },
    /// Stopped, but the engine is not done with it: it has not answered the
    /// start (`starting`), or could not let go of the torrent. Nobody is
    /// shown this one, and no other check starts meanwhile.
    Stopping {
        run: u64,
        starting: bool,
        tries: u32,
    },
}

/// How often the engine is asked again to let go of a verified torrent.
const MAX_RELEASE_RETRIES: u32 = 5;
/// How often a download that starts looks whether the engine answered the
/// verification before it.
const START_ANSWER_POLL_INTERVAL: Duration = Duration::from_millis(50);

impl Verification {
    fn is_run(&self, wanted: u64) -> bool {
        matches!(self, Self::Starting { run } | Self::Checking { run, .. } if *run == wanted)
    }
}

/// What the engine's status says about a check.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CheckResult {
    Running { progress: f64 },
    Intact,
    Damaged { bytes: f64, size: f64 },
    Failed,
}

pub fn check_result(payload: &Value) -> CheckResult {
    // the engine lost it, or an error stopped it (its state stays "checking")
    if payload.is_null() || payload.get("error").and_then(Value::as_bool) == Some(true) {
        return CheckResult::Failed;
    }
    let state = payload.get("status").and_then(Value::as_i64).unwrap_or(0);
    let number = |key: &str| payload.get(key).and_then(Value::as_f64).unwrap_or(0.0);
    if status::is_verifying(state) || state == status::DOWNLOADING_METADATA {
        return CheckResult::Running {
            progress: number("progress").clamp(0.0, 1.0),
        };
    }
    let size = number("fileSize");
    let bytes = size - number("bytesDownloaded");
    if state == status::FINISHED || state == status::SEEDING || bytes <= 0.0 {
        CheckResult::Intact
    } else {
        CheckResult::Damaged { bytes, size }
    }
}

fn shown(verifications: &HashMap<String, Verification>) -> HashMap<String, Verification> {
    verifications
        .iter()
        .filter(|(_, v)| !matches!(v, Verification::Stopping { .. }))
        .map(|(id, v)| (id.clone(), v.clone()))
        .collect()
}

fn is_extracting(download: &Download) -> bool {
    download.get("extracting").and_then(Value::as_bool) == Some(true)
}

/// Whether the files of `download` can be verified: a finished torrent
/// whose link is known and that is not being extracted.
pub fn can_verify(download: &Download) -> bool {
    downloader_of(download) == Some(Downloader::Torrent)
        && matches!(layout::status(download), "complete" | "seeding")
        && download.get("progress").and_then(Value::as_f64) == Some(1.0)
        && !is_extracting(download)
        && download
            .get("uri")
            .and_then(Value::as_str)
            .is_some_and(|uri| uri.starts_with("magnet"))
}

fn verify_payload(download: &Download, id: &str) -> (Value, Duration) {
    let mut payload = json!({
        "action": "verify",
        "game_id": id,
        "url": download.get("uri").cloned().unwrap_or(Value::Null),
        "save_path": download.get("downloadPath").cloned().unwrap_or(Value::Null),
        "trackers": download.get("customTrackers").cloned().unwrap_or(Value::Null),
    });
    let indices = download
        .get("fileIndices")
        .and_then(Value::as_array)
        .filter(|indices| !indices.is_empty());
    let Some(indices) = indices else {
        return (payload, TORRENT_START_TIMEOUT);
    };
    payload["file_indices"] = json!(indices);
    payload["metadata_timeout_ms"] = json!(SELECTIVE_TORRENT_METADATA_TIMEOUT_MS);
    (payload, SELECTIVE_TORRENT_START_TIMEOUT)
}

impl Manager {
    fn verifications_lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Verification>> {
        self.verifications.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Whoever settles a torrent, or starts to verify one, takes its turn: a
    /// check that ends can't stop the one that follows it.
    pub(crate) fn verification_turn(&self) -> std::sync::MutexGuard<'_, ()> {
        self.verification_turn
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    /// A verification has the torrent of `id`, or has only just ended.
    pub(crate) fn has_verification(&self, id: &str) -> bool {
        self.verifications_lock().contains_key(id)
    }

    /// The verifications that run or found damage, by download id.
    pub fn verifications(&self) -> HashMap<String, Verification> {
        shown(&self.verifications_lock())
    }

    /// Sent under the lock, so the listener hears the states in their order.
    fn emit_verifications(&self) {
        let verifications = self.verifications_lock();
        self.emit(Event::Verifications(shown(&verifications)));
    }

    /// Starts checking a finished torrent's files. `Err` is the engine's
    /// error code, or why the download can't be verified.
    pub fn verify_files(&self, shop: &str, object_id: &str) -> Result<(), String> {
        if hydra_core::test_mode::block("torrent verification") {
            let _ = (shop, object_id);
            return Ok(());
        }
        let id = format!("{shop}:{object_id}");
        let run = self.verification_runs.fetch_add(1, Ordering::Relaxed);
        let download = {
            let _turn = self.verification_turn();
            let download = layout::get(&self.db, &id).ok_or("download_not_found")?;
            if !can_verify(&download) || self.active_download_id().as_deref() == Some(id.as_str()) {
                return Err("download_not_verifiable".into());
            }
            let mut verifications = self.verifications_lock();
            match verifications.get(&id) {
                Some(Verification::Starting { .. } | Verification::Checking { .. }) => {
                    return Ok(());
                }
                Some(Verification::Stopping { .. }) => {
                    return Err("verification_stopping".into());
                }
                Some(Verification::Damaged { .. }) | None => {}
            }
            verifications.insert(id.clone(), Verification::Starting { run });
            download
        };
        self.emit_verifications();
        let (payload, timeout) = verify_payload(&download, &id);
        let started = self
            .torrent_call("action", payload, timeout)
            .map(|_| Verification::Checking { run, progress: 0.0 });
        let _turn = self.verification_turn();
        let current = self.verifications_lock().get(&id).cloned();
        match current {
            Some(Verification::Starting { run: owner }) if owner == run => {
                match &started {
                    Ok(checking) => {
                        self.advance(&id, run, checking.clone());
                    }
                    // it was seeding: it seeds again
                    Err(_) => self.release_verified_torrent(&id, run, 0),
                }
                self.emit_verifications();
                started.map(|_| ())
            }
            // stopped meanwhile: the engine may have taken it after the stop
            Some(Verification::Stopping { run: owner, .. }) if owner == run => {
                self.release_verified_torrent(&id, run, 0);
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Moves the running verification `run` of `id` on. False when it was
    /// stopped or replaced meanwhile.
    fn advance(&self, id: &str, run: u64, next: Verification) -> bool {
        let mut verifications = self.verifications_lock();
        if !verifications.get(id).is_some_and(|v| v.is_run(run)) {
            return false;
        }
        verifications.insert(id.to_string(), next);
        true
    }

    /// The engine keeps a seeding torrent and lets go of the others. One that
    /// downloads again is not the verification's any more.
    fn settle_verified_torrent(&self, id: &str) -> Result<(), String> {
        let download = layout::get(&self.db, id);
        match download.as_ref().map(layout::status) {
            // it seeds again after the extraction
            Some(_) if download.as_ref().is_some_and(is_extracting) => self.pause_seeding(id),
            Some("seeding") => self.resume_seeding(download.as_ref().expect("it has a status")),
            None | Some("complete" | "removed") => self.pause_seeding(id),
            Some(_) => Ok(()),
        }
    }

    /// Ends the verification `run` once the engine is done with its torrent:
    /// until then it stays as `Stopping` and is tried again.
    fn release_verified_torrent(&self, id: &str, run: u64, tries: u32) {
        let settled = self.settle_verified_torrent(id);
        if let Err(error) = &settled {
            log::error!("[DownloadManager] Failed to settle verified torrent {id}: {error}");
        }
        let mut verifications = self.verifications_lock();
        if settled.is_ok() || tries >= MAX_RELEASE_RETRIES {
            verifications.remove(id);
        } else {
            verifications.insert(
                id.to_string(),
                Verification::Stopping {
                    run,
                    starting: false,
                    tries: tries + 1,
                },
            );
        }
    }

    /// Takes the verification of `id` away from the user (its turn is taken).
    /// One the engine has not answered yet stays as `Stopping`: its request
    /// may still arrive, and must not meet a newer one.
    /// Returns the run of a check the engine is still busy with.
    fn forget_verification(&self, id: &str) -> Option<u64> {
        let mut verifications = self.verifications_lock();
        let checking = match verifications.get(id) {
            None | Some(Verification::Stopping { .. }) => return None,
            Some(Verification::Checking { run, .. }) => Some(*run),
            Some(Verification::Starting { .. } | Verification::Damaged { .. }) => None,
        };
        match verifications.get(id) {
            Some(Verification::Starting { run }) => {
                let run = *run;
                verifications.insert(
                    id.to_string(),
                    Verification::Stopping {
                        run,
                        starting: true,
                        tries: 0,
                    },
                );
            }
            _ => {
                verifications.remove(id);
            }
        }
        drop(verifications);
        self.emit_verifications();
        checking
    }

    /// Runs `action`, which takes the torrent over (to seed it or to let go
    /// of it), after the end of its verification. When it fails, the check it
    /// should have ended is settled later.
    pub(crate) fn instead_of_verifying(
        &self,
        id: &str,
        action: impl FnOnce() -> Result<(), String>,
    ) {
        let _turn = self.verification_turn();
        let checking = self.forget_verification(id);
        if action().is_err()
            && let Some(run) = checking
        {
            self.verifications_lock().insert(
                id.to_string(),
                Verification::Stopping {
                    run,
                    starting: false,
                    tries: 0,
                },
            );
        }
    }

    /// Before a download of `id` starts in the engine: its verification is
    /// over, and one whose start is on its way there has arrived. Later it
    /// would replace the download. The download is the active one by now, so
    /// no new verification starts.
    pub(crate) fn end_verification_for_download(&self, id: &str) {
        let is_starting = || {
            matches!(
                self.verifications_lock().get(id),
                Some(Verification::Stopping { starting: true, .. })
            )
        };
        {
            let _turn = self.verification_turn();
            self.forget_verification(id);
            if !is_starting() {
                return;
            }
            // ends a start that waits for the torrent's metadata
            if let Err(error) = self.pause_seeding(id) {
                log::error!("[DownloadManager] Failed to stop verifying {id}: {error}");
            }
        }
        let deadline = Instant::now() + SELECTIVE_TORRENT_START_TIMEOUT;
        while is_starting() && Instant::now() < deadline {
            std::thread::sleep(START_ANSWER_POLL_INTERVAL);
        }
    }

    /// Stops a running check, or forgets the damage one found.
    pub fn stop_verifying(&self, shop: &str, object_id: &str) {
        let id = format!("{shop}:{object_id}");
        let _turn = self.verification_turn();
        let current = self.verifications_lock().get(&id).cloned();
        match current {
            None | Some(Verification::Stopping { .. }) => {}
            Some(Verification::Starting { .. }) => {
                self.forget_verification(&id);
                // ends a start that waits for the torrent's metadata; the
                // start itself settles the torrent
                if let Err(error) = self.settle_verified_torrent(&id) {
                    log::error!("[DownloadManager] Failed to stop verifying {id}: {error}");
                }
            }
            Some(Verification::Checking { run, .. }) => {
                self.forget_verification(&id);
                self.release_verified_torrent(&id, run, 0);
            }
            Some(Verification::Damaged { .. }) => {
                self.forget_verification(&id);
                if let Err(error) = self.settle_verified_torrent(&id) {
                    log::error!(
                        "[DownloadManager] Failed to settle verified torrent {id}: {error}"
                    );
                }
            }
        }
    }

    /// Downloads again what the check found damaged: the record turns into
    /// an unfinished download and resumes as one.
    pub fn repair_files(self: &Arc<Self>, shop: &str, object_id: &str) -> Result<bool, String> {
        let id = format!("{shop}:{object_id}");
        let turn = self.verification_turn();
        let Some(Verification::Damaged { bytes, size }) =
            self.verifications_lock().get(&id).cloned()
        else {
            return Ok(false);
        };
        let Some(mut download) = layout::get(&self.db, &id) else {
            return Ok(false);
        };
        let done = (size - bytes).max(0.0);
        download.insert("status".into(), json!("paused"));
        download.insert(
            "progress".into(),
            json!(if size > 0.0 { done / size } else { 0.0 }),
        );
        download.insert("bytesDownloaded".into(), json!(done));
        download.insert("shouldSeed".into(), json!(false));
        download.insert("queued".into(), json!(false));
        layout::put(&self.db, &download);
        self.verifications_lock().remove(&id);
        drop(turn);
        self.emit_verifications();
        self.emit(Event::Updated);
        self.resume_checked(shop, object_id, "queueIfActive", None)
            .map_err(|error| error.to_string())
    }

    /// Every 2 seconds: the progress of the running checks, and what a
    /// finished one found.
    pub fn watch_verifications(&self) {
        let checking: Vec<(String, u64)> = self
            .verifications_lock()
            .iter()
            .filter_map(|(id, v)| match v {
                Verification::Checking { run, .. } => Some((id.clone(), *run)),
                _ => None,
            })
            .collect();
        // a download deleted or started again takes its damage with it
        let stale: Vec<String> = self
            .verifications_lock()
            .iter()
            .filter(|(id, v)| {
                !matches!(v, Verification::Stopping { .. })
                    && !layout::get(&self.db, id).is_some_and(|d| can_verify(&d))
            })
            .map(|(id, _)| id.clone())
            .collect();
        self.retry_releases();
        for id in &stale {
            self.drop_stale_verification(id);
        }
        for (id, run) in checking.iter().filter(|(id, _)| !stale.contains(id)) {
            self.watch_verification(id, *run);
        }
    }

    /// The stopped checks the engine could not let go of yet.
    fn retry_releases(&self) {
        let _turn = self.verification_turn();
        let waiting: Vec<(String, u64, u32)> = self
            .verifications_lock()
            .iter()
            .filter_map(|(id, v)| match v {
                Verification::Stopping {
                    run,
                    starting: false,
                    tries,
                } => Some((id.clone(), *run, *tries)),
                _ => None,
            })
            .collect();
        for (id, run, tries) in waiting {
            self.release_verified_torrent(&id, run, tries);
        }
    }

    fn drop_stale_verification(&self, id: &str) {
        let _turn = self.verification_turn();
        let download = layout::get(&self.db, id);
        if download.as_ref().is_some_and(can_verify) || !self.verifications_lock().contains_key(id)
        {
            return;
        }
        // deleted: the engine lets go of it (one started again is the
        // manager's now)
        if download
            .as_ref()
            .is_none_or(|d| layout::status(d) == "removed")
        {
            self.cancel_torrent(id);
        } else if download.as_ref().is_some_and(is_extracting) {
            // its files are being extracted: the check ends here
            if let Err(error) = self.pause_seeding(id) {
                // it may still run: tried again at the next round
                log::error!("[DownloadManager] Failed to stop verifying {id}: {error}");
                return;
            }
        }
        self.forget_verification(id);
    }

    /// Damaged files are not seeded: the record says so too. Written before
    /// the damage shows, so it can't undo what a Repair writes.
    fn stop_seeding_record(&self, id: &str) {
        if let Some(mut download) = layout::get(&self.db, id)
            && layout::status(&download) == "seeding"
        {
            download.insert("status".into(), json!("complete"));
            download.insert("shouldSeed".into(), json!(false));
            layout::put(&self.db, &download);
            self.emit(Event::Updated);
        }
    }

    fn watch_verification(&self, id: &str, run: u64) {
        let response = match self.torrent_call(
            "verify_status",
            json!({ "game_id": id }),
            DEFAULT_REQUEST_TIMEOUT,
        ) {
            Ok(response) => response,
            Err(error) => {
                log::error!("[DownloadManager] Verification status poll failed {error}");
                return;
            }
        };
        // The run can't be stopped or replaced from here until it is settled.
        let turn = self.verification_turn();
        if !self
            .verifications_lock()
            .get(id)
            .is_some_and(|v| v.is_run(run))
        {
            return;
        }
        // The torrent is settled before the outcome shows: a Repair or a new
        // check that starts from it must find the engine done with this one.
        let result = check_result(&response);
        match result {
            CheckResult::Running { progress } => {
                self.advance(id, run, Verification::Checking { run, progress });
            }
            CheckResult::Damaged { bytes, size } => {
                // The engine keeps the checked torrent for the repair, and
                // stops uploading files that are not whole.
                if let Err(error) = self.pause_torrent(id) {
                    // still checking for the user: tried again at the next round
                    log::error!("[DownloadManager] Failed to pause damaged torrent {id}: {error}");
                    return;
                }
                self.stop_seeding_record(id);
                self.advance(id, run, Verification::Damaged { bytes, size });
            }
            CheckResult::Intact | CheckResult::Failed => {
                self.release_verified_torrent(id, run, 0);
            }
        }
        drop(turn);
        self.emit_verifications();
        let damaged_bytes = match result {
            CheckResult::Running { .. } => return,
            CheckResult::Failed => {
                self.emit(Event::VerifyFailed {
                    game_id: id.to_string(),
                });
                return;
            }
            CheckResult::Intact => None,
            CheckResult::Damaged { bytes, .. } => Some(bytes),
        };
        let title = self
            .db
            .get_in::<Value>(keys::GAMES, id)
            .and_then(|game| {
                game.get("title")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .unwrap_or_default();
        self.emit(Event::Verified {
            title,
            game_id: id.to_string(),
            damaged_bytes,
        });
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::super::torrent::TorrentBridge;
    use super::*;

    fn download(value: Value) -> Download {
        value.as_object().cloned().unwrap()
    }

    #[test]
    fn a_running_check_has_no_result() {
        for state in [
            status::CHECKING_FILES,
            status::CHECKING_RESUME_DATA,
            status::DOWNLOADING_METADATA,
        ] {
            let payload = json!({ "status": state, "fileSize": 100.0, "bytesDownloaded": 10.0 });
            assert_eq!(
                check_result(&payload),
                CheckResult::Running { progress: 0.0 }
            );
        }
    }

    #[test]
    fn a_check_an_error_stopped_has_failed() {
        // libtorrent leaves the state as it was
        let payload = json!({ "status": status::CHECKING_FILES, "error": true });
        assert_eq!(check_result(&payload), CheckResult::Failed);
        assert_eq!(check_result(&Value::Null), CheckResult::Failed);
    }

    #[test]
    fn whole_files_are_intact() {
        let seeding =
            json!({ "status": status::SEEDING, "fileSize": 100.0, "bytesDownloaded": 100.0 });
        assert_eq!(check_result(&seeding), CheckResult::Intact);
        let finished =
            json!({ "status": status::FINISHED, "fileSize": 100.0, "bytesDownloaded": 100.0 });
        assert_eq!(check_result(&finished), CheckResult::Intact);
    }

    #[test]
    fn missing_bytes_are_damage() {
        let payload =
            json!({ "status": status::DOWNLOADING, "fileSize": 100.0, "bytesDownloaded": 60.0 });
        assert_eq!(
            check_result(&payload),
            CheckResult::Damaged {
                bytes: 40.0,
                size: 100.0
            }
        );
    }

    #[test]
    fn only_finished_torrents_can_be_verified() {
        let finished = json!({
            "downloader": Downloader::Torrent.number(), "status": "complete", "progress": 1.0,
            "uri": "magnet:?xt=urn:btih:0000000000000000000000000000000000000000",
        });
        assert!(can_verify(&download(finished.clone())));
        let mut seeding = finished.clone();
        seeding["status"] = json!("seeding");
        assert!(can_verify(&download(seeding)));
        let mut unfinished = finished.clone();
        unfinished["progress"] = json!(0.5);
        assert!(!can_verify(&download(unfinished)));
        let mut extracting = finished.clone();
        extracting["extracting"] = json!(true);
        assert!(!can_verify(&download(extracting)));
        let mut direct = finished;
        direct["downloader"] = json!(Downloader::Gofile.number());
        assert!(!can_verify(&download(direct)));
    }

    #[test]
    fn a_selective_torrent_verifies_its_picked_files() {
        let record =
            download(json!({ "uri": "magnet:?x", "downloadPath": "D:/g", "fileIndices": [1, 3] }));
        let (payload, timeout) = verify_payload(&record, "steam:1");
        assert_eq!(payload["action"], "verify");
        assert_eq!(payload["file_indices"], json!([1, 3]));
        assert_eq!(timeout, SELECTIVE_TORRENT_START_TIMEOUT);
        let whole = download(json!({ "uri": "magnet:?x", "downloadPath": "D:/g" }));
        let (payload, timeout) = verify_payload(&whole, "steam:1");
        assert!(payload.get("file_indices").is_none());
        assert_eq!(timeout, TORRENT_START_TIMEOUT);
    }

    const ID: &str = "custom:verify";
    /// Long enough for another thread to reach the point where it waits
    const OTHER_THREAD_RUNS: Duration = Duration::from_millis(150);
    type Hook = Arc<dyn Fn(&str) + Send + Sync>;

    /// An engine that answers `verify_status` with `status` and runs `hook`
    /// at every action.
    #[derive(Default)]
    struct FakeEngine {
        actions: Mutex<Vec<String>>,
        status: Mutex<Value>,
        hook: Mutex<Option<Hook>>,
        /// The action that fails
        broken: Mutex<Option<&'static str>>,
    }

    impl TorrentBridge for FakeEngine {
        fn request(&self, method: &str, params: Value, _: Duration) -> Result<Value, String> {
            if method == "verify_status" {
                return Ok(self.status.lock().unwrap().clone());
            }
            if method == "seed_status" {
                return Ok(json!([{
                    "gameId": ID, "folderName": "gone", "fileSize": 100.0,
                    "status": status::SEEDING,
                }]));
            }
            let action = params["action"].as_str().unwrap_or_default().to_string();
            if params.get("game_id").is_some() {
                self.actions.lock().unwrap().push(action.clone());
            }
            // not under the lock: the hook may ask the engine again
            let hook = self.hook.lock().unwrap().clone();
            if let Some(hook) = hook {
                hook(&action);
            }
            if *self.broken.lock().unwrap() == Some(action.as_str()) {
                return Err("timeout".into());
            }
            Ok(Value::Null)
        }
        fn shutdown(&self) {}
    }

    struct Setup {
        manager: Arc<Manager>,
        engine: Arc<FakeEngine>,
        events: Arc<Mutex<Vec<Event>>>,
        folder: std::path::PathBuf,
    }

    impl Setup {
        fn new(name: &str, record_status: &str) -> Self {
            let folder =
                std::env::temp_dir().join(format!("hydra-verify-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            let db = Arc::new(hydra_db::Db::open(folder.join("db")).unwrap());
            let events = Arc::new(Mutex::new(Vec::new()));
            let heard = events.clone();
            let manager = Manager::new(
                db.clone(),
                None,
                &folder,
                Box::new(move |event| heard.lock().unwrap().push(event)),
            );
            let engine = Arc::new(FakeEngine::default());
            manager.set_torrent_bridge(engine.clone());
            layout::put(
                &db,
                &download(json!({
                    "shop": "custom", "objectId": "verify", "status": record_status,
                    "shouldSeed": record_status == "seeding", "progress": 1.0,
                    "downloader": Downloader::Torrent.number(), "downloadPath": "C:/games",
                    "uri": "magnet:?xt=urn:btih:0000000000000000000000000000000000000000",
                })),
            );
            Setup {
                manager,
                engine,
                events,
                folder,
            }
        }
        fn verify(&self) {
            self.manager.verify_files("custom", "verify").unwrap();
        }
        fn answers(&self, status: Value) {
            *self.engine.status.lock().unwrap() = status;
        }
        fn on_action(&self, hook: impl Fn(&Arc<Manager>, &str) + Send + Sync + 'static) {
            let manager = Arc::downgrade(&self.manager);
            *self.engine.hook.lock().unwrap() = Some(Arc::new(move |action| {
                if let Some(manager) = manager.upgrade() {
                    hook(&manager, action);
                }
            }));
        }
        fn actions(&self) -> Vec<String> {
            self.engine.actions.lock().unwrap().clone()
        }
        fn heard(&self, wanted: fn(&Event) -> bool) -> bool {
            self.events.lock().unwrap().iter().any(wanted)
        }
    }

    impl Drop for Setup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.folder);
        }
    }

    fn damaged_status() -> Value {
        json!({ "status": status::DOWNLOADING, "fileSize": 100.0, "bytesDownloaded": 60.0 })
    }

    #[test]
    fn the_status_from_before_a_check_is_not_its_result() {
        let setup = Setup::new("starting", "seeding");
        // the torrent as it seeded, polled while the check starts
        setup.answers(json!({ "status": status::SEEDING }));
        setup.on_action(|manager, action| {
            if action == "verify" {
                manager.watch_verifications();
            }
        });
        setup.verify();
        assert!(matches!(
            setup.manager.verifications().get(ID),
            Some(Verification::Checking { .. })
        ));
        assert!(!setup.heard(|e| matches!(e, Event::Verified { .. })));
    }

    #[test]
    fn a_check_stopped_while_it_starts_lets_go_of_the_torrent() {
        let setup = Setup::new("stopped", "complete");
        setup.on_action(|manager, action| {
            if action == "verify" {
                manager.stop_verifying("custom", "verify");
            }
        });
        setup.verify();
        assert!(setup.manager.verifications().is_empty());
        assert_eq!(
            setup.actions(),
            ["verify", "pause_seeding", "pause_seeding"]
        );
    }

    #[test]
    fn damage_shows_once_the_torrent_is_paused() {
        let setup = Setup::new("damaged", "complete");
        setup.verify();
        setup.answers(damaged_status());
        setup.on_action(|manager, action| {
            if action == "pause" {
                assert!(matches!(
                    manager.verifications().get(ID),
                    Some(Verification::Checking { .. })
                ));
            }
        });
        setup.manager.watch_verifications();
        assert_eq!(setup.actions(), ["verify", "pause"]);
        assert_eq!(
            setup.manager.verifications().get(ID),
            Some(&Verification::Damaged {
                bytes: 40.0,
                size: 100.0
            })
        );
    }

    #[test]
    fn damage_shows_once_the_record_stopped_seeding() {
        let setup = Setup::new("record", "seeding");
        setup.verify();
        setup.answers(damaged_status());
        setup.manager.watch_verifications();
        let events = setup.events.lock().unwrap();
        let position = |wanted: fn(&Event) -> bool| events.iter().position(wanted).unwrap();
        let record = position(|e| matches!(e, Event::Updated));
        let damage = position(|e| {
            matches!(e, Event::Verifications(all)
                if matches!(all.get(ID), Some(Verification::Damaged { .. })))
        });
        assert!(record < damage);
        let download = layout::get(&setup.manager.db, ID).unwrap();
        assert_eq!(layout::status(&download), "complete");
    }

    #[test]
    fn an_extraction_ends_the_check() {
        let setup = Setup::new("extracting", "complete");
        setup.verify();
        let mut record = layout::get(&setup.manager.db, ID).unwrap();
        record.insert("extracting".into(), json!(true));
        layout::put(&setup.manager.db, &record);
        setup.manager.watch_verifications();
        assert!(setup.manager.verifications().is_empty());
        assert_eq!(setup.actions(), ["verify", "pause_seeding"]);
    }

    #[test]
    fn a_check_that_could_not_be_stopped_stays_tracked() {
        let setup = Setup::new("unstoppable", "complete");
        setup.verify();
        let mut record = layout::get(&setup.manager.db, ID).unwrap();
        record.insert("extracting".into(), json!(true));
        layout::put(&setup.manager.db, &record);
        *setup.engine.broken.lock().unwrap() = Some("pause_seeding");
        setup.manager.watch_verifications();
        assert!(setup.manager.verifications().contains_key(ID));
        *setup.engine.broken.lock().unwrap() = None;
        setup.manager.watch_verifications();
        assert!(setup.manager.verifications().is_empty());
        assert_eq!(
            setup.actions(),
            ["verify", "pause_seeding", "pause_seeding"]
        );
    }

    #[test]
    fn a_new_check_starts_after_the_last_one_is_settled() {
        let setup = Setup::new("replaced", "complete");
        setup.verify();
        setup.answers(json!({ "status": status::FINISHED }));
        // stopped and verified again while the first check is being settled
        let user = Arc::new(Mutex::new(None));
        let started = user.clone();
        setup.on_action(move |manager, action| {
            let mut user = started.lock().unwrap();
            if action != "pause_seeding" || user.is_some() {
                return;
            }
            let manager = manager.clone();
            *user = Some(std::thread::spawn(move || {
                manager.stop_verifying("custom", "verify");
                manager.verify_files("custom", "verify").unwrap();
            }));
            std::thread::sleep(OTHER_THREAD_RUNS);
        });
        setup.manager.watch_verifications();
        let user = user.lock().unwrap().take().unwrap();
        user.join().unwrap();
        assert_eq!(setup.actions(), ["verify", "pause_seeding", "verify"]);
        assert!(matches!(
            setup.manager.verifications().get(ID),
            Some(Verification::Checking { run: 1, .. })
        ));
    }

    #[test]
    fn a_stopped_start_is_over_before_the_next_check() {
        let setup = Setup::new("late", "complete");
        setup.on_action(|manager, action| {
            if action == "verify" {
                manager.stop_verifying("custom", "verify");
                assert!(manager.verifications().is_empty());
                // the engine has not answered the first start yet
                assert!(manager.verify_files("custom", "verify").is_err());
            }
        });
        setup.verify();
        *setup.engine.hook.lock().unwrap() = None;
        setup.verify();
        assert!(setup.manager.verifications().contains_key(ID));
        assert_eq!(
            setup.actions(),
            ["verify", "pause_seeding", "pause_seeding", "verify"]
        );
    }

    #[test]
    fn a_failed_stop_is_tried_again() {
        let setup = Setup::new("retry", "complete");
        setup.verify();
        *setup.engine.broken.lock().unwrap() = Some("pause_seeding");
        setup.manager.stop_verifying("custom", "verify");
        assert!(setup.manager.verify_files("custom", "verify").is_err());
        *setup.engine.broken.lock().unwrap() = None;
        setup.manager.watch_verifications();
        setup.verify();
        assert_eq!(
            setup.actions(),
            ["verify", "pause_seeding", "pause_seeding", "verify"]
        );
    }

    #[test]
    fn a_stop_that_never_works_gives_up() {
        let setup = Setup::new("gives-up", "complete");
        setup.verify();
        *setup.engine.broken.lock().unwrap() = Some("pause_seeding");
        setup.manager.stop_verifying("custom", "verify");
        for _ in 0..MAX_RELEASE_RETRIES {
            setup.manager.watch_verifications();
        }
        setup.verify();
    }

    #[test]
    fn seeding_ends_a_running_check() {
        let setup = Setup::new("seeded", "complete");
        setup.verify();
        // the torrent that seeds must not count as the check's result
        setup.answers(json!({ "status": status::SEEDING }));
        setup.manager.resume_game_seed("custom", "verify");
        setup.manager.watch_verifications();
        assert!(setup.manager.verifications().is_empty());
        assert!(!setup.heard(|e| matches!(e, Event::Verified { .. })));
        assert_eq!(setup.actions(), ["verify", "resume_seeding"]);
    }

    #[test]
    fn a_failed_seeding_leaves_the_check_to_be_settled() {
        let setup = Setup::new("seed-fails", "complete");
        setup.verify();
        *setup.engine.broken.lock().unwrap() = Some("resume_seeding");
        setup.manager.resume_game_seed("custom", "verify");
        assert!(setup.manager.verify_files("custom", "verify").is_err());
        *setup.engine.broken.lock().unwrap() = None;
        setup.manager.watch_verifications();
        assert_eq!(
            setup.actions(),
            ["verify", "resume_seeding", "resume_seeding"]
        );
    }

    #[test]
    fn a_download_starts_after_the_verification_before_it() {
        let setup = Setup::new("download", "complete");
        let starting = Arc::new(Mutex::new(None));
        let started = starting.clone();
        setup.on_action(move |manager, action| {
            if action != "verify" {
                return;
            }
            // downloaded again while the engine takes the verification
            let manager = manager.clone();
            *started.lock().unwrap() = Some(std::thread::spawn(move || {
                let mut record = layout::get(&manager.db, ID).unwrap();
                record.insert("status".into(), json!("active"));
                layout::put(&manager.db, &record);
                let _ = manager.start_torrent_download(&record, ID);
            }));
            std::thread::sleep(OTHER_THREAD_RUNS);
        });
        setup.verify();
        starting.lock().unwrap().take().unwrap().join().unwrap();
        assert_eq!(setup.actions(), ["verify", "pause_seeding", "start"]);
        assert!(setup.manager.verifications().is_empty());
        assert!(setup.manager.verify_files("custom", "verify").is_err());
    }

    #[test]
    fn missing_seed_files_are_left_to_a_running_check() {
        let setup = Setup::new("missing", "seeding");
        let record_status = || {
            let record = layout::get(&setup.manager.db, ID).unwrap();
            layout::status(&record).to_string()
        };
        setup.verify();
        setup.manager.watch_seeds();
        assert_eq!(record_status(), "seeding");
        setup.manager.stop_verifying("custom", "verify");
        setup.manager.watch_seeds();
        assert_eq!(record_status(), "paused");
    }

    #[test]
    fn damage_waits_for_a_successful_pause() {
        let setup = Setup::new("no-pause", "seeding");
        setup.verify();
        setup.answers(damaged_status());
        *setup.engine.broken.lock().unwrap() = Some("pause");
        setup.manager.watch_verifications();
        assert!(matches!(
            setup.manager.verifications().get(ID),
            Some(Verification::Checking { .. })
        ));
        *setup.engine.broken.lock().unwrap() = None;
        setup.manager.watch_verifications();
        assert!(matches!(
            setup.manager.verifications().get(ID),
            Some(Verification::Damaged { .. })
        ));
    }

    #[test]
    fn a_failed_extraction_leaves_no_result_behind() {
        let setup = Setup::new("extract-fails", "seeding");
        let mut record = layout::get(&setup.manager.db, ID).unwrap();
        record.insert("folderName".into(), json!("gone"));
        layout::put(&setup.manager.db, &record);
        setup
            .manager
            .db
            .put_in(keys::GAMES, ID, &json!({ "title": "Verify" }))
            .unwrap();
        setup.verify();
        // what it reports once it seeds again
        setup.answers(json!({ "status": status::SEEDING }));
        assert!(setup.manager.extract_game_download(ID));
        assert!(setup.manager.verifications().is_empty());
        std::thread::sleep(OTHER_THREAD_RUNS);
        setup.manager.watch_verifications();
        assert!(!setup.heard(|e| matches!(e, Event::Verified { .. })));
        assert_eq!(setup.actions()[..2], ["verify", "pause_seeding"]);
    }

    #[test]
    fn a_disk_error_is_reported() {
        let setup = Setup::new("failed", "seeding");
        setup.verify();
        setup.answers(json!({ "status": status::CHECKING_FILES, "error": true }));
        setup.manager.watch_verifications();
        assert!(setup.manager.verifications().is_empty());
        assert!(setup.heard(|e| matches!(e, Event::VerifyFailed { .. })));
        assert_eq!(setup.actions(), ["verify", "resume_seeding"]);
    }
}
