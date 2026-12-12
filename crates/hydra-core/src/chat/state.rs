//! Turning API messages into the window's messages and updating a
//! conversation's list. The update functions change the list in place and
//! return whether anything matched.

use std::collections::HashMap;

use super::dto::{ChatAttachmentDto, ChatMessageDto, ChatPendingMessageDto, ChatReactionDto};
use super::reactions::merge_reactions;
use super::types::{
    ChatAttachment, ChatFailure, ChatMessage, ChatMessageReply, ChatMessageStatus, ChatReaction,
    QuotedMessage,
};

pub fn to_chat_attachments(dtos: &[ChatAttachmentDto]) -> Vec<ChatAttachment> {
    dtos.iter()
        .map(|dto| ChatAttachment {
            id: dto.id.clone(),
            content_type: dto.content_type.clone(),
            width: dto.width,
            height: dto.height,
            spoiler: dto.spoiler,
            url: dto.url.clone(),
            local_url: None,
        })
        .collect()
}

/// A reaction not from the friend is the user's.
pub fn to_chat_reactions(dtos: &[ChatReactionDto], friend_id: &str) -> Vec<ChatReaction> {
    dtos.iter()
        .map(|dto| ChatReaction {
            emoji: Some(dto.emoji.clone()),
            from_me: dto.user_id != friend_id,
            updated_at: dto.updated_at.clone(),
            is_pending: false,
        })
        .collect()
}

fn to_chat_message_reply(dto: &ChatMessageDto, friend_id: &str) -> Option<ChatMessageReply> {
    let seq = dto.reply_to_seq.filter(|seq| *seq != 0)?;
    Some(ChatMessageReply {
        seq,
        quoted: dto.reply_to.as_ref().map(|reply| QuotedMessage {
            from_me: reply.sender_id != friend_id,
            text: reply.body.clone(),
            is_hidden: reply.hidden,
            attachment_count: reply.attachment_count.unwrap_or(0),
        }),
    })
}

pub fn to_chat_message(dto: &ChatMessageDto, friend_id: &str, from_history: bool) -> ChatMessage {
    ChatMessage {
        id: dto.client_nonce.clone(),
        client_nonce: dto.client_nonce.clone(),
        seq: Some(dto.seq),
        from_me: dto.sender_id != friend_id,
        text: dto.body.clone(),
        created_at: dto.created_at.clone(),
        status: ChatMessageStatus::Sent,
        is_hidden: dto.hidden,
        reply_to: to_chat_message_reply(dto, friend_id),
        reactions: dto
            .reactions
            .as_ref()
            .map(|reactions| to_chat_reactions(reactions, friend_id)),
        from_history,
        attachments: dto
            .attachments
            .as_ref()
            .filter(|attachments| !attachments.is_empty())
            .map(|attachments| to_chat_attachments(attachments)),
        upload_progress: None,
        failure: None,
        sender_name: dto.sender_name.clone(),
        sender_avatar_url: dto.sender_avatar_url.clone(),
        kind: dto.kind.clone(),
        rich: dto.rich.clone(),
        files: dto.files.clone(),
    }
}

/// The user's own message with images the server holds.
pub fn to_pending_chat_message(dto: &ChatPendingMessageDto) -> ChatMessage {
    use super::dto::ChatPendingMessageStatus as Held;
    ChatMessage {
        id: dto.client_nonce.clone(),
        client_nonce: dto.client_nonce.clone(),
        seq: None,
        from_me: true,
        text: dto.body.clone(),
        created_at: dto.created_at.clone(),
        status: match dto.status {
            Held::Checking => ChatMessageStatus::Checking,
            Held::Blocked => ChatMessageStatus::Blocked,
            Held::Failed => ChatMessageStatus::Failed,
        },
        reply_to: dto
            .reply_to_seq
            .filter(|seq| *seq != 0)
            .map(|seq| ChatMessageReply { seq, quoted: None }),
        attachments: Some(to_chat_attachments(&dto.attachments)),
        from_history: true,
        ..Default::default()
    }
}

/// Only stored, visible messages can be replied to.
pub fn create_reply(target: &ChatMessage) -> Option<ChatMessageReply> {
    let seq = target.seq?;
    if target.is_hidden {
        return None;
    }
    Some(ChatMessageReply {
        seq,
        quoted: Some(QuotedMessage {
            from_me: target.from_me,
            text: target.text.clone(),
            is_hidden: false,
            attachment_count: target.attachment_count() as u32,
        }),
    })
}

