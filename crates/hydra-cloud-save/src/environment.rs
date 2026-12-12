//! The environment id that every sync anchor is keyed by. It hashes the
//! canonical save roots (home, documents, app data, the executable's folder,
//! the Wine prefix and its generation, Steam), so a sync never mixes saves
//! from two different setups. It must be computed exactly as the Electron
//! app computes it, or anchors written by one app look foreign to the other.

use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::ctx::Ctx;
use crate::paths;

pub const ENVIRONMENT_MARKER: &str = ".hydra-cloud-save-environment-id";

/// `PrefixIdentityMode`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrefixIdentityMode {
    Marker,
    LocalFallback,
    Filesystem,
    Session,
}

impl PrefixIdentityMode {
    pub fn as_str(self) -> &'static str {
        match self {
            PrefixIdentityMode::Marker => "marker",
            PrefixIdentityMode::LocalFallback => "local-fallback",
            PrefixIdentityMode::Filesystem => "filesystem",
            PrefixIdentityMode::Session => "session",
        }
    }
}

#[derive(Clone, Debug)]
pub struct PrefixGenerationOverride {
    pub generation_id: String,
    pub mode: PrefixIdentityMode,
}

fn is_uuid(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    for (i, b) in bytes.iter().enumerate() {
        match i {
            8 | 13 | 18 | 23 => {
                if *b != b'-' {
                    return false;
                }
            }
            14 => {
                if !(b'1'..=b'8').contains(b) {
                    return false;
                }
            }
            19 => {
                if !matches!(b.to_ascii_lowercase(), b'8' | b'9' | b'a' | b'b') {
                    return false;
                }
            }
            _ => {
                if !b.is_ascii_hexdigit() {
                    return false;
                }
            }
        }
    }
    true
}

fn sha256_hex(value: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(value.as_bytes());
    format!("{:x}", hasher.finalize())
}

fn read_marker(path: &Path) -> Option<String> {
    let value = std::fs::read_to_string(path).ok()?;
    let marker = value.trim();
    is_uuid(marker).then(|| marker.to_lowercase())
}

/// Writes a temp file (exclusive create, fsync) and renames it.
fn write_marker(path: &Path, marker: &str) -> bool {
    let temp = path.with_file_name(format!(
        "{}.{marker}.tmp",
        path.file_name().unwrap_or_default().to_string_lossy()
    ));
    let result = (|| -> std::io::Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        file.write_all(format!("{marker}\n").as_bytes())?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
        return false;
    }
    true
}

#[cfg(unix)]
fn file_identity(path: &Path) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(path).ok()?;
    let birth = meta
        .created()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs_f64() * 1000.0)
        .unwrap_or(0.0);
    Some(format!(
        "{}:{}:{}",
        meta.dev(),
        meta.ino(),
        js_number(birth)
    ))
}

#[cfg(not(unix))]
fn file_identity(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    let birth = meta
        .created()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs_f64() * 1000.0)
        .unwrap_or(0.0);
    Some(format!("0:0:{}", js_number(birth)))
}

/// A number the way JS prints it (`String(1.5)` is "1.5", `String(2)` is "2").
fn js_number(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

fn prefix_fingerprint(prefix: &Path) -> Option<String> {
    let prefix_identity = file_identity(prefix)?;
    let drive = file_identity(&prefix.join("drive_c")).unwrap_or_else(|| "missing".into());
    Some(format!("prefix:{prefix_identity}|drive_c:{drive}"))
}

#[derive(Clone)]
struct GenerationRecord {
    generation_id: String,
    fingerprint: Option<String>,
}

enum Pending {
    Legacy(String),
    Fingerprinted {
        generation_id: String,
        fingerprint: String,
    },
}

fn parse_pending(value: Option<String>) -> Option<Pending> {
    let value = value?;
    if is_uuid(&value) {
        return Some(Pending::Legacy(value.to_lowercase()));
    }
    let record: serde_json::Value = serde_json::from_str(&value).ok()?;
    let id = record.get("generationId")?.as_str()?;
    let fingerprint = record.get("fingerprint")?.as_str()?;
    (is_uuid(id) && !fingerprint.is_empty()).then(|| Pending::Fingerprinted {
        generation_id: id.to_lowercase(),
        fingerprint: fingerprint.to_string(),
    })
}

fn volatile() -> &'static Mutex<HashMap<String, GenerationRecord>> {
    static VOLATILE: OnceLock<Mutex<HashMap<String, GenerationRecord>>> = OnceLock::new();
    VOLATILE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// One prefix-generation operation at a time.
fn generation_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

struct Store<'a>(&'a Ctx);

