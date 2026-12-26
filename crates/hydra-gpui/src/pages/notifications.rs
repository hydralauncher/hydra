//! pages/notifications: API notifications (GET /profile/notifications) and
//! local ones (localNotifications), merged, with the read/dismiss/clear
//! actions and the unread count the sidebar shows. Rows slide in from -20px
//! and fade (200ms), leave to +80px (250ms); clear all staggers them 70ms
//! apart; the tab underline springs (300ms); a filter switch slides the
//! list out and the new one in.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::MotionDurationExt;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    RenderImage, ScrollWheelEvent, SharedString, StatefulInteractiveElement, Styled, Window,
    canvas, div, img, prelude::*, px, svg,
};
use hydra_core::api::Options;
use hydra_db::keys;
use serde_json::{Value, json};

use super::notifications_data::{
    api_content, id_of, is_read, leaderboard_text, target, text, var, visible,
};
use crate::app::{self, tr};
use crate::assets::icon;
use crate::components::{ButtonTheme, ScrollArea, button, toast};
use crate::nav::NavEvent;
use crate::theme::{self, Tween, ease, hex, white};
use crate::ui_thread;

const STAGGER_DELAY_MS: u64 = 70;
const EXIT_DURATION_MS: u64 = 250;

struct RowAnim {
    enter: Tween,
    leave: Option<Tween>,
    hover: Tween,
}

pub struct NotificationsPage {
    filter: &'static str,
    /// The filter the list shows: it follows `filter` once the old list
    /// has slid out (200ms), keeping its rows meanwhile.
    list_filter: &'static str,
    api: Vec<Value>,
    local: Vec<Value>,
    badges: Vec<Value>,
    has_more: bool,
    skip: u64,
    loading: bool,
    first_load: bool,
    clearing: bool,
    images: HashMap<String, (u64, Option<Arc<RenderImage>>)>,
    visit: u64,
    /// The leaderboard notifications' pictures: each game's picture URL
    /// (iconUrl ?? coverImageUrl from its assets) by `shop:objectId`, None
    /// while it loads
    game_pictures: HashMap<String, Option<String>>,
    rows: HashMap<String, RowAnim>,
    hovered: Option<String>,
    /// the tab underline: x and width (300ms spring)
    underline_x: Tween,
    underline_w: Tween,
    tab_widths: std::rc::Rc<std::cell::Cell<(f32, f32)>>,
    /// the filter switch: 0 shown, -> 1 out (+10px), then in from -10px
    switch: Tween,
    switching_in: bool,
    scroll: ScrollArea,
}

impl gpui::EventEmitter<NavEvent> for NotificationsPage {}

fn spring(t: f32) -> f32 {
    theme::cubic_bezier(0.34, 1.2, 0.64, 1.0, t)
}

fn local_notifications() -> Vec<Value> {
    let mut list: Vec<Value> = app::db()
        .values(keys::LOCAL_NOTIFICATIONS)
        .unwrap_or_default();
    list.sort_by_key(|n| std::cmp::Reverse(text(n, "createdAt")));
    list
}

fn time_label(n: &Value) -> String {
    let created = hydra_core::library::parse_iso_millis(&text(n, "createdAt")).unwrap_or(0);
    hydra_i18n::date::format_distance(app::i18n().language(), created, app::now_ms(), false)
}

