//! Euro Truck Simulator 2 (Steam 227300).
//!
//! Profiles live in `Documents/Euro Truck Simulator 2/profiles/<hex name>/` or, with Steam
//! Cloud, in `<steam>/remote/profiles/<hex name>/`. A profile folder holds `profile.sii` (the
//! profile list's summary: names, cached XP and distance, `user_data`), `album/landmarks.sii`
//! (photo trophies), `academy/academy_book_states.sii` (Driving Academy),
//! `tutorial_hint_data.sii` (in-game hints seen) and one folder per save
//! under `save/` (`1`, `autosave`, `autosave_drive_3`, `multiplayer_backup`, ...), each with
//! `info.sii` (the load menu's summary) and `game.sii` (the whole economy). Every one is an SII
//! unit file, see `formats::scs_sii`; the game writes saves encrypted (`ScsC`), `game.sii` as
//! binary SII and the rest as text.
//!
//! Every save is emitted with its `info.sii` summary and the economy's counters. The lists
//! (cities, garages, trucks, drivers, deliveries, ...) are emitted for each profile's newest
//! save only: the other saves are earlier states of the same career.
//!
//! Steam emulators that Hydra also backs up keep the game's Steam achievements and stats in
//! their own files (Goldberg and GSE `achievements.json` and `stats/`, RUNE `achievements.ini`
//! and `stats.ini`, OnlineFix `Stats/*.ini`); those are read too.
//!
//! Field meanings come from these public sources (facts only, no code copied):
//! - leonlarsson/truck-save-editor (MIT): delivery log `params[]` positions, level steps, skill
//!   maxima (truck 6, coach 3), coach skill names, viewpoint states, `*_by_mode` order, offence
//!   order, World of Trucks login fields.
//! - LIPtoH/TS-SE-Tool (Apache-2.0): `user_data[]` positions of `profile.sii`, garage statuses,
//!   the ETS2 level steps.
//! - The corpus itself: every class and field name (binary SII declares them), version
//!   differences, and the cross-checks noted where used.

mod achievements;
mod profile;
mod save;
mod tables;

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::Value;

use crate::{Game, SaveFile};

pub const GAME: Game = Game {
    slug: "euro-truck-simulator-2",
    contract_version: 1,
    steam_app_ids: &["227300"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// Real files: `game.sii` up to about 5 MiB encrypted, the rest far smaller.
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
/// A profile keeps a few dozen saves; more is not a real profile.
const MAX_SAVES: usize = 256;
const MAX_PROFILES: usize = 64;

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub profiles: Vec<Profile>,
    /// Achievement and stat files of Steam emulators, one entry per file set.
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    pub steam_achievements: Vec<achievements::SteamAchievements>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    /// The profile folder, relative to the save location.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub folder: String,
    pub location: Location,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub info: Option<profile::ProfileInfo>,
    /// Every save folder, newest first.
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub saves: Vec<save::Save>,
    /// The distinct `dependencies[]` lists of the saves' `info.sii` (DLC and mods each save
    /// needs); a save's `info.dependencySet` indexes this.
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 256), inner(length(max = 4096)))
    )]
    pub dependency_sets: Vec<Vec<save::Dependency>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub photo_album: Option<profile::PhotoAlbum>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub academy: Option<profile::Academy>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tutorial_hints: Option<profile::TutorialHints>,
}

/// Where the profile folder is kept.
#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Location {
    /// `Documents/Euro Truck Simulator 2/profiles`.
    Documents,
    /// `remote/profiles` of a Steam (or Steam emulator) user folder: Steam Cloud profiles.
    SteamCloud,
    Other,
}

#[derive(Default)]
struct Group<'a> {
    location: Option<Location>,
    profile: Option<&'a SaveFile>,
    profile_backup: Option<&'a SaveFile>,
    album: Option<&'a SaveFile>,
    academy: Option<&'a SaveFile>,
    tutorial: Option<&'a SaveFile>,
    saves: BTreeMap<String, SlotFiles<'a>>,
}

#[derive(Default)]
struct SlotFiles<'a> {
    game: Option<&'a SaveFile>,
    info: Option<&'a SaveFile>,
    game_backup: Option<&'a SaveFile>,
    info_backup: Option<&'a SaveFile>,
}

/// Keeps the newer of two copies of one file.
fn newer<'a>(slot: &mut Option<&'a SaveFile>, file: &'a SaveFile) {
    if slot.is_none_or(|current| file.modified_at_ms > current.modified_at_ms) {
        *slot = Some(file);
    }
}

fn location(file: &SaveFile, folder: &str) -> Location {
    if folder.starts_with("remote/profiles/") || folder.contains("/remote/profiles/") {
        Location::SteamCloud
    } else if file.raw_path.ends_with("Euro Truck Simulator 2/profiles") {
        Location::Documents
    } else {
        Location::Other
    }
}

