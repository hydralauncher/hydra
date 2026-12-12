//! Chat reactions: one reaction per side, merged from optimistic picks,
//! realtime events and server responses.

use super::time::{compare, is_after, parse_ms};
use super::types::{ChatMessage, ChatReaction};

/// A change for one side; `emoji: None` removes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatReactionUpdate {
    pub from_me: bool,
    pub emoji: Option<String>,
    pub updated_at: String,
    pub is_pending: bool,
}

/// One pill under a message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatReactionPill {
    pub emoji: String,
    pub from_me: bool,
    pub from_friend: bool,
    pub is_pending: bool,
}

fn sort_by_updated_at(reactions: &mut [ChatReaction]) {
    reactions.sort_by(|a, b| compare(&a.updated_at, &b.updated_at));
}

/// A removal that keeps the time of the side's last known change.
fn to_removal(reaction: &ChatReaction) -> ChatReaction {
    ChatReaction {
        emoji: None,
        from_me: reaction.from_me,
        updated_at: reaction.updated_at.clone(),
        is_pending: false,
    }
}

/// A change older than the side's current one is dropped, unless either is
/// an optimistic, unsaved reaction. Removals stay in the list so an older
/// change can't bring a removed reaction back.
pub fn apply_reaction(reactions: &[ChatReaction], update: ChatReactionUpdate) -> Vec<ChatReaction> {
    let current = reactions.iter().find(|r| r.from_me == update.from_me);
    if let Some(current) = current
        && !current.is_pending
        && !update.is_pending
        && matches!(
            (parse_ms(&update.updated_at), parse_ms(&current.updated_at)),
            (Some(update), Some(current)) if update < current
        )
    {
        return reactions.to_vec();
    }

    let mut next: Vec<ChatReaction> = reactions
        .iter()
        .filter(|r| r.from_me != update.from_me)
        .cloned()
        .collect();
    next.push(ChatReaction {
        emoji: update.emoji,
        from_me: update.from_me,
        updated_at: update.updated_at,
        is_pending: update.is_pending,
    });
    next
}

fn merge_side(
    current: Option<&ChatReaction>,
    saved: Option<&ChatReaction>,
    keep_missing: bool,
) -> Option<ChatReaction> {
    if let Some(current) = current
        && current.is_pending
    {
        return Some(current.clone());
    }
    let Some(saved) = saved else {
        return match current {
            Some(current) if !keep_missing => Some(to_removal(current)),
            other => other.cloned(),
        };
    };
    match current {
        Some(current) if is_after(&current.updated_at, &saved.updated_at) => Some(current.clone()),
        _ => Some(saved.clone()),
    }
}

/// Each side keeps whichever change is newer; a side the response leaves
/// out has no reaction. With `settle_mine`, the response is the result of
/// the user's latest change: their side is taken as is, and a friend's
/// reaction it leaves out is kept.
pub fn merge_reactions(
    known: &[ChatReaction],
    stored: &[ChatReaction],
    settle_mine: bool,
) -> Vec<ChatReaction> {
    let side_of = |reactions: &[ChatReaction], from_me: bool| {
        reactions.iter().find(|r| r.from_me == from_me).cloned()
    };

    let current = side_of(known, true);
    let saved = side_of(stored, true);
    let mine = if settle_mine {
        saved.or_else(|| current.as_ref().map(to_removal))
    } else {
        merge_side(current.as_ref(), saved.as_ref(), false)
    };
    let friend = merge_side(
        side_of(known, false).as_ref(),
        side_of(stored, false).as_ref(),
        settle_mine,
    );

    let mut merged: Vec<ChatReaction> = [mine, friend].into_iter().flatten().collect();
    sort_by_updated_at(&mut merged);
    merged
}

/// Updates a message's reactions in place. Returns whether a message matched.
pub fn update_message_reactions(
    messages: &mut [ChatMessage],
    seq: i64,
    mut update: impl FnMut(&[ChatReaction]) -> Vec<ChatReaction>,
) -> bool {
    let mut changed = false;
    for message in messages.iter_mut().filter(|m| m.seq == Some(seq)) {
        let reactions = update(message.reactions.as_deref().unwrap_or_default());
        message.reactions = Some(reactions);
        changed = true;
    }
    changed
}

/// The same emoji from both sides share one pill, in the order first used.
pub fn to_reaction_pills(reactions: &[ChatReaction]) -> Vec<ChatReactionPill> {
    let mut pills: Vec<ChatReactionPill> = Vec::new();
    for reaction in reactions {
        let Some(emoji) = &reaction.emoji else {
            continue;
        };
        if let Some(pill) = pills.iter_mut().find(|pill| &pill.emoji == emoji) {
            pill.from_me |= reaction.from_me;
            pill.from_friend |= !reaction.from_me;
            pill.is_pending |= reaction.is_pending;
        } else {
            pills.push(ChatReactionPill {
                emoji: emoji.clone(),
                from_me: reaction.from_me,
                from_friend: !reaction.from_me,
                is_pending: reaction.is_pending,
            });
        }
    }
    pills
}

pub fn get_my_reaction(message: &ChatMessage) -> Option<&str> {
    message
        .reactions
        .as_ref()?
        .iter()
        .find(|r| r.from_me)?
        .emoji
        .as_deref()
}

/// Sorts by `updated_at`, for restoring the saved side after a failure.
pub fn sort_reactions(reactions: &mut [ChatReaction]) {
    sort_by_updated_at(reactions);
}
