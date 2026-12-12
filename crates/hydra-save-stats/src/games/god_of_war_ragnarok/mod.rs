//! God of War Ragnarök (PC port, Steam 2322010).
//!
//! Saves live in `Saved Games/God of War Ragnarök/<id>/`: one checkpoint per
//! `GOWRSAVE<n>` file (0.8 to 3.3 MB). Story saves use the low numbers and
//! the Valhalla mode 70 and 71. `userpreferences` (settings) is not read. No
//! compression, encryption or checksum.
//!
//! File layout (PC, generation 2), confirmed on every file of the corpus:
//! - `0x00..0x40` file header: `u64 time`, `u32 8`, `u32 build`, `u32 0x2B8`,
//!   `u32 0x8C0400`, `u32` the sum of the three stream sizes.
//! - `0x40..0x440` record header: `u64 time`, `u32 35`, `u32 build`, the title
//!   at 0x50 ("Realm - Area - Objective" in the game's language), `u32` play
//!   seconds at 0x190, the tail, state and stream1 sizes at 0x198, the
//!   objective's string id at 0x1B0, the realm index at 0x1B8, the save
//!   counter at 0x1BC, the mode byte at 0x1C0 (bit 0x01 New Game+, 0x08
//!   Valhalla; 2, 3, 6, 10 and 26 occur), the Give Me Story flag at 0x1C2,
//!   the difficulty at 0x1C3, and a 32-byte section version table at 0x1C4.
//! - `0x440` the state stream: a chain of length-prefixed sections. `s1` is
//!   the journal (`u32 count`, then `{u64 id, u64 value, f64}`; a counter is
//!   `value >> 11`); `s4` is the hero attribute table (`formats::santa_monica`).
//! - `0x80440` stream1, whose first section holds the difficulty again;
//!   `0xC0440` the tail, which ends in `FF FF FF FF`. Some files carry stale
//!   bytes after it.
//!
//! Every save file is listed, newest first. Each file is opened once for its
//! header and the two small checks (`SaveFile::ranges`). The state stream
//! (190-260 KB) of story saves is read for at most [`MAX_STATE_READ`] bytes
//! per snapshot, newest first; older saves past that budget keep their header
//! fields only. Valhalla saves keep their own tables, which are not read, so
//! their state stream is skipped.
//!
//! Not read, because nothing in the saves ties a value to a meaning:
//! completion, deaths, artifacts and lore, weapon levels, skills, the gear
//! list, health and rage, the Valhalla currencies, achievements, and the
//! journal counters other than the favors below. The journal holds hundreds
//! of other counters, some of which stop at totals the guides give for other
//! collectibles (15, 10, 14), but no source names their ids; the Raven Tree
//! gifts and Týr's statue counters are named by the source but their meaning
//! was not confirmed.
//!
//! Sources: blai30/save-converters (MIT, `games/playstation/god-of-war-ragnarok`)
//! for the header, the stream offsets and the state chain grammar; facts only,
//! no code copied, from Alexsander720/continue (GPL-3.0,
//! `ddsaves/god_of_war_ragnarok.py`: play time, save counter, the journal
//! counter ids and totals, the Nornir chest and horn ids, the health and rage
//! tier rows), the Forja GoWR editor (no license: the difficulty values, the
//! ravens counter encoding) and xcier's GOW-Ragnarok-Editor (no license: the
//! XP ids per character). The upgrade arithmetic and every total were checked
//! on real saves; the totals of 35 chests and 15 apples and horns match
//! public guides.

use serde::Serialize;

use crate::bytes::{Reader, u16_le, u32_le, u64_le};
use crate::formats::santa_monica::{self, AttributeTable, Realm};
use crate::{Game, SaveFile};

