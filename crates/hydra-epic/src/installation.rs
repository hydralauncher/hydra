//! The managed installation, the parts that don't talk to Legendary: what a
//! managed target is, the checks on Legendary's metadata and `info` output,
//! the selective-download packs, DLC checks, the installed.json reader that
//! binds the executable, the folder name, and the private JSON files of a
//! workspace.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::error::{EpicError, Result, err};
use crate::library::is_epic_object_id;
use crate::managed::{self, Owner};
use crate::paths;
use crate::protocol::is_record;
use crate::runner::EPIC_SYNC_MAX_OUTPUT_BYTES;
use crate::session::Context;
use crate::store::restrict_file;

pub const EPIC_MAX_SELECTIVE_PACKS: usize = 64;
pub const EPIC_MAX_PACK_TAGS: usize = 64;
pub const EPIC_PACK_NAME_MAX_LENGTH: usize = 128;
pub const EPIC_INSTALL_TAG_MAX_LENGTH: usize = 128;
pub const EPIC_SELECTION_ID_MAX_LENGTH: usize = 64;
pub const EPIC_MAX_INSTALL_TAGS: usize = 256;

/// One artifact of a game for one Hydra account and link.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub context: Context,
    pub owner: Owner,
    pub artifact_id: String,
    pub platform: String,
    /// Offline launches only need the cached link.
    pub local_only: bool,
}

impl Target {
    pub fn new(context: &Context, artifact_id: &str, platform: &str) -> Self {
        Target {
            owner: context.auth.owner(&context.connection),
            context: context.clone(),
            artifact_id: artifact_id.to_string(),
            platform: platform.to_string(),
            local_only: false,
        }
    }

    pub fn workspace(&self, user_data: &Path) -> PathBuf {
        managed::workspace_path(user_data, &self.owner, &self.artifact_id, &self.platform)
    }
}

pub fn owner_matches(left: &Owner, right: &Owner) -> bool {
    left == right
}

/// An `owner` object stored in a game or download record.
pub fn parse_owner(value: Option<&Value>) -> Option<Owner> {
    let value = value?;
    Some(Owner {
        environment: value.get("environment")?.as_str()?.to_string(),
        user_id: value.get("userId")?.as_str()?.to_string(),
        epic_account_id: value.get("epicAccountId")?.as_str()?.to_string(),
    })
}

pub fn is_safe_artifact(value: &str) -> bool {
    let bytes = value.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 255
        && bytes[0].is_ascii_alphanumeric()
        && bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        && value != "."
        && value != ".."
}

