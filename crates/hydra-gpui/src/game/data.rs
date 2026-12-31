//! The game page's data. GET only: the shop-details and stats caches are
//! read but never written, the hoster-availability POST is skipped, and
//! authenticated GETs (achievements) only run while the stored access token
//! is still valid, so the API client never has to POST /auth/refresh.

use std::sync::Arc;

use futures::channel::mpsc::UnboundedSender;
use hydra_core::api::{HydraApi, Options};
use hydra_core::reviews::{self, ReviewPage};
use hydra_db::{Db, keys};
use hydra_store::steam;
use serde_json::{Value, json};

pub struct Stats {
    pub downloads: f64,
    pub players: f64,
    pub rating: Option<f64>,
}

pub struct Hltb {
    pub title: String,
    pub duration: String,
    pub accuracy: String,
}

#[derive(Clone)]
pub struct Similar {
    pub shop: String,
    pub object_id: String,
    pub title: String,
    pub covers: Vec<String>,
    /// The number of download sources (Big Picture's store card subtitle).
    pub download_sources: usize,
}

pub enum Msg {
    Details(Option<steam::AppDetails>, u128),
    /// The classics hero's data (launchbox games).
    Classics(super::classics_data::Classics),
    Assets(steam::Assets),
    /// The IGDB details (custom games).
    Custom(super::custom_details::Answer),
    Stats(Stats),
    /// GET /games/:shop/:id/prices; `None` when there is nothing to show.
    Prices {
        request: u64,
        answer: Option<super::side_prices::Answer>,
    },
    Hltb(Vec<Hltb>),
    /// GET /games/:shop/:id/protondb (Linux only); `None` when there is none.
    ProtonDb(Option<ProtonDb>),
    Similar(Vec<Similar>),
    Reviews {
        page: ReviewPage,
        reset: bool,
        request: u64,
    },
    ReviewsFailed(u64),
    Achievements {
        shop: String,
        object_id: String,
        list: Vec<hydra_core::achievements::Achievement>,
    },
}

pub type Tx = UnboundedSender<Msg>;

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default()
}

/// The cached `appdetails`, else Steam (not stored).
pub fn fetch_details(db: Arc<Db>, app_id: u64, locale: String, tx: Tx) {
    std::thread::spawn(move || {
        let started = std::time::Instant::now();
        let details = load_details(&db, app_id, &locale);
        let _ = tx.unbounded_send(Msg::Details(details, started.elapsed().as_millis()));
    });
}

/// The shop details from gameShopCache, else Steam's answer (kept in
/// gameShopCache for the next visit). Blocking: call from a worker.
pub fn load_details(db: &Db, app_id: u64, locale: &str) -> Option<steam::AppDetails> {
    let client = hydra_store::http_client();
    let language = steam::steam_language(locale);
    let cache_key = keys::game_shop_cache_item("steam", &app_id.to_string(), language);
    let wrap = |data: &Value| json!({ app_id.to_string(): { "success": true, "data": data } });
    let cached: Option<Value> = db.get_in(keys::GAME_SHOP_CACHE, &cache_key);
    match cached
        .as_ref()
        .and_then(|data| steam::parse_app_details(&wrap(data), app_id))
    {
        Some(details) => Some(details),
        // Steam's answer, kept in gameShopCache for the next visit
        None => {
            let url = format!(
                "https://store.steampowered.com/api/appdetails?appids={app_id}&l={language}&cc=us"
            );
            let body: Option<Value> = client
                .get(&url)
                .send()
                .and_then(|r| r.error_for_status())
                .and_then(|r| r.json())
                .ok();
            body.and_then(|body| {
                if let Some(data) = body.get(app_id.to_string()).and_then(|e| e.get("data")) {
                    let _ = db.put_in(keys::GAME_SHOP_CACHE, &cache_key, data);
                }
                steam::parse_app_details(&body, app_id)
            })
        }
    }
}

