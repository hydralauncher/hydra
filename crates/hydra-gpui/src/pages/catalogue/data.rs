//! The catalogue's data: the filter lists (Steam genres and tags per
//! language, developers/publishers with a 24h cache, download sources), the
//! LaunchBox filters, and POST /catalogue/search. Everything here runs on
//! workers.

use std::collections::HashMap;

use gpui::Rgba;
use hydra_core::api::{ApiError, HydraApi, Options};
use hydra_db::{Db, keys};
use serde_json::{Map, Value, json};

pub const PAGE_SIZE: usize = 30;
pub const MIN_RELEASE_YEAR: i32 = 1970;
/// The developer and publisher lists are kept for a day.
const NAMES_CACHE_MS: i64 = 24 * 60 * 60 * 1000;
const STEAM_METADATA_LANGUAGES: [&str; 5] = ["en", "es", "pt", "ru", "fr"];

/// The ProtonDB compatibility thresholds: (value, label key, tiers, color)
pub const PROTON_THRESHOLDS: [(&str, &str, &[&str], u32); 3] = [
    (
        "silver_plus",
        "catalogue.protondb_silver_plus",
        &["silver", "gold", "platinum"],
        0xa6a6a6,
    ),
    (
        "gold_plus",
        "catalogue.protondb_gold_plus",
        &["gold", "platinum"],
        0xcfb53b,
    ),
    (
        "platinum_only",
        "catalogue.protondb_platinum_only",
        &["platinum"],
        0xb4c7dc,
    ),
];

#[derive(Clone, Default, PartialEq)]
pub struct Filters {
    pub title: String,
    pub sort_by: String,
    pub sort_order: String,
    pub genres: Vec<String>,
    /// Steam tag ids
    pub tags: Vec<i64>,
    pub download_source_fingerprints: Vec<String>,
    pub developers: Vec<String>,
    pub publishers: Vec<String>,
    pub protondb: Vec<String>,
    pub deck: Vec<String>,
    pub release_year: Option<(Option<i32>, Option<i32>)>,
    pub platforms: Vec<String>,
    pub recompilation: Option<String>,
}

impl Filters {
    pub fn initial() -> Self {
        Filters {
            sort_by: "popularity".into(),
            sort_order: "desc".into(),
            ..Default::default()
        }
    }

    /// The string list behind a filter section key.
    pub fn list_mut(&mut self, key: &str) -> Option<&mut Vec<String>> {
        match key {
            "genres" => Some(&mut self.genres),
            "downloadSourceFingerprints" => Some(&mut self.download_source_fingerprints),
            "developers" => Some(&mut self.developers),
            "publishers" => Some(&mut self.publishers),
            "platforms" => Some(&mut self.platforms),
            _ => None,
        }
    }

    pub fn list(&self, key: &str) -> &[String] {
        match key {
            "genres" => &self.genres,
            "downloadSourceFingerprints" => &self.download_source_fingerprints,
            "developers" => &self.developers,
            "publishers" => &self.publishers,
            "platforms" => &self.platforms,
            _ => &[],
        }
    }

    pub fn clear_categories(&mut self) {
        self.genres.clear();
        self.tags.clear();
        self.download_source_fingerprints.clear();
        self.developers.clear();
        self.publishers.clear();
        self.protondb.clear();
        self.deck.clear();
        self.release_year = None;
        self.platforms.clear();
        self.recompilation = None;
    }
}

#[derive(Clone, Default)]
pub struct LaunchboxFilters {
    /// (key, name)
    pub platforms: Vec<(String, String)>,
    pub genres: Vec<String>,
    /// Shared with the filter rail's rows, which read them in place.
    pub developers: std::sync::Arc<Vec<String>>,
    pub publishers: std::sync::Arc<Vec<String>>,
}

