//! Chat limits: message length, the send rate limit and reports.

use super::time::{is_js_whitespace, js_length, js_trim};

// ---- message length ----------------------------------------------------

/// The API rejects longer messages (CHAT_MESSAGE_MAX_LENGTH in hydra-api).
pub const CHAT_MESSAGE_MAX_LENGTH: usize = 2_000;

/// The length counter shows from this share of the limit.
const COUNTER_THRESHOLD: f64 = 0.9;

/// The length the API checks, in UTF-16 code units, after trimming like JS
/// does.
pub fn get_message_length(draft: &str) -> usize {
    js_length(js_trim(draft))
}

pub fn should_show_length_counter(length: usize) -> bool {
    length as f64 >= CHAT_MESSAGE_MAX_LENGTH as f64 * COUNTER_THRESHOLD
}

/// The part of `draft` past the limit as a `[start, end)` range of **byte**
/// offsets into `draft` (the limit itself counts UTF-16 units like the API);
/// None within the limit.
pub fn get_overflow_range(draft: &str) -> Option<(usize, usize)> {
    let trimmed = js_trim(draft);
    if js_length(trimmed) <= CHAT_MESSAGE_MAX_LENGTH {
        return None;
    }
    let leading = draft.len() - draft.trim_start_matches(is_js_whitespace).len();
    let mut units = 0;
    let mut start = trimmed.len();
    for (offset, c) in trimmed.char_indices() {
        if units >= CHAT_MESSAGE_MAX_LENGTH {
            start = offset;
            break;
        }
        units += c.len_utf16();
    }
    Some((leading + start, leading + trimmed.len()))
}

// ---- send rate limit ---------------------------------------------------

/// The API allows 20 messages per 10 seconds per user, in fixed windows.
pub const CHAT_RATE_LIMIT_WINDOW_MS: i64 = 10_000;

/// Floor for the countdown, so a late 429 still shows the user something.
const MIN_COOLDOWN_MS: i64 = 1_000;

/// A send cooldown (milliseconds since the epoch).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChatSendCooldown {
    pub started_at: i64,
    pub until: i64,
}

/// The window a send at `now` falls into.
pub fn get_rate_limit_window_start(window_start: Option<i64>, now: i64) -> i64 {
    match window_start {
        Some(start) if now - start < CHAT_RATE_LIMIT_WINDOW_MS => start,
        _ => now,
    }
}

/// The cooldown after a send in the window opened at `window_start` hit the
/// limit.
pub fn create_send_cooldown(window_start: i64, now: i64) -> ChatSendCooldown {
    ChatSendCooldown {
        started_at: now,
        until: (window_start + CHAT_RATE_LIMIT_WINDOW_MS).max(now + MIN_COOLDOWN_MS),
    }
}

/// Whole seconds left until `until`, rounded up.
pub fn cooldown_seconds_left(until: i64, now: i64) -> i64 {
    ((until - now) as f64 / 1000.0).ceil().max(0.0) as i64
}

// ---- reports -----------------------------------------------------------

/// The reasons the API accepts, in the dialog's order (also the
/// `report_reason_*` translation key suffixes).
pub const CHAT_REPORT_REASONS: [&str; 7] = [
    "harassment",
    "scam",
    "sexual_content",
    "hate",
    "self_harm",
    "personal_information",
    "other",
];

pub const CHAT_REPORT_DESCRIPTION_MAX_LENGTH: usize = 500;

const RATE_LIMITED_ERROR: &str = "chat/rate-limited";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatReportErrorKind {
    Failed,
    RateLimited,
}

/// The report error, from the error's message (`ApiError::to_string()`
/// carries the API's code).
pub fn get_report_error_kind(error_message: &str) -> ChatReportErrorKind {
    if error_message.contains(RATE_LIMITED_ERROR) {
        ChatReportErrorKind::RateLimited
    } else {
        ChatReportErrorKind::Failed
    }
}