pub const GAME: Game = Game {
    slug: "god-of-war-ragnarok",
    contract_version: 1,
    steam_app_ids: &["2322010"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// Save file names: this prefix, any case, then the save number in decimal.
const SAVE_PREFIX: &str = "GOWRSAVE";
/// Longest save number, in digits.
const MAX_NUMBER_DIGITS: usize = 4;
/// The highest save number of [`MAX_NUMBER_DIGITS`] digits.
#[cfg(feature = "schemas")]
const MAX_SAVE_NUMBER: u32 = 10_u32.pow(MAX_NUMBER_DIGITS as u32) - 1;

/// The file header and the record header; the state stream starts here.
const HEADER_BYTES: usize = 0x440;

// File header fields, as byte offsets.
/// `u64` save time, the same as [`RECORD_TIME_AT`].
const FILE_TIME_AT: usize = 0x00;
/// `u32` file format version, [`FILE_VERSION`].
const FILE_VERSION_AT: usize = 0x08;
/// `u32` game build, the same as [`BUILD_AT`].
const FILE_BUILD_AT: usize = 0x0C;
/// `u32` preferences size, [`PREFERENCES_BYTES`].
const PREFERENCES_BYTES_AT: usize = 0x10;
/// `u32` stream capacity, [`CAPACITY`].
const CAPACITY_AT: usize = 0x14;
/// `u32` sum of the three stream sizes.
const STREAMS_BYTES_AT: usize = 0x18;
/// File format version.
const FILE_VERSION: u32 = 8;
/// Size of the preferences the header declares.
const PREFERENCES_BYTES: u32 = 0x2B8;
/// Space the header declares for the streams.
const CAPACITY: u32 = 0x8C_0400;

// Record header fields, as byte offsets from the file start.
/// `u64` save time in Unix seconds.
const RECORD_TIME_AT: usize = 0x40;
/// `u32` record version, [`RECORD_VERSION`].
const RECORD_VERSION_AT: usize = 0x48;
/// `u32` game build.
const BUILD_AT: usize = 0x4C;
/// The title, `santa_monica::TITLE_BYTES` long.
const TITLE_AT: usize = 0x50;
/// `u32` play time in seconds.
const PLAY_SECONDS_AT: usize = 0x190;
/// `u32` size of the tail stream.
const TAIL_BYTES_AT: usize = 0x198;
/// `u32` size of the state stream.
const STATE_BYTES_AT: usize = 0x19C;
/// `u32` size of stream1.
const STREAM1_BYTES_AT: usize = 0x1A0;
/// `u32` string id of the title's objective.
const OBJECTIVE_AT: usize = 0x1B0;
/// `u32` realm index.
const REALM_AT: usize = 0x1B8;
/// `u32` save counter.
const SAVE_COUNT_AT: usize = 0x1BC;
/// `u8` mode bits ([`MODE_NEW_GAME_PLUS`], [`MODE_VALHALLA`]).
const MODE_AT: usize = 0x1C0;
/// `u8` Give Me Story flag, the high byte of the stored difficulty.
const STORY_FLAG_AT: usize = 0x1C2;
/// `u8` difficulty level, the low byte of the stored difficulty.
const DIFFICULTY_AT: usize = 0x1C3;
/// The section version table, one byte per entry.
const VERSIONS_AT: usize = 0x1C4;
/// Entries of the section version table.
const VERSIONS: usize = 32;
/// Record header version.
const RECORD_VERSION: u32 = 35;
/// Mode bit of a New Game+ playthrough.
const MODE_NEW_GAME_PLUS: u8 = 0x01;
/// Mode bit of a Valhalla save.
const MODE_VALHALLA: u8 = 0x08;
/// The stored difficulty of Give Me Story: the story flag (high byte) over
/// Give Me Grace (low byte 0).
const GIVE_ME_STORY: u16 = 0x100;

/// Where the state stream starts.
const STATE_AT: usize = 0x440;
/// Where stream1 starts.
const STREAM1_AT: u64 = 0x8_0440;
/// Where the tail stream starts.
const TAIL_AT: u64 = 0xC_0440;
/// Bytes of stream1's first section read: its `u16` length and the
/// difficulty.
const STREAM1_HEAD_BYTES: u64 = 4;
/// The length of stream1's first section: one `u16`, the difficulty.
const STREAM1_DIFFICULTY_LEN: u16 = 2;
/// Offset of the `u16` difficulty in stream1.
const STREAM1_DIFFICULTY_AT: usize = 2;
/// The last bytes of the tail stream.
const END_MARKER: [u8; 4] = [0xFF; 4];
/// Length of [`END_MARKER`].
const END_MARKER_BYTES: u64 = END_MARKER.len() as u64;

// The state chain's section versions: entries of the version table.
/// Entry whose version decides `s2`'s length width.
const S2_VERSION: usize = 19;
/// From this version on, `s2`'s length is a `u32` (else a `u16`).
const S2_WIDE_FROM: u8 = 3;
/// Entry whose version decides `s9`'s length width.
const S9_VERSION: usize = 26;
/// From this version on, `s9`'s length is a `u32` (else a `u16`).
const S9_WIDE_FROM: u8 = 4;
/// Entry that is set when `s11` exists.
const S11_VERSION: usize = 31;
/// `s5` to `s8`: four sections with a `u16` length.
const S5_TO_S8: usize = 4;
/// The byte between `s9` and `s10`.
const S9_PAD_BYTES: usize = 1;

/// Real files are under 3.5 MB.
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
/// Save files looked at per snapshot; real snapshots have up to 71.
const MAX_FILES: usize = 128;
/// Snapshot files looked through for those saves: other files share the
/// folder.
const MAX_LISTED_FILES: usize = 4 * MAX_FILES;
/// Real state streams are 190-260 KB.
const MAX_STATE_BYTES: usize = 4 * 1024 * 1024;
/// State stream bytes read per snapshot, newest save first. Save numbers 0
/// to 71 occur; 72 saves with the biggest state stream seen need 19 MB.
const MAX_STATE_READ: usize = 24 * 1024 * 1024;
/// Journal entries read; real journals have up to about 1,300.
const MAX_JOURNAL: usize = 20_000;
/// Attribute table rows read; real tables have up to 310.
const MAX_ROWS: usize = 20_000;
/// Earliest save time accepted, in Unix seconds: 2022-01-01, the game's
/// release year.
const MIN_TIME: u64 = 1_640_995_200;
/// End of the save times accepted, in Unix seconds: 2100-01-01.
const MAX_TIME: u64 = 4_102_444_800;
/// Milliseconds per second, for `saved_at_ms`.
const MS_PER_SECOND: i64 = 1000;
/// [`MIN_TIME`] in milliseconds, the schema's lower bound of `saved_at_ms`.
#[cfg(feature = "schemas")]
const MIN_TIME_MS: i64 = MIN_TIME as i64 * MS_PER_SECOND;
/// [`MAX_TIME`] in milliseconds, the schema's upper bound of `saved_at_ms`.
#[cfg(feature = "schemas")]
const MAX_TIME_MS: i64 = MAX_TIME as i64 * MS_PER_SECOND;
/// Longest title: the field less its closing NUL.
#[cfg(feature = "schemas")]
const MAX_TITLE_CHARS: usize = santa_monica::TITLE_BYTES - 1;

// Attribute rows (u64 name hashes).
/// Atreus's XP left to spend.
const ATREUS_XP: u64 = 0xa1d0_28f9_b467_e25c;
/// Freya's XP left to spend.
const FREYA_XP: u64 = 0xe577_d004_da4f_5243;
/// Nornir chests opened, with the game's total.
const NORNIR_CHESTS: (u64, u32) = (0x5541_85f2_5efb_1f0a, 35);
/// The game's horn row, which stops at [`HORN_ROW_CAP`] in the corpus; only
/// a check here.
const BLOOD_MEAD_HORNS: u64 = 0x2c22_ff2c_43dd_da89;
/// Where [`BLOOD_MEAD_HORNS`] stops.
const HORN_ROW_CAP: u32 = 9;
// Health and rage upgrades (the same level ids as the 2018 game): the level
// row, then one row per level with the items found toward the next level.
// Level `n` costs `n` items, so five levels take 1 + 2 + 3 + 4 + 5 = 15.
/// Health upgrade level.
const HEALTH_LEVEL: u64 = 0x0268_29c3_6533_83d6;
/// Apples toward the next health level, one row per level.
const HEALTH_PARTS: [u64; UPGRADE_LEVELS] = [
    0x638e_76c7_e822_f035,
    0x638e_76c7_e822_f424,
    0x638e_76c7_e822_0bd3,
    0x638e_76c7_e822_0fc2,
    0x638e_76c7_e822_03f1,
];
/// Rage upgrade level.
const RAGE_LEVEL: u64 = 0x3765_5952_63e8_ee1a;
/// Horns toward the next rage level, one row per level.
const RAGE_PARTS: [u64; UPGRADE_LEVELS] = [
    0x6cf0_1afb_41a1_421e,
    0x6cf0_1afb_41a1_5e6f,
    0x6cf0_1afb_41a1_5a78,
    0x6cf0_1afb_41a1_5649,
    0x6cf0_1afb_41a1_525a,
];
/// Upgrade levels of health, and of rage.
const UPGRADE_LEVELS: usize = 5;
/// The highest health or rage level, [`UPGRADE_LEVELS`] as a level.
const MAX_UPGRADE_LEVEL: u32 = UPGRADE_LEVELS as u32;
/// Iðunn Apples, and Horns of Blood Mead, in the game: the cost of every
/// level, 15 of each.
#[cfg(feature = "schemas")]
const UPGRADE_ITEMS: u32 = levels_cost(MAX_UPGRADE_LEVEL);

// Journal counters of the favors, with their totals.
/// Odin's ravens destroyed.
const ODINS_RAVENS: (u64, u32) = (0x105a_6147_d2e8_8ae8, 48);
/// Draugr holes cleared.
const DRAUGR_HOLES: (u64, u32) = (0x3464_c4e4_1540_373b, 6);
/// Hel's tears closed.
const HEL_TEARS: (u64, u32) = (0x76eb_cccd_e0af_c298, 6);
/// Lost Lindwyrms caught.
const LINDWYRMS_CAUGHT: (u64, u32) = (0x372c_8ab1_144b_79b4, 6);
/// Lost Lindwyrms returned.
const LINDWYRMS_RETURNED: (u64, u32) = (0x7783_79d9_a83d_efde, 6);
/// Stags of Yggdrasil found.
const STAGS: (u64, u32) = (0xc2ea_ec29_a545_69f6, 4);
/// Berserker souls defeated.
const BERSERKER_SOULS: (u64, u32) = (0xb2c7_e8ee_bfb1_cd22, 12);
/// Nine Realms in Bloom flowers found.
const NINE_REALMS_IN_BLOOM: (u64, u32) = (0x7c77_37d8_ec5f_c8d1, 9);
/// A counter's value is the count times this.
const COUNTER_UNIT: u64 = 0x800;

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// Every `GOWRSAVE<n>` that passes the header checks and is long enough
    /// for the streams its header declares, newest first.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = MAX_FILES)))]
    pub saves: Vec<Save>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Save {
    /// The file name, `GOWRSAVE<n>`.
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^GOWRSAVE[0-9]{1,4}$"))
    )]
    pub file: String,
    /// The `n` of `GOWRSAVE<n>`: 70 and 71 hold Valhalla runs.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_SAVE_NUMBER)))]
    pub number: u32,
    /// Save time from the record header.
    #[cfg_attr(feature = "schemas", schemars(range(min = MIN_TIME_MS, max = MAX_TIME_MS)))]
    pub saved_at_ms: i64,
    pub build: u32,
    pub mode: Mode,
    /// A New Game+ playthrough (bit 0x01 of the mode byte). Such saves keep
    /// the finished run's save counter and its chests and Hacksilver while
    /// their play time starts again.
    pub new_game_plus: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub difficulty: Option<Difficulty>,
    /// Play time in seconds: of the playthrough for a story save, of the
    /// Valhalla mode for a Valhalla save. It grows with the save counter.
    pub play_time_seconds: u32,
    /// Saves made in this playthrough line, this one included: one more on
    /// every checkpoint, and it carries into New Game+.
    pub save_count: u32,
    /// Realm of the checkpoint (index at 0x1B8). The index matches the realm
    /// the title names in every story save of the corpus, in several languages.
    /// Absent for Valhalla saves (they store Midgard's index).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub realm: Option<Realm>,
    /// The game's string id of the objective in the title (0x1B0): the same
    /// id in every language. Absent when the title has no objective.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub objective_id: Option<u32>,
    /// "Realm - Area - Objective" in the game's language, as the load menu
    /// shows it. The objective is the main quest's name while one is active.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = MAX_TITLE_CHARS)))]
    pub title: Option<String>,
    /// From the state stream; story saves only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<Progress>,
    pub integrity: Integrity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Story,
    /// The Valhalla mode (bit 0x08 of the mode byte; every such save is
    /// titled Valhalla).
    Valhalla,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Difficulty {
    /// Give Me Story: the story flag over Give Me Grace (stored as 256).
    Story,
    /// Give Me Grace (0).
    Grace,
    /// Give Me Balance (1).
    Balance,
    /// Give Me No Mercy (2).
    NoMercy,
    /// Give Me God of War (3).
    GodOfWar,
}

impl Difficulty {
    /// From the stored `u16`: level in the low byte, the story flag in the
    /// high one.
    fn from_value(value: u16) -> Option<Self> {
        Some(match value {
            GIVE_ME_STORY => Self::Story,
            0 => Self::Grace,
            1 => Self::Balance,
            2 => Self::NoMercy,
            3 => Self::GodOfWar,
            _ => return None,
        })
    }
}

/// A field is absent when the save has no row or journal entry for it,
/// which is how the game stores "never had any" or "favor not started".
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// XP left to spend, per character; it drops when skills are bought.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kratos_xp: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub atreus_xp: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub freya_xp: Option<u32>,
    /// Hacksilver on hand.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hacksilver: Option<u32>,
    /// Nornir chests opened, of 35. Never goes down along a playthrough, and
    /// keeps counting after the apples and horns are full (the last chests
    /// give resources); a value above 35 is dropped.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = NORNIR_CHESTS.1)))]
    pub nornir_chests: Option<u32>,
    /// Iðunn Apples found, of 15. From the health upgrade rows: upgrade `n`
    /// costs `n` apples, and the row of the current upgrade holds the apples
    /// toward the next. Apples and horns add up to the chests opened until
    /// both are full, in every save of the corpus.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = UPGRADE_ITEMS)))]
    pub idunn_apples: Option<u32>,
    /// Horns of Blood Mead found, of 15. From the rage upgrade rows, as for
    /// the apples; the game's own horn row stops at 9 and must agree.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = UPGRADE_ITEMS)))]
    pub horns_of_blood_mead: Option<u32>,
    pub favors: Favors,
}

