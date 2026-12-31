//! The scripts the user added, by URL. The user agrees to the hosts of each
//! one; an update that wants other hosts waits until the user agrees again.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Duration;

use hydra_core::hosters::downloader;
use reqwest::{Url, redirect};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{API_VERSION, Manifest, engine, list, net, user_key};
use crate::errors::{DlError, DlResult};

const SAVED: &str = "user.json";
const MOST_BYTES: usize = 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(20);
const MOST_REDIRECTS: usize = 10;
const LONGEST_NAME: usize = 40;
const LONGEST_VERSION: usize = 20;
const LONGEST_LABEL: usize = 60;
const MOST_ENTRIES: usize = 50;

/// Why a script can't be added.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddError {
    InvalidUrl,
    Unreachable,
    /// Not a hoster script, or one with mistakes
    NotAHoster,
    /// It needs a later app, or something only Hydra's own scripts get
    NotSupported,
    AlreadyAdded,
}

impl From<DlError> for AddError {
    fn from(error: DlError) -> AddError {
        log::warn!("[Hosters] Could not save a script: {}", error.message());
        AddError::Unreachable
    }
}

/// A script the user can add.
#[derive(Clone, Debug)]
pub struct Found {
    pub url: String,
    pub manifest: Manifest,
    raw: Value,
    source: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Version {
    /// What the script exports
    manifest: Value,
    sha256: String,
}

impl Version {
    fn of(found: &Found) -> Version {
        Version {
            manifest: found.raw.clone(),
            sha256: found.manifest.sha256.clone(),
        }
    }

