use std::sync::atomic::{AtomicBool, Ordering};

use gpui::App;
use hydra_core::api::Options;
use hydra_db::keys;
use serde_json::Value;

use crate::pages::notifications_data::var;
use crate::{app, ui_thread};

const FETCH_TAKE: &str = "20";
const FRESH_MS: i64 = 60 * 60 * 1000;
const MAX_SHOWN_KEYS: usize = 100;
const FEATURES_TIMEOUT_SECS: u64 = 10;

/// One run at a time; a request during a run runs again after it.
static RUNNING: AtomicBool = AtomicBool::new(false);
static AGAIN: AtomicBool = AtomicBool::new(false);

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

/// Publish the new leaderboard notifications (signed in only).
pub fn publish(_cx: &mut App) {
    if !app::api().is_logged_in() {
        return;
    }
    if RUNNING.swap(true, Ordering::SeqCst) {
        AGAIN.store(true, Ordering::SeqCst);
        return;
    }
    let api = app::api();
    let db = app::db();
    let session = crate::notices::account_session();
    ui_thread::spawn(
        "leaderboard-notifications",
        move || -> Vec<Value> {
            let features = hydra_store::http_client()
                .get(format!(
                    "{}/features",
                    hydra_core::config::api_url().trim_end_matches('/')
                ))
                .timeout(std::time::Duration::from_secs(FEATURES_TIMEOUT_SECS))
                .send()
                .ok()
                .and_then(|r| r.json::<Vec<String>>().ok());
            if !features.is_some_and(|f| f.iter().any(|n| n == "GLOBAL_LEADERBOARDS")) {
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
        move |mut notifications, cx| {
            if crate::notices::account_session() != session {
                notifications.clear();
            }
            let focused = crate::shell::main_window_active(cx);
            for notification in &notifications {
                crate::components::leaderboard_notification::push(notification, focused, cx);
            }
            let published: Vec<String> = notifications.iter().map(shown_key).collect();
            let db = app::db();
            std::thread::spawn(move || {
                if !published.is_empty() {
                    let mut shown: Vec<String> = db
                        .get(keys::LEADERBOARD_NOTIFICATIONS_SHOWN)
                        .unwrap_or_default();
                    shown.extend(published);
                    let start = shown.len().saturating_sub(MAX_SHOWN_KEYS);
                    let _ = db.put(
                        keys::LEADERBOARD_NOTIFICATIONS_SHOWN,
                        &shown[start..].to_vec(),
                    );
                }
                RUNNING.store(false, Ordering::SeqCst);
                if AGAIN.swap(false, Ordering::SeqCst) {
                    ui_thread::invoke(publish);
                }
            });
        },
    );
}
