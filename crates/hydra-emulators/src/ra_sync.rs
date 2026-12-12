//! A LaunchBox game's RetroAchievements progress
//! (API_GetGameInfoAndUserProgress with the linked web API key) merged into
//! the achievement memory store, the game's list rebuilt from its catalogue,
//! and Hydra asked to sync the new unlocks. Run when an emulator session
//! ends.
//!
//! `HYDRA_RA_EMULATOR_SYNC_DRY_RUN=1` (or `HYDRA_CLASSICS_DRY_RUN=1`) logs
//! the profile sync request instead of sending it.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr};
use std::time::Duration;

use hydra_core::achievement_store::{self, Memory, StoredUnlock};
use hydra_core::achievements::{Achievement, AchievementSet};
use hydra_core::api::{HydraApi, Options};
use hydra_db::{Db, keys};
use serde_json::Value;

/// The RetroAchievements API's base URL.
pub const RA_API: &str = "https://retroachievements.org/API";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Success,
    MissingCredentials,
    NoMapping,
    CatalogueUnavailable,
    ProgressUnavailable,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SyncResult {
    pub achievements: Vec<Achievement>,
    pub did_change: bool,
    pub status: Status,
}

/// What a sync asks the network; [`sync`] wires the real requests.
pub struct Remote<'a> {
    /// GET /games/{shop}/{objectId}'s retroAchievementsGameId.
    pub game_id: &'a dyn Fn() -> Option<i64>,
    /// The game's achievement catalogue: Err when signed out.
    pub catalogue: &'a dyn Fn() -> Result<Vec<Value>, String>,
    /// The user's progress: (username, web API key, game id).
    pub progress: &'a dyn Fn(&str, &str, i64) -> Result<Value, String>,
    /// The souvenirs: upper-cased name -> souvenir URL.
    pub souvenirs: &'a dyn Fn() -> HashMap<String, String>,
    /// POST /profile/games/{shop}/{objectId}/retroachievements/sync
    pub enqueue: &'a dyn Fn(),
}

fn text(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// A RetroAchievements date (`YYYY-MM-DD HH:MM:SS`, UTC) in milliseconds.
pub fn to_millis(date: Option<&str>) -> Option<i64> {
    use chrono::{NaiveDateTime, TimeZone, Utc};
    let date = date.filter(|d| !d.is_empty())?;
    let iso = date.replacen(' ', "T", 1);
    let parsed = NaiveDateTime::parse_from_str(&iso, "%Y-%m-%dT%H:%M:%S%.f")
        .or_else(|_| NaiveDateTime::parse_from_str(&iso, "%Y-%m-%dT%H:%M"))
        .ok()?;
    Some(Utc.from_utc_datetime(&parsed).timestamp_millis())
}

/// The catalogue entry with this user's unlock and, once unlocked, its
/// souvenir.
fn build(
    definition: &Value,
    unlocked: &HashMap<String, StoredUnlock>,
    souvenirs: &HashMap<String, String>,
) -> Achievement {
    let name = text(definition, "name");
    let key = name.to_uppercase();
    let unlock = unlocked.get(&key);
    let icon = text(definition, "icon");
    let gray = text(definition, "icongray");
    Achievement {
        display_name: Some(text(definition, "displayName"))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| name.clone()),
        description: text(definition, "description"),
        icon_gray: if gray.is_empty() || gray.ends_with('/') {
            icon.clone()
        } else {
            gray
        },
        icon,
        hidden: definition
            .get("hidden")
            .and_then(Value::as_bool)
            .unwrap_or(false)
            || definition.get("hidden").and_then(Value::as_i64) == Some(1),
        unlocked: unlock.is_some(),
        unlock_time: unlock.map(|u| u.unlock_time),
        hardcore_unlock_time: unlock.and_then(|u| u.hardcore_unlock_time),
        image_url: unlock.and_then(|_| souvenirs.get(&key).cloned()),
        global_unlock_percentage: definition
            .get("globalUnlockPercentage")
            .and_then(Value::as_f64),
        points: definition
            .get("points")
            .and_then(Value::as_f64)
            .map(|p| p as i64),
        set: definition.get("set").and_then(AchievementSet::from_json),
        canonical_id: None,
        name,
    }
}

/// Unlocked first (newest first), then visible before hidden.
fn sort(list: &mut [Achievement]) {
    list.sort_by(|a, b| match (a.unlocked, b.unlocked) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        (true, true) => b.unlock_time.cmp(&a.unlock_time),
        (false, false) => a.hidden.cmp(&b.hidden),
    });
}

