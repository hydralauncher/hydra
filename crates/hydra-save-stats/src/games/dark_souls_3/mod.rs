//! Dark Souls III. `DS30000.sl2` is a BND4 archive of twelve entries: ten
//! character slots (USER_DATA000-009), the system entry (USER_DATA010: settings,
//! slot occupancy and one load-screen card per slot) and USER_DATA011 (the
//! game's regulation, identical in every save, not decoded). Seamless Co-op
//! writes the same file as `DS30000.co2`, DS3 Open Server as `DS30000.ds3os`,
//! and one mod launcher as `DS30000.sl3`; all four are read alike.
//!
//! Each entry is an MD5 of the rest, a 16-byte IV and AES-128-CBC ciphertext
//! under one fixed key (Atvaark/DarkSoulsIII.FileFormats `DS3SaveUnpacker`,
//! MIT). The plaintext is a u32 length (0xC0000 for a slot, 0x60000 for the
//! system entry), the data and PKCS#7 padding. Offsets in this module count
//! from the start of that plaintext.
//!
//! A slot opens with a header of (offset, size) pairs into the slot
//! (JKAnderson/SoulsTemplates `USER_DATA000_DS3.bt`, Apache-2.0): play time in
//! milliseconds at 0x0C, the current map at 0x08, the journey (NG+) block and
//! the event flag region. 6144 item handles start at 0x70, 8 bytes each or 60
//! for weapons and armour, so the player block after them moves with the
//! inventory and is found by walking them (alfizari/Dark-Souls-3-Save-Editor,
//! MIT). The player block (stats, covenant points, estus allocation,
//! equipment, inventory 1920 rows, key items 128, attuned spells, quick items,
//! storage box 2176 rows, gestures, visited play regions) follows the template
//! and The-Grand-Archives/Dark-Souls-III-CT-TGA field names (no licence; field
//! facts only), each pinned on the corpus. The death counter and the two
//! bonfire ids just before the flag region were pinned on the corpus only.
//!
//! Event flags: 166 categories of 0x500 bytes; group 0 (ids below 10,000,000)
//! holds one global category, groups 1, 2, 5, 6 and 7 hold 33 each (a global
//! one, then one per map; group 5, the item lots, starts at category 67). Inside a
//! category the thousands digit picks a 128-byte block and a flag is bit
//! `31 - n % 32` of little-endian word `n / 32`. Arithmetic from
//! FrankvdStam/SoulSplitter (GPL-3.0, facts only); bit positions confirmed by
//! darthdemono/sl2-analyzer (Apache-2.0) and on the corpus. Flag lists: bosses,
//! bonfires, covenants, endings, world pickups, unique enemies and NPC rewards
//! from sl2-analyzer `db_ds3` (Apache-2.0), boss and bonfire ids also in The
//! Grand Archives table.
//!
//! Item, spell and gesture names come from `names.rs` (sl2-analyzer `db_ds3`, Apache-2.0, plus
//! The Grand Archives' `ITEM_ID` list and the Fextralife gesture list for ids it lacks). NPC
//! status, questline step and kill flags come from sl2-analyzer `npcs.json`, named from The
//! Grand Archives' event flag descriptions.
//!
//! Emulated Steam clients next to the save write `achievements.ini` (CODEX
//! layout) or `Stats/Achievements.ini`; their unlocked achievements are read
//! too. The SteamID in the system entry and in each slot's footer is never read.

mod names;
mod slot;
mod tables;
mod world;

use serde::Serialize;

use crate::bytes::{strip_bom, u32_le};
use crate::formats::aes::Aes128Decryptor;
use crate::formats::bnd4;
use crate::{Game, SaveFile};

pub use slot::Slot;

