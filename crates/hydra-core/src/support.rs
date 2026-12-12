//! Hydra Support on Chatwoot. The chat window draws the conversation
//! itself and talks to the support website inbox through the API that
//! Chatwoot's web widget uses (`/api/v1/widget/*`, the website token in
//! the query and the session's JWT in `X-Auth-Token`) and its ActionCable
//! socket (`/cable`, the `RoomChannel` of the contact's pubsub token).
//!
//! Requests block: callers run them off the UI thread.

use std::io::ErrorKind;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tungstenite::client::IntoClientRequest;
use tungstenite::protocol::Message as Frame;

use crate::chat::{
    ChatArticle, ChatAttachmentDto, ChatCard, ChatCardAction, ChatFile, ChatForm, ChatFormField,
    ChatFormFieldKind, ChatMessageDto, ChatMessageKind, ChatOption, ChatOptions, ChatRating,
    render_markdown,
};
use crate::realtime::{is_timeout, open_stream, random};

/// The Chatwoot server and the support website inbox.
const DEFAULT_BASE_URL: &str = "https://chatwoot.hydralauncher.gg";
const DEFAULT_WEBSITE_TOKEN: &str = "g45eTGmZq2mi5tdCE14qaX98";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// GET /messages pages: 20 without `after`, up to 100 with it.
pub const PAGE_SIZE: usize = 20;
pub const NEWER_PAGE_SIZE: usize = 100;
/// The widget's `update_presence` heartbeat; the server counts 90s.
const PRESENCE_INTERVAL: Duration = Duration::from_secs(60);
/// Rails pings every 3s; this long without a frame drops the socket.
const SILENCE_LIMIT: Duration = Duration::from_secs(20);
const POLL: Duration = Duration::from_millis(500);
/// A reconnect waits this long plus a random share of a cap that starts
/// here and doubles with each failed attempt.
const RECONNECT_BASE_DELAY_MS: u64 = 1_000;
/// The cap stops doubling after this many failed attempts.
const RECONNECT_MAX_DOUBLINGS: u32 = 6;
const MAX_RECONNECT_DELAY_MS: u64 = 60_000;
/// How often a reconnect's wait checks whether the socket was closed.
const RECONNECT_WAIT_STEP: Duration = Duration::from_millis(200);
/// The most of an error response's body kept in `SupportError::Status`.
const ERROR_BODY_LIMIT: usize = 300;
/// Chatwoot's MAXIMUM_FILE_UPLOAD_SIZE default: 40 MB a file.
pub const MAX_FILE_BYTES: usize = 40 * 1024 * 1024;

/// The files a website inbox takes besides images, audio and video
/// (Chatwoot's `Attachment::ACCEPTABLE_FILE_TYPES`).
const ACCEPTED_FILE_TYPES: [&str; 22] = [
    "text/csv",
    "text/plain",
    "text/rtf",
    "text/xml",
    "application/json",
    "application/pdf",
    "application/xml",
    "application/zip",
    "application/x-7z-compressed",
    "application/vnd.rar",
    "application/x-tar",
    "application/msword",
    "application/vnd.ms-excel",
    "application/vnd.ms-powerpoint",
    "application/rtf",
    "application/vnd.oasis.opendocument.text",
    "application/vnd.openxmlformats-officedocument.presentationml.presentation",
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    "application/x-pkcs12",
    "application/pkcs12",
    "application/octet-stream",
];

/// A file's type by its extension, as the inbox knows it.
pub fn content_type_for(name: &str) -> &'static str {
    let extension = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        "avi" => "video/x-msvideo",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" | "oga" => "audio/ogg",
        "m4a" => "audio/mp4",
        "flac" => "audio/flac",
        "txt" | "log" | "ini" | "cfg" => "text/plain",
        "csv" => "text/csv",
        "rtf" => "text/rtf",
        "xml" => "text/xml",
        "json" => "application/json",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "7z" => "application/x-7z-compressed",
        "rar" => "application/vnd.rar",
        "tar" => "application/x-tar",
        "doc" => "application/msword",
        "xls" => "application/vnd.ms-excel",
        "ppt" => "application/vnd.ms-powerpoint",
        "odt" => "application/vnd.oasis.opendocument.text",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        _ => "",
    }
}

/// The inbox takes a file of this type (by its name for the generic one).
pub fn accepts_file(name: &str, content_type: &str) -> bool {
    if content_type.is_empty() {
        return false;
    }
    if ["image/", "audio/", "video/"]
        .iter()
        .any(|p| content_type.starts_with(p))
    {
        return true;
    }
    if content_type == "application/octet-stream" {
        let extension = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
        return matches!(extension.as_deref(), Some("pfx" | "xml"));
    }
    ACCEPTED_FILE_TYPES.contains(&content_type)
}

/// `HYDRA_SUPPORT_URL` and `HYDRA_SUPPORT_WEBSITE_TOKEN` point it at another
/// Chatwoot (a local one, to try it out).
pub fn base_url() -> String {
    std::env::var("HYDRA_SUPPORT_URL")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| DEFAULT_BASE_URL.to_string())
        .trim_end_matches('/')
        .to_string()
}

fn website_token() -> String {
    std::env::var("HYDRA_SUPPORT_WEBSITE_TOKEN")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| DEFAULT_WEBSITE_TOKEN.to_string())
}

/// Chatwoot's name of the app's language ("pt_BR" for "pt-BR").
pub fn chatwoot_locale(language: &str) -> String {
    language.replace('-', "_")
}

// ---- identity ------------------------------------------------------------------

/// Every label the launcher manages on the conversation.
pub const LABELS: [&str; 4] = ["subscriber", "pix", "paypal", "cancelled"];

/// Who the user is to support: the contact's identity, custom attributes
/// and labels.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Identity {
    /// The Hydra user id, with "-staging" on staging.
    pub identifier: String,
    /// The identifier signed by hydra-api with the inbox's secret, so no one
    /// else can claim it (Chatwoot's identity validation).
    pub identifier_hash: Option<String>,
    /// "Display Name (@username)"
    pub name: String,
    pub email: Option<String>,
    pub avatar_url: Option<String>,
    /// subscription_expiration_date, language, version
    pub custom_attributes: Value,
    /// The labels of `LABELS` that apply; the others are removed.
    pub labels: Vec<String>,
}

/// The labels that `userDetails.subscription` calls for.
pub fn labels_for(subscription: Option<&Value>) -> Vec<String> {
    let Some(subscription) = subscription.filter(|s| s.is_object()) else {
        return Vec::new();
    };
    let mut labels = vec!["subscriber".to_string()];
    let method = subscription.get("paymentMethod").and_then(Value::as_str);
    labels.push(
        if method == Some("pix") {
            "pix"
        } else {
            "paypal"
        }
        .to_string(),
    );
    if subscription.get("status").and_then(Value::as_str) == Some("cancelled") {
        labels.push("cancelled".to_string());
    }
    labels
}

