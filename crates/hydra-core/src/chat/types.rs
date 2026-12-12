//! The chat window's model.
//!
//! Optional fields are `Option` where "unset" and "empty" differ
//! (`reactions`, `attachments`), and `false`/`0` where they don't
//! (`is_hidden`, `from_history`, `attachment_count`).

use std::sync::Arc;

use super::dto::UserFriend;

/// `pending` is on its way (images uploading), `checking` held by the server
/// until its images pass moderation, `blocked` turned away.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ChatMessageStatus {
    #[default]
    Sent,
    Pending,
    Checking,
    Blocked,
    Failed,
}

impl ChatMessageStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            ChatMessageStatus::Sent => "sent",
            ChatMessageStatus::Pending => "pending",
            ChatMessageStatus::Checking => "checking",
            ChatMessageStatus::Blocked => "blocked",
            ChatMessageStatus::Failed => "failed",
        }
    }
}

/// The replied-to message, as a reply quotes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QuotedMessage {
    pub from_me: bool,
    /// Empty while the replied-to message is removed, or images only.
    pub text: String,
    /// Removed by moderation.
    pub is_hidden: bool,
    /// Images on the replied-to message; 0 for none.
    pub attachment_count: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatMessageReply {
    pub seq: i64,
    /// None once the replied-to message is past chat retention.
    pub quoted: Option<QuotedMessage>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatAttachment {
    /// The server's id; a local one until its upload is reserved.
    pub id: String,
    pub content_type: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub spoiler: bool,
    /// None while removed by moderation, or before the upload.
    pub url: Option<String>,
    /// The sender's own copy (a local file path or image cache key), kept past
    /// delivery so the image doesn't reload.
    pub local_url: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatReaction {
    /// None once the side removed its reaction, kept for the time of the change.
    pub emoji: Option<String>,
    pub from_me: bool,
    pub updated_at: String,
    /// Set on the user's own reaction while it is being saved.
    pub is_pending: bool,
}

/// Why a `failed` message failed, when the user can act.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatFailure {
    DailyLimit,
}

/// What a message is. Only the support conversation (Chatwoot) has more
/// than plain messages.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ChatMessageKind {
    #[default]
    Message,
    /// The satisfaction survey Chatwoot sends once the conversation is solved.
    Rating(ChatRating),
    /// Choices the team (or a bot) offers; the user picks one.
    Options(ChatOptions),
    /// Cards with a picture, a title, a description and buttons.
    Cards(Vec<ChatCard>),
    /// Help center articles.
    Articles(Vec<ChatArticle>),
    /// Fields the user fills in and sends.
    Form(ChatForm),
    /// The team asks for an email address; the one sent, once sent.
    EmailAsk(Option<String>),
}

