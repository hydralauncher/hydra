//! Where a game's saves live on this machine ([`PathContext`]) and the
//! environment id for it.

use std::path::Path;

use serde_json::Value;

use crate::ctx::{game_str, Ctx};
use crate::environment::{self, EnvironmentInput, PrefixGenerationOverride, PrefixIdentityMode};
use crate::error::Result;
use crate::model::GameId;
use crate::paths;
use crate::steam::{self, StoreUserContext};

#[derive(Clone, Debug, PartialEq)]
pub struct PathContext {
    pub shop: String,
    pub object_id: String,
    pub platform: String,
    pub home_dir: String,
    pub documents_dir: Option<String>,
    pub app_data_dir: Option<String>,
    pub executable_path: Option<String>,
    pub wine_prefix_path: Option<String>,
    pub steam_path: Option<String>,
    pub store_user_context: StoreUserContext,
}

impl PathContext {
    pub fn game_id(&self) -> GameId {
        GameId::new(&self.shop, &self.object_id)
    }

    /// Linux or macOS running a Windows executable through Wine/Proton.
    pub fn uses_windows_compatibility(&self) -> bool {
        runs_through_wine(&self.platform, self.executable_path.as_deref())
    }
}

fn runs_through_wine(platform: &str, executable_path: Option<&str>) -> bool {
    matches!(platform, "linux" | "mac")
        && executable_path.is_some_and(|p| p.to_lowercase().ends_with(".exe"))
}

#[derive(Clone, Debug)]
pub struct GameContext {
    pub game: Option<Value>,
    pub environment_id: String,
    pub path_context: PathContext,
    pub prefix_identity_mode: PrefixIdentityMode,
}

#[derive(Clone, Debug, Default)]
pub struct Overrides {
    pub executable_path: Option<String>,
    /// `Some(None)` clears the prefix.
    pub wine_prefix_path: Option<Option<String>>,
    pub prefix_generation_override: Option<PrefixGenerationOverride>,
}

type PrefixResolver = Box<dyn Fn(Option<&Value>, &str) -> Option<String> + Send + Sync>;
static DEFAULT_PREFIX: std::sync::OnceLock<PrefixResolver> = std::sync::OnceLock::new();

/// The prefix of a game without its own (the per-game default prefix): the
/// app registers it (hydra-launch knows the prefix folders).
pub fn set_default_prefix_resolver(resolver: PrefixResolver) {
    let _ = DEFAULT_PREFIX.set(resolver);
}

type EpicPrefixResolver = Box<dyn Fn(&Value) -> std::result::Result<String, String> + Send + Sync>;
static MANAGED_EPIC_PREFIX: std::sync::OnceLock<EpicPrefixResolver> = std::sync::OnceLock::new();

/// The owner and artifact prefix a managed Epic install runs in, not the
/// per-game default (the app registers it; hydra-epic knows the prefix
/// layout). An error fails the context.
pub fn set_managed_epic_prefix_resolver(resolver: EpicPrefixResolver) {
    let _ = MANAGED_EPIC_PREFIX.set(resolver);
}

/// A managed Epic install: an Epic game with an `epicInstallation`.
fn is_managed_epic(shop: &str, game: Option<&Value>) -> bool {
    shop == "epic"
        && game
            .and_then(|g| g.get("epicInstallation"))
            .is_some_and(|i| !i.is_null())
}

/// Whether the prefix has the files every Wine prefix has.
pub fn validate_wine_prefix(prefix: &str) -> bool {
    let root = Path::new(prefix);
    ["system.reg", "user.reg", "userdef.reg"]
        .iter()
        .all(|f| root.join(f).is_file())
        && ["dosdevices", "drive_c"]
            .iter()
            .all(|d| root.join(d).is_dir())
}

