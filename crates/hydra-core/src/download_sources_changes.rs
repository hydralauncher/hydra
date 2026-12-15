//! The download sources check, migration and sync, run once at startup:
//! which of the library's games got new download options from the user's
//! sources since the last start (`POST /download-sources/changes`, 1000
//! games a call), kept in each game's `newDownloadOptionsCount`; the
//! `downloadSourcesSinceValue` the repacks modal compares `createdAt` with;
//! and the `downloadSourcesCheckBaseline` the next start asks from.

use std::time::Duration;

use hydra_db::{Db, keys};
use serde_json::{Map, Value, json};

use crate::api::{HydraApi, Options};
use crate::library_actions::update_game_record;

/// Games per `POST /download-sources/changes` call.
pub const MAX_GAMES: usize = 1000;
/// The length of a source id the API made.
const API_ID_LENGTH: usize = 8;
/// The timeout of each `POST /download-sources` in the migration.
const MIGRATION_TIMEOUT: Duration = Duration::from_secs(30);
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// An ISO 8601 UTC time with milliseconds.
pub fn iso(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .unwrap_or_default()
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// The stored baseline without the quotes an old build wrapped it in,
/// normalized; an unparsable one is ignored.
pub fn baseline(raw: Option<&str>) -> Option<String> {
    let raw = raw?.replace('"', "");
    match crate::library::parse_iso_millis(raw.trim()) {
        Some(ms) => Some(iso(ms)),
        None => {
            log::warn!("Ignoring invalid download sources check baseline {raw}");
            None
        }
    }
}

/// The baseline, else 24 hours ago.
pub fn since(baseline: Option<String>, now_ms: i64) -> String {
    baseline.unwrap_or_else(|| iso(now_ms - DAY_MS))
}

fn text<'a>(game: &'a Value, key: &str) -> &'a str {
    game.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// Non-custom games with a shop and an object id.
pub fn checked_games(games: &[Value]) -> Vec<&Value> {
    games
        .iter()
        .filter(|g| {
            let shop = text(g, "shop");
            !shop.is_empty() && shop != "custom" && !text(g, "objectId").is_empty()
        })
        .collect()
}

/// The sources the API knows (8-character ids).
pub fn api_source_ids(sources: &[Value]) -> Vec<String> {
    sources
        .iter()
        .filter_map(|s| s.get("id").and_then(Value::as_str))
        .filter(|id| id.chars().count() == API_ID_LENGTH)
        .map(str::to_string)
        .collect()
}

fn count(game: &Value) -> f64 {
    game.get("newDownloadOptionsCount")
        .and_then(Value::as_f64)
        .unwrap_or(0.0)
}

fn game_key(game: &Value) -> String {
    format!("{}:{}", text(game, "shop"), text(game, "objectId"))
}

/// What a check changed.
#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    /// Badges cleared before the check (`count: 0`).
    pub cleared: Vec<String>,
    /// Games with new options and their counts.
    pub found: Vec<(String, i64)>,
    /// Every chunk answered: the baseline moved to now.
    pub complete: bool,
    /// The check ran (badges on, games and API sources present).
    pub ran: bool,
}

impl Outcome {
    pub fn changed(&self) -> bool {
        !self.cleared.is_empty() || !self.found.is_empty()
    }
}

