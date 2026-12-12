//! The screens that show uploaded screenshots: the API model, the paths,
//! the feed write ledger, the spoiler paging, the capture-day groups, the
//! image refresh cooldown, the settings form and the profile tab total.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value, json};

use super::preferences::normalize_description;

pub const PAGE_SIZE: usize = 24;
pub const COMMENTS_PAGE_SIZE: usize = 20;
pub const COMMENT_MAX_LENGTH: usize = 500;
pub const COMMENT_HTML_MAX_LENGTH: usize = 5000;
pub const REPORT_DESCRIPTION_MAX_LENGTH: usize = 255;

/// The reasons a screenshot report can give.
pub const REPORT_REASONS: [&str; 7] = [
    "hate",
    "sexual_content",
    "violence",
    "spam",
    "not_game_screenshot",
    "personal_information",
    "other",
];

/// The reasons a comment report can give.
pub const COMMENT_REPORT_REASONS: [&str; 6] = [
    "hate",
    "sexual_content",
    "violence",
    "spam",
    "personal_information",
    "other",
];

/// Numbers the API sends as epoch milliseconds (an ISO string is accepted too).
fn millis<'de, D: Deserializer<'de>>(deserializer: D) -> Result<i64, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(match value {
        Value::Number(n) => n.as_f64().map(|f| f as i64).unwrap_or_default(),
        Value::String(s) => crate::library::parse_iso_millis(&s).unwrap_or_default(),
        _ => 0,
    })
}

/// A screenshot's owner or a comment's author.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Author {
    pub id: String,
    pub display_name: String,
    pub profile_image_url: Option<String>,
    pub background_image_url: Option<String>,
}

/// An uploaded screenshot, as the API sends it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Screenshot {
    pub id: String,
    pub owner: Author,
    pub image_url: Option<String>,
    pub thumbnail_url: Option<String>,
    pub thumb_hash: Option<String>,
    pub width: f64,
    pub height: f64,
    #[serde(deserialize_with = "millis")]
    pub captured_at: i64,
    #[serde(deserialize_with = "millis")]
    pub created_at: i64,
    pub shop: String,
    pub object_id: Option<String>,
    pub is_custom_game: bool,
    pub game_title: Option<String>,
    pub game_icon_url: Option<String>,
    pub is_spoiler: bool,
    pub is_sensitive: Option<bool>,
    pub description: Option<String>,
    pub description_moderation_status: Option<String>,
    pub like_count: i64,
    pub comment_count: i64,
    pub liked_by_me: bool,
    pub comments_enabled: bool,
    pub can_comment: bool,
    pub visibility: Option<String>,
    pub moderation_status: Option<String>,
    pub moderation_reason: Option<String>,
}

impl Screenshot {
    pub fn from_value(value: &Value) -> Option<Screenshot> {
        let screenshot: Screenshot = serde_json::from_value(value.clone()).ok()?;
        (!screenshot.id.is_empty()).then_some(screenshot)
    }

    /// Approved, or without a moderation status.
    pub fn is_approved(&self) -> bool {
        self.moderation_status
            .as_deref()
            .is_none_or(|status| status.is_empty() || status == "APPROVED")
    }

    /// The game page link (not for custom games or screenshots without a game).
    pub fn links_to_game(&self) -> bool {
        !self.is_custom_game && self.object_id.as_deref().is_some_and(|id| !id.is_empty())
    }
}

/// A page of screenshots, from a profile or a game.
#[derive(Clone, Debug, Default)]
pub struct Page {
    pub items: Vec<Screenshot>,
    pub next_cursor: Option<String>,
    pub total: Option<i64>,
    /// "FRIENDS_ONLY" | "PRIVATE"
    pub hidden_reason: Option<String>,
}

impl Page {
    pub fn retain_loaded(&mut self, items: &[Screenshot], cursor: &Option<String>) {
        if self.next_cursor.is_none() {
            return;
        }
        let overlaps = self
            .items
            .last()
            .is_some_and(|last| items.iter().any(|item| item.id == last.id));
        merge_pages(&mut self.items, items, |item| item.id.as_str());
        if overlaps {
            self.next_cursor.clone_from(cursor);
        }
    }

