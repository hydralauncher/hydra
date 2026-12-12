//! The two account-wide files: `PersistentData.sav` and `UcaSave.sav`.
//!
//! `PersistentData.sav` is a GVAS of class
//! `/Script/SHProto.SHPersistentSaveData`: tagged properties
//! (`bHasEverFinishedGame`, the `bHasSeen<Ending>Ending` flags,
//! `LastPlaythroughId`, ...), the object guid flag, then the game's
//! playthrough block: `_DTP`, u32 1, u32 entry count; per entry an FString
//! key (`Game`), `GDTP`, u32 1, u32 record count, and per record a tagged
//! property list (`PlaythroughId`, `DateTime`, `DeathCount`,
//! `bIsNewGamePlus`) with its object guid flag. Every real file parses to
//! its last byte this way.
//!
//! `UcaSave.sav` is a GVAS header of class
//! `/Script/UCA.AchievementsSaveObject` followed by a `VHCA` block instead of
//! tagged properties: u32 version 1; achievements (FString id, the id again,
//! u32 unlocked); int counters (FString, u32 value, thresholds); float
//! counters (FString, f32, thresholds); collections (FString, u32 count,
//! count 16-byte entries, thresholds); thresholds are a u32 count of
//! (FString achievement, u32). Every real file parses to its last byte. Only
//! the achievements reach the document: the counters stop at their
//! achievement's target (`MeleeKills` stays at 75) and the collections are
//! achievement progress the game can reset.

use super::GUID_BYTES;
use super::document::{
    Achievements, Ending, Failure, MAX_ACHIEVEMENTS, MAX_ENDINGS, MAX_PLAYTHROUGHS,
};
use crate::bytes::Reader;
use crate::formats::gvas::{self, Property};

/// The GVAS save class of `PersistentData.sav`.
pub const PERSISTENT_CLASS: &str = "/Script/SHProto.SHPersistentSaveData";
/// The GVAS save class of `UcaSave.sav`.
pub const ACHIEVEMENTS_CLASS: &str = "/Script/UCA.AchievementsSaveObject";
/// The playthrough block's magic, after the tagged properties.
const PLAYTHROUGHS_MAGIC: &[u8] = b"_DTP";
/// The u32 after `_DTP`; 1 on every real save.
const PLAYTHROUGHS_VERSION: u32 = 1;
/// The magic of each entry of the playthrough block, after its key.
const ENTRY_MAGIC: &[u8] = b"GDTP";
/// The u32 after `GDTP`; 1 on every real save.
const ENTRY_VERSION: u32 = 1;
/// The key of the entry that holds the playthrough records.
const GAME_ENTRY: &str = "Game";
/// Entries in the playthrough block (one, `Game`, on real saves).
const MAX_ENTRIES: u32 = 16;
/// The `UcaSave.sav` block's magic, right after the GVAS header.
const VHCA_MAGIC: &[u8] = b"VHCA";
/// The u32 after `VHCA`; 1 on every real save.
const VHCA_VERSION: u32 = 1;
/// The bytes of one collection entry in the `VHCA` block.
const COLLECTION_ENTRY_BYTES: usize = 16;
/// Achievements, counters or collections per `VHCA` section.
const MAX_ITEMS: u32 = 128;
/// Thresholds per `VHCA` counter or collection.
const MAX_THRESHOLDS: u32 = 128;

/// The `bHasSeen<Ending>Ending` flags, in `ESHEndingType` order.
const ENDING_FLAGS: [(&str, Ending); MAX_ENDINGS] = [
    ("bHasSeenLeaveEnding", Ending::Leave),
    ("bHasSeenInWaterEnding", Ending::InWater),
    ("bHasSeenMariaEnding", Ending::Maria),
    ("bHasSeenTrueLeaveEnding", Ending::TrueLeave),
    ("bHasSeenTrueInWaterEnding", Ending::TrueInWater),
    ("bHasSeenRebirthEnding", Ending::Rebirth),
    ("bHasSeenDogEnding", Ending::Dog),
    ("bHasSeenUfoEnding", Ending::Ufo),
];

pub struct Persistent {
    pub finished: bool,
    pub endings: Vec<Ending>,
    pub last_playthrough: Option<[u8; GUID_BYTES]>,
    pub records: Vec<Record>,
}

pub struct Record {
    pub id: Option<[u8; GUID_BYTES]>,
    pub started_ticks: Option<i64>,
    pub deaths: u32,
    pub new_game_plus: bool,
}

fn find<'a>(properties: &'a [Property], name: &str) -> Option<&'a Property> {
    properties
        .iter()
        .find(|property| property.array_index == 0 && property.name == name)
}

fn flag(properties: &[Property], name: &str) -> bool {
    find(properties, name).and_then(|property| property.value.as_bool()) == Some(true)
}

