//! The chat sidebar: the conversation list's width, order, filter and row
//! previews.

use std::collections::HashSet;

use super::dto::{ChatConversationDto, UserFriend};
use super::official::MAX_SAFE_INTEGER;
use super::time::{collapse_whitespace, js_round, js_trim, parse_ms};
use super::types::{ChatConversation, ChatConversationLastMessage};

/// Same limits as the main window's sidebar.
pub const CHAT_SIDEBAR_MIN_WIDTH: f64 = 200.0;
pub const CHAT_SIDEBAR_INITIAL_WIDTH: f64 = 250.0;
pub const CHAT_SIDEBAR_MAX_WIDTH: f64 = 450.0;
/// `localStorage` key of the width.
pub const CHAT_SIDEBAR_WIDTH_STORAGE_KEY: &str = "chatSidebarWidth";
/// Room the conversation keeps next to the sidebar.
pub const CHAT_CONVERSATION_MIN_WIDTH: f64 = 200.0;

/// The sidebar width within its limits and the window's. Pass
/// `f64::INFINITY` for "no window limit".
pub fn clamp_chat_sidebar_width(width: f64, window_width: f64) -> f64 {
    if !width.is_finite() {
        return CHAT_SIDEBAR_INITIAL_WIDTH;
    }
    let max_width = CHAT_SIDEBAR_MAX_WIDTH.min(window_width - CHAT_CONVERSATION_MIN_WIDTH);
    CHAT_SIDEBAR_MIN_WIDTH.max(js_round(width).min(max_width))
}

/// Whether `friend` is the Hydra team's one-way conversation.
pub fn is_official_account(friend: &UserFriend) -> bool {
    friend.is_official
}

/// The loaded (or live) history's last message, else the one the
/// conversation list reported.
pub fn get_latest_message(conversation: &ChatConversation) -> Option<ChatConversationLastMessage> {
    let listed = conversation.last_message.as_ref();
    let Some(last) = conversation.messages.last() else {
        return listed.cloned();
    };
    // A pending message has no seq yet: it is newer than anything stored.
    if let (Some(listed), Some(seq)) = (listed, last.seq)
        && seq < listed.seq
    {
        return Some(listed.clone());
    }
    Some(ChatConversationLastMessage {
        seq: last.seq.unwrap_or(MAX_SAFE_INTEGER),
        from_me: last.from_me,
        text: last.text.clone(),
        created_at: last.created_at.clone(),
        is_hidden: last.is_hidden,
        attachment_count: last.attachment_count() as u32,
    })
}

/// The order [`sort_conversations_by_activity`] gives, as indexes: the
/// official conversation pinned first, then most recent activity; a
/// conversation with no message yet stays at the top; ties keep their order.
pub fn conversation_order_by_activity(conversations: &[ChatConversation]) -> Vec<usize> {
    let activity = |conversation: &ChatConversation| -> f64 {
        let created_at = get_latest_message(conversation).map(|m| m.created_at);
        match created_at.as_deref() {
            None | Some("") => f64::INFINITY,
            Some(text) => parse_ms(text).map_or(0.0, |ms| ms as f64),
        }
    };
    let mut keyed: Vec<(usize, u8, f64)> = conversations
        .iter()
        .enumerate()
        .map(|(index, c)| (index, u8::from(c.friend.is_official), activity(c)))
        .collect();
    keyed.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then(b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal))
            .then(a.0.cmp(&b.0))
    });
    keyed.into_iter().map(|(index, ..)| index).collect()
}

pub fn sort_conversations_by_activity(
    conversations: &[ChatConversation],
) -> Vec<&ChatConversation> {
    conversation_order_by_activity(conversations)
        .into_iter()
        .map(|index| &conversations[index])
        .collect()
}

/// Whether a friend's name contains the query ([`filter_conversations`]'
/// test).
pub fn matches_conversation_query(display_name: &str, query: &str) -> bool {
    let normalized = js_trim(query).to_lowercase();
    normalized.is_empty() || display_name.to_lowercase().contains(&normalized)
}

/// Names containing the query, in their order.
pub fn filter_conversations<'a>(
    conversations: impl IntoIterator<Item = &'a ChatConversation>,
    query: &str,
) -> Vec<&'a ChatConversation> {
    conversations
        .into_iter()
        .filter(|c| matches_conversation_query(&c.friend.display_name, query))
        .collect()
}

/// Ctrl+Tab (step 1) or Ctrl+Shift+Tab (-1), wrapping around; None when
/// there is no other conversation.
pub fn get_adjacent_conversation_id<S: AsRef<str>>(
    ids: &[S],
    active_id: Option<&str>,
    step: i32,
) -> Option<String> {
    if ids.len() < 2 {
        return None;
    }
    let index = active_id.and_then(|active| ids.iter().position(|id| id.as_ref() == active));
    let Some(index) = index else {
        let end = if step == 1 { ids.first() } else { ids.last() };
        return end.map(|id| id.as_ref().to_string());
    };
    let len = ids.len() as i64;
    let next = (index as i64 + step as i64).rem_euclid(len) as usize;
    Some(ids[next].as_ref().to_string())
}

/// The row's last message; `from_me` is by sender.
pub fn to_conversation_last_message(dto: &ChatConversationDto) -> ChatConversationLastMessage {
    let last = &dto.last_message;
    ChatConversationLastMessage {
        seq: last.seq,
        from_me: last.sender_id != dto.friend_id,
        text: last.body.clone(),
        created_at: last.created_at.clone(),
        is_hidden: last.hidden,
        attachment_count: last.attachment_count.unwrap_or(0),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChatConversationPreview {
    Text { text: String, from_me: bool },
    Images { count: u32, from_me: bool },
    Removed,
}

/// What the row shows under the name.
pub fn get_conversation_preview(
    conversation: &ChatConversation,
) -> Option<ChatConversationPreview> {
    let latest = get_latest_message(conversation)?;
    if latest.is_hidden {
        return Some(ChatConversationPreview::Removed);
    }
    let text = collapse_whitespace(&latest.text);
    if !text.is_empty() {
        return Some(ChatConversationPreview::Text {
            text,
            from_me: latest.from_me,
        });
    }
    (latest.attachment_count > 0).then_some(ChatConversationPreview::Images {
        count: latest.attachment_count,
        from_me: latest.from_me,
    })
}

/// Drops, in place, conversations opened from the picker and left without
/// a message, draft or unread message, once another one is active. Returns
/// whether any went.
pub fn drop_abandoned_conversations(
    conversations: &mut Vec<ChatConversation>,
    active_id: Option<&str>,
    keep_ids: &HashSet<String>,
) -> bool {
    let before = conversations.len();
    conversations.retain(|c| {
        Some(c.friend.id.as_str()) == active_id
            || keep_ids.contains(&c.friend.id)
            || !c.messages.is_empty()
            || c.last_message.is_some()
            || c.unread_count > 0
            || !js_trim(&c.draft).is_empty()
            || !c.draft_images.is_empty()
    });
    conversations.len() != before
}
