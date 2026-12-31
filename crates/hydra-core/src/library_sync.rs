//! The library's sync with the account:
//! - the upload: games without a remote id go up in chunks of 30, then the
//!   remote library merges in
//! - the paged `/profile/games` reads
//! - the merge of the remote library into the local one: each game's
//!   source, catalogue metadata, artwork selection and Epic default artwork
//! - one game read back after a targeted write
//! - the games' `collectionPositions` (a merge that read the account before a
//!   collection order save keeps that collection's local positions)
//! - a new account signed in: the previous account's remote ids and
//!   visibility are cleared
//!
//! Games stay JSON objects. In the merge, a null and a missing value both
//! fall through to the fallback, and an unset key is left out of the stored
//! record, so [`assign`] removes the key for `None`.
//!
//! `HYDRA_LIBRARY_SYNC_DRY_RUN=1` logs the upload bodies instead of sending
//! them (merges only read from the API, so they run as usual); it also
//! covers the collection order PUT (`collection_order`).

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use hydra_db::{Batch, Db, keys};
use serde_json::{Map, Value, json};

use crate::api::{ApiError, HydraApi, Options};
use crate::api_rows::{Row, Rows};
use crate::library::AuthContext;
use crate::library_actions;

type Obj = Map<String, Value>;

const PAGE_SIZE: usize = 100;
const PAGE_FETCH_CONCURRENCY: usize = 3;
const MERGE_WRITE_CHUNK_SIZE: usize = 250;
const TARGETED_MERGE_CONCURRENCY: usize = 10;
const UPLOAD_CHUNK_SIZE: usize = 30;
pub const GAME_REQUEST_TIMEOUT: Duration = Duration::from_secs(20);

/// HYDRA_LIBRARY_SYNC_DRY_RUN: print the write requests instead of sending them.
pub fn dry_run() -> bool {
    std::env::var_os("HYDRA_LIBRARY_SYNC_DRY_RUN").is_some_and(|v| !v.is_empty() && v != "0")
}

// ---- JSON value rules -------------------------------------------------------

/// Truthiness: missing, null, false, 0, NaN and "" are false.
fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// The value unless it is null or missing.
fn nn<'a>(obj: &'a Obj, key: &str) -> Option<&'a Value> {
    obj.get(key).filter(|v| !v.is_null())
}

/// Sets the key, or removes it for `None`.
fn assign(target: &mut Obj, key: &str, value: Option<Value>) {
    match value {
        Some(value) => {
            target.insert(key.to_string(), value);
        }
        None => {
            target.remove(key);
        }
    }
}

/// `primary`'s value unless it is null or missing, else the fallback as
/// stored (null stays null, a missing key stays missing).
fn coalesce(primary: &Obj, key: &str, fallback: Option<&Value>) -> Option<Value> {
    nn(primary, key).or(fallback).cloned()
}

fn is_true(obj: &Obj, key: &str) -> bool {
    obj.get(key) == Some(&Value::Bool(true))
}

fn str_of<'a>(obj: &'a Obj, key: &str) -> Option<&'a str> {
    obj.get(key).and_then(Value::as_str)
}

/// A number as the Electron app's JSON stores it: integers without a
/// fraction.
fn num(value: f64) -> Value {
    if value.is_finite() && value.fract() == 0.0 && value.abs() < 9.0e15 {
        Value::from(value as i64)
    } else {
        serde_json::Number::from_f64(value)
            .map(Value::Number)
            .unwrap_or(Value::Null)
    }
}

/// Milliseconds since the epoch of the ISO date strings the API and the
/// stored records use.
pub fn date_ms(value: &Value) -> Option<i64> {
    let text = value.as_str()?;
    if let Ok(date) = chrono::DateTime::parse_from_rfc3339(text) {
        return Some(date.timestamp_millis());
    }
    // A date without a time reads as midnight UTC.
    if let Ok(date) = chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d") {
        return date
            .and_hms_opt(0, 0, 0)
            .map(|d| d.and_utc().timestamp_millis());
    }
    crate::library::parse_iso_millis(text)
}

/// A date as the records store it: the UTC ISO string with milliseconds, or
/// null when invalid.
fn js_date(value: &Value) -> Value {
    match date_ms(value).and_then(chrono::DateTime::from_timestamp_millis) {
        Some(date) => Value::String(date.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)),
        None => Value::Null,
    }
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

// ---- Library source ---------------------------------------------------------

/// Where a game came from: Hydra wins over Steam, Steam over Epic, and an
/// unknown source is Hydra.
pub fn resolve_library_source(local: Option<&Value>, remote: Option<&Value>) -> &'static str {
    let local = local.and_then(Value::as_str);
    let remote = remote.and_then(Value::as_str);
    if local == Some("hydra") || remote == Some("hydra") {
        return "hydra";
    }
    if local == Some("steam") || remote == Some("steam") {
        return "steam";
    }
    for source in [local, remote].into_iter().flatten() {
        if let Some(found) = ["hydra", "steam", "epic"]
            .into_iter()
            .find(|s| *s == source)
        {
            return found;
        }
    }
    "hydra"
}

/// Imported rows are never deleted locally.
pub fn resolve_library_is_deleted(
    local_is_deleted: Option<&Value>,
    remote_source: Option<&Value>,
    has_active_steam_import: bool,
    has_active_epic_import: bool,
) -> Option<Value> {
    let source = remote_source.and_then(Value::as_str);
    if matches!(source, Some("steam" | "epic")) || has_active_steam_import || has_active_epic_import
    {
        Some(Value::Bool(false))
    } else {
        local_is_deleted.cloned()
    }
}

/// A game the remote Steam import dropped.
pub fn resolve_missing_steam_import(game: &Obj, exists_remotely: bool) -> bool {
    str_of(game, "shop") == Some("steam")
        && is_true(game, "hasActiveSteamImport")
        && !exists_remotely
}

// ---- shared helpers -----------------------------------------------------------

/// The catalogue fields (`canonicalId`, `catalogueGame`, `availableShops`):
/// the remote's, else the local's.
fn merge_catalogue_metadata(target: &mut Obj, local: Option<&Obj>, remote: &Obj) {
    for key in ["canonicalId", "catalogueGame", "availableShops"] {
        let fallback = local.and_then(|l| l.get(key));
        // With no local game, a null remote value removes the key.
        let value = match local {
            Some(_) => coalesce(remote, key, fallback),
            None => nn(remote, key).cloned(),
        };
        assign(target, key, value);
    }
}

/// [`library_actions::merge_play_time`] written into `target`.
fn merge_play_time(target: &mut Obj, local: &Obj, remote: &Obj) {
    let (hydra, steam, epic) =
        library_actions::merge_play_time(local, &Value::Object(remote.clone()));
    target.insert("playTimeInMilliseconds".into(), num(hydra));
    target.insert("steamPlayTimeInMilliseconds".into(), num(steam));
    target.insert("epicPlayTimeInMilliseconds".into(), num(epic));
}

