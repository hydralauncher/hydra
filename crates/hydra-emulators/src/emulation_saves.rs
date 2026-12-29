//! Cloud emulation saves (`/profile/emulation-saves`): listing, uploading,
//! renaming, deleting and restoring them, memory card saves included.
//!
//! Metadata calls go through the API (signed in, with an active Hydra Cloud
//! subscription); the bytes are PUT / GET against the presigned URLs.
//! Every write (uploads, downloads for a restore, renames, deletions) is
//! skipped under `HYDRA_CLOUD_SAVE_DRY_RUN`.
//!
//! The PSP / GameCube / Wii file saves are `crate::file_saves`.

use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use hydra_core::api::{ApiError, HydraApi, Options};
use hydra_core::dry_run;
use hydra_db::Db;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::memcard::{self, Console, FormatState, records};
use crate::{config, file_saves, import};

const SAVE_KIND: &str = "game_save";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudSave {
    pub id: String,
    #[serde(default)]
    pub platform: String,
    #[serde(default)]
    pub emulator: String,
    #[serde(default)]
    pub save_identity: String,
    #[serde(default)]
    pub artifact_length_in_bytes: f64,
    #[serde(default)]
    pub file_name: String,
    #[serde(default)]
    pub hostname: Option<String>,
    #[serde(default)]
    pub local_last_modified_at: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub metadata: Option<Value>,
    #[serde(default)]
    pub shop: Option<String>,
    #[serde(default)]
    pub object_id: Option<String>,
    #[serde(default)]
    pub last_uploaded_at: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub updated_at: Option<String>,
}

impl CloudSave {
    /// The label, else the file name.
    pub fn name(&self) -> &str {
        self.label.as_deref().unwrap_or(&self.file_name)
    }
}

#[derive(Debug)]
pub enum Error {
    Api(ApiError),
    SubscriptionRequired,
    DryRun,
    Other(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Api(e) => write!(f, "{e}"),
            Error::SubscriptionRequired => f.write_str("Hydra Cloud subscription required"),
            Error::DryRun => f.write_str(dry_run::CLOUD_SAVE_DRY_RUN_ERROR),
            Error::Other(e) => f.write_str(e),
        }
    }
}

impl From<ApiError> for Error {
    fn from(e: ApiError) -> Self {
        Error::Api(e)
    }
}

pub fn platform_to_system(platform: &str) -> &str {
    match platform {
        "gamecube" | "wii" => "dolphin",
        other => other,
    }
}

pub fn to_emulator(binary: &str) -> Result<&str, Error> {
    match binary {
        "duckstation" | "pcsx2" | "ppsspp" | "dolphin" => Ok(binary),
        other => Err(Error::Other(format!(
            "Emulator \"{other}\" has no cloud emulation saves"
        ))),
    }
}

fn emulator_for(db: &Db, platform: &str) -> Result<String, Error> {
    let config = config::get_emulator_config(db, platform_to_system(platform));
    to_emulator(&config.binary).map(str::to_string)
}

fn subscription_active(user: &Value) -> bool {
    user.get("subscription")
        .and_then(|s| s.get("expiresAt"))
        .and_then(Value::as_str)
        .and_then(hydra_core::library::parse_iso_millis)
        .is_some_and(|expires| expires > config::now_ms() as i64)
}

/// An active subscription: the stored one, else /profile/me.
fn ensure_subscription(api: &HydraApi, db: &Db) -> Result<(), Error> {
    if !api.is_logged_in() {
        return Err(Error::Api(ApiError::NotLoggedIn));
    }
    if hydra_core::subscription::has_active_subscription(db) {
        return Ok(());
    }
    let me = api.get(
        "/profile/me",
        &hydra_core::api::me_query(),
        Options::default(),
    )?;
    if subscription_active(&me) {
        Ok(())
    } else {
        Err(Error::SubscriptionRequired)
    }
}

