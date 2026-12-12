//! The Steam shortcut actions in the app (check, create, delete):
//! `hydra_core::steam_shortcuts` on worker threads with the database, the
//! Hydra API (the game's shop assets) and the shared HTTP client for the
//! artwork. The game options modal and the
//! game menu call these; `HYDRA_STEAM_PATH` points them at a fixture copy.

use std::path::PathBuf;
use std::sync::Arc;

use gpui::App;
use hydra_core::api::HydraApi;
use hydra_core::steam_shortcuts::{self, CreateEnv};
use hydra_db::{Db, keys};
use serde_json::{Map, Value};

use crate::app::{self, tr};
use crate::components::toast;

type Obj = Map<String, Value>;

/// The database and API, taken on the UI thread for the worker.
#[derive(Clone)]
pub struct Handles {
    db: Arc<Db>,
    api: Arc<HydraApi>,
}

impl Handles {
    /// On the UI thread.
    pub fn take() -> Option<Self> {
        Some(Self {
            db: app::db(),
            api: app::api(),
        })
    }
}

fn steam() -> Option<PathBuf> {
    hydra_core::steam_apps::steam_location()
}

/// Whether the game has a Steam shortcut (blocking). Errors read as "no
/// shortcut".
pub fn check_blocking(handles: Option<&Handles>, shop: &str, object_id: &str) -> bool {
    let Some(handles) = handles else {
        return false;
    };
    steam_shortcuts::check(&handles.db, steam().as_deref(), shop, object_id).unwrap_or_else(
        |error| {
            log::error!("Failed to check the Steam shortcut: {error}");
            false
        },
    )
}

/// The shop assets cached for 8 hours, else the API (the cache when the API
/// fails; an Epic game's defaults resolved), with the picked artwork
/// applied. None for custom games.
fn game_assets(handles: &Handles, shop: &str, object_id: &str) -> Option<Obj> {
    if shop == "custom" {
        return None;
    }
    let key = keys::game(shop, object_id);
    let cached: Option<Obj> = handles.db.get_in(keys::GAME_SHOP_ASSETS, &key);
    // the stale cache when the API fails
    let mut assets = crate::services::game_assets::get_game_assets(
        &handles.db,
        &handles.api,
        shop,
        object_id,
        false,
    )
    .or(cached)?;
    let selection: Option<Value> = handles.db.get_in(keys::ARTWORK_SELECTION, &key);
    steam_shortcuts::compose_with_artwork(&mut assets, selection.as_ref());
    Some(assets)
}

fn fetch(url: &str) -> Option<Vec<u8>> {
    hydra_store::http_client()
        .get(url)
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.bytes())
        .ok()
        .map(|b| b.to_vec())
}

/// `~/.local/share/Steam`, for the shortcut's Wine prefix (the fixture in
/// tests).
fn linux_steam_root() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("HYDRA_STEAM_PATH").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(path));
    }
    dirs::home_dir().map(|h| h.join(".local").join("share").join("Steam"))
}

/// Create the Steam shortcut (blocking).
pub fn create_blocking(
    handles: Option<&Handles>,
    shop: &str,
    object_id: &str,
    open_vr: bool,
) -> Result<(), String> {
    let Some(handles) = handles else {
        return Ok(());
    };
    let assets_root = hydra_db::paths::native_user_data()
        .ok_or("no user data folder")?
        .join("Assets");
    let steam = steam();
    let env = CreateEnv {
        steam: steam.as_deref(),
        assets_root: &assets_root,
        shop_assets: game_assets(handles, shop, object_id),
        fetch: &fetch,
        linux_steam_root: linux_steam_root(),
    };
    steam_shortcuts::create(&handles.db, &env, shop, object_id, open_vr)
}

/// Delete the Steam shortcut (blocking).
pub fn delete_blocking(
    handles: Option<&Handles>,
    shop: &str,
    object_id: &str,
) -> Result<bool, String> {
    let Some(handles) = handles else {
        return Ok(false);
    };
    steam_shortcuts::delete(&handles.db, steam().as_deref(), shop, object_id)
}

/// The game menu's Steam shortcut: no VR flag, then the toast. `on_done`
/// runs after it, either way (it clears the menu's in-progress flag).
pub fn create_with_toast(
    shop: &str,
    object_id: &str,
    on_done: impl FnOnce(&mut App) + Send + 'static,
    _cx: &mut App,
) {
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    let handles = Handles::take();
    crate::ui_thread::spawn(
        "create-steam-shortcut",
        move || create_blocking(handles.as_ref(), &shop, &object_id, false),
        move |result, cx| {
            match result {
                Ok(()) => toast::show(
                    toast::Kind::Success,
                    tr("game_details.create_shortcut_success"),
                    Some(tr("game_details.you_might_need_to_restart_steam")),
                    toast::DEFAULT_MS,
                    cx,
                ),
                Err(error) => {
                    log::error!("Failed to create Steam shortcut: {error}");
                    toast::error(tr("game_details.create_shortcut_error"), cx);
                }
            }
            on_done(cx);
            crate::shell::reload_library(cx);
        },
    );
}
