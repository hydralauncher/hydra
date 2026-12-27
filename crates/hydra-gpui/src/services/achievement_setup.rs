use std::path::PathBuf;
use std::time::Duration;

use hydra_core::achievement_files::Folders;
use hydra_core::uplay_setup;
use hydra_db::{Db, keys};
use serde_json::Value;

use crate::app;

const FETCH_TIMEOUT: Duration = Duration::from_secs(10);

fn wine_prefix(game: &serde_json::Map<String, Value>, object_id: &str) -> Option<PathBuf> {
    let prefs: Option<serde_json::Map<String, Value>> = app::db().get(keys::USER_PREFERENCES);
    hydra_launch::wine::Roots::current().and_then(|roots| {
        hydra_launch::wine::effective_prefix(
            &roots,
            prefs.as_ref(),
            game.get("winePrefixPath").and_then(Value::as_str),
            Some(object_id),
        )
    })
}

fn wine_folders(
    game: &serde_json::Map<String, Value>,
    object_id: &str,
) -> Option<(Folders, String)> {
    let prefix = wine_prefix(game, object_id)?;
    let home_user = std::env::var("HOME")
        .ok()
        .and_then(|h| h.rsplit('/').next().map(str::to_string))
        .unwrap_or_default();
    let user = Folders::wine_user(&prefix, &home_user);
    Some((Folders::wine(&prefix, &user), user))
}

fn proton_local_app_data(
    game: &serde_json::Map<String, Value>,
    object_id: &str,
) -> Option<PathBuf> {
    wine_folders(game, object_id).map(|(folders, _)| folders.local_app_data)
}

fn local_app_data(game: &serde_json::Map<String, Value>, object_id: &str) -> Option<PathBuf> {
    if cfg!(windows) {
        Folders::windows().map(|folders| folders.local_app_data)
    } else {
        proton_local_app_data(game, object_id)
    }
}

fn fetch_definitions(object_id: &str) -> Result<Vec<Value>, String> {
    app::api()
        .get(
            &format!("/games/steam/{object_id}/achievements"),
            &[("language", "en".to_string())],
            hydra_core::api::Options {
                timeout: Some(FETCH_TIMEOUT),
                ..Default::default()
            },
        )
        .map(|body| body.as_array().cloned().unwrap_or_default())
        .map_err(|e| e.to_string())
}

fn configure_uplay(
    object_id: &str,
    executable: &std::path::Path,
    game: &serde_json::Map<String, Value>,
) {
    let save_path = if cfg!(windows) {
        let Some(folders) = Folders::windows() else {
            return;
        };
        uplay_setup::achievement_save_path(&folders.app_data, None, object_id)
    } else {
        let Some((folders, user)) = wine_folders(game, object_id) else {
            return;
        };
        uplay_setup::achievement_save_path(&folders.app_data, Some(&user), object_id)
    };
    uplay_setup::configure(executable, &save_path, || fetch_definitions(object_id));
}

pub fn prepare_for_launch(db: &Db, key: &str) {
    let Some(Value::Object(game)) = db.get_in::<Value>(keys::GAMES, key) else {
        return;
    };
    let Some((shop, object_id)) = key.split_once(':') else {
        return;
    };
    let Some(executable) = super::achievement_export::executable_path(&game, object_id) else {
        return;
    };
    if shop == "steam" {
        configure_uplay(object_id, &executable, &game);
        hydra_core::ea_setup::configure(&executable, object_id, || fetch_definitions(object_id));
    }
    // not on macOS: UniverseLAN replaces the game's DLL and needs its server
    // started inside the prefix by hydra-wine-helper, which isn't shipped there
    let gog_enabled = !cfg!(target_os = "macos")
        && db
            .get::<serde_json::Map<String, Value>>(keys::USER_PREFERENCES)
            .and_then(|p| p.get("enableGogAchievements").and_then(Value::as_bool))
            .unwrap_or(true);
    if let Some(cache) = hydra_db::paths::native_user_data().map(|d: PathBuf| d.join("universelan"))
    {
        let prefix = (!cfg!(windows))
            .then(|| wine_prefix(&game, object_id))
            .flatten();
        let store_copy = gog_enabled
            .then(|| {
                hydra_launch::achievement_hook::store_copy(
                    &executable,
                    Some(&game),
                    prefix.as_deref(),
                )
            })
            .flatten();
        if let Some(reason) = store_copy {
            log::info!("UniverseLAN skipped for {key}: {reason}");
        }
        if gog_enabled && store_copy.is_none() {
            if let Some(local) = local_app_data(&game, object_id) {
                hydra_launch::universelan::prepare(&executable, &cache, &local);
            }
        } else {
            hydra_launch::universelan::restore(&executable, &cache);
        }
    }
    if let Some(watcher) = hydra_core::achievement_watcher::shared() {
        watcher.forget_locations(shop, object_id);
    }
}
