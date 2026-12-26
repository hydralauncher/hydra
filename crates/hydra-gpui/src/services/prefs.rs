//! The user preferences. An update merges, normalizes the download
//! directories, writes the `userPreferences`, then runs the side effects
//! (language, the download speed limit).

use gpui::App;
use hydra_core::big_picture::BigPicturePreferences;
use hydra_core::download_directories;
use hydra_db::keys;
use serde_json::{Map, Value, json};

use crate::app;

pub fn get() -> Map<String, Value> {
    app::db()
        .get::<Map<String, Value>>(keys::USER_PREFERENCES)
        .unwrap_or_default()
}

pub fn flag(prefs: &Map<String, Value>, key: &str) -> bool {
    prefs.get(key).and_then(Value::as_bool) == Some(true)
}

/// `useNativeWindowDecorations` on Linux, read once (after the database
/// opens) so the setting applies after a restart. The windows then take the
/// system's frame and drop Hydra's own controls, resize edges and title.
pub fn native_decorations() -> bool {
    static FLAG: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *FLAG.get_or_init(|| cfg!(target_os = "linux") && flag(&get(), "useNativeWindowDecorations"))
        || SERVER_FALLBACK.load(std::sync::atomic::Ordering::Relaxed)
}

/// The window manager draws the frame although we asked for our own (X11
/// without _GTK_FRAME_EXTENTS, e.g. Openbox): the windows then leave out
/// their own title bar controls and resize edges, like the pref does.
static SERVER_FALLBACK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Linux: note whether the main window has the system's frame now; true
/// when that changed. It follows the window rather than latching: a
/// Wayland compositor can configure server-side decorations for a moment
/// (before it sees our client-side request, or on a remap) and then go
/// back to ours, and a latched fallback left the window with no frame,
/// no logo and no buttons (KDE).
pub fn note_decorations(window: &gpui::Window) -> bool {
    if !cfg!(target_os = "linux") {
        return false;
    }
    let server = matches!(window.window_decorations(), gpui::Decorations::Server);
    SERVER_FALLBACK.swap(server, std::sync::atomic::Ordering::Relaxed) != server
}

/// Hydra runs in Hyprland. It takes over the decorations but draws only a
/// border, so no system title bar holds the app's name: the main window keeps
/// its mark (not the buttons: its users close, move and resize windows from
/// the keyboard). It also tiles every window that isn't fixed in size or
/// opened over another one.
pub fn hyprland() -> bool {
    static FLAG: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *FLAG.get_or_init(|| {
        cfg!(target_os = "linux")
            && std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|desktop| {
                desktop
                    .split(':')
                    .any(|name| name.eq_ignore_ascii_case("hyprland"))
            })
    })
}

/// The Linux windows' decorations (Windows draws its own caption buttons).
pub fn window_decorations() -> Option<gpui::WindowDecorations> {
    (!cfg!(windows)).then(|| {
        if native_decorations() {
            gpui::WindowDecorations::Server
        } else {
            gpui::WindowDecorations::Client
        }
    })
}

/// `downloadsPath`'s default: the system Downloads folder.
pub fn default_downloads_path() -> String {
    crate::game::default_downloads_path()
}

/// Merge `patch` into the preferences. Returns the stored preferences.
pub fn update(patch: Map<String, Value>, cx: &mut App) -> Map<String, Value> {
    apply(patch, &[], cx)
}

/// The keys leave the preferences.
pub fn remove(keys_to_remove: &[&str], cx: &mut App) -> Map<String, Value> {
    apply(Map::new(), keys_to_remove, cx)
}

