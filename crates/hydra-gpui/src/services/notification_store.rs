//! The notifications' reads and writes, for the desktop page and Big
//! Picture: the account's (the API) and this device's (the database).
//! The API calls block: run them on a worker.
//!
//! `HYDRA_BP_DEV_OPEN=notifications-<all|slow|failed|more|morefail|refuse|off|requests|empty>`
//! (test mode only) puts made-up notifications in their place: no request
//! is sent and the database is not touched.

use hydra_core::api::Options;
use hydra_core::local_notifications;
use serde_json::{Value, json};

use crate::app;

mod samples;

pub use samples::{feature as sampled_feature, on as sampled};

pub const PAGE_SIZE: usize = 20;
/// The most the API answers at once.
const MAX_TAKE: usize = 100;

/// What went wrong is in the log.
pub struct Failed;

pub struct Page {
    pub rows: Vec<Value>,
    pub has_more: bool,
}

impl Page {
    fn from_response(response: &Value) -> Self {
        Page {
            rows: response
                .get("notifications")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default(),
            has_more: response
                .pointer("/pagination/hasMore")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        }
    }
}

pub fn signed_in() -> bool {
    sampled() || app::api().is_logged_in()
}

/// The account's notifications after the first `skip`; `filter` is `all` or
/// `unread`.
pub fn fetch(filter: &str, take: usize, skip: usize) -> Result<Page, Failed> {
    if sampled() {
        return samples::fetch(take, skip);
    }
    let mut page = Page {
        rows: Vec::new(),
        has_more: true,
    };
    while page.has_more && page.rows.len() < take {
        let wanted = (take - page.rows.len()).min(MAX_TAKE);
        let response = app::api()
            .get(
                "/profile/notifications",
                &[
                    ("filter", filter.to_string()),
                    ("take", wanted.to_string()),
                    ("skip", (skip + page.rows.len()).to_string()),
                ],
                Options::default(),
            )
            .map_err(failed("fetch API notifications"))?;
        let next = Page::from_response(&response);
        page.has_more = next.has_more && !next.rows.is_empty();
        page.rows.extend(next.rows);
    }
    Ok(page)
}

pub fn fetch_unread_count() -> Option<u32> {
    if sampled() {
        return Some(samples::unread_count());
    }
    app::api()
        .get("/profile/notifications/count", &[], Options::default())
        .ok()
        .and_then(|v| v.get("count").and_then(Value::as_u64))
        .map(|count| count as u32)
}

/// The badges' names and descriptions, for the badge notifications.
pub fn fetch_badges(language: &str) -> Vec<Value> {
    if sampled() {
        return Vec::new();
    }
    let locale = language.split('-').next().unwrap_or("en").to_string();
    app::api()
        .get("/badges", &[("locale", locale)], Options::public())
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
}

pub fn read(id: &str) -> Result<(), Failed> {
    if sampled() {
        return samples::read(Some(id));
    }
    app::api()
        .patch(
            &format!("/profile/notifications/{id}/read"),
            &json!({ "id": id }),
            Options::default(),
        )
        .map(drop)
        .map_err(failed("mark a notification as read"))
}

pub fn read_all() -> Result<(), Failed> {
    if sampled() {
        return samples::read(None);
    }
    app::api()
        .patch(
            "/profile/notifications/all/read",
            &Value::Null,
            Options::default(),
        )
        .map(drop)
        .map_err(failed("mark notifications as read"))
}

pub fn dismiss(id: &str) -> Result<(), Failed> {
    if sampled() {
        return samples::delete(Some(id));
    }
    app::api()
        .delete(&format!("/profile/notifications/{id}"), Options::default())
        .map(drop)
        .map_err(failed("dismiss a notification"))
}

/// Deletes all but the friend requests, which stay until they are answered.
pub fn clear() -> Result<(), Failed> {
    if sampled() {
        return samples::delete(None);
    }
    app::api()
        .delete("/profile/notifications/all", Options::default())
        .map(drop)
        .map_err(failed("clear notifications"))
}

/// Answers a friend request: `state` is `ACCEPTED` or `REFUSED`.
pub fn answer_friend_request(sender: &str, state: &str) -> Result<(), Failed> {
    if sampled() {
        return samples::answer(sender);
    }
    app::api()
        .patch(
            &format!("/profile/friend-requests/{sender}"),
            &json!({ "requestState": state }),
            Options::default(),
        )
        .map(drop)
        .map_err(failed("answer a friend request"))
}

fn failed(what: &'static str) -> impl Fn(hydra_core::api::ApiError) -> Failed {
    move |error| {
        log::error!(target: "renderer", "Failed to {what}: {error}");
        Failed
    }
}

/// This device's own notifications, newest first.
pub fn local() -> Vec<Value> {
    if sampled() {
        return samples::local();
    }
    local_notifications::notifications(&app::db())
}

pub fn read_local(id: &str) {
    if sampled() {
        return samples::read_local(Some(id));
    }
    if let Err(error) = local_notifications::mark_as_read(&app::db(), id) {
        log::error!("Failed to mark a local notification as read: {error}");
    }
}

pub fn read_all_local() {
    if sampled() {
        return samples::read_local(None);
    }
    if let Err(error) = local_notifications::mark_all_as_read(&app::db()) {
        log::error!("Failed to mark the local notifications as read: {error}");
    }
}

pub fn dismiss_local(id: &str) {
    if sampled() {
        return samples::delete_local(id);
    }
    if let Err(error) = local_notifications::delete(&app::db(), id) {
        log::error!("Failed to dismiss a local notification: {error}");
    }
}
