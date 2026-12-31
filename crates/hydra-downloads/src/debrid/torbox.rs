//! TorBox: send a magnet or a file hoster's link to TorBox, wait until its
//! files are present and request a link per file (one request every 250ms at
//! most).

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use serde_json::Value;
use tokio_util::sync::CancellationToken;

use md5::{Digest, Md5};

use super::files::{self, TorBoxManifest, TorBoxTorrent};
use super::{agent, check, guarded, multipart, sleep};
use crate::errors::{DlError, DlResult, key};

const BASE: &str = "https://api.torbox.app/v1/api";
const READINESS_POLL_ATTEMPTS: u32 = 6;
const READINESS_POLL_DELAY_MS: u64 = 1000;
const REQUEST_TIMEOUT: Duration = Duration::from_millis(20_000);
const MY_LIST_PAGE_SIZE: usize = 1000;
const MY_LIST_MAX_PAGES: usize = 10;
const LINK_REQUEST_INTERVAL: Duration = Duration::from_millis(250);
/// TorBox opens the hoster's page before it answers.
const ADD_LINK_TIMEOUT: Duration = Duration::from_secs(60);
/// TorBox takes 60 new links an hour: with no free slot or no answer, the next
/// try waits.
const NO_SLOT_WAIT: Duration = Duration::from_secs(2 * 60);
/// A link TorBox took but doesn't list by then is added again.
const UNLISTED_LINK_LASTS: Duration = Duration::from_secs(10 * 60);
/// The states of a web download that gets no files, besides `failed (...)`.
const LOST_STATES: [&str; 4] = ["error", "expired", "missing", "reported missing"];

/// What TorBox downloads: each kind has its own endpoints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Torrent,
    /// A file hoster's link
    Web,
}

impl Kind {
    pub fn of(uri: &str) -> Kind {
        if uri.starts_with("magnet:") {
            Kind::Torrent
        } else {
            Kind::Web
        }
    }

    fn path(self) -> &'static str {
        match self {
            Kind::Torrent => "torrents",
            Kind::Web => "webdl",
        }
    }

    fn id_field(self) -> &'static str {
        match self {
            Kind::Torrent => "torrent_id",
            Kind::Web => "web_id",
        }
    }
}

/// What this run of the app did with an account's web downloads.
#[derive(Default)]
struct Account {
    /// The links added: their IDs and when
    added: HashMap<String, (i64, Instant)>,
    /// No link is added before then
    full_until: Option<Instant>,
}

/// The accounts by token.
fn accounts() -> MutexGuard<'static, HashMap<String, Account>> {
    static ACCOUNTS: OnceLock<Mutex<HashMap<String, Account>>> = OnceLock::new();
    ACCOUNTS
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// Held while links are added, so that two checks don't add the same one.
static ADDING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub struct TorBox {
    token: String,
    base: String,
}

/// `HYDRA_TORBOX_URL` names another API for a debug build.
fn base() -> String {
    std::env::var("HYDRA_TORBOX_URL")
        .ok()
        .filter(|url| cfg!(debug_assertions) && !url.is_empty())
        .unwrap_or_else(|| BASE.to_string())
}

/// The domains of the file hosters TorBox can download from now.
pub async fn hoster_domains() -> DlResult<Vec<String>> {
    let request = http().get(format!("{}/webdl/hosters", base()));
    let body = super::read_json(request.header("User-Agent", agent()).send().await?).await?;
    domains_of(&body)
}

fn domains_of(body: &Value) -> DlResult<Vec<String>> {
    let hosters = body
        .get("data")
        .and_then(Value::as_array)
        .ok_or_else(|| DlError::msg("TorBox returned no hosters."))?;
    let is = |hoster: &Value, key: &str| hoster.get(key).and_then(Value::as_bool) == Some(true);
    Ok(hosters
        .iter()
        // the others stream videos
        .filter(|hoster| hoster.get("type").and_then(Value::as_str) == Some("hoster"))
        .filter(|hoster| is(hoster, "status") && !is(hoster, "nsfw"))
        .filter_map(|hoster| hoster.get("domains")?.as_array())
        .flatten()
        .filter_map(|domain| Some(domain.as_str()?.to_lowercase()))
        .collect())
}

