//! Hydra Support: the Chatwoot conversation (hydra_core::support) as one
//! more conversation in the chat window. "Need help?" in the profile menu
//! opens it (subscribers); replies count in the chat badges
//! and notify like a friend's message.
//!
//! The Chatwoot session (a 180-day JWT) is kept per Hydra user in
//! localStorage, so the launcher resumes it at start and keeps the contact's
//! socket open while it has a conversation. A user who never asked for help
//! makes no request.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use gpui::App;
use hydra_core::api::{ApiError, Options};
use hydra_core::chat::{
    self, ChatConversationLastMessage, ChatMessageDto, ChatMessagesPage, UserFriend,
};
use hydra_core::support::{
    self as cw, Agent, Back, Client, Conversation, Hours, Identity, MessageInfo, Outgoing,
    ReplyTime, Session, Signal, Socket, Status, SupportError, Upload,
};
use serde_json::{Value, json};

use crate::{app, ui_thread};

/// localStorage: the user's Chatwoot session token.
fn token_key(user_id: &str) -> String {
    format!("supportChatSession:{user_id}")
}

/// hydra-api's signature of the user's Chatwoot identifier.
const IDENTITY_PATH: &str = "/profile/support-identity";

/// What workers need to start the session (they load the history).
struct Shared {
    user_id: String,
    identity: Option<Identity>,
    client: Option<Arc<Client>>,
    session: Option<Session>,
    /// The app's language ("pt-BR"), sent to Chatwoot with each request.
    language: String,
    /// The screen last stored on the conversation, so it goes once a change.
    screen_sent: Option<String>,
}

static SHARED: Mutex<Shared> = Mutex::new(Shared {
    user_id: String::new(),
    identity: None,
    client: None,
    session: None,
    language: String::new(),
    screen_sent: None,
});

/// A file the user sends to support.
pub struct SupportFile {
    pub bytes: Arc<[u8]>,
    pub content_type: String,
    pub name: String,
}

/// Held by the worker starting the session, so two workers never start two
/// sessions (and two contacts) at once. The UI thread never takes it.
static STARTING: Mutex<()> = Mutex::new(());

/// The account the support state belongs to: it changes on sign-out and
/// when another user signs in. Work started for an earlier account is
/// dropped when it finishes.
static GENERATION: AtomicU64 = AtomicU64::new(0);

fn generation() -> u64 {
    GENERATION.load(Ordering::SeqCst)
}

/// The account that started the work at `started` is still signed in.
fn current(started: u64) -> bool {
    GENERATION.load(Ordering::SeqCst) == started
}

/// Counts the conversation's live changes: socket events, sends and Mark as
/// solved. A conversation fetched from Chatwoot applies only when none came
/// while it loaded, since those are newer.
static CONVERSATION_CHANGES: AtomicU64 = AtomicU64::new(0);

fn conversation_changes() -> u64 {
    CONVERSATION_CHANGES.load(Ordering::SeqCst)
}

fn conversation_changed() {
    CONVERSATION_CHANGES.fetch_add(1, Ordering::SeqCst);
}

/// The account changed while the request ran.
fn stale() -> SupportError {
    SupportError::Network("support: the account changed".into())
}

/// Never held during a request: the UI thread takes it too.
fn shared() -> std::sync::MutexGuard<'static, Shared> {
    SHARED.lock().unwrap_or_else(|e| e.into_inner())
}

/// The UI thread's view of the conversation.
#[derive(Default)]
struct State {
    conversation: Option<Conversation>,
    last: Option<ChatConversationLastMessage>,
    /// Unix seconds the user last read the conversation.
    last_seen_at: i64,
    /// The team's messages known here: id → unix seconds.
    team_messages: BTreeMap<i64, i64>,
    unread: i64,
    typing_agent: Option<String>,
    /// The contact's room, and the pubsub token it listens with.
    socket: Option<Arc<Socket>>,
    socket_for: Option<String>,
    can_resolve: bool,
    messages_after_resolved: bool,
    /// The inbox's reply time and business hours; None before the session.
    hours: Option<Hours>,
    /// The inbox's team, for who is online.
    agents: Vec<Agent>,
    /// The main window's screen (its path), for the team.
    screen: String,
}

