//! The notifications dropdown: the API and local notifications next to the
//! bell, in a navigation layer of their own. Its unread count is the bell's
//! badge.
//!
//! Each notification has a context menu (Y, or its "more" button): mark
//! read / unread, dismiss, the friend request answers, Update Now, Open
//! Game. Not supported yet: the screenshot / souvenir query targets.

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, ScrollHandle,
    SharedString, StatefulInteractiveElement, Styled, Window, div, img, prelude::*, px,
};
use hydra_bp_nav::screen_actions::{ScreenActionDefinition, ScreenActions};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_core::api::Options;
use serde_json::Value;

use crate::big_picture::app::BigPicture;
use crate::big_picture::components::{css, icon};
use crate::big_picture::nav::{self, Handler, elements::FocusItem, elements::Group, layout as ids};
use crate::big_picture::theme;
use crate::big_picture::theme::white;
use crate::images::{ImageCache, Recipe};
use crate::theme::hex;

const DROPDOWN_OFFSET: f32 = 16.;
const DROPDOWN_REGION_ID: &str = "sidebar-notifications-dropdown-region";
const LAYER_ID: &str = "navigation-layer-sidebar-notifications";
const SCROLL_ID: &str = "sidebar-notifications-dropdown-scroll";
/// The fetch's filter and page size.
const FETCH_FILTER: &str = "all";
const FETCH_TAKE: u32 = 20;
const CLOUD_GIFT_RECEIVED_NOTIFICATION: &str = "CLOUD_GIFT_RECEIVED";
/// The main and secondary text colours.
const TEXT_MAIN: u32 = 0xcecece;
const TEXT_SECONDARY: u32 = 0x838383;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Api,
    Local,
}

/// An API or local notification, with its read state.
#[derive(Clone)]
struct Merged {
    source: Source,
    value: Value,
    read: bool,
}

impl Merged {
    fn id(&self) -> String {
        match self.value.get("id") {
            Some(Value::String(id)) => id.clone(),
            Some(other) => other.to_string(),
            None => String::new(),
        }
    }

    fn kind(&self) -> &str {
        str_field(&self.value, "type")
    }

    /// The notification's key: its source and its id.
    fn focus_key(&self) -> String {
        let source = match self.source {
            Source::Api => "api",
            Source::Local => "local",
        };
        format!("{source}:{}", self.id())
    }

    fn item_focus_id(&self) -> String {
        format!("sidebar-notifications-dropdown-item:{}", self.focus_key())
    }

    fn menu_focus_id(&self) -> String {
        format!("sidebar-notifications-dropdown-menu:{}", self.focus_key())
    }

    fn var(&self, key: &str) -> Option<String> {
        self.value
            .get("variables")
            .and_then(|v| v.get(key))
            .filter(|v| !v.is_null())
            .map(|v| match v {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            })
    }
}

fn str_field<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn is_screenshot_type(kind: &str) -> bool {
    matches!(
        kind,
        "SCREENSHOT_LIKE" | "SCREENSHOT_COMMENT" | "SCREENSHOT_COMMENT_UPVOTE"
    )
}

/// A feature flag (the stored `features` list).
fn feature(name: &str) -> bool {
    crate::app::storage_get("features")
        .and_then(|v| serde_json::from_str::<Vec<String>>(&v).ok())
        .is_some_and(|list| list.iter().any(|f| f == name))
}

/// The notification's content may show (screenshot ones need their
/// features).
fn content_enabled(n: &Merged) -> bool {
    if n.source != Source::Api || !is_screenshot_type(n.kind()) {
        return true;
    }
    if !feature("SCREENSHOTS") {
        return false;
    }
    n.kind() == "SCREENSHOT_LIKE" || feature("SCREENSHOT_COMMENTS")
}