/// Journal counters of the world favors. Each total is reached by many
/// saves of the corpus and never passed; a value above it is dropped.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Favors {
    /// The Eyes of Odin: Odin's ravens destroyed, of 48.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = ODINS_RAVENS.1)))]
    pub odins_ravens: Option<u32>,
    /// Draugr holes cleared, of 6.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = DRAUGR_HOLES.1)))]
    pub draugr_holes: Option<u32>,
    /// Hel's tears (rifts) closed, of 6.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = HEL_TEARS.1)))]
    pub hel_tears: Option<u32>,
    /// Lost Lindwyrms caught, of 6.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = LINDWYRMS_CAUGHT.1)))]
    pub lindwyrms_caught: Option<u32>,
    /// Lost Lindwyrms returned, of 6; never more than caught.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = LINDWYRMS_RETURNED.1)))]
    pub lindwyrms_returned: Option<u32>,
    /// Stags of Yggdrasil found, of 4.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = STAGS.1)))]
    pub stags_of_yggdrasil: Option<u32>,
    /// Berserker souls defeated, of 12.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = BERSERKER_SOULS.1)))]
    pub berserker_souls: Option<u32>,
    /// Nine Realms in Bloom: flowers found, of 9.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = NINE_REALMS_IN_BLOOM.1)))]
    pub nine_realms_in_bloom: Option<u32>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    /// The state stream's sections end exactly at its declared size. Absent
    /// when it was not read: a Valhalla save, past the snapshot's read budget,
    /// or too big.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state_chain_closed: Option<bool>,
    /// The difficulty in the record header equals the one in stream1.
    /// Absent when stream1 could not be read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub difficulty_copies_agree: Option<bool>,
    /// The tail stream ends in `FF FF FF FF` where its size says.
    pub end_marker: bool,
}

