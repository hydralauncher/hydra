//! The character file (`.fch`): `i32 length`, the `PlayerProfile` package,
//! then `i32 64` and the SHA-512 of the package. The package holds the stat
//! sets, per-world data (spawn points and the explored minimap), the name and
//! the `Player` data blob (inventory, skills, known recipes, ...).

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

use super::doc::{
    Appearance, CharacterWorld, DifficultySet, DisplayName, EnemyKills, Food, Inventory, Item,
    KnownWorld, MapSummary, PinCount, PlayerData, PlayerStats, Skill, Station, Tally, TallyMap,
    Tracking,
};
use super::stats::STAT_COUNT;
use super::tables;
use super::zpack::{Pkg, clean, finite};
use crate::formats::{gzip, sha512};

/// Caps on lists copied into the document; longer lists are still walked.
const MAX_LIST: usize = 4096;
const MAX_MAP_ENTRIES: usize = 4096;
/// The decoded minimap: two 2048x2048 byte layers and the pins. A 4096 side
/// is twice the game's; anything bigger is not a minimap.
const MAX_MAP_BYTES: usize = 2 * 4096 * 4096 + (16 << 20);
const MAX_TEXTURE: usize = 4096;
/// Unix seconds from the early access release (2 Feb 2021) to 2100.
const CREATED_MIN: i64 = 1_612_224_000;
const CREATED_MAX: i64 = 4_102_444_800;
/// Players start with four inventory rows; `Player.SetInventorySize` caps
/// them at nine.
const DEFAULT_ROWS: u32 = 4;
const MAX_ROWS: u32 = 9;
/// Inflated minimap bytes per character. A normal map inflates to 8 MiB, so
/// this covers 64 worlds and stops a file of gzip bombs.
const MAP_BUDGET: usize = 512 << 20;

pub struct Profile {
    pub version: u32,
    pub checksum_valid: bool,
    pub fully_decoded: bool,
    pub name: String,
    pub used_cheats: Option<bool>,
    pub created_at: Option<i64>,
    pub first_spawn: Option<bool>,
    pub playtime_seconds: Option<f64>,
    pub stats: Option<PlayerStats>,
    pub tracking: Option<Tracking>,
    pub difficulty_sets: Vec<DifficultySet>,
    pub worlds: Vec<CharacterWorld>,
    pub player: Option<PlayerData>,
}

/// The package inside the file, and whether the trailing hash matches it.
fn container(bytes: &[u8]) -> Option<(&[u8], bool)> {
    let len = usize::try_from(crate::bytes::i32_le(bytes, 0)?).ok()?;
    let end = len.checked_add(4)?;
    let payload = bytes.get(4..end)?;
    let trailer = bytes.get(end..)?;
    let valid = trailer.len() == 68
        && crate::bytes::i32_le(trailer, 0) == Some(64)
        && trailer.get(4..) == Some(&sha512::digest(payload)[..]);
    Some((payload, valid))
}

/// Whether a character copy carries a valid hash (for backups).
pub fn checksum_valid(bytes: &[u8]) -> bool {
    container(bytes).is_some_and(|(_, valid)| valid)
}

pub fn parse(bytes: &[u8]) -> Option<Profile> {
    let (payload, checksum_valid) = container(bytes)?;
    let version = crate::bytes::i32_le(payload, 0)?;
    // The profile-level first-spawn flag exists from version 40 on; no
    // version 40 save was available, so both layouts are tried there.
    let layouts: &[bool] = match version {
        40 => &[true, false],
        41.. => &[true],
        _ => &[false],
    };
    let mut fallback = None;
    for &first_spawn in layouts {
        if let Some(mut profile) = profile(payload, first_spawn) {
            profile.checksum_valid = checksum_valid;
            if profile.fully_decoded {
                return Some(profile);
            }
            fallback.get_or_insert(profile);
        }
    }
    fallback
}