fn apply(patch: Map<String, Value>, removed: &[&str], cx: &mut App) -> Map<String, Value> {
    let db = app::db();
    let current = get();
    if let Some(language) = patch
        .get("language")
        .and_then(Value::as_str)
        .filter(|l| !l.is_empty())
    {
        // the language, on the account too
        let _ = db.put_utf8(keys::LANGUAGE, language);
        app::set_language(language, cx);
        let api = app::api();
        if api.is_logged_in() {
            let language = language.to_string();
            std::thread::spawn(move || {
                let _ = api.patch(
                    "/profile",
                    &json!({ "language": language }),
                    hydra_core::api::Options::default(),
                );
            });
        }
    }
    // games keep their Wine prefix, pinned before the default changes
    if cfg!(target_os = "linux")
        && patch.contains_key("defaultWinePrefixPath")
        && patch.get("defaultWinePrefixPath") != current.get("defaultWinePrefixPath")
    {
        pin_wine_prefixes(&db, &current);
    }
    let usage_data = patch
        .get(super::analytics::PREF)
        .and_then(Value::as_bool)
        .filter(|on| *on != super::analytics::enabled(&current));
    if let Some(enabled) = usage_data {
        super::analytics::set_enabled(enabled);
    }
    let mut merged = current;
    for (key, value) in patch.clone() {
        merged.insert(key, value);
    }
    for key in removed {
        merged.remove(*key);
    }
    for (key, value) in download_directories::preferences_for(&merged, &default_downloads_path()) {
        merged.insert(key, value);
    }
    let _ = db.put(keys::USER_PREFERENCES, &merged);
    if usage_data.is_some() {
        crate::hydra_cloud::usage_data_changed(cx);
    }
    let mut changed = patch;
    for key in removed {
        changed.insert(key.to_string(), Value::Null);
    }
    // the download manager's speed limit and the torrent network interface
    // (on a worker: the engine may answer slowly)
    if let Some(manager) = super::downloads::manager() {
        let limit = changed
            .contains_key("maxDownloadSpeedBytesPerSecond")
            .then(|| speed_limit(&merged));
        let binding = changed
            .contains_key("torrentNetworkInterface")
            .then(|| super::torrent::stored_binding(&merged));
        if limit.is_some() || binding.is_some() {
            std::thread::spawn(move || {
                if let Some(limit) = limit {
                    manager.set_speed_limit(limit);
                }
                if let Some(binding) = binding {
                    manager.set_network_interface(binding);
                }
            });
        }
    }
    // what the controllers do while Big Picture is closed
    if BigPicturePreferences::reads_controllers(&changed) {
        crate::controllers::on_preferences_updated(cx);
    }
    // the screenshot capture settings
    crate::screenshots::on_preferences_updated(&changed);
    // the game pages' sponsored prices
    crate::game::side_prices::on_preferences_updated(&merged);
    // clearing the RetroAchievements web API key forgets the emulator account
    hydra_emulators::ra_credentials::on_preferences_patched(&db, &changed);
    // emulator achievement tracking (emulator config files: on a worker)
    {
        use hydra_emulators::souvenir_config as souvenirs;
        let change = souvenirs::tracking_change(
            &changed,
            &merged,
            app::session(cx).read(cx).has_subscription,
            souvenirs::platform(),
        );
        if change != souvenirs::TrackingChange::None {
            let db = db.clone();
            std::thread::spawn(move || souvenirs::apply_tracking_change(&db, change));
        }
    }
    cx.refresh_windows();
    merged
}

/// The speed limit: a positive finite number of bytes, floored.
pub fn speed_limit(prefs: &Map<String, Value>) -> Option<u64> {
    prefs
        .get("maxDownloadSpeedBytesPerSecond")
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite() && *v > 0.0)
        .map(|v| v.floor() as u64)
}

/// For every game: a Windows executable without its own prefix keeps the
/// one the old default gave it.
fn pin_wine_prefixes(db: &hydra_db::Db, old: &Map<String, Value>) {
    let Some(roots) = hydra_launch::wine::Roots::current() else {
        return;
    };
    let games = db.entries::<Value>(keys::GAMES).unwrap_or_default();
    for (key, game) in games {
        let text = |field: &str| {
            game.get(field)
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
        };
        if text("winePrefixPath").is_some() {
            continue;
        }
        let Some(executable) = text("executablePath") else {
            continue;
        };
        let is_exe = std::path::Path::new(executable)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"));
        let Some(object_id) = text("objectId") else {
            continue;
        };
        if !is_exe {
            continue;
        }
        if let Some(prefix) =
            hydra_launch::wine::default_prefix_for_game(&roots, Some(old), object_id)
        {
            let prefix = prefix.to_string_lossy().into_owned();
            let _ = hydra_core::library_actions::update_game_record(db, &key, |g| {
                g.insert("winePrefixPath".into(), json!(prefix));
            });
        }
    }
}

/// `HYDRA_DEV_PREFS=<JSON object>`: merged into userPreferences at startup
/// (test data copies only), e.g. `{"classicsUseHeroLayout":true}`.
pub fn dev_seed() {
    let Some(patch) = std::env::var("HYDRA_DEV_PREFS")
        .ok()
        .and_then(|v| serde_json::from_str::<Map<String, Value>>(&v).ok())
    else {
        return;
    };
    let mut prefs = get();
    prefs.extend(patch);
    let _ = app::db().put(keys::USER_PREFERENCES, &prefs);
}
