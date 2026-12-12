//! The souvenir upload queue as the UI sees it: the banner's message, the
//! error explanations, the counts per owner and the retry reset. The queue
//! records are JSON values in the `pending-grouped-achievement-souvenirs`
//! sublevel.

use serde_json::Value;

/// How many of an owner's souvenirs wait or failed, and their error codes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncStatus {
    pub pending: u32,
    pub failed: u32,
    pub error_codes: Vec<String>,
}

impl SyncStatus {
    pub fn total(&self) -> u32 {
        self.pending + self.failed
    }
}

/// Terminal records count as failed, pending and paused ones as pending;
/// error codes deduplicated in first-seen order.
pub fn status_for_owner(souvenirs: &[Value], owner: &str) -> SyncStatus {
    let mut status = SyncStatus::default();
    for souvenir in souvenirs {
        if souvenir.get("ownerId").and_then(Value::as_str) != Some(owner) {
            continue;
        }
        if souvenir.get("status").and_then(Value::as_str) == Some("terminal") {
            status.failed += 1;
        } else {
            status.pending += 1;
        }
        if let Some(code) = souvenir
            .get("lastErrorCode")
            .and_then(Value::as_str)
            .filter(|c| !c.is_empty())
            && !status.error_codes.iter().any(|c| c == code)
        {
            status.error_codes.push(code.to_string());
        }
    }
    status
}

/// The explanation of an error code (settings namespace).
fn error_translation_key(code: &str) -> Option<&'static str> {
    Some(match code {
        "achievements/souvenir-not-found" | "game/not-found" => "souvenir_sync_error_game_missing",
        "subscription/active-subscription-required" => "souvenir_sync_error_subscription_required",
        "reservation_not_found" | "achievements/souvenir-upload-expired" => {
            "souvenir_sync_error_reservation_not_found"
        }
        "reservation_mismatch" => "souvenir_sync_error_reservation_mismatch",
        "image_key_in_use" => "souvenir_sync_error_image_key_in_use",
        "achievement_not_found" => "souvenir_sync_error_achievement_not_found",
        "achievement_already_assigned" => "souvenir_sync_error_achievement_already_assigned",
        "souvenir_payload_mismatch" => "souvenir_sync_error_payload_mismatch",
        "concurrent_update" => "souvenir_sync_error_concurrent_update",
        "achievements/souvenir-upload-deleted" => "souvenir_sync_error_upload_deleted",
        "achievements/souvenir-upload-length-mismatch" => {
            "souvenir_sync_error_upload_length_mismatch"
        }
        "achievements/souvenir-upload-incomplete" => "souvenir_sync_error_upload_incomplete",
        "achievements/souvenir-limit-reached" => "souvenir_sync_error_limit_reached",
        _ => return None,
    })
}

/// The explanations of the error codes, deduplicated.
pub fn error_translation_keys(codes: &[String]) -> Vec<&'static str> {
    let mut keys = Vec::new();
    for code in codes {
        if let Some(key) = error_translation_key(code)
            && !keys.contains(&key)
        {
            keys.push(key);
        }
    }
    keys
}

/// The banner's title and message (keys in the settings namespace).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncMessage {
    pub title_key: &'static str,
    pub key: &'static str,
    /// the `count` the message is formatted with (None: no count)
    pub count: Option<u32>,
}

/// A paused queue for a missing subscription wins; one known failure gets
/// its own explanation, several a summary.
pub fn message(status: &SyncStatus) -> SyncMessage {
    let keys = error_translation_keys(&status.error_codes);
    if status.pending > 0 && keys.contains(&"souvenir_sync_error_subscription_required") {
        return SyncMessage {
            title_key: "souvenir_sync_paused_title",
            key: "souvenir_sync_error_subscription_required",
            count: None,
        };
    }
    SyncMessage {
        title_key: "souvenir_sync_status_title",
        key: if keys.len() == 1 {
            keys[0]
        } else {
            "souvenir_sync_issues"
        },
        count: Some(status.total()),
    }
}

/// The retry's reset of one record: pending again (paused ones only when
/// the subscription is back), the retry clock cleared. Returns whether the
/// record was queued for the retry.
pub fn prepare_for_retry(souvenir: &mut Value, owner: &str, can_resume_subscription: bool) -> bool {
    if souvenir.get("ownerId").and_then(Value::as_str) != Some(owner) {
        return false;
    }
    let status = souvenir
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("pending")
        .to_string();
    if status == "terminal" || (status == "paused" && !can_resume_subscription) {
        return false;
    }
    if let Some(object) = souvenir.as_object_mut() {
        object.insert("status".into(), Value::from("pending"));
        object.remove("pausedSubscriptionExpiresAt");
        object.remove("lastAttemptAt");
    }
    true
}