/// Whether the team is around, for the conversation's header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Availability {
    Online(ReplyTime),
    Away(Back),
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn api_error(error: SupportError) -> ApiError {
    ApiError::Network(error.to_string())
}

// ---- what the UI asks --------------------------------------------------------

/// Hydra Support as the chat window's conversation partner.
pub fn friend() -> UserFriend {
    UserFriend {
        id: chat::SUPPORT_CHAT_FRIEND_ID.into(),
        display_name: app::tr("support.name").to_string(),
        ..Default::default()
    }
}

/// "Need help?" shows: signed in with a subscription, or with a support
/// conversation already going.
pub fn available() -> bool {
    app::api().is_logged_in()
        && (super::library_sync::has_active_subscription() || has_conversation())
}

pub fn has_conversation() -> bool {
    STATE.with(|s| s.borrow().conversation.is_some())
}

/// A conversation that isn't solved.
pub fn is_open() -> bool {
    STATE.with(|s| {
        s.borrow()
            .conversation
            .as_ref()
            .is_some_and(|c| c.status != Status::Resolved)
    })
}

pub fn is_resolved() -> bool {
    STATE.with(|s| {
        s.borrow()
            .conversation
            .as_ref()
            .is_some_and(|c| c.status == Status::Resolved)
    })
}

/// A message reopens a solved conversation (else it starts a new one).
pub fn reopens() -> bool {
    STATE.with(|s| s.borrow().messages_after_resolved)
}

/// The inbox lets the user mark a conversation as solved.
pub fn can_resolve() -> bool {
    STATE.with(|s| s.borrow().can_resolve)
}

pub fn last_message() -> Option<ChatConversationLastMessage> {
    STATE.with(|s| s.borrow().last.clone())
}

/// The team member typing, for "Ana is typing…".
pub fn typing_agent() -> Option<String> {
    STATE.with(|s| s.borrow().typing_agent.clone())
}

/// The team online (a member online, or within business hours) and how
/// soon they answer, else when they are back. None before the session.
pub fn availability() -> Option<Availability> {
    STATE.with(|s| {
        let s = s.borrow();
        let hours = s.hours.as_ref()?;
        let now = chrono::Utc::now();
        Some(if s.agents.iter().any(|a| a.online) || hours.is_open(now) {
            Availability::Online(hours.reply_time)
        } else {
            Availability::Away(hours.back(now))
        })
    })
}

/// The main window's screen changed (its path, as `/game/steam/1091500`).
pub fn set_screen(path: &str) {
    STATE.with(|s| s.borrow_mut().screen = path.to_string());
}

/// The screen for the team: the path with its query decoded.
fn screen() -> Option<String> {
    let path = STATE.with(|s| s.borrow().screen.clone());
    if path.is_empty() {
        return None;
    }
    let Ok(parsed) = reqwest::Url::parse(&format!("hydra://app{path}")) else {
        return Some(path);
    };
    let query: Vec<String> = parsed
        .query_pairs()
        .map(|(k, v)| format!("{k}={v}"))
        .collect();
    Some(if query.is_empty() {
        parsed.path().to_string()
    } else {
        format!("{}?{}", parsed.path(), query.join("&"))
    })
}

/// "Need help?": the chat window on the support conversation.
pub fn open(cx: &mut App) {
    if !prepare() {
        return;
    }
    crate::chat_window::open(friend(), cx);
    refresh_agents(cx);
}

/// Who of the team is online, when a session is going.
fn refresh_agents(_cx: &mut App) {
    let client = {
        let shared = shared();
        shared.session.as_ref().and(shared.client.clone())
    };
    let Some(client) = client else { return };
    let generation = generation();
    ui_thread::spawn(
        "support-agents",
        move || client.agents(),
        move |result, cx| match result {
            Ok(agents) if current(generation) => {
                STATE.with(|s| s.borrow_mut().agents = agents);
                refresh_views(cx);
            }
            Ok(_) => {}
            Err(error) => log::warn!("Support team: {error}"),
        },
    );
}