    pub fn from_value(value: &Value) -> Page {
        Page {
            items: value
                .get("items")
                .and_then(Value::as_array)
                .map(|items| items.iter().filter_map(Screenshot::from_value).collect())
                .unwrap_or_default(),
            next_cursor: value
                .get("nextCursor")
                .and_then(Value::as_str)
                .filter(|c| !c.is_empty())
                .map(str::to_string),
            total: value.get("total").and_then(Value::as_f64).map(|t| t as i64),
            hidden_reason: value
                .get("hiddenReason")
                .and_then(Value::as_str)
                .filter(|r| !r.is_empty())
                .map(str::to_string),
        }
    }
}

/// A game in a profile's screenshot game filter, with its count.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GameFilterItem {
    pub shop: String,
    pub object_id: Option<String>,
    pub title: Option<String>,
    pub icon_url: Option<String>,
    pub count: i64,
}

impl GameFilterItem {
    pub fn list_from_value(value: &Value) -> Vec<GameFilterItem> {
        value
            .get("items")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| serde_json::from_value(item.clone()).ok())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The filter value: `shop:objectId`, or "custom" for every custom game.
    pub fn filter_value(&self) -> String {
        if self.shop == "custom" {
            "custom".into()
        } else {
            format!(
                "{}:{}",
                self.shop,
                self.object_id.as_deref().unwrap_or("null")
            )
        }
    }
}

pub const ALL_GAMES_FILTER: &str = "all";

/// Which game filter entries also name their store
/// (game_filter_option_with_store instead of game_filter_option): another
/// game in the list has the same title. Never for custom games.
pub fn game_filter_store_suffixes(titles: &[(String, bool)]) -> Vec<bool> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for (title, _) in titles {
        *counts.entry(title.as_str()).or_default() += 1;
    }
    titles
        .iter()
        .map(|(title, custom)| !custom && counts.get(title.as_str()).copied().unwrap_or(0) >= 2)
        .collect()
}

// ---- paths -----------------------------------------------------------------