/// The achievement counts: Epic takes the remote's, else the local's; other
/// shops take the larger of the two.
fn merge_achievement_totals(target: &mut Obj, shop: Option<&str>, local: &Obj, remote: &Obj) {
    for key in ["achievementCount", "unlockedAchievementCount"] {
        let value = if shop == Some("epic") {
            nn(remote, key)
                .or_else(|| nn(local, key))
                .cloned()
                .unwrap_or_else(|| Value::from(0))
        } else {
            let read = |o: &Obj| nn(o, key).and_then(Value::as_f64).unwrap_or(0.0);
            num(read(local).max(read(remote)))
        };
        target.insert(key.into(), value);
    }
}

/// `collectionIds`, or the single `collectionId` of an older record.
fn collection_ids_of(source: Option<&Obj>) -> Value {
    let Some(source) = source else {
        return json!([]);
    };
    if let Some(ids @ Value::Array(_)) = source.get("collectionIds") {
        return ids.clone();
    }
    match source.get("collectionId") {
        Some(id) if truthy(Some(id)) => json!([id]),
        _ => json!([]),
    }
}

/// The later `lastTimePlayed`: the remote's when there is no local one or
/// it is newer, else the local one.
fn latest_last_time_played(local: &Obj, remote: &Obj) -> Option<Value> {
    let local_value = local.get("lastTimePlayed");
    if local_value.is_none_or(Value::is_null) {
        return remote.get("lastTimePlayed").cloned();
    }
    if let Some(remote_value) = remote.get("lastTimePlayed").filter(|v| truthy(Some(v)))
        && let (Some(r), Some(l)) = (date_ms(remote_value), local_value.and_then(date_ms))
        && r > l
    {
        return Some(remote_value.clone());
    }
    local_value.cloned()
}

/// A `local:` file wins; a missing remote field keeps the local value.
fn reconcile_custom_asset(local: Option<&Value>, remote: Option<&Value>) -> Option<Value> {
    let Some(remote) = remote else {
        return local.cloned();
    };
    if local
        .and_then(Value::as_str)
        .is_some_and(|l| l.starts_with("local:"))
    {
        return local.cloned();
    }
    Some(remote.clone())
}

/// (local field, remote field) for the custom artwork.
const CUSTOM_ASSETS: [(&str, &str); 4] = [
    ("customIconUrl", "customIconUrl"),
    ("customLogoImageUrl", "customLogoImageUrl"),
    ("customHeroImageUrl", "customLibraryHeroImageUrl"),
    ("customCoverImageUrl", "customLibraryImageUrl"),
];

// ---- Merging remote games ---------------------------------------------------

/// A local game with the remote row merged in.
fn merge_existing_game(
    local: &Obj,
    remote: &Obj,
    collection_ids: Value,
    remote_added: Value,
    can_reconcile_custom_artwork: bool,
) -> Obj {
    let mut game = local.clone();
    merge_catalogue_metadata(&mut game, Some(local), remote);
    if truthy(remote.get("catalogueGame")) {
        for key in ["title", "iconUrl", "libraryHeroImageUrl", "logoImageUrl"] {
            assign(&mut game, key, remote.get(key).cloned());
        }
    }
    let keep_null = str_of(local, "source") == Some("hydra")
        && local.get("remoteId") == Some(&Value::Null)
        && str_of(remote, "source") == Some("epic");
    assign(
        &mut game,
        "remoteId",
        if keep_null {
            Some(Value::Null)
        } else {
            remote.get("id").cloned()
        },
    );
    assign(
        &mut game,
        "addedToLibraryAt",
        Some(
            nn(local, "addedToLibraryAt")
                .cloned()
                .unwrap_or(remote_added),
        ),
    );
    assign(
        &mut game,
        "lastTimePlayed",
        latest_last_time_played(local, remote),
    );
    merge_play_time(&mut game, local, remote);
    assign(
        &mut game,
        "favorite",
        coalesce(remote, "isFavorite", local.get("favorite")),
    );
    assign(
        &mut game,
        "isHiddenFromOthers",
        coalesce(
            remote,
            "isHiddenFromOthers",
            local.get("isHiddenFromOthers"),
        ),
    );
    assign(
        &mut game,
        "isConcealed",
        Some(
            nn(remote, "isConcealed")
                .or_else(|| nn(local, "isConcealed"))
                .cloned()
                .unwrap_or(Value::Bool(false)),
        ),
    );
    assign(
        &mut game,
        "isPinned",
        coalesce(remote, "isPinned", local.get("isPinned")),
    );
    game.insert("collectionIds".into(), collection_ids);
    merge_achievement_totals(&mut game, str_of(remote, "shop"), local, remote);
    assign(
        &mut game,
        "platform",
        coalesce(remote, "platform", local.get("platform")),
    );
    game.insert(
        "source".into(),
        json!(resolve_library_source(
            local.get("source"),
            remote.get("source")
        )),
    );
    let steam_import = is_true(remote, "hasActiveSteamImport");
    let epic_import_flag = is_true(remote, "hasActiveEpicImport");
    game.insert("hasActiveSteamImport".into(), Value::Bool(steam_import));
    game.insert(
        "hasActiveEpicImport".into(),
        nn(remote, "hasActiveEpicImport")
            .or_else(|| nn(local, "hasActiveEpicImport"))
            .cloned()
            .unwrap_or(Value::Bool(false)),
    );
    assign(
        &mut game,
        "isDeleted",
        resolve_library_is_deleted(
            local.get("isDeleted"),
            remote.get("source"),
            steam_import,
            epic_import_flag,
        ),
    );
    if can_reconcile_custom_artwork {
        for (local_key, remote_key) in CUSTOM_ASSETS {
            assign(
                &mut game,
                local_key,
                reconcile_custom_asset(local.get(local_key), remote.get(remote_key)),
            );
        }
    }
    game
}

/// A new local game from a remote row.
fn create_local_game(remote: &Obj, collection_ids: Value, added: Value) -> Obj {
    let mut game = Obj::new();
    merge_catalogue_metadata(&mut game, None, remote);
    assign(&mut game, "objectId", remote.get("objectId").cloned());
    assign(&mut game, "title", remote.get("title").cloned());
    assign(&mut game, "remoteId", remote.get("id").cloned());
    assign(&mut game, "shop", remote.get("shop").cloned());
    assign(&mut game, "iconUrl", remote.get("iconUrl").cloned());
    assign(
        &mut game,
        "libraryHeroImageUrl",
        remote.get("libraryHeroImageUrl").cloned(),
    );
    assign(
        &mut game,
        "logoImageUrl",
        remote.get("logoImageUrl").cloned(),
    );
    game.insert("addedToLibraryAt".into(), added);
    assign(
        &mut game,
        "lastTimePlayed",
        remote.get("lastTimePlayed").cloned(),
    );
    let mut zero = Obj::new();
    zero.insert("playTimeInMilliseconds".into(), json!(0));
    merge_play_time(&mut game, &zero, remote);
    assign(
        &mut game,
        "hasManuallyUpdatedPlaytime",
        remote.get("hasManuallyUpdatedPlaytime").cloned(),
    );
    game.insert("isDeleted".into(), Value::Bool(false));
    for (local_key, remote_key) in [
        ("favorite", "isFavorite"),
        ("isHiddenFromOthers", "isHiddenFromOthers"),
        ("isConcealed", "isConcealed"),
        ("isPinned", "isPinned"),
    ] {
        game.insert(
            local_key.into(),
            nn(remote, remote_key)
                .cloned()
                .unwrap_or(Value::Bool(false)),
        );
    }
    game.insert("collectionIds".into(), collection_ids);
    merge_achievement_totals(&mut game, str_of(remote, "shop"), &Obj::new(), remote);
    game.insert(
        "platform".into(),
        nn(remote, "platform").cloned().unwrap_or(Value::Null),
    );
    game.insert(
        "source".into(),
        json!(resolve_library_source(None, remote.get("source"))),
    );
    game.insert(
        "hasActiveSteamImport".into(),
        Value::Bool(is_true(remote, "hasActiveSteamImport")),
    );
    game.insert(
        "hasActiveEpicImport".into(),
        Value::Bool(is_true(remote, "hasActiveEpicImport")),
    );
    for (local_key, remote_key) in CUSTOM_ASSETS {
        game.insert(
            local_key.into(),
            nn(remote, remote_key).cloned().unwrap_or(Value::Null),
        );
    }
    game
}