pub fn category_color(key: &str) -> Rgba {
    let hsl = |h: f32, s: f32, l: f32| {
        let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
        let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
        let m = l - c / 2.0;
        let (r, g, b) = match (h / 60.0) as i32 {
            0 => (c, x, 0.0),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        Rgba::new(r + m, g + m, b + m, 1.0)
    };
    match key {
        "genres" => hsl(262.0, 0.5, 0.47),
        "tags" => hsl(95.0, 0.5, 0.20),
        "downloadSourceFingerprints" => hsl(27.0, 0.5, 0.40),
        "developers" => hsl(340.0, 0.5, 0.46),
        "publishers" => hsl(200.0, 0.5, 0.30),
        "releaseYear" => hsl(38.0, 0.5, 0.40),
        "platforms" => hsl(170.0, 0.5, 0.36),
        // the recompilations toggle and ProtonDB / Steam Deck
        "recompilation" => gpui::rgb(0x3e62c0),
        _ => gpui::rgb(0xf50057),
    }
}

/// The ProtonDB features show on Linux (`HYDRA_DEV_LINUX_UI=1` shows them
/// elsewhere for testing).
pub fn show_proton() -> bool {
    cfg!(target_os = "linux") || std::env::var_os("HYDRA_DEV_LINUX_UI").is_some()
}

/// Same length, every item in the other.
pub fn same_values(a: &[String], b: &[&str]) -> bool {
    a.len() == b.len() && a.iter().all(|x| b.contains(&x.as_str()))
}

pub fn deck_compatible(deck: &[String]) -> bool {
    same_values(deck, &["playable", "verified"])
}

/// The page jump field's text: digits only, "" when none, clamped to 1..total.
pub fn jump_value(text: &str, total: i32) -> String {
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return String::new();
    }
    let value: i64 = digits.parse().unwrap_or(i64::MAX);
    value.clamp(1, total.max(1) as i64).to_string()
}

pub fn decode_html(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

pub fn platform_group(platform: &str) -> &'static str {
    let p = platform.to_lowercase();
    if p.starts_with("sony ") {
        "sony"
    } else if p.contains("nintendo") {
        "nintendo"
    } else {
        "other"
    }
}

/// The name a classics card shows for a result's `platform`, which is
/// LaunchBox's name ("Sony Playstation 4"): the console's own spelling
/// without the maker. Same table as `web/src/pages/catalogue/platform-label.ts`.
pub fn platform_label(platform: &str) -> &str {
    match platform {
        "Sony Playstation" => "PlayStation",
        "Sony Playstation 2" => "PlayStation 2",
        "Sony Playstation 3" => "PlayStation 3",
        "Sony Playstation 4" => "PlayStation 4",
        "Sony PSP" => "PSP",
        "Nintendo Entertainment System" => "NES",
        "Super Nintendo Entertainment System" => "SNES",
        "Nintendo GameCube" => "GameCube",
        "Nintendo Wii" => "Wii",
        "Nintendo Game Boy" => "Game Boy",
        "Nintendo Game Boy Color" => "Game Boy Color",
        "Nintendo Game Boy Advance" => "Game Boy Advance",
        other => other,
    }
}

pub fn current_year() -> i32 {
    let days = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64 / 86400)
        .unwrap_or(0);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2)) as i32
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Steam genres (index-aligned with "en") and tags (name -> id) for the
/// UI language, with "en" too (genre values are the English names).
pub type Genres = HashMap<String, Vec<String>>;
pub type Tags = HashMap<String, Vec<(String, i64)>>;

