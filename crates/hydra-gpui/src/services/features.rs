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
    static REQUESTED_FOR: Cell<Option<u64>> = const { Cell::new(None) };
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

pub fn account_changed(cx: &mut App) {
    if REQUESTED_FOR.with(Cell::get) != Some(app::api().auth_generation()) {
        load(cx);
    }
}

/// GET /features, then cache it; windows redraw.
pub fn load(_cx: &mut App) {
    if LOADING.with(|l| l.replace(true)) {
        return;
    }
    let api = app::api();
    REQUESTED_FOR.with(|r| r.set(Some(api.auth_generation())));
    ui_thread::spawn(
        "features",
        // public, so signed-out users get the flags too
        move || {
            api.valid_access_token();
            api.get("/features", &[], Options::public())
        },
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
                let web_profile = crate::web_profile::enabled();
                FEATURES.with(|f| *f.borrow_mut() = Some(names));
                LOADED.with(|l| l.set(true));
                if web_profile != crate::web_profile::enabled() {
                    crate::shell::profile_page_changed(cx);
                }
                crate::services::gamification::features_changed(cx);
                cx.refresh_windows();
            }
            account_changed(cx);
        },
    );
}