/// Trouble that ends on its own.
pub(crate) fn is_passing(error: &DlError) -> bool {
    match error {
        DlError::Network { tls, .. } => !tls,
        DlError::Http { status, .. } => *status == 429 || *status >= 500,
        _ => false,
    }
}

fn is_lost(item: &TorBoxTorrent) -> bool {
    let state = item.download_state.as_deref().unwrap_or_default();
    let state = state.to_lowercase();
    state.starts_with("failed") || LOST_STATES.contains(&state.as_str())
}

/// Whether a web download is of `link`; TorBox names it by the link's MD5.
fn is_of_link(item: &TorBoxTorrent, link: &str) -> bool {
    item.original_url.as_deref() == Some(link)
        || item.hash.as_deref().is_some_and(|hash| {
            let md5 = data_encoding::HEXLOWER.encode(&Md5::digest(link)); // NOSONAR
            hash.eq_ignore_ascii_case(&md5)
        })
}

fn http() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .build()
            .expect("TorBox client")
    })
}

/// The last link request: link requests wait their turn.
fn link_slot() -> &'static tokio::sync::Mutex<Option<Instant>> {
    static SLOT: OnceLock<tokio::sync::Mutex<Option<Instant>>> = OnceLock::new();
    SLOT.get_or_init(|| tokio::sync::Mutex::new(None))
}

/// Parses a response: an error status becomes Http with the body.
async fn read(response: reqwest::Response) -> DlResult<(u16, Value)> {
    let status = response.status().as_u16();
    let text = response.text().await?;
    let body: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    Ok((status, body))
}

impl TorBox {
    pub fn new(token: &str) -> TorBox {
        TorBox {
            token: token.to_string(),
            // a test's token is the address of its server
            base: match token {
                url if cfg!(test) && url.starts_with("http://") => url.to_string(),
                _ => base(),
            },
        }
    }

    fn request(&self, method: reqwest::Method, url: &str) -> reqwest::RequestBuilder {
        http()
            .request(method, url)
            .bearer_auth(&self.token)
            .header("User-Agent", agent())
    }

    async fn get_json(
        &self,
        path_and_query: &str,
        signal: Option<&CancellationToken>,
    ) -> DlResult<Value> {
        guarded(signal, async {
            let (status, body) = read(
                self.request(
                    reqwest::Method::GET,
                    &format!("{}{path_and_query}", self.base),
                )
                .send()
                .await?,
            )
            .await?;
            if status >= 400 {
                return Err(DlError::Http {
                    status,
                    body: Some(body),
                });
            }
            Ok(body)
        })
        .await
    }

    /// createtorrent, with `add_only_if_cached` for the file picker.
    async fn add_magnet(&self, magnet: &str, cached_only: bool) -> DlResult<Value> {
        let mut fields = vec![("magnet", magnet), ("allow_zip", "false")];
        if cached_only {
            fields.push(("add_only_if_cached", "true"));
        }
        let (content_type, body) = multipart(&fields);
        let (status, data) = read(
            self.request(
                reqwest::Method::POST,
                &format!("{}/torrents/createtorrent", self.base),
            )
            .header("Content-Type", content_type)
            .body(body)
            .send()
            .await?,
        )
        .await?;
        if data.get("success").and_then(Value::as_bool) != Some(true) || status >= 400 {
            let detail = data
                .get("detail")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let error = data
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let reason = format!("{error} {detail}").to_lowercase();
            let not_cached = reason.contains("uncached")
                || ["not cached", "not_cached", "not-cached", "notcached"]
                    .iter()
                    .any(|p| reason.contains(p));
            return Err(DlError::msg(if cached_only && not_cached {
                key::NOT_CACHED_ON_TORBOX.to_string()
            } else if !detail.is_empty() {
                detail.to_string()
            } else {
                key::TORRENT_FILES_UNAVAILABLE.to_string()
            }));
        }
        Ok(data.get("data").cloned().unwrap_or(Value::Null))
    }