/// What the record header gives, before any other read.
struct Header {
    saved_at: u64,
    build: u32,
    play_seconds: u32,
    state_len: usize,
    tail_len: u64,
    objective_id: u32,
    realm_index: u32,
    save_count: u32,
    mode: u8,
    /// Level in the low byte, the story flag in the high one.
    difficulty: u16,
    versions: [u8; VERSIONS],
    title: Option<String>,
}

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let mut found = Vec::new();
    for file in files.iter().take(MAX_LISTED_FILES) {
        if found.len() >= MAX_FILES {
            break;
        }
        let Some(number) = save_number(file.file_name()) else {
            continue;
        };
        if file.size > MAX_FILE_BYTES {
            continue;
        }
        if let Some(head) = read_head(file) {
            found.push((file, number, head));
        }
    }
    if found.is_empty() {
        return None;
    }
    found.sort_by(|(_, a_number, a), (_, b_number, b)| {
        b.header
            .saved_at
            .cmp(&a.header.saved_at)
            .then(b.header.save_count.cmp(&a.header.save_count))
            .then(a_number.cmp(b_number))
    });
    let mut budget = MAX_STATE_READ;
    let mut saves = Vec::with_capacity(found.len());
    for (file, number, head) in found {
        if let Some(save) = read_save(file, number, head, &mut budget) {
            saves.push(save);
        }
    }
    if saves.is_empty() {
        return None;
    }
    serde_json::to_value(Document { saves }).ok()
}

