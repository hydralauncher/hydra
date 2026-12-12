//! Chat messages grouped by local day, then by sender runs no more than five
//! minutes apart.

use chrono::TimeZone;

use super::time::parse_in;
use super::types::{ChatMessage, ChatMessageDay, ChatMessageGroup, ChatMessageKind};

/// Consecutive messages further apart start a new group.
pub const GROUP_GAP_MS: i64 = 5 * 60 * 1000;

/// The groups in the system time zone. `split_before_id` starts a new group
/// at that message, for the "New messages" divider.
pub fn group_chat_messages(
    messages: &[ChatMessage],
    split_before_id: Option<&str>,
) -> Vec<ChatMessageDay> {
    group_chat_messages_in(messages, split_before_id, &chrono::Local)
}

/// [`group_chat_messages`] with the days taken in `tz` (tests use a fixed
/// offset).
pub fn group_chat_messages_in<Tz: TimeZone>(
    messages: &[ChatMessage],
    split_before_id: Option<&str>,
    tz: &Tz,
) -> Vec<ChatMessageDay> {
    let mut days: Vec<ChatMessageDay> = Vec::new();
    // The time of each message's createdAt, when readable.
    let mut times: Vec<Option<i64>> = Vec::with_capacity(messages.len());

    for (index, message) in messages.iter().enumerate() {
        let parsed = parse_in(&message.created_at, tz);
        let time = parsed.as_ref().map(|date| date.timestamp_millis());
        times.push(time);
        let date = parsed.map(|date| date.date_naive());
        let day_key = date.map_or_else(|| "Invalid Date".to_string(), |d| d.to_string());

        if days.last().is_none_or(|day| day.key != day_key) {
            days.push(ChatMessageDay {
                key: day_key,
                date,
                groups: Vec::new(),
            });
        }
        let day = days.last_mut().expect("a day was just pushed");

        let joins = day.groups.last().is_some_and(|group| {
            let previous = *group.messages.last().expect("groups are never empty");
            split_before_id != Some(message.id.as_str())
                && group.from_me == message.from_me
                // support: each team member's messages, and the rating
                // survey, stand apart
                && messages[previous].sender_name == message.sender_name
                && messages[previous].kind == ChatMessageKind::Message
                && message.kind == ChatMessageKind::Message
                && matches!((time, times[previous]), (Some(now), Some(before)) if now - before <= GROUP_GAP_MS)
        });

        if joins {
            day.groups
                .last_mut()
                .expect("checked above")
                .messages
                .push(index);
        } else {
            day.groups.push(ChatMessageGroup {
                key: message.id.clone(),
                from_me: message.from_me,
                messages: vec![index],
            });
        }
    }

    days
}
