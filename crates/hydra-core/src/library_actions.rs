//! Library writes behind the game actions: favorite, pin, visibility,
//! collections (which keeps the positions of the collections the game stays
//! in), adding and removing games, playtime changes, patching a game record
//! and registering a game with the API.
//!
//! Every local write goes through one lock and reads the record again before
//! patching it, so concurrent actions never lose each other's fields.

use std::sync::Mutex;

use hydra_db::{Db, keys};
use serde_json::{Map, Value, json};

use crate::api::{ApiError, HydraApi, Options};
use crate::custom_games_sync;
use crate::game_requests::{self, AuthScope};

type Obj = Map<String, Value>;

static WRITE_QUEUE: Mutex<()> = Mutex::new(());

/// One read-modify-write of the library at a time. Keep network requests
/// outside the closure.
pub fn with_write_lock<R>(task: impl FnOnce() -> R) -> R {
    let _guard = WRITE_QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    task()
}

/// Playtime revisions: a merge that started before a manual playtime change
/// keeps the local playtime.
static PLAYTIME_REVISIONS: Mutex<(u64, Vec<(String, u64)>)> = Mutex::new((0, Vec::new()));

pub fn mark_hydra_playtime_changed(key: &str) {
    let mut state = PLAYTIME_REVISIONS.lock().unwrap_or_else(|e| e.into_inner());
    state.0 += 1;
    let revision = state.0;
    match state.1.iter_mut().find(|(k, _)| k == key) {
        Some(entry) => entry.1 = revision,
        None => state.1.push((key.to_string(), revision)),
    }
}

/// The latest revision overall (`None`) or of one game.
pub fn hydra_playtime_revision(key: Option<&str>) -> u64 {
    let state = PLAYTIME_REVISIONS.lock().unwrap_or_else(|e| e.into_inner());
    match key {
        None => state.0,
        Some(key) => state
            .1
            .iter()
            .find(|(k, _)| k == key)
            .map_or(0, |(_, r)| *r),
    }
}

/// Collection order revisions: a merge that read the account's library
/// before a collection's order was saved keeps the local positions for it.
static COLLECTION_ORDER_REVISIONS: Mutex<(u64, Vec<(String, u64)>)> = Mutex::new((0, Vec::new()));

pub fn mark_collection_order_changed(collection_id: &str) {
    let mut state = COLLECTION_ORDER_REVISIONS
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    state.0 += 1;
    let revision = state.0;
    match state.1.iter_mut().find(|(id, _)| id == collection_id) {
        Some(entry) => entry.1 = revision,
        None => state.1.push((collection_id.to_string(), revision)),
    }
}

/// The latest revision overall (`None`) or of one collection.
pub fn collection_order_revision(collection_id: Option<&str>) -> u64 {
    let state = COLLECTION_ORDER_REVISIONS
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    match collection_id {
        None => state.0,
        Some(id) => state.1.iter().find(|(c, _)| c == id).map_or(0, |(_, r)| *r),
    }
}

/// The positions of the collections the game is in, finite numbers only.
pub fn pick_collection_positions(positions: Option<&Value>, collection_ids: &[String]) -> Value {
    let Some(Value::Object(positions)) = positions else {
        return Value::Object(Obj::new());
    };
    Value::Object(
        positions
            .iter()
            .filter(|(id, position)| {
                collection_ids.iter().any(|c| c == *id)
                    && position.as_f64().is_some_and(f64::is_finite)
            })
            .map(|(id, position)| (id.clone(), position.clone()))
            .collect(),
    )
}

