use gpui::App;
use hydra_core::achievement_store::{self, Entry, Memory};
use hydra_core::achievement_watcher::{UnlockNotice, notification_info, unlock_percentages};
use hydra_db::keys;
use serde_json::Value;

use crate::{app, ui_thread};

pub const GAME_PREFERENCE: &str = "notificationTestGame";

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

pub fn games() -> Vec<(String, String)> {
    let mut games: Vec<(String, String)> = app::library()
        .iter()
        .map(|group| &group.game)
        .filter(|game| game.number("achievementCount").unwrap_or(0.0) > 0.0)
        .filter_map(|game| {
            Some((
                keys::game(game.shop(), game.str("objectId")?),
                game.str("title")?.to_string(),
            ))
        })
        .collect();
    games.sort_by_cached_key(|(_, title)| title.to_lowercase());
    games
}

pub fn chosen(games: &[(String, String)]) -> String {
    super::prefs::get()
        .get(GAME_PREFERENCE)
        .and_then(Value::as_str)
        .filter(|key| games.iter().any(|(game, _)| game == key))
        .unwrap_or_default()
        .to_string()
}

pub fn show(failed: impl FnOnce(&mut App) + 'static, cx: &mut App) {
    let key = chosen(&games());
    if key.is_empty() {
        crate::notices::show_test(cx);
        return;
    }
    let session = crate::notices::account_session();
    ui_thread::spawn_local(
        cx,
        move || unlock(&key),
        move |unlock, cx| {
            if crate::notices::account_session() != session {
                return;
            }
            match unlock {
                Some(unlock) => super::announce::achievements(&unlock, None, cx),
                None => failed(cx),
            }
        },
    );
}

fn unlock(key: &str) -> Option<UnlockNotice> {
    let (shop, object_id) = key.split_once(':')?;
    let game = app::db().get_in::<Value>(keys::GAMES, key)?;
    let text = |name: &str| {
        game.get(name)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let entry = entry(shop, object_id);
    let picked = [random(&entry.definitions)?];
    let total = entry.definitions.len();
    Some(UnlockNotice {
        game_title: text("title"),
        game_icon: Some(text("iconUrl")).filter(|url| !url.is_empty()),
        achievements: notification_info(&picked, false),
        unlocked_count: entry.unlocked.len().clamp(1, total),
        total_count: total,
        shop: shop.to_string(),
        object_id: object_id.to_string(),
        unlock_percentages: unlock_percentages(&picked),
        other_icons: Vec::new(),
    })
}
