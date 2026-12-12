//! A classics game's discs: adding, removing and selecting them, their
//! labels and their regions.
//!
//! A subscriber's RetroArch ROM change captures the old ROM's saves first
//! and puts them under the new ROM after (cloud saves v2); an RPCS3 disc
//! can't be added or removed while its cloud sync runs.

use std::path::Path;

use hydra_core::library_actions;
use hydra_db::{Db, keys};
use serde_json::{Map, Value, json};

use crate::{known, sku};

#[derive(Clone, Debug, Default)]
pub struct DiscPatch {
    /// Some(None) clears it (null).
    pub selected_disc_path: Option<Option<String>>,
    pub dont_ask_disc_selection: Option<bool>,
    pub platform: Option<Option<String>>,
    pub add_disc: Option<Map<String, Value>>,
    pub remove_disc_path: Option<String>,
}

pub fn update_classics_disc(
    db: &Db,
    shop: &str,
    object_id: &str,
    patch: DiscPatch,
) -> Result<Map<String, Value>, String> {
    let key = keys::game(shop, object_id);
    let Some(Value::Object(stored)) = db.get_in::<Value>(keys::GAMES, &key) else {
        return Err(format!("Game not found: {key}"));
    };
    let cloud_game = hydra_cloud_save::model::GameId::new(shop, object_id);
    let platform = stored.get("platform").and_then(Value::as_str);
    if let Some(disc_provider) = hydra_cloud_save::eligibility::disc_provider(shop, platform)
        && (patch.add_disc.is_some() || patch.remove_disc_path.is_some())
        && hydra_cloud_save::sync::is_sync_active(&cloud_game)
    {
        return Err(format!(
            "cloud_save_{disc_provider}_disc_change_during_sync"
        ));
    }
    let ctx = hydra_cloud_save::ctx::try_ctx();
    let retroarch_saves = || {
        let ctx = ctx.as_ref()?;
        (ctx.can_access() && !ctx.game_running(&cloud_game))
            .then(crate::cloud_save_retroarch::provider)
            .flatten()
    };
    let is_retroarch = |platform: Option<&str>| {
        shop == "launchbox" && known::platform_to_retroarch_platform(platform).is_some()
    };
    let old_selected = stored.get("selectedDiscPath").cloned();
    let selection_changes = patch
        .selected_disc_path
        .as_ref()
        .is_some_and(|s| old_selected != Some(s.clone().map_or(Value::Null, Value::String)));
    if is_retroarch(platform) && (patch.remove_disc_path.is_some() || selection_changes) {
        if let Some(saves) = retroarch_saves() {
            let _ = saves.capture_before_rom_change(&Value::Object(stored.clone()));
        }
    }
    // The added disc's serial is read before the write lock.
    let mut add_disc = patch.add_disc.clone();
    if let Some(add) = add_disc.as_mut() {
        let path = add
            .get("path")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let has_sku = add
            .get("sku")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.is_empty());
        let executable = add.get("isExecutable").and_then(Value::as_bool) == Some(true);
        let hint = patch.platform.clone().flatten().or_else(|| {
            stored
                .get("platform")
                .and_then(Value::as_str)
                .map(str::to_string)
        });
        let system = (!executable)
            .then(|| known::platform_to_system(hint.as_deref()))
            .flatten();
        if let Some(system) = system {
            if !has_sku {
                add.insert(
                    "sku".into(),
                    sku::extract_disc_sku(Path::new(&path), system)
                        .map_or(Value::Null, Value::String),
                );
            }
            // the disc's region (a PS4 dump's CONTENT_ID)
            if let Some(region) = sku::disc_region(Path::new(&path), system) {
                add.insert("region".into(), json!(region));
            }
        }
    }
    let mut result = None;
    library_actions::update_game_record(db, &key, |game| {
        let next = apply_patch(game, patch, add_disc);
        *game = next.clone();
        result = Some(next);
    })
    .map_err(|e| e.to_string())?;
    let next = result.ok_or_else(|| format!("Game not found: {key}"))?;
    let new_selected = next.get("selectedDiscPath");
    if is_retroarch(next.get("platform").and_then(Value::as_str))
        && new_selected
            .and_then(Value::as_str)
            .is_some_and(|s| !s.is_empty())
        && new_selected != old_selected.as_ref()
    {
        if let Some(saves) = retroarch_saves() {
            let _ = saves.materialize_local_saves(&Value::Object(next.clone()));
        }
    }
    Ok(next)
}