fn profile(payload: &[u8], has_first_spawn: bool) -> Option<Profile> {
    let mut pkg = Pkg::new(payload);
    let version = u32::try_from(pkg.i32()?)
        .ok()
        .filter(|v| (1..=1000).contains(v))?;
    let map_budget = Cell::new(MAP_BUDGET);
    let mut full = true;
    let mut stats = None;
    let mut tracking: Option<Tracking> = None;
    let mut difficulty_sets = Vec::new();

    if version >= 46 {
        let stat_count = pkg.count(4)?;
        let set_count = pkg.count(stat_count.checked_mul(4)?.max(1))?;
        for index in 0..set_count {
            let (set_stats, set_tracking) = stat_set(&mut pkg, stat_count)?;
            if index == 0 {
                stats = Some(set_stats);
                tracking = Some(set_tracking);
            } else if let Some(set) = tables::stat_set(index)
                && (!set_stats.is_empty() || !set_tracking.is_empty())
            {
                difficulty_sets.push(DifficultySet {
                    set,
                    stats: set_stats,
                    tracking: set_tracking,
                });
            }
        }
    } else if version >= 38 {
        let stat_count = pkg.count(4)?;
        stats = Some(read_stats(&mut pkg, stat_count)?);
    } else if version >= 28 {
        // Before the stat table: kills, deaths, crafts and builds.
        let mut old = PlayerStats::default();
        for index in [6, 0, 1, 2] {
            old.set(index, f64::from(pkg.i32()?));
        }
        stats = Some(old);
    }

    let first_spawn = if has_first_spawn {
        Some(pkg.bool()?)
    } else {
        None
    };

    // Per-world records: world id, spawn/logout/death points, home, map.
    let world_count = pkg.count(46)?;
    let mut worlds = Vec::new();
    for _ in 0..world_count {
        pkg.i64()?; // world id: never output
        let has_custom_spawn_point = pkg.bool()?;
        pkg.skip(12)?;
        let has_logout_point = pkg.bool()?;
        pkg.skip(12)?;
        let has_death_point = if version >= 30 {
            let has = pkg.bool()?;
            pkg.skip(12)?;
            Some(has)
        } else {
            None
        };
        pkg.skip(12)?; // home point
        let map = if version >= 29 && pkg.bool()? {
            let data = pkg.byte_array()?;
            let summary = map_summary(data, &map_budget);
            full &= summary.as_ref().is_some_and(|(_, map_full)| *map_full);
            summary.map(|(summary, _)| summary)
        } else {
            None
        };
        if worlds.len() < MAX_LIST {
            worlds.push(CharacterWorld {
                has_custom_spawn_point,
                has_logout_point,
                has_death_point,
                map,
            });
        }
    }

    let name = pkg.string()?;
    pkg.i64()?; // player id: never output
    pkg.skip_string()?; // start seed
    let mut used_cheats = None;
    let mut created_at = None;
    if version >= 38 {
        used_cheats = Some(pkg.bool()?);
        let created = pkg.i64()?;
        created_at = (CREATED_MIN..=CREATED_MAX)
            .contains(&created)
            .then_some(created);
    }
    if (38..46).contains(&version) {
        let tracking = tracking.get_or_insert_with(Tracking::default);
        let mut dropped = 0;
        tracking.known_worlds = known_worlds(read_tallies(&mut pkg, 128, &mut dropped)?);
        tracking.world_keys = read_tallies(&mut pkg, 160, &mut dropped)?;
        tracking.commands = read_tallies(&mut pkg, 96, &mut dropped)?;
        if version >= 42 {
            tracking.enemy_kills = Some(EnemyKills {
                total: read_tallies(&mut pkg, 96, &mut dropped)?,
                ..EnemyKills::default()
            });
            tracking.items_picked_up = read_tallies(&mut pkg, 96, &mut dropped)?;
            tracking.items_crafted = read_tallies(&mut pkg, 96, &mut dropped)?;
        }
        tracking.dropped_entries = dropped;
    }

    let player = if pkg.bool()? {
        let blob = pkg.byte_array()?;
        let parsed = player_data(blob);
        full &= parsed.as_ref().is_some_and(|(_, player_full)| *player_full);
        parsed.map(|(player, _)| player)
    } else {
        None
    };
    full &= pkg.at_end();

    let playtime_seconds = tracking
        .as_ref()
        .filter(|tracking| version >= 38 && !tracking.known_worlds.is_empty())
        .map(|tracking| {
            tracking
                .known_worlds
                .iter()
                .map(|world| world.seconds)
                .sum()
        });
    Some(Profile {
        version,
        checksum_valid: false,
        fully_decoded: full,
        name,
        used_cheats,
        created_at,
        first_spawn,
        playtime_seconds,
        stats,
        tracking: tracking.map(|mut tracking| {
            if tracking
                .enemy_kills
                .as_ref()
                .is_some_and(EnemyKills::is_empty)
            {
                tracking.enemy_kills = None;
            }
            tracking
        }),
        difficulty_sets,
        worlds,
        player,
    })
}

