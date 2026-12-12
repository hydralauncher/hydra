//! Geometry Dash (Steam 322170).
//!
//! The game keeps its data in `%LocalAppData%/GeometryDash`:
//! `CCGameManager.dat` (stats, progress, unlocks, settings and the account
//! login) and `CCLocalLevels.dat` (levels and lists the player made). Recent
//! versions also write `CCGameManager2.dat` and `CCLocalLevels2.dat` backups.
//! Each file is RobTop's plist XML, gzipped, URL-safe base64 encoded and XORed
//! with 0x0B (see `codec.rs`). There is no checksum over the content; only the
//! gzip CRC-32, which any editor recomputes.
//!
//! The account block (`GJA_001`..`GJA_005`: user name, password or GJP2 hash,
//! account id, session id), `playerName`, `playerUserID`, `playerUDID`,
//! `secretNumber`, followed creators and level creator names are never read
//! into the document.
//!
//! Sources (facts only, no code copied):
//! - gd-docs, github.com/wyliemaster/gddocs (MIT): container, every key
//!   family (`GS_*`, `GLM_*`, `LLM_*`, `valueKeeper`), level keys,
//!   achievement ids, quest and chest objects, special chest ids, the
//!   leaderboard seed formula. Where the save disagrees (gd-docs swaps
//!   `GS_3`/`GS_4`; `GS_5` holds every pack, not only completed ones), the
//!   save wins.
//! - gd.py, github.com/nekitdev/gd.py (MIT): `GS_completed` prefixes, icon
//!   unlock prefixes, `unlockValueKeeper` names, the weekly id offset.
//! - slideglide/More-Garage-Stats (MIT) and other Geode mods: the shard stat
//!   order (16 shadow, 17 poison, 18 fire, 19 ice, 20 lava), 21 demon keys,
//!   42 insane levels, 43 gold keys.
//! - Geometry Dash Wiki (CC-BY-SA, facts only): level stars, collectible
//!   totals and caps.
//! - geode-sdk/bindings and iArtie/GD-2.2081-Decompiled (no license, facts
//!   only): how stats 5, 6, 8, 28 and 42 and `GS_20` are added up, which the
//!   `checks` rebuild.

mod catalog;
mod codec;
mod levels;
mod local;
mod profile;
mod tables;

use serde::Serialize;
use serde_json::Value;

use crate::{Game, SaveFile};

pub const GAME: Game = Game {
    slug: "geometry-dash",
    contract_version: 1,
    steam_app_ids: &["322170"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// Every RobTop save file found, read or not.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 8)))]
    pub files: Vec<FileInfo>,
    /// From `CCGameManager.dat` (or its backup when the main file is unreadable).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<profile::Profile>,
    /// From `CCLocalLevels.dat` (or its backup).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub local_levels: Option<local::LocalLevels>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FileInfo {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["game_manager", "game_manager_backup", "local_levels", "local_levels_backup"])))]
    pub role: &'static str,
    /// This file fed `profile` or `localLevels`.
    pub used: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000i64))
    )]
    pub file_modified_at_ms: Option<i64>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub size_bytes: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["xor_base64_gzip", "plain_xml"])))]
    pub encoding: Option<&'static str>,
    /// Inflated XML size.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub xml_bytes: Option<u64>,
    /// Gzip CRC-32 and size trailer match the inflated XML.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gzip_crc_valid: Option<bool>,
    /// The data ended before the root dict closed.
    pub truncated: bool,
    /// The `gjver` attribute of `<plist>`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub gjver: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub unknown_tags: Option<u32>,
}

/// Real files stay under a few MiB for the game manager; local levels of a
/// prolific creator reach tens of MiB. `SaveFile::read` caps at 64 MiB.
const MAX_FILE_BYTES: u64 = crate::source::MAX_READ_BYTES;

struct Candidate<'a> {
    file: &'a SaveFile,
    role: &'static str,
}

fn role(file: &SaveFile) -> Option<&'static str> {
    // Only files at the save root; Geode and mod folders hold their own copies.
    if !file.parent_dir().is_empty() {
        return None;
    }
    match file.file_name().to_ascii_lowercase().as_str() {
        "ccgamemanager.dat" => Some("game_manager"),
        "ccgamemanager2.dat" => Some("game_manager_backup"),
        "cclocallevels.dat" => Some("local_levels"),
        "cclocallevels2.dat" => Some("local_levels_backup"),
        _ => None,
    }
}

fn parse(files: &[SaveFile]) -> Option<Value> {
    let mut candidates: Vec<Candidate<'_>> = files
        .iter()
        .filter_map(|file| {
            Some(Candidate {
                file,
                role: role(file)?,
            })
        })
        .collect();
    if candidates.is_empty() {
        return None;
    }
    candidates.sort_by_key(|candidate| match candidate.role {
        "game_manager" => 0,
        "game_manager_backup" => 1,
        "local_levels" => 2,
        _ => 3,
    });
    candidates.truncate(8);

    let mut infos = Vec::new();
    let mut profile = None;
    let mut local_levels = None;
    for candidate in &candidates {
        let file = candidate.file;
        let is_manager = candidate.role.starts_with("game_manager");
        let mut info = FileInfo {
            file: file.relative_path.clone(),
            role: candidate.role,
            used: false,
            file_modified_at_ms: file.modified_at_ms,
            size_bytes: file.size,
            encoding: None,
            xml_bytes: None,
            gzip_crc_valid: None,
            truncated: false,
            gjver: None,
            unknown_tags: None,
        };
        let wanted = if is_manager {
            profile.is_none()
        } else {
            local_levels.is_none()
        };
        // Backups are decoded only when the main file gave nothing.
        if wanted
            && file.size <= MAX_FILE_BYTES
            && let Some(decoded) = file.read().ok().and_then(|raw| codec::decode(&raw))
        {
            info.encoding = Some(decoded.encoding);
            info.xml_bytes = Some(decoded.xml.len() as u64);
            info.gzip_crc_valid = decoded.gzip_crc_valid;
            info.truncated = decoded.truncated;
            if let Some(plist) = codec::parse_plist(&decoded.xml) {
                info.gjver = plist.gjver.clone();
                info.unknown_tags = Some(plist.unknown_tags);
                info.truncated |= plist.truncated;
                if is_manager {
                    profile = profile::read(file, &plist.root);
                    info.used = profile.is_some();
                } else {
                    local_levels = local::read(file, &plist.root);
                    info.used = local_levels.is_some();
                }
            }
        }
        infos.push(info);
    }
    if profile.is_none() && local_levels.is_none() {
        return None;
    }
    serde_json::to_value(Document {
        files: infos,
        profile,
        local_levels,
    })
    .ok()
}