/// Percent-encodes a path segment like JavaScript's encodeURIComponent.
pub fn encode_component(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

pub type Query = Vec<(&'static str, String)>;

/// The query pairs that have a value; empty strings are left out too.
fn query(pairs: &[(&'static str, Option<String>)]) -> Query {
    pairs
        .iter()
        .filter_map(|(key, value)| {
            value
                .as_ref()
                .filter(|v| !v.is_empty())
                .map(|v| (*key, v.clone()))
        })
        .collect()
}

fn user_screenshots_base(user_id: &str) -> String {
    format!("/users/{}/screenshots", encode_component(user_id))
}

/// A user's screenshots, of one game when `shop` is set (custom games by
/// shop only).
pub fn user_screenshots_path(
    user_id: &str,
    cursor: Option<&str>,
    take: usize,
    sort: &str,
    shop: Option<&str>,
    object_id: Option<&str>,
) -> (String, Query) {
    (
        user_screenshots_base(user_id),
        query(&[
            ("take", Some(take.to_string())),
            ("cursor", cursor.map(str::to_string)),
            ("sort", Some(sort.to_string())),
            ("shop", shop.map(str::to_string)),
            (
                "objectId",
                if shop == Some("custom") {
                    None
                } else {
                    object_id.map(str::to_string)
                },
            ),
        ]),
    )
}

/// The signed-in user's screenshots of a game.
pub fn profile_game_screenshots_path(shop: &str, object_id: &str) -> (String, Query) {
    (
        "/profile/screenshots".into(),
        query(&[
            ("shop", Some(shop.to_string())),
            ("objectId", Some(object_id.to_string())),
        ]),
    )
}

pub fn user_screenshot_games_path(user_id: &str) -> String {
    format!("{}/games", user_screenshots_base(user_id))
}

pub fn user_screenshot_path(user_id: &str, screenshot_id: &str) -> String {
    format!(
        "{}/{}",
        user_screenshots_base(user_id),
        encode_component(screenshot_id)
    )
}

pub fn like_path(user_id: &str, screenshot_id: &str) -> String {
    format!("{}/like", user_screenshot_path(user_id, screenshot_id))
}

pub fn report_path(user_id: &str, screenshot_id: &str) -> String {
    format!("{}/report", user_screenshot_path(user_id, screenshot_id))
}

/// A screenshot's comments (sort is sent only for "top").
pub fn comments_path(
    user_id: &str,
    screenshot_id: &str,
    cursor: Option<&str>,
    take: Option<usize>,
    sort: Option<&str>,
) -> (String, Query) {
    (
        format!("{}/comments", user_screenshot_path(user_id, screenshot_id)),
        query(&[
            ("take", take.map(|t| t.to_string())),
            ("cursor", cursor.map(str::to_string)),
            ("sort", sort.filter(|s| *s == "top").map(str::to_string)),
        ]),
    )
}

pub fn comment_path(user_id: &str, screenshot_id: &str, comment_id: &str) -> String {
    format!(
        "{}/comments/{}",
        user_screenshot_path(user_id, screenshot_id),
        encode_component(comment_id)
    )
}

pub fn comment_vote_path(
    user_id: &str,
    screenshot_id: &str,
    comment_id: &str,
    vote: &str,
) -> String {
    format!(
        "{}/{}",
        comment_path(user_id, screenshot_id, comment_id),
        if vote == "UPVOTE" {
            "upvote"
        } else {
            "downvote"
        }
    )
}

pub fn comment_report_path(user_id: &str, screenshot_id: &str, comment_id: &str) -> String {
    format!(
        "{}/report",
        comment_path(user_id, screenshot_id, comment_id)
    )
}

/// Everyone's screenshots of a game.
pub fn game_screenshots_path(
    shop: &str,
    object_id: &str,
    cursor: Option<&str>,
    take: usize,
    sort: &str,
) -> (String, Query) {
    (
        format!(
            "/games/{}/{}/screenshots",
            encode_component(shop),
            encode_component(object_id)
        ),
        query(&[
            ("take", Some(take.to_string())),
            ("cursor", cursor.map(str::to_string)),
            ("sort", Some(sort.to_string())),
        ]),
    )
}

/// One of the signed-in user's screenshots.
pub fn profile_screenshot_path(screenshot_id: &str) -> String {
    format!("/profile/screenshots/{}", encode_component(screenshot_id))
}

/// "recent" or "top".
pub fn is_sort(value: &str) -> bool {
    value == "recent" || value == "top"
}

/// The screenshot error codes the screens look for.
pub const API_ERROR_CODES: [&str; 13] = [
    "screenshots/not-found",
    "screenshots/private",
    "screenshots/comment-not-found",
    "screenshots/comments-disabled",
    "screenshots/comment-not-allowed",
    "screenshots/comment-rate-limited",
    "screenshots/report-rate-limited",
    "screenshots/already-reported",
    "screenshots/cannot-report-own",
    "screenshots/game-deletion-rate-limited",
    "screenshots/comment-rate-limit-unavailable",
    "screenshots/text-change-rate-limit-unavailable",
    "screenshots/moderation-in-progress",
];

/// The first known code the error message contains.
pub fn api_error_code(message: &str) -> Option<&'static str> {
    API_ERROR_CODES
        .iter()
        .find(|code| message.contains(*code))
        .copied()
}

/// Why the viewer can't see a screenshot: "private" | "unavailable".
pub fn failure_for(code: Option<&str>) -> Option<&'static str> {
    match code {
        Some("screenshots/private") => Some("private"),
        Some("screenshots/not-found") => Some("unavailable"),
        _ => None,
    }
}

// ---- edits -------------------------------------------------------------------

/// A partial [`Screenshot`]. `Some(None)` clears a nullable field.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Patch {
    pub like_count: Option<i64>,
    pub liked_by_me: Option<bool>,
    pub comment_count: Option<i64>,
    pub image_url: Option<Option<String>>,
    pub thumbnail_url: Option<Option<String>>,
    pub visibility: Option<Option<String>>,
    pub is_spoiler: Option<bool>,
    pub comments_enabled: Option<bool>,
    pub can_comment: Option<bool>,
    pub game_title: Option<Option<String>>,
    pub description: Option<Option<String>>,
    pub description_moderation_status: Option<Option<String>>,
}

impl Patch {
    pub fn apply(&self, s: &mut Screenshot) {
        if let Some(v) = self.like_count {
            s.like_count = v;
        }
        if let Some(v) = self.liked_by_me {
            s.liked_by_me = v;
        }
        if let Some(v) = self.comment_count {
            s.comment_count = v;
        }
        if let Some(v) = &self.image_url {
            s.image_url = v.clone();
        }
        if let Some(v) = &self.thumbnail_url {
            s.thumbnail_url = v.clone();
        }
        if let Some(v) = &self.visibility {
            s.visibility = v.clone();
        }
        if let Some(v) = self.is_spoiler {
            s.is_spoiler = v;
        }
        if let Some(v) = self.comments_enabled {
            s.comments_enabled = v;
        }
        if let Some(v) = self.can_comment {
            s.can_comment = v;
        }
        if let Some(v) = &self.game_title {
            s.game_title = v.clone();
        }
        if let Some(v) = &self.description {
            s.description = v.clone();
        }
        if let Some(v) = &self.description_moderation_status {
            s.description_moderation_status = v.clone();
        }
    }
}

/// A plain patch, or a relative one (only the comment count moves
/// relatively).
#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    Patch(Patch),
    /// Moves the comment count by a delta, never below 0.
    CommentDelta(i64),
}