pub const GAME: Game = Game {
    slug: "dark-souls-3",
    contract_version: 1,
    steam_app_ids: &["374320"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

const SAVE_STEM: &str = "ds30000.";
const SLOT_COUNT: usize = 10;
const SYSTEM_ENTRY: usize = 10;
const SLOT_DATA_LEN: u32 = 0xC0000;
const SYSTEM_DATA_LEN: u32 = 0x60000;
const KEY: [u8; 16] = [
    0xFD, 0x46, 0x4D, 0x69, 0x5E, 0x69, 0xA3, 0x9A, 0x10, 0xE3, 0x19, 0xA7, 0xAC, 0xE8, 0xB7, 0xFA,
];
const IV_LEN: usize = 16;
const BLOCK_LEN: usize = 16;

/// System entry: a settings layout version (0 when the game never wrote settings).
const SYSTEM_SETTINGS_VERSION: usize = 0x04;
const SYSTEM_SETTINGS: usize = 0x10;
const SYSTEM_LAST_SLOT: usize = 0xFE8;
const SYSTEM_OCCUPIED: usize = 0x1098;
const SYSTEM_CARDS: usize = 0x10A2;
const CARD_LEN: usize = 0x22A;
const CARD_NAME: usize = 0x00;
const CARD_LEVEL: usize = 0x22;
const CARD_PLAYTIME: usize = 0x26;
const CARD_MAP: usize = 0x2E;
const CARD_PLACE_NAME: usize = 0x32;

const ACHIEVEMENTS_FILE: &str = "achievements.ini";
const MAX_INI_BYTES: u64 = 1 << 20;
/// ACH00 to ACH42.
const ACHIEVEMENT_COUNT: u32 = 43;
/// The PC release (2016-04-12) and 2100-01-01, in Unix seconds.
const FIRST_UNLOCK: i64 = 1_460_419_200;
const LAST_UNLOCK: i64 = 4_102_444_800;

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub files: Vec<FileInfo>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 160)))]
    pub slots: Vec<Slot>,
    /// Achievement files written by an emulated Steam client.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub achievements: Vec<AchievementFile>,
}

/// One save file (one per Steam account folder).
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FileInfo {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    /// Position among this snapshot's save files. Two Steam accounts on one PC
    /// give two files with the same relative path.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 15)))]
    pub file_index: u32,
    pub variant: SaveVariant,
    /// The file's modification time from the snapshot (Unix ms). The game stores
    /// no save time of its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modified_at_ms: Option<i64>,
    pub integrity: FileIntegrity,
    /// Slots the load menu shows.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub active_slots: u32,
    /// Slots deleted from the menu whose data is still in the file.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub deleted_slots_with_data: u32,
    /// 1-10, the slot the game loads by default (last played).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 10)))]
    pub last_played_slot: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<Settings>,
}

/// Which program wrote the file, from its extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SaveVariant {
    /// `DS30000.sl2`, the game itself.
    Sl2,
    /// `DS30000.co2`, the Seamless Co-op mod.
    Co2,
    /// `DS30000.sl3`, a mod launcher's copy.
    Sl3,
    /// `DS30000.ds3os`, the DS3 Open Server client.
    Ds3os,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FileIntegrity {
    /// Every entry's leading MD5 matches its IV and ciphertext.
    pub checksum_valid: bool,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 64)))]
    pub entries_checked: u32,
    /// Indexes of entries whose MD5 does not match (or that run past the file).
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    #[cfg_attr(feature = "schemas", schemars(inner(range(max = 63))))]
    pub bad_entries: Vec<u32>,
    /// Slot and system entries that decrypt to the expected length and padding.
    pub decryption_valid: bool,
    /// Indexes of slot or system entries that do not.
    #[cfg_attr(feature = "schemas", schemars(length(max = 11)))]
    #[cfg_attr(feature = "schemas", schemars(inner(range(max = 10))))]
    pub undecryptable_entries: Vec<u32>,
}

