//! Achievement souvenirs for PC games and ports: when the watcher merges new unlocks
//! it would notify about, a game with a remote id, souvenirs on
//! (enableAchievementSouvenirs, off by default on Linux) and an active
//! subscription get one screenshot of the game's window recorded as a
//! pending grouped souvenir for the grouped souvenir worker, which the merge
//! then triggers. A failed capture only logs; a
//! capture finished after the account changed is deleted.
//!
//! The emulator path (souvenir sessions, launch arguments, the emulator
//! souvenir watcher) is in hydra_emulators.
//!
//! Runs on the watcher's thread: everything here reads the shared
//! screenshot service's database handle, never the UI thread's.

use hydra_core::achievement_watcher::SouvenirRequest;
use hydra_core::souvenir_worker::{self, Pending, Status};
use hydra_db::keys;
use serde_json::Value;

use crate::screenshots::{CaptureTarget, capture_game_screenshot, running_port_target};

/// `enableAchievementSouvenirs`, off by default on Linux.
fn souvenirs_enabled(prefs: &serde_json::Map<String, Value>) -> bool {
    prefs
        .get("enableAchievementSouvenirs")
        .and_then(Value::as_bool)
        .unwrap_or(!cfg!(target_os = "linux"))
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// executablePath + trackingExecutablePaths
fn executable_paths(game: Option<&Value>) -> Vec<String> {
    let Some(game) = game else {
        return Vec::new();
    };
    let text = |v: &Value| v.as_str().filter(|s| !s.is_empty()).map(str::to_string);
    game.get("executablePath")
        .and_then(text)
        .into_iter()
        .chain(
            game.get("trackingExecutablePaths")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(text),
        )
        .collect()
}

/// Linux: the Wine prefix of a Windows game, resolved
fn wine_prefix_path(
    game: Option<&Value>,
    object_id: &str,
    executable_paths: &[String],
    prefs: &serde_json::Map<String, Value>,
) -> Option<String> {
    if !cfg!(target_os = "linux")
        || !executable_paths
            .iter()
            .any(|p| p.to_lowercase().ends_with(".exe"))
    {
        return None;
    }
    let text = |k: &str| {
        game.and_then(|g| g.get(k))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    hydra_launch::wine::Roots::current()
        .and_then(|roots| {
            hydra_launch::wine::effective_prefix(
                &roots,
                Some(prefs),
                text("winePrefixPath").as_deref(),
                Some(object_id),
            )
        })
        .map(|prefix| {
            let prefix = prefix.to_string_lossy().into_owned();
            match dirs::home_dir() {
                Some(home) => hydra_launch::wine::resolve_prefix_path(&prefix, &home)
                    .to_string_lossy()
                    .into_owned(),
                None => prefix,
            }
        })
}

/// The pending grouped souvenir for a captured screenshot.
fn pending_record(
    request: &SouvenirRequest,
    client_id: String,
    owner_id: String,
    screenshot_path: String,
    captured_at: i64,
) -> Pending {
    Pending {
        client_id,
        owner_id,
        remote_game_id: request.remote_id.clone(),
        game_key: request.game_key.clone(),
        screenshot_path,
        captured_at,
        achievements: request.achievements.clone(),
        status: Status::Pending,
        attempt_count: 0,
        ..Pending::default()
    }
}

/// Capture the souvenir: true when one was queued.
pub fn capture(request: SouvenirRequest, current: &dyn Fn() -> bool) -> bool {
    let (Some(service), Some(worker)) = (crate::screenshots::service(), souvenir_worker::get())
    else {
        return false;
    };
    let prefs = service.preferences();
    if !souvenirs_enabled(&prefs) || !hydra_core::subscription::has_active_subscription(&service.db)
    {
        return false;
    }
    let client_id = uuid::Uuid::new_v4().to_string();
    let captured_at = now_ms();
    // the owner: the stored user's id
    let owner = service
        .db
        .get::<Value>(keys::USER)
        .and_then(|user| user.get("id").and_then(Value::as_str).map(str::to_string))
        .filter(|id| !id.is_empty());
    let Some(owner) = owner.filter(|_| current()) else {
        return false;
    };
    let game = service.game(&request.game_key);
    let port = game
        .as_ref()
        .and_then(|game| running_port_target(&service, &request.game_key, game));
    let process_id = match &port {
        Some(port) => port.process_id,
        None => hydra_launch::watcher::launched_pid(&request.game_key),
    };
    if process_id.is_none() && !cfg!(any(windows, target_os = "linux")) {
        log::error!(
            target: "achievements",
            "Failed to capture grouped achievement souvenir {}: No tracked game process available for screenshot",
            request.object_id
        );
        return false;
    }
    let (executable_paths, wine_prefix_path) = match port {
        Some(port) => (port.executable_paths, port.wine_prefix_path),
        None => {
            let mut executables = executable_paths(game.as_ref());
            // the game its launcher started
            executables.extend(hydra_launch::watcher::running_program(&request.game_key));
            let prefix = wine_prefix_path(game.as_ref(), &request.object_id, &executables, &prefs);
            (executables, prefix)
        }
    };
    let target = CaptureTarget {
        process_id,
        executable_paths,
        wine_prefix_path,
        game_key: Some(request.game_key.clone()),
        ..CaptureTarget::default()
    };
    let names: Vec<&str> = request
        .achievements
        .iter()
        .filter_map(|a| a.get("name").and_then(Value::as_str))
        .collect();
    let started = std::time::Instant::now();
    match capture_game_screenshot(
        &request.title,
        &request.display_name,
        &request.remote_id,
        &client_id,
        &target,
    ) {
        Ok(path) => {
            if !current() {
                let _ = std::fs::remove_file(&path);
                log::error!(
                    target: "achievements",
                    "Failed to capture grouped achievement souvenir {} {names:?}: achievement-sync-context-changed",
                    request.object_id
                );
                return false;
            }
            let pending = pending_record(
                &request,
                client_id,
                owner,
                path.to_string_lossy().into_owned(),
                captured_at,
            );
            worker.store().put(&pending);
            log::info!(
                target: "achievements",
                "souvenir queued for {} {names:?} ({}) in {} ms",
                request.object_id,
                pending.client_id,
                started.elapsed().as_millis()
            );
            true
        }
        Err(error) => {
            log::error!(
                target: "achievements",
                "Failed to capture grouped achievement souvenir {} {names:?} after {} ms: {error}",
                request.object_id,
                started.elapsed().as_millis()
            );
            false
        }
    }
}