impl Edit {
    pub fn is_relative(&self) -> bool {
        matches!(self, Edit::CommentDelta(_))
    }

    pub fn apply(&self, s: &mut Screenshot) {
        match self {
            Edit::Patch(patch) => patch.apply(s),
            Edit::CommentDelta(delta) => s.comment_count = (s.comment_count + delta).max(0),
        }
    }
}

/// The patch that toggles the viewer's like.
pub fn toggled_like(s: &Screenshot) -> Patch {
    let liked_by_me = !s.liked_by_me;
    Patch {
        liked_by_me: Some(liked_by_me),
        like_count: Some((s.like_count + if liked_by_me { 1 } else { -1 }).max(0)),
        ..Patch::default()
    }
}

/// The body of PATCH /profile/screenshots/:id. `Some(None)` sends null.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UpdateRequest {
    pub visibility: Option<String>,
    pub comments_enabled: Option<bool>,
    pub is_spoiler: Option<bool>,
    pub custom_game_title: Option<Option<String>>,
    pub description: Option<Option<String>>,
}

impl UpdateRequest {
    pub fn is_empty(&self) -> bool {
        *self == UpdateRequest::default()
    }

    pub fn to_json(&self) -> Value {
        let mut body = Map::new();
        if let Some(v) = &self.visibility {
            body.insert("visibility".into(), json!(v));
        }
        if let Some(v) = self.comments_enabled {
            body.insert("commentsEnabled".into(), json!(v));
        }
        if let Some(v) = self.is_spoiler {
            body.insert("isSpoiler".into(), json!(v));
        }
        if let Some(v) = &self.custom_game_title {
            body.insert("customGameTitle".into(), json!(v));
        }
        if let Some(v) = &self.description {
            body.insert("description".into(), json!(v));
        }
        Value::Object(body)
    }
}

/// The fields an update changed, from the response when there is one, else
/// from the request (optimistic) or the screenshot before it (rollback).
pub fn edited_fields(update: &UpdateRequest, response: Option<&Screenshot>) -> Patch {
    let mut patch = Patch::default();
    if update.visibility.is_some() {
        patch.visibility = Some(match response {
            Some(r) => r.visibility.clone(),
            None => update.visibility.clone(),
        });
    }
    if update.is_spoiler.is_some() {
        patch.is_spoiler =
            Some(response.map_or(update.is_spoiler.unwrap_or_default(), |r| r.is_spoiler));
    }
    if update.comments_enabled.is_some() {
        patch.comments_enabled = Some(
            response.map_or(update.comments_enabled.unwrap_or_default(), |r| {
                r.comments_enabled
            }),
        );
        if let Some(r) = response {
            patch.can_comment = Some(r.can_comment);
        }
    }
    if let Some(title) = &update.custom_game_title {
        patch.game_title = Some(match response {
            Some(r) => r.game_title.clone(),
            None => title.clone(),
        });
    }
    if let Some(description) = &update.description {
        patch.description = Some(match response {
            Some(r) => r.description.clone(),
            None => description.clone(),
        });
        if let Some(r) = response {
            patch.description_moderation_status = Some(r.description_moderation_status.clone());
        }
    }
    patch
}

/// The values of a screenshot's settings form.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub visibility: String,
    pub is_spoiler: bool,
    pub comments_enabled: bool,
    pub custom_game_title: String,
    pub description: String,
}

/// The settings form's values for a screenshot.
pub fn read_settings(s: &Screenshot) -> Settings {
    Settings {
        visibility: s.visibility.clone().unwrap_or_else(|| "PUBLIC".into()),
        is_spoiler: s.is_spoiler,
        comments_enabled: s.comments_enabled,
        custom_game_title: if s.is_custom_game {
            s.game_title.clone().unwrap_or_default()
        } else {
            String::new()
        },
        description: s.description.clone().unwrap_or_default(),
    }
}