/// Game options, raw menu positions (sliders 0-10, option lists from 0).
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[cfg_attr(feature = "schemas", schemars(range(max = 10)))]
    pub camera_speed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 10)))]
    pub controller_vibration: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 10)))]
    pub brightness: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 10)))]
    pub music_volume: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 10)))]
    pub sound_effects_volume: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 10)))]
    pub voice_volume: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 3)))]
    pub blood: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 3)))]
    pub subtitles: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 3)))]
    pub hud: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 3)))]
    pub camera_x_axis: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 3)))]
    pub camera_y_axis: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 3)))]
    pub auto_lock_on: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 3)))]
    pub camera_auto_wall_recovery: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 3)))]
    pub reset_camera_y_axis: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 3)))]
    pub cinematic_effects: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 3)))]
    pub cross_region_play: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 3)))]
    pub voice_chat: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 3)))]
    pub manual_attack_aiming: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 3)))]
    pub auto_target: u32,
    /// Start online or offline.
    #[cfg_attr(feature = "schemas", schemars(range(max = 3)))]
    pub launch_setting: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 3)))]
    pub summon_sign_visibility: u32,
}

/// One emulator achievement file.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AchievementFile {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    pub format: AchievementFormat,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 43)))]
    pub unlocked_count: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 43, max = 43)))]
    pub total: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 43)))]
    pub unlocked: Vec<Achievement>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum AchievementFormat {
    /// `achievements.ini`: `[ACHnn]` with `Achieved` and `UnlockTime`.
    Codex,
    /// `Stats/Achievements.ini`: `[ACHnn]` with `achieved` and `timestamp`.
    AchievedTimestamp,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Achievement {
    /// Steam API name.
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^ACH(0\d|[1-3]\d|4[0-2])$"))
    )]
    pub id: String,
    /// Unix seconds; missing when the file holds no plausible time.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 1460419200_i64, max = 4102444800_i64))
    )]
    pub unlocked_at: Option<i64>,
}

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let mut document = Document::default();
    let decryptor = Aes128Decryptor::new(&KEY);
    let saves = files.iter().filter_map(|file| Some((file, variant(file)?)));
    for (file_index, (file, variant)) in saves.enumerate() {
        let Ok(bytes) = file.read() else {
            continue;
        };
        if let Some((info, slots)) = read_file(&decryptor, file, file_index as u32, variant, &bytes)
        {
            document.files.push(info);
            document.slots.extend(slots);
        }
    }
    for file in files
        .iter()
        .filter(|file| file.file_name().eq_ignore_ascii_case(ACHIEVEMENTS_FILE))
    {
        let Ok(bytes) = file.read_prefix(MAX_INI_BYTES) else {
            continue;
        };
        if let Some(achievements) = read_achievements(file, &bytes) {
            document.achievements.push(achievements);
        }
    }
    if document.files.is_empty() && document.achievements.is_empty() {
        return None;
    }
    serde_json::to_value(document).ok()
}

fn variant(file: &SaveFile) -> Option<SaveVariant> {
    let name = file.file_name().to_ascii_lowercase();
    match name.strip_prefix(SAVE_STEM)? {
        "sl2" => Some(SaveVariant::Sl2),
        "co2" => Some(SaveVariant::Co2),
        "sl3" => Some(SaveVariant::Sl3),
        "ds3os" => Some(SaveVariant::Ds3os),
        _ => None,
    }
}

