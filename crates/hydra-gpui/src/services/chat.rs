//! Chat's app side: the unread store, the catch-up on connect, the official
//! messages, the sender profiles, the chat notifications and sound, and the
//! realtime chat events.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use gpui::{App, Task};
use hydra_core::api::Options;
use hydra_core::chat::{
    self, RealtimeChatMessage, RealtimeChatMessageRejected, RealtimeChatMessageVisibility,
    RealtimeChatReaction, RealtimeChatTyping, UserFriend, parse,
};
use hydra_core::chat_unread::{
    self, ChatMessageNotificationContext, ChatNotificationCursor, ChatSenderProfiles,
    ChatUnreadState, ChatUnreadStore,
};
use hydra_db::keys;
use hydra_media::wav;
use serde_json::{Value, json};

use crate::{app, ui_thread};

static CHAT_SOUND: &[u8] =
    include_bytes!("../../../../assets/big-picture/audio/Favorite Sound.wav");
const CHAT_SOUND_VOLUME: f32 = 0.35;

thread_local! {
    static STORE: RefCell<ChatUnreadStore> = RefCell::new(ChatUnreadStore::new());
    static BROADCAST_REVISION: Cell<u64> = const { Cell::new(u64::MAX) };
    static SENDERS: RefCell<ChatSenderProfiles> = RefCell::new(ChatSenderProfiles::default());
    /// Callbacks waiting for the unread load in flight ([`refresh`]).
    static REFRESH_WAITERS: RefCell<Vec<Box<dyn FnOnce(&mut App)>>> = const { RefCell::new(Vec::new()) };
    /// Bumped by [`cancel_catch_up`] (sign-out, a new connect).
    static CATCH_UP: Cell<u64> = const { Cell::new(0) };
    static CATCH_UP_RUNNING: Cell<bool> = const { Cell::new(false) };
    static OFFICIAL_TIMER: RefCell<Option<Task<()>>> = const { RefCell::new(None) };
    static OFFICIAL_POLLING: Cell<bool> = const { Cell::new(false) };
    /// Notifications from before a sign-out neither show nor react to
    /// clicks.
    static NOTIFY_SESSION: Cell<u64> = const { Cell::new(0) };
}

fn now_ms() -> i64 {
    app::now_ms() as i64
}

fn random() -> f64 {
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_i64(now_ms());
    (hasher.finish() % 1_000_000) as f64 / 1_000_000.0
}

fn tr_count(key: &str, count: f64, args: &[(&str, hydra_i18n::Arg)]) -> String {
    app::i18n().t_count(key, count, args)
}

/// The signed-in user's id (from the user details).
pub fn my_id() -> Option<String> {
    app::user_details()
        .and_then(|u| u.get("id").and_then(Value::as_str).map(str::to_string))
        .filter(|id| !id.is_empty())
}

// ---- unread store -------------------------------------------------------

/// The unread store's current state.
pub fn unread_state() -> ChatUnreadState {
    STORE.with(|s| s.borrow().to_state())
}

/// The store's broadcast: the sidebar badge, the friends and chat windows.
/// Only when something changed.
fn broadcast(cx: &mut App) {
    let (revision, state) = STORE.with(|s| {
        let s = s.borrow();
        (s.revision(), s.to_state())
    });
    if BROADCAST_REVISION.with(|r| r.replace(revision)) == revision {
        return;
    }
    let total = state.total_unread.max(0) as u32;
    app::session(cx).update(cx, |s, cx| {
        if s.unread_chat != total {
            s.unread_chat = total;
            cx.notify();
        }
    });
    crate::friends_window::on_unread_changed(&state, cx);
    crate::chat_window::on_unread_changed(&state, cx);
    crate::services::taskbar_badge::set_count(total, cx);
}

/// Reloads the unread counts, one load at a time; `done` runs after it.
pub fn refresh(cx: &mut App, done: impl FnOnce(&mut App) + 'static) {
    let api = app::api();
    if !api.is_logged_in() {
        // `done` always runs after the caller's update (it updates views)
        cx.defer(done);
        return;
    }
    REFRESH_WAITERS.with(|w| w.borrow_mut().push(Box::new(done)));
    let Some(load) = STORE.with(|s| s.borrow_mut().begin_load()) else {
        // already loading: the waiter runs when it lands
        return;
    };
    ui_thread::spawn(
        "chat-unread",
        move || match api.get("/profile/chats/unread", &[], Options::default()) {
            Ok(value) => parse(&value),
            Err(error) => {
                log::error!("Failed to load chat unread counts: {error}");
                None
            }
        },
        move |summary, cx| {
            STORE.with(|s| s.borrow_mut().finish_load(load, summary));
            broadcast(cx);
            let waiters = REFRESH_WAITERS.with(|w| std::mem::take(&mut *w.borrow_mut()));
            for waiter in waiters {
                waiter(cx);
            }
        },
    );
}

