//! The catalogue page's data: its values from the URL's search params, the
//! next search string, the filter metadata (Steam genres and tags in
//! English, developers and publishers, the LaunchBox filters, the download
//! sources with a fingerprint) and the `POST /catalogue/search` pages.
//!
//! The requests go through the main window's fetchers
//! (`pages::catalogue::data`) with Big Picture's parameters: genres and
//! tags with `language: "en"`, the Big Picture search body
//! (`SearchPayload::BigPicture`). Developers and publishers share the main
//! window's 24h cache.

use serde_json::Value;

use crate::pages::catalogue::data as main_data;

const CATALOGUE_PAGE_SIZE: usize = 20;
const CATALOGUE_WIDE_PAGE_SIZE: usize = 30;

use crate::big_picture::router::{encode_search, parse_search};

/// Results per page: more on a window at least 1440px wide.
pub fn page_size(viewport_width: f32) -> usize {
    if viewport_width >= 1440. {
        CATALOGUE_WIDE_PAGE_SIZE
    } else {
        CATALOGUE_PAGE_SIZE
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Modern,
    Classics,
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Modern => "modern",
            Mode::Classics => "classics",
        }
    }
}

pub struct SortOption {
    pub value: &'static str,
    pub label: &'static str,
    pub sort_by: &'static str,
    pub sort_order: &'static str,
}

pub const SORT_OPTIONS: [SortOption; 7] = [
    SortOption {
        value: "popularity:desc",
        label: "Popularity",
        sort_by: "popularity",
        sort_order: "desc",
    },
    SortOption {
        value: "releaseDate:desc",
        label: "Newest releases",
        sort_by: "releaseDate",
        sort_order: "desc",
    },
    SortOption {
        value: "releaseDate:asc",
        label: "Oldest releases",
        sort_by: "releaseDate",
        sort_order: "asc",
    },
    SortOption {
        value: "alphabetical:asc",
        label: "Title (A-Z)",
        sort_by: "alphabetical",
        sort_order: "asc",
    },
    SortOption {
        value: "alphabetical:desc",
        label: "Title (Z-A)",
        sort_by: "alphabetical",
        sort_order: "desc",
    },
    SortOption {
        value: "hydraScore:desc",
        label: "Highest rating",
        sort_by: "hydraScore",
        sort_order: "desc",
    },
    SortOption {
        value: "hydraScore:asc",
        label: "Lowest rating",
        sort_by: "hydraScore",
        sort_order: "asc",
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FilterType {
    Platforms,
    Genres,
    Tags,
    DownloadSourceFingerprints,
    Publishers,
    Developers,
}

impl FilterType {
    /// The filter's search param name.
    pub fn key(self) -> &'static str {
        match self {
            FilterType::Platforms => "platforms",
            FilterType::Genres => "genres",
            FilterType::Tags => "tags",
            FilterType::DownloadSourceFingerprints => "downloadSourceFingerprints",
            FilterType::Publishers => "publishers",
            FilterType::Developers => "developers",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            FilterType::Platforms => "Platforms",
            FilterType::Genres => "Genres",
            FilterType::Tags => "Tags",
            FilterType::DownloadSourceFingerprints => "Download Sources",
            FilterType::Publishers => "Publishers",
            FilterType::Developers => "Developers",
        }
    }

    /// The color name of the filter's chips.
    pub fn color(self) -> &'static str {
        match self {
            FilterType::Platforms => "teal",
            FilterType::Genres => "magenta",
            FilterType::Tags => "yellow",
            FilterType::DownloadSourceFingerprints => "red",
            FilterType::Publishers => "lime",
            FilterType::Developers => "cyan",
        }
    }
}

pub const MODERN_FILTER_TYPES: [FilterType; 5] = [
    FilterType::Genres,
    FilterType::Tags,
    FilterType::DownloadSourceFingerprints,
    FilterType::Developers,
    FilterType::Publishers,
];

pub const CLASSICS_FILTER_TYPES: [FilterType; 5] = [
    FilterType::Platforms,
    FilterType::Genres,
    FilterType::Developers,
    FilterType::Publishers,
    FilterType::DownloadSourceFingerprints,
];

