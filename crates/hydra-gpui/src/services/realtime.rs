//! What each realtime event does in the app. The socket itself is
//! hydra_core::realtime. Also the sidebar's online friends count: fetched
//! on connect, then only after friends events (throttled) and friend
//! actions. No timer: every install polling /profile/friends overloaded the
//! API at the 5.0 launch.

use std::cell::Cell;
use std::sync::{Arc, OnceLock};
use std::thread::LocalKey;
use std::time::{Duration, Instant};

use gpui::App;
use hydra_core::api::Options;
use hydra_core::realtime::{Envelope, Realtime, Reconnect};
use serde_json::Value;

use crate::{app, ui_thread};

static CLIENT: OnceLock<Arc<Realtime>> = OnceLock::new();

/// Friends refetches: leading + trailing within 10s.
const FRIENDS_UPDATE_THROTTLE: Duration = Duration::from_secs(10);

/// A reconnect after a shorter, clean (no drain, no resume) disconnect only
/// catches up the chat; the rest can wait for the next event.
const SHORT_DISCONNECT: Duration = Duration::from_secs(60);
/// The full resync starts at a random point in this window: after a drain
/// (a deploy reconnects every launcher at once) and after a long disconnect.
const DRAIN_RESYNC_SPREAD_MS: u64 = 90_000;
const LONG_DISCONNECT_RESYNC_SPREAD_MS: u64 = 15_000;

/// A leading + trailing throttle: the first call runs at once, and every
/// call inside the window collapses into one at its end.
struct Throttle {
    last: Cell<Option<Instant>>,
    trailing: Cell<bool>,
}

impl Throttle {
    const fn new() -> Self {
        Self {
            last: Cell::new(None),
            trailing: Cell::new(false),
        }
    }
}

thread_local! {
    /// The friends list changed (game sessions, reconnects).
    static FRIENDS_UPDATE: Throttle = const { Throttle::new() };
    /// A friend came online or went offline.
    static PRESENCE_UPDATE: Throttle = const { Throttle::new() };
    /// The last online count request failed: the socket's first connection
    /// retries it.
    static ONLINE_COUNT_STALE: Cell<bool> = const { Cell::new(false) };
    /// A full resync is waiting for its random start.
    static RESYNC_PENDING: Cell<bool> = const { Cell::new(false) };
    /// A full resync came due while the socket was down again: the next
    /// reconnect runs it, however short.
    static RESYNC_OWED: Cell<bool> = const { Cell::new(false) };
    /// Bumped by close: a waiting resync from before it is dropped.
    static RESYNC_GENERATION: Cell<u64> = const { Cell::new(0) };
}

pub fn init(cx: &mut App) {
    let api = app::api();
    let client = Realtime::new(
        api.clone(),
        |envelope| ui_thread::invoke(move |cx| handle(envelope, cx)),
        |reconnect| {
            ui_thread::invoke(move |cx| {
                if let Some(reconnect) = reconnect {
                    on_reconnected(reconnect, cx);
                } else if ONLINE_COUNT_STALE.with(Cell::get) {
                    // the count fetched before the socket failed (offline start)
                    refresh_friends_online(cx);
                }
            })
        },
    );
    let _ = CLIENT.set(client);
    if api.is_logged_in() {
        connect(cx);
    }
}

/// Connect (startup when signed in, and after a sign-in).
pub fn connect(cx: &mut App) {
    // the sidebar's online count; friends events keep it current from here
    refresh_friends_online(cx);
    // a Big Picture test run opens no socket (presence)
    if hydra_core::test_mode::skip("realtime socket (POST /auth/realtime)") {
        return;
    }
    if let Some(client) = CLIENT.get() {
        client.close();
        cancel_pending_resync();
        client.connect();
        // messages sent while the launcher was closed are never pushed
        super::chat::on_connect(cx);
    }
}

/// Reconnect now (the system resumed).
pub fn reconnect_now() {
    if let Some(client) = CLIENT.get() {
        client.reconnect_now();
    }
}

/// Close (sign-out).
pub fn close() {
    if let Some(client) = CLIENT.get() {
        client.close();
    }
    cancel_pending_resync();
    // a catch-up still running belongs to the previous account
    super::chat::cancel_catch_up();
}

