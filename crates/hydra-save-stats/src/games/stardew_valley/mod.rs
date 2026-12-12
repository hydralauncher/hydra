//! Stardew Valley (Steam 413150).
//!
//! `%AppData%/StardewValley/Saves/<Farmer>_<gameId>/` holds one farm: the
//! full save `<Farmer>_<gameId>` (.NET `XmlSerializer` output of `SaveGame`,
//! 2 to 10 MiB of plain UTF-8 XML, no compression, no checksum),
//! `SaveGameInfo` (the host `Farmer` alone, for the load menu) and the
//! previous day's copies `<Farmer>_<gameId>_old` and `SaveGameInfo_old`.
//! Saves from 1.2 to 1.6 share the format with these differences: 1.6 keeps
//! farmhands in `<farmhands>` and stats in `stats/Values`; 1.3 to 1.5 keep
//! farmhands inside their cabin and one element per stat; 1.2 and older
//! keep `stats` at the root and friendships as `<friendships>` arrays.
//! Crack emulators next to the game store Steam achievements in their own
//! files (Goldberg `achievements.json`, CODEX `achievements.ini`, OnlineFix
//! `Stats/Achievements.ini`); those are read too.
//!
//! Sources (facts only, no code copied):
//! - stardew-checkup, github.com/MouseyPounds/stardew-checkup (MIT): element
//!   names per version, perfection, grandpa, monster slayer, stardrop,
//!   walnut, island upgrade and special order rules, and the id lists in
//!   `tables.rs`.
//! - The Stardew Valley wiki (stardewvalleywiki.com, CC BY-NC-SA, facts
//!   only): Modding:Achievement data keys, skill and mastery curves, limits.
//! - The corpus itself for element presence across versions.

mod document;
mod emulator;
mod farmer;
mod items;
mod production;
mod read;
mod storage;
mod tables;
mod world;

use serde_json::Value;

use crate::formats::xml;
use crate::{Game, SaveFile};
use read::El;

pub use document::*;

pub const GAME: Game = Game {
    slug: "stardew-valley",
    contract_version: 1,
    steam_app_ids: &["413150"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// The largest save seen is about 10 MiB; heavily modded farms can grow far
/// bigger, so this stays well above that.
const MAX_SAVE_BYTES: u64 = 48 * 1024 * 1024;
const MAX_INFO_BYTES: u64 = 8 * 1024 * 1024;
const MAX_SAVES: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Main,
    MainOld,
    Info,
    InfoOld,
    /// The Quick Save mod's mid-day copy of the farm (`Quicksave`).
    Quicksave,
}

struct Candidate<'f> {
    file: &'f SaveFile,
    kind: Kind,
}

fn classify(file: &SaveFile) -> Option<Candidate<'_>> {
    let raw = file.raw_path.to_ascii_lowercase();
    if !raw.contains("stardewvalley") || !(raw.ends_with("/saves") || raw.contains("/saves/")) {
        return None;
    }
    let name = file.file_name();
    let kind = match name {
        "SaveGameInfo" => Kind::Info,
        "SaveGameInfo_old" => Kind::InfoOld,
        "Quicksave" => Kind::Quicksave,
        _ => {
            if name.contains('.') {
                return None;
            }
            let (stem, old) = match name.strip_suffix("_old") {
                Some(stem) => (stem, true),
                None => (name, false),
            };
            // The game names saves `<farmer>_<digits>`.
            let (_, digits) = stem.rsplit_once('_')?;
            if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            if old { Kind::MainOld } else { Kind::Main }
        }
    };
    Some(Candidate { file, kind })
}