impl NotificationsPage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let mut page = NotificationsPage {
            filter: "all",
            list_filter: "all",
            api: Vec::new(),
            local: Vec::new(),
            badges: Vec::new(),
            has_more: false,
            skip: 0,
            loading: false,
            first_load: true,
            clearing: false,
            images: HashMap::new(),
            visit: 0,
            game_pictures: HashMap::new(),
            rows: HashMap::new(),
            hovered: None,
            underline_x: Tween::new(0.0, 300.0, spring),
            underline_w: Tween::new(0.0, 300.0, spring),
            tab_widths: Default::default(),
            switch: Tween::new(0.0, 200.0, ease),
            switching_in: false,
            scroll: ScrollArea::new(),
        };
        page.load_all(cx);
        page
    }

    /// The /notifications route opened again.
    pub fn on_enter(&mut self, cx: &mut Context<Self>) {
        self.first_load = true;
        self.scroll.reset();
        let last_visit = self.visit;
        self.images.retain(|_, (drawn, _)| *drawn >= last_visit);
        self.visit += 1;
        // the rows enter again
        self.rows.clear();
        self.load_all(cx);
    }

    /// A local notification was created: the list and the count.
    pub fn reload_local(&mut self, cx: &mut Context<Self>) {
        self.local = local_notifications();
        self.update_count(cx);
        cx.notify();
    }

    /// A realtime change: everything again (the scroll stays).
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.load_all(cx);
    }

    /// Loads the local ones, the badges and (signed in) the API list.
    fn load_all(&mut self, cx: &mut Context<Self>) {
        self.local = local_notifications();
        self.loading = true;
        let language = app::i18n()
            .language()
            .split('-')
            .next()
            .unwrap_or("en")
            .to_string();
        let api = app::api();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "badges",
            move || {
                api.get("/badges", &[("locale", language)], Options::public())
                    .ok()
                    .and_then(|v| v.as_array().cloned())
                    .unwrap_or_default()
            },
            move |badges, cx| {
                let _ = weak.update(cx, |page, cx| {
                    page.badges = badges;
                    cx.notify();
                });
            },
        );
        if app::api().is_logged_in() {
            self.fetch_api(0, false, cx);
        } else {
            self.loading = false;
            self.first_load = false;
        }
        cx.notify();
    }

    fn fetch_api(&mut self, skip: u64, append: bool, cx: &mut Context<Self>) {
        self.loading = true;
        let filter = self.list_filter.to_string();
        let api = app::api();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "notifications",
            move || {
                api.get(
                    "/profile/notifications",
                    &[
                        ("filter", filter),
                        ("take", "20".into()),
                        ("skip", skip.to_string()),
                    ],
                    Options::default(),
                )
            },
            move |response, cx| {
                let _ = weak.update(cx, |page, cx| {
                    page.loading = false;
                    page.first_load = false;
                    match &response {
                        Ok(response) => {
                            let list = response
                                .get("notifications")
                                .and_then(Value::as_array)
                                .cloned()
                                .unwrap_or_default();
                            if append {
                                page.api.extend(list);
                            } else {
                                page.api = list;
                                // HYDRA_DEV_NOTIFICATIONS_LEADERBOARD=<kinds>: made-up
                                // leaderboard notifications first (the layer's kinds;
                                // dev only, never sent anywhere)
                                if let Ok(spec) = std::env::var("HYDRA_DEV_NOTIFICATIONS_LEADERBOARD") {
                                    let made_up = spec.split(',').enumerate().map(|(i, kind)| {
                                        crate::components::leaderboard_notification::mock(i, kind.trim())
                                    });
                                    page.api.splice(0..0, made_up);
                                }
                            }
                            let pagination = response.get("pagination");
                            let num = |k: &str| {
                                pagination.and_then(|p| p.get(k)).and_then(Value::as_u64).unwrap_or(0)
                            };
                            page.has_more = pagination
                                .and_then(|p| p.get("hasMore"))
                                .and_then(Value::as_bool)
                                .unwrap_or(false);
                            page.skip = num("skip") + num("take");
                        }
                        Err(error) => {
                            log::error!(target: "renderer", "Failed to fetch API notifications: {error}")
                        }
                    }
                    page.update_count(cx);
                    cx.notify();
                });
            },
        );
    }

    /// The merged list: priority-1 API items first (API order), then the
    /// rest of the API items and local ones by date.
    fn merged(&self) -> Vec<(String, Value)> {
        let api: Vec<&Value> = self.api.iter().filter(|n| visible(n)).collect();
        let high: Vec<(String, Value)> = api
            .iter()
            .filter(|n| n.get("priority").and_then(Value::as_i64) == Some(1))
            .map(|n| (format!("api:{}", id_of(n)), (*n).clone()))
            .collect();
        let mut low: Vec<(String, Value)> = api
            .iter()
            .filter(|n| n.get("priority").and_then(Value::as_i64) != Some(1))
            .map(|n| (format!("api:{}", id_of(n)), (*n).clone()))
            .collect();
        low.extend(
            self.local
                .iter()
                .filter(|n| self.list_filter != "unread" || !is_read(n))
                .map(|n| (format!("local:{}", id_of(n)), n.clone())),
        );
        let at =
            |v: &Value| hydra_core::library::parse_iso_millis(&text(v, "createdAt")).unwrap_or(0);
        low.sort_by_key(|(_, v)| std::cmp::Reverse(at(v)));
        let mut all = high;
        all.extend(low);
        all
    }

    /// The sidebar's notification count: the API's unread count (not
    /// only the loaded pages') plus the unread local ones.
    fn update_count(&self, cx: &mut Context<Self>) {
        let unread = crate::services::notifications::api_unread() as usize
            + self.local.iter().filter(|n| !is_read(n)).count();
        crate::services::notifications::set_page_unread(unread as u32, cx);
    }

    /// One unread API item fewer (read or dismissed).
    fn api_unread_minus_one(&self) {
        let n = crate::services::notifications::api_unread();
        crate::services::notifications::set_api_unread(n.saturating_sub(1));
    }

    fn set_filter(&mut self, filter: &'static str, cx: &mut Context<Self>) {
        if self.filter == filter {
            return;
        }
        self.filter = filter;
        // out (200ms), then the new list in
        self.switch = Tween::new(0.0, 200.0, ease);
        self.switch.set(1.0, Instant::now());
        self.switching_in = false;
        cx.spawn(async move |page, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(200))
                .await;
            let _ = page.update(cx, |page, cx| {
                page.list_filter = filter;
                page.has_more = false;
                page.skip = 0;
                page.load_all(cx);
                page.switching_in = true;
                page.switch = Tween::new(1.0, 200.0, ease);
                page.switch.set(0.0, Instant::now());
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn find(&self, key: &str) -> Option<Value> {
        let (source, id) = key.split_once(':')?;
        let list = if source == "local" {
            &self.local
        } else {
            &self.api
        };
        list.iter().find(|n| id_of(n) == id).cloned()
    }

    fn mark_read(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some((source, id)) = key.split_once(':') else {
            return;
        };
        let id = id.to_string();
        if source == "local" {
            let db = app::db();
            if let Some(mut n) = db.get_in::<Value>(keys::LOCAL_NOTIFICATIONS, &id)
                && let Some(map) = n.as_object_mut()
            {
                map.insert("isRead".into(), json!(true));
                let _ = db.put_in(keys::LOCAL_NOTIFICATIONS, &id, &n);
            }
            self.local = local_notifications();
            self.update_count(cx);
            cx.notify();
            return;
        }
        let mut was_unread = false;
        if let Some(n) = self.api.iter_mut().find(|n| id_of(n) == id)
            && let Some(map) = n.as_object_mut()
        {
            was_unread = map.get("isRead").and_then(Value::as_bool) != Some(true);
            map.insert("isRead".into(), json!(true));
        }
        if was_unread {
            self.api_unread_minus_one();
        }
        self.update_count(cx);
        let api = app::api();
        std::thread::spawn(move || {
            let _ = api.patch(
                &format!("/profile/notifications/{id}/read"),
                &json!({ "id": id }),
                Options::default(),
            );
        });
        cx.notify();
    }

    fn open(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(n) = self.find(key) else { return };
        if !is_read(&n) {
            self.mark_read(key, cx);
        }
        if key.starts_with("local:") {
            let url = text(&n, "url");
            if !url.is_empty() {
                cx.emit(NavEvent::Navigate(url));
            }
            return;
        }
        if text(&n, "type") == "CLOUD_GIFT_RECEIVED" && !var(&n, "giftId").is_empty() {
            // the cloud gift modal
            crate::cloud_gift::open_from_notification(&n, cx);
            return;
        }
        let destination = if text(&n, "type") == "LEADERBOARD_MISSING_PHOTO" {
            app::user_details().map(|u| format!("/profile/{}?edit=profile", text(&u, "id")))
        } else if leaderboard_text(&n).is_some() {
            Some(text(&n, "url")).filter(|url| !url.is_empty())
        } else {
            target(&n)
        };
        if let Some(destination) = destination {
            cx.emit(NavEvent::Navigate(destination));
        }
    }

    fn start_leave(&mut self, key: &str, now: Instant) {
        let anim = self.rows.entry(key.to_string()).or_insert_with(|| RowAnim {
            enter: Tween::new(1.0, 200.0, ease),
            leave: None,
            hover: Tween::new(0.0, 200.0, ease),
        });
        let mut leave = Tween::new(0.0, EXIT_DURATION_MS as f32, ease);
        leave.set(1.0, now);
        anim.leave = Some(leave);
    }

    /// Dismisses a notification (with the row's exit animation first).
    fn dismiss(&mut self, key: &str, cx: &mut Context<Self>) {
        self.start_leave(key, Instant::now());
        let key = key.to_string();
        cx.spawn(async move |page, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(EXIT_DURATION_MS))
                .await;
            let _ = page.update(cx, |page, cx| page.finish_dismiss(&key, cx));
        })
        .detach();
        cx.notify();
    }

    fn finish_dismiss(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some((source, id)) = key.split_once(':') else {
            return;
        };
        let id = id.to_string();
        self.rows.remove(key);
        if source == "local" {
            let _ = app::db().delete_in(keys::LOCAL_NOTIFICATIONS, &id);
            self.local = local_notifications();
            self.update_count(cx);
            cx.notify();
            return;
        }
        if self.api.iter().any(|n| id_of(n) == id && !is_read(n)) {
            self.api_unread_minus_one();
        }
        self.api.retain(|n| id_of(n) != id);
        self.update_count(cx);
        let api = app::api();
        ui_thread::spawn(
            "dismiss-notification",
            move || {
                api.delete(&format!("/profile/notifications/{id}"), Options::default())
                    .map_err(|error| {
                        log::error!(target: "renderer", "Failed to dismiss a notification: {error}")
                    })
                    .is_ok()
            },
            |ok, cx| {
                if !ok {
                    toast::error(tr("notifications_page.failed_to_dismiss"), cx);
                }
            },
        );
        cx.notify();
    }

    /// The item's Accept / Refuse of a friend request.
    fn friend_request(&mut self, key: &str, state: &'static str, cx: &mut Context<Self>) {
        let Some(n) = self.find(key) else { return };
        let sender = var(&n, "senderId");
        if sender.is_empty() {
            return;
        }
        let api = app::api();
        let key = key.to_string();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "friend-request",
            move || {
                api.patch(
                    &format!("/profile/friend-requests/{sender}"),
                    &json!({ "requestState": state }),
                    Options::default(),
                )
                .is_ok()
            },
            move |ok, cx| {
                if ok {
                    crate::services::realtime::on_friend_action(state, cx);
                    toast::success(
                        tr(if state == "ACCEPTED" {
                            "notifications_page.friend_request_accepted"
                        } else {
                            "notifications_page.friend_request_refused"
                        }),
                        cx,
                    );
                    let _ = weak.update(cx, |page, cx| page.dismiss(&key, cx));
                }
            },
        );
    }

    fn mark_all_read(&mut self, cx: &mut Context<Self>) {
        let db = app::db();
        for (id, mut n) in db
            .entries::<Value>(keys::LOCAL_NOTIFICATIONS)
            .unwrap_or_default()
        {
            if let Some(map) = n.as_object_mut() {
                map.insert("isRead".into(), json!(true));
                let _ = db.put_in(keys::LOCAL_NOTIFICATIONS, &id, &n);
            }
        }
        self.local = local_notifications();
        let signed_in = app::api().is_logged_in();
        if signed_in {
            for n in self.api.iter_mut() {
                if let Some(map) = n.as_object_mut() {
                    map.insert("isRead".into(), json!(true));
                }
            }
            crate::services::notifications::set_api_unread(0);
        }
        self.update_count(cx);
        cx.notify();
        if !signed_in {
            toast::success(tr("notifications_page.marked_all_as_read"), cx);
            return;
        }
        let api = app::api();
        ui_thread::spawn(
            "mark-all-read",
            move || {
                api.patch(
                    "/profile/notifications/all/read",
                    &Value::Null,
                    Options::default(),
                )
                .map_err(|error| {
                    log::error!(target: "renderer", "Failed to mark notifications as read: {error}")
                })
                .is_ok()
            },
            |ok, cx| {
                if ok {
                    toast::success(tr("notifications_page.marked_all_as_read"), cx);
                } else {
                    toast::error(tr("notifications_page.failed_to_mark_as_read"), cx);
                }
            },
        );
    }

    /// Rows leave one by one (70ms apart), then everything goes.
    fn clear_all(&mut self, cx: &mut Context<Self>) {
        let list = self.merged();
        if self.clearing || list.is_empty() {
            return;
        }
        self.clearing = true;
        let total = list.len() as u64;
        for (index, (key, _)) in list.into_iter().enumerate() {
            cx.spawn(async move |page, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(index as u64 * STAGGER_DELAY_MS))
                    .await;
                let _ = page.update(cx, |page, cx| {
                    page.start_leave(&key, Instant::now());
                    cx.notify();
                });
            })
            .detach();
        }
        let done =
            Duration::from_millis(total.saturating_sub(1) * STAGGER_DELAY_MS + EXIT_DURATION_MS);
        cx.spawn(async move |page, cx| {
            cx.background_executor().timer(done).await;
            let _ = page.update(cx, |page, cx| {
                let db = app::db();
                for (id, _) in db
                    .entries::<Value>(keys::LOCAL_NOTIFICATIONS)
                    .unwrap_or_default()
                {
                    let _ = db.delete_in(keys::LOCAL_NOTIFICATIONS, &id);
                }
                page.local.clear();
                page.api.clear();
                page.rows.clear();
                page.has_more = false;
                page.skip = 0;
                crate::services::notifications::set_api_unread(0);
                page.update_count(cx);
                let api = app::api();
                let signed_in = api.is_logged_in();
                let weak = cx.entity().downgrade();
                ui_thread::spawn(
                    "clear-notifications",
                    move || {
                        !signed_in
                            || api
                                .delete("/profile/notifications/all", Options::default())
                                .map_err(|error| {
                                    log::error!(target: "renderer", "Failed to clear notifications: {error}")
                                })
                                .is_ok()
                    },
                    move |ok, cx| {
                        let _ = weak.update(cx, |page, cx| {
                            page.clearing = false;
                            cx.notify();
                        });
                        if ok {
                            toast::success(tr("notifications_page.cleared_all"), cx);
                        } else {
                            toast::error(tr("notifications_page.failed_to_clear"), cx);
                        }
                    },
                );
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn picture(&mut self, url: &str, cx: &mut Context<Self>) -> Option<Arc<RenderImage>> {
        if url.is_empty() {
            return None;
        }
        if let Some((drawn, image)) = self.images.get_mut(url) {
            *drawn = self.visit;
            return image.clone();
        }
        self.images.insert(url.to_string(), (self.visit, None));
        let weak = cx.entity().downgrade();
        let key = url.to_string();
        crate::images::load_max_width(
            url.to_string(),
            (48.0 * app::scale()).ceil() as u32,
            move |image, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if let Some((_, slot)) = page.images.get_mut(&key) {
                        *slot = Some(image);
                        cx.notify();
                    }
                });
            },
        );
        None
    }

    /// A leaderboard notification's picture: the game's icon, else its
    /// cover, once its assets answered.
    fn game_picture(
        &mut self,
        game: &crate::components::leaderboard_notification::Game,
        cx: &mut Context<Self>,
    ) -> Option<Arc<RenderImage>> {
        let key = format!("{}:{}", game.shop, game.object_id);
        match self.game_pictures.get(&key) {
            Some(Some(url)) => {
                let url = url.clone();
                return self.picture(&url, cx);
            }
            Some(None) => return None,
            None => {}
        }
        self.game_pictures.insert(key.clone(), None);
        let weak = cx.entity().downgrade();
        crate::components::leaderboard_notification::load_assets(game, move |assets, cx| {
            let url = assets.and_then(|a| {
                crate::components::leaderboard_notification::nullish(
                    &a,
                    &["iconUrl", "coverImageUrl"],
                )
            });
            if url.is_some() {
                let _ = weak.update(cx, |page, cx| {
                    page.game_pictures.insert(key, url);
                    cx.notify();
                });
            }
        });
        None
    }

    fn row(&mut self, key: String, n: &Value, now: Instant, cx: &mut Context<Self>) -> AnyElement {
        let local = key.starts_with("local:");
        // the leaderboard rows' picture and chip
        let lb_info = if local {
            None
        } else {
            crate::components::leaderboard_notification::Info::parse(n)
        };
        let lb_game_picture = lb_info
            .as_ref()
            .and_then(|info| info.game.as_ref())
            .and_then(|game| self.game_picture(game, cx));
        let picture = self.picture(&text(n, "pictureUrl"), cx);
        let kind = text(n, "type");
        let (title, description, glyph, amber, _chip, friend_request, unread) = if local {
            let glyph = match kind.as_str() {
                "EXTRACTION_COMPLETE" => "package",
                "UPDATE_AVAILABLE" | "SCAN_GAMES_COMPLETE" => "sync",
                "ACHIEVEMENT_UNLOCKED" => "trophy",
                _ => "download",
            };
            (
                text(n, "title"),
                text(n, "description"),
                glyph,
                false,
                String::new(),
                false,
                !is_read(n),
            )
        } else {
            let friend_request = kind == "FRIEND_REQUEST_RECEIVED";
            let (title, description, glyph, amber, chip) = match leaderboard_text(n) {
                Some((t, d, chip)) => (t, d, "trophy", false, chip),
                None => {
                    let (t, d, g, a) = api_content(n, &self.badges);
                    (t, d, g, a, String::new())
                }
            };
            (
                title,
                description,
                glyph,
                amber,
                chip,
                friend_request,
                !is_read(n) || friend_request,
            )
        };
        let badge = kind == "BADGE_RECEIVED";
        let dismissable = !friend_request;
        let hovered = self.hovered.as_deref() == Some(key.as_str());
        let anim = self.rows.entry(key.clone()).or_insert_with(|| {
            let mut enter = Tween::new(0.0, 200.0, ease);
            enter.set(1.0, now);
            RowAnim {
                enter,
                leave: None,
                hover: Tween::new(0.0, 200.0, ease),
            }
        });
        anim.hover.set(if hovered { 1.0 } else { 0.0 }, now);
        let enter = anim.enter.value(now);
        let leave = anim.leave.as_ref().map(|t| t.value(now)).unwrap_or(0.0);
        let hover = anim.hover.value(now);
        let base = if unread { 1.0 } else { 0.4 + 0.2 * hover };
        let opacity = base * enter * (1.0 - leave);
        let shift = if leave > 0.0 {
            80.0 * leave
        } else {
            -20.0 * (1.0 - enter)
        };
        use crate::custom_theme::{apply, slot};
        // button.notification-item {--unread}
        let item_slot = if unread {
            slot::NOTIFICATION_ITEM_UNREAD
        } else {
            slot::NOTIFICATION_ITEM
        };
        // div.notification-item__picture
        let picture_box = div()
            .size(px(48.))
            .flex_none()
            .rounded(px(8.))
            .bg(hex(theme::BACKGROUND))
            .overflow_hidden()
            .map(|d| {
                apply::boxed(
                    apply::surface(d, slot::NOTIFICATION_ITEM_PICTURE, 8.),
                    slot::NOTIFICATION_ITEM_PICTURE,
                    apply::BoxProps::SIZE,
                )
            })
            .flex()
            .items_center()
            .justify_center()
            .map(|d| match (&lb_info, picture) {
                // the leaderboard picture: the camera (a missing
                // photo), the game's picture (cover), else the metric's icon
                (Some(info), _) => {
                    if info.missing_photo {
                        d.child(
                            svg()
                                .path(icon("device-camera-24"))
                                .size(px(24.))
                                .text_color(hex(theme::MUTED)),
                        )
                    } else if let Some(image) = lb_game_picture.clone() {
                        d.child(crate::components::cover::cover_rounded(image, 8.))
                    } else {
                        d.child(
                            svg()
                                .path(crate::pages::leaderboards::metric_icon(&info.metric))
                                .size(px(24.))
                                .text_color(hex(theme::MUTED)),
                        )
                    }
                }
                (None, picture) => match picture {
                    Some(image) if badge => d.child(img(image).size(px(32.))),
                    // image-fit: cover, the 8px corners on the image itself
                    Some(image) => d.child(crate::components::cover::cover_rounded(image, 8.)),
                    None if glyph == "ra" => d.child(
                        img(SharedString::from("icons/retroachievements.png")).size(px(32.)),
                    ),
                    None => {
                        let file = match glyph {
                            "download" => "download-24",
                            "package" => "package-24",
                            "sync" => "sync-24",
                            "trophy" => "trophy-24",
                            "star" => "star-fill-24",
                            "thumbsup" => "thumbsup-24",
                            "comment" => "comment-discussion-24",
                            "gift" => "gift-24",
                            "heart" => "heart-fill-24",
                            _ => "person-24",
                        };
                        d.child(svg().path(icon(file)).size(px(24.)).text_color(if amber {
                            hex(0xf5a623)
                        } else {
                            hex(theme::MUTED)
                        }))
                    }
                },
            });
        let content =
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .justify_center()
                .gap(px(4.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(hex(theme::MUTED))
                                .map(|d| apply::text(d, slot::NOTIFICATION_ITEM_TITLE))
                                .child(title),
                        )
                        // the rank chip: green up, red down
                        .children(lb_info.as_ref().and_then(
                            crate::components::leaderboard_notification::icon::rank_chip,
                        )),
                )
                .when(!description.is_empty(), |d| {
                    d.child(
                        div()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::BODY))
                            .map(|d| apply::text(d, slot::NOTIFICATION_ITEM_DESCRIPTION))
                            .child(description),
                    )
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .child(
                            svg().path(icon("clock-12")).size(px(12.)).text_color(
                                apply::icon_color(slot::NOTIFICATION_ITEM_TIME)
                                    .unwrap_or(hex(theme::SUBTLE)),
                            ),
                        )
                        .child(
                            div()
                                .text_size(px(theme::SMALL_SIZE))
                                .text_color(hex(theme::SUBTLE))
                                .map(|d| apply::text(d, slot::NOTIFICATION_ITEM_TIME))
                                .child(time_label(n)),
                        ),
                );
        let open_key = key.clone();
        let hover_key = key.clone();
        let dismiss_key = key.clone();
        let accept_key = key.clone();
        let refuse_key = key.clone();
        div()
            .id(SharedString::from(format!("notification-{key}")))
            .relative()
            .min_h(px(48. + 34.))
            .rounded(px(8.))
            .border_1()
            .border_color(theme::border())
            // :hover's white .03 background applies to unread items too
            // (--unread only keeps their opacity at 1)
            .bg(if hovered {
                hex(0x141414)
            } else {
                hex(theme::DARK_BACKGROUND)
            })
            .map(|d| apply::surface(d, item_slot, 8.))
            // the hover is tracked by hand (the row's opacity follows it)
            .when(hovered, |d| apply::hovered(d, item_slot))
            .when(opacity < 0.999, |d| d.opacity(opacity.max(0.0)))
            .cursor_pointer()
            .on_hover(
                cx.listener(move |page: &mut NotificationsPage, over: &bool, _, cx| {
                    if *over {
                        page.hovered = Some(hover_key.clone());
                    } else if page.hovered.as_deref() == Some(hover_key.as_str()) {
                        page.hovered = None;
                    }
                    cx.notify();
                }),
            )
            .on_click(
                cx.listener(move |page: &mut NotificationsPage, _, _, cx| page.open(&open_key, cx)),
            )
            .when(unread, |d| {
                d.child(
                    div()
                        .absolute()
                        .left(px(-1. + shift))
                        .top(px(-1.))
                        .bottom(px(-1.))
                        .w(px(3.))
                        .rounded_tl(px(8.))
                        .rounded_bl(px(8.))
                        .bg(hex(0x16b195)),
                )
            })
            .child(
                div()
                    .relative()
                    .left(px(shift))
                    .p(px(16.))
                    .pl(px(if unread { 18. } else { 16. }))
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .child(picture_box)
                    .child(content)
                    .when(friend_request, |d| {
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    button(
                                        SharedString::from(format!("accept-{key}")),
                                        ButtonTheme::Primary,
                                    )
                                    .label(tr("notifications_page.accept"))
                                    .on_click(cx.listener(
                                        move |page: &mut NotificationsPage, _, _, cx| {
                                            cx.stop_propagation();
                                            page.friend_request(&accept_key, "ACCEPTED", cx)
                                        },
                                    )),
                                )
                                .child(
                                    button(
                                        SharedString::from(format!("refuse-{key}")),
                                        ButtonTheme::Outline,
                                    )
                                    .label(tr("notifications_page.refuse"))
                                    .on_click(cx.listener(
                                        move |page: &mut NotificationsPage, _, _, cx| {
                                            cx.stop_propagation();
                                            page.friend_request(&refuse_key, "REFUSED", cx)
                                        },
                                    )),
                                ),
                        )
                    }),
            )
            .when(dismissable, |d| {
                d.child(crate::components::title_tip::title(
                    div()
                        .id(SharedString::from(format!("dismiss-{key}")))
                        .absolute()
                        .top(px(3.))
                        .right(px(3. - shift))
                        .size(px(24.))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .opacity(0.5)
                        .bg(white(0.0))
                        // button.notification-item__dismiss
                        .map(|d| apply::surface(d, slot::NOTIFICATION_ITEM_DISMISS, 12.))
                        .transitions(|t| {
                            apply::eased(
                                t.opacity(gpui::millis(200).with_easing(ease))
                                    .bg(gpui::millis(200).with_easing(ease)),
                                slot::NOTIFICATION_ITEM_DISMISS,
                            )
                        })
                        .hover(|s| {
                            apply::hover(
                                s.opacity(1.0).bg(white(0.1)),
                                slot::NOTIFICATION_ITEM_DISMISS,
                            )
                        })
                        .on_click(cx.listener(move |page: &mut NotificationsPage, _, _, cx| {
                            cx.stop_propagation();
                            page.dismiss(&dismiss_key, cx)
                        }))
                        .child(
                            svg().path(icon("x")).size(px(16.)).text_color(
                                apply::icon_color(slot::NOTIFICATION_ITEM_DISMISS)
                                    .unwrap_or(hex(theme::BODY)),
                            ),
                        ),
                    tr("notifications_page.dismiss"),
                ))
            })
            .into_any_element()
    }

    fn running(&self, now: Instant) -> bool {
        self.underline_x.running(now)
            || self.underline_w.running(now)
            || self.switch.running(now)
            || self.rows.values().any(|r| {
                r.enter.running(now)
                    || r.hover.running(now)
                    || r.leave.as_ref().is_some_and(|l| l.running(now))
            })
    }
}