/// The user's identity from `userDetails` (the stored `/profile/me`).
pub fn identity_from_user(
    user: &Value,
    staging: bool,
    language: &str,
    version: &str,
) -> Option<Identity> {
    let id = user
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())?;
    let display_name = user
        .get("displayName")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let username = user
        .get("username")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let subscription = user.get("subscription").filter(|s| !s.is_null());
    let text = |key: &str| {
        user.get(key)
            .and_then(Value::as_str)
            .filter(|v| !v.is_empty())
            .map(str::to_string)
    };
    Some(Identity {
        identifier: format!("{id}{}", if staging { "-staging" } else { "" }),
        identifier_hash: None,
        name: format!("{display_name} (@{username})"),
        email: text("email"),
        avatar_url: text("profileImageUrl"),
        custom_attributes: json!({
            "subscription_expiration_date": subscription.and_then(|s| s.get("expiresAt")).cloned().unwrap_or(Value::Null),
            "language": language,
            "version": version,
        }),
        labels: labels_for(subscription),
    })
}

// ---- errors ----------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum SupportError {
    /// The server answered with an error status.
    Status(u16, String),
    Network(String),
    /// Answered, but not with what was asked for.
    Unexpected,
}

impl std::fmt::Display for SupportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SupportError::Status(status, body) => write!(f, "support: HTTP {status} {body}"),
            SupportError::Network(error) => write!(f, "support: {error}"),
            SupportError::Unexpected => write!(f, "support: unexpected response"),
        }
    }
}

impl SupportError {
    /// The session is gone (an expired or unknown token).
    pub fn is_auth(&self) -> bool {
        matches!(self, SupportError::Status(401 | 404, _))
    }
}

// ---- the conversation ------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Open,
    Pending,
    Snoozed,
    Resolved,
}

impl Status {
    fn parse(value: Option<&str>) -> Status {
        match value {
            Some("resolved") => Status::Resolved,
            Some("pending") => Status::Pending,
            Some("snoozed") => Status::Snoozed,
            _ => Status::Open,
        }
    }
}

/// The contact's current conversation (`conversations.last`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Conversation {
    pub id: i64,
    pub status: Status,
    /// Unix seconds; 0 before the contact read anything.
    pub contact_last_seen_at: i64,
}

/// The conversation shape of GET /conversations and the socket's events.
pub fn parse_conversation(value: &Value) -> Option<Conversation> {
    let id = value.get("id").and_then(Value::as_i64)?;
    Some(Conversation {
        id,
        status: Status::parse(value.get("status").and_then(Value::as_str)),
        contact_last_seen_at: value
            .get("contact_last_seen_at")
            .and_then(Value::as_i64)
            .unwrap_or(0),
    })
}

/// What /config says about the inbox, and the session's tokens.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Session {
    pub auth_token: String,
    pub pubsub_token: String,
    /// Mark as solved works (the inbox's `end_conversation` feature).
    pub can_resolve: bool,
    /// A message reopens a solved conversation (else it starts a new one).
    pub messages_after_resolved: bool,
    /// The inbox's reply time and business hours.
    pub hours: Hours,
}

/// How soon the team usually answers (the inbox's setting).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReplyTime {
    #[default]
    Minutes,
    Hours,
    Day,
}

/// A day of the inbox's business hours, in minutes from its midnight.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WorkingDay {
    /// 0 Sunday to 6 Saturday.
    pub day_of_week: u32,
    pub closed_all_day: bool,
    pub open_all_day: bool,
    pub open: u32,
    pub close: u32,
}

/// The inbox's reply time and business hours.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hours {
    pub reply_time: ReplyTime,
    pub enabled: bool,
    pub days: Vec<WorkingDay>,
    /// The inbox's time zone, minutes east of UTC.
    pub utc_offset_minutes: i32,
}

/// When the team is back, for a team that is away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Back {
    InMinutes(u32),
    InHours(u32),
    Tomorrow,
    /// No business hours to go by, or none open this week.
    Soon,
}

const MINUTES_PER_HOUR: u32 = 60;
const MINUTES_PER_DAY: i64 = 24 * MINUTES_PER_HOUR as i64;
const DAYS_PER_WEEK: i64 = 7;
/// Past this wait (in minutes) a reopening tomorrow reads "tomorrow", not
/// a count of hours.
const BACK_IN_HOURS_MAX_MINUTES: i64 = 12 * MINUTES_PER_HOUR as i64;

impl Hours {
    fn parse(channel: Option<&Value>) -> Hours {
        let channel = channel.cloned().unwrap_or(Value::Null);
        let minutes = |day: &Value, hour: &str, minute: &str| {
            let get = |key: &str| day.get(key).and_then(Value::as_u64).unwrap_or(0) as u32;
            get(hour) * MINUTES_PER_HOUR + get(minute)
        };
        Hours {
            reply_time: match channel.get("reply_time").and_then(Value::as_str) {
                Some("in_a_few_hours") => ReplyTime::Hours,
                Some("in_a_day") => ReplyTime::Day,
                _ => ReplyTime::Minutes,
            },
            enabled: channel
                .get("working_hours_enabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            days: channel
                .get("working_hours")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|day| {
                    Some(WorkingDay {
                        day_of_week: day.get("day_of_week").and_then(Value::as_u64)? as u32,
                        closed_all_day: day
                            .get("closed_all_day")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                        open_all_day: day
                            .get("open_all_day")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                        open: minutes(day, "open_hour", "open_minutes"),
                        close: minutes(day, "close_hour", "close_minutes"),
                    })
                })
                .collect(),
            utc_offset_minutes: channel
                .get("utc_off_set")
                .and_then(Value::as_str)
                .and_then(parse_utc_offset)
                .unwrap_or(0),
        }
    }

    /// The inbox's weekday (0 Sunday) and minute of the day at `now`.
    fn local(&self, now: chrono::DateTime<chrono::Utc>) -> (u32, u32) {
        use chrono::{Datelike, Timelike};
        let local = now + chrono::Duration::minutes(self.utc_offset_minutes as i64);
        (
            local.weekday().num_days_from_sunday(),
            local.hour() * MINUTES_PER_HOUR + local.minute(),
        )
    }

    fn day(&self, day_of_week: u32) -> Option<&WorkingDay> {
        self.days.iter().find(|d| d.day_of_week == day_of_week)
    }

    /// Within the business hours at `now` (always, without them).
    pub fn is_open(&self, now: chrono::DateTime<chrono::Utc>) -> bool {
        if !self.enabled {
            return false;
        }
        let (weekday, minute) = self.local(now);
        self.day(weekday).is_some_and(|d| {
            !d.closed_all_day && (d.open_all_day || (d.open <= minute && minute < d.close))
        })
    }

