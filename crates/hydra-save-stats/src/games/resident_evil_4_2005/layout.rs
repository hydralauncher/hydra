//! Offsets inside `savegame00.sav`. Slot offsets are relative to the slot's
//! first byte (its header checksum); slot offset `x` holds the engine's
//! `GLOBAL_WK` byte `0x4F5C + x` from 0x34 to 0x372C.

/// The Steam account id the file is bound to. Read only to check the footer
/// checksum; never output.
pub const ACCOUNT_BINDING: core::ops::Range<usize> = 0x1E40..0x1E48;
/// Constant `0x01100001` on every corpus file; used to recognise the format.
pub const SYSTEM_MAGIC: usize = 0x1E44;
pub const SYSTEM_MAGIC_VALUE: u32 = 0x0110_0001;
/// `SYSTEM_SAVE_WORK` starts here.
pub const EXTRA_FLAGS: usize = 0x1E4C;
pub const ADA_REPORTS: usize = 0x1E55;
pub const MERCENARIES_SCORES: usize = 0x1E58;
pub const MERCENARIES_STARS: usize = 0x1E68;
pub const MENU_NEW_FLAGS: usize = 0x1E70;
pub const SLOT_USED: usize = 0x1E74;
pub const CLEAR_TIMES: usize = 0x1EC4;

pub const SLOTS_AT: usize = 0x1EE8;
pub const SLOT_LEN: usize = 0xCAFC;
pub const SLOT_COUNT: usize = 20;
/// CRC of `ACCOUNT_BINDING`, right after the last slot.
pub const FOOTER_CRC: usize = SLOTS_AT + SLOT_COUNT * SLOT_LEN;
pub const FILE_LEN: usize = 1_047_200;

// Slot header.
pub const HEADER_CRC: usize = 0x00;
/// The header checksum covers 0x4..0x200.
pub const HEADER_CRC_END: usize = 0x200;
pub const VERSION: usize = 0x04;
/// Nine u32: second, minute, hour, day, month (1-12), year, weekday, 0, millisecond.
pub const SAVED_AT: usize = 0x08;
pub const HEADER_SAVE_KIND: usize = 0x30;

// GLOBAL_WK (names from nipkownix/re4_tweaks `SDK/global.h`).
pub const DDA_POINTS: usize = 0x38;
pub const DDA_LEVEL: usize = 0x3C;
pub const DIFFICULTY: usize = 0x3D;
pub const CHAPTER: usize = 0x3E;
pub const SAVE_COUNT: usize = 0x40;
pub const CLEAR_COUNT: usize = 0x42;
pub const R_CONTINUES: usize = 0x44;
pub const PLAYTIME: usize = 0x48;
pub const PESETAS: usize = 0x4C;
pub const ROOM: usize = 0x50;
pub const PREVIOUS_ROOM: usize = 0x54;
pub const HP: usize = 0x58;
pub const HP_MAX: usize = 0x5A;
pub const PARTNER_HP: usize = 0x5C;
pub const PARTNER_HP_MAX: usize = 0x5E;
pub const WEAPON_NO: usize = 0x64;
pub const WEAPON_FIREPOWER: usize = 0x67;
pub const WEAPON_FIRING_SPEED: usize = 0x68;
pub const WEAPON_CAPACITY: usize = 0x69;
pub const CHARACTER: usize = 0x6C;
pub const COSTUME: usize = 0x6D;
pub const WEAPON_RELOAD: usize = 0x6E;
pub const PARTNER_COSTUME: usize = 0x6F;
pub const STATUS_FLAGS: usize = 0xC0;
pub const STATUS_WORDS: usize = 4;
/// `Em_flg[19][8]`: one 256-bit row per enemy-set group.
pub const ENEMY_FLAGS: usize = 0xD0;
pub const ENEMY_FLAG_ROWS: usize = 19;
pub const ENEMY_FLAG_ROW_LEN: usize = 32;
pub const ITEM_SET_FLAGS: usize = 0x330;
pub const ITEM_FOUND_FLAGS: usize = 0x350;
pub const FLAG_BLOCK_LEN: usize = 32;
/// `flags_SCENARIO_0`, `_1` and `_2[6]`.
pub const SCENARIO_FLAGS: usize = 0x370;
pub const SCENARIO_WORDS: usize = 8;
pub const KEY_LOCK_FLAGS: usize = 0x390;
pub const FRAME_COUNTER: usize = 0x3B0;
pub const SHOOTING_SCORES: usize = 0x34FC;
pub const SHOOTING_GAMES: usize = 4;
pub const PESETAS_BACKUP: usize = 0x34F8;
pub const CHAPTER_CONTINUES: usize = 0x3504;
pub const GAME_CONTINUES: usize = 0x3506;
pub const CHAPTER_KILLS: usize = 0x3508;
pub const GAME_KILLS: usize = 0x350C;
pub const CHAPTER_HITS: usize = 0x3510;
pub const GAME_HITS: usize = 0x3514;
pub const CHAPTER_SHOTS: usize = 0x3518;
pub const GAME_SHOTS: usize = 0x351C;
pub const GAME_DIFFICULTY: usize = 0x3520;
pub const SAVE_KIND: usize = 0x3524;

// After GLOBAL_WK.
pub const EQUIPPED_ITEM: usize = 0x372C;
pub const EQUIPPED_INDEX: usize = 0x372E;
pub const ITEMS: usize = 0x3730;
pub const ITEM_LEN: usize = 12;
pub const ITEM_COUNT: usize = 384;
pub const ROOMS: usize = 0x4940;
pub const ROOM_LEN: usize = 0xD8;
pub const ROOM_COUNT: usize = 150;
/// `item_flg[4]` inside a room record.
pub const ROOM_ITEM_FLAGS: usize = 0x08;
pub const ROOM_ITEM_FLAGS_LEN: usize = 16;
pub const MERCHANT: usize = 0xC7D4;
pub const MERCHANT_LEN: usize = 8;
pub const MERCHANT_COUNT: usize = 64;
pub const TUNE_UP: usize = 0xC9D4;
pub const TUNE_UP_LEN: usize = 8;
pub const TUNE_UP_COUNT: usize = 32;
/// `friendship`, `study_num`, `reduction_ratio`, `bonus_flag`.
pub const MERCHANT_STATE: usize = 0xCAD4;
/// Covers 0x0..0xCAF8.
pub const DATA_CRC: usize = 0xCAF8;

/// Item id of an empty inventory, merchant or tune-up row.
pub const EMPTY: u16 = 0xFFFF;
/// Equipped item id when nothing is equipped.
pub const NOTHING_EQUIPPED: u16 = 0x0800;