fn parse(files: &[SaveFile]) -> Option<Value> {
    let candidates: Vec<Candidate<'_>> = files.iter().filter_map(classify).collect();
    let in_folder = |kind: Kind, folder: &str| {
        candidates
            .iter()
            .find(|c| c.kind == kind && c.file.parent_dir() == folder)
            .map(|c| c.file)
    };

    // One save per main file name; when a folder copy repeats a save, keep
    // the copy in the folder the game loads it from, else the newest.
    let mut mains: Vec<&SaveFile> = Vec::new();
    for candidate in candidates.iter().filter(|c| c.kind == Kind::Main) {
        let file = candidate.file;
        let in_own_folder = |f: &SaveFile| f.parent_dir().ends_with(f.file_name());
        match mains.iter_mut().find(|m| m.file_name() == file.file_name()) {
            Some(existing) => {
                if (in_own_folder(file), file.modified_at_ms)
                    > (in_own_folder(existing), existing.modified_at_ms)
                {
                    *existing = file;
                }
            }
            None => mains.push(file),
        }
    }

    let mut saves: Vec<Save> = Vec::new();
    for main in mains.iter().take(MAX_SAVES) {
        let folder = main.parent_dir();
        let old = candidates
            .iter()
            .find(|c| {
                c.kind == Kind::MainOld
                    && c.file.parent_dir() == folder
                    && c.file.file_name().strip_suffix("_old") == Some(main.file_name())
            })
            .map(|c| c.file);
        if let Some(save) = read_save(main, "save", in_folder(Kind::Info, folder), old) {
            saves.push(save);
        }
    }
    // A folder whose main save is missing: the previous day's full copy
    // still holds the farm, else `SaveGameInfo` still holds the farmer.
    let mut orphan_folders: Vec<&str> = Vec::new();
    for candidate in &candidates {
        let folder = candidate.file.parent_dir();
        let has_main = candidates
            .iter()
            .any(|c| c.kind == Kind::Main && c.file.parent_dir() == folder);
        if matches!(candidate.kind, Kind::MainOld | Kind::Info)
            && !has_main
            && !orphan_folders.contains(&folder)
        {
            orphan_folders.push(folder);
        }
    }
    for folder in orphan_folders {
        if saves.len() >= MAX_SAVES {
            break;
        }
        let info = in_folder(Kind::Info, folder);
        let save = match in_folder(Kind::MainOld, folder) {
            Some(old) => read_save(old, "previous_day", info, None),
            None => info.and_then(read_info_only),
        };
        saves.extend(save);
    }
    for quicksave in candidates.iter().filter(|c| c.kind == Kind::Quicksave) {
        if saves.len() >= MAX_SAVES {
            break;
        }
        saves.extend(read_save(quicksave.file, "quicksave", None, None));
    }

    let emulator_achievements = emulator::read(files);
    if saves.is_empty() && emulator_achievements.is_none() {
        return None;
    }
    serde_json::to_value(Document {
        saves,
        emulator_achievements,
    })
    .ok()
}

fn read_bytes(file: &SaveFile, limit: u64) -> Option<Vec<u8>> {
    if file.size > limit {
        return None;
    }
    file.read().ok()
}

fn read_save(
    file: &SaveFile,
    source: &'static str,
    info: Option<&SaveFile>,
    old: Option<&SaveFile>,
) -> Option<Save> {
    let bytes = read_bytes(file, MAX_SAVE_BYTES)?;
    let doc = xml::parse(&bytes)?;
    let root = doc.root()?;
    if root.name() != "SaveGame" {
        return None;
    }
    let mut save = world::read_save_game(root, file, source, doc.element_count())?;

    if let Some(info) = info.and_then(|f| read_bytes(f, MAX_INFO_BYTES)) {
        save.format.has_save_game_info = true;
        // `SaveGameInfo` is today's; a `previous_day` save cannot match it.
        if let Some(farmer) = (source == "save")
            .then(|| xml::parse(&info))
            .flatten()
            .as_ref()
            .and_then(|doc| doc.root())
            .filter(|root| root.name() == "Farmer")
        {
            save.format.save_game_info_matches = Some(info_matches(farmer, root));
        }
    }
    if let Some(old) = old {
        save.backup = read_backup(old);
    }
    if let Some(backup) = &save.backup {
        let host_days = save
            .players
            .first()
            .and_then(|p| farmer::stat(&p.stats, "daysPlayed"));
        save.checks.backup_is_older = host_days
            .zip(backup.days_played)
            .map(|(now, then)| then <= now);
    }
    Some(save)
}

/// The load-menu copy must agree with the host inside the full save.
fn info_matches(info: El<'_, '_>, root: El<'_, '_>) -> bool {
    let Some(player) = root.child("player") else {
        return false;
    };
    [
        "name",
        "money",
        "totalMoneyEarned",
        "millisecondsPlayed",
        "farmName",
    ]
    .iter()
    .all(|field| read::text(info, field) == read::text(player, field))
}