impl Store<'_> {
    fn key(prefix: &str) -> String {
        hydra_db::sublevel_key(hydra_db::keys::CLOUD_SAVE_PREFIX_GENERATIONS, prefix)
    }
    fn get(&self, key: &str) -> Option<String> {
        self.0.db.get_utf8(&Self::key(key))
    }
    fn put(&self, key: &str, value: &str) -> bool {
        self.0.db.put_utf8(&Self::key(key), value).is_ok()
    }
    fn del(&self, key: &str) {
        let _ = self.0.db.delete(&Self::key(key));
    }
}

fn serialize_record(generation_id: &str, fingerprint: &str) -> String {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Record<'a> {
        generation_id: &'a str,
        fingerprint: &'a str,
    }
    serde_json::to_string(&Record {
        generation_id,
        fingerprint,
    })
    .unwrap_or_default()
}

/// -> (marker written, stored locally)
fn persist_marker(
    ctx: &Ctx,
    prefix: &Path,
    marker: &str,
    fingerprint: Option<Option<String>>,
) -> (bool, bool) {
    let key = sha256_hex(&prefix.to_string_lossy());
    let store = Store(ctx);
    let fingerprint = fingerprint.unwrap_or_else(|| prefix_fingerprint(prefix));
    let mut stored = false;
    if let Some(fp) = &fingerprint {
        stored = store.put(&key, &serialize_record(marker, fp));
    }
    let written = write_marker(&prefix.join(ENVIRONMENT_MARKER), marker);
    if written {
        store.del(&key);
    }
    let mut volatile = volatile().lock().unwrap_or_else(|e| e.into_inner());
    if written || stored {
        volatile.remove(&key);
    } else {
        volatile.insert(
            key,
            GenerationRecord {
                generation_id: marker.to_string(),
                fingerprint,
            },
        );
    }
    (written, stored)
}

fn identity_mode(written: bool, stored: bool) -> PrefixIdentityMode {
    if written {
        PrefixIdentityMode::Marker
    } else if stored {
        PrefixIdentityMode::LocalFallback
    } else {
        PrefixIdentityMode::Session
    }
}

fn ensure_prefix_generation(ctx: &Ctx, prefix: &Path) -> (String, PrefixIdentityMode) {
    let _guard = generation_lock().lock().unwrap_or_else(|e| e.into_inner());
    let key = sha256_hex(&prefix.to_string_lossy());
    let store = Store(ctx);
    let marker_path = prefix.join(ENVIRONMENT_MARKER);
    let fingerprint = prefix_fingerprint(prefix);
    let mut existing: Option<Option<String>> = None;
    let mut ignore_existing = false;

    match parse_pending(store.get(&key)) {
        Some(Pending::Fingerprinted {
            generation_id,
            fingerprint: pending,
        }) => {
            if fingerprint.as_deref() == Some(pending.as_str()) {
                let written = write_marker(&marker_path, &generation_id);
                if written {
                    store.del(&key);
                }
                let mode = if written {
                    PrefixIdentityMode::Marker
                } else {
                    PrefixIdentityMode::LocalFallback
                };
                return (generation_id, mode);
            }
            ignore_existing = true;
        }
        Some(Pending::Legacy(generation_id)) => {
            let marker = read_marker(&marker_path);
            if marker.as_deref() == Some(generation_id.as_str()) {
                store.del(&key);
                return (generation_id, PrefixIdentityMode::Marker);
            }
            existing = Some(marker);
            ignore_existing = true;
        }
        None => {}
    }

    let volatile_record = volatile()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&key)
        .cloned();
    if let Some(record) = volatile_record {
        if record.fingerprint == fingerprint {
            let (written, stored) =
                persist_marker(ctx, prefix, &record.generation_id, Some(fingerprint));
            return (record.generation_id, identity_mode(written, stored));
        }
        volatile()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&key);
        ignore_existing = true;
    }

    let existing = existing.unwrap_or_else(|| read_marker(&marker_path));
    if let Some(marker) = existing {
        if !ignore_existing {
            return (marker, PrefixIdentityMode::Marker);
        }
    }

    let generation_id = uuid::Uuid::new_v4().to_string();
    let (written, stored) = persist_marker(ctx, prefix, &generation_id, Some(fingerprint));
    (generation_id, identity_mode(written, stored))
}

