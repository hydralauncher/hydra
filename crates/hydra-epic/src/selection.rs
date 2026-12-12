//! Download selection helpers: which packs (selective downloads) and DLCs a
//! download installs, their sizes, and how a resumed or updated download
//! keeps them. Plus the prepared-installation types they work on.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{EpicError, Result};
use crate::installation::{
    EPIC_MAX_INSTALL_TAGS, Selective, Target, is_install_tag, is_safe_artifact, is_selection_id,
};

#[derive(Clone, Debug, PartialEq)]
pub struct PreparedDlc {
    pub target: Target,
    pub object_id: String,
    pub artifact_id: String,
    pub name: String,
    pub version: String,
    pub download_size: u64,
    pub disk_size: u64,
    pub metadata: Value,
    pub manifest: Option<Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Prepared {
    pub target: Target,
    pub download_size: u64,
    pub disk_size: u64,
    pub supports_cloud_saves: bool,
    pub version: String,
    pub metadata: Value,
    pub manifest: Option<Value>,
    pub preparation_id: String,
    pub selective: Option<Selective>,
    pub dlcs: Vec<PreparedDlc>,
}

/// The install selection, as stored in the download record's
/// `epic.selection`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Selection {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub components: Option<Vec<String>>,
    pub install_tags: Vec<String>,
    pub dlcs: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub game_already_installed: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    pub selection: Selection,
    pub dlcs: Vec<PreparedDlc>,
    pub game_download_size: u64,
    pub download_size: u64,
    pub disk_size: u64,
}

fn has_duplicates(values: Option<&[String]>) -> bool {
    values.is_some_and(|v| {
        let mut seen = std::collections::HashSet::new();
        !v.iter().all(|x| seen.insert(x))
    })
}

fn push_unique(list: &mut Vec<String>, value: &str) {
    if !list.iter().any(|v| v == value) {
        list.push(value.to_string());
    }
}

pub fn resolve(
    prepared: &Prepared,
    components: Option<&[String]>,
    dlcs: Option<&[String]>,
) -> Result<Resolved> {
    let invalid = || EpicError::new("invalid-selection");
    if has_duplicates(components) || has_duplicates(dlcs) {
        return Err(invalid());
    }
    let selective = prepared.selective.as_ref();
    let packs = components
        .unwrap_or_default()
        .iter()
        .map(|id| {
            selective
                .and_then(|s| s.packs.iter().find(|p| &p.id == id))
                .ok_or_else(invalid)
        })
        .collect::<Result<Vec<_>>>()?;
    let chosen = dlcs
        .unwrap_or_default()
        .iter()
        .map(|artifact| {
            prepared
                .dlcs
                .iter()
                .find(|d| &d.artifact_id == artifact)
                .cloned()
                .ok_or_else(invalid)
        })
        .collect::<Result<Vec<_>>>()?;
    let skips_some_pack =
        selective.is_some_and(|s| components.is_some() && packs.len() < s.packs.len());
    let mut install_tags = Vec::new();
    if let (true, Some(selective)) = (skips_some_pack, selective) {
        push_unique(&mut install_tags, "");
        for tag in &selective.required_tags {
            push_unique(&mut install_tags, tag);
        }
        for tag in packs.iter().flat_map(|p| &p.tags) {
            push_unique(&mut install_tags, tag);
        }
    }
    let (game_download_size, game_disk_size) = match (skips_some_pack, selective) {
        (true, Some(selective)) => (
            selective.download_size + packs.iter().map(|p| p.download_size).sum::<u64>(),
            selective.disk_size + packs.iter().map(|p| p.disk_size).sum::<u64>(),
        ),
        _ => (prepared.download_size, prepared.disk_size),
    };
    Ok(Resolved {
        selection: Selection {
            components: components.map(<[String]>::to_vec),
            install_tags,
            dlcs: chosen.iter().map(|d| d.artifact_id.clone()).collect(),
            game_already_installed: false,
        },
        game_download_size,
        download_size: game_download_size + chosen.iter().map(|d| d.download_size).sum::<u64>(),
        disk_size: game_disk_size + chosen.iter().map(|d| d.disk_size).sum::<u64>(),
        dlcs: chosen,
    })
}