/// One stat set of profile 46+: the counters, then its named tallies.
fn stat_set(pkg: &mut Pkg, stat_count: usize) -> Option<(PlayerStats, Tracking)> {
    let stats = read_stats(pkg, stat_count)?;
    let mut dropped = 0;
    let mut tracking = Tracking {
        known_worlds: known_worlds(read_tallies(pkg, 128, &mut dropped)?),
        world_keys: read_tallies(pkg, 160, &mut dropped)?,
        commands: read_tallies(pkg, 96, &mut dropped)?,
        ..Tracking::default()
    };
    let kill_sets = pkg.count(4)?;
    let mut kills = EnemyKills::default();
    for index in 0..kill_sets {
        let map = read_tallies(pkg, 96, &mut dropped)?;
        match index {
            0 => kills.total = map,
            1 => kills.unarmed = map,
            2 => kills.magic = map,
            3 => kills.ranged = map,
            4 => kills.melee = map,
            _ => {}
        }
    }
    tracking.enemy_kills = (!kills.is_empty()).then_some(kills);
    tracking.items_picked_up = read_tallies(pkg, 96, &mut dropped)?;
    tracking.items_crafted = read_tallies(pkg, 96, &mut dropped)?;
    tracking.pickables = read_tallies(pkg, 96, &mut dropped)?;
    tracking.foods_eaten = read_tallies(pkg, 96, &mut dropped)?;
    tracking.pieces_placed = read_tallies(pkg, 96, &mut dropped)?;
    tracking.dropped_entries = dropped;
    Some((stats, tracking))
}

fn read_stats(pkg: &mut Pkg, count: usize) -> Option<PlayerStats> {
    let mut stats = PlayerStats::default();
    for index in 0..count {
        let value = finite(pkg.f32()?);
        if index < STAT_COUNT {
            stats.set(index, value);
        }
    }
    Some(stats)
}

/// A `Dictionary<string, float>`. Keys that are not game ids (too long,
/// control characters, mod JSON) and non-finite values are counted, not kept.
fn read_tallies(pkg: &mut Pkg, max_key: usize, dropped: &mut u32) -> Option<TallyMap> {
    let count = pkg.count(5)?;
    let mut map = TallyMap::new();
    for _ in 0..count {
        let key = pkg.string()?;
        let value = pkg.f32()?;
        let key = clean(&key, max_key).filter(|key| !key.contains(['{', '"']));
        match key {
            Some(key) if value.is_finite() && map.len() < MAX_MAP_ENTRIES => {
                map.insert(key, Tally(f64::from(value)));
            }
            _ => *dropped = dropped.saturating_add(1),
        }
    }
    Some(map)
}