fn apply_patch(
    game: &Map<String, Value>,
    patch: DiscPatch,
    add_disc: Option<Map<String, Value>>,
) -> Map<String, Value> {
    let mut discs: Vec<Value> = game
        .get("discs")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let path_of = |d: &Value| d.get("path").and_then(Value::as_str).map(str::to_string);
    if let Some(add) = add_disc {
        let path = add
            .get("path")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        if !discs
            .iter()
            .any(|d| path_of(d).as_deref() == Some(path.as_str()))
        {
            discs.push(Value::Object(add));
        }
    }
    if let Some(remove) = &patch.remove_disc_path
        && let Some(index) = discs
            .iter()
            .position(|d| path_of(d).as_deref() == Some(remove.as_str()))
    {
        discs.remove(index);
    }
    let mut next = game.clone();
    if let Some(remove) = &patch.remove_disc_path
        && game.get("executablePath").and_then(Value::as_str) == Some(remove.as_str())
    {
        next.insert("executablePath".into(), Value::Null);
    }
    if let Some(selected) = patch.selected_disc_path {
        next.insert(
            "selectedDiscPath".into(),
            selected.map_or(Value::Null, Value::String),
        );
    }
    if let Some(dont_ask) = patch.dont_ask_disc_selection {
        next.insert("dontAskDiscSelection".into(), json!(dont_ask));
    }
    if let Some(platform) = patch.platform {
        next.insert(
            "platform".into(),
            platform.map_or(Value::Null, Value::String),
        );
    }
    if let Some(selected) = next
        .get("selectedDiscPath")
        .and_then(Value::as_str)
        .map(str::to_string)
        && !discs
            .iter()
            .any(|d| path_of(d).as_deref() == Some(selected.as_str()))
    {
        let retroarch =
            known::platform_to_retroarch_platform(next.get("platform").and_then(Value::as_str))
                .is_some();
        let first = discs.first().and_then(path_of);
        next.insert(
            "selectedDiscPath".into(),
            if retroarch {
                Value::Null
            } else {
                first.map_or(Value::Null, Value::String)
            },
        );
    }
    next.insert("discs".into(), Value::Array(discs));
    next
}

pub fn strip_extension(name: &str) -> &str {
    match name.rfind('.') {
        Some(index) if index > 0 => &name[..index],
        _ => name,
    }
}

pub fn disc_label(disc: &Map<String, Value>) -> String {
    let text = |k: &str| disc.get(k).and_then(Value::as_str).unwrap_or_default();
    if disc.get("isExecutable").and_then(Value::as_bool) == Some(true) {
        strip_extension(text("fileName")).to_string()
    } else {
        text("label").to_string()
    }
}

pub fn next_disc_label(discs: &[Map<String, Value>]) -> String {
    let count = discs
        .iter()
        .filter(|d| {
            d.get("isExecutable").and_then(Value::as_bool) != Some(true)
                && d.get("recompilationSlug")
                    .and_then(Value::as_str)
                    .is_none_or(str::is_empty)
        })
        .count();
    format!("Disc {}", count + 1)
}