fn tag_chars(value: &str) -> bool {
    value
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

/// The empty tag is valid: it selects the base files.
pub fn is_install_tag(value: &Value) -> bool {
    value
        .as_str()
        .is_some_and(|v| v.len() <= EPIC_INSTALL_TAG_MAX_LENGTH && tag_chars(v))
}

pub fn is_selection_id(value: &str) -> bool {
    !value.is_empty() && value.len() <= EPIC_SELECTION_ID_MAX_LENGTH && tag_chars(value)
}

/// A whole number from 0 to 2^53 - 1.
fn byte_count(value: Option<&Value>) -> Option<u64> {
    let value = value?;
    if let Some(n) = value.as_u64() {
        return (n <= 9_007_199_254_740_991).then_some(n);
    }
    let f = value.as_f64()?;
    (f >= 0.0 && f.fract() == 0.0 && f <= 9_007_199_254_740_991.0).then_some(f as u64)
}

fn str_of<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

fn has_category(metadata: &Value, path: &str) -> bool {
    metadata
        .get("categories")
        .and_then(Value::as_array)
        .is_some_and(|c| {
            c.iter()
                .any(|c| c.get("path").and_then(Value::as_str) == Some(path))
        })
}

/// Legendary's metadata entry is the base game the target names, installable
/// by Legendary (not an add-on, not managed by a third-party launcher).
pub fn validate_metadata(value: &Value, target: &Target, object_id: Option<&str>) -> Result<Value> {
    let invalid = || EpicError::new("invalid-artifact");
    if !is_record(value) || str_of(value, "app_name") != Some(target.artifact_id.as_str()) {
        return Err(invalid());
    }
    let metadata = value
        .get("metadata")
        .filter(|m| is_record(m))
        .ok_or_else(invalid)?;
    let (Some(namespace), Some(id)) = (str_of(metadata, "namespace"), str_of(metadata, "id"))
    else {
        return Err(invalid());
    };
    let identity = format!("{namespace}:{id}");
    if !is_epic_object_id(&identity) || object_id.is_some_and(|o| o != identity) {
        return Err(invalid());
    }
    let categories = metadata.get("categories").and_then(Value::as_array);
    if namespace == "ue"
        || metadata.get("mainGameItem").is_some_and(|m| !m.is_null())
        || categories.is_none()
        || !has_category(metadata, "games")
        || has_category(metadata, "addons")
        || has_category(metadata, "addons/launchable")
    {
        return err("not-installable");
    }
    if let Some(attributes) = metadata.get("customAttributes").filter(|a| is_record(a))
        && [
            "ThirdPartyManagedApp",
            "ThirdPartyManagedProvider",
            "partnerLinkType",
        ]
        .iter()
        .any(|name| {
            attributes
                .get(*name)
                .and_then(|a| a.get("value"))
                .and_then(Value::as_str)
                .is_some_and(|v| !v.trim().is_empty())
        })
    {
        return err("external-launcher-required");
    }
    let asset = value
        .get("asset_infos")
        .filter(|a| is_record(a))
        .ok_or_else(invalid)?
        .get(&target.platform)
        .filter(|a| is_record(a))
        .ok_or_else(invalid)?;
    if str_of(asset, "app_name") != Some(target.artifact_id.as_str())
        || str_of(asset, "namespace") != Some(namespace)
        || str_of(asset, "catalog_item_id") != Some(id)
    {
        return Err(invalid());
    }
    Ok(value.clone())
}

#[derive(Clone, Debug, PartialEq)]
pub struct InstallInfo {
    pub download_size: u64,
    pub disk_size: u64,
    pub supports_cloud_saves: bool,
    pub version: String,
}

pub fn parse_install_info(value: &Value, artifact_id: &str) -> Result<InstallInfo> {
    let game = value.get("game").filter(|g| is_record(g));
    let Some(game) = game.filter(|g| str_of(g, "app_name") == Some(artifact_id)) else {
        return err("not-installable");
    };
    let manifest = value.get("manifest");
    if game.get("is_dlc") != Some(&json!(false))
        || manifest
            .filter(|m| is_record(m))
            .is_some_and(|m| m.get("is_preloaded") == Some(&json!(true)))
    {
        return err("not-installable");
    }
    let external = game.get("external_activation");
    if let Some(text) = external.and_then(Value::as_str)
        && !text.trim().is_empty()
        && text != "No"
    {
        return err("external-launcher-required");
    }
    let Some(manifest) = manifest.filter(|m| is_record(m)) else {
        return err("not-installable");
    };
    let version = str_of(game, "version").filter(|v| !v.is_empty());
    let Some(version) = version else {
        return err("invalid-response");
    };
    // Only false, null, a missing field or "No" (an empty string too is refused).
    let external_ok = matches!(
        external,
        None | Some(Value::Null) | Some(Value::Bool(false))
    ) || external.and_then(Value::as_str) == Some("No");
    if !external_ok || manifest.get("is_preloaded") != Some(&json!(false)) {
        return err("not-installable");
    }
    let download = byte_count(manifest.get("download_size"));
    let disk = byte_count(manifest.get("disk_size")).filter(|d| *d > 0);
    let (Some(download_size), Some(disk_size)) = (download, disk) else {
        return err("invalid-response");
    };
    Ok(InstallInfo {
        download_size,
        disk_size,
        supports_cloud_saves: game.get("cloud_saves_supported") == Some(&json!(true)),
        version: version.to_string(),
    })
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Pack {
    pub id: String,
    pub name: String,
    pub tags: Vec<String>,
    pub download_size: u64,
    pub disk_size: u64,
}

/// Legendary's SDL ("selective downloads") definition.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Selective {
    pub required_tags: Vec<String>,
    pub download_size: u64,
    pub disk_size: u64,
    pub packs: Vec<Pack>,
}

fn tags(value: Option<&Value>) -> Option<Vec<String>> {
    let array = value?.as_array()?;
    if array.len() > EPIC_MAX_PACK_TAGS || !array.iter().all(is_install_tag) {
        return None;
    }
    Some(
        array
            .iter()
            .filter_map(|t| t.as_str().map(str::to_string))
            .collect(),
    )
}

/// `None` when the definition is missing or invalid.
pub fn parse_selective(value: Option<&Value>) -> Option<Selective> {
    let value = value.filter(|v| is_record(v))?;
    let required_tags = tags(value.get("required_tags"))?;
    let download_size = byte_count(value.get("download_size"))?;
    let disk_size = byte_count(value.get("disk_size"))?;
    let input = value.get("packs")?.as_array()?;
    if input.is_empty() || input.len() > EPIC_MAX_SELECTIVE_PACKS {
        return None;
    }
    let mut packs: Vec<Pack> = Vec::new();
    for pack in input {
        let id = str_of(pack, "id").filter(|id| is_selection_id(id) && *id != "__required")?;
        if packs.iter().any(|p| p.id == id) {
            return None;
        }
        let name = str_of(pack, "name").filter(|n| {
            !n.trim().is_empty() && n.encode_utf16().count() <= EPIC_PACK_NAME_MAX_LENGTH
        })?;
        let pack_tags = tags(pack.get("tags")).filter(|t| !t.is_empty())?;
        packs.push(Pack {
            id: id.to_string(),
            name: name.trim().to_string(),
            tags: pack_tags,
            download_size: byte_count(pack.get("download_size"))?,
            disk_size: byte_count(pack.get("disk_size"))?,
        });
    }
    Some(Selective {
        required_tags,
        download_size,
        disk_size,
        packs,
    })
}

/// A DLC as the ownership check returns it.
pub use crate::library::SnapshotDlc as Dlc;

pub fn validate_dlc_metadata(
    value: &Value,
    target: &Target,
    dlc: &Dlc,
    base_artifact: &str,
    base_object_id: &str,
) -> Result<Value> {
    let invalid = || EpicError::new("invalid-artifact");
    let (base_namespace, base_item) = base_object_id
        .split_once(':')
        .unwrap_or((base_object_id, ""));
    if !is_record(value)
        || str_of(value, "app_name") != Some(target.artifact_id.as_str())
        || target.artifact_id != dlc.artifact_id
    {
        return Err(invalid());
    }
    let metadata = value
        .get("metadata")
        .filter(|m| is_record(m))
        .ok_or_else(invalid)?;
    let main = metadata.get("mainGameItem").filter(|m| is_record(m));
    let release = main
        .and_then(|m| m.get("releaseInfo"))
        .and_then(Value::as_array)
        .and_then(|r| r.first())
        .filter(|r| is_record(r));
    let ok = str_of(metadata, "namespace") == Some(dlc.namespace.as_str())
        && str_of(metadata, "id") == Some(dlc.catalog_item_id.as_str())
        && main.is_some_and(|m| {
            str_of(m, "id") == Some(base_item)
                && m.get("namespace")
                    .is_none_or(|n| n.as_str() == Some(base_namespace))
        })
        && release.is_some_and(|r| str_of(r, "appId") == Some(base_artifact))
        && metadata
            .get("categories")
            .and_then(Value::as_array)
            .is_some()
        && has_category(metadata, "addons")
        && !has_category(metadata, "addons/launchable");
    if !ok {
        return err("not-installable");
    }
    let asset = value
        .get("asset_infos")
        .filter(|a| is_record(a))
        .and_then(|a| a.get(&target.platform))
        .filter(|a| is_record(a))
        .ok_or_else(invalid)?;
    if str_of(asset, "app_name") != Some(target.artifact_id.as_str())
        || str_of(asset, "namespace") != Some(dlc.namespace.as_str())
        || str_of(asset, "catalog_item_id") != Some(dlc.catalog_item_id.as_str())
    {
        return Err(invalid());
    }
    Ok(value.clone())
}

/// (download, disk, version)
pub fn parse_dlc_install_info(value: &Value, artifact_id: &str) -> Result<(u64, u64, String)> {
    let game = value.get("game").filter(|g| is_record(g));
    let manifest = value.get("manifest").filter(|m| is_record(m));
    let parsed = (|| {
        let game = game.filter(|g| str_of(g, "app_name") == Some(artifact_id))?;
        if game.get("is_dlc") != Some(&json!(true)) {
            return None;
        }
        let version = str_of(game, "version").filter(|v| !v.is_empty())?;
        let manifest = manifest?;
        if manifest.get("is_preloaded") != Some(&json!(false)) {
            return None;
        }
        let download = byte_count(manifest.get("download_size"))?;
        let disk = byte_count(manifest.get("disk_size")).filter(|d| *d > 0)?;
        Some((download, disk, version.to_string()))
    })();
    parsed.ok_or_else(|| EpicError::new("not-installable"))
}

/// `customAttributes.FolderName`, or the artifact id, as long as Windows
/// accepts it as one folder name.
pub fn folder_name_from_metadata(entry: &Value, target: &Target) -> Result<String> {
    let attributes = entry
        .get("metadata")
        .and_then(|m| m.get("customAttributes"))
        .filter(|a| is_record(a));
    let folder = match attributes
        .and_then(|a| a.get("FolderName"))
        .filter(|f| is_record(f))
    {
        Some(folder) => folder.get("value").cloned().unwrap_or(Value::Null),
        None => json!(target.artifact_id),
    };
    let Some(folder) = folder.as_str() else {
        return err("invalid-path");
    };
    let lower = folder.to_ascii_lowercase();
    let stem = lower.split('.').next().unwrap_or(&lower);
    let reserved = ["con", "prn", "aux", "nul"].contains(&stem)
        || ((stem.starts_with("com") || stem.starts_with("lpt"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit()
            && stem.as_bytes()[3] != b'0');
    if folder.is_empty()
        || folder.encode_utf16().count() > 255
        || folder
            .chars()
            .any(|c| "<>:\"/\\|?*".contains(c) || (c as u32) <= 0x1f)
        || folder.ends_with('.')
        || folder.ends_with(' ')
        || reserved
    {
        return err("invalid-path");
    }
    Ok(folder.to_string())
}

/// `Ok(None)` when the file doesn't exist (ENOENT).
pub fn read_managed_json(file: &Path) -> Result<Option<Value>> {
    let meta = match std::fs::symlink_metadata(file) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return err("invalid-response"),
    };
    if !meta.is_file()
        || meta.file_type().is_symlink()
        || meta.len() as usize > EPIC_SYNC_MAX_OUTPUT_BYTES
    {
        return err("invalid-response");
    }
    let text = std::fs::read_to_string(file).map_err(|_| EpicError::new("invalid-response"))?;
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|_| EpicError::new("invalid-response"))
}

/// A private temporary file renamed over the target.
pub fn write_managed_json(file: &Path, value: &Value) -> Result<()> {
    let directory = file
        .parent()
        .ok_or_else(|| EpicError::new("invalid-path"))?;
    let meta = std::fs::symlink_metadata(directory).map_err(|_| EpicError::new("invalid-path"))?;
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return err("invalid-path");
    }
    let temporary = directory.join(format!(".hydra-{}.tmp", uuid::Uuid::new_v4()));
    let result = (|| {
        std::fs::write(&temporary, value.to_string())
            .map_err(|_| EpicError::new("persistence-failed"))?;
        restrict_file(&temporary);
        std::fs::rename(&temporary, file).map_err(|_| EpicError::new("persistence-failed"))
    })();
    let _ = std::fs::remove_file(&temporary);
    result
}