fn known_worlds(map: TallyMap) -> Vec<KnownWorld> {
    map.into_iter()
        .map(|(name, Tally(seconds))| KnownWorld { name, seconds })
        .collect()
}

impl Tracking {
    fn is_empty(&self) -> bool {
        self.known_worlds.is_empty()
            && self.world_keys.is_empty()
            && self.commands.is_empty()
            && self.enemy_kills.as_ref().is_none_or(EnemyKills::is_empty)
            && self.items_picked_up.is_empty()
            && self.items_crafted.is_empty()
            && self.pickables.is_empty()
            && self.foods_eaten.is_empty()
            && self.pieces_placed.is_empty()
    }
}

impl EnemyKills {
    fn is_empty(&self) -> bool {
        self.total.is_empty()
            && self.unarmed.is_empty()
            && self.magic.is_empty()
            && self.ranged.is_empty()
            && self.melee.is_empty()
    }
}

// ------------------------------------------------------------------ minimap

/// `Minimap.GetMapData`: version, then (7+: gzip of) the texture side, the
/// explored layer, the shared layer (5+), the pins and the public flag (4+).
fn map_summary(data: &[u8], budget: &Cell<usize>) -> Option<(MapSummary, bool)> {
    let mut outer = Pkg::new(data);
    let version = u32::try_from(outer.i32()?)
        .ok()
        .filter(|v| (1..=100).contains(v))?;
    let inflated;
    let mut pkg = if version >= 7 {
        let packed = outer.byte_array()?;
        inflated = gzip::decompress(packed, MAX_MAP_BYTES.min(budget.get()))?;
        budget.set(budget.get().saturating_sub(inflated.len()));
        if !outer.at_end() {
            return None;
        }
        Pkg::new(&inflated)
    } else {
        Pkg::at(data, outer.pos())
    };
    let side = usize::try_from(pkg.i32()?)
        .ok()
        .filter(|side| (1..=MAX_TEXTURE).contains(side))?;
    let area = side * side;
    let explored = count_set(pkg.take(area)?);
    let shared = if version >= 5 {
        Some(count_set(pkg.take(area)?))
    } else {
        None
    };
    let pin_count = pkg.count(17)?;
    let mut by_type: BTreeMap<i32, u32> = BTreeMap::new();
    let mut checked = 0u32;
    for _ in 0..pin_count {
        pkg.skip_string()?; // pin label the player typed
        pkg.skip(12)?; // position
        let kind = pkg.i32()?;
        if version >= 3 && pkg.bool()? {
            checked = checked.saturating_add(1);
        }
        if version >= 6 {
            pkg.i64()?; // owner id: never output
        }
        if version >= 8 {
            pkg.skip_string()?; // author platform id: never output
        }
        let slot = by_type.entry(kind).or_insert(0);
        *slot = slot.saturating_add(1);
    }
    let public_position = if version >= 4 {
        Some(pkg.bool()?)
    } else {
        None
    };
    let full = pkg.at_end();
    let summary = MapSummary {
        version,
        texture_size: u32::try_from(side).ok()?,
        explored_pixels: explored,
        explored_percent: percent(explored, area),
        shared_explored_pixels: shared,
        pin_count: u32::try_from(pin_count).ok()?,
        checked_pins: checked,
        pins_by_type: by_type
            .into_iter()
            .take(256)
            .map(|(id, count)| PinCount {
                id,
                name: tables::pin_name(id),
                count,
            })
            .collect(),
        public_position,
    };
    Some((summary, full))
}

fn count_set(layer: &[u8]) -> u32 {
    let set = layer.iter().filter(|&&byte| byte != 0).count();
    u32::try_from(set).unwrap_or(u32::MAX)
}

fn percent(part: u32, whole: usize) -> f64 {
    if whole == 0 {
        return 0.0;
    }
    let value = f64::from(part) * 100.0 / whole as f64;
    (value * 100.0).round() / 100.0
}