/// The local record for a remote row: merged into the local game, or a new
/// one.
pub fn build_merged_game(remote: &Obj, local: Option<&Obj>, can_reconcile: bool) -> Obj {
    let has_remote_collection_field = remote.get("collectionIds").is_some_and(Value::is_array)
        || remote.contains_key("collectionId");
    let collection_ids = if has_remote_collection_field {
        collection_ids_of(Some(remote))
    } else {
        collection_ids_of(local)
    };
    // the remote positions when the row has the field, else the local ones,
    // for the collections the game ends up in
    let collection_positions = library_actions::pick_collection_positions(
        if remote.contains_key("collectionPositions") {
            remote.get("collectionPositions")
        } else {
            local.and_then(|l| l.get("collectionPositions"))
        },
        &library_actions::collection_id_list(Some(&collection_ids)),
    );
    let remote_added = match remote.get("createdAt") {
        Some(created) if truthy(Some(created)) => js_date(created),
        _ => Value::Null,
    };
    let mut merged = match local {
        Some(local) => {
            merge_existing_game(local, remote, collection_ids, remote_added, can_reconcile)
        }
        None => create_local_game(remote, collection_ids, remote_added),
    };
    merged.insert("collectionPositions".into(), collection_positions);
    merged
}

/// For each collection whose order was saved after the merge read the
/// account (`collection_order_revision` then), the local position wins over
/// the one the merge brought.
pub fn keep_newer_local_collection_orders(
    merged: &Obj,
    local: &Obj,
    collection_order_revision: u64,
) -> Value {
    let mut positions = merged
        .get("collectionPositions")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    for collection_id in library_actions::collection_id_list(merged.get("collectionIds")) {
        if library_actions::collection_order_revision(Some(&collection_id))
            <= collection_order_revision
        {
            continue;
        }
        match local
            .get("collectionPositions")
            .and_then(|p| p.get(&collection_id))
        {
            Some(position) => {
                positions.insert(collection_id, position.clone());
            }
            None => {
                positions.remove(&collection_id);
            }
        }
    }
    Value::Object(positions)
}

/// The remote row's cover, or the Steam library capsule of a Steam game.
fn remote_cover_image_url(remote: &Obj) -> Value {
    if let Some(url) = remote.get("coverImageUrl").filter(|v| truthy(Some(v))) {
        return url.clone();
    }
    let identity = nn(remote, "catalogueGame")
        .and_then(Value::as_object)
        .unwrap_or(remote);
    if str_of(identity, "shop") != Some("steam") {
        return Value::Null;
    }
    let object_id = match identity.get("objectId") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => "undefined".into(),
    };
    Value::String(format!(
        "https://shared.steamstatic.com/store_item_assets/steam/apps/{object_id}/library_600x900_2x.jpg"
    ))
}

/// An Epic game keeps the cached default artwork of each kind that has a
/// timestamp; without an icon timestamp the icon is cleared.
pub(crate) fn preserve_epic_default_artwork(mut assets: Obj, cached: Option<&Obj>) -> Obj {
    if str_of(&assets, "shop") != Some("epic") {
        return assets;
    }
    let timestamps = cached
        .and_then(|c| c.get("epicArtworkUpdatedAtByType"))
        .cloned();
    let stamp = |kind: &str| truthy(timestamps.as_ref().and_then(|t| t.get(kind)));
    let cached_field = |key: &str| cached.and_then(|c| nn(c, key)).cloned();
    let icon = if stamp("icon") {
        cached_field("iconUrl").unwrap_or(Value::Null)
    } else {
        Value::Null
    };
    assets.insert("iconUrl".into(), icon);
    if stamp("portrait") {
        for key in ["coverImageUrl", "libraryImageUrl"] {
            let value = cached_field(key).or_else(|| assets.get(key).cloned());
            assign(&mut assets, key, value);
        }
    }
    if stamp("landscape") {
        let value = cached_field("libraryHeroImageUrl")
            .or_else(|| assets.get("libraryHeroImageUrl").cloned());
        assign(&mut assets, "libraryHeroImageUrl", value);
    }
    assign(&mut assets, "epicArtworkUpdatedAtByType", timestamps);
    assets
}

/// The shop assets of a remote row, over the local ones.
pub fn build_remote_shop_assets(
    remote: &Obj,
    local_game: Option<&Obj>,
    local_assets: Option<&Obj>,
    now: i64,
) -> Obj {
    let mut assets = Obj::new();
    assets.insert("updatedAt".into(), Value::from(now));
    if let Some(local) = local_assets {
        for (key, value) in local {
            assets.insert(key.clone(), value.clone());
        }
    }
    assign(&mut assets, "shop", remote.get("shop").cloned());
    assign(&mut assets, "objectId", remote.get("objectId").cloned());
    let title = if truthy(remote.get("catalogueGame")) {
        remote.get("title").cloned()
    } else {
        local_game
            .and_then(|g| g.get("title"))
            .filter(|t| truthy(Some(t)))
            .or_else(|| remote.get("title"))
            .cloned()
    };
    assign(&mut assets, "title", title);
    assets.insert("coverImageUrl".into(), remote_cover_image_url(remote));
    for key in [
        "libraryHeroImageUrl",
        "libraryHeroImagePositionY",
        "libraryImageUrl",
        "logoImageUrl",
        "iconUrl",
        "logoPosition",
        "downloadSources",
    ] {
        assign(&mut assets, key, remote.get(key).cloned());
    }
    let mut images = Obj::new();
    for source in [
        local_assets.and_then(|a| a.get("images")),
        remote.get("images"),
    ]
    .into_iter()
    .flatten()
    {
        if let Some(map) = source.as_object() {
            for (key, value) in map {
                images.insert(key.clone(), value.clone());
            }
        }
    }
    assets.insert("images".into(), Value::Object(images));
    let catalogue_shop = nn(remote, "catalogueGame")
        .or_else(|| local_game.and_then(|g| nn(g, "catalogueGame")))
        .and_then(|c| c.get("shop"))
        .and_then(Value::as_str);
    if catalogue_shop == Some("steam") {
        assets
    } else {
        preserve_epic_default_artwork(assets, local_assets)
    }
}

