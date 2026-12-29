use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use hydra_core::screenshots::LocalScreenshot;
use hydra_i18n::Arg;
use serde_json::{Map, Value};

use super::service;
use crate::notices::{self, Click, Kind, Notice, Picture};

/// DEFAULT_TOAST_POSITION
const DEFAULT_POSITION: &str = "top-left";

/// The custom notification window.
/// All calls happen on the UI thread.
pub trait ToastPresenter {
    /// A game started, the window may be prepared.
    fn keep_warm(&self, _position: &str) {}
    /// Before a shadPS4 launch: the window is created now and kept until
    /// `release_warm`.
    fn hold(&self, _position: &str, _cx: &mut gpui::App) {}
    /// No game runs any more.
    fn release_warm(&self) {}
}

thread_local! {
    static PRESENTER: RefCell<Option<Rc<dyn ToastPresenter>>> = const { RefCell::new(None) };
}

/// Plugs in the custom notification window. UI thread.
pub fn set_toast_presenter(presenter: Rc<dyn ToastPresenter>) {
    PRESENTER.with(|p| *p.borrow_mut() = Some(presenter));
}

pub fn init() {}

pub fn prepare() {
    let position = toast_position(&preferences());
    crate::ui_thread::invoke(move |_| {
        if cfg!(windows)
            && let Some(presenter) = PRESENTER.with(|p| p.borrow().clone())
        {
            presenter.keep_warm(&position);
        }
    });
}

pub fn hold_before_launch(_capture_available: bool) {
    if !cfg!(windows) {
        return;
    }
    let position = toast_position(&preferences());
    let (ready, wait) = std::sync::mpsc::channel::<()>();
    crate::ui_thread::invoke(move |cx| {
        if let Some(presenter) = PRESENTER.with(|p| p.borrow().clone()) {
            presenter.hold(&position, cx);
        }
        let _ = ready.send(());
    });
    let _ = wait.recv_timeout(std::time::Duration::from_secs(5));
}

pub fn release() {
    crate::ui_thread::invoke(|_| {
        if let Some(presenter) = PRESENTER.with(|p| p.borrow().clone()) {
            presenter.release_warm();
        }
    });
}

fn preferences() -> Map<String, Value> {
    service().map(|s| s.preferences()).unwrap_or_default()
}

fn toast_position(prefs: &Map<String, Value>) -> String {
    prefs
        .get("achievementCustomNotificationPosition")
        .and_then(Value::as_str)
        .unwrap_or(DEFAULT_POSITION)
        .to_string()
}

pub fn play_capture_sound() {
    let resolved = hydra_core::screenshots::preferences::resolve(&preferences());
    if resolved.toast_enabled || !resolved.capture_sound_enabled {
        return;
    }
    crate::ui_thread::invoke(|_| {
        notices::sound::play(&Notice::new(Kind::Captured, "", ""));
    });
}

fn open_screenshot(screenshot: LocalScreenshot) -> Click {
    Rc::new(move |cx| {
        let screenshot = screenshot.clone();
        cx.defer(move |cx| {
            crate::services::deeplink::show_main_window(cx);
            let Some(window) = crate::shell::main_window(cx) else {
                return;
            };
            let _ = window.update(cx, |_, window, cx| {
                let shop = screenshot.shop.clone();
                let object_id = screenshot.object_id.clone().unwrap_or_default();
                let hub = crate::screenshot_ui::hub(cx);
                hub.update(cx, |hub, cx| {
                    hub.local_game(&shop, &object_id, cx);
                });
                let feed = crate::screenshot_ui::Feed::create(None, cx);
                let (list_shop, list_id) = (shop.clone(), object_id.clone());
                let items = Rc::new(move |cx: &gpui::App| {
                    crate::screenshot_ui::hub(cx)
                        .read(cx)
                        .local_list(&list_shop, &list_id)
                        .map(|(list, _)| {
                            list.iter()
                                .cloned()
                                .map(crate::screenshot_ui::Entry::Local)
                                .collect()
                        })
                        .unwrap_or_default()
                });
                crate::screenshot_ui::open_viewer(
                    crate::screenshot_ui::NavList::entries(feed, items, (shop, object_id)),
                    crate::screenshot_ui::Entry::Local(screenshot),
                    window,
                    cx,
                );
            });
        });
    })
}

/// The toast: captured | saved_locally | share_pending (the last one shows
/// even with toasts turned off).
pub fn show_toast(kind: &'static str, game_title: &str, screenshot: Option<LocalScreenshot>) {
    let resolved = hydra_core::screenshots::preferences::resolve(&preferences());
    if kind != "share_pending" && !resolved.toast_enabled {
        return;
    }
    let silent = kind == "share_pending" || !resolved.capture_sound_enabled;
    let game_title = game_title.to_string();
    crate::ui_thread::invoke(move |cx| {
        let mut notice = Notice::new(
            if kind == "saved_locally" {
                Kind::SavedLocally
            } else {
                Kind::Captured
            },
            super::tr(&format!("screenshots_capture.{kind}")),
            game_title.clone(),
        );
        notice.game = Some(game_title.into());
        notice.silent = silent;
        if let Some(screenshot) = screenshot {
            notice.picture = Some(Picture::File(PathBuf::from(&screenshot.path)));
            notice.on_click = Some(open_screenshot(screenshot));
        }
        notices::push(notice, cx);
    });
}

/// FAILURE_DESCRIPTION_KEYS
fn failure_key(kind: &str) -> &'static str {
    match kind {
        "game_not_recognized" => "capture_error_game_not_recognized",
        "game_not_focused" => "capture_error_game_not_focused",
        "window_capture_failed" => "capture_error_window_capture_failed",
        "blank_frame" => "capture_error_blank_frame",
        "disk_full" => "capture_error_disk_full",
        "file_write_failed" => "capture_error_file_write_failed",
        "save_failed" => "capture_error_save_failed",
        "share_unavailable" => "share_unavailable",
        _ => "capture_error_unexpected",
    }
}

pub fn show_failure_toast(kind: &'static str, game_title: Option<String>) {
    let silent =
        !hydra_core::screenshots::preferences::resolve(&preferences()).capture_sound_enabled;
    crate::ui_thread::invoke(move |cx| {
        let game = game_title.unwrap_or_default();
        let mut notice = Notice::new(
            Kind::CaptureFailed,
            super::tr("screenshots_capture.capture_failed"),
            super::tr_with(
                &format!("screenshots_capture.{}", failure_key(kind)),
                &[("game", Arg::from(game.as_str()))],
            ),
        );
        notice.game = (!game.is_empty()).then(|| game.into());
        notice.silent = silent;
        notices::push(notice, cx);
    });
}
