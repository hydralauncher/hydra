//! Epic's default artwork: Epic games get SteamGridDB's no-logo grids as
//! their cover, library and hero images and a small icon, refreshed every 8
//! hours per kind (`epicArtworkUpdatedAtByType`). An icon too large for the
//! sidebar is downloaded once and kept as a 64px PNG in `<Assets>/epic-icons`
//! (`local:` URL; the folder is pruned to 512 files / 16 MiB).

use std::collections::HashMap;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Condvar, LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::api::{ApiError, HydraApi, Options};

type Obj = Map<String, Value>;

const ARTWORK_PAGE_SIZE: usize = 50;
const PORTRAIT_GRID_DIMENSIONS: &str = "600x900,342x482,660x930";
const LANDSCAPE_GRID_DIMENSIONS: &str = "460x215,920x430";
pub const CACHE_DURATION_MS: i64 = 8 * 60 * 60 * 1000;
const DEFAULT_ARTWORK_TIMEOUT: Duration = Duration::from_secs(10);
const DEFAULT_ARTWORK_LIMIT: usize = 10;
const DEFAULT_ICON_MAX_DIMENSION: f64 = 128.;
pub const ICON_SIZE: u32 = 64;
const ICON_MAX_SOURCE_BYTES: u64 = 2 * 1024 * 1024;
const ICON_MAX_SOURCE_DIMENSION: u32 = 1024;
const ICON_DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(5);
const ICON_MAX_ATTEMPTS: usize = 3;
const ICON_MAX_OUTPUT_BYTES: u64 = 32 * 1024;
pub const ICON_CACHE_MAX_FILES: usize = 512;
pub const ICON_CACHE_MAX_BYTES: u64 = 16 * 1024 * 1024;
/// The icon cache's folder under the assets folder.
pub const ICON_DIRECTORY_NAME: &str = "epic-icons";

/// The hosts a remote icon may be downloaded from.
const ALLOWED_REMOTE_HOSTS: [&str; 5] = [
    "steamgriddb.com",
    "losbroxas.org",
    "steamstatic.com",
    "akamaihd.net",
    "launchbox-app.com",
];

/// What [`resolve`] reaches over the network.
pub trait Source: Sync {
    /// `GET /games/epic/:objectId/artwork/:kind` with `query`; `Ok(None)`
    /// for a 404.
    fn artwork(
        &self,
        object_id: &str,
        kind: &str,
        query: &[(String, String)],
        timeout: Duration,
    ) -> Result<Option<Value>, String>;
    /// One icon's bytes (no redirects, at most 2 MiB, 5 s).
    fn icon(&self, url: &str) -> Result<Vec<u8>, String>;
}

/// The Hydra API and a plain HTTP client.
pub struct Live<'a> {
    pub api: &'a HydraApi,
}

impl Source for Live<'_> {
    fn artwork(
        &self,
        object_id: &str,
        kind: &str,
        query: &[(String, String)],
        timeout: Duration,
    ) -> Result<Option<Value>, String> {
        let query: Vec<(&str, String)> =
            query.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
        let options = Options {
            timeout: Some(timeout),
            ..Options::default()
        };
        match self.api.get(
            &format!("/games/epic/{object_id}/artwork/{kind}"),
            &query,
            options,
        ) {
            Ok(body) => Ok(Some(body)),
            Err(ApiError::Status { status: 404, .. }) => Ok(None),
            Err(error) => Err(error.to_string()),
        }
    }

    fn icon(&self, url: &str) -> Result<Vec<u8>, String> {
        static CLIENT: LazyLock<Option<reqwest::blocking::Client>> = LazyLock::new(|| {
            reqwest::blocking::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(ICON_DOWNLOAD_TIMEOUT)
                .build()
                .ok()
        });
        let client = CLIENT.as_ref().ok_or("no HTTP client")?;
        let response = client.get(url).send().map_err(|e| e.to_string())?;
        if !response.status().is_success() {
            return Err(format!("status {}", response.status()));
        }
        if response
            .content_length()
            .is_some_and(|l| l > ICON_MAX_SOURCE_BYTES)
        {
            return Err("maxContentLength exceeded".into());
        }
        let mut bytes = Vec::new();
        response
            .take(ICON_MAX_SOURCE_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() as u64 > ICON_MAX_SOURCE_BYTES {
            return Err("maxContentLength exceeded".into());
        }
        Ok(bytes)
    }
}

fn num(item: &Value, key: &str) -> Option<f64> {
    item.get(key).and_then(Value::as_f64)
}