/// The shop-assets record the catalogue game gets from a remote row.
fn catalogue_assets(catalogue: &Obj, assets: &Obj) -> Obj {
    let mut entry = catalogue.clone();
    for key in [
        "updatedAt",
        "title",
        "iconUrl",
        "libraryHeroImageUrl",
        "libraryHeroImagePositionY",
        "libraryImageUrl",
        "coverImageUrl",
        "logoImageUrl",
        "logoPosition",
        "downloadSources",
        "images",
    ] {
        assign(&mut entry, key, assets.get(key).cloned());
    }
    entry
}

/// The custom asset field of each artwork selection type.
const SELECTION_TYPES: [(&str, &str); 4] = [
    ("icon", "customIconUrl"),
    ("logo", "customLogoImageUrl"),
    ("hero", "customHeroImageUrl"),
    ("grid", "customCoverImageUrl"),
];

/// Drop synced selections the account replaced. `remote_assets` uses the
/// local field names.
pub fn reconcile_remote_artwork_selection(
    current: &Obj,
    local_assets: &Obj,
    remote_assets: &Obj,
) -> (Obj, bool) {
    let mut selected = current.clone();
    let mut changed = false;
    for (kind, field) in SELECTION_TYPES {
        let Some(remote_value) = remote_assets.get(field) else {
            continue;
        };
        if str_of(local_assets, field).is_some_and(|l| l.starts_with("local:")) {
            continue;
        }
        let Some(selection) = selected.get(kind).filter(|s| truthy(Some(s))) else {
            continue;
        };
        if selection.get("url") == Some(remote_value) {
            continue;
        }
        if !truthy(selection.get("syncedAt")) {
            continue;
        }
        selected.remove(kind);
        changed = true;
    }
    (selected, changed)
}

/// The remote row's custom assets, under the local field names.
fn remote_custom_assets(remote: &Obj) -> Obj {
    let mut out = Obj::new();
    for (local_key, remote_key) in CUSTOM_ASSETS {
        if let Some(value) = remote.get(remote_key) {
            out.insert(local_key.into(), value.clone());
        }
    }
    out
}

/// An Epic import already removed: deleted, no import or import scope, and
/// no Epic playtime.
fn has_completed_epic_removal(game: &Obj) -> bool {
    is_true(game, "isDeleted")
        && game.get("hasActiveEpicImport") == Some(&Value::Bool(false))
        && !game.contains_key("epicImportScope")
        && game
            .get("epicPlayTimeInMilliseconds")
            .and_then(Value::as_f64)
            == Some(0.0)
}

/// A synced Epic game the remote library left out, with no Hydra write or
/// unsynced playtime pending, that wasn't removed yet.
fn needs_epic_owner_probe(key: &str, game: &Obj, remote_keys: &HashSet<String>) -> bool {
    str_of(game, "shop") == Some("epic")
        && truthy(game.get("remoteId"))
        && !remote_keys.contains(key)
        && !library_actions::has_pending_hydra_claim(key)
        && game
            .get("unsyncedDeltaPlayTimeInMilliseconds")
            .and_then(Value::as_f64)
            .unwrap_or(0.0)
            <= 0.0
        && !has_completed_epic_removal(game)
}

fn game_key_of(game: &Obj) -> String {
    let part = |key: &str| match game.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Null) => "null".into(),
        _ => "undefined".into(),
    };
    keys::game(&part("shop"), &part("objectId"))
}

// ---- Fetching remote games ----------------------------------------------------

/// The first page, then three pages at a time until one comes back short.
fn fetch_all_pages(
    api: &HydraApi,
    path: &str,
    params: &[(&'static str, String)],
) -> Result<Vec<Row>, ApiError> {
    let fetch_page = |page: usize| -> Result<Vec<Row>, ApiError> {
        let mut query: Vec<(&str, String)> = params.to_vec();
        query.push(("take", PAGE_SIZE.to_string()));
        query.push(("skip", (page * PAGE_SIZE).to_string()));
        match api.get_rows(path, &query, Options::default())? {
            Rows::List(games) => Ok(games),
            other => Err(ApiError::Network(format!(
                "Expected an array from {path}, received {}",
                match other {
                    Rows::Null => "null",
                    Rows::Fields(_) => "an object",
                    _ => "a value",
                }
            ))),
        }
    };
    let first = fetch_page(0)?;
    if first.len() < PAGE_SIZE {
        return Ok(first);
    }
    let mut all = first;
    let mut next = 1;
    loop {
        let pages: Vec<Result<Vec<Row>, ApiError>> = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..PAGE_FETCH_CONCURRENCY)
                .map(|offset| scope.spawn(move || fetch_page(next + offset)))
                .collect();
            handles
                .into_iter()
                .map(|h| {
                    h.join()
                        .unwrap_or_else(|_| Err(ApiError::Network("page fetch panicked".into())))
                })
                .collect()
        });
        let mut short = false;
        for page in pages {
            let page = page?;
            short |= page.len() < PAGE_SIZE;
            all.extend(page);
        }
        if short {
            break;
        }
        next += PAGE_FETCH_CONCURRENCY;
    }
    Ok(all)
}

