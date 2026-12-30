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

use hydra_core::repacks::Downloader;
use hydra_db::keys;
use serde_json::{Value, json};

use super::torrent::{
    DEFAULT_REQUEST_TIMEOUT, SELECTIVE_TORRENT_METADATA_TIMEOUT_MS,
    SELECTIVE_TORRENT_START_TIMEOUT, TORRENT_START_TIMEOUT, status,
};
use super::{Event, Manager, downloader_of};
use crate::layout::{self, Download};

/// Where a download's verification is.
#[derive(Clone, Debug, PartialEq)]
pub enum Verification {
    /// The files are being read (0..1)
    Checking { progress: f64 },
    /// The check found `bytes` of `size` missing or damaged.
    Damaged { bytes: f64, size: f64 },
}

/// The outcome of a check, from the engine's status: `None` while it runs.
pub fn check_result(payload: &Value) -> Option<Option<Verification>> {
    let state = payload.get("status").and_then(Value::as_i64).unwrap_or(0);
    if status::is_verifying(state) || state == status::DOWNLOADING_METADATA {
        return None;
    }
    let number = |key: &str| payload.get(key).and_then(Value::as_f64).unwrap_or(0.0);
    let size = number("fileSize");
    let missing = size - number("bytesDownloaded");
    let intact = state == status::FINISHED || state == status::SEEDING || missing <= 0.0;
    Some((!intact).then_some(Verification::Damaged {
        bytes: missing,
        size,
    }))
}

/// Whether the files of `download` can be verified: a finished torrent
/// whose link is known and that is not being extracted.
pub fn can_verify(download: &Download) -> bool {
    downloader_of(download) == Some(Downloader::Torrent)
        && matches!(layout::status(download), "complete" | "seeding")
        && download.get("progress").and_then(Value::as_f64) == Some(1.0)
        && download.get("extracting").and_then(Value::as_bool) != Some(true)
        && download
            .get("uri")
            .and_then(Value::as_str)
            .is_some_and(|uri| uri.starts_with("magnet"))
}