pub fn steam_metadata(api: &HydraApi, ui_language: &str) -> (Genres, Tags) {
    let request_language = if STEAM_METADATA_LANGUAGES.contains(&ui_language) {
        ui_language.to_string()
    } else {
        "en".to_string()
    };
    let languages: Vec<String> = if request_language == "en" {
        vec!["en".into()]
    } else {
        vec!["en".into(), request_language.clone()]
    };
    let mut genres = HashMap::new();
    let mut tags = HashMap::new();
    for language in &languages {
        if let Ok(Value::Array(list)) = steam_genres(api, language) {
            genres.insert(
                language.clone(),
                list.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect::<Vec<_>>(),
            );
        }
        if let Ok(Value::Object(map)) = steam_tags(api, language) {
            tags.insert(
                language.clone(),
                map.iter()
                    .filter_map(|(k, v)| Some((k.clone(), v.as_i64()?)))
                    .collect::<Vec<_>>(),
            );
        }
    }
    // the UI language falls back to the request language's lists
    if let Some(g) = genres.get(&request_language).cloned() {
        genres.entry(ui_language.to_string()).or_insert(g);
    }
    if let Some(t) = tags.get(&request_language).cloned() {
        tags.entry(ui_language.to_string()).or_insert(t);
    }
    (genres, tags)
}

/// `GET /catalogue/steam/genres?language=` (public). Big Picture asks for
/// "en" only.
pub fn steam_genres(api: &HydraApi, language: &str) -> Result<Value, ApiError> {
    api.get(
        "/catalogue/steam/genres",
        &[("language", language.to_string())],
        Options::public(),
    )
}

/// `GET /catalogue/steam/tags?language=` (public). Big Picture asks for
/// "en" only.
pub fn steam_tags(api: &HydraApi, language: &str) -> Result<Value, ApiError> {
    api.get(
        "/catalogue/steam/tags",
        &[("language", language.to_string())],
        Options::public(),
    )
}

/// `GET /catalogue/steam/{list}`, kept in the local cache for a day (the
/// stale copy when the request fails).
pub fn catalogue_names(db: &Db, api: &HydraApi, list: &str) -> Option<Vec<String>> {
    let key = format!("steam:{list}");
    let cached: Option<Value> = db.get_in(keys::CATALOGUE_NAMES_CACHE, &key);
    let cached_names = |c: &Value| -> Vec<String> {
        c.get("names")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    };
    if let Some(c) = &cached
        && c.get("updatedAt")
            .and_then(Value::as_i64)
            .is_some_and(|at| at + NAMES_CACHE_MS > now_ms())
    {
        return Some(cached_names(c));
    }
    match api.get(&format!("/catalogue/steam/{list}"), &[], Options::public()) {
        Ok(Value::Array(items)) => {
            let names: Vec<String> = items
                .iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect();
            let _ = db.put_in(
                keys::CATALOGUE_NAMES_CACHE,
                &key,
                &json!({ "names": names, "updatedAt": now_ms() }),
            );
            Some(names)
        }
        _ => cached.as_ref().map(cached_names),
    }
}

/// The LaunchBox filters: /catalogue/filters?shop=launchbox.
pub fn launchbox_filters(api: &HydraApi) -> LaunchboxFilters {
    launchbox_filters_response(api)
        .ok()
        .map(|r| parse_launchbox_filters(&r))
        .unwrap_or_default()
}

/// `GET /catalogue/filters?shop=launchbox` (public), unparsed.
pub fn launchbox_filters_response(api: &HydraApi) -> Result<Value, ApiError> {
    api.get(
        "/catalogue/filters",
        &[("shop", "launchbox".to_string())],
        Options::public(),
    )
}

/// The filters response's lists (a platform without a name gets "").
pub fn parse_launchbox_filters(r: &Value) -> LaunchboxFilters {
    let response = Some(r);
    let strings = |v: Option<&Value>| -> Vec<String> {
        v.and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    };
    response
        .map(|r| LaunchboxFilters {
            platforms: r
                .get("platforms")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|p| match p {
                            Value::String(s) => Some((s.clone(), s.clone())),
                            Value::Object(o) => Some((
                                o.get("key")?.as_str()?.to_string(),
                                o.get("name")
                                    .and_then(Value::as_str)
                                    .unwrap_or_default()
                                    .to_string(),
                            )),
                            _ => None,
                        })
                        .collect()
                })
                .unwrap_or_default(),
            genres: strings(r.get("genres")),
            developers: std::sync::Arc::new(strings(r.get("developers"))),
            publishers: std::sync::Arc::new(strings(r.get("publishers"))),
        })
        .unwrap_or_default()
}

