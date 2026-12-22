//! shadPS4 in cloud saves v2: the rules that don't need the emulator's
//! configuration (the provider itself is `hydra_emulators::cloud_save_shadps4`).
//!
//! - The save layout: the save folder ids (a serial), the backup folders
//!   and the mount marker shadPS4 leaves, which files sync, the game
//!   folders, the ids of the game's other versions and the save file
//!   filter. Reading a folder's `sce_sys/param.sfo` is the provider's.
//! - The game identity: the game folder check and
//!   [`assert_snapshot_identity`] (the provider runs them through
//!   `emulator_disc_identity`).
//!
//! shadPS4 keeps a save as `<home>/<user>/savedata/<save title id>/<save>/…`;
//! the save title id is the game's `INSTALL_DIR_SAVEDATA`, else the serial
//! in its `CONTENT_ID`, else its `TITLE_ID`.

use std::collections::HashSet;
use std::path::{Path, PathBuf, MAIN_SEPARATOR};

use serde_json::Value;

use crate::emulator::{parse_shadps4_save_raw_path, resolve, safe_relative_segments};
use crate::emulator_disc_identity::DiscIdentityStatus;
use crate::error::{fail, Result};
use crate::model::{CustomPath, FileIdentity};

/// shadPS4's backup of a save (`sce_bu_<save>`).
pub const BACKUP_DIR_PREFIX: &str = "sce_bu_";

const WRONG_GAME: &str = "cloud_save_shadps4_save_wrong_game";

/// `^[A-Z]{4}\d{5}$` once everything but letters and digits is dropped and
/// the rest uppercased.
pub fn normalize_serial(value: &str) -> Option<String> {
    let normalized = value
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_uppercase();
    crate::emulator::is_rpcs3_title_id(&normalized).then_some(normalized)
}

/// `^\d{1,10}$`
pub fn is_user_id(name: &str) -> bool {
    (1..=10).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_digit())
}

pub fn is_backup_dir(name: &str) -> bool {
    name.starts_with(BACKUP_DIR_PREFIX)
}

/// The `<save>/sce_sys/corrupted` file shadPS4 writes while a save is
/// mounted.
pub fn is_mount_marker<S: AsRef<str>>(segments: &[S]) -> bool {
    segments.len() == 3
        && segments[1].as_ref().to_lowercase() == "sce_sys"
        && segments[2].as_ref().to_lowercase() == "corrupted"
}

/// A file inside a save folder (`<save>/…`), not in a backup and not the
/// mount marker.
pub fn is_synced_save_file<S: AsRef<str>>(segments: &[S]) -> bool {
    segments.len() >= 2 && !is_backup_dir(segments[0].as_ref()) && !is_mount_marker(segments)
}

/// The last `savedata` (any case) followed by a save title id written as
/// shadPS4 names it.
pub fn find_save_title_index<S: AsRef<str>>(segments: &[S]) -> Option<usize> {
    (0..segments.len()).rev().find(|&index| {
        segments[index].as_ref().to_lowercase() == "savedata"
            && segments.get(index + 1).is_some_and(|next| {
                normalize_serial(next.as_ref()).as_deref() == Some(next.as_ref())
            })
    })
}

/// The folder's title id and the save title id its saves use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscIds {
    pub title_id: String,
    pub save_title_id: String,
}

/// The disc ids from a game folder's `sce_sys/param.sfo` values as stored:
/// `TITLE_ID`, then `INSTALL_DIR_SAVEDATA` (a bad one makes the folder
/// unreadable), else the serial in `CONTENT_ID` (`UP9000-CUSA00552_00-…`),
/// else the title id.
pub fn disc_ids(
    title_id: Option<&str>,
    install_dir_savedata: Option<&str>,
    content_id: Option<&str>,
) -> Option<DiscIds> {
    let title_id = normalize_serial(title_id?)?;
    if let Some(install_dir) = install_dir_savedata {
        return Some(DiscIds {
            title_id,
            save_title_id: normalize_serial(install_dir)?,
        });
    }
    // the serial in CONTENT_ID: its nine characters from index 7
    let content_serial = content_id
        .map(|id| id.chars().skip(7).take(9).collect::<String>())
        .and_then(|serial| normalize_serial(&serial));
    Some(DiscIds {
        save_title_id: content_serial.unwrap_or_else(|| title_id.clone()),
        title_id,
    })
}

/// The game's folders (a disc with a path that isn't an executable or a
/// port), as (path, stored SKU).
pub fn game_folders(game: &Value) -> Vec<(String, Option<String>)> {
    let truthy = |disc: &Value, key: &str| match disc.get(key) {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Null) | None => false,
        Some(_) => true,
    };
    game.get("discs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|disc| !truthy(disc, "isExecutable") && !truthy(disc, "recompilationSlug"))
        .filter_map(|disc| {
            let path = disc.get("path").and_then(Value::as_str)?;
            let file = std::path::Path::new(path);
            let is_pkg = file
                .extension()
                .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case("pkg"));
            if path.trim().is_empty() || is_pkg {
                return None;
            }
            let is_eboot = file
                .file_name()
                .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("eboot.bin"));
            let folder = match file.parent() {
                Some(parent) if is_eboot => parent.to_string_lossy().into_owned(),
                _ => path.to_string(),
            };
            Some((
                folder,
                disc.get("sku").and_then(Value::as_str).map(str::to_string),
            ))
        })
        .collect()
}