/// `ms` as an ISO 8601 UTC time with milliseconds.
pub fn iso(ms: f64) -> String {
    use chrono::{SecondsFormat, TimeZone, Utc};
    Utc.timestamp_millis_opt(ms as i64)
        .single()
        .unwrap_or_default()
        .to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// The presigned transfers' client, with no timeout (the blocking client's
/// default is 30s for the whole body).
pub fn transfer_client() -> reqwest::blocking::Client {
    reqwest::blocking::Client::builder()
        .timeout(None::<std::time::Duration>)
        .connect_timeout(std::time::Duration::from_secs(30))
        .build()
        .unwrap_or_default()
}

/// The cloud saves of a platform ([] on any error).
pub fn list(api: &HydraApi, db: &Db, platform: &str, object_id: Option<&str>) -> Vec<CloudSave> {
    let attempt = || -> Result<Vec<CloudSave>, Error> {
        let emulator = emulator_for(db, platform)?;
        ensure_subscription(api, db)?;
        let mut query = vec![
            ("platform", platform.to_string()),
            ("emulator", emulator),
            ("saveKind", SAVE_KIND.to_string()),
        ];
        if let Some(object_id) = object_id.filter(|o| !o.is_empty()) {
            query.push(("shop", "launchbox".to_string()));
            query.push(("objectId", object_id.to_string()));
        }
        let answer = api.get("/profile/emulation-saves", &query, Options::default())?;
        Ok(match answer {
            Value::Array(items) => items
                .into_iter()
                .filter_map(|v| serde_json::from_value(v).ok())
                .collect(),
            _ => Vec::new(),
        })
    };
    attempt().unwrap_or_else(|e| {
        log::info!("Could not list emulation saves: {e}");
        Vec::new()
    })
}

pub struct UploadInput {
    pub platform: String,
    pub emulator: String,
    /// `Some(objectId)` when the save matched a LaunchBox game
    pub object_id: Option<String>,
    pub save_identity: String,
    pub file_name: String,
    pub label: String,
    pub local_last_modified_at: String,
    pub bytes: Vec<u8>,
    pub metadata: Option<Value>,
}

/// A save on its way to the cloud, or into its emulator's files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transfer {
    /// The LaunchBox game, when the save matched one.
    pub object_id: Option<String>,
    /// What the save is called without its game.
    pub name: String,
    pub restores: bool,
}

static TRANSFERS: Mutex<Vec<(u64, Transfer)>> = Mutex::new(Vec::new());

/// The transfers that run now.
pub fn transfers() -> Vec<Transfer> {
    let running = TRANSFERS.lock().unwrap_or_else(|e| e.into_inner());
    running.iter().map(|(_, t)| t.clone()).collect()
}

/// Keeps a transfer in [`transfers`] until it is dropped.
struct RunningTransfer(u64);

impl RunningTransfer {
    fn new(transfer: Transfer) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let mut running = TRANSFERS.lock().unwrap_or_else(|e| e.into_inner());
        running.push((id, transfer));
        RunningTransfer(id)
    }
}

impl Drop for RunningTransfer {
    fn drop(&mut self) {
        let mut running = TRANSFERS.lock().unwrap_or_else(|e| e.into_inner());
        running.retain(|(id, _)| *id != self.0);
    }
}

fn transfer_name(label: Option<&str>, file_name: &str) -> String {
    label
        .filter(|label| !label.trim().is_empty())
        .unwrap_or(file_name)
        .to_string()
}