fn flag(item: &Value, key: &str) -> bool {
    match item.get(key) {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

fn is_https(url: &str) -> bool {
    url.get(..8)
        .is_some_and(|p| p.eq_ignore_ascii_case("https://"))
}

fn url_of(item: &Value) -> &str {
    item.get("url").and_then(Value::as_str).unwrap_or_default()
}

/// `safe`: a non-adult, non-humor item with an https URL.
fn safe(item: &Value) -> bool {
    item.is_object()
        && item.get("url").is_some_and(Value::is_string)
        && !flag(item, "nsfw")
        && !flag(item, "humor")
        && is_https(url_of(item))
}

fn score(item: &Value) -> f64 {
    num(item, "score").filter(|s| s.is_finite()).unwrap_or(0.0)
}

fn by_score(a: &Value, b: &Value) -> std::cmp::Ordering {
    score(b).total_cmp(&score(a))
}

/// An ICO's 0x0 item: its bounded PNG preview on SteamGridDB, named after
/// its size (`/icon/…/<w>x<h>.png`).
fn ico_preview(item: &Value) -> Option<Value> {
    let thumb = item.get("thumb").and_then(Value::as_str)?;
    let url = reqwest::Url::parse(thumb).ok()?;
    let host = url.host_str()?;
    if url.scheme() != "https"
        || !host.ends_with(".steamgriddb.com")
        || !url.path().starts_with("/icon/")
    {
        return None;
    }
    let name = url.path().rsplit('/').next()?;
    let (w, h) = name.strip_suffix(".png")?.split_once('x')?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(w) || !digits(h) {
        return None;
    }
    let mut preview = item.clone();
    let object = preview.as_object_mut()?;
    object.insert("url".into(), json!(url.as_str()));
    object.insert("width".into(), json!(w.parse::<f64>().ok()?));
    object.insert("height".into(), json!(h.parse::<f64>().ok()?));
    Some(preview)
}

/// The best no-logo grid in the orientation.
fn select_grid(items: &[Value], portrait: bool) -> Option<&Value> {
    let mut grids: Vec<&Value> = items
        .iter()
        .filter(|item| {
            let (w, h) = (
                num(item, "width").unwrap_or(0.),
                num(item, "height").unwrap_or(0.),
            );
            safe(item)
                && item.get("style").and_then(Value::as_str) == Some("no_logo")
                && w > 0.
                && h > 0.
                && if portrait { h > w } else { w > h }
        })
        .collect();
    grids.sort_by(|a, b| by_score(a, b));
    grids.first().copied()
}

/// The best small icon (scored, then smallest), the best portrait and
/// landscape no-logo grids.
pub fn compose_default(
    mut assets: Obj,
    icons: &[Value],
    grids: &[Value],
    landscape: &[Value],
) -> Obj {
    if assets.get("shop").and_then(Value::as_str) != Some("epic") {
        return assets;
    }
    let mut candidates: Vec<Value> = icons
        .iter()
        .filter(|item| safe(item))
        .filter_map(|item| {
            if num(item, "width") != Some(0.) || num(item, "height") != Some(0.) {
                Some(item.clone())
            } else {
                ico_preview(item)
            }
        })
        .filter(|item| {
            let (w, h) = (
                num(item, "width").unwrap_or(0.),
                num(item, "height").unwrap_or(0.),
            );
            safe(item)
                && w > 0.
                && h > 0.
                && w <= DEFAULT_ICON_MAX_DIMENSION
                && h <= DEFAULT_ICON_MAX_DIMENSION
        })
        .collect();
    let area = |item: &Value| num(item, "width").unwrap_or(0.) * num(item, "height").unwrap_or(0.);
    candidates.sort_by(|a, b| by_score(a, b).then_with(|| area(a).total_cmp(&area(b))));
    let icon = candidates
        .first()
        .map(|i| json!(url_of(i)))
        .unwrap_or(Value::Null);
    assets.insert("iconUrl".into(), icon);
    if let Some(grid) = select_grid(grids, true) {
        assets.insert("coverImageUrl".into(), json!(url_of(grid)));
        assets.insert("libraryImageUrl".into(), json!(url_of(grid)));
    }
    if let Some(hero) = select_grid(landscape, false) {
        assets.insert("libraryHeroImageUrl".into(), json!(url_of(hero)));
    }
    assets
}

/// The artwork pages that came back (a kind is `None` when its request
/// wasn't made or failed).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pages {
    pub icon: Option<Vec<Value>>,
    pub portrait: Option<Vec<Value>>,
    pub landscape: Option<Vec<Value>>,
}

/// [`compose_default`] for the kinds that came back: only they change, and
/// they get `now` as their timestamp.
pub fn compose_pages(assets: Obj, pages: &Pages, now: i64) -> Obj {
    if assets.get("shop").and_then(Value::as_str) != Some("epic") {
        return assets;
    }
    let empty = Vec::new();
    let selected = compose_default(
        assets.clone(),
        pages.icon.as_ref().unwrap_or(&empty),
        pages.portrait.as_ref().unwrap_or(&empty),
        pages.landscape.as_ref().unwrap_or(&empty),
    );
    let mut out = assets;
    let mut copy = |key: &str| match selected.get(key) {
        Some(value) => {
            out.insert(key.into(), value.clone());
        }
        None => {
            out.remove(key);
        }
    };
    if pages.icon.is_some() {
        copy("iconUrl");
    }
    if pages.portrait.is_some() {
        copy("coverImageUrl");
        copy("libraryImageUrl");
    }
    if pages.landscape.is_some() {
        copy("libraryHeroImageUrl");
    }
    let mut stamps = out
        .get("epicArtworkUpdatedAtByType")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    for (kind, page) in [
        ("icon", &pages.icon),
        ("portrait", &pages.portrait),
        ("landscape", &pages.landscape),
    ] {
        if page.is_some() {
            stamps.insert(kind.into(), json!(now));
        }
    }
    out.insert("epicArtworkUpdatedAtByType".into(), Value::Object(stamps));
    out
}

/// The path with `.` and `..` resolved, without touching the disk.
fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// A cached icon's file name: `<64 hex>.png`.
fn is_icon_file_name(name: &str) -> bool {
    name.strip_suffix(".png").is_some_and(|stem| {
        stem.len() == 64 && stem.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    })
}

/// A small PNG of at most 64x64.
fn valid_cached_icon(file: &Path) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(file) else {
        return false;
    };
    if !meta.is_file() || meta.len() == 0 || meta.len() > ICON_MAX_OUTPUT_BYTES {
        return false;
    }
    let Ok(reader) = image::ImageReader::open(file).and_then(|r| r.with_guessed_format()) else {
        return false;
    };
    if reader.format() != Some(image::ImageFormat::Png) {
        return false;
    }
    reader
        .into_dimensions()
        .is_ok_and(|(w, h)| w > 0 && h > 0 && w <= ICON_SIZE && h <= ICON_SIZE)
}