/// metadata(): the workspace's `metadata/<artifact>.json`, validated.
pub fn read_metadata(user_data: &Path, target: &Target, object_id: Option<&str>) -> Result<Value> {
    if !is_safe_artifact(&target.artifact_id) {
        return err("invalid-artifact");
    }
    let file = target
        .workspace(user_data)
        .join("metadata")
        .join(format!("{}.json", target.artifact_id));
    let value = read_managed_json(&file)?.ok_or_else(|| EpicError::new("invalid-response"))?;
    validate_metadata(&value, target, object_id)
}

/// An entry of the workspace's installed.json.
#[derive(Clone, Debug, PartialEq)]
pub struct Installed {
    pub raw: Map<String, Value>,
    pub metadata: Value,
    pub version: String,
    /// install_path as Legendary wrote it
    pub install_path_raw: String,
    pub executable: String,
    pub install_size: u64,
    /// The canonical install folder.
    pub install_path: PathBuf,
    /// The canonical executable.
    pub executable_path: PathBuf,
}

impl Installed {
    pub fn can_run_offline(&self) -> bool {
        self.raw.get("can_run_offline") == Some(&json!(true))
    }

    pub fn requires_ot(&self) -> bool {
        self.raw.get("requires_ot") == Some(&json!(true))
    }

