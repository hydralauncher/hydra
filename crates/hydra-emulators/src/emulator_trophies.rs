//! What the emulators' trophy watchers share: whether the game has a
//! trophy catalogue yet and the merge into Hydra's achievements (through
//! the app's achievement watcher), and the session's handle on a running
//! watcher.

use hydra_core::achievement_store::{self, StoredUnlock};
use hydra_core::achievement_watcher::{self, MergeOptions};
use hydra_core::api::{ApiError, HydraApi};
use hydra_db::Db;
use serde_json::Value;

/// A trophy watcher an emulator session runs (shadPS4's or RPCS3's):
/// `finish` stops it after a last read.
pub trait TrophyWatcher: Send {
    fn finish(self: Box<Self>);
}

fn text<'a>(game: &'a Value, key: &str) -> &'a str {
    game.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// The memory's definitions, else the API's.
pub fn has_catalogue(api: &HydraApi, db: &Db, game: &Value) -> Result<bool, ApiError> {
    let (shop, object_id) = (text(game, "shop"), text(game, "objectId"));
    let memory = achievement_store::memory();
    if memory
        .get(shop, object_id)
        .is_some_and(|c| !c.definitions.is_empty())
    {
        return Ok(true);
    }
    achievement_store::game_achievement_data(api, db, memory, shop, object_id, false)
        .map(|catalogue| !catalogue.is_empty())
}

/// The merge through the app's achievement watcher: how many were new (0
/// before it started).
pub fn merge(
    game: &Value,
    unlocks: Vec<StoredUnlock>,
    publish: bool,
    options: MergeOptions,
) -> Result<usize, ApiError> {
    match achievement_watcher::shared() {
        Some(watcher) => watcher.merge_unlocks(
            text(game, "shop"),
            text(game, "objectId"),
            unlocks,
            publish,
            options,
        ),
        None => Ok(0),
    }
}
