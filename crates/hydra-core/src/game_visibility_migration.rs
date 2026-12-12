//! The game visibility migration: the games saved before the visibility
//! rename keep their state under the new names. `hide` becomes
//! `isHiddenFromOthers` and `isHidden` becomes `isConcealed` (a record
//! that already has a new field keeps it), the old keys go, and the
//! completed marker lands in the same batch, so it runs once; a failed
//! write leaves the marker unset and it runs again on the next start.

use hydra_db::{Batch, Db, keys};
use serde_json::{Map, Value};

/// The completed marker's sublevel, the same as in the Electron app's
/// LevelDB layout.
pub const MIGRATION_SUBLEVEL: &str = "game-visibility-rename-migration";
const COMPLETED: &str = "completed";

/// A missing or null value takes the fallback.
fn present(value: Option<Value>) -> Option<Value> {
    value.filter(|v| !v.is_null())
}

/// The record under the new names.
fn migrated(mut game: Map<String, Value>) -> Map<String, Value> {
    let hide = game.remove("hide");
    let is_hidden = game.remove("isHidden");
    let hidden_from_others = present(game.get("isHiddenFromOthers").cloned())
        .or_else(|| present(hide))
        .unwrap_or(Value::Bool(false));
    let concealed = present(game.get("isConcealed").cloned())
        .or_else(|| present(is_hidden))
        .unwrap_or(Value::Bool(false));
    game.insert("isHiddenFromOthers".into(), hidden_from_others);
    game.insert("isConcealed".into(), concealed);
    game
}

/// Ok(true) when it ran, Ok(false) when it had already run.
pub fn migrate(db: &Db) -> Result<bool, hydra_db::Error> {
    if db.get_in::<Value>(MIGRATION_SUBLEVEL, COMPLETED) == Some(Value::Bool(true)) {
        return Ok(false);
    }
    let mut batch = Batch::default();
    for (key, game) in db.entries::<Value>(keys::GAMES)? {
        let Value::Object(game) = game else { continue };
        // Only records that still have an old key.
        if !game.contains_key("hide") && !game.contains_key("isHidden") {
            continue;
        }
        batch.put_in(keys::GAMES, &key, &Value::Object(migrated(game)))?;
    }
    batch.put_in(MIGRATION_SUBLEVEL, COMPLETED, &true)?;
    db.write(batch)?;
    Ok(true)
}

/// Runs once at startup, before the library is read. A failure is logged
/// and retried on the next start.
pub fn run_startup_migration(db: &Db) {
    match migrate(db) {
        Ok(true) => log::info!("[library] game visibility fields migrated"),
        Ok(false) => {}
        Err(error) => log::error!("[library] game visibility migration: {error}"),
    }
}