/// The signed-in user's identity for the workers; false when signed out.
/// Another user's session is dropped.
fn prepare() -> bool {
    let Some(user) = app::user_details() else {
        return false;
    };
    let language = app::i18n().language().to_string();
    let Some(identity) = cw::identity_from_user(
        &user,
        hydra_core::config::is_staging(),
        &language,
        hydra_core::config::app_version(),
    ) else {
        return false;
    };
    let user_id = user
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let mut shared = shared();
    if shared.user_id != user_id {
        GENERATION.fetch_add(1, Ordering::SeqCst);
        shared.client = None;
        shared.session = None;
        shared.identity = None;
        shared.screen_sent = None;
        shared.user_id = user_id;
    }
    // the signed identity, once hydra-api gave it, stays
    let signed = shared
        .identity
        .as_ref()
        .filter(|kept| kept.identifier_hash.is_some())
        .map(|kept| (kept.identifier.clone(), kept.identifier_hash.clone()));
    shared.identity = Some(match signed {
        Some((identifier, identifier_hash)) => Identity {
            identifier,
            identifier_hash,
            ..identity
        },
        None => identity,
    });
    if let Some(client) = &shared.client {
        client.set_language(&language);
    }
    shared.language = language;
    true
}

/// hydra-api's signature of the user's identifier (Chatwoot's identity
/// validation). Without it (an older API, or no secret set there) the
/// identity goes unsigned, as before.
fn signed_identity(mut identity: Identity) -> Identity {
    match app::api().get(IDENTITY_PATH, &[], Options::default()) {
        Ok(value) => {
            let text = |key: &str| {
                value
                    .get(key)
                    .and_then(Value::as_str)
                    .filter(|v| !v.is_empty())
                    .map(str::to_string)
            };
            if let (Some(identifier), Some(hash)) = (text("identifier"), text("identifierHash")) {
                identity.identifier = identifier;
                identity.identifier_hash = Some(hash);
            }
        }
        Err(error) => log::info!("Support identity unsigned: {error}"),
    }
    identity
}

/// The started session, when it belongs to the account at `generation`.
fn started_session(generation: u64) -> Result<Option<(Arc<Client>, Session)>, SupportError> {
    let shared = shared();
    if !current(generation) {
        return Err(stale());
    }
    Ok(shared.client.clone().zip(shared.session.clone()))
}

/// The session of the account at `generation`, started on first use
/// (worker thread): the kept token when there is one, then the user's
/// identity and the conversation's labels. The requests run without the
/// shared lock, so the UI thread never waits for Chatwoot.
fn session_blocking(generation: u64) -> Result<(Arc<Client>, Session), SupportError> {
    // a test run never reaches the support team
    if hydra_core::test_mode::skip("support chat (Chatwoot)") {
        return Err(SupportError::Network("test mode".into()));
    }
    if let Some(started) = started_session(generation)? {
        return Ok(started);
    }
    let _starting = STARTING.lock().unwrap_or_else(|e| e.into_inner());
    // another worker may have started it meanwhile
    if let Some(started) = started_session(generation)? {
        return Ok(started);
    }
    let (user_id, identity, client, language) = {
        let shared = shared();
        let identity = shared.identity.clone().ok_or(SupportError::Unexpected)?;
        (
            shared.user_id.clone(),
            identity,
            shared.client.clone(),
            shared.language.clone(),
        )
    };
    let client = match client {
        Some(client) => client,
        None => {
            let kept = app::storage_get(&token_key(&user_id)).unwrap_or_default();
            Arc::new(Client::new(kept)?)
        }
    };
    client.set_language(&language);
    let identity = if identity.identifier_hash.is_some() {
        identity
    } else {
        let signed = signed_identity(identity);
        let mut shared = shared();
        if !current(generation) {
            return Err(stale());
        }
        shared.identity = Some(signed.clone());
        signed
    };
    let changes = conversation_changes();
    let started = client.start(&identity).and_then(|session| {
        let conversation = client.conversation()?;
        if conversation.is_some() {
            client.sync_labels(&identity.labels);
        }
        Ok((session, conversation))
    });
    // who of the team is online (the header's status)
    let agents = match &started {
        Ok(_) => client.agents().unwrap_or_else(|error| {
            log::warn!("Support team: {error}");
            Vec::new()
        }),
        Err(_) => Vec::new(),
    };
    {
        let mut shared = shared();
        if !current(generation) {
            return Err(stale());
        }
        // kept even when the start failed: its token is the contact's
        shared.client = Some(client.clone());
        let (session, _) = started.as_ref().map_err(Clone::clone)?;
        shared.session = Some(session.clone());
    }
    let (session, conversation) = started?;
    let kept = session.clone();
    ui_thread::invoke(move |cx| {
        // a live change while it loaded is newer than the fetched conversation
        let conversation = conversation.filter(|_| conversation_changes() == changes);
        on_session(generation, user_id, kept, conversation, agents, cx);
    });
    Ok((client, session))
}

