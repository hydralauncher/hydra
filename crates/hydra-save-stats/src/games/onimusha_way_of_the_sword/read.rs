//! Object tree to document. The body holds one `app.savedata.cSaveDataRoot`:
//! `_SystemSaveData._Data` (account-wide), `_UserSaveData` (one
//! `cUserSaveData` per slot: load-screen text and `_Data`, the game state) and
//! `_ThumbnailData` (pictures, not read). Classes are matched by type hash; a
//! class of another type counts as missing and only leaves its fields out.
//!
//! Two encodings need decoding:
//! - `via.rds.Mandrake` "hidden numbers": 16 bytes, i64 `v` then i64 `m`
//!   with `v = value * m` (the dump shows `STRUCT_<Name>_v` and `_m`; the
//!   save has one 16-byte field `<Name>`). Read only when `m` fits 32 bits
//!   and divides `v` exactly.
//! - `ace.Bitset`: `_Value` (u32 words) and `_MaxElement` (bits in use).
//!   Read only when no bit is set at or past `_MaxElement`.

use std::ops::RangeInclusive;

use super::document::*;
use super::{labels, names};
use crate::formats::re_engine_mandarin::{self as mandarin, Class, Object, Value};

const fn type_hash(name: &str) -> u32 {
    mandarin::name_hash_const(name, false)
}

// The type hashes of the classes read, from their names.
const ROOT: u32 = type_hash("app.savedata.cSaveDataRoot");
const SYSTEM_SAVE_DATA: u32 = type_hash("app.savedata.cSystemSaveData");
const SYSTEM_PARAM_LIST: u32 = type_hash("app.savedata.cSystemSaveParamList");
const SYSTEM_PARAM: u32 = type_hash("app.savedata.cSystemParam");
const ACHIEVEMENT_PARAM: u32 = type_hash("app.savedata.cAchievementParam");
const USER_SAVE_DATA: u32 = type_hash("app.savedata.cUserSaveData");
const USER_PARAM_LIST: u32 = type_hash("app.savedata.cUserSaveParamList");
const RESOURCE_DATA: u32 = type_hash("app.savedata.cResourceData");
const USER_SYSTEM_PARAM: u32 = type_hash("app.savedata.cUserSystemParam");
const STORY_PARAM: u32 = type_hash("app.savedata.cStoryParam");
const PLAYER_STATUS: u32 = type_hash("app.savedata.cPlayerStatus");
const SAVE_ITEM: u32 = type_hash("app.savedata.cSaveItem");
const AMULET_DATA: u32 = type_hash("app.savedata.cAmuletData");
const MYSTERY_PARAM: u32 = type_hash("app.savedata.cMysteryParam");
const WARP_MIRROR: u32 = type_hash("app.savedata.cSaveReleasedWarpMirror");
const MAP_CACHE: u32 = type_hash("app.savedata.cMapCache");
const BITSET: u32 = type_hash("ace.Bitset");

// The caps shared with the schema (`MAX_SLOTS`, `MAX_ITEMS`, `MAX_BITS`...)
// are in `document.rs`.