/// The whole `/profile/games` list for a shop filter: in one or two large
/// pages through `updatedSince` (the API's delta route, asked from the
/// epoch, so every game), else `fetch_all_pages` (100 a page) when the API
/// doesn't have the route or its answer doesn't add up.
fn fetch_library(api: &HydraApi, params: &[(&'static str, String)]) -> Result<Vec<Row>, ApiError> {
    match fetch_library_since_epoch(api, params) {
        Ok(Some(games)) => Ok(games),
        Ok(None) => fetch_all_pages(api, "/profile/games", params),
        Err(ApiError::NotLoggedIn) => Err(ApiError::NotLoggedIn),
        Err(error) => {
            log::warn!("library: the updatedSince list failed ({error}), paging instead");
            fetch_all_pages(api, "/profile/games", params)
        }
    }
}

/// `GET /profile/games?updatedSince=<epoch>&take=1000[&cursor=]`:
/// `{ games, removed, total, syncedAt, nextCursor }`. `None` when the answer
/// isn't that shape (an API before the route answers the plain array), or the
/// pages don't hold `total` games (the library changed between them).
fn fetch_library_since_epoch(
    api: &HydraApi,
    params: &[(&'static str, String)],
) -> Result<Option<Vec<Row>>, ApiError> {
    const EPOCH: &str = "1970-01-01T00:00:00.000Z";
    const TAKE: usize = 1000;
    // far more than any library needs: a cursor that never ends stops here
    const MAX_PAGES: usize = 50;
    let mut all: Vec<Row> = Vec::new();
    let mut cursor: Option<String> = None;
    let mut total: Option<u64> = None;
    for _ in 0..MAX_PAGES {
        let mut query: Vec<(&str, String)> = params.to_vec();
        query.push(("updatedSince", EPOCH.to_string()));
        query.push(("take", TAKE.to_string()));
        if let Some(cursor) = &cursor {
            query.push(("cursor", cursor.clone()));
        }
        let Rows::Fields(mut answer) =
            api.get_rows("/profile/games", &query, Options::default())?
        else {
            return Ok(None);
        };
        let Some(Rows::List(games)) = answer.remove("games").map(|games| Rows::parse(games.get()))
        else {
            return Ok(None);
        };
        all.extend(games);
        let field =
            |key: &str| -> Option<Value> { serde_json::from_str(answer.get(key)?.get()).ok() };
        total = field("total").and_then(|total| total.as_u64()).or(total);
        match field("nextCursor") {
            Some(Value::String(next)) if !next.is_empty() => cursor = Some(next),
            _ => {
                return Ok((total == Some(all.len() as u64)).then_some(all));
            }
        }
    }
    Ok(None)
}

/// The account library, classics, and both hidden lists (older APIs answer
/// 404 for the hidden ones).
pub fn fetch_remote_profile_games(api: &HydraApi) -> Result<Vec<Value>, ApiError> {
    fetch_remote_rows(api)?.iter().map(remote_value).collect()
}

fn fetch_remote_rows(api: &HydraApi) -> Result<Vec<Row>, ApiError> {
    let launchbox = || vec![("shop", "launchbox".to_string())];
    let hidden = |params: Vec<(&'static str, String)>| {
        fetch_all_pages(api, "/profile/games/hidden", &params).or_else(|error| match error {
            ApiError::Status { status: 404, .. } => Ok(Vec::new()),
            other => Err(other),
        })
    };
    let (default, classics, hidden_games, hidden_classics) = std::thread::scope(|scope| {
        let default = scope.spawn(|| fetch_library(api, &[]));
        let classics = scope.spawn(|| fetch_library(api, &launchbox()).unwrap_or_default());
        let hidden_games = scope.spawn(|| hidden(Vec::new()));
        let hidden_classics = scope.spawn(|| hidden(launchbox()));
        let join = |h: std::thread::ScopedJoinHandle<'_, Result<Vec<Row>, ApiError>>| {
            h.join()
                .unwrap_or_else(|_| Err(ApiError::Network("fetch panicked".into())))
        };
        (
            join(default),
            classics.join().unwrap_or_default(),
            join(hidden_games),
            join(hidden_classics),
        )
    });
    let mut all = default?;
    all.extend(classics);
    all.extend(hidden_games?);
    all.extend(hidden_classics?);
    crate::executables::remember_library(&all);
    Ok(all)
}

// ---- the merge ----------------------------------------------------------------

/// What a merge needs to know about the session.
pub struct MergeContext<'a> {
    /// Logged in with an active subscription.
    pub can_reconcile_custom_artwork: bool,
    /// The signed-in account (environment + userId).
    pub auth: Option<AuthContext>,
    /// The account (and the caller's run) is still the same.
    pub current: &'a (dyn Fn() -> bool + Sync),
    /// Progress: (processed, total).
    pub progress: Option<&'a (dyn Fn(usize, usize) + Sync)>,
    /// The Epic link the caller already confirmed (the Epic sync); `None`
    /// reads GET /profile/integrations/epic when a row has an Epic import.
    pub epic_connection_id: Option<&'a str>,
}

/// The signed-in account: the API URL and the token's `userId`.
pub fn auth_context(db: &Db) -> Option<AuthContext> {
    let token = db
        .get::<Value>(keys::AUTH)?
        .get("accessToken")?
        .as_str()?
        .to_string();
    let user_id = crate::screenshots::user_id_from_token(&token)?;
    Some(AuthContext {
        environment: crate::config::api_url().trim_end_matches('/').to_string(),
        user_id,
    })
}

/// Why a merge stopped early.
#[derive(Debug)]
pub enum MergeStop {
    /// The account changed (or the caller cancelled).
    Stale,
    Api(ApiError),
    Db(hydra_db::Error),
    /// The remote rows have Epic imports but Epic isn't connected anymore.
    EpicDisconnected,
}

impl std::fmt::Display for MergeStop {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MergeStop::Stale => f.write_str("library-context-changed"),
            MergeStop::Api(error) => write!(f, "{error}"),
            MergeStop::Db(error) => write!(f, "{error}"),
            MergeStop::EpicDisconnected => f.write_str("epic-not-connected"),
        }
    }
}

impl From<hydra_db::Error> for MergeStop {
    fn from(error: hydra_db::Error) -> Self {
        MergeStop::Db(error)
    }
}

/// What a merge wrote, for logs and checks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MergeReport {
    pub remote_games: usize,
    pub created: usize,
    pub updated: usize,
    pub hidden_steam_imports: usize,
    pub epic_probes: usize,
    pub epic_removed: usize,
    pub artwork_selections_changed: usize,
}

fn parsed(record: Option<&[u8]>) -> Option<Obj> {
    serde_json::from_slice(record?).ok()
}

fn put_changed(
    batch: &mut Batch,
    sublevel: &str,
    key: &str,
    record: &Obj,
    stored: Option<&[u8]>,
) -> Result<(), hydra_db::Error> {
    let bytes = serde_json::to_vec(record)?;
    if stored != Some(bytes.as_slice()) || batch.contains_in(sublevel, key) {
        batch.put_raw_in(sublevel, key, &bytes);
    }
    Ok(())
}

/// Read the local rows, write the merged rows and their shop assets in one
/// batch, under the library write lock.
fn merge_chunk(
    db: &Db,
    remote_games: &[&Obj],
    ctx: &MergeContext<'_>,
    epic_connection_id: Option<&str>,
    hydra_revision: u64,
    collection_order_revision: u64,
    report: &mut MergeReport,
) -> Result<(), MergeStop> {
    let artwork: Vec<(String, Obj, Option<Obj>, Obj)> = library_actions::with_write_lock(|| {
        let mut batch = Batch::default();
        let mut artwork = Vec::new();
        let now = now_ms();
        for remote in remote_games {
            let key = game_key_of(remote);
            let stored = db.get_raw_in(keys::GAMES, &key);
            let stored_assets = db.get_raw_in(keys::GAME_SHOP_ASSETS, &key);
            let local: Option<Obj> = parsed(stored.as_deref());
            let local_assets: Option<Obj> = parsed(stored_assets.as_deref());
            let mut merged =
                build_merged_game(remote, local.as_ref(), ctx.can_reconcile_custom_artwork);
            if let Some(local) = &local
                && library_actions::hydra_playtime_revision(Some(&key)) > hydra_revision
            {
                for field in [
                    "playTimeInMilliseconds",
                    "hasManuallyUpdatedPlaytime",
                    "lastTimePlayed",
                ] {
                    assign(&mut merged, field, local.get(field).cloned());
                }
            }
            if let Some(local) = &local {
                let positions =
                    keep_newer_local_collection_orders(&merged, local, collection_order_revision);
                merged.insert("collectionPositions".into(), positions);
            }
            if truthy(remote.get("hasActiveEpicImport"))
                && let (Some(auth), Some(connection)) = (&ctx.auth, epic_connection_id)
            {
                merged.insert(
                    "epicImportScope".into(),
                    json!({
                        "environment": auth.environment,
                        "userId": auth.user_id,
                        "connectionId": connection,
                    }),
                );
            } else if remote.get("hasActiveEpicImport") == Some(&Value::Bool(false)) {
                merged.remove("epicImportScope");
            }
            if local.is_some() {
                report.updated += 1;
            } else {
                report.created += 1;
            }
            put_changed(&mut batch, keys::GAMES, &key, &merged, stored.as_deref())?;
            let assets =
                build_remote_shop_assets(remote, local.as_ref(), local_assets.as_ref(), now);
            put_changed(
                &mut batch,
                keys::GAME_SHOP_ASSETS,
                &key,
                &assets,
                stored_assets.as_deref(),
            )?;
            if let Some(catalogue) = nn(remote, "catalogueGame").and_then(Value::as_object) {
                let catalogue_key = game_key_of(catalogue);
                if catalogue_key != key {
                    let stored = db.get_raw_in(keys::GAME_SHOP_ASSETS, &catalogue_key);
                    let cached: Option<Obj> = parsed(stored.as_deref());
                    put_changed(
                        &mut batch,
                        keys::GAME_SHOP_ASSETS,
                        &catalogue_key,
                        &preserve_epic_default_artwork(
                            catalogue_assets(catalogue, &assets),
                            cached.as_ref(),
                        ),
                        stored.as_deref(),
                    )?;
                }
            }
            if ctx.can_reconcile_custom_artwork
                && let Some(selection) = db.get_in::<Obj>(keys::ARTWORK_SELECTION, &key)
            {
                artwork.push((key, selection, local, (*remote).clone()));
            }
        }
        if !(ctx.current)() {
            return Err(MergeStop::Stale);
        }
        db.write(batch)?;
        Ok(artwork)
    })?;
    for (key, selection, local, remote) in artwork {
        if sync_artwork_selection(db, &key, &selection, local.as_ref(), &remote)? {
            report.artwork_selections_changed += 1;
        }
    }
    Ok(())
}