// -------------------------------------------------------------- player data

/// `Player.Save` output. Player data up to 27 keeps a first-spawn flag; no
/// version 28 save was available, so both layouts are tried there.
fn player_data(blob: &[u8]) -> Option<(PlayerData, bool)> {
    let version = crate::bytes::i32_le(blob, 0)?;
    let layouts: &[bool] = match version {
        ..=27 => &[true],
        28 => &[true, false],
        _ => &[false],
    };
    let mut fallback = None;
    for &first_spawn in layouts {
        if let Some((player, full)) = player_body(blob, first_spawn) {
            if full {
                return Some((player, true));
            }
            fallback.get_or_insert((player, false));
        }
    }
    fallback
}

fn player_body(blob: &[u8], has_first_spawn: bool) -> Option<(PlayerData, bool)> {
    let mut pkg = Pkg::new(blob);
    let version = u32::try_from(pkg.i32()?)
        .ok()
        .filter(|v| (1..=1000).contains(v))?;
    let mut dropped = 0u32;
    let max_health = finite(pkg.f32()?);
    let health = finite(pkg.f32()?);
    let max_stamina = finite(pkg.f32()?);
    let first_spawn = if has_first_spawn {
        Some(pkg.bool()?)
    } else {
        None
    };
    let time_since_death_seconds = finite(pkg.f32()?);
    let guardian_power = clean(&pkg.string()?, 64);
    let guardian_power_cooldown_seconds = finite(pkg.f32()?);
    let (inventory_version, items) = inventory(&mut pkg, &mut dropped)?;
    let known_recipes = string_list(&mut pkg, &mut dropped)?;
    let station_count = pkg.count(5)?;
    let mut known_stations = Vec::new();
    for _ in 0..station_count {
        let id = pkg.string()?;
        let level = pkg.i32()?;
        match clean(&id, 96) {
            Some(id) if known_stations.len() < 256 => known_stations.push(Station {
                name: tables::english_name(&id),
                id,
                level,
            }),
            _ => dropped = dropped.saturating_add(1),
        }
    }
    let known_materials = string_list(&mut pkg, &mut dropped)?;
    let shown_tutorials = pkg.count(1)?;
    for _ in 0..shown_tutorials {
        pkg.skip_string()?;
    }
    let uniques = string_list(&mut pkg, &mut dropped)?;
    let trophies = string_list(&mut pkg, &mut dropped)?;
    let mut biomes = BTreeSet::new();
    let known_biome_count = if version >= 33 {
        let count = pkg.count(1)?;
        for _ in 0..count {
            if let Some(biome) = tables::biome_from_name(&pkg.string()?) {
                biomes.insert(biome);
            }
        }
        count
    } else {
        let count = pkg.count(4)?;
        for _ in 0..count {
            if let Some(biome) = tables::biome_from_flag(pkg.i32()?) {
                biomes.insert(biome);
            }
        }
        count
    };
    let known_texts = pkg.count(2)?;
    for _ in 0..known_texts {
        pkg.skip_string()?;
        pkg.skip_string()?;
    }
    let beard = clean(&pkg.string()?, 96).unwrap_or_default();
    let hair = clean(&pkg.string()?, 96).unwrap_or_default();
    let skin_color = vec3(&mut pkg)?;
    let hair_color = vec3(&mut pkg)?;
    let model = pkg.i32()?;

    let food_count = pkg.count(5)?;
    let mut active_foods = Vec::new();
    for _ in 0..food_count {
        let id = pkg.string()?;
        let food = if version >= 25 {
            Food {
                id: String::new(),
                name: None,
                time_left_seconds: Some(finite(pkg.f32()?)),
                health: None,
                stamina: None,
            }
        } else {
            Food {
                id: String::new(),
                name: None,
                time_left_seconds: None,
                health: Some(finite(pkg.f32()?)),
                stamina: Some(finite(pkg.f32()?)),
            }
        };
        match clean(&id, 96) {
            Some(id) if active_foods.len() < 16 => active_foods.push(Food {
                name: tables::english_name(&id),
                id,
                ..food
            }),
            _ => dropped = dropped.saturating_add(1),
        }
    }

    let skills_version = u32::try_from(pkg.i32()?).unwrap_or(0);
    let skill_count = pkg.count(12)?;
    let mut skills = Vec::new();
    for _ in 0..skill_count {
        let id = pkg.i32()?;
        let level = finite(pkg.f32()?);
        let accumulator = finite(pkg.f32()?);
        if skills.len() < 1024 {
            skills.push(Skill {
                id,
                name: tables::skill_name(id),
                level,
                accumulator,
                progress_percent: skill_progress(level, accumulator),
            });
        }
    }

    let mut custom_data_keys = Vec::new();
    let (mut stamina, mut max_eitr, mut eitr) = (None, None, None);
    if version >= 26 {
        let count = pkg.count(2)?;
        for _ in 0..count {
            let key = pkg.string()?;
            pkg.skip_string()?; // mod payloads
            match clean(&key, 96) {
                Some(key) if custom_data_keys.len() < 256 => custom_data_keys.push(key),
                _ => dropped = dropped.saturating_add(1),
            }
        }
        stamina = Some(finite(pkg.f32()?));
        max_eitr = Some(finite(pkg.f32()?));
        eitr = Some(finite(pkg.f32()?));
    }
    let build_menu_bytes = if version >= 33 {
        Some(u32::try_from(pkg.byte_array()?.len()).ok()?)
    } else {
        None
    };
    let (mut drop_counters, mut upgrade_seeds) = (None, None);
    if version >= 34 {
        let counters = pkg.count(8)?;
        pkg.skip(counters * 8)?;
        let seeds = pkg.count(8)?;
        pkg.skip(seeds * 8)?;
        drop_counters = u32::try_from(counters).ok();
        upgrade_seeds = u32::try_from(seeds).ok();
    }
    let full = pkg.at_end();

    let rows = uniques
        .iter()
        .filter_map(|key| key.strip_prefix("invrows "))
        .filter_map(|rows| rows.trim().parse::<u32>().ok())
        .max()
        .map_or(DEFAULT_ROWS, |rows| rows.clamp(1, MAX_ROWS));
    let player = PlayerData {
        version,
        max_health,
        health,
        max_stamina,
        stamina,
        max_eitr,
        eitr,
        first_spawn,
        time_since_death_seconds,
        guardian_power,
        guardian_power_cooldown_seconds,
        inventory: Inventory {
            version: inventory_version,
            rows,
            items,
        },
        known_recipes,
        known_stations,
        known_materials,
        shown_tutorials: u32::try_from(shown_tutorials).ok()?,
        uniques,
        trophies,
        known_biome_count: u32::try_from(known_biome_count).ok()?,
        known_biomes: biomes.into_iter().collect(),
        known_texts: u32::try_from(known_texts).ok()?,
        appearance: Appearance {
            beard,
            hair,
            skin_color,
            hair_color,
            model,
        },
        active_foods,
        skills_version,
        skills,
        custom_data_keys,
        build_menu_bytes,
        drop_counters,
        upgrade_seeds,
        dropped_entries: dropped,
    };
    Some((player, full))
}