/// `PlayTime` holds seconds shifted left by this.
const PLAY_TIME_SHIFT: u32 = 24;
/// A GUID (`_System.Difficulties`, `ActivatedNodes`).
const GUID_BYTES: usize = 16;
/// A `via.rds.Mandrake`: i64 `v`, then i64 `m`.
const MANDRAKE_BYTES: usize = size_of::<[i64; 2]>();
/// Where `m` starts in a `via.rds.Mandrake`.
const MANDRAKE_M_AT: usize = size_of::<i64>();
/// Bits in one `ace.Bitset` word.
const WORD_BITS: usize = u32::BITS as usize;
/// `EnumId` flags: one per ordinal, indexed by it.
const ORDINAL_FLAGS: usize = names::ACHIEVEMENTS_TOTAL as usize + 1;
/// Digits the `Subtitle` number may have.
const MAX_SUBTITLE_DIGITS: usize = 4;
/// Tab-separated parts of `Subtitle`: slot number, place.
const SUBTITLE_PARTS: usize = 2;
/// Tab-separated parts of `Detail`: save date, play time, difficulty,
/// objective.
const DETAIL_PARTS: usize = 4;
// The load-screen date, `MM/DD/YYYY HH:MM:SS`.
/// Where the month starts in the date.
const MONTH_AT: usize = 0;
/// Where the day starts.
const DAY_AT: usize = 3;
/// Where the year starts.
const YEAR_AT: usize = 6;
/// Where the hour starts.
const HOUR_AT: usize = 11;
/// Where the minute starts.
const MINUTE_AT: usize = 14;
/// Where the second starts.
const SECOND_AT: usize = 17;
/// Digits of every date and time number but the year.
const NUMBER_DIGITS: usize = 2;
/// Digits of the year.
const YEAR_DIGITS: usize = 4;
/// The separator just before each number after the month.
const DATE_SEPARATORS: &[(usize, u8)] = &[
    (DAY_AT - 1, b'/'),
    (YEAR_AT - 1, b'/'),
    (HOUR_AT - 1, b' '),
    (MINUTE_AT - 1, b':'),
    (SECOND_AT - 1, b':'),
];
/// The whole date: it ends with the seconds.
const DATE_LEN: usize = SECOND_AT + NUMBER_DIGITS;
/// Months of the year.
const MONTHS: RangeInclusive<u32> = 1..=12;
/// Days of a month.
const DAYS: RangeInclusive<u32> = 1..=31;
/// Years believed; a date outside them is left out.
const YEARS: RangeInclusive<u32> = 2000..=2999;
/// Hours in a day.
const HOURS_PER_DAY: u32 = 24;
/// Minutes in an hour.
const MINUTES_PER_HOUR: u32 = 60;
/// Seconds in a minute.
const SECONDS_PER_MINUTE: u32 = 60;
/// The difficulty GUIDs of `_System.Difficulties`, as stored.
const DIFFICULTIES: [([u8; GUID_BYTES], Difficulty); DIFFICULTY_COUNT] = [
    (
        *b"\xc1\x0b\x39\xcc\xdb\x3d\x34\x41\xbe\x39\x85\x4f\x33\xa5\xb5\x3d",
        Difficulty::Story,
    ),
    (
        *b"\x47\x27\x47\x87\x03\x9b\x76\x4c\x8f\x9f\x21\x15\x22\x0d\x74\x45",
        Difficulty::Action,
    ),
    (
        *b"\xf6\x69\x66\x92\x2a\x9a\xec\x42\x9f\x2b\x02\x70\x3b\xc3\xc3\x6a",
        Difficulty::Carnage,
    ),
];
/// The `Subtitle` number of the autosave (manual slots show 1 to 20).
const AUTOSAVE_NUMBER: u32 = 101;
/// The `ClearedDifficulties` bits, from bit 0.
const CLEAR_BITS: [Difficulty; DIFFICULTY_COUNT] =
    [Difficulty::Story, Difficulty::Action, Difficulty::Carnage];
/// Counting achievements whose `Count` is not a running total.
const AT_ONCE_ACHIEVEMENTS: &[&str] = &["ACHIEVEMENT_050", "ACHIEVEMENT_051", "ACHIEVEMENT_052"];

/// The parts of a save root the document reads.
pub struct Root<'a> {
    system: &'a Class,
    slots: &'a [Value],
}

impl Root<'_> {
    fn param(&self) -> Option<&Class> {
        typed(self.system.class("_System"), SYSTEM_PARAM)
    }
}

/// The save root, or `None` when the tree is not an Onimusha save:
/// a top-level `cSaveDataRoot` whose `_SystemSaveData._Data` is a
/// `cSystemSaveParamList` and whose `_UserSaveData` lists only
/// `cUserSaveData` (or null) entries.
pub fn root(objects: &[Object]) -> Option<Root<'_>> {
    let root = objects
        .iter()
        .map(|object| &object.class)
        .find(|class| class.hash == ROOT)?;
    let system = typed(root.class("_SystemSaveData"), SYSTEM_SAVE_DATA)?;
    let system = typed(system.class("_Data"), SYSTEM_PARAM_LIST)?;
    let slots = root.array("_UserSaveData")?;
    let all_slots = slots.iter().all(|value| {
        value
            .as_class()
            .is_some_and(|class| class.hash == 0 || class.hash == USER_SAVE_DATA)
    });
    all_slots.then_some(Root { system, slots })
}

pub fn save(root: &Root, file: &str, number: i32) -> SaveData {
    SaveData {
        file: file.to_owned(),
        number,
        profile: profile(root.system, root.param()),
        slot_entries: count(root.slots.iter().take(MAX_SLOT_ENTRIES)),
        slots: root
            .slots
            .iter()
            .take(MAX_SLOT_ENTRIES)
            .enumerate()
            .filter_map(|(index, value)| {
                let last = index + 1 == root.slots.len();
                slot(index, last, value.as_class()?, root.param())
            })
            .take(MAX_SLOTS)
            .collect(),
    }
}

