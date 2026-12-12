//! The document this module emits. Bounds are the game's own limits where one
//! exists and a stated sanity bound where the game has none.

use serde::Serialize;

use super::tables::{
    CaseSize, Category, Chapter, Character, ClearMode, Costume, Difficulty, MercenariesCharacter,
    MercenariesStage, PartnerCostume, SaveKind, Scenario, ShootingGame, Unlock,
};
#[cfg(feature = "schemas")]
use super::tables::{MAX_CASE_COLUMNS, MAX_CASE_ROWS};

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// One entry per `savegame00.sav` (a Steam copy and a Steam emulator copy
    /// can sit in one snapshot).
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 16)))]
    pub files: Vec<FileInfo>,
    /// Every used slot of every file.
    #[cfg_attr(feature = "schemas", schemars(length(max = 320)))]
    pub slots: Vec<Slot>,
    /// The Steam emulator's `achievements.json` (Goldberg / GSE), when the
    /// snapshot has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub emulator_achievements: Option<EmulatorAchievements>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct EmulatorAchievements {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    /// Entries with `earned` set. Steam lists 12 achievements.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 12)))]
    pub earned: u32,
    /// The game's achievements in the file, in API name order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 12)))]
    pub entries: Vec<AchievementEntry>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AchievementEntry {
    /// The Steam API name the file keys it by.
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^ACHIEVEMENT_([1-9]|1[0-2])$"))
    )]
    pub id: String,
    /// The Steam display name.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: &'static str,
    pub earned: bool,
    /// `earned_time`, Unix seconds, when earned.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 946_684_800_i64, max = 4_102_444_800_i64))
    )]
    pub earned_at: Option<i64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FileInfo {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 15)))]
    pub file_index: u32,
    pub integrity: FileIntegrity,
    /// Slots the load screen lists.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 20)))]
    pub used_slots: u32,
    /// The used slot with the newest save time, 1-20.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 20)))]
    pub last_saved_slot: Option<u32>,
    pub profile: Profile,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FileIntegrity {
    /// Both checksums of every used slot match, and the footer matches.
    pub checksum_valid: bool,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 20)))]
    pub slots_checked: u32,
    /// 1-based slots whose header or data checksum does not match.
    #[cfg_attr(feature = "schemas", schemars(length(max = 20)))]
    #[cfg_attr(feature = "schemas", schemars(inner(range(min = 1, max = 20))))]
    pub bad_slots: Vec<u32>,
    /// The footer CRC over the Steam account binding matches. A file copied
    /// from another account still matches; a hand-built file usually does not.
    pub footer_valid: bool,
}