impl ChatMessageKind {
    /// Drawn as a card of its own rather than a bubble.
    pub fn is_card(&self) -> bool {
        !matches!(self, ChatMessageKind::Message)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatOption {
    pub title: String,
    pub value: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatOptions {
    pub items: Vec<ChatOption>,
    /// The title (or value) of the option picked, once picked.
    pub selected: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatCardAction {
    pub text: String,
    /// A link opens; without one the button sends its text.
    pub link: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatCard {
    pub media_url: Option<String>,
    pub title: String,
    pub description: String,
    pub actions: Vec<ChatCardAction>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatArticle {
    pub title: String,
    pub description: String,
    pub link: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ChatFormFieldKind {
    #[default]
    Text,
    Email,
    TextArea,
    /// The choices' labels and values.
    Select(Vec<ChatOption>),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatFormField {
    pub name: String,
    pub label: String,
    pub kind: ChatFormFieldKind,
    pub placeholder: String,
    pub required: bool,
    pub default: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatForm {
    pub fields: Vec<ChatFormField>,
    /// The send button's label, when the form names one.
    pub button_label: Option<String>,
    /// The values sent (field name, value), once sent.
    pub submitted: Option<Vec<(String, String)>>,
}

/// How a stretch of a support message's text looks (Chatwoot's markdown).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatTextStyle {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    /// The web address it opens.
    pub link: Option<String>,
}

impl ChatTextStyle {
    pub fn is_plain(&self) -> bool {
        *self == ChatTextStyle::default()
    }
}

/// A styled stretch of a message's text: byte offsets into the text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatStyledRun {
    pub range: std::ops::Range<usize>,
    pub style: ChatTextStyle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatFileKind {
    Video,
    Audio,
    File,
}

/// A file in a support message that isn't drawn as an image.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatFile {
    pub id: String,
    pub name: String,
    pub content_type: String,
    pub size: Option<u64>,
    /// Where it downloads; None while it is being sent.
    pub url: Option<String>,
}

impl ChatFile {
    pub fn kind(&self) -> ChatFileKind {
        if self.content_type.starts_with("video/") {
            ChatFileKind::Video
        } else if self.content_type.starts_with("audio/") {
            ChatFileKind::Audio
        } else {
            ChatFileKind::File
        }
    }
}

/// A file held in the composer (support only), sent with the draft.
#[derive(Clone, Debug, PartialEq)]
pub struct ChatDraftFile {
    pub id: String,
    pub name: String,
    pub content_type: String,
    pub bytes: Arc<[u8]>,
}

/// The satisfaction survey's answer, once given.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatRating {
    /// 1 to 5; None until the user rates.
    pub rating: Option<u8>,
    pub feedback: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChatMessage {
    /// The client nonce, so the row survives the pending → sent swap.
    pub id: String,
    pub client_nonce: String,
    /// Position in the conversation; None until the server stores it.
    pub seq: Option<i64>,
    pub from_me: bool,
    /// Empty while the message is removed.
    pub text: String,
    pub created_at: String,
    pub status: ChatMessageStatus,
    /// Removed by moderation: a placeholder, with no actions.
    pub is_hidden: bool,
    pub reply_to: Option<ChatMessageReply>,
    /// Oldest first, at most one from each side, removals included. None when
    /// the source didn't report them (realtime messages).
    pub reactions: Option<Vec<ChatReaction>>,
    /// Loaded from history rather than sent or received live: no entrance animation.
    pub from_history: bool,
    /// Images, in the order they were sent.
    pub attachments: Option<Vec<ChatAttachment>>,
    /// Share of the images uploaded, 0 to 1, while the status is `pending`.
    pub upload_progress: Option<f64>,
    pub failure: Option<ChatFailure>,
    /// Support only: the team member who wrote it (several can answer),
    /// and their picture.
    pub sender_name: Option<String>,
    pub sender_avatar_url: Option<String>,
    pub kind: ChatMessageKind,
    /// Support only: how the team's text looks (bold, links, ...).
    pub rich: Option<Vec<ChatStyledRun>>,
    /// Support only: files that aren't images (videos, logs, documents).
    pub files: Option<Vec<ChatFile>>,
}

impl ChatMessage {
    /// The number of images; 0 when there are none.
    pub fn attachment_count(&self) -> usize {
        self.attachments.as_ref().map_or(0, Vec::len)
    }
}

/// Consecutive messages from one sender. `messages` holds indexes into the
/// slice given to `group_chat_messages`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatMessageGroup {
    /// The first message's id.
    pub key: String,
    pub from_me: bool,
    pub messages: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatMessageDay {
    /// The local calendar date as `YYYY-MM-DD`, or "Invalid Date".
    pub key: String,
    /// None for an unreadable `createdAt`.
    pub date: Option<chrono::NaiveDate>,
    pub groups: Vec<ChatMessageGroup>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChatLoadState {
    #[default]
    Idle,
    Loading,
    Loaded,
    Error,
}

/// The latest message as the conversation list reported it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatConversationLastMessage {
    pub seq: i64,
    pub from_me: bool,
    /// Empty when hidden, or images only.
    pub text: String,
    pub created_at: String,
    pub is_hidden: bool,
    pub attachment_count: u32,
}

/// An image in the composer, ready to send. `bytes` are the prepared bytes;
/// `url` is whatever the UI shows the preview from (a local file path or an
/// image cache key).
#[derive(Clone, Debug, PartialEq)]
pub struct ChatDraftImage {
    pub id: String,
    pub name: String,
    pub bytes: Arc<[u8]>,
    /// "image/jpeg" | "image/png" | "image/gif"
    pub content_type: String,
    pub width: u32,
    pub height: u32,
    pub url: String,
    pub spoiler: bool,
}

impl ChatDraftImage {
    pub fn size(&self) -> usize {
        self.bytes.len()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChatConversation {
    pub friend: UserFriend,
    pub messages: Vec<ChatMessage>,
    /// Stands in for `messages` in the sidebar until history loads.
    pub last_message: Option<ChatConversationLastMessage>,
    pub is_typing: bool,
    pub unread_count: i64,
    pub draft: String,
    /// Images in the composer, sent with the draft.
    pub draft_images: Vec<ChatDraftImage>,
    /// Support only: other files in the composer, sent with the draft.
    pub draft_files: Vec<ChatDraftFile>,
    /// Seq of the message the next send replies to.
    pub reply_to_seq: Option<i64>,
    /// False after an unfriend or block: history stays readable, sending stops.
    pub can_send: bool,
    pub load_state: ChatLoadState,
    pub has_more_before: bool,
    pub is_loading_older: bool,
    /// Seq of the last message before ones that were missed, until they load.
    pub gap_after_seq: Option<i64>,
}

impl ChatConversation {
    /// A new conversation with `friend`, open for sending.
    pub fn new(friend: UserFriend) -> Self {
        ChatConversation {
            friend,
            can_send: true,
            ..Default::default()
        }
    }
}
