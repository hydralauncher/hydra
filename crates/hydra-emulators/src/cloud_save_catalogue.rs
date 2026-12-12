//! The half of the catalogue title ids that needs the app: asking the API
//! for a game's title ids, reading them back from this run or the shop
//! details cache and writing them into that cache. Shared by the
//! disc-based emulators' providers (RPCS3, shadPS4); the rules are
//! `hydra_cloud_save::catalogue_title_ids`.

use hydra_cloud_save::catalogue_title_ids as policy;
use hydra_core::api::{HydraApi, Options};
use hydra_db::{Db, keys};
use serde_json::{Value, json};

fn game_str<'a>(game: &'a Value, key: &str) -> &'a str {
    game.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// The game's cached shop details (every language).
fn cached_entries(db: &Db, game: &Value) -> Vec<(String, Value)> {
    let prefix = format!(
        "{}:",
        keys::game(game_str(game, "shop"), game_str(game, "objectId"))
    );
    db.entries_with_prefix::<Value>(keys::GAME_SHOP_CACHE, &prefix)
        .unwrap_or_default()
}

/// The ids this run learned, else the SKUs of the cached shop details (as
/// stored).
pub fn read_cached_title_ids(db: &Db, game: &Value) -> Vec<String> {
    policy::remembered_catalogue_title_ids(game)
        .unwrap_or_else(|| policy::title_ids_from_cached_details(game, &cached_entries(db, game)))
}

/// Sets the SKUs of every cached shop details entry of the game, its
/// descriptions, artwork and the rest kept.
fn cache_title_ids(db: &Db, game: &Value, ids: &[String]) {
    let object_id = game_str(game, "objectId");
    let skus = policy::normalize_catalogue_title_ids(ids.iter().map(String::as_str));
    for (key, mut details) in cached_entries(db, game) {
        if details.get("objectId").and_then(Value::as_str) != Some(object_id) {
            continue;
        }
        if let Some(object) = details.as_object_mut() {
            object.insert("skus".into(), json!(skus));
            let _ = db.put_in(keys::GAME_SHOP_CACHE, &key, &details);
        }
    }
}

/// `POST /games/shop-details` for the game's launchbox entry. `None` when
/// the request fails, empty when the catalogue answered with none; found
/// ids are remembered for the run and kept in the shop details cache.
pub fn fetch_title_ids(api: &HydraApi, db: &Db, game: &Value) -> Option<Vec<String>> {
    let object_id = game_str(game, "objectId");
    let entries = api
        .post(
            "/games/shop-details",
            &json!({ "shop": "launchbox", "objectIds": [object_id] }),
            Options::public(),
        )
        .ok()?;
    let ids = policy::title_ids_from_entries(&entries, object_id);
    if !ids.is_empty() {
        policy::remember_catalogue_title_ids(game, &ids);
        cache_title_ids(db, game, &ids);
    }
    Some(ids)
}