/// The download sources, newest first.
pub fn download_sources(db: &Db) -> Vec<Value> {
    let mut sources: Vec<Value> = db.values(keys::DOWNLOAD_SOURCES).unwrap_or_default();
    sources.sort_by(|a, b| {
        let created = |v: &Value| {
            v.get("createdAt")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string()
        };
        created(b).cmp(&created(a))
    });
    sources
}

/// The POST /catalogue/search body.
pub fn search_body(f: &Filters, page: usize, classics: bool, sources: &[Value]) -> Value {
    let ids: Vec<Value> = sources
        .iter()
        .filter_map(|v| v.get("id").cloned())
        .collect();
    search_body_at(
        f,
        PAGE_SIZE,
        (page.max(1) - 1) * PAGE_SIZE,
        classics,
        SearchPayload::MainWindow,
        ids,
    )
}

/// Whose `POST /catalogue/search` payload: the keys go out in its order.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SearchPayload {
    MainWindow,
    /// `tags` only in modern mode, the classics' `shops` / `platforms` in its
    /// place, then `downloadSourceIds`, `take`, `skip`; no release year or
    /// recompilation filter.
    BigPicture,
}

/// [`search_body`] with its `take` / `skip`, the download source ids and
/// the payload's shape given.
pub fn search_body_at(
    f: &Filters,
    take: usize,
    skip: usize,
    classics: bool,
    payload: SearchPayload,
    download_source_ids: Vec<Value>,
) -> Value {
    let big_picture = payload == SearchPayload::BigPicture;
    let mut body = Map::new();
    body.insert("title".into(), json!(f.title));
    body.insert("sortBy".into(), json!(f.sort_by));
    body.insert("sortOrder".into(), json!(f.sort_order));
    body.insert(
        "downloadSourceFingerprints".into(),
        json!(f.download_source_fingerprints),
    );
    if !big_picture {
        body.insert("tags".into(), json!(f.tags));
    }
    body.insert("publishers".into(), json!(f.publishers));
    body.insert("genres".into(), json!(f.genres));
    body.insert("developers".into(), json!(f.developers));
    body.insert("protondbSupportBadges".into(), json!(f.protondb));
    body.insert("deckCompatibility".into(), json!(f.deck));
    if big_picture {
        if classics {
            body.insert("shops".into(), json!(["launchbox"]));
            body.insert("platforms".into(), json!(f.platforms));
        } else {
            body.insert("tags".into(), json!(f.tags));
        }
        body.insert(
            "downloadSourceIds".into(),
            Value::Array(download_source_ids),
        );
        body.insert("take".into(), json!(take));
        body.insert("skip".into(), json!(skip));
        return Value::Object(body);
    }
    if let Some((gte, lte)) = f.release_year {
        let mut range = Map::new();
        if let Some(gte) = gte {
            range.insert("gte".into(), json!(gte));
        }
        if let Some(lte) = lte {
            range.insert("lte".into(), json!(lte));
        }
        body.insert("releaseYear".into(), Value::Object(range));
    }
    if let Some(r) = &f.recompilation {
        body.insert("recompilation".into(), json!(r));
    }
    body.insert("take".into(), json!(take));
    body.insert("skip".into(), json!(skip));
    body.insert(
        "downloadSourceIds".into(),
        Value::Array(download_source_ids),
    );
    if classics {
        body.insert("shops".into(), json!(["launchbox"]));
        body.insert("platforms".into(), json!(f.platforms));
    }
    Value::Object(body)
}

/// POST /catalogue/search: (edges, count).
pub fn search(api: &HydraApi, body: &Value) -> Result<(Vec<Value>, u64), String> {
    let response = api
        .post("/catalogue/search", body, Options::public())
        .map_err(|e| e.to_string())?;
    let edges = response
        .get("edges")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let count = response.get("count").and_then(Value::as_u64).unwrap_or(0);
    Ok((edges, count))
}