    fn read(&self) -> Option<Manifest> {
        read_manifest(self.manifest.clone(), &self.sha256).ok()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Saved {
    url: String,
    #[serde(flatten)]
    version: Version,
    /// An update that wants other hosts
    #[serde(default)]
    update: Option<Version>,
    /// The hash of the update the user said no to
    #[serde(default)]
    refused: Option<String>,
}

/// A script the user added.
#[derive(Clone, Debug)]
pub struct UserScript {
    pub url: String,
    pub manifest: Manifest,
    pub update: Option<Manifest>,
}

pub struct UserScripts {
    folder: PathBuf,
    saved: Mutex<Vec<Saved>>,
}

impl UserScripts {
    pub fn open(folder: &Path) -> UserScripts {
        let folder = folder.join("user");
        let saved = std::fs::read(folder.join(SAVED))
            .ok()
            .and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or_default();
        UserScripts {
            folder,
            saved: Mutex::new(saved),
        }
    }

    fn saved(&self) -> std::sync::MutexGuard<'_, Vec<Saved>> {
        self.saved.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn all(&self) -> Vec<UserScript> {
        self.saved()
            .iter()
            .filter_map(|saved| {
                Some(UserScript {
                    url: saved.url.clone(),
                    manifest: saved.version.read()?,
                    update: saved.update.as_ref().and_then(Version::read),
                })
            })
            .collect()
    }

    pub fn source(&self, manifest: &Manifest) -> Option<String> {
        let source = std::fs::read(self.script_path(&manifest.sha256)).ok()?;
        if list::hash(&source) != manifest.sha256 {
            log::warn!("[Hosters] The saved script of {} changed", manifest.id);
            return None;
        }
        String::from_utf8(source).ok()
    }

    fn script_path(&self, sha256: &str) -> PathBuf {
        self.folder.join(format!("{sha256}.js"))
    }

    /// Changes the saved list, on disk first. `script` is what the change
    /// needs on disk; an error of `change` changes nothing.
    fn change<E: From<DlError>>(
        &self,
        script: Option<&Found>,
        change: impl FnOnce(&mut Vec<Saved>) -> Result<(), E>,
    ) -> Result<(), E> {
        let mut saved = self.saved();
        let mut next = saved.clone();
        change(&mut next)?;
        // Under the lock, so that no other change removes it as unused.
        if let Some(found) = script {
            let path = self.script_path(&found.manifest.sha256);
            list::write(&path, found.source.as_bytes())?;
        }
        let text = serde_json::to_vec_pretty(&next).map_err(|e| DlError::msg(e.to_string()))?;
        list::write(&self.folder.join(SAVED), &text)?;
        *saved = next;
        self.remove_unused(&saved);
        Ok(())
    }

    fn remove_unused(&self, saved: &[Saved]) {
        let used: Vec<PathBuf> = saved
            .iter()
            .flat_map(|s| std::iter::once(&s.version).chain(&s.update))
            .map(|version| self.script_path(&version.sha256))
            .collect();
        let files = std::fs::read_dir(&self.folder).into_iter().flatten();
        for path in files.flatten().map(|entry| entry.path()) {
            if path.extension().is_some_and(|e| e == "js") && !used.contains(&path) {
                let _ = std::fs::remove_file(path);
            }
        }
    }

    /// Reads the script at `url` without adding it.
    pub async fn find(&self, url: &str) -> Result<Found, AddError> {
        let url = parse_url(url).ok_or(AddError::InvalidUrl)?;
        if self.saved().iter().any(|saved| saved.url == url.as_str()) {
            return Err(AddError::AlreadyAdded);
        }
        let found = load(url.as_str()).await?;
        refuse_same_id(&self.saved(), &found)?;
        Ok(found)
    }

    /// Adds exactly what [`UserScripts::find`] showed.
    pub fn add(&self, found: &Found) -> Result<(), AddError> {
        self.change(Some(found), |saved| {
            refuse_same_id(saved, found)?;
            saved.push(Saved {
                url: found.url.clone(),
                version: Version::of(found),
                update: None,
                refused: None,
            });
            Ok(())
        })
    }

    pub fn remove(&self, id: &str) -> DlResult<()> {
        self.change(None, |saved| {
            saved.retain(|saved| id_of(&saved.version) != id);
            Ok(())
        })
    }

    /// Takes the waiting update, or keeps the version in use. The answer only
    /// counts for the `reviewed` update.
    pub fn answer_update(&self, id: &str, reviewed: &Manifest, accept: bool) -> DlResult<()> {
        self.change(None, |saved| {
            let saved = saved.iter_mut().find(|s| id_of(&s.version) == id);
            let waiting = saved.and_then(|s| {
                let update = s.update.take_if(|u| u.sha256 == reviewed.sha256)?;
                Some((s, update))
            });
            let Some((saved, update)) = waiting else {
                return Err(DlError::msg("The update changed since the user saw it"));
            };
            match accept {
                true => saved.version = update,
                false => saved.refused = Some(update.sha256),
            }
            Ok(())
        })
    }

    /// Looks for a new version of every script. An error of one doesn't stop
    /// the others.
    pub async fn refresh(&self) -> DlResult<()> {
        let mut result = Ok(());
        for script in self.all() {
            if let Err(error) = self.update(&script).await {
                log::warn!("[Hosters] Could not update {}: {error:?}", script.url);
                result = Err(DlError::msg(format!("Could not update {}", script.url)));
            }
        }
        result
    }

    async fn update(&self, script: &UserScript) -> Result<(), AddError> {
        let found = load(&script.url).await?;
        let sha256 = &found.manifest.sha256;
        if *sha256 == script.manifest.sha256 {
            // The author took an update back.
            if script.update.is_some() {
                return self.change(None, |saved| {
                    for saved in saved.iter_mut().filter(|s| s.url == script.url) {
                        saved.update = None;
                    }
                    Ok(())
                });
            }
            return Ok(());
        }
        // Its id is the name of its settings and storage.
        if found.manifest.id != script.manifest.id {
            return Err(AddError::NotAHoster);
        }
        let known = |s: &&Saved| {
            s.url == script.url
                && (s.refused.as_ref() == Some(sha256)
                    || s.update.as_ref().is_some_and(|u| u.sha256 == *sha256))
        };
        if self.saved().iter().find(known).is_some() {
            return Ok(());
        }
        self.change(Some(&found), |saved| {
            let same =
                |s: &&mut Saved| s.url == script.url && id_of(&s.version) == found.manifest.id;
            let Some(saved) = saved.iter_mut().find(same) else {
                return Ok(());
            };
            // The user may have taken another version since the download began.
            let current = saved.version.read().ok_or(AddError::NotAHoster)?;
            match new_hosts(&current, &found.manifest).is_empty() {
                true => {
                    saved.version = Version::of(&found);
                    saved.update = None;
                }
                false => saved.update = Some(Version::of(&found)),
            }
            Ok(())
        })
    }
}

/// Also refuses another id with the same number, which links and downloads
/// name the script by.
fn refuse_same_id(saved: &[Saved], found: &Found) -> Result<(), AddError> {
    let number = |id: &str| downloader(&user_key(id));
    let new = number(&found.manifest.id);
    match saved.iter().any(|s| number(id_of(&s.version)) == new) {
        true => Err(AddError::AlreadyAdded),
        false => Ok(()),
    }
}

fn id_of(version: &Version) -> &str {
    version
        .manifest
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or_default()
}

/// The hosts of `update` that `current` can't reach.
pub fn new_hosts(current: &Manifest, update: &Manifest) -> Vec<String> {
    let known = current.reach();
    update
        .reach()
        .into_iter()
        .filter(|host| !known.contains(host) && !net::covers(&known, host))
        .collect()
}

fn parse_url(url: &str) -> Option<Url> {
    Url::parse(url.trim()).ok().filter(is_script_url)
}

fn is_script_url(url: &Url) -> bool {
    let host = url.host_str().unwrap_or_default();
    let local = cfg!(test) && host == "127.0.0.1";
    (url.scheme() == "https" && host.contains('.')) || local
}

/// A client whose redirects follow the same rules as the URL the user enters.
fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        crate::hosters::client_builder()
            .redirect(redirect::Policy::custom(|attempt| {
                if attempt.previous().len() > MOST_REDIRECTS {
                    return attempt.error("Too many redirects");
                }
                match is_script_url(attempt.url()) {
                    true => attempt.follow(),
                    false => attempt.error("The script redirects to an address without HTTPS"),
                }
            }))
            .build()
            .expect("hoster script HTTP client")
    })
}