/// The session started: kept for next time, the socket opened when there
/// is a conversation.
fn on_session(
    generation: u64,
    user_id: String,
    session: Session,
    conversation: Option<Conversation>,
    agents: Vec<Agent>,
    cx: &mut App,
) {
    if !current(generation) {
        return;
    }
    app::storage_set(&token_key(&user_id), &session.auth_token);
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.can_resolve = session.can_resolve;
        s.messages_after_resolved = session.messages_after_resolved;
        s.hours = Some(session.hours.clone());
        s.agents = agents;
        if let Some(conversation) = conversation {
            s.last_seen_at = s.last_seen_at.max(conversation.contact_last_seen_at);
            s.conversation = Some(conversation);
        }
    });
    if has_conversation() {
        connect_socket(&session.pubsub_token);
    }
    refresh_views(cx);
}

fn connect_socket(pubsub_token: &str) {
    if pubsub_token.is_empty()
        || STATE.with(|s| s.borrow().socket_for.as_deref() == Some(pubsub_token))
    {
        return;
    }
    // a socket per room and account: events still queued from an earlier
    // account are dropped
    let generation = generation();
    let socket = Socket::new(move |signal| {
        ui_thread::invoke(move |cx| {
            if current(generation) {
                on_signal(signal, cx);
            }
        })
    });
    let previous = STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.socket_for = Some(pubsub_token.to_string());
        s.socket.replace(socket.clone())
    });
    if let Some(previous) = previous {
        previous.close();
    }
    socket.connect(pubsub_token.to_string());
}

/// The chat window, the Friends window and the badges redraw.
fn refresh_views(cx: &mut App) {
    crate::chat_window::support_state_changed(cx);
    crate::friends_window::on_unread_changed(&super::chat::unread_state(), cx);
}

/// The team's messages the user hasn't read, into the chat badges.
fn update_unread(cx: &mut App) {
    let unread = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let seen = s.last_seen_at;
        s.unread = s.team_messages.values().filter(|at| **at > seen).count() as i64;
        s.unread
    });
    super::chat::set_support_unread(unread, cx);
}

/// A message's line in previews and notifications: its text, else its files'
/// names, else its cards' titles. None for images only.
fn preview_text(dto: &ChatMessageDto) -> Option<String> {
    use hydra_core::chat::ChatMessageKind as Kind;
    if !dto.body.is_empty() {
        return Some(dto.body.clone());
    }
    let join = |names: Vec<&str>| {
        let names: Vec<&str> = names.into_iter().filter(|n| !n.is_empty()).collect();
        (!names.is_empty()).then(|| names.join(", "))
    };
    if let Some(files) = dto.files.as_ref().filter(|f| !f.is_empty()) {
        return join(files.iter().map(|f| f.name.as_str()).collect());
    }
    match &dto.kind {
        Kind::Cards(cards) => join(cards.iter().map(|c| c.title.as_str()).collect()),
        Kind::Articles(articles) => join(articles.iter().map(|a| a.title.as_str()).collect()),
        Kind::Form(form) => join(form.fields.iter().map(|f| f.label.as_str()).collect()),
        Kind::Rating(_) => Some(app::tr("support.rating_title").to_string()),
        _ => None,
    }
}

fn record(info: &MessageInfo, dto: &ChatMessageDto) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        if info.from_team {
            s.team_messages.insert(info.id, info.created_at);
        }
        let newer = s.last.as_ref().is_none_or(|last| last.seq <= info.id);
        if newer {
            s.last = Some(ChatConversationLastMessage {
                seq: info.id,
                from_me: !info.from_team,
                text: preview_text(dto).unwrap_or_default(),
                created_at: dto.created_at.clone(),
                is_hidden: dto.hidden,
                attachment_count: dto.attachments.as_ref().map_or(0, Vec::len) as u32,
            });
        }
    });
}