/// Gives the prefix a new generation (the launch flow calls it when a prefix
/// is recreated).
pub fn rotate_prefix_generation(ctx: &Ctx, prefix: &str) -> (PrefixGenerationOverride, bool) {
    let canonical = paths::canonicalize(Some(prefix)).unwrap_or_else(|| paths::resolve(prefix));
    let _guard = generation_lock().lock().unwrap_or_else(|e| e.into_inner());
    let generation_id = uuid::Uuid::new_v4().to_string();
    let (written, stored) = persist_marker(ctx, Path::new(&canonical), &generation_id, None);
    (
        PrefixGenerationOverride {
            generation_id,
            mode: identity_mode(written, stored),
        },
        written || stored,
    )
}

fn filesystem_prefix_generation(prefix: &Path) -> String {
    match file_identity(prefix) {
        Some(identity) => format!("fs:{identity}"),
        None => "missing".into(),
    }
}

/// The canonical path context fields that make up the identity.
pub struct EnvironmentInput<'a> {
    pub platform: &'a str,
    pub home_dir: &'a str,
    pub documents_dir: Option<&'a str>,
    pub app_data_dir: Option<&'a str>,
    pub executable_path: Option<&'a str>,
    pub wine_prefix_path: Option<&'a str>,
    pub steam_path: Option<&'a str>,
}

pub struct Environment {
    pub environment_id: String,
    pub home_dir: String,
    pub documents_dir: Option<String>,
    pub app_data_dir: Option<String>,
    pub executable_path: Option<String>,
    pub wine_prefix_path: Option<String>,
    pub steam_path: Option<String>,
    pub prefix_identity_mode: PrefixIdentityMode,
}

pub fn resolve_environment(
    ctx: &Ctx,
    input: &EnvironmentInput,
    wine_prefix_is_valid: bool,
    prefix_override: Option<&PrefixGenerationOverride>,
) -> Environment {
    let executable_path = paths::canonicalize(input.executable_path);
    let executable_directory = executable_path.as_deref().map(paths::dirname);
    let wine_prefix_path = paths::canonicalize(input.wine_prefix_path);
    let home_dir =
        paths::canonicalize(Some(input.home_dir)).unwrap_or_else(|| input.home_dir.to_string());
    let documents_dir =
        paths::canonicalize(input.documents_dir).or(input.documents_dir.map(str::to_string));
    let app_data_dir =
        paths::canonicalize(input.app_data_dir).or(input.app_data_dir.map(str::to_string));
    let steam_path = paths::canonicalize(input.steam_path).or(input.steam_path.map(str::to_string));

    let generation = wine_prefix_path.as_deref().map(|prefix| {
        if let Some(generation) = prefix_override {
            (
                format!("marker:{}", generation.generation_id),
                generation.mode,
            )
        } else if wine_prefix_is_valid {
            let (id, mode) = ensure_prefix_generation(ctx, Path::new(prefix));
            (format!("marker:{id}"), mode)
        } else {
            (
                filesystem_prefix_generation(Path::new(prefix)),
                PrefixIdentityMode::Filesystem,
            )
        }
    });

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Identity<'a> {
        version: u32,
        platform: &'a str,
        home_dir: &'a str,
        documents_dir: Option<&'a str>,
        app_data_dir: Option<&'a str>,
        executable_directory: Option<&'a str>,
        wine_prefix_path: Option<&'a str>,
        prefix_generation: Option<&'a str>,
        steam_path: Option<&'a str>,
    }
    let identity = serde_json::to_string(&Identity {
        version: 2,
        platform: input.platform,
        home_dir: &home_dir,
        documents_dir: documents_dir.as_deref(),
        app_data_dir: app_data_dir.as_deref(),
        executable_directory: executable_directory.as_deref(),
        wine_prefix_path: wine_prefix_path.as_deref(),
        prefix_generation: generation.as_ref().map(|(v, _)| v.as_str()),
        steam_path: steam_path.as_deref(),
    })
    .unwrap_or_default();

    Environment {
        environment_id: sha256_hex(&identity),
        home_dir,
        documents_dir,
        app_data_dir,
        executable_path,
        wine_prefix_path,
        steam_path,
        prefix_identity_mode: generation
            .map(|(_, mode)| mode)
            .unwrap_or(PrefixIdentityMode::Filesystem),
    }
}
