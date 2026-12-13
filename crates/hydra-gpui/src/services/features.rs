//! Server feature flags from `/features`, cached in local storage
//! ("features") so they apply before the request returns.

use std::cell::{Cell, RefCell};

use gpui::App;
use hydra_core::api::Options;
use hydra_core::repacks::Downloader;
use serde_json::Value;

use crate::{app, ui_thread};

thread_local! {
    static FEATURES: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
    static LOADING: Cell<bool> = const { Cell::new(false) };
    /// GET /features answered this session.
    static LOADED: Cell<bool> = const { Cell::new(false) };
    /// Run when the request in flight finishes (answered or not).
    static WAITERS: RefCell<Vec<Box<dyn FnOnce(&mut App)>>> = const { RefCell::new(Vec::new()) };
}

/// Whether the flags came from the API this session.
pub fn loaded() -> bool {
    LOADED.with(|l| l.get())
}

fn cached() -> Vec<String> {
    app::storage_get("features")
        .and_then(|v| serde_json::from_str::<Vec<String>>(&v).ok())
        .unwrap_or_default()
}

/// Whether a flag is on (the cached flags until the request returns).
pub fn enabled(name: &str) -> bool {
    FEATURES.with(|f| {
        let mut f = f.borrow_mut();
        f.get_or_insert_with(cached).iter().any(|n| n == name)
    })
}

pub fn downloader_enabled(downloader: Downloader) -> bool {
    hydra_bp_data::helpers::downloaders::feature_flag(downloader).is_none_or(enabled)
}

/// `then` runs once the flags came from the API this session: at once when
/// they have, else after a (re)load finishes, whether it answered or not
/// (check [`loaded`]).
pub fn load_then(cx: &mut App, then: impl FnOnce(&mut App) + 'static) {
    if loaded() {
        then(cx);
        return;
    }
    WAITERS.with(|w| w.borrow_mut().push(Box::new(then)));
    load(cx);
}

/// GET /features, then cache it; windows redraw.
pub fn load(_cx: &mut App) {
    if LOADING.with(|l| l.replace(true)) {
        return;
    }
    let api = app::api();
    ui_thread::spawn(
        "features",
        // public, so signed-out users get the flags too
        move || api.get("/features", &[], Options::public()),
        |result, cx| {
            LOADING.with(|l| l.set(false));
            if let Ok(Value::Array(items)) = result {
                let names: Vec<String> = items
                    .iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect();
                app::storage_set(
                    "features",
                    &serde_json::to_string(&names).unwrap_or_default(),
                );
                FEATURES.with(|f| *f.borrow_mut() = Some(names));
                LOADED.with(|l| l.set(true));
                cx.refresh_windows();
            }
            let waiters = WAITERS.with(|w| std::mem::take(&mut *w.borrow_mut()));
            for waiter in waiters {
                waiter(cx);
            }
        },
    );
}