/// Pages with nothing drawn that one history fetch goes past, at most.
const MAX_UNDRAWN_PAGES: usize = 10;

/// HYDRA_CHAT_MOCK (dev only): no Chatwoot behind the conversation.
fn mocked() -> bool {
    std::env::var_os("HYDRA_CHAT_MOCK").is_some()
}

/// HYDRA_CHAT_MOCK (dev only): a support conversation without Chatwoot,
/// open (Mark as solved shows) or solved.
pub fn mock(solved: bool) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.conversation = Some(Conversation {
            status: if solved {
                Status::Resolved
            } else {
                Status::Open
            },
            ..Default::default()
        });
        s.can_resolve = true;
    });
}

// ---- startup and sign-out ------------------------------------------------------

/// At start and after a sign-in: a kept session resumes (the conversation's
/// state, unread replies and the socket). Nothing when support was never used.
pub fn resume(_cx: &mut App) {
    if !prepare() {
        return;
    }
    let user_id = shared().user_id.clone();
    if app::storage_get(&token_key(&user_id)).is_none_or(|t| t.is_empty()) {
        return;
    }
    let generation = generation();
    ui_thread::spawn(
        "support-resume",
        move || -> Result<Option<(Conversation, u64, cw::Page)>, SupportError> {
            let (client, _) = session_blocking(generation)?;
            let changes = conversation_changes();
            let Some(conversation) = client.conversation()? else {
                return Ok(None);
            };
            let page = client.messages(None, None, chat::SUPPORT_CHAT_FRIEND_ID)?;
            Ok(Some((conversation, changes, page)))
        },
        move |result, cx| match result {
            Ok(Some((conversation, changes, page))) if current(generation) => {
                // solved or reopened while away: the header and the hint
                // follow, unless a live change came meanwhile (it is newer)
                STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    s.last_seen_at = s.last_seen_at.max(conversation.contact_last_seen_at);
                    if conversation_changes() == changes {
                        s.conversation = Some(conversation);
                    }
                });
                on_latest_page(&page, cx);
            }
            Ok(_) => {}
            Err(error) => log::warn!("Support resume: {error}"),
        },
    );
}

/// The newest messages: the sidebar's line and the unread count.
fn on_latest_page(page: &cw::Page, cx: &mut App) {
    STATE.with(|s| {
        if let Some(seen) = page.contact_last_seen_at {
            let mut s = s.borrow_mut();
            s.last_seen_at = s.last_seen_at.max(seen);
        }
    });
    for (info, dto) in &page.messages {
        record(info, dto);
    }
    update_unread(cx);
    refresh_views(cx);
}

/// Sign-out: the socket closes and the session is forgotten here (it stays
/// kept for that user).
pub fn on_sign_out() {
    GENERATION.fetch_add(1, Ordering::SeqCst);
    if let Some(socket) = STATE.with(|s| s.borrow_mut().socket.take()) {
        socket.close();
    }
    let mut shared = shared();
    shared.client = None;
    shared.session = None;
    shared.identity = None;
    shared.screen_sent = None;
    shared.user_id.clear();
    drop(shared);
    // the screen is the app's, not the account's
    STATE.with(|s| {
        let screen = std::mem::take(&mut s.borrow_mut().screen);
        *s.borrow_mut() = State {
            screen,
            ..State::default()
        };
    });
}

// ---- the chat window's requests (worker threads unless said) --------------------