/// Where a file belongs: its profile folder and what it is.
enum Place<'p> {
    Profile,
    ProfileBackup,
    Album,
    Academy,
    TutorialHints,
    Save { slot: &'p str, file: SlotFile },
}

#[derive(Clone, Copy)]
enum SlotFile {
    Game,
    Info,
    GameBackup,
    InfoBackup,
}

fn place(relative: &str) -> Option<(&str, Place<'_>)> {
    let (dir, name) = relative.rsplit_once('/')?;
    match name {
        "profile.sii" => return Some((dir, Place::Profile)),
        "profile.bak.sii" | "profile_backup.sii" => return Some((dir, Place::ProfileBackup)),
        "landmarks.sii" => return Some((dir.strip_suffix("/album")?, Place::Album)),
        "academy_book_states.sii" => return Some((dir.strip_suffix("/academy")?, Place::Academy)),
        "tutorial_hint_data.sii" => return Some((dir, Place::TutorialHints)),
        "game.sii" | "info.sii" | "game_backup.sii" | "info_backup.sii" => {}
        _ => return None,
    }
    let (save_dir, slot) = dir.rsplit_once('/')?;
    let folder = save_dir.strip_suffix("/save")?;
    if folder.is_empty() || slot.is_empty() {
        return None;
    }
    Some((
        folder,
        Place::Save {
            slot,
            file: match name {
                "game.sii" => SlotFile::Game,
                "info.sii" => SlotFile::Info,
                "game_backup.sii" => SlotFile::GameBackup,
                _ => SlotFile::InfoBackup,
            },
        },
    ))
}

fn parse(files: &[SaveFile]) -> Option<Value> {
    let mut groups: BTreeMap<(&str, &str), Group> = BTreeMap::new();
    for file in files {
        if file.size > MAX_FILE_BYTES {
            continue;
        }
        let Some((folder, place)) = place(&file.relative_path) else {
            continue;
        };
        let group = groups.entry((&file.raw_path, folder)).or_default();
        group.location.get_or_insert_with(|| location(file, folder));
        match place {
            Place::Profile => newer(&mut group.profile, file),
            Place::ProfileBackup => newer(&mut group.profile_backup, file),
            Place::Album => newer(&mut group.album, file),
            Place::Academy => newer(&mut group.academy, file),
            Place::TutorialHints => newer(&mut group.tutorial, file),
            Place::Save { slot, file: kind } => {
                if group.saves.len() >= MAX_SAVES && !group.saves.contains_key(slot) {
                    continue;
                }
                let entry = group.saves.entry(slot.to_owned()).or_default();
                let target = match kind {
                    SlotFile::Game => &mut entry.game,
                    SlotFile::Info => &mut entry.info,
                    SlotFile::GameBackup => &mut entry.game_backup,
                    SlotFile::InfoBackup => &mut entry.info_backup,
                };
                newer(target, file);
            }
        }
    }

    let mut profiles = Vec::new();
    for ((_, folder), group) in groups.into_iter().take(MAX_PROFILES) {
        let info = group
            .profile
            .and_then(profile::read_profile)
            .or_else(|| group.profile_backup.and_then(profile::read_profile));
        let (saves, dependency_sets) = save::read_saves(&group.saves);
        let photo_album = group.album.and_then(profile::read_album);
        let academy = group.academy.and_then(profile::read_academy);
        let tutorial_hints = group.tutorial.and_then(profile::read_tutorial_hints);
        if info.is_none()
            && saves.is_empty()
            && photo_album.is_none()
            && academy.is_none()
            && tutorial_hints.is_none()
        {
            continue;
        }
        profiles.push(Profile {
            folder: folder.to_owned(),
            location: group.location.unwrap_or(Location::Other),
            info,
            saves,
            dependency_sets,
            photo_album,
            academy,
            tutorial_hints,
        });
    }
    let steam_achievements = achievements::read(files);
    if profiles.is_empty() && steam_achievements.is_empty() {
        return None;
    }
    serde_json::to_value(Document {
        profiles,
        steam_achievements,
    })
    .ok()
}

/// Rounds a finite float to `places` decimals; `None` for NaN and infinities, which JSON cannot
/// carry.
fn round(value: f64, places: i32) -> Option<f64> {
    if !value.is_finite() {
        return None;
    }
    let scale = 10f64.powi(places);
    Some((value * scale).round() / scale)
}

/// A Unix time in seconds as the game writes it (a u32); `None` outside that range.
fn unix_seconds(value: i64) -> Option<i64> {
    (0..=i64::from(u32::MAX)).contains(&value).then_some(value)
}

/// A 0-1 ratio as a 0-100 percentage with two decimals.
fn percent(ratio: f64) -> Option<f64> {
    round(ratio * 100.0, 2)
}