/// The notification's title and text.
fn content(n: &Merged) -> (String, String) {
    let generic = ("Notification".to_string(), String::new());
    if !content_enabled(n) {
        return generic;
    }
    if n.source == Source::Local {
        return (
            str_field(&n.value, "title").to_string(),
            str_field(&n.value, "description").to_string(),
        );
    }
    let var = |key: &str| n.var(key);
    let or = |key: &str, default: &str| var(key).unwrap_or_else(|| default.to_string());
    match n.kind() {
        "FRIEND_REQUEST_RECEIVED" => (
            "New friend request".into(),
            format!(
                "{} has sent you a friend request!",
                or("senderDisplayName", "Someone")
            ),
        ),
        "FRIEND_REQUEST_ACCEPTED" => (
            "Friend request accepted".into(),
            format!(
                "{} accepted your friend request.",
                or("accepterDisplayName", "Someone")
            ),
        ),
        "BADGE_RECEIVED" => ("New badge received".into(), or("badgeName", "")),
        "REVIEW_UPVOTE" => (
            format!("{} got an upvote", or("gameTitle", "Your review")),
            format!("{} upvotes on your review.", or("upvoteCount", "1")),
        ),
        "REVIEW_ANSWER" => (
            format!(
                "New reply to your review for {}",
                or("gameTitle", "your review")
            ),
            format!(
                "{} replied to your review.",
                or("answerAuthorDisplayName", "Someone")
            ),
        ),
        "REVIEW_ANSWER_UPVOTE" => (
            format!(
                "Your reply for {} got an upvote",
                or("gameTitle", "a review")
            ),
            format!("{} upvotes on your reply.", or("upvoteCount", "1")),
        ),
        CLOUD_GIFT_RECEIVED_NOTIFICATION => {
            let months = var("durationMonths").and_then(|m| m.parse::<f64>().ok());
            let title = match months {
                Some(months) => crate::app::tr_count(
                    "notifications_page.cloud_gift_received_title",
                    months,
                    &[],
                ),
                None => crate::app::tr("notifications_page.cloud_gift_received_title"),
            };
            let description = crate::app::tr_with(
                "notifications_page.cloud_gift_received_description",
                &[("displayName", or("buyerDisplayName", "").as_str().into())],
            );
            (title.to_string(), description.to_string())
        }
        "SOUVENIR_LIKE" => {
            let likes = var("likeCount")
                .and_then(|c| c.parse::<f64>().ok())
                .unwrap_or(1.);
            (
                format!(
                    "Your souvenir from {} got a like!",
                    or("gameTitle", "your game")
                ),
                format!(
                    "Your souvenir received {likes} new {}",
                    if likes == 1. { "like" } else { "likes" }
                ),
            )
        }
        kind if is_screenshot_type(kind) => {
            let game = var("gameTitle")
                .filter(|g| !g.is_empty())
                .or_else(|| var("customGameTitle").filter(|g| !g.is_empty()))
                .unwrap_or_else(|| {
                    crate::app::tr("big_picture.screenshots_notification_fallback_game").to_string()
                });
            let (prefix, count_key) = match kind {
                "SCREENSHOT_COMMENT" => ("screenshots_notification_comment", "commentCount"),
                "SCREENSHOT_COMMENT_UPVOTE" => {
                    ("screenshots_notification_comment_upvote", "upvoteCount")
                }
                _ => ("screenshots_notification_like", "likeCount"),
            };
            let count = var(count_key)
                .and_then(|c| c.parse::<f64>().ok())
                .filter(|c| c.is_finite())
                .unwrap_or(1.);
            let title = crate::app::tr_with(
                &format!("big_picture.{prefix}_title"),
                &[("game", game.as_str().into())],
            );
            let description = crate::app::tr_count(
                &format!("big_picture.{prefix}_description"),
                count,
                &[("game", game.as_str().into())],
            );
            (title.to_string(), description.to_string())
        }
        _ => generic,
    }
}

/// An API notification's link as a Big Picture path.
fn parse_api_path(url: &str) -> String {
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    let query = format!("?{query}");
    let param = |name: &str| super::super::router::search_param(&query, name);
    if path == "/profile"
        && let Some(user) = param("userId")
    {
        return format!("/profile/{user}");
    }
    if path.starts_with("/game/") {
        let mut pairs = Vec::new();
        let title = param("title");
        let reviews = param("reviews");
        if let Some(title) = &title {
            pairs.push(("title", title.as_str()));
        }
        if let Some(reviews) = &reviews {
            pairs.push(("reviews", reviews.as_str()));
        }
        let query = super::super::router::encode_search(&pairs);
        return if query.is_empty() {
            path.to_string()
        } else {
            format!("{path}?{query}")
        };
    }
    url.to_string()
}

/// Where the notification leads (without the screenshot / souvenir query
/// targets).
fn notification_url(n: &Merged) -> Option<String> {
    if n.source == Source::Api && is_screenshot_type(n.kind()) {
        let url = str_field(&n.value, "url");
        let base = if url.is_empty() {
            n.var("ownerId").map(|owner| format!("/profile/{owner}"))?
        } else {
            url.to_string()
        };
        return Some(parse_api_path(&base));
    }
    let url = str_field(&n.value, "url");
    if url.is_empty() {
        return None;
    }
    Some(match n.source {
        Source::Api => parse_api_path(url),
        Source::Local => url.to_string(),
    })
}

/// The notification's picture, else the icon of its game in the library.
fn game_image_url(n: &Merged) -> Option<String> {
    let picture = str_field(&n.value, "pictureUrl");
    if !picture.is_empty() {
        return Some(picture.to_string());
    }
    let url = notification_url(n)?;
    let path = url.strip_prefix("/big-picture").unwrap_or(&url);
    let route = ids::get_big_picture_game_route_match(path.split('?').next().unwrap_or(path))?;
    super::super::library::games()
        .iter()
        .find(|g| g.shop() == route.shop && g.object_id() == route.object_id)
        .and_then(|g| {
            g.get("customIconUrl")
                .or_else(|| g.get("iconUrl"))
                .and_then(Value::as_str)
                .map(str::to_string)
        })
}

/// The dropdown's state: it is mounted with the sidebar and fetches on
/// mount and each time it opens.
pub struct NotificationsState {
    pub(in crate::big_picture) open: bool,
    api: Vec<Value>,
    local: Vec<Value>,
    api_unread: u32,
    unread_overrides: HashSet<String>,
    pub(in crate::big_picture) images: ImageCache,
    scroll: ScrollHandle,
    /// After a close: frames left before the bell takes the focus, then
    /// before `restoring` clears.
    restore_frames: u8,
    pub(in crate::big_picture) restoring: bool,
    /// Items hovered (the date shows).
    hovered: Option<String>,
    /// The sync count the last fetch answered (a change fetches again).
    pub(in crate::big_picture) seen_sync: Option<u32>,
    /// The notification whose menu is open (its focus key) and where the
    /// menu opened.
    menu: Option<(String, (f32, f32))>,
}