/// A page of the support conversation: the latest, the one before `before`
/// or what came after `after` (Chatwoot message ids).
pub fn fetch_page(
    before: Option<i64>,
    after: Option<i64>,
    _take: u32,
) -> Result<ChatMessagesPage, ApiError> {
    let generation = generation();
    let (client, _) = session_blocking(generation).map_err(api_error)?;
    let fetch = |before, after| match client.messages(before, after, chat::SUPPORT_CHAT_FRIEND_ID) {
        // no conversation yet: nothing to show
        Err(SupportError::Status(404, _)) => Ok(cw::Page::default()),
        other => other.map_err(api_error),
    };
    let full = if after.is_some() {
        cw::NEWER_PAGE_SIZE
    } else {
        cw::PAGE_SIZE
    };
    let mut page = fetch(before, after)?;
    // a full page with nothing drawn (activity lines only) would come back
    // again for the same cursor: go on past it
    for _ in 0..MAX_UNDRAWN_PAGES {
        if !page.messages.is_empty() || page.count < full {
            break;
        }
        let next = if after.is_some() {
            page.newest_id.map(|id| fetch(None, Some(id)))
        } else {
            page.oldest_id.map(|id| fetch(Some(id), None))
        };
        match next {
            Some(next) => page = next?,
            None => break,
        }
    }
    let has_more = page.count >= full;
    let messages = page.messages.iter().map(|(_, dto)| dto.clone()).collect();
    if before.is_none() {
        ui_thread::invoke(move |cx| {
            if current(generation) {
                on_latest_page(&page, cx);
            }
        });
    }
    Ok(ChatMessagesPage {
        messages,
        has_more,
        can_send: true,
        ..Default::default()
    })
}

/// Sends a message (with files, maybe replying to one) to support. A solved
/// conversation reopens, or, where the inbox keeps them closed, a new one
/// starts. The screen the user is on goes along. UI thread.
pub fn send(
    text: String,
    files: Vec<SupportFile>,
    reply_to: Option<i64>,
    cx: &mut App,
    done: impl FnOnce(Result<ChatMessageDto, String>, &mut App) + Send + 'static,
) {
    if !prepare() {
        done(Err("support: signed out".into()), cx);
        return;
    }
    let resolved = is_resolved();
    let generation = generation();
    let screen = screen();
    ui_thread::spawn(
        "support-send",
        move || -> Result<(MessageInfo, ChatMessageDto), SupportError> {
            let (client, session) = session_blocking(generation)?;
            let labels = {
                let shared = shared();
                if !current(generation) {
                    return Err(stale());
                }
                shared
                    .identity
                    .as_ref()
                    .map(|i| i.labels.clone())
                    .unwrap_or_default()
            };
            let uploads: Vec<Upload> = files
                .into_iter()
                .map(|file| Upload {
                    bytes: file.bytes,
                    content_type: file.content_type,
                    name: file.name,
                })
                .collect();
            let id = chat::SUPPORT_CHAT_FRIEND_ID;
            let referer = screen.as_deref();
            let outgoing = Outgoing {
                text: &text,
                files: &uploads,
                reply_to,
                referer,
            };
            // a new conversation starts with text; files follow it
            let start = |text: &str| -> Result<(MessageInfo, ChatMessageDto), SupportError> {
                let opening = if text.is_empty() {
                    uploads
                        .iter()
                        .map(|u| u.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                } else {
                    text.to_string()
                };
                let first = client.start_conversation(&opening, referer, id)?;
                if uploads.is_empty() {
                    return Ok(first);
                }
                let files_only = Outgoing {
                    files: &uploads,
                    referer,
                    ..Default::default()
                };
                client.send_message(&files_only, &labels, id)
            };
            let fresh = resolved && !session.messages_after_resolved;
            let mut started = fresh;
            let sent = if fresh {
                start(&text)
            } else {
                match client.send_message(&outgoing, &labels, id) {
                    // solved, and the inbox keeps it closed: a new one
                    Err(SupportError::Status(403, _)) => {
                        started = true;
                        start(&text)
                    }
                    other => other,
                }
            }?;
            let _ = client.typing(false);
            // a new conversation has no screen yet, whatever the last one had
            if started {
                shared().screen_sent = None;
            }
            share_screen(&client, screen.as_deref(), generation);
            Ok(sent)
        },
        move |result, cx| match result {
            Ok(_) if !current(generation) => done(Err(stale().to_string()), cx),
            Ok((info, dto)) => {
                record(&info, &dto);
                // the conversation is open now (started or reopened)
                conversation_changed();
                STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    match &mut s.conversation {
                        Some(c) => c.status = Status::Open,
                        None => s.conversation = Some(Conversation::default()),
                    }
                });
                if let Some(session) = shared().session.clone() {
                    connect_socket(&session.pubsub_token);
                }
                refresh_views(cx);
                done(Ok(dto), cx);
            }
            Err(error) => {
                log::error!("Failed to send support message: {error}");
                if error.is_auth() && current(generation) {
                    forget_session();
                }
                done(Err(error.to_string()), cx);
            }
        },
    );
}

