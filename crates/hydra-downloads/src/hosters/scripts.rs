//! The hoster scripts of hydra-hosters: JavaScript that unlocks links.
//!
//! No script comes with the app. [`list`] loads the signed list and the scripts
//! it names, and keeps the last ones on disk; [`engine`] runs one script,
//! whose requests go through [`net`].

mod engine;
mod list;
mod net;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use hydra_core::repacks::Downloader;
use serde::Deserialize;
use serde_json::{Map, Value};

use self::list::List;
use crate::errors::{DlError, DlResult, key};

const REFRESH_INTERVAL: Duration = Duration::from_secs(4 * 60 * 60);
/// How much longer each retry waits than the one before.
const RETRY_GROWTH: u32 = 2;
const FIRST_RETRY: Duration = Duration::from_secs(60);
const MOST_CONNECTIONS: usize = 16;

/// What the list says about a script.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub id: String,
    pub version: String,
    api_version: u32,
    hosts: Vec<String>,
    #[serde(default)]
    download_hosts: Vec<String>,
    #[serde(default)]
    permissions: Vec<String>,
    max_connections: Option<usize>,
    file: String,
    sha256: String,
}

impl Manifest {
    fn may_use_page(&self) -> bool {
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

/// The id of the script that unlocks `downloader`'s links.
fn script_id(downloader: Downloader) -> Option<&'static str> {
    Some(match downloader {
        Downloader::ArchiveOrg => "archiveorg",
        Downloader::FileKeeper => "filekeeper",
        Downloader::FuckingFast => "fuckingfast",
        Downloader::Gofile => "gofile",
        Downloader::Mediafire => "mediafire",
        Downloader::PixelDrain => "pixeldrain",
        Downloader::Rootz => "rootz",
        _ => return None,
    })
}

/// What the user set for a script.
fn settings(id: &str) -> Map<String, Value> {
    let mut settings = Map::new();
    if id == "gofile"
        && let Some(token) = super::gofile::configured_token()
    {
        settings.insert("accountToken".into(), token.into());
    }
    settings
}

pub struct Scripts {
    list: List,
    storage: PathBuf,
    /// One call per script at a time
    turns: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
}

impl Scripts {
    /// Opens the scripts saved in `folder`.
    pub fn open(folder: PathBuf) -> Scripts {
        Scripts::with_list(folder.clone(), List::open(folder))
    }

    fn with_list(folder: PathBuf, list: List) -> Scripts {
        Scripts {
            list,
            storage: folder.join("storage"),
            turns: Mutex::default(),
        }
    }

    /// Whether a script unlocks `downloader`'s links.
    pub fn has(&self, downloader: Downloader) -> bool {
        script_id(downloader).is_some_and(|id| self.list.manifest(id).is_some())
    }

    /// Loads the list now and every few hours, sooner after a failure.
    pub async fn keep_updated(&self) {
        let mut retry = FIRST_RETRY;
        loop {
            let wait = match self.list.refresh().await {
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

    /// The direct link of `url`; `None` when no script unlocks `downloader`'s
    /// links.
    pub async fn unlock(
        &self,
        downloader: Downloader,
        url: &str,
    ) -> DlResult<Option<(Unlocked, Manifest)>> {
        let Some((manifest, source)) = script_id(downloader).and_then(|id| self.list.script(id))
        else {
            return Ok(None);
        };
        let id = manifest.id.clone();
        let turn = self
            .turns
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(id.clone())
            .or_default()
            .clone();
        let _turn = turn.lock().await;

        log::info!("[Hosters] {id} {} unlocks a link", manifest.version);
        let call = engine::Call {
            network: net::Network::new(&manifest.hosts)?,
            storage: self.storage.join(format!("{id}.json")),
            settings: settings(&id),
            manifest: manifest.clone(),
            source,
        };
        match engine::unlock(call, url).await {
            Ok(unlocked) => Ok(Some((unlocked, manifest))),
            Err(failure) => {
                log::error!(
                    "[Hosters] {id} failed: {} ({})",
                    failure.message,
                    failure.code.as_deref().unwrap_or("no code")
                );
                Err(failure.into_error(downloader))
            }
        }
    }
}
