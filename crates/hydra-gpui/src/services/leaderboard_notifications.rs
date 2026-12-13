//! Leaderboard notifications: after a realtime "notification" event and a
//! reconnect, with GLOBAL_LEADERBOARDS on (the flags this session loaded;
//! GET /features only when they never loaded), the unread
//! notifications (take 20) that are leaderboard ones asking for a push,
//! under an hour old and not shown before (the last 100 keys,
//! `id:createdAt`, in leaderboardNotificationsShown) go out: a drop with
//! leaderboardDropNotificationsEnabled off is only marked shown; otherwise
//! the OS notification (the game's icon, else its cover, else the tray icon)
//! whose click focuses the main window on the notification's target, then
//! it is marked shown.
//!
//! While the main window is focused they go to the in-app layer instead
//! (the toast or slam of `components::leaderboard_notification`) and are
//! marked shown.

use std::sync::atomic::{AtomicBool, Ordering};

use gpui::App;
use hydra_core::api::Options;
use hydra_db::keys;
use serde_json::Value;

use crate::pages::notifications_data::{leaderboard_text, var};
use crate::{app, ui_thread};

const FETCH_TAKE: &str = "20";
const FRESH_MS: i64 = 60 * 60 * 1000;
const MAX_SHOWN_KEYS: usize = 100;
const FEATURES_TIMEOUT_SECS: u64 = 10;

/// One run at a time; a request during a run runs again after it.
static RUNNING: AtomicBool = AtomicBool::new(false);
static AGAIN: AtomicBool = AtomicBool::new(false);

/// One notification to publish.
#[derive(Clone, Debug, PartialEq)]
struct Item {
    key: String,
    title: String,
    body: String,
    /// direction "down" (a rank change)
    drop: bool,
    /// the missing-photo kind (its target is the profile editor)
    missing_photo: bool,
    url: Option<String>,
    /// (shop, objectId) of a game board
    game: Option<(String, String)>,
}

