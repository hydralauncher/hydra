//! The friends and chat windows' app-level state: their saved bounds, the
//! session restored on startup (and its LevelDB shapes), what the chat
//! window reports, and the friends snapshot.

use serde::{Deserialize, Serialize};

use crate::chat::{FriendRequest, UserFriend, is_friend_id};

/// LevelDB keys, the same as the Electron app's.
pub const SOCIAL_WINDOWS_SESSION_KEY: &str = "social-windows-session";
pub const SOCIAL_WINDOWS_BOUNDS_KEY: &str = "social-windows-bounds";
/// See `chat_unread::ChatNotificationCursor`.
pub const CHAT_NOTIFICATION_CURSOR_KEY: &str = crate::chat_unread::CHAT_NOTIFICATION_CURSOR_KEY;

/// (width, height) in px.
pub const FRIENDS_WINDOW_DEFAULT_SIZE: (u32, u32) = (420, 780);
pub const FRIENDS_WINDOW_MIN_SIZE: (u32, u32) = (260, 360);
pub const CHAT_WINDOW_DEFAULT_SIZE: (u32, u32) = (560, 560);
pub const CHAT_WINDOW_MIN_SIZE: (u32, u32) = (400, 420);
/// The longest a painted friends window stays hidden waiting for its list.
pub const FRIENDS_WINDOW_SHOW_FALLBACK_MS: u64 = 400;
/// Both windows' background color (#1c1c1c).
pub const SOCIAL_WINDOW_BACKGROUND: u32 = 0x1c1c1c;

const MIN_VISIBLE_TITLE_BAR_WIDTH: f64 = 120.0;
const TITLE_BAR_HEIGHT: f64 = 35.0;

/// A window's position and size in its normal (not maximized) state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WindowRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SocialWindowKind {
    Friends,
    Chat,
}

/// The last normal bounds of each window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SocialWindowsBounds {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub friends: Option<WindowRect>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chat: Option<WindowRect>,
}

impl SocialWindowsBounds {
    pub fn get(&self, kind: SocialWindowKind) -> Option<WindowRect> {
        match kind {
            SocialWindowKind::Friends => self.friends,
            SocialWindowKind::Chat => self.chat,
        }
    }

    pub fn set(&mut self, kind: SocialWindowKind, rect: WindowRect) {
        match kind {
            SocialWindowKind::Friends => self.friends = Some(rect),
            SocialWindowKind::Chat => self.chat = Some(rect),
        }
    }
}

/// What [`resolve_social_window_bounds`] gives: the size, and the position
/// when the saved one is still reachable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvedWindowBounds {
    pub position: Option<(i32, i32)>,
    pub width: i32,
    pub height: i32,
}

fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

fn visible_area(rect: &WindowRect, area: &WindowRect) -> (f64, f64) {
    (
        (rect.x + rect.width).min(area.x + area.width) - rect.x.max(area.x),
        (rect.y + rect.height).min(area.y + area.height) - rect.y.max(area.y),
    )
}

/// The saved size (at least the minimum), and the saved position only when
/// at least 120px of the title bar is on a display's work area.
pub fn resolve_social_window_bounds(
    saved: Option<&WindowRect>,
    work_areas: &[WindowRect],
    minimum_size: (u32, u32),
) -> Option<ResolvedWindowBounds> {
    let saved = saved?;
    if ![saved.x, saved.y, saved.width, saved.height]
        .iter()
        .all(|v| v.is_finite())
    {
        return None;
    }
    let width = js_round(saved.width).max(minimum_size.0 as f64);
    let height = js_round(saved.height).max(minimum_size.1 as f64);
    let rect = WindowRect {
        x: js_round(saved.x),
        y: js_round(saved.y),
        width,
        height,
    };
    let title_bar = WindowRect {
        height: TITLE_BAR_HEIGHT,
        ..rect
    };
    let reachable = work_areas.iter().any(|area| {
        let (w, h) = visible_area(&title_bar, area);
        w >= MIN_VISIBLE_TITLE_BAR_WIDTH && h >= TITLE_BAR_HEIGHT
    });
    Some(ResolvedWindowBounds {
        position: reachable.then_some((rect.x as i32, rect.y as i32)),
        width: width as i32,
        height: height as i32,
    })
}