fn read_backup(file: &SaveFile) -> Option<Backup> {
    let bytes = read_bytes(file, MAX_SAVE_BYTES)?;
    let doc = xml::parse(&bytes)?;
    let root = doc.root()?;
    let player = root.child("player")?;
    let stats = root.child("player").and_then(|p| p.child("stats"));
    let days_played = stats
        .and_then(|s| {
            read::string_num_dict::<u32>(s.child("Values"), 4096)
                .into_iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("daysPlayed"))
                .map(|(_, v)| v)
        })
        .or_else(|| stats.and_then(|s| read::num(s, "daysPlayed")))
        .or_else(|| root.child("stats").and_then(|s| read::num(s, "daysPlayed")));
    Some(Backup {
        file: file.relative_path.clone(),
        file_modified_at_ms: file.modified_at_ms,
        date: GameDate::from_parts(
            read::num(root, "year"),
            read::text(root, "currentSeason").map(|s| season_index(&s)),
            read::num(root, "dayOfMonth"),
        ),
        days_played,
        money: read::num(player, "money"),
        total_money_earned: read::num(player, "totalMoneyEarned"),
        play_time_seconds: read::num::<u64>(player, "millisecondsPlayed").map(|ms| ms / 1000),
    })
}

fn read_info_only(file: &SaveFile) -> Option<Save> {
    let bytes = read_bytes(file, MAX_INFO_BYTES)?;
    let doc = xml::parse(&bytes)?;
    let root = doc.root()?;
    if root.name() != "Farmer" {
        return None;
    }
    let player = farmer::read_player(root, 0, None);
    Some(Save {
        file: file.relative_path.clone(),
        source: "save_game_info",
        file_modified_at_ms: file.modified_at_ms,
        saved_at_ms: player.saved_at_ms,
        game_version: player.game_version.clone(),
        format: Format {
            era: era(player.game_version.as_deref(), root),
            file_bytes: file.size,
            element_count: u32::try_from(doc.element_count()).unwrap_or(u32::MAX),
            has_save_game_info: true,
            save_game_info_matches: None,
            unknown_location_types: Vec::new(),
        },
        farm: None,
        world: None,
        storage: None,
        production: None,
        perfection: None,
        grandpa: None,
        backup: None,
        checks: SaveChecks::default(),
        players: vec![player],
    })
}

/// Which save layout the file uses.
fn era(version: Option<&str>, root: El<'_, '_>) -> &'static str {
    if let Some(version) = version {
        let mut parts = version.split('.').filter_map(|p| p.parse::<u32>().ok());
        let (major, minor) = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
        return match (major, minor) {
            (1, 6..) | (2.., _) => "1.6",
            (1, 5) => "1.5",
            (1, 4) => "1.4",
            (1, 3) => "1.3",
            _ => "pre_1.3",
        };
    }
    if read::flag(root, "hasApplied1_4_UpdateChanges") == Some(true) {
        "1.4"
    } else if read::flag(root, "hasApplied1_3_UpdateChanges") == Some(true) {
        "1.3"
    } else {
        "pre_1.3"
    }
}

pub(crate) fn season_index(name: &str) -> i64 {
    match name.trim().to_ascii_lowercase().as_str() {
        "spring" | "0" => 0,
        "summer" | "1" => 1,
        "fall" | "2" => 2,
        "winter" | "3" => 3,
        _ => -1,
    }
}

const SEASONS: [&str; 4] = ["spring", "summer", "fall", "winter"];

impl GameDate {
    pub(crate) fn from_parts(
        year: Option<i64>,
        season: Option<i64>,
        day: Option<i64>,
    ) -> Option<Self> {
        let year = u32::try_from(year?).ok().filter(|y| *y >= 1)?;
        let season_id = usize::try_from(season?).ok()?;
        let season = *SEASONS.get(season_id)?;
        let day = u32::try_from(day?).ok().filter(|d| (1..=28).contains(d))?;
        let total_days = (u64::from(year) - 1) * 112 + season_id as u64 * 28 + u64::from(day);
        Some(GameDate {
            year,
            season,
            day,
            total_days: u32::try_from(total_days).ok()?,
        })
    }

    /// A `WorldDate` element (`Year`, `Season` as a name or number, `DayOfMonth`).
    pub(crate) fn from_world_date(el: El<'_, '_>) -> Option<Self> {
        let season = read::text(el, "Season").map(|s| season_index(&s));
        Self::from_parts(read::num(el, "Year"), season, read::num(el, "DayOfMonth"))
    }
}