/// A serial's region: "US", "EU", "JP", "KR" or "ASIA".
pub fn sku_region(sku: &str) -> Option<&'static str> {
    let sku = sku.trim().to_uppercase();
    let sony = match sku.get(..4).unwrap_or_default() {
        "SCUS" | "SLUS" | "SCUD" | "SLUD" | "BCUS" | "BLUS" | "BCUD" | "NPUA" | "NPUB" => {
            Some("US")
        }
        "SCES" | "SLES" | "SCED" | "SLED" | "BCES" | "BLES" | "BCED" | "NPEA" | "NPEB" => {
            Some("EU")
        }
        "SCPS" | "SLPS" | "SLPM" | "SIPS" | "PAPX" | "PCPX" | "SRPM" | "BCJS" | "BLJS" | "BLJM"
        | "NPJA" | "NPJB" | "NPJD" => Some("JP"),
        "SCKA" | "SLKA" | "BCKS" | "BLKS" | "BCKD" => Some("KR"),
        "BCAS" | "BLAS" | "NPHA" | "NPHB" => Some("ASIA"),
        _ => None,
    };
    if sony.is_some() {
        return sony;
    }
    let b = sku.as_bytes();
    // UL, UC or NP, the region letter, a letter, an optional `-`, `_`,
    // space or `.`, then five digits
    if b.len() >= 9
        && matches!(&sku[..2], "UL" | "UC" | "NP")
        && b[2].is_ascii_uppercase()
        && b[3].is_ascii_uppercase()
    {
        let rest = &b[4..];
        let digits = match rest.first() {
            Some(b'-' | b'_' | b' ' | b'.') => &rest[1..],
            _ => rest,
        };
        if digits.len() == 5 && digits.iter().all(u8::is_ascii_digit) {
            return match b[2] {
                b'U' => Some("US"),
                b'E' => Some("EU"),
                b'J' => Some("JP"),
                b'K' => Some("KR"),
                b'A' | b'H' => Some("ASIA"),
                _ => None,
            };
        }
    }
    // Dolphin game ids: the 4th character
    if b.len() == 6
        && b.iter()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
    {
        return match b[3] {
            b'B' | b'E' | b'N' => Some("US"),
            b'D' | b'F' | b'H' | b'I' | b'L' | b'M' | b'P' | b'R' | b'S' | b'U' | b'V' | b'X'
            | b'Y' | b'Z' => Some("EU"),
            b'J' => Some("JP"),
            b'K' | b'Q' | b'T' => Some("KR"),
            b'W' => Some("ASIA"),
            _ => None,
        };
    }
    None
}

/// The region stored on the disc (a PS4 dump's, read from its CONTENT_ID),
/// else its serial's.
pub fn disc_region(disc: &Map<String, Value>) -> Option<&'static str> {
    disc.get("region")
        .and_then(Value::as_str)
        .and_then(|r| sku::REGIONS.iter().copied().find(|known| *known == r))
        .or_else(|| {
            disc.get("sku")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .and_then(sku_region)
        })
}

/// The disc-selection-modal order: by first-seen region, then disc number;
/// executables and recompilations go last within their region.
pub fn sort_discs(discs: &[Map<String, Value>]) -> Vec<Map<String, Value>> {
    let region_of = disc_region;
    let mut order: Vec<&str> = Vec::new();
    for disc in discs {
        if let Some(region) = region_of(disc)
            && !order.contains(&region)
        {
            order.push(region);
        }
    }
    let rank = |d: &Map<String, Value>| {
        region_of(d)
            .and_then(|r| order.iter().position(|o| *o == r))
            .unwrap_or(usize::MAX)
    };
    let number = |d: &Map<String, Value>| {
        let special = d.get("isExecutable").and_then(Value::as_bool) == Some(true)
            || d.get("recompilationSlug")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.is_empty());
        if special {
            return u64::MAX;
        }
        let label = d.get("label").and_then(Value::as_str).unwrap_or_default();
        let digits: String = label
            .chars()
            .skip_while(|c| !c.is_ascii_digit())
            .take_while(char::is_ascii_digit)
            .collect();
        digits.parse().unwrap_or(u64::MAX)
    };
    let mut sorted = discs.to_vec();
    sorted.sort_by_key(|d| (rank(d), number(d)));
    sorted
}

/// What [`auto_link_downloaded`] linked.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Linked {
    pub added: usize,
    /// RetroArch ROMs (the RetroArch library stats are refreshed next),
    /// else discs.
    pub retroarch: bool,
}