/// `GOWRSAVE<n>`, any case.
fn save_number(name: &str) -> Option<u32> {
    let prefix = name.get(..SAVE_PREFIX.len())?;
    let digits = name.get(SAVE_PREFIX.len()..)?;
    if !prefix.eq_ignore_ascii_case(SAVE_PREFIX)
        || digits.is_empty()
        || digits.len() > MAX_NUMBER_DIGITS
        || !digits.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    digits.parse().ok()
}

fn read_header(bytes: &[u8]) -> Option<Header> {
    let word = |at| u32_le(bytes, at);
    let saved_at = u64_le(bytes, RECORD_TIME_AT)?;
    let build = word(BUILD_AT)?;
    let (tail, state, stream1) = (
        word(TAIL_BYTES_AT)?,
        word(STATE_BYTES_AT)?,
        word(STREAM1_BYTES_AT)?,
    );
    let streams = u64::from(tail) + u64::from(state) + u64::from(stream1);
    let valid = word(FILE_VERSION_AT)? == FILE_VERSION
        && word(PREFERENCES_BYTES_AT)? == PREFERENCES_BYTES
        && word(CAPACITY_AT)? == CAPACITY
        && word(RECORD_VERSION_AT)? == RECORD_VERSION
        && u64_le(bytes, FILE_TIME_AT)? == saved_at
        && word(FILE_BUILD_AT)? == build
        && u64::from(word(STREAMS_BYTES_AT)?) == streams
        && (MIN_TIME..MAX_TIME).contains(&saved_at);
    if !valid {
        return None;
    }
    let versions: [u8; VERSIONS] = bytes
        .get(VERSIONS_AT..VERSIONS_AT + VERSIONS)?
        .try_into()
        .ok()?;
    Some(Header {
        saved_at,
        build,
        play_seconds: word(PLAY_SECONDS_AT)?,
        state_len: usize::try_from(state).ok()?,
        tail_len: u64::from(tail),
        objective_id: word(OBJECTIVE_AT)?,
        realm_index: word(REALM_AT)?,
        save_count: word(SAVE_COUNT_AT)?,
        mode: *bytes.get(MODE_AT)?,
        difficulty: u16::from_le_bytes([*bytes.get(DIFFICULTY_AT)?, *bytes.get(STORY_FLAG_AT)?]),
        versions,
        title: santa_monica::title(bytes, TITLE_AT),
    })
}

