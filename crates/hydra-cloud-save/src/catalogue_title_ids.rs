//! The title ids of every version of a game (regions, editions) as the
//! catalogue lists them in its shop details `skus`, shared by the disc-based
//! emulators (RPCS3, shadPS4). The rules and this run's memory; asking the
//! API and writing the shop details cache need the app's handles, so they
//! are `hydra_emulators::cloud_save_catalogue`.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use serde_json::Value;

fn alphanumeric_upper(value: &str) -> String {
    value
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_uppercase()
}

/// `^([A-Z]{4}\d{5})[A-Z]*$` once everything but letters and digits is
/// dropped and the rest uppercased.
pub fn normalize_catalogue_title_id(value: &str) -> Option<String> {
    let normalized = alphanumeric_upper(value);
    let b = normalized.as_bytes();
    let prefix = b.len() >= 9
        && b[..4].iter().all(u8::is_ascii_uppercase)
        && b[4..9].iter().all(u8::is_ascii_digit);
    (prefix && b[9..].iter().all(u8::is_ascii_uppercase)).then(|| normalized[..9].to_string())
}

/// Each value normalized, once each (first seen order), the ones that aren't
/// title ids dropped.
pub fn normalize_catalogue_title_ids<'a>(ids: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for id in ids.into_iter().filter_map(normalize_catalogue_title_id) {
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

/// The launchbox entry's SKUs, normalized.
pub fn title_ids_from_entries(entries: &Value, object_id: &str) -> Vec<String> {
    let entry = entries.as_array().and_then(|entries| {
        entries.iter().find(|e| {
            e.get("objectId").and_then(Value::as_str) == Some(object_id)
                && e.get("shop").and_then(Value::as_str) == Some("launchbox")
        })
    });
    normalize_catalogue_title_ids(
        entry
            .and_then(|e| e.get("skus"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str),
    )
}

fn remembered() -> &'static Mutex<HashMap<String, Vec<String>>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Vec<String>>>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

fn game_str<'a>(game: &'a Value, key: &str) -> &'a str {
    game.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn catalogue_key(game: &Value) -> String {
    serde_json::to_string(&[game_str(game, "shop"), game_str(game, "objectId")]).unwrap_or_default()
}

/// The ids this run learned for the game.
pub fn remember_catalogue_title_ids(game: &Value, title_ids: &[String]) {
    let ids = normalize_catalogue_title_ids(title_ids.iter().map(String::as_str));
    remembered()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(catalogue_key(game), ids);
}

/// The ids remembered for `game` this run.
pub fn remembered_catalogue_title_ids(game: &Value) -> Option<Vec<String>> {
    remembered()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&catalogue_key(game))
        .cloned()
}

/// The SKUs of the shop details cached for the game (any language), as
/// stored.
pub fn title_ids_from_cached_details(game: &Value, entries: &[(String, Value)]) -> Vec<String> {
    let object_id = game_str(game, "objectId");
    let prefix = format!("{}:{}:", game_str(game, "shop"), object_id);
    entries
        .iter()
        .filter(|(key, details)| {
            key.starts_with(&prefix)
                && details.get("objectId").and_then(Value::as_str) == Some(object_id)
        })
        .flat_map(|(_, details)| {
            details
                .get("skus")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_string)
        })
        .collect()
}