/// [`crate::library_sync::preserve_epic_default_artwork`], and a cached
/// `local:` icon of ours that is gone or broken is fetched again.
fn preserve_available(assets: Obj, cached: Option<&Obj>, icon_dir: &Path) -> Obj {
    let mut preserved = crate::library_sync::preserve_epic_default_artwork(assets, cached);
    let Some(local) = preserved
        .get("iconUrl")
        .and_then(Value::as_str)
        .and_then(|u| u.strip_prefix("local:"))
    else {
        return preserved;
    };
    let file = lexical(Path::new(local));
    let ours = file.parent() == Some(icon_dir)
        && file
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(is_icon_file_name);
    if !ours || valid_cached_icon(&file) {
        return preserved;
    }
    preserved.insert("iconUrl".into(), Value::Null);
    let mut stamps = preserved
        .get("epicArtworkUpdatedAtByType")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    stamps.remove("icon");
    preserved.insert("epicArtworkUpdatedAtByType".into(), Value::Object(stamps));
    preserved
}

/// The oldest icons go until one more of `incoming` bytes fits in
/// `max_files` / `max_bytes`.
pub fn prune_icon_cache(
    dir: &Path,
    incoming: u64,
    max_files: usize,
    max_bytes: u64,
) -> Result<(), String> {
    if incoming > max_bytes {
        return Err("Epic icon exceeds the cache limit".into());
    }
    let mut files: Vec<(PathBuf, u64, std::time::SystemTime)> = std::fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter(|e| e.file_name().to_str().is_some_and(is_icon_file_name))
        .filter_map(|e| {
            let meta = std::fs::metadata(e.path()).ok()?;
            Some((e.path(), meta.len(), meta.modified().ok()?))
        })
        .collect();
    files.sort_by_key(|(_, _, modified)| *modified);
    let mut bytes: u64 = files.iter().map(|(_, b, _)| b).sum();
    let mut count = files.len();
    for (file, size, _) in files {
        if count < max_files && bytes + incoming <= max_bytes {
            break;
        }
        std::fs::remove_file(&file).map_err(|e| e.to_string())?;
        bytes -= size;
        count -= 1;
    }
    Ok(())
}