/// `SYSTEM_SAVE_WORK`: what the whole file shares (unlocks, Mercenaries,
/// best clear times). It carries no checksum.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    /// Named unlocks from the extras bit field.
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub unlocks: Vec<Unlock>,
    /// The raw extras bit field (`flags_EXTRA`).
    pub extra_flags: u32,
    /// `adasReportNo`: Ada's Report state. Meaning not pinned.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub ada_report_no: u32,
    /// `field_28`: "new" badges the title menus draw, kept as stored.
    pub menu_new_flags: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 4)))]
    pub mercenaries: Vec<MercenariesRecord>,
    /// Best clear times the profile keeps, one entry per mode with a time.
    #[cfg_attr(feature = "schemas", schemars(length(max = 3)))]
    pub best_clear_times: Vec<BestClearTime>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MercenariesRecord {
    pub stage: MercenariesStage,
    /// Best score on this stage by any character (the game keeps one per
    /// stage). Stored as score / 10.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_000_000), extend("multipleOf" = 10)))]
    pub high_score: u32,
    /// The character who set the best score.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub high_score_by: Option<MercenariesCharacter>,
    /// The game has not shown the best score as a new record yet.
    pub new_record: bool,
    /// Star rank per character on this stage.
    #[cfg_attr(feature = "schemas", schemars(length(min = 5, max = 5)))]
    pub ranks: Vec<MercenariesRank>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MercenariesRank {
    pub character: MercenariesCharacter,
    /// 0 none, 1-5 stars (engine ranks N, D, C, B, A, S).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 5)))]
    pub stars: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BestClearTime {
    pub mode: ClearMode,
    /// Fastest clear of a first playthrough, in seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 359_999)))]
    pub first_playthrough_seconds: Option<u32>,
    /// Fastest clear of a game started from clear data (round 2 and up).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 359_999)))]
    pub new_game_plus_seconds: Option<u32>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 15)))]
    pub file_index: u32,
    /// 1-20, the load screen position.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 20)))]
    pub slot: u32,
    /// This slot has the newest save time in its file.
    pub last_saved: bool,
    /// The game's save time, PC local time with no zone.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(
            pattern = r"^(201[4-9]|20[2-9]\d|21\d\d)-(0[1-9]|1[0-2])-(0[1-9]|[12]\d|3[01])T([01]\d|2[0-3]):[0-5]\d:[0-5]\d$"
        ))
    )]
    pub saved_at_local: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub save_kind: Option<SaveKind>,
    /// Slot format version, 0x402 on every corpus slot.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1026, max = 1026)))]
    pub format_version: u32,
    pub integrity: SlotIntegrity,
    pub progress: Progress,
    pub player: Player,
    pub results: Results,
    /// Shooting Range best score per game (A-D).
    #[cfg_attr(feature = "schemas", schemars(length(max = 4)))]
    pub shooting_range: Vec<ShootingScore>,
    pub inventory: Inventory,
    pub merchant: Merchant,
    pub map: MapProgress,
    pub flags: FlagCounts,
    pub collection: Collection,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SlotIntegrity {
    /// CRC over the slot header (0x4..0x200).
    pub header_checksum_valid: bool,
    /// CRC over the whole slot.
    pub data_checksum_valid: bool,
    /// The header's save kind repeats the one at the end of the game block.
    pub save_kind_consistent: bool,
    /// The two difficulty bytes agree.
    pub difficulty_consistent: bool,
    /// Chapter hits <= chapter shots, game hits <= game shots and every
    /// chapter counter <= its game counter.
    pub counters_consistent: bool,
    /// The equipped weapon's levels match its inventory row.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weapon_levels_consistent: Option<bool>,
    /// Every case item has a piece, sits on whole cells inside its owner's
    /// grid and covers no cell another item covers. Absent with an empty case.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub case_layout_valid: Option<bool>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scenario: Option<Scenario>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chapter: Option<Chapter>,
    /// Raw chapter byte: 0-18 main story, 20-24 Separate Ways.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub chapter_id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub difficulty: Option<Difficulty>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub difficulty_id: u32,
    /// `game_cnt`, games cleared in this save's line: 0 on a first
    /// playthrough, 1 on a first clear save and in the round started from it.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub clear_count: u32,
    /// Times this game was saved (the load screen's save count).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999)))]
    pub save_count: u32,
    /// Play time; the game stops counting at 99:59:59.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 359_999)))]
    pub playtime_seconds: u32,
    /// `frameCounter`: a second clock kept beside play time (20-130 frames
    /// per second of play on the corpus, median near 57); a loose cross-check.
    pub frame_counter: u32,
    pub room: Room,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous_room: Option<Room>,
    pub dynamic_difficulty: DynamicDifficulty,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Room {
    /// The engine's room number, `0x100 * stage + room`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65535)))]
    pub id: u32,
    /// The room as the game files name it (`r100`).
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^r[0-9a-f]{3,4}$")))]
    pub code: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 80)))]
    pub name: Option<&'static str>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct DynamicDifficulty {
    /// 1-10.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 10)))]
    pub level: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10999)))]
    pub points: i32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Player {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub character: Option<Character>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub character_id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub costume: Option<Costume>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub costume_id: u32,
    /// Ashley's costume (the game keeps it for Ada's slots too).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub partner_costume: Option<PartnerCostume>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99_999_999)))]
    pub pesetas: u32,
    /// Money set aside by the game while another character is played.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99_999_999)))]
    pub pesetas_backup: u32,
    pub health: Health,
    /// Ashley's health in Leon's story.
    pub partner_health: Health,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub equipped_weapon: Option<EquippedWeapon>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Health {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2400)))]
    pub current: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2400)))]
    pub max: i32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct EquippedWeapon {
    /// Item id of the weapon as held (attachment variants have their own id).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65535)))]
    pub item_id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 80)))]
    pub name: Option<&'static str>,
    /// Inventory row, 0-383.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 383)))]
    pub inventory_index: Option<u32>,
    /// The engine's weapon number (`weapon_no`).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub weapon_no: u32,
    pub levels: WeaponLevels,
}

