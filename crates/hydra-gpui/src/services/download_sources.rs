//! Keeps the download sources up to date: a refresh at startup and every few
//! hours. The first one that leaves no source pending counts the library's new
//! download options, so the sidebar's "+N" badges follow. Signing in refreshes
//! at once, for the sources that the account still has on the API; their
//! downloads are then added to the badges.

use std::sync::OnceLock;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::Duration;

use hydra_core::api::ApiError;
use hydra_core::download_sources::{self, new_options};

use crate::{app, ui_thread};

const REFRESH_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
/// While a source is not matched or not imported yet, for example because Hydra
/// started offline.
const RETRY_INTERVAL: Duration = Duration::from_secs(5 * 60);

/// Ends the wait for the next refresh.
static WAKE: OnceLock<Sender<()>> = OnceLock::new();

pub fn on_signed_in() {
    if let Some(wake) = WAKE.get() {
        let _ = wake.send(());
    }
}

pub fn init() {
    let (wake, woken) = mpsc::channel();
    if WAKE.set(wake).is_err() {
        return;
    }
    let (db, api) = (app::db(), app::api());
    let started = std::thread::Builder::new()
        .name("download-sources".into())
        .spawn(move || {
            let mut counted = false;
            let mut uncounted = Vec::new();
            loop {
                let imported = import(&db, &api);
                if let Ok(ids) = &imported {
                    uncounted.extend_from_slice(ids);
                }
                refresh(&db, &api);
                let sources = download_sources::stored(&db);
                let pending = sources.iter().any(download_sources::is_pending);
                if !pending && !sources.is_empty() && (!counted || !uncounted.is_empty()) {
                    let changed = if counted {
                        new_options::add_sources(&db, &uncounted)
                    } else {
                        new_options::check(&db)
                    };
                    counted = true;
                    uncounted.clear();
                    if changed {
                        ui_thread::invoke(crate::shell::reload_library);
                    }
                }
                let wait = if pending || imported.is_err_and(|error| is_temporary(&error)) {
                    RETRY_INTERVAL
                } else {
                    REFRESH_INTERVAL
                };
                if woken.recv_timeout(wait) == Err(RecvTimeoutError::Disconnected) {
                    return;
                }
            }
        });
    if let Err(error) = started {
        log::error!("[download-sources] start: {error}");
    }
}

fn import(db: &hydra_db::Db, api: &hydra_core::api::HydraApi) -> Result<Vec<String>, ApiError> {
    download_sources::import::from_account(db, api)
        .inspect_err(|error| log::warn!("[download-sources] import from the account: {error}"))
}

/// Whether the API can answer soon: it was unreachable, busy or failing.
fn is_temporary(error: &ApiError) -> bool {
    match error {
        ApiError::Network(_) => true,
        ApiError::Status { status, .. } => *status == 429 || *status >= 500,
        ApiError::NotLoggedIn => false,
    }
}

fn refresh(db: &hydra_db::Db, api: &hydra_core::api::HydraApi) {
    if let Err(error) = download_sources::refresh(db, api) {
        log::warn!("[download-sources] refresh: {error}");
    }
    hydra_media::images::release_free_memory();
}