fn read_file(
    decryptor: &Aes128Decryptor,
    file: &SaveFile,
    file_index: u32,
    variant: SaveVariant,
    bytes: &[u8],
) -> Option<(FileInfo, Vec<Slot>)> {
    let entries = bnd4::entries(bytes)?;
    if entries.len() <= SYSTEM_ENTRY {
        return None;
    }

    let mut bad_entries = Vec::new();
    let mut undecryptable = Vec::new();
    let mut plaintexts: Vec<Option<Vec<u8>>> = Vec::with_capacity(SYSTEM_ENTRY + 1);
    for (index, entry) in entries.iter().enumerate() {
        let Some((data, valid)) = entry.bytes(bytes).and_then(bnd4::checked_payload) else {
            bad_entries.push(index as u32);
            if index <= SYSTEM_ENTRY {
                undecryptable.push(index as u32);
                plaintexts.push(None);
            }
            continue;
        };
        if !valid {
            bad_entries.push(index as u32);
        }
        if index > SYSTEM_ENTRY {
            continue;
        }
        let expected = if index == SYSTEM_ENTRY {
            SYSTEM_DATA_LEN
        } else {
            SLOT_DATA_LEN
        };
        let plaintext = decrypt(decryptor, data, expected);
        if plaintext.is_none() {
            undecryptable.push(index as u32);
        }
        plaintexts.push(plaintext);
    }

    let system = plaintexts.get(SYSTEM_ENTRY).and_then(Option::as_deref);
    let occupied = system.and_then(|data| data.get(SYSTEM_OCCUPIED..SYSTEM_OCCUPIED + SLOT_COUNT));
    let last_slot = system
        .and_then(|data| u32_le(data, SYSTEM_LAST_SLOT))
        .and_then(|index| usize::try_from(index).ok())
        .filter(|&index| occupied.is_some_and(|flags| flags.get(index) == Some(&1)));

    let mut slots = Vec::new();
    let (mut active_slots, mut deleted) = (0, 0);
    for index in 0..SLOT_COUNT {
        let Some(data) = plaintexts.get(index).and_then(Option::as_deref) else {
            continue;
        };
        let active = occupied.is_some_and(|flags| flags.get(index) == Some(&1));
        if !active {
            if slot::has_data(data) {
                deleted += 1;
            }
            continue;
        }
        active_slots += 1;
        let card = system.and_then(|data| card(data, index));
        let context = slot::Context {
            file: &file.relative_path,
            file_index,
            index,
            last_played: last_slot == Some(index),
            modified_at_ms: file.modified_at_ms,
            card,
        };
        if let Some(slot) = slot::read(data, &context) {
            slots.push(slot);
        }
    }

    let info = FileInfo {
        file: file.relative_path.clone(),
        file_index,
        variant,
        modified_at_ms: file.modified_at_ms,
        integrity: FileIntegrity {
            checksum_valid: bad_entries.is_empty(),
            entries_checked: entries.len() as u32,
            bad_entries,
            decryption_valid: undecryptable.is_empty(),
            undecryptable_entries: undecryptable,
        },
        active_slots,
        deleted_slots_with_data: deleted,
        last_played_slot: last_slot.map(|index| index as u32 + 1),
        settings: system.and_then(settings),
    };
    Some((info, slots))
}

/// Decrypts an entry's IV and ciphertext. `None` unless the ciphertext has the
/// size the expected length gives and the plaintext opens with that length and
/// ends in matching PKCS#7 padding.
fn decrypt(decryptor: &Aes128Decryptor, data: &[u8], expected: u32) -> Option<Vec<u8>> {
    let (iv, ciphertext) = data.split_at_checked(IV_LEN)?;
    let iv: &[u8; IV_LEN] = iv.try_into().ok()?;
    // Length prefix plus data, padded up with 1 to 16 bytes; checked first so a
    // hostile entry size never sizes the buffer.
    let size = (usize::try_from(expected).ok()? + 4) / BLOCK_LEN * BLOCK_LEN + BLOCK_LEN;
    if ciphertext.len() != size {
        return None;
    }
    let mut plaintext = ciphertext.to_vec();
    decryptor.decrypt_cbc(iv, &mut plaintext);
    let padding = usize::from(*plaintext.last()?);
    let padded = (1..=BLOCK_LEN).contains(&padding)
        && plaintext
            .get(plaintext.len().checked_sub(padding)?..)?
            .iter()
            .all(|&byte| usize::from(byte) == padding);
    let length = usize::try_from(u32_le(&plaintext, 0)?).ok()?;
    let fits = length.checked_add(4)?.checked_add(padding) == Some(plaintext.len());
    (u32_le(&plaintext, 0) == Some(expected) && padded && fits).then_some(plaintext)
}

/// The load-screen card of one slot.
pub(crate) struct Card {
    pub name: Option<String>,
    pub level: Option<u32>,
    pub playtime_seconds: Option<u32>,
    pub map: Option<u32>,
    pub place_name: Option<u32>,
}

