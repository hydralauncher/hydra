//! The main window's lifecycle: bounds saved to and restored from
//! `screenState`, closing to the tray unless preferQuitInsteadOfHiding, and
//! the start page of a "new" window.

use std::cell::Cell;
use std::time::{Duration, Instant};

use gpui::{App, Bounds, Pixels, Window, WindowBounds, point, px, size};
use hydra_db::keys;
use serde_json::{Value, json};

use super::prefs;
use crate::app;

const DEFAULT_WIDTH: f32 = 1200.0;
const DEFAULT_HEIGHT: f32 = 860.0;
const MIN_WIDTH: f32 = 1024.0;
const MIN_HEIGHT: f32 = 600.0;

thread_local! {
    /// The restored size: what a maximized window saves
    static INITIAL: Cell<(f32, f32)> = const { Cell::new((DEFAULT_WIDTH, DEFAULT_HEIGHT)) };
    static SHOWN: Cell<bool> = const { Cell::new(false) };
    /// When the window went to the tray (closed to it, hidden for a game,
    /// started there); none while it's shown.
    static IN_TRAY: Cell<Option<Instant>> = const { Cell::new(None) };
}

pub(crate) fn mark_shown() {
    SHOWN.with(|s| s.set(true));
    IN_TRAY.with(|t| t.set(None));
}

/// The window went to the tray.
pub(crate) fn mark_in_tray() {
    IN_TRAY.with(|t| {
        if t.get().is_none() {
            t.set(Some(Instant::now()));
        }
    });
}

/// How long the window has been in the tray; none while it's shown.
pub(crate) fn in_tray_for() -> Option<Duration> {
    IN_TRAY.with(Cell::get).map(|at| at.elapsed())
}

#[cfg(windows)]
pub(crate) fn was_shown() -> bool {
    SHOWN.with(Cell::get)
}

/// The saved bounds kept on `area` (the display's bounds), or None without
/// a saved state.
pub fn restored(area: Bounds<Pixels>) -> Option<WindowBounds> {
    let state: Value = app::db().get(keys::SCREEN_STATE)?;
    let number = |key: &str| state.get(key).and_then(Value::as_f64).map(|v| v as f32);
    let area_w = f32::from(area.size.width);
    let area_h = f32::from(area.size.height);
    let width = number("width")
        .unwrap_or(DEFAULT_WIDTH)
        .max(MIN_WIDTH)
        .min(area_w.max(MIN_WIDTH));
    let height = number("height")
        .unwrap_or(DEFAULT_HEIGHT)
        .max(MIN_HEIGHT)
        .min(area_h.max(MIN_HEIGHT));
    INITIAL.with(|i| i.set((width, height)));
    // inside the display, else centered on it
    let (ax, ay) = (f32::from(area.origin.x), f32::from(area.origin.y));
    let (x, y) = match (number("x"), number("y")) {
        (Some(x), Some(y)) => (
            x.clamp(ax, (ax + area_w - width).max(ax)),
            y.clamp(ay, (ay + area_h - height).max(ay)),
        ),
        _ => (
            ax + ((area_w - width) / 2.0).max(0.0),
            ay + ((area_h - height) / 2.0).max(0.0),
        ),
    };
    let bounds = Bounds::new(point(px(x), px(y)), size(px(width), px(height)));
    let maximized = state.get("isMaximized").and_then(Value::as_bool) == Some(true);
    Some(if maximized {
        WindowBounds::Maximized(bounds)
    } else {
        WindowBounds::Windowed(bounds)
    })
}

/// Save the bounds, or the initial size when maximized.
pub fn save(window: &Window) {
    let state = if window.is_maximized() {
        let (width, height) = INITIAL.with(Cell::get);
        json!({ "width": width, "height": height, "isMaximized": true })
    } else {
        let bounds = match window.window_bounds() {
            WindowBounds::Windowed(b) => b,
            _ => window.bounds(),
        };
        json!({
            "x": f32::from(bounds.origin.x).round(),
            "y": f32::from(bounds.origin.y).round(),
            "width": f32::from(bounds.size.width).round(),
            "height": f32::from(bounds.size.height).round(),
            "isMaximized": false,
        })
    };
    let _ = app::db().put(keys::SCREEN_STATE, &state);
}

/// The first page of a new main window.
pub fn start_path() -> String {
    if prefs::flag(&prefs::get(), "launchToLibraryPage") {
        "/library".into()
    } else {
        "/".into()
    }
}

/// The window's close button: save the bounds, then quit
/// (preferQuitInsteadOfHiding, or no tray to come back from) or hide to the
/// tray. Returns whether the window should close.
pub fn on_close(window: &mut Window, cx: &mut App) -> bool {
    save(window);
    let reason = if prefs::flag(&prefs::get(), "preferQuitInsteadOfHiding") {
        Some("window closed (preferQuitInsteadOfHiding)")
    } else if !super::tray::available() {
        Some("window closed (no tray)")
    } else {
        None
    };
    if let Some(reason) = reason {
        // the window stays until the quit is confirmed (Epic may keep it open)
        super::quit::request(cx, false, reason);
        return false;
    }
    // the Hydra Cloud page's popup goes with the window
    crate::hydra_cloud::on_main_hidden(cx);
    window.set_visible(false);
    mark_in_tray();
    super::analytics::hidden(window);
    // the window comes back from the tray as a new one: start over at the
    // start page now, which also stops the game page media.
    crate::shell::reset_to(start_path(), cx);
    false
}

/// Quit from the tray or into an update: the main window saves its bounds first.
pub fn quit(cx: &mut App, reason: &'static str) {
    if let Some(window) = crate::shell::main_window(cx) {
        let _ = window.update(cx, |_, window, _| save(window));
    }
    super::quit::request(cx, false, reason);
}