/// Drop synced selections the account replaced. TODO(customization):
/// uploading the unsynced artwork selection comes with the artwork picker.
fn sync_artwork_selection(
    db: &Db,
    key: &str,
    selection: &Obj,
    local: Option<&Obj>,
    remote: &Obj,
) -> Result<bool, MergeStop> {
    let current = selection
        .get("selected")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let empty = Obj::new();
    let (selected, changed) = reconcile_remote_artwork_selection(
        &current,
        local.unwrap_or(&empty),
        &remote_custom_assets(remote),
    );
    if !changed {
        return Ok(false);
    }
    if selected.is_empty() {
        db.delete_in(keys::ARTWORK_SELECTION, key)?;
        return Ok(true);
    }
    let mut next = selection.clone();
    next.insert("selected".into(), Value::Object(selected));
    next.insert("updatedAt".into(), Value::from(now_ms()));
    db.put_in(keys::ARTWORK_SELECTION, key, &next)?;
    Ok(true)
}

/// Keep installations, but hide games a destructive Steam cleanup removed
/// from the account.
fn hide_games_removed_from_steam_import(
    db: &Db,
    remote_keys: &HashSet<String>,
) -> Result<usize, hydra_db::Error> {
    let updates: Vec<(String, Obj)> = db
        .entries_where::<Obj>(keys::GAMES, |key, game| {
            resolve_missing_steam_import(game, remote_keys.contains(key))
        })?
        .into_iter()
        .map(|(key, mut game)| {
            game.insert("hasActiveSteamImport".into(), Value::Bool(false));
            game.insert("isDeleted".into(), Value::Bool(true));
            (key, game)
        })
        .collect();
    let count = updates.len();
    for chunk in updates.chunks(MERGE_WRITE_CHUNK_SIZE) {
        let mut batch = Batch::default();
        for (key, game) in chunk {
            batch.put_in(keys::GAMES, key, game)?;
        }
        db.write(batch)?;
    }
    Ok(count)
}

/// An Epic row missing from the snapshot is asked for directly; a 404 marks
/// the import removed.
fn reconcile_missing_epic_game(
    db: &Db,
    api: &HydraApi,
    key: &str,
    remote_id: &Value,
    object_id: &str,
    remote_keys: &HashSet<String>,
    ctx: &MergeContext<'_>,
) -> Result<bool, MergeStop> {
    if !(ctx.current)() {
        return Err(MergeStop::Stale);
    }
    let still_needed = |game: &Obj| {
        game.get("remoteId") == Some(remote_id) && needs_epic_owner_probe(key, game, remote_keys)
    };
    if !db
        .get_in::<Obj>(keys::GAMES, key)
        .is_some_and(|g| still_needed(&g))
    {
        return Ok(false);
    }
    let result = api.get(
        &format!("/profile/games/epic/{}", encode_component(object_id)),
        &[],
        Options::default(),
    );
    if !(ctx.current)() {
        return Err(MergeStop::Stale);
    }
    match result {
        Err(ApiError::Status { status: 404, .. }) => {}
        _ => return Ok(false),
    }
    let removed = library_actions::with_write_lock(|| -> Result<bool, MergeStop> {
        let Some(mut latest) = db.get_in::<Obj>(keys::GAMES, key) else {
            return Ok(false);
        };
        if !(ctx.current)() || !still_needed(&latest) {
            return Ok(false);
        }
        latest.insert("remoteId".into(), Value::Null);
        latest.insert("epicPlayTimeInMilliseconds".into(), json!(0));
        latest.insert("hasActiveEpicImport".into(), Value::Bool(false));
        latest.remove("epicImportScope");
        latest.insert("isDeleted".into(), Value::Bool(true));
        db.put_in(keys::GAMES, key, &latest)?;
        Ok(true)
    })?;
    if !(ctx.current)() {
        return Err(MergeStop::Stale);
    }
    Ok(removed)
}

/// The remote library into the local one. `Ok` means the whole merge ran
/// for the same account.
pub fn merge_with_remote_games(
    db: &Db,
    api: &HydraApi,
    ctx: &MergeContext<'_>,
) -> Result<MergeReport, MergeStop> {
    if !(ctx.current)() {
        return Err(MergeStop::Stale);
    }
    let hydra_revision = library_actions::hydra_playtime_revision(None);
    let collection_order_revision = library_actions::collection_order_revision(None);
    let remote_games = fetch_remote_rows(api).map_err(MergeStop::Api)?;
    if !(ctx.current)() {
        return Err(MergeStop::Stale);
    }
    merge_fetched_games(
        db,
        api,
        &remote_games,
        ctx,
        hydra_revision,
        collection_order_revision,
    )
}

fn remote_value(row: &Row) -> Result<Value, ApiError> {
    serde_json::from_str(row.get())
        .map_err(|error| ApiError::Network(format!("Unreadable game: {error}")))
}

fn remote_game(row: &Row) -> Result<Option<Obj>, ApiError> {
    Ok(match remote_value(row)? {
        Value::Object(game) => Some(game),
        _ => None,
    })
}

struct RemoteGames<'a> {
    rows: Vec<&'a Row>,
    keys: HashSet<String>,
    has_epic_import: bool,
}

