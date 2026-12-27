//! The user's download sources. Everything stays on this computer: the source
//! is downloaded from the URL the user added, its downloads are matched here
//! against the catalogue's titles, and the result is kept in
//! `download-sources`, next to the database:
//!
//! - `<source>.feed`: the source as it was downloaded
//! - `<source>.index`: its downloads by game ([`IndexFile`])
//! - `titles` and `titles.json`: the catalogue's titles and their version
//!
//! The source records (name, URL, status) are in the database. No URL, name or
//! link of a source is sent to the API.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, RwLock};
use std::time::{Duration, SystemTime};

use hydra_db::{Db, keys};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use url::Url;

use crate::api::HydraApi;
use crate::library_actions::now_iso;
use crate::work_pace;

mod catalogue;
mod feed;
mod fetch;
pub mod import;
mod index_file;
mod known_matches;
mod matcher;
pub mod new_options;
mod segments;
mod titles;

use catalogue::{Catalogue, GameId};
use feed::{Download, Feed};
use fetch::{FetchError, Fetched};
use index_file::IndexFile;
use known_matches::KnownMatches;
use matcher::{Matcher, TitleMatcher};

/// Raise this when matching changes, so that every source is matched again.
const INDEX_VERSION: u32 = 2;
/// The titles are about 3.5 MB and change most days.
const TITLES_MAX_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// For each host.
const PARALLEL_FETCHES: usize = 4;
/// A slow download must not keep the matcher in memory.
const MATCHER_IDLE_TIMEOUT: Duration = Duration::from_secs(10);
/// Matching leaves processor time for the rest of the computer.
const MATCHING_CORES_DIVISOR: usize = 2;
const CALM_MATCHES: usize = 64;

static HURRIED_REFRESHES: AtomicUsize = AtomicUsize::new(0);

struct Hurry;

impl Hurry {
    fn new() -> Self {
        HURRIED_REFRESHES.fetch_add(1, Ordering::Relaxed);
        Self
    }

    fn is_on() -> bool {
        HURRIED_REFRESHES.load(Ordering::Relaxed) > 0
    }
}

impl Drop for Hurry {
    fn drop(&mut self) {
        HURRIED_REFRESHES.fetch_sub(1, Ordering::Relaxed);
    }
}

/// What an index was made from; another value makes it again.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Inputs {
    version: u32,
    titles: String,
    feed: String,
}

#[derive(Default, Serialize, Deserialize)]
struct Titles {
    tag: String,
    /// The pages of Epic ids that are not page ids.
    epic_pages: HashMap<String, (String, String)>,
}

#[derive(Default)]
struct Loaded {
    /// By source id.
    indexes: HashMap<String, Arc<IndexFile>>,
    titles: Titles,
}

struct Store {
    folder: PathBuf,
    loaded: RwLock<Loaded>,
    /// One refresh matches at a time.
    matching: Mutex<()>,
}

#[derive(Debug, PartialEq)]
pub enum AddError {
    AlreadyAdded,
    Failed(String),
}

/// A stored source's id.
pub fn id_of(source: &Value) -> String {
    match source.get("id") {
        Some(Value::String(id)) => id.clone(),
        Some(other) => other.to_string(),
        None => String::new(),
    }
}

fn text<'a>(source: &'a Value, key: &str) -> &'a str {
    source.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// A source's URL in the form two sources are compared by.
fn url_of(source: &Value) -> String {
    let url = text(source, "url");
    fetch::normalize_url(url).unwrap_or_else(|| url.to_string())
}

/// Held from the check for a known URL until the new source is stored, so that
/// two threads cannot store one source twice.
fn lock_new_sources() -> MutexGuard<'static, ()> {
    static NEW_SOURCES: Mutex<()> = Mutex::new(());
    NEW_SOURCES.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether a source is waiting for its first or next index.
pub fn is_pending(source: &Value) -> bool {
    matches!(text(source, "status"), "PENDING_MATCHING" | "MATCHING")
}

/// The stored sources, newest first.
pub fn stored(db: &Db) -> Vec<Value> {
    let mut sources: Vec<Value> = db.values(keys::DOWNLOAD_SOURCES).unwrap_or_default();
    sources.sort_by(|a, b| text(b, "createdAt").cmp(text(a, "createdAt")));
    sources
}

fn set_status(db: &Db, id: &str, status: &str) {
    update(db, id, &json!({ "status": status }));
}