fn text(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// `id:createdAt`
fn shown_key(n: &Value) -> String {
    format!("{}:{}", text(n, "id"), text(n, "createdAt"))
}

/// A leaderboard notification: a leaderboard type, a metric and a positive
/// rank.
fn parses(n: &Value) -> bool {
    let kind = text(n, "type");
    let rank_kind = kind == "LEADERBOARD_RANK_CHANGED";
    if !rank_kind && kind != "LEADERBOARD_MISSING_PHOTO" {
        return false;
    }
    let rank = var(
        n,
        if rank_kind {
            "newRank"
        } else {
            "missingPhotoRank"
        },
    );
    !var(n, "metric").is_empty() && rank.parse::<i64>().is_ok_and(|r| r > 0)
}

/// The notifications to publish, in order: parsed, asking for a push, not
/// shown, under an hour old.
fn fresh(notifications: &[Value], shown: &[String], now_ms: i64) -> Vec<Value> {
    notifications
        .iter()
        .filter(|n| {
            if !parses(n) {
                return false;
            }
            let push = n
                .get("variables")
                .and_then(|v| v.get("push"))
                .is_some_and(|p| p == &Value::Bool(true) || p.as_str() == Some("true"));
            if !push || shown.contains(&shown_key(n)) {
                return false;
            }
            hydra_core::library::parse_iso_millis(&text(n, "createdAt"))
                .is_some_and(|created| now_ms - created <= FRESH_MS)
        })
        .cloned()
        .collect()
}

/// The notification with its text (the UI thread's translations).
fn item(n: &Value) -> Option<Item> {
    let (title, body, _) = leaderboard_text(n)?;
    let rank_kind = text(n, "type") == "LEADERBOARD_RANK_CHANGED";
    let (shop, object_id) = (var(n, "shop"), var(n, "objectId"));
    Some(Item {
        key: shown_key(n),
        title,
        body,
        drop: rank_kind && var(n, "direction") == "down",
        missing_photo: !rank_kind,
        url: n.get("url").and_then(Value::as_str).map(str::to_string),
        game: (var(n, "boardType") == "game" && !shop.is_empty() && !object_id.is_empty())
            .then_some((shop, object_id)),
    })
}

/// Where a click goes.
fn target(item: &Item, user_id: &str) -> Option<String> {
    if item.missing_photo && !user_id.is_empty() {
        return Some(format!("/profile/{user_id}?edit=profile"));
    }
    item.url.clone()
}

/// Publish the new leaderboard notifications (signed in only).
pub fn publish(_cx: &mut App) {
    if !app::api().is_logged_in() {
        return;
    }
    if RUNNING.swap(true, Ordering::SeqCst) {
        AGAIN.store(true, Ordering::SeqCst);
        return;
    }
    // the flags loaded at startup: refetching /features on every
    // notification event and reconnect multiplied a deploy's stampede
    let loaded = crate::services::features::loaded()
        .then(|| crate::services::features::enabled("GLOBAL_LEADERBOARDS"));
    let api = app::api();
    let db = app::db();
    ui_thread::spawn(
        "leaderboard-notifications",
        move || -> Vec<Value> {
            let enabled = loaded.unwrap_or_else(|| {
                hydra_store::http_client()
                    .get(format!(
                        "{}/features",
                        hydra_core::config::api_url().trim_end_matches('/')
                    ))
                    .timeout(std::time::Duration::from_secs(FEATURES_TIMEOUT_SECS))
                    .send()
                    .ok()
                    .and_then(|r| r.json::<Vec<String>>().ok())
                    .is_some_and(|f| f.iter().any(|n| n == "GLOBAL_LEADERBOARDS"))
            });
            if !enabled {
                return Vec::new();
            }
            let Ok(response) = api.get(
                "/profile/notifications",
                &[("filter", "unread".into()), ("take", FETCH_TAKE.into())],
                Options::default(),
            ) else {
                return Vec::new();
            };
            let notifications = response
                .get("notifications")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let shown: Vec<String> = db
                .get(keys::LEADERBOARD_NOTIFICATIONS_SHOWN)
                .unwrap_or_default();
            fresh(&notifications, &shown, app::now_ms())
        },
        |notifications, cx| {
            let items: Vec<(Value, Item)> = notifications
                .into_iter()
                .filter_map(|n| item(&n).map(|i| (n, i)))
                .collect();
            let drops_off = crate::services::prefs::get()
                .get("leaderboardDropNotificationsEnabled")
                .and_then(Value::as_bool)
                == Some(false);
            let db = app::db();
            let api = app::api();
            std::thread::spawn(move || {
                let mut shown: Vec<String> = db
                    .get(keys::LEADERBOARD_NOTIFICATIONS_SHOWN)
                    .unwrap_or_default();
                let mut mark = |key: &str| {
                    shown.push(key.to_string());
                    let start = shown.len().saturating_sub(MAX_SHOWN_KEYS);
                    let _ = db.put(
                        keys::LEADERBOARD_NOTIFICATIONS_SHOWN,
                        &shown[start..].to_vec(),
                    );
                };
                for (notification, item) in items {
                    if item.drop && drops_off {
                        mark(&item.key);
                        continue;
                    }
                    // whether the main window is focused, asked per notification
                    let (tx, rx) = std::sync::mpsc::channel();
                    ui_thread::invoke(move |cx| {
                        let _ = tx.send(crate::shell::main_window_active(cx));
                    });
                    if rx.recv().unwrap_or(false) {
                        ui_thread::invoke(move |cx| {
                            crate::components::leaderboard_notification::push(&notification, cx)
                        });
                        mark(&item.key);
                        continue;
                    }
                    // the game's icon, else its cover
                    let picture = item.game.as_ref().and_then(|(shop, object_id)| {
                        let assets = crate::services::game_assets::get_game_assets(
                            &db, &api, shop, object_id, false,
                        )?;
                        let field = |k: &str| {
                            assets
                                .get(k)
                                .and_then(Value::as_str)
                                .filter(|s| !s.is_empty())
                                .map(str::to_string)
                        };
                        field("iconUrl").or_else(|| field("coverImageUrl"))
                    });
                    let icon = picture
                        .as_deref()
                        .and_then(super::notify::icon_for)
                        .or_else(super::notify::tray_icon);
                    let clicked = item.clone();
                    super::notify::show_clickable(
                        &item.title,
                        &item.body,
                        icon.as_deref(),
                        false,
                        move || {
                            let clicked = clicked.clone();
                            ui_thread::invoke(move |cx| {
                                let user_id = app::session(cx).read(cx).user_id.to_string();
                                if let Some(path) = target(&clicked, &user_id) {
                                    crate::shell::focus_main_and_navigate(path, cx);
                                }
                            });
                        },
                    );
                    mark(&item.key);
                }
                RUNNING.store(false, Ordering::SeqCst);
                if AGAIN.swap(false, Ordering::SeqCst) {
                    ui_thread::invoke(publish);
                }
            });
        },
    );
}