impl Render for NotificationsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let list = self.merged();
        let unread = self
            .api
            .iter()
            .filter(|n| visible(n) && !is_read(n))
            .count()
            + self.local.iter().filter(|n| !is_read(n)).count();
        let has_api_unread = self.api.iter().any(|n| !is_read(n));
        let mark_all_disabled = self.clearing || (list.is_empty() && !has_api_unread);
        // the underline follows the active tab
        let (all_w, unread_w) = self.tab_widths.get();
        let (ux, uw) = if self.filter == "all" {
            (0.0, all_w)
        } else {
            (all_w + 8.0, unread_w)
        };
        if self.underline_w.target() == 0.0 && uw > 0.0 {
            self.underline_x.jump(ux);
            self.underline_w.jump(uw);
        } else {
            self.underline_x.set(ux, now);
            self.underline_w.set(uw, now);
        }
        let rows: Vec<AnyElement> = list
            .iter()
            .map(|(key, n)| self.row(key.clone(), n, now, cx))
            .collect();
        let live: HashSet<&str> = list.iter().map(|(k, _)| k.as_str()).collect();
        self.rows.retain(|k, _| live.contains(k.as_str()));
        if self.running(now) {
            window.request_animation_frame();
            crate::shell::animating();
        }
        let tab = |id: &'static str,
                   label: SharedString,
                   active: bool,
                   count: usize,
                   cx: &mut Context<Self>| {
            use crate::custom_theme::{apply, slot};
            // button.notifications__tab {--active}
            let tab_slot = if active {
                slot::NOTIFICATIONS_TAB_ACTIVE
            } else {
                slot::NOTIFICATIONS_TAB
            };
            div()
                .id(id)
                .group(id)
                .px(px(16.))
                .py(px(8.))
                .flex()
                .items_center()
                .gap(px(4.))
                .cursor_pointer()
                .map(|d| {
                    apply::boxed(
                        apply::surface(d, tab_slot, 0.),
                        tab_slot,
                        apply::BoxProps::INNER,
                    )
                })
                .on_click(cx.listener(move |page: &mut NotificationsPage, _, _, cx| {
                    page.set_filter(if id == "tab-all" { "all" } else { "unread" }, cx)
                }))
                .child(
                    div()
                        .id(SharedString::from(format!("{id}-label")))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if active {
                            hex(theme::MUTED)
                        } else {
                            hex(theme::SUBTLE)
                        })
                        .map(|d| apply::text(d, tab_slot))
                        .transitions(move |t| {
                            apply::eased(
                                t.text_color(gpui::millis(200).with_easing(ease)),
                                tab_slot,
                            )
                        })
                        .when(!active, |d| {
                            d.group_hover(id, move |s| {
                                apply::hover(s.text_color(hex(theme::BODY)), tab_slot)
                            })
                        })
                        .child(label),
                )
                .when(count > 0, |d| {
                    d.child(
                        div()
                            .h(px(20.))
                            .min_w(px(20.))
                            .px(px(4.))
                            .rounded(px(6.))
                            .bg(white(0.15))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(theme::TINY_SIZE))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(hex(theme::MUTED))
                            // span.notifications__tab-badge
                            .map(|d| {
                                apply::text(
                                    apply::surface(d, slot::NOTIFICATIONS_TAB_BADGE, 6.),
                                    slot::NOTIFICATIONS_TAB_BADGE,
                                )
                            })
                            .child(count.to_string()),
                    )
                })
        };
        let widths = self.tab_widths.clone();
        let widths2 = self.tab_widths.clone();
        let tabs = div()
            .flex_1()
            .relative()
            .h(px(40.))
            .border_b_1()
            .border_color(theme::border())
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                tab(
                    "tab-all",
                    tr("notifications_page.filter_all"),
                    self.filter == "all",
                    0,
                    cx,
                )
                .child(
                    canvas(
                        move |b, _, _| widths.set((f32::from(b.size.width), widths.get().1)),
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                )
                .relative(),
            )
            .child(
                tab(
                    "tab-unread",
                    tr("notifications_page.filter_unread"),
                    self.filter == "unread",
                    unread,
                    cx,
                )
                .child(
                    canvas(
                        move |b, _, _| widths2.set((widths2.get().0, f32::from(b.size.width))),
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                )
                .relative(),
            )
            .child(
                div()
                    .absolute()
                    .bottom(px(-1.))
                    .left(px(self.underline_x.value(now)))
                    .w(px(self.underline_w.value(now).max(0.0)))
                    .h(px(2.))
                    .bg(hex(theme::MUTED))
                    // div.notifications__tab-underline
                    .map(|d| {
                        let slot = crate::custom_theme::slot::NOTIFICATIONS_TAB_UNDERLINE;
                        crate::custom_theme::apply::boxed(
                            crate::custom_theme::apply::surface(d, slot, 0.),
                            slot,
                            crate::custom_theme::apply::BoxProps {
                                height: true,
                                ..Default::default()
                            },
                        )
                    }),
            );
        let header = div()
            .flex()
            .items_center()
            .gap(px(16.))
            .child(tabs)
            .child(
                button("mark-all-read", ButtonTheme::Outline)
                    .disabled(mark_all_disabled)
                    .label(tr("notifications_page.mark_all_as_read"))
                    .on_click(
                        cx.listener(|page: &mut NotificationsPage, _, _, cx| {
                            page.mark_all_read(cx)
                        }),
                    ),
            )
            .child(
                button("clear-all", ButtonTheme::Danger)
                    .disabled(self.clearing || list.is_empty())
                    .label(tr("notifications_page.clear_all"))
                    .on_click(
                        cx.listener(|page: &mut NotificationsPage, _, _, cx| page.clear_all(cx)),
                    ),
            );
        let viewport_h = self.scroll.viewport_height().max(400.0);
        let body: AnyElement =
            if self.first_load && self.loading {
                div()
                    .h(px((viewport_h - 200.0).max(200.0)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(hex(theme::BODY))
                    .child(tr("notifications_page.loading"))
                    .into_any_element()
            } else if rows.is_empty() && !self.clearing {
                div()
                    .min_h(px(viewport_h - 200.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .mb(px(16.))
                            .size(px(60.))
                            .rounded_full()
                            .bg(white(0.06))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                svg()
                                    .path(icon("bell-24"))
                                    .size(px(24.))
                                    .text_color(hex(theme::MUTED)),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(21.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(theme::BODY))
                            .child(tr("notifications_page.empty_title")),
                    )
                    .child(div().text_color(hex(theme::BODY)).child(
                        if self.list_filter == "unread" {
                            tr("notifications_page.empty_filter_description")
                        } else {
                            tr("notifications_page.empty_description")
                        },
                    ))
                    .into_any_element()
            } else {
                div()
                    .pb(px(24.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .children(rows)
                    .into_any_element()
            };
        // the switch: out to +10px fading, then in from -10px
        let s = self.switch.value(now);
        let switch_x = if self.switching_in {
            -10.0 * s
        } else {
            10.0 * s
        };
        let switched = div()
            .ml(px(switch_x))
            .when(s > 0.001, |d| d.opacity(1.0 - s))
            .child(body);
        let more = (self.has_more && !self.clearing).then(|| {
            div().pt(px(16.)).pb(px(24.)).flex().justify_center().child(
                button("load-more", ButtonTheme::Outline)
                    .disabled(self.loading)
                    .label(if self.loading {
                        tr("notifications_page.loading")
                    } else {
                        tr("notifications_page.load_more")
                    })
                    .on_click(cx.listener(|page: &mut NotificationsPage, _, _, cx| {
                        if page.has_more && !page.loading {
                            let skip = page.skip;
                            page.fetch_api(skip, true, cx);
                        }
                    })),
            )
        });
        let column = div().w_full().flex().justify_center().child(
            div()
                .w_full()
                .max_w(px(752.))
                .mx(px(24.))
                .py(px(24.))
                .flex()
                .flex_col()
                .gap(px(16.))
                // div.notifications
                .map(|d| {
                    let slot = crate::custom_theme::slot::NOTIFICATIONS;
                    crate::custom_theme::apply::boxed(
                        crate::custom_theme::apply::surface(d, slot, 0.),
                        slot,
                        crate::custom_theme::apply::BoxProps::INNER,
                    )
                })
                .child(header)
                .child(switched)
                .children(more),
        );
        let content = self.scroll.render(now, window, column);
        div()
            .id("notifications-page")
            .size_full()
            .on_scroll_wheel(cx.listener(
                |page: &mut NotificationsPage, ev: &ScrollWheelEvent, _, cx| {
                    if page.scroll.wheel(ev) {
                        cx.notify();
                    }
                },
            ))
            .child(content)
    }
}