/// The update for the fields the form changed.
pub fn settings_update(s: &Screenshot, values: &Settings) -> UpdateRequest {
    let current = read_settings(s);
    let mut update = UpdateRequest::default();
    if values.visibility != current.visibility {
        update.visibility = Some(values.visibility.clone());
    }
    if values.is_spoiler != current.is_spoiler {
        update.is_spoiler = Some(values.is_spoiler);
    }
    if values.comments_enabled != current.comments_enabled {
        update.comments_enabled = Some(values.comments_enabled);
    }
    let title = values.custom_game_title.trim();
    if s.is_custom_game && title != current.custom_game_title {
        update.custom_game_title = Some((!title.is_empty()).then(|| title.to_string()));
    }
    let description = normalize_description(Some(&values.description));
    if description != normalize_description(Some(&current.description)) {
        update.description = Some(description);
    }
    update
}

/// The report body: the reason, and the trimmed description when there is
/// one.
pub fn normalize_report(reason: &str, description: Option<&str>) -> Value {
    let mut body = Map::new();
    body.insert("reason".into(), json!(reason));
    if let Some(d) = description.map(str::trim).filter(|d| !d.is_empty()) {
        body.insert("description".into(), json!(d));
    }
    Value::Object(body)
}

/// Appends the next page's items that aren't loaded yet.
pub fn merge_pages<T: Clone>(current: &mut Vec<T>, next: &[T], id: impl Fn(&T) -> &str) {
    let known: HashSet<String> = current.iter().map(|item| id(item).to_string()).collect();
    current.extend(
        next.iter()
            .filter(|item| !known.contains(id(item)))
            .cloned(),
    );
}

// ---- the feed ledger -----------------------------------------------------------

/// One write the ledger replays over pages that were in flight.
#[derive(Clone, Debug, PartialEq)]
pub struct FeedWrite {
    pub version: u64,
    pub screenshot_id: String,
    /// None: removed
    pub edit: Option<Edit>,
}

/// A page with the writes made since its read started applied.
#[derive(Clone, Debug, Default)]
pub struct MergedPage {
    pub items: Vec<Screenshot>,
    pub net_count_delta: i64,
    pub has_later_writes: bool,
    pub recount_ids: HashSet<String>,
}

pub fn apply_feed_writes(
    items: Vec<Screenshot>,
    writes: &[FeedWrite],
    since_version: u64,
) -> MergedPage {
    let mut merged = MergedPage {
        items,
        ..MergedPage::default()
    };
    for write in writes {
        if write.version <= since_version {
            continue;
        }
        merged.has_later_writes = true;
        match &write.edit {
            None => {
                let before = merged.items.len();
                merged.items.retain(|item| item.id != write.screenshot_id);
                merged.net_count_delta -= (before - merged.items.len()) as i64;
            }
            Some(edit) if edit.is_relative() => {
                if merged
                    .items
                    .iter()
                    .any(|item| item.id == write.screenshot_id)
                {
                    merged.recount_ids.insert(write.screenshot_id.clone());
                }
            }
            Some(edit) => {
                for item in merged
                    .items
                    .iter_mut()
                    .filter(|i| i.id == write.screenshot_id)
                {
                    edit.apply(item);
                }
            }
        }
    }
    merged
}

/// A page read in flight.
#[derive(Clone, Copy, Debug)]
pub struct FeedRead {
    pub epoch: u64,
    pub since_version: u64,
    /// When the read started, in any monotonic ms.
    pub started_at: f64,
}

/// Writes made while pages are in flight are replayed over those pages, so
/// an older response never undoes a newer like/edit.
#[derive(Default)]
pub struct FeedLedger {
    epoch: u64,
    write_version: u64,
    pending_reads: usize,
    writes: Vec<FeedWrite>,
    fetched_at: HashMap<String, f64>,
    last_relative_write: HashMap<String, u64>,
}

impl FeedLedger {
    pub fn has_pending_reads(&self) -> bool {
        self.pending_reads > 0
    }

    pub fn write_version(&self) -> u64 {
        self.write_version
    }

    pub fn begin_read(&mut self, now: f64) -> FeedRead {
        self.pending_reads += 1;
        FeedRead {
            epoch: self.epoch,
            since_version: self.write_version,
            started_at: now,
        }
    }

