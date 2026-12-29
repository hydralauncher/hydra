use hydra_core::achievement_store::{self, Entry, Memory};
use hydra_core::library::parse_iso_millis;
use hydra_db::keys;
use serde_json::Value;

use crate::app;

pub fn entry(shop: &str, object_id: &str) -> Entry {
    let known = achievement_store::memory()
        .get(shop, object_id)
        .unwrap_or_default();
    if !known.definitions.is_empty() {
        return known;
    }
    let definitions = app::db()
        .get_in::<Value>(keys::GAMES, &keys::game(shop, object_id))
        .and_then(|_| {
            achievement_store::game_achievement_data(
                &app::api(),
                &app::db(),
                &Memory::default(),
                shop,
                object_id,
                true,
            )
            .ok()
        })
        .unwrap_or_default();
    Entry {
        definitions,
        ..known
    }
}

pub fn random(definitions: &[Value]) -> Option<&Value> {
    let visible: Vec<&Value> = definitions
        .iter()
        .filter(|definition| {
            definition
                .get("displayName")
                .and_then(Value::as_str)
                .is_some_and(|title| !title.trim().is_empty())
                && definition.get("hidden").and_then(Value::as_bool) != Some(true)
                && definition.get("hidden").and_then(Value::as_i64) != Some(1)
        })
        .collect();
    let index = uuid::Uuid::new_v4().as_u128() % visible.len().max(1) as u128;
    visible.get(index as usize).copied()
}

#[derive(Clone)]
pub struct Played {
    pub shop: String,
    pub object_id: String,
    pub title: String,
    pub icon: Option<String>,
}

pub fn last_played() -> [Option<Played>; 2] {
    [false, true].map(|classic| {
        let library = app::library();
        let game = library
            .iter()
            .flat_map(|group| &group.members)
            .filter(|game| (game.shop() == "launchbox") == classic && game.shop() != "custom")
            .filter_map(|game| Some((parse_iso_millis(game.str("lastTimePlayed")?)?, game)))
            .max_by_key(|(played, _)| *played)?
            .1;
        Some(Played {
            shop: game.shop().to_string(),
            object_id: game.str("objectId")?.to_string(),
            title: game.str("title")?.to_string(),
            icon: game.str("iconUrl").map(str::to_string),
        })
    })
}