// ---------------------------------------------------------------- helpers --

/// `class` when it is of type `hash`.
fn typed(class: Option<&Class>, hash: u32) -> Option<&Class> {
    class.filter(|class| class.hash == hash)
}

/// The classes of type `hash` in an array field.
fn typed_list<'a>(class: &'a Class, name: &str, hash: u32) -> impl Iterator<Item = &'a Class> {
    class.classes(name).filter(move |item| item.hash == hash)
}

fn count<T: IntoIterator>(items: T) -> u32 {
    u32::try_from(items.into_iter().count()).unwrap_or(u32::MAX)
}

fn int32(class: &Class, name: &str) -> Option<i32> {
    class.int(name).and_then(|v| i32::try_from(v).ok())
}

fn uint32(class: &Class, name: &str) -> Option<u32> {
    class.uint(name).and_then(|v| u32::try_from(v).ok())
}

fn lookup<K: Ord + Copy>(table: &'static [(K, &'static str)], key: K) -> Option<&'static str> {
    table
        .binary_search_by_key(&key, |(k, _)| *k)
        .ok()
        .and_then(|index| table.get(index))
        .map(|(_, name)| *name)
}

fn id_ref(table: &'static [(i32, &'static str)], id: i32) -> IdRef {
    IdRef {
        id,
        name: lookup(table, id),
        label: None,
    }
}

/// A `via.rds.Mandrake`: 16 bytes, i64 `v` and i64 `m` with `v = value * m`.
/// `None` unless `m` is above 0 and fits 32 bits (its top 4 bytes are zero)
/// and divides `v` exactly.
fn mandrake(value: Option<&Value>) -> Option<i64> {
    let raw = value?.as_bytes()?;
    if raw.len() != MANDRAKE_BYTES {
        return None;
    }
    let v = i64::from_le_bytes(raw.get(..MANDRAKE_M_AT)?.try_into().ok()?);
    let m = i64::from_le_bytes(raw.get(MANDRAKE_M_AT..)?.try_into().ok()?);
    if m <= 0 || m > i64::from(u32::MAX) || v % m != 0 {
        return None;
    }
    Some(v / m)
}

/// The words of an `ace.Bitset`. `None` unless `_MaxElement` fits the words
/// and no bit at or past it is set.
fn bitset_words(class: Option<&Class>) -> Option<Vec<u32>> {
    let set = typed(class, BITSET)?;
    let max = usize::try_from(set.int("_MaxElement")?).ok()?;
    let words = set.array("_Value")?;
    if max > MAX_BITS || max > words.len().checked_mul(WORD_BITS)? {
        return None;
    }
    let mut out = Vec::with_capacity(max.div_ceil(WORD_BITS));
    for (index, word) in words.iter().enumerate() {
        let word = u32::try_from(word.as_u64()?).ok()?;
        let first = index * WORD_BITS;
        let in_use = max.saturating_sub(first).min(WORD_BITS);
        let mask = if in_use == WORD_BITS {
            u32::MAX
        } else {
            (1u32 << in_use) - 1
        };
        if word & !mask != 0 {
            return None;
        }
        if in_use > 0 {
            out.push(word);
        }
    }
    Some(out)
}

/// Bits set in an `ace.Bitset`, under the checks of [`bitset_words`].
fn bitset_count(class: Option<&Class>) -> Option<u32> {
    Some(
        bitset_words(class)?
            .iter()
            .map(|word| word.count_ones())
            .sum(),
    )
}

/// Bit `bit` of bitset words.
fn bit_set(words: &[u32], bit: usize) -> bool {
    words
        .get(bit / WORD_BITS)
        .is_some_and(|word| (word >> (bit % WORD_BITS)) & 1 != 0)
}

/// The missions of a table whose flag is set.
fn missions(words: &[u32], table: &'static [(usize, &'static str)]) -> Missions {
    let cleared: Vec<&'static str> = table
        .iter()
        .filter(|(bit, _)| bit_set(words, *bit))
        .map(|(_, name)| *name)
        .collect();
    Missions {
        count: count(&cleared),
        cleared,
        total: count(table),
    }
}

/// The items of a table the slot holds.
fn collection(held: &[i32], table: &'static [(i32, &'static str)]) -> Collection {
    let found: Vec<&'static str> = table
        .iter()
        .filter(|(id, _)| held.contains(id))
        .map(|(_, name)| *name)
        .collect();
    Collection {
        count: count(&found),
        held: found,
        total: count(table),
    }
}

