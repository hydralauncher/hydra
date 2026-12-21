//! Classics (`launchbox`) game pages: the shop details (the Hydra API's
//! basic info and shop details, cached in the Electron app's LevelDB
//! sublevels, so an existing install's cache is read) and the hero's
//! cover/platform data.

use std::collections::HashSet;
use std::sync::{Arc, LazyLock, Mutex};

use hydra_core::api::{HydraApi, Options};
use hydra_db::{Db, keys};
use serde_json::{Value, json};

/// Where the hero's visible strip sits, in percent from the top; null is the
/// middle. The API's shop details always carry it, so assets cached without
/// the key are older than the field.
const HERO_POSITION_Y: &str = "libraryHeroImagePositionY";

/// The games whose older artwork was refreshed in this run, one try each.
static REFRESHED: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);

/// What the classics hero needs besides the shop details.
#[derive(Clone, Debug, Default)]
pub struct Classics {
    pub title: String,
    pub platform: Option<String>,
    /// The box art shown in the hero and its blurred backdrop.
    pub cover: Option<String>,
    /// The shop details' RetroAchievements game id (the connect banner, the
    /// RetroAchievements achievements)
    pub ra_game_id: Option<i64>,
    /// The sidebar's classics details
    pub details: LaunchboxDetails,
}

/// The shop details' platform, genres' names and SKUs (the sidebar's
/// Details).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LaunchboxDetails {
    pub platform: Option<String>,
    pub genres: Vec<String>,
    pub skus: Vec<String>,
}

impl LaunchboxDetails {
    fn of(details: Option<&Value>) -> Self {
        let list = |key: &str, name: Option<&str>| -> Vec<String> {
            details
                .and_then(|d| d.get(key))
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(|item| match name {
                            Some(field) => item.get(field).and_then(Value::as_str),
                            None => item.as_str(),
                        })
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default()
        };
        LaunchboxDetails {
            platform: non_empty(details.and_then(|d| d.get("platform"))),
            genres: list("genres", Some("name")),
            skus: list("skus", None),
        }
    }

    pub fn has_content(&self) -> bool {
        self.platform.is_some() || !self.genres.is_empty() || !self.regions().is_empty()
    }

    /// The regions the SKUs name, in a fixed order.
    pub fn regions(&self) -> Vec<&'static str> {
        let found: Vec<&str> = self
            .skus
            .iter()
            .filter_map(|s| hydra_emulators::discs::sku_region(s))
            .collect();
        ["US", "EU", "JP", "KR", "ASIA"]
            .into_iter()
            .filter(|r| found.contains(r))
            .collect()
    }
}

fn non_empty(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) | Some(Value::Bool(false)) => false,
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// The classics details in the Steam appdetails shape the page renders.
fn map_details(
    object_id: &str,
    basic: Option<&Value>,
    entry: Option<&Value>,
    cached: Option<&Value>,
    language: &str,
) -> Value {
    let data = entry.and_then(|e| e.get("data")).filter(|d| !d.is_null());
    let field = |key: &str| data.and_then(|d| d.get(key));
    let strings = |key: &str| {
        field(key)
            .filter(|v| v.is_array())
            .cloned()
            .unwrap_or_else(|| json!([]))
    };
    let description = field("description")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let genres: Vec<Value> = field("genres")
        .and_then(Value::as_array)
        .map(|g| {
            g.iter()
                .enumerate()
                .map(|(i, name)| json!({ "id": i.to_string(), "name": name }))
                .collect()
        })
        .unwrap_or_default();
    let screenshots: Vec<Value> = field("screenshots")
        .and_then(Value::as_array)
        .map(|s| {
            s.iter()
                .enumerate()
                .map(|(i, url)| json!({ "id": i, "path_thumbnail": url, "path_full": url }))
                .collect()
        })
        .unwrap_or_default();
    let mut details = json!({
        "objectId": object_id,
        "name": field("title").and_then(Value::as_str).or_else(|| basic.and_then(|b| b.get("title")).and_then(Value::as_str)).unwrap_or_default(),
        "retroAchievementsGameId": basic
            .and_then(|b| b.get("retroAchievementsGameId"))
            .filter(|v| !v.is_null())
            .or_else(|| cached.and_then(|c| c.get("retroAchievementsGameId")))
            .cloned()
            .unwrap_or(Value::Null),
        "steam_appid": 0,
        "detailed_description": description,
        "about_the_game": description,
        "short_description": "",
        "developers": strings("developers"),
        "publishers": strings("publishers"),
        "genres": genres,
        "supported_languages": "",
        "screenshots": screenshots,
        "pc_requirements": { "minimum": "", "recommended": "" },
        "mac_requirements": { "minimum": "", "recommended": "" },
        "linux_requirements": { "minimum": "", "recommended": "" },
        "release_date": {
            "coming_soon": false,
            "date": field("releaseDate").and_then(Value::as_str)
                .or_else(|| basic.and_then(|b| b.get("releaseDate")).and_then(Value::as_str))
                .unwrap_or_default(),
        },
        "content_descriptors": { "ids": [] },
    });
    let map = details.as_object_mut().expect("object");
    if data.is_some() {
        map.insert("descriptionLanguage".into(), json!(language));
    }
    if let Some(platform) = entry
        .and_then(|e| e.get("platform"))
        .filter(|v| !v.is_null())
        .or_else(|| field("platform").filter(|v| !v.is_null()))
    {
        map.insert("platform".into(), platform.clone());
    }
    if let Some(skus) = entry.and_then(|e| e.get("skus")).filter(|v| !v.is_null()) {
        map.insert("skus".into(), skus.clone());
    }
    details
}