/// Tune-up levels as the merchant screen counts them (1 = not upgraded).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct WeaponLevels {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 16)))]
    pub firepower: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 16)))]
    pub firing_speed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 16)))]
    pub reload_speed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 16)))]
    pub capacity: u32,
}

/// The results-screen counters. `chapter` restarts at every chapter; `game`
/// covers the whole playthrough.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Results {
    pub chapter: Counters,
    pub game: Counters,
    /// `r_continue_cnt`: retries at the current place. Never above the
    /// game's deaths on the corpus.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999)))]
    pub r_continues: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Counters {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9_999_999)))]
    pub kills: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9_999_999)))]
    pub shots_fired: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9_999_999)))]
    pub shots_hit: u32,
    /// Hits / shots x 100; absent before the first shot.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub accuracy_percent: Option<f64>,
    /// Deaths (continues).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 999)))]
    pub deaths: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ShootingScore {
    pub game: ShootingGame,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 6400)))]
    pub score: i32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Inventory {
    /// The case grid of the player's set (Leon, or Ada in Separate Ways):
    /// the largest case item held, S when none is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub case_grid: Option<CaseGrid>,
    /// The case grid of Ashley's set (rows with `ashleySet`): always S, the
    /// size the game gives her (`pl_type` 1).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ashley_case_grid: Option<CaseGrid>,
    /// Occupied rows (the attache case, its contents, key items, treasures,
    /// files), in row order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 384)))]
    pub items: Vec<Item>,
}

/// The attache case grid of one size.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CaseGrid {
    pub size: CaseSize,
    /// S 10, M 11, L 12, XL 15.
    #[cfg_attr(feature = "schemas", schemars(range(min = 10, max = MAX_CASE_COLUMNS)))]
    pub columns: u32,
    /// S 6, M 7, L 8, XL 8.
    #[cfg_attr(feature = "schemas", schemars(range(min = 6, max = MAX_CASE_ROWS)))]
    pub rows: u32,
    /// Cells covered by the items placed on the grid (their footprints).
    #[cfg_attr(feature = "schemas", schemars(range(max = 120)))]
    pub cells_used: u32,
}

/// Columns and rows of cells a piece takes. Unturned, pieces are 1-9
/// columns (the Rifle) by 1-6 rows (the large Black Bass); turned, the two
/// swap, and a turned piece on the grid is at most 8 rows.
#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Footprint {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 9)))]
    pub columns: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_CASE_ROWS)))]
    pub rows: u32,
}