fn vec3(pkg: &mut Pkg) -> Option<Vec<f64>> {
    Some(vec![
        finite(pkg.f32()?),
        finite(pkg.f32()?),
        finite(pkg.f32()?),
    ])
}

/// A string list of game ids; empty entries are skipped, odd ones counted.
fn string_list(pkg: &mut Pkg, dropped: &mut u32) -> Option<Vec<String>> {
    let count = pkg.count(1)?;
    let mut list = Vec::new();
    for _ in 0..count {
        let text = pkg.string()?;
        if text.is_empty() {
            continue;
        }
        match clean(&text, 96) {
            Some(text) if list.len() < MAX_LIST => list.push(text),
            _ => *dropped = dropped.saturating_add(1),
        }
    }
    Some(list)
}

/// `Skills.Skill.GetLevelPercentage` as a percent.
fn skill_progress(level: f64, accumulator: f64) -> f64 {
    if level >= 100.0 {
        return 0.0;
    }
    let needed = (level + 1.0).floor().max(0.0).powf(1.5) * 0.5 + 0.5;
    (accumulator / needed * 100.0).clamp(0.0, 100.0)
}

/// `Inventory.Save`. Before version 107 each item is a named record; from 107
/// on a compact record with a flag byte saying which fields follow.
/// Containers in worlds store the same layout.
pub(super) fn inventory(pkg: &mut Pkg, dropped: &mut u32) -> Option<(u32, Vec<Item>)> {
    let version = u32::try_from(pkg.i32()?).ok().filter(|v| *v <= 1000)?;
    let mut items = Vec::new();
    if version >= 107 {
        let count = usize::from(pkg.u16()?);
        for _ in 0..count {
            let item = compact_item(pkg)?;
            if items.len() < MAX_LIST {
                items.push(item);
            }
        }
    } else {
        let count = pkg.count(18)?;
        for _ in 0..count {
            let item = named_item(pkg, version, dropped)?;
            if items.len() < MAX_LIST {
                items.push(item);
            }
        }
    }
    Some((version, items))
}