/// The screen the user wrote from, on the conversation for the team (a
/// conversation attribute, sent when it changed). Worker thread.
fn share_screen(client: &Client, screen: Option<&str>, generation: u64) {
    let Some(screen) = screen else { return };
    if shared().screen_sent.as_deref() == Some(screen) {
        return;
    }
    match client.set_conversation_attributes(&json!({ "screen": screen })) {
        Ok(()) => {
            let mut shared = shared();
            if current(generation) {
                shared.screen_sent = Some(screen.to_string());
            }
        }
        Err(error) => log::warn!("Support screen: {error}"),
    }
}

/// The answer to a card: the option picked, the form's values or the email
/// asked for. `done` learns whether Chatwoot saved it.
pub fn answer(
    message_id: i64,
    email: Option<String>,
    values: Value,
    cx: &mut App,
    done: impl FnOnce(bool, &mut App) + 'static,
) {
    let client = {
        let shared = shared();
        shared.session.as_ref().and(shared.client.clone())
    };
    let Some(client) = client else {
        // HYDRA_CHAT_MOCK: no Chatwoot; the answer "saves"
        let saved = mocked();
        cx.defer(move |cx| done(saved, cx));
        return;
    };
    ui_thread::spawn_local(
        cx,
        move || client.answer(message_id, email.as_deref(), values),
        move |result, cx| {
            if let Err(error) = &result {
                log::error!("Failed to answer the support card: {error}");
            }
            done(result.is_ok(), cx);
        },
    );
}

/// The session is no longer valid: the next request starts a new one.
fn forget_session() {
    let mut shared = shared();
    shared.session = None;
    shared.client = None;
    let key = token_key(&shared.user_id);
    drop(shared);
    app::storage_remove(&key);
    STATE.with(|s| s.borrow_mut().socket_for = None);
}

/// The team sees the user typing (the composer pings at most every 3s).
pub fn send_typing() {
    let client = {
        let shared = shared();
        shared.session.as_ref().and(shared.client.clone())
    };
    if let Some(client) = client.filter(|_| has_conversation()) {
        std::thread::spawn(move || {
            let _ = client.typing(true);
        });
    }
}

/// The user read the conversation: Chatwoot's last seen, and no unread.
pub fn mark_read(seq: i64, cx: &mut App, done: impl FnOnce(bool, &mut App) + 'static) {
    let client = {
        let shared = shared();
        shared.session.as_ref().and(shared.client.clone())
    };
    let Some(client) = client.filter(|_| seq > 0 && has_conversation()) else {
        cx.defer(move |cx| done(false, cx));
        return;
    };
    // read here at once; Chatwoot's mark follows
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let newest = s.team_messages.values().copied().max().unwrap_or(0);
        s.last_seen_at = s.last_seen_at.max(newest);
    });
    update_unread(cx);
    ui_thread::spawn_local(
        cx,
        move || client.update_last_seen(),
        move |result, cx| {
            if let Err(error) = &result {
                log::warn!("Support last seen: {error}");
            }
            done(result.is_ok(), cx);
        },
    );
}

/// Mark as solved.
pub fn resolve(_cx: &mut App) {
    let client = {
        let shared = shared();
        shared.session.as_ref().and(shared.client.clone())
    };
    let Some(client) = client else { return };
    let generation = generation();
    ui_thread::spawn(
        "support-resolve",
        move || client.resolve(),
        move |result, cx| {
            if !current(generation) {
                return;
            }
            match result {
                Ok(()) => {
                    conversation_changed();
                    STATE.with(|s| {
                        if let Some(c) = s.borrow_mut().conversation.as_mut() {
                            c.status = Status::Resolved;
                        }
                    });
                }
                Err(error) => {
                    log::error!("Failed to mark the support conversation as solved: {error}");
                    // the inbox doesn't allow it: the button goes
                    if matches!(error, SupportError::Status(403, _)) {
                        STATE.with(|s| s.borrow_mut().can_resolve = false);
                    }
                }
            }
            refresh_views(cx);
        },
    );
}

