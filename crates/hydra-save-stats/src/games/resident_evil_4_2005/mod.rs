//! Resident Evil 4 (2005), Steam "Ultimate HD Edition" (254700).
//!
//! One plain little-endian file, `savegame00.sav`, 1,047,200 bytes, no
//! compression or encryption:
//! - 0x0000-0x1E40: zero.
//! - 0x1E40: the Steam account id (never output), then the constant
//!   0x01100001.
//! - 0x1E48: `SYSTEM_SAVE_WORK`, the profile: config and extras flags,
//!   language, Ada's Report count, Mercenaries high scores and star ranks,
//!   the 20-entry "slot used" table at 0x1E74 and best clear times at 0x1EC4.
//!   No checksum covers it.
//! - 0x1EE8: 20 slots of 0xCAFC bytes. A slot is a CRC of its header
//!   (0x4..0x200), a header (version 0x402, the save time, the save kind),
//!   the saved part of the engine's `GLOBAL_WK` (0x34..0x372C), the equipped
//!   item, 384 inventory rows, 150 room records, 64 merchant stock rows, 32
//!   tune-up rows and a CRC of the whole slot in its last four bytes.
//! - 0xFFA98: a CRC of 0x1E40..0x1E48 (the account binding), then 4 zero bytes.
//!
//! The attache case: an inventory row's position bytes are the piece's centre
//! x 2 (its first plus its last cell) and its orientation (0-3 clockwise
//! quarter turns, 4-7 the same turns mirrored); a byte says whether it is on
//! the case board. The grid is the largest case item the character holds, S
//! for Ashley's set. Piece sizes come from the executable's piece table.
//!
//! A Steam emulator (Goldberg, GSE) can leave `achievements.json` beside the
//! save: `{ "ACHIEVEMENT_<n>": { "earned": bool, "earned_time": unix } }`.
//!
//! Earlier notes read a "last save" header at 0x1EE0 with slots from 0x1F70.
//! That record is slot 1 itself: slots start at 0x1EE8 and the game keeps no
//! copy of the last save, so the last save is picked by save time here.
//!
//! Sources (facts only, no code copied):
//! - `GLOBAL_WK`, `SYSTEM_SAVE_WORK`, merchant and room record field names,
//!   offsets and enums, the extras bit names: nipkownix/re4_tweaks (zlib).
//! - Item and room names, the CRC parameters and the inventory, merchant and
//!   tune-up row sizes: dubiousnerd/re4vr-save-editor (MIT; written for the
//!   VR edition, every offset re-pinned on the corpus).
//! - Mercenaries record packing, the Ashley bit on inventory ids, part and
//!   file meanings of the second item field: the adonis-singh/re4 GameCube
//!   decompilation's header comments (no license for that code; facts only).
//! - Caps (pesetas, play time, save and clear counts, deaths, HP, shooting
//!   range scores): SirCabby/RE4OGCabbyCodes notes (GPL-3.0; facts only).
//! - Piece sizes per item, the case grid sizes and the position and
//!   orientation fields: SirCabby/RE4OGCabbyCodes `src/items.h` and its notes
//!   (GPL-3.0; facts only), checked against the GameCube decompilation
//!   adonis-singh/re4 `puzzle.cpp` / `sscrn.cpp` (`piece_info`,
//!   `pzlPlayer::init`, `pzlPiece::rotate` / `mirror`, `SubScreenRoomInit`;
//!   game code with no license, facts only).
//! - Achievement names: the Steam Community achievements page for 254700,
//!   joined to API names by the unlock rates Steam's
//!   `GetGlobalAchievementPercentagesForApp` returns (facts).
//! - Slot and footer layout, save kinds, clear-time records and every offset
//!   were checked on the corpus.

mod crc;
mod document;
mod layout;
mod tables;

use crate::bytes::{i32_le, strip_bom, u16_le, u32_le};
use crate::{Game, SaveFile};

use document::*;
use layout::*;
use tables::{CaseSize, MAX_CASE_COLUMNS, MAX_CASE_ROWS};

