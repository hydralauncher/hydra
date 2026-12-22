//! The "+N" badges: which of the library's games got new downloads since the
//! last start. Each game keeps its number in `newDownloadOptionsCount`;
//! `downloadSourcesSinceValue` is the time the repacks modal compares
//! `createdAt` with, and `downloadSourcesCheckBaseline` the one the next start
//! counts from.

use hydra_db::{Db, keys};
use serde_json::{Value, json};

use super::{Store, text};
use crate::library_actions::update_game_record;

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// An ISO 8601 UTC time with milliseconds.
fn iso(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .unwrap_or_default()
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// The stored baseline without the quotes an old build wrapped it in,
/// normalized; an unparsable one is ignored.
fn baseline(raw: Option<&str>) -> Option<String> {
    let raw = raw?.replace('"', "");
    match crate::library::parse_iso_millis(raw.trim()) {
        Some(ms) => Some(iso(ms)),
        None => {
            log::warn!("Ignoring invalid download sources check baseline {raw}");
            None
        }
    }
}

/// Counts each library game's downloads that are new since the last start and
/// moves the baseline to now. True when a badge changed. Run it when no source
/// is pending: the first index of a source dates its downloads by their upload,
/// so the ones from before the new baseline would never get a badge.
pub fn check(db: &Db) -> bool {
    let badges = db
        .get::<Value>(keys::USER_PREFERENCES)
        .and_then(|p| p.get("enableNewDownloadOptionsBadges").cloned());
    if badges == Some(Value::Bool(false)) || super::stored(db).is_empty() {
        return false;
    }
    let now_ms = chrono::Utc::now().timestamp_millis();
    let stored = db.get_utf8(keys::DOWNLOAD_SOURCES_CHECK_BASELINE);
    let since = baseline(stored.as_deref()).unwrap_or_else(|| iso(now_ms - DAY_MS));
    let store = Store::of(db);
    let mut changed = false;
    for (key, game) in db.entries::<Value>(keys::GAMES).unwrap_or_default() {
        let (shop, object_id) = (text(&game, "shop"), text(&game, "objectId"));
        if shop.is_empty() || shop == "custom" || object_id.is_empty() {
            continue;
        }
        let page = store.game_key(shop, object_id);
        let count = store
            .read()
            .indexes
            .values()
            .flat_map(|index| index.downloads(&page))
            .filter(|download| text(download, "createdAt") > since.as_str())
            .count();
        let known = game
            .get("newDownloadOptionsCount")
            .and_then(Value::as_u64)
            .unwrap_or_default();
        if known == count as u64 {
            continue;
        }
        changed = true;
        let stored = update_game_record(db, &key, |game| {
            if count > 0 {
                game.insert("newDownloadOptionsCount".into(), json!(count));
            } else {
                game.remove("newDownloadOptionsCount");
            }
        });
        if let Err(error) = stored {
            log::error!("Failed to store the new download options of {key}: {error}");
        }
    }
    for (key, value) in [
        (keys::DOWNLOAD_SOURCES_SINCE_VALUE, &since),
        (keys::DOWNLOAD_SOURCES_CHECK_BASELINE, &iso(now_ms)),
    ] {
        if let Err(error) = db.put_utf8(key, value) {
            log::error!("Failed to store {key}: {error}");
        }
    }
    changed
}