    /// When the business hours open next, from `now`.
    pub fn back(&self, now: chrono::DateTime<chrono::Utc>) -> Back {
        if !self.enabled {
            return Back::Soon;
        }
        let (weekday, minute) = self.local(now);
        for ahead in 0..DAYS_PER_WEEK {
            let Some(day) = self.day(((weekday as i64 + ahead) % DAYS_PER_WEEK) as u32) else {
                continue;
            };
            if day.closed_all_day {
                continue;
            }
            let opens = if day.open_all_day { 0 } else { day.open } as i64;
            let wait = ahead * MINUTES_PER_DAY + opens - minute as i64;
            if wait <= 0 {
                continue;
            }
            let hour = MINUTES_PER_HOUR as i64;
            return if wait < hour {
                Back::InMinutes(wait as u32)
            } else if ahead == 0 || wait < BACK_IN_HOURS_MAX_MINUTES {
                // whole hours, rounded up
                Back::InHours(((wait + hour - 1) / hour) as u32)
            } else if ahead == 1 {
                Back::Tomorrow
            } else {
                Back::Soon
            };
        }
        Back::Soon
    }
}

/// "-03:00" as minutes east of UTC.
fn parse_utc_offset(value: &str) -> Option<i32> {
    let (sign, rest) = match value.as_bytes().first()? {
        b'-' => (-1, &value[1..]),
        b'+' => (1, &value[1..]),
        _ => (1, value),
    };
    let (hours, minutes) = rest.split_once(':').unwrap_or((rest, "0"));
    let hour = MINUTES_PER_HOUR as i32;
    Some(sign * (hours.parse::<i32>().ok()? * hour + minutes.parse::<i32>().ok()?))
}

/// A member of the support inbox.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Agent {
    pub id: i64,
    pub name: String,
    pub avatar_url: Option<String>,
    pub online: bool,
}

/// `presence.update`: which of `agents` are online now.
pub fn apply_presence(agents: &mut [Agent], data: &Value) {
    let Some(users) = data.get("users").and_then(Value::as_object) else {
        return;
    };
    for agent in agents {
        agent.online = users.get(&agent.id.to_string()).and_then(Value::as_str) == Some("online");
    }
}

/// A message's id, from whom, and when (for the unread count).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MessageInfo {
    pub id: i64,
    /// Written by the team (an agent, a bot or the survey), not the user.
    pub from_team: bool,
    /// Unix seconds
    pub created_at: i64,
}

/// A Chatwoot message (widget JSON or a socket event) and what the chat
/// window draws from it. None for private notes and activity lines.
pub fn parse_message(value: &Value, support_id: &str) -> Option<(MessageInfo, ChatMessageDto)> {
    let id = value.get("id").and_then(Value::as_i64)?;
    if value.get("private").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    // 0 incoming (the user), 1 outgoing (the team), 2 activity, 3 template
    let message_type = match value.get("message_type") {
        Some(Value::String(s)) => match s.as_str() {
            "incoming" => 0,
            "outgoing" => 1,
            "activity" => 2,
            "template" => 3,
            _ => return None,
        },
        Some(v) => v.as_i64()?,
        None => return None,
    };
    if message_type == 2 {
        return None;
    }
    let from_team = message_type != 0;
    let created_at = value.get("created_at").and_then(Value::as_i64).unwrap_or(0);
    let attributes = value.get("content_attributes").filter(|a| a.is_object());
    let attribute = |key: &str| attributes.and_then(|a| a.get(key)).filter(|v| !v.is_null());
    // an agent deleted it: Chatwoot keeps the row with its own English text
    let deleted = attribute("deleted").and_then(Value::as_bool) == Some(true);
    let content = value
        .get("content")
        .and_then(Value::as_str)
        .unwrap_or_default();
    // the team writes markdown; the user's own text stays as typed
    let (body, rich) = if deleted {
        (String::new(), None)
    } else if from_team {
        let (text, runs) = render_markdown(content);
        (text, (!runs.is_empty()).then_some(runs))
    } else {
        (content.to_string(), None)
    };
    let mut images = Vec::new();
    let mut files = Vec::new();
    for attachment in value
        .get("attachments")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|_| !deleted)
    {
        let url = attachment
            .get("data_url")
            .and_then(Value::as_str)
            .filter(|u| !u.is_empty());
        let Some(url) = url else { continue };
        let file_type = attachment.get("file_type").and_then(Value::as_str);
        if !matches!(file_type, Some("image" | "video" | "audio" | "file")) {
            // a location, a contact, a story: nothing to draw here
            continue;
        }
        if file_type != Some("image") {
            let content_type = attachment
                .get("content_type")
                .and_then(Value::as_str)
                .filter(|t| !t.is_empty())
                .unwrap_or(match file_type {
                    Some("video") => "video/mp4",
                    Some("audio") => "audio/mpeg",
                    _ => "application/octet-stream",
                });
            files.push(ChatFile {
                id: format!(
                    "cw-{}",
                    attachment.get("id").and_then(Value::as_i64).unwrap_or(0)
                ),
                name: file_name(url),
                content_type: content_type.to_string(),
                size: attachment.get("file_size").and_then(Value::as_u64),
                url: Some(url.to_string()),
            });
            continue;
        }
        {
            let dimension = |key: &str| {
                attachment
                    .get(key)
                    .and_then(Value::as_u64)
                    .and_then(|v| u32::try_from(v).ok())
                    .filter(|v| *v > 0)
            };
            images.push(ChatAttachmentDto {
                id: format!(
                    "cw-{}",
                    attachment.get("id").and_then(Value::as_i64).unwrap_or(0)
                ),
                content_type: attachment
                    .get("content_type")
                    .and_then(Value::as_str)
                    .unwrap_or("image/jpeg")
                    .to_string(),
                width: dimension("width"),
                height: dimension("height"),
                spoiler: false,
                url: Some(url.to_string()),
            });
        }
    }
    let kind = if deleted {
        ChatMessageKind::Message
    } else {
        parse_kind(
            value.get("content_type").and_then(Value::as_str),
            attributes,
        )
    };
    // an agent's (or a bot's) name and picture; the survey has no sender
    let sender = value.get("sender").filter(|_| message_type == 1);
    let sender_text = |keys: &[&str]| {
        keys.iter().find_map(|key| {
            sender
                .and_then(|s| s.get(*key))
                .and_then(Value::as_str)
                .filter(|v| !v.is_empty())
                .map(str::to_string)
        })
    };
    let sender_name = sender_text(&["available_name", "name"]);
    let sender_avatar_url = sender_text(&["thumbnail", "avatar_url"]);
    if !deleted
        && body.is_empty()
        && images.is_empty()
        && files.is_empty()
        && kind == ChatMessageKind::Message
    {
        return None;
    }
    let dto = ChatMessageDto {
        seq: id,
        sender_id: if from_team {
            support_id.to_string()
        } else {
            "contact".to_string()
        },
        body,
        hidden: deleted,
        client_nonce: format!("cw-{id}"),
        created_at: chrono::DateTime::from_timestamp(created_at, 0)
            .unwrap_or_default()
            .to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        reply_to_seq: attribute("in_reply_to").and_then(Value::as_i64),
        attachments: (!images.is_empty()).then_some(images),
        sender_name,
        sender_avatar_url,
        kind,
        rich,
        files: (!files.is_empty()).then_some(files),
        ..Default::default()
    };
    Some((
        MessageInfo {
            id,
            from_team,
            created_at,
        },
        dto,
    ))
}