/// The file itself when it has one of the system's ROM extensions, else
/// the games a ROM folder scan finds (subfolders too).
fn classics_rom_paths(target: &Path, system: &str) -> Vec<String> {
    let Some(binary) = known::known_binary(system) else {
        return Vec::new();
    };
    match std::fs::metadata(target) {
        Ok(meta) if meta.is_file() => {
            let name = target
                .file_name()
                .map(|n| n.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            let extension = name.rfind('.').map(|i| &name[i..]).unwrap_or_default();
            if binary.rom_extensions.contains(&extension) {
                vec![target.to_string_lossy().into_owned()]
            } else {
                Vec::new()
            }
        }
        Ok(_) => crate::scan::scan_rom_folder(target, binary, true, None, |_| {})
            .games
            .into_iter()
            .map(|g| g.primary_path)
            .collect(),
        Err(_) => Vec::new(),
    }
}

/// After a classics download finished or was extracted into `folder`: a
/// RetroArch platform links the ROMs of that platform found there, an
/// emulator system the discs a ROM scan finds, with their SKU. New paths
/// get the next "Disc N" label; the selected disc is set when the game
/// never had one. `None` when it isn't a classics game with a known
/// platform, or the folder is gone.
pub fn auto_link_downloaded(db: &Db, game_key: &str, folder: &Path) -> Option<Linked> {
    let game: Map<String, Value> = db.get_in(keys::GAMES, game_key)?;
    if game.get("shop").and_then(Value::as_str) != Some("launchbox") {
        return None;
    }
    let platform = game.get("platform").and_then(Value::as_str);
    let retroarch = known::platform_to_retroarch_platform(platform);
    let system = known::platform_to_system(platform);
    if (retroarch.is_none() && system.is_none()) || !folder.exists() {
        return None;
    }
    // (path, sku, region): RetroArch ROMs carry no SKU; the SKUs are read
    // one disc at a time, the regions after
    let found: Vec<(String, Option<String>, Option<&str>)> = if let Some(platform) = retroarch {
        let input = crate::import::FolderInput {
            path: folder.to_string_lossy().into_owned(),
            scan_subfolders: true,
        };
        crate::retroarch_import::scan_folder(&input, &std::sync::atomic::AtomicBool::new(false))
            .into_iter()
            .filter(|rom| rom.platform == platform)
            .map(|rom| (rom.primary_path, None, None))
            .collect()
    } else {
        let system = system?;
        // only the paths the game doesn't have yet are read for their SKU
        // and region
        let linked: Vec<&str> = game
            .get("discs")
            .and_then(Value::as_array)
            .map(|discs| {
                discs
                    .iter()
                    .filter_map(|d| d.get("path").and_then(Value::as_str))
                    .collect()
            })
            .unwrap_or_default();
        let skus: Vec<(String, Option<String>)> = classics_rom_paths(folder, system)
            .into_iter()
            .filter(|path| !linked.contains(&path.as_str()))
            .map(|path| {
                let sku = sku::extract_disc_sku(Path::new(&path), system);
                (path, sku)
            })
            .collect();
        skus.into_iter()
            .map(|(path, sku)| {
                let region = sku::disc_region(Path::new(&path), system);
                (path, sku, region)
            })
            .collect()
    };
    let has = |discs: &[Map<String, Value>], path: &str| {
        discs
            .iter()
            .any(|d| d.get("path").and_then(Value::as_str) == Some(path))
    };
    let mut added = 0;
    let updated = library_actions::update_game_record(db, game_key, |game| {
        let mut discs: Vec<Map<String, Value>> = game
            .get("discs")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|d| d.as_object().cloned()).collect())
            .unwrap_or_default();
        for (path, sku, region) in &found {
            if has(&discs, path) {
                continue;
            }
            let file_name = Path::new(path)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let label = next_disc_label(&discs);
            let mut disc = Map::new();
            disc.insert("path".into(), json!(path));
            disc.insert("label".into(), json!(label));
            disc.insert("fileName".into(), json!(file_name));
            disc.insert("sku".into(), json!(sku));
            if let Some(region) = region {
                disc.insert("region".into(), json!(region));
            }
            discs.push(disc);
            added += 1;
        }
        if added == 0 {
            return;
        }
        if !game.contains_key("selectedDiscPath") {
            let selected = discs
                .iter()
                .find(|d| {
                    d.get("recompilationSlug")
                        .and_then(Value::as_str)
                        .is_none_or(str::is_empty)
                })
                .or(discs.first())
                .and_then(|d| d.get("path").cloned())
                .unwrap_or(Value::Null);
            game.insert("selectedDiscPath".into(), selected);
        }
        game.insert(
            "discs".into(),
            Value::Array(discs.into_iter().map(Value::Object).collect()),
        );
    });
    if let Err(error) = updated {
        log::error!("[GameFilesManager] Error auto-linking classics discs: {game_key}: {error}");
        return None;
    }
    if added > 0 {
        log::info!(
            "[GameFilesManager] Auto-linked {added} {} for {game_key}",
            if retroarch.is_some() {
                "ROM(s)"
            } else {
                "disc(s)"
            }
        );
    }
    Some(Linked {
        added,
        retroarch: retroarch.is_some(),
    })
}