/// The save folders of the game, the installed folders' plus those of the
/// game's other versions in the catalogue (another region's save is kept
/// and restored too), sorted. Without a readable game folder there are none.
pub fn with_other_version_ids(disc_save_title_ids: &[String], catalogue: &[String]) -> Vec<String> {
    if disc_save_title_ids.is_empty() {
        return Vec::new();
    }
    let mut ids: Vec<String> = disc_save_title_ids.to_vec();
    ids.extend(catalogue.iter().filter_map(|id| normalize_serial(id)));
    ids.sort();
    ids.dedup();
    ids
}

/// The absolute path's segments, split at the platform's separator.
fn resolved_segments(path: &Path) -> Vec<String> {
    resolve(path)
        .to_string_lossy()
        .split(MAIN_SEPARATOR)
        .map(str::to_string)
        .collect()
}

/// A synced file of one of the game's save folders (custom paths only keep
/// these).
pub fn is_game_save_file(path: &Path, save_title_ids: &[String]) -> bool {
    let segments = resolved_segments(path);
    find_save_title_index(&segments).is_some_and(|index| {
        save_title_ids.contains(&segments[index + 1]) && is_synced_save_file(&segments[index + 2..])
    })
}

/// Every game folder's `param.sfo` must read (`unverified`), belong to this
/// game (`mismatch`) and boot as its stored SKU (`stale-sku`); then the save
/// title ids they use (sorted). `read_ids` reads a folder's ids
/// ([`disc_ids`]); `catalogue` gives the title ids of the game's versions in
/// the catalogue, asked once, when a folder reads.
///
/// A folder whose title id the catalogue doesn't list for this game is
/// another game, whose saves must not sync under this one (`mismatch`). A
/// game the catalogue lists no title ids for isn't checked.
pub fn inspect_disc_identity(
    game: &Value,
    catalogue: impl FnOnce() -> Vec<String>,
    read_ids: impl Fn(&str) -> Option<DiscIds>,
) -> (DiscIdentityStatus, Vec<String>) {
    let folders = game_folders(game);
    if folders.is_empty() {
        return (DiscIdentityStatus::new("missing"), Vec::new());
    }
    let mut catalogue = Some(catalogue);
    let mut allowed: Vec<String> = Vec::new();
    let mut save_title_ids: Vec<String> = Vec::new();
    for (path, sku) in &folders {
        let Some(ids) = read_ids(path) else {
            return (
                DiscIdentityStatus {
                    status: "unverified",
                    path: Some(path.clone()),
                    title_id: None,
                },
                Vec::new(),
            );
        };
        if let Some(catalogue) = catalogue.take() {
            allowed = catalogue()
                .iter()
                .filter_map(|id| normalize_serial(id))
                .collect();
        }
        if !allowed.is_empty() && !allowed.contains(&ids.title_id) {
            return (
                DiscIdentityStatus {
                    status: "mismatch",
                    path: Some(path.clone()),
                    title_id: Some(ids.title_id),
                },
                Vec::new(),
            );
        }
        if sku.as_deref().and_then(normalize_serial).as_deref() != Some(ids.title_id.as_str()) {
            return (
                DiscIdentityStatus {
                    status: "stale-sku",
                    path: Some(path.clone()),
                    title_id: Some(ids.title_id),
                },
                Vec::new(),
            );
        }
        if !save_title_ids.contains(&ids.save_title_id) {
            save_title_ids.push(ids.save_title_id);
        }
    }
    save_title_ids.sort();
    (DiscIdentityStatus::new("ready"), save_title_ids)
}

/// The error code for a disc status that isn't ready
/// (`cloud_save_shadps4_disc_missing`, `…_unverified`, `…_mismatch`,
/// `…_stale_sku`).
pub fn disc_error_code(status: &str) -> String {
    format!("cloud_save_shadps4_disc_{}", status.replace('-', "_"))
}

fn save_title_id_for_segments<S: AsRef<str>>(segments: &[S]) -> Option<String> {
    let index = find_save_title_index(segments)?;
    is_synced_save_file(&segments[index + 2..]).then(|| segments[index + 1].as_ref().to_string())
}

/// Every file must be a synced file of one of the game's save folders (a
/// custom path's both where it goes locally and as its raw path says)
/// before a merge can restore or delete it.
pub fn assert_snapshot_identity<F: FileIdentity>(
    files: &[F],
    allowed: &HashSet<String>,
    custom_paths: &[CustomPath],
) -> Result<()> {
    for file in files {
        let raw_path = file.raw_path();
        let segments = safe_relative_segments(file.relative_path());
        if raw_path.starts_with("<custom>") {
            let binding = custom_paths.iter().find(|c| c.raw_path == raw_path);
            let destination = match (binding, &segments) {
                (Some(binding), Some(segments)) => {
                    Some(if binding.kind.as_deref() == Some("file") {
                        PathBuf::from(&binding.path)
                    } else {
                        segments
                            .iter()
                            .fold(PathBuf::from(&binding.path), |p, s| p.join(s))
                    })
                }
                _ => None,
            };
            let local_id = destination
                .as_deref()
                .and_then(|d| save_title_id_for_segments(&resolved_segments(d)));
            let raw_id = segments.as_ref().and_then(|segments| {
                let normalized = raw_path.replace('\\', "/");
                let all: Vec<&str> = normalized
                    .split('/')
                    .chain(segments.iter().copied())
                    .collect();
                save_title_id_for_segments(&all)
            });
            match (local_id, raw_id) {
                (Some(local), Some(raw)) if local == raw && allowed.contains(&local) => continue,
                _ => return fail(WRONG_GAME),
            }
        }
        let ok = match (parse_shadps4_save_raw_path(raw_path), &segments) {
            (Some((save_title_id, _)), Some(segments)) => {
                allowed.contains(save_title_id) && is_synced_save_file(segments)
            }
            _ => false,
        };
        if !ok {
            return fail(WRONG_GAME);
        }
    }
    Ok(())
}
