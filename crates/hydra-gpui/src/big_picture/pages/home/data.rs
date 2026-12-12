//! The home page's data and its four requests: the featured game and the
//! weekly, hot and hard platinum rows.

use hydra_bp_data::Obj;
use serde_json::Value;

/// A store game's assets (+ `description` / `uri` for a trending game,
/// `genres` for a challenge game), kept as the API's object so the asset
/// helpers can read it.
#[derive(Clone, Debug)]
pub struct HomeGame {
    pub object_id: String,
    pub shop: String,
    pub title: String,
    pub description: Option<String>,
    pub genres: Vec<String>,
    pub download_sources: Vec<String>,
    /// The normalized record.
    pub obj: Obj,
}

impl HomeGame {
    pub fn key(&self) -> String {
        format!("{}:{}", self.shop, self.object_id)
    }
}

fn read_string(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn read_nullable_string(value: Option<&Value>) -> Value {
    match value.and_then(Value::as_str) {
        Some(s) => Value::String(s.to_string()),
        None => Value::Null,
    }
}

fn strings(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// Normalizes a store game's assets, with a trending game's and a
/// challenge game's extra fields.
pub fn normalize(value: &Value) -> Option<HomeGame> {
    let record = value.as_object()?;
    let object_id = read_string(record.get("objectId"))?;
    let title = read_string(record.get("title"))?;
    // a game shop: "steam" or "custom"
    let shop = match record.get("shop").and_then(Value::as_str) {
        Some(shop @ ("steam" | "custom")) => shop.to_string(),
        _ => return None,
    };
    let download_sources = strings(record.get("downloadSources"));
    let mut obj = Obj::new();
    obj.insert("objectId".into(), Value::String(object_id.clone()));
    obj.insert("shop".into(), Value::String(shop.clone()));
    obj.insert("title".into(), Value::String(title.clone()));
    for key in [
        "iconUrl",
        "libraryHeroImageUrl",
        "libraryImageUrl",
        "logoImageUrl",
        "logoPosition",
        "coverImageUrl",
    ] {
        obj.insert(key.into(), read_nullable_string(record.get(key)));
    }
    obj.insert(
        "downloadSources".into(),
        Value::Array(
            download_sources
                .iter()
                .map(|s| Value::String(s.clone()))
                .collect(),
        ),
    );
    Some(HomeGame {
        object_id,
        shop,
        title,
        description: record
            .get("description")
            .and_then(Value::as_str)
            .map(str::to_string),
        genres: strings(record.get("genres")),
        download_sources,
        obj,
    })
}

pub fn normalize_list(value: &Value) -> Vec<HomeGame> {
    value
        .as_array()
        .map(|list| list.iter().filter_map(normalize).collect())
        .unwrap_or_default()
}

/// The home rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CatalogueCategory {
    Hot,
    Weekly,
    Achievements,
}

impl CatalogueCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hot => "hot",
            Self::Weekly => "weekly",
            Self::Achievements => "achievements",
        }
    }

    /// The home rows' `take`: 24 for hot and weekly, 12 for the hard
    /// platinums.
    pub fn take(self) -> usize {
        match self {
            Self::Hot | Self::Weekly => 24,
            Self::Achievements => 12,
        }
    }
}

/// `GET /catalogue/featured` with Big Picture's fixed `language: "en"`
/// (whatever the UI language), through the main window's fetcher: the
/// first game, or none (blocking).
pub fn fetch_featured() -> Option<HomeGame> {
    let response = crate::pages::home::fetch_featured(&crate::app::api(), "en").ok()?;
    response
        .as_array()
        .and_then(|list| list.first())
        .and_then(normalize)
}

/// `GET /catalogue/{weekly|hot|achievements}` with the user's download
/// source ids, newest first (the main window's fetcher and source order;
/// blocking); an error is an empty row.
pub fn fetch_category(category: CatalogueCategory) -> Vec<HomeGame> {
    let sources = crate::pages::catalogue::data::download_sources(&crate::app::db());
    match crate::pages::home::fetch_catalogue(
        &crate::app::api(),
        category.as_str(),
        category.take(),
        &sources,
    ) {
        Ok(response) => normalize_list(&response),
        Err(error) => {
            log::error!(
                "big picture home: /catalogue/{} failed: {error:?}",
                category.as_str()
            );
            Vec::new()
        }
    }
}
