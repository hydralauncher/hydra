use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use serde::de::{Deserializer, MapAccess, Visitor};
use serde::Deserialize;
use serde_json::value::RawValue;
use tokio::fs;
use tokio::sync::Mutex;

use super::indexer::{build_manifest_index, BuiltManifestIndex};
use super::lookup::{find_manifest_entry, EntrySpan, ManifestLookupIndex};
use super::types::ManifestGameEntry;
use crate::constants::MANIFEST_INDEX_VERSION;

const MANIFEST_CACHE_TTL_MS: i64 = 24 * 60 * 60 * 1000;
const MANIFEST_HTTP_TIMEOUT_SECS: u64 = 30;
const RAW_MANIFEST_FILE_NAME: &str = "cloud-save-manifest.yaml";
const INDEX_FILE_NAME: &str = "cloud-save-manifest-index.json";

type ManifestCache = Arc<Mutex<Option<ManifestIndex>>>;
type ManifestCaches = Mutex<HashMap<PathBuf, ManifestCache>>;

#[derive(Debug, PartialEq)]
struct FileStamp {
    length: u64,
    modified: SystemTime,
}

impl FileStamp {
    fn of(file: &std::fs::File) -> std::io::Result<Self> {
        let metadata = file.metadata()?;
        Ok(Self {
            length: metadata.len(),
            modified: metadata.modified()?,
        })
    }
}

enum IndexContent {
    File(PathBuf, FileStamp),
    Memory(Vec<u8>),
}

impl IndexContent {
    fn read(&self, span: EntrySpan) -> Option<ManifestGameEntry> {
        let length = span.length as usize;
        match self {
            Self::File(path, stamp) => {
                let mut file = std::fs::File::open(path).ok()?;
                if FileStamp::of(&file).ok()? != *stamp {
                    return None;
                }
                file.seek(SeekFrom::Start(span.offset)).ok()?;
                let mut bytes = vec![0; length];
                file.read_exact(&mut bytes).ok()?;
                serde_json::from_slice(&bytes).ok()
            }
            Self::Memory(content) => {
                let start = span.offset as usize;
                serde_json::from_slice(content.get(start..start + length)?).ok()
            }
        }
    }
}

struct ManifestIndex {
    fetched_at: i64,
    source_url: String,
    lookup: ManifestLookupIndex,
    content: IndexContent,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct IndexDocument<'a> {
    version: u8,
    fetched_at: i64,
    source_url: String,
    #[serde(borrow)]
    games: IndexedGames<'a>,
}

struct IndexedGames<'a>(Vec<(String, &'a RawValue)>);

impl<'de: 'a, 'a> Deserialize<'de> for IndexedGames<'a> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct GamesVisitor;

        impl<'de> Visitor<'de> for GamesVisitor {
            type Value = Vec<(String, &'de RawValue)>;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("a map of games")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut games = Vec::new();
                while let Some(game) = map.next_entry()? {
                    games.push(game);
                }
                Ok(games)
            }
        }

        deserializer.deserialize_map(GamesVisitor).map(Self)
    }
}

static CACHE_LOCKS: OnceLock<ManifestCaches> = OnceLock::new();
static HTTP_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

fn http_client() -> &'static reqwest::Client {
    HTTP_CLIENT.get_or_init(|| {
        crate::cloud_save::http::ensure_crypto_provider();

        reqwest::Client::builder()
            .timeout(Duration::from_secs(MANIFEST_HTTP_TIMEOUT_SECS))
            .build()
            .expect("Failed to build cloud save manifest HTTP client")
    })
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

fn is_expired(fetched_at: i64, current_time: i64) -> bool {
    fetched_at + MANIFEST_CACHE_TTL_MS <= current_time
}

async fn cache_for(key: PathBuf) -> ManifestCache {
    let caches = CACHE_LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut caches = caches.lock().await;
    caches
        .entry(key)
        .or_insert_with(|| Arc::new(Mutex::new(None)))
        .clone()
}

fn raw_manifest_path(user_data_path: &Path) -> PathBuf {
    user_data_path.join(RAW_MANIFEST_FILE_NAME)
}

fn index_path(user_data_path: &Path) -> PathBuf {
    user_data_path.join(INDEX_FILE_NAME)
}

fn read_index(path: &Path) -> Option<ManifestIndex> {
    let mut file = std::fs::File::open(path).ok()?;
    let stamp = FileStamp::of(&file).ok()?;
    let mut content = Vec::with_capacity(stamp.length as usize);
    file.read_to_end(&mut content).ok()?;
    let document: IndexDocument = serde_json::from_slice(&content).ok()?;
    let games = document.games.0;
    for (_, entry) in &games {
        serde_json::from_str::<ManifestGameEntry>(entry.get()).ok()?;
    }
    if document.version != MANIFEST_INDEX_VERSION {
        return None;
    }
    let start = content.as_ptr() as usize;
    let lookup = ManifestLookupIndex::new(games.iter().map(|(key, entry)| {
        let entry = entry.get();
        let span = EntrySpan {
            offset: (entry.as_ptr() as usize - start) as u64,
            length: entry.len() as u32,
        };
        (key.as_str(), span)
    }));
    Some(ManifestIndex {
        fetched_at: document.fetched_at,
        source_url: document.source_url,
        lookup,
        content: IndexContent::File(path.to_path_buf(), stamp),
    })
}