/// Merges `fields` into a source; one that was removed stays removed.
fn update(db: &Db, id: &str, fields: &Value) {
    let result = db.update_in(keys::DOWNLOAD_SOURCES, id, |source| {
        if let (Some(source), Some(fields)) = (source.as_object_mut(), fields.as_object()) {
            source.extend(fields.clone());
        }
    });
    if let Err(error) = result {
        log::error!("[download-sources] store {id}: {error}");
    }
}

impl Store {
    fn of(db: &Db) -> &'static Self {
        static STORE: OnceLock<Store> = OnceLock::new();
        STORE.get_or_init(|| {
            let folder = db.path().with_file_name("download-sources");
            if let Err(error) = std::fs::create_dir_all(&folder) {
                log::error!("[download-sources] create {}: {error}", folder.display());
            }
            let store = Self {
                loaded: RwLock::new(Loaded::default()),
                matching: Mutex::new(()),
                folder,
            };
            store.delete_parts();
            store.load(db);
            store
        })
    }

    /// Downloads that a closed app left unfinished.
    fn delete_parts(&self) {
        for entry in std::fs::read_dir(&self.folder)
            .into_iter()
            .flatten()
            .flatten()
        {
            let path = entry.path();
            if path
                .extension()
                .is_some_and(|extension| extension == "part")
            {
                let _ = std::fs::remove_file(path);
            }
        }
    }

    fn load(&self, db: &Db) {
        let mut loaded = Loaded::default();
        for (id, _) in db
            .entries::<Value>(keys::DOWNLOAD_SOURCES)
            .unwrap_or_default()
        {
            match IndexFile::open(&self.index_path(&id)) {
                Ok(index) => {
                    loaded.indexes.insert(id, Arc::new(index));
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => log::error!("[download-sources] open the index of {id}: {error}"),
            }
        }
        if let Ok(text) = std::fs::read(self.folder.join("titles.json")) {
            loaded.titles = serde_json::from_slice(&text).unwrap_or_default();
        }
        *self.write() = loaded;
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, Loaded> {
        self.loaded.read().unwrap_or_else(|e| e.into_inner())
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, Loaded> {
        self.loaded.write().unwrap_or_else(|e| e.into_inner())
    }

    fn lock(&self) -> MutexGuard<'_, ()> {
        self.matching.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Source ids are letters and digits; anything else must not reach a path.
    fn path(&self, id: &str, extension: &str) -> PathBuf {
        let name: String = id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        self.folder.join(format!("{name}.{extension}"))
    }

    fn feed_path(&self, id: &str) -> PathBuf {
        self.path(id, "feed")
    }

    fn index_path(&self, id: &str) -> PathBuf {
        self.path(id, "index")
    }

    fn index(&self, id: &str) -> Option<Arc<IndexFile>> {
        self.read().indexes.get(id).cloned()
    }

    /// The key a game's downloads are stored under.
    fn game_key(&self, shop: &str, object_id: &str) -> String {
        if shop == "epic"
            && let Some((shop, object_id)) = self.read().titles.epic_pages.get(object_id)
        {
            return format!("{shop}:{object_id}");
        }
        format!("{shop}:{object_id}")
    }

    /// Asks for the catalogue's titles when they are older than `max_age`.
    /// The known ones are used while the API cannot be reached.
    fn refresh_titles(&self, api: &HydraApi, max_age: Duration) -> Result<(), String> {
        let path = self.folder.join("titles");
        let age = path
            .metadata()
            .and_then(|file| file.modified())
            .ok()
            .and_then(|at| SystemTime::now().duration_since(at).ok());
        let tag = self.read().titles.tag.clone();
        let usable = age.is_some() && !tag.is_empty();
        if usable && age.is_some_and(|age| age < max_age) {
            return Ok(());
        }
        let answer = api.get_bytes_conditional("/catalogue/titles", usable.then_some(&*tag));
        let (bytes, etag) = match answer {
            Ok(Some(fresh)) => fresh,
            Ok(None) => {
                let touched = std::fs::File::options()
                    .append(true)
                    .open(&path)
                    .and_then(|file| file.set_modified(SystemTime::now()));
                return touched.map_err(|error| error.to_string());
            }
            Err(error) if usable => {
                log::warn!("[download-sources] keeping the known titles: {error}");
                return Ok(());
            }
            Err(error) => return Err(error.to_string()),
        };
        let part = self.folder.join("titles.part");
        let save = || -> std::io::Result<Titles> {
            std::fs::write(&part, &bytes)?;
            let catalogue = Catalogue::read(&part)?;
            let titles = Titles {
                tag: etag.unwrap_or_else(now_iso),
                epic_pages: catalogue
                    .epic_pages()
                    .into_iter()
                    .map(|(id, page)| (id, (page.shop, page.object_id)))
                    .collect(),
            };
            std::fs::rename(&part, &path)?;
            std::fs::write(
                self.folder.join("titles.json"),
                serde_json::to_vec(&titles)?,
            )?;
            Ok(titles)
        };
        let titles = save().map_err(|error| format!("catalogue titles: {error}"))?;
        self.write().titles = titles;
        Ok(())
    }

    fn catalogue(&self) -> Result<Catalogue, String> {
        Catalogue::read(&self.folder.join("titles"))
            .map_err(|error| format!("catalogue titles: {error}"))
    }

    /// Downloads a source again if it changed.
    fn fetch(&self, source: &Value) -> Result<Value, FetchError> {
        let id = id_of(source);
        let path = self.feed_path(&id);
        let etag = Some(text(source, "etag")).filter(|etag| !etag.is_empty() && path.exists());
        // of its own: two refreshes can fetch a source at once
        let part = self.path(&new_id(), "part");
        let fetched = fetch::fetch(text(source, "url"), etag, &part);
        let saved = match fetched {
            Ok(Fetched::NotModified) => return Ok(json!({})),
            Ok(Fetched::Saved { hash, etag }) => std::fs::rename(&part, &path)
                .map(|()| json!({ "feed": hash, "etag": etag }))
                .map_err(|error| FetchError::Unreachable(error.to_string())),
            Err(error) => Err(error),
        };
        if saved.is_err() {
            let _ = std::fs::remove_file(&part);
        }
        saved
    }

    /// Downloads the sources that changed (`only` one, or all) and matches the
    /// ones whose downloads or titles are new. An error is the first source
    /// that failed; the others are still refreshed. `finished` gets the id of
    /// each source that is done, matched or failed.
    fn refresh(
        &self,
        db: &Db,
        api: &HydraApi,
        only: Option<&str>,
        titles_max_age: Duration,
        finished: &dyn Fn(&str),
    ) -> Result<(), String> {
        let mut sources = stored(db);
        sources.retain(|source| only.is_none_or(|id| id_of(source) == id));
        if sources.is_empty() {
            return Ok(());
        }
        {
            let _matching = self.lock();
            self.refresh_titles(api, titles_max_age)?;
        }
        let mut first_error = None;
        std::thread::scope(|scope| {
            let (fetched, arrived) = mpsc::channel();
            for sources in by_host(sources) {
                let workers = sources.len().min(PARALLEL_FETCHES);
                let queue = Arc::new(Mutex::new(sources.into_iter()));
                for _ in 0..workers {
                    let (queue, fetched) = (queue.clone(), fetched.clone());
                    scope.spawn(move || {
                        loop {
                            let next = queue.lock().unwrap_or_else(PoisonError::into_inner).next();
                            let Some(source) = next else {
                                return;
                            };
                            let result = catch_unwind(AssertUnwindSafe(|| self.fetch(&source)))
                                .unwrap_or_else(|_| {
                                    Err(FetchError::Unreachable("the download stopped".into()))
                                });
                            if fetched.send((source, result)).is_err() {
                                return;
                            }
                        }
                    });
                }
            }
            drop(fetched);
            let mut matcher = None;
            loop {
                let next = if matcher.is_some() {
                    arrived.recv_timeout(MATCHER_IDLE_TIMEOUT)
                } else {
                    arrived.recv().map_err(RecvTimeoutError::from)
                };
                match next {
                    Ok((source, result)) => {
                        let id = id_of(&source);
                        if let Err(error) = self.match_fetched(db, source, result, &mut matcher) {
                            first_error.get_or_insert(error);
                        }
                        finished(&id);
                    }
                    Err(RecvTimeoutError::Timeout) => matcher = None,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        });
        first_error.map_or(Ok(()), Err)
    }

    /// Stores what a source answered and matches it if it is outdated. `matcher`
    /// is kept for the next source, with the version of its titles.
    fn match_fetched(
        &self,
        db: &Db,
        mut source: Value,
        fetched: Result<Value, FetchError>,
        matcher: &mut Option<(String, Matcher)>,
    ) -> Result<(), String> {
        // not held while fetching: a slow host must not hold up a source being added
        let _matching = self.lock();
        let id = id_of(&source);
        let fail = |error: String| {
            log::warn!("[download-sources] {id}: {error}");
            set_status(db, &id, "FAILED");
            Err(error)
        };
        match fetched {
            Ok(fields) => {
                update(db, &id, &fields);
                if let (Some(source), Value::Object(fields)) = (source.as_object_mut(), fields) {
                    source.extend(fields);
                }
            }
            Err(FetchError::Unreachable(error)) if self.index(&id).is_some() => {
                log::warn!("[download-sources] keeping the known downloads of {id}: {error}");
            }
            Err(error) => return fail(error.to_string()),
        }
        let inputs = Inputs {
            version: INDEX_VERSION,
            titles: self.read().titles.tag.clone(),
            feed: text(&source, "feed").to_string(),
        };
        let made_from: Option<Inputs> = source
            .get("inputs")
            .and_then(|inputs| serde_json::from_value(inputs.clone()).ok());
        if self.index(&id).is_some() && made_from.as_ref() == Some(&inputs) {
            if text(&source, "status") != "MATCHED" {
                set_status(db, &id, "MATCHED");
            }
            return Ok(());
        }

        set_status(db, &id, "MATCHING");
        let started = std::time::Instant::now();
        let matched = if self.index(&id).is_some() {
            self.match_source(&id, &inputs, matcher)
        } else {
            work_pace::calmly(|| true, || self.match_source(&id, &inputs, matcher))
        };
        let result = match matched {
            Ok(mut fields) => {
                fields["status"] = json!("MATCHED");
                fields["inputs"] = json!(inputs);
                fields["updatedAt"] = json!(now_iso());
                update(db, &id, &fields);
                log::info!("[download-sources] matched {id} in {:?}", started.elapsed());
                Ok(())
            }
            Err(error) => fail(error),
        };
        // removed while it was matched
        if db.get_in::<Value>(keys::DOWNLOAD_SOURCES, &id).is_none() {
            self.delete_files(&id);
        }
        result
    }

    fn matcher<'a>(
        &self,
        titles: &str,
        matcher: &'a mut Option<(String, Matcher)>,
    ) -> Result<&'a Matcher, String> {
        if matcher.as_ref().is_none_or(|known| known.0 != titles) {
            let catalogue = self.catalogue().inspect_err(|_| {
                // the API answers "not modified" for as long as the file is there
                let _ = std::fs::remove_file(self.folder.join("titles"));
            })?;
            *matcher = Some((titles.to_string(), Matcher::new(catalogue)));
        }
        matcher
            .as_ref()
            .map(|(_, matcher)| matcher)
            .ok_or_else(|| "no matcher".to_string())
    }

    fn page_of(&self, game: &GameId) -> String {
        // a source can name an Epic id that another page shows
        self.game_key(&game.shop, &game.object_id)
    }

    fn match_new(&self, downloads: &[(u64, &Download)], matcher: &Matcher, to: &mut KnownMatches) {
        let mut left = downloads;
        while !left.is_empty() {
            let calm = work_pace::is_calm();
            let count = if calm { CALM_MATCHES } else { left.len() };
            let (now, later) = left.split_at(count.min(left.len()));
            left = later;
            let games_of: Vec<Vec<GameId>> = if calm {
                now.iter()
                    .map(|(_, download)| {
                        work_pace::rest();
                        matcher.games_of(download)
                    })
                    .collect()
            } else {
                matching_pool().install(|| {
                    now.par_iter()
                        .map(|(_, download)| matcher.games_of(download))
                        .collect()
                })
            };
            for ((key, _), games) in now.iter().zip(games_of) {
                to.insert(*key, games.iter().map(|game| self.page_of(game)).collect());
            }
        }
    }

    /// Matches a downloaded source and replaces its index.
    fn match_source(
        &self,
        id: &str,
        inputs: &Inputs,
        matcher: &mut Option<(String, Matcher)>,
    ) -> Result<Value, String> {
        let feed = Feed::read(&self.feed_path(id))?;
        let known_path = self.path(id, "matches");
        let known = KnownMatches::open(&known_path, inputs.version, &inputs.titles);
        let is_first = known.is_none();
        let mut known = known.unwrap_or_else(|| KnownMatches::new(inputs.version, &inputs.titles));
        let keys: Vec<u64> = feed.downloads.iter().map(known_matches::key).collect();
        let mut seen = HashSet::new();
        let new: Vec<(u64, &Download)> = keys
            .iter()
            .copied()
            .zip(&feed.downloads)
            .filter(|(key, download)| {
                download.game.is_none() && !known.contains(*key) && seen.insert(*key)
            })
            .collect();
        drop(seen);
        if is_first || !new.is_empty() {
            let matcher = self.matcher(&inputs.titles, matcher)?;
            self.match_new(&new, matcher, &mut known);
            known.keep_only(&keys);
            if let Err(error) = known.write(&known_path) {
                log::warn!("[download-sources] store the matches of {id}: {error}");
            }
        }
        let mut games: BTreeMap<String, Vec<&Download>> = BTreeMap::new();
        for (download, key) in feed.downloads.iter().zip(&keys) {
            if let Some(game) = &download.game {
                games.entry(self.page_of(game)).or_default().push(download);
                continue;
            }
            for page in known.pages(*key) {
                match games.get_mut(page) {
                    Some(downloads) => downloads.push(download),
                    None => drop(games.insert(page.clone(), vec![download])),
                }
            }
        }
        drop((known, keys));
        let part = self.path(id, "index.part");
        let previous = self.index(id);
        IndexFile::write(&part, &feed.name, &games, previous.as_deref(), &now_iso())
            .map_err(|error| error.to_string())?;
        // no reader may use the old index with the new file
        let mut loaded = self.write();
        let path = self.index_path(id);
        std::fs::rename(&part, &path).map_err(|error| error.to_string())?;
        let index = IndexFile::open(&path).map_err(|error| error.to_string())?;
        loaded.indexes.insert(id.to_string(), Arc::new(index));
        Ok(json!({ "name": feed.name, "downloadCount": feed.downloads.len() }))
    }

    fn delete_files(&self, id: &str) {
        self.write().indexes.remove(id);
        for path in [
            self.feed_path(id),
            self.index_path(id),
            self.path(id, "matches"),
        ] {
            if let Err(error) = std::fs::remove_file(&path)
                && error.kind() != std::io::ErrorKind::NotFound
            {
                log::error!("[download-sources] delete {}: {error}", path.display());
            }
        }
    }
}

/// The sources of each host, so that a slow one holds up only its own.
fn by_host(sources: Vec<Value>) -> Vec<Vec<Value>> {
    let mut hosts: BTreeMap<Option<String>, Vec<Value>> = BTreeMap::new();
    for source in sources {
        let host = Url::parse(text(&source, "url"))
            .ok()
            .and_then(|url| url.host_str().map(str::to_string));
        hosts.entry(host).or_default().push(source);
    }
    hosts.into_values().collect()
}

fn matching_pool() -> &'static rayon::ThreadPool {
    static POOL: OnceLock<rayon::ThreadPool> = OnceLock::new();
    POOL.get_or_init(|| {
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        rayon::ThreadPoolBuilder::new()
            .num_threads((cores / MATCHING_CORES_DIVISOR).max(1))
            .thread_name(|index| format!("download-sources-{index}"))
            .build()
            .expect("the matching threads start")
    })
}

/// Sources stored by older versions: without the fields only the API used, and
/// under an id that can name a file.
fn migrate(db: &Db) {
    for (key, mut source) in db
        .entries::<serde_json::Map<String, Value>>(keys::DOWNLOAD_SOURCES)
        .unwrap_or_default()
    {
        let valid_key = !key.is_empty() && key.chars().all(|c| c.is_ascii_alphanumeric());
        let stale = source.remove("isRemote").is_some() | source.remove("fingerprint").is_some();
        let id = if valid_key { key.clone() } else { new_id() };
        if !stale && source.get("id").and_then(Value::as_str) == Some(&id) {
            continue;
        }
        source.insert("id".into(), json!(id));
        source.insert("status".into(), json!("PENDING_MATCHING"));
        let mut batch = hydra_db::Batch::default();
        if id != key {
            batch.delete_in(keys::DOWNLOAD_SOURCES, &key);
        }
        let stored = batch
            .put_in(keys::DOWNLOAD_SOURCES, &id, &source)
            .and_then(|()| db.write(batch));
        if let Err(error) = stored {
            log::error!("[download-sources] migrate {key}: {error}");
        }
    }
}

fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

/// Downloads and matches the sources again where something changed.
/// Blocking.
pub fn refresh(db: &Db, api: &HydraApi) -> Result<(), String> {
    migrate(db);
    let store = Store::of(db);
    work_pace::calmly(Hurry::is_on, || {
        store.refresh(db, api, None, TITLES_MAX_AGE, &|_| {})
    })
}

/// [`refresh`] at the user's request: also asks for new catalogue titles.
/// `finished` gets the id of each source that is done. Blocking.
pub fn sync(db: &Db, api: &HydraApi, finished: &dyn Fn(&str)) -> Result<(), String> {
    migrate(db);
    let _hurry = Hurry::new();
    Store::of(db).refresh(db, api, None, Duration::ZERO, finished)
}

/// Adds the source at `url` with its downloads. Blocking.
pub fn add(db: &Db, api: &HydraApi, url: &str) -> Result<(), AddError> {
    let url = fetch::normalize_url(url)
        .ok_or_else(|| AddError::Failed("the URL cannot be a source".into()))?;
    let adding = lock_new_sources();
    if stored(db).iter().any(|source| url_of(source) == url) {
        return Err(AddError::AlreadyAdded);
    }
    let id = new_id();
    let source = json!({
        "id": id,
        "name": url,
        "url": url,
        "status": "MATCHING",
        "downloadCount": 0,
        "createdAt": now_iso(),
    });
    db.put_in(keys::DOWNLOAD_SOURCES, &id, &source)
        .map_err(|error| AddError::Failed(error.to_string()))?;
    drop(adding);
    let _hurry = Hurry::new();
    Store::of(db)
        .refresh(db, api, Some(&id), TITLES_MAX_AGE, &|_| {})
        .map_err(|error| {
            let _ = remove(db, Some(&id));
            AddError::Failed(error)
        })
}

/// Removes a source, or all of them, with its downloads.
pub fn remove(db: &Db, id: Option<&str>) -> Result<(), hydra_db::Error> {
    let ids: Vec<String> = match id {
        Some(id) => vec![id.to_string()],
        None => db
            .entries::<Value>(keys::DOWNLOAD_SOURCES)?
            .into_iter()
            .map(|(id, _)| id)
            .collect(),
    };
    for id in ids {
        db.delete_in(keys::DOWNLOAD_SOURCES, &id)?;
        Store::of(db).delete_files(&id);
    }
    Ok(())
}

/// A game's downloads in every source, newest first. Reads the disk.
pub fn downloads(db: &Db, shop: &str, object_id: &str) -> Vec<Value> {
    let store = Store::of(db);
    let game = store.game_key(shop, object_id);
    let mut downloads = Vec::new();
    for source in stored(db) {
        let id = id_of(&source);
        let loaded = store.read();
        let Some(index) = loaded.indexes.get(&id) else {
            continue;
        };
        for download in index.downloads(&game) {
            downloads.push(with_source(download, &id, index.name()));
        }
    }
    newest_first(downloads)
}

fn with_source(mut download: Value, id: &str, name: &str) -> Value {
    download["id"] = json!(format!(
        "{id}:{}:{}",
        text(&download, "uploadDate"),
        text(&download, "title")
    ));
    download["downloadSourceId"] = json!(id);
    download["downloadSourceName"] = json!(name);
    download["unavailableUris"] = json!([]);
    download
}

fn newest_first(mut downloads: Vec<Value>) -> Vec<Value> {
    downloads.sort_by(|a, b| text(b, "uploadDate").cmp(text(a, "uploadDate")));
    downloads
}

/// The downloads of a custom game in every source, found by its title and
/// newest first. The indexes only have catalogue games, so this reads the
/// downloaded sources.
pub fn downloads_by_title(db: &Db, title: &str) -> Vec<Value> {
    let store = Store::of(db);
    let matcher = TitleMatcher::new(title);
    let mut found = Vec::new();
    for source in stored(db) {
        let id = id_of(&source);
        let path = store.feed_path(&id);
        if !path.exists() {
            continue;
        }
        let feed = match Feed::read(&path) {
            Ok(feed) => feed,
            Err(error) => {
                log::warn!("[download-sources] read {id} for a custom game: {error}");
                continue;
            }
        };
        let matches: Vec<&Download> = matching_pool().install(|| {
            feed.downloads
                .par_iter()
                .filter(|download| matcher.matches(download))
                .collect()
        });
        let mut seen = HashSet::new();
        for download in matches {
            if seen.insert((&download.title, &download.upload_date)) {
                let item = index_file::item(download, &download.upload_date);
                found.push(with_source(item, &id, &feed.name));
            }
        }
    }
    newest_first(found)
}

/// The names of the sources with downloads of a game.
pub fn names(db: &Db, shop: &str, object_id: &str) -> Vec<String> {
    let store = Store::of(db);
    let game = store.game_key(shop, object_id);
    let mut names: Vec<String> = store
        .read()
        .indexes
        .values()
        .filter(|index| index.has(&game))
        .map(|index| index.name().to_string())
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    names
}

/// Lists each game's sources in its `downloadSources`, for the cards: the API
/// does not know them.
pub fn set_names(db: &Db, games: &mut [Value]) {
    for game in games {
        let names = names(db, text(game, "shop"), text(game, "objectId"));
        if let Some(game) = game.as_object_mut() {
            game.insert("downloadSources".into(), json!(names));
        }
    }
}

/// The games (`shop:objectId`) that the sources `ids` have downloads of, for
/// the catalogue's filter.
pub fn games_of(db: &Db, ids: &[String]) -> Vec<String> {
    let store = Store::of(db);
    let loaded = store.read();
    let games: std::collections::BTreeSet<&str> = ids
        .iter()
        .filter_map(|id| loaded.indexes.get(id))
        .flat_map(|index| index.games())
        .collect();
    games.into_iter().map(str::to_string).collect()
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::time::Instant;

    use super::*;

    const REQUEST_BUFFER_BYTES: usize = 4096;
    const MATCH_DEADLINE: Duration = Duration::from_secs(5);
    const POLL_INTERVAL: Duration = Duration::from_millis(10);

    fn serve(listener: TcpListener, before_answer: impl FnOnce() + Send + 'static) {
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.read(&mut [0; REQUEST_BUFFER_BYTES]);
            before_answer();
            let body = r#"{"name":"Source","downloads":[]}"#;
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        });
    }

    fn open_store(name: &str) -> (Store, Arc<Db>, HydraApi) {
        let folder = std::env::temp_dir().join(format!("hydra-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let db = Arc::new(Db::open(folder.join("db")).unwrap());
        let _ = rustls::crypto::ring::default_provider().install_default();
        let api = HydraApi::new(db.clone(), reqwest::blocking::Client::new());
        let titles = br#"{"steam":[],"epic":[],"launchbox":{}}"#;
        let titles = zstd::encode_all(&titles[..], 0).unwrap();
        std::fs::write(folder.join("titles"), titles).unwrap();
        let store = Store {
            loaded: RwLock::new(Loaded {
                titles: Titles {
                    tag: "1".into(),
                    ..Titles::default()
                },
                ..Loaded::default()
            }),
            matching: Mutex::new(()),
            folder,
        };
        (store, db, api)
    }

    fn add_source(db: &Db, id: &str, host: &str, created_at: &str) -> TcpListener {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let source = json!({
            "id": id,
            "url": format!("http://{host}:{port}/list.json"),
            "status": "PENDING_MATCHING",
            "createdAt": created_at,
        });
        db.put_in(keys::DOWNLOAD_SOURCES, id, &source).unwrap();
        listener
    }

    fn has_status(db: &Db, id: &str, status: &str) -> bool {
        let source: Value = db.get_in(keys::DOWNLOAD_SOURCES, id).unwrap();
        text(&source, "status") == status
    }

    /// Refreshes slow sources that answer only once the fast one is matched, and
    /// asserts that it was.
    fn assert_not_held_up(name: &str, slow_hosts: &[&str], fast_host: &str) {
        let (store, db, api) = open_store(name);
        let is_matched = |db: &Db, id: &str| has_status(db, id, "MATCHED");

        let (seen, matched_first) = mpsc::channel();
        for (index, host) in slow_hosts.iter().enumerate() {
            let (seen_db, seen) = (db.clone(), seen.clone());
            serve(
                add_source(&db, &format!("slow{index}"), host, "2026-01-02"),
                move || {
                    let deadline = Instant::now() + MATCH_DEADLINE;
                    while !is_matched(&seen_db, "fast") && Instant::now() < deadline {
                        std::thread::sleep(POLL_INTERVAL);
                    }
                    let _ = seen.send(is_matched(&seen_db, "fast"));
                },
            );
        }
        drop(seen);
        // the newest is fetched first
        serve(add_source(&db, "fast", fast_host, "2026-01-01"), || {});
        let finished = std::cell::RefCell::new(Vec::new());
        store
            .refresh(&db, &api, None, TITLES_MAX_AGE, &|id| {
                assert!(is_matched(&db, id));
                finished.borrow_mut().push(id.to_string());
            })
            .unwrap();

        assert_eq!(
            matched_first.iter().collect::<Vec<_>>(),
            vec![true; slow_hosts.len()]
        );
        let mut finished = finished.into_inner();
        assert_eq!(finished.remove(0), "fast");
        finished.sort();
        let slow: Vec<_> = (0..slow_hosts.len())
            .map(|index| format!("slow{index}"))
            .collect();
        assert_eq!(finished, slow);

        let folder = store.folder.clone();
        drop((store, api, db));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_changed_source_is_matched_like_a_new_one() {
        let (store, db, api) = open_store("changed-source");
        let titles = br#"{"steam":[["1","Darksiders",null,0],["2","Half-Life 2",null,0],
            ["3","Portal 2",null,0]],"epic":[],"launchbox":{"ps2":[["9","Portal 2",[],[]]]}}"#;
        let titles = zstd::encode_all(&titles[..], 0).unwrap();
        std::fs::write(store.folder.join("titles"), titles).unwrap();
        let download = |title: &str, extra: Value| {
            let mut download = json!({
                "title": title, "uris": ["u"], "uploadDate": "2024-01-02", "fileSize": "1 GB",
            });
            for (key, value) in extra.as_object().unwrap() {
                download[key] = value.clone();
            }
            download
        };
        let portal = download("Portal 2", json!({}));
        let write = |id: &str, downloads: &[&Value]| {
            let feed = json!({ "name": "Source", "downloads": downloads });
            std::fs::write(store.feed_path(id), feed.to_string()).unwrap();
        };
        let inputs = |version| Inputs {
            version,
            titles: "1".into(),
            feed: String::new(),
        };
        let mut matcher = None;
        let mut match_source = |id: &str, version| {
            store
                .match_source(id, &inputs(version), &mut matcher)
                .unwrap();
        };
        let found = |id: &str| -> BTreeMap<String, Vec<Value>> {
            let index = store.index(id).unwrap();
            let games: Vec<String> = index.games().map(str::to_string).collect();
            games
                .into_iter()
                .map(|game| {
                    let mut downloads = index.downloads(&game);
                    for download in &mut downloads {
                        download["createdAt"] = Value::Null;
                    }
                    (game, downloads)
                })
                .collect()
        };

        write("changed", &[&portal, &download("Unknown Game", json!({}))]);
        match_source("changed", 1);
        assert_eq!(
            found("changed").into_keys().collect::<Vec<_>>(),
            ["steam:3"]
        );
        let next = [
            &download("Dark Siders", json!({})),
            &portal,
            &download("Portal 2", json!({ "platform": "ps2" })),
            &download("Portal 2", json!({ "shop": "steam", "objectId": "2" })),
            &download("Half-Life 2", json!({ "uploadDate": "2025-01-02" })),
            &download("Half-Life 2", json!({})),
        ];
        write("changed", &next);
        match_source("changed", 1);
        write("new", &next);
        match_source("new", 1);
        assert_eq!(found("changed"), found("new"));
        assert_eq!(found("new").len(), 4);
        match_source("changed", 2);
        assert_eq!(found("changed"), found("new"));
        store.delete_files("changed");
        assert!(!store.path("changed", "matches").exists());

        let folder = store.folder.clone();
        drop((store, api, db));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_sync_by_hand_hurries_a_refresh_under_way() {
        work_pace::calmly(Hurry::is_on, || {
            let _hurry = Hurry::new();
            assert!(!work_pace::is_calm());
        });
    }

    #[test]
    fn unreadable_titles_fail_the_source_and_are_dropped() {
        let (store, db, api) = open_store("unreadable-titles");
        std::fs::write(store.folder.join("titles"), "not titles").unwrap();
        serve(add_source(&db, "source", "127.0.0.1", "2026-01-01"), || {});

        let refreshed = store.refresh(&db, &api, None, TITLES_MAX_AGE, &|_| {});

        assert!(refreshed.is_err());
        assert!(has_status(&db, "source", "FAILED"));
        assert!(!store.folder.join("titles").exists());

        let folder = store.folder.clone();
        drop((store, api, db));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_slow_host_does_not_hold_up_the_others() {
        assert_not_held_up("slow-host", &["localhost"; PARALLEL_FETCHES], "127.0.0.1");
    }

    #[test]
    fn a_slow_source_does_not_hold_up_its_host() {
        assert_not_held_up("slow-source", &["127.0.0.1"], "127.0.0.1");
    }
}