/// The check, with the API call passed in (`body` is one chunk's request).
pub fn check_for_changes(
    db: &Db,
    now_ms: i64,
    mut request: impl FnMut(&Value) -> Result<Value, String>,
) -> Outcome {
    let mut outcome = Outcome::default();
    let badges = db
        .get::<Value>(keys::USER_PREFERENCES)
        .and_then(|p| p.get("enableNewDownloadOptionsBadges").cloned());
    if badges == Some(Value::Bool(false)) {
        log::info!("New download options badges are disabled, skipping download sources check");
        return outcome;
    }
    let all: Vec<Value> = db.values(keys::GAMES).unwrap_or_default();
    let games = checked_games(&all);
    log::info!(
        "Found {} total games, {} non-custom games",
        all.len(),
        games.len()
    );
    if games.is_empty() {
        log::info!("No non-custom games found, skipping download sources check");
        return outcome;
    }
    let sources: Vec<Value> = db.values(keys::DOWNLOAD_SOURCES).unwrap_or_default();
    let source_ids = api_source_ids(&sources);
    log::info!(
        "Found {} download sources, {} usable: {}",
        sources.len(),
        source_ids.len(),
        source_ids.join(", ")
    );
    if source_ids.is_empty() {
        log::info!("No usable download sources found, skipping download sources check");
        return outcome;
    }
    outcome.ran = true;
    let since = since(
        baseline(
            db.get_utf8(keys::DOWNLOAD_SOURCES_CHECK_BASELINE)
                .as_deref(),
        ),
        now_ms,
    );
    log::info!("Using since: {since} (from last app start)");

    // Clear the badges left from the last check.
    let flagged: Vec<String> = games
        .iter()
        .filter(|g| count(g) > 0.0)
        .map(|g| game_key(g))
        .collect();
    if !flagged.is_empty() {
        log::info!(
            "Clearing stale newDownloadOptionsCount for {} games",
            flagged.len()
        );
    }
    for key in flagged {
        let _ = update_game_record(db, &key, |game| {
            game.remove("newDownloadOptionsCount");
        });
        outcome.cleared.push(key);
    }

    // Ask in chunks, one after another; a failed chunk keeps the baseline.
    let pairs: Vec<Value> = games
        .iter()
        .map(|g| json!({ "shop": text(g, "shop"), "objectId": text(g, "objectId") }))
        .collect();
    let chunks: Vec<&[Value]> = pairs.chunks(MAX_GAMES).collect();
    let mut responses: Vec<Value> = Vec::new();
    outcome.complete = true;
    for (index, chunk) in chunks.iter().enumerate() {
        let body = json!({
            "downloadSourceIds": source_ids,
            "games": chunk,
            "since": since,
        });
        match request(&body) {
            Ok(Value::Array(items)) => responses.extend(items),
            Ok(_) => {}
            Err(error) => {
                log::error!(
                    "Failed to check download sources changes for chunk {} of {}, keeping the baseline: {error}",
                    index + 1,
                    chunks.len()
                );
                outcome.complete = false;
                break;
            }
        }
    }

    // Save the since value, then the baseline when complete.
    if let Err(error) = db.put_utf8(keys::DOWNLOAD_SOURCES_SINCE_VALUE, &since) {
        log::error!("Failed to save the download sources since value: {error}");
    }
    if outcome.complete {
        let now = iso(now_ms);
        if let Err(error) = db.put_utf8(keys::DOWNLOAD_SOURCES_CHECK_BASELINE, &now) {
            log::error!("Failed to save the download sources baseline: {error}");
        } else {
            log::info!("Updated baseline to: {now} (will be 'since' on next app start)");
        }
    }

    // Store the new options' counts.
    for change in &responses {
        let new_options = change
            .get("newDownloadOptionsCount")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        if new_options <= 0 {
            continue;
        }
        let (shop, object_id) = (text(change, "shop"), text(change, "objectId"));
        let Some(game) = games
            .iter()
            .find(|g| text(g, "shop") == shop && text(g, "objectId") == object_id)
        else {
            continue;
        };
        let key = game_key(game);
        let _ = update_game_record(db, &key, |game| {
            game.insert("newDownloadOptionsCount".into(), json!(new_options));
        });
        outcome.found.push((key, new_options));
    }
    log::info!(
        "Found new download options for {} games",
        outcome.found.len()
    );
    log::info!(
        "{}",
        if outcome.complete {
            "Download sources check completed successfully"
        } else {
            "Download sources check completed partially, will retry from the same baseline on next start"
        }
    );
    outcome
}

/// The check against the API.
pub fn check(db: &Db, api: &HydraApi) -> Outcome {
    check_for_changes(db, chrono::Utc::now().timestamp_millis(), |body| {
        api.post("/download-sources/changes", body, Options::default())
            .map_err(|e| e.to_string())
    })
}

/// Sources added before they lived on the API are registered there
/// (`POST /download-sources`, public) and stored under the id it answers.
/// `dry_run` logs instead of posting.
pub fn migrate(db: &Db, api: &HydraApi, dry_run: bool) {
    let entries: Vec<(String, Map<String, Value>)> =
        db.entries(keys::DOWNLOAD_SOURCES).unwrap_or_default();
    for (key, source) in entries {
        if source.get("isRemote").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let url = source.get("url").cloned().unwrap_or(Value::Null);
        if dry_run {
            log::info!("[download-sources] dry run: POST /download-sources {url}");
            continue;
        }
        let options = Options {
            needs_auth: false,
            timeout: Some(MIGRATION_TIMEOUT),
        };
        let migrated = match api.post("/download-sources", &json!({ "url": url }), options) {
            Ok(Value::Object(remote)) => remote,
            Ok(_) => continue,
            Err(error) => {
                log::error!("Failed to migrate download source {key}: {error}");
                continue;
            }
        };
        let id = match migrated.get("id") {
            Some(Value::String(id)) => id.clone(),
            Some(other) => other.to_string(),
            None => continue,
        };
        // the API's record replaces the local one
        let mut stored = migrated;
        stored.insert("isRemote".into(), json!(true));
        stored.insert("createdAt".into(), json!(crate::library_actions::now_iso()));
        if db
            .put_in(keys::DOWNLOAD_SOURCES, &id, &Value::Object(stored))
            .is_ok()
        {
            let _ = db.delete_in(keys::DOWNLOAD_SOURCES, &key);
        }
    }
}

/// The stored sources' API records (`POST /download-sources/sync`, public),
/// merged into the stored ones: names, counts, statuses and the fingerprints
/// the catalogue filters by.
pub fn sync(db: &Db, api: &HydraApi) -> Result<(), String> {
    let stored: Vec<Value> = db.values(keys::DOWNLOAD_SOURCES).unwrap_or_default();
    let ids: Vec<Value> = stored.iter().filter_map(|s| s.get("id").cloned()).collect();
    if ids.is_empty() {
        return Ok(());
    }
    let updated = match api
        .post(
            "/download-sources/sync",
            &json!({ "ids": ids }),
            Options::public(),
        )
        .map_err(|e| e.to_string())?
    {
        Value::Array(updated) => updated,
        _ => return Err("the answer isn't a list".into()),
    };
    for source in updated {
        let Some(id) = source.get("id") else { continue };
        let key = id
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| id.to_string());
        let mut merged = stored
            .iter()
            .find(|s| s.get("id") == Some(id))
            .cloned()
            .unwrap_or_else(|| json!({}));
        if let (Some(merged), Some(source)) = (merged.as_object_mut(), source.as_object()) {
            for (k, v) in source {
                merged.insert(k.clone(), v.clone());
            }
        }
        db.put_in(keys::DOWNLOAD_SOURCES, &key, &merged)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
