//! Epic cloud saves, the parts without state: save metadata, Legendary's
//! include/exclude filters, the remote manifest list, the sync decision,
//! snapshots of the declared save files, copying, the rolled-back restore,
//! and the latest remote manifest from Epic's data storage.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use crate::cancel::Cancel;
use crate::error::{EpicError, Result, err};
use crate::installation::Target;
use crate::library::compare_epic_strings;
use crate::paths;
use crate::protocol::is_record;
use crate::session::SessionProvider;
use crate::sources::{client, fetch_with_retry};

pub const SAVE_STORAGE_ORIGIN: &str =
    "https://datastorage-public-service-liveegs.live.use1a.on.epicgames.com";
const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SaveMetadata {
    pub folder: Option<String>,
    pub include: Vec<String>,
    pub exclude: Vec<String>,
}

pub fn parse_metadata(input: &Value, platform: &str) -> SaveMetadata {
    let game = input
        .get("metadata")
        .filter(|m| is_record(m))
        .unwrap_or(input);
    let attrs = game.get("customAttributes").filter(|a| is_record(a));
    let value = |key: &str| {
        attrs
            .and_then(|a| a.get(key))
            .and_then(|a| a.get("value"))
            .and_then(Value::as_str)
            .map(str::to_string)
    };
    let list = |key: &str| {
        value(key)
            .map(|v| {
                v.split(',')
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    };
    SaveMetadata {
        folder: value(if platform == "Mac" {
            "CloudSaveFolder_MAC"
        } else {
            "CloudSaveFolder"
        }),
        include: list("CloudIncludeList"),
        exclude: list("CloudExcludeList"),
    }
}

/// fnmatch over chars (`*`, `?`, `[...]`, `[!...]`).
fn glob(pattern: &[char], name: &[char]) -> bool {
    match pattern.first() {
        None => name.is_empty(),
        Some('*') => (0..=name.len()).any(|i| glob(&pattern[1..], &name[i..])),
        Some('?') => !name.is_empty() && glob(&pattern[1..], &name[1..]),
        Some('[') => {
            // An empty class ("[]") is a literal "[".
            let end = pattern[1..].iter().position(|c| *c == ']').map(|p| p + 1);
            match end {
                Some(end) if end > 1 => {
                    let Some(c) = name.first() else { return false };
                    let mut body = &pattern[1..end];
                    let negated = body.first() == Some(&'!');
                    if negated {
                        body = &body[1..];
                    }
                    let mut matched = false;
                    let mut i = 0;
                    while i < body.len() {
                        if i + 2 < body.len() && body[i + 1] == '-' {
                            if body[i] <= *c && *c <= body[i + 2] {
                                matched = true;
                            }
                            i += 3;
                        } else {
                            if body[i] == *c {
                                matched = true;
                            }
                            i += 1;
                        }
                    }
                    matched != negated && glob(&pattern[end + 1..], &name[1..])
                }
                _ => name.first() == Some(&'[') && glob(&pattern[1..], &name[1..]),
            }
        }
        Some(p) => name.first() == Some(p) && glob(&pattern[1..], &name[1..]),
    }
}

/// Legendary 0.21.1's SaveGameHelper rules.
pub fn matches_filter(filename: &str, pattern: &str) -> bool {
    let (filename, pattern) = if cfg!(windows) {
        (filename.to_lowercase(), pattern.to_lowercase())
    } else {
        (filename.to_string(), pattern.to_string())
    };
    if (pattern.ends_with('/') && filename.starts_with(&pattern)) || filename.ends_with(&pattern) {
        return true;
    }
    let p: Vec<char> = pattern.chars().collect();
    let n: Vec<char> = filename.chars().collect();
    glob(&p, &n)
}

pub fn is_save_file(filename: &str, metadata: &SaveMetadata) -> bool {
    (metadata.include.is_empty() || metadata.include.iter().any(|p| matches_filter(filename, p)))
        && !metadata.exclude.iter().any(|p| matches_filter(filename, p))
}

/// The save folder with its `{tokens}` replaced; only an absolute folder that
/// isn't a drive root.
pub fn resolve_save_path(folder: Option<&str>, variables: &[(String, String)]) -> Option<PathBuf> {
    let folder = folder.filter(|f| !f.is_empty())?;
    let mut replaced = String::new();
    let mut rest = folder;
    while let Some(start) = rest.find('{') {
        replaced.push_str(&rest[..start]);
        let tail = &rest[start..];
        match tail[1..].find('}').filter(|i| *i > 0) {
            Some(end) => {
                let token = &tail[..end + 2];
                let value = variables
                    .iter()
                    .find(|(k, _)| *k == token.to_lowercase())
                    .map(|(_, v)| v.as_str())
                    .filter(|v| !v.is_empty())
                    .unwrap_or(token);
                replaced.push_str(value);
                rest = &tail[end + 2..];
            }
            None => {
                replaced.push_str(tail);
                rest = "";
            }
        }
    }
    replaced.push_str(rest);
    if replaced.contains(['{', '}', '%', '\0']) || !Path::new(&replaced).is_absolute() {
        return None;
    }
    let resolved = paths::normalize(Path::new(&replaced));
    if resolved.parent().is_none() {
        return None;
    }
    Some(resolved)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteManifest {
    pub name: String,
    pub last_modified: String,
}

pub fn same_remote(left: Option<&RemoteManifest>, right: Option<&RemoteManifest>) -> bool {
    left.map(|l| (&l.name, &l.last_modified)) == right.map(|r| (&r.name, &r.last_modified))
}

fn is_manifest_name(name: &str) -> bool {
    // ^\d{4}\.\d{2}\.\d{2}-\d{2}\.\d{2}\.\d{2}\.manifest$
    let b = name.as_bytes();
    let shape = b"dddd.dd.dd-dd.dd.dd.manifest";
    b.len() == shape.len()
        && b.iter().zip(shape.iter()).all(|(c, s)| match s {
            b'd' => c.is_ascii_digit(),
            other => c == other,
        })
}

pub fn is_remote_timestamp(value: &str) -> bool {
    let b = value.as_bytes();
    let base = b"dddd-dd-ddTdd:dd:dd";
    if b.len() < base.len() + 1 || !value.ends_with('Z') {
        return false;
    }
    let head_ok = b[..base.len()]
        .iter()
        .zip(base.iter())
        .all(|(c, s)| match s {
            b'd' => c.is_ascii_digit(),
            other => c == other,
        });
    let middle = &value[base.len()..value.len() - 1];
    let fraction_ok = middle.is_empty()
        || (middle.starts_with('.')
            && (2..=7).contains(&middle.len())
            && middle[1..].bytes().all(|c| c.is_ascii_digit()));
    head_ok
        && fraction_ok
        && chrono::NaiveDateTime::parse_from_str(&value[..base.len()], "%Y-%m-%dT%H:%M:%S").is_ok()
}

/// The newest manifest by `lastModified` (ties keep order).
pub fn parse_remote_manifest(
    input: &Value,
    artifact_id: &str,
    account_id: &str,
) -> Result<Option<RemoteManifest>> {
    let failed = || EpicError::new("save-sync-failed");
    let files = input
        .get("files")
        .and_then(Value::as_object)
        .ok_or_else(failed)?;
    let prefix = format!("savesync/{account_id}/{artifact_id}/manifests/");
    let mut selected = None;
    let mut latest = String::new();
    for (filename, metadata) in files {
        let name = filename.strip_prefix(&prefix).ok_or_else(failed)?;
        let modified = metadata
            .get("lastModified")
            .and_then(Value::as_str)
            .filter(|m| is_remote_timestamp(m))
            .ok_or_else(failed)?;
        if !is_manifest_name(name) {
            return Err(failed());
        }
        let trimmed = &modified[..modified.len() - 1];
        let (seconds, fraction) = trimmed.split_once('.').unwrap_or((trimmed, ""));
        let timestamp = format!("{seconds}.{fraction:0<6}Z");
        if timestamp >= latest {
            latest = timestamp;
            selected = Some(RemoteManifest {
                name: name.to_string(),
                last_modified: modified.to_string(),
            });
        }
    }
    Ok(selected)
}

pub fn assert_command_succeeded(stdout: &str, stderr: &str, transfer: Option<&str>) -> Result<()> {
    let text = format!("{stdout}\n{stderr}");
    let lower = text.to_lowercase();
    let word_error = ["error:", "fatal:", "critical:"].iter().any(|needle| {
        lower.match_indices(needle).any(|(i, _)| {
            i == 0
                || !lower[..i]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_')
        })
    });
    if word_error
        || [
            "traceback",
            "may be incomplete",
            "may be corrupted",
            "no chunks were available",
            "unprocessed variables",
            "unable to lock install",
        ]
        .iter()
        .any(|n| lower.contains(n))
    {
        return err("save-sync-failed");
    }
    match transfer {
        Some("upload") if !text.contains("Finished uploading savegame.") => {
            err("save-verification-failed")
        }
        Some("download") if !text.contains("Successfully completed savegame download.") => {
            err("save-verification-failed")
        }
        _ => Ok(()),
    }
}

/// The saveAnchor of an epicInstallation.
#[derive(Clone, Debug, PartialEq)]
pub struct Anchor {
    pub remote_manifest: Option<String>,
    pub remote_modified_at: Option<String>,
    pub local_digest: String,
}

pub fn parse_anchor(value: Option<&Value>) -> Option<Anchor> {
    let value = value.filter(|v| is_record(v))?;
    Some(Anchor {
        remote_manifest: value
            .get("remoteManifest")
            .and_then(Value::as_str)
            .map(str::to_string),
        remote_modified_at: value
            .get("remoteModifiedAt")
            .and_then(Value::as_str)
            .map(str::to_string),
        local_digest: value.get("localDigest")?.as_str()?.to_string(),
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Same,
    Upload,
    Download,
    Conflict,
}

pub fn decide(
    anchor: Option<&Anchor>,
    local_digest: &str,
    local_files: usize,
    remote: Option<&RemoteManifest>,
    pending: bool,
) -> Decision {
    let remote_name = remote.map(|r| r.name.as_str());
    let Some(anchor) = anchor else {
        return match (local_files > 0, remote_name.is_some()) {
            (true, true) => Decision::Conflict,
            (_, true) => Decision::Download,
            (true, false) => Decision::Upload,
            _ => Decision::Same,
        };
    };
    let local_changed = local_digest != anchor.local_digest;
    let remote_changed = remote_name != anchor.remote_manifest.as_deref()
        || remote.map(|r| r.last_modified.as_str()) != anchor.remote_modified_at.as_deref();
    if (local_changed || pending) && remote_changed {
        return Decision::Conflict;
    }
    if remote_changed {
        return if remote_name.is_some() {
            Decision::Download
        } else if local_files > 0 {
            Decision::Conflict
        } else {
            Decision::Same
        };
    }
    if local_changed && local_files > 0 {
        Decision::Upload
    } else {
        Decision::Same
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SaveFile {
    pub name: String,
    pub digest: String,
    pub size: u64,
    /// mtime in milliseconds
    pub modified_at: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub digest: String,
    pub files: Vec<SaveFile>,
}

impl Snapshot {
    pub fn modified_at(&self) -> Option<String> {
        let latest = self
            .files
            .iter()
            .map(|f| f.modified_at)
            .fold(f64::NEG_INFINITY, f64::max);
        latest
            .is_finite()
            .then(|| {
                chrono::DateTime::from_timestamp_millis(latest as i64)
                    .map(|d| d.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string())
            })
            .flatten()
    }
}

fn mtime_ms(meta: &std::fs::Metadata) -> f64 {
    meta.modified()
        .ok()
        .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs_f64() * 1000.0)
        .unwrap_or(0.0)
}

fn file_digest(file: &Path, cancel: &Cancel) -> Result<String> {
    use std::io::Read;
    let mut input = std::fs::File::open(file).map_err(|_| EpicError::new("save-sync-failed"))?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        cancel.check()?;
        let n = input
            .read(&mut buffer)
            .map_err(|_| EpicError::new("save-sync-failed"))?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    Ok(format!("{:x}", hash.finalize()))
}

/// The declared save files under `root`, hashed.
pub fn inspect(root: &Path, metadata: &SaveMetadata, cancel: &Cancel) -> Result<Snapshot> {
    let invalid = || EpicError::new("invalid-path");
    let mut files = Vec::new();
    let root_meta = match std::fs::symlink_metadata(root) {
        Ok(meta) => Some(meta),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return Err(invalid()),
    };
    if let Some(meta) = root_meta.as_ref()
        && (!meta.is_dir() || meta.file_type().is_symlink())
    {
        return Err(invalid());
    }
    if root_meta.is_some() {
        let real_root = paths::realpath(root).ok_or_else(invalid)?;
        let mut stack = vec![root.to_path_buf()];
        while let Some(directory) = stack.pop() {
            let entries = std::fs::read_dir(&directory).map_err(|_| invalid())?;
            for entry in entries {
                cancel.check()?;
                let entry = entry.map_err(|_| invalid())?;
                let filename = entry.path();
                let kind = entry.file_type().map_err(|_| invalid())?;
                if kind.is_symlink() {
                    return Err(invalid());
                }
                if kind.is_dir() {
                    stack.push(filename);
                    continue;
                }
                let relative = filename
                    .strip_prefix(root)
                    .map(|r| r.to_string_lossy().replace('\\', "/"))
                    .map_err(|_| invalid())?;
                if !kind.is_file() || !is_save_file(&relative, metadata) {
                    continue;
                }
                let real = paths::realpath(&filename).ok_or_else(invalid)?;
                if !paths::contained(&real_root, &real, false) {
                    return Err(invalid());
                }
                let before = std::fs::metadata(&filename).map_err(|_| invalid())?;
                let digest = file_digest(&filename, cancel)?;
                let after = std::fs::metadata(&filename).map_err(|_| invalid())?;
                if before.len() != after.len() || mtime_ms(&before) != mtime_ms(&after) {
                    return err("save-operation-active");
                }
                files.push(SaveFile {
                    name: relative,
                    digest,
                    size: after.len(),
                    modified_at: mtime_ms(&after),
                });
            }
        }
    }
    files.sort_by(|a, b| compare_epic_strings(&a.name, &b.name));
    let listing: Vec<Value> = files
        .iter()
        .map(|f| serde_json::json!([f.name, f.digest, f.size]))
        .collect();
    let digest = format!(
        "{:x}",
        Sha256::digest(Value::Array(listing).to_string().as_bytes())
    );
    Ok(Snapshot { digest, files })
}

/// The snapshot's files, with their modification times.
pub fn copy_snapshot(source: &Path, destination: &Path, snapshot: &Snapshot) -> Result<()> {
    let invalid = || EpicError::new("invalid-path");
    std::fs::create_dir_all(destination).map_err(|_| invalid())?;
    for file in &snapshot.files {
        let target = paths::resolve(destination, &file.name);
        if !paths::contained(destination, &target, false) {
            return Err(invalid());
        }
        let parent = target.parent().ok_or_else(invalid)?;
        std::fs::create_dir_all(parent).map_err(|_| invalid())?;
        let (real_destination, real_parent) = (
            paths::realpath(destination).ok_or_else(invalid)?,
            paths::realpath(parent).ok_or_else(invalid)?,
        );
        if !paths::contained(&real_destination, &real_parent, true) {
            return Err(invalid());
        }
        if let Ok(meta) = std::fs::symlink_metadata(&target)
            && (!meta.is_file() || meta.file_type().is_symlink())
        {
            return Err(invalid());
        }
        std::fs::copy(paths::resolve(source, &file.name), &target)
            .map_err(|_| EpicError::new("save-sync-failed"))?;
        let time =
            std::time::UNIX_EPOCH + std::time::Duration::from_secs_f64(file.modified_at / 1000.0);
        if let Ok(handle) = std::fs::File::options().write(true).open(&target) {
            let _ = handle.set_times(
                std::fs::FileTimes::new()
                    .set_accessed(time)
                    .set_modified(time),
            );
        }
    }
    Ok(())
}

/// Replace only the declared save files, rolling back on failure.
pub fn apply_snapshot(
    staging: &Path,
    destination: &Path,
    backup: &Path,
    metadata: &SaveMetadata,
    expected_local_digest: &str,
    assert_current: &dyn Fn() -> Result<()>,
) -> std::result::Result<Snapshot, (EpicError, bool)> {
    let plain = |e: EpicError| (e, false);
    let cancel = Cancel::new();
    let previous = inspect(destination, metadata, &cancel).map_err(plain)?;
    let incoming = inspect(staging, metadata, &cancel).map_err(plain)?;
    if previous.digest != expected_local_digest {
        return Err(plain(EpicError::new("save-conflict")));
    }
    if incoming.files.is_empty() {
        return Err(plain(EpicError::new("save-verification-failed")));
    }
    copy_snapshot(destination, backup, &previous).map_err(plain)?;
    if inspect(backup, metadata, &cancel).map_err(plain)?.digest != previous.digest {
        return Err(plain(EpicError::new("save-verification-failed")));
    }
    if inspect(destination, metadata, &cancel)
        .map_err(plain)?
        .digest
        != expected_local_digest
    {
        return Err(plain(EpicError::new("save-conflict")));
    }
    let remove = |snapshot: &Snapshot| {
        for file in &snapshot.files {
            let _ = std::fs::remove_file(paths::resolve(destination, &file.name));
        }
    };
    let attempt = (|| {
        assert_current()?;
        remove(&previous);
        copy_snapshot(staging, destination, &incoming)?;
        assert_current()?;
        let restored = inspect(destination, metadata, &cancel)?;
        if restored.digest != incoming.digest {
            return err("save-verification-failed");
        }
        Ok(restored)
    })();
    match attempt {
        Ok(restored) => Ok(restored),
        Err(error) => {
            remove(&incoming);
            let rolled_back = copy_snapshot(backup, destination, &previous)
                .and_then(|()| inspect(destination, metadata, &cancel))
                .is_ok_and(|s| s.digest == previous.digest);
            if rolled_back {
                Err((error, false))
            } else {
                // The rollback failed: the backup is kept for recovery.
                Err((EpicError::new("save-verification-failed"), true))
            }
        }
    }
}

fn encode_component(text: &str) -> String {
    text.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

/// The newest remote manifest of the target.
pub fn latest_remote(
    provider: &SessionProvider,
    target: &Target,
    cancel: &Cancel,
    is_current: &dyn Fn() -> bool,
) -> Result<Option<RemoteManifest>> {
    let cancel = cancel.with_timeout(crate::sources::EPIC_SOURCE_TIMEOUT);
    let token =
        std::cell::RefCell::new(provider.token(&target.context, &cancel, is_current, false)?);
    let url = format!(
        "{SAVE_STORAGE_ORIGIN}/api/v1/access/egstore/savesync/{}/{}/manifests/",
        encode_component(&target.owner.epic_account_id),
        encode_component(&target.artifact_id)
    );
    let http = client();
    let response = fetch_with_retry(
        &mut || {
            http.get(&url)
                .bearer_auth(token.borrow().as_str())
                .header("Accept", "application/json")
                .header("User-Agent", "EpicGamesLauncher/15.0.0")
        },
        &cancel,
        &mut || {
            *token.borrow_mut() = provider.token(&target.context, &cancel, is_current, true)?;
            Ok(())
        },
    )?;
    let bytes = response
        .bytes()
        .map_err(|_| EpicError::new("save-sync-failed"))?;
    if bytes.len() > MAX_RESPONSE_BYTES {
        return err("save-sync-failed");
    }
    cancel.check()?;
    let input: Value =
        serde_json::from_slice(&bytes).map_err(|_| EpicError::new("save-sync-failed"))?;
    parse_remote_manifest(&input, &target.artifact_id, &target.owner.epic_account_id)
}

/// The anchor JSON written to epicInstallation.saveAnchor.
pub fn anchor_json(snapshot: &Snapshot, remote: Option<&RemoteManifest>) -> Value {
    let mut map = Map::new();
    map.insert(
        "remoteManifest".into(),
        remote.map(|r| r.name.clone()).into(),
    );
    map.insert(
        "remoteModifiedAt".into(),
        remote.map(|r| r.last_modified.clone()).into(),
    );
    map.insert("localDigest".into(), snapshot.digest.clone().into());
    Value::Object(map)
}