fn card(system: &[u8], index: usize) -> Option<Card> {
    let at = SYSTEM_CARDS.checked_add(index.checked_mul(CARD_LEN)?)?;
    let card = system.get(at..at.checked_add(CARD_LEN)?)?;
    Some(Card {
        name: slot::utf16_name(card.get(CARD_NAME..CARD_NAME + 32)?),
        level: u32_le(card, CARD_LEVEL),
        playtime_seconds: u32_le(card, CARD_PLAYTIME),
        map: u32_le(card, CARD_MAP),
        place_name: u32_le(card, CARD_PLACE_NAME).filter(|&id| id != u32::MAX),
    })
}

fn settings(system: &[u8]) -> Option<Settings> {
    if u32_le(system, SYSTEM_SETTINGS_VERSION)? == 0 {
        return None;
    }
    let raw = system.get(SYSTEM_SETTINGS..SYSTEM_SETTINGS + 0x1C)?;
    let at = |offset: usize| raw.get(offset).map_or(0, |&value| u32::from(value));
    Some(Settings {
        camera_speed: at(0x00),
        controller_vibration: at(0x01),
        brightness: at(0x02),
        music_volume: at(0x04),
        sound_effects_volume: at(0x05),
        voice_volume: at(0x06),
        blood: at(0x07),
        subtitles: at(0x08),
        hud: at(0x09),
        camera_x_axis: at(0x0A),
        camera_y_axis: at(0x0B),
        auto_lock_on: at(0x0C),
        camera_auto_wall_recovery: at(0x0D),
        reset_camera_y_axis: at(0x10),
        cinematic_effects: at(0x11),
        cross_region_play: at(0x13),
        voice_chat: at(0x14),
        manual_attack_aiming: at(0x16),
        auto_target: at(0x17),
        launch_setting: at(0x18),
        summon_sign_visibility: at(0x19),
    })
}

/// Reads `[ACHnn]` sections. Keys differ by emulator but both mark an unlock
/// with a flag and a Unix time.
fn read_achievements(file: &SaveFile, bytes: &[u8]) -> Option<AchievementFile> {
    let text = core::str::from_utf8(strip_bom(bytes)).ok()?;
    let mut format = AchievementFormat::AchievedTimestamp;
    let mut unlocked: Vec<Achievement> = Vec::new();
    let mut current: Option<(String, bool, Option<i64>)> = None;
    let finish = |entry: Option<(String, bool, Option<i64>)>, list: &mut Vec<Achievement>| {
        if let Some((id, true, time)) = entry
            && !list.iter().any(|known| known.id == id)
            && list.len() < ACHIEVEMENT_COUNT as usize
        {
            list.push(Achievement {
                id,
                unlocked_at: time.filter(|time| (FIRST_UNLOCK..=LAST_UNLOCK).contains(time)),
            });
        }
    };
    for line in text.lines() {
        let line = line.trim();
        if let Some(section) = line
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            finish(current.take(), &mut unlocked);
            if section.eq_ignore_ascii_case("SteamAchievements") {
                format = AchievementFormat::Codex;
            }
            current = achievement_id(section).map(|id| (id, false, None));
            continue;
        }
        let (Some(entry), Some((key, value))) = (current.as_mut(), line.split_once('=')) else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        if key.eq_ignore_ascii_case("achieved") {
            entry.1 = value == "1" || value.eq_ignore_ascii_case("true");
        } else if key.eq_ignore_ascii_case("timestamp") || key.eq_ignore_ascii_case("UnlockTime") {
            entry.2 = value.parse().ok();
        }
    }
    finish(current.take(), &mut unlocked);
    if unlocked.is_empty() {
        return None;
    }
    unlocked.sort_by(|a, b| a.id.cmp(&b.id));
    Some(AchievementFile {
        file: file.relative_path.clone(),
        format,
        unlocked_count: unlocked.len() as u32,
        total: ACHIEVEMENT_COUNT,
        unlocked,
    })
}

/// `ACH00` to `ACH42`, upper-cased.
fn achievement_id(section: &str) -> Option<String> {
    let digits = section
        .get(..3)?
        .eq_ignore_ascii_case("ACH")
        .then(|| section.get(3..))??;
    if digits.len() != 2 || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let number: u32 = digits.parse().ok()?;
    (number < ACHIEVEMENT_COUNT).then(|| format!("ACH{digits}"))
}
