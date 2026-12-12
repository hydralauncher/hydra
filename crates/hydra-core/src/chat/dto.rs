//! The API's chat and friends shapes and the realtime payloads, parsed
//! leniently: missing or null fields take their default instead of failing
//! the whole value.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

/// Parses any of the types below from a JSON value; None when it doesn't fit.
pub fn parse<T: DeserializeOwned>(value: &Value) -> Option<T> {
    serde_json::from_value(value.clone()).ok()
}

/// A null field reads as its default.
pub(crate) fn lenient<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

/// The items that parse, or an empty list when the value isn't an array.
pub(crate) fn lenient_list<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    Ok(match Value::deserialize(deserializer)? {
        Value::Array(items) => items
            .into_iter()
            .filter_map(|item| serde_json::from_value(item).ok())
            .collect(),
        _ => Vec::new(),
    })
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// A friend's `currentGame`: the game they are playing (its shop assets plus
/// the session length). Fields Hydra doesn't read are kept in `extra`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FriendGame {
    #[serde(deserialize_with = "lenient")]
    pub object_id: String,
    #[serde(deserialize_with = "lenient")]
    pub shop: String,
    #[serde(deserialize_with = "lenient")]
    pub title: String,
    pub icon_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_duration_in_seconds: Option<f64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UserFriend {
    #[serde(deserialize_with = "lenient")]
    pub id: String,
    #[serde(deserialize_with = "lenient")]
    pub display_name: String,
    pub profile_image_url: Option<String>,
    pub background_image_url: Option<String>,
    pub current_game: Option<FriendGame>,
    /// Unset when the source doesn't report presence (friend search).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_online: Option<bool>,
    /// The Hydra team's account: it messages users, nobody messages it.
    #[serde(deserialize_with = "lenient", skip_serializing_if = "is_false")]
    pub is_official: bool,
}

impl UserFriend {
    /// Whether the friend is online; unset presence counts as offline.
    pub fn online(&self) -> bool {
        self.is_online == Some(true)
    }

    /// The support conversation (Hydra Support on Chatwoot).
    pub fn is_support(&self) -> bool {
        super::is_support_friend_id(&self.id)
    }

    /// The Hydra team's accounts: the official one and support. Both show the
    /// Hydra mark and the seal, with no presence.
    pub fn is_hydra_account(&self) -> bool {
        self.is_official || self.is_support()
    }
}

/// The GET /profile/friends response.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ProfileFriends {
    #[serde(deserialize_with = "lenient")]
    pub total_friends: i64,
    #[serde(deserialize_with = "lenient")]
    pub online_friends: i64,
    #[serde(deserialize_with = "lenient_list")]
    pub friends: Vec<UserFriend>,
}

/// A friend request's `type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum FriendRequestType {
    Sent,
    Received,
    #[default]
    #[serde(other)]
    Unknown,
}

/// One entry of GET /profile/friend-requests.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FriendRequest {
    #[serde(deserialize_with = "lenient")]
    pub id: String,
    #[serde(deserialize_with = "lenient")]
    pub display_name: String,
    pub profile_image_url: Option<String>,
    #[serde(rename = "type", deserialize_with = "lenient")]
    pub kind: FriendRequestType,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChatReplyDto {
    #[serde(deserialize_with = "lenient")]
    pub sender_id: String,
    #[serde(deserialize_with = "lenient")]
    pub body: String,
    #[serde(deserialize_with = "lenient")]
    pub hidden: bool,
    pub attachment_count: Option<u32>,
}