/// Where an item sits on its case grid, in whole cells.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GridPosition {
    /// Left column of the covered cells: 0 is the left edge.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 14)))]
    pub column: u32,
    /// Top row of the covered cells: 0 is the top edge.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 7)))]
    pub row: u32,
    /// Clockwise turn in degrees (orientation 0-3, or 4-7 for a mirrored
    /// piece, times 90).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 270), extend("multipleOf" = 90)))]
    pub rotation: u32,
    /// The piece is mirrored left to right before the turn (orientation 4-7).
    pub mirrored: bool,
    /// The cells covered as placed: the footprint, swapped when turned a
    /// quarter.
    pub covers: Footprint,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Item {
    /// Row, 0-383.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 383)))]
    pub index: u32,
    /// Item id (bit 15 of the stored id removed, see `ashleySet`).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 32767)))]
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 80)))]
    pub name: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<Category>,
    /// Bit 15 of the stored id: the row belongs to the set Ashley carries in
    /// the castle section where she is played.
    pub ashley_set: bool,
    /// Stack size; absent for weapons and weapon parts, whose field holds
    /// tune-up levels or the attached flag.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65535)))]
    pub quantity: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weapon: Option<WeaponState>,
    /// Weapon parts: the inventory row of the weapon the part is fitted to.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 383)))]
    pub attached_to_index: Option<u32>,
    /// Files: the game's file count when this one was picked up, which sets
    /// the order of the file list.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub file_order: Option<u32>,
    /// In the attache case grid (the rest are key items, treasures and files).
    pub in_case: bool,
    /// The piece the item takes in the case, unturned; absent for items
    /// that never go in the case.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub footprint: Option<Footprint>,
    /// The position as stored, when `inCase`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub case_position: Option<CasePosition>,
    /// The cells it covers on its grid, when `inCase` and the stored centre
    /// puts the piece on whole cells inside the grid.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<GridPosition>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct WeaponState {
    pub levels: WeaponLevels,
    /// Rounds loaded.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 8191)))]
    pub ammo: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CasePosition {
    /// The piece's centre x 2 (`cItem` `pos_x`): its left plus its right
    /// column. Up to 28 on the 15-column XL case.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 28)))]
    pub x: u32,
    /// The piece's centre x 2: its top plus its bottom row. Up to 14 on the
    /// 8-row cases.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 14)))]
    pub y: u32,
    /// The orientation (`orientation_C`): 0-3 clockwise quarter turns, 4-7
    /// the same turns of the piece mirrored left to right.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 7)))]
    pub rotation: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Merchant {
    /// Items the merchant lists, in his order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub stock: Vec<StockEntry>,
    /// Tune-up levels on sale per weapon.
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub tune_up: Vec<TuneUpEntry>,
    /// `friendship`; multiples of 10 up to 100 on the corpus.
    #[cfg_attr(feature = "schemas", schemars(range(min = -128, max = 127)))]
    pub friendship: i32,
    /// `study_num`, `reduction_ratio` and `bonus_flag`, as stored (zero on
    /// every corpus slot).
    #[cfg_attr(feature = "schemas", schemars(length(min = 3, max = 3)))]
    #[cfg_attr(feature = "schemas", schemars(inner(range(min = 0, max = 255))))]
    pub other: Vec<u32>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StockEntry {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65534)))]
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 80)))]
    pub name: Option<&'static str>,
    /// `num`: 0 or 1 on most rows, larger on some; -1 means unlimited and
    /// -2 never on sale.
    #[cfg_attr(feature = "schemas", schemars(range(min = -2, max = 32767)))]
    pub num: i32,
    /// First `flag` byte: set on a few rows. Meaning not pinned.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub flag: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TuneUpEntry {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65534)))]
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 80)))]
    pub name: Option<&'static str>,
    /// Highest level of each stat the merchant sells right now.
    pub levels_on_sale: WeaponLevels,
    /// Fifth byte, 0 or 1. Meaning not pinned.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub flag: u32,
}

/// The per-room records the game keeps (150 rows).
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MapProgress {
    /// Rooms entered in this playthrough (`passed_flg` bit 0x80).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 150)))]
    pub rooms_visited: u32,
    /// Set bits in every room's `item_flg` words: items taken from the map.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 19200)))]
    pub room_item_flags: u32,
    /// Room records the slot carries (Leon's and Ada's campaigns differ).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 150)))]
    pub rooms_tracked: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 150)))]
    #[cfg_attr(feature = "schemas", schemars(inner(range(min = 0, max = 65535))))]
    pub visited_room_ids: Vec<u32>,
}

/// Set bits in the game's progress bit fields. The bits are not named.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FlagCounts {
    /// `Em_flg`: placed enemies marked defeated, per enemy-set group (19).
    #[cfg_attr(feature = "schemas", schemars(length(min = 19, max = 19)))]
    #[cfg_attr(feature = "schemas", schemars(inner(range(min = 0, max = 256))))]
    pub enemy_flags_by_group: Vec<u32>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4864)))]
    pub enemy_flags: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 256)))]
    pub item_set_flags: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 256)))]
    pub item_found_flags: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 256)))]
    pub scenario_flags: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 256)))]
    pub key_lock_flags: u32,
    /// The scenario words as stored (`flags_SCENARIO_0`, `_1`, `_2[6]`).
    #[cfg_attr(feature = "schemas", schemars(length(min = 8, max = 8)))]
    pub scenario_words: Vec<u32>,
    /// `flags_STATUS_0..3` as stored.
    #[cfg_attr(feature = "schemas", schemars(length(min = 4, max = 4)))]
    pub status_words: Vec<u32>,
}

/// What the inventory says about collectibles.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    /// Distinct files held.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub files: u32,
    /// Distinct bottle caps held (24 in the game).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 24)))]
    pub bottle_caps: u32,
    /// Treasure items held, counting stacks.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9999)))]
    pub treasures: u32,
    /// Weapons held (attache case).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub weapons: u32,
}