fn named_item(pkg: &mut Pkg, version: u32, dropped: &mut u32) -> Option<Item> {
    let name = pkg.string()?;
    let prefab = clean(&name, 96);
    if prefab.is_none() {
        *dropped = dropped.saturating_add(1);
    }
    let stack = pkg.i32()?;
    let durability = finite(pkg.f32()?);
    let x = pkg.i32()?;
    let y = pkg.i32()?;
    let equipped = pkg.bool()?;
    let quality = if version >= 101 { pkg.i32()? } else { 1 };
    let variant = if version >= 102 { pkg.i32()? } else { 0 };
    let mut crafted = false;
    if version >= 103 {
        crafted = pkg.i64()? != 0;
        pkg.skip_string()?; // crafter name
    }
    let mut custom_data = 0;
    if version >= 104 {
        custom_data = pkg.count(2)?;
        for _ in 0..custom_data {
            pkg.skip_string()?;
            pkg.skip_string()?;
        }
    }
    let world_level = if version >= 105 {
        Some(u32::try_from(pkg.i32()?).unwrap_or(0))
    } else {
        None
    };
    let picked_up = if version >= 106 {
        Some(pkg.bool()?)
    } else {
        None
    };
    Some(describe(Item {
        prefab,
        prefab_hash: None,
        name: None,
        max_quality: None,
        max_stack: None,
        max_durability: None,
        stack: u32::try_from(stack).unwrap_or(0),
        quality: u32::try_from(quality).unwrap_or(0),
        durability,
        x,
        y,
        equipped,
        variant,
        world_level,
        picked_up,
        cheated: None,
        crafted,
        custom_data: u32::try_from(custom_data).unwrap_or(u32::MAX),
    }))
}

const ITEM_PICKED_UP: u8 = 0x01;
const ITEM_EQUIPPED: u8 = 0x02;
const ITEM_QUALITY: u8 = 0x04;
const ITEM_STACK: u8 = 0x08;
const ITEM_VARIANT: u8 = 0x10;
const ITEM_CRAFTER: u8 = 0x20;
const ITEM_PREFAB: u8 = 0x40;
const ITEM_CUSTOM: u8 = 0x80;

