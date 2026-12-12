//! God of War (2018; PC port, Steam 1593500).
//!
//! Saves live in `Saved Games/God of War/<id>/game.sav`: one file of exactly
//! 33,554,400 bytes, a 0x1040-byte header and then 20 fixed slots of
//! 0x1998C8 bytes. No compression, encryption or checksum. A snapshot can
//! hold several `<id>` folders (other accounts); each file is read on its own.
//! The file is big, so only the bytes below are read, with one open of the
//! file (`SaveFile::ranges`): the header, then per slot its record header and
//! the start of its second stream with the hero attribute table.
//!
//! File header: `u64 time`, `u32 4`, `u32 build`, `u32 208` (the settings
//! block at 0x40), `u32 0x1998C8` (slot size), `u32 file size`. In the
//! settings block, bit 0x08 of byte 0xB4 is set once the story is finished
//! (it unlocks New Game+ in the menu).
//!
//! Slot record (S = 0x1040 + i * 0x1998C8; empty when its first 256 bytes are
//! zero):
//! - `S+0x000` u64 save time (Unix seconds), `S+0x008` u32 10 (record
//!   version), `S+0x00C` u32 build, `S+0x010` the title ("Realm - Area -
//!   Objective", in the game's language, 0x100 bytes).
//! - `S+0x110` u32 difficulty, `S+0x114` u32 play time in seconds,
//!   `S+0x138` u32 realm index, `S+0x13C` u32 save counter, `S+0x140` u8 1 in
//!   a New Game+ playthrough.
//! - `S+0x10400` the second stream: `01 00`, the difficulty again as a byte,
//!   `FA FF`, `u32` size, then the hero attribute table
//!   (`formats::santa_monica`).
//!
//! How the fields were confirmed on real saves is in each field's doc. Not
//! read, because nothing in the saves ties a value to a meaning: the 64 KB
//! state stream at `S+0x400` (zone and entity records), the quest journal in
//! the slot's tail stream at `S+0x30400` (quest flags and small counters, none
//! of which reaches a collectible total), the `S+0x118..0x134` words, the slot
//! order of the load menu, and the many unlock rows of the attribute table
//! (bestiary, gear, skills, Jötnar shrine markers whose counts do not add up).
//! No achievement state was found.
//!
//! Sources (facts only, no code copied): the Forja 2018 PC editor
//! (wilypizza-svg/GOW-2018-SAVE-EDITOR-PC, no license; credits kg971) for the
//! file and slot layout, the difficulty copies and the New Game+ bit; xcier's
//! GoW-2018-PS4-editor (no license) for the slot bases and the internal names
//! of the attribute ids; Lucasifium's universal-save-editor (GPL-3.0) for the
//! header checks.

use serde::Serialize;

use crate::bytes::{u32_le, u64_le};
use crate::formats::santa_monica::{self, AttributeTable, Realm};
use crate::source::RangeReader;
use crate::{Game, SaveFile};

