//! Which games use cloud saves v2.
//!
//! Emulator games are synced through the provider `hydra-emulators`
//! registers for them (`crate::emulator`); a game whose provider isn't
//! registered isn't synced (see `is_v2_supported`).

use serde_json::Value;

use crate::recompilation;

/// The RetroArch platform of a game platform (shared with the game page's
/// cloud save UI).
pub fn retroarch_platform(platform: Option<&str>) -> Option<&'static str> {
    hydra_core::cloud_save_visibility::retroarch_platform(platform)
}

/// The emulator provider of a game (shared with the game page's cloud save
/// UI).
pub fn emulator_provider(shop: &str, platform: Option<&str>) -> Option<&'static str> {
    hydra_core::cloud_save_visibility::cloud_save_emulator_provider(shop, platform)
}

/// The emulators whose games are discs and the emulation system each one
/// runs.
const DISC_PROVIDER_SYSTEMS: &[(&str, &str)] = &[("rpcs3", "ps3"), ("shadps4", "ps4")];

/// The disc-based emulator providers.
pub fn disc_providers() -> impl Iterator<Item = &'static str> {
    DISC_PROVIDER_SYSTEMS.iter().map(|(provider, _)| *provider)
}

/// The emulation systems ("ps3", "ps4") whose emulator settings hold a disc
/// emulator's save location.
pub fn disc_systems() -> impl Iterator<Item = &'static str> {
    DISC_PROVIDER_SYSTEMS.iter().map(|(_, system)| *system)
}

pub fn is_disc_provider(provider: Option<&str>) -> bool {
    provider.is_some_and(|p| disc_providers().any(|d| d == p))
}

pub fn disc_provider(shop: &str, platform: Option<&str>) -> Option<&'static str> {
    emulator_provider(shop, platform).filter(|p| is_disc_provider(Some(p)))
}

/// [`disc_provider`] of a game record.
pub fn disc_provider_of(game: &Value) -> Option<&'static str> {
    disc_provider(
        game.get("shop").and_then(Value::as_str).unwrap_or_default(),
        game.get("platform").and_then(Value::as_str),
    )
}

/// The emulation system ("ps3", "ps4") whose emulator settings configure the
/// provider.
pub fn disc_provider_system(provider: &str) -> Option<&'static str> {
    DISC_PROVIDER_SYSTEMS
        .iter()
        .find(|(p, _)| *p == provider)
        .map(|(_, system)| *system)
}

/// The first `cloud_save_<disc provider>_<code>` in an error message.
pub fn disc_error_code(message: &str) -> Option<String> {
    let word = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_';
    message
        .match_indices("cloud_save_")
        .find_map(|(at, prefix)| {
            let rest = &message[at + prefix.len()..];
            disc_providers().find_map(|provider| {
                let code = rest.strip_prefix(provider)?.strip_prefix('_')?;
                let len = code.bytes().take_while(|&b| word(b)).count();
                (len > 0)
                    .then(|| message[at..at + prefix.len() + provider.len() + 1 + len].to_string())
            })
        })
}

pub fn disc_wrong_game_error_code(provider: &str) -> String {
    format!("cloud_save_{provider}_save_wrong_game")
}
pub fn is_v2_eligible(shop: &str, platform: Option<&str>, object_id: &str) -> bool {
    shop == "steam"
        || shop == "epic"
        || shop == "custom"
        || emulator_provider(shop, platform).is_some()
        || recompilation::parse_cloud_save_object_id(shop, object_id).is_some()
}

/// Eligible and runnable: an emulator game needs its provider registered, a
/// recompilation port the ports' provider.
pub fn is_v2_supported(shop: &str, platform: Option<&str>, object_id: &str) -> bool {
    is_v2_eligible(shop, platform, object_id)
        && emulator_provider(shop, platform).is_none_or(crate::emulator::is_registered)
        && (recompilation::parse_cloud_save_object_id(shop, object_id).is_none()
            || recompilation::is_registered())
}

pub fn access_action(is_authenticated: bool, has_subscription: bool) -> &'static str {
    if !is_authenticated {
        "sign-in"
    } else if !has_subscription {
        "paywall"
    } else {
        "open"
    }
}

/// The hero's cloud save mode: "v2" or None (Hydra has no legacy cloud saves;
/// hydra-core's `cloud_save_visibility` has the emulation saves button).
pub fn hero_mode(shop: &str, platform: Option<&str>) -> Option<&'static str> {
    match shop {
        "steam" | "epic" | "custom" => Some("v2"),
        "launchbox" if emulator_provider(shop, platform).is_some() => Some("v2"),
        _ => None,
    }
}

/// Whether a PC game has an executable to sync for.
pub fn has_executable_selection(shop: &str, executable_path: Option<&str>) -> bool {
    executable_path.is_some_and(|p| !p.is_empty()) || shop == "launchbox"
}

/// Whether the game has what a sync needs: emulator games need their ROM
/// (RetroArch) or a disc (the disc-based emulators).
pub fn has_executable_selection_for(game: &Value) -> bool {
    let shop = game.get("shop").and_then(Value::as_str).unwrap_or_default();
    let platform = game.get("platform").and_then(Value::as_str);
    match emulator_provider(shop, platform) {
        Some("retroarch") => selected_retroarch_rom_path(game).is_some(),
        provider if is_disc_provider(provider) => has_cloud_save_disc(game),
        _ => has_executable_selection(shop, game.get("executablePath").and_then(Value::as_str)),
    }
}

fn discs(game: &Value) -> impl Iterator<Item = &Value> {
    game.get("discs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

fn disc_path(disc: &Value) -> Option<&str> {
    disc.get("path").and_then(Value::as_str)
}

fn is_port(disc: &Value) -> bool {
    disc.get("recompilationSlug")
        .and_then(Value::as_str)
        .is_some_and(|s| !s.is_empty())
}

/// The ROM paths (recompilation ports left out).
pub fn retroarch_rom_paths(game: &Value) -> Vec<String> {
    discs(game)
        .filter(|d| !is_port(d))
        .filter_map(disc_path)
        .map(str::to_string)
        .collect()
}

pub fn selected_retroarch_rom_path(game: &Value) -> Option<String> {
    let roms = retroarch_rom_paths(game);
    let selected = game.get("selectedDiscPath");
    let selects_port = discs(game).any(|d| {
        is_port(d) && disc_path(d).is_some() && selected.and_then(Value::as_str) == disc_path(d)
    });
    match selected {
        _ if selects_port => (roms.len() == 1).then(|| roms[0].clone()),
        Some(Value::Null) => None,
        Some(Value::String(path)) => roms.contains(path).then(|| path.clone()),
        _ => (roms.len() == 1).then(|| roms[0].clone()),
    }
}

/// A disc with a path. A recompilation port's disc is the port's own game, so
/// the emulator has no disc there.
pub fn has_cloud_save_disc(game: &Value) -> bool {
    discs(game).any(|d| !is_port(d) && disc_path(d).is_some_and(|p| !p.trim().is_empty()))
}