/// A message the user just wrote. `created_at` None is now.
pub fn create_pending_message(
    text: &str,
    client_nonce: &str,
    created_at: Option<String>,
    reply_to: Option<ChatMessageReply>,
    attachments: Vec<ChatAttachment>,
) -> ChatMessage {
    let has_attachments = !attachments.is_empty();
    ChatMessage {
        id: client_nonce.to_string(),
        client_nonce: client_nonce.to_string(),
        seq: None,
        from_me: true,
        text: text.to_string(),
        created_at: created_at.unwrap_or_else(crate::library_actions::now_iso),
        status: ChatMessageStatus::Pending,
        reply_to,
        attachments: has_attachments.then_some(attachments),
        upload_progress: has_attachments.then_some(0.0),
        ..Default::default()
    }
}

/// The sender's local copies stay on the stored images.
/// Attachments match by id, else by position when the counts agree.
pub fn keep_local_copies(incoming: &mut [ChatAttachment], existing: &[ChatAttachment]) {
    let same_length = existing.len() == incoming.len();
    for (index, attachment) in incoming.iter_mut().enumerate() {
        let previous = existing
            .iter()
            .find(|current| current.id == attachment.id)
            .or_else(|| same_length.then(|| &existing[index]));
        let Some(previous) = previous else { continue };
        let Some(local) = &previous.local_url else {
            continue;
        };
        attachment.local_url = Some(local.clone());
        attachment.width = attachment.width.or(previous.width);
        attachment.height = attachment.height.or(previous.height);
    }
}

/// A stored message replaces the optimistic copy with the same nonce,
/// duplicates collapse, stored messages are in seq order and unsent ones
/// follow in the order they were written.
pub fn merge_chat_messages(current: &mut Vec<ChatMessage>, incoming: Vec<ChatMessage>) {
    let mut ordered: Vec<ChatMessage> = Vec::with_capacity(current.len() + incoming.len());
    let mut index: HashMap<String, usize> = HashMap::new();
    for message in current.drain(..) {
        match index.get(&message.client_nonce) {
            Some(&at) => ordered[at] = message,
            None => {
                index.insert(message.client_nonce.clone(), ordered.len());
                ordered.push(message);
            }
        }
    }

    for mut message in incoming {
        let at = index.get(&message.client_nonce).copied();
        if let Some(existing) = at.map(|at| &ordered[at]) {
            if let Some(known) = &existing.reactions {
                // Realtime messages carry no reactions; keep the ones known.
                message.reactions = Some(match &message.reactions {
                    Some(stored) => merge_reactions(known, stored, false),
                    None => known.clone(),
                });
            }
            if let (Some(existing_attachments), Some(attachments)) =
                (&existing.attachments, &mut message.attachments)
            {
                keep_local_copies(attachments, existing_attachments);
            }
            if existing.from_history {
                message.from_history = true;
            }
            // the row keeps its id (support swaps a sent message's nonce for
            // Chatwoot's id; elsewhere the two are the same)
            message.id = existing.id.clone();
        }
        match at {
            Some(at) => ordered[at] = message,
            None => {
                index.insert(message.client_nonce.clone(), ordered.len());
                ordered.push(message);
            }
        }
    }

    let (mut stored, unsent): (Vec<_>, Vec<_>) = ordered
        .into_iter()
        .partition(|message| message.seq.is_some());
    stored.sort_by_key(|message| message.seq.unwrap_or(0));
    current.extend(stored);
    current.extend(unsent);
}

/// Removes the message with `seq` (`text` None) or puts it back with
/// `text`, along with the quotes of it in replies.
pub fn set_message_visibility(messages: &mut [ChatMessage], seq: i64, text: Option<&str>) -> bool {
    let mut changed = false;
    for message in messages.iter_mut() {
        if message.seq == Some(seq) {
            changed = true;
            message.text = text.unwrap_or_default().to_string();
            if text.is_none() {
                message.is_hidden = true;
                // Removed images keep their size for the placeholder, not their URL.
                if let Some(attachments) = &mut message.attachments {
                    for attachment in attachments {
                        attachment.url = None;
                        attachment.local_url = None;
                    }
                }
            } else {
                message.is_hidden = false;
            }
        }

        if let Some(reply) = &mut message.reply_to
            && reply.seq == seq
            && let Some(quoted) = &mut reply.quoted
        {
            changed = true;
            match text {
                None => {
                    quoted.text.clear();
                    quoted.is_hidden = true;
                }
                Some(text) => {
                    quoted.text = text.to_string();
                    quoted.is_hidden = false;
                }
            }
        }
    }
    changed
}

