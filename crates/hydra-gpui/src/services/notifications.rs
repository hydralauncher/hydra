//! The notification bell count: the API's unread count (GET
//! /profile/notifications/count) plus the unread local ones. The
//! Notifications page keeps it current while it is open.

use std::cell::Cell;

use gpui::App;

use super::notification_store as store;
use crate::pages::notifications_data::is_read;
use crate::{app, ui_thread};

thread_local! {
    static API_UNREAD: Cell<u32> = const { Cell::new(0) };
}

fn local_unread() -> u32 {
    store::local().iter().filter(|n| !is_read(n)).count() as u32
}

fn publish(count: u32, cx: &mut App) {
    app::session(cx).update(cx, |s, cx| {
        if s.unread_notifications != count {
            s.unread_notifications = count;
            cx.notify();
        }
    });
}

/// Fetches the API's unread count (at startup and after sign-in).
pub fn refresh_count(cx: &mut App) {
    if !store::signed_in() {
        API_UNREAD.with(|c| c.set(0));
        publish(local_unread(), cx);
        return;
    }
    publish(API_UNREAD.with(|c| c.get()) + local_unread(), cx);
    ui_thread::spawn(
        "notification-count",
        store::fetch_unread_count,
        |count, cx| {
            if let Some(count) = count {
                API_UNREAD.with(|c| c.set(count));
            }
            publish(API_UNREAD.with(|c| c.get()) + local_unread(), cx);
            // each sync looks for a pending cloud gift
            crate::cloud_gift::find_pending(cx);
        },
    );
}

/// A local notification was created or withdrawn: the bell count, and the
/// list when it is open.
pub fn on_local_changed() {
    crate::ui_thread::invoke(|cx| {
        if let Some(root) = crate::big_picture::root() {
            root.update(cx, |root, cx| root.notifications_reload_local(cx));
        }
        match crate::shell::open_notifications(cx) {
            Some(page) => page.update(cx, |page, cx| page.reload_local(cx)),
            None => refresh_count(cx),
        }
    });
}

/// A realtime "notification" event: the count, and the list when it is open.
pub fn on_remote_change(cx: &mut App) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |root, cx| root.notifications_refresh(cx));
    }
    match crate::shell::open_notifications(cx) {
        Some(page) => page.update(cx, |page, cx| page.reload(cx)),
        None => refresh_count(cx),
    }
}

/// The API's unread count (GET /profile/notifications/count), as the
/// Notifications page keeps it: one less per read or dismissed unread item,
/// none after Mark all read / Clear all.
pub fn api_unread() -> u32 {
    API_UNREAD.with(|c| c.get())
}

pub fn set_api_unread(count: u32) {
    API_UNREAD.with(|c| c.set(count));
}

/// The Notifications page's own unread count (its lists are loaded).
pub fn set_page_unread(count: u32, cx: &mut App) {
    publish(count, cx);
}