/// Stored assets, else the Hydra API, else Steam's CDN. An Epic game's go
/// through `apply_epic_to_shop_assets` first (the stored or fetched assets,
/// stored again). A hover prefetch's answer (`super::prefetch`) comes first.
pub fn fetch_assets(
    db: Arc<Db>,
    api: Arc<HydraApi>,
    shop: String,
    object_id: String,
    app_id: u64,
    tx: Tx,
) {
    std::thread::spawn(move || {
        let assets = super::prefetch::assets(&shop, &object_id)
            .unwrap_or_else(|| load_assets(&db, &api, &shop, &object_id, app_id));
        let _ = tx.unbounded_send(Msg::Assets(assets));
    });
}

/// Stored assets, else the Hydra API, else Steam's CDN. Blocking. An Epic
/// game's go through `apply_epic_to_shop_assets` first.
pub fn load_assets(
    db: &Db,
    api: &HydraApi,
    shop: &str,
    object_id: &str,
    app_id: u64,
) -> steam::Assets {
    let mut stored: Option<Value> = db.get_in(keys::GAME_SHOP_ASSETS, &keys::game(shop, object_id));
    if shop == "epic" {
        let assets = stored
            .as_ref()
            .and_then(Value::as_object)
            .cloned()
            .or_else(|| {
                api.get(
                    &format!("/games/{shop}/{object_id}/assets"),
                    &[],
                    Options::public(),
                )
                .ok()
                .and_then(|v| v.as_object().cloned())
            });
        if let Some(assets) = assets {
            stored = Some(Value::Object(
                crate::services::game_assets::apply_epic_to_shop_assets(db, api, object_id, assets),
            ));
        }
    }
    let field = |v: &Value, key: &str| {
        v.get(key)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    let assets = stored
        .map(|v| steam::Assets {
            hero: field(&v, "libraryHeroImageUrl"),
            hero_position_y: None,
            logo: field(&v, "logoImageUrl"),
            cover: field(&v, "coverImageUrl"),
            library: field(&v, "libraryImageUrl"),
            icon: field(&v, "iconUrl"),
        })
        .filter(|a| a.hero.is_some() || a.logo.is_some())
        .or_else(|| {
            let api = hydra_core::config::api_url();
            (!api.is_empty())
                .then(|| steam::hydra_assets(&hydra_store::http_client(), &api, shop, object_id))
                .flatten()
        })
        .unwrap_or_else(|| steam::steam_cdn_assets(app_id));
    with_artwork_selection(db, shop, object_id, assets)
}

/// The game's artwork selection (`artworkSelection`) over the shop's icon,
/// logo, hero and grid.
pub fn with_artwork_selection(
    db: &Db,
    shop: &str,
    object_id: &str,
    mut assets: steam::Assets,
) -> steam::Assets {
    let selection: Option<serde_json::Map<String, Value>> =
        db.get_in(keys::ARTWORK_SELECTION, &keys::game(shop, object_id));
    let Some(selected) = selection
        .as_ref()
        .and_then(|s| s.get("selected"))
        .and_then(Value::as_object)
    else {
        return assets;
    };
    let pick = |kind: &str| {
        selected
            .get(kind)
            .and_then(|o| o.get("url"))
            .and_then(Value::as_str)
            .filter(|u| !u.is_empty())
            .map(str::to_string)
    };
    for (kind, field) in [
        ("icon", &mut assets.icon),
        ("logo", &mut assets.logo),
        ("hero", &mut assets.hero),
        ("grid", &mut assets.cover),
    ] {
        if let Some(url) = pick(kind) {
            *field = Some(url);
        }
    }
    assets
}

/// GET /games/:shop/:objectId/stats (the stats cache is read when fresh, never written).
pub fn fetch_stats(api: Arc<HydraApi>, db: Arc<Db>, shop: String, object_id: String, tx: Tx) {
    std::thread::spawn(move || {
        let cached: Option<Value> =
            db.get_in(keys::GAME_STATS_CACHE, &keys::game(&shop, &object_id));
        let fresh = cached.filter(|c| {
            c.get("updatedAt")
                .and_then(Value::as_i64)
                .is_some_and(|at| at + 60 * 60 * 1000 > now_ms())
        });
        let stats = fresh.or_else(|| {
            api.get(
                &format!("/games/{shop}/{object_id}/stats"),
                &[],
                Options::public(),
            )
            .ok()
            .filter(Value::is_object)
            .inspect(|data| {
                // gameStatsAssets with its updatedAt (fresh for an hour)
                let mut stored = data.clone();
                if let Some(map) = stored.as_object_mut() {
                    map.insert("updatedAt".into(), json!(now_ms()));
                }
                let _ = db.put_in(
                    keys::GAME_STATS_CACHE,
                    &keys::game(&shop, &object_id),
                    &stored,
                );
            })
        });
        if let Some(stats) = stats {
            let number = |k: &str| stats.get(k).and_then(Value::as_f64).unwrap_or(0.0);
            let _ = tx.unbounded_send(Msg::Stats(Stats {
                downloads: number("downloadCount"),
                players: number("playerCount"),
                rating: stats
                    .get("averageScore")
                    .and_then(Value::as_f64)
                    .filter(|s| *s != 0.0),
            }));
        }
    });
}

/// GET /games/:shop/:objectId/prices. Signed in, it needs a fresh token: the
/// flag can be on for some accounts only.
pub fn fetch_prices(
    api: Arc<HydraApi>,
    shop: String,
    object_id: String,
    language: String,
    request: u64,
    tx: Tx,
) {
    std::thread::spawn(move || {
        let options = Options {
            needs_auth: api.is_logged_in(),
            timeout: None,
        };
        let answer = api
            .get(
                &format!("/games/{shop}/{object_id}/prices"),
                &[("language", language)],
                options,
            )
            .ok()
            .and_then(|v| super::side_prices::Answer::parse(&v));
        let _ = tx.unbounded_send(Msg::Prices { request, answer });
    });
}

/// GET /games/:shop/:objectId/how-long-to-beat
/// ProtonDB's tier, the Steam Deck verdict and the score.
#[derive(Clone, Debug, PartialEq)]
pub struct ProtonDb {
    pub tier: Option<String>,
    pub deck: Option<String>,
    pub score: Option<f64>,
}

/// One ProtonDB answer per game for the session.
static PROTONDB_CACHE: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashMap<String, Option<ProtonDb>>>,
> = std::sync::LazyLock::new(Default::default);

/// GET /games/:shop/:id/protondb (no auth), cached.
pub fn fetch_protondb(api: Arc<HydraApi>, shop: String, object_id: String, tx: Tx) {
    let key = format!("{shop}:{object_id}");
    if let Some(cached) = PROTONDB_CACHE.lock().unwrap().get(&key).cloned() {
        let _ = tx.unbounded_send(Msg::ProtonDb(cached));
        return;
    }
    std::thread::spawn(move || {
        let data = api
            .get(
                &format!("/games/{shop}/{object_id}/protondb"),
                &[],
                Options::public(),
            )
            .ok()
            .filter(|v| v.is_object())
            .map(|v| ProtonDb {
                tier: v.get("tier").and_then(Value::as_str).map(str::to_string),
                deck: v
                    .get("deckCompatibility")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                score: v.get("score").and_then(Value::as_f64),
            });
        PROTONDB_CACHE.lock().unwrap().insert(key, data.clone());
        let _ = tx.unbounded_send(Msg::ProtonDb(data));
    });
}

pub fn parse_hltb(list: &[Value], hours: &str, minutes: &str) -> Vec<Hltb> {
    let field = |c: &Value, k: &str| {
        c.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    list.iter()
        .map(|c| {
            // the duration: "27 Hours" -> "27 hours"
            let raw = field(c, "duration");
            let mut parts = raw.split(' ');
            let value = parts.next().unwrap_or_default().to_string();
            let unit = match parts.next().unwrap_or_default() {
                "Hours" => hours,
                "Mins" => minutes,
                other => other,
            };
            let accuracy = field(c, "accuracy");
            Hltb {
                title: field(c, "title"),
                duration: format!("{value} {unit}"),
                accuracy: if accuracy == "00" {
                    String::new()
                } else {
                    accuracy
                },
            }
        })
        .collect()
}

pub fn fetch_hltb(
    api: Arc<HydraApi>,
    shop: String,
    object_id: String,
    hours: String,
    minutes: String,
    tx: Tx,
) {
    std::thread::spawn(move || {
        let list = api
            .get(
                &format!("/games/{shop}/{object_id}/how-long-to-beat"),
                &[],
                Options::public(),
            )
            .ok()
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default();
        let _ = tx.unbounded_send(Msg::Hltb(parse_hltb(&list, &hours, &minutes)));
    });
}

/// The games of `shop` with a title and an id, without the game itself.
pub fn parse_similar(list: &[Value], shop: &str, object_id: &str) -> Vec<Similar> {
    let mut seen = std::collections::HashSet::new();
    list.iter()
        .filter_map(|c| {
            let id = c.get("objectId")?.as_str()?.trim().to_string();
            let game_shop = c.get("shop")?.as_str()?.to_string();
            let title = c.get("title")?.as_str()?.trim().to_string();
            let url = |k: &str| {
                c.get(k)
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
            };
            if game_shop != "steam" && game_shop != "launchbox" {
                return None;
            }
            // the card's covers: cover, library, icon (deduplicated),
            // tried in turn when one fails
            let mut covers: Vec<String> = Vec::new();
            for source in [url("coverImageUrl"), url("libraryImageUrl"), url("iconUrl")]
                .into_iter()
                .flatten()
            {
                if !covers.contains(&source) {
                    covers.push(source);
                }
            }
            (!id.is_empty() && !title.is_empty()).then(|| Similar {
                download_sources: c
                    .get("downloadSources")
                    .and_then(Value::as_array)
                    .map_or(0, Vec::len),
                covers,
                shop: game_shop,
                object_id: id,
                title,
            })
        })
        .filter(|g| g.shop == shop && g.object_id != object_id && seen.insert(g.object_id.clone()))
        .take(9)
        .collect()
}

/// GET /catalogue/:shop/:objectId/similar.
pub fn fetch_similar(api: Arc<HydraApi>, db: Arc<Db>, shop: String, object_id: String, tx: Tx) {
    std::thread::spawn(move || {
        let mut list = api
            .get(
                &format!("/catalogue/{shop}/{object_id}/similar"),
                &[("take", "9".into())],
                Options::public(),
            )
            .ok()
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default();
        hydra_core::download_sources::set_names(&db, &mut list);
        let games = parse_similar(&list, &shop, &object_id);
        let _ = tx.unbounded_send(Msg::Similar(games));
    });
}

/// GET /games/:shop/:objectId/reviews?take=20&skip=&sortBy=
pub fn fetch_reviews(
    api: Arc<HydraApi>,
    shop: String,
    object_id: String,
    skip: usize,
    sort: String,
    reset: bool,
    request: u64,
    tx: Tx,
) {
    std::thread::spawn(move || {
        let msg = match reviews::fetch_reviews(&api, &shop, &object_id, skip, &sort, None) {
            Ok(page) => Msg::Reviews {
                page,
                reset,
                request,
            },
            Err(e) => {
                log::error!(target: "renderer", "reviews: {e}");
                Msg::ReviewsFailed(request)
            }
        };
        let _ = tx.unbounded_send(msg);
    });
}

/// The game's achievements and the user's unlocks (authenticated GETs;
/// skipped when the token would need a refresh).
pub fn fetch_achievements(
    api: Arc<HydraApi>,
    db: Arc<Db>,
    shop: String,
    object_id: String,
    tx: Tx,
) {
    if !api.is_logged_in() {
        // Signed out: the public lists, merged (the catalogue definitions
        // only).
        std::thread::spawn(move || {
            let list = public_achievements(&api, &db, &shop, &object_id);
            eprintln!(
                "achievements: {} through public GETs (signed out or token expired, no refresh)",
                list.len()
            );
            let _ = tx.unbounded_send(Msg::Achievements {
                shop,
                object_id,
                list,
            });
        });
        return;
    }
    // through the achievement watcher's sync, which also tells it what is
    // on screen
    crate::services::achievements::viewing("game", &shop, &object_id);
    std::thread::spawn(move || {
        match crate::services::achievements::sync_and_get(&api, &db, &shop, &object_id) {
            Ok(list) => {
                let _ = tx.unbounded_send(Msg::Achievements {
                    shop,
                    object_id,
                    list,
                });
            }
            Err(e) => log::error!(target: "renderer", "achievements: {e}"),
        }
    });
}

/// The catalogue definitions and the user's unlocks, both public GETs,
/// merged and sorted like the authenticated list.
fn public_achievements(
    api: &HydraApi,
    db: &Db,
    shop: &str,
    object_id: &str,
) -> Vec<hydra_core::achievements::Achievement> {
    use hydra_core::achievements::Achievement;
    let language = db
        .get::<Value>(keys::USER_PREFERENCES)
        .and_then(|p| {
            p.get("language")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .unwrap_or_else(|| "en".into());
    let text = |v: &Value, k: &str| {
        v.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let definitions = api
        .get(
            &format!("/games/{shop}/{object_id}/achievements"),
            &[("language", language.clone())],
            Options::public(),
        )
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    let user_id = db
        .get::<Value>(keys::USER)
        .map(|u| text(&u, "id"))
        .unwrap_or_default();
    let remote = if user_id.is_empty() {
        Vec::new()
    } else {
        api.get(
            &format!("/users/{user_id}/games/achievements"),
            &[
                ("shop", shop.to_string()),
                ("objectId", object_id.to_string()),
                ("language", language),
            ],
            Options::public(),
        )
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
    };
    let unlocked: std::collections::HashMap<String, i64> = remote
        .iter()
        .filter_map(|a| {
            let t = a.get("unlockTime").and_then(Value::as_f64)?;
            (t != 0.0).then(|| (text(a, "name").to_uppercase(), t as i64))
        })
        .collect();
    let hidden = |d: &Value| {
        d.get("hidden").and_then(Value::as_bool).unwrap_or(false)
            || d.get("hidden").and_then(Value::as_i64) == Some(1)
    };
    let mut list: Vec<Achievement> = definitions
        .iter()
        .map(|d| {
            let name = text(d, "name");
            let icon = text(d, "icon");
            let gray = text(d, "icongray");
            let unlock_time = unlocked.get(&name.to_uppercase()).copied();
            Achievement {
                display_name: Some(text(d, "displayName"))
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| name.clone()),
                description: text(d, "description"),
                icon_gray: if gray.is_empty() || gray.ends_with('/') {
                    icon.clone()
                } else {
                    gray
                },
                icon,
                hidden: hidden(d),
                unlocked: unlock_time.is_some(),
                unlock_time,
                hardcore_unlock_time: None,
                image_url: None,
                global_unlock_percentage: d.get("globalUnlockPercentage").and_then(Value::as_f64),
                points: d.get("points").and_then(Value::as_f64).map(|p| p as i64),
                set: None,
                canonical_id: None,
                name,
            }
        })
        .collect();
    list.sort_by(|a, b| match (a.unlocked, b.unlocked) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        (true, true) => b.unlock_time.cmp(&a.unlock_time),
        (false, false) => a.hidden.cmp(&b.hidden),
    });
    list
}