async fn load(url: &str) -> Result<Found, AddError> {
    let response = async {
        let response = client()
            .get(url)
            .timeout(TIMEOUT)
            .send()
            .await?
            .error_for_status()?;
        net::read_body(response, MOST_BYTES).await
    };
    let source = response.await.map_err(|error: DlError| {
        log::warn!("[Hosters] Could not load {url}: {}", error.message());
        AddError::Unreachable
    })?;
    let sha256 = list::hash(&source);
    let source = String::from_utf8(source).map_err(|_| AddError::NotAHoster)?;
    let raw = engine::manifest(source.clone()).await.map_err(|failure| {
        log::warn!("[Hosters] {url} isn't a hoster: {}", failure.message);
        AddError::NotAHoster
    })?;
    Ok(Found {
        url: url.to_string(),
        manifest: read_manifest(raw.clone(), &sha256)?,
        raw,
        source,
    })
}

/// A manifest as the script exports it, checked like Hydra's build checks its
/// own.
fn read_manifest(mut raw: Value, sha256: &str) -> Result<Manifest, AddError> {
    let object = raw.as_object_mut().ok_or(AddError::NotAHoster)?;
    object.insert("file".into(), "".into());
    object.insert("sha256".into(), sha256.into());
    // An icon is a file next to Hydra's list.
    object.remove("icon");
    let mut manifest: Manifest = serde_json::from_value(raw).map_err(|_| AddError::NotAHoster)?;
    if manifest.api_version != API_VERSION || !manifest.permissions.is_empty() {
        return Err(AddError::NotSupported);
    }
    // First, as the rest works through every entry.
    let sizes = [
        manifest.matches.len(),
        manifest.hosts.len(),
        manifest.download_hosts.len(),
        manifest.settings.len(),
    ];
    if sizes.iter().any(|size| *size > MOST_ENTRIES) {
        return Err(AddError::NotAHoster);
    }
    manifest.from_user = true;
    manifest.name = clean(&manifest.name, LONGEST_NAME);
    manifest.version = clean(&manifest.version, LONGEST_VERSION);
    for setting in manifest.settings.values_mut() {
        setting.label = clean(&setting.label, LONGEST_LABEL);
    }
    let valid = list::is_id(&manifest.id)
        && !manifest.name.is_empty()
        && !manifest.matches.is_empty()
        && manifest.links().len() == manifest.matches.len()
        && !manifest.hosts.is_empty()
        && manifest.reach().iter().all(|host| is_host(host));
    valid.then_some(manifest).ok_or(AddError::NotAHoster)
}

fn clean(text: &str, longest: usize) -> String {
    let text: String = text.chars().filter(|c| !c.is_control()).collect();
    text.trim().chars().take(longest).collect()
}

/// `example.com`, `*.example.com` or `*`.
fn is_host(host: &str) -> bool {
    let name = host.strip_prefix("*.").unwrap_or(host);
    let label = |label: &str| {
        !label.is_empty()
            && label
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    host == "*" || (name.contains('.') && name.split('.').all(label))
}