/// A message's image. `content_type`: "image/jpeg" | "image/png" | "image/gif".
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChatAttachmentDto {
    #[serde(deserialize_with = "lenient")]
    pub id: String,
    #[serde(deserialize_with = "lenient")]
    pub content_type: String,
    /// Null while the image is still being checked.
    pub width: Option<u32>,
    pub height: Option<u32>,
    #[serde(deserialize_with = "lenient")]
    pub spoiler: bool,
    /// Signed for at least a day; null when moderation removed the message.
    pub url: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChatReactionDto {
    #[serde(deserialize_with = "lenient")]
    pub user_id: String,
    #[serde(deserialize_with = "lenient")]
    pub emoji: String,
    #[serde(deserialize_with = "lenient")]
    pub updated_at: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChatMessageDto {
    #[serde(deserialize_with = "lenient")]
    pub seq: i64,
    #[serde(deserialize_with = "lenient")]
    pub sender_id: String,
    /// Empty when `hidden`, or when the message is images only.
    #[serde(deserialize_with = "lenient")]
    pub body: String,
    #[serde(deserialize_with = "lenient")]
    pub hidden: bool,
    #[serde(deserialize_with = "lenient")]
    pub client_nonce: String,
    #[serde(deserialize_with = "lenient")]
    pub created_at: String,
    pub reply_to_seq: Option<i64>,
    /// The replied-to message; null once it is past chat retention.
    pub reply_to: Option<ChatReplyDto>,
    /// Realtime messages leave it out (None), history sends a list.
    pub reactions: Option<Vec<ChatReactionDto>>,
    pub attachments: Option<Vec<ChatAttachmentDto>>,
    /// Support (Chatwoot) only: the team member who wrote it, and their picture.
    #[serde(skip)]
    pub sender_name: Option<String>,
    #[serde(skip)]
    pub sender_avatar_url: Option<String>,
    /// Support (Chatwoot) only: the rating survey and the other cards.
    #[serde(skip)]
    pub kind: super::types::ChatMessageKind,
    /// Support (Chatwoot) only: how the team's text looks.
    #[serde(skip)]
    pub rich: Option<Vec<super::types::ChatStyledRun>>,
    /// Support (Chatwoot) only: files that aren't images.
    #[serde(skip)]
    pub files: Option<Vec<super::types::ChatFile>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChatPendingMessageStatus {
    #[default]
    Checking,
    Blocked,
    Failed,
}

/// The user's own message with images, held.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChatPendingMessageDto {
    #[serde(deserialize_with = "lenient")]
    pub client_nonce: String,
    #[serde(deserialize_with = "lenient")]
    pub status: ChatPendingMessageStatus,
    #[serde(deserialize_with = "lenient")]
    pub body: String,
    pub reply_to_seq: Option<i64>,
    #[serde(deserialize_with = "lenient")]
    pub created_at: String,
    #[serde(deserialize_with = "lenient_list")]
    pub attachments: Vec<ChatAttachmentDto>,
}

/// The GET /profile/chats/{id}/messages response.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChatMessagesPage {
    #[serde(deserialize_with = "lenient_list")]
    pub messages: Vec<ChatMessageDto>,
    #[serde(deserialize_with = "lenient")]
    pub has_more: bool,
    #[serde(deserialize_with = "lenient")]
    pub can_send: bool,
    #[serde(deserialize_with = "lenient")]
    pub last_read_seq: i64,
    #[serde(deserialize_with = "lenient")]
    pub unread_count: i64,
    /// Empty for paged requests.
    #[serde(deserialize_with = "lenient_list")]
    pub pending_messages: Vec<ChatPendingMessageDto>,
}

/// A conversation's `friend`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChatConversationFriend {
    #[serde(deserialize_with = "lenient")]
    pub id: String,
    #[serde(deserialize_with = "lenient")]
    pub display_name: String,
    pub profile_image_url: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub is_official: bool,
}

impl ChatConversationFriend {
    /// The friend with no game, no background image, and offline.
    pub fn to_user_friend(&self) -> UserFriend {
        UserFriend {
            id: self.id.clone(),
            display_name: self.display_name.clone(),
            profile_image_url: self.profile_image_url.clone(),
            background_image_url: None,
            current_game: None,
            is_online: Some(false),
            is_official: self.is_official,
        }
    }
}

