//! Strict validation of what the Hydra API returns (snapshot summaries,
//! restore manifests, download URLs, prepare/commit responses). Anything
//! unexpected is rejected before it can reach the disk.

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value};

use crate::model::{
    file_key, FileIdentity, ManifestSnapshot, RemoteSnapshotSummary, RestoreManifest, SnapshotFile,
    SnapshotVariant, StateMetadata,
};

pub type Error = String;

/// 64 lowercase hex characters.
pub fn is_hash(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn non_empty(value: Option<&Value>) -> Option<&str> {
    value.and_then(Value::as_str).filter(|s| !s.is_empty())
}

/// A whole number from `min` up to 2^53 - 1.
fn safe_integer(value: Option<&Value>, min: u64) -> Option<u64> {
    let value = value?;
    let n = if let Some(n) = value.as_u64() {
        n
    } else {
        let f = value.as_f64()?;
        if f.fract() != 0.0 || f < 0.0 {
            return None;
        }
        f as u64
    };
    (n <= 9_007_199_254_740_991 && n >= min).then_some(n)
}

/// `Date.parse` accepts it (ISO 8601 / RFC 3339 is what the API sends).
pub fn is_date(value: &str) -> bool {
    chrono::DateTime::parse_from_rfc3339(value).is_ok()
        || chrono::NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M:%S%.f").is_ok()
        || chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").is_ok()
}

/// Milliseconds since the epoch, like `Date.parse` (0 when unparsable).
pub fn parse_date_ms(value: &str) -> Option<i64> {
    if let Ok(date) = chrono::DateTime::parse_from_rfc3339(value) {
        return Some(date.timestamp_millis());
    }
    chrono::NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M:%S%.f")
        .ok()
        .map(|d| d.and_utc().timestamp_millis())
}

fn has_only_keys(object: &Map<String, Value>, expected: &[&str]) -> bool {
    object.keys().all(|key| expected.contains(&key.as_str()))
        && expected.iter().all(|key| object.contains_key(*key))
}

fn is_safe_relative_path(value: &str) -> bool {
    !value.is_empty()
        && !value.contains('\\')
        && !value.starts_with('/')
        && !(value.len() >= 2
            && value.as_bytes()[0].is_ascii_alphabetic()
            && value.as_bytes()[1] == b':')
        && !value
            .split('/')
            .any(|segment| segment.is_empty() || segment == "." || segment == "..")
}

fn is_safe_folder_segment(value: &str) -> bool {
    !value.is_empty()
        && value.encode_utf16().count() <= 255
        && value != "."
        && value != ".."
        && !value.contains('/')
        && !value.contains('\\')
        && !value.contains('\0')
}

fn is_state_metadata(value: &Value) -> bool {
    let Some(metadata) = value.as_object() else {
        return false;
    };
    let short = |v: &Value| {
        v.as_str()
            .is_some_and(|s| !s.is_empty() && s.encode_utf16().count() <= 255)
    };
    metadata
        .keys()
        .all(|key| ["emulatorId", "coreId", "version", "hostPlatform"].contains(&key.as_str()))
        && metadata.get("emulatorId").is_some_and(short)
        && ["coreId", "version", "hostPlatform"]
            .iter()
            .all(|field| metadata.get(*field).is_none_or(short))
}

/// A 17-digit SteamID64 in the individual account range.
pub fn is_steam_id64(value: &str) -> bool {
    if value.len() != 17 || !value.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let Ok(id) = value.parse::<u64>() else {
        return false;
    };
    const BASE: u64 = 76_561_197_960_265_728;
    id > BASE && id - BASE <= u32::MAX as u64
}

pub fn validate_variant(value: &Value) -> Result<SnapshotVariant, Error> {
    let invalid = || "Invalid Cloud Save snapshot variant".to_string();
    let variant = value.as_object().ok_or_else(invalid)?;
    let id = non_empty(variant.get("variantId")).ok_or_else(invalid)?;
    if !is_hash(id) {
        return Err(invalid());
    }
    let kind = variant.get("kind").and_then(Value::as_str);
    let parsed = |steam: Option<&str>, folder: Option<&str>| SnapshotVariant {
        variant_id: id.to_string(),
        kind: kind.unwrap_or_default().to_string(),
        steam_id64: steam.map(str::to_string),
        concrete_folder_id: folder.map(str::to_string),
    };
    match kind {
        Some("default") if has_only_keys(variant, &["variantId", "kind"]) => Ok(parsed(None, None)),
        Some("steam-account")
            if has_only_keys(variant, &["variantId", "kind", "steamId64"])
                && variant
                    .get("steamId64")
                    .and_then(Value::as_str)
                    .is_some_and(is_steam_id64) =>
        {
            Ok(parsed(
                variant.get("steamId64").and_then(Value::as_str),
                None,
            ))
        }
        Some("opaque-folder")
            if has_only_keys(variant, &["variantId", "kind", "concreteFolderId"])
                && variant
                    .get("concreteFolderId")
                    .and_then(Value::as_str)
                    .is_some_and(is_safe_folder_segment) =>
        {
            Ok(parsed(
                None,
                variant.get("concreteFolderId").and_then(Value::as_str),
            ))
        }
        _ => Err(invalid()),
    }
}

pub fn validate_variants(value: &Value, shop: Option<&str>) -> Result<Vec<SnapshotVariant>, Error> {
    let items = value
        .as_array()
        .ok_or_else(|| "Invalid Cloud Save variants".to_string())?;
    let variants = items
        .iter()
        .map(validate_variant)
        .collect::<Result<Vec<_>, _>>()?;
    check_variants(&variants, shop)?;
    Ok(variants)
}

pub fn check_variants(variants: &[SnapshotVariant], shop: Option<&str>) -> Result<(), Error> {
    let mut ids = HashSet::new();
    let mut defaults = 0;
    for variant in variants {
        if !ids.insert(variant.variant_id.as_str()) {
            return Err("Duplicate Cloud Save variant".into());
        }
        if variant.kind == "default" {
            defaults += 1;
        }
        if variant.kind == "steam-account" && shop.is_some_and(|s| s != "steam") {
            return Err("Steam Cloud Save variant used by a non-Steam game".into());
        }
    }
    if defaults > 1 {
        return Err("Duplicate default Cloud Save variant".into());
    }
    Ok(())
}

pub fn validate_file(value: &Value) -> Result<SnapshotFile, Error> {
    let invalid = || "Invalid Cloud Save snapshot file".to_string();
    let file = value.as_object().ok_or_else(invalid)?;
    let mut keys = vec![
        "variantId",
        "rawPath",
        "relativePath",
        "hash",
        "sizeBytes",
        "lastModifiedAt",
    ];
    let metadata = file.get("stateMetadata");
    if metadata.is_some() {
        keys.push("stateMetadata");
    }
    let variant_id = non_empty(file.get("variantId"));
    let raw_path = non_empty(file.get("rawPath"));
    let relative_path = file.get("relativePath").and_then(Value::as_str);
    let hash = non_empty(file.get("hash"));
    let size = safe_integer(file.get("sizeBytes"), 0);
    let modified = non_empty(file.get("lastModifiedAt"));
    let ok = has_only_keys(file, &keys)
        && metadata.is_none_or(is_state_metadata)
        && variant_id.is_some_and(is_hash)
        && raw_path.is_some_and(|p| !p.contains('\\'))
        && relative_path.is_some_and(is_safe_relative_path)
        && hash.is_some_and(is_hash)
        && size.is_some()
        && modified.is_some_and(is_date);
    if !ok {
        return Err(invalid());
    }
    Ok(SnapshotFile {
        variant_id: variant_id.unwrap_or_default().to_string(),
        raw_path: raw_path.unwrap_or_default().to_string(),
        relative_path: relative_path.unwrap_or_default().to_string(),
        hash: hash.unwrap_or_default().to_string(),
        size_bytes: size.unwrap_or_default(),
        last_modified_at: modified.unwrap_or_default().to_string(),
        state_metadata: metadata
            .map(|m| serde_json::from_value::<StateMetadata>(m.clone()))
            .transpose()
            .map_err(|_| invalid())?,
    })
}

pub fn validate_files(
    value: &Value,
    variants: Option<&[SnapshotVariant]>,
) -> Result<Vec<SnapshotFile>, Error> {
    let items = value
        .as_array()
        .ok_or_else(|| "Invalid Cloud Save file list".to_string())?;
    let files = items
        .iter()
        .map(validate_file)
        .collect::<Result<Vec<_>, _>>()?;
    check_files(&files, variants)?;
    Ok(files)
}

pub fn check_files(
    files: &[SnapshotFile],
    variants: Option<&[SnapshotVariant]>,
) -> Result<(), Error> {
    let mut keys = HashSet::new();
    let variant_ids: Option<HashSet<&str>> =
        variants.map(|v| v.iter().map(|v| v.variant_id.as_str()).collect());
    let mut used = HashSet::new();
    let mut size_by_hash: HashMap<&str, u64> = HashMap::new();
    for file in files {
        if !keys.insert(file.file_key()) {
            return Err("Duplicate Cloud Save file identity".into());
        }
        if let Some(ids) = &variant_ids {
            if !ids.contains(file.variant_id.as_str()) {
                return Err("Cloud Save file references an unknown variant".into());
            }
        }
        used.insert(file.variant_id.as_str());
        if let Some(known) = size_by_hash.get(file.hash.as_str()) {
            if *known != file.size_bytes {
                return Err("Cloud Save hash is associated with divergent sizes".into());
            }
        }
        size_by_hash.insert(&file.hash, file.size_bytes);
    }
    if let Some(variants) = variants {
        if variants
            .iter()
            .any(|v| !used.contains(v.variant_id.as_str()))
        {
            return Err("Cloud Save manifest contains an unused variant".into());
        }
    }
    Ok(())
}

pub fn validate_download_urls(value: &Value) -> Result<Vec<(SnapshotFile, String)>, Error> {
    let items = value
        .as_array()
        .ok_or_else(|| "Invalid restore download URLs response".to_string())?;
    let mut seen = HashSet::new();
    let invalid = || "Invalid restore download URL file".to_string();
    items
        .iter()
        .map(|item| {
            let object = item.as_object().ok_or_else(invalid)?;
            let url = non_empty(object.get("downloadUrl")).ok_or_else(invalid)?;
            if !is_http_url(url) {
                return Err(invalid());
            }
            let mut rest = object.clone();
            rest.remove("downloadUrl");
            let file = validate_file(&Value::Object(rest))?;
            if !seen.insert(file.file_key()) {
                return Err("Duplicate restore download URL file".to_string());
            }
            Ok((file, url.to_string()))
        })
        .collect()
}

pub fn is_http_url(value: &str) -> bool {
    reqwest::Url::parse(value).is_ok_and(|url| url.scheme() == "http" || url.scheme() == "https")
}

/// Sorts identity strings. Both sides of every comparison are sorted here,
/// so only consistency matters.
pub fn sort_strings(values: &mut [String]) {
    values.sort();
}

pub fn validate_custom_path_raw_paths(value: &Value) -> Result<Vec<String>, Error> {
    let items = value
        .as_array()
        .ok_or_else(|| "Invalid Cloud Save custom path list".to_string())?;
    let mut raw_paths = items
        .iter()
        .map(|raw| match raw.as_str() {
            Some(raw) if raw.starts_with("<custom>") && !raw.contains('\\') => Ok(raw.to_string()),
            _ => Err("Invalid Cloud Save custom path".to_string()),
        })
        .collect::<Result<Vec<_>, _>>()?;
    check_custom_path_raw_paths(&raw_paths)?;
    sort_strings(&mut raw_paths);
    Ok(raw_paths)
}

pub fn check_custom_path_raw_paths(raw_paths: &[String]) -> Result<(), Error> {
    let unique: HashSet<&String> = raw_paths.iter().collect();
    if unique.len() != raw_paths.len() {
        return Err("Duplicate Cloud Save custom path".into());
    }
    if raw_paths
        .iter()
        .any(|raw| !raw.starts_with("<custom>") || raw.contains('\\'))
    {
        return Err("Invalid Cloud Save custom path".into());
    }
    Ok(())
}

pub fn validate_snapshot_summary(value: &Value) -> Result<RemoteSnapshotSummary, Error> {
    let invalid = || "Invalid Cloud Save snapshot summary".to_string();
    let snapshot = value.as_object().ok_or_else(invalid)?;
    if !has_only_keys(
        snapshot,
        &[
            "id",
            "version",
            "createdAt",
            "updatedAt",
            "fileCount",
            "totalSizeBytes",
            "aggregateHash",
        ],
    ) {
        return Err(invalid());
    }
    let id = non_empty(snapshot.get("id")).ok_or_else(invalid)?;
    let version = safe_integer(snapshot.get("version"), 1).ok_or_else(invalid)?;
    let created = non_empty(snapshot.get("createdAt"))
        .filter(|d| is_date(d))
        .ok_or_else(invalid)?;
    let updated = non_empty(snapshot.get("updatedAt"))
        .filter(|d| is_date(d))
        .ok_or_else(invalid)?;
    let file_count = safe_integer(snapshot.get("fileCount"), 0).ok_or_else(invalid)?;
    let total = safe_integer(snapshot.get("totalSizeBytes"), 0).ok_or_else(invalid)?;
    let hash = non_empty(snapshot.get("aggregateHash"))
        .filter(|h| is_hash(h))
        .ok_or_else(invalid)?;
    Ok(RemoteSnapshotSummary {
        id: id.to_string(),
        version,
        created_at: created.to_string(),
        updated_at: updated.to_string(),
        file_count,
        total_size_bytes: total,
        aggregate_hash: hash.to_string(),
    })
}

pub fn validate_restore_manifest(value: &Value) -> Result<RestoreManifest, Error> {
    let invalid = || "Invalid restore manifest response".to_string();
    let response = value.as_object().ok_or_else(invalid)?;
    if response
        .keys()
        .any(|k| !["snapshot", "customPathRawPaths", "variants", "files"].contains(&k.as_str()))
        || !["snapshot", "variants", "files"]
            .iter()
            .all(|k| response.contains_key(*k))
    {
        return Err(invalid());
    }
    let invalid_snapshot = || "Invalid restore manifest snapshot".to_string();
    let snapshot = response
        .get("snapshot")
        .and_then(Value::as_object)
        .ok_or_else(invalid_snapshot)?;
    let has_slug = snapshot.contains_key("recompilationSlug");
    let keys: &[&str] = if has_slug {
        &["id", "version", "shop", "objectId", "recompilationSlug"]
    } else {
        &["id", "version", "shop", "objectId"]
    };
    let shop = snapshot.get("shop").and_then(Value::as_str);
    let slug = snapshot.get("recompilationSlug").filter(|v| !v.is_null());
    let ok = has_only_keys(snapshot, keys)
        && non_empty(snapshot.get("id")).is_some()
        && safe_integer(snapshot.get("version"), 1).is_some()
        && matches!(shop, Some("steam" | "epic" | "launchbox" | "custom"))
        && non_empty(snapshot.get("objectId")).is_some()
        && slug.is_none_or(|s| shop == Some("launchbox") && non_empty(Some(s)).is_some());
    if !ok {
        return Err(invalid_snapshot());
    }
    let shop = shop.unwrap_or_default().to_string();
    let base_object_id = non_empty(snapshot.get("objectId")).unwrap_or_default();
    let object_id = match slug.and_then(Value::as_str) {
        Some(slug) if !slug.is_empty() => {
            crate::recompilation::to_cloud_save_object_id(base_object_id, slug)
        }
        _ => base_object_id.to_string(),
    };
    let variants = validate_variants(&response["variants"], Some(&shop))?;
    let files = validate_files(&response["files"], Some(&variants))?;
    let custom = match response.get("customPathRawPaths") {
        Some(value) => validate_custom_path_raw_paths(value)?,
        None => {
            let mut seen = Vec::<String>::new();
            for file in &files {
                if file.raw_path.starts_with("<custom>") && !seen.contains(&file.raw_path) {
                    seen.push(file.raw_path.clone());
                }
            }
            validate_custom_path_raw_paths(&Value::from(seen))?
        }
    };
    let active: HashSet<&String> = custom.iter().collect();
    if files
        .iter()
        .any(|f| f.raw_path.starts_with("<custom>") && !active.contains(&f.raw_path))
    {
        return Err("Cloud Save custom file references an inactive path".into());
    }
    Ok(RestoreManifest {
        snapshot: ManifestSnapshot {
            id: non_empty(snapshot.get("id"))
                .unwrap_or_default()
                .to_string(),
            version: safe_integer(snapshot.get("version"), 1).unwrap_or(1),
            shop,
            object_id,
        },
        custom_path_raw_paths: custom,
        variants,
        files,
    })
}

pub struct CommitResponse {
    pub snapshot_id: String,
    pub version: u64,
    pub file_count: u64,
    pub total_size_bytes: u64,
    pub aggregate_hash: String,
}

pub fn validate_commit_response(value: &Value) -> Result<CommitResponse, Error> {
    let invalid = || "Invalid commit snapshot response".to_string();
    let response = value.as_object().ok_or_else(invalid)?;
    if response.keys().any(|k| {
        ![
            "snapshotId",
            "version",
            "fileCount",
            "totalSizeBytes",
            "aggregateHash",
        ]
        .contains(&k.as_str())
    }) {
        return Err(invalid());
    }
    Ok(CommitResponse {
        snapshot_id: non_empty(response.get("snapshotId"))
            .ok_or_else(invalid)?
            .to_string(),
        version: safe_integer(response.get("version"), 1).ok_or_else(invalid)?,
        file_count: safe_integer(response.get("fileCount"), 0).ok_or_else(invalid)?,
        total_size_bytes: safe_integer(response.get("totalSizeBytes"), 0).ok_or_else(invalid)?,
        aggregate_hash: non_empty(response.get("aggregateHash"))
            .filter(|h| is_hash(h))
            .ok_or_else(invalid)?
            .to_string(),
    })
}

pub enum PrepareFile {
    Skip {
        key: String,
    },
    Upload {
        key: String,
        upload_url: String,
        content_length: String,
        checksum: String,
    },
}

pub struct PrepareResponse {
    pub pending_snapshot_id: String,
    pub snapshot_hash: String,
    pub files: Vec<PrepareFile>,
}

pub fn validate_prepare_response(value: &Value) -> Result<PrepareResponse, Error> {
    let response = value
        .as_object()
        .ok_or_else(|| "Invalid prepare snapshot response".to_string())?;
    let invalid = || "Invalid prepare snapshot response".to_string();
    if response
        .keys()
        .any(|k| !["pendingSnapshotId", "snapshotHash", "files"].contains(&k.as_str()))
    {
        return Err(invalid());
    }
    let pending = non_empty(response.get("pendingSnapshotId")).ok_or_else(invalid)?;
    let hash = non_empty(response.get("snapshotHash"))
        .filter(|h| is_hash(h))
        .ok_or_else(invalid)?;
    let items = response
        .get("files")
        .and_then(Value::as_array)
        .ok_or_else(invalid)?;
    let mut seen = HashSet::new();
    let mut files = Vec::with_capacity(items.len());
    for item in items {
        let file = item
            .as_object()
            .ok_or_else(|| "Invalid prepare snapshot file response".to_string())?;
        let variant = non_empty(file.get("variantId")).filter(|v| is_hash(v));
        let raw = non_empty(file.get("rawPath"));
        let relative = non_empty(file.get("relativePath"));
        let (Some(variant), Some(raw), Some(relative)) = (variant, raw, relative) else {
            return Err("Invalid prepare snapshot file identity".into());
        };
        let common = ["variantId", "rawPath", "relativePath", "status"];
        let key = file_key(variant, raw, relative);
        match file.get("status").and_then(Value::as_str) {
            Some("skip") => {
                if file.keys().any(|k| !common.contains(&k.as_str())) || file.len() != common.len()
                {
                    return Err("Invalid skipped prepare snapshot file".into());
                }
                files.push(PrepareFile::Skip { key: key.clone() });
            }
            Some("upload") => {
                let upload_keys = [
                    "variantId",
                    "rawPath",
                    "relativePath",
                    "status",
                    "uploadUrl",
                    "requiredHeaders",
                ];
                let headers = file.get("requiredHeaders").and_then(Value::as_object);
                let url = non_empty(file.get("uploadUrl"));
                let length = headers
                    .and_then(|h| h.get("Content-Length"))
                    .map(|v| match v {
                        Value::String(s) => s.clone(),
                        other => other.to_string(),
                    });
                let checksum = headers
                    .and_then(|h| h.get("x-amz-checksum-sha256"))
                    .and_then(Value::as_str);
                let length_ok = length.as_deref().is_some_and(|l| {
                    l == "0"
                        || (!l.starts_with('0')
                            && !l.is_empty()
                            && l.bytes().all(|b| b.is_ascii_digit()))
                });
                let checksum_ok = checksum.is_some_and(|c| {
                    c.len() == 44
                        && c.ends_with('=')
                        && c[..43]
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/')
                });
                if file.keys().any(|k| !upload_keys.contains(&k.as_str()))
                    || !url.is_some_and(is_http_url)
                    || headers.is_none_or(|h| h.len() != 2)
                    || !length_ok
                    || !checksum_ok
                {
                    return Err("Invalid upload prepare snapshot file".into());
                }
                files.push(PrepareFile::Upload {
                    key: key.clone(),
                    upload_url: url.unwrap_or_default().to_string(),
                    content_length: length.unwrap_or_default(),
                    checksum: checksum.unwrap_or_default().to_string(),
                });
            }
            _ => return Err("Invalid prepare snapshot file status".into()),
        }
        if !seen.insert(key) {
            return Err("Duplicate prepare snapshot file response".into());
        }
    }
    Ok(PrepareResponse {
        pending_snapshot_id: pending.to_string(),
        snapshot_hash: hash.to_string(),
        files,
    })
}
