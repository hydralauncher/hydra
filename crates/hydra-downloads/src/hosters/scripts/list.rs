//! The signed list of hoster scripts, and the scripts, from the site and on
//! disk.
//!
//! The site signs index.json and the list has each script's hash, so nothing
//! else runs, not even after a change on disk. A list replaces the one before
//! it only with all its scripts, and only when it is as new.

use std::path::{Path, PathBuf};
use std::sync::{OnceLock, PoisonError, RwLock};
use std::time::Duration;

use data_encoding::{BASE64, HEXLOWER};
use ring::signature::{ED25519, UnparsedPublicKey};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::{API_VERSION, Manifest};
use crate::errors::{DlError, DlResult};

const INDEX_URL: &str = "https://hosters.hydra-images.net/hosters/index.json";
/// The keys that may sign the list, as base64. hydra-hosters' deployment has
/// the private one. To replace it, ship the new key next to the old one first.
const PUBLIC_KEYS: &[&str] = &["J8c5mgWDg7FxMl9uU0hWgQDvQD6g/ek5hQQUcm6TtJo="];
const SIGNATURE_HEADER: &str = "x-hydra-signature";
/// The signature, a line break and the list.
const SAVED_LIST: &str = "index.signed";
const TIMEOUT: Duration = Duration::from_secs(20);
const MOST_BYTES: usize = 2 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Index {
    api_version: u32,
    published_at: String,
    hosters: Vec<Value>,
}

struct Published {
    /// Milliseconds since 1970
    at: i64,
    manifests: Vec<Manifest>,
}

pub struct List {
    folder: PathBuf,
    url: String,
    keys: Vec<Vec<u8>>,
    current: RwLock<Option<Published>>,
}

impl List {
    pub fn open(folder: PathBuf) -> List {
        let mut url = INDEX_URL.to_string();
        let mut keys: Vec<String> = PUBLIC_KEYS.iter().map(ToString::to_string).collect();
        // To test a list that isn't published.
        if cfg!(debug_assertions) {
            if let Ok(other) = std::env::var("HYDRA_HOSTERS_URL") {
                url = other;
            }
            keys.extend(std::env::var("HYDRA_HOSTERS_PUBLIC_KEY"));
        }
        let keys = keys
            .iter()
            .filter_map(|key| BASE64.decode(key.as_bytes()).ok())
            .collect();
        List::with(folder, url, keys)
    }

    pub(super) fn with(folder: PathBuf, url: String, keys: Vec<Vec<u8>>) -> List {
        let list = List {
            current: RwLock::default(),
            folder,
            url,
            keys,
        };
        let saved = std::fs::read(list.folder.join(SAVED_LIST)).ok();
        if let Some((signature, text)) = saved.as_deref().and_then(split_saved) {
            match list.read(signature, text) {
                Ok(published) => list.replace(published),
                Err(error) => log::warn!("[Hosters] Ignoring the saved list: {error}"),
            }
        }
        list
    }

    fn replace(&self, published: Published) {
        *self.current.write().unwrap_or_else(PoisonError::into_inner) = Some(published);
    }

    pub fn manifests(&self) -> Vec<Manifest> {
        self.current
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(|published| published.manifests.clone())
            .unwrap_or_default()
    }

    /// The script, when it still matches its hash.
    pub fn source(&self, manifest: &Manifest) -> Option<String> {
        let source = std::fs::read(self.script_path(manifest)).ok()?;
        if hash(&source) != manifest.sha256 {
            let id = &manifest.id;
            log::warn!("[Hosters] The saved script {id} doesn't match its hash");
            return None;
        }
        String::from_utf8(source).ok()
    }

    /// The saved icon file.
    pub fn icon(&self, manifest: &Manifest) -> Option<PathBuf> {
        let path = self.icon_path(manifest)?;
        path.is_file().then_some(path)
    }

    fn icon_path(&self, manifest: &Manifest) -> Option<PathBuf> {
        let icon = manifest.icon.as_ref()?;
        is_hash(&icon.sha256).then(|| self.folder.join(format!("{}.png", icon.sha256)))
    }

    fn script_path(&self, manifest: &Manifest) -> PathBuf {
        self.folder.join(format!("{}.js", manifest.sha256))
    }

    fn read(&self, signature: &str, text: &[u8]) -> DlResult<Published> {
        let signature = BASE64.decode(signature.as_bytes()).unwrap_or_default();
        let signed = self.keys.iter().any(|key| {
            UnparsedPublicKey::new(&ED25519, key)
                .verify(text, &signature)
                .is_ok()
        });
        if !signed {
            return Err(DlError::msg("The list has no valid signature"));
        }
        let index: Index = serde_json::from_slice(text)
            .map_err(|error| DlError::msg(format!("Can't read the list: {error}")))?;
        if index.api_version != API_VERSION {
            return Err(DlError::msg("The list is for another version of the app"));
        }
        Ok(Published {
            at: hydra_core::library::parse_iso_millis(&index.published_at)
                .ok_or_else(|| DlError::msg("The list has no date"))?,
            // A script for a later app doesn't take the others with it.
            manifests: index
                .hosters
                .into_iter()
                .filter_map(|entry| serde_json::from_value::<Manifest>(entry).ok())
                .filter(|m| m.api_version == API_VERSION && is_id(&m.id) && is_hash(&m.sha256))
                .collect(),
        })
    }