/// Bits of a `SUB_IDBit` mask that are Lion Dogs (not `INVALID`).
fn lion_dogs(mask: u64) -> impl Iterator<Item = &'static str> {
    let mask = mask & !names::MYSTERY_INVALID_BIT;
    names::SUB_MYSTERY
        .iter()
        .filter(move |(bit, _)| mask & bit != 0)
        .map(|(_, name)| *name)
}

/// The number at the start of a load-screen `Subtitle` ("101\t..." for the
/// autosave).
fn subtitle_number(subtitle: Option<&str>) -> Option<u32> {
    let first = subtitle?.split('\t').next()?.trim();
    if first.is_empty()
        || first.len() > MAX_SUBTITLE_DIGITS
        || !first.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    first.parse().ok()
}

/// Entries of a GUID array that are not all zero.
fn guid_count(class: Option<&Class>, name: &str) -> u32 {
    let items = class.and_then(|c| c.array(name)).unwrap_or_default();
    count(
        items
            .iter()
            .take(MAX_COUNTED)
            .filter_map(Value::as_bytes)
            .filter(|guid| guid.len() == GUID_BYTES && guid.iter().any(|b| *b != 0)),
    )
}

/// One load-screen part: trimmed, not empty, no control characters, at most
/// [`MAX_TEXT_CHARS`].
fn text_part(part: &str) -> Option<String> {
    let part = part.trim();
    let ok = !part.is_empty()
        && part.chars().count() <= MAX_TEXT_CHARS
        && !part.chars().any(char::is_control);
    ok.then(|| part.to_owned())
}

/// `text` split at tabs when it has exactly `N` parts.
fn tab_parts<const N: usize>(text: Option<&str>) -> Option<[Option<String>; N]> {
    let parts: Vec<&str> = text?.split('\t').take(N + 1).collect();
    if parts.len() != N {
        return None;
    }
    let mut out: [Option<String>; N] = std::array::from_fn(|_| None);
    for (slot, part) in out.iter_mut().zip(parts) {
        *slot = text_part(part);
    }
    Some(out)
}

/// `MM/DD/YYYY HH:MM:SS` as `YYYY-MM-DDTHH:MM:SS`, when every number is in
/// range.
fn iso_date(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    if bytes.len() != DATE_LEN {
        return None;
    }
    let digits = |from: usize, len: usize| -> Option<u32> {
        let part = text.get(from..from + len)?;
        if !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        part.parse().ok()
    };
    if DATE_SEPARATORS
        .iter()
        .any(|(at, byte)| bytes.get(*at) != Some(byte))
    {
        return None;
    }
    let (month, day, year) = (
        digits(MONTH_AT, NUMBER_DIGITS)?,
        digits(DAY_AT, NUMBER_DIGITS)?,
        digits(YEAR_AT, YEAR_DIGITS)?,
    );
    let (hour, minute, second) = (
        digits(HOUR_AT, NUMBER_DIGITS)?,
        digits(MINUTE_AT, NUMBER_DIGITS)?,
        digits(SECOND_AT, NUMBER_DIGITS)?,
    );
    let valid = MONTHS.contains(&month)
        && DAYS.contains(&day)
        && YEARS.contains(&year)
        && hour < HOURS_PER_DAY
        && minute < MINUTES_PER_HOUR
        && second < SECONDS_PER_MINUTE;
    valid.then(|| format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}"))
}

/// A difficulty GUID.
fn difficulty(value: Option<&Value>) -> Option<Difficulty> {
    let guid = value?.as_bytes()?;
    DIFFICULTIES
        .iter()
        .find(|(known, _)| known.as_slice() == guid)
        .map(|(_, difficulty)| *difficulty)
}

// ---------------------------------------------------------------- profile --