async fn raw_manifest_fetched_at(path: &Path) -> Option<i64> {
    let modified = fs::metadata(path).await.ok()?.modified().ok()?;
    Some(
        modified
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as i64,
    )
}

async fn remove_cache_file(path: &Path) -> Result<()> {
    match fs::remove_file(path).await {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error)
            .with_context(|| format!("Failed to remove stale cache file {}", path.display())),
    }
}

async fn write_atomically(path: &Path, content: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .with_context(|| format!("Invalid manifest cache path: {}", path.display()))?;
    fs::create_dir_all(parent)
        .await
        .with_context(|| format!("Failed to create cache directory {}", parent.display()))?;
    let temp_path = path.with_extension(format!("{}.{}.tmp", std::process::id(), now_ms()));
    if let Err(error) = fs::write(&temp_path, content).await {
        return Err(error).with_context(|| {
            format!(
                "Failed to write temporary cache file {}",
                temp_path.display()
            )
        });
    }
    if let Err(error) = fs::rename(&temp_path, path).await {
        let _ = fs::remove_file(&temp_path).await;
        return Err(error).with_context(|| {
            format!(
                "Failed to replace cache file {} with {}",
                path.display(),
                temp_path.display()
            )
        });
    }
    Ok(())
}

async fn write_index(path: &Path, content: &[u8]) -> Result<FileStamp> {
    write_atomically(path, content).await?;
    let failed = || format!("Failed to read cache file {}", path.display());
    let file = fs::File::open(path).await.with_context(failed)?;
    FileStamp::of(&file.into_std().await).with_context(failed)
}

async fn build_index(
    raw_yaml: String,
    source_url: &str,
    fetched_at: i64,
) -> Result<(String, BuiltManifestIndex)> {
    let source_url = source_url.to_string();
    tokio::task::spawn_blocking(move || {
        let built = build_manifest_index(&raw_yaml, &source_url, fetched_at)?;
        Ok((raw_yaml, built))
    })
    .await?
}

async fn rebuild_index(
    raw_file: &Path,
    index_file: &Path,
    source_url: &str,
    fetched_at: i64,
) -> Option<ManifestIndex> {
    let raw_yaml = fs::read_to_string(raw_file).await.ok()?;
    let (raw_yaml, built) = build_index(raw_yaml, source_url, fetched_at).await.ok()?;
    drop(raw_yaml);
    // A valid rebuilt index remains usable in memory if refreshing disk fails.
    let content = match write_index(index_file, &built.content).await {
        Ok(stamp) => IndexContent::File(index_file.to_path_buf(), stamp),
        Err(_) => IndexContent::Memory(built.content),
    };
    Some(ManifestIndex {
        fetched_at,
        source_url: source_url.to_string(),
        lookup: built.lookup,
        content,
    })
}

async fn download_manifest(source_url: &str) -> Result<String> {
    let response = http_client()
        .get(source_url)
        .send()
        .await
        .with_context(|| format!("Failed to download cloud save manifest from {source_url}"))?
        .error_for_status()
        .with_context(|| format!("Cloud save manifest request failed for {source_url}"))?;

    response
        .text()
        .await
        .with_context(|| format!("Failed to read cloud save manifest body from {source_url}"))
}

