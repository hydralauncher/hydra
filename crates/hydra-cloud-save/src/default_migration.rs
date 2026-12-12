//! The automatic sync startup migrations: [`migrate_automatic_sync_defaults`]
//! moves Steam games to the cloud save v2 default,
//! [`migrate_emulator_defaults`] does the same for the classics with an
//! emulator provider (RetroArch, RPCS3). Each runs once: the stored v2
//! settings go away (so v2's "on unless stored false" default applies) and
//! the completed marker lands in the same batch.
//!
//! The legacy `automaticCloudSync` flag on those games is left as it is:
//! Hydra has no legacy cloud saves, and the mode rules (`automatic::read_mode`)
//! don't read it.

use hydra_db::{keys, Batch, Db};
use serde_json::Value;

use crate::eligibility::emulator_provider;

/// The sublevel of the migration markers.
pub const MIGRATION_SUBLEVEL: &str = "cloud-save-v2-default-migration";
/// The Steam defaults migration's marker.
const DEFAULTS_COMPLETED: &str = "completed";
/// The emulator defaults migration's marker.
const EMULATORS_COMPLETED: &str = "emulators-v2-completed";

fn completed(db: &Db, key: &str) -> bool {
    db.get_in::<Value>(MIGRATION_SUBLEVEL, key)
        .and_then(|v| v.as_bool())
        == Some(true)
}

fn shop(game: &Value) -> &str {
    game.get("shop").and_then(Value::as_str).unwrap_or_default()
}

/// Deletes the settings and writes the marker, in one batch.
fn commit(
    db: &Db,
    settings_to_delete: &[String],
    completed_key: &str,
) -> Result<(), hydra_db::Error> {
    let mut batch = Batch::default();
    for key in settings_to_delete {
        batch.delete_in(keys::CLOUD_SAVE_AUTOMATIC_SYNC_SETTINGS, key);
    }
    batch.put_in(MIGRATION_SUBLEVEL, completed_key, &true)?;
    db.write(batch)
}

/// Every stored v2 setting under a `steam:` key goes away. Ok(true) when it
/// ran.
pub fn migrate_automatic_sync_defaults(db: &Db) -> Result<bool, hydra_db::Error> {
    if completed(db, DEFAULTS_COMPLETED) {
        return Ok(false);
    }
    let settings = db.entries::<Value>(keys::CLOUD_SAVE_AUTOMATIC_SYNC_SETTINGS)?;
    let delete: Vec<String> = settings
        .into_iter()
        .map(|(key, _)| key)
        .filter(|key| key.starts_with("steam:"))
        .collect();
    commit(db, &delete, DEFAULTS_COMPLETED)?;
    Ok(true)
}

/// The stored v2 settings of the games with an emulator provider that are
/// `true` go away (a stored `false` stays). Ok(true) when it ran.
pub fn migrate_emulator_defaults(db: &Db) -> Result<bool, hydra_db::Error> {
    if completed(db, EMULATORS_COMPLETED) {
        return Ok(false);
    }
    let games = db.entries::<Value>(keys::GAMES)?;
    let settings = db.entries::<Value>(keys::CLOUD_SAVE_AUTOMATIC_SYNC_SETTINGS)?;
    let eligible_keys: std::collections::HashSet<String> = games
        .into_iter()
        .filter(|(_, game)| {
            emulator_provider(shop(game), game.get("platform").and_then(Value::as_str)).is_some()
        })
        .map(|(key, _)| key)
        .collect();
    let delete: Vec<String> = settings
        .into_iter()
        .filter(|(key, enabled)| eligible_keys.contains(key) && enabled.as_bool() == Some(true))
        .map(|(key, _)| key)
        .collect();
    commit(db, &delete, EMULATORS_COMPLETED)?;
    Ok(true)
}

/// Both migrations, Steam first. A failure is logged and retried on the next
/// start (the marker only lands with the batch).
pub fn run_startup_migrations(db: &Db) {
    match migrate_automatic_sync_defaults(db) {
        Ok(true) => log::info!("[cloud-save] automatic sync defaults migrated"),
        Ok(false) => {}
        Err(error) => log::error!("[cloud-save] automatic sync defaults migration: {error}"),
    }
    match migrate_emulator_defaults(db) {
        Ok(true) => log::info!("[cloud-save] emulator automatic sync defaults migrated"),
        Ok(false) => {}
        Err(error) => log::error!("[cloud-save] emulator defaults migration: {error}"),
    }
}
