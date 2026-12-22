//! Keeps the download sources up to date: a refresh at startup and every few
//! hours. The first one that leaves no source pending counts the library's new
//! download options, so the sidebar's "+N" badges follow.

use std::time::Duration;

use hydra_core::download_sources;

use crate::{app, ui_thread};

const REFRESH_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
/// While a source is not matched yet, for example because Hydra started offline.
const RETRY_INTERVAL: Duration = Duration::from_secs(5 * 60);

pub fn init() {
    let (db, api) = (app::db(), app::api());
    let started = std::thread::Builder::new()
        .name("download-sources".into())
        .spawn(move || {
            let mut counted = false;
            loop {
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
                std::thread::sleep(if pending {
                    RETRY_INTERVAL
                } else {
                    REFRESH_INTERVAL
                });
            }
        });
    if let Err(error) = started {
        log::error!("[download-sources] start: {error}");
    }
}

fn refresh(db: &hydra_db::Db, api: &hydra_core::api::HydraApi) {
    if let Err(error) = download_sources::refresh(db, api) {
        log::warn!("[download-sources] refresh: {error}");
    }
}
