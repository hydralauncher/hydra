//! The hoster scripts of hydra-hosters: JavaScript that unlocks links.
//!
//! No script comes with the app. [`list`] loads the signed list and the scripts
//! it names, and keeps the last ones on disk; [`user`] keeps the ones the user
//! added; [`engine`] runs one script, whose requests go through [`net`].

mod engine;
mod list;
mod net;
#[cfg(test)]
mod tests;
mod user;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use hydra_core::hosters as registry;
use hydra_core::repacks::Downloader;
use hydra_db::Db;
use serde::Deserialize;
use serde_json::{Map, Value};

use self::list::List;
use self::user::UserScripts;
pub use self::user::{AddError, Found, new_hosts};
use crate::errors::{DlError, DlResult, key};

const API_VERSION: u32 = 1;
const REFRESH_INTERVAL: Duration = Duration::from_secs(4 * 60 * 60);
/// How much longer each retry waits than the one before.
const RETRY_GROWTH: u32 = 2;
const FIRST_RETRY: Duration = Duration::from_secs(60);
/// How long the check of a hoster's links may take.
const CHECK_LIMIT: Duration = Duration::from_secs(20);
const MOST_CONNECTIONS: usize = 16;

/// What the list says about a script.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub version: String,
    api_version: u32,
    #[serde(default)]
    matches: Vec<Value>,
    hosts: Vec<String>,
    #[serde(default)]
    download_hosts: Vec<String>,
    #[serde(default)]
    permissions: Vec<String>,
    /// What the script asks the user for, by name
    #[serde(default)]
    pub settings: BTreeMap<String, Setting>,
    max_connections: Option<usize>,
    icon: Option<Icon>,
    file: String,
    sha256: String,
    /// Set for a script the user added
    #[serde(skip)]
    from_user: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Setting {
    /// `secret` or `text`
    #[serde(rename = "type")]
    kind: String,
    pub label: String,
}

impl Setting {
    pub fn is_secret(&self) -> bool {
        self.kind != "text"
    }
}

#[derive(Clone, Debug, Deserialize)]
struct Icon {
    file: String,
    sha256: String,
}

impl Manifest {
    fn links(&self) -> Vec<regex::Regex> {
        self.matches
            .iter()
            .filter_map(registry::link_pattern)
            .collect()
    }

    /// The sites whose links it opens, without `www.`; `*` for any. A pattern
    /// without a site is shown as it is, except that the regular expressions of
    /// Hydra's own scripts only open links of their hosts.
    pub fn sites(&self) -> Vec<String> {
        let mut sites: Vec<String> = Vec::new();
        for entry in &self.matches {
            let named = match (entry.as_str(), entry.get("regex").and_then(Value::as_str)) {
                (Some(link), _) => {
                    let site = link.split_once("://").map_or(link, |(_, rest)| {
                        rest.split(['/', '?']).next().unwrap_or_default()
                    });
                    vec![site.strip_prefix("www.").unwrap_or(site).to_string()]
                }
                (None, Some(regex)) if self.from_user => vec![regex.to_string()],
                _ => self.hosts.clone(),
            };
            for site in named {
                if !sites.contains(&site) {
                    sites.push(site);
                }
            }
        }
        sites
    }

    /// Every host it connects to or downloads from.
    pub fn reach(&self) -> Vec<String> {
        let mut reach = self.hosts.clone();
        for host in &self.download_hosts {
            if !reach.contains(host) {
                reach.push(host.clone());
            }
        }
        reach
    }

    pub fn may_use_page(&self) -> bool {
        self.permissions.iter().any(|p| p == "page")
    }

    pub fn max_connections(&self) -> Option<usize> {
        self.max_connections.map(|n| n.clamp(1, MOST_CONNECTIONS))
    }
}

/// A direct link and what its download needs.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Unlocked {
    pub url: String,
    #[serde(default, deserialize_with = "null_to_default")]
    pub headers: HashMap<String, String>,
    pub filename: Option<String>,
    /// Bytes per range request
    pub range_size: Option<u64>,
}

fn null_to_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::deserialize(deserializer)?.unwrap_or_default())
}

/// Why a script failed.
#[derive(Debug)]
struct Failure {
    /// The script's own error code; none for a bug or a broken rule
    code: Option<String>,
    message: String,
    /// The last request that got no answer
    network: Option<DlError>,
}