/// Whether cached shop details have the newer fields, in `language`.
fn has_new_fields(cached: &Value, language: &str) -> bool {
    (truthy(cached.get("platform")) || truthy(cached.get("skus")))
        && cached
            .get("retroAchievementsGameId")
            .is_some_and(Value::is_number)
        && cached.get("descriptionLanguage").and_then(Value::as_str) == Some(language)
}

/// The shop details and assets of a classics game, from the cache when it has
/// the newer fields, else from the API (and written back to the cache).
pub fn fetch(
    db: Option<&Arc<Db>>,
    api: Option<&Arc<HydraApi>>,
    object_id: &str,
    language: &str,
) -> (Option<Value>, Option<Value>) {
    let shop = "launchbox";
    let cache_key = keys::game_shop_cache_item(shop, object_id, language);
    let game_key = keys::game(shop, object_id);
    let cached: Option<Value> = db.and_then(|db| db.get_in(keys::GAME_SHOP_CACHE, &cache_key));
    let cached_assets: Option<Value> =
        db.and_then(|db| db.get_in(keys::GAME_SHOP_ASSETS, &game_key));

    if cached.as_ref().is_some_and(|c| has_new_fields(c, language)) {
        let assets_have_new_fields = cached_assets
            .as_ref()
            .is_some_and(|a| a.get(HERO_POSITION_Y).is_some());
        // older artwork shows now; the next visit gets the refreshed one
        if !assets_have_new_fields
            && let (Some(db), Some(api)) = (db, api)
            && REFRESHED.lock().unwrap().insert(object_id.to_string())
        {
            let (db, api) = (db.clone(), api.clone());
            let (object_id, language) = (object_id.to_string(), language.to_string());
            let cached = (cached.clone(), cached_assets.clone());
            std::thread::spawn(move || refresh(Some(&db), &api, &object_id, &language, cached));
        }
        return (cached, cached_assets);
    }

    match api {
        Some(api) => refresh(db, api, object_id, language, (cached, cached_assets)),
        None => (cached, cached_assets),
    }
}