/// One icon write at a time.
static ICON_WRITES: Mutex<()> = Mutex::new(());

/// Make room, then write a new temporary file and rename it in place.
fn write_icon(dir: &Path, destination: &Path, bytes: &[u8]) -> Result<(), String> {
    let _queue = ICON_WRITES.lock().unwrap_or_else(|e| e.into_inner());
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    match std::fs::remove_file(destination) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.to_string()),
        _ => {}
    }
    prune_icon_cache(
        dir,
        bytes.len() as u64,
        ICON_CACHE_MAX_FILES,
        ICON_CACHE_MAX_BYTES,
    )?;
    let temporary = PathBuf::from(format!(
        "{}.{}.tmp",
        destination.display(),
        uuid::Uuid::new_v4()
    ));
    let result = (|| -> std::io::Result<()> {
        use std::io::Write;
        let mut out = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        out.write_all(bytes)?;
        drop(out);
        std::fs::rename(&temporary, destination)
    })();
    let _ = std::fs::remove_file(&temporary);
    result.map_err(|e| e.to_string())
}

/// The icon as a PNG of at most 64x64, scaled down to fit and never
/// enlarged.
fn small_png(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    if reader.format() != Some(image::ImageFormat::Png) {
        return Err("Invalid Epic icon image".into());
    }
    let (w, h) = reader
        .into_dimensions()
        .map_err(|_| "Invalid Epic icon image".to_string())?;
    if w == 0 || h == 0 || w > ICON_MAX_SOURCE_DIMENSION || h > ICON_MAX_SOURCE_DIMENSION {
        return Err("Invalid Epic icon image".into());
    }
    let image = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    let image = if w > ICON_SIZE || h > ICON_SIZE {
        image.resize(ICON_SIZE, ICON_SIZE, image::imageops::FilterType::Lanczos3)
    } else {
        image
    };
    let mut out = Vec::new();
    image
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    if out.len() as u64 > ICON_MAX_OUTPUT_BYTES {
        return Err("Epic icon output is too large".into());
    }
    Ok(out)
}

/// `local:<Assets>/epic-icons/<sha256("v1:" + url)>.png`.
fn cache_icon(source: &dyn Source, url: &str, dir: &Path) -> Result<String, String> {
    let name = format!("{:x}.png", Sha256::digest(format!("v1:{url}").as_bytes()));
    let destination = dir.join(name);
    let local = format!("local:{}", destination.display());
    if valid_cached_icon(&destination) {
        return Ok(local);
    }
    let png = small_png(&source.icon(url)?)?;
    write_icon(dir, &destination, &png)?;
    Ok(local)
}

/// https on 443 without credentials, on the allowed artwork hosts.
fn cover_poster_remote_url(url: &str) -> Option<reqwest::Url> {
    let parsed = reqwest::Url::parse(url).ok()?;
    if parsed.scheme() != "https" || !parsed.username().is_empty() || parsed.password().is_some() {
        return None;
    }
    if parsed.port().is_some_and(|p| p != 443) {
        return None;
    }
    let host = parsed.host_str()?;
    ALLOWED_REMOTE_HOSTS
        .iter()
        .any(|h| host == *h || host.ends_with(&format!(".{h}")))
        .then_some(parsed)
}

/// The first of the best 3 SteamGridDB icons that downloads; `failed` when
/// there were some and none did.
fn resolve_large_icon(source: &dyn Source, items: &[Value], dir: &Path) -> (Option<String>, bool) {
    let mut candidates: Vec<&Value> = items
        .iter()
        .filter(|i| i.is_object() && !flag(i, "nsfw") && !flag(i, "humor"))
        .collect();
    candidates.sort_by(|a, b| by_score(a, b));
    let urls: Vec<reqwest::Url> = candidates
        .into_iter()
        .filter_map(|item| {
            let ico = num(item, "width") == Some(0.) && num(item, "height") == Some(0.);
            let raw = item
                .get(if ico { "thumb" } else { "url" })
                .and_then(Value::as_str)?;
            let url = cover_poster_remote_url(raw)?;
            let host = url.host_str()?;
            let sgdb = host == "steamgriddb.com" || host.ends_with(".steamgriddb.com");
            let path = url.path();
            (sgdb && (path.starts_with("/icon/") || path.starts_with("/icon_thumb/")))
                .then_some(url)
        })
        .take(ICON_MAX_ATTEMPTS)
        .collect();
    for url in &urls {
        if let Ok(local) = cache_icon(source, url.as_str(), dir) {
            return (Some(local), false);
        }
    }
    (None, !urls.is_empty())
}