    /// Gets the site's list and the scripts that are new in it.
    pub async fn refresh(&self) -> DlResult<()> {
        if self.keys.is_empty() {
            return Ok(());
        }
        let (signature, text) = get(&self.url).await?;
        let signature = signature.ok_or_else(|| DlError::msg("The list has no signature"))?;
        let published = self.read(&signature, &text)?;
        let current = self
            .current
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(|current| current.at);
        if current.is_some_and(|current| published.at < current) {
            return Err(DlError::msg("The site's list is older than the saved one"));
        }

        for manifest in &published.manifests {
            self.refresh_icon(manifest).await;
            let path = self.script_path(manifest);
            if tokio::fs::read(&path)
                .await
                .is_ok_and(|source| hash(&source) == manifest.sha256)
            {
                continue;
            }
            let source = self.file(&manifest.file, &manifest.sha256).await?;
            write(&path, &source)?;
            log::info!("[Hosters] Downloaded {} {}", manifest.id, manifest.version);
        }
        let saved = [signature.as_bytes(), b"\n", &text].concat();
        write(&self.folder.join(SAVED_LIST), &saved)?;
        self.remove_unused(&published);
        self.replace(published);
        Ok(())
    }

    /// A file next to the list, when it matches its hash.
    async fn file(&self, name: &str, sha256: &str) -> DlResult<Vec<u8>> {
        let url = reqwest::Url::parse(&self.url)
            .and_then(|base| base.join(name))
            .map_err(|error| DlError::msg(error.to_string()))?;
        let (_, content) = get(url.as_str()).await?;
        if hash(&content) != sha256 {
            return Err(DlError::msg(format!("{name} doesn't match its hash")));
        }
        Ok(content)
    }

    /// The scripts work without their icons, so a failure is only logged.
    async fn refresh_icon(&self, manifest: &Manifest) {
        let (Some(icon), Some(path)) = (&manifest.icon, self.icon_path(manifest)) else {
            return;
        };
        if path.is_file() {
            return;
        }
        let saved = match self.file(&icon.file, &icon.sha256).await {
            Ok(content) => write(&path, &content),
            Err(error) => Err(error),
        };
        if let Err(error) = saved {
            log::warn!("[Hosters] No icon for {}: {error}", manifest.id);
        }
    }

    fn remove_unused(&self, published: &Published) {
        let used = |path: &Path| {
            published.manifests.iter().any(|manifest| {
                self.script_path(manifest) == path
                    || self.icon_path(manifest).as_deref() == Some(path)
            })
        };
        for entry in std::fs::read_dir(&self.folder)
            .into_iter()
            .flatten()
            .flatten()
        {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "js" || e == "png") && !used(&path) {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

fn split_saved(saved: &[u8]) -> Option<(&str, &[u8])> {
    let end = saved.iter().position(|byte| *byte == b'\n')?;
    Some((std::str::from_utf8(&saved[..end]).ok()?, &saved[end + 1..]))
}

pub(super) fn is_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn is_hash(text: &str) -> bool {
    HEXLOWER
        .decode(text.as_bytes())
        .is_ok_and(|bytes| bytes.len() == 32)
}

pub(super) fn hash(bytes: &[u8]) -> String {
    HEXLOWER.encode(&Sha256::digest(bytes))
}

/// Its redirects can't lead to this computer or its network.
fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        crate::public_hosts::client_builder()
            .user_agent(crate::user_agent::browser())
            .connect_timeout(TIMEOUT)
            .build()
            .expect("hoster list HTTP client")
    })
}

/// The signature header and the body.
async fn get(url: &str) -> DlResult<(Option<String>, Vec<u8>)> {
    let response = client()
        .get(url)
        .timeout(TIMEOUT)
        .send()
        .await?
        .error_for_status()?;
    let signature = response
        .headers()
        .get(SIGNATURE_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    Ok((
        signature,
        super::net::read_body(response, MOST_BYTES).await?,
    ))
}

/// Replaces a file in one step.
pub(super) fn write(path: &Path, content: &[u8]) -> DlResult<()> {
    let failed = |error: std::io::Error| DlError::msg(format!("{}: {error}", path.display()));
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    let partial = path.with_extension("tmp");
    std::fs::write(&partial, content).map_err(failed)?;
    std::fs::rename(&partial, path).map_err(failed)
}