/// POST /profile/chats/{id}/read, or the official read.
pub fn mark_read(
    friend_id: &str,
    seq: i64,
    cx: &mut App,
    done: impl FnOnce(bool, &mut App) + 'static,
) {
    if !chat::is_friend_id(friend_id) || seq < 0 {
        // `done` always runs after the caller's update (it updates views)
        cx.defer(move |cx| done(false, cx));
        return;
    }
    if chat::is_support_friend_id(friend_id) {
        super::support::mark_read(seq, cx, done);
        return;
    }
    if friend_id == chat::OFFICIAL_CHAT_FRIEND_ID {
        if seq > 0 {
            official_mark_read(seq, cx, done);
        } else {
            cx.defer(move |cx| done(false, cx));
        }
        return;
    }
    let generation = STORE.with(|s| s.borrow().generation());
    let friend_id = friend_id.to_string();
    let id = friend_id.clone();
    let api = app::api();
    ui_thread::spawn_local(
        cx,
        move || {
            api.post(
                &chat::chat_path(&id, "read"),
                &json!({ "seq": seq }),
                Options::default(),
            )
            .map(|value| {
                value
                    .get("unreadCount")
                    .and_then(Value::as_i64)
                    .unwrap_or(0)
            })
            .map_err(|error| log::error!("Failed to mark chat as read: {error}"))
            .ok()
        },
        move |unread, cx| match unread {
            Some(count) => {
                STORE.with(|s| {
                    s.borrow_mut()
                        .set_unread(&friend_id, count, seq, generation)
                });
                broadcast(cx);
                done(true, cx);
            }
            None => done(false, cx),
        },
    );
}

// ---- official messages ----------------------------------------------------

/// Starts polling the official messages, with jitter, unless it runs.
fn official_start(cx: &mut App) {
    if OFFICIAL_TIMER.with(|t| t.borrow().is_some()) || OFFICIAL_POLLING.with(Cell::get) {
        return;
    }
    if !app::api().is_logged_in() {
        return;
    }
    official_schedule(chat_unread::official_first_poll_delay_ms(random()), cx);
}

fn official_stop() {
    OFFICIAL_TIMER.with(|t| t.borrow_mut().take());
}

fn official_schedule(delay_ms: u64, cx: &mut App) {
    let task = cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(Duration::from_millis(delay_ms))
            .await;
        let _ = cx.update(|cx| {
            OFFICIAL_TIMER.with(|t| t.borrow_mut().take());
            official_refresh(cx, |_| {});
        });
    });
    OFFICIAL_TIMER.with(|t| *t.borrow_mut() = Some(task));
}

/// Polls the official messages now (the chat window opened).
pub fn official_refresh(cx: &mut App, done: impl FnOnce(&mut App) + 'static) {
    let api = app::api();
    // `done` always runs after the caller's update: the chat window asks
    // from inside its own update and `done` updates it (a poll in flight
    // answered at once: "cannot update ChatWindow while it is already being
    // updated")
    if !api.is_logged_in() {
        cx.defer(done);
        return;
    }
    official_stop();
    if OFFICIAL_POLLING.with(|p| p.replace(true)) {
        cx.defer(done);
        return;
    }
    let (generation, read_mark) = STORE.with(|s| {
        let s = s.borrow();
        (s.generation(), s.official_read_mark())
    });
    let language = app::i18n().language().to_string();
    ui_thread::spawn_local(
        cx,
        move || {
            api.get(
                &format!("{}/unread", chat::OFFICIAL_MESSAGES_PATH),
                &[("language", language)],
                Options::default(),
            )
            .map_err(|error| log::error!("Failed to poll official messages: {error}"))
            .ok()
            .and_then(|v| {
                let parsed = chat_unread::parse_official_unread_summary(&v);
                if parsed.is_none() {
                    log::error!("Unexpected official messages response");
                }
                parsed
            })
        },
        move |summary, cx| {
            OFFICIAL_POLLING.with(|p| p.set(false));
            let next = summary.as_ref().map(|s| s.next_poll_seconds);
            if let Some(summary) = summary {
                STORE.with(|s| {
                    s.borrow_mut()
                        .apply_official_poll(summary.unread_count, generation, read_mark)
                });
                broadcast(cx);
            }
            done(cx);
            if !app::api().is_logged_in() {
                return;
            }
            let same_session = generation == STORE.with(|s| s.borrow().generation());
            official_schedule(
                chat_unread::official_next_poll_delay_ms(next, same_session, random()),
                cx,
            );
        },
    );
}