/// An ordered query where a key set again keeps its place.
fn set(query: &mut Vec<(String, String)>, key: &str, value: &str) {
    match query.iter_mut().find(|(k, _)| k == key) {
        Some(entry) => entry.1 = value.to_string(),
        None => query.push((key.to_string(), value.to_string())),
    }
}

/// One artwork page with a timeout: the kind's filters, limit 50, page 0,
/// then `parameters`; a 404 is empty, anything but
/// `{success: true, data: []}` fails.
fn fetch_artwork(
    source: &dyn Source,
    object_id: &str,
    kind: &str,
    parameters: &[(String, String)],
    timeout: Duration,
    default_dimensions: bool,
) -> Result<Vec<Value>, String> {
    let mut query: Vec<(String, String)> = Vec::new();
    set(&mut query, "nsfw", "false");
    if kind == "grids" {
        set(&mut query, "dimensions", PORTRAIT_GRID_DIMENSIONS);
        set(&mut query, "mimes", "image/png,image/jpeg,image/webp");
    } else {
        set(&mut query, "mimes", "image/png,image/vnd.microsoft.icon");
    }
    set(&mut query, "limit", &ARTWORK_PAGE_SIZE.to_string());
    set(&mut query, "page", "0");
    for (key, value) in parameters {
        set(&mut query, key, value);
    }
    if !default_dimensions {
        query.retain(|(k, _)| k != "dimensions");
    }
    let Some(body) = source.artwork(object_id, kind, &query, timeout)? else {
        return Ok(Vec::new());
    };
    match (body.get("success"), body.get("data")) {
        (Some(Value::Bool(true)), Some(Value::Array(items))) => Ok(items.clone()),
        _ => Err("Invalid Epic default artwork response".into()),
    }
}

/// One kind's request (one artwork page, then for grids without a usable
/// no-logo one, the same style in any size within the time left).
fn fetch_default(
    source: &dyn Source,
    object_id: &str,
    kind_type: &str,
) -> Result<Vec<Value>, String> {
    let started = Instant::now();
    let (kind, dimensions) = match kind_type {
        "icon" => ("icons", None),
        "portrait" => ("grids", Some(PORTRAIT_GRID_DIMENSIONS)),
        _ => ("grids", Some(LANDSCAPE_GRID_DIMENSIONS)),
    };
    let mut query: Vec<(String, String)> = Vec::new();
    set(&mut query, "types", "static");
    set(&mut query, "limit", &DEFAULT_ARTWORK_LIMIT.to_string());
    set(&mut query, "humor", "false");
    set(&mut query, "epilepsy", "false");
    if let Some(dimensions) = dimensions {
        set(&mut query, "dimensions", dimensions);
        set(&mut query, "styles", "no_logo");
    }
    let items = fetch_artwork(
        source,
        object_id,
        kind,
        &query,
        DEFAULT_ARTWORK_TIMEOUT,
        true,
    )?;
    let portrait = kind_type == "portrait";
    let usable = items.iter().any(|item| {
        let (w, h) = (
            num(item, "width").unwrap_or(f64::NAN),
            num(item, "height").unwrap_or(f64::NAN),
        );
        item.get("style").and_then(Value::as_str) == Some("no_logo")
            && !flag(item, "nsfw")
            && !flag(item, "humor")
            && is_https(url_of(item))
            && if portrait { h > w } else { w > h }
    });
    if kind != "grids" || usable {
        return Ok(items);
    }
    // A game may only have no-logo grids outside the preferred dimensions.
    set(&mut query, "limit", &ARTWORK_PAGE_SIZE.to_string());
    query.retain(|(k, _)| k != "dimensions");
    let remaining = DEFAULT_ARTWORK_TIMEOUT.saturating_sub(started.elapsed());
    if remaining.is_zero() {
        return Err("Epic default artwork timed out".into());
    }
    fetch_artwork(source, object_id, kind, &query, remaining, false)
}

struct Inflight {
    pages: Mutex<Option<Pages>>,
    done: Condvar,
}

/// One set of requests per Epic game at a time.
static REQUESTS: LazyLock<Mutex<HashMap<String, Arc<Inflight>>>> = LazyLock::new(Default::default);

