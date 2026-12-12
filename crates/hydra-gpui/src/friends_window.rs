//! The Friends window: its own OS window with the title bar, the signed-in
//! user's hero (online orb, profile link, friend code that reveals on
//! hover), the search field that turns into the add-friend field, received
//! and sent requests, the Hydra row, and the online and offline friends
//! with their games.
//!
//! The profile menu prefetches the list, rows load their pictures as they
//! come near the viewport, and toasts show in this window while the main
//! window is off screen.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, AnyWindowHandle, App, AppContext, Context, Entity, FontWeight, InteractiveElement,
    IntoElement, MotionDurationExt, ParentElement, Render, RenderImage, ScrollWheelEvent,
    SharedString, StatefulInteractiveElement, Styled, Task, TitlebarOptions, Window, WindowBounds,
    WindowControlArea, WindowOptions, div, img, linear_color_stop, linear_gradient, millis,
    prelude::*, px, size, svg,
};
use gpui_elements::editable_text::{EditableTextState, TextChanged};
use hydra_core::api::{ApiError, Options};
use hydra_core::chat::{self, FriendRequest, FriendRequestType, ProfileFriends, UserFriend, parse};
use hydra_core::social::SocialWindowKind;
use serde_json::{Value, json};

use crate::anim_image::Picture;
use crate::app::{self, tr};
use crate::assets::icon;
use crate::components::ScrollArea;
use crate::components::button::{ButtonTheme, button};
use crate::components::focus;
use crate::components::text_field::text_state;
use crate::components::toast;
use crate::theme::{self, ease, hex, white};
use crate::ui_thread;

thread_local! {
    static OPEN: RefCell<Option<(AnyWindowHandle, Entity<FriendsWindow>)>> = const { RefCell::new(None) };
    /// The window's own toast layer (read without borrowing the window).
    static TOASTS: RefCell<Option<Entity<toast::Toasts>>> = const { RefCell::new(None) };
}

/// The friends window is open.
pub fn is_open() -> bool {
    OPEN.with(|o| o.borrow().is_some())
}

/// A loaded profile banner: the picture, and its first frame, shown while
/// the banner doesn't play.
#[derive(Clone)]
struct Banner {
    picture: Picture,
    first: Arc<RenderImage>,
}

/// Rows this close to the viewport load their pictures.
const LAZY_MARGIN: f32 = 400.0;

/// The rows near the viewport (lazy pictures): the list's rows have fixed
/// heights, so each row's offset is known while the list is built. A row
/// that came near once keeps its pictures.
#[derive(Default)]
struct Lazy {
    /// Pictures may load for the row being built.
    allow: bool,
    /// The offset of the next row in the list.
    cursor: f32,
    /// The scrolled band (with the margin) rows load in.
    band: (f32, f32),
    seen: HashSet<String>,
}

pub struct FriendsWindow {
    /// the window's root: keys go through it while nothing else has the
    /// focus (Tab starts there)
    root_focus: gpui::FocusHandle,
    /// the chat unread counts (the message buttons' badges and the sort)
    unread: hydra_core::chat_unread::ChatUnreadState,
    friends: Vec<UserFriend>,
    search_results: Option<Vec<UserFriend>>,
    requests: Vec<FriendRequest>,
    user: Option<Value>,
    field: Entity<EditableTextState>,
    field_text: String,
    /// The field takes focus on the next frame (add mode toggled).
    focus_field: bool,
    add_mode: bool,
    sending: bool,
    loading: bool,
    /// The user's section toggles; untouched sections collapse when empty.
    overrides: HashMap<&'static str, bool>,
    last_collapsed: HashMap<&'static str, bool>,
    /// the `backgroundImageUrl` of request senders (GET /users/{id})
    request_backgrounds: HashMap<String, Option<String>>,
    requested_backgrounds: HashSet<String>,
    opened: Instant,
    copied: bool,
    code_hover: bool,
    /// The friend code holds a press (its hover stays through it).
    code_pressed: bool,
    code_reveal: theme::Tween,
    /// The add-friend toggle's crossfade and the add actions' entrance.
    toggle_t: theme::Tween,
    add_enter: theme::Tween,
    search_request: u64,
    search_task: Option<Task<()>>,
    images: HashMap<String, Option<Arc<RenderImage>>>,
    /// Profile banners by URL, with their first frames.
    banners: HashMap<String, Option<Banner>>,
    /// The list row under the pointer: its banner plays.
    hovered_row: Option<SharedString>,
    /// The window is the active one: banners play only then.
    active: bool,
    /// The rows near the viewport (lazy pictures).
    lazy: Lazy,
    toasts: Entity<toast::Toasts>,
    scroll: ScrollArea,
    _sub: gpui::Subscription,
}

/// The open window (the social windows' session reads its bounds).
pub fn handle() -> Option<gpui::AnyWindowHandle> {
    OPEN.with(|o| o.borrow().as_ref().map(|(h, _)| *h))
}

/// Open the window (or bring it up), in add mode when asked.
pub fn open(add_mode: bool, cx: &mut App) {
    let open = OPEN.with(|o| o.borrow().clone());
    if let Some((window, entity)) = open {
        let ok = window
            .update(cx, |_, window, cx| {
                crate::services::deeplink::bring_to_front(window, cx)
            })
            .is_ok();
        if ok {
            if add_mode {
                entity.update(cx, |w, cx| w.set_add_mode(true, cx));
            }
            return;
        }
        OPEN.with(|o| o.borrow_mut().take());
    }
    let bounds = crate::services::social::window_bounds(SocialWindowKind::Friends, cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(tr("friends_window.title")),
            appears_transparent: true,
            // macOS: the lights centered on the 34px bar, the first dot 11px
            // in (the origin is the 16px-tall button frame's)
            traffic_light_position: cfg!(target_os = "macos").then(|| gpui::point(px(10.), px(9.))),
        }),
        window_min_size: Some(size(px(260.), px(360.))),
        window_decorations: crate::services::prefs::window_decorations(),
        app_id: Some(crate::services::taskbar_identity::APP_ID.into()),
        ..Default::default()
    };
    let result = crate::services::taskbar_identity::open_window(cx, options, |window, cx| {
        window.on_window_should_close(cx, |window, _| {
            crate::services::social::remember_bounds(window, SocialWindowKind::Friends);
            OPEN.with(|o| o.borrow_mut().take());
            true
        });
        crate::services::analytics::watch(window, "window.friends", cx);
        cx.new(|cx| {
            cx.observe_window_activation(window, |w: &mut FriendsWindow, window, cx| {
                w.active = window.is_window_active();
                if w.active {
                    crate::services::social::set_focused(SocialWindowKind::Friends);
                }
                // banners play only in the active window
                cx.notify();
            })
            .detach();
            FriendsWindow::new(add_mode, cx)
        })
    });
    match result {
        Ok(handle) => {
            if let Ok(entity) = handle.entity(cx) {
                OPEN.with(|o| *o.borrow_mut() = Some((handle.into(), entity)));
            }
        }
        Err(error) => log::error!("friends window: {error}"),
    }
}

/// A toast: the main window's when it is on screen, else this window's.
fn notify_toast(success: bool, title: SharedString, cx: &mut App) {
    if crate::shell::main_window_visible(cx) {
        if success {
            toast::success(title, cx);
        } else {
            toast::error(title, cx);
        }
        return;
    }
    if let Some(layer) = TOASTS.with(|t| t.borrow().clone()) {
        let kind = if success {
            toast::Kind::Success
        } else {
            toast::Kind::Error
        };
        toast::show_on(&layer, kind, title, None, toast::DEFAULT_MS, cx);
    }
}

// ---- the prefetched list ------------------------------------------------

/// How long a prefetched list stays fresh.
const SNAPSHOT_MAX_AGE: Duration = Duration::from_secs(15);

/// The list the profile menu prefetches so the window opens on real data.
#[derive(Clone)]
struct Snapshot {
    friends: Vec<UserFriend>,
    requests: Vec<FriendRequest>,
    at: Instant,
}

#[derive(Default)]
struct SnapshotCache {
    snapshot: Option<Snapshot>,
    in_flight: bool,
    /// Bumped on sign-out, so a prefetch from the old account is dropped.
    generation: u64,
}

thread_local! {
    static SNAPSHOT: RefCell<SnapshotCache> = RefCell::new(SnapshotCache::default());
}

/// Every friends page (GET /profile/friends, paged).
fn load_friends(api: &hydra_core::api::HydraApi) -> Result<Vec<UserFriend>, ApiError> {
    let mut friends: Vec<UserFriend> = Vec::new();
    let mut seen = HashSet::new();
    let mut skip = 0u32;
    loop {
        let page = api
            .get(
                chat::PROFILE_FRIENDS_PATH,
                &[
                    ("take", chat::PROFILE_FRIENDS_PAGE_SIZE.to_string()),
                    ("skip", skip.to_string()),
                ],
                Options::default(),
            )
            .map(|v| parse::<ProfileFriends>(&v).unwrap_or_default())?;
        let total = page.total_friends.max(0) as u32;
        for friend in page.friends {
            if seen.insert(friend.id.clone()) {
                friends.push(friend);
            }
        }
        skip += chat::PROFILE_FRIENDS_PAGE_SIZE;
        if skip >= total {
            break;
        }
    }
    Ok(friends)
}