/// The earned achievements: `_Achievement` entries by `EnumId`, whatever
/// their `FixedId`. `None` when no entry has an `EnumId` of the game's.
fn achievements(list: &Class) -> Option<Achievements> {
    let mut seen = [false; ORDINAL_FLAGS];
    let mut earned_ids: Vec<i32> = Vec::new();
    for entry in typed_list(list, "_Achievement", ACHIEVEMENT_PARAM).take(MAX_ACHIEVEMENTS) {
        let Some(id) = int32(entry, "EnumId").filter(|id| names::ACHIEVEMENT_ORDINALS.contains(id))
        else {
            continue;
        };
        let Some(slot) = usize::try_from(id).ok().and_then(|i| seen.get_mut(i)) else {
            continue;
        };
        if std::mem::replace(slot, true) {
            continue;
        }
        if entry
            .uint("IsUnlocked")
            .is_some_and(|unlocked| unlocked != 0)
        {
            earned_ids.push(id);
        }
    }
    if !seen.contains(&true) {
        return None;
    }
    earned_ids.sort_unstable();
    let earned: Vec<IdRef> = earned_ids
        .into_iter()
        .map(|id| {
            // `ACHIEVEMENT_<id>`: the labels table holds the 52 in order.
            let row = usize::try_from(id - 1)
                .ok()
                .and_then(|i| labels::ACHIEVEMENTS.get(i))
                .filter(|(name, _)| {
                    name.strip_prefix("ACHIEVEMENT_")
                        .and_then(|number| number.parse::<i32>().ok())
                        == Some(id)
                });
            IdRef {
                id,
                name: row.map(|(name, _)| *name),
                label: row.map(|(_, label)| *label),
            }
        })
        .collect();
    Some(Achievements {
        count: count(&earned),
        earned,
        total: count(names::ACHIEVEMENT_ORDINALS),
    })
}

fn profile(list: &Class, system: Option<&Class>) -> Profile {
    Profile {
        achievements: achievements(list),
        counting_achievements: typed_list(list, "_Achievement", ACHIEVEMENT_PARAM)
            .filter_map(|entry| {
                let id = int32(entry, "FixedId").filter(|id| *id != names::ACHIEVEMENT_NONE)?;
                let name = lookup(names::ACHIEVEMENT, id);
                let at_once = name.is_some_and(|name| AT_ONCE_ACHIEVEMENTS.contains(&name));
                let count = uint32(entry, "Count")?;
                Some(CountingAchievement {
                    achievement: IdRef {
                        id,
                        name,
                        label: name.and_then(|n| lookup(labels::ACHIEVEMENTS, n)),
                    },
                    unlocked: entry.uint("IsUnlocked")? != 0,
                    count: (!at_once).then_some(count),
                })
            })
            .take(MAX_ACHIEVEMENTS)
            .collect(),
        cleared_difficulties: system
            .and_then(|s| mandrake(s.get("ClearedDifficulties")))
            .filter(|mask| (0..1 << CLEAR_BITS.len()).contains(mask))
            .map(|mask| {
                CLEAR_BITS
                    .iter()
                    .enumerate()
                    .filter(|(bit, _)| mask & (1 << bit) != 0)
                    .map(|(_, difficulty)| *difficulty)
                    .collect()
            }),
        cosmetics: system
            .and_then(|s| s.array("Cosmetics"))
            .unwrap_or_default()
            .iter()
            .filter_map(|value| i32::try_from(mandrake(Some(value))?).ok())
            .filter(|id| *id != names::ITEM_NONE)
            .map(|id| {
                let mut item = id_ref(names::ITEM, id);
                item.label = item.name.and_then(|name| lookup(labels::SWORD_SKINS, name));
                item
            })
            .take(MAX_COSMETICS)
            .collect(),
    }
}

// ------------------------------------------------------------------- slot --