/// The satisfaction survey's rating, and its comment when sent. `done`
/// learns whether Chatwoot saved it.
pub fn rate(
    message_id: i64,
    rating: u8,
    feedback: String,
    cx: &mut App,
    done: impl FnOnce(bool, &mut App) + 'static,
) {
    let client = {
        let shared = shared();
        shared.session.as_ref().and(shared.client.clone())
    };
    let Some(client) = client else {
        // HYDRA_CHAT_MOCK: no Chatwoot; the rating "saves"
        let saved = mocked();
        cx.defer(move |cx| done(saved, cx));
        return;
    };
    ui_thread::spawn_local(
        cx,
        move || client.rate(message_id, rating, &feedback),
        move |result, cx| {
            if let Err(error) = &result {
                log::error!("Failed to rate the support conversation: {error}");
            }
            done(result.is_ok(), cx);
        },
    );
}

// ---- the socket ---------------------------------------------------------------------

fn on_signal(signal: Signal, cx: &mut App) {
    match signal {
        Signal::Subscribed => {
            // events missed while away are never replayed
            crate::chat_window::support_resync(cx);
            resume(cx);
        }
        Signal::Rejected => {
            forget_session();
            resume_after_rejection(cx);
        }
        Signal::Event(event) => on_event(&event.name, &event.data, cx),
    }
}

/// A refused room: start a session again (it gets a new pubsub token).
fn resume_after_rejection(_cx: &mut App) {
    let generation = generation();
    ui_thread::spawn(
        "support-restart",
        move || session_blocking(generation).map(|_| ()),
        |result, _| {
            if let Err(error) = result {
                log::warn!("Support session: {error}");
            }
        },
    );
}

fn on_event(name: &str, data: &Value, cx: &mut App) {
    let id = chat::SUPPORT_CHAT_FRIEND_ID;
    match name {
        "message.created" => {
            let Some((info, dto)) = cw::parse_message(data, id) else {
                return;
            };
            let known = STATE.with(|s| {
                let s = s.borrow();
                s.team_messages.contains_key(&info.id)
                    || s.last.as_ref().is_some_and(|l| l.seq >= info.id)
            });
            record(&info, &dto);
            STATE.with(|s| {
                let mut s = s.borrow_mut();
                if s.conversation.is_none() {
                    s.conversation = Some(Conversation::default());
                }
                if info.from_team {
                    s.typing_agent = None;
                }
            });
            let visible = crate::chat_window::is_conversation_visible(id);
            if info.from_team && visible {
                STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    s.last_seen_at = s.last_seen_at.max(info.created_at);
                });
            }
            update_unread(cx);
            crate::chat_window::support_message(dto.clone(), cx);
            refresh_views(cx);
            if info.from_team && !known && !visible {
                let body = match preview_text(&dto) {
                    Some(text) => text,
                    None => {
                        let count = dto.attachments.as_ref().map_or(1, Vec::len);
                        app::i18n().t_count(
                            "notifications.chat_message_images",
                            count as f64,
                            &[("count", count.to_string().into())],
                        )
                    }
                };
                let sender = dto.sender_name.clone().unwrap_or_default();
                super::chat::notify_support_reply(&sender, body, cx);
            }
        }
        "message.updated" => {
            if let Some((_, dto)) = cw::parse_message(data, id) {
                crate::chat_window::support_message_updated(dto, cx);
            }
        }
        "conversation.created" | "conversation.status_changed" | "conversation.opened" => {
            if let Some(conversation) = cw::parse_conversation(data) {
                conversation_changed();
                STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    s.last_seen_at = s.last_seen_at.max(conversation.contact_last_seen_at);
                    s.conversation = Some(conversation);
                });
                refresh_views(cx);
            }
        }
        "conversation.typing_on" => {
            let user = data.get("user");
            let name = user
                .and_then(|u| u.get("available_name").or_else(|| u.get("name")))
                .and_then(Value::as_str)
                .filter(|n| !n.is_empty())
                .map(str::to_string);
            STATE.with(|s| s.borrow_mut().typing_agent = name);
            crate::chat_window::on_typing(id, cx);
        }
        "conversation.typing_off" => {
            STATE.with(|s| s.borrow_mut().typing_agent = None);
            crate::chat_window::on_typing_stopped(id, cx);
        }
        "presence.update" => {
            STATE.with(|s| cw::apply_presence(&mut s.borrow_mut().agents, data));
            refresh_views(cx);
        }
        _ => {}
    }
}