    pub fn end_read(&mut self, read: &FeedRead) {
        if read.epoch != self.epoch {
            return;
        }
        self.pending_reads = self.pending_reads.saturating_sub(1);
        if self.pending_reads == 0 {
            self.writes.clear();
        }
    }

    /// The page with the later writes applied; `recount_ids` lists the
    /// items whose comment count moved relatively meanwhile.
    pub fn accept_page(&mut self, items: Vec<Screenshot>, read: &FeedRead) -> MergedPage {
        let merged = apply_feed_writes(items, &self.writes, read.since_version);
        for item in &merged.items {
            self.fetched_at.insert(item.id.clone(), read.started_at);
        }
        merged
    }

    pub fn record_write(&mut self, screenshot_id: &str, edit: Option<&Edit>) {
        self.write_version += 1;
        match edit {
            None => {
                self.fetched_at.remove(screenshot_id);
            }
            Some(edit) if edit.is_relative() => {
                self.last_relative_write
                    .insert(screenshot_id.to_string(), self.write_version);
            }
            Some(_) => {}
        }
        if self.pending_reads == 0 {
            return;
        }
        self.writes.push(FeedWrite {
            version: self.write_version,
            screenshot_id: screenshot_id.to_string(),
            edit: edit.cloned(),
        });
    }

    /// Whether a fresh count fetched since `started_version` is stale (a
    /// relative write happened meanwhile, so fetch again).
    pub fn recount_is_stale(&self, screenshot_id: &str, started_version: u64) -> bool {
        self.last_relative_write
            .get(screenshot_id)
            .is_some_and(|version| *version > started_version)
    }

    pub fn fetched_at(&self, screenshot_id: &str) -> Option<f64> {
        self.fetched_at.get(screenshot_id).copied()
    }

    pub fn cancel_reads(&mut self) {
        self.epoch += 1;
        self.pending_reads = 0;
        self.writes.clear();
    }

    pub fn reset(&mut self) {
        self.cancel_reads();
        self.fetched_at.clear();
        self.last_relative_write.clear();
    }
}

// ---- image refresh -------------------------------------------------------------

pub const IMAGE_REFRESH_COOLDOWN_MS: i64 = 30_000;

/// One image refresh per screenshot at a time, and none within the cooldown
/// of the last start.
#[derive(Default)]
pub struct ImageRefresher {
    in_flight: HashSet<String>,
    last_started_at: HashMap<String, i64>,
}

impl ImageRefresher {
    /// Whether to start a refresh now (marks it started).
    pub fn start(&mut self, screenshot_id: &str, now: i64) -> bool {
        if self.in_flight.contains(screenshot_id) {
            return false;
        }
        if self
            .last_started_at
            .get(screenshot_id)
            .is_some_and(|at| now - at < IMAGE_REFRESH_COOLDOWN_MS)
        {
            return false;
        }
        self.last_started_at.insert(screenshot_id.to_string(), now);
        self.in_flight.insert(screenshot_id.to_string());
        true
    }

    pub fn finish(&mut self, screenshot_id: &str) {
        self.in_flight.remove(screenshot_id);
    }
}

// ---- spoiler paging --------------------------------------------------------------

/// With spoilers hidden, pages load on their own until this many
/// screenshots are visible.
pub const MIN_VISIBLE_WHEN_FILTERED: usize = 12;
/// With spoilers hidden, auto-loading pauses after this many pages in a row
/// added nothing visible.
pub const MAX_HIDDEN_PAGES_PER_REQUEST: usize = 5;

/// The auto-loading of pages while spoilers are hidden.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SpoilerPaging {
    pub loaded_count: usize,
    pub visible_count: usize,
    pub hidden_page_streak: usize,
}

impl SpoilerPaging {
    /// The state after the loaded or visible counts changed.
    pub fn track(self, loaded_count: usize, visible_count: usize) -> SpoilerPaging {
        if loaded_count < self.loaded_count {
            return SpoilerPaging {
                loaded_count,
                visible_count,
                hidden_page_streak: 0,
            };
        }
        if loaded_count == self.loaded_count {
            return SpoilerPaging {
                visible_count,
                ..self
            };
        }
        SpoilerPaging {
            loaded_count,
            visible_count,
            hidden_page_streak: if visible_count > self.visible_count {
                0
            } else {
                self.hidden_page_streak + 1
            },
        }
    }