fn fetch_pages(source: &dyn Source, object_id: &str, missing: &[&'static str]) -> Pages {
    let (inflight, leader) = {
        let mut requests = REQUESTS.lock().unwrap_or_else(|e| e.into_inner());
        match requests.get(object_id) {
            Some(inflight) => (inflight.clone(), false),
            None => {
                let inflight = Arc::new(Inflight {
                    pages: Mutex::new(None),
                    done: Condvar::new(),
                });
                requests.insert(object_id.to_string(), inflight.clone());
                (inflight, true)
            }
        }
    };
    if !leader {
        let mut pages = inflight.pages.lock().unwrap_or_else(|e| e.into_inner());
        while pages.is_none() {
            pages = inflight.done.wait(pages).unwrap_or_else(|e| e.into_inner());
        }
        return pages.clone().unwrap_or_default();
    }
    // The kinds at the same time, failures left out
    let results: Vec<(&str, Result<Vec<Value>, String>)> = std::thread::scope(|scope| {
        let handles: Vec<_> = missing
            .iter()
            .map(|&kind| {
                (
                    kind,
                    scope.spawn(move || fetch_default(source, object_id, kind)),
                )
            })
            .collect();
        handles
            .into_iter()
            .map(|(kind, handle)| {
                (
                    kind,
                    handle.join().unwrap_or_else(|_| Err("panicked".into())),
                )
            })
            .collect()
    });
    let mut pages = Pages::default();
    for (kind, result) in results {
        match result {
            Ok(items) => match kind {
                "icon" => pages.icon = Some(items),
                "portrait" => pages.portrait = Some(items),
                _ => pages.landscape = Some(items),
            },
            Err(error) => log::warn!("Epic default artwork ({kind}) for {object_id}: {error}"),
        }
    }
    REQUESTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(object_id);
    *inflight.pages.lock().unwrap_or_else(|e| e.into_inner()) = Some(pages.clone());
    inflight.done.notify_all();
    pages
}

/// Blocking: `assets` with the Epic defaults, keeping `cached`'s while they
/// are under 8 hours old; `icon_dir` is `<Assets>/epic-icons`. Other shops
/// come back unchanged.
pub fn resolve(
    source: &dyn Source,
    icon_dir: &Path,
    assets: Obj,
    cached: Option<&Obj>,
    now: i64,
) -> Obj {
    if assets.get("shop").and_then(Value::as_str) != Some("epic") {
        return assets;
    }
    let preserved = preserve_available(assets, cached, icon_dir);
    let fresh = |kind: &str| {
        preserved
            .get("epicArtworkUpdatedAtByType")
            .and_then(|t| t.get(kind))
            .and_then(Value::as_f64)
            .is_some_and(|t| t <= now as f64 && t + CACHE_DURATION_MS as f64 > now as f64)
    };
    let missing: Vec<&'static str> = ["icon", "portrait", "landscape"]
        .into_iter()
        .filter(|kind| !fresh(kind))
        .collect();
    if missing.is_empty() {
        return preserved;
    }
    let object_id = preserved
        .get("objectId")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let pages = fetch_pages(source, &object_id, &missing);
    finish(source, icon_dir, preserved, &pages, now)
}

/// The pages composed; with no small icon, a large one cached as a PNG (a
/// failed download is retried next time instead of being remembered as
/// absent).
fn finish(source: &dyn Source, icon_dir: &Path, preserved: Obj, pages: &Pages, now: i64) -> Obj {
    let mut artwork = compose_pages(preserved.clone(), pages, now);
    let Some(icons) = pages.icon.as_ref() else {
        return artwork;
    };
    if artwork
        .get("iconUrl")
        .and_then(Value::as_str)
        .is_some_and(|u| !u.is_empty())
    {
        return artwork;
    }
    match resolve_large_icon(source, icons, icon_dir) {
        (Some(url), _) => {
            artwork.insert("iconUrl".into(), json!(url));
        }
        (None, true) => {
            artwork.insert(
                "iconUrl".into(),
                preserved.get("iconUrl").cloned().unwrap_or(Value::Null),
            );
            let previous = preserved
                .get("epicArtworkUpdatedAtByType")
                .and_then(|t| t.get("icon"))
                .cloned();
            if let Some(Value::Object(stamps)) = artwork.get_mut("epicArtworkUpdatedAtByType") {
                match previous {
                    Some(stamp) => {
                        stamps.insert("icon".into(), stamp);
                    }
                    None => {
                        stamps.remove("icon");
                    }
                }
            }
        }
        (None, false) => {}
    }
    artwork
}