fn official_mark_read(seq: i64, cx: &mut App, done: impl FnOnce(bool, &mut App) + 'static) {
    let generation = STORE.with(|s| s.borrow().generation());
    let api = app::api();
    ui_thread::spawn_local(
        cx,
        move || {
            api.post(
                &format!("{}/read", chat::OFFICIAL_MESSAGES_PATH),
                &json!({ "upToSeq": seq }),
                Options::default(),
            )
            .map_err(|error| log::error!("Failed to mark official messages as read: {error}"))
            .is_ok()
        },
        move |ok, cx| {
            if ok {
                STORE.with(|s| s.borrow_mut().clear_official_unread(generation));
                broadcast(cx);
            }
            done(ok, cx);
        },
    );
}

// ---- catch-up -------------------------------------------------------------

fn read_cursor() -> Option<ChatNotificationCursor> {
    app::db()
        .get::<Value>(keys::CHAT_NOTIFICATION_CURSOR)
        .and_then(|v| serde_json::from_value(v).ok())
}

/// Never announce these messages again.
fn record_announced(user_id: &str, announced: &BTreeMap<String, String>) {
    let cursor = read_cursor();
    if let Some(next) = chat_unread::record_announced(cursor.as_ref(), user_id, announced)
        && let Ok(value) = serde_json::to_value(&next)
        && let Err(error) = app::db().put(keys::CHAT_NOTIFICATION_CURSOR, &value)
    {
        log::error!("Failed to record announced chat message: {error}");
    }
}

/// Reload the counts and announce what arrived while the launcher was closed
/// or offline (realtime never replays it).
pub fn catch_up(cx: &mut App, then: impl FnOnce(&mut App) + 'static) {
    if CATCH_UP_RUNNING.with(|r| r.replace(true)) {
        cx.defer(then);
        return;
    }
    let token = CATCH_UP.with(Cell::get);
    official_start(cx);
    refresh(cx, move |cx| {
        if CATCH_UP.with(Cell::get) == token {
            announce_missed(token, cx);
        }
        CATCH_UP_RUNNING.with(|r| r.set(false));
        then(cx);
    });
}

/// Stops a running catch-up (sign-out, a new connect).
pub fn cancel_catch_up() {
    CATCH_UP.with(|c| c.set(c.get() + 1));
    CATCH_UP_RUNNING.with(|r| r.set(false));
}

fn announce_missed(token: u64, cx: &mut App) {
    let Some(user_id) = my_id() else { return };
    let notified = chat_unread::read_notified_until(read_cursor().as_ref(), &user_id);
    let conversations = STORE.with(|s| s.borrow().get_unread_conversations());
    let missed = chat_unread::get_missed_chat_conversations(&conversations, &notified, |id| {
        crate::chat_window::is_conversation_open_in_focused_window(id)
    });
    if missed.conversations.is_empty() {
        return;
    }
    let announced: BTreeMap<String, String> = missed
        .conversations
        .iter()
        .map(|c| (c.friend_id.clone(), c.last_message_at.clone()))
        .collect();
    record_announced(&user_id, &announced);
    if !notifications_enabled() {
        return;
    }
    if missed.conversations.len() == 1 {
        let conversation = missed.conversations[0].clone();
        sender_profile(&conversation.friend_id, cx, move |sender, _| {
            if CATCH_UP.with(Cell::get) != token {
                return;
            }
            let Some(sender) = sender else { return };
            let title = app::tr_with_string(
                "notifications.chat_message_title",
                &[("displayName", sender.display_name.clone().into())],
            );
            let body = tr_count(
                "notifications.chat_unread_from_friend",
                conversation.unread_count as f64,
                &[("count", conversation.unread_count.to_string().into())],
            );
            let picture = sender.profile_image_url.clone();
            show_notification(title, body, picture, Click::Chat(sender));
        });
        return;
    }
    let title = tr_count(
        "notifications.chat_unread_summary_title",
        missed.message_count as f64,
        &[("count", missed.message_count.to_string().into())],
    );
    let body = tr_count(
        "notifications.chat_unread_summary_body",
        missed.conversations.len() as f64,
        &[("count", missed.conversations.len().to_string().into())],
    );
    show_notification(title, body, None, Click::Friends);
}

