//! Keeps the custom games in the user's account (`hydra_core::custom_games_sync`):
//! at startup and after sign-in, when the library page opens, when Hydra Cloud
//! starts, and shortly after a custom game changed on this computer. What a run
//! could not send goes with the next one.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use gpui::App;
use hydra_core::custom_games_sync;
use hydra_db::keys;
use serde_json::{Map, Value};

use crate::{app, ui_thread};

/// Changes made together (a new game's four artworks) go in one run.
const SETTLE: Duration = Duration::from_secs(2);

static LAST_CHANGE: AtomicU64 = AtomicU64::new(0);

pub fn init() {
    custom_games_sync::on_changed(|| {
        let change = LAST_CHANGE.fetch_add(1, Ordering::Relaxed) + 1;
        ui_thread::spawn(
            "custom-games-settle",
            || std::thread::sleep(SETTLE),
            move |(), cx| {
                if LAST_CHANGE.load(Ordering::Relaxed) == change {
                    sync(cx);
                }
            },
        );
    });
}

/// Syncs with the signed-in account; the library loads again when it changed.
pub fn sync(_cx: &mut App) {
    let (db, api) = (app::db(), app::api());
    if !api.is_logged_in() {
        return;
    }
    let has_cloud = super::library_sync::has_active_subscription();
    ui_thread::spawn(
        "custom-games-sync",
        move || custom_games_sync::sync(&db, &api, &hydra_store::http_client(), has_cloud),
        |result, cx| match result {
            Ok(report) => {
                if report != custom_games_sync::Report::default() {
                    log::info!("[custom-games] {report:?}");
                }
                if report.changed_library() {
                    crate::shell::reload_library(cx);
                }
            }
            Err(error) => log::warn!("[custom-games] sync: {error}"),
        },
    );
}

/// The question before a game leaves the library: a custom game of the account
/// also loses its artwork and cloud saves.
pub fn remove_description(shop: &str, object_id: &str) -> &'static str {
    let synced = shop == "custom"
        && app::db()
            .get_in::<Map<String, Value>>(keys::GAMES, &keys::game(shop, object_id))
            .is_some_and(|game| custom_games_sync::is_synced(&game));
    if synced {
        "game_details.remove_custom_game_description"
    } else {
        "game_details.remove_from_library_description"
    }
}