pub fn view(
    catalogue: &[Value],
    unlocked: &[StoredUnlock],
    souvenirs: &HashMap<String, String>,
) -> Vec<Achievement> {
    let by_name: HashMap<String, StoredUnlock> = unlocked
        .iter()
        .map(|u| (u.name.to_uppercase(), u.clone()))
        .collect();
    let mut list: Vec<Achievement> = catalogue
        .iter()
        .map(|d| build(d, &by_name, souvenirs))
        .collect();
    sort(&mut list);
    list
}

/// The unlocks after a progress answer, how many are new, and whether
/// anything changed.
#[derive(Clone, Debug, PartialEq)]
pub struct Merge {
    pub unlocked: Vec<StoredUnlock>,
    pub new_unlocks: usize,
    pub did_change: bool,
}

/// The sync's progress loop: an earned achievement the store lacks is new;
/// a known one takes the newer softcore and hardcore times. The store's
/// order is kept, new unlocks appended.
pub fn merge_progress(cached: &[StoredUnlock], progress: &Value) -> Merge {
    let mut unlocked: Vec<StoredUnlock> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for unlock in cached {
        let key = unlock.name.to_uppercase();
        match index.get(&key) {
            // a repeated key keeps its first slot and takes the last value
            Some(&at) => unlocked[at] = unlock.clone(),
            None => {
                index.insert(key, unlocked.len());
                unlocked.push(unlock.clone());
            }
        }
    }
    // integer-like keys in ascending order
    let mut remote: Vec<(u64, &Value)> = progress
        .get("Achievements")
        .and_then(Value::as_object)
        .map(|map| {
            map.iter()
                .map(|(k, v)| (k.parse::<u64>().unwrap_or(u64::MAX), v))
                .collect()
        })
        .unwrap_or_default();
    remote.sort_by_key(|(k, _)| *k);

    let (mut new_unlocks, mut did_change) = (0, false);
    for (_, achievement) in remote {
        let name = match achievement.get("ID") {
            Some(Value::Number(n)) => n.to_string(),
            Some(Value::String(s)) => s.clone(),
            _ => continue,
        };
        let key = name.to_uppercase();
        let earned = achievement.get("DateEarned").and_then(Value::as_str);
        let earned_hardcore = achievement
            .get("DateEarnedHardcore")
            .and_then(Value::as_str);
        let unlock_time = to_millis(earned.or(earned_hardcore));
        let hardcore_unlock_time = to_millis(earned_hardcore);
        let Some(&at) = index.get(&key) else {
            if let Some(unlock_time) = unlock_time {
                index.insert(key, unlocked.len());
                unlocked.push(StoredUnlock {
                    name,
                    unlock_time,
                    hardcore_unlock_time,
                });
                new_unlocks += 1;
                did_change = true;
            }
            continue;
        };
        if let Some(time) = unlock_time
            && unlocked[at].unlock_time != time
        {
            unlocked[at].unlock_time = time;
            did_change = true;
        }
        if let Some(hardcore) = hardcore_unlock_time
            && unlocked[at].hardcore_unlock_time != Some(hardcore)
        {
            unlocked[at].hardcore_unlock_time = Some(hardcore);
            did_change = true;
        }
    }
    Merge {
        unlocked,
        new_unlocks,
        did_change,
    }
}

fn credentials(db: &Db) -> Option<(String, String)> {
    let prefs: Value = db.get(keys::USER_PREFERENCES)?;
    let key = text(&prefs, "retroAchievementsWebApiKey");
    let username = text(&prefs, "retroAchievementsUsername");
    (!key.is_empty() && !username.is_empty()).then_some((username, key))
}

/// The given id, the shop details cached in the app language, any cached
/// language, then the game's API record.
pub fn resolve_game_id(
    db: &Db,
    shop: &str,
    object_id: &str,
    given: Option<i64>,
    fetch: &dyn Fn() -> Option<i64>,
) -> Option<i64> {
    if given.is_some() {
        return given;
    }
    let id_of = |details: &Value| {
        details
            .get("retroAchievementsGameId")
            .and_then(Value::as_i64)
    };
    let language = achievement_store::language(db);
    if let Some(id) = db
        .get_in::<Value>(
            keys::GAME_SHOP_CACHE,
            &keys::game_shop_cache_item(shop, object_id, &language),
        )
        .as_ref()
        .and_then(id_of)
    {
        return Some(id);
    }
    let prefix = format!("{shop}:{object_id}:");
    let cached: Vec<(String, Value)> = db.entries(keys::GAME_SHOP_CACHE).unwrap_or_default();
    if let Some(id) = cached
        .iter()
        .filter(|(key, _)| key.starts_with(&prefix))
        .find_map(|(_, details)| id_of(details))
    {
        return Some(id);
    }
    fetch()
}