pub const GAME: Game = Game {
    slug: "resident-evil-4-2005",
    contract_version: 1,
    steam_app_ids: &["254700"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

const MAX_FILES: usize = 16;
/// Ammo is stored as rounds x 8.
const AMMO_SHIFT: u32 = 3;
/// Mercenaries record: score / 10 in bits 0-27, the character in 28-30 and
/// a "new record" flag in bit 31.
const MERCENARIES_SCORE_MASK: u32 = 0x0FFF_FFFF;
const MERCENARIES_SCORE_UNIT: u32 = 10;
const MERCENARIES_STAR_BITS: u32 = 3;
/// Bit 15 of an inventory id marks Ashley's set.
const ASHLEY_SET: u16 = 0x8000;
const ACHIEVEMENTS_FILE: &str = "achievements.json";
/// Twelve short entries; anything far larger is not this file.
const MAX_ACHIEVEMENTS_BYTES: u64 = 64 * 1024;
/// 2000-01-01 to 2100-01-01: an unlock time outside is a broken clock.
const UNLOCK_TIMES: core::ops::RangeInclusive<i64> = 946_684_800..=4_102_444_800;

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let mut document = Document::default();
    for (file_index, file) in files
        .iter()
        .filter(|file| is_save_file(file.file_name()))
        .take(MAX_FILES)
        .enumerate()
    {
        let Ok(bytes) = file.read_prefix(FILE_LEN as u64) else {
            continue;
        };
        if let Some((info, slots)) = read_file(file, file_index as u32, &bytes) {
            document.files.push(info);
            document.slots.extend(slots);
        }
    }
    if document.files.is_empty() {
        return None;
    }
    document.emulator_achievements = files
        .iter()
        .filter(|file| file.file_name().eq_ignore_ascii_case(ACHIEVEMENTS_FILE))
        .find_map(emulator_achievements);
    serde_json::to_value(document).ok()
}

/// The emulator's `achievements.json`, keeping the game's twelve API names.
fn emulator_achievements(file: &SaveFile) -> Option<EmulatorAchievements> {
    if file.size > MAX_ACHIEVEMENTS_BYTES {
        return None;
    }
    let bytes = file.read_prefix(MAX_ACHIEVEMENTS_BYTES).ok()?;
    let value: serde_json::Value = serde_json::from_slice(strip_bom(&bytes)).ok()?;
    let object = value.as_object()?;
    let entries: Vec<AchievementEntry> = tables::ACHIEVEMENTS
        .iter()
        .enumerate()
        .filter_map(|(index, &name)| {
            let id = format!("ACHIEVEMENT_{}", index + 1);
            let state = object.get(&id)?;
            let earned = state
                .get("earned")
                .and_then(|earned| earned.as_bool().or_else(|| Some(earned.as_u64()? != 0)))?;
            let earned_at = state
                .get("earned_time")
                .and_then(serde_json::Value::as_i64)
                .filter(|time| earned && UNLOCK_TIMES.contains(time));
            Some(AchievementEntry {
                id,
                name,
                earned,
                earned_at,
            })
        })
        .collect();
    if entries.is_empty() {
        return None;
    }
    Some(EmulatorAchievements {
        file: file.relative_path.clone(),
        earned: entries.iter().filter(|entry| entry.earned).count() as u32,
        entries,
    })
}

/// `savegame00.sav` (the game only writes 00; other numbers are accepted).
fn is_save_file(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.strip_prefix("savegame")
        .and_then(|rest| rest.strip_suffix(".sav"))
        .is_some_and(|number| number.len() == 2 && number.bytes().all(|b| b.is_ascii_digit()))
}

fn read_file(file: &SaveFile, file_index: u32, bytes: &[u8]) -> Option<(FileInfo, Vec<Slot>)> {
    if bytes.len() < FOOTER_CRC + 4 || u32_le(bytes, SYSTEM_MAGIC)? != SYSTEM_MAGIC_VALUE {
        return None;
    }
    let footer_valid = u32_le(bytes, FOOTER_CRC)? == crc::crc32(bytes.get(ACCOUNT_BINDING)?);

    let mut slots = Vec::new();
    let mut bad_slots = Vec::new();
    for index in 0..SLOT_COUNT {
        if u32_le(bytes, SLOT_USED + index * 4)? == 0 {
            continue;
        }
        let at = SLOTS_AT + index * SLOT_LEN;
        let Some(data) = bytes.get(at..at + SLOT_LEN) else {
            bad_slots.push(index as u32 + 1);
            continue;
        };
        let slot = read_slot(file, file_index, index, data);
        if !(slot.integrity.header_checksum_valid && slot.integrity.data_checksum_valid) {
            bad_slots.push(slot.slot);
        }
        slots.push(slot);
    }

    // Newest save time wins; ties go to the higher slot (later in the list).
    let last = slots
        .iter()
        .enumerate()
        .filter(|(_, slot)| slot.saved_at_local.is_some())
        .max_by(|(_, a), (_, b)| a.saved_at_local.cmp(&b.saved_at_local))
        .map(|(position, _)| position);
    if let Some(position) = last
        && let Some(slot) = slots.get_mut(position)
    {
        slot.last_saved = true;
    }
    let last_saved_slot = last
        .and_then(|position| slots.get(position))
        .map(|slot| slot.slot);

    let info = FileInfo {
        file: file.relative_path.clone(),
        file_index,
        integrity: FileIntegrity {
            checksum_valid: bad_slots.is_empty() && footer_valid,
            slots_checked: slots.len() as u32,
            bad_slots,
            footer_valid,
        },
        used_slots: slots.len() as u32,
        last_saved_slot,
        profile: read_profile(bytes),
    };
    Some((info, slots))
}

fn read_profile(bytes: &[u8]) -> Profile {
    let extra_flags = u32_le(bytes, EXTRA_FLAGS).unwrap_or(0);
    let stars = u32_le(bytes, MERCENARIES_STARS).unwrap_or(0);
    let stars_low = u32_le(bytes, MERCENARIES_STARS + 4).unwrap_or(0);
    // Twenty 3-bit ranks, most significant bit first, stage by stage.
    let star_bits = (u64::from(stars) << 32) | u64::from(stars_low);
    let mercenaries = tables::MERCENARIES_STAGES
        .iter()
        .enumerate()
        .map(|(stage_index, &stage)| {
            let raw = u32_le(bytes, MERCENARIES_SCORES + stage_index * 4).unwrap_or(0);
            let ranks = tables::MERCENARIES_CHARACTERS
                .iter()
                .enumerate()
                .map(|(character_index, &character)| {
                    let position = (stage_index * tables::MERCENARIES_CHARACTERS.len()
                        + character_index) as u32;
                    let shift = 64 - MERCENARIES_STAR_BITS * (position + 1);
                    let stars = (star_bits >> shift) as u32 & ((1 << MERCENARIES_STAR_BITS) - 1);
                    MercenariesRank { character, stars }
                })
                .collect();
            let high_score = (raw & MERCENARIES_SCORE_MASK).saturating_mul(MERCENARIES_SCORE_UNIT);
            let by = ((raw >> 28) & 0x7) as usize;
            MercenariesRecord {
                stage,
                high_score,
                high_score_by: (high_score > 0)
                    .then(|| tables::MERCENARIES_CHARACTERS.get(by).copied())
                    .flatten(),
                new_record: raw & 0x8000_0000 != 0,
                ranks,
            }
        })
        .collect();
    let best_clear_times = tables::CLEAR_MODES
        .iter()
        .enumerate()
        .filter_map(|(index, &mode)| {
            let time = |at: usize| u32_le(bytes, at).filter(|&seconds| seconds > 0);
            let first = time(CLEAR_TIMES + index * 8);
            let plus = time(CLEAR_TIMES + index * 8 + 4);
            (first.is_some() || plus.is_some()).then_some(BestClearTime {
                mode,
                first_playthrough_seconds: first,
                new_game_plus_seconds: plus,
            })
        })
        .collect();
    Profile {
        unlocks: tables::unlocks(extra_flags),
        extra_flags,
        ada_report_no: u32::from(bytes.get(ADA_REPORTS).copied().unwrap_or(0)),
        menu_new_flags: u32_le(bytes, MENU_NEW_FLAGS).unwrap_or(0),
        mercenaries,
        best_clear_times,
    }
}

fn read_slot(file: &SaveFile, file_index: u32, index: usize, data: &[u8]) -> Slot {
    let u8_at = |at: usize| data.get(at).copied().unwrap_or(0);
    let u16_at = |at: usize| u16_le(data, at).unwrap_or(0);
    let u32_at = |at: usize| u32_le(data, at).unwrap_or(0);
    let i16_at = |at: usize| i32::from(u16_le(data, at).unwrap_or(0) as i16);
    let i32_at = |at: usize| i32_le(data, at).unwrap_or(0);

    let header_checksum_valid = data
        .get(HEADER_CRC + 4..HEADER_CRC_END)
        .is_some_and(|covered| crc::crc32(covered) == u32_at(HEADER_CRC));
    let data_checksum_valid = data
        .get(..DATA_CRC)
        .is_some_and(|covered| crc::crc32(covered) == u32_at(DATA_CRC));

    let save_kind_id = i32_at(SAVE_KIND);
    let chapter_id = u8_at(CHAPTER);
    let difficulty_id = u8_at(GAME_DIFFICULTY);
    let character_id = u8_at(CHARACTER);
    let costume_id = u8_at(COSTUME);
    let character = tables::character(character_id);

    let mut items = read_items(data);
    let (case_grid, ashley_case_grid, case_layout_valid) = lay_out_case(&mut items);
    let equipped = read_equipped(data, &items);
    let weapon_levels_consistent = equipped.as_ref().and_then(|weapon| {
        let index = weapon.inventory_index? as usize;
        let row = items.iter().find(|item| item.index as usize == index)?;
        Some(row.weapon.as_ref()?.levels == weapon.levels)
    });

    let chapter = counters(
        data,
        CHAPTER_KILLS,
        CHAPTER_SHOTS,
        CHAPTER_HITS,
        CHAPTER_CONTINUES,
    );
    let game = counters(data, GAME_KILLS, GAME_SHOTS, GAME_HITS, GAME_CONTINUES);
    let counters_consistent = chapter.shots_hit <= chapter.shots_fired
        && game.shots_hit <= game.shots_fired
        && chapter.kills <= game.kills
        && chapter.shots_fired <= game.shots_fired
        && chapter.shots_hit <= game.shots_hit
        && chapter.deaths <= game.deaths;

    let room = |at: usize| u16_le(data, at).map(room);
    let collection = collection(&items);

    Slot {
        file: file.relative_path.clone(),
        file_index,
        slot: index as u32 + 1,
        last_saved: false,
        saved_at_local: saved_at(data),
        save_kind: tables::save_kind(save_kind_id),
        format_version: u32_at(VERSION),
        integrity: SlotIntegrity {
            header_checksum_valid,
            data_checksum_valid,
            save_kind_consistent: u32_at(HEADER_SAVE_KIND) as i32 == save_kind_id,
            difficulty_consistent: u8_at(DIFFICULTY) == difficulty_id,
            counters_consistent,
            weapon_levels_consistent,
            case_layout_valid,
        },
        progress: Progress {
            scenario: tables::scenario(chapter_id),
            chapter: tables::chapter(chapter_id),
            chapter_id: u32::from(chapter_id),
            difficulty: tables::difficulty(difficulty_id),
            difficulty_id: u32::from(difficulty_id),
            clear_count: u32::from(u16_at(CLEAR_COUNT)),
            save_count: u32::from(u16_at(SAVE_COUNT)),
            playtime_seconds: i32_at(PLAYTIME).max(0) as u32,
            frame_counter: u32_at(FRAME_COUNTER),
            room: room(ROOM).unwrap_or_else(|| self::room(0)),
            previous_room: room(PREVIOUS_ROOM),
            dynamic_difficulty: DynamicDifficulty {
                level: u32::from(u8_at(DDA_LEVEL)),
                points: i32_at(DDA_POINTS),
            },
        },
        player: Player {
            character,
            character_id: u32::from(character_id),
            costume: tables::costume(character, costume_id),
            costume_id: u32::from(costume_id),
            partner_costume: tables::partner_costume(u8_at(PARTNER_COSTUME)),
            pesetas: i32_at(PESETAS).max(0) as u32,
            pesetas_backup: i32_at(PESETAS_BACKUP).max(0) as u32,
            health: Health {
                current: i16_at(HP),
                max: i16_at(HP_MAX),
            },
            partner_health: Health {
                current: i16_at(PARTNER_HP),
                max: i16_at(PARTNER_HP_MAX),
            },
            equipped_weapon: equipped,
        },
        results: Results {
            chapter,
            game,
            r_continues: u32::from(u16_at(R_CONTINUES)),
        },
        shooting_range: tables::SHOOTING_GAMES
            .iter()
            .enumerate()
            .take(SHOOTING_GAMES)
            .map(|(game_index, &game)| ShootingScore {
                game,
                score: i16_at(SHOOTING_SCORES + game_index * 2),
            })
            .collect(),
        merchant: read_merchant(data),
        map: read_rooms(data),
        flags: read_flags(data),
        collection,
        inventory: Inventory {
            case_grid,
            ashley_case_grid,
            items,
        },
    }
}

fn counters(data: &[u8], kills: usize, shots: usize, hits: usize, continues: usize) -> Counters {
    let kills = u32_le(data, kills).unwrap_or(0);
    let shots_fired = u32_le(data, shots).unwrap_or(0);
    let shots_hit = u32_le(data, hits).unwrap_or(0);
    let accuracy_percent = (shots_fired > 0).then(|| {
        let percent = f64::from(shots_hit) * 100.0 / f64::from(shots_fired);
        (percent * 100.0).round() / 100.0
    });
    Counters {
        kills,
        shots_fired,
        shots_hit,
        accuracy_percent,
        deaths: u32::from(u16_le(data, continues).unwrap_or(0)),
    }
}

/// `YYYY-MM-DDTHH:MM:SS` from the header's time fields, or `None` when they
/// do not form a date the game could have written.
fn saved_at(data: &[u8]) -> Option<String> {
    let field = |index: usize| u32_le(data, SAVED_AT + index * 4);
    let (second, minute, hour) = (field(0)?, field(1)?, field(2)?);
    let (day, month, year) = (field(3)?, field(4)?, field(5)?);
    let valid = (2014..2200).contains(&year)
        && (1..=12).contains(&month)
        && (1..=31).contains(&day)
        && hour < 24
        && minute < 60
        && second < 60;
    valid.then(|| format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}"))
}

fn room(id: u16) -> Room {
    Room {
        id: u32::from(id),
        code: format!("r{id:03x}"),
        name: tables::room_name(id),
    }
}

/// The four tune-up levels packed in a weapon row's quantity field, one
/// nibble each from the low end: firepower, firing speed, reload, capacity.
fn levels_from_nibbles(packed: u16) -> WeaponLevels {
    let nibble = |index: u16| u32::from((packed >> (index * 4)) & 0xF) + 1;
    WeaponLevels {
        firepower: nibble(0),
        firing_speed: nibble(1),
        reload_speed: nibble(2),
        capacity: nibble(3),
    }
}

fn read_items(data: &[u8]) -> Vec<Item> {
    (0..ITEM_COUNT)
        .filter_map(|index| {
            let row = data.get(ITEMS + index * ITEM_LEN..ITEMS + (index + 1) * ITEM_LEN)?;
            let stored = u16_le(row, 0)?;
            if stored == EMPTY {
                return None;
            }
            let id = stored & !ASHLEY_SET;
            let quantity = u16_le(row, 2)?;
            let second = u16_le(row, 4)?;
            let in_case = row.get(11).copied()? != 0;
            let is_weapon = tables::is_weapon(id);
            let category = tables::category(id);
            let is_part = category == Some(tables::Category::WeaponPart);
            let is_file = category == Some(tables::Category::File);
            Some(Item {
                index: index as u32,
                id: u32::from(id),
                name: tables::item_name(id),
                category,
                ashley_set: stored & ASHLEY_SET != 0,
                quantity: (!is_weapon && !is_part).then_some(u32::from(quantity)),
                weapon: is_weapon.then(|| WeaponState {
                    levels: levels_from_nibbles(quantity),
                    ammo: u32::from(second) >> AMMO_SHIFT,
                }),
                attached_to_index: (is_part && usize::from(second) < ITEM_COUNT)
                    .then_some(u32::from(second)),
                file_order: is_file.then_some(u32::from(second)),
                in_case,
                footprint: tables::footprint(id).map(|(columns, rows)| Footprint { columns, rows }),
                case_position: in_case.then(|| CasePosition {
                    x: u32::from(row.get(8).copied().unwrap_or(0)),
                    y: u32::from(row.get(9).copied().unwrap_or(0)),
                    rotation: u32::from(row.get(10).copied().unwrap_or(0)),
                }),
                position: None,
            })
        })
        .collect()
}

/// Places the case rows on their grids: the player's set on the largest case
/// it holds (S when none), Ashley's set on S. Returns both grids and whether
/// every piece sits on whole, unshared cells inside its grid.
fn lay_out_case(items: &mut [Item]) -> (Option<CaseGrid>, Option<CaseGrid>, Option<bool>) {
    let mut grids = [None, None];
    let mut valid: Option<bool> = None;
    for (owner, ashley) in [false, true].into_iter().enumerate() {
        let placed = items
            .iter()
            .any(|item| item.ashley_set == ashley && item.in_case);
        let held = items
            .iter()
            .filter(|item| item.ashley_set == ashley)
            .filter_map(|item| CaseSize::from_item(u16::try_from(item.id).ok()?))
            .max();
        let size = match (ashley, held) {
            (true, _) if placed => CaseSize::S,
            (false, Some(size)) => size,
            (false, None) if placed => CaseSize::S,
            _ => continue,
        };
        let (columns, rows) = size.grid();
        let mut cells = [[false; MAX_CASE_COLUMNS as usize]; MAX_CASE_ROWS as usize];
        let mut fits = true;
        for item in items
            .iter_mut()
            .filter(|item| item.ashley_set == ashley && item.in_case)
        {
            let position = item
                .case_position
                .as_ref()
                .zip(item.footprint)
                .and_then(|(at, footprint)| grid_position(at, footprint, columns, rows));
            let Some(position) = position else {
                fits = false;
                continue;
            };
            let covers = position.covers;
            for row in position.row..position.row + covers.rows {
                for column in position.column..position.column + covers.columns {
                    let cell = cells
                        .get_mut(row as usize)
                        .and_then(|cells| cells.get_mut(column as usize));
                    if let Some(cell) = cell {
                        fits &= !*cell;
                        *cell = true;
                    }
                }
            }
            item.position = Some(position);
        }
        if placed {
            valid = Some(valid.unwrap_or(true) && fits);
        }
        let cells_used = cells.iter().flatten().filter(|&&cell| cell).count() as u32;
        if let Some(grid) = grids.get_mut(owner) {
            *grid = Some(CaseGrid {
                size,
                columns,
                rows,
                cells_used,
            });
        }
    }
    let [player, ashley] = grids;
    (player, ashley, valid)
}

/// The covered cells for a stored position, or `None` when the stored
/// centre is between cells or the piece reaches past the grid.
fn grid_position(
    at: &CasePosition,
    footprint: Footprint,
    columns: u32,
    rows: u32,
) -> Option<GridPosition> {
    const MIRRORED: u32 = 4;
    if at.rotation > 7 {
        return None;
    }
    let covers = if at.rotation % 2 == 1 {
        Footprint {
            columns: footprint.rows,
            rows: footprint.columns,
        }
    } else {
        footprint
    };
    // The stored value is first + last cell, so first = (value - (size - 1)) / 2.
    let first = |stored: u32, size: u32| {
        let twice = stored.checked_sub(size.checked_sub(1)?)?;
        (twice % 2 == 0).then_some(twice / 2)
    };
    let column = first(at.x, covers.columns)?;
    let row = first(at.y, covers.rows)?;
    (column + covers.columns <= columns && row + covers.rows <= rows).then_some(GridPosition {
        column,
        row,
        rotation: (at.rotation % MIRRORED) * 90,
        mirrored: at.rotation >= MIRRORED,
        covers,
    })
}

fn read_equipped(data: &[u8], items: &[Item]) -> Option<EquippedWeapon> {
    let item_id = u16_le(data, EQUIPPED_ITEM)?;
    if item_id == NOTHING_EQUIPPED || item_id == EMPTY {
        return None;
    }
    let index = u16_le(data, EQUIPPED_INDEX)?;
    let inventory_index = (usize::from(index) < ITEM_COUNT
        && items.iter().any(|item| item.index == u32::from(index)))
    .then_some(u32::from(index));
    let level = |at: usize| u32::from(data.get(at).copied().unwrap_or(0)) + 1;
    Some(EquippedWeapon {
        item_id: u32::from(item_id),
        name: tables::item_name(item_id),
        inventory_index,
        weapon_no: u32::from(data.get(WEAPON_NO).copied().unwrap_or(0)),
        levels: WeaponLevels {
            firepower: level(WEAPON_FIREPOWER),
            firing_speed: level(WEAPON_FIRING_SPEED),
            reload_speed: level(WEAPON_RELOAD),
            capacity: level(WEAPON_CAPACITY),
        },
    })
}

fn read_merchant(data: &[u8]) -> Merchant {
    let rows = |at: usize, len: usize, count: usize| {
        (0..count).filter_map(move |index| {
            let row = data.get(at + index * len..at + (index + 1) * len)?;
            let id = u16_le(row, 0)?;
            (id != EMPTY).then_some((id, row))
        })
    };
    let stock = rows(MERCHANT, MERCHANT_LEN, MERCHANT_COUNT)
        .map(|(id, row)| StockEntry {
            id: u32::from(id),
            name: tables::item_name(id),
            num: i32::from(u16_le(row, 2).unwrap_or(0) as i16),
            flag: u32::from(row.get(4).copied().unwrap_or(0)),
        })
        .collect();
    let tune_up = rows(TUNE_UP, TUNE_UP_LEN, TUNE_UP_COUNT)
        .map(|(id, row)| {
            let byte = |at: usize| u32::from(row.get(at).copied().unwrap_or(0));
            TuneUpEntry {
                id: u32::from(id),
                name: tables::item_name(id),
                levels_on_sale: WeaponLevels {
                    firepower: byte(2),
                    firing_speed: byte(3),
                    reload_speed: byte(4),
                    capacity: byte(5),
                },
                flag: byte(6),
            }
        })
        .collect();
    let state = |index: usize| data.get(MERCHANT_STATE + index).copied().unwrap_or(0);
    Merchant {
        stock,
        tune_up,
        friendship: i32::from(state(0) as i8),
        other: (1..4).map(|index| u32::from(state(index))).collect(),
    }
}

/// Room records: `[room u16][flags u8]...`, 0x80 set once the room was entered.
fn read_rooms(data: &[u8]) -> MapProgress {
    const VISITED: u8 = 0x80;
    let mut map = MapProgress {
        rooms_visited: 0,
        room_item_flags: 0,
        rooms_tracked: 0,
        visited_room_ids: Vec::new(),
    };
    for index in 0..ROOM_COUNT {
        let at = ROOMS + index * ROOM_LEN;
        let (Some(id), Some(&flags)) = (u16_le(data, at), data.get(at + 2)) else {
            break;
        };
        if id == 0 && flags == 0 {
            continue;
        }
        map.rooms_tracked += 1;
        map.room_item_flags += bit_count(data, at + ROOM_ITEM_FLAGS, ROOM_ITEM_FLAGS_LEN);
        if flags & VISITED != 0 {
            map.rooms_visited += 1;
            map.visited_room_ids.push(u32::from(id));
        }
    }
    map
}

fn bit_count(data: &[u8], at: usize, len: usize) -> u32 {
    data.get(at..at + len)
        .map_or(0, |bytes| bytes.iter().map(|byte| byte.count_ones()).sum())
}

fn read_flags(data: &[u8]) -> FlagCounts {
    let enemy_flags_by_group: Vec<u32> = (0..ENEMY_FLAG_ROWS)
        .map(|row| {
            bit_count(
                data,
                ENEMY_FLAGS + row * ENEMY_FLAG_ROW_LEN,
                ENEMY_FLAG_ROW_LEN,
            )
        })
        .collect();
    let words = |at: usize, count: usize| {
        (0..count)
            .map(|index| u32_le(data, at + index * 4).unwrap_or(0))
            .collect::<Vec<u32>>()
    };
    FlagCounts {
        enemy_flags: enemy_flags_by_group.iter().sum(),
        enemy_flags_by_group,
        item_set_flags: bit_count(data, ITEM_SET_FLAGS, FLAG_BLOCK_LEN),
        item_found_flags: bit_count(data, ITEM_FOUND_FLAGS, FLAG_BLOCK_LEN),
        scenario_flags: bit_count(data, SCENARIO_FLAGS, SCENARIO_WORDS * 4),
        key_lock_flags: bit_count(data, KEY_LOCK_FLAGS, FLAG_BLOCK_LEN),
        scenario_words: words(SCENARIO_FLAGS, SCENARIO_WORDS),
        status_words: words(STATUS_FLAGS, STATUS_WORDS),
    }
}

fn collection(items: &[Item]) -> Collection {
    let mut files = std::collections::BTreeSet::new();
    let mut caps = std::collections::BTreeSet::new();
    let mut treasures = 0u32;
    let mut weapons = 0u32;
    for item in items {
        match item.category {
            Some(tables::Category::File) => {
                files.insert(item.id);
            }
            Some(tables::Category::BottleCap) => {
                caps.insert(item.id);
            }
            Some(tables::Category::Treasure) => {
                treasures = treasures.saturating_add(item.quantity.unwrap_or(1).max(1));
            }
            Some(tables::Category::Weapon) if !item.ashley_set => weapons += 1,
            _ => {}
        }
    }
    Collection {
        files: files.len() as u32,
        bottle_caps: caps.len() as u32,
        treasures,
        weapons,
    }
}