    /// Starts auto-loading again after a pause.
    pub fn resume(self) -> SpoilerPaging {
        SpoilerPaging {
            hidden_page_streak: 0,
            ..self
        }
    }

    pub fn is_paused(&self, hide_spoilers: bool, can_load_more: bool) -> bool {
        hide_spoilers && can_load_more && self.hidden_page_streak >= MAX_HIDDEN_PAGES_PER_REQUEST
    }

    /// Whether to load the next page on its own.
    pub fn should_auto_load(&self, hide_spoilers: bool, can_load_more: bool) -> bool {
        if !hide_spoilers || !can_load_more || self.is_paused(hide_spoilers, can_load_more) {
            return false;
        }
        self.visible_count < MIN_VISIBLE_WHEN_FILTERED || self.hidden_page_streak > 0
    }
}

// ---- capture days ---------------------------------------------------------------

/// Local midnight of the capture day, in epoch ms.
pub fn capture_day_start(timestamp_ms: i64) -> i64 {
    use chrono::{Local, TimeZone};
    let Some(date) = Local.timestamp_millis_opt(timestamp_ms).single() else {
        return timestamp_ms;
    };
    date.date_naive()
        .and_hms_opt(0, 0, 0)
        .and_then(|midnight| Local.from_local_datetime(&midnight).earliest())
        .map(|midnight| midnight.timestamp_millis())
        .unwrap_or(timestamp_ms)
}

/// Newest first, one group per local day, in order. Returns (day start,
/// indexes into `captured_at`).
pub fn group_by_capture_day(captured_at: &[i64]) -> Vec<(i64, Vec<usize>)> {
    let mut order: Vec<usize> = (0..captured_at.len()).collect();
    order.sort_by(|a, b| captured_at[*b].cmp(&captured_at[*a]));
    let mut groups: Vec<(i64, Vec<usize>)> = Vec::new();
    let mut index: HashMap<i64, usize> = HashMap::new();
    for i in order {
        let day = capture_day_start(captured_at[i]);
        match index.get(&day) {
            Some(&g) => groups[g].1.push(i),
            None => {
                index.insert(day, groups.len());
                groups.push((day, vec![i]));
            }
        }
    }
    groups
}

// ---- the profile tab total -------------------------------------------------------

/// A change to the profile tab's screenshot total.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TotalUpdate {
    Server { total: i64, is_filtered: bool },
    Removed,
}

/// The new total: the server's unless filtered, one less after a removal.
pub fn apply_total_update(current: i64, update: TotalUpdate) -> i64 {
    match update {
        TotalUpdate::Removed => (current - 1).max(0),
        TotalUpdate::Server { total, is_filtered } => {
            if is_filtered {
                current
            } else {
                total
            }
        }
    }
}

// ---- notifications --------------------------------------------------------------

/// Where a screenshot notification leads: the owner's profile, on the
/// screenshots tab, with the screenshot open.
pub fn notification_target(profile_target: &str, variables: &Map<String, Value>) -> String {
    let (pathname, query) = profile_target
        .split_once('?')
        .unwrap_or((profile_target, ""));
    let mut params: Vec<(String, String)> = query
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (k.to_string(), v.to_string())
        })
        .collect();
    let owner_id = variables
        .get("ownerId")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| {
            params
                .iter()
                .find(|(k, _)| k == "userId")
                .map(|(_, v)| v.clone())
        });
    let profile_path = match owner_id {
        Some(owner) if !pathname.starts_with("/profile/") => {
            format!("/profile/{}", encode_component(&owner))
        }
        _ => pathname.to_string(),
    };
    params.retain(|(k, _)| k != "userId");
    set_param(&mut params, "tab", "screenshots");
    if let Some(id) = variables.get("screenshotId").and_then(Value::as_str) {
        set_param(&mut params, "screenshot", &encode_component(id));
    }
    let query: Vec<String> = params.iter().map(|(k, v)| format!("{k}={v}")).collect();
    format!("{profile_path}?{}", query.join("&"))
}

fn set_param(params: &mut Vec<(String, String)>, key: &str, value: &str) {
    match params.iter_mut().find(|(k, _)| k == key) {
        Some(entry) => entry.1 = value.to_string(),
        None => params.push((key.to_string(), value.to_string())),
    }
}