/// The record header and the two small checks, read with one open of the
/// file.
struct Head {
    header: Header,
    difficulty_copies_agree: Option<bool>,
    end_marker: bool,
}

fn read_head(file: &SaveFile) -> Option<Head> {
    let mut reader = file.ranges().ok()?;
    let bytes = reader.read_range(0, HEADER_BYTES as u64).ok()?;
    // The tail must fit: a cut-off file gives nothing.
    let header = read_header(&bytes)
        .filter(|header| file.size >= TAIL_AT.saturating_add(header.tail_len))?;
    let stream1 = reader.read_range(STREAM1_AT, STREAM1_HEAD_BYTES).ok();
    let difficulty_copies_agree = stream1
        .as_deref()
        .and_then(|head| Some((u16_le(head, 0)?, u16_le(head, STREAM1_DIFFICULTY_AT)?)))
        .map(|(len, value)| len == STREAM1_DIFFICULTY_LEN && value == header.difficulty);
    let end_marker = header.tail_len >= END_MARKER_BYTES
        && reader
            .read_range(
                TAIL_AT + header.tail_len - END_MARKER_BYTES,
                END_MARKER_BYTES,
            )
            .is_ok_and(|bytes| bytes == END_MARKER);
    Some(Head {
        header,
        difficulty_copies_agree,
        end_marker,
    })
}