pub fn read_persistent(bytes: &[u8]) -> Result<Persistent, Failure> {
    let save = gvas::parse(bytes).ok_or(Failure::Gvas)?;
    if save.header.save_class != PERSISTENT_CLASS || !save.complete || save.unknown_values != 0 {
        return Err(Failure::Gvas);
    }
    let top = &save.properties;
    let ue4 = save.header.ue4_version;
    let ue5 = save.header.ue5_version.unwrap_or(0);
    let block = bytes
        .get(bytes.len().saturating_sub(save.trailing_bytes)..)
        .unwrap_or_default();
    let records = playthroughs(block, ue4, ue5).ok_or(Failure::Block)?;
    Ok(Persistent {
        finished: flag(top, "bHasEverFinishedGame"),
        endings: ENDING_FLAGS
            .iter()
            .filter(|(name, _)| flag(top, name))
            .map(|(_, ending)| *ending)
            .collect(),
        last_playthrough: find(top, "LastPlaythroughId").and_then(|p| p.value.as_guid().copied()),
        records,
    })
}

/// The `_DTP` block: the records of the `Game` entry. `None` unless the
/// block parses to its last byte.
fn playthroughs(block: &[u8], ue4: u32, ue5: u32) -> Option<Vec<Record>> {
    let mut reader = Reader::new(block);
    if reader.take(PLAYTHROUGHS_MAGIC.len())? != PLAYTHROUGHS_MAGIC
        || reader.u32()? != PLAYTHROUGHS_VERSION
    {
        return None;
    }
    let entries = reader.u32()?;
    if entries > MAX_ENTRIES {
        return None;
    }
    let mut records = Vec::new();
    for _ in 0..entries {
        let key = gvas::fstring(&mut reader)?;
        if reader.take(ENTRY_MAGIC.len())? != ENTRY_MAGIC || reader.u32()? != ENTRY_VERSION {
            return None;
        }
        let count = reader.u32()?;
        if count as usize > MAX_PLAYTHROUGHS {
            return None;
        }
        for _ in 0..count {
            let rest = block.get(reader.pos()..)?;
            let list = gvas::parse_properties(rest, ue4, ue5, false)?;
            let consumed = rest.len().checked_sub(list.trailing_bytes)?;
            if !list.complete || list.unknown_values != 0 || consumed == 0 {
                return None;
            }
            reader.skip(consumed)?;
            if key != GAME_ENTRY || records.len() >= MAX_PLAYTHROUGHS {
                continue;
            }
            let properties = &list.properties;
            let deaths = match find(properties, "DeathCount") {
                None => 0,
                Some(property) => u32::try_from(property.value.as_i64()?).ok()?,
            };
            records.push(Record {
                id: find(properties, "PlaythroughId").and_then(|p| p.value.as_guid().copied()),
                started_ticks: find(properties, "DateTime").and_then(|p| p.value.as_ticks()),
                deaths,
                new_game_plus: flag(properties, "bIsNewGamePlus"),
            });
        }
    }
    (reader.remaining() == 0).then_some(records)
}

pub fn read_achievements(bytes: &[u8]) -> Result<Achievements, Failure> {
    let (header, start) = gvas::read_header_len(bytes).ok_or(Failure::Gvas)?;
    if header.save_class != ACHIEVEMENTS_CLASS {
        return Err(Failure::Gvas);
    }
    vhca(bytes, start).ok_or(Failure::Block)
}

/// The `VHCA` block, checked to the end of the file.
fn vhca(bytes: &[u8], start: usize) -> Option<Achievements> {
    let mut reader = Reader::at(bytes, start);
    if reader.take(VHCA_MAGIC.len())? != VHCA_MAGIC || reader.u32()? != VHCA_VERSION {
        return None;
    }
    let mut achievements = Achievements::default();
    let count = reader.u32()?;
    if count > MAX_ITEMS {
        return None;
    }
    for _ in 0..count {
        let id = gvas::fstring(&mut reader)?;
        let _again = gvas::fstring(&mut reader)?;
        let unlocked = match reader.u32()? {
            0 => false,
            1 => true,
            _ => return None,
        };
        achievements.total += 1;
        if unlocked
            && achievements.unlocked.len() < MAX_ACHIEVEMENTS
            && let Some(id) = super::name_id(&id)
            && !achievements.unlocked.contains(&id)
        {
            achievements.unlocked.push(id);
        }
    }
    // Int counters, float counters (both a 4-byte value), collections.
    for collection in [false, false, true] {
        let count = reader.u32()?;
        if count > MAX_ITEMS {
            return None;
        }
        for _ in 0..count {
            gvas::fstring(&mut reader)?;
            if collection {
                let entries = usize::try_from(reader.u32()?).ok()?;
                reader.skip(entries.checked_mul(COLLECTION_ENTRY_BYTES)?)?;
            } else {
                reader.u32()?;
            }
            let thresholds = reader.u32()?;
            if thresholds > MAX_THRESHOLDS {
                return None;
            }
            for _ in 0..thresholds {
                gvas::fstring(&mut reader)?;
                reader.u32()?;
            }
        }
    }
    if reader.remaining() != 0 {
        return None;
    }
    achievements.total = achievements.total.min(MAX_ACHIEVEMENTS as u32);
    achievements.unlocked_count = achievements.unlocked.len() as u32;
    Some(achievements)
}