/// The ids of a `collectionIds` JSON value.
pub fn collection_id_list(ids: Option<&Value>) -> Vec<String> {
    ids.and_then(Value::as_array)
        .map(|ids| {
            ids.iter()
                .filter_map(|id| id.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// Claims: a Hydra write for this game is in flight (the Epic owner probe
/// leaves it alone).
static HYDRA_CLAIMS: Mutex<Vec<(String, usize)>> = Mutex::new(Vec::new());

pub fn has_pending_hydra_claim(key: &str) -> bool {
    HYDRA_CLAIMS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .any(|(k, n)| k == key && *n > 0)
}

pub fn with_hydra_claim<R>(key: &str, task: impl FnOnce() -> R) -> R {
    {
        let mut claims = HYDRA_CLAIMS.lock().unwrap_or_else(|e| e.into_inner());
        match claims.iter_mut().find(|(k, _)| k == key) {
            Some(entry) => entry.1 += 1,
            None => claims.push((key.to_string(), 1)),
        }
    }
    let result = task();
    let mut claims = HYDRA_CLAIMS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(index) = claims.iter().position(|(k, _)| k == key) {
        claims[index].1 -= 1;
        if claims[index].1 == 0 {
            claims.swap_remove(index);
        }
    }
    result
}

fn auth() -> Options {
    Options {
        needs_auth: true,
        ..Default::default()
    }
}

/// Signed in, with the per-game request timeout (the account check is
/// [`AuthScope::request`]).
fn game_request() -> Options {
    Options {
        needs_auth: true,
        timeout: Some(game_requests::TIMEOUT),
    }
}

/// A game's LevelDB key: `shop:objectId`.
pub fn game_key(shop: &str, object_id: &str) -> String {
    format!("{shop}:{object_id}")
}

fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// Patch the latest record; deleted or missing games are left alone.
/// Returns the updated record.
pub fn update_game_record(
    db: &Db,
    key: &str,
    patch: impl FnOnce(&mut Obj),
) -> Result<Option<Obj>, hydra_db::Error> {
    let _guard = WRITE_QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut game) = db.get_in::<Obj>(keys::GAMES, key) else {
        return Ok(None);
    };
    if truthy(game.get("isDeleted")) {
        return Ok(None);
    }
    patch(&mut game);
    db.put_in(keys::GAMES, key, &game)?;
    Ok(Some(game))
}

#[derive(Debug)]
pub enum ActionError {
    NotFoundLocal,
    /// The account changed before the write.
    ContextChanged,
    Api(ApiError),
    Db(hydra_db::Error),
}

impl std::fmt::Display for ActionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ActionError::NotFoundLocal => f.write_str("game/not-found-local"),
            ActionError::ContextChanged => f.write_str("library-context-changed"),
            ActionError::Api(error) => write!(f, "{error}"),
            ActionError::Db(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for ActionError {}

impl From<ApiError> for ActionError {
    fn from(error: ApiError) -> Self {
        ActionError::Api(error)
    }
}

impl From<hydra_db::Error> for ActionError {
    fn from(error: hydra_db::Error) -> Self {
        ActionError::Db(error)
    }
}

/// The API's `game/not-found` (the library entry was never created remotely).
fn is_game_not_found(error: &ApiError) -> bool {
    matches!(error, ApiError::Status { body: Some(body), .. }
        if body.get("message").and_then(Value::as_str) == Some("game/not-found"))
}

fn local_game(db: &Db, key: &str) -> Option<Obj> {
    db.get_in::<Obj>(keys::GAMES, key)
}

/// Favorite or unfavorite a game.
pub fn set_favorite(
    db: &Db,
    api: &HydraApi,
    shop: &str,
    object_id: &str,
    favorite: bool,
) -> Result<(), ActionError> {
    let key = game_key(shop, object_id);
    if local_game(db, &key).is_none() {
        return Ok(());
    }
    if shop != "custom" {
        // Fire and forget.
        let path = format!(
            "/profile/games/{shop}/{object_id}/{}",
            if favorite { "favorite" } else { "unfavorite" }
        );
        let _ = api.put(&path, &Value::Null, auth());
    }
    update_game_record(db, &key, |game| {
        game.insert("favorite".into(), Value::Bool(favorite));
    })?;
    custom_games_sync::changed(shop);
    Ok(())
}

/// Pin or unpin a game.
pub fn set_pinned(
    db: &Db,
    api: &HydraApi,
    shop: &str,
    object_id: &str,
    pin: bool,
) -> Result<(), ActionError> {
    let key = game_key(shop, object_id);
    if local_game(db, &key).is_none() {
        return Ok(());
    }
    if pin {
        let response = api.put(
            &format!("/profile/games/{shop}/{object_id}/pin"),
            &Value::Null,
            auth(),
        )?;
        let pinned_date = response.get("pinnedDate").cloned().unwrap_or(Value::Null);
        update_game_record(db, &key, |game| {
            game.insert("isPinned".into(), Value::Bool(true));
            game.insert("pinnedDate".into(), pinned_date);
        })?;
    } else {
        api.put(
            &format!("/profile/games/{shop}/{object_id}/unpin"),
            &Value::Null,
            auth(),
        )?;
        update_game_record(db, &key, |game| {
            game.insert("isPinned".into(), Value::Bool(false));
            game.insert("pinnedDate".into(), Value::Null);
        })?;
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    HiddenFromOthers,
    Concealed,
}

/// Hide a game from others or conceal it; returns (isHiddenFromOthers,
/// isConcealed) as saved.
pub fn set_visibility(
    db: &Db,
    api: &HydraApi,
    shop: &str,
    object_id: &str,
    field: Visibility,
    value: bool,
) -> Result<(bool, bool), ActionError> {
    let key = game_key(shop, object_id);
    let game = local_game(db, &key)
        .filter(|g| !truthy(g.get("isDeleted")))
        .ok_or(ActionError::NotFoundLocal)?;
    if shop == "custom" {
        let updated = update_game_record(db, &key, |game| {
            let name = match field {
                Visibility::HiddenFromOthers => "isHiddenFromOthers",
                Visibility::Concealed => "isConcealed",
            };
            game.insert(name.into(), Value::Bool(value));
        })?
        .ok_or(ActionError::NotFoundLocal)?;
        custom_games_sync::changed(shop);
        return Ok((
            truthy(updated.get("isHiddenFromOthers")),
            truthy(updated.get("isConcealed")),
        ));
    }
    let path = format!(
        "/profile/games/{shop}/{object_id}/{}",
        if field == Visibility::HiddenFromOthers {
            "hide"
        } else {
            "conceal"
        }
    );
    let save = || {
        if value {
            api.put(&path, &Value::Null, auth())
        } else {
            api.delete(&path, auth())
        }
    };
    let saved = match save() {
        Ok(saved) => saved,
        Err(error) if is_game_not_found(&error) => {
            create_game(db, api, &game)?;
            save()?
        }
        Err(error) => return Err(error.into()),
    };
    let hidden = saved
        .get("isHiddenFromOthers")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let concealed = saved
        .get("isConcealed")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    update_game_record(db, &key, |game| {
        game.insert("isHiddenFromOthers".into(), Value::Bool(hidden));
        game.insert("isConcealed".into(), Value::Bool(concealed));
    })?;
    Ok((hidden, concealed))
}

/// Put a game in exactly these collections.
pub fn assign_collections(
    db: &Db,
    api: &HydraApi,
    shop: &str,
    object_id: &str,
    collection_ids: &[String],
) -> Result<(), ActionError> {
    let key = game_key(shop, object_id);
    let game = local_game(db, &key).ok_or(ActionError::NotFoundLocal)?;
    if shop != "custom" {
        let path = format!("/profile/games/{shop}/{object_id}/collection");
        let body = json!({ "collectionIds": collection_ids });
        match api.put(&path, &body, auth()) {
            Ok(_) => {}
            Err(error) if is_game_not_found(&error) => {
                create_game(db, api, &game)?;
                api.put(&path, &body, auth())?;
            }
            Err(error) => return Err(error.into()),
        }
    }
    // the positions come from the latest record, kept for the collections
    // the game is still in
    update_game_record(db, &key, |game| {
        let positions = pick_collection_positions(game.get("collectionPositions"), collection_ids);
        game.insert("collectionIds".into(), json!(collection_ids));
        game.insert("collectionPositions".into(), positions);
    })?;
    Ok(())
}

/// The account's (hydra, steam, epic) playtime of a game, in ms.
pub fn remote_play_time_parts(remote: &Value) -> (f64, f64, f64) {
    let to_ms = |seconds: f64| {
        if seconds.is_finite() && seconds >= 0.0 {
            seconds * 1000.0
        } else {
            0.0
        }
    };
    let by_platform = remote.get("runtimeByPlatform");
    let platform = |name: &str| {
        by_platform
            .and_then(|p| p.get(name))
            .and_then(Value::as_f64)
    };
    let combined = remote
        .get("runtime")
        .and_then(Value::as_f64)
        .or_else(|| remote.get("playTimeInSeconds").and_then(Value::as_f64))
        .or_else(|| {
            remote
                .get("playTimeInMilliseconds")
                .and_then(Value::as_f64)
                .map(|ms| ms / 1000.0)
        })
        .unwrap_or(0.0);
    let (hydra, steam, epic) = (platform("hydra"), platform("steam"), platform("epic"));
    if hydra.is_some() || steam.is_some() || epic.is_some() {
        let hydra_ms = match hydra {
            Some(seconds) => to_ms(seconds),
            None => (to_ms(combined) - to_ms(steam.unwrap_or(0.0)) - to_ms(epic.unwrap_or(0.0)))
                .max(0.0),
        };
        return (
            hydra_ms,
            to_ms(steam.unwrap_or(0.0)),
            to_ms(epic.unwrap_or(0.0)),
        );
    }
    (to_ms(combined), 0.0, 0.0)
}

/// (hydra, steam, epic) playtime after a sync: the larger Hydra playtime of
/// the two, and the local Epic playtime when the account has none.
pub fn merge_play_time(local: &Obj, remote: &Value) -> (f64, f64, f64) {
    let supports_epic = remote
        .get("runtimeByPlatform")
        .and_then(|p| p.get("epic"))
        .is_some_and(Value::is_number)
        || remote
            .get("hasActiveEpicImport")
            .is_some_and(Value::is_boolean);
    let local_epic = local
        .get("epicPlayTimeInMilliseconds")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    let mut remote = remote.clone();
    if !supports_epic && local_epic != 0.0 {
        // A missing or null `runtimeByPlatform` starts empty.
        if let Some(r) = remote.as_object_mut() {
            let platforms = r.entry("runtimeByPlatform").or_insert_with(|| json!({}));
            if !platforms.is_object() {
                *platforms = json!({});
            }
            if let Value::Object(platforms) = platforms {
                platforms.insert("epic".into(), json!(local_epic / 1000.0));
            }
        }
    }
    let (hydra, steam, epic) = remote_play_time_parts(&remote);
    let local_hydra = local
        .get("playTimeInMilliseconds")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    (local_hydra.max(hydra), steam, epic)
}

/// Drop any old download record and make sure the game is in the library.
pub fn prepare_game_entry(
    db: &Db,
    key: &str,
    title: &str,
    object_id: &str,
    shop: &str,
) -> Result<(), hydra_db::Error> {
    let game = db.get_in::<Obj>(keys::GAMES, key);
    let assets = db.get_in::<Obj>(keys::GAME_SHOP_ASSETS, key);
    db.delete_in(keys::DOWNLOADS, key)?;
    let _guard = WRITE_QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    if game.is_some() {
        let Some(mut latest) = db.get_in::<Obj>(keys::GAMES, key) else {
            return Ok(());
        };
        latest.insert("isDeleted".into(), Value::Bool(false));
        latest.insert("source".into(), Value::from("hydra"));
        if shop == "epic" {
            latest.insert("remoteId".into(), Value::Null);
        }
        db.put_in(keys::GAMES, key, &latest)
    } else {
        let asset = |name: &str| {
            assets
                .as_ref()
                .and_then(|a| a.get(name))
                .cloned()
                .unwrap_or(Value::Null)
        };
        let game = serde_json::json!({
            "title": title,
            "iconUrl": asset("iconUrl"),
            "libraryHeroImageUrl": asset("libraryHeroImageUrl"),
            "logoImageUrl": asset("logoImageUrl"),
            "objectId": object_id,
            "shop": shop,
            "remoteId": null,
            "playTimeInMilliseconds": 0,
            "lastTimePlayed": null,
            "addedToLibraryAt": now_iso(),
            "isDeleted": false,
        });
        db.put_in(keys::GAMES, key, &game)
    }
}

/// Fills the artwork a library record lacks from its shop assets.
pub fn fill_artwork(db: &Db, key: &str, assets: &Obj) -> Result<(), hydra_db::Error> {
    with_write_lock(|| {
        let Some(mut game) = local_game(db, key) else {
            return Ok(());
        };
        let mut changed = false;
        for field in ["iconUrl", "libraryHeroImageUrl", "logoImageUrl"] {
            let lacks = !truthy(game.get(field));
            if let Some(url) = assets.get(field).filter(|url| lacks && truthy(Some(url))) {
                game.insert(field.into(), url.clone());
                changed = true;
            }
        }
        if changed {
            db.put_in(keys::GAMES, key, &game)?;
        }
        Ok(())
    })
}

pub fn create_game(db: &Db, api: &HydraApi, game: &Obj) -> Result<(), ActionError> {
    create_game_in(db, api, game, AuthScope::capture(api))
}

/// Register a local game with the API for the account `scope` was captured
/// in: queued behind the game's other Hydra writes, the POST carrying the
/// account and the 20 s timeout; nothing is written once the account
/// changed.
pub fn create_game_in(
    db: &Db,
    api: &HydraApi,
    game: &Obj,
    scope: AuthScope,
) -> Result<(), ActionError> {
    let shop = game.get("shop").and_then(Value::as_str).unwrap_or_default();
    if shop == "custom" || game.get("source").and_then(Value::as_str) == Some("epic") {
        return Ok(());
    }
    let object_id = game
        .get("objectId")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let key = game_key(shop, object_id);
    let current = || scope.is_current(api);
    with_hydra_claim(&key, || {
        game_requests::queue()
            .run(&[&key], current, || {
                create_game_claimed(db, api, shop, object_id, &key, scope)
            })
            .map_err(|_| ActionError::ContextChanged)?
    })
}

fn create_game_claimed(
    db: &Db,
    api: &HydraApi,
    shop: &str,
    object_id: &str,
    key: &str,
    scope: AuthScope,
) -> Result<(), ActionError> {
    let key = key.to_string();
    let revision = hydra_playtime_revision(None);
    let Some(local) = local_game(db, &key) else {
        return Ok(());
    };
    if truthy(local.get("isDeleted")) || local.get("source").and_then(Value::as_str) == Some("epic")
    {
        return Ok(());
    }
    let body = json!({
        "objectId": object_id,
        "playTimeInMilliseconds": local.get("playTimeInMilliseconds").and_then(Value::as_f64).unwrap_or(0.0).trunc(),
        "shop": shop,
        "lastTimePlayed": local.get("lastTimePlayed").cloned().unwrap_or(Value::Null),
    });
    match scope.request(api, || api.post("/profile/games", &body, game_request())) {
        Ok(response) => {
            let _guard = WRITE_QUEUE.lock().unwrap_or_else(|e| e.into_inner());
            if !scope.is_current(api) {
                return Err(ActionError::ContextChanged);
            }
            let Some(mut latest) = local_game(db, &key) else {
                return Ok(());
            };
            let (hydra, steam, epic) = merge_play_time(&latest, &response);
            latest.insert(
                "remoteId".into(),
                response.get("id").cloned().unwrap_or(Value::Null),
            );
            latest.insert("source".into(), json!("hydra"));
            // a manual playtime change while the request was out wins
            if hydra_playtime_revision(Some(&key)) <= revision {
                latest.insert("playTimeInMilliseconds".into(), json!(hydra));
            }
            latest.insert("steamPlayTimeInMilliseconds".into(), json!(steam));
            latest.insert("epicPlayTimeInMilliseconds".into(), json!(epic));
            if latest.get("addedToLibraryAt").is_none_or(Value::is_null) {
                let added = response
                    .get("createdAt")
                    .cloned()
                    .unwrap_or_else(|| json!(now_iso()));
                latest.insert("addedToLibraryAt".into(), added);
            }
            if latest.get("lastTimePlayed").is_none_or(Value::is_null) {
                latest.insert(
                    "lastTimePlayed".into(),
                    response
                        .get("lastTimePlayed")
                        .cloned()
                        .unwrap_or(Value::Null),
                );
            }
            db.put_in(keys::GAMES, &key, &latest)?;
            Ok(())
        }
        Err(error) => {
            let _guard = WRITE_QUEUE.lock().unwrap_or_else(|e| e.into_inner());
            if scope.is_current(api)
                && let Some(mut latest) = local_game(db, &key)
            {
                latest.insert("source".into(), json!("hydra"));
                latest.insert("remoteId".into(), Value::Null);
                db.put_in(keys::GAMES, &key, &latest)?;
            }
            Err(error.into())
        }
    }
}

/// Now as an ISO-8601 UTC string with milliseconds.
pub const MANUAL_EXECUTABLE_PATH: &str = "manualExecutablePath";

pub fn is_manual_executable(game: &Map<String, Value>, executable: &str) -> bool {
    game.get(MANUAL_EXECUTABLE_PATH).and_then(Value::as_str) == Some(executable)
}

pub fn now_iso() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// Revive a removed entry or create one from the shop assets, then register
/// it with the API.
pub fn add_to_library(
    db: &Db,
    api: &HydraApi,
    shop: &str,
    object_id: &str,
    title: &str,
    platform: Option<&str>,
) -> Result<(), ActionError> {
    let key = game_key(shop, object_id);
    let assets: Option<Obj> = db.get_in(keys::GAME_SHOP_ASSETS, &key);
    let resolved_platform = platform.map(str::to_string).or_else(|| {
        (shop == "launchbox")
            .then(|| {
                let prefix = format!("{shop}:{object_id}:");
                db.entries_with_prefix::<Obj>(keys::GAME_SHOP_CACHE, &prefix)
                    .ok()?
                    .into_iter()
                    .find(|(_, v)| v.get("platform").is_some_and(|p| !p.is_null()))
                    .and_then(|(_, v)| {
                        v.get("platform")
                            .and_then(Value::as_str)
                            .map(str::to_string)
                    })
            })
            .flatten()
    });
    {
        let _guard = WRITE_QUEUE.lock().unwrap_or_else(|e| e.into_inner());
        let game = match local_game(db, &key) {
            Some(mut game) => {
                clear_finished_download(db, &key);
                game.insert("isDeleted".into(), Value::Bool(false));
                if game.get("addedToLibraryAt").is_none_or(Value::is_null) {
                    game.insert("addedToLibraryAt".into(), json!(now_iso()));
                }
                game.insert("source".into(), json!("hydra"));
                if shop == "epic" {
                    game.insert("remoteId".into(), Value::Null);
                }
                if let Some(platform) = &resolved_platform
                    && game
                        .get("platform")
                        .is_none_or(|p| p.is_null() || p.as_str() == Some(""))
                {
                    game.insert("platform".into(), json!(platform));
                }
                game
            }
            None => {
                let asset = |field: &str| {
                    assets
                        .as_ref()
                        .and_then(|a| a.get(field))
                        .cloned()
                        .unwrap_or(Value::Null)
                };
                let mut game = Obj::new();
                game.insert("title".into(), json!(title));
                game.insert("iconUrl".into(), asset("iconUrl"));
                game.insert("libraryHeroImageUrl".into(), asset("libraryHeroImageUrl"));
                game.insert("logoImageUrl".into(), asset("logoImageUrl"));
                game.insert("objectId".into(), json!(object_id));
                game.insert("shop".into(), json!(shop));
                game.insert("remoteId".into(), Value::Null);
                game.insert("isDeleted".into(), Value::Bool(false));
                game.insert("playTimeInMilliseconds".into(), json!(0));
                game.insert("lastTimePlayed".into(), Value::Null);
                game.insert("addedToLibraryAt".into(), json!(now_iso()));
                game.insert(
                    "platform".into(),
                    resolved_platform.map(Value::from).unwrap_or(Value::Null),
                );
                game.insert("source".into(), json!("hydra"));
                game
            }
        };
        db.put_in(keys::GAMES, &key, &game)?;
    }
    if let Some(hook) = ON_ADDED.get() {
        hook(db, api, shop, object_id);
    }
    if let Some(game) = local_game(db, &key) {
        // A failed registration is ignored.
        let _ = create_game(db, api, &game);
    }
    // TODO(achievements): sync the new game's achievement files.
    Ok(())
}

type OnAdded = Box<dyn Fn(&Db, &HydraApi, &str, &str) + Send + Sync>;

static ON_ADDED: std::sync::OnceLock<OnAdded> = std::sync::OnceLock::new();

pub fn set_on_added(hook: OnAdded) {
    let _ = ON_ADDED.set(hook);
}

/// Drop a removed or finished download entry (active and seeding ones
/// stay).
fn clear_finished_download(db: &Db, key: &str) {
    let Some(download) = db.get_in::<Obj>(keys::DOWNLOADS, key) else {
        return;
    };
    let status = download
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let flag = |field: &str| download.get(field).and_then(Value::as_bool) == Some(true);
    // Removed, or finished and neither active-like (extracting) nor
    // seeding
    let active_like = matches!(status, "active" | "extracting") || flag("extracting");
    let seeding = status == "seeding" || flag("shouldSeed");
    let discard = status == "removed"
        || (!active_like && !seeding && matches!(status, "complete" | "seeding"));
    if discard {
        let _ = db.delete_in(keys::DOWNLOADS, key);
    }
}

/// Mark the game deleted, drop custom art (and its local files), reset shop
/// assets and the artwork selection, and remove the remote entry.
pub fn remove_from_library(
    db: &Db,
    api: &HydraApi,
    shop: &str,
    object_id: &str,
) -> Result<(), ActionError> {
    let key = game_key(shop, object_id);
    let Some(game) = local_game(db, &key) else {
        return Ok(());
    };
    let url_fields: &[&str] = if shop == "custom" {
        &[
            "iconUrl",
            "logoImageUrl",
            "libraryHeroImageUrl",
            "customCoverImageUrl",
        ]
    } else {
        &[
            "customIconUrl",
            "customLogoImageUrl",
            "customHeroImageUrl",
            "customCoverImageUrl",
        ]
    };
    let local_assets: Vec<String> = url_fields
        .iter()
        .filter_map(|field| game.get(*field).and_then(Value::as_str))
        .filter_map(|url| url.strip_prefix("local:").map(str::to_string))
        .collect();
    {
        let _guard = WRITE_QUEUE.lock().unwrap_or_else(|e| e.into_inner());
        // A sync may have written to the record since it was read.
        let mut updated = local_game(db, &key).unwrap_or_else(|| game.clone());
        // No executable path.
        updated.insert("executablePath".into(), Value::Null);
        updated.insert("isDeleted".into(), Value::Bool(true));
        if shop != "custom" {
            for field in [
                "customIconUrl",
                "customLogoImageUrl",
                "customHeroImageUrl",
                "customCoverImageUrl",
            ] {
                updated.insert(field.into(), Value::Null);
            }
        }
        db.put_in(keys::GAMES, &key, &updated)?;
    }
    // Wake the souvenir worker: the game's queued souvenirs stop
    crate::souvenir_worker::trigger();
    let _ = db.delete_in(keys::ARTWORK_SELECTION, &key);
    if let Some(remote_id) = game
        .get("remoteId")
        .and_then(Value::as_str)
        .filter(|r| !r.is_empty())
    {
        let _ = api.delete(&format!("/profile/games/{remote_id}"), auth());
    }
    for path in local_assets {
        let _ = std::fs::remove_file(path);
    }
    custom_games_sync::changed(shop);
    Ok(())
}

/// Percent-encodes a path segment: only ASCII letters, digits and
/// `-_.!~*'()` stay as they are.
fn encode_segment(value: &str) -> String {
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

/// PUT /profile/games/:shop/:id/playtime when synced, then the record
/// (hasManuallyUpdatedPlaytime, source "hydra"); queued behind the game's
/// other Hydra writes, for the account it was asked in.
pub fn change_playtime(
    db: &Db,
    api: &HydraApi,
    shop: &str,
    object_id: &str,
    seconds: u64,
) -> Result<(), ActionError> {
    let key = game_key(shop, object_id);
    let scope = AuthScope::capture(api);
    let current = || scope.is_current(api);
    with_hydra_claim(&key, || {
        game_requests::queue()
            .run(&[&key], current, || {
                let Some(game) = local_game(db, &key) else {
                    return Ok(());
                };
                if has_remote_id(&game) {
                    scope
                        .request(api, || {
                            api.put(
                                &format!(
                                    "/profile/games/{shop}/{}/playtime",
                                    encode_segment(object_id)
                                ),
                                &serde_json::json!({ "playTimeInSeconds": seconds }),
                                game_request(),
                            )
                        })
                        .map_err(ActionError::Api)?;
                }
                // The app resets a running session's ticks (hydra-launch)
                update_current_record(db, api, scope, &key, |game| {
                    mark_hydra_playtime_changed(&key);
                    game.insert("source".into(), Value::from("hydra"));
                    game.insert("playTimeInMilliseconds".into(), Value::from(seconds * 1000));
                    game.insert("hasManuallyUpdatedPlaytime".into(), Value::Bool(true));
                    game.insert("unsyncedDeltaPlayTimeInMilliseconds".into(), Value::from(0));
                    custom_games_sync::mark_playtime_replaced(game);
                })
            })
            .map_err(|_| ActionError::ContextChanged)?
    })?;
    custom_games_sync::changed(shop);
    Ok(())
}

/// DELETE /profile/games/:shop/:id/playtime when synced, then zero the
/// record; queued like the change.
pub fn reset_playtime(
    db: &Db,
    api: &HydraApi,
    shop: &str,
    object_id: &str,
) -> Result<(), ActionError> {
    let key = game_key(shop, object_id);
    let scope = AuthScope::capture(api);
    let current = || scope.is_current(api);
    game_requests::queue()
        .run(&[&key], current, || {
            let Some(game) = local_game(db, &key) else {
                return Ok(());
            };
            if has_remote_id(&game) {
                scope
                    .request(api, || {
                        api.delete(
                            &format!(
                                "/profile/games/{shop}/{}/playtime",
                                encode_segment(object_id)
                            ),
                            game_request(),
                        )
                    })
                    .map_err(ActionError::Api)?;
            }
            update_current_record(db, api, scope, &key, |game| {
                mark_hydra_playtime_changed(&key);
                game.insert("playTimeInMilliseconds".into(), Value::from(0));
                game.insert("lastTimePlayed".into(), Value::Null);
                game.insert("hasManuallyUpdatedPlaytime".into(), Value::Bool(false));
                game.insert("unsyncedDeltaPlayTimeInMilliseconds".into(), Value::from(0));
                custom_games_sync::mark_playtime_replaced(game);
            })
        })
        .map_err(|_| ActionError::ContextChanged)??;
    custom_games_sync::changed(shop);
    Ok(())
}

fn has_remote_id(game: &Obj) -> bool {
    game.get("remoteId")
        .and_then(Value::as_str)
        .is_some_and(|r| !r.is_empty())
}

/// The read-modify-write, only while the account is still the one the
/// action was asked in.
fn update_current_record(
    db: &Db,
    api: &HydraApi,
    scope: AuthScope,
    key: &str,
    patch: impl FnOnce(&mut Obj),
) -> Result<(), ActionError> {
    let _guard = WRITE_QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    if !scope.is_current(api) {
        return Err(ActionError::ContextChanged);
    }
    let Some(mut game) = local_game(db, key) else {
        return Ok(());
    };
    patch(&mut game);
    db.put_in(keys::GAMES, key, &game)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn artwork_fills_only_what_a_record_lacks() {
        let dir = std::env::temp_dir().join(format!("hydra-fill-artwork-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = Db::open(&dir).unwrap();
        prepare_game_entry(&db, "steam:1", "Game", "1", "steam").unwrap();
        db.update_in(keys::GAMES, "steam:1", |game| {
            game["logoImageUrl"] = json!("mine");
        })
        .unwrap();

        let assets = json!({ "iconUrl": "icon", "logoImageUrl": "logo", "title": "Other" });
        fill_artwork(&db, "steam:1", assets.as_object().unwrap()).unwrap();
        let game = local_game(&db, "steam:1").unwrap();
        assert_eq!(game["iconUrl"], "icon");
        assert_eq!(game["logoImageUrl"], "mine");
        assert_eq!(game["libraryHeroImageUrl"], Value::Null);
        assert_eq!(game["title"], "Game");

        fill_artwork(&db, "steam:2", assets.as_object().unwrap()).unwrap();
        assert!(local_game(&db, "steam:2").is_none());
        drop(db);
        let _ = std::fs::remove_dir_all(dir);
    }
}