fn text_of(value: &Value, key: &str) -> String {
    match value.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

fn items_of(attributes: Option<&Value>) -> impl Iterator<Item = &Value> {
    attributes
        .and_then(|a| a.get("items"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

/// What a message's `content_type` and `content_attributes` make it.
fn parse_kind(content_type: Option<&str>, attributes: Option<&Value>) -> ChatMessageKind {
    let submitted = attributes
        .and_then(|a| a.get("submitted_values"))
        .filter(|v| !v.is_null());
    match content_type {
        Some("input_csat") => {
            let response = submitted.and_then(|s| s.get("csat_survey_response"));
            ChatMessageKind::Rating(ChatRating {
                rating: response
                    .and_then(|r| r.get("rating"))
                    .and_then(Value::as_u64)
                    .and_then(|r| u8::try_from(r).ok())
                    .filter(|r| (1..=5).contains(r)),
                feedback: response
                    .and_then(|r| r.get("feedback_message"))
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
            })
        }
        Some("input_select") => ChatMessageKind::Options(ChatOptions {
            items: items_of(attributes)
                .map(|item| ChatOption {
                    title: text_of(item, "title"),
                    value: text_of(item, "value"),
                })
                .filter(|o| !o.title.is_empty() || !o.value.is_empty())
                .collect(),
            selected: submitted
                .and_then(Value::as_array)
                .and_then(|values| values.first())
                .map(|choice| {
                    let title = text_of(choice, "title");
                    if title.is_empty() {
                        text_of(choice, "value")
                    } else {
                        title
                    }
                }),
        }),
        Some("cards") => ChatMessageKind::Cards(
            items_of(attributes)
                .map(|item| ChatCard {
                    media_url: Some(text_of(item, "media_url")).filter(|u| !u.is_empty()),
                    title: text_of(item, "title"),
                    description: text_of(item, "description"),
                    actions: item
                        .get("actions")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .map(|action| ChatCardAction {
                            text: text_of(action, "text"),
                            link: (text_of(action, "type") == "link")
                                .then(|| text_of(action, "uri"))
                                .filter(|u| !u.is_empty()),
                        })
                        .filter(|a| !a.text.is_empty())
                        .collect(),
                })
                .collect(),
        ),
        Some("article") => ChatMessageKind::Articles(
            items_of(attributes)
                .map(|item| ChatArticle {
                    title: text_of(item, "title"),
                    description: text_of(item, "description"),
                    link: text_of(item, "link"),
                })
                .filter(|a| !a.title.is_empty())
                .collect(),
        ),
        Some("form") => ChatMessageKind::Form(ChatForm {
            fields: items_of(attributes)
                .map(|item| ChatFormField {
                    name: text_of(item, "name"),
                    label: text_of(item, "label"),
                    kind: match text_of(item, "type").as_str() {
                        "email" => ChatFormFieldKind::Email,
                        "text_area" => ChatFormFieldKind::TextArea,
                        "select" => ChatFormFieldKind::Select(
                            item.get("options")
                                .and_then(Value::as_array)
                                .into_iter()
                                .flatten()
                                .map(|o| ChatOption {
                                    title: text_of(o, "label"),
                                    value: text_of(o, "value"),
                                })
                                .collect(),
                        ),
                        _ => ChatFormFieldKind::Text,
                    },
                    placeholder: text_of(item, "placeholder"),
                    required: item.get("required").and_then(Value::as_bool) == Some(true),
                    default: text_of(item, "default"),
                })
                .filter(|f| !f.name.is_empty())
                .collect(),
            button_label: attributes
                .map(|a| text_of(a, "button_label"))
                .filter(|l| !l.is_empty()),
            submitted: submitted.and_then(Value::as_array).map(|values| {
                values
                    .iter()
                    .map(|v| (text_of(v, "name"), text_of(v, "value")))
                    .collect()
            }),
        }),
        Some("input_email") => ChatMessageKind::EmailAsk(
            attributes
                .map(|a| text_of(a, "submitted_email"))
                .filter(|e| !e.is_empty()),
        ),
        _ => ChatMessageKind::Message,
    }
}

/// A file's name: the last part of its address, decoded.
fn file_name(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let last = path.rsplit('/').next().unwrap_or(path);
    let bytes = last.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        if bytes[i] == b'%'
            && let (Some(high), Some(low)) = (
                bytes.get(i + 1).copied().and_then(hex),
                bytes.get(i + 2).copied().and_then(hex),
            )
        {
            out.push((high * 16 + low) as u8);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    let name = String::from_utf8_lossy(&out).into_owned();
    if name.is_empty() { "file".into() } else { name }
}

/// A GET /messages page.
#[derive(Clone, Debug, Default)]
pub struct Page {
    pub messages: Vec<(MessageInfo, ChatMessageDto)>,
    /// How many the server sent (before dropping what isn't drawn).
    pub count: usize,
    /// The oldest and newest ids the server sent, drawn or not: where the
    /// next page starts when none of this one is drawn.
    pub oldest_id: Option<i64>,
    pub newest_id: Option<i64>,
    pub contact_last_seen_at: Option<i64>,
}

// ---- the client --------------------------------------------------------------------

pub struct Client {
    http: reqwest::blocking::Client,
    base: String,
    website_token: String,
    auth: Mutex<String>,
    /// The app's language as Chatwoot names it ("pt_BR"): its own texts
    /// (the survey, bots) follow it.
    locale: Mutex<String>,
}

/// A file sent with a message.
pub struct Upload {
    pub bytes: Arc<[u8]>,
    pub content_type: String,
    /// The file's name as support sees it.
    pub name: String,
}

/// What the user sends: text, files, the message it answers and the screen
/// they were on.
#[derive(Default)]
pub struct Outgoing<'a> {
    pub text: &'a str,
    pub files: &'a [Upload],
    /// The Chatwoot id of the message it replies to.
    pub reply_to: Option<i64>,
    /// Where in the app the user was (Chatwoot's "initiated from").
    pub referer: Option<&'a str>,
}

/// A send with files gets this long (they can be 40 MB).
const UPLOAD_TIMEOUT: Duration = Duration::from_secs(5 * 60);

/// `text` cut to at most `limit` bytes, on a character boundary.
fn cut(mut text: String, limit: usize) -> String {
    if text.len() > limit {
        let mut end = limit;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
    }
    text
}

/// A multipart field's quoted value: no quotes or line breaks inside.
fn quoted(value: &str) -> String {
    value.replace(['"', '\r', '\n'], "_")
}

impl Client {
    /// `auth_token`: a session kept from before (empty for none).
    pub fn new(auth_token: String) -> Result<Self, SupportError> {
        let http = reqwest::blocking::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .user_agent(crate::api::HydraApi::user_agent())
            .build()
            .map_err(|e| SupportError::Network(e.to_string()))?;
        Ok(Client {
            http,
            base: base_url(),
            website_token: website_token(),
            auth: Mutex::new(auth_token),
            locale: Mutex::new(String::new()),
        })
    }

    /// The app's language ("pt-BR"), sent with each request.
    pub fn set_language(&self, language: &str) {
        *self.locale.lock().unwrap_or_else(|e| e.into_inner()) = chatwoot_locale(language);
    }

    fn locale(&self) -> String {
        self.locale
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn auth_token(&self) -> String {
        self.auth.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn set_auth_token(&self, token: &str) {
        *self.auth.lock().unwrap_or_else(|e| e.into_inner()) = token.to_string();
    }

    /// The widget endpoint with the website token (and `query`) in the query.
    fn url_with(&self, path: &str, query: &[(&str, String)]) -> String {
        let base = format!("{}/api/v1/widget/{path}", self.base);
        let locale = self.locale();
        let params = std::iter::once(("website_token", self.website_token.clone()))
            .chain((!locale.is_empty()).then_some(("locale", locale)))
            .chain(query.iter().cloned());
        reqwest::Url::parse_with_params(&base, params)
            .map(String::from)
            .unwrap_or(base)
    }

    fn url(&self, path: &str) -> String {
        self.url_with(path, &[])
    }

    fn send(&self, request: reqwest::blocking::RequestBuilder) -> Result<Value, SupportError> {
        let mut request = request;
        let token = self.auth_token();
        if !token.is_empty() {
            request = request.header("X-Auth-Token", token);
        }
        // the conversation's language in Chatwoot
        let locale = self.locale();
        if !locale.is_empty() {
            request = request.header("Accept-Language", locale.replace('_', "-"));
        }
        let response = request
            .send()
            .map_err(|e| SupportError::Network(e.to_string()))?;
        let status = response.status().as_u16();
        let text = response
            .text()
            .map_err(|e| SupportError::Network(e.to_string()))?;
        if !(200..300).contains(&status) {
            return Err(SupportError::Status(status, cut(text, ERROR_BODY_LIMIT)));
        }
        if text.trim().is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_str(&text).map_err(|_| SupportError::Unexpected)
    }

    fn get(&self, path: &str, query: &[(&str, String)]) -> Result<Value, SupportError> {
        self.send(self.http.get(self.url_with(path, query)))
    }

    fn post(&self, path: &str, body: &Value) -> Result<Value, SupportError> {
        self.send(self.http.post(self.url(path)).json(body))
    }

    /// Starts (or resumes) the session as `identity`: POST /config, then
    /// set_user with the contact's attributes. A token from another contact
    /// is swapped for this one's.
    pub fn start(&self, identity: &Identity) -> Result<Session, SupportError> {
        let mut config = match self.post("config", &json!({})) {
            Err(error) if error.is_auth() => {
                // the kept token is no longer valid: a new contact
                self.set_auth_token("");
                self.post("config", &json!({}))?
            }
            other => other?,
        };
        let token = config
            .pointer("/website_channel_config/auth_token")
            .and_then(Value::as_str)
            .filter(|t| !t.is_empty())
            .ok_or(SupportError::Unexpected)?
            .to_string();
        self.set_auth_token(&token);
        let mut user = json!({
            "identifier": identity.identifier,
            "name": identity.name,
            "custom_attributes": identity.custom_attributes,
        });
        if let Some(email) = &identity.email {
            user["email"] = json!(email);
        }
        if let Some(avatar) = &identity.avatar_url {
            user["avatar_url"] = json!(avatar);
        }
        if let Some(hash) = &identity.identifier_hash {
            user["identifier_hash"] = json!(hash);
        }
        let identified = self.send(self.http.patch(self.url("contact/set_user")).json(&user))?;
        if let Some(swapped) = identified
            .get("widget_auth_token")
            .and_then(Value::as_str)
            .filter(|t| !t.is_empty())
        {
            // another contact's session: this contact's own, and its pubsub token
            self.set_auth_token(swapped);
            config = self.post("config", &json!({}))?;
        }
        let channel = config.get("website_channel_config");
        let features: Vec<&str> = channel
            .and_then(|c| c.get("enabled_features"))
            .and_then(Value::as_array)
            .map(|f| f.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        Ok(Session {
            auth_token: self.auth_token(),
            pubsub_token: config
                .pointer("/contact/pubsub_token")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            can_resolve: features.contains(&"end_conversation"),
            messages_after_resolved: channel
                .and_then(|c| c.get("allow_messages_after_resolved"))
                .and_then(Value::as_bool)
                .unwrap_or(true),
            hours: Hours::parse(channel),
        })
    }

    /// The inbox's team and who of it is online.
    pub fn agents(&self) -> Result<Vec<Agent>, SupportError> {
        let value = self.get("inbox_members", &[])?;
        Ok(value
            .get("payload")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|member| {
                Some(Agent {
                    id: member.get("id").and_then(Value::as_i64)?,
                    name: text_of(member, "name"),
                    avatar_url: Some(text_of(member, "avatar_url")).filter(|u| !u.is_empty()),
                    online: member.get("availability_status").and_then(Value::as_str)
                        == Some("online"),
                })
            })
            .collect())
    }

    /// The conversation's custom attributes (the screen the user is on).
    pub fn set_conversation_attributes(&self, attributes: &Value) -> Result<(), SupportError> {
        self.post(
            "conversations/set_custom_attributes",
            &json!({ "custom_attributes": attributes }),
        )
        .map(|_| ())
    }

    /// The current conversation, if there is one.
    pub fn conversation(&self) -> Result<Option<Conversation>, SupportError> {
        Ok(parse_conversation(&self.get("conversations", &[])?))
    }

    /// The labels on the current conversation (a new one gets them with its
    /// first message instead).
    pub fn sync_labels(&self, labels: &[String]) {
        for label in LABELS {
            let result = if labels.iter().any(|l| l == label) {
                self.post("labels", &json!({ "label": label }))
            } else {
                self.send(self.http.delete(self.url(&format!("labels/{label}"))))
            };
            if let Err(error) = result {
                log::warn!("Support label {label}: {error}");
            }
        }
    }

    /// GET /messages: the latest page, the one before `before`, or what
    /// came after `after` (message ids).
    pub fn messages(
        &self,
        before: Option<i64>,
        after: Option<i64>,
        support_id: &str,
    ) -> Result<Page, SupportError> {
        let mut query = Vec::new();
        if let Some(before) = before {
            query.push(("before", before.to_string()));
        }
        if let Some(after) = after {
            query.push(("after", after.to_string()));
        }
        let value = self.get("messages", &query)?;
        let list = value
            .get("payload")
            .and_then(Value::as_array)
            .ok_or(SupportError::Unexpected)?;
        let ids = list
            .iter()
            .filter_map(|m| m.get("id").and_then(Value::as_i64));
        Ok(Page {
            count: list.len(),
            oldest_id: ids.clone().min(),
            newest_id: ids.max(),
            messages: list
                .iter()
                .filter_map(|m| parse_message(m, support_id))
                .collect(),
            contact_last_seen_at: value
                .pointer("/meta/contact_last_seen_at")
                .and_then(Value::as_i64),
        })
    }

    /// POST /messages: a message in the current conversation (one is created
    /// with the labels and attributes when there is none, and a solved one
    /// reopens). Images go as multipart.
    pub fn send_message(
        &self,
        message: &Outgoing,
        labels: &[String],
        support_id: &str,
    ) -> Result<(MessageInfo, ChatMessageDto), SupportError> {
        let timestamp = chrono::Utc::now().to_rfc2822();
        let value = if message.files.is_empty() {
            let mut fields = json!({ "content": message.text, "timestamp": timestamp });
            if let Some(reply_to) = message.reply_to {
                fields["reply_to"] = json!(reply_to);
            }
            if let Some(referer) = message.referer {
                fields["referer_url"] = json!(referer);
            }
            self.post("messages", &json!({ "message": fields, "labels": labels }))?
        } else {
            let boundary = format!("hydra-{}", uuid::Uuid::new_v4().simple());
            let mut body: Vec<u8> = Vec::new();
            let mut field = |name: &str, value: &str| {
                body.extend_from_slice(
                    format!(
                        "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
                    )
                    .as_bytes(),
                );
            };
            if !message.text.is_empty() {
                field("message[content]", message.text);
            }
            field("message[timestamp]", &timestamp);
            if let Some(reply_to) = message.reply_to {
                field("message[reply_to]", &reply_to.to_string());
            }
            if let Some(referer) = message.referer {
                field("message[referer_url]", referer);
            }
            for label in labels {
                field("labels[]", label);
            }
            for file in message.files {
                body.extend_from_slice(
                    format!(
                        "--{boundary}\r\nContent-Disposition: form-data; name=\"message[attachments][]\"; filename=\"{}\"\r\nContent-Type: {}\r\n\r\n",
                        quoted(&file.name),
                        file.content_type
                    )
                    .as_bytes(),
                );
                body.extend_from_slice(&file.bytes);
                body.extend_from_slice(b"\r\n");
            }
            body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
            self.send(
                self.http
                    .post(self.url("messages"))
                    .timeout(UPLOAD_TIMEOUT)
                    .header(
                        "Content-Type",
                        format!("multipart/form-data; boundary={boundary}"),
                    )
                    .body(body),
            )?
        };
        parse_message(&value, support_id).ok_or(SupportError::Unexpected)
    }

    /// POST /conversations: a new conversation with this first message (an
    /// inbox that keeps solved conversations closed).
    pub fn start_conversation(
        &self,
        text: &str,
        referer: Option<&str>,
        support_id: &str,
    ) -> Result<(MessageInfo, ChatMessageDto), SupportError> {
        let timestamp = chrono::Utc::now().to_rfc2822();
        let mut fields = json!({ "content": text, "timestamp": timestamp });
        if let Some(referer) = referer {
            fields["referer_url"] = json!(referer);
        }
        let value = self.post("conversations", &json!({ "message": fields }))?;
        value
            .get("messages")
            .and_then(Value::as_array)
            .and_then(|list| list.iter().rev().find_map(|m| parse_message(m, support_id)))
            .ok_or(SupportError::Unexpected)
    }

    /// The team sees the user typing.
    pub fn typing(&self, on: bool) -> Result<(), SupportError> {
        self.post(
            "conversations/toggle_typing",
            &json!({ "typing_status": if on { "on" } else { "off" } }),
        )
        .map(|_| ())
    }

    /// Mark as solved (it is a GET).
    pub fn resolve(&self) -> Result<(), SupportError> {
        self.get("conversations/toggle_status", &[]).map(|_| ())
    }

    /// The user read the conversation up to now.
    pub fn update_last_seen(&self) -> Result<(), SupportError> {
        self.post("conversations/update_last_seen", &json!({}))
            .map(|_| ())
    }

    /// The satisfaction survey's answer (the widget sends the rating, then
    /// the rating with the comment).
    pub fn rate(&self, message_id: i64, rating: u8, feedback: &str) -> Result<(), SupportError> {
        self.answer(
            message_id,
            None,
            json!({ "csat_survey_response": {
                "rating": rating,
                "feedback_message": feedback,
            } }),
        )
    }

    /// The answer to a card (the option picked, the form's values, or the
    /// email asked for): PATCH /messages/:id as the widget sends it.
    pub fn answer(
        &self,
        message_id: i64,
        email: Option<&str>,
        submitted_values: Value,
    ) -> Result<(), SupportError> {
        let contact = match email {
            Some(email) => json!({ "email": email }),
            None => json!({}),
        };
        self.send(
            self.http
                .patch(self.url(&format!("messages/{message_id}")))
                .json(&json!({
                    "contact": contact,
                    "message": { "submitted_values": submitted_values },
                })),
        )
        .map(|_| ())
    }
}

// ---- the socket ----------------------------------------------------------------------

/// An event on the contact's room (`message.created`, `message.updated`,
/// `conversation.status_changed`, `conversation.typing_on`, ...).
#[derive(Clone, Debug)]
pub struct Event {
    pub name: String,
    pub data: Value,
}

/// What the socket reports.
pub enum Signal {
    Event(Event),
    /// Subscribed (again): events from before may be missing.
    Subscribed,
    /// The room refused the pubsub token: the session must start over.
    Rejected,
}

type SignalHandler = Box<dyn Fn(Signal) + Send + Sync>;

/// The contact's ActionCable room, reconnected until `close`.
pub struct Socket {
    on_signal: SignalHandler,
    epoch: AtomicU64,
}

impl Socket {
    pub fn new(on_signal: impl Fn(Signal) + Send + Sync + 'static) -> Arc<Self> {
        Arc::new(Socket {
            on_signal: Box::new(on_signal),
            epoch: AtomicU64::new(0),
        })
    }

    /// (Re)connects to the room of `pubsub_token`.
    pub fn connect(self: &Arc<Self>, pubsub_token: String) {
        let epoch = self.epoch.fetch_add(1, Ordering::SeqCst) + 1;
        let this = self.clone();
        let _ = std::thread::Builder::new()
            .name("support-socket".into())
            .spawn(move || this.run(epoch, pubsub_token));
    }

    pub fn close(&self) {
        self.epoch.fetch_add(1, Ordering::SeqCst);
    }

    fn active(&self, epoch: u64) -> bool {
        self.epoch.load(Ordering::SeqCst) == epoch
    }

    fn run(&self, epoch: u64, pubsub_token: String) {
        let mut attempt: u32 = 0;
        while self.active(epoch) {
            match self.connect_once(epoch, &pubsub_token) {
                Outcome::Rejected => {
                    if self.active(epoch) {
                        (self.on_signal)(Signal::Rejected);
                    }
                    return;
                }
                Outcome::Dropped { subscribed } => {
                    attempt = if subscribed { 1 } else { attempt + 1 };
                }
            }
            let cap = (RECONNECT_BASE_DELAY_MS << attempt.min(RECONNECT_MAX_DOUBLINGS))
                .min(MAX_RECONNECT_DELAY_MS);
            let delay = RECONNECT_BASE_DELAY_MS + (random() * cap as f64) as u64;
            let until = Instant::now() + Duration::from_millis(delay);
            while self.active(epoch) && Instant::now() < until {
                std::thread::sleep(RECONNECT_WAIT_STEP);
            }
        }
    }

    fn connect_once(&self, epoch: u64, pubsub_token: &str) -> Outcome {
        let dropped = Outcome::Dropped { subscribed: false };
        let url = format!("{}/cable", base_url().replacen("http", "ws", 1));
        let Ok(parsed) = reqwest::Url::parse(&url) else {
            return dropped;
        };
        let stream = match open_stream(&parsed) {
            Ok(stream) => stream,
            Err(error) => {
                log::warn!("Support socket: {error}");
                return dropped;
            }
        };
        let Ok(mut request) = url.as_str().into_client_request() else {
            return dropped;
        };
        if let Ok(origin) = base_url().parse::<tungstenite::http::HeaderValue>() {
            request.headers_mut().insert("Origin", origin);
        }
        let mut socket = match tungstenite::client::client(request, stream) {
            Ok((socket, _)) => socket,
            Err(error) => {
                log::warn!("Support socket: {error}");
                return dropped;
            }
        };
        let _ = socket.get_ref().tcp().set_read_timeout(Some(POLL));
        let identifier =
            json!({ "channel": "RoomChannel", "pubsub_token": pubsub_token }).to_string();
        let command = |command: &str, data: Option<&str>| {
            let mut frame = json!({ "command": command, "identifier": identifier });
            if let Some(data) = data {
                frame["data"] = json!(data);
            }
            Frame::Text(frame.to_string().into())
        };
        let presence = json!({ "action": "update_presence" }).to_string();
        let mut subscribed = false;
        let mut last_frame = Instant::now();
        let mut next_presence = Instant::now() + PRESENCE_INTERVAL;
        loop {
            if !self.active(epoch) {
                let _ = socket.close(None);
                return Outcome::Dropped { subscribed };
            }
            if last_frame.elapsed() > SILENCE_LIMIT {
                return Outcome::Dropped { subscribed };
            }
            if subscribed && Instant::now() >= next_presence {
                next_presence = Instant::now() + PRESENCE_INTERVAL;
                let _ = socket.send(command("message", Some(&presence)));
            }
            match socket.read() {
                Ok(Frame::Text(text)) => {
                    last_frame = Instant::now();
                    let Ok(frame) = serde_json::from_str::<Value>(text.as_str()) else {
                        continue;
                    };
                    match frame.get("type").and_then(Value::as_str) {
                        Some("welcome") => {
                            let _ = socket.send(command("subscribe", None));
                        }
                        Some("confirm_subscription") => {
                            subscribed = true;
                            let _ = socket.send(command("message", Some(&presence)));
                            (self.on_signal)(Signal::Subscribed);
                        }
                        Some("reject_subscription") => return Outcome::Rejected,
                        Some("disconnect") => return Outcome::Dropped { subscribed },
                        Some(_) => {}
                        None => {
                            let message = frame.get("message");
                            let name = message.and_then(|m| m.get("event")).and_then(Value::as_str);
                            if let (Some(name), Some(message)) = (name, message) {
                                (self.on_signal)(Signal::Event(Event {
                                    name: name.to_string(),
                                    data: message.get("data").cloned().unwrap_or(Value::Null),
                                }));
                            }
                        }
                    }
                }
                Ok(_) => last_frame = Instant::now(),
                Err(error) if is_timeout(&error) => {}
                Err(tungstenite::Error::Io(e)) if e.kind() == ErrorKind::Interrupted => {}
                Err(error) => {
                    if self.active(epoch) {
                        log::warn!("Support socket: {error}");
                    }
                    return Outcome::Dropped { subscribed };
                }
            }
        }
    }
}

enum Outcome {
    Dropped { subscribed: bool },
    Rejected,
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUPPORT: &str = "HYDRASUP";

    fn team(content: &str, extra: Value) -> Value {
        let mut message = json!({
            "id": 7,
            "content": content,
            "message_type": 1,
            "created_at": 1_765_000_000,
            "sender": { "available_name": "Serah", "thumbnail": "" },
        });
        if let (Some(message), Some(extra)) = (message.as_object_mut(), extra.as_object()) {
            for (key, value) in extra {
                message.insert(key.clone(), value.clone());
            }
        }
        message
    }

    #[test]
    fn team_markdown_is_drawn_not_shown() {
        let value = team("olá\\\nveja <https://hydrarecap.com/recap>", json!({}));
        let (info, dto) = parse_message(&value, SUPPORT).unwrap();
        assert!(info.from_team);
        assert_eq!(dto.body, "olá\nveja https://hydrarecap.com/recap");
        let runs = dto.rich.unwrap();
        assert_eq!(
            runs[0].style.link.as_deref(),
            Some("https://hydrarecap.com/recap")
        );
        assert_eq!(dto.sender_name.as_deref(), Some("Serah"));
    }

    #[test]
    fn the_users_text_stays_as_typed() {
        let value = json!({ "id": 3, "content": "a *b* \\c", "message_type": 0 });
        let (_, dto) = parse_message(&value, SUPPORT).unwrap();
        assert_eq!(dto.body, "a *b* \\c");
        assert!(dto.rich.is_none());
    }

    #[test]
    fn videos_and_files_are_files_with_names() {
        let value = team(
            "",
            json!({ "attachments": [
                { "id": 1, "file_type": "video", "content_type": "video/mp4", "file_size": 2048,
                  "data_url": "https://cw.test/rails/active_storage/blobs/redirect/abc/clip%20one.mp4" },
                { "id": 2, "file_type": "file", "content_type": "application/zip",
                  "data_url": "https://cw.test/x/hydra-logs.zip?disposition=attachment" },
                { "id": 3, "file_type": "location", "data_url": "https://maps.test" },
            ] }),
        );
        let (_, dto) = parse_message(&value, SUPPORT).unwrap();
        let files = dto.files.unwrap();
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].name, "clip one.mp4");
        assert_eq!(files[0].size, Some(2048));
        assert_eq!(files[0].kind(), crate::chat::ChatFileKind::Video);
        assert_eq!(files[1].name, "hydra-logs.zip");
        assert!(dto.attachments.is_none());
    }

    #[test]
    fn replies_and_deleted_messages() {
        let reply = team("sim", json!({ "content_attributes": { "in_reply_to": 5 } }));
        assert_eq!(
            parse_message(&reply, SUPPORT).unwrap().1.reply_to_seq,
            Some(5)
        );
        let deleted = team(
            "This message was deleted",
            json!({ "content_attributes": { "deleted": true } }),
        );
        let (_, dto) = parse_message(&deleted, SUPPORT).unwrap();
        assert!(dto.hidden);
        assert!(dto.body.is_empty());
    }

    #[test]
    fn options_forms_and_email_asks() {
        let options = team(
            "Which one?",
            json!({
                "content_type": "input_select",
                "content_attributes": {
                    "items": [{ "title": "Downloads", "value": "dl" }, { "title": "Account", "value": "acc" }],
                    "submitted_values": [{ "title": "Account", "value": "acc" }],
                },
            }),
        );
        let ChatMessageKind::Options(o) = parse_message(&options, SUPPORT).unwrap().1.kind else {
            panic!("options")
        };
        assert_eq!(o.items.len(), 2);
        assert_eq!(o.selected.as_deref(), Some("Account"));

        let form = team(
            "",
            json!({
                "content_type": "form",
                "content_attributes": { "items": [
                    { "name": "os", "label": "System", "type": "select",
                      "options": [{ "label": "Windows", "value": "win" }] },
                    { "name": "mail", "label": "Email", "type": "email", "required": true },
                ] },
            }),
        );
        let ChatMessageKind::Form(f) = parse_message(&form, SUPPORT).unwrap().1.kind else {
            panic!("form")
        };
        assert_eq!(f.fields.len(), 2);
        assert!(f.fields[1].required);
        assert!(matches!(&f.fields[0].kind, ChatFormFieldKind::Select(o) if o[0].value == "win"));
        assert!(f.submitted.is_none());

        let email = team(
            "Get notified by email",
            json!({ "content_type": "input_email", "message_type": 3,
                    "content_attributes": { "submitted_email": "a@b.c" } }),
        );
        assert_eq!(
            parse_message(&email, SUPPORT).unwrap().1.kind,
            ChatMessageKind::EmailAsk(Some("a@b.c".into()))
        );
    }

    #[test]
    fn cards_keep_only_link_targets() {
        let cards = team(
            "",
            json!({
                "content_type": "cards",
                "content_attributes": { "items": [{
                    "title": "Guide", "description": "How to", "media_url": "https://img.test/a.png",
                    "actions": [
                        { "type": "link", "text": "Open", "uri": "https://hydra.test/guide" },
                        { "type": "postback", "text": "Thanks", "payload": "THANKS" },
                    ],
                }] },
            }),
        );
        let ChatMessageKind::Cards(cards) = parse_message(&cards, SUPPORT).unwrap().1.kind else {
            panic!("cards")
        };
        assert_eq!(
            cards[0].actions[0].link.as_deref(),
            Some("https://hydra.test/guide")
        );
        assert_eq!(cards[0].actions[1].link, None);
    }

    fn at(day: u32, hour: u32, minute: u32) -> chrono::DateTime<chrono::Utc> {
        use chrono::TimeZone;
        // 2026-12-06 is a Sunday
        chrono::Utc
            .with_ymd_and_hms(2026, 12, 6 + day, hour, minute, 0)
            .unwrap()
    }

    fn hours() -> Hours {
        Hours::parse(Some(&json!({
            "reply_time": "in_a_few_hours",
            "working_hours_enabled": true,
            "utc_off_set": "-03:00",
            "working_hours": [
                { "day_of_week": 0, "closed_all_day": true },
                { "day_of_week": 1, "open_hour": 9, "open_minutes": 0, "close_hour": 18, "close_minutes": 0 },
                { "day_of_week": 2, "open_hour": 9, "open_minutes": 0, "close_hour": 18, "close_minutes": 0 },
            ],
        })))
    }

    #[test]
    fn business_hours_in_the_inboxs_zone() {
        let hours = hours();
        assert_eq!(hours.reply_time, ReplyTime::Hours);
        assert_eq!(hours.utc_offset_minutes, -180);
        // Monday 12:00 UTC is 09:00 in the inbox
        assert!(hours.is_open(at(1, 12, 0)));
        assert!(!hours.is_open(at(1, 11, 59)));
        assert_eq!(hours.back(at(1, 11, 30)), Back::InMinutes(30));
        assert_eq!(hours.back(at(1, 6, 0)), Back::InHours(6));
        // Sunday 15:00 in the inbox: Monday opens tomorrow at 9
        assert_eq!(hours.back(at(0, 18, 0)), Back::Tomorrow);
        // Tuesday evening: nothing open until next Monday
        assert_eq!(hours.back(at(2, 23, 0)), Back::Soon);
    }

    #[test]
    fn files_the_inbox_takes() {
        assert!(accepts_file("clip.mp4", content_type_for("clip.mp4")));
        assert!(accepts_file(
            "hydra-logs.zip",
            content_type_for("hydra-logs.zip")
        ));
        assert!(accepts_file("notes.log", content_type_for("notes.log")));
        assert!(!accepts_file("setup.exe", content_type_for("setup.exe")));
        assert!(!accepts_file("logs.gz", "application/gzip"));
    }

    #[test]
    fn cut_keeps_whole_characters() {
        assert_eq!(cut("ação".to_string(), 2), "a");
        assert_eq!(parse_utc_offset("+05:30"), Some(330));
    }
}