pub fn game_context(
    ctx: &Ctx,
    game_id: &GameId,
    overrides: Option<&Overrides>,
) -> Result<GameContext> {
    let game = ctx.cloud_save_game(game_id);
    let shop = game_id.shop.as_str();
    let steam_path = if shop == "epic" {
        None
    } else {
        steam::steam_location()
    };
    let store_user_context = match (&steam_path, shop) {
        (Some(path), "steam") => steam::store_user_context(path),
        _ => StoreUserContext::default(),
    };
    let platform = paths::platform();
    // An emulator game's saves follow the emulator, not the game record.
    let emulator_kind = crate::emulator::provider_kind(game.as_ref());
    let emulator = crate::emulator::provider_for(game.as_ref());
    let executable_path = if emulator_kind.is_some() {
        emulator.as_ref().and_then(|p| p.executable_path())
    } else {
        overrides
            .and_then(|o| o.executable_path.clone())
            .or_else(|| game_str(game.as_ref(), "executablePath").map(str::to_string))
    };
    let uses_windows_compatibility =
        emulator_kind.is_none() && runs_through_wine(platform, executable_path.as_deref());
    // The override, else a managed Epic install's owner/artifact prefix,
    // else the game's prefix, else its default one.
    let managed_epic = MANAGED_EPIC_PREFIX
        .get()
        .filter(|_| is_managed_epic(shop, game.as_ref()));
    let wine_prefix_path = if uses_windows_compatibility {
        match overrides.and_then(|o| o.wine_prefix_path.clone()) {
            Some(value) => value,
            None if managed_epic.is_some() => {
                let resolve = managed_epic.expect("checked");
                let record = game.as_ref().expect("a managed Epic record");
                Some(resolve(record).map_err(crate::error::Error::new)?)
            }
            None => game_str(game.as_ref(), "winePrefixPath")
                .filter(|p| !p.is_empty())
                .map(str::to_string)
                .or_else(|| {
                    DEFAULT_PREFIX
                        .get()
                        .and_then(|resolve| resolve(game.as_ref(), &game_id.object_id))
                }),
        }
    } else {
        None
    };
    let home_dir = paths::home_dir();
    let documents_dir = paths::documents_dir();
    let app_data_dir = paths::app_data_dir();
    let wine_prefix_is_valid = wine_prefix_path
        .as_deref()
        .is_some_and(validate_wine_prefix);
    let environment = environment::resolve_environment(
        ctx,
        &EnvironmentInput {
            platform,
            home_dir: &home_dir,
            documents_dir: documents_dir.as_deref(),
            app_data_dir: app_data_dir.as_deref(),
            executable_path: executable_path.as_deref(),
            wine_prefix_path: wine_prefix_path.as_deref(),
            steam_path: steam_path.as_deref(),
        },
        wine_prefix_is_valid,
        overrides.and_then(|o| o.prefix_generation_override.as_ref()),
    );
    let mut environment_id = environment.environment_id.clone();
    if let (Some(game), Some(_)) = (game.as_ref(), emulator_kind) {
        // An unregistered provider has no key.
        let key = emulator.as_ref().map(|p| p.environment_key(game));
        environment_id = crate::emulator::environment_id(&environment_id, key.as_deref());
    }
    if wine_prefix_is_valid && environment.prefix_identity_mode != PrefixIdentityMode::Marker {
        log::warn!(
            "[Cloud Save] Wine prefix marker unavailable; using degraded identity ({})",
            environment.prefix_identity_mode.as_str()
        );
    }
    Ok(GameContext {
        game,
        environment_id,
        path_context: PathContext {
            shop: game_id.shop.clone(),
            object_id: game_id.object_id.clone(),
            platform: platform.to_string(),
            home_dir: environment.home_dir,
            documents_dir: environment.documents_dir,
            app_data_dir: environment.app_data_dir,
            executable_path: environment.executable_path,
            wine_prefix_path: environment.wine_prefix_path,
            steam_path: environment.steam_path,
            store_user_context,
        },
        prefix_identity_mode: environment.prefix_identity_mode,
    })
}

pub fn assert_environment_current(
    ctx: &Ctx,
    game_id: &GameId,
    expected: &str,
) -> Result<GameContext> {
    let current = game_context(ctx, game_id, None)?;
    if current.environment_id != expected {
        return Err("cloud_save_environment_changed_during_sync".into());
    }
    Ok(current)
}
