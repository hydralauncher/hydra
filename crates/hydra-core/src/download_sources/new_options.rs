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
    if !enabled(db) {
        return false;
    }
    let now_ms = chrono::Utc::now().timestamp_millis();
    let since = stored_or_yesterday(db, keys::DOWNLOAD_SOURCES_CHECK_BASELINE);
    let changed = count_since(db, &since, None);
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

/// Adds the downloads of `sources`, which came after the last [`check`], to the
/// badges, counted from the same time. The other sources are not counted again:
/// that would bring back a badge the user cleared. True when a badge changed.
pub fn add_sources(db: &Db, sources: &[String]) -> bool {
    enabled(db) && {
        let since = stored_or_yesterday(db, keys::DOWNLOAD_SOURCES_SINCE_VALUE);
        count_since(db, &since, Some(sources))
    }
}

/// Whether the badges are on and there is a source to count.
fn enabled(db: &Db) -> bool {
    let badges = db
        .get::<Value>(keys::USER_PREFERENCES)
        .and_then(|p| p.get("enableNewDownloadOptionsBadges").cloned());
    badges != Some(Value::Bool(false)) && !super::stored(db).is_empty()
}

fn stored_or_yesterday(db: &Db, key: &str) -> String {
    baseline(db.get_utf8(key).as_deref())
        .unwrap_or_else(|| iso(chrono::Utc::now().timestamp_millis() - DAY_MS))
}

/// Counts every source, or adds only the ones in `added` to the known numbers.
fn count_since(db: &Db, since: &str, added: Option<&[String]>) -> bool {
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
            .iter()
            .filter(|(id, _)| added.is_none_or(|added| added.contains(id)))
            .flat_map(|(_, index)| index.downloads(&page))
            .filter(|download| text(download, "createdAt") > since)
            .count() as u64;
        let known = game
            .get("newDownloadOptionsCount")
            .and_then(Value::as_u64)
            .unwrap_or_default();
        let count = if added.is_some() {
            known + count
        } else {
            count
        };
        if known == count {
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
    changed
}