fn read_save(file: &SaveFile, number: u32, head: Head, budget: &mut usize) -> Option<Save> {
    let Head {
        header,
        difficulty_copies_agree,
        end_marker,
    } = head;
    let valhalla = header.mode & MODE_VALHALLA != 0;
    let state_end = STATE_AT.checked_add(header.state_len)?;
    // Valhalla saves give no progress, so their state is neither read nor
    // charged to the budget.
    let state =
        (!valhalla && header.state_len <= MAX_STATE_BYTES && state_end <= *budget).then(|| {
            *budget -= state_end;
            file.read_prefix(state_end as u64)
                .ok()
                .filter(|bytes| bytes.len() == state_end)
                .and_then(|bytes| {
                    let sections = walk_state(&bytes, &header.versions)?;
                    Some((bytes, sections))
                })
        });
    let progress = match &state {
        Some(Some((bytes, sections))) => read_progress(bytes, sections),
        _ => None,
    };
    Some(Save {
        file: format!("{SAVE_PREFIX}{number}"),
        number,
        saved_at_ms: i64::try_from(header.saved_at)
            .ok()?
            .checked_mul(MS_PER_SECOND)?,
        build: header.build,
        mode: if valhalla {
            Mode::Valhalla
        } else {
            Mode::Story
        },
        new_game_plus: header.mode & MODE_NEW_GAME_PLUS != 0,
        difficulty: Difficulty::from_value(header.difficulty),
        play_time_seconds: header.play_seconds,
        save_count: header.save_count,
        realm: if valhalla {
            None
        } else {
            Realm::from_index(header.realm_index)
        },
        objective_id: (header.objective_id != 0).then_some(header.objective_id),
        title: header.title,
        progress,
        integrity: Integrity {
            state_chain_closed: state.as_ref().map(Option::is_some),
            difficulty_copies_agree,
            end_marker,
        },
    })
}

/// Sections of the state stream that are read, as `(start, end)`.
struct Sections {
    journal: (usize, usize),
    attributes: (usize, usize),
}

/// Walks the state chain the way the PC loader does (save-converters'
/// grammar): `s0` u16, `s1` u16, `s2` u32 when version 19 is 3 or more else
/// u16, `s3` u16, `s4` u32, `s5`-`s8` u16, `s9` u32 when version 26 is 4 or
/// more else u16, one byte, `s10` u32, then `s11` u16 when version 31 is set
/// and bytes are left (Valhalla saves). The chain must end exactly at the
/// end of `bytes`.
fn walk_state(bytes: &[u8], versions: &[u8; VERSIONS]) -> Option<Sections> {
    fn section(reader: &mut Reader, wide: bool) -> Option<(usize, usize)> {
        let len = if wide {
            usize::try_from(reader.u32()?).ok()?
        } else {
            usize::from(reader.u16()?)
        };
        let start = reader.pos();
        reader.skip(len)?;
        Some((start, reader.pos()))
    }
    let mut reader = Reader::at(bytes, STATE_AT);
    section(&mut reader, false)?;
    let journal = section(&mut reader, false)?;
    section(&mut reader, versions[S2_VERSION] >= S2_WIDE_FROM)?;
    section(&mut reader, false)?;
    let attributes = section(&mut reader, true)?;
    for _ in 0..S5_TO_S8 {
        section(&mut reader, false)?;
    }
    section(&mut reader, versions[S9_VERSION] >= S9_WIDE_FROM)?;
    reader.skip(S9_PAD_BYTES)?;
    section(&mut reader, true)?;
    if reader.remaining() > 0 && versions[S11_VERSION] != 0 {
        section(&mut reader, false)?;
    }
    (reader.remaining() == 0).then_some(Sections {
        journal,
        attributes,
    })
}

