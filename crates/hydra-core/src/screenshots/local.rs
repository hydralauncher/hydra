//! A screenshot as Hydra stores it locally, and the helpers around it: its
//! owner, its game and its draft.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::preferences::normalize_description;

/// A screenshot taken in Hydra, as stored in the `screenshots` sublevel
/// (keyed by `clientId`). Fields Hydra doesn't know, such as ones the Electron
/// app adds later, survive in `extra`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LocalScreenshot {
    pub client_id: String,
    pub owner_id: Option<String>,
    pub shop: String,
    pub object_id: Option<String>,
    pub game_title: String,
    pub custom_game_title: Option<String>,
    pub path: String,
    pub captured_at: i64,
    pub width: u32,
    pub height: u32,
    /// local | queued | uploading | uploaded | failed | deleted
    pub state: String,
    pub is_spoiler: bool,
    /// PUBLIC | FRIENDS | PRIVATE
    pub visibility: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comments_enabled: Option<bool>,
    pub screenshot_id: Option<String>,
    /// PENDING | APPROVED | BLOCKED
    pub moderation_status: Option<String>,
    pub moderation_reason: Option<String>,
    pub upload_progress: Option<f64>,
    pub last_error: Option<String>,
    pub game_session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root_marker_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upload_quality: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upload_quality_fallback: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upload_client_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upload_attempts: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upload_game_waits: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upload_moderation_waits: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upload_capacity_waits: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upload_rate_limit_waits: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_upload_attempt_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uploaded_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_complete_screenshot_id: Option<String>,
    /// The text moderation: `{ title?, description? }`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_moderation: Option<Value>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

pub mod state {
    pub const LOCAL: &str = "local";
    pub const QUEUED: &str = "queued";
    pub const UPLOADING: &str = "uploading";
    pub const UPLOADED: &str = "uploaded";
    pub const FAILED: &str = "failed";
    pub const DELETED: &str = "deleted";
}

impl LocalScreenshot {
    /// Queued or uploading.
    pub fn is_active_upload(&self) -> bool {
        self.state == state::QUEUED || self.state == state::UPLOADING
    }

    /// Not uploaded nor deleted.
    pub fn is_pending(&self) -> bool {
        self.state != state::UPLOADED && self.state != state::DELETED
    }

    /// Uploaded, with a server id.
    pub fn is_published(&self) -> bool {
        self.state == state::UPLOADED
            && self
                .screenshot_id
                .as_deref()
                .is_some_and(|id| !id.is_empty())
    }

    pub fn matches_game(&self, shop: &str, object_id: &str) -> bool {
        self.shop == shop && self.object_id.as_deref() == Some(object_id)
    }

    /// A file Hydra still keeps for the game.
    pub fn is_file_for_game(&self, shop: &str, object_id: &str) -> bool {
        self.matches_game(shop, object_id)
            && matches!(
                self.state.as_str(),
                state::LOCAL | state::QUEUED | state::UPLOADING | state::FAILED | state::UPLOADED
            )
    }

    /// Not uploaded nor deleted.
    pub fn is_unpublished_file(&self) -> bool {
        self.state != state::UPLOADED && self.state != state::DELETED
    }

    /// Captured signed out, or by this user.
    pub fn is_visible_to(&self, owner_id: Option<&str>) -> bool {
        self.owner_id.is_none() || self.owner_id.as_deref() == owner_id
    }
}

/// The server ids of this user's uploaded (or deleted after upload)
/// screenshots of a game.
pub fn published_screenshot_ids(
    screenshots: &[LocalScreenshot],
    shop: &str,
    object_id: &str,
    owner_id: &str,
) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for screenshot in screenshots {
        let Some(id) = screenshot
            .screenshot_id
            .as_deref()
            .filter(|id| !id.is_empty())
        else {
            continue;
        };
        if screenshot.shop == shop
            && screenshot.object_id.as_deref() == Some(object_id)
            && screenshot.owner_id.as_deref() == Some(owner_id)
            && (screenshot.state == state::UPLOADED || screenshot.state == state::DELETED)
            && !ids.iter().any(|existing| existing == id)
        {
            ids.push(id.to_string());
        }
    }
    ids
}

/// Back-fills a missing objectId when exactly one library game of the same
/// shop has the screenshot's title.
pub fn find_game_object_id(screenshot: &LocalScreenshot, games: &[Value]) -> Option<String> {
    if screenshot.object_id.is_some() {
        return None;
    }
    let matches: Vec<&str> = games
        .iter()
        .filter(|game| game.get("isDeleted").and_then(Value::as_bool) != Some(true))
        .filter(|game| game.get("shop").and_then(Value::as_str) == Some(screenshot.shop.as_str()))
        .filter(|game| {
            game.get("title").and_then(Value::as_str) == Some(screenshot.game_title.as_str())
        })
        .filter_map(|game| game.get("objectId").and_then(Value::as_str))
        .collect();
    (matches.len() == 1).then(|| matches[0].to_string())
}

/// The upload options, or a draft of them (every field optional in a draft;
/// `custom_game_title` / `description` use Some(None) for null).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Draft {
    pub is_spoiler: Option<bool>,
    pub visibility: Option<String>,
    pub comments_enabled: Option<bool>,
    pub custom_game_title: Option<Option<String>>,
    pub description: Option<Option<String>>,
}

/// Applies a draft: drafts only change local or failed screenshots; the
/// custom title only for custom games.
pub fn apply_draft(current: &mut LocalScreenshot, draft: &Draft) -> bool {
    if current.state != state::LOCAL && current.state != state::FAILED {
        return false;
    }
    if let Some(value) = draft.is_spoiler {
        current.is_spoiler = value;
    }
    if let Some(value) = &draft.visibility {
        current.visibility = value.clone();
    }
    if let Some(value) = draft.comments_enabled {
        current.comments_enabled = Some(value);
    }
    if let Some(value) = &draft.custom_game_title {
        if current.shop == "custom" {
            current.custom_game_title = value
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_string);
        }
    }
    if let Some(value) = &draft.description {
        current.description = normalize_description(value.as_deref());
    }
    true
}