fn load_requests(api: &hydra_core::api::HydraApi) -> Option<Vec<FriendRequest>> {
    api.get("/profile/friend-requests", &[], Options::default())
        .ok()
        .and_then(|v| parse::<Vec<FriendRequest>>(&v))
}

/// Prefetches the list (the profile menu opened, or the friends window is
/// about to be restored): skipped while one runs or a fresh one is cached.
pub fn prefetch() {
    let api = app::api();
    if !api.is_logged_in() {
        return;
    }
    let generation = SNAPSHOT.with(|c| {
        let mut c = c.borrow_mut();
        let fresh = c
            .snapshot
            .as_ref()
            .is_some_and(|s| s.at.elapsed() < SNAPSHOT_MAX_AGE);
        if c.in_flight || fresh {
            return None;
        }
        c.in_flight = true;
        Some(c.generation)
    });
    let Some(generation) = generation else { return };
    ui_thread::spawn(
        "friends-prefetch",
        move || {
            let friends = load_friends(&api);
            let requests = load_requests(&api);
            (friends, requests)
        },
        move |(friends, requests), cx| {
            let snapshot = match (friends, requests) {
                (Ok(friends), Some(requests)) => Some(Snapshot {
                    friends,
                    requests,
                    at: Instant::now(),
                }),
                (Err(error), _) => {
                    log::error!(target: "renderer", "Failed to prefetch friends: {error}");
                    None
                }
                _ => None,
            };
            let current = SNAPSHOT.with(|c| {
                let mut c = c.borrow_mut();
                if c.generation != generation {
                    return false;
                }
                c.in_flight = false;
                if let Some(snapshot) = &snapshot {
                    c.snapshot = Some(snapshot.clone());
                }
                true
            });
            // a window that opened meanwhile paints it
            if current
                && let Some(snapshot) = snapshot
                && let Some((_, entity)) = OPEN.with(|o| o.borrow().clone())
            {
                entity.update(cx, |w, cx| w.apply_snapshot(snapshot, cx));
            }
        },
    );
}

/// The cached snapshot while it is fresh.
fn fresh_snapshot() -> Option<Snapshot> {
    SNAPSHOT.with(|c| {
        c.borrow()
            .snapshot
            .clone()
            .filter(|s| s.at.elapsed() < SNAPSHOT_MAX_AGE)
    })
}

/// Signed out: the snapshot (and a prefetch in flight) belong to the old
/// account.
pub fn on_sign_out(cx: &mut App) {
    SNAPSHOT.with(|c| {
        let mut c = c.borrow_mut();
        c.snapshot = None;
        c.in_flight = false;
        c.generation += 1;
    });
    if let Some((window, _)) = OPEN.with(|o| o.borrow_mut().take()) {
        let _ = window.update(cx, |_, window, _| window.remove_window());
    }
}

/// The chat unread counts changed.
pub fn on_unread_changed(state: &hydra_core::chat_unread::ChatUnreadState, cx: &mut App) {
    if let Some((_, entity)) = OPEN.with(|o| o.borrow().clone()) {
        let state = state.clone();
        entity.update(cx, |w, cx| {
            w.unread = state;
            cx.notify();
        });
    }
}

/// The friends or the friend requests changed (realtime events).
pub fn on_friends_changed(cx: &mut App) {
    if let Some((_, entity)) = OPEN.with(|o| o.borrow().clone()) {
        entity.update(cx, |w, cx| {
            w.fetch_friends(cx);
            w.fetch_requests(cx);
        });
    }
}