impl Failure {
    fn new(message: impl Into<String>) -> Failure {
        Failure {
            code: None,
            message: message.into(),
            network: None,
        }
    }

    fn into_error(self, downloader: Downloader) -> DlError {
        match self.code.as_deref() {
            Some("not_found") => DlError::msg(key::HOSTER_UNLOCK_FILE_NOT_FOUND),
            Some("rate_limited") if downloader == Downloader::Gofile => {
                DlError::msg(key::GOFILE_QUOTA_EXCEEDED)
            }
            Some(_) => DlError::msg(key::HOSTER_UNLOCK_UNAVAILABLE),
            None => self
                .network
                .unwrap_or_else(|| DlError::msg(key::HOSTER_UNLOCK_UNAVAILABLE)),
        }
    }
}

/// The downloader that a script of Hydra's list replaces.
fn own_downloader(id: &str) -> Option<Downloader> {
    Some(match id {
        "archiveorg" => Downloader::ArchiveOrg,
        "filekeeper" => Downloader::FileKeeper,
        "fuckingfast" => Downloader::FuckingFast,
        "gofile" => Downloader::Gofile,
        "mediafire" => Downloader::Mediafire,
        "pixeldrain" => Downloader::PixelDrain,
        "rootz" => Downloader::Rootz,
        _ => return None,
    })
}

/// A script of the app, for the Hosters settings.
#[derive(Clone, Debug)]
pub struct Entry {
    /// The name of its preferences and storage
    pub key: String,
    pub downloader: Downloader,
    pub manifest: Manifest,
    pub icon: Option<PathBuf>,
    /// Only for one the user added
    pub user: Option<UserEntry>,
}

#[derive(Clone, Debug)]
pub struct UserEntry {
    pub url: String,
    /// An update that wants to reach more hosts
    pub update: Option<Manifest>,
}

/// Only one call of a script runs at a time.
#[derive(Clone)]
struct Turn {
    running: Arc<tokio::sync::Mutex<()>>,
    storage: Arc<engine::StorageFile>,
}

fn user_key(id: &str) -> String {
    format!("user/{id}")
}

/// A call, with its script's key and the lock for its turn.
type ReadyCall = (String, Arc<tokio::sync::Mutex<()>>, engine::Call);

pub struct Scripts {
    /// Whether the feature is on. While it is off there are no scripts.
    enabled: tokio::sync::watch::Sender<bool>,
    db: Option<Arc<Db>>,
    list: List,
    user: UserScripts,
    storage: PathBuf,
    /// By key. Locked while a script is looked up for a call or removed.
    turns: Mutex<HashMap<String, Turn>>,
    /// Held from reading the scripts to publishing them
    publishing: Mutex<()>,
    /// One update at a time
    updating: tokio::sync::Mutex<()>,
}

impl Scripts {
    /// Opens the scripts saved in `folder`.
    pub fn open(folder: PathBuf, db: Option<Arc<Db>>) -> Scripts {
        let list = List::open(folder.clone());
        Scripts::with_list(folder, db, list)
    }

    fn with_list(folder: PathBuf, db: Option<Arc<Db>>, list: List) -> Scripts {
        Scripts {
            enabled: tokio::sync::watch::Sender::new(false),
            db,
            list,
            user: UserScripts::open(&folder),
            storage: folder.join("storage"),
            turns: Mutex::default(),
            publishing: Mutex::default(),
            updating: tokio::sync::Mutex::default(),
        }
    }

    /// Turns the feature on or off. It starts off.
    pub fn set_enabled(&self, enabled: bool) {
        let changed = self
            .enabled
            .send_if_modified(|now| std::mem::replace(now, enabled) != enabled);
        if changed {
            self.publish();
            self.preferences_changed();
        }
    }