fn compact_item(pkg: &mut Pkg) -> Option<Item> {
    let durability = f64::from(pkg.i32()?) / 100.0;
    let x = i32::from(pkg.u8()?);
    let y = i32::from(pkg.u8()?);
    let world_level = u32::from(pkg.u8()?);
    let flags = pkg.u8()?;
    let quality = if flags & ITEM_QUALITY != 0 {
        u32::from(pkg.u16()?)
    } else {
        1
    };
    let stack = if flags & ITEM_STACK != 0 {
        u32::from(pkg.u16()?)
    } else {
        1
    };
    let variant = if flags & ITEM_VARIANT != 0 {
        pkg.i32()?
    } else {
        0
    };
    if flags & ITEM_CRAFTER != 0 {
        pkg.i64()?; // crafter id: never output
        pkg.skip_string()?; // crafter name
    }
    let prefab_hash = if flags & ITEM_PREFAB != 0 {
        Some(pkg.i32()?)
    } else {
        None
    };
    let mut custom_data = 0;
    if flags & ITEM_CUSTOM != 0 {
        custom_data = pkg.short_count()?;
        for _ in 0..custom_data {
            pkg.skip_string()?;
            pkg.skip_string()?;
        }
    }
    let extra = pkg.u8()?;
    Some(describe(Item {
        prefab: prefab_hash
            .and_then(tables::prefab_by_hash)
            .map(str::to_owned),
        prefab_hash,
        name: None,
        max_quality: None,
        max_stack: None,
        max_durability: None,
        stack,
        quality,
        durability,
        x,
        y,
        equipped: flags & ITEM_EQUIPPED != 0,
        variant,
        world_level: Some(world_level),
        picked_up: Some(flags & ITEM_PICKED_UP != 0),
        cheated: Some(extra & 1 != 0),
        crafted: flags & ITEM_CRAFTER != 0,
        custom_data: u32::try_from(custom_data).unwrap_or(u32::MAX),
    }))
}

/// Adds the English name and the item's limits from the tables. Only
/// single-stack items wear out, so stackable ones get no durability.
fn describe(mut item: Item) -> Item {
    let Some(prefab) = item.prefab.as_deref() else {
        return item;
    };
    item.name = tables::english_name(prefab);
    if let Some(stats) = tables::item_stats(prefab) {
        item.max_quality = Some(stats.max_quality);
        item.max_stack = Some(stats.max_stack);
        if stats.max_stack == 1 {
            let levels = f64::from(item.quality.clamp(1, stats.max_quality.max(1)) - 1);
            item.max_durability = Some(stats.durability + levels * stats.durability_per_level);
        }
    }
    item
}

/// English names for the ids a character uses: known recipes and materials,
/// trophies, and the keys of the raw and per-difficulty tallies.
pub fn display_names(
    tracking: Option<&Tracking>,
    sets: &[DifficultySet],
    player: Option<&PlayerData>,
) -> BTreeMap<String, DisplayName> {
    let mut names = BTreeMap::new();
    let mut add = |id: &str| {
        if names.len() < 16_384
            && !names.contains_key(id)
            && let Some(name) = tables::english_name(id)
        {
            names.insert(id.to_owned(), DisplayName(name));
        }
    };
    if let Some(player) = player {
        for id in player
            .known_recipes
            .iter()
            .chain(&player.known_materials)
            .chain(&player.trophies)
        {
            add(id);
        }
    }
    for tracking in tracking
        .into_iter()
        .chain(sets.iter().map(|set| &set.tracking))
    {
        let mut maps = vec![
            &tracking.items_picked_up,
            &tracking.items_crafted,
            &tracking.pickables,
            &tracking.foods_eaten,
            &tracking.pieces_placed,
        ];
        if let Some(kills) = &tracking.enemy_kills {
            maps.extend([
                &kills.total,
                &kills.unarmed,
                &kills.magic,
                &kills.ranged,
                &kills.melee,
            ]);
        }
        for id in maps.into_iter().flat_map(BTreeMap::keys) {
            add(id);
        }
    }
    names
}
