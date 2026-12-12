//! Steam imports in the process watcher: a Steam game launched from its
//! Steam install counts no Hydra playtime unless the user turned it on
//! (Steam's own playtime syncs 10s and 30s after it closes); one launched
//! from anywhere else counts like any game.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use hydra_core::api::{ApiError, HydraApi, Options};
use hydra_core::library_actions;
use hydra_core::steam_link::SteamPaths;
use hydra_db::Db;
use hydra_launch::watcher::SteamSessions;
use serde_json::{Map, Value, json};

/// The account's Steam import lookup.
const LOOKUP_TIMEOUT: Duration = Duration::from_millis(3000);

struct Hooks {
    db: Arc<Db>,
    api: Arc<HydraApi>,
}

/// (count Hydra playtime, sync Steam's playtime on exit)
pub fn session_policy(
    has_active_steam_import: bool,
    is_steam_library_path: bool,
    enable_hydra_playtime_tracking: bool,
) -> (bool, bool) {
    (
        !has_active_steam_import || !is_steam_library_path || enable_hydra_playtime_tracking,
        has_active_steam_import && is_steam_library_path,
    )
}

impl Hooks {
    /// Whether the Steam import is active: the account's answer (a 404 is
    /// "no"), else the cached flag.
    fn active_import(&self, object_id: &str, cached: bool) -> bool {
        let result = self.api.get(
            &format!(
                "/profile/games/steam/{}",
                hydra_core::library_sync::encode_component(object_id)
            ),
            &[],
            Options {
                needs_auth: true,
                timeout: Some(LOOKUP_TIMEOUT),
            },
        );
        match result {
            Ok(status) => status.get("hasActiveSteamImport").and_then(Value::as_bool) == Some(true),
            Err(ApiError::Status { status: 404, .. }) => false,
            Err(_) => cached,
        }
    }
}

impl SteamSessions for Hooks {
    fn on_open(&self, key: &str, game: &Map<String, Value>, matched: &str) -> (bool, bool) {
        super::steam_sync::cancel_exit_sync(key);
        let object_id = game
            .get("objectId")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let paths = SteamPaths::detect();
        let is_steam_library_path = hydra_core::steam_apps::is_steam_app_executable(
            object_id,
            &PathBuf::from(matched),
            &paths.libraries,
        );
        let cached = game.get("hasActiveSteamImport").and_then(Value::as_bool) == Some(true);
        let active = self.active_import(object_id, cached);
        let updated = library_actions::update_game_record(&self.db, key, |g| {
            g.insert("hasActiveSteamImport".into(), json!(active));
        });
        let game = match &updated {
            Ok(Some(updated)) => updated,
            _ => game,
        };
        session_policy(
            game.get("hasActiveSteamImport").and_then(Value::as_bool) == Some(true),
            is_steam_library_path,
            game.get("enableHydraPlaytimeTracking")
                .and_then(Value::as_bool)
                == Some(true),
        )
    }

    fn on_exit(&self, key: &str, game: &Map<String, Value>) {
        let Some(object_id) = game.get("objectId").and_then(Value::as_str) else {
            return;
        };
        super::steam_sync::schedule_exit_sync(key, object_id, self.db.clone(), self.api.clone());
    }
}

/// Installs the hooks (the watcher calls them from its thread).
pub fn init() {
    hydra_launch::watcher::set_steam_sessions(Arc::new(Hooks {
        db: crate::app::db(),
        api: crate::app::api(),
    }));
}