impl NotificationsState {
    pub fn new(cx: &mut Context<BigPicture>) -> Self {
        NotificationsState {
            open: false,
            api: Vec::new(),
            local: Vec::new(),
            api_unread: 0,
            unread_overrides: HashSet::new(),
            images: super::super::images::cache(cx, |root| &mut root.sidebar.notifications.images),
            scroll: ScrollHandle::new(),
            restore_frames: 0,
            restoring: false,
            hovered: None,
            seen_sync: None,
            menu: None,
        }
    }

    /// The unread count: API, local, and the ones marked unread here.
    pub fn unread_count(&self) -> u32 {
        let local = self
            .local
            .iter()
            .filter(|n| n.get("isRead").and_then(Value::as_bool) != Some(true))
            .count() as u32;
        self.api_unread + local + self.unread_overrides.len() as u32
    }

    /// The API and local notifications: high-priority API ones first, then
    /// the rest, newest first.
    fn merged(&self) -> Vec<Merged> {
        let api = self.api.iter().map(|value| {
            let id = match value.get("id") {
                Some(Value::String(id)) => id.clone(),
                Some(other) => other.to_string(),
                None => String::new(),
            };
            Merged {
                source: Source::Api,
                read: if self.unread_overrides.contains(&id) {
                    false
                } else {
                    value
                        .get("isRead")
                        .and_then(Value::as_bool)
                        .unwrap_or(false)
                },
                value: value.clone(),
            }
        });
        let (high, mut low): (Vec<Merged>, Vec<Merged>) =
            api.partition(|n| n.value.get("priority").and_then(Value::as_i64) == Some(1));
        low.extend(self.local.iter().map(|value| {
            Merged {
                source: Source::Local,
                read: value
                    .get("isRead")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                value: value.clone(),
            }
        }));
        let at = |n: &Merged| {
            hydra_core::library::parse_iso_millis(str_field(&n.value, "createdAt")).unwrap_or(0)
        };
        // a stable sort: equal dates keep their order
        low.sort_by_key(|n| std::cmp::Reverse(at(n)));
        let mut all = high;
        all.extend(low);
        all
    }
}

impl BigPicture {
    /// Fetches again: the local list now, the API list and count on a
    /// worker (signed in only; an error empties them).
    pub(in crate::big_picture) fn notifications_refresh(&mut self, cx: &mut Context<Self>) {
        let mut local: Vec<Value> = crate::app::db()
            .values(hydra_db::keys::LOCAL_NOTIFICATIONS)
            .unwrap_or_default();
        // the local notifications, newest first
        local.sort_by_key(|n| std::cmp::Reverse(str_field(n, "createdAt").to_string()));
        self.sidebar.notifications.local = local;
        cx.notify();
        if !crate::app::api().is_logged_in() {
            return;
        }
        let api = crate::app::api();
        let this = cx.entity().downgrade();
        crate::ui_thread::spawn(
            "bp-notifications",
            move || {
                let list = api.get(
                    "/profile/notifications",
                    &[
                        ("filter", FETCH_FILTER.into()),
                        ("take", FETCH_TAKE.to_string()),
                        ("skip", "0".into()),
                    ],
                    Options::default(),
                );
                let count = api.get("/profile/notifications/count", &[], Options::default());
                match (list, count) {
                    (Ok(list), Ok(count)) => Some((
                        list.get("notifications")
                            .and_then(Value::as_array)
                            .cloned()
                            .unwrap_or_default(),
                        count.get("count").and_then(Value::as_u64).unwrap_or(0) as u32,
                    )),
                    _ => None,
                }
            },
            move |result, cx| {
                let _ = this.update(cx, |root, cx| {
                    let state = &mut root.sidebar.notifications;
                    match result {
                        Some((list, count)) => {
                            state.api = list;
                            state.api_unread = count;
                        }
                        None => {
                            state.api.clear();
                            state.api_unread = 0;
                        }
                    }
                    cx.notify();
                });
            },
        );
    }