fn update_unsent(
    messages: &mut [ChatMessage],
    client_nonce: &str,
    mut update: impl FnMut(&mut ChatMessage),
) -> bool {
    let mut changed = false;
    for message in messages
        .iter_mut()
        .filter(|m| m.client_nonce == client_nonce && m.seq.is_none())
    {
        update(message);
        changed = true;
    }
    changed
}

/// Only unsent messages change.
pub fn set_message_status(
    messages: &mut [ChatMessage],
    client_nonce: &str,
    status: ChatMessageStatus,
) -> bool {
    update_unsent(messages, client_nonce, |m| m.status = status)
}

/// `failure` replaces the previous reason (None clears it).
pub fn set_message_failed(
    messages: &mut [ChatMessage],
    client_nonce: &str,
    failure: Option<ChatFailure>,
) -> bool {
    update_unsent(messages, client_nonce, |m| {
        m.status = ChatMessageStatus::Failed;
        m.failure = failure;
    })
}

pub fn set_message_upload_progress(
    messages: &mut [ChatMessage],
    client_nonce: &str,
    upload_progress: f64,
) -> bool {
    update_unsent(messages, client_nonce, |m| {
        m.upload_progress = Some(upload_progress)
    })
}

/// Swaps local attachment ids for the reserved ones.
pub fn set_message_attachment_ids(
    messages: &mut [ChatMessage],
    client_nonce: &str,
    ids: &[String],
) -> bool {
    update_unsent(messages, client_nonce, |m| {
        if let Some(attachments) = &mut m.attachments {
            for (index, attachment) in attachments.iter_mut().enumerate() {
                if let Some(id) = ids.get(index) {
                    attachment.id = id.clone();
                }
            }
        }
    })
}

/// Moves a `pending` message on once its request settles, unless a realtime
/// event already did.
pub fn settle_sending_message(
    messages: &mut [ChatMessage],
    client_nonce: &str,
    status: ChatMessageStatus,
) -> bool {
    let mut changed = false;
    update_unsent(messages, client_nonce, |m| {
        if m.status == ChatMessageStatus::Pending {
            m.upload_progress = None;
            m.status = status;
            changed = true;
        }
    });
    changed
}

pub fn remove_unsent_message(messages: &mut Vec<ChatMessage>, client_nonce: &str) -> bool {
    let before = messages.len();
    messages.retain(|m| m.client_nonce != client_nonce || m.seq.is_some());
    messages.len() != before
}

/// The server's view of the user's held messages. One still uploading or
/// posting here keeps its local state.
pub fn merge_pending_messages(current: &mut Vec<ChatMessage>, pending: Vec<ChatMessage>) {
    let in_flight: Vec<&str> = current
        .iter()
        .filter(|m| m.seq.is_none() && m.status == ChatMessageStatus::Pending)
        .map(|m| m.client_nonce.as_str())
        .collect();
    let delivered: Vec<&str> = current
        .iter()
        .filter(|m| m.seq.is_some())
        .map(|m| m.client_nonce.as_str())
        .collect();
    let incoming: Vec<ChatMessage> = pending
        .into_iter()
        .filter(|m| {
            !in_flight.contains(&m.client_nonce.as_str())
                && !delivered.contains(&m.client_nonce.as_str())
        })
        .collect();
    merge_chat_messages(current, incoming);
}

pub fn get_latest_seq(messages: &[ChatMessage]) -> i64 {
    messages
        .iter()
        .fold(0, |latest, m| latest.max(m.seq.unwrap_or(0)))
}

/// Whether messages between what is loaded and `seq` were never received.
pub fn has_gap_before(messages: &[ChatMessage], seq: i64) -> bool {
    let latest = get_latest_seq(messages);
    latest > 0 && seq > latest + 1
}

/// The gap already recorded, else the newest loaded message if `seq` skips
/// past it.
pub fn find_gap_after(
    messages: &[ChatMessage],
    gap_after_seq: Option<i64>,
    seq: i64,
) -> Option<i64> {
    gap_after_seq.or_else(|| has_gap_before(messages, seq).then(|| get_latest_seq(messages)))
}

/// How many of the friend's messages follow `message_id`; 0 once it is gone.
pub fn count_friend_messages_after(messages: &[ChatMessage], message_id: &str) -> usize {
    let Some(index) = messages.iter().position(|m| m.id == message_id) else {
        return 0;
    };
    messages[index + 1..].iter().filter(|m| !m.from_me).count()
}

pub fn find_first_friend_message_after<'a>(
    messages: &'a [ChatMessage],
    message_id: &str,
) -> Option<&'a ChatMessage> {
    let index = messages.iter().position(|m| m.id == message_id)?;
    messages[index + 1..].iter().find(|m| !m.from_me)
}
