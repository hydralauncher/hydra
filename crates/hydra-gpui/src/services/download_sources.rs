//! Keeps the download sources up to date: a refresh at startup and every few
//! hours. The first one that leaves no source pending counts the library's new
//! download options, so the sidebar's "+N" badges follow. Signing in refreshes
//! at once, for the sources that the account still has on the API.

use std::sync::OnceLock;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::Duration;

use hydra_core::api::ApiError;
use hydra_core::download_sources;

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
            loop {
                let imported = import(&db, &api);
                refresh(&db, &api);
                let pending = download_sources::stored(&db)
                    .iter()
                    .any(download_sources::is_pending);
                if !pending && !counted {
                    counted = true;
                    if download_sources::new_options::check(&db) {
                        ui_thread::invoke(crate::shell::reload_library);
                    }
                }
                let wait = if pending || !imported {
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

/// False when the API could not be reached, so it is worth asking again soon.
fn import(db: &hydra_db::Db, api: &hydra_core::api::HydraApi) -> bool {
    match download_sources::import::from_account(db, api) {
        Ok(()) => true,
        Err(error) => {
            log::warn!("[download-sources] import from the account: {error}");
            !matches!(error, ApiError::Network(_))
        }
    }
}

fn refresh(db: &hydra_db::Db, api: &hydra_core::api::HydraApi) {
    if let Err(error) = download_sources::refresh(db, api) {
        log::warn!("[download-sources] refresh: {error}");
    }
}
