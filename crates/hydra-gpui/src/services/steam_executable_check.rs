//! Whether an imported Steam game's executable lives in its Steam install.
//! Renders read the answer here; a miss starts the check on a worker (one
//! per game and path) and the windows refresh when it lands.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;

use hydra_core::steam_apps;
use serde_json::{Map, Value};

thread_local! {
    /// (game, executable) → the answer (None while pending)
    static CHECKS: RefCell<HashMap<(String, String), Option<bool>>> = RefCell::new(HashMap::new());
}

/// Some(answer), or None when the game isn't an imported Steam game with an
/// executable or the check is running.
pub fn is_steam_library_executable(game: &Map<String, Value>) -> Option<bool> {
    let text = |key: &str| {
        game.get(key)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    if text("shop").as_deref() != Some("steam")
        || game.get("hasActiveSteamImport").and_then(Value::as_bool) != Some(true)
    {
        return None;
    }
    let (object_id, executable) = (text("objectId")?, text("executablePath")?);
    let key = (object_id.clone(), executable.clone());
    if let Some(answer) = CHECKS.with(|c| c.borrow().get(&key).copied()) {
        return answer;
    }
    CHECKS.with(|c| c.borrow_mut().insert(key.clone(), None));
    crate::ui_thread::spawn(
        "steam-executable-check",
        move || {
            hydra_core::steam_apps::steam_location()
                .map(|steam| steam_apps::library_folders(&steam))
                .is_some_and(|libraries| {
                    steam_apps::is_steam_app_executable(
                        &object_id,
                        &PathBuf::from(&executable),
                        &libraries,
                    )
                })
        },
        move |answer, cx| {
            CHECKS.with(|c| c.borrow_mut().insert(key, Some(answer)));
            cx.refresh_windows();
            // the library menu's Remove files (its Steam uninstall target)
            super::game_menu::refresh_open(cx);
        },
    );
    None
}

/// The check answered "not Steam's".
pub fn is_non_steam_executable(game: &Map<String, Value>) -> bool {
    is_steam_library_executable(game) == Some(false)
}
