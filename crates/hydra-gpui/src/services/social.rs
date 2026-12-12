//! What the friends and chat windows share as OS windows: their saved
//! bounds, the last focused one, and the session saved at quit and restored
//! at startup (or the friends list with openFriendsWindowOnStartup).

use std::cell::{Cell, RefCell};

use gpui::{App, Bounds, Pixels, Window, WindowBounds, point, px, size};
use hydra_core::social::{
    self as plan, SocialWindowKind, SocialWindowsBounds, SocialWindowsSession, WindowRect,
};
use hydra_db::keys;
use serde_json::Value;

use crate::app;

thread_local! {
    /// the saved bounds, read once
    static BOUNDS: RefCell<Option<SocialWindowsBounds>> = const { RefCell::new(None) };
    /// the social window focused last (the one on top at restore)
    static LAST_FOCUSED: Cell<Option<SocialWindowKind>> = const { Cell::new(None) };
}

fn with_bounds<R>(f: impl FnOnce(&mut SocialWindowsBounds) -> R) -> R {
    BOUNDS.with(|b| {
        let mut b = b.borrow_mut();
        let bounds = b.get_or_insert_with(|| {
            app::db()
                .get::<Value>(keys::SOCIAL_WINDOWS_BOUNDS)
                .and_then(|v| serde_json::from_value(v).ok())
                .unwrap_or_default()
        });
        f(bounds)
    })
}

/// The displays' areas, in logical pixels.
fn work_areas(cx: &App) -> Vec<WindowRect> {
    cx.displays()
        .iter()
        .map(|d| {
            let b = d.visible_bounds();
            WindowRect {
                x: f32::from(b.origin.x) as f64,
                y: f32::from(b.origin.y) as f64,
                width: f32::from(b.size.width) as f64,
                height: f32::from(b.size.height) as f64,
            }
        })
        .collect()
}

/// The saved bounds when the title bar is still reachable, the saved size
/// centered otherwise, else the default size.
pub fn window_bounds(kind: SocialWindowKind, cx: &App) -> Bounds<Pixels> {
    let (default, min) = match kind {
        SocialWindowKind::Friends => (
            plan::FRIENDS_WINDOW_DEFAULT_SIZE,
            plan::FRIENDS_WINDOW_MIN_SIZE,
        ),
        SocialWindowKind::Chat => (plan::CHAT_WINDOW_DEFAULT_SIZE, plan::CHAT_WINDOW_MIN_SIZE),
    };
    let saved = with_bounds(|b| b.get(kind));
    match plan::resolve_social_window_bounds(saved.as_ref(), &work_areas(cx), min) {
        Some(rect) => {
            let window_size = size(px(rect.width as f32), px(rect.height as f32));
            match rect.position {
                Some((x, y)) => Bounds::new(point(px(x as f32), px(y as f32)), window_size),
                None => Bounds::centered(None, window_size, cx),
            }
        }
        None => Bounds::centered(None, size(px(default.0 as f32), px(default.1 as f32)), cx),
    }
}

/// The window's normal bounds.
fn capture(window: &Window, kind: SocialWindowKind) {
    let b = match window.window_bounds() {
        WindowBounds::Windowed(b) | WindowBounds::Maximized(b) | WindowBounds::Fullscreen(b) => b,
    };
    let rect = WindowRect {
        x: f32::from(b.origin.x) as f64,
        y: f32::from(b.origin.y) as f64,
        width: f32::from(b.size.width) as f64,
        height: f32::from(b.size.height) as f64,
    };
    with_bounds(|bounds| bounds.set(kind, rect));
}

fn persist_bounds() {
    let value = with_bounds(|b| serde_json::to_value(&*b).ok());
    if let Some(value) = value
        && let Err(error) = app::db().put(keys::SOCIAL_WINDOWS_BOUNDS, &value)
    {
        log::error!("Failed to save the window position: {error}");
    }
}

/// Save the window's bounds (it is closing).
pub fn remember_bounds(window: &Window, kind: SocialWindowKind) {
    capture(window, kind);
    persist_bounds();
}

/// The window took the focus (the last focused one goes on top at restore).
pub fn set_focused(kind: SocialWindowKind) {
    LAST_FOCUSED.with(|f| f.set(Some(kind)));
}

/// At quit: the open windows' bounds, and which windows and conversations
/// were open.
pub fn save_session(cx: &mut App) {
    if !app::api().is_logged_in() {
        return;
    }
    let friends = crate::friends_window::handle();
    let chat = crate::chat_window::handle();
    let mut captured = false;
    for (handle, kind) in [
        (friends, SocialWindowKind::Friends),
        (chat, SocialWindowKind::Chat),
    ] {
        if let Some(handle) = handle {
            captured |= handle
                .update(cx, |_, window, _| capture(window, kind))
                .is_ok();
        }
    }
    if captured {
        persist_bounds();
    }
    let chat_state = crate::chat_window::window_state(cx).unwrap_or_default();
    let session = plan::social_windows_session(
        friends.is_some(),
        chat.is_some(),
        &chat_state,
        LAST_FOCUSED.with(Cell::get),
    );
    if let Ok(value) = serde_json::to_value(&session)
        && let Err(error) = app::db().put(keys::SOCIAL_WINDOWS_SESSION, &value)
    {
        log::error!("Failed to save the friends and chat windows: {error}");
    }
}

/// Reopen what was open at quit (or the friends list with
/// openFriendsWindowOnStartup), in the order they were stacked.
pub fn restore(cx: &mut App) {
    let db = app::db();
    let session: Option<SocialWindowsSession> = db
        .get::<Value>(keys::SOCIAL_WINDOWS_SESSION)
        .and_then(|v| serde_json::from_value(v).ok());
    if !app::api().is_logged_in() {
        return;
    }
    let _ = db.delete(keys::SOCIAL_WINDOWS_SESSION);
    let open_on_startup = super::prefs::flag(&super::prefs::get(), "openFriendsWindowOnStartup");
    let restore = plan::get_social_windows_restore_plan(session.as_ref(), open_on_startup);
    if restore.open_friends_window {
        crate::friends_window::prefetch();
    }
    for kind in restore.show_order {
        match kind {
            SocialWindowKind::Friends => crate::friends_window::open(false, cx),
            SocialWindowKind::Chat => crate::chat_window::restore(
                restore.chat_friends.clone(),
                restore.active_chat_friend_id.clone(),
                cx,
            ),
        }
    }
}