/// The packs whose tags are all installed.
pub fn installed_components(prepared: &Prepared, install_tags: &[String]) -> Option<Vec<String>> {
    let selective = prepared.selective.as_ref()?;
    if install_tags.is_empty() {
        return None;
    }
    Some(
        selective
            .packs
            .iter()
            .filter(|p| p.tags.iter().all(|t| install_tags.contains(t)))
            .map(|p| p.id.clone())
            .collect(),
    )
}

pub fn without_installed_game(resolved: Resolved) -> Resolved {
    Resolved {
        selection: Selection {
            game_already_installed: true,
            ..resolved.selection
        },
        download_size: resolved.download_size - resolved.game_download_size,
        game_download_size: 0,
        ..resolved
    }
}

/// Installed DLCs with a newer version update too.
pub fn with_installed_dlcs(
    prepared: &Prepared,
    requested: Option<&[String]>,
    installed: &[(String, String)],
) -> Option<Vec<String>> {
    let extra: Vec<String> = prepared
        .dlcs
        .iter()
        .filter(|dlc| {
            installed
                .iter()
                .find(|(artifact, _)| *artifact == dlc.artifact_id)
                .is_some_and(|(_, version)| *version != dlc.version)
                && !requested.is_some_and(|r| r.contains(&dlc.artifact_id))
        })
        .map(|dlc| dlc.artifact_id.clone())
        .collect();
    if extra.is_empty() {
        return requested.map(<[String]>::to_vec);
    }
    let mut all = requested.map(<[String]>::to_vec).unwrap_or_default();
    all.extend(extra);
    Some(all)
}

/// The saved selection against a fresh preparation.
pub fn resume(
    prepared: &Prepared,
    saved: Option<&Value>,
    file_size: Option<u64>,
    disk_size: Option<u64>,
) -> Result<Resolved> {
    let Some(saved) = saved.filter(|s| !s.is_null()) else {
        return resolve(prepared, None, None);
    };
    let invalid = || EpicError::new("invalid-selection");
    let tags = saved
        .get("installTags")
        .and_then(Value::as_array)
        .filter(|t| t.len() <= EPIC_MAX_INSTALL_TAGS && t.iter().all(is_install_tag))
        .ok_or_else(invalid)?;
    let saved_dlcs = saved
        .get("dlcs")
        .and_then(Value::as_array)
        .filter(|d| d.iter().all(|d| d.as_str().is_some_and(is_safe_artifact)))
        .ok_or_else(invalid)?;
    let components = match saved.get("components") {
        None => None,
        Some(Value::Array(c)) if c.iter().all(|c| c.as_str().is_some_and(is_selection_id)) => Some(
            c.iter()
                .filter_map(|c| c.as_str().map(str::to_string))
                .collect::<Vec<_>>(),
        ),
        Some(_) => return Err(invalid()),
    };
    let dlcs: Vec<String> = saved_dlcs
        .iter()
        .filter_map(Value::as_str)
        .filter(|a| prepared.dlcs.iter().any(|d| d.artifact_id == *a))
        .map(str::to_string)
        .collect();
    let fresh = match resolve(prepared, components.as_deref(), Some(&dlcs)) {
        Ok(fresh) => Some(fresh),
        Err(error) if error.is("invalid-selection") => None,
        Err(error) => return Err(error),
    };
    let prepared_dlcs: Vec<PreparedDlc> = prepared
        .dlcs
        .iter()
        .filter(|d| dlcs.contains(&d.artifact_id))
        .cloned()
        .collect();
    let dlc_download: u64 = prepared_dlcs.iter().map(|d| d.download_size).sum();
    let saved_download = file_size.unwrap_or(prepared.download_size);
    let mut selection: Selection = serde_json::from_value(saved.clone()).map_err(|_| invalid())?;
    selection.install_tags = tags
        .iter()
        .filter_map(|t| t.as_str().map(str::to_string))
        .collect();
    selection.dlcs = dlcs;
    Ok(Resolved {
        selection,
        dlcs: prepared_dlcs,
        game_download_size: fresh
            .as_ref()
            .map_or(saved_download.saturating_sub(dlc_download), |f| {
                f.game_download_size
            }),
        download_size: fresh.as_ref().map_or(saved_download, |f| f.download_size),
        disk_size: fresh
            .as_ref()
            .map(|f| f.disk_size)
            .or(disk_size)
            .unwrap_or(prepared.disk_size),
    })
}