/// A conversation's `lastMessage`: a reply's fields plus `seq` and `createdAt`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChatConversationLastMessageDto {
    #[serde(deserialize_with = "lenient")]
    pub sender_id: String,
    #[serde(deserialize_with = "lenient")]
    pub body: String,
    #[serde(deserialize_with = "lenient")]
    pub hidden: bool,
    pub attachment_count: Option<u32>,
    #[serde(deserialize_with = "lenient")]
    pub seq: i64,
    #[serde(deserialize_with = "lenient")]
    pub created_at: String,
}

/// One row of GET /profile/chats.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChatConversationDto {
    #[serde(deserialize_with = "lenient")]
    pub friend_id: String,
    #[serde(deserialize_with = "lenient")]
    pub friend: ChatConversationFriend,
    #[serde(deserialize_with = "lenient")]
    pub last_message: ChatConversationLastMessageDto,
    #[serde(deserialize_with = "lenient")]
    pub last_message_at: String,
    #[serde(deserialize_with = "lenient")]
    pub last_read_seq: i64,
    #[serde(deserialize_with = "lenient")]
    pub unread_count: i64,
    #[serde(deserialize_with = "lenient")]
    pub can_send: bool,
}

/// A page of GET /profile/chats.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChatConversationsPage {
    #[serde(deserialize_with = "lenient_list")]
    pub conversations: Vec<ChatConversationDto>,
    /// Null on the last page.
    pub next_cursor: Option<String>,
}

/// One entry of the unread summary's `conversations`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UnreadChatConversation {
    #[serde(deserialize_with = "lenient")]
    pub friend_id: String,
    #[serde(deserialize_with = "lenient")]
    pub unread_count: i64,
    #[serde(deserialize_with = "lenient")]
    pub last_message_at: String,
}

/// The GET /profile/chats/unread response.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChatUnreadSummary {
    #[serde(deserialize_with = "lenient")]
    pub total_unread: i64,
    #[serde(deserialize_with = "lenient_list")]
    pub conversations: Vec<UnreadChatConversation>,
}

/// The PUT/DELETE …/messages/{seq}/reaction response.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChatMessageReactionsDto {
    #[serde(deserialize_with = "lenient")]
    pub seq: i64,
    #[serde(deserialize_with = "lenient_list")]
    pub reactions: Vec<ChatReactionDto>,
}

/// The POST /profile/chats/{id}/attachments response.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChatAttachmentReservation {
    #[serde(deserialize_with = "lenient")]
    pub id: String,
    #[serde(deserialize_with = "lenient")]
    pub upload_url: String,
    #[serde(deserialize_with = "lenient")]
    pub expires_at: String,
}

/// The official messages page's `sender`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OfficialSender {
    #[serde(deserialize_with = "lenient")]
    pub id: String,
    #[serde(deserialize_with = "lenient")]
    pub display_name: String,
    /// Null: the launcher shows its own logo.
    pub profile_image_url: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub is_official: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OfficialMessageDto {
    #[serde(deserialize_with = "lenient")]
    pub id: String,
    #[serde(deserialize_with = "lenient")]
    pub seq: i64,
    #[serde(deserialize_with = "lenient")]
    pub sender_id: String,
    #[serde(deserialize_with = "lenient")]
    pub body: String,
    #[serde(deserialize_with = "lenient")]
    pub locale: String,
    #[serde(deserialize_with = "lenient_list")]
    pub attachments: Vec<ChatAttachmentDto>,
    #[serde(deserialize_with = "lenient")]
    pub created_at: String,
    #[serde(deserialize_with = "lenient")]
    pub is_unread: bool,
}