fn verify_payload(download: &Download, id: &str) -> (Value, std::time::Duration) {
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

    /// The verifications that run or found damage, by download id.
    pub fn verifications(&self) -> HashMap<String, Verification> {
        self.verifications_lock().clone()
    }

    fn emit_verifications(&self) {
        self.emit(Event::Verifications(self.verifications()));
    }

    /// Starts checking a finished torrent's files. `Err` is the engine's
    /// error code, or why the download can't be verified.
    pub fn verify_files(&self, shop: &str, object_id: &str) -> Result<(), String> {
        if hydra_core::test_mode::block("torrent verification") {
            let _ = (shop, object_id);
            return Ok(());
        }
        let id = format!("{shop}:{object_id}");
        let download = layout::get(&self.db, &id).ok_or("download_not_found")?;
        if !can_verify(&download) || self.active_download_id().as_deref() == Some(id.as_str()) {
            return Err("download_not_verifiable".into());
        }
        {
            let mut verifications = self.verifications_lock();
            if matches!(verifications.get(&id), Some(Verification::Checking { .. })) {
                return Ok(());
            }
            verifications.insert(id.clone(), Verification::Checking { progress: 0.0 });
        }
        self.emit_verifications();
        let (payload, timeout) = verify_payload(&download, &id);
        if let Err(error) = self.torrent_call("action", payload, timeout) {
            self.verifications_lock().remove(&id);
            self.emit_verifications();
            // it was seeding: it seeds again
            self.settle_verified_torrent(&id);
            return Err(error);
        }
        Ok(())
    }

    /// The engine keeps a seeding torrent and lets go of the others.
    fn settle_verified_torrent(&self, id: &str) {
        let download = layout::get(&self.db, id);
        let seeding = download
            .as_ref()
            .is_some_and(|d| layout::status(d) == "seeding");
        let result = match download {
            Some(download) if seeding => self.resume_seeding(&download),
            _ => self.pause_seeding(id),
        };
        if let Err(error) = result {
            log::error!("[DownloadManager] Failed to settle verified torrent {id}: {error}");
        }
    }

    /// Stops a running check, or forgets the damage one found.
    pub fn stop_verifying(&self, shop: &str, object_id: &str) {
        let id = format!("{shop}:{object_id}");
        if self.verifications_lock().remove(&id).is_none() {
            return;
        }
        self.emit_verifications();
        self.settle_verified_torrent(&id);
    }

    /// Downloads again what the check found damaged: the record turns into
    /// an unfinished download and resumes as one.
    pub fn repair_files(self: &Arc<Self>, shop: &str, object_id: &str) -> Result<bool, String> {
        let id = format!("{shop}:{object_id}");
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
        self.emit_verifications();
        self.emit(Event::Updated);
        self.resume_checked(shop, object_id, "queueIfActive", None)
            .map_err(|error| error.to_string())
    }

    /// Every 2 seconds: the progress of the running checks, and what a
    /// finished one found.
    pub fn watch_verifications(&self) {
        let checking: Vec<String> = self
            .verifications_lock()
            .iter()
            .filter(|(_, v)| matches!(v, Verification::Checking { .. }))
            .map(|(id, _)| id.clone())
            .collect();
        // a download deleted or started again takes its damage with it
        let stale: Vec<String> = self
            .verifications_lock()
            .keys()
            .filter(|id| !layout::get(&self.db, id).is_some_and(|d| can_verify(&d)))
            .cloned()
            .collect();
        if !stale.is_empty() {
            let mut verifications = self.verifications_lock();
            for id in &stale {
                verifications.remove(id);
            }
            drop(verifications);
            self.emit_verifications();
        }
        for id in &stale {
            // deleted: the engine lets go of it (one started again is the
            // manager's now)
            if layout::get(&self.db, id).is_none_or(|d| layout::status(&d) == "removed") {
                self.cancel_torrent(id);
            }
        }
        for id in checking.iter().filter(|id| !stale.contains(id)) {
            self.watch_verification(id);
        }
    }

    fn watch_verification(&self, id: &str) {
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
        let finished = if response.is_null() {
            // the engine lost it
            Some(None)
        } else {
            check_result(&response)
        };
        {
            let mut verifications = self.verifications_lock();
            // stopped meanwhile
            if !matches!(verifications.get(id), Some(Verification::Checking { .. })) {
                return;
            }
            match &finished {
                None => {
                    let progress = response.get("progress").and_then(Value::as_f64);
                    verifications.insert(
                        id.to_string(),
                        Verification::Checking {
                            progress: progress.unwrap_or(0.0).clamp(0.0, 1.0),
                        },
                    );
                }
                Some(None) => {
                    verifications.remove(id);
                }
                Some(Some(damaged)) => {
                    verifications.insert(id.to_string(), damaged.clone());
                }
            }
        }
        self.emit_verifications();
        let Some(found) = finished else {
            return;
        };
        if response.is_null() {
            return;
        }
        let damaged_bytes = match found {
            Some(Verification::Damaged { bytes, .. }) => {
                // The engine keeps the checked torrent for the repair, and
                // stops uploading files that are not whole.
                self.pause_torrent(id);
                if let Some(mut download) = layout::get(&self.db, id)
                    && layout::status(&download) == "seeding"
                {
                    download.insert("status".into(), json!("complete"));
                    download.insert("shouldSeed".into(), json!(false));
                    layout::put(&self.db, &download);
                    self.emit(Event::Updated);
                }
                Some(bytes)
            }
            _ => {
                self.settle_verified_torrent(id);
                None
            }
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
            assert_eq!(check_result(&payload), None);
        }
    }

    #[test]
    fn whole_files_are_intact() {
        let seeding =
            json!({ "status": status::SEEDING, "fileSize": 100.0, "bytesDownloaded": 100.0 });
        assert_eq!(check_result(&seeding), Some(None));
        let finished =
            json!({ "status": status::FINISHED, "fileSize": 100.0, "bytesDownloaded": 100.0 });
        assert_eq!(check_result(&finished), Some(None));
    }

    #[test]
    fn missing_bytes_are_damage() {
        let payload =
            json!({ "status": status::DOWNLOADING, "fileSize": 100.0, "bytesDownloaded": 60.0 });
        assert_eq!(
            check_result(&payload),
            Some(Some(Verification::Damaged {
                bytes: 40.0,
                size: 100.0
            }))
        );
    }

    #[test]
    fn only_finished_torrents_can_be_verified() {
        let finished = json!({
            "downloader": Downloader::Torrent as i64, "status": "complete", "progress": 1.0,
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
        direct["downloader"] = json!(Downloader::Gofile as i64);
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
}