pub const GAME: Game = Game {
    slug: "god-of-war",
    contract_version: 1,
    steam_app_ids: &["1593500"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// The save file's name in every account folder.
const SAVE_FILE: &str = "game.sav";
/// Size of every `game.sav`: the file header and the 20 slots.
const FILE_BYTES: u64 = HEADER_BYTES + SLOTS * SLOT_BYTES;
/// File header, the settings block included; the first slot starts here.
const HEADER_BYTES: u64 = 0x1040;
/// Size of one slot.
const SLOT_BYTES: u64 = 0x1998C8;
/// Slots in the file.
const SLOTS: u64 = 20;

// File header fields, as byte offsets of `u32`s.
/// File format version, [`FILE_VERSION`].
const FILE_VERSION_AT: usize = 0x08;
/// Game build.
const FILE_BUILD_AT: usize = 0x0C;
/// Size of the settings block, [`SETTINGS_BYTES`].
const SETTINGS_BYTES_AT: usize = 0x10;
/// Slot size, [`SLOT_BYTES`].
const SLOT_BYTES_AT: usize = 0x14;
/// File size, [`FILE_BYTES`].
const FILE_BYTES_AT: usize = 0x18;
/// File format version in the header.
const FILE_VERSION: u32 = 4;
/// Size of the settings block at 0x40.
const SETTINGS_BYTES: u32 = 208;
/// Byte of "story finished" in the settings block, from the file start.
const STORY_DONE_AT: usize = 0xB4;
/// Bit of "story finished" in that byte.
const STORY_DONE_BIT: u8 = 0x08;

/// Slot record header bytes read per slot.
const SLOT_HEADER_BYTES: u64 = 0x400;
/// A slot is empty when this many bytes at its start are all zero.
const EMPTY_SLOT_BYTES: usize = 0x100;
/// The record fields read all lie before this offset (the New Game+ word at
/// 0x140 is the last).
const RECORD_FIELDS_END: usize = 0x144;

// Slot record fields, as byte offsets from the slot start.
/// `u64` save time in Unix seconds.
const SAVE_TIME_AT: usize = 0x000;
/// `u32` record version, [`RECORD_VERSION`].
const RECORD_VERSION_AT: usize = 0x008;
/// `u32` game build.
const RECORD_BUILD_AT: usize = 0x00C;
/// The title, `santa_monica::TITLE_BYTES` long.
const TITLE_AT: usize = 0x010;
/// `u32` difficulty.
const DIFFICULTY_AT: usize = 0x110;
/// `u32` play time in seconds.
const PLAY_SECONDS_AT: usize = 0x114;
/// `u32` realm index.
const REALM_AT: usize = 0x138;
/// `u32` save counter.
const SAVE_COUNT_AT: usize = 0x13C;
/// `u8` New Game+: 0 or 1.
const NEW_GAME_PLUS_AT: usize = 0x140;
/// Slot record version.
const RECORD_VERSION: u32 = 10;

/// Offset of the second stream from the slot start.
const SECOND_STREAM: u64 = 0x10400;
/// The second stream's first bytes.
const SECOND_STREAM_START: [u8; 2] = [0x01, 0x00];
/// The difficulty byte in the second stream.
const SECOND_STREAM_DIFFICULTY_AT: usize = 2;
/// Offset of [`SECOND_STREAM_MARK`] in the second stream.
const SECOND_STREAM_MARK_AT: usize = 3;
/// The bytes after the difficulty.
const SECOND_STREAM_MARK: [u8; 2] = [0xFA, 0xFF];
/// The second stream's `u32` size, counted from the end of this field.
const SECOND_STREAM_SIZE_AT: usize = 5;
/// Bytes before the attribute table: the head up to and with the size.
const SECOND_STREAM_HEAD: usize = SECOND_STREAM_SIZE_AT + size_of::<u32>();

/// `game.sav` files read per snapshot; real snapshots have up to 5.
const MAX_FILES: usize = 8;
/// Real tables have up to about 700 rows.
const MAX_ROWS: usize = 4096;
/// Earliest save time accepted, in Unix seconds: 2000-01-01.
const MIN_TIME: u64 = 946_684_800;
/// End of the save times accepted, in Unix seconds: 2100-01-01.
const MAX_TIME: u64 = 4_102_444_800;
/// Longest title: the field less its closing NUL.
#[cfg(feature = "schemas")]
const MAX_TITLE_CHARS: usize = santa_monica::TITLE_BYTES - 1;
/// Milliseconds per second, for `saved_at_ms`.
const MS_PER_SECOND: i64 = 1000;
/// [`MIN_TIME`] in milliseconds, the schema's lower bound of `saved_at_ms`.
#[cfg(feature = "schemas")]
const MIN_TIME_MS: i64 = MIN_TIME as i64 * MS_PER_SECOND;
/// [`MAX_TIME`] in milliseconds, the schema's upper bound of `saved_at_ms`.
#[cfg(feature = "schemas")]
const MAX_TIME_MS: i64 = MAX_TIME as i64 * MS_PER_SECOND;

// Iðunn Apples and Horns of Blood Mead: attribute ids, whose game names
// (`MaxHealthUpgradeDisplay_Menu`, `MaxHealthUpgrade`, ...) come from
// xcier's id sheet, each confirmed by the arithmetic in `Progress`.
/// Iðunn Apples found.
const APPLES: u64 = 0x7eed_e479_1cc7_8520;
/// Health upgrades bought with apples.
const APPLE_UPGRADES: u64 = 0x0268_29c3_6533_83d6;
/// Apples not yet used.
const APPLE_PIECES: u64 = 0x68ac_b3e6_0db4_c88e;
/// Horns of Blood Mead found.
const HORNS: u64 = 0x2c22_ff2c_43dd_da89;
/// Rage upgrades bought with horns.
const HORN_UPGRADES: u64 = 0x3765_5952_63e8_ee1a;
/// Horns not yet used.
const HORN_PIECES: u64 = 0x1e89_a524_5154_4be5;
/// Iðunn Apples, or Horns of Blood Mead, it takes to earn one health or rage
/// upgrade.
const ITEMS_PER_UPGRADE: u32 = 3;
/// Health upgrades, or rage upgrades, the items give.
const UPGRADES: u32 = 3;
/// Iðunn Apples, and Horns of Blood Mead, in the game: nine of each.
const UPGRADE_ITEMS: u32 = UPGRADES * ITEMS_PER_UPGRADE;

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// One entry per `game.sav` with at least one used slot, the one with the
    /// newest slot first. Several entries mean several account folders.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = MAX_FILES)))]
    pub saves: Vec<Save>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Save {
    /// Game build from the file header (4757534 for the current PC version).
    pub build: u32,
    /// The story was finished on this account: bit 0x08 of byte 0xB4. Every
    /// file with a slot past the ending ("Explore the realms") has it, and no
    /// other file does.
    pub story_completed: bool,
    /// Used slots, newest first.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = SLOTS)))]
    pub slots: Vec<Slot>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    /// Physical slot in the file (0-19), not the load menu's order.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = SLOTS - 1)))]
    pub index: u32,
    /// Save time from the slot record.
    #[cfg_attr(feature = "schemas", schemars(range(min = MIN_TIME_MS, max = MAX_TIME_MS)))]
    pub saved_at_ms: i64,
    pub build: u32,
    /// "Realm - Area - Objective" in the game's language, as the load menu
    /// shows it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = MAX_TITLE_CHARS)))]
    pub title: Option<String>,
    /// Realm of the checkpoint (`S+0x138`). The index matches the realm the
    /// title names in every slot of the corpus.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub realm: Option<Realm>,
    /// `S+0x110`; the second stream holds the same value.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub difficulty: Option<Difficulty>,
    /// Play time of this playthrough in seconds (`S+0x114`). It grows with
    /// the save counter, is about ten minutes at the first checkpoint and
    /// 28-32 hours after the ending, and starts again in New Game+.
    pub play_time_seconds: u32,
    /// Saves made in this playthrough line, this one included (`S+0x13C`):
    /// one more on every checkpoint, and it carries into New Game+.
    pub save_count: u32,
    /// A New Game+ playthrough (`S+0x140`). Every such slot holds `_NGP`
    /// gear and no other slot does.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_game_plus: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<Progress>,
    pub integrity: Integrity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Difficulty {
    /// Give Me a Story (0).
    Story,
    /// Give Me a Balanced Experience (1).
    Balanced,
    /// Give Me a Challenge (2).
    Challenge,
    /// Give Me God of War (3).
    GodOfWar,
}

impl Difficulty {
    fn from_value(value: u32) -> Option<Self> {
        Some(match value {
            0 => Self::Story,
            1 => Self::Balanced,
            2 => Self::Challenge,
            3 => Self::GodOfWar,
            _ => return None,
        })
    }
}

/// From the hero attribute table. A field is absent when the table has no
/// row for it, which is how the game stores "never had any".
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// XP left to spend (`EconomyXP`); it drops when skills are bought.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xp: Option<u32>,
    /// Hacksilver on hand.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hacksilver: Option<u32>,
    /// Iðunn Apples found, of 9 (three per health upgrade). Equals 3 × health
    /// upgrades + apples not yet used in every slot of the corpus; a value
    /// above 9 is dropped.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = UPGRADE_ITEMS)))]
    pub idunn_apples: Option<u32>,
    /// Horns of Blood Mead found, of 9 (three per rage upgrade). Equals 3 ×
    /// rage upgrades + horns not yet used in every slot of the corpus; a value
    /// above 9 is dropped.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = UPGRADE_ITEMS)))]
    pub horns_of_blood_mead: Option<u32>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    /// The difficulty in the record header equals the one in the second
    /// stream (always, in the corpus).
    pub difficulty_copies_agree: bool,
    /// The second stream and its attribute table read; `progress` is absent
    /// otherwise.
    pub attribute_table_read: bool,
}

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let mut saves = Vec::new();
    let mut seen: Vec<u64> = Vec::new();
    let candidates = files
        .iter()
        .filter(|file| file.file_name().eq_ignore_ascii_case(SAVE_FILE))
        .take(MAX_FILES);
    for file in candidates {
        if let Some((save, fingerprint)) = read_save(file) {
            // A copied folder holds the same file twice.
            if seen.contains(&fingerprint) {
                continue;
            }
            seen.push(fingerprint);
            saves.push(save);
        }
    }
    if saves.is_empty() {
        return None;
    }
    let newest = |save: &Save| save.slots.first().map(|slot| slot.saved_at_ms);
    saves.sort_by_key(|save| std::cmp::Reverse(newest(save)));
    serde_json::to_value(Document { saves }).ok()
}

fn read_save(file: &SaveFile) -> Option<(Save, u64)> {
    if file.size != FILE_BYTES {
        return None;
    }
    let mut reader = file.ranges().ok()?;
    let header = reader.read_range(0, HEADER_BYTES).ok()?;
    let word = |at| u32_le(&header, at);
    let valid = word(FILE_VERSION_AT)? == FILE_VERSION
        && word(SETTINGS_BYTES_AT)? == SETTINGS_BYTES
        && u64::from(word(SLOT_BYTES_AT)?) == SLOT_BYTES
        && u64::from(word(FILE_BYTES_AT)?) == FILE_BYTES;
    let build = word(FILE_BUILD_AT)?;
    if !valid || build == 0 {
        return None;
    }
    let mut fingerprint = Fnv::new(&header);
    let mut slots = Vec::new();
    for index in 0..SLOTS {
        let base = HEADER_BYTES + index * SLOT_BYTES;
        let Ok(record) = reader.read_range(base, SLOT_HEADER_BYTES) else {
            continue;
        };
        fingerprint.add(&record);
        if let Some(slot) = read_slot(&mut reader, base, index, &record) {
            slots.push(slot);
        }
    }
    if slots.is_empty() {
        return None;
    }
    slots.sort_by(|a, b| {
        b.saved_at_ms
            .cmp(&a.saved_at_ms)
            .then(b.save_count.cmp(&a.save_count))
            .then(a.index.cmp(&b.index))
    });
    let story_completed = header.get(STORY_DONE_AT)? & STORY_DONE_BIT != 0;
    Some((
        Save {
            build,
            story_completed,
            slots,
        },
        fingerprint.finish(),
    ))
}

fn read_slot(reader: &mut RangeReader, base: u64, index: u64, record: &[u8]) -> Option<Slot> {
    if record.len() < RECORD_FIELDS_END || record[..EMPTY_SLOT_BYTES].iter().all(|&byte| byte == 0)
    {
        return None;
    }
    let saved_at = u64_le(record, SAVE_TIME_AT)?;
    if u32_le(record, RECORD_VERSION_AT)? != RECORD_VERSION
        || !(MIN_TIME..MAX_TIME).contains(&saved_at)
    {
        return None;
    }
    let difficulty_value = u32_le(record, DIFFICULTY_AT)?;
    let stream = read_second_stream(reader, base);
    let difficulty_copies_agree = stream
        .as_ref()
        .is_some_and(|(byte, _)| u32::from(*byte) == difficulty_value);
    let progress = stream.and_then(|(_, table)| table).map(|table| Progress {
        xp: table.quantity(santa_monica::KRATOS_XP),
        hacksilver: table.quantity(santa_monica::HACKSILVER),
        idunn_apples: counted(&table, APPLES, APPLE_UPGRADES, APPLE_PIECES),
        horns_of_blood_mead: counted(&table, HORNS, HORN_UPGRADES, HORN_PIECES),
    });
    Some(Slot {
        index: u32::try_from(index).ok()?,
        saved_at_ms: i64::try_from(saved_at).ok()?.checked_mul(MS_PER_SECOND)?,
        build: u32_le(record, RECORD_BUILD_AT)?,
        title: santa_monica::title(record, TITLE_AT),
        realm: Realm::from_index(u32_le(record, REALM_AT)?),
        difficulty: Difficulty::from_value(difficulty_value),
        play_time_seconds: u32_le(record, PLAY_SECONDS_AT)?,
        save_count: u32_le(record, SAVE_COUNT_AT)?,
        new_game_plus: match record[NEW_GAME_PLUS_AT] {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        },
        integrity: Integrity {
            difficulty_copies_agree,
            attribute_table_read: progress.is_some(),
        },
        progress,
    })
}

/// The second stream's difficulty byte, and its attribute table when it reads.
fn read_second_stream(reader: &mut RangeReader, base: u64) -> Option<(u8, Option<AttributeTable>)> {
    let at = base + SECOND_STREAM;
    let head_len = SECOND_STREAM_HEAD + AttributeTable::HEADER_BYTES;
    let head = reader.read_range(at, head_len as u64).ok()?;
    let mark = SECOND_STREAM_MARK_AT..SECOND_STREAM_MARK_AT + SECOND_STREAM_MARK.len();
    if head.len() < head_len
        || !head.starts_with(&SECOND_STREAM_START)
        || head[mark] != SECOND_STREAM_MARK
    {
        return None;
    }
    let difficulty = head[SECOND_STREAM_DIFFICULTY_AT];
    // The size counts from the end of the size field.
    let stream_len = usize::try_from(u32_le(&head, SECOND_STREAM_SIZE_AT)?).ok()?;
    let table = AttributeTable::byte_len(&head[SECOND_STREAM_HEAD..], MAX_ROWS)
        .filter(|&len| len <= stream_len)
        .and_then(|len| {
            let bytes = reader
                .read_range(at + SECOND_STREAM_HEAD as u64, len as u64)
                .ok()?;
            AttributeTable::read(&bytes, MAX_ROWS)
        });
    Some((difficulty, table))
}

/// A count the game keeps as a total plus `upgrades` (one per
/// [`ITEMS_PER_UPGRADE`]) and `pieces` (the remainder); the total only when
/// the three agree and it is within [`UPGRADE_ITEMS`].
fn counted(table: &AttributeTable, total: u64, upgrades: u64, pieces: u64) -> Option<u32> {
    let count = table.quantity(total)?;
    let upgrades = table.quantity(upgrades).unwrap_or(0);
    let pieces = table.quantity(pieces).unwrap_or(0);
    let items = u64::from(upgrades) * u64::from(ITEMS_PER_UPGRADE) + u64::from(pieces);
    (items == u64::from(count) && count <= UPGRADE_ITEMS).then_some(count)
}

/// FNV-1a over the bytes a file was told apart by.
struct Fnv(u64);

impl Fnv {
    /// The 64-bit FNV offset basis: the hash of no bytes.
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    /// The 64-bit FNV prime, multiplied in after each byte.
    const PRIME: u64 = 0x0100_0000_01b3;

    fn new(bytes: &[u8]) -> Self {
        let mut hash = Self(Self::OFFSET_BASIS);
        hash.add(bytes);
        hash
    }

    fn add(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(Self::PRIME);
        }
    }

    fn finish(&self) -> u64 {
        self.0
    }
}