fn text(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn handle(envelope: Envelope, cx: &mut App) {
    if std::env::var_os("HYDRA_DEBUG_REALTIME").is_some() {
        log::info!(target: "realtime", "{} {}", envelope.event, envelope.event_id);
    }
    let payload = envelope.payload;
    match envelope.event.as_str() {
        "friendRequest" => friend_request(&payload),
        "friendGameSession" => {
            friends_updated(cx);
            // the notification needs a display name
            let Some(display_name) = text(&payload, "displayName") else {
                return;
            };
            if super::prefs::get()
                .get("friendStartGameNotificationsEnabled")
                .and_then(Value::as_bool)
                == Some(false)
            {
                return;
            }
            super::notify::friend_started_playing(
                &display_name,
                text(&payload, "profileImageUrl"),
                text(&payload, "gameTitle"),
            );
        }
        // the online count and the friends window refetch, throttled: a
        // friend coming online or going offline is one event per friend
        "friendPresence" => {
            throttle(&PRESENCE_UPDATE, presence_changed, cx);
            // the chat window's dots follow now (no request)
            if let (Some(id), Some(online)) = (
                text(&payload, "friendId"),
                payload.get("isOnline").and_then(Value::as_bool),
            ) {
                crate::chat_window::on_presence(&id, online, cx);
            }
        }
        // the notifications resync
        "notification" => {
            super::notifications::on_remote_change(cx);
            super::leaderboard_notifications::publish(cx);
        }
        "chatMessage" => super::chat::on_message(&payload, cx),
        "chatTyping" => super::chat::on_typing(&payload, cx),
        "chatReaction" => super::chat::on_reaction(&payload, cx),
        "chatMessageHidden" => super::chat::on_visibility(&payload, true, cx),
        "chatMessageRestored" => super::chat::on_visibility(&payload, false, cx),
        "chatMessageRejected" => super::chat::on_rejected(&payload, cx),
        "screenshotModerated" => {
            crate::screenshots::on_moderated(&payload);
        }
        other => log::warn!(target: "realtime", "unhandled event {other}"),
    }
}

/// A friend request: resync the requests, then announce the sender.
fn friend_request(payload: &Value) {
    let api = app::api();
    let sender = text(payload, "senderId");
    ui_thread::spawn(
        "friend-request-event",
        move || {
            // the requests resync
            let _ = api.get("/profile/friend-requests", &[], Options::default());
            let sender = sender?;
            api.get(&format!("/users/{sender}"), &[], Options::default())
                .ok()
        },
        |user, cx| {
            crate::friends_window::on_friends_changed(cx);
            // the request may have made a friend (one request: these are rare)
            refresh_friends_online(cx);
            let Some(user) = user else { return };
            if !super::prefs::flag(&super::prefs::get(), "friendRequestNotificationsEnabled") {
                return;
            }
            let name = text(&user, "displayName").unwrap_or_default();
            super::notify::new_friend_request(&name, text(&user, "profileImageUrl"));
        },
    );
}

/// The friends changed: their views follow, throttled (leading + trailing,
/// 10s).
fn friends_updated(cx: &mut App) {
    throttle(&FRIENDS_UPDATE, friends_changed, cx);
}

fn friends_changed(cx: &mut App) {
    refresh_friends_online(cx);
    crate::friends_window::on_friends_changed(cx);
    crate::chat_window::on_friends_updated(cx);
}

/// The chat window skips this: `chat_window::on_presence` updates its dots
/// from the event.
fn presence_changed(cx: &mut App) {
    refresh_friends_online(cx);
    crate::friends_window::on_friends_changed(cx);
}

/// Runs `run` now, or once at the end of the window when it ran less than
/// FRIENDS_UPDATE_THROTTLE ago.
fn throttle(state: &'static LocalKey<Throttle>, run: fn(&mut App), cx: &mut App) {
    let now = Instant::now();
    match state.with(|t| t.last.get()) {
        Some(at) if now.duration_since(at) < FRIENDS_UPDATE_THROTTLE => {
            // one trailing call at the end of the window
            if state.with(|t| t.trailing.replace(true)) {
                return;
            }
            let wait = FRIENDS_UPDATE_THROTTLE - now.duration_since(at);
            cx.spawn(async move |cx| {
                cx.background_executor().timer(wait).await;
                cx.update(|cx| {
                    state.with(|t| {
                        t.trailing.set(false);
                        t.last.set(Some(Instant::now()));
                    });
                    run(cx);
                });
            })
            .detach();
        }
        _ => {
            state.with(|t| t.last.set(Some(now)));
            run(cx);
        }
    }
}

/// A friend action that can change who is a friend: the online count
/// follows. Accepting, undoing a friendship or blocking is one click and
/// one request.
pub fn on_friend_action(action: &str, cx: &mut App) {
    if matches!(action, "ACCEPTED" | "UNDO_FRIENDSHIP" | "BLOCK") {
        refresh_friends_online(cx);
    }
}

/// The sidebar's online friends (GET /profile/friends' onlineFriends).
pub fn refresh_friends_online(cx: &mut App) {
    let api = app::api();
    if !api.is_logged_in() {
        set_online(0, cx);
        return;
    }
    ui_thread::spawn(
        "friends-online",
        move || {
            api.get(
                "/profile/friends",
                &[("take", "5".into()), ("skip", "0".into())],
                Options::default(),
            )
            .ok()
            .and_then(|r| r.get("onlineFriends").and_then(Value::as_i64))
        },
        |online, cx| {
            ONLINE_COUNT_STALE.with(|stale| stale.set(online.is_none()));
            if let Some(online) = online {
                set_online(online.max(0) as u32, cx);
            }
        },
    );
}

fn set_online(count: u32, cx: &mut App) {
    app::session(cx).update(cx, |s, cx| {
        if s.friends_online != count {
            s.friends_online = count;
            cx.notify();
        }
    });
}

/// After a reconnect: how much to resync, and when. A deploy drains every
/// socket at once, so the resync after a drain is spread over 90s; a short
/// clean blip only catches up the chat (messages are never replayed, and
/// unread chat is what the user acts on), and the friends and notification
/// counts follow the next event.
fn on_reconnected(reconnect: Reconnect, cx: &mut App) {
    // the waiting resync covers this reconnect too
    if RESYNC_PENDING.with(Cell::get) {
        return;
    }
    let short = reconnect.offline < SHORT_DISCONNECT;
    let owed = RESYNC_OWED.with(Cell::get);
    if !reconnect.server_drain && !reconnect.resumed && short && !owed {
        super::chat::resync(cx);
        return;
    }
    let spread_ms = if reconnect.server_drain {
        DRAIN_RESYNC_SPREAD_MS
    } else if reconnect.resumed {
        // one machine waking up: no stampede, and its data is the stalest
        0
    } else {
        LONG_DISCONNECT_RESYNC_SPREAD_MS
    };
    let delay = Duration::from_millis((hydra_core::realtime::random() * spread_ms as f64) as u64);
    if delay.is_zero() {
        resync(cx);
        return;
    }
    RESYNC_PENDING.with(|p| p.set(true));
    let generation = RESYNC_GENERATION.with(Cell::get);
    cx.spawn(async move |cx| {
        cx.background_executor().timer(delay).await;
        cx.update(|cx| {
            if RESYNC_GENERATION.with(Cell::get) != generation {
                return;
            }
            RESYNC_PENDING.with(|p| p.set(false));
            if !app::api().is_logged_in() {
                return;
            }
            // down again: its requests would fail, so the next reconnect
            // runs the full resync instead of only the chat
            if !CLIENT.get().is_some_and(|c| c.is_connected()) {
                RESYNC_OWED.with(|o| o.set(true));
                return;
            }
            resync(cx);
        });
    })
    .detach();
}

/// Sign-out or a new connect: a waiting resync belonged to the old session.
fn cancel_pending_resync() {
    RESYNC_GENERATION.with(|g| g.set(g.get() + 1));
    RESYNC_PENDING.with(|p| p.set(false));
    RESYNC_OWED.with(|o| o.set(false));
}

/// Events missed while disconnected are not replayed: refetch.
fn resync(cx: &mut App) {
    RESYNC_OWED.with(|o| o.set(false));
    friends_updated(cx);
    super::notifications::refresh_count(cx);
    super::leaderboard_notifications::publish(cx);
    // open conversations refetch what they missed
    super::chat::resync(cx);
}
