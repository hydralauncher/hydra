//! Per-game save rules from the Hydra API (`GET /games/:shop/:objectId/save-rules`).
//!
//! Each game's document is cached on disk under `cloud-save-rules/<shop>/<objectId>.json`
//! and refreshed with `If-None-Match` once a day. A failed refresh keeps the cached
//! copy, of any age. With no cached copy, the caller falls back to the legacy
//! whole-catalogue YAML manifest.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex as StdMutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hydra_core::api::{ApiError, Conditional, Options};
use serde::{Deserialize, Serialize};
use tokio::fs;
use tokio::sync::Mutex;

use super::types::{ManifestFileRule, ManifestGameEntry, ManifestRuleCondition, SaveRuleHints};

const DOCUMENT_FORMAT_VERSION: u32 = 1;
const CACHE_FORMAT_VERSION: u32 = 1;
const CACHE_DIRECTORY: &str = "cloud-save-rules";
const CACHE_TTL_MS: i64 = 24 * 60 * 60 * 1000;
/// After a failed or refused request, callers in the next minutes reuse the
/// outcome instead of waiting on the API again (a restore asks several times).
const FAILURE_BACKOFF_MS: i64 = 5 * 60 * 1000;
const NOT_FOUND_BACKOFF_MS: i64 = 60 * 60 * 1000;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_RULES: usize = 4096;
const MAX_PATH_LENGTH: usize = 1024;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct DocumentFile {
    path: String,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    when: Vec<ManifestRuleCondition>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct SaveRulesDocument {
    format_version: u32,
    shop: String,
    object_id: String,
    revision: String,
    #[serde(default)]
    install_dirs: Vec<String>,
    #[serde(default)]
    executables: Vec<String>,
    files: Vec<DocumentFile>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct CachedDocument {
    version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    api_base: Option<String>,
    fetched_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    etag: Option<String>,
    document: SaveRulesDocument,
}

/// The game's rules from the endpoint, as the YAML manifest's entry shape.
pub struct RemoteSaveRules {
    pub entry: ManifestGameEntry,
    pub hints: SaveRuleHints,
}

#[derive(Default)]
struct KeyState {
    cached: Option<CachedDocument>,
    disk_read: bool,
    /// Until when a failed or refused request is not retried.
    retry_after: i64,
}

type KeyStates = StdMutex<HashMap<PathBuf, Arc<Mutex<KeyState>>>>;

static STATES: OnceLock<KeyStates> = OnceLock::new();

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

fn state_for(key: PathBuf) -> Arc<Mutex<KeyState>> {
    let states = STATES.get_or_init(|| StdMutex::new(HashMap::new()));
    let mut states = states.lock().unwrap_or_else(|error| error.into_inner());
    states.entry(key).or_default().clone()
}

/// Shop and object id as one folder and file name; None when either could
/// leave the cache folder.
fn cache_path(user_data_path: &Path, shop: &str, object_id: &str) -> Option<PathBuf> {
    let safe = |value: &str| {
        !value.is_empty()
            && value.len() <= 64
            && value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    };
    (safe(shop) && safe(object_id)).then(|| {
        user_data_path
            .join(CACHE_DIRECTORY)
            .join(shop.to_ascii_lowercase())
            .join(format!("{object_id}.json"))
    })
}

fn valid_document(document: &SaveRulesDocument, shop: &str, object_id: &str) -> bool {
    document.format_version == DOCUMENT_FORMAT_VERSION
        && document.shop.eq_ignore_ascii_case(shop)
        && document.object_id == object_id
        && document.files.len() <= MAX_RULES
        && document
            .files
            .iter()
            .all(|file| !file.path.trim().is_empty() && file.path.len() <= MAX_PATH_LENGTH)
}

fn to_remote_rules(document: &SaveRulesDocument) -> RemoteSaveRules {
    let mut seen = std::collections::HashSet::new();
    let files = document
        .files
        .iter()
        .filter(|file| seen.insert(file.path.clone()))
        .map(|file| ManifestFileRule {
            raw_path: file.path.clone(),
            tags: file.tags.clone(),
            // The YAML indexer drops conditions that name neither an OS nor a store.
            when: file
                .when
                .iter()
                .filter(|condition| condition.os.is_some() || condition.store.is_some())
                .cloned()
                .collect(),
        })
        .collect();
    RemoteSaveRules {
        entry: ManifestGameEntry {
            manifest_key: document.object_id.clone(),
            files,
        },
        hints: SaveRuleHints {
            install_dirs: document
                .install_dirs
                .iter()
                .map(|name| name.trim().to_string())
                .filter(|name| !name.is_empty())
                .collect(),
            executables: document
                .executables
                .iter()
                .map(|name| name.trim().replace('\\', "/").to_ascii_lowercase())
                .filter(|name| !name.is_empty())
                .collect(),
        },
    }
}

async fn read_cache(path: &Path) -> Option<CachedDocument> {
    let content = fs::read(path).await.ok()?;
    let cached: CachedDocument = serde_json::from_slice(&content).ok()?;
    (cached.version == CACHE_FORMAT_VERSION).then_some(cached)
}

async fn write_cache(path: &Path, cached: &CachedDocument) {
    let Some(parent) = path.parent() else {
        return;
    };
    let Ok(content) = serde_json::to_vec(cached) else {
        return;
    };
    if fs::create_dir_all(parent).await.is_err() {
        return;
    }
    let temp_path = path.with_extension(format!("{}.{}.tmp", std::process::id(), now_ms()));
    if fs::write(&temp_path, content).await.is_ok() {
        if fs::rename(&temp_path, path).await.is_err() {
            let _ = fs::remove_file(&temp_path).await;
        }
    } else {
        let _ = fs::remove_file(&temp_path).await;
    }
}

enum Fetch {
    NotModified,
    Fresh(SaveRulesDocument, Option<String>),
    /// The API has no rules for this game (404) or does not serve the route.
    NotFound,
    Failed(String),
}

async fn fetch(shop: &str, object_id: &str, etag: Option<String>) -> (Fetch, Option<String>) {
    let Some(ctx) = crate::ctx::try_ctx() else {
        return (Fetch::Failed("no app context".into()), None);
    };
    let shop = shop.to_ascii_lowercase();
    let object_id = object_id.to_string();
    let joined = tokio::task::spawn_blocking(move || {
        let api_base = ctx.api.auth_context().map(|auth| auth.environment);
        let path = format!(
            "/games/{}/{}/save-rules",
            hydra_core::api::axios_encode(&shop),
            hydra_core::api::axios_encode(&object_id)
        );
        let result = ctx.api.get_conditional(
            &path,
            &[],
            etag.as_deref(),
            Options {
                needs_auth: true,
                timeout: Some(REQUEST_TIMEOUT),
            },
        );
        let outcome = match result {
            Ok(Conditional::NotModified) => Fetch::NotModified,
            Ok(Conditional::Fresh { body, etag }) => {
                match serde_json::from_value::<SaveRulesDocument>(body) {
                    Ok(document) if valid_document(&document, &shop, &object_id) => {
                        Fetch::Fresh(document, etag)
                    }
                    Ok(_) => Fetch::Failed("save rules document does not match the game".into()),
                    Err(error) => Fetch::Failed(format!("invalid save rules document: {error}")),
                }
            }
            Err(ApiError::Status { status: 404, .. }) => Fetch::NotFound,
            Err(error) => Fetch::Failed(error.to_string()),
        };
        (outcome, api_base)
    })
    .await;
    joined.unwrap_or_else(|error| (Fetch::Failed(error.to_string()), None))
}

fn signed_in() -> bool {
    crate::ctx::try_ctx().is_some_and(|ctx| ctx.api.is_logged_in())
}

fn current_api_base() -> Option<String> {
    crate::ctx::try_ctx().and_then(|ctx| ctx.api.auth_context().map(|auth| auth.environment))
}

/// The game's rules from the endpoint or its cached copy. None means the
/// caller uses the legacy YAML manifest: a shop the endpoint does not serve,
/// no app context, or no cached copy while the API can't be reached (signed
/// out, offline, an API without the route).
pub async fn load_remote_rules(
    user_data_path: &Path,
    shop: &str,
    object_id: &str,
) -> Option<RemoteSaveRules> {
    if !shop.eq_ignore_ascii_case("steam") {
        return None;
    }
    let path = cache_path(user_data_path, shop, object_id)?;
    let state = state_for(path.clone());
    let mut state = state.lock().await;

    if !state.disk_read {
        state.disk_read = true;
        if state.cached.is_none() {
            state.cached = read_cache(&path)
                .await
                .filter(|cached| valid_document(&cached.document, shop, object_id));
        }
    }

    let now = now_ms();
    // A copy fetched from another API (staging vs production) is refetched.
    let api_base = current_api_base();
    let same_api = |cached: &CachedDocument| match (&cached.api_base, &api_base) {
        (Some(cached_base), Some(current)) => cached_base == current,
        _ => true,
    };
    if let Some(cached) = state.cached.as_ref() {
        if same_api(cached) && cached.fetched_at + CACHE_TTL_MS > now {
            return Some(to_remote_rules(&cached.document));
        }
    }
    if !signed_in() || state.retry_after > now {
        return state
            .cached
            .as_ref()
            .map(|cached| to_remote_rules(&cached.document));
    }

    let etag = state
        .cached
        .as_ref()
        .filter(|cached| same_api(cached))
        .and_then(|cached| cached.etag.clone());
    let (outcome, fetched_from) = fetch(shop, object_id, etag).await;
    match outcome {
        Fetch::NotModified => {
            if let Some(cached) = state.cached.as_mut() {
                cached.fetched_at = now_ms();
                if fetched_from.is_some() {
                    cached.api_base = fetched_from;
                }
                let cached = cached.clone();
                write_cache(&path, &cached).await;
            }
        }
        Fetch::Fresh(document, etag) => {
            let cached = CachedDocument {
                version: CACHE_FORMAT_VERSION,
                api_base: fetched_from,
                fetched_at: now_ms(),
                etag: etag.or_else(|| Some(format!("\"{}\"", document.revision))),
                document,
            };
            write_cache(&path, &cached).await;
            state.cached = Some(cached);
        }
        Fetch::NotFound => {
            log::info!(
                "[Cloud Save] The save rules endpoint has no rules for {shop}:{object_id}; using the cached or legacy manifest"
            );
            state.retry_after = now + NOT_FOUND_BACKOFF_MS;
        }
        Fetch::Failed(reason) => {
            log::warn!(
                "[Cloud Save] Save rules request for {shop}:{object_id} failed ({reason}); using the cached or legacy manifest"
            );
            state.retry_after = now + FAILURE_BACKOFF_MS;
        }
    }

    state
        .cached
        .as_ref()
        .map(|cached| to_remote_rules(&cached.document))
}