/// One `cUserSaveData`, or `None` when the entry is not in use (no
/// `_ResourceData.PlayTime` above 0). `last`: the entry is the last of
/// `_UserSaveData`.
fn slot(index: usize, last: bool, entry: &Class, system: Option<&Class>) -> Option<Slot> {
    if entry.hash != USER_SAVE_DATA {
        return None;
    }
    let data = typed(entry.class("_Data"), USER_PARAM_LIST)?;
    let resource = typed(data.class("_ResourceData"), RESOURCE_DATA)?;
    let play_time = resource.int("PlayTime")?;
    if play_time <= 0 {
        return None;
    }
    let subtitle = entry.string("Subtitle");
    let [_, place] = tab_parts::<SUBTITLE_PARTS>(subtitle).unwrap_or_default();
    let [saved_at, _, _, objective] =
        tab_parts::<DETAIL_PARTS>(entry.string("Detail")).unwrap_or_default();
    let user_system = typed(data.class("_UserSystemParam"), USER_SYSTEM_PARAM);
    let story = typed(data.class("_StoryParam"), STORY_PARAM);
    let player = typed(data.class("_PlayerStatus"), PLAYER_STATUS);
    let mission_flags = story.and_then(|s| bitset_words(s.class("_MissionClearFlag")));
    let items: Vec<ItemStack> = typed_list(data, "_Items", SAVE_ITEM)
        .filter_map(|entry| {
            let id = int32(entry, "ItemID").filter(|id| *id != names::ITEM_NONE)?;
            Some(ItemStack {
                item: id_ref(names::ITEM, id),
                on_hand: uint32(entry, "EquipNum")?,
                in_storage: uint32(entry, "BoxNum")?,
            })
        })
        .take(MAX_ITEMS)
        .collect();
    let item_ids: Vec<i32> = items.iter().map(|stack| stack.item.id).collect();
    let charms: Vec<Charm> = typed_list(data, "_Amulets", AMULET_DATA)
        .filter_map(|entry| {
            let id = int32(entry, "SeriesId").filter(|id| *id != names::CHARM_NONE)?;
            Some(Charm {
                series: id_ref(names::CHARM_SERIES, id),
                level: int32(entry, "Level")?,
                equipped: entry.int("EquipSlot")? >= 0,
            })
        })
        .take(MAX_CHARMS)
        .collect();
    let standard = |at_least: i32| {
        count(names::STANDARD_CHARMS.iter().filter(|series| {
            charms
                .iter()
                .any(|charm| charm.series.id == **series && charm.level >= at_least)
        }))
    };
    let mystery = typed(data.class("_MysteryParam"), MYSTERY_PARAM);
    let released = mystery.and_then(|param| param.uint("ReleasedSubMysteryFlags"));
    let reported = mystery.and_then(|param| param.uint("ReportSubMysteryFlags"));
    Some(Slot {
        index: u32::try_from(index).ok()?,
        // Real saves show 101 on the autosave, which is the last entry.
        autosave: subtitle_number(subtitle).map_or(last, |number| number == AUTOSAVE_NUMBER),
        difficulty: system
            .and_then(|s| s.array("Difficulties"))
            .and_then(|list| difficulty(list.get(index))),
        load_screen: LoadScreen {
            place,
            saved_at: saved_at.as_deref().and_then(iso_date),
            objective,
        },
        play_time_seconds: u64::try_from(play_time)
            .ok()
            .filter(|raw| raw.trailing_zeros() >= PLAY_TIME_SHIFT)
            .map(|raw| raw >> PLAY_TIME_SHIFT)
            .filter(|seconds| *seconds <= MAX_PLAY_SECONDS),
        red_souls: mandrake(resource.get("SoulAmount"))
            .filter(|n| (0..=MAX_SOULS).contains(n))
            .and_then(|n| u64::try_from(n).ok()),
        clear_count: user_system
            .and_then(|u| mandrake(u.get("ClearCount")))
            .filter(|n| (0..=MAX_CLEARS).contains(n))
            .and_then(|n| u64::try_from(n).ok()),
        missions_cleared: mission_flags
            .as_ref()
            .map(|words| words.iter().map(|word| word.count_ones()).sum()),
        mysteries_of_kyoto: mission_flags
            .as_ref()
            .map(|words| missions(words, names::MYSTERIES_OF_KYOTO)),
        chance_encounters: mission_flags
            .as_ref()
            .map(|words| missions(words, names::CHANCE_ENCOUNTERS)),
        skill_nodes_activated: guid_count(player, "ActivatedNodes"),
        enhancement_stages_activated: guid_count(player, "ActivatedEnhancementStage"),
        oni_armaments: collection(&item_ids, names::ONI_ARMAMENTS),
        genma_notes: collection(&item_ids, names::GENMA_NOTES),
        items,
        standard_charms: StandardCharms {
            held: standard(i32::MIN),
            max_level: standard(names::CHARM_MAX_LEVEL),
            total: count(names::STANDARD_CHARMS),
        },
        charms,
        lion_dogs_released: released.map(|mask| lion_dogs(mask).collect()),
        lion_dogs: released.zip(reported).map(|(released, reported)| LionDogs {
            released: count(lion_dogs(released)),
            // Counted among the released ones, which hold them on every real
            // save.
            reported: count(lion_dogs(released & reported)),
            total: count(names::SUB_MYSTERY),
        }),
        warp_mirrors_released: typed(data.class("_ReleasedWarpMirror"), WARP_MIRROR)
            .and_then(|w| bitset_count(w.class("_ReleasedIndex"))),
        areas_visited: typed(data.class("_MapCache"), MAP_CACHE)
            .and_then(|m| bitset_count(m.class("_VisitArea"))),
    })
}
