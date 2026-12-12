//! An Epic game's shop details: the cached details first (the fresh ones
//! still refresh the cache behind them), else the storefront's GraphQL with
//! Hydra's API as the fallback. The mapping lives in `hydra_store::epic`. A
//! refresh also writes the store's images into the stored shop assets
//! (merged over the cached ones, the Epic defaults resolved, `updatedAt`
//! now), which the game's assets then come from for 8 hours.

use std::sync::Arc;
use std::time::Instant;

use hydra_core::api::{HydraApi, Options};
use hydra_db::{Db, keys};
use hydra_store::{epic, steam};
use serde_json::{Map, Value, json};

use super::data::{Msg, Tx};

/// The date as the language writes it (`pt` as `pt-BR`): the day, the
/// month's name and the year, in UTC; `None` for an invalid date.
fn release_date(language: &str, raw: &str) -> Option<String> {
    let ms = chrono::DateTime::parse_from_rfc3339(raw)
        .map(|d| d.timestamp_millis())
        .or_else(|_| {
            chrono::NaiveDate::parse_from_str(raw, "%Y-%m-%d").map(|d| {
                d.and_hms_opt(0, 0, 0)
                    .unwrap_or_default()
                    .and_utc()
                    .timestamp_millis()
            })
        })
        .ok()?;
    let language = if language == "pt" { "pt-BR" } else { language };
    Some(hydra_i18n::intl::date_long(language, ms))
}

/// The store's images as shop assets.
fn store_assets(object_id: &str, data: &Value) -> Map<String, Value> {
    let image = |k: &str| {
        data.pointer(&format!("/images/{k}"))
            .and_then(Value::as_str)
            .map(|s| Value::String(s.to_string()))
            .unwrap_or(Value::Null)
    };
    let library = match image("libraryImage") {
        Value::Null => image("cover"),
        found => found,
    };
    let assets = json!({
        "objectId": object_id,
        "shop": "epic",
        "title": data.get("title").and_then(Value::as_str).unwrap_or_default(),
        "iconUrl": image("icon"),
        "coverImageUrl": image("cover"),
        "libraryImageUrl": library,
        "libraryHeroImageUrl": image("hero"),
        "logoImageUrl": image("logo"),
        "logoPosition": null,
        "downloadSources": [],
    });
    assets.as_object().cloned().unwrap_or_default()
}

/// The fresh assets over the cached ones: each image the store's, else the
/// cache's; the cache's logo position and download sources first.
fn merge_assets(
    fresh: Map<String, Value>,
    cached: Option<&Map<String, Value>>,
) -> Map<String, Value> {
    let mut assets = fresh;
    let cached_field = |k: &str| {
        cached
            .and_then(|c| c.get(k))
            .filter(|v| !v.is_null())
            .cloned()
    };
    for key in [
        "coverImageUrl",
        "iconUrl",
        "libraryImageUrl",
        "libraryHeroImageUrl",
        "logoImageUrl",
    ] {
        if assets.get(key).is_none_or(Value::is_null) {
            assets.insert(key.into(), cached_field(key).unwrap_or(Value::Null));
        }
    }
    for key in ["logoPosition", "downloadSources"] {
        if let Some(value) = cached_field(key) {
            assets.insert(key.into(), value);
        }
    }
    assets
}

/// The store, then the API: the mapped details (no assets) and the store's
/// images as shop assets, or `None`.
fn fresh(api: &HydraApi, object_id: &str, language: &str) -> Option<(Value, Map<String, Value>)> {
    let map = |data: &Value| {
        (
            epic::map_shop_details(object_id, data, language, &|raw| {
                release_date(language, raw)
            }),
            store_assets(object_id, data),
        )
    };
    let store = epic::store_details(&hydra_store::http_client(), object_id, language);
    if let Err(error) = &store {
        log::error!("Could not fetch Epic store details: {error}");
    }
    if let Ok(Some(data)) = store {
        return Some(map(&data));
    }
    let path = format!(
        "/games/epic/{}/shop-details",
        hydra_core::leaderboards::encode_uri_component(object_id)
    );
    api.get(
        &path,
        &[("language", language.to_string())],
        Options {
            needs_auth: false,
            timeout: Some(epic::TIMEOUT),
        },
    )
    .ok()
    .filter(|data| data.is_object())
    .map(|data| map(&data))
}

pub fn fetch(db: Arc<Db>, api: Arc<HydraApi>, object_id: String, language: String, tx: Tx) {
    std::thread::spawn(move || {
        let started = Instant::now();
        let key = keys::game_shop_cache_item("epic", &object_id, &language);
        let cached: Option<Value> = db
            .get_in::<Value>(keys::GAME_SHOP_CACHE, &key)
            .filter(Value::is_object);
        let send = |details: Option<&Value>| {
            let parsed = details.and_then(|d| {
                steam::parse_app_details(
                    &json!({ "0": { "success": true, "data": epic::finish(d.clone()) } }),
                    0,
                )
            });
            let _ = tx.unbounded_send(Msg::Details(parsed, started.elapsed().as_millis()));
        };
        if let Some(cached) = &cached {
            send(Some(cached));
        }
        let fetched = fresh(&api, &object_id, &language);
        let details = fetched.as_ref().map(|(details, _)| details.clone());
        if let Some((details, store_assets)) = fetched {
            if let Err(error) = db.put_in(keys::GAME_SHOP_CACHE, &key, &details) {
                log::error!("Could not cache game details: {error}");
            }
            // the store's images into gameShopAssets
            let assets_key = keys::game("epic", &object_id);
            let cached_assets: Option<Map<String, Value>> =
                db.get_in(keys::GAME_SHOP_ASSETS, &assets_key);
            let assets = merge_assets(store_assets, cached_assets.as_ref());
            let mut assets = crate::services::game_assets::resolve_epic(
                &api,
                assets,
                cached_assets.as_ref(),
                chrono::Utc::now().timestamp_millis(),
            );
            assets.insert(
                "updatedAt".into(),
                Value::from(chrono::Utc::now().timestamp_millis()),
            );
            if let Err(error) = db.put_in(keys::GAME_SHOP_ASSETS, &assets_key, &assets) {
                log::error!("Could not cache game assets: {error}");
            }
        }
        if cached.is_none() {
            send(details.as_ref());
        }
    });
}