fn remote_games_in(rows: &[Row]) -> Result<RemoteGames<'_>, ApiError> {
    let mut remote = RemoteGames {
        rows: Vec::with_capacity(rows.len()),
        keys: HashSet::with_capacity(rows.len()),
        has_epic_import: false,
    };
    for row in rows {
        if let Some(game) = remote_game(row)? {
            remote.has_epic_import |= truthy(game.get("hasActiveEpicImport"));
            remote.keys.insert(game_key_of(&game));
            remote.rows.push(row);
        }
    }
    Ok(remote)
}

/// The merge over rows already fetched (tests and dry runs reuse it).
pub fn merge_fetched_games(
    db: &Db,
    api: &HydraApi,
    remote_games: &[Row],
    ctx: &MergeContext<'_>,
    hydra_revision: u64,
    collection_order_revision: u64,
) -> Result<MergeReport, MergeStop> {
    let RemoteGames {
        rows: remote,
        keys: remote_keys,
        has_epic_import,
    } = remote_games_in(remote_games).map_err(MergeStop::Api)?;
    let mut epic_connection_id: Option<String> = ctx.epic_connection_id.map(str::to_string);
    if epic_connection_id.is_none() && has_epic_import {
        let connection = api
            .get("/profile/integrations/epic", &[], Options::default())
            .map_err(MergeStop::Api)?;
        if !truthy(connection.get("connected")) {
            return Err(MergeStop::EpicDisconnected);
        }
        epic_connection_id = connection
            .get("connectionId")
            .and_then(Value::as_str)
            .map(str::to_string);
    }
    if !(ctx.current)() {
        return Err(MergeStop::Stale);
    }
    let candidates: Vec<(String, Obj)> = db.entries_where(keys::GAMES, |key, game| {
        needs_epic_owner_probe(key, game, &remote_keys)
    })?;
    if !(ctx.current)() {
        return Err(MergeStop::Stale);
    }
    let total = remote.len() + candidates.len();
    let mut processed = 0;
    let mut report = MergeReport {
        remote_games: remote.len(),
        ..Default::default()
    };
    if let Some(progress) = ctx.progress {
        progress(processed, total);
    }
    for chunk in remote.chunks(MERGE_WRITE_CHUNK_SIZE) {
        if !(ctx.current)() {
            return Err(MergeStop::Stale);
        }
        let games: Vec<Obj> = chunk
            .iter()
            .filter_map(|row| remote_game(row).ok().flatten())
            .collect();
        merge_chunk(
            db,
            &games.iter().collect::<Vec<_>>(),
            ctx,
            epic_connection_id.as_deref(),
            hydra_revision,
            collection_order_revision,
            &mut report,
        )?;
        if !(ctx.current)() {
            return Err(MergeStop::Stale);
        }
        processed += chunk.len();
        if let Some(progress) = ctx.progress {
            progress(processed, total);
        }
    }
    report.hidden_steam_imports = library_actions::with_write_lock(|| {
        if !(ctx.current)() {
            return Err(MergeStop::Stale);
        }
        hide_games_removed_from_steam_import(db, &remote_keys).map_err(MergeStop::Db)
    })?;
    report.epic_probes = candidates.len();
    for batch in candidates.chunks(TARGETED_MERGE_CONCURRENCY) {
        if !(ctx.current)() {
            return Err(MergeStop::Stale);
        }
        let results: Vec<Result<bool, MergeStop>> = std::thread::scope(|scope| {
            let handles: Vec<_> = batch
                .iter()
                .map(|(key, game)| {
                    let remote_keys = &remote_keys;
                    scope.spawn(move || {
                        let remote_id = game.get("remoteId").cloned().unwrap_or(Value::Null);
                        let object_id = str_of(game, "objectId").unwrap_or_default();
                        reconcile_missing_epic_game(
                            db,
                            api,
                            key,
                            &remote_id,
                            object_id,
                            remote_keys,
                            ctx,
                        )
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().unwrap_or(Err(MergeStop::Stale)))
                .collect()
        });
        for result in results {
            if result? {
                report.epic_removed += 1;
            }
            processed += 1;
            if let Some(progress) = ctx.progress {
                progress(processed, total);
            }
        }
    }
    if !(ctx.current)() {
        return Err(MergeStop::Stale);
    }
    Ok(report)
}

/// Percent-encodes a URI component: only ASCII letters, digits and
/// `-_.!~*'()` stay as they are.
pub fn encode_component(value: &str) -> String {
    value
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

// ---- Uploading local games ------------------------------------------------------

/// The games the upload sends: not deleted, never synced, not custom and not
/// Epic imports.
pub fn upload_candidates(games: &[(String, Obj)]) -> Vec<(String, Obj)> {
    games
        .iter()
        .filter(|(_, game)| is_upload_candidate(game))
        .cloned()
        .collect()
}

fn is_upload_candidate(game: &Obj) -> bool {
    !truthy(game.get("isDeleted"))
        && game.get("remoteId") == Some(&Value::Null)
        && str_of(game, "shop") != Some("custom")
        && str_of(game, "source") != Some("epic")
}

/// One `/profile/games/batch` item.
pub fn upload_item(game: &Obj) -> Value {
    // Whole milliseconds: null and blank strings are 0, booleans 0 or 1, and
    // a missing or unreadable value goes up as null.
    let play_time = match game.get("playTimeInMilliseconds") {
        Some(Value::Null) => json!(0),
        Some(Value::Bool(b)) => json!(i64::from(*b)),
        Some(Value::Number(n)) => n.as_f64().map_or(Value::Null, |ms| num(ms.trunc())),
        Some(Value::String(s)) if s.trim().is_empty() => json!(0),
        Some(Value::String(s)) => s
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|f| f.is_finite())
            .map_or(Value::Null, |ms| num(ms.trunc())),
        _ => Value::Null,
    };
    let mut item = Obj::new();
    assign(&mut item, "objectId", game.get("objectId").cloned());
    item.insert("playTimeInMilliseconds".into(), play_time);
    assign(&mut item, "shop", game.get("shop").cloned());
    assign(
        &mut item,
        "lastTimePlayed",
        game.get("lastTimePlayed").cloned(),
    );
    assign(&mut item, "isFavorite", game.get("favorite").cloned());
    item.insert(
        "isPinned".into(),
        nn(game, "isPinned").cloned().unwrap_or(Value::Bool(false)),
    );
    Value::Object(item)
}

static DRY_RUN_LOGGED: AtomicBool = AtomicBool::new(false);

/// Uploads the games never synced: each chunk is read again right before it
/// goes up, so games synced meanwhile are skipped. Returns how many games
/// were sent (or would be, in a dry run).
pub fn upload_local_games(
    db: &Db,
    api: &HydraApi,
    current: &(dyn Fn() -> bool + Sync),
) -> Result<usize, hydra_db::Error> {
    if !current() {
        return Ok(0);
    }
    let candidates: Vec<(String, Obj)> =
        db.entries_where(keys::GAMES, |_, game| is_upload_candidate(game))?;
    let dry = dry_run();
    let mut sent = 0;
    for chunk in candidates.chunks(UPLOAD_CHUNK_SIZE) {
        if !current() {
            return Ok(sent);
        }
        // After the chunk's games' earlier Hydra writes (a registration or
        // playtime PUT still out), read again.
        let chunk_keys: Vec<&str> = chunk.iter().map(|(key, _)| key.as_str()).collect();
        let upload = || {
            let latest: Vec<Obj> = chunk
                .iter()
                .filter_map(|(key, _)| db.get_in::<Obj>(keys::GAMES, key))
                .filter(|game| {
                    !truthy(game.get("isDeleted"))
                        && game.get("remoteId") == Some(&Value::Null)
                        && str_of(game, "source") != Some("epic")
                })
                .collect();
            if latest.is_empty() || !api.is_logged_in() {
                return 0;
            }
            let body = Value::Array(latest.iter().map(upload_item).collect());
            if dry {
                if !DRY_RUN_LOGGED.swap(true, Ordering::SeqCst) {
                    eprintln!("[library-sync] dry run: uploads are printed, not sent");
                }
                eprintln!("[library-sync] dry run: POST /profile/games/batch {body}");
                return latest.len();
            }
            // A failed chunk doesn't stop the others. Signed out, the API
            // client refuses before any request; the account checks are the
            // queue's `current` before and after.
            let answer = api.post(
                "/profile/games/batch",
                &body,
                Options {
                    needs_auth: true,
                    timeout: Some(GAME_REQUEST_TIMEOUT),
                },
            );
            match answer {
                Ok(_) => latest.len(),
                Err(ApiError::NotLoggedIn) => 0,
                Err(error) => {
                    log::error!("[library-sync] games batch failed: {error}");
                    latest.len()
                }
            }
        };
        if let Ok(count) = crate::game_requests::queue().run(&chunk_keys, current, upload) {
            sent += count;
        }
    }
    Ok(sent)
}

// ---- Merging one imported game --------------------------------------------------

/// One game the API returned after a targeted write (Steam game exit sync,
/// emulator imports, the Epic playtime sync). `collection_order_revision`:
/// [`library_actions::collection_order_revision`] from before the read, so
/// a collection order saved meanwhile keeps its local positions (`None`:
/// the positions come as the API sent them).
pub fn merge_imported_profile_game(
    local: &Obj,
    remote: &Obj,
    collection_order_revision: Option<u64>,
) -> Obj {
    let mut game = local.clone();
    merge_catalogue_metadata(&mut game, Some(local), remote);
    let keep_null = str_of(local, "source") == Some("hydra")
        && local.get("remoteId") == Some(&Value::Null)
        && str_of(remote, "source") == Some("epic");
    assign(
        &mut game,
        "remoteId",
        if keep_null {
            Some(Value::Null)
        } else {
            remote.get("id").cloned()
        },
    );
    // addedToLibraryAt: the local one, else the remote `createdAt`
    let added = nn(local, "addedToLibraryAt").cloned().unwrap_or_else(|| {
        remote
            .get("createdAt")
            .filter(|v| truthy(Some(v)))
            .map(js_date)
            .unwrap_or(Value::Null)
    });
    game.insert("addedToLibraryAt".into(), added);
    // A local date always wins; the remote one only fills an empty field.
    let remote_last = remote
        .get("lastTimePlayed")
        .filter(|v| truthy(Some(v)))
        .and_then(date_ms);
    let last = match remote_last {
        Some(remote_ms) if !truthy(local.get("lastTimePlayed")) => Some(json!(ms_iso(remote_ms))),
        _ => local.get("lastTimePlayed").cloned(),
    };
    assign(&mut game, "lastTimePlayed", last);
    merge_play_time(&mut game, local, remote);
    let steam_import = is_true(remote, "hasActiveSteamImport");
    game.insert("hasActiveSteamImport".into(), Value::Bool(steam_import));
    game.insert(
        "hasActiveEpicImport".into(),
        nn(remote, "hasActiveEpicImport")
            .or_else(|| nn(local, "hasActiveEpicImport"))
            .cloned()
            .unwrap_or(Value::Bool(false)),
    );
    assign(
        &mut game,
        "isDeleted",
        resolve_library_is_deleted(
            local.get("isDeleted"),
            None,
            steam_import,
            is_true(remote, "hasActiveEpicImport"),
        ),
    );
    for (local_key, remote_key) in [
        ("hasManuallyUpdatedPlaytime", "hasManuallyUpdatedPlaytime"),
        ("favorite", "isFavorite"),
        ("isPinned", "isPinned"),
        ("collectionIds", "collectionIds"),
    ] {
        assign(
            &mut game,
            local_key,
            coalesce(remote, remote_key, local.get(local_key)),
        );
    }
    // The remote positions when the row has the field, else the local ones,
    // for the game's collections (the remote list, else the local one)
    let collection_ids = library_actions::collection_id_list(
        nn(remote, "collectionIds").or_else(|| nn(local, "collectionIds")),
    );
    let positions = library_actions::pick_collection_positions(
        if remote.contains_key("collectionPositions") {
            remote.get("collectionPositions")
        } else {
            local.get("collectionPositions")
        },
        &collection_ids,
    );
    game.insert("collectionPositions".into(), positions);
    if let Some(revision) = collection_order_revision {
        let positions = keep_newer_local_collection_orders(&game, local, revision);
        game.insert("collectionPositions".into(), positions);
    }
    game
}

fn ms_iso(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|d| d.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
        .unwrap_or_default()
}

// ---- Account change --------------------------------------------------------------

/// A game without the previous account's state: no remote id, and only
/// custom games stay hidden from others or concealed.
pub fn reset_account_scoped_game_state(game: &Obj) -> Obj {
    let mut game = game.clone();
    game.insert("remoteId".into(), Value::Null);
    crate::custom_games_sync::forget_account(&mut game);
    let custom = str_of(&game, "shop") == Some("custom");
    for field in ["isHiddenFromOthers", "isConcealed"] {
        let kept = custom && truthy(game.get(field));
        game.insert(field.into(), Value::Bool(kept));
    }
    game
}

/// A new account signed in; the previous account's remote ids and
/// visibility no longer apply.
pub fn clear_games_remote_ids(db: &Db) -> Result<usize, hydra_db::Error> {
    library_actions::with_write_lock(|| {
        let games: Vec<(String, Obj)> = db.entries(keys::GAMES)?;
        let mut batch = Batch::default();
        for (key, game) in &games {
            batch.put_in(keys::GAMES, key, &reset_account_scoped_game_state(game))?;
        }
        db.write(batch)?;
        Ok(games.len())
    })
}

/// Counts of the local library against the remote one (dry-run report).
pub fn summarize(db: &Db) -> HashMap<&'static str, usize> {
    let games: Vec<(String, Obj)> = db.entries(keys::GAMES).unwrap_or_default();
    let mut out = HashMap::new();
    out.insert("games", games.len());
    out.insert(
        "deleted",
        games
            .iter()
            .filter(|(_, g)| truthy(g.get("isDeleted")))
            .count(),
    );
    out.insert(
        "with remoteId",
        games
            .iter()
            .filter(|(_, g)| truthy(g.get("remoteId")))
            .count(),
    );
    out.insert("upload candidates", upload_candidates(&games).len());
    out.insert(
        "steam imports",
        games
            .iter()
            .filter(|(_, g)| is_true(g, "hasActiveSteamImport"))
            .count(),
    );
    out
}