fn text(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// The error text the add-friend checks match codes in: "<code> <status>",
/// else "Request failed with status code <status>".
fn error_message(error: &ApiError) -> String {
    match error {
        ApiError::Status { status, .. } => match error.code() {
            Some(code) => format!("{code} {status}"),
            None => format!("Request failed with status code {status}"),
        },
        other => other.to_string(),
    }
}

/// The skeleton: #1c1c1c with a #333 sweep fading out at both
/// ends (a 200%-wide, unrepeated gradient whose background-position runs
/// 150% -> -50% over 1.4s ease-in-out), starting at `started` (the rows'
/// 90ms stagger); before that the gradient rests at its start.
fn shimmer(w: f32, h: f32, radius: f32, started: Instant) -> impl IntoElement {
    div().w(px(w)).h(px(h)).flex_none().child(
        gpui::canvas(
            |_, _, _| (),
            move |bounds, _, window, _| paint_shimmer(window, bounds, radius, started),
        )
        .size_full(),
    )
}

fn paint_shimmer(
    window: &mut Window,
    bounds: gpui::Bounds<gpui::Pixels>,
    radius: f32,
    started: Instant,
) {
    use gpui::{Corners, PaintQuad, point};
    let base = hex(0x1c1c1c);
    window.paint_quad(
        PaintQuad::new(bounds)
            .background(base)
            .corner_radii(Corners::all(px(radius))),
    );
    let w = f32::from(bounds.size.width);
    let now = Instant::now();
    // the gradient's left edge: 0 before the delay, then -1.5w -> +0.5w
    let left = if now < started {
        0.0
    } else {
        let phase = ((now - started).as_secs_f32() / 1.4).fract();
        -1.5 * w + 2.0 * w * theme::ease_in_out(phase)
    };
    let light = hex(0x333333);
    let clear = theme::with_alpha(light, 0.0);
    let center = left + w;
    for (a, b, c0, c1) in [
        (left, center, clear, light),
        (center, left + 2.0 * w, light, clear),
    ] {
        let (x0, x1) = (a.max(0.0), b.min(w));
        if x1 <= x0 {
            continue;
        }
        // the visible part of the half band, colors at its clipped ends
        let lerp = |x: f32| (x - a) / (b - a);
        let band = gpui::Bounds {
            origin: point(bounds.origin.x + px(x0), bounds.origin.y),
            size: size(px(x1 - x0), bounds.size.height),
        };
        // the box's rounded corners where the band reaches its sides
        let r = px(radius);
        let (l, rt) = (x0 <= 0.0, x1 >= w);
        window.paint_quad(
            PaintQuad::new(band)
                .corner_radii(Corners {
                    top_left: if l { r } else { px(0.) },
                    bottom_left: if l { r } else { px(0.) },
                    top_right: if rt { r } else { px(0.) },
                    bottom_right: if rt { r } else { px(0.) },
                })
                .background(
                    gpui::linear_gradient(
                        90.0,
                        gpui::linear_color_stop(theme::mix(c0, c1, lerp(x0)), 0.0),
                        gpui::linear_color_stop(theme::mix(c0, c1, lerp(x1)), 1.0),
                    )
                    .color_space(gpui::ColorSpace::Srgb),
                ),
        );
    }
}

impl FriendsWindow {
    fn new(add_mode: bool, cx: &mut Context<Self>) -> Self {
        let field = text_state(cx);
        let sub = cx.subscribe(&field, |w: &mut Self, state, _: &TextChanged, cx| {
            let value = state.read(cx).as_str().to_string();
            w.field_edited(value, cx);
        });
        let mut window = FriendsWindow {
            root_focus: cx.focus_handle(),
            unread: crate::services::chat::unread_state(),
            friends: Vec::new(),
            search_results: None,
            requests: Vec::new(),
            user: app::user_details(),
            field,
            field_text: String::new(),
            focus_field: false,
            add_mode,
            sending: false,
            loading: true,
            overrides: HashMap::new(),
            last_collapsed: HashMap::new(),
            request_backgrounds: HashMap::new(),
            requested_backgrounds: HashSet::new(),
            opened: Instant::now(),
            copied: false,
            code_hover: false,
            code_pressed: false,
            code_reveal: theme::Tween::new(0.0, 200.0, ease),
            toggle_t: theme::Tween::new(if add_mode { 1.0 } else { 0.0 }, 200.0, ease),
            add_enter: theme::Tween::new(if add_mode { 1.0 } else { 0.0 }, 150.0, theme::ease_out),
            search_request: 0,
            search_task: None,
            images: HashMap::new(),
            banners: HashMap::new(),
            hovered_row: None,
            active: true,
            scroll: ScrollArea::new(),
            toasts: {
                let layer = toast::new_layer(cx);
                TOASTS.with(|t| *t.borrow_mut() = Some(layer.clone()));
                layer
            },
            lazy: Lazy {
                allow: true,
                ..Lazy::default()
            },
            _sub: sub,
        };
        // paint what the profile menu prefetched, then revalidate
        if let Some(snapshot) = fresh_snapshot() {
            window.apply_snapshot(snapshot, cx);
        }
        window.fetch_friends(cx);
        window.fetch_requests(cx);
        window.refresh_user(cx);
        window
    }

    fn set_add_mode(&mut self, add: bool, cx: &mut Context<Self>) {
        if add && !self.add_mode {
            self.add_enter.jump(0.0);
            self.add_enter.set(1.0, Instant::now());
        }
        self.add_mode = add;
        self.field_text.clear();
        self.search_results = None;
        self.search_request += 1;
        let field = self.field.clone();
        field.update(cx, |t, cx| t.emplace("", cx));
        // the field takes the keys
        self.focus_field = true;
        cx.notify();
    }

    fn fetch_friends(&mut self, cx: &mut Context<Self>) {
        let api = app::api();
        ui_thread::spawn("friends-fetch", move || load_friends(&api), {
            let weak = cx.entity().downgrade();
            move |result, cx| {
                let _ = weak.update(cx, |w, cx| {
                    match result {
                        Ok(friends) => w.friends = friends,
                        Err(error) => {
                            log::error!(target: "renderer", "Failed to load friends: {error}")
                        }
                    }
                    w.loading = false;
                    w.dev_unread();
                    cx.notify();
                });
            }
        });
    }

    /// HYDRA_DEV_FRIENDS_UNREAD=1: sample unread counts (the official
    /// account 2, the last two friends 5 and 120).
    fn dev_unread(&mut self) {
        if std::env::var_os("HYDRA_DEV_FRIENDS_UNREAD").is_some() {
            let by_friend = &mut self.unread.by_friend;
            by_friend.insert(chat::OFFICIAL_CHAT_FRIEND_ID.into(), 2);
            let n = self.friends.len();
            for (friend, count) in self.friends.iter().skip(n.saturating_sub(2)).zip([5, 120]) {
                by_friend.insert(friend.id.clone(), count);
            }
        }
    }

    /// The prefetched list painted before the revalidation answers.
    fn apply_snapshot(&mut self, snapshot: Snapshot, cx: &mut Context<Self>) {
        if !self.loading {
            return;
        }
        log::info!(target: "renderer", "Friends window painted the prefetched list");
        self.friends = snapshot.friends;
        self.requests = snapshot.requests;
        self.loading = false;
        self.dev_unread();
        self.fetch_request_backgrounds(cx);
        cx.notify();
    }

    fn fetch_requests(&mut self, cx: &mut Context<Self>) {
        let api = app::api();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "friend-requests",
            move || load_requests(&api),
            move |requests, cx| {
                if let Some(requests) = requests {
                    let _ = weak.update(cx, |w, cx| {
                        w.requests = requests;
                        w.fetch_request_backgrounds(cx);
                        cx.notify();
                    });
                }
            },
        );
    }

    /// GET /profile/me into this window.
    fn refresh_user(&mut self, cx: &mut Context<Self>) {
        let api = app::api();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "friends-me",
            move || {
                api.get(
                    "/profile/me",
                    &hydra_core::api::me_query(),
                    Options::default(),
                )
                .ok()
            },
            move |me, cx| {
                if let Some(me) = me {
                    let _ = weak.update(cx, |w, cx| {
                        w.user = Some(me);
                        cx.notify();
                    });
                }
            },
        );
    }

    fn field_edited(&mut self, value: String, cx: &mut Context<Self>) {
        if self.add_mode {
            // a friend code: trimmed, 8 characters at most
            let code = chat::normalize_friend_code(&value);
            if code != value {
                let field = self.field.clone();
                let normalized = code.clone();
                cx.defer(move |cx| field.update(cx, |t, cx| t.emplace(&normalized, cx)));
            }
            self.field_text = code;
            cx.notify();
            return;
        }
        self.field_text = value;
        // the debounced /profile/friends/search (300ms)
        self.search_request += 1;
        let query = self.field_text.trim().to_string();
        if query.is_empty() {
            self.search_results = None;
            self.search_task = None;
            cx.notify();
            return;
        }
        let request = self.search_request;
        self.search_task = Some(cx.spawn(async move |w, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(chat::FRIENDS_SEARCH_DEBOUNCE_MS))
                .await;
            let api = app::api();
            let results = cx
                .background_executor()
                .spawn(async move {
                    api.get(
                        chat::FRIENDS_SEARCH_PATH,
                        &[
                            ("query", query),
                            ("take", chat::FRIENDS_SEARCH_PAGE_SIZE.to_string()),
                            ("skip", "0".into()),
                        ],
                        Options::default(),
                    )
                    .ok()
                    .and_then(|v| v.get("friends").cloned())
                    .and_then(|v| parse::<Vec<UserFriend>>(&v))
                    .unwrap_or_default()
                })
                .await;
            let _ = w.update(cx, |w, cx| {
                if w.search_request == request {
                    w.search_results = Some(results);
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    fn own_id(&self) -> String {
        self.user
            .as_ref()
            .map(|u| text(u, "id"))
            .unwrap_or_default()
    }

    /// Sends a friend request to the code in the field.
    fn send_request(&mut self, cx: &mut Context<Self>) {
        let code = self.field_text.clone();
        if self.sending {
            return;
        }
        if code.chars().count() != chat::FRIEND_CODE_LENGTH {
            notify_toast(false, tr("user_profile.friend_code_length_error"), cx);
            return;
        }
        if self.own_id() == code {
            notify_toast(false, tr("friends_window.cannot_add_yourself"), cx);
            return;
        }
        if self.friends.iter().any(|f| f.id == code) {
            notify_toast(false, tr("friends_window.already_friends"), cx);
            return;
        }
        self.sending = true;
        cx.notify();
        let api = app::api();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "friend-request-send",
            move || {
                api.post(
                    "/profile/friend-requests",
                    &json!({ "friendCode": code }),
                    Options::default(),
                )
            },
            move |result, cx| {
                let _ = weak.update(cx, |w, cx| {
                    w.sending = false;
                    match result {
                        Ok(_) => {
                            w.set_add_mode(true, cx);
                            w.fetch_requests(cx);
                            crate::services::notifications::refresh_count(cx);
                            notify_toast(true, tr("user_profile.request_sent"), cx);
                        }
                        Err(error) => {
                            let known = chat::get_add_friend_error_key(&error_message(&error));
                            if known.is_none() {
                                log::error!(target: "renderer", "Failed to send a friend request: {error}");
                            }
                            let key = known
                                .map(|k| format!("friends_window.{}", k.as_str()))
                                .unwrap_or_else(|| "user_profile.error_adding_friend".into());
                            notify_toast(false, tr(&key), cx);
                        }
                    }
                    cx.notify();
                });
            },
        );
    }

    /// Opens the profile of the code in the field, only for a code that
    /// exists.
    fn open_code_profile(&mut self, cx: &mut Context<Self>) {
        let code = self.field_text.clone();
        if code.chars().count() != chat::FRIEND_CODE_LENGTH {
            notify_toast(false, tr("user_profile.friend_code_length_error"), cx);
            return;
        }
        let api = app::api();
        ui_thread::spawn(
            "friend-code-profile",
            {
                let code = code.clone();
                move || match api.get(&format!("/users/{code}"), &[], Options::default()) {
                    Ok(_) => true,
                    Err(error) => !chat::is_user_not_found_error(&error_message(&error)),
                }
            },
            move |exists, cx| {
                if exists {
                    crate::shell::focus_main_and_navigate(format!("/profile/{code}"), cx);
                } else {
                    notify_toast(false, tr("friends_window.friend_code_not_found"), cx);
                }
            },
        );
    }

    /// Accepts or refuses a request (PATCH), or cancels it (DELETE).
    fn update_request(&mut self, id: String, action: &'static str, cx: &mut Context<Self>) {
        let api = app::api();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "friend-request-update",
            move || {
                if action == "CANCEL" {
                    api.delete(
                        &format!("/profile/friend-requests/{id}"),
                        Options::default(),
                    )
                } else {
                    api.patch(
                        &format!("/profile/friend-requests/{id}"),
                        &json!({ "requestState": action }),
                        Options::default(),
                    )
                }
            },
            move |result, cx| {
                let _ = weak.update(cx, |w, cx| match result {
                    Ok(_) => {
                        w.fetch_requests(cx);
                        crate::services::notifications::refresh_count(cx);
                        if action == "ACCEPTED" {
                            w.fetch_friends(cx);
                        }
                        crate::services::realtime::on_friend_action(action, cx);
                    }
                    Err(error) if action == "CANCEL" => {
                        log::error!(target: "renderer", "Failed to cancel a friend request: {error}");
                        notify_toast(false, tr("user_profile.try_again"), cx)
                    }
                    Err(error) => {
                        log::error!(target: "renderer", "Failed to update a friend request ({action}): {error}")
                    }
                });
            },
        );
    }

    fn picture(
        &mut self,
        url: Option<&str>,
        size_px: f32,
        cx: &mut Context<Self>,
    ) -> Option<Arc<RenderImage>> {
        let url = url.filter(|u| u.starts_with("http"))?;
        let key = format!("{size_px}|{url}");
        if let Some(image) = self.images.get(&key) {
            return image.clone();
        }
        // a row far from the viewport waits until it comes near
        if !self.lazy.allow {
            return None;
        }
        self.images.insert(key.clone(), None);
        let weak = cx.entity().downgrade();
        crate::images::load_max_width(
            url.to_string(),
            (size_px * app::scale()).ceil() as u32,
            move |image, cx| {
                let _ = weak.update(cx, |w, cx| {
                    w.images.insert(key, Some(image));
                    cx.notify();
                });
            },
        );
        None
    }

    /// A profile banner at most `width_px` logical pixels wide (its own
    /// aspect). An animated GIF / WebP / APNG plays only when `playing` and
    /// the window is active; otherwise it shows its first frame. Every
    /// playing banner decodes its frames on the CPU, so a list of them kept
    /// several cores busy: a row's banner plays while the row is hovered.
    fn banner(
        &mut self,
        url: Option<&str>,
        width_px: f32,
        playing: bool,
        cx: &mut Context<Self>,
    ) -> Option<Picture> {
        let url = url.filter(|u| u.starts_with("http"))?;
        let key = format!("{width_px}|{url}");
        if let Some(banner) = self.banners.get(&key) {
            let play = playing && self.active;
            return banner.as_ref().map(|b| {
                if play {
                    b.picture.clone()
                } else {
                    Picture::Still(b.first.clone())
                }
            });
        }
        // a row far from the viewport waits until it comes near
        if !self.lazy.allow {
            return None;
        }
        self.banners.insert(key.clone(), None);
        let weak = cx.entity().downgrade();
        let max = (width_px * app::scale()).ceil() as u32;
        crate::images::load_processed_animated(
            url.to_string(),
            move |img| crate::anim_image::fit_width(img.into_rgba8(), max),
            move |picture, cx| {
                let _ = weak.update(cx, |w, cx| {
                    // not played yet: the frame on screen is the first
                    let first = picture.still();
                    w.banners.insert(key, Some(Banner { picture, first }));
                    cx.notify();
                });
            },
        );
        None
    }

    /// The avatar: the picture and the presence dot on its corner.
    fn avatar(
        &mut self,
        url: Option<&str>,
        size_px: f32,
        online: Option<bool>,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let image = self.picture(url, size_px, cx);
        // the orb: 12px with a 2px ring at the corner; the hero's is 15px
        // with a 3px ring, 2px in
        let (orb, ring, inset) = if size_px >= 56.0 {
            (15.0, 3.0, 2.0)
        } else {
            (12.0, 2.0, 0.0)
        };
        div()
            .relative()
            .size(px(size_px))
            .flex_none()
            .child(
                div()
                    .relative()
                    .size_full()
                    .rounded(px(4.))
                    .overflow_hidden()
                    .bg(hex(theme::BACKGROUND))
                    .flex()
                    .items_center()
                    .justify_center()
                    // GPUI clips square: the picture rounds its own corners
                    .map(|d| match image {
                        Some(i) => d.child(crate::components::cover::cover_rounded(i, 4.)),
                        None => d.child(
                            svg()
                                .path(icon("person"))
                                .size(px(size_px * 0.7))
                                .text_color(hex(theme::MUTED)),
                        ),
                    })
                    // the 1px border over the picture
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(px(4.))
                            .border_1()
                            .border_color(theme::border()),
                    ),
            )
            .children(online.map(|online| {
                div()
                    .absolute()
                    .right(px(inset))
                    .bottom(px(inset))
                    .size(px(orb))
                    .rounded_full()
                    .bg(hex(theme::BACKGROUND))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .size(px(orb - 2.0 * ring))
                            .rounded_full()
                            .bg(if online {
                                hex(theme::SUCCESS)
                            } else {
                                hex(0x6d6d6d)
                            }),
                    )
            }))
    }

    /// A section is collapsed by the user's toggle, else when it is empty.
    fn is_collapsed(&self, key: &'static str, empty: bool) -> bool {
        if key == "sent" {
            return self.overrides.get(key).copied().unwrap_or(false);
        }
        self.overrides.get(key).copied().unwrap_or(empty)
    }

    /// A section's header: the chevron, the title and the count pill (or a
    /// shimmer while loading), pinned to the top of its section while the
    /// section scrolls under it.
    fn section_header(
        &self,
        key: &'static str,
        title: SharedString,
        count: Option<(usize, &'static str)>,
        collapsed: bool,
        top: f32,
        // the section's place: the header comes before its rows in the tab
        // order but paints over them (sticky)
        place: &gpui::TabAnchor,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let group: SharedString = format!("friends-section-{key}").into();
        let fg = |hover: bool| {
            if hover {
                hex(theme::MUTED)
            } else {
                hex(theme::BODY)
            }
        };
        let interactive = count.is_some();
        div()
            .id(group.clone())
            .group(group.clone())
            .tab_before(place)
            .absolute()
            .left_0()
            .right_0()
            .top(px(top))
            .h(px(34.))
            .bg(hex(theme::BACKGROUND))
            .flex()
            .items_center()
            .gap(px(4.))
            .text_color(fg(false))
            .transitions(|t| t.text_color(millis(200).with_easing(ease)))
            .when(interactive, |d| {
                d.cursor_pointer()
                    .hover(move |s| s.text_color(fg(true)))
                    .map(focus::keyboard_button)
                    .on_click(cx.listener(move |w, _, _, cx| {
                        let collapsed = w.last_collapsed.get(key).copied().unwrap_or(false);
                        w.overrides.insert(key, !collapsed);
                        cx.notify();
                    }))
            })
            .child(
                svg()
                    .path(icon(if collapsed {
                        "chevron-right"
                    } else {
                        "chevron-down"
                    }))
                    .size(px(16.))
                    .text_color(fg(false))
                    .group_hover(group.clone(), move |s| {
                        if interactive {
                            s.text_color(fg(true))
                        } else {
                            s
                        }
                    }),
            )
            .child(
                div()
                    .text_size(px(theme::SMALL_SIZE))
                    .font_weight(FontWeight::BOLD)
                    .child(title.to_uppercase()),
            )
            .child(match count {
                Some((n, tone)) => div()
                    .ml(px(4.))
                    .h(px(18.))
                    .min_w(px(18.))
                    .px(px(4.))
                    .rounded(px(9.))
                    .bg(match tone {
                        "online" => hex(0x157a3b),
                        "offline" => hex(0x6d6d6d),
                        _ => white(0.12),
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(theme::TINY_SIZE))
                    .font_weight(FontWeight::BOLD)
                    .text_color(if tone.is_empty() {
                        hex(theme::MUTED)
                    } else {
                        hex(0xffffff)
                    })
                    .child(n.to_string())
                    .into_any_element(),
                None => div()
                    .ml(px(4.))
                    .child(shimmer(18., 18., 9., self.opened))
                    .into_any_element(),
            })
            .into_any_element()
    }

    /// A row's left side: the banner (with its gradient), the avatar and
    /// the two lines of text.
    fn row_shell(
        &mut self,
        id: SharedString,
        banner_url: Option<&str>,
        avatar: gpui::Div,
        name: String,
        official: bool,
        status: Option<AnyElement>,
        trailing: AnyElement,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let playing = self.hovered_row.as_ref() == Some(&id);
        let banner = self.banner(banner_url, 420.0, playing, cx);
        let has_banner = banner.is_some();
        let hover_id = id.clone();
        div()
            .id(id)
            // the banner plays while the pointer is over the row
            .on_hover(cx.listener(move |w, hovered: &bool, _, cx| {
                if *hovered {
                    w.hovered_row = Some(hover_id.clone());
                } else if w.hovered_row.as_ref() == Some(&hover_id) {
                    w.hovered_row = None;
                } else {
                    return;
                }
                cx.notify();
            }))
            .map(focus::keyboard_button)
            .relative()
            .h(px(56.))
            .flex_none()
            .rounded(px(8.))
            .overflow_hidden()
            .cursor_pointer()
            .bg(white(0.0))
            .transitions(|t| t.bg(millis(200).with_easing(ease)))
            .when(!has_banner, |d| {
                d.hover(|s| s.bg(hex(theme::DARK_BACKGROUND)))
            })
            .when(has_banner, |d| d.hover(|s| s.opacity(0.9)))
            // the banner and the scrim take the row's corners; GPUI's
            // overflow clip is square
            .children(banner.map(|b| {
                img(b)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .rounded(px(8.))
                    .object_fit(gpui::ObjectFit::Cover)
            }))
            .when(has_banner, |d| {
                // rgba(0,0,0,.85) 0%, rgba(0,0,0,.64) 36%, transparent 80%
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .child(div().h_full().w(gpui::relative(0.36)).rounded_l(px(8.)).bg(
                            linear_gradient(
                                90.,
                                linear_color_stop(theme::black(0.85), 0.),
                                linear_color_stop(theme::black(0.64), 1.),
                            ),
                        ))
                        .child(div().h_full().w(gpui::relative(0.44)).bg(linear_gradient(
                            90.,
                            linear_color_stop(theme::black(0.64), 0.),
                            linear_color_stop(theme::black(0.0), 1.),
                        ))),
                )
            })
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .p(px(8.))
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .child(avatar)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(4.))
                                            .child(
                                                div()
                                                    .min_w_0()
                                                    .overflow_hidden()
                                                    .whitespace_nowrap()
                                                    .text_ellipsis()
                                                    .text_color(if has_banner {
                                                        hex(0xffffff)
                                                    } else {
                                                        hex(theme::MUTED)
                                                    })
                                                    .child(name),
                                            )
                                            // the official badge (14px)
                                            .when(official, |d| {
                                                d.child(
                                                    img("images/official-badge.svg")
                                                        .size(px(14.))
                                                        .flex_none(),
                                                )
                                            }),
                                    )
                                    .children(status.map(|s| {
                                        div()
                                            .text_color(if has_banner {
                                                hex(0xffffff)
                                            } else {
                                                hex(theme::SUBTLE)
                                            })
                                            .child(s)
                                    })),
                            ),
                    )
                    .child(trailing),
            )
    }

    /// A list row is being built: its offset, and whether its pictures load.
    /// Moves past one row; true when it is near the viewport now.
    fn lazy_row(&mut self, id: &str) -> bool {
        let top = self.lazy.cursor;
        self.lazy.cursor += ROW_H + GAP;
        let near = top + ROW_H >= self.lazy.band.0 && top <= self.lazy.band.1;
        if near {
            self.lazy.seen.insert(id.to_string());
        }
        self.lazy.allow = self.lazy.seen.contains(id);
        near
    }

    /// A row far from the viewport: only its height. Building every
    /// friend's row each frame made the window lag with long lists.
    fn row_placeholder() -> AnyElement {
        div().h(px(ROW_H)).flex_none().into_any_element()
    }

    fn friend_row(&mut self, friend: &UserFriend, cx: &mut Context<Self>) -> AnyElement {
        if !self.lazy_row(&friend.id) {
            return Self::row_placeholder();
        }
        // the avatar: the Hydra team's accounts are the Hydra mark (support's
        // inverted), without the orb
        let avatar = if friend.is_hydra_account() {
            let mark = if friend.is_support() {
                "images/support-avatar.svg"
            } else {
                "images/official-avatar.svg"
            };
            div().size(px(40.)).flex_none().child(
                div()
                    .size_full()
                    .rounded(px(4.))
                    .overflow_hidden()
                    .bg(hex(0x0d0d0d))
                    .child(img(mark).size_full().rounded(px(4.))),
            )
        } else {
            self.avatar(
                friend.profile_image_url.as_deref(),
                40.,
                Some(friend.online()),
                cx,
            )
        };
        let game = friend.current_game.clone();
        let game_icon = game
            .as_ref()
            .and_then(|g| g.icon_url.clone())
            .filter(|u| !u.is_empty());
        let game_img = game_icon
            .as_deref()
            .and_then(|u| self.picture(Some(u), 16.0, cx));
        let has_banner = self
            .banner(friend.background_image_url.as_deref(), 420.0, false, cx)
            .is_some();
        let status = match game {
            // the game: the 16px icon (or the Steam glyph) and the title
            Some(g) => div()
                .flex()
                .items_center()
                .gap(px(4.))
                .text_size(px(theme::SMALL_SIZE))
                .text_color(if has_banner {
                    hex(0xffffff)
                } else {
                    hex(theme::BODY)
                })
                .child(match game_img {
                    Some(i) => div()
                        .size(px(16.))
                        .flex_none()
                        .rounded(px(4.))
                        .overflow_hidden()
                        .child(img(i).size_full().rounded(px(4.)))
                        .into_any_element(),
                    None if game_icon.is_some() => {
                        div().size(px(16.)).flex_none().into_any_element()
                    }
                    None => svg()
                        .path(icon("steam-logo"))
                        .size(px(16.))
                        .flex_none()
                        .text_color(if has_banner {
                            hex(0xffffff)
                        } else {
                            hex(theme::BODY)
                        })
                        .into_any_element(),
                })
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(g.title),
                )
                .into_any_element(),
            None => div()
                .text_size(px(theme::SMALL_SIZE))
                .child(if friend.is_official {
                    tr("chat_window.official_subtitle")
                } else if friend.is_support() {
                    tr("support.subtitle")
                } else if friend.online() {
                    tr("friends_window.online")
                } else {
                    tr("friends_window.offline")
                })
                .into_any_element(),
        };
        let group: SharedString = format!("friend-{}", friend.id).into();
        let unread = self.unread.by_friend.get(&friend.id).copied().unwrap_or(0);
        // the message button: lit while the row is hovered, with unread
        // messages, or on a row with a banner
        let lit = unread > 0 || has_banner;
        let message = div()
            .w(px(40.))
            .h_full()
            .flex_none()
            .flex()
            .items_center()
            .child(
                div()
                    .id(SharedString::from(format!("message-{}", friend.id)))
                    .map(focus::keyboard_button)
                    .group(SharedString::from(format!("message-{}", friend.id)))
                    .size(px(32.))
                    .rounded(px(6.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(white(0.0))
                    .transitions(|t| t.bg(millis(200).with_easing(ease)))
                    .hover(|s| s.bg(white(0.08)))
                    .on_click({
                        let friend = friend.clone();
                        move |_, _, cx| {
                            cx.stop_propagation();
                            // the chat window on this friend
                            crate::chat_window::open(friend.clone(), cx);
                        }
                    })
                    .relative()
                    .child(
                        svg()
                            .path(icon("comment"))
                            .size(px(16.))
                            .text_color(match (has_banner, lit) {
                                (true, _) => hex(0xffffff),
                                (false, true) => hex(theme::MUTED),
                                (false, false) => hex(theme::BODY),
                            })
                            .opacity(if lit { 1.0 } else { 0.7 })
                            .transitions(|t| {
                                t.text_color(millis(200).with_easing(ease))
                                    .opacity(millis(200).with_easing(ease))
                            })
                            .group_hover(group.clone(), move |s| {
                                s.opacity(1.0).text_color(if has_banner {
                                    hex(0xffffff)
                                } else {
                                    hex(theme::MUTED)
                                })
                            }),
                    )
                    // the unread badge: 16px high, "99+" past 99, at the
                    // button's corner
                    .when(unread > 0, |d| {
                        d.child(
                            div()
                                .absolute()
                                .top(px(-2.))
                                .right(px(-4.))
                                .h(px(16.))
                                .min_w(px(16.))
                                .px(px(4.))
                                .rounded(px(8.))
                                .bg(hex(theme::ERROR))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(theme::TINY_SIZE))
                                .font_weight(FontWeight::BOLD)
                                .text_color(hex(0xffffff))
                                .child(if unread > 99 {
                                    "99+".to_string()
                                } else {
                                    unread.to_string()
                                }),
                        )
                    }),
            )
            .into_any_element();
        let id = friend.id.clone();
        let official = friend.is_hydra_account();
        let chat_friend = friend.clone();
        self.row_shell(
            group.clone(),
            friend.background_image_url.clone().as_deref(),
            avatar,
            crate::app::collapse_spaces(&friend.display_name),
            official,
            Some(status),
            message,
            cx,
        )
        .group(group)
        .map(|d| {
            if official {
                // the official and support rows open their conversation
                d.on_click(move |_, _, cx| crate::chat_window::open(chat_friend.clone(), cx))
            } else {
                d.on_click(move |_, _, cx| {
                    crate::shell::focus_main_and_navigate(format!("/profile/{id}"), cx)
                })
            }
        })
        .into_any_element()
    }

    /// The official account's row (the Hydra mark, the badge, "Official").
    fn official_row(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let friend = UserFriend {
            id: chat::OFFICIAL_CHAT_FRIEND_ID.into(),
            display_name: tr("friends_window.official_name").to_string(),
            is_official: true,
            ..Default::default()
        };
        self.friend_row(&friend, cx)
    }

    /// The support conversation's row (the inverted Hydra mark, the badge).
    fn support_row(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let friend = crate::services::support::friend();
        self.friend_row(&friend, cx)
    }

    fn request_row(&mut self, request: &FriendRequest, cx: &mut Context<Self>) -> AnyElement {
        if !self.lazy_row(&request.id) {
            return Self::row_placeholder();
        }
        let avatar = self.avatar(request.profile_image_url.as_deref(), 40., None, cx);
        let id = request.id.clone();
        let received = request.kind == FriendRequestType::Received;
        // a request action: a 28px ring that fills green (accept) or red
        let action = |aid: String, glyph: &'static str, accept: bool| {
            let fill = if accept {
                hex(theme::SUCCESS)
            } else {
                hex(theme::ERROR)
            };
            let group: SharedString = aid.clone().into();
            div()
                .id(SharedString::from(aid))
                .group(group.clone())
                .size(px(28.))
                .map(focus::keyboard_button)
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .border_1()
                .border_color(theme::border())
                .bg(white(0.04))
                .transitions(|t| {
                    t.bg(millis(200).with_easing(ease))
                        .border_color(millis(200).with_easing(ease))
                })
                .hover(move |s| s.bg(fill).border_color(fill))
                .cursor_pointer()
                .child(
                    svg()
                        .path(icon(glyph))
                        .size(px(16.))
                        .text_color(hex(theme::BODY))
                        .transitions(|t| t.text_color(millis(200).with_easing(ease)))
                        .group_hover(group, |s| s.text_color(hex(0xffffff))),
                )
        };
        let (accept_id, refuse_id, open_id) = (id.clone(), id.clone(), id.clone());
        let actions = div()
            .pr(px(8.))
            .flex()
            .items_center()
            .gap(px(4.))
            .when(received, |d| {
                d.child(
                    action(format!("accept-{id}"), "check", true).on_click(cx.listener(
                        move |w, _, _, cx| {
                            cx.stop_propagation();
                            w.update_request(accept_id.clone(), "ACCEPTED", cx);
                        },
                    )),
                )
            })
            .child(
                action(format!("refuse-{id}"), "x-16", false).on_click(cx.listener(
                    move |w, _, _, cx| {
                        cx.stop_propagation();
                        let action = if received { "REFUSED" } else { "CANCEL" };
                        w.update_request(refuse_id.clone(), action, cx);
                    },
                )),
            )
            .into_any_element();
        let background = self.request_backgrounds.get(&request.id).cloned().flatten();
        self.row_shell(
            format!("request-{id}").into(),
            background.as_deref(),
            avatar,
            crate::app::collapse_spaces(&request.display_name),
            false,
            None,
            actions,
            cx,
        )
        .on_click(move |_, _, cx| {
            crate::shell::focus_main_and_navigate(format!("/profile/{open_id}"), cx)
        })
        .into_any_element()
    }

    /// A skeleton row: the avatar and two lines, each row's shimmer 90ms later.
    fn skeleton_row(&self, index: usize, name_w: u32, status_w: u32, opacity: f32) -> AnyElement {
        let started =
            self.opened + Duration::from_millis(chat::SKELETON_ROW_STAGGER_MS * index as u64);
        let base = hex(0x444444);
        div()
            .h(px(56.))
            .flex_none()
            .p(px(8.))
            .flex()
            .items_center()
            .gap(px(12.))
            .opacity(opacity)
            .child(shimmer(40., 40., 4., started))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(shimmer(name_w as f32, 12., 4., started))
                    .child(shimmer(status_w as f32, 9., 4., started)),
            )
            .into_any_element()
    }

    /// GET /users/{id} for each request sender's background, once.
    fn fetch_request_backgrounds(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<String> = self
            .requests
            .iter()
            .filter(|r| !self.requested_backgrounds.contains(&r.id))
            .map(|r| r.id.clone())
            .collect();
        for id in ids {
            self.requested_backgrounds.insert(id.clone());
            let api = app::api();
            let weak = cx.entity().downgrade();
            ui_thread::spawn(
                "friend-request-background",
                {
                    let id = id.clone();
                    move || {
                        api.get(&format!("/users/{id}"), &[], Options::default())
                            .ok()
                    }
                },
                move |user, cx| {
                    let _ = weak.update(cx, |w, cx| {
                        match user {
                            Some(user) => {
                                let url = user
                                    .get("backgroundImageUrl")
                                    .and_then(Value::as_str)
                                    .map(str::to_string);
                                w.request_backgrounds.insert(id, url);
                            }
                            None => {
                                w.requested_backgrounds.remove(&id);
                            }
                        }
                        cx.notify();
                    });
                },
            );
        }
    }

    fn copy_code(&mut self, cx: &mut Context<Self>) {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(self.own_id()));
        self.copied = true;
        // a timer per copy: each one ends the feedback 1.2s after its click,
        // a later copy doesn't push the first one back
        cx.spawn(async move |w, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(chat::COPIED_FEEDBACK_MS))
                .await;
            let _ = w.update(cx, |w, cx| {
                w.copied = false;
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

/// One section of the list: its rows (or an empty line) and the header
/// that sticks while the section scrolls by.
struct Section {
    key: &'static str,
    title: SharedString,
    /// None while loading (the header's pill shimmers instead)
    count: Option<(usize, &'static str)>,
    collapsed: bool,
    rows: Vec<AnyElement>,
    /// The rows' height (fixed, for the sticky header's range).
    height: f32,
}

const ROW_H: f32 = 56.0;
const GAP: f32 = 8.0;
const HEADER_H: f32 = 34.0;
const SECTION_GAP: f32 = 16.0;
const EMPTY_H: f32 = 36.0;

impl Render for FriendsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let user = self.user.clone().unwrap_or(Value::Null);
        let own_id = text(&user, "id");
        let name = crate::app::collapse_spaces(&text(&user, "displayName"));
        let avatar = self.avatar(Some(&text(&user, "profileImageUrl")), 56., Some(true), cx);
        let banner_url = text(&user, "backgroundImageUrl");
        // your own banner plays while the window is active
        let banner = self.banner(Some(&banner_url), 420.0, true, cx);
        let has_banner = banner.is_some();
        let running = app::session(cx).read(cx).running_game.clone();
        // the friend code reveals on hover or after a copy (200ms)
        self.code_reveal.set(
            if self.code_hover || self.copied {
                1.0
            } else {
                0.0
            },
            now,
        );
        let reveal = self.code_reveal.value(now);
        if self.code_reveal.running(now) || self.loading {
            window.request_animation_frame();
        }
        let code_label: SharedString = if self.copied {
            tr("friends_window.copied")
        } else {
            own_id.clone().into()
        };
        // the value's width in the monospace face, 160px at most
        let code_w = {
            let mut style = window.text_style();
            style.font_family = theme::monospace().into();
            let run = style.to_run(code_label.len());
            let shaped =
                window
                    .text_system()
                    .shape_line(code_label.clone(), px(theme::SMALL_SIZE), &[run]);
            f32::from(shaped.width).ceil().min(160.0)
        };
        let has_id = !own_id.is_empty();
        let mac = cfg!(target_os = "macos");
        let control =
            |id: &'static str, glyph: &'static str, area: WindowControlArea, close: bool| {
                div()
                    .id(id)
                    // no focus outline
                    .map(focus::keyboard_button_plain)
                    .occlude()
                    .w(px(35.))
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .window_control_area(area)
                    // a window control: white .08 on hover, the error color
                    // behind a white close icon (0.2s)
                    .group(id)
                    .bg(white(0.0))
                    .transitions(|t| t.bg(millis(200).with_easing(ease)))
                    .hover(move |s| {
                        s.bg(if close {
                            hex(theme::ERROR)
                        } else {
                            white(0.08)
                        })
                    })
                    .child(
                        svg()
                            .path(icon(glyph))
                            .size(px(16.))
                            .text_color(hex(theme::MUTED))
                            .id(SharedString::from(format!("{id}-icon")))
                            .transitions(|t| t.text_color(millis(200).with_easing(ease)))
                            .when(close, |d| {
                                d.group_hover(id, |s| s.text_color(hex(0xffffff)))
                            }),
                    )
            };
        let title_bar = div()
            .h(px(35.))
            .flex_none()
            .flex()
            .items_center()
            .when(!has_banner, |d| {
                d.bg(hex(theme::DARK_BACKGROUND))
                    .border_b_1()
                    .border_color(theme::border())
            })
            // macOS: the traffic lights are the window's controls, so the
            // title is centered (as macOS titles a window) and the bar has
            // no minimize / close of its own
            .child(
                div()
                    .id("friends-drag")
                    .flex_1()
                    .h_full()
                    .flex()
                    .items_center()
                    .map(|d| {
                        if mac {
                            crate::titlebar::drag_area(d.justify_center())
                        } else {
                            d.pl(px(16.))
                                .window_control_area(WindowControlArea::Drag)
                                .on_mouse_down(gpui::MouseButton::Left, |_, window, _| {
                                    window.start_window_move()
                                })
                        }
                    })
                    .text_size(px(theme::SMALL_SIZE))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(hex(theme::MUTED))
                    .child(tr("friends_window.title")),
            )
            .when(!mac, |bar| {
                bar.child(
                    control("friends-min", "dash", WindowControlArea::Min, false)
                        .on_click(|_, window, _| window.minimize_window()),
                )
                .child(
                    control("friends-close", "x-16", WindowControlArea::Close, true).on_click(
                        |_, window, _| {
                            OPEN.with(|o| o.borrow_mut().take());
                            window.remove_window();
                        },
                    ),
                )
            });
        let (open_avatar, open_name) = (own_id.clone(), own_id.clone());
        let hero = div()
            .h(px(88.))
            .flex_none()
            .p(px(16.))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                // a link to the profile once the id is known
                div()
                    .id("friends-own-avatar")
                    .when(has_id, focus::keyboard_button)
                    .opacity(1.0)
                    .transitions(|t| t.opacity(millis(200).with_easing(ease)))
                    .when(has_id, |d| {
                        d.cursor_pointer()
                            .hover(|s| s.opacity(theme::ACTIVE_OPACITY))
                            .on_click(move |_, _, cx| {
                                crate::shell::focus_main_and_navigate(
                                    format!("/profile/{open_avatar}"),
                                    cx,
                                )
                            })
                    })
                    .child(avatar),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .id("friends-own-name")
                                    .when(has_id, focus::keyboard_button)
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(theme::MUTED))
                                    .when(has_id, |d| {
                                        d.cursor_pointer().hover(|s| s.underline()).on_click(
                                            move |_, _, cx| {
                                                crate::shell::focus_main_and_navigate(
                                                    format!("/profile/{open_name}"),
                                                    cx,
                                                )
                                            },
                                        )
                                    })
                                    .child(name),
                            )
                            .when(!own_id.is_empty(), |d| {
                                d.child(
                                    div()
                                        .id("friends-own-code")
                                        .map(focus::keyboard_button)
                                        .h(px(19.))
                                        .flex_none()
                                        .flex()
                                        .items_center()
                                        .cursor_pointer()
                                        // the hover holds through a press (GPUI
                                        // reports a press that moves as
                                        // leaving) and settles at the release
                                        .on_hover(cx.listener(|w, hovered: &bool, _, cx| {
                                            if !*hovered && w.code_pressed {
                                                return;
                                            }
                                            w.code_hover = *hovered;
                                            cx.notify();
                                        }))
                                        .on_mouse_down(
                                            gpui::MouseButton::Left,
                                            cx.listener(|w, _, _, _| w.code_pressed = true),
                                        )
                                        .on_mouse_up_all({
                                            let view = cx.entity().downgrade();
                                            move |ev, phase, hitbox, window, cx| {
                                                if phase != gpui::DispatchPhase::Capture
                                                    || ev.button != gpui::MouseButton::Left
                                                {
                                                    return;
                                                }
                                                let outside = !hitbox.is_hovered(window);
                                                let _ = view.update(cx, |w, cx| {
                                                    if std::mem::take(&mut w.code_pressed)
                                                        && outside
                                                    {
                                                        w.code_hover = false;
                                                        cx.notify();
                                                    }
                                                });
                                            }
                                        })
                                        .on_click(cx.listener(|w, _, _, cx| w.copy_code(cx)))
                                        // the value slides out to its width
                                        // (160px at most), 4px before the icon
                                        .child(
                                            div()
                                                .w(px(code_w * reveal))
                                                .mr(px(4. * reveal))
                                                .overflow_hidden()
                                                .whitespace_nowrap()
                                                .opacity(reveal)
                                                .font_family(theme::monospace())
                                                .text_size(px(theme::SMALL_SIZE))
                                                .text_color(hex(theme::MUTED))
                                                .child(code_label),
                                        )
                                        .child(
                                            svg()
                                                .path(icon("copy-16"))
                                                .size(px(14.))
                                                .flex_none()
                                                .text_color(theme::mix(
                                                    hex(theme::BODY),
                                                    hex(theme::MUTED),
                                                    reveal,
                                                )),
                                        ),
                                )
                            }),
                    )
                    .child(match running {
                        Some((title, game_icon)) => div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::BODY))
                            // the game's icon (rounded 4px), else Steam's
                            .child(match self.picture(Some(&game_icon), 16.0, cx) {
                                Some(image) => img(image)
                                    .size(px(16.))
                                    .flex_none()
                                    .rounded(px(4.))
                                    .into_any_element(),
                                None => svg()
                                    .path(icon("steam-logo"))
                                    .size(px(16.))
                                    .text_color(hex(theme::BODY))
                                    .into_any_element(),
                            })
                            .child(
                                div()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(title),
                            )
                            .into_any_element(),
                        None => div()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::BODY))
                            .opacity(if has_banner { 1.0 } else { 0.7 })
                            .child(tr("friends_window.online"))
                            .into_any_element(),
                    }),
            );
        // the banner behind the title bar and the hero
        let header = div()
            .relative()
            .flex_none()
            .flex()
            .flex_col()
            .children(banner.map(|b| {
                img(b)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(gpui::ObjectFit::Cover)
            }))
            .when(has_banner, |d| {
                d.child(div().absolute().inset_0().bg(linear_gradient(
                    135.,
                    linear_color_stop(theme::black(0.25), 0.),
                    linear_color_stop(theme::black(0.18), 1.),
                )))
            })
            // the system's frame has its own title and buttons
            .when(!crate::services::prefs::native_decorations(), |d| {
                d.child(title_bar)
            })
            .child(hero);
        // the search / add-friend field, its toggle and the add actions
        let add_mode = self.add_mode;
        let sending = self.sending;
        let field = self.field.clone();
        self.toggle_t.set(if add_mode { 1.0 } else { 0.0 }, now);
        let toggle = self.toggle_t.value(now);
        let enter = self.add_enter.value(now);
        if self.toggle_t.running(now) || self.add_enter.running(now) {
            window.request_animation_frame();
        }
        if std::mem::take(&mut self.focus_field) {
            let focus = gpui::Focusable::focus_handle(field.read(cx), cx);
            window.focus(&focus, cx);
        }
        let has_text = !self.field_text.is_empty();
        // the search field: the leading icon, then the input; in add mode
        // Enter sends and Escape leaves it
        let input = div()
            .id("friends-field")
            // a tab stop, as the text fields are (components::text_field)
            .when_some(
                crate::components::focus::field_handle(field.entity_id()),
                |d, handle| d.track_focus(&handle),
            )
            .on_action(cx.listener(
                |w, _: &gpui_elements::editable_text::actions::Enter, _, cx| {
                    if w.add_mode {
                        w.send_request(cx);
                    }
                },
            ))
            .capture_action(cx.listener(
                |w, _: &gpui_elements::editable_text::actions::Escape, _, cx| {
                    if w.add_mode {
                        w.set_add_mode(false, cx);
                        cx.stop_propagation();
                    }
                },
            ))
            .flex_1()
            .min_w_0()
            .h(px(40.))
            .rounded(px(8.))
            .border_1()
            .border_color(if add_mode {
                white(0.3)
            } else {
                theme::border()
            })
            .bg(hex(theme::DARK_BACKGROUND))
            .transitions(|t| t.border_color(millis(200).with_easing(ease)))
            .hover(|s| s.border_color(white(0.5)))
            .focus(|s| s.border_color(hex(0xdadbe1)))
            .px(px(13.))
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                svg()
                    .path(icon(if add_mode { "person-add" } else { "search" }))
                    .size(px(16.))
                    .flex_none()
                    .text_color(hex(theme::BODY)),
            )
            .child(
                gpui_elements::editable_text::text_input("friends-field-input")
                    .state(field.downgrade())
                    .placeholder(if add_mode {
                        tr("user_profile.friend_code")
                    } else {
                        tr("friends_window.search_placeholder")
                    })
                    // the placeholder at 0.6
                    .placeholder_color(theme::with_alpha(hex(theme::BODY), 0.6))
                    .caret_color(theme::hsla(hex(0xdadbe1)))
                    .caret_w(px(1.))
                    .flex_1()
                    .text_size(px(theme::BODY_SIZE))
                    .text_color(hex(theme::MUTED))
                    // a friend code in Consolas, 0.7px apart
                    .when(add_mode && has_text, |d| {
                        d.font_family(theme::monospace()).letter_spacing(px(0.7))
                    })
                    .map(|input| crate::components::input_viewport::input_viewport(input, &field)),
            )
            // the clear button while there's text (0.7, 1 on hover, 0.2s)
            .when(has_text, |d| {
                d.child(
                    div()
                        .id("friends-field-clear")
                        .map(focus::keyboard_button)
                        .group("friends-field-clear")
                        .size(px(16.))
                        .flex_none()
                        .cursor_pointer()
                        .on_click(cx.listener(|w, _, _, cx| {
                            w.field_text.clear();
                            w.search_results = None;
                            w.search_request += 1;
                            w.field.update(cx, |t, cx| t.emplace("", cx));
                            w.focus_field = true;
                            cx.notify();
                        }))
                        .child(
                            svg()
                                .path(icon("x"))
                                .size(px(16.))
                                .text_color(theme::with_alpha(hex(theme::BODY), 0.7))
                                .id("friends-field-clear-icon")
                                .transitions(|t| t.text_color(millis(200).with_easing(ease)))
                                .group_hover("friends-field-clear", |s| {
                                    s.text_color(hex(theme::BODY))
                                }),
                        ),
                )
            });
        // the add-friend toggle: the filled person-add crossfades into the
        // outlined x
        let add_toggle = div()
            .id("friends-add-toggle")
            .map(focus::keyboard_button)
            .group("friends-add-toggle")
            .relative()
            .size(px(40.))
            .flex_none()
            .cursor_pointer()
            .on_click(cx.listener(|w, _, _, cx| {
                let next = !w.add_mode;
                w.set_add_mode(next, cx);
            }))
            .child(
                div()
                    .id("friends-add-toggle-off")
                    .absolute()
                    .inset_0()
                    .rounded(px(8.))
                    .bg(hex(theme::MUTED))
                    .transitions(|t| t.bg(millis(200).with_easing(ease)))
                    .group_hover("friends-add-toggle", |s| s.bg(hex(0xdadbe1)))
                    .opacity(1.0 - toggle)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        svg()
                            .path(icon("person-add"))
                            .size(px(16.))
                            .text_color(hex(theme::DARK_BACKGROUND)),
                    ),
            )
            .child(
                div()
                    .id("friends-add-toggle-on")
                    .absolute()
                    .inset_0()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(theme::border())
                    .bg(white(0.0))
                    .transitions(|t| t.bg(millis(200).with_easing(ease)))
                    .group_hover("friends-add-toggle", |s| s.bg(white(0.1)))
                    .opacity(toggle)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        svg()
                            .path(icon("x-16"))
                            .size(px(16.))
                            .text_color(hex(theme::MUTED)),
                    ),
            );
        let search = div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .px(px(16.))
                    .flex()
                    .gap(px(8.))
                    .child(input)
                    .child(add_toggle),
            )
            .when(add_mode, |d| {
                // the add actions: fade in from 4px up (150ms ease-out)
                d.child(
                    div()
                        .relative()
                        .top(px(-4. * (1.0 - enter)))
                        .h(px(40.))
                        .px(px(16.))
                        .flex()
                        .gap(px(8.))
                        .opacity(enter)
                        .child(
                            div().flex_1().child(
                                button("friends-send", ButtonTheme::Primary)
                                    .glyph("person-add", 16.)
                                    .label(if sending {
                                        tr("user_profile.sending")
                                    } else {
                                        tr("friends_window.send_friend_request")
                                    })
                                    .disabled(sending)
                                    .on_click({
                                        let weak = cx.entity().downgrade();
                                        move |_, _, cx| {
                                            let _ = weak.update(cx, |w, cx| w.send_request(cx));
                                        }
                                    })
                                    .w_full(),
                            ),
                        )
                        .child(
                            div().flex_1().child(
                                button("friends-see-profile", ButtonTheme::Outline)
                                    .label(tr("user_profile.see_profile"))
                                    .disabled(sending)
                                    .on_click({
                                        let weak = cx.entity().downgrade();
                                        move |_, _, cx| {
                                            let _ =
                                                weak.update(cx, |w, cx| w.open_code_profile(cx));
                                        }
                                    })
                                    .w_full(),
                            ),
                        ),
                )
            });
        // the official row (no section header): signed in, not adding a
        // friend or searching, with unread official messages
        let signed_in = self
            .user
            .as_ref()
            .and_then(|u| u.get("id"))
            .and_then(Value::as_str)
            .is_some_and(|id| !id.is_empty());
        // (shown over the loading skeleton too)
        let show_official = signed_in
            && !add_mode
            && self.field_text.trim().is_empty()
            && self
                .unread
                .by_friend
                .get(chat::OFFICIAL_CHAT_FRIEND_ID)
                .copied()
                .unwrap_or(0)
                > 0;
        // lazy pictures: rows within LAZY_MARGIN of the viewport load theirs
        // (the window's height bounds the list's)
        let scrolled = self.scroll.offset(now);
        let view_h = f32::from(window.viewport_size().height);
        self.lazy.band = (scrolled - LAZY_MARGIN, scrolled + view_h + LAZY_MARGIN);
        self.lazy.cursor = 0.0;
        // the support row likewise: only with a reply not read yet ("Need
        // help?" opens the conversation itself)
        let show_support = signed_in
            && !add_mode
            && self.field_text.trim().is_empty()
            && self
                .unread
                .by_friend
                .get(chat::SUPPORT_CHAT_FRIEND_ID)
                .copied()
                .unwrap_or(0)
                > 0;
        let official = show_official.then(|| self.official_row(cx));
        let support = show_support.then(|| self.support_row(cx));
        // the pinned rows sit together, GAP apart, a section's gap above the rest
        let pinned_rows = show_official as u32 + show_support as u32;
        let pinned_h = if pinned_rows > 0 {
            pinned_rows as f32 * ROW_H + (pinned_rows - 1) as f32 * GAP
        } else {
            0.0
        };
        let mut cursor = if pinned_rows > 0 {
            pinned_h + SECTION_GAP
        } else {
            0.0
        };
        // the sections, in order
        let mut sections: Vec<Section> = Vec::new();
        // the skeleton while loading, unless a search has results to show
        if self.loading && self.search_results.is_none() {
            let rows = |w: &Self, list: &[(u32, u32)], from: usize| -> Vec<AnyElement> {
                list.iter()
                    .enumerate()
                    .map(|(i, (name_w, status_w))| {
                        let index = from + i;
                        let fade = if index >= chat::SKELETON_FADE_FROM_ROW + 3 {
                            1.0 - chat::SKELETON_FADE_STEP
                                * (index - chat::SKELETON_FADE_FROM_ROW - 2) as f32
                        } else {
                            1.0
                        };
                        w.skeleton_row(index, *name_w, *status_w, fade)
                    })
                    .collect()
            };
            let online = rows(self, &chat::ONLINE_SKELETON_ROWS, 0);
            let offline = rows(
                self,
                &chat::OFFLINE_SKELETON_ROWS,
                chat::ONLINE_SKELETON_ROWS.len(),
            );
            for (key, title, rows) in [
                ("online", tr("friends_window.online"), online),
                ("offline", tr("friends_window.offline"), offline),
            ] {
                let n = rows.len() as f32;
                sections.push(Section {
                    key,
                    title,
                    count: None,
                    collapsed: false,
                    rows,
                    height: n * ROW_H + (n - 1.0) * GAP,
                });
            }
        } else {
            let displayed: Vec<UserFriend> = match &self.search_results {
                None => self.friends.clone(),
                Some(results) => results
                    .iter()
                    .map(|f| {
                        let mut f = f.clone();
                        if f.is_online.is_none() {
                            f.is_online = Some(
                                self.friends
                                    .iter()
                                    .find(|k| k.id == f.id)
                                    .is_some_and(UserFriend::online),
                            );
                        }
                        f
                    })
                    .collect(),
            };
            // unread conversations first
            let unread: HashMap<String, i64> = self.unread.by_friend.clone().into_iter().collect();
            let last: HashMap<String, String> = self
                .unread
                .last_message_at_by_friend
                .clone()
                .into_iter()
                .collect();
            let sorted: Vec<UserFriend> =
                chat::sort_friends_by_unread_messages(&displayed, &unread, &last)
                    .into_iter()
                    .cloned()
                    .collect();
            let (online, offline): (Vec<UserFriend>, Vec<UserFriend>) =
                sorted.into_iter().partition(UserFriend::online);
            let received: Vec<FriendRequest> = self
                .requests
                .iter()
                .filter(|r| r.kind == FriendRequestType::Received)
                .cloned()
                .collect();
            let sent: Vec<FriendRequest> = self
                .requests
                .iter()
                .filter(|r| r.kind == FriendRequestType::Sent)
                .cloned()
                .collect();
            let mut push = |this: &mut Self,
                            key: &'static str,
                            title: SharedString,
                            tone: &'static str,
                            count: usize,
                            build: &mut dyn FnMut(&mut Self) -> Vec<AnyElement>,
                            empty: Option<SharedString>| {
                let collapsed = this.is_collapsed(key, count == 0);
                this.last_collapsed.insert(key, collapsed);
                let (rows, height) = if collapsed {
                    (Vec::new(), 0.0)
                } else if count == 0 {
                    match empty {
                        Some(text) => (
                            vec![
                                div()
                                    .p(px(8.))
                                    .text_size(px(theme::SMALL_SIZE))
                                    .text_color(hex(theme::SUBTLE))
                                    .child(text)
                                    .into_any_element(),
                            ],
                            EMPTY_H,
                        ),
                        None => (Vec::new(), 0.0),
                    }
                } else {
                    let n = count as f32;
                    this.lazy.cursor = cursor + HEADER_H + GAP;
                    let rows = build(this);
                    this.lazy.allow = true;
                    (rows, n * ROW_H + (n - 1.0) * GAP)
                };
                cursor += HEADER_H + if rows.is_empty() { 0.0 } else { GAP + height } + SECTION_GAP;
                sections.push(Section {
                    key,
                    title,
                    count: Some((count, tone)),
                    collapsed,
                    rows,
                    height,
                });
            };
            if add_mode && !sent.is_empty() {
                push(
                    self,
                    "sent",
                    tr("user_profile.pending"),
                    "",
                    sent.len(),
                    &mut |w| sent.iter().map(|r| w.request_row(r, cx)).collect(),
                    None,
                );
            }
            if !received.is_empty() {
                push(
                    self,
                    "received",
                    tr("friends_window.friend_requests"),
                    "",
                    received.len(),
                    &mut |w| received.iter().map(|r| w.request_row(r, cx)).collect(),
                    None,
                );
            }
            let searching = self.search_results.is_some();
            push(
                self,
                "online",
                tr("friends_window.online"),
                "online",
                online.len(),
                &mut |w| online.iter().map(|f| w.friend_row(f, cx)).collect(),
                Some(if searching {
                    tr("friends_window.no_results")
                } else {
                    tr("friends_window.no_friends")
                }),
            );
            if !offline.is_empty() {
                push(
                    self,
                    "offline",
                    tr("friends_window.offline"),
                    "offline",
                    offline.len(),
                    &mut |w| offline.iter().map(|f| w.friend_row(f, cx)).collect(),
                    None,
                );
            }
        }
        // the sticky headers: each pinned at the viewport's top while its
        // section passes under it
        let mut y = 0.0;
        let mut list = div().px(px(16.)).flex().flex_col().gap(px(SECTION_GAP));
        if official.is_some() || support.is_some() {
            list = list.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(GAP))
                    .children(official)
                    .children(support),
            );
            y += pinned_h + SECTION_GAP;
        }
        for section in sections {
            let rows_h = if section.rows.is_empty() {
                0.0
            } else {
                GAP + section.height
            };
            let total = HEADER_H + rows_h;
            let top = (scrolled - y).clamp(0.0, (total - HEADER_H).max(0.0));
            let place = gpui::TabAnchor::default();
            let header = self.section_header(
                section.key,
                section.title,
                section.count,
                section.collapsed,
                top,
                &place,
                cx,
            );
            list = list.child(
                div()
                    .tab_anchor(&place)
                    .relative()
                    .flex()
                    .flex_col()
                    .gap(px(GAP))
                    .child(div().h(px(HEADER_H)).flex_none())
                    .children(section.rows)
                    .child(header),
            );
            y += total + SECTION_GAP;
        }
        let body = self.scroll.render(now, window, list);
        if window.focused(cx).is_none() {
            window.focus(&self.root_focus, cx);
        }
        div()
            .id("friends-window")
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(hex(theme::BACKGROUND))
            .text_size(px(theme::BODY_SIZE))
            .text_color(hex(theme::BODY))
            .track_focus(&self.root_focus)
            .map(theme::root_font)
            .map(crate::components::focus::handle_tab)
            .child(header)
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .pt(px(16.))
                    .pb(px(16.))
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(search)
                    .child(
                        div()
                            .id("friends-list")
                            .flex_1()
                            .min_h(px(0.))
                            .on_scroll_wheel(cx.listener(|w, ev: &ScrollWheelEvent, _, cx| {
                                if w.scroll.wheel(ev) {
                                    cx.notify();
                                }
                            }))
                            .child(body),
                    ),
            )
            .children(crate::shell::resize_handles(window))
            // this window's toasts (the main window's are off screen)
            .child(crate::overlay::window_layer(
                window,
                crate::overlay::priority::TOAST,
                self.toasts.clone(),
            ))
    }
}