fn notifications_enabled() -> bool {
    super::prefs::get()
        .get("chatMessageNotificationsEnabled")
        .and_then(Value::as_bool)
        != Some(false)
}

/// GET /users/{id}, cached 5 minutes.
pub fn sender_profile(
    friend_id: &str,
    cx: &mut App,
    done: impl FnOnce(Option<UserFriend>, &mut App) + 'static,
) {
    if let Some(cached) = SENDERS.with(|s| s.borrow().get(friend_id, now_ms()).cloned()) {
        // after the current effects, never inside the caller's update
        cx.defer(move |cx| done(Some(cached), cx));
        return;
    }
    let api = app::api();
    let id = friend_id.to_string();
    let key = id.clone();
    ui_thread::spawn_local(
        cx,
        move || {
            api.get(&format!("/users/{id}"), &[], Options::default())
                .ok()
        },
        move |user: Option<Value>, cx| {
            let profile = user.map(|user| chat_unread::sender_profile_from_user(&key, &user));
            if let Some(profile) = &profile {
                SENDERS.with(|s| s.borrow_mut().insert(profile.clone(), now_ms()));
            }
            done(profile, cx);
        },
    );
}

// ---- notifications --------------------------------------------------------

enum Click {
    Chat(UserFriend),
    Friends,
}

/// A silent notification (chat plays its own sound) with the sender's
/// picture (else the tray icon); a click opens the chat or the friends list.
fn show_notification(title: String, body: String, picture: Option<String>, click: Click) {
    let session = NOTIFY_SESSION.with(Cell::get);
    let body = chat_unread::truncate_chat_notification_body(&body);
    let friend = match click {
        Click::Chat(friend) => Some(friend),
        Click::Friends => None,
    };
    super::notify::show_clickable_async(title, body, picture, move || {
        let friend = friend.clone();
        ui_thread::invoke(move |cx| {
            if NOTIFY_SESSION.with(Cell::get) != session {
                return;
            }
            match friend {
                Some(friend) => crate::chat_window::open(friend, cx),
                None => crate::friends_window::open(false, cx),
            }
        });
    });
    if !crate::chat_window::is_focused() {
        play_message_sound();
    }
}

/// Sign-out: later clicks on chat notifications do nothing.
fn close_notifications() {
    NOTIFY_SESSION.with(|s| s.set(s.get() + 1));
}

/// The chat message sound at 0.35 volume.
pub fn play_message_sound() {
    static CLIP: OnceLock<Option<Arc<wav::Clip>>> = OnceLock::new();
    if let Some(clip) = CLIP.get_or_init(|| wav::decode_wav(CHAT_SOUND).map(Arc::new)) {
        wav::play(clip.clone(), CHAT_SOUND_VOLUME);
    }
}

// ---- realtime chat events -------------------------------------------------

/// A chat message from the realtime connection.
pub fn on_message(payload: &Value, cx: &mut App) {
    let Some(message) = parse::<RealtimeChatMessage>(payload) else {
        return;
    };
    let Some(my_id) = my_id() else { return };
    let from_me = message.sender_id == my_id;
    let friend_id = message.friend_id(&my_id).to_string();
    crate::chat_window::on_message(&friend_id, message.to_dto(), cx);
    if from_me {
        return;
    }
    let is_new = STORE.with(|s| {
        s.borrow_mut().register_incoming(
            &friend_id,
            message.seq,
            &message.created_at,
            !crate::chat_window::is_conversation_visible(&friend_id),
        )
    });
    broadcast(cx);
    if is_new {
        let announced = BTreeMap::from([(friend_id.clone(), message.created_at.clone())]);
        record_announced(&my_id, &announced);
    }
    let notify = chat_unread::should_notify_chat_message(ChatMessageNotificationContext {
        notifications_enabled: notifications_enabled(),
        from_me,
        is_new_message: is_new,
        is_open_in_focused_chat_window: crate::chat_window::is_conversation_open_in_focused_window(
            &friend_id,
        ),
    });
    if !notify {
        return;
    }
    let body = if message.body.is_empty() {
        let count = message.attachments.as_ref().map_or(1, Vec::len);
        tr_count(
            "notifications.chat_message_images",
            count as f64,
            &[("count", count.to_string().into())],
        )
    } else {
        message.body.clone()
    };
    let session = NOTIFY_SESSION.with(Cell::get);
    sender_profile(&friend_id, cx, move |sender, cx| {
        let Some(sender) = sender else { return };
        if NOTIFY_SESSION.with(Cell::get) != session {
            return;
        }
        crate::chat_window::show_incoming_message(sender.clone(), cx);
        let title = app::tr_with_string(
            "notifications.chat_message_title",
            &[("displayName", sender.display_name.clone().into())],
        );
        let picture = sender.profile_image_url.clone();
        show_notification(title, body, picture, Click::Chat(sender));
    });
}