    pub fn save_path(&self) -> Option<&str> {
        self.raw.get("save_path").and_then(Value::as_str)
    }

    pub fn prereq_info(&self) -> Option<&Map<String, Value>> {
        self.raw.get("prereq_info").and_then(Value::as_object)
    }

    pub fn install_tags(&self) -> Result<Vec<String>> {
        install_tags(self.raw.get("install_tags"))
    }
}

/// The tags in installed.json, deduplicated.
pub fn install_tags(value: Option<&Value>) -> Result<Vec<String>> {
    let Some(value) = value.filter(|v| !v.is_null()) else {
        return Ok(Vec::new());
    };
    let array = value
        .as_array()
        .filter(|a| a.len() <= EPIC_MAX_INSTALL_TAGS && a.iter().all(is_install_tag))
        .ok_or_else(|| EpicError::new("installation-incomplete"))?;
    let mut tags: Vec<String> = Vec::new();
    for tag in array.iter().filter_map(Value::as_str) {
        if !tags.iter().any(|t| t == tag) {
            tags.push(tag.to_string());
        }
    }
    Ok(tags)
}

/// The game's entry, with the executable bound inside the install folder.
/// `Ok(None)` when it isn't installed (or its files are gone);
/// `installation-incomplete` while Legendary still has to verify it.
pub fn read_installed(
    user_data: &Path,
    target: &Target,
    expected_object_id: Option<&str>,
    expected_install_path: Option<&Path>,
) -> Result<Option<Installed>> {
    let incomplete = || EpicError::new("installation-incomplete");
    let invalid_path = || EpicError::new("invalid-path");
    let Some(value) = read_managed_json(&target.workspace(user_data).join("installed.json"))?
    else {
        return Ok(None);
    };
    if !is_record(&value) {
        return err("invalid-response");
    }
    let Some(raw) = value.get(&target.artifact_id) else {
        return Ok(None);
    };
    let Some(raw) = raw.as_object() else {
        return Err(incomplete());
    };
    let text = |key: &str| raw.get(key).and_then(Value::as_str);
    let install_size = byte_count(raw.get("install_size")).filter(|s| *s > 0);
    let version = text("version").filter(|v| !v.is_empty());
    let install_path_raw = text("install_path").filter(|p| Path::new(p).is_absolute());
    let executable = text("executable").filter(|e| !e.is_empty());
    let (Some(version), Some(install_path_raw), Some(executable), Some(install_size)) =
        (version, install_path_raw, executable, install_size)
    else {
        return Err(incomplete());
    };
    if text("app_name") != Some(target.artifact_id.as_str())
        || text("platform") != Some(target.platform.as_str())
        || raw.get("is_dlc") == Some(&json!(true))
        || raw.get("is_preloaded") == Some(&json!(true))
    {
        return Err(incomplete());
    }
    let metadata = read_metadata(user_data, target, expected_object_id)?;
    let raw_path = Path::new(install_path_raw);
    let Some(install_path) = paths::realpath(raw_path) else {
        return Ok(None);
    };
    let meta = std::fs::symlink_metadata(raw_path).map_err(|_| invalid_path())?;
    if !meta.is_dir() || meta.file_type().is_symlink() || !paths::same(raw_path, &install_path) {
        return Err(invalid_path());
    }
    if let Some(expected) = expected_install_path {
        let expected = paths::realpath(expected).ok_or_else(invalid_path)?;
        if !paths::same(&expected, &install_path) {
            return Err(invalid_path());
        }
    }
    // Legendary strips a manifest-root slash and resolves relative to install_path.
    let manifest_exe = executable.replace('\\', "/");
    let bytes = manifest_exe.as_bytes();
    if (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
        || manifest_exe.starts_with("//")
    {
        return Err(invalid_path());
    }
    let normalized = manifest_exe.trim_start_matches('/');
    if paths::is_absolute_any(normalized) {
        return Err(invalid_path());
    }
    let candidate = paths::resolve(&install_path, normalized);
    if !paths::contained(&install_path, &candidate, false) {
        return Err(invalid_path());
    }
    let Some(executable_path) = paths::resolve_windows_path(&install_path, normalized)? else {
        return Ok(None);
    };
    if !paths::contained(&install_path, &executable_path, false) || !executable_path.is_file() {
        return Ok(None);
    }
    // Keep ownership and path validation strict even for an unfinished install.
    if raw.get("needs_verification") == Some(&json!(true)) {
        return Err(incomplete());
    }
    Ok(Some(Installed {
        raw: raw.clone(),
        metadata,
        version: version.to_string(),
        install_path_raw: install_path_raw.to_string(),
        executable: executable.to_string(),
        install_size,
        install_path,
        executable_path,
    }))
}

/// An incomplete install reads as not installed.
pub fn read_installed_for_repair(
    user_data: &Path,
    target: &Target,
    expected_object_id: Option<&str>,
    expected_install_path: Option<&Path>,
) -> Result<Option<Installed>> {
    match read_installed(user_data, target, expected_object_id, expected_install_path) {
        Err(error) if error.is("installation-incomplete") => Ok(None),
        other => other,
    }
}

/// Artifact → version of the DLCs installed into the game's folder.
pub fn read_installed_dlcs(
    user_data: &Path,
    target: &Target,
    install_path: &Path,
) -> Vec<(String, String)> {
    let Ok(Some(value)) = read_managed_json(&target.workspace(user_data).join("installed.json"))
    else {
        return Vec::new();
    };
    let Some(entries) = value.as_object() else {
        return Vec::new();
    };
    entries
        .iter()
        .filter(|(artifact, entry)| {
            *artifact != &target.artifact_id
                && is_safe_artifact(artifact)
                && entry.get("is_dlc") == Some(&json!(true))
                && str_of(entry, "app_name") == Some(artifact.as_str())
                && str_of(entry, "version").is_some_and(|v| !v.is_empty())
                && entry.get("needs_verification") != Some(&json!(true))
                && str_of(entry, "install_path")
                    .and_then(|p| paths::realpath(Path::new(p)))
                    .is_some_and(|p| paths::same(&p, install_path))
        })
        .map(|(artifact, entry)| {
            (
                artifact.clone(),
                str_of(entry, "version").unwrap_or_default().to_string(),
            )
        })
        .collect()
}

/// Drop the game and the DLCs installed into its folder.
pub fn forget_installed_entries(installed: &mut Map<String, Value>, artifact_id: &str) {
    let install_path = installed
        .get(artifact_id)
        .and_then(|g| g.get("install_path"))
        .and_then(Value::as_str)
        .map(|p| paths::normalize(Path::new(p)));
    installed.remove(artifact_id);
    let Some(install_path) = install_path else {
        return;
    };
    installed.retain(|_, entry| {
        !(entry.get("is_dlc") == Some(&json!(true))
            && str_of(entry, "install_path")
                .is_some_and(|p| paths::same(&paths::normalize(Path::new(p)), &install_path)))
    });
}

/// Set a field of the game's installed.json entry (the prerequisites, the
/// verified mark, the real save path) through `patch`.
pub fn patch_installed_entry(
    workspace: &Path,
    artifact_id: &str,
    patch: impl FnOnce(&mut Map<String, Value>) -> Result<()>,
) -> Result<()> {
    let file = workspace.join("installed.json");
    let mut values =
        read_managed_json(&file)?.ok_or_else(|| EpicError::new("installation-incomplete"))?;
    let entry = values
        .as_object_mut()
        .and_then(|v| v.get_mut(artifact_id))
        .and_then(Value::as_object_mut)
        .ok_or_else(|| EpicError::new("installation-incomplete"))?;
    patch(entry)?;
    write_managed_json(&file, &values)
}
