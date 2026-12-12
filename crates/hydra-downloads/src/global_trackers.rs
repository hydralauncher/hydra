//! The trackers a new torrent download carries (`customTrackers`): the
//! manual list when appendGlobalTrackers is on, plus the list at
//! globalTrackersUrl when appendGlobalTrackersUrl is on. The URL's list is
//! cached in LevelDB (`globalTrackersUrlCache`, an hour) and refreshed at
//! startup and in the background when a download finds it stale.

use std::collections::HashSet;
use std::io::Read;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use hydra_db::{Db, keys};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The largest list accepted, in bytes (~4,000 tracker URLs).
const MAX_LIST_SIZE: u64 = 200_000;
const CACHE_TTL_MS: i64 = 60 * 60 * 1000;
const TIMEOUT: Duration = Duration::from_secs(15);

const TRACKER_PROTOCOLS: &[&str] = &["http", "https", "udp", "ws", "wss"];
const LIST_PROTOCOLS: &[&str] = &["http", "https"];

fn valid_with_host(url: &str, protocols: &[&str]) -> bool {
    if url.contains(":///") {
        return false;
    }
    reqwest::Url::parse(url).is_ok_and(|parsed| {
        protocols.contains(&parsed.scheme()) && parsed.host_str().is_some_and(|h| !h.is_empty())
    })
}

pub fn is_valid_tracker_url(url: &str) -> bool {
    valid_with_host(url, TRACKER_PROTOCOLS)
}

pub fn is_valid_tracker_list_url(url: &str) -> bool {
    valid_with_host(url, LIST_PROTOCOLS)
}

/// One per line, no blanks or `#` comments, deduped in order.
pub fn parse_tracker_list(data: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    data.split(['\r', '\n'])
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter(|line| seen.insert(line.to_string()))
        .map(str::to_string)
        .collect()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UrlCache {
    pub url: String,
    pub trackers: Vec<String>,
    pub updated_at: i64,
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

pub fn is_stale(cache: Option<&UrlCache>, url: &str, now_ms: i64) -> bool {
    match cache {
        Some(cache) if cache.url == url => now_ms - cache.updated_at >= CACHE_TTL_MS,
        _ => true,
    }
}

pub fn fetch(url: &str) -> Result<Vec<String>, String> {
    if !is_valid_tracker_list_url(url) {
        return Err("Invalid tracker URL".into());
    }
    let client = reqwest::blocking::Client::builder()
        .timeout(TIMEOUT)
        .build()
        .map_err(|e| e.to_string())?;
    let response = client
        .get(url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?;
    if response.content_length().is_some_and(|n| n > MAX_LIST_SIZE) {
        return Err("maxContentLength exceeded".into());
    }
    let mut body = String::new();
    response
        .take(MAX_LIST_SIZE + 1)
        .read_to_string(&mut body)
        .map_err(|e| e.to_string())?;
    if body.len() as u64 > MAX_LIST_SIZE {
        return Err("maxContentLength exceeded".into());
    }
    Ok(parse_tracker_list(&body)
        .into_iter()
        .filter(|t| is_valid_tracker_url(t))
        .collect())
}

pub fn fetch_and_cache(db: &Db, url: &str) -> Result<Vec<String>, String> {
    let trackers = fetch(url)?;
    let cache = UrlCache {
        url: url.to_string(),
        trackers: trackers.clone(),
        updated_at: now_ms(),
    };
    db.put(keys::GLOBAL_TRACKERS_URL_CACHE, &cache)
        .map_err(|e| e.to_string())?;
    Ok(trackers)
}

fn cache(db: &Db) -> Option<UrlCache> {
    db.get(keys::GLOBAL_TRACKERS_URL_CACHE)
}

struct Prefs {
    manual: Vec<String>,
    url: String,
    append_manual: bool,
    append_url: bool,
}

fn prefs(db: &Db) -> Prefs {
    let prefs: Value = db.get(keys::USER_PREFERENCES).unwrap_or(Value::Null);
    let flag = |key: &str| prefs.get(key).and_then(Value::as_bool) == Some(true);
    Prefs {
        manual: prefs
            .get("globalTrackers")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
        url: prefs
            .get("globalTrackersUrl")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        append_manual: flag("appendGlobalTrackers"),
        append_url: flag("appendGlobalTrackersUrl"),
    }
}

/// The deduped list (manual first, then the URL's).
pub fn combine(manual: &[String], url_trackers: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    manual
        .iter()
        .chain(url_trackers)
        .filter(|t| seen.insert(t.as_str()))
        .cloned()
        .collect()
}

/// One background fetch per URL at a time.
fn refresh_in_background(db: std::sync::Arc<Db>, url: String) {
    static PENDING: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    let pending = PENDING.get_or_init(Default::default);
    if !pending
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(url.clone())
    {
        return;
    }
    std::thread::spawn(move || {
        if let Err(error) = fetch_and_cache(&db, &url) {
            log::error!("Global tracker URL cache fetch/refresh failed: {error}");
        }
        pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&url);
    });
}

/// A stale or missing URL cache is refreshed in the background (this
/// download uses what the cache has).
pub fn get(db: &std::sync::Arc<Db>) -> Vec<String> {
    let prefs = prefs(db);
    let mut url_trackers = Vec::new();
    if prefs.append_url && !prefs.url.is_empty() && is_valid_tracker_list_url(&prefs.url) {
        let cache = cache(db);
        if let Some(cache) = cache.as_ref().filter(|c| c.url == prefs.url) {
            url_trackers = cache.trackers.clone();
        }
        if is_stale(cache.as_ref(), &prefs.url, now_ms()) {
            refresh_in_background(db.clone(), prefs.url.clone());
        }
    }
    combine(
        if prefs.append_manual {
            &prefs.manual
        } else {
            &[]
        },
        if prefs.append_url { &url_trackers } else { &[] },
    )
}

/// Refreshes the cached URL list at startup.
pub fn refresh_on_startup(db: &Db) {
    let prefs = prefs(db);
    if !prefs.append_url || prefs.url.is_empty() || !is_valid_tracker_list_url(&prefs.url) {
        return;
    }
    if !is_stale(cache(db).as_ref(), &prefs.url, now_ms()) {
        return;
    }
    if let Err(error) = fetch_and_cache(db, &prefs.url) {
        log::error!("Failed to refresh global tracker URL cache on startup: {error}");
    }
}