fn from_cache(memory: &Memory, shop: &str, object_id: &str, remote: &Remote) -> Vec<Achievement> {
    let Some(cached) = memory.get(shop, object_id) else {
        return Vec::new();
    };
    view(&cached.definitions, &cached.unlocked, &(remote.souvenirs)())
}

/// [`sync`] with the requests given.
pub fn sync_with(
    db: &Db,
    memory: &Memory,
    shop: &str,
    object_id: &str,
    ra_game_id: Option<i64>,
    remote: &Remote,
) -> SyncResult {
    let fallback = |status: Status| SyncResult {
        achievements: from_cache(memory, shop, object_id, remote),
        did_change: false,
        status,
    };
    let Some((username, web_api_key)) = credentials(db) else {
        return fallback(Status::MissingCredentials);
    };
    let Some(game_id) = resolve_game_id(db, shop, object_id, ra_game_id, remote.game_id) else {
        return fallback(Status::NoMapping);
    };
    let catalogue = match (remote.catalogue)() {
        Ok(catalogue) => catalogue,
        Err(e) => {
            log::error!("Failed to fetch RetroAchievements catalogue: {e}");
            return fallback(Status::CatalogueUnavailable);
        }
    };
    let mut status = Status::Success;
    if catalogue.is_empty()
        && memory
            .get(shop, object_id)
            .is_none_or(|c| c.definitions.is_empty())
    {
        status = Status::CatalogueUnavailable;
    }
    let progress = match (remote.progress)(&username, &web_api_key, game_id) {
        Ok(progress) => progress,
        Err(e) => {
            log::error!("Failed to fetch RetroAchievements progress: {e}");
            return fallback(Status::ProgressUnavailable);
        }
    };
    let cached = memory.get(shop, object_id);
    let merged = merge_progress(
        cached
            .as_ref()
            .map(|c| c.unlocked.as_slice())
            .unwrap_or_default(),
        &progress,
    );
    let souvenirs = (remote.souvenirs)();
    let achievements = view(&catalogue, &merged.unlocked, &souvenirs);
    memory.set(
        shop,
        object_id,
        achievement_store::Entry {
            definitions: catalogue,
            unlocked: merged.unlocked,
            language: cached.as_ref().and_then(|c| c.language.clone()),
            etag: cached.as_ref().and_then(|c| c.etag.clone()),
        },
    );
    log::info!(
        "RetroAchievements progress fetched: {shop} {object_id} (game {game_id}, {} remote, {} new)",
        progress
            .get("Achievements")
            .and_then(Value::as_object)
            .map_or(0, |a| a.len()),
        merged.new_unlocks
    );
    if merged.new_unlocks > 0 {
        (remote.enqueue)();
    }
    SyncResult {
        achievements,
        did_change: merged.did_change,
        status,
    }
}

/// The RetroAchievements client: IPv4 only.
pub fn client() -> reqwest::blocking::Client {
    reqwest::blocking::Client::builder()
        .local_address(IpAddr::V4(Ipv4Addr::UNSPECIFIED))
        .timeout(Duration::from_secs(60))
        .build()
        .unwrap_or_default()
}

pub fn fetch_progress(
    http: &reqwest::blocking::Client,
    base: &str,
    username: &str,
    web_api_key: &str,
    game_id: i64,
) -> Result<Value, String> {
    let game = game_id.to_string();
    let url = reqwest::Url::parse_with_params(
        &format!("{base}/API_GetGameInfoAndUserProgress.php"),
        [("u", username), ("y", web_api_key), ("g", game.as_str())],
    )
    .map_err(|e| e.to_string())?;
    http.get(url)
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.json::<Value>())
        // the URL carries the key: keep it out of the logs
        .map_err(|e| e.without_url().to_string())
}