    /// Every script, the user's first.
    pub fn entries(&self) -> Vec<Entry> {
        if !*self.enabled.borrow() {
            return Vec::new();
        }
        let user = self.user.all().into_iter().map(|script| {
            let key = user_key(&script.manifest.id);
            Entry {
                downloader: registry::downloader(&key),
                key,
                manifest: script.manifest,
                icon: None,
                user: Some(UserEntry {
                    url: script.url,
                    update: script.update,
                }),
            }
        });
        let own = self.list.manifests().into_iter().map(|manifest| Entry {
            downloader: own_downloader(&manifest.id)
                .unwrap_or_else(|| registry::downloader(&manifest.id)),
            key: manifest.id.clone(),
            icon: self.list.icon(&manifest),
            manifest,
            user: None,
        });
        // Two names can hash to one number: the first keeps it.
        let mut taken = HashSet::new();
        user.chain(own)
            .filter(|entry| taken.insert(entry.downloader))
            .collect()
    }

    /// Offers the scripts' links in the download options.
    fn publish(&self) {
        let _publishing = self
            .publishing
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        registry::publish(
            self.entries()
                .into_iter()
                .filter(|entry| matches!(entry.downloader, Downloader::Script(_)))
                .map(|entry| registry::Hoster {
                    downloader: entry.downloader,
                    links: entry.manifest.links(),
                    name: entry.manifest.name,
                })
                .collect(),
        );
    }

    fn preferences(&self) -> Map<String, Value> {
        if !*self.enabled.borrow() {
            return Map::new();
        }
        self.db
            .as_deref()
            .map(registry::preferences)
            .unwrap_or_default()
    }

    /// Reads again which hosters are off.
    pub fn preferences_changed(&self) {
        let off = |value: &Value| value.get("enabled").and_then(Value::as_bool) == Some(false);
        registry::set_off(
            self.preferences()
                .iter()
                .filter(|(_, value)| off(value))
                .map(|(key, _)| own_downloader(key).unwrap_or_else(|| registry::downloader(key)))
                .collect(),
        );
    }

    /// What the user set for a script, for the fields it asks for.
    fn settings(&self, key: &str, manifest: &Manifest) -> Map<String, Value> {
        let mut settings: Map<String, Value> = self
            .preferences()
            .get(key)
            .and_then(|hoster| hoster.get("settings")?.as_object().cloned())
            .unwrap_or_default();
        settings.retain(|name, value| {
            manifest.settings.contains_key(name)
                && value.as_str().is_some_and(|text| !text.trim().is_empty())
        });
        if key == "gofile"
            && !settings.contains_key("accountToken")
            && let Some(token) = super::gofile::configured_token()
        {
            settings.insert("accountToken".into(), token.into());
        }
        settings
    }

    fn entry(&self, downloader: Downloader) -> Option<Entry> {
        self.entries()
            .into_iter()
            .find(|entry| entry.downloader == downloader)
    }

    /// Whether a script unlocks `downloader`'s links.
    pub fn has(&self, downloader: Downloader) -> bool {
        self.entry(downloader).is_some()
    }

    /// Loads the list and the user's scripts now and every few hours, sooner
    /// after a failure.
    pub async fn keep_updated(&self) {
        let mut retry = FIRST_RETRY;
        let mut enabled = self.enabled.subscribe();
        loop {
            if enabled.wait_for(|enabled| *enabled).await.is_err() {
                return;
            }
            let wait = match self.update().await {
                Ok(()) => {
                    retry = FIRST_RETRY;
                    REFRESH_INTERVAL
                }
                Err(error) => {
                    log::warn!("[Hosters] Could not update the scripts: {error}");
                    let wait = retry;
                    retry = (retry * RETRY_GROWTH).min(REFRESH_INTERVAL);
                    wait
                }
            };
            tokio::time::sleep(wait).await;
        }
    }

    /// Gets the new versions of every script.
    pub async fn update(&self) -> DlResult<()> {
        let _updating = self.updating.lock().await;
        let list = self.list.refresh().await;
        let user = self.user.refresh().await;
        self.publish();
        list.and(user)
    }

    /// Reads the script at `url` without adding it.
    pub async fn find(&self, url: &str) -> Result<Found, AddError> {
        self.user.find(url).await
    }

    /// Adds what [`Scripts::find`] gave.
    pub fn add(&self, found: &Found) -> Result<(), AddError> {
        let mine = registry::downloader(&user_key(&found.manifest.id));
        let taken = |entry: &Entry| entry.user.is_none() && entry.downloader == mine;
        if self.entries().iter().any(taken) {
            return Err(AddError::AlreadyAdded);
        }
        self.user.add(found)?;
        self.publish();
        Ok(())
    }

