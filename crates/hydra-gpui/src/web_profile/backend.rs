use std::cell::RefCell;
use std::path::PathBuf;
use std::time::Duration;

use gpui::{App, Window};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as platform;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;

mod host;

pub const NAME: &str = "cef";
pub const LABEL: &str = "CEF";

#[derive(Default)]
struct State {
    started: Option<bool>,
    browser: Option<cef::Browser>,
    handle: u64,
    creating: bool,
    pending_url: Option<String>,
    shown: bool,
    frame: (f32, f32, f32, f32),
    scale: f32,
    main: u64,
    placed: Option<(i32, i32, i32, i32)>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

fn helper_path() -> Option<PathBuf> {
    let name = if cfg!(windows) {
        "hydra-profile-cef-helper.exe"
    } else {
        "hydra-profile-cef-helper"
    };
    let path = std::env::current_exe().ok()?.parent()?.join(name);
    path.is_file().then_some(path)
}

pub fn available() -> bool {
    helper_path().is_some()
}

fn start(cx: &mut App) -> bool {
    if let Some(started) = with(|s| s.started) {
        return started;
    }
    let started = helper_path().is_some_and(|helper| {
        let cache = hydra_db::paths::native_user_data()
            .unwrap_or_else(std::env::temp_dir)
            .join("CEF");
        let log = hydra_core::logger::logs_dir().map(|dir| dir.join("cef.txt"));
        log::info!("web profile: starting CEF (helper {})", helper.display());
        host::start(
            &helper,
            &cache,
            log.as_deref(),
            &crate::app::i18n().language(),
        )
    });
    log::info!("web profile: CEF started: {started}");
    with(|s| s.started = Some(started));
    if started {
        cx.spawn(async move |cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(8))
                    .await;
                cef::do_message_loop_work();
            }
        })
        .detach();
    } else {
        log::error!("web profile: CEF did not start");
    }
    started
}

pub fn open(url: &str, cx: &mut App) {
    if !start(cx) {
        return;
    }
    let loaded = with(|s| {
        let browser = s.browser.as_ref()?;
        host::load(browser, url);
        Some(())
    });
    if loaded.is_none() {
        with(|s| s.pending_url = Some(url.to_string()));
        create_browser();
    }
}

fn create_browser() {
    let target = with(|s| {
        if s.browser.is_some() || s.creating || s.main == 0 {
            return None;
        }
        let url = s.pending_url.take()?;
        s.creating = true;
        Some((s.frame, s.scale.max(1.0), s.main, url))
    });
    if let Some((frame, scale, main, url)) = target {
        host::create(platform::window_info(main, frame, scale), &url);
    }
}

fn created(browser: cef::Browser, handle: u64) {
    let pending = with(|s| {
        s.creating = false;
        s.browser = Some(browser);
        s.handle = handle;
        s.placed = None;
        s.pending_url.take()
    });
    platform::adopt(handle, with(|s| s.main));
    if let Some(url) = pending {
        with(|s| {
            if let Some(browser) = &s.browser {
                host::load(browser, &url);
            }
        });
    }
    place();
}

pub fn set_frame(frame: (f32, f32, f32, f32), window: &mut Window) {
    let main = platform::main_handle(window);
    let scale = window.scale_factor();
    let changed = with(|s| {
        let changed = s.frame != frame || s.scale != scale || s.main != main;
        s.frame = frame;
        s.scale = scale;
        s.main = main;
        changed
    });
    let ready =
        with(|s| s.browser.is_none() && !s.creating && s.main != 0 && s.pending_url.is_some());
    if ready {
        crate::ui_thread::defer(create_browser);
    }
    if changed {
        place();
    }
}

pub fn main_moved() {
    with(|s| s.placed = None);
    place();
}

pub fn show(_cx: &mut App) {
    with(|s| {
        s.shown = true;
        s.placed = None;
    });
    place();
}

pub fn hide(_cx: &mut App) {
    let handle = with(|s| {
        s.placed = None;
        std::mem::take(&mut s.shown).then_some(s.handle)
    });
    if let Some(handle) = handle.filter(|h| *h != 0) {
        platform::hide(handle);
    }
}

fn place() {
    crate::ui_thread::defer(|| {
        let (frame, scale, main, shown, handle, placed) = with(|s| {
            (
                s.frame,
                s.scale.max(1.0),
                s.main,
                s.shown,
                s.handle,
                s.placed,
            )
        });
        let (_, _, w, h) = frame;
        if handle == 0 || !shown || w <= 0.0 || h <= 0.0 || main == 0 {
            return;
        }
        let Some(rect) = platform::rect(main, frame, scale) else {
            return;
        };
        if placed != Some(rect) {
            with(|s| s.placed = Some(rect));
            platform::place(handle, rect);
            with(|s| {
                if let Some(host) = s.browser.as_ref().and_then(cef::ImplBrowser::host) {
                    cef::ImplBrowserHost::was_resized(&host);
                }
            });
        }
    });
}

fn open_outside(url: &str) {
    if url.starts_with("http://") || url.starts_with("https://") {
        crate::services::checkout::open_external(url);
    }
}