/// The presigned upload, the PUT, then the commit.
pub fn upload(
    api: &HydraApi,
    db: &Db,
    http: &reqwest::blocking::Client,
    input: UploadInput,
) -> Result<CloudSave, Error> {
    if dry_run::skip_cloud_save(&format!(
        "emulation save upload ({} {})",
        input.platform, input.save_identity
    )) {
        return Err(Error::DryRun);
    }
    let _running = RunningTransfer::new(Transfer {
        object_id: input.object_id.clone(),
        name: transfer_name(Some(&input.label), &input.file_name),
        restores: false,
    });
    ensure_subscription(api, db)?;
    let length = input.bytes.len();
    let mut body = json!({
        "platform": input.platform,
        "emulator": input.emulator,
        "saveKind": SAVE_KIND,
        "saveIdentity": input.save_identity,
        "artifactLengthInBytes": length,
    });
    if let Some(object_id) = &input.object_id {
        body["shop"] = json!("launchbox");
        body["objectId"] = json!(object_id);
    }
    let answer = api.post(
        "/profile/emulation-saves/upload-url",
        &body,
        Options::default(),
    )?;
    let (Some(id), Some(url)) = (
        answer.get("id").and_then(Value::as_str),
        answer.get("uploadUrl").and_then(Value::as_str),
    ) else {
        return Err(Error::Other("The upload URL is missing".into()));
    };
    http.put(url)
        .header("Content-Type", "application/octet-stream")
        .body(input.bytes)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| Error::Other(e.to_string()))?;
    let mut commit = json!({
        "saveKind": SAVE_KIND,
        "artifactLengthInBytes": length,
        "fileName": input.file_name,
        "hostname": gethostname::gethostname().to_string_lossy(),
        "localLastModifiedAt": input.local_last_modified_at,
        "label": input.label,
    });
    if let Some(metadata) = input.metadata {
        commit["metadata"] = metadata;
    }
    let saved = api.post(
        &format!("/profile/emulation-saves/{id}/commit"),
        &commit,
        Options::default(),
    )?;
    serde_json::from_value(saved).map_err(|e| Error::Other(e.to_string()))
}

pub fn download_bytes(
    api: &HydraApi,
    db: &Db,
    http: &reqwest::blocking::Client,
    id: &str,
) -> Result<Vec<u8>, Error> {
    if dry_run::skip_cloud_save(&format!("emulation save download ({id})")) {
        return Err(Error::DryRun);
    }
    ensure_subscription(api, db)?;
    let answer = api.post(
        &format!("/profile/emulation-saves/{id}/download-url"),
        &Value::Null,
        Options::default(),
    )?;
    let url = answer
        .get("downloadUrl")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::Other("The download URL is missing".into()))?;
    let response = http
        .get(url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| Error::Other(e.to_string()))?;
    response
        .bytes()
        .map(|b| b.to_vec())
        .map_err(|e| Error::Other(e.to_string()))
}

pub fn delete(api: &HydraApi, db: &Db, id: &str) -> Result<(), Error> {
    if dry_run::skip_cloud_save(&format!("emulation save deletion ({id})")) {
        return Err(Error::DryRun);
    }
    ensure_subscription(api, db)?;
    api.delete(
        &format!("/profile/emulation-saves/{id}"),
        Options::default(),
    )?;
    Ok(())
}

pub fn update_label(api: &HydraApi, db: &Db, id: &str, label: &str) -> Result<CloudSave, Error> {
    if dry_run::skip_cloud_save(&format!("emulation save rename ({id})")) {
        return Err(Error::DryRun);
    }
    ensure_subscription(api, db)?;
    let saved = api.put(
        &format!("/profile/emulation-saves/{id}"),
        &json!({ "label": label }),
        Options::default(),
    )?;
    serde_json::from_value(saved).map_err(|e| Error::Other(e.to_string()))
}

/// The file name, at most 240 units.
fn sanitize(name: &str) -> String {
    memcard::sanitize_file_name(name)
        .chars()
        .take(240)
        .collect()
}

/// The upload of one memory card save (PS1 / PS2): the exported `.mcs` /
/// `.psu`, named and labelled after the matched game.
pub fn memory_card_upload_input(
    db: &Db,
    console: Console,
    card: &str,
    folder_name: &str,
) -> Result<UploadInput, Error> {
    let emulator = emulator_for(db, console.platform())?;
    let record = records::get(db, console, card, folder_name);
    let (bytes, ext) = console
        .export(Path::new(card), folder_name)
        .ok_or_else(|| Error::Other(format!("Could not read save \"{folder_name}\"")))?;
    let title = record
        .as_ref()
        .and_then(|r| r.title.clone())
        .unwrap_or_else(|| folder_name.to_string());
    // the record's modified time, else its detected time, else now
    let last_modified = record
        .as_ref()
        .map(|r| {
            if r.modified_at != 0.0 {
                r.modified_at
            } else {
                r.detected_at
            }
        })
        .filter(|ms| *ms != 0.0)
        .unwrap_or_else(config::now_ms);
    Ok(UploadInput {
        platform: console.platform().to_string(),
        emulator,
        object_id: record
            .as_ref()
            .and_then(|r| r.object_id.clone())
            .filter(|o| !o.is_empty()),
        save_identity: folder_name.to_string(),
        file_name: format!("{}.{ext}", sanitize(&title)),
        label: title,
        local_last_modified_at: iso(last_modified),
        bytes,
        metadata: None,
    })
}

