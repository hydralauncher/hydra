//! Games installed by the Epic Games Store: the store's install records on
//! this machine, and adopting the owned ones as installed games (Legendary
//! imports the `.egstore` data; the game files are only read).
//!
//! Sources, first match per artifact wins:
//! 1. `%PROGRAMDATA%\Epic\EpicGamesLauncher\Data\Manifests\*.item`;
//! 2. `%LOCALAPPDATA%\com.epicgames.eglv2\installations.jsonl` (launcher v2,
//!    the last record per installation; removed ones are skipped below too);
//! 3. `%PROGRAMDATA%\Epic\UnrealEngineLauncher\LauncherInstalled.dat`, for
//!    folders that still exist.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde_json::{Map, Value};

use crate::cancel::Cancel;
use crate::protocol::is_record;
use crate::runner::EPIC_SESSION_MAX_FILE_BYTES;

const INSTALLATION_LIST_MAX_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoreInstall {
    pub artifact_id: String,
    pub namespace: Option<String>,
    pub item_id: Option<String>,
    pub install_location: String,
}

fn text(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// One `.item` file.
pub fn parse_item(input: &Value) -> Option<StoreInstall> {
    if !is_record(input) || input.get("bIsIncompleteInstall") == Some(&Value::Bool(true)) {
        return None;
    }
    Some(StoreInstall {
        artifact_id: text(input, "AppName")?,
        install_location: text(input, "InstallLocation")?,
        namespace: text(input, "CatalogNamespace"),
        item_id: text(input, "CatalogItemId"),
    })
}

fn strip_bom(content: &str) -> &str {
    content.strip_prefix('\u{feff}').unwrap_or(content)
}

/// `installations.jsonl`: (installations, removed artifact ids)
pub fn parse_launcher_installations(content: &str) -> (Vec<StoreInstall>, HashSet<String>) {
    let mut order: Vec<String> = Vec::new();
    let mut latest: HashMap<String, Map<String, Value>> = HashMap::new();
    let mut artifacts: HashMap<String, String> = HashMap::new();
    for line in strip_bom(content).split('\n') {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() {
            continue;
        }
        let Ok(Value::Object(record)) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let Some(id) = record
            .get("installationId")
            .and_then(Value::as_str)
            .map(str::to_string)
        else {
            continue;
        };
        if let Some(artifact) = record
            .get("artifactId")
            .and_then(Value::as_str)
            .filter(|a| !a.is_empty())
        {
            artifacts.insert(id.clone(), artifact.to_string());
        }
        if !latest.contains_key(&id) {
            order.push(id.clone());
        }
        latest.insert(id, record);
    }
    let mut installations = Vec::new();
    let mut removed = HashSet::new();
    for id in order {
        let (Some(record), Some(artifact)) = (latest.get(&id), artifacts.get(&id)) else {
            continue;
        };
        let dir = record
            .get("dir")
            .and_then(Value::as_str)
            .filter(|d| !d.is_empty());
        let active = record.get("deleted") != Some(&Value::Bool(true))
            && record.get("complete") == Some(&Value::Bool(true))
            && dir.is_some()
            && record
                .get("platform")
                .and_then(Value::as_str)
                .is_none_or(|p| p == "Windows");
        if !active {
            removed.insert(artifact.clone());
            continue;
        }
        let value = Value::Object(record.clone());
        installations.push(StoreInstall {
            artifact_id: artifact.clone(),
            install_location: dir.unwrap_or_default().to_string(),
            namespace: text(&value, "namespace"),
            item_id: text(&value, "itemId"),
        });
    }
    (installations, removed)
}

/// `LauncherInstalled.dat`.
pub fn parse_launcher_installed(content: &str) -> Vec<StoreInstall> {
    let Ok(parsed) = serde_json::from_str::<Value>(strip_bom(content)) else {
        return Vec::new();
    };
    parsed
        .get("InstallationList")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|entry| {
                    Some(StoreInstall {
                        artifact_id: text(entry, "AppName")?,
                        install_location: text(entry, "InstallLocation")?,
                        namespace: text(entry, "NamespaceId"),
                        item_id: text(entry, "ItemId"),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn small_file(file: &Path, max: u64) -> Option<String> {
    let meta = std::fs::symlink_metadata(file).ok()?;
    if !meta.is_file() || meta.file_type().is_symlink() || meta.len() > max {
        return None;
    }
    std::fs::read_to_string(file).ok()
}

pub(crate) fn read_items(root: &Path, cancel: &Cancel) -> Vec<StoreInstall> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut names: Vec<_> = entries
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".item"))
        .collect();
    names.sort();
    let mut manifests = Vec::new();
    for name in names {
        if cancel.is_cancelled() {
            break;
        }
        if let Some(manifest) = small_file(&root.join(name), EPIC_SESSION_MAX_FILE_BYTES)
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .as_ref()
            .and_then(parse_item)
        {
            manifests.push(manifest);
        }
    }
    manifests
}

/// The store's installs on this machine (Windows; empty elsewhere).
pub fn list(
    program_data: Option<&Path>,
    local_app_data: Option<&Path>,
    cancel: &Cancel,
) -> Vec<StoreInstall> {
    if !cfg!(windows) {
        return Vec::new();
    }
    let program_data = program_data.filter(|p| p.is_absolute());
    let mut found: Vec<StoreInstall> = Vec::new();
    let add = |manifest: StoreInstall, found: &mut Vec<StoreInstall>| {
        if !found.iter().any(|f| f.artifact_id == manifest.artifact_id) {
            found.push(manifest);
        }
    };
    if let Some(root) = program_data {
        let manifests = root
            .join("Epic")
            .join("EpicGamesLauncher")
            .join("Data")
            .join("Manifests");
        for manifest in read_items(&manifests, cancel) {
            add(manifest, &mut found);
        }
    }
    let mut removed = HashSet::new();
    if let Some(local) = local_app_data.filter(|p| p.is_absolute())
        && let Some(content) = small_file(
            &local
                .join("com.epicgames.eglv2")
                .join("installations.jsonl"),
            INSTALLATION_LIST_MAX_BYTES,
        )
    {
        let (installations, gone) = parse_launcher_installations(&content);
        for manifest in installations {
            add(manifest, &mut found);
        }
        removed = gone;
    }
    if let Some(root) = program_data
        && !cancel.is_cancelled()
    {
        let skipped: HashSet<String> = found
            .iter()
            .map(|f| f.artifact_id.clone())
            .chain(removed)
            .collect();
        let file = root
            .join("Epic")
            .join("UnrealEngineLauncher")
            .join("LauncherInstalled.dat");
        if let Some(content) = small_file(&file, INSTALLATION_LIST_MAX_BYTES) {
            for manifest in parse_launcher_installed(&content) {
                if !skipped.contains(&manifest.artifact_id)
                    && Path::new(&manifest.install_location).is_dir()
                {
                    add(manifest, &mut found);
                }
            }
        }
    }
    found
}

/// Adopt owned, not yet installed games. `import` does the work
/// (DownloadService.import_store_installation).
pub fn import_all(
    installations: &[StoreInstall],
    games: &[Map<String, Value>],
    has_download: &dyn Fn(&str) -> bool,
    import: &dyn Fn(&str, &StoreInstall) -> crate::error::Result<()>,
    cancel: &Cancel,
) -> usize {
    let mut imported = 0;
    for store in installations {
        if cancel.is_cancelled() {
            break;
        }
        let (Some(namespace), Some(item)) = (store.namespace.as_deref(), store.item_id.as_deref())
        else {
            continue;
        };
        let object_id = format!("{namespace}:{item}");
        let Some(game) = games.iter().find(|g| {
            g.get("shop").and_then(Value::as_str) == Some("epic")
                && g.get("objectId").and_then(Value::as_str) == Some(object_id.as_str())
        }) else {
            continue;
        };
        if game.get("isDeleted").and_then(Value::as_bool) == Some(true)
            || game.get("hasActiveEpicImport").and_then(Value::as_bool) != Some(true)
            || game.get("epicInstallation").is_some_and(|i| !i.is_null())
            || has_download(&object_id)
        {
            continue;
        }
        match import(&object_id, store) {
            Ok(()) => imported += 1,
            Err(error) => log::warn!(
                "[epic] Epic Games Store installation was not imported ({object_id}): {}: {}",
                error.code(),
                error.detail().unwrap_or("no details")
            ),
        }
    }
    imported
}