/// What was open when Hydra quit. Parses leniently: a session in an older
/// format (`chatFriendIds`) restores nothing.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SocialWindowsSession {
    #[serde(deserialize_with = "crate::chat::lenient")]
    pub friends_window_open: bool,
    #[serde(deserialize_with = "crate::chat::lenient_list")]
    pub chat_friends: Vec<UserFriend>,
    pub active_chat_friend_id: Option<String>,
    pub top_window: Option<SocialWindowKind>,
}

/// What to reopen on startup, and in which order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SocialWindowsRestorePlan {
    pub open_friends_window: bool,
    pub chat_friends: Vec<UserFriend>,
    pub active_chat_friend_id: Option<String>,
    pub show_order: Vec<SocialWindowKind>,
}

/// What to reopen on startup. `open_friends_window_on_startup` is the
/// `openFriendsWindowOnStartup` user preference.
pub fn get_social_windows_restore_plan(
    session: Option<&SocialWindowsSession>,
    open_friends_window_on_startup: bool,
) -> SocialWindowsRestorePlan {
    let chat_friends = session.map(|s| s.chat_friends.clone()).unwrap_or_default();
    let open_friends_window =
        session.is_some_and(|s| s.friends_window_open) || open_friends_window_on_startup;
    let show_order = get_social_windows_show_order(
        open_friends_window,
        !chat_friends.is_empty(),
        session.and_then(|s| s.top_window),
    );
    SocialWindowsRestorePlan {
        open_friends_window,
        chat_friends,
        active_chat_friend_id: session.and_then(|s| s.active_chat_friend_id.clone()),
        show_order,
    }
}

/// The window that was on top shows last.
pub fn get_social_windows_show_order(
    open_friends_window: bool,
    open_chat_window: bool,
    top_window: Option<SocialWindowKind>,
) -> Vec<SocialWindowKind> {
    let mut windows = Vec::new();
    if open_friends_window {
        windows.push(SocialWindowKind::Friends);
    }
    if open_chat_window {
        windows.push(SocialWindowKind::Chat);
    }
    if top_window == Some(SocialWindowKind::Friends) {
        windows.reverse();
    }
    windows
}

pub fn get_top_social_window(
    is_friends_window_open: bool,
    is_chat_window_open: bool,
    last_focused: Option<SocialWindowKind>,
) -> Option<SocialWindowKind> {
    match (is_friends_window_open, is_chat_window_open) {
        (true, true) => Some(last_focused.unwrap_or(SocialWindowKind::Chat)),
        (_, true) => Some(SocialWindowKind::Chat),
        (true, false) => Some(SocialWindowKind::Friends),
        (false, false) => None,
    }
}

/// The friends of `open_friend_ids`, in that order.
pub fn order_chat_friends<S: AsRef<str>>(
    open_friend_ids: &[S],
    open_friends: &[UserFriend],
) -> Vec<UserFriend> {
    open_friend_ids
        .iter()
        .filter_map(|id| open_friends.iter().find(|f| f.id == id.as_ref()).cloned())
        .collect()
}

/// What the chat window reports.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChatWindowState {
    pub active_friend_id: Option<String>,
    pub open_friend_ids: Vec<String>,
    pub open_friends: Vec<UserFriend>,
}

impl ChatWindowState {
    /// Only hashids and named friends get through.
    pub fn sanitized(self) -> Self {
        ChatWindowState {
            active_friend_id: self.active_friend_id.filter(|id| is_friend_id(id)),
            open_friend_ids: self
                .open_friend_ids
                .into_iter()
                .filter(|id| is_friend_id(id))
                .collect(),
            open_friends: self
                .open_friends
                .into_iter()
                .filter(|f| is_friend_id(&f.id))
                .collect(),
        }
    }
}