/// Uploads a save of any platform.
pub fn upload_save(
    api: &HydraApi,
    db: &Db,
    http: &reqwest::blocking::Client,
    platform: &str,
    card: &str,
    folder_name: &str,
) -> Result<CloudSave, Error> {
    let input = match Console::from_platform(platform) {
        Some(console) => memory_card_upload_input(db, console, card, folder_name)?,
        None if file_saves::is_file_platform(platform) => {
            file_saves::upload_input(db, &shop_lookup(api), platform, card, folder_name)?
        }
        None => {
            return Err(Error::Other(format!(
                "Could not find save \"{folder_name}\""
            )));
        }
    };
    upload(api, db, http, input)
}

/// The shop details of serials, as the file saves look them up (no
/// language).
pub fn shop_lookup(
    api: &HydraApi,
) -> impl Fn(&[String]) -> std::collections::HashMap<String, Value> + '_ {
    move |skus| import::fetch_shop_details_for_skus(api, skus, "", None)
}

/// A data.bin Dolphin exported ("Browse files").
pub fn upload_wii(
    api: &HydraApi,
    db: &Db,
    http: &reqwest::blocking::Client,
    data_bin: &Path,
    object_id: &str,
) -> Result<CloudSave, Error> {
    let input = file_saves::wii_upload_input(db, data_bin, object_id)?;
    upload(api, db, http, input)
}

