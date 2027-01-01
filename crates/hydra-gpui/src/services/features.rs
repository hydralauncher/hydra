//! Server feature flags from `/features`, cached in local storage
//! ("features") so they apply before the request returns.

use std::cell::{Cell, RefCell};

use gpui::App;
use hydra_core::api::Options;
use hydra_core::repacks::Downloader;
use serde_json::Value;

use crate::{app, ui_thread};

/// The hoster scripts and their settings page.
const HOSTER_SCRIPTS: &str = "HOSTER_SCRIPTS";

thread_local! {
    static FEATURES: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
    static LOADING: Cell<bool> = const { Cell::new(false) };
    /// GET /features answered this session.
    static LOADED: Cell<bool> = const { Cell::new(false) };
    /// Moves when the answered flags differ from the ones before.
    static REVISION: Cell<u64> = const { Cell::new(0) };
    static REQUESTED_FOR: Cell<Option<u64>> = const { Cell::new(None) };
}

/// Whether the flags came from the API this session.
pub fn loaded() -> bool {
    LOADED.with(|l| l.get())
}

/// Changes with the flags and the hosters: a view that filtered by them filters again.
pub fn revision() -> u64 {
    REVISION.with(Cell::get) + hydra_core::hosters::revision()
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

pub fn hoster_scripts() -> bool {
    // A debug build that names a list wants the scripts.
    enabled(HOSTER_SCRIPTS)
        || (cfg!(debug_assertions) && std::env::var_os("HYDRA_HOSTERS_URL").is_some())
}

/// Whether the flags offer a file hoster or debrid service; torrents, Epic,
/// Nimbus and scripts have no flag here and always are.
pub fn downloader_offered(downloader: Downloader) -> bool {
    downloader.feature_flag().is_none_or(enabled)
}

/// Whether a downloader is offered and the user left it on.
pub fn downloader_enabled(downloader: Downloader) -> bool {
    downloader_offered(downloader) && !hydra_core::hosters::is_off(downloader)
}

/// The downloaders that aren't turned off. UI thread only, like [`enabled`].
pub fn enabled_downloaders() -> Vec<Downloader> {
    Downloader::ALL
        .into_iter()
        .chain(hydra_core::hosters::downloaders())
        .filter(|d| downloader_enabled(*d))
        .collect()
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
                let before = FEATURES.with(|f| f.borrow_mut().replace(names.clone()));
                if before.unwrap_or_default() != names {
                    REVISION.with(|r| r.set(r.get() + 1));
                }
                LOADED.with(|l| l.set(true));
                // only what the API answered: an older cache lacks newer flags
                if let Some(manager) = crate::services::downloads::manager() {
                    manager.hoster_scripts().set_enabled(hoster_scripts());
                    manager.set_enabled_downloaders(
                        Downloader::ALL
                            .into_iter()
                            .filter(|d| downloader_offered(*d))
                            .collect(),
                    );
                }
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