    pub async fn torrent_info(&self, id: i64) -> DlResult<Option<TorBoxTorrent>> {
        let body = self
            .get_json(&format!("/torrents/mylist?id={id}&bypass_cache=true"), None)
            .await?;
        let data = body.get("data").cloned().unwrap_or(Value::Null);
        let pick = |v: Value| serde_json::from_value::<TorBoxTorrent>(v).ok();
        Ok(match data {
            Value::Array(items) => items
                .into_iter()
                .filter_map(pick)
                .find(|t| t.id.map(|x| x as i64) == Some(id)),
            Value::Null => None,
            other => pick(other).filter(|t| t.id.map(|x| x as i64) == Some(id)),
        })
    }

    /// A direct link to one file of the torrent or web download.
    pub async fn request_link(
        &self,
        kind: Kind,
        id: i64,
        file_id: i64,
        signal: Option<&CancellationToken>,
    ) -> DlResult<String> {
        {
            let mut last = guarded(signal, async { Ok(link_slot().lock().await) }).await?;
            check(signal)?;
            if let Some(previous) = *last {
                let wait =
                    (previous + LINK_REQUEST_INTERVAL).saturating_duration_since(Instant::now());
                if !wait.is_zero() {
                    sleep(wait.as_millis() as u64, signal).await?;
                }
            }
            check(signal)?;
            *last = Some(Instant::now());
        }
        let query = super::form(&[
            ("token", &self.token),
            (kind.id_field(), &id.to_string()),
            ("file_id", &file_id.to_string()),
            ("zip_link", "false"),
        ]);
        let body = self
            .get_json(&format!("/{}/requestdl?{query}", kind.path()), signal)
            .await?;
        let link = body
            .get("data")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty());
        match (body.get("success").and_then(Value::as_bool), link) {
            (Some(true), Some(link)) => Ok(link.to_string()),
            _ => {
                log::error!(
                    "[TorBox] requestdl did not return a link for {kind:?} {id}: {}",
                    body.get("detail")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                );
                Err(DlError::msg(key::TORBOX_LINK_UNAVAILABLE))
            }
        }
    }

    async fn my_list(&self, kind: Kind) -> DlResult<Vec<TorBoxTorrent>> {
        let mut torrents = Vec::new();
        for page in 0..MY_LIST_MAX_PAGES {
            let body = self
                .get_json(
                    &format!(
                        "/{}/mylist?bypass_cache=true&offset={}&limit={MY_LIST_PAGE_SIZE}",
                        kind.path(),
                        page * MY_LIST_PAGE_SIZE
                    ),
                    None,
                )
                .await?;
            let entries: Vec<TorBoxTorrent> = body
                .get("data")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|v| serde_json::from_value(v.clone()).ok())
                        .collect()
                })
                .unwrap_or_default();
            let count = entries.len();
            torrents.extend(entries);
            if count < MY_LIST_PAGE_SIZE {
                break;
            }
        }
        Ok(torrents)
    }

    fn is_ready(torrent: &TorBoxTorrent) -> bool {
        torrent.download_finished == Some(true) && torrent.download_present == Some(true)
    }

    async fn wait_for_ready(&self, id: i64) -> DlResult<TorBoxTorrent> {
        for attempt in 1..=READINESS_POLL_ATTEMPTS {
            let torrent = self.torrent_info(id).await?;
            if let Some(torrent) = torrent.as_ref().filter(|t| Self::is_ready(t)) {
                return Ok(torrent.clone());
            }
            log::info!(
                "[TorBox] Torrent {id} not downloadable yet (state={}, finished={:?}, present={:?}, attempt {attempt}/{READINESS_POLL_ATTEMPTS})",
                torrent
                    .as_ref()
                    .and_then(|t| t.download_state.clone())
                    .unwrap_or_else(|| "unknown".into()),
                torrent.as_ref().and_then(|t| t.download_finished),
                torrent.as_ref().and_then(|t| t.download_present),
            );
            if attempt < READINESS_POLL_ATTEMPTS {
                tokio::time::sleep(Duration::from_millis(READINESS_POLL_DELAY_MS)).await;
            }
        }
        Err(DlError::msg(key::TORBOX_TORRENT_NOT_READY))
    }

    async fn downloadable_torrent(
        &self,
        magnet: &str,
        cached_only: bool,
    ) -> DlResult<TorBoxTorrent> {
        let hash = files::info_hash(magnet).ok_or_else(|| DlError::msg(key::INVALID_MAGNET))?;
        let torrents = self.my_list(Kind::Torrent).await?;
        let matching: Vec<&TorBoxTorrent> = torrents
            .iter()
            .filter(|t| t.hash.as_deref().map(str::to_lowercase).as_deref() == Some(hash.as_str()))
            .collect();
        let found = matching
            .iter()
            .find(|t| Self::is_ready(t))
            .or(matching.first())
            .copied();
        if let Some(torrent) = found {
            if Self::is_ready(torrent) {
                return Ok(torrent.clone());
            }
            return self.wait_for_ready(torrent.id.unwrap_or(-1.0) as i64).await;
        }
        let added = self.add_magnet(magnet, cached_only).await?;
        let id = added
            .get("torrent_id")
            .and_then(Value::as_f64)
            .unwrap_or(-1.0) as i64;
        let mut ready = self.wait_for_ready(id).await?;
        if ready.name.as_deref().is_none_or(str::is_empty) {
            ready.name = added
                .get("name")
                .and_then(Value::as_str)
                .map(str::to_string);
        }
        Ok(ready)
    }

    fn account<T>(&self, f: impl FnOnce(&mut Account) -> T) -> T {
        f(accounts().entry(self.token.clone()).or_default())
    }

    /// Keeps the checks that follow from using up the links of the hour.
    fn pause_adding(&self) {
        let until = Instant::now() + NO_SLOT_WAIT;
        self.account(|account| account.full_until = Some(until));
    }

    /// createwebdownload. `false` when the account has no room for it now.
    async fn add_link(&self, link: &str) -> DlResult<bool> {
        let full = self.account(|account| account.full_until);
        if full.is_some_and(|until| Instant::now() < until) {
            return Ok(false);
        }
        let url = format!("{}/webdl/createwebdownload", self.base);
        let request = self
            .request(reqwest::Method::POST, &url)
            .timeout(ADD_LINK_TIMEOUT)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(super::form(&[("link", link)]));
        let sent = async { read(request.send().await?).await };
        let (status, body) = match sent.await {
            Ok(answer) => answer,
            Err(error) => {
                self.pause_adding();
                return Err(error);
            }
        };
        let text = |key: &str| body.get(key).and_then(Value::as_str).unwrap_or_default();
        if status < 400 && body.get("success").and_then(Value::as_bool) == Some(true) {
            let id = body.pointer("/data/webdownload_id");
            let id = super::as_i64(id).unwrap_or(-1);
            log::info!("[TorBox] Added web download {id}");
            self.account(|account| {
                account.added.insert(link.to_string(), (id, Instant::now()));
            });
            return Ok(true);
        }
        let (error, detail) = (text("error"), text("detail"));
        log::warn!("[TorBox] Could not add a web download (HTTP {status}): {error} {detail}");
        if ["ACTIVE_LIMIT", "RATE_LIMIT_EXCEEDED"].contains(&error) {
            self.pause_adding();
            return Ok(false);
        }
        if status >= 500 {
            self.pause_adding();
        }
        // TorBox writes these for the user: a plan without the feature, a
        // daily limit, a file that is gone.
        let bad_token = ["NO_AUTH", "BAD_TOKEN", "AUTH_ERROR"].contains(&error);
        if status < 500 && !bad_token && !detail.is_empty() {
            return Err(DlError::msg(detail));
        }
        if status >= 400 {
            return Err(DlError::Http {
                status,
                body: Some(body),
            });
        }
        Err(DlError::msg(key::TORBOX_WEB_DOWNLOAD_FAILED))
    }

    /// The ID that `link` got when it was added. One that TorBox doesn't list
    /// is forgotten after a while.
    fn known_id(&self, link: &str, list: &[TorBoxTorrent]) -> Option<i64> {
        self.account(|account| {
            let (id, at) = *account.added.get(link)?;
            let listed = || {
                list.iter()
                    .any(|item| item.id.map(|i| i as i64) == Some(id))
            };
            if at.elapsed() > UNLISTED_LINK_LASTS && !listed() {
                account.added.remove(link);
                return None;
            }
            Some(id)
        })
    }

    /// The web downloads of `links` in their order, once TorBox has the files
    /// of all. Links the account doesn't have are added.
    pub async fn web_downloads(&self, links: &[String]) -> DlResult<Vec<TorBoxTorrent>> {
        let _adding = ADDING.lock().await;
        let mut added = false;
        for attempt in 1..=READINESS_POLL_ATTEMPTS {
            let list = match self.my_list(Kind::Web).await {
                Ok(list) => list,
                // TorBox may take an hour with a file: a moment without an
                // answer doesn't end the wait
                Err(error)
                    if is_passing(&error)
                        && self.account(|a| links.iter().all(|l| a.added.contains_key(l))) =>
                {
                    log::warn!("[TorBox] Could not list the web downloads: {error}");
                    break;
                }
                Err(error) => return Err(error),
            };
            let mut ready = Vec::with_capacity(links.len());
            for link in links {
                let known = self.known_id(link, &list);
                let is_known =
                    |item: &TorBoxTorrent| known.is_some() && item.id.map(|id| id as i64) == known;
                let of_link: Vec<&TorBoxTorrent> = list
                    .iter()
                    .filter(|item| is_known(item) || is_of_link(item, link))
                    .collect();
                if let Some(item) = of_link.iter().find(|item| Self::is_ready(item)) {
                    ready.push((*item).clone());
                    continue;
                }
                if of_link.iter().any(|item| is_known(item) && is_lost(item)) {
                    // the next start adds it again
                    self.account(|account| account.added.remove(link));
                    return Err(DlError::msg(key::TORBOX_WEB_DOWNLOAD_FAILED));
                }
                let running = of_link.iter().find(|item| !is_lost(item));
                if let (None, Some(id)) = (known, running.and_then(|item| item.id)) {
                    self.account(|account| {
                        let entry = (id as i64, Instant::now());
                        account.added.insert(link.clone(), entry);
                    });
                }
                // one that failed before this run is tried again
                if known.is_none() && of_link.iter().all(|item| is_lost(item)) {
                    added |= self.add_link(link).await?;
                }
            }
            if ready.len() == links.len() {
                return Ok(ready);
            }
            log::info!(
                "[TorBox] {} of {} web downloads ready",
                ready.len(),
                links.len()
            );
            // What TorBox has cached is ready at once; the rest takes long, and
            // the download waits for it.
            if !added || attempt == READINESS_POLL_ATTEMPTS {
                break;
            }
            sleep(READINESS_POLL_DELAY_MS, None).await?;
        }
        Err(DlError::msg(key::TORBOX_TORRENT_NOT_READY))
    }

    /// The manifest of a ready torrent or web download.
    pub async fn download_files(&self, uri: &str, cached_only: bool) -> DlResult<TorBoxManifest> {
        if Kind::of(uri) == Kind::Web {
            let ready = self.web_downloads(&[uri.to_string()]).await?;
            let item = ready
                .first()
                .ok_or_else(|| DlError::msg(key::TORBOX_TORRENT_NOT_READY))?;
            return files::build_torbox_web_manifest(item);
        }
        let torrent = self.downloadable_torrent(uri, cached_only).await?;
        files::build_torbox_manifest(&torrent, files::display_name(uri).as_deref())
    }
}

#[cfg(test)]
mod tests;