pub fn list_local(api: &HydraApi, db: &Db, platform: &str) -> Vec<records::SaveRecord> {
    file_saves::list_local(db, &shop_lookup(api), platform)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BackupProgress {
    pub platform: String,
    pub card_file_path: String,
    pub processed: usize,
    pub uploaded: usize,
    pub failed: usize,
    pub total: usize,
    pub current_label: Option<String>,
}

/// "Back up all": every stored save of one card; a failed save is logged
/// and skipped. Answers (uploaded, total).
pub fn upload_card(
    api: &HydraApi,
    db: &Db,
    http: &reqwest::blocking::Client,
    console: Console,
    card: &str,
    emit: &mut dyn FnMut(&BackupProgress),
) -> (usize, usize) {
    let saves: Vec<records::SaveRecord> = db
        .values::<records::SaveRecord>(records::sublevel(console))
        .unwrap_or_default()
        .into_iter()
        .filter(|r| r.card_file_path == card)
        .collect();
    let mut progress = BackupProgress {
        platform: console.platform().to_string(),
        card_file_path: card.to_string(),
        total: saves.len(),
        ..Default::default()
    };
    for record in &saves {
        progress.current_label = Some(record.display_title().to_string());
        progress.processed = progress.uploaded + progress.failed;
        emit(&progress);
        match upload_save(api, db, http, console.platform(), card, &record.folder_name) {
            Ok(_) => progress.uploaded += 1,
            Err(e) => {
                progress.failed += 1;
                log::error!(
                    "Failed to back up emulation save {}: {e}",
                    record.folder_name
                );
            }
        }
    }
    progress.current_label = None;
    progress.processed = progress.uploaded + progress.failed;
    emit(&progress);
    (progress.uploaded, progress.total)
}

#[derive(Clone, Debug, PartialEq)]
pub struct RestoreTarget {
    pub card_file_path: String,
    pub card_label: String,
}

/// The emulator's cards (PS1 / PS2), or where a file save goes (its
/// metadata must be valid; Wii exports go under `downloads`).
pub fn restore_targets(
    db: &Db,
    platform: &str,
    metadata: Option<&Value>,
    downloads: &Path,
) -> Vec<RestoreTarget> {
    let config = config::get_emulator_config(db, platform_to_system(platform));
    let Some(executable) = config.executable() else {
        return Vec::new();
    };
    let Some(console) = Console::from_platform(platform) else {
        return file_saves::restore_targets(executable, platform, metadata, downloads);
    };
    memcard::memcard_files(console, Some(executable))
        .into_iter()
        .map(|p| RestoreTarget {
            card_label: p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            card_file_path: p.to_string_lossy().into_owned(),
        })
        .collect()
}

/// A card's format state; other platforms are "formatted".
pub fn inspect(platform: &str, card: &str) -> FormatState {
    match Console::from_platform(platform) {
        Some(console) => console.inspect(Path::new(card)),
        None => FormatState::Formatted,
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RestoreResult {
    pub ok: bool,
    pub error: Option<String>,
    /// "unformatted" or "manual-import-required"
    pub reason: Option<&'static str>,
    pub location: Option<String>,
}

/// What a restore needs besides the save's id.
pub struct RestoreRequest<'a> {
    pub platform: &'a str,
    pub save_id: &'a str,
    /// The save's game and label, to say what runs ([`transfers`]).
    pub object_id: Option<&'a str>,
    pub label: Option<&'a str>,
    pub target: &'a str,
    pub metadata: Option<&'a Value>,
    pub source_file_name: Option<&'a str>,
    pub downloads: &'a Path,
}

fn failed(error: impl Into<String>) -> RestoreResult {
    RestoreResult {
        error: Some(error.into()),
        ..Default::default()
    }
}

/// Downloads the save and writes it into the card, or (PSP / GameCube /
/// Wii) into one of the file save's restore targets.
pub fn restore(
    api: &HydraApi,
    db: &Db,
    http: &reqwest::blocking::Client,
    request: &RestoreRequest,
) -> RestoreResult {
    let RestoreRequest {
        platform,
        save_id,
        target,
        ..
    } = *request;
    let _running = RunningTransfer::new(Transfer {
        object_id: request.object_id.map(str::to_string),
        name: transfer_name(request.label, request.source_file_name.unwrap_or(save_id)),
        restores: true,
    });
    let Some(console) = Console::from_platform(platform) else {
        // the destination must be one of the targets, then the file save
        // is restored
        let allowed = restore_targets(db, platform, request.metadata, request.downloads)
            .iter()
            .any(|t| t.card_file_path == target);
        if !allowed {
            log::error!("Failed to restore emulation save: invalid destination {target}");
            return failed("Invalid emulator save restore destination");
        }
        let bytes = match download_bytes(api, db, http, save_id) {
            Ok(bytes) => bytes,
            Err(e) => {
                log::error!("Failed to restore emulation save: {e}");
                return failed(e.to_string());
            }
        };
        return file_saves::restore_bytes(
            platform,
            &bytes,
            Path::new(target),
            request.metadata,
            request.source_file_name,
        )
        .unwrap_or_else(|e| {
            log::error!("Failed to restore emulation save: {e}");
            failed(e)
        });
    };
    let bytes = match download_bytes(api, db, http, save_id) {
        Ok(bytes) => bytes,
        Err(e) => {
            log::error!("Failed to restore emulation save: {e}");
            return RestoreResult {
                error: Some(e.to_string()),
                ..Default::default()
            };
        }
    };
    let result = console.import(Path::new(target), &bytes);
    if !result.ok {
        log::error!(
            "Failed to restore emulation save {platform} {save_id} into {target} ({:?}): {:?}",
            result.reason,
            result.error
        );
    }
    RestoreResult {
        ok: result.ok,
        error: result.error,
        reason: result.reason,
        location: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_transfer_is_listed_while_it_runs() {
        let transfer = |name: &str, restores| Transfer {
            object_id: None,
            name: transfer_name(Some(" "), name),
            restores,
        };
        let (restore, upload) = (transfer("a.mcs", true), transfer("b.mcs", false));
        let first = RunningTransfer::new(restore.clone());
        let second = RunningTransfer::new(upload.clone());
        assert_eq!(transfers(), [restore, upload.clone()]);
        drop(first);
        assert_eq!(transfers(), [upload]);
        drop(second);
        assert!(transfers().is_empty());
        assert_eq!(
            transfer_name(Some("Before the boss"), "a"),
            "Before the boss"
        );
    }
}