    /// Removes a script the user added, with what it stored. Its preferences
    /// are the caller's.
    pub fn remove(&self, key: &str) -> DlResult<()> {
        let id = key.strip_prefix("user/").unwrap_or_default();
        {
            let mut turns = self.turns();
            self.user.remove(id)?;
            let turn = turns.remove(key).unwrap_or_else(|| self.new_turn(key));
            turn.storage.remove();
        }
        self.publish();
        Ok(())
    }

    /// Takes the update of a script the user added, or keeps the version in
    /// use. Fails when the waiting update isn't the `reviewed` one any more.
    pub fn answer_update(&self, key: &str, reviewed: &Manifest, accept: bool) -> DlResult<()> {
        let id = key.strip_prefix("user/").unwrap_or_default();
        self.user.answer_update(id, reviewed, accept)?;
        self.publish();
        Ok(())
    }

    fn turns(&self) -> MutexGuard<'_, HashMap<String, Turn>> {
        self.turns.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn new_turn(&self, key: &str) -> Turn {
        let path = self.storage.join(format!("{key}.json"));
        Turn {
            running: Arc::default(),
            storage: Arc::new(engine::StorageFile::new(path)),
        }
    }

    /// A call of the script that unlocks `downloader`'s links, with its key.
    /// The caller waits for the script's turn.
    fn call(&self, downloader: Downloader) -> DlResult<Option<ReadyCall>> {
        let mut turns = self.turns();
        let Some(entry) = self.entry(downloader) else {
            return Ok(None);
        };
        let source = match entry.user {
            Some(_) => self.user.source(&entry.manifest),
            None => self.list.source(&entry.manifest),
        };
        let Some(source) = source else {
            return Ok(None);
        };
        let turn = turns
            .entry(entry.key.clone())
            .or_insert_with(|| self.new_turn(&entry.key));
        let call = engine::Call {
            network: net::Network::new(&entry.manifest.hosts)?,
            storage: Some(turn.storage.clone()),
            turn: None,
            settings: self.settings(&entry.key, &entry.manifest),
            manifest: entry.manifest,
            source,
        };
        Ok(Some((entry.key, turn.running.clone(), call)))
    }

    /// Asks the script which of `urls` still work. Leaves out the links it
    /// can't tell, all of them when it has no such check.
    pub async fn check(&self, downloader: Downloader, urls: &[String]) -> Vec<(String, bool)> {
        let Ok(Some((key, running, mut call))) = self.call(downloader) else {
            return Vec::new();
        };
        // Opening the download options is no reason to open a browser page.
        call.manifest.permissions.clear();
        let checked = tokio::time::timeout(CHECK_LIMIT, async {
            call.turn = Some(running.lock_owned().await);
            engine::check(call, urls).await
        });
        let states = match checked.await {
            Ok(Ok(states)) => states,
            Ok(Err(failure)) => {
                log::warn!("[Hosters] {key} could not check: {}", failure.message);
                return Vec::new();
            }
            Err(_) => {
                log::warn!("[Hosters] {key} took too long to check");
                return Vec::new();
            }
        };
        let known = |(url, state): (&String, String)| match state.as_str() {
            "online" => Some((url.clone(), true)),
            "offline" => Some((url.clone(), false)),
            _ => None,
        };
        urls.iter().zip(states).filter_map(known).collect()
    }

    /// The direct link of `url`; `None` when no script unlocks `downloader`'s
    /// links.
    pub async fn unlock(
        &self,
        downloader: Downloader,
        url: &str,
    ) -> DlResult<Option<(Unlocked, Manifest)>> {
        let Some((key, running, mut call)) = self.call(downloader)? else {
            return Ok(None);
        };
        call.turn = Some(running.lock_owned().await);

        let manifest = call.manifest.clone();
        log::info!("[Hosters] {key} {} unlocks a link", manifest.version);
        match engine::unlock(call, url).await {
            Ok(unlocked) => Ok(Some((unlocked, manifest))),
            Err(failure) => {
                log::error!(
                    "[Hosters] {key} failed: {} ({})",
                    failure.message,
                    failure.code.as_deref().unwrap_or("no code")
                );
                Err(failure.into_error(downloader))
            }
        }
    }
}