async fn load_index(user_data_path: &Path, source_url: &str) -> Result<ManifestIndex> {
    let current_time = now_ms();
    let index_file = index_path(user_data_path);
    let raw_file = raw_manifest_path(user_data_path);
    let disk_index = {
        let index_file = index_file.clone();
        tokio::task::spawn_blocking(move || read_index(&index_file))
            .await
            .ok()
            .flatten()
            .filter(|index| index.source_url == source_url)
    };
    let disk_index = match disk_index {
        Some(index) if !is_expired(index.fetched_at, current_time) => return Ok(index),
        disk_index => disk_index,
    };
    let has_matching_disk_index = disk_index.is_some();

    let mut rebuild_from = None;
    if let Some(index) = &disk_index {
        let raw_fetched_at = raw_manifest_fetched_at(&raw_file)
            .await
            .unwrap_or(current_time);
        rebuild_from = Some(raw_fetched_at).filter(|fetched_at| *fetched_at != index.fetched_at);
    }
    if let Some(fetched_at) =
        rebuild_from.take_if(|fetched_at| !is_expired(*fetched_at, current_time))
    {
        if let Some(rebuilt) = rebuild_index(&raw_file, &index_file, source_url, fetched_at).await {
            return Ok(rebuilt);
        }
    }

    let downloaded = async {
        let raw_yaml = download_manifest(source_url).await?;
        let fetched_at = now_ms();
        let (raw_yaml, built) = build_index(raw_yaml, source_url, fetched_at).await?;
        Ok::<_, anyhow::Error>((raw_yaml, built, fetched_at))
    }
    .await;
    let (raw_yaml, built, fetched_at) = match downloaded {
        Ok(downloaded) => downloaded,
        Err(error) => {
            if let Some(fetched_at) = rebuild_from {
                if let Some(rebuilt) =
                    rebuild_index(&raw_file, &index_file, source_url, fetched_at).await
                {
                    return Ok(rebuilt);
                }
            }
            return disk_index.ok_or(error);
        }
    };

    let stored = async {
        if !has_matching_disk_index {
            remove_cache_file(&raw_file).await?;
            remove_cache_file(&index_file).await?;
        }
        write_atomically(&raw_file, raw_yaml.as_bytes()).await?;
        write_index(&index_file, &built.content).await
    }
    .await;
    match stored {
        Ok(stamp) => Ok(ManifestIndex {
            fetched_at,
            source_url: source_url.to_string(),
            lookup: built.lookup,
            content: IndexContent::File(index_file, stamp),
        }),
        Err(error) => disk_index.ok_or(error),
    }
}

pub async fn get_manifest_entry(
    user_data_path: &Path,
    source_url: &str,
    object_id: &str,
    remote_id: Option<&str>,
    title: Option<&str>,
) -> Result<Option<ManifestGameEntry>> {
    let cache = cache_for(user_data_path.to_path_buf()).await;
    let mut cached = cache.lock().await;

    if let Some(index) = cached.as_ref() {
        if index.source_url == source_url && !is_expired(index.fetched_at, now_ms()) {
            let Some(span) = find_manifest_entry(&index.lookup, object_id, remote_id, title) else {
                return Ok(None);
            };
            if let Some(entry) = index.content.read(span) {
                return Ok(Some(entry));
            }
        }
    }

    let fallback = cached.take().filter(|index| index.source_url == source_url);
    let index = load_index(user_data_path, source_url)
        .await
        .or_else(|error| fallback.ok_or(error))?;
    let index = cached.insert(index);
    let Some(span) = find_manifest_entry(&index.lookup, object_id, remote_id, title) else {
        return Ok(None);
    };
    index
        .content
        .read(span)
        .map(Some)
        .with_context(|| format!("Failed to read cloud save manifest index for {source_url}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const YAML: &str = r#"
"620":
  files:
    <base>/portal2/save:
      tags: [save]
      when:
        - os: windows
          store: steam
        - bit: 64
Pokémon "Red":
  files:
    <home>/red.sav: {}
Empty:
  files: {}
730:
  files:
    <base>/skipped: {}
"#;

    fn entry(key: &str, raw_path: &str) -> ManifestGameEntry {
        ManifestGameEntry {
            manifest_key: key.into(),
            files: vec![super::super::types::ManifestFileRule {
                raw_path: raw_path.into(),
                tags: Vec::new(),
                when: Vec::new(),
            }],
        }
    }

    #[test]
    fn a_written_index_is_read_back_one_entry_at_a_time() {
        let dir = std::env::temp_dir().join(format!("hydra-manifest-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let url = "https://example.invalid/manifest.yaml";
        let find = |id: &str, title: Option<&str>| {
            crate::block_on(get_manifest_entry(&dir, url, id, None, title)).unwrap()
        };

        let built = build_manifest_index(YAML, url, now_ms()).unwrap();
        std::fs::write(index_path(&dir), &built.content).unwrap();
        let red = entry("Pokémon \"Red\"", "<home>/red.sav");
        assert_eq!(find("x", Some("pokemon red")), Some(red.clone()));
        let portal = find("620", None).unwrap();
        assert_eq!(portal.files[0].tags, ["save"]);
        assert_eq!(portal.files[0].when.len(), 1);
        assert_eq!(find("730", None), None);
        assert_eq!(find("x", Some("Empty")), None);

        let memory = IndexContent::Memory(built.content);
        let span = find_manifest_entry(&built.lookup, "x", None, Some("Pokemon Red")).unwrap();
        assert_eq!(memory.read(span), Some(red));

        let changed = YAML.replace("red.sav", "blue.sav");
        let built = build_manifest_index(&changed, url, now_ms()).unwrap();
        std::fs::write(index_path(&dir), &built.content).unwrap();
        let blue = entry("Pokémon \"Red\"", "<home>/blue.sav");
        assert_eq!(find("x", Some("pokemon red")), Some(blue));

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_manifest_that_is_not_a_map_or_repeats_a_game_is_an_error() {
        assert!(build_manifest_index("- a", "url", 0).is_err());
        assert!(build_manifest_index("", "url", 0).is_err());
        assert!(build_manifest_index("a: {}\na: {}", "url", 0).is_err());
    }
}