/// The user's souvenirs for the game (errors: none).
fn fetch_souvenirs(
    api: &HydraApi,
    db: &Db,
    shop: &str,
    object_id: &str,
) -> HashMap<String, String> {
    let Some(user_id) = db
        .get::<Value>(keys::USER)
        .map(|u| text(&u, "id"))
        .filter(|id| !id.is_empty())
    else {
        return HashMap::new();
    };
    let language = db
        .get::<Value>(keys::USER_PREFERENCES)
        .map(|p| text(&p, "language"))
        .filter(|l| !l.is_empty())
        .unwrap_or_else(|| "en".into());
    match api.get(
        &format!("/users/{user_id}/games/achievements"),
        &[
            ("shop", shop.to_string()),
            ("objectId", object_id.to_string()),
            ("language", language),
        ],
        Options::default(),
    ) {
        Ok(Value::Array(remote)) => remote
            .iter()
            .filter_map(|a| {
                let url = a
                    .get("imageUrl")
                    .and_then(Value::as_str)
                    .filter(|u| !u.is_empty())?;
                Some((text(a, "name").to_uppercase(), url.to_string()))
            })
            .collect(),
        Ok(_) => HashMap::new(),
        Err(e) => {
            log::error!("Failed to fetch achievement souvenirs {object_id}: {e}");
            HashMap::new()
        }
    }
}

fn dry_run() -> bool {
    crate::ra_credentials::dry_run() || crate::dry_run()
}

/// Syncs a game's RetroAchievements progress. Blocking: run it on a worker.
pub fn sync(
    api: &HydraApi,
    db: &Db,
    http: &reqwest::blocking::Client,
    shop: &str,
    object_id: &str,
    ra_game_id: Option<i64>,
) -> SyncResult {
    let memory = achievement_store::memory();
    let remote = Remote {
        game_id: &|| {
            api.get(
                &format!("/games/{shop}/{object_id}"),
                &[],
                Options::public(),
            )
            .ok()?
            .get("retroAchievementsGameId")?
            .as_i64()
        },
        catalogue: &|| {
            achievement_store::game_achievement_data(api, db, memory, shop, object_id, false)
                .map_err(|e| e.to_string())
        },
        progress: &|username, key, game_id| fetch_progress(http, RA_API, username, key, game_id),
        souvenirs: &|| fetch_souvenirs(api, db, shop, object_id),
        enqueue: &|| {
            let path = format!("/profile/games/{shop}/{object_id}/retroachievements/sync");
            if dry_run()
                || hydra_core::test_mode::skip(
                    "RetroAchievements sync (POST .../retroachievements/sync)",
                )
            {
                log::info!("[dry-run] RetroAchievements sync: POST {path}");
                return;
            }
            if let Err(e) = api.post(&path, &Value::Null, Options::default())
                && !matches!(e, hydra_core::api::ApiError::NotLoggedIn)
            {
                log::error!("Failed to enqueue RetroAchievements sync: {e}");
            }
        },
    };
    sync_with(db, memory, shop, object_id, ra_game_id, &remote)
}

/// The memory half of the reset: every LaunchBox game's unlocks forgotten;
/// returns each game's list with nothing unlocked, in the catalogue's
/// order.
pub fn forget_local_unlocks(memory: &Memory) -> Vec<(String, Vec<Achievement>)> {
    let none = HashMap::new();
    memory
        .all()
        .into_iter()
        .filter_map(|(key, entry)| {
            let object_id = key.strip_prefix("launchbox:")?.to_string();
            let locked = entry
                .definitions
                .iter()
                .map(|d| build(d, &none, &HashMap::new()))
                .collect();
            memory.set(
                "launchbox",
                &object_id,
                achievement_store::Entry {
                    unlocked: Vec::new(),
                    ..entry
                },
            );
            Some((object_id, locked))
        })
        .collect()
}

/// The pending LaunchBox souvenirs cancelled; then (unless only those)
/// their local souvenir files removed and the local unlocks forgotten, each
/// game's locked list sent to the app. Blocking.
pub fn reset_local_achievements(pending_souvenirs_only: bool) {
    let worker = hydra_core::souvenir_worker::get();
    if let Some(worker) = &worker {
        worker.cancel_for_shop("launchbox");
    }
    if pending_souvenirs_only {
        return;
    }
    if let Some(worker) = &worker {
        worker.delete_local_assets_for_shop("launchbox");
    }
    for (object_id, achievements) in forget_local_unlocks(achievement_store::memory()) {
        crate::session::emit(crate::session::Event::AchievementsUpdated {
            shop: "launchbox".into(),
            object_id,
            achievements,
        });
    }
}