    /// Closes the dropdown: the bell takes the focus on the next frame, and
    /// the sidebar stops being held open one frame later.
    fn notifications_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = &mut self.sidebar.notifications;
        state.restoring = true;
        state.open = false;
        state.restore_frames = 3;
        // an event handler (request_animation_frame is render-only)
        let _ = window;
        cx.notify();
    }

    pub(in crate::big_picture) fn notifications_set_open(
        &mut self,
        open: bool,
        cx: &mut Context<Self>,
    ) {
        if self.sidebar.notifications.open == open {
            return;
        }
        self.sidebar.notifications.open = open;
        if open {
            // opening fetches again
            self.notifications_refresh(cx);
        }
        cx.notify();
    }

    /// The frame steps after `notifications_close`.
    pub(in crate::big_picture) fn notifications_effects(&mut self, window: &mut Window) {
        let state = &mut self.sidebar.notifications;
        match state.restore_frames {
            3 => {
                // this frame's commit unmounts the dropdown's layer first
                state.restore_frames = 2;
                window.request_animation_frame();
            }
            2 => {
                state.restore_frames = 1;
                nav::set_focus(ids::BIG_PICTURE_SIDEBAR_NOTIFICATIONS_ID, window);
                window.request_animation_frame();
            }
            1 => {
                state.restore_frames = 0;
                state.restoring = false;
                window.request_animation_frame();
            }
            _ => {}
        }
    }

    /// Opens a notification: a cloud gift opens the gift modal, the rest
    /// navigate.
    fn notifications_open_item(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(n) = self
            .sidebar
            .notifications
            .merged()
            .into_iter()
            .find(|n| n.focus_key() == key)
        else {
            return;
        };
        if !n.read {
            self.notifications_mark_read(&n, cx);
        }
        // a cloud gift: the gift modal (the main app's, drawn in this
        // window), then close
        if n.source == Source::Api
            && n.kind() == hydra_core::checkout::GIFT_NOTIFICATION
            && hydra_core::checkout::gift_id_of(&n.value).is_some()
        {
            let value = n.value.clone();
            cx.defer(move |cx| crate::cloud_gift::open_from_notification(&value, cx));
            self.notifications_close(window, cx);
            return;
        }
        let url = if content_enabled(&n) {
            notification_url(&n)
        } else {
            None
        };
        if let Some(url) = url {
            let path = url.strip_prefix("/big-picture").unwrap_or(&url).to_string();
            let path = if path.is_empty() {
                "/".to_string()
            } else {
                path
            };
            self.navigate(&path, false, cx);
            self.notifications_close(window, cx);
        }
    }

    /// Marks a notification read.
    fn notifications_mark_read(&mut self, n: &Merged, cx: &mut Context<Self>) {
        let id = n.id();
        let state = &mut self.sidebar.notifications;
        match n.source {
            Source::Local => {
                // in the database
                let db = crate::app::db();
                if let Some(mut stored) =
                    db.get_in::<Value>(hydra_db::keys::LOCAL_NOTIFICATIONS, &id)
                    && let Some(map) = stored.as_object_mut()
                {
                    map.insert("isRead".into(), Value::Bool(true));
                    let _ = db.put_in(hydra_db::keys::LOCAL_NOTIFICATIONS, &id, &stored);
                }
                for item in &mut state.local {
                    if str_field(item, "id") == id
                        && let Some(map) = item.as_object_mut()
                    {
                        map.insert("isRead".into(), Value::Bool(true));
                    }
                }
            }
            Source::Api => {
                let was_override = state.unread_overrides.remove(&id);
                let server_read = state
                    .api
                    .iter()
                    .find(|v| str_field(v, "id") == id)
                    .and_then(|v| v.get("isRead").and_then(Value::as_bool))
                    .unwrap_or(n.read);
                for item in &mut state.api {
                    if str_field(item, "id") == id
                        && let Some(map) = item.as_object_mut()
                    {
                        map.insert("isRead".into(), Value::Bool(true));
                    }
                }
                if !was_override && !server_read {
                    state.api_unread = state.api_unread.saturating_sub(1);
                }
                let api = crate::app::api();
                std::thread::spawn(move || {
                    let _ = api.patch(
                        &format!("/profile/notifications/{id}/read"),
                        &serde_json::json!({ "id": id }),
                        Options::default(),
                    );
                });
            }
        }
        cx.notify();
    }

    /// Marks a notification unread: a local one in the database, an API one
    /// only as an override (the server keeps it read).
    fn notifications_mark_unread(&mut self, n: &Merged, cx: &mut Context<Self>) {
        let id = n.id();
        let state = &mut self.sidebar.notifications;
        match n.source {
            Source::Local => {
                let _ = hydra_core::local_notifications::mark_as_unread(&crate::app::db(), &id);
                for item in &mut state.local {
                    if str_field(item, "id") == id
                        && let Some(map) = item.as_object_mut()
                    {
                        map.insert("isRead".into(), Value::Bool(false));
                    }
                }
            }
            Source::Api => {
                state.unread_overrides.insert(id);
            }
        }
        cx.notify();
    }

    /// Dismisses a notification.
    fn notifications_dismiss(&mut self, n: &Merged, cx: &mut Context<Self>) {
        let id = n.id();
        let state = &mut self.sidebar.notifications;
        match n.source {
            Source::Local => {
                let _ = hydra_core::local_notifications::delete(&crate::app::db(), &id);
                state.local.retain(|item| str_field(item, "id") != id);
            }
            Source::Api => {
                let was_override = state.unread_overrides.remove(&id);
                let server_read = state
                    .api
                    .iter()
                    .find(|v| str_field(v, "id") == id)
                    .and_then(|v| v.get("isRead").and_then(Value::as_bool))
                    .unwrap_or(n.read);
                state.api.retain(|item| str_field(item, "id") != id);
                if !was_override && !server_read {
                    state.api_unread = state.api_unread.saturating_sub(1);
                }
                let api = crate::app::api();
                std::thread::spawn(move || {
                    let _ = api.delete(&format!("/profile/notifications/{id}"), Options::default());
                });
            }
        }
        cx.notify();
    }

    /// Accepts or refuses a friend request: the answer, then the
    /// notification goes.
    fn notifications_answer_friend_request(
        &mut self,
        n: &Merged,
        accept: bool,
        cx: &mut Context<Self>,
    ) {
        if n.source != Source::Api || n.kind() != "FRIEND_REQUEST_RECEIVED" {
            return;
        }
        let Some(sender) = n.var("senderId").filter(|s| !s.is_empty()) else {
            return;
        };
        let api = crate::app::api();
        let state = if accept { "ACCEPTED" } else { "REFUSED" };
        std::thread::spawn(move || {
            let answered = api
                .patch(
                    &format!("/profile/friend-requests/{sender}"),
                    &serde_json::json!({ "requestState": state }),
                    Options::default(),
                )
                .is_ok();
            if answered {
                crate::ui_thread::invoke(move |cx| {
                    crate::services::realtime::on_friend_action(state, cx)
                });
            }
        });
        self.notifications_dismiss(n, cx);
    }

    /// Opens a notification's context menu at `at`.
    fn notifications_open_menu(&mut self, key: String, at: (f32, f32), cx: &mut Context<Self>) {
        self.sidebar.notifications.menu = Some((key, at));
        crate::big_picture::components::context_menu::opened();
        cx.notify();
    }

    /// The context menu's items for `n`.
    fn notifications_menu_items(
        &self,
        n: &Merged,
        cx: &mut Context<Self>,
    ) -> Vec<crate::big_picture::components::context_menu::ContextMenuItem> {
        use crate::big_picture::components::context_menu::ContextMenuItem;
        let this = cx.entity().downgrade();
        let run = |f: fn(&mut BigPicture, &Merged, &mut Window, &mut Context<BigPicture>)| {
            let this = this.clone();
            let n = n.clone();
            Handler::new(move |window, cx| {
                let n = n.clone();
                let _ = this.update(cx, |root, cx| f(root, &n, window, cx));
            })
        };
        let mut items = Vec::new();
        let url = notification_url(n);
        if n.source == Source::Local && n.kind() == "UPDATE_AVAILABLE" {
            items.push(
                ContextMenuItem::new("update-now", "Update Now")
                    .icon("check-circle", 18.)
                    .on_select(Handler::new(|_, cx| {
                        crate::services::app_update::restart(cx)
                    })),
            );
        }
        if url.is_some()
            && n.source == Source::Local
            && matches!(
                n.kind(),
                "DOWNLOAD_COMPLETE"
                    | "EXTRACTION_COMPLETE"
                    | "EXTRACTION_FAILED"
                    | "DOWNLOAD_HALTED"
                    | "EXECUTABLE_NOT_FOUND"
            )
        {
            items.push(
                ContextMenuItem::new("open-game", "Open Game")
                    .icon("download-simple", 18.)
                    .on_select(run(|root, n, window, cx| {
                        if let Some(url) = notification_url(n) {
                            let path = url.strip_prefix("/big-picture").unwrap_or(&url);
                            let path = if path.is_empty() { "/" } else { path }.to_string();
                            root.navigate(&path, false, cx);
                            root.notifications_close(window, cx);
                        }
                    })),
            );
        }
        if n.source == Source::Api && n.kind() == "FRIEND_REQUEST_RECEIVED" {
            items.push(
                ContextMenuItem::new("accept-friend-request", "Accept Request")
                    .icon("user-check", 18.)
                    .on_select(run(|root, n, _, cx| {
                        root.notifications_answer_friend_request(n, true, cx)
                    })),
            );
            items.push(
                ContextMenuItem::new("refuse-friend-request", "Refuse Request")
                    .icon("user-minus", 18.)
                    .on_select(run(|root, n, _, cx| {
                        root.notifications_answer_friend_request(n, false, cx)
                    })),
            );
        }
        if n.read {
            items.push(
                ContextMenuItem::new("mark-unread", "Mark as Unread")
                    .icon("minus-circle", 18.)
                    .on_select(run(|root, n, _, cx| root.notifications_mark_unread(n, cx))),
            );
        } else {
            items.push(
                ContextMenuItem::new("mark-read", "Mark as Read")
                    .icon("check-circle", 18.)
                    .on_select(run(|root, n, _, cx| root.notifications_mark_read(n, cx))),
            );
        }
        items.push(
            ContextMenuItem::new("dismiss", "Dismiss Notification")
                .icon("trash", 18.)
                .danger(true)
                .on_select(run(|root, n, _, cx| root.notifications_dismiss(n, cx))),
        );
        items
    }

    /// The open notification's context menu.
    fn render_notifications_menu(
        &mut self,
        merged: &[Merged],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (key, at) = self.sidebar.notifications.menu.clone()?;
        let Some(n) = merged.iter().find(|n| n.focus_key() == key) else {
            self.sidebar.notifications.menu = None;
            return None;
        };
        let items = self.notifications_menu_items(n, cx);
        let this = cx.entity().downgrade();
        Some(
            crate::big_picture::components::context_menu::ContextMenu {
                key: "notifications".into(),
                items,
                position: at,
                on_close: Handler::new(move |_, cx| {
                    let _ = this.update(cx, |root, cx| {
                        root.sidebar.notifications.menu = None;
                        cx.notify();
                    });
                }),
                restore_focus_id: None,
            }
            .render(window),
        )
    }

    /// The open dropdown: a portal.
    pub(in crate::big_picture) fn render_notifications_dropdown(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        if !self.sidebar.notifications.open {
            self.sidebar.notifications.menu = None;
            return Vec::new();
        }
        let this = cx.entity().downgrade();
        let pointer = nav::pointer_events();
        let merged = self.sidebar.notifications.merged();
        let unread = self.sidebar.notifications.unread_count();
        let now_ms = crate::app::now_ms();
        let language = crate::app::i18n().language().to_string();
        let scale = window.scale_factor();
        let image_px = (36. * scale).ceil() as u32;
        let mut wanted = HashSet::new();
        let mut pictures: HashMap<String, Option<String>> = HashMap::new();
        for n in &merged {
            let url = game_image_url(n);
            if let Some(url) = &url {
                wanted.insert(url.clone());
            }
            pictures.insert(n.focus_key(), url);
        }
        self.sidebar.notifications.images.set_wanted(wanted.clone());
        for url in &wanted {
            self.sidebar.notifications.images.request(
                url,
                Recipe::ChromiumSquare { px: image_px },
                image_px,
            );
        }

        // beside the bell: its right + 16, its top - 24
        let anchor = nav::item_bounds(ids::BIG_PICTURE_SIDEBAR_NOTIFICATIONS_ID);
        let left = anchor
            .map(|b| f32::from(b.right()) + DROPDOWN_OFFSET)
            .unwrap_or(316.);
        let top = anchor.map(|b| f32::from(b.top()) - 24.).unwrap_or(24.);
        let viewport = window.viewport_size();
        let width = 640f32.min(f32::from(viewport.width) - 48.);
        let max_height = 720f32.min(f32::from(viewport.height) - 48.);
        let initial = merged.first().map(|n| n.item_focus_id());
        let close = {
            let this = this.clone();
            Handler::new(move |window, cx| {
                let _ = this.update(cx, |root, cx| root.notifications_close(window, cx));
            })
        };

        let element = nav::elements::without_region(|| {
            let mut layer = nav::elements::Layer::new(LAYER_ID)
                .generated()
                .root_region(DROPDOWN_REGION_ID);
            if let Some(initial) = &initial {
                layer = layer.initial_focus(initial.clone());
            }
            let dropdown = layer.scope(|| {
                Group::vertical(DROPDOWN_REGION_ID).scope(|| {
                    let items: Vec<AnyElement> = merged
                        .iter()
                        .enumerate()
                        .map(|(index, n)| {
                            let key = n.focus_key();
                            let item_id = n.item_focus_id();
                            let menu_id = n.menu_focus_id();
                            let previous = index.checked_sub(1).and_then(|i| merged.get(i));
                            let next = merged.get(index + 1);
                            let item_target = |other: Option<&Merged>, menu: bool| match other {
                                Some(other) => FocusOverrideTarget::item(if menu {
                                    other.menu_focus_id()
                                } else {
                                    other.item_focus_id()
                                }),
                                None => FocusOverrideTarget::Block,
                            };
                            let (title, description) = content(n);
                            let created = hydra_core::library::parse_iso_millis(str_field(
                                &n.value,
                                "createdAt",
                            ))
                            .unwrap_or(now_ms);
                            let date =
                                hydra_i18n::date::format_distance(&language, created, now_ms, true);
                            let item_visible = nav::is_focus_visible(&item_id);
                            let menu_visible = nav::is_focus_visible(&menu_id);
                            let hovered = pointer
                                && self.sidebar.notifications.hovered.as_deref() == Some(&key);
                            let lit = item_visible || hovered;
                            let open_item = {
                                let this = this.clone();
                                let key = key.clone();
                                Handler::new(move |window, cx| {
                                    let _ = this.update(cx, |root, cx| {
                                        root.notifications_open_item(&key, window, cx)
                                    });
                                })
                            };

                            // the picture
                            let picture = pictures.get(&key).cloned().flatten().and_then(|url| {
                                self.sidebar
                                    .notifications
                                    .images
                                    .get(&url)
                                    .map(|a| a.image.clone())
                            });
                            let has_picture = pictures.get(&key).is_some_and(Option::is_some);
                            let fallback = |child: AnyElement| {
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .size(px(36.))
                                    .p(px(6.))
                                    .rounded(px(6.))
                                    .bg(theme::secondary())
                                    .child(child)
                                    .into_any_element()
                            };
                            let media_child: AnyElement = if has_picture {
                                match picture {
                                    Some(image) => {
                                        img(image).size(px(36.)).rounded(px(6.)).into_any_element()
                                    }
                                    None => div().size(px(36.)).into_any_element(),
                                }
                            } else if n.source == Source::Local
                                && n.kind() == "ACHIEVEMENT_UNLOCKED"
                            {
                                fallback(icon("trophy", 24., white(0.5)).into_any_element())
                            } else if let Some(glyph) = (n.source == Source::Api
                                && content_enabled(n))
                            .then(|| match n.kind() {
                                "SCREENSHOT_LIKE" => Some("heart-fill"),
                                "SCREENSHOT_COMMENT" => Some("chat-circle-fill"),
                                "SCREENSHOT_COMMENT_UPVOTE" => Some("thumbs-up-fill"),
                                _ => None,
                            })
                            .flatten()
                            {
                                fallback(icon(glyph, 24., white(0.5)).into_any_element())
                            } else {
                                // the Hydra icon at opacity 0.5
                                fallback(icon("hydra-icon", 24., white(0.5)).into_any_element())
                            };
                            let media = div()
                                .relative()
                                .flex()
                                .flex_none()
                                .items_center()
                                .justify_center()
                                .size(px(36.))
                                .child(media_child)
                                .when(!n.read, |d| {
                                    d.child(
                                        div()
                                            .absolute()
                                            .top(px(-4.))
                                            .right(px(-4.))
                                            .size(px(12.))
                                            .rounded_full()
                                            .bg(hex(0xe11d48)),
                                    )
                                });

                            // Y: the menu at the item's right edge and
                            // top
                            let open_menu_at = |focus_id: String| {
                                let this = this.clone();
                                let key = key.clone();
                                Handler::new(move |_, cx| {
                                    let at = nav::item_bounds(&focus_id)
                                        .map(|b| (f32::from(b.right()), f32::from(b.top())))
                                        .unwrap_or_default();
                                    let key = key.clone();
                                    let _ = this.update(cx, |root, cx| {
                                        root.notifications_open_menu(key, at, cx)
                                    });
                                })
                            };
                            // a click: the menu at the pointer in mouse
                            // mode; from the navigation it opens at (0, 0)
                            let menu_click = {
                                let this = this.clone();
                                let key = key.clone();
                                Handler::new(move |window, cx| {
                                    let at = if nav::input_mode()
                                        == hydra_bp_nav::input_mode::InputMode::Mouse
                                    {
                                        let p = window.mouse_position();
                                        (f32::from(p.x), f32::from(p.y))
                                    } else {
                                        (0., 0.)
                                    };
                                    let key = key.clone();
                                    let _ = this.update(cx, |root, cx| {
                                        root.notifications_open_menu(key, at, cx)
                                    });
                                })
                            };
                            let mut menu_actions = nav::ItemActions::default();
                            menu_actions.press.y = Some(open_menu_at(menu_id.clone()));
                            let mut item_actions = nav::ItemActions::default();
                            item_actions.primary =
                                hydra_bp_nav::item_actions::FocusItemPrimaryAction::Handler(
                                    open_item.clone(),
                                );
                            item_actions.press.y = Some(open_menu_at(item_id.clone()));
                            let menu = FocusItem::new(menu_id.clone())
                                .actions(menu_actions)
                                .on_click(menu_click)
                                .navigation_overrides(
                                    FocusOverrides::new()
                                        .with(
                                            FocusDirection::Left,
                                            FocusOverrideTarget::item(item_id.clone()),
                                        )
                                        .with(FocusDirection::Up, item_target(previous, true))
                                        .with(FocusDirection::Down, item_target(next, true))
                                        .with(FocusDirection::Right, FocusOverrideTarget::Block),
                                )
                                .wrap(
                                    div()
                                        .id(SharedString::from(menu_id.clone()))
                                        .flex()
                                        .flex_none()
                                        .items_center()
                                        .justify_center()
                                        .size(px(24.))
                                        .text_color(hex(TEXT_SECONDARY))
                                        .child(icon(
                                            "dots-three-vertical",
                                            24.,
                                            hex(if menu_visible {
                                                TEXT_MAIN
                                            } else {
                                                TEXT_SECONDARY
                                            }),
                                        )),
                                );
                            let meta = div()
                                .flex()
                                .flex_none()
                                .items_center()
                                .justify_end()
                                .min_w(px(52.))
                                .gap(px(theme::spacing(2.)))
                                .text_color(hex(TEXT_SECONDARY))
                                .text_size(px(14.))
                                .line_height(theme::normal_line_height(14.))
                                .child(
                                    div()
                                        .id(SharedString::from(format!("{key}-date")))
                                        .whitespace_nowrap()
                                        .opacity(if lit { 1. } else { 0. })
                                        .transitions(|t| t.opacity(css(200, crate::theme::ease)))
                                        .child(date),
                                )
                                .child(menu);

                            let row = div()
                                .id(SharedString::from(item_id.clone()))
                                .relative()
                                .w_full()
                                .flex()
                                .justify_between()
                                .items_center()
                                .gap(px(16.))
                                .p(px(16.))
                                .text_color(hex(TEXT_MAIN))
                                .when(lit, |d| d.bg(white(0.08)))
                                .transitions(|t| t.bg(css(200, crate::theme::ease)))
                                .when(pointer, |d| {
                                    let this = this.clone();
                                    let key = key.clone();
                                    d.on_hover(move |hovered, _, cx| {
                                        let hovered = *hovered;
                                        let key = key.clone();
                                        let _ = this.update(cx, |root, cx| {
                                            let state = &mut root.sidebar.notifications;
                                            if hovered {
                                                state.hovered = Some(key);
                                            } else if state.hovered.as_deref() == Some(&key) {
                                                state.hovered = None;
                                            }
                                            cx.notify();
                                        });
                                    })
                                })
                                .child(media)
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(px(14.))
                                        .line_height(theme::normal_line_height(14.))
                                        .font_weight(FontWeight::BOLD)
                                        .child(
                                            div()
                                                .truncate()
                                                .text_color(hex(TEXT_MAIN))
                                                .child(title),
                                        )
                                        .child(
                                            div()
                                                .truncate()
                                                .text_color(hex(TEXT_SECONDARY))
                                                .child(description),
                                        ),
                                )
                                .child(meta);
                            FocusItem::new(item_id.clone())
                                .actions(item_actions)
                                .on_click(open_item)
                                .navigation_overrides(
                                    FocusOverrides::new()
                                        .with(FocusDirection::Up, item_target(previous, false))
                                        .with(FocusDirection::Down, item_target(next, false))
                                        .with(
                                            FocusDirection::Right,
                                            FocusOverrideTarget::item(menu_id),
                                        ),
                                )
                                .wrap(row)
                                .into_any_element()
                        })
                        .collect();

                    let list = div().flex().flex_col().pt(px(16.)).map(|d| {
                        if items.is_empty() {
                            d.child(
                                div()
                                    .py(px(theme::spacing(8.)))
                                    .px(px(theme::spacing(4.)))
                                    .text_color(hex(TEXT_SECONDARY))
                                    .text_size(px(18.))
                                    .line_height(theme::normal_line_height(18.))
                                    .text_center()
                                    .child("No notifications"),
                            )
                        } else {
                            d.children(items)
                        }
                    });
                    let scroll = self.sidebar.notifications.scroll.clone();
                    let list = nav::elements::in_scroll(SCROLL_ID, || list.into_any_element());

                    let header = div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .p(px(16.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .min_w_0()
                                .gap(px(12.))
                                .pr(px(40.))
                                .text_color(hex(TEXT_MAIN))
                                .opacity(0.8)
                                .text_size(px(16.))
                                .line_height(theme::normal_line_height(16.))
                                .font_weight(FontWeight::MEDIUM)
                                // a 20px shadow of the background colour
                                .text_shadow(crate::big_picture::components::modal::title_shadow())
                                .child("Notifications")
                                .when(unread > 0, |d| {
                                    d.child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .px(px(8.))
                                            .py(px(4.))
                                            .rounded(px(999.))
                                            .bg(theme::error())
                                            .text_color(theme::primary())
                                            .text_size(px(12.))
                                            .line_height(px(12.))
                                            .font_weight(FontWeight::MEDIUM)
                                            .child(unread.to_string()),
                                    )
                                }),
                        )
                        .child({
                            let close = close.clone();
                            div()
                                .id("sidebar-notifications-dropdown-close")
                                .flex()
                                .flex_none()
                                .items_center()
                                .justify_center()
                                .size(px(28.))
                                .opacity(0.5)
                                .transitions(|t| t.opacity(css(200, crate::theme::ease)))
                                .child(icon("x", 28., hex(TEXT_SECONDARY)))
                                .when(pointer, |d| {
                                    d.cursor_pointer()
                                        .hover(|s| s.opacity(1.))
                                        .on_click(move |_, window, cx| (close.0)(window, cx))
                                })
                        });

                    div()
                        .id("sidebar-notifications-dropdown")
                        .absolute()
                        .left(px(left))
                        .top(px(top))
                        .w(px(width))
                        .max_h(px(max_height))
                        .flex()
                        .flex_col()
                        .overflow_hidden()
                        .rounded(px(theme::spacing(3.)))
                        .bg(theme::background())
                        .border_1()
                        .border_t_2()
                        .border_color(theme::secondary())
                        .shadow(vec![
                            gpui::BoxShadow::new(
                                px(0.),
                                px(24.),
                                crate::big_picture::theme::black(0.55),
                            )
                            .blur_radius(px(80. / 2.)),
                        ])
                        // a press inside reaches nothing under it
                        .map(crate::overlay::block_presses)
                        .on_mouse_down_out({
                            let close = close.clone();
                            move |_, window, cx| (close.0)(window, cx)
                        })
                        .child(nav::elements::region_probe(DROPDOWN_REGION_ID))
                        .child(header)
                        .child(div().h(px(1.)).mx(px(16.)).bg(white(0.1)))
                        .child(
                            div()
                                .id("sidebar-notifications-dropdown-scroll-box")
                                .relative()
                                .flex_shrink_1()
                                .min_h_0()
                                .max_h(px(464.))
                                .child(nav::elements::scroll_probe(SCROLL_ID, &scroll))
                                .child(
                                    div()
                                        .id("sidebar-notifications-dropdown-scroll")
                                        .max_h(px(464.))
                                        .overflow_y_scroll()
                                        .track_scroll(&scroll)
                                        .child(list),
                                ),
                        )
                        .into_any_element()
                })
            });

            // B closes the dropdown (while no context menu is open)
            let mut actions = ScreenActions::default();
            if self.sidebar.notifications.menu.is_none() {
                actions.press.b = Some(ScreenActionDefinition::Handler(close.clone()));
            }
            nav::screen_actions("sidebar-notifications-back", actions);
            dropdown
        });
        let menu = self.render_notifications_menu(&merged, window, cx);
        let mut portals = vec![element];
        portals.extend(menu);
        portals
    }
}