/// The session to save: the chat window brings back only its active
/// conversation (the sidebar reloads the rest).
pub fn social_windows_session(
    is_friends_window_open: bool,
    is_chat_window_open: bool,
    chat: &ChatWindowState,
    last_focused: Option<SocialWindowKind>,
) -> SocialWindowsSession {
    let chat_friends = if is_chat_window_open {
        let first = chat
            .active_friend_id
            .clone()
            .or_else(|| chat.open_friend_ids.first().cloned())
            .filter(|id| !id.is_empty());
        order_chat_friends(&first.into_iter().collect::<Vec<_>>(), &chat.open_friends)
    } else {
        Vec::new()
    };
    SocialWindowsSession {
        friends_window_open: is_friends_window_open,
        chat_friends,
        active_chat_friend_id: if is_chat_window_open {
            chat.active_friend_id.clone()
        } else {
            None
        },
        top_window: get_top_social_window(
            is_friends_window_open,
            is_chat_window_open,
            last_focused,
        ),
    }
}

/// A conversation waiting for the chat window to open its tab. A background
/// one was opened for an unseen message.
#[derive(Clone, Debug, PartialEq)]
pub struct PendingChatFriend {
    pub friend: UserFriend,
    pub is_background: bool,
}

/// Restoring the chat window: the conversation to activate and the pending
/// tabs to queue (foreground ones).
pub fn restore_chat_window_plan(
    friends: &[UserFriend],
    active_friend_id: Option<&str>,
) -> Option<(UserFriend, Vec<PendingChatFriend>)> {
    let active = friends
        .iter()
        .find(|f| Some(f.id.as_str()) == active_friend_id)
        .or_else(|| friends.first())?
        .clone();
    let pending = friends
        .iter()
        .cloned()
        .map(|friend| PendingChatFriend {
            friend,
            is_background: false,
        })
        .collect();
    Some((active, pending))
}

// ---- friends snapshot -------------------------------------------------------

/// Reopening the profile menu within this window reuses the last snapshot.
pub const FRIENDS_SNAPSHOT_MAX_AGE_MS: i64 = 15_000;

/// What the friends window paints on its first frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FriendsSnapshot {
    pub friends: Vec<UserFriend>,
    pub online_friends: i64,
    pub friend_requests: Vec<FriendRequest>,
}

/// One fetch at a time, results from before a sign-out dropped. `now` in
/// ms.
#[derive(Debug, Default)]
pub struct FriendsSnapshotCache {
    snapshot: Option<FriendsSnapshot>,
    fetched_at: i64,
    in_flight: Option<u64>,
    generation: u64,
}

impl FriendsSnapshotCache {
    /// The snapshot when it is fresh enough.
    pub fn fresh(&self, now: i64) -> Option<&FriendsSnapshot> {
        self.snapshot
            .as_ref()
            .filter(|_| now - self.fetched_at < FRIENDS_SNAPSHOT_MAX_AGE_MS)
    }

    /// Whether a fetch is running (readers wait for it).
    pub fn is_fetching(&self) -> bool {
        self.in_flight.is_some()
    }

    /// Some(token) when a fetch should start now (none running); fetch
    /// /profile/friends + /profile/friend-requests, then `finish_fetch`.
    pub fn begin_fetch(&mut self) -> Option<u64> {
        if self.in_flight.is_some() {
            return None;
        }
        self.in_flight = Some(self.generation);
        Some(self.generation)
    }

    /// Stores the snapshot unless the user signed out meanwhile. Returns
    /// whether it was stored.
    pub fn finish_fetch(
        &mut self,
        token: u64,
        snapshot: Option<FriendsSnapshot>,
        now: i64,
    ) -> bool {
        if self.in_flight == Some(token) {
            self.in_flight = None;
        }
        let Some(snapshot) = snapshot else {
            return false;
        };
        if token != self.generation {
            return false;
        }
        self.snapshot = Some(snapshot);
        self.fetched_at = now;
        true
    }

    /// Whatever is cached (read it once any running fetch has finished).
    pub fn get(&self) -> Option<&FriendsSnapshot> {
        self.snapshot.as_ref()
    }

    /// Forgets the snapshot on sign-out.
    pub fn clear(&mut self) {
        self.snapshot = None;
        self.fetched_at = 0;
        self.in_flight = None;
        self.generation += 1;
    }
}
