//! Screenshot comments: the model, optimistic writes replayed over pages in
//! flight, votes, the body normalization and the composer state.

use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use super::feed::{Author, Screenshot};

fn millis<'de, D: Deserializer<'de>>(deserializer: D) -> Result<i64, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(match value {
        Value::Number(n) => n.as_f64().map(|f| f as i64).unwrap_or_default(),
        Value::String(s) => crate::library::parse_iso_millis(&s).unwrap_or_default(),
        _ => 0,
    })
}

fn opt_millis<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<i64>, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(match value {
        Value::Number(n) => n.as_f64().map(|f| f as i64),
        Value::String(s) => crate::library::parse_iso_millis(&s),
        _ => None,
    })
}

/// A comment on a screenshot.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Comment {
    pub id: String,
    pub body_html: String,
    #[serde(deserialize_with = "millis")]
    pub created_at: i64,
    #[serde(deserialize_with = "opt_millis")]
    pub edited_at: Option<i64>,
    pub author: Author,
    pub upvotes: i64,
    pub downvotes: i64,
    /// "UPVOTE" | "DOWNVOTE"
    pub my_vote: Option<String>,
    pub is_hidden: bool,
    pub is_own: bool,
    pub can_delete: bool,
    pub moderation: Option<String>,
}

impl Comment {
    pub fn from_value(value: &Value) -> Option<Comment> {
        let comment: Comment = serde_json::from_value(value.clone()).ok()?;
        (!comment.id.is_empty()).then_some(comment)
    }

    pub fn is_pending(&self) -> bool {
        self.id.starts_with("pending:")
    }
}

/// A page of comments.
#[derive(Clone, Debug, Default)]
pub struct CommentsPage {
    pub items: Vec<Comment>,
    pub total: i64,
    pub next_cursor: Option<String>,
}

/// `HYDRA_DEV_COMMENT_HTML=["<p>…</p>", …]` (dev only): each body becomes a
/// comment in front of a page's first comment (a copy of it with that
/// body), to check how the rich text renders. Nothing is sent.
fn with_dev_comments(mut items: Vec<Comment>) -> Vec<Comment> {
    let Some(bodies) = std::env::var("HYDRA_DEV_COMMENT_HTML")
        .ok()
        .and_then(|v| serde_json::from_str::<Vec<String>>(&v).ok())
    else {
        return items;
    };
    let Some(first) = items.first().cloned() else {
        return items;
    };
    if first.id.starts_with("dev-comment-") {
        return items;
    }
    for (i, body) in bodies.into_iter().enumerate().rev() {
        items.insert(
            0,
            Comment {
                id: format!("dev-comment-{i}"),
                body_html: body,
                ..first.clone()
            },
        );
    }
    items
}

impl CommentsPage {
    pub fn from_value(value: &Value) -> CommentsPage {
        CommentsPage {
            items: with_dev_comments(
                value
                    .get("items")
                    .and_then(Value::as_array)
                    .map(|items| items.iter().filter_map(Comment::from_value).collect())
                    .unwrap_or_default(),
            ),
            total: value.get("total").and_then(Value::as_f64).unwrap_or(0.0) as i64,
            next_cursor: value
                .get("nextCursor")
                .and_then(Value::as_str)
                .filter(|c| !c.is_empty())
                .map(str::to_string),
        }
    }
}

/// A comment shown while it is being posted.
pub fn pending_comment(id: String, body_html: String, author: Author, now: i64) -> Comment {
    Comment {
        id,
        body_html,
        created_at: now,
        author,
        is_own: true,
        ..Comment::default()
    }
}

/// A partial [`Comment`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CommentPatch {
    pub body_html: Option<String>,
    pub edited_at: Option<Option<i64>>,
    pub is_hidden: Option<bool>,
    pub moderation: Option<Option<String>>,
    pub upvotes: Option<i64>,
    pub downvotes: Option<i64>,
    pub my_vote: Option<Option<String>>,
}

impl CommentPatch {
    pub fn apply(&self, c: &mut Comment) {
        if let Some(v) = &self.body_html {
            c.body_html = v.clone();
        }
        if let Some(v) = self.edited_at {
            c.edited_at = v;
        }
        if let Some(v) = self.is_hidden {
            c.is_hidden = v;
        }
        if let Some(v) = &self.moderation {
            c.moderation = v.clone();
        }
        if let Some(v) = self.upvotes {
            c.upvotes = v;
        }
        if let Some(v) = self.downvotes {
            c.downvotes = v;
        }
        if let Some(v) = &self.my_vote {
            c.my_vote = v.clone();
        }
    }
}

/// The fields an edit changes.
pub fn edit_patch(updated: &Comment) -> CommentPatch {
    CommentPatch {
        body_html: Some(updated.body_html.clone()),
        edited_at: Some(updated.edited_at),
        is_hidden: Some(updated.is_hidden),
        moderation: updated.moderation.clone().map(Some),
        ..CommentPatch::default()
    }
}

/// The patch for a vote: voting the same way again removes the vote.
pub fn voted(comment: &Comment, vote: &str) -> CommentPatch {
    let removing = comment.my_vote.as_deref() == Some(vote);
    let my_vote = (!removing).then(|| vote.to_string());
    let (mut up, mut down) = (comment.upvotes, comment.downvotes);
    match comment.my_vote.as_deref() {
        Some("UPVOTE") => up -= 1,
        Some("DOWNVOTE") => down -= 1,
        _ => {}
    }
    match my_vote.as_deref() {
        Some("UPVOTE") => up += 1,
        Some("DOWNVOTE") => down += 1,
        _ => {}
    }
    CommentPatch {
        upvotes: Some(up.max(0)),
        downvotes: Some(down.max(0)),
        my_vote: Some(my_vote),
        ..CommentPatch::default()
    }
}