/// The search form's values, read from the search params.
#[derive(Clone, Debug, PartialEq)]
pub struct Values {
    pub mode: Mode,
    pub title: String,
    pub sort: usize,
    pub platforms: Vec<String>,
    pub tags: Vec<f64>,
    pub genres: Vec<String>,
    pub publishers: Vec<String>,
    pub developers: Vec<String>,
    pub download_source_fingerprints: Vec<String>,
}

impl Values {
    pub fn sort_option(&self) -> &'static SortOption {
        &SORT_OPTIONS[self.sort]
    }

    /// The string values of a filter (tags through [`js_number`]).
    pub fn strings(&self, filter: FilterType) -> Vec<String> {
        match filter {
            FilterType::Platforms => self.platforms.clone(),
            FilterType::Genres => self.genres.clone(),
            FilterType::Tags => self.tags.iter().map(|t| js_number(*t)).collect(),
            FilterType::DownloadSourceFingerprints => self.download_source_fingerprints.clone(),
            FilterType::Publishers => self.publishers.clone(),
            FilterType::Developers => self.developers.clone(),
        }
    }
}

/// A finite number as text, a whole one without a decimal point.
pub fn js_number(n: f64) -> String {
    if n.fract() == 0. && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

fn parse_json(value: Option<&str>) -> Option<Value> {
    serde_json::from_str(value?).ok()
}

/// The strings of a JSON array param; anything else is empty.
fn string_array(value: Option<&str>) -> Vec<String> {
    match parse_json(value) {
        Some(Value::Array(items)) => items
            .into_iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect(),
        _ => Vec::new(),
    }
}

/// The finite numbers of a JSON array param; anything else is empty.
fn number_array(value: Option<&str>) -> Vec<f64> {
    match parse_json(value) {
        Some(Value::Array(items)) => items
            .into_iter()
            .filter_map(|v| v.as_f64())
            .filter(|n| n.is_finite())
            .collect(),
        _ => Vec::new(),
    }
}

/// The page's values from a search string.
pub fn values(search: &str) -> Values {
    let params = parse_search(search);
    let get = |name: &str| {
        params
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    };
    // "sortBy:sortOrder", a missing one as "null"; no match is the first
    let sort_value = format!(
        "{}:{}",
        get("sortBy").unwrap_or("null"),
        get("sortOrder").unwrap_or("null")
    );
    let sort = SORT_OPTIONS
        .iter()
        .position(|o| o.value == sort_value)
        .unwrap_or(0);
    Values {
        mode: if get("mode") == Some("classics") {
            Mode::Classics
        } else {
            Mode::Modern
        },
        title: get("title").unwrap_or_default().to_string(),
        sort,
        platforms: string_array(get("platforms")),
        tags: number_array(get("tags")),
        genres: string_array(get("genres")),
        publishers: string_array(get("publishers")),
        developers: string_array(get("developers")),
        download_source_fingerprints: string_array(get("downloadSourceFingerprints")),
    }
}

/// One change to the search params.
#[derive(Clone, Debug)]
pub enum Update {
    Mode(Mode),
    Text(&'static str, String),
    Strings(FilterType, Vec<String>),
    Tags(Vec<f64>),
}

/// The next search string (without `?`), the updates applied in order. A
/// set replaces its param's first entry and drops the others; an empty
/// value or list deletes the param.
pub fn update_search(search: &str, updates: &[Update]) -> String {
    let mut params = parse_search(search);
    let set = |params: &mut Vec<(String, String)>, key: &str, value: String| match params
        .iter()
        .position(|(k, _)| k == key)
    {
        Some(first) => {
            params[first].1 = value;
            let mut index = 0;
            params.retain(|(k, _)| {
                let keep = index <= first || k != key;
                index += 1;
                keep
            });
        }
        None => params.push((key.to_string(), value)),
    };
    let delete = |params: &mut Vec<(String, String)>, key: &str| params.retain(|(k, _)| k != key);
    for update in updates {
        match update {
            Update::Mode(mode) => match mode {
                Mode::Classics => set(&mut params, "mode", "classics".into()),
                Mode::Modern => delete(&mut params, "mode"),
            },
            Update::Text(key, value) => {
                if value.trim().is_empty() {
                    delete(&mut params, key);
                } else {
                    set(&mut params, key, value.clone());
                }
            }
            Update::Strings(filter, list) => {
                if list.is_empty() {
                    delete(&mut params, filter.key());
                } else {
                    let json = serde_json::to_string(list).unwrap_or_default();
                    set(&mut params, filter.key(), json);
                }
            }
            Update::Tags(list) => {
                if list.is_empty() {
                    delete(&mut params, "tags");
                } else {
                    let json = format!(
                        "[{}]",
                        list.iter()
                            .map(|n| js_number(*n))
                            .collect::<Vec<_>>()
                            .join(",")
                    );
                    set(&mut params, "tags", json);
                }
            }
        }
    }
    let refs: Vec<(&str, &str)> = params
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    encode_search(&refs)
}

/// The filter metadata.
#[derive(Clone, Debug, Default)]
pub struct Metadata {
    pub steam_genres: Vec<String>,
    /// Name to tag id, in the response's order.
    pub steam_tags: Vec<(String, f64)>,
    pub steam_developers: Vec<String>,
    pub steam_publishers: Vec<String>,
    /// The LaunchBox platforms: (key, name).
    pub launchbox_platforms: Vec<(String, String)>,
    pub launchbox_genres: Vec<String>,
    pub launchbox_developers: Vec<String>,
    pub launchbox_publishers: Vec<String>,
    /// The download sources with a fingerprint: (id, name, fingerprint).
    pub download_sources: Vec<(String, String, String)>,
}

impl Metadata {
    pub fn download_source_ids(&self) -> Vec<String> {
        self.download_sources
            .iter()
            .map(|(id, _, _)| id.clone())
            .collect()
    }

    /// A filter's options as (label, value) pairs.
    pub fn entries(&self, filter: FilterType, mode: Mode) -> Vec<(String, String)> {
        let pairs = |list: &[String]| list.iter().map(|s| (s.clone(), s.clone())).collect();
        let classics = mode == Mode::Classics;
        match filter {
            // the name as the main window's classics cards spell it
            // ("PlayStation 4"), the key as the value
            FilterType::Platforms => self
                .launchbox_platforms
                .iter()
                .map(|(key, name)| (main_data::platform_label(name).to_string(), key.clone()))
                .collect(),
            FilterType::Genres if classics => pairs(&self.launchbox_genres),
            FilterType::Genres => pairs(&self.steam_genres),
            FilterType::Tags => self
                .steam_tags
                .iter()
                .map(|(name, id)| (name.clone(), js_number(*id)))
                .collect(),
            FilterType::DownloadSourceFingerprints => self
                .download_sources
                .iter()
                .map(|(_, name, fingerprint)| (name.clone(), fingerprint.clone()))
                .collect(),
            FilterType::Developers if classics => pairs(&self.launchbox_developers),
            FilterType::Developers => pairs(&self.steam_developers),
            FilterType::Publishers if classics => pairs(&self.launchbox_publishers),
            FilterType::Publishers => pairs(&self.steam_publishers),
        }
    }
}

/// Loads the filter metadata (blocking, on a worker). Every request
/// settles on its own; a failed one leaves its list empty and logs.
pub fn load_metadata() -> Metadata {
    let api = crate::app::api();
    let db = crate::app::db();
    let mut meta = Metadata::default();
    let strings = |value: &Value| -> Vec<String> {
        value
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    };
    // the main window's fetchers, with Big Picture's fixed "en"
    match main_data::steam_genres(&api, "en") {
        Ok(value) => meta.steam_genres = strings(&value),
        Err(e) => log::warn!("[catalogue] failed to load steam-genres: {e}"),
    }
    match main_data::steam_tags(&api, "en") {
        Ok(Value::Object(map)) => {
            meta.steam_tags = map
                .into_iter()
                .filter_map(|(name, id)| Some((name, id.as_f64()?)))
                .collect();
        }
        Ok(_) => {}
        Err(e) => log::warn!("[catalogue] failed to load steam-user-tags: {e}"),
    }
    match main_data::catalogue_names(&db, &api, "developers") {
        Some(names) => meta.steam_developers = names,
        None => log::warn!("[catalogue] failed to load steam-developers"),
    }
    match main_data::catalogue_names(&db, &api, "publishers") {
        Some(names) => meta.steam_publishers = names,
        None => log::warn!("[catalogue] failed to load steam-publishers"),
    }
    match main_data::launchbox_filters_response(&api) {
        Ok(value) => {
            let filters = main_data::parse_launchbox_filters(&value);
            // a platform needs a key and a name
            // (the main window keeps a nameless one with "")
            meta.launchbox_platforms = filters
                .platforms
                .into_iter()
                .filter(|(key, name)| !key.is_empty() && !name.is_empty())
                .collect();
            meta.launchbox_genres = filters.genres;
            meta.launchbox_developers = std::sync::Arc::unwrap_or_clone(filters.developers);
            meta.launchbox_publishers = std::sync::Arc::unwrap_or_clone(filters.publishers);
        }
        Err(e) => log::warn!("[catalogue] failed to load launchbox-filters: {e}"),
    }
    // the stored download sources that have a fingerprint
    let sources: Vec<Value> = db
        .values(hydra_db::keys::DOWNLOAD_SOURCES)
        .unwrap_or_default();
    meta.download_sources = sources
        .iter()
        .filter_map(|source| {
            let fingerprint = source.get("fingerprint")?.as_str()?;
            if fingerprint.is_empty() {
                return None;
            }
            let id = match source.get("id")? {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            let name = source
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            Some((id, name, fingerprint.to_string()))
        })
        .collect();
    meta
}

/// What a search depends on.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchKey {
    pub values: Values,
    pub download_source_ids: Vec<String>,
    pub page_size: usize,
}

impl SearchKey {
    /// Whether both keys ask for the same search: every value counts, the
    /// title and the sort included.
    pub fn matches(&self, other: &SearchKey) -> bool {
        self == other
    }
}

/// One edge of a search response.
#[derive(Clone, Debug)]
pub struct Edge {
    pub id: String,
    pub object_id: String,
    pub shop: String,
    pub title: String,
    pub genres: Vec<String>,
    pub library_image_url: Option<String>,
    pub download_sources: Vec<String>,
}

impl Edge {
    fn from_value(value: &Value) -> Option<Edge> {
        let text = |key: &str| {
            value
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string()
        };
        let list = |key: &str| -> Vec<String> {
            value
                .get(key)
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default()
        };
        let id = match value.get("id")? {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        Some(Edge {
            id,
            object_id: text("objectId"),
            shop: text("shop"),
            title: text("title"),
            genres: list("genres"),
            library_image_url: value
                .get("libraryImageUrl")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
            download_sources: list("downloadSources"),
        })
    }
}

/// One page of results from `skip` (blocking): the edges and the total.
pub fn fetch_page(key: &SearchKey, skip: usize) -> Result<(Vec<Edge>, usize), String> {
    let values = &key.values;
    let option = values.sort_option();
    // the main window's payload builder in Big Picture's shape; tag ids are
    // whole numbers (the API's), as the main window keeps them
    let filters = main_data::Filters {
        title: values.title.clone(),
        sort_by: option.sort_by.into(),
        sort_order: option.sort_order.into(),
        download_source_fingerprints: values.download_source_fingerprints.clone(),
        publishers: values.publishers.clone(),
        genres: values.genres.clone(),
        developers: values.developers.clone(),
        tags: values.tags.iter().map(|n| *n as i64).collect(),
        platforms: values.platforms.clone(),
        ..Default::default()
    };
    let body = main_data::search_body_at(
        &filters,
        key.page_size,
        skip,
        values.mode == Mode::Classics,
        main_data::SearchPayload::BigPicture,
        key.download_source_ids
            .iter()
            .cloned()
            .map(Value::from)
            .collect(),
    );
    let (edges, count) = main_data::search(&crate::app::api(), &body)?;
    let edges = edges.iter().filter_map(Edge::from_value).collect();
    Ok((edges, count as usize))
}