/// The shop details and assets from the API, written to the cache.
fn refresh(
    db: Option<&Arc<Db>>,
    api: &Arc<HydraApi>,
    object_id: &str,
    language: &str,
    (cached, cached_assets): (Option<Value>, Option<Value>),
) -> (Option<Value>, Option<Value>) {
    let shop = "launchbox";
    let cache_key = keys::game_shop_cache_item(shop, object_id, language);
    let game_key = keys::game(shop, object_id);
    let basic_path = format!("/games/{shop}/{object_id}");
    let (basic, entries) = std::thread::scope(|scope| {
        let basic = scope.spawn(|| match api.get(&basic_path, &[], Options::public()) {
            Ok(value) if value.is_object() => Some(value),
            Ok(_) => None,
            Err(error) => {
                log::error!("Failed to fetch launchbox basic game info: {error}");
                None
            }
        });
        let entries = scope.spawn(|| {
            match api.post(
                "/games/shop-details",
                &json!({ "shop": shop, "objectIds": [object_id], "language": language }),
                Options::public(),
            ) {
                Ok(Value::Array(entries)) => entries,
                Ok(_) => Vec::new(),
                Err(error) => {
                    log::error!("Failed to fetch launchbox shop details: {error}");
                    Vec::new()
                }
            }
        });
        (
            basic.join().ok().flatten(),
            entries.join().unwrap_or_default(),
        )
    });
    let entry = entries
        .iter()
        .find(|e| e.get("objectId").and_then(Value::as_str) == Some(object_id));
    let data = entry.and_then(|e| e.get("data")).filter(|d| !d.is_null());
    // complete cached details win over the basic info alone
    if data.is_none() && cached.as_ref().is_some_and(|c| has_new_fields(c, language)) {
        return (cached, cached_assets);
    }
    if data.is_none() && basic.is_none() {
        return (None, None);
    }
    let mapped = map_details(object_id, basic.as_ref(), entry, cached.as_ref(), language);
    if let Some(db) = db
        && let Err(error) = db.put_in(keys::GAME_SHOP_CACHE, &cache_key, &mapped)
    {
        log::error!("Could not cache launchbox game details: {error}");
    }

    // the cached artwork stands in for a basic info request that failed
    let basic_asset = |key: &str| {
        basic
            .as_ref()
            .or(cached_assets.as_ref())
            .and_then(|b| b.get(key))
            .filter(|v| !v.is_null())
    };
    let asset = |key: &str| {
        data.and_then(|d| d.get("assets"))
            .and_then(|a| a.get(key))
            .filter(|v| !v.is_null())
            .or_else(|| basic_asset(key))
            .cloned()
            .unwrap_or(Value::Null)
    };
    let has_assets = data
        .and_then(|d| d.get("assets"))
        .is_some_and(|a| !a.is_null())
        || basic.is_some();
    let assets = if has_assets {
        let title = data
            .and_then(|d| d.get("assets"))
            .and_then(|a| a.get("title"))
            .and_then(Value::as_str)
            .or_else(|| {
                basic
                    .as_ref()
                    .and_then(|b| b.get("title"))
                    .and_then(Value::as_str)
            })
            .or_else(|| mapped.get("name").and_then(Value::as_str))
            .unwrap_or_default();
        let mut assets = json!({
            "objectId": object_id,
            "shop": shop,
            "title": title,
            "iconUrl": asset("iconUrl"),
            "libraryHeroImageUrl": asset("libraryHeroImageUrl"),
            "libraryImageUrl": asset("libraryImageUrl"),
            "logoImageUrl": asset("logoImageUrl"),
            "logoPosition": basic_asset("logoPosition").cloned().unwrap_or(Value::Null),
            "coverImageUrl": basic_asset("coverImageUrl").cloned().unwrap_or(Value::Null),
            "downloadSources": [],
        });
        if let Some(position) = data
            .and_then(|d| d.get("assets"))
            .and_then(|a| a.get(HERO_POSITION_Y))
        {
            assets[HERO_POSITION_Y] = position.clone();
        }
        if let Some(db) = db {
            let mut stored = assets.clone();
            stored["updatedAt"] = json!(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0)
            );
            if let Err(error) = db.put_in(keys::GAME_SHOP_ASSETS, &game_key, &stored) {
                log::error!("Could not cache launchbox assets: {error}");
            }
        }
        Some(assets)
    } else {
        cached_assets
    };
    (Some(mapped), assets)
}

/// The store's hero and where its visible strip sits (0 to 1).
pub fn store_hero(assets: Option<&Value>) -> (Option<String>, Option<f32>) {
    let hero = non_empty(assets.and_then(|a| a.get("libraryHeroImageUrl")));
    let position = assets
        .and_then(|a| a.get(HERO_POSITION_Y))
        .and_then(Value::as_f64)
        .map(|percent| (percent / 100.0).clamp(0.0, 1.0) as f32);
    (hero, position)
}

/// The classics hero's cover, platform and title.
pub fn classics(details: Option<&Value>, assets: Option<&Value>, game: Option<&Value>) -> Classics {
    let game_field = |key: &str| non_empty(game.and_then(|g| g.get(key)));
    let asset_field = |key: &str| non_empty(assets.and_then(|a| a.get(key)));
    Classics {
        title: game_field("title")
            .or_else(|| non_empty(details.and_then(|d| d.get("name"))))
            .unwrap_or_default(),
        platform: game_field("platform")
            .or_else(|| non_empty(details.and_then(|d| d.get("platform")))),
        cover: game_field("customCoverImageUrl")
            .or_else(|| asset_field("coverImageUrl"))
            .or_else(|| asset_field("libraryImageUrl"))
            .or_else(|| game_field("libraryImageUrl"))
            .or_else(|| asset_field("iconUrl"))
            .or_else(|| game_field("iconUrl")),
        ra_game_id: details
            .and_then(|d| d.get("retroAchievementsGameId"))
            .and_then(Value::as_i64)
            .filter(|id| *id != 0),
        details: LaunchboxDetails::of(details),
    }
}