/// The GET /profile/official-messages response. Parse it with
/// `chat::parse_official_messages_page`, which checks the shape first.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OfficialMessagesPage {
    #[serde(deserialize_with = "lenient")]
    pub sender: OfficialSender,
    #[serde(deserialize_with = "lenient_list")]
    pub messages: Vec<OfficialMessageDto>,
    #[serde(deserialize_with = "lenient")]
    pub unread_count: i64,
    #[serde(deserialize_with = "lenient")]
    pub has_more_before: bool,
    #[serde(deserialize_with = "lenient")]
    pub next_poll_seconds: f64,
}

// ---- realtime payloads -------------------------------------------------

/// A `chatMessage` event's `replyTo`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RealtimeReplyTo {
    #[serde(deserialize_with = "lenient")]
    pub sender_id: String,
    #[serde(deserialize_with = "lenient")]
    pub body: String,
    pub attachment_count: Option<u32>,
}

/// The `chatMessage` event.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RealtimeChatMessage {
    #[serde(deserialize_with = "lenient")]
    pub sender_id: String,
    #[serde(deserialize_with = "lenient")]
    pub recipient_id: String,
    #[serde(deserialize_with = "lenient")]
    pub seq: i64,
    /// Empty when the message is images only.
    #[serde(deserialize_with = "lenient")]
    pub body: String,
    #[serde(deserialize_with = "lenient")]
    pub client_nonce: String,
    #[serde(deserialize_with = "lenient")]
    pub created_at: String,
    pub reply_to_seq: Option<i64>,
    pub reply_to: Option<RealtimeReplyTo>,
    pub attachments: Option<Vec<ChatAttachmentDto>>,
}

impl RealtimeChatMessage {
    /// The other side of the conversation.
    pub fn friend_id(&self, my_id: &str) -> &str {
        if self.sender_id == my_id {
            &self.recipient_id
        } else {
            &self.sender_id
        }
    }

    /// The event as a history message.
    pub fn to_dto(&self) -> ChatMessageDto {
        ChatMessageDto {
            seq: self.seq,
            sender_id: self.sender_id.clone(),
            body: self.body.clone(),
            hidden: false,
            client_nonce: self.client_nonce.clone(),
            created_at: self.created_at.clone(),
            reply_to_seq: self.reply_to_seq,
            reply_to: self.reply_to.as_ref().map(|reply| ChatReplyDto {
                sender_id: reply.sender_id.clone(),
                body: reply.body.clone(),
                hidden: false,
                attachment_count: reply.attachment_count,
            }),
            reactions: None,
            attachments: self.attachments.clone(),
            ..Default::default()
        }
    }
}

/// A `chatMessageRejected` event's `reason`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChatRejectReason {
    Blocked,
    #[default]
    #[serde(other)]
    Failed,
}

/// The `chatMessageRejected` event (only to the sender of a message with images).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RealtimeChatMessageRejected {
    #[serde(deserialize_with = "lenient")]
    pub sender_id: String,
    #[serde(deserialize_with = "lenient")]
    pub recipient_id: String,
    #[serde(deserialize_with = "lenient")]
    pub client_nonce: String,
    #[serde(deserialize_with = "lenient")]
    pub reason: ChatRejectReason,
}

/// The `chatTyping` event.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RealtimeChatTyping {
    #[serde(deserialize_with = "lenient")]
    pub sender_id: String,
}

/// The `chatReaction` event; a null emoji removes the reaction.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RealtimeChatReaction {
    #[serde(deserialize_with = "lenient")]
    pub sender_id: String,
    #[serde(deserialize_with = "lenient")]
    pub recipient_id: String,
    #[serde(deserialize_with = "lenient")]
    pub seq: i64,
    pub emoji: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub updated_at: String,
}

/// `chatMessageHidden` and `chatMessageRestored`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RealtimeChatMessageVisibility {
    #[serde(deserialize_with = "lenient")]
    pub sender_id: String,
    #[serde(deserialize_with = "lenient")]
    pub recipient_id: String,
    #[serde(deserialize_with = "lenient")]
    pub seq: i64,
}