/// An optimistic comment write, replayed over pages loaded while it was in
/// flight.
#[derive(Clone, Debug, PartialEq)]
pub enum CommentWrite {
    Create(Comment),
    /// a pending comment replaced by the posted one
    Replace {
        id: String,
        comment: Comment,
    },
    Patch {
        id: String,
        patch: CommentPatch,
    },
    Delete(String),
}

/// Applies a write to a page; created comments only with `include_created`.
pub fn apply_write(comments: &mut Vec<Comment>, write: &CommentWrite, include_created: bool) {
    match write {
        CommentWrite::Create(comment) => {
            if include_created && !comments.iter().any(|c| c.id == comment.id) {
                comments.insert(0, comment.clone());
            }
        }
        CommentWrite::Replace { id, comment } => {
            if !comments.iter().any(|c| &c.id == id) {
                apply_write(
                    comments,
                    &CommentWrite::Create(comment.clone()),
                    include_created,
                );
                return;
            }
            comments.retain(|c| c.id != comment.id);
            for c in comments.iter_mut().filter(|c| &c.id == id) {
                *c = comment.clone();
            }
        }
        CommentWrite::Patch { id, patch } => {
            for c in comments.iter_mut().filter(|c| &c.id == id) {
                patch.apply(c);
            }
        }
        CommentWrite::Delete(id) => comments.retain(|c| &c.id != id),
    }
}

/// Replays the writes newer than `since_version`: (delta in length, whether
/// any write was later).
pub fn replay_writes(
    comments: &mut Vec<Comment>,
    writes: &[(u64, CommentWrite)],
    since_version: u64,
    include_created: bool,
) -> (i64, bool) {
    let before = comments.len() as i64;
    let mut later = false;
    for (version, write) in writes {
        if *version <= since_version {
            continue;
        }
        later = true;
        apply_write(comments, write, include_created);
    }
    (comments.len() as i64 - before, later)
}

static LINE_BREAK_RUN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(?:<br\s*/?>\s*){2,}").unwrap());
static PARAGRAPH_LEADING_BREAKS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<p>(?:\s*<br\s*/?>)+").unwrap());
static PARAGRAPH_TRAILING_BREAKS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(?:<br\s*/?>\s*)+</p>").unwrap());
const EMPTY_PARAGRAPH: &str = r"<p>(?:\s|&nbsp;|<br\s*/?>)*</p>\s*";
static EMPTY_PARAGRAPH_RUN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!("(?i)(?:{EMPTY_PARAGRAPH}){{2,}}")).unwrap());
static EDGE_EMPTY_PARAGRAPHS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        "(?i)^(?:{EMPTY_PARAGRAPH})+|(?:{EMPTY_PARAGRAPH})+$"
    ))
    .unwrap()
});

/// Normalizes a comment body: LF line endings, runs of line breaks and of
/// empty paragraphs collapsed, empty paragraphs at either end removed.
pub fn normalize_body(body: &str) -> String {
    let body = body.replace("\r\n", "\n");
    let body = LINE_BREAK_RUN.replace_all(&body, "<br>");
    let body = PARAGRAPH_LEADING_BREAKS.replace_all(&body, "<p>");
    let body = PARAGRAPH_TRAILING_BREAKS.replace_all(&body, "</p>");
    let body = EMPTY_PARAGRAPH_RUN.replace_all(&body, "<p></p>");
    let body = body.trim();
    let body = EDGE_EMPTY_PARAGRAPHS.replace_all(body, "");
    body.trim().to_string()
}

/// The composer state: "ready" | "signed_out" | "turned_off" |
/// "unavailable" | "not_allowed"
pub fn composer_state(screenshot: &Screenshot, signed_in: bool) -> &'static str {
    if !screenshot.is_approved() {
        "unavailable"
    } else if !screenshot.comments_enabled {
        "turned_off"
    } else if !signed_in {
        "signed_out"
    } else if !screenshot.can_comment {
        "not_allowed"
    } else {
        "ready"
    }
}

/// The notice key of a composer state (empty when ready).
pub fn composer_notice_key(state: &str) -> &'static str {
    match state {
        "signed_out" => "comments_sign_in_hint",
        "turned_off" => "comments_turned_off",
        "unavailable" => "comments_unavailable",
        "not_allowed" => "comments_not_allowed",
        _ => "",
    }
}

/// The toast key for a comment write that failed (None: handled as an
/// access error or comment-not-found by the caller).
pub fn write_error_key(code: Option<&str>, fallback: &'static str) -> &'static str {
    match code {
        Some("screenshots/comments-disabled") => "comments_turned_off",
        Some("screenshots/comment-not-allowed") => "comment_not_allowed",
        Some("screenshots/comment-rate-limited") => "comment_rate_limited",
        Some("screenshots/moderation-in-progress") => "moderation_in_progress",
        Some("screenshots/comment-rate-limit-unavailable") => "comments_temporarily_unavailable",
        Some("screenshots/comment-not-found") => "comment_unavailable",
        _ => fallback,
    }
}