// ---- support (services/support.rs) -----------------------------------------

/// The support conversation's unread replies join the counts and badges.
pub fn set_support_unread(count: i64, cx: &mut App) {
    STORE.with(|s| s.borrow_mut().set_support_unread(count));
    broadcast(cx);
}

/// A support reply, announced like a friend's message: the same setting,
/// sound and click (the chat window on the support conversation).
pub fn notify_support_reply(sender: &str, body: String, cx: &mut App) {
    let friend = super::support::friend();
    let open = crate::chat_window::is_conversation_open_in_focused_window(&friend.id);
    if !notifications_enabled() || open {
        return;
    }
    crate::chat_window::show_incoming_message(friend.clone(), cx);
    let name = if sender.is_empty() {
        friend.display_name.clone()
    } else {
        format!("{sender} · {}", friend.display_name)
    };
    let title = app::tr_with_string(
        "notifications.chat_message_title",
        &[("displayName", name.into())],
    );
    show_notification(title, body, None, Click::Chat(friend));
}

/// A friend is typing.
pub fn on_typing(payload: &Value, cx: &mut App) {
    if let Some(typing) = parse::<RealtimeChatTyping>(payload) {
        crate::chat_window::on_typing(&typing.sender_id, cx);
    }
}

/// A reaction to a message.
pub fn on_reaction(payload: &Value, cx: &mut App) {
    let Some(reaction) = parse::<RealtimeChatReaction>(payload) else {
        return;
    };
    let Some(my_id) = my_id() else { return };
    let from_me = reaction.sender_id == my_id;
    let friend_id = if from_me {
        &reaction.recipient_id
    } else {
        &reaction.sender_id
    };
    crate::chat_window::on_reaction(
        friend_id,
        reaction.seq,
        from_me,
        reaction.emoji.clone(),
        &reaction.updated_at,
        cx,
    );
}

/// A message hidden or restored by moderation.
pub fn on_visibility(payload: &Value, hidden: bool, cx: &mut App) {
    let Some(event) = parse::<RealtimeChatMessageVisibility>(payload) else {
        return;
    };
    let Some(my_id) = my_id() else { return };
    let friend_id = if event.sender_id == my_id {
        &event.recipient_id
    } else {
        &event.sender_id
    };
    crate::chat_window::on_visibility(friend_id, event.seq, hidden, cx);
}

/// A message the server rejected: only for the user's own messages.
pub fn on_rejected(payload: &Value, cx: &mut App) {
    let Some(event) = parse::<RealtimeChatMessageRejected>(payload) else {
        return;
    };
    let Some(my_id) = my_id() else { return };
    if event.sender_id != my_id {
        return;
    }
    crate::chat_window::on_rejected(
        &event.recipient_id,
        &event.client_nonce,
        event.reason == chat::ChatRejectReason::Blocked,
        cx,
    );
}

/// The realtime resync: events missed while disconnected are never replayed.
pub fn resync(cx: &mut App) {
    catch_up(cx, crate::chat_window::on_resync);
}

/// The realtime connection opened (startup, sign-in): announce what arrived
/// meanwhile.
pub fn on_connect(cx: &mut App) {
    cancel_catch_up();
    catch_up(cx, |_| {});
    super::support::resume(cx);
}

/// Sign-out's chat part.
pub fn on_sign_out(cx: &mut App) {
    cancel_catch_up();
    STORE.with(|s| s.borrow_mut().clear());
    official_stop();
    SENDERS.with(|s| s.borrow_mut().clear());
    super::support::on_sign_out();
    close_notifications();
    broadcast(cx);
}