fn read_progress(bytes: &[u8], sections: &Sections) -> Option<Progress> {
    let (start, end) = sections.attributes;
    let table = AttributeTable::read(bytes.get(start..end)?, MAX_ROWS)?;
    let journal = Journal::read(bytes.get(sections.journal.0..sections.journal.1)?)?;
    let chests = table
        .quantity(NORNIR_CHESTS.0)
        .filter(|&chests| chests <= NORNIR_CHESTS.1);
    let apples = upgrade_items(&table, HEALTH_LEVEL, &HEALTH_PARTS);
    let horns = upgrade_items(&table, RAGE_LEVEL, &RAGE_PARTS)
        .filter(|&horns| table.quantity(BLOOD_MEAD_HORNS) == Some(horns.min(HORN_ROW_CAP)));
    // Both come only from Nornir chests.
    let found = apples.unwrap_or(0) + horns.unwrap_or(0);
    let (apples, horns) = if chests.is_some_and(|chests| found <= chests) {
        (apples, horns)
    } else {
        (None, None)
    };
    let caught = journal.counter(LINDWYRMS_CAUGHT);
    Some(Progress {
        kratos_xp: table.quantity(santa_monica::KRATOS_XP),
        atreus_xp: table.quantity(ATREUS_XP),
        freya_xp: table.quantity(FREYA_XP),
        hacksilver: table.quantity(santa_monica::HACKSILVER),
        nornir_chests: chests,
        idunn_apples: apples,
        horns_of_blood_mead: horns,
        favors: Favors {
            odins_ravens: journal.counter(ODINS_RAVENS),
            draugr_holes: journal.counter(DRAUGR_HOLES),
            hel_tears: journal.counter(HEL_TEARS),
            lindwyrms_caught: caught,
            lindwyrms_returned: journal
                .counter(LINDWYRMS_RETURNED)
                .filter(|&returned| caught.is_some_and(|caught| returned <= caught)),
            stags_of_yggdrasil: journal.counter(STAGS),
            berserker_souls: journal.counter(BERSERKER_SOULS),
            nine_realms_in_bloom: journal.counter(NINE_REALMS_IN_BLOOM),
        },
    })
}

/// Items found toward the upgrades whose level row is `level`: the cost of
/// every level reached (`1 + 2 + ... + level`) plus the items in the row of
/// the current level. `None` when another level's row is not empty or the
/// current one holds a whole level's cost.
fn upgrade_items(table: &AttributeTable, level: u64, parts: &[u64; UPGRADE_LEVELS]) -> Option<u32> {
    let level = table.quantity(level)?;
    if level > MAX_UPGRADE_LEVEL {
        return None;
    }
    let mut toward_next = 0;
    for (index, &row) in (0..).zip(parts) {
        let quantity = table.quantity(row).unwrap_or(0);
        if index == level {
            toward_next = quantity;
        } else if quantity != 0 {
            return None;
        }
    }
    (toward_next <= level).then(|| levels_cost(level) + toward_next)
}

/// Items levels 1 to `level` cost together, level `n` costing `n`:
/// `1 + 2 + ... + level`.
const fn levels_cost(level: u32) -> u32 {
    level * (level + 1) / 2
}

/// The `s1` journal: `u32 count`, then `count` entries of `u64 id`,
/// `u64 value` and an `f64`, exactly filling the section.
struct Journal {
    entries: Vec<(u64, u64)>,
}

impl Journal {
    /// The `u32` entry count before the entries.
    const COUNT_BYTES: usize = 4;
    /// One entry: `u64 id`, `u64 value`, `f64`.
    const ENTRY: usize = 24;

    fn read(bytes: &[u8]) -> Option<Self> {
        let count = usize::try_from(u32_le(bytes, 0)?).ok()?;
        if count > MAX_JOURNAL || Self::COUNT_BYTES + count.checked_mul(Self::ENTRY)? != bytes.len()
        {
            return None;
        }
        let mut reader = Reader::at(bytes, Self::COUNT_BYTES);
        let mut entries = Vec::with_capacity(count);
        for _ in 0..count {
            let id = reader.u64()?;
            let value = reader.u64()?;
            reader.u64()?;
            entries.push((id, value));
        }
        Some(Self { entries })
    }

    /// The counter `id`, when it is a whole number of units within `total`.
    fn counter(&self, (id, total): (u64, u32)) -> Option<u32> {
        let (_, value) = self.entries.iter().find(|(entry, _)| *entry == id)?;
        if value % COUNTER_UNIT != 0 {
            return None;
        }
        let count = u32::try_from(value / COUNTER_UNIT).ok()?;
        (count <= total).then_some(count)
    }
}
