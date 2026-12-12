//! Readers for the fixed-layout sections. Each takes the section payload (the
//! bytes after the section name) and checks every length against it.
//!
//! The layouts follow the original game's save structures (gta-reversed
//! `*SaveStructure`, `CStats::Save`, `CTheZones::Save`, `CGarages::Save`,
//! `CShopping::Save`); where the Definitive Edition moved fields, the offsets
//! below were measured on public sample saves of revisions 33 and 41.

use crate::bytes::{f32_le, i32_le, u16_le, u32_le};

use super::container::gxt_key;
use super::doc::{
    CarColor, CarMod, GarageCar, PlayerPed, StuntJump, StuntJumps, Weapon, WornClothing,
};
use super::names;

/// `CStats` as saved: 82 float stats, 224 int stats (ids 120-343), kills per
/// ped type, last mission key, radio listen times, mission attempts and the
/// stat-message flags.
pub struct StatsBlock {
    floats: [f32; 82],
    ints: [i32; 224],
    pub kills: [i32; 32],
    pub last_mission_key: Option<String>,
    pub radio_ms: [i32; 14],
    pub non_finite: u32,
}

const STATS_LEN: usize = 82 * 4 + 224 * 4 + 32 * 4 + 8 + 14 * 4 + 100 * 4 + 132;
const FIRST_INT_STAT: usize = 120;

impl StatsBlock {
    pub fn read(payload: &[u8]) -> Option<Self> {
        if payload.len() < STATS_LEN {
            return None;
        }
        let mut floats = [0f32; 82];
        let mut non_finite = 0;
        for (index, value) in floats.iter_mut().enumerate() {
            *value = f32_le(payload, index * 4)?;
            if !value.is_finite() {
                non_finite += 1;
            }
        }
        let mut ints = [0i32; 224];
        for (index, value) in ints.iter_mut().enumerate() {
            *value = i32_le(payload, 328 + index * 4)?;
        }
        let tail = 328 + 224 * 4;
        let mut kills = [0i32; 32];
        for (index, value) in kills.iter_mut().enumerate() {
            *value = i32_le(payload, tail + index * 4)?;
        }
        let last_mission_key = gxt_key(payload.get(tail + 128..tail + 136)?);
        let mut radio_ms = [0i32; 14];
        for (index, value) in radio_ms.iter_mut().enumerate() {
            *value = i32_le(payload, tail + 136 + index * 4)?;
        }
        Some(Self {
            floats,
            ints,
            kills,
            last_mission_key,
            radio_ms,
            non_finite,
        })
    }

    fn raw_float(&self, id: usize) -> f64 {
        self.floats
            .get(id)
            .copied()
            .filter(|value| value.is_finite())
            .map_or(0.0, f64::from)
    }

    /// A float stat rounded to 3 decimals; NaN and infinity read as 0.
    pub fn float(&self, id: usize) -> f64 {
        (self.raw_float(id) * 1000.0).round() / 1000.0
    }

    /// A float stat that holds whole units (dollars, seconds).
    pub fn rounded(&self, id: usize) -> i64 {
        self.raw_float(id).round() as i64
    }

    pub fn int(&self, id: usize) -> i64 {
        id.checked_sub(FIRST_INT_STAT)
            .and_then(|index| self.ints.get(index))
            .map_or(0, |&value| i64::from(value))
    }

    pub fn millis_as_seconds(&self, id: usize) -> i64 {
        self.int(id) / 1000
    }

    /// The raw bits of a float stat, for exact comparisons.
    pub fn float_bits(&self, id: usize) -> Option<u32> {
        self.floats.get(id).map(|value| value.to_bits())
    }
}

/// The SIMPLE_VARIABLES section: the GXT key again, then a packed block of
/// clock, timer, weather and world state.
pub struct SimpleVars {
    pub raw_key: Vec<u8>,
    pub build_version_id: u32,
    pub ms_per_game_minute: u32,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub weekday: u8,
    pub player_cheated: bool,
    pub time_in_ms: u32,
    pub old_weather: i16,
    pub new_weather: i16,
    pub forced_weather: i16,
    pub area: i32,
    pub riot: bool,
    pub max_wanted_level: i32,
}

pub fn simple_vars(payload: &[u8]) -> Option<SimpleVars> {
    let key_len = usize::try_from(u32_le(payload, 0)?).ok()?;
    if !(1..=64).contains(&key_len) {
        return None;
    }
    let raw_key = payload.get(4..4 + key_len)?.to_vec();
    let body = payload.get(4 + key_len..)?;
    let byte = |at: usize| body.get(at).copied();
    let i16_at = |at: usize| u16_le(body, at).map(|value| value as i16);
    Some(SimpleVars {
        raw_key,
        build_version_id: u32_le(body, 0x00)?,
        ms_per_game_minute: u32_le(body, 0x15)?,
        month: byte(0x1D)?,
        day: byte(0x1E)?,
        hour: byte(0x1F)?,
        minute: byte(0x20)?,
        weekday: byte(0x21)?,
        player_cheated: byte(0x29)? != 0,
        time_in_ms: u32_le(body, 0x2B)?,
        old_weather: i16_at(0x3F)?,
        new_weather: i16_at(0x41)?,
        forced_weather: i16_at(0x43)?,
        area: i32_le(body, 0x5A)?,
        riot: byte(0x76)? != 0,
        max_wanted_level: i32_le(body, 0x7E)?,
    })
}

/// `CPlayerInfoSaveStructure` behind a u32 size.
pub struct PlayerInfo {
    pub money: i32,
    pub display_money: i32,
    pub hours_without_eating: u8,
    pub infinite_sprint: bool,
    pub fast_reload: bool,
    pub fireproof: bool,
    pub max_health: u8,
    pub max_armour: u8,
    pub get_out_of_jail_free: bool,
    pub free_health_care: bool,
    pub can_do_drive_by: bool,
}

pub fn player_info(payload: &[u8]) -> Option<PlayerInfo> {
    // 40 bytes in every known revision.
    let size = usize::try_from(u32_le(payload, 0)?).ok()?;
    if !(36..=1024).contains(&size) {
        return None;
    }
    let info = payload.get(4..4 + size)?;
    let flag = |at: usize| info.get(at).map(|&value| value != 0);
    Some(PlayerInfo {
        money: i32_le(info, 0)?,
        display_money: i32_le(info, 12)?,
        hours_without_eating: *info.get(16)?,
        infinite_sprint: flag(28)?,
        fast_reload: flag(29)?,
        fireproof: flag(30)?,
        max_health: *info.get(31)?,
        max_armour: *info.get(32)?,
        get_out_of_jail_free: flag(33)?,
        free_health_care: flag(34)?,
        can_do_drive_by: flag(35)?,
    })
}

/// The first ped in POOLS when it is the player (model 0, ped type PLAYER1).
pub fn player_ped(payload: &[u8]) -> Option<PlayerPed> {
    let count = u32_le(payload, 0)?;
    let model = u32_le(payload, 0x08)?;
    let ped_type = u32_le(payload, 0x0C)?;
    if count == 0 || model != 0 || ped_type != 0 {
        return None;
    }
    let health = f64::from(f32_le(payload, 0x24)?);
    let armour = f64::from(f32_le(payload, 0x28)?);
    if !health.is_finite() || !armour.is_finite() {
        return None;
    }
    let mut weapons = Vec::new();
    for slot in 0u8..13 {
        let at = 0x2C + usize::from(slot) * 28;
        let weapon_id = i32_le(payload, at)?;
        let ammo_in_clip = i32_le(payload, at + 8)?;
        let total_ammo = i32_le(payload, at + 12)?;
        if weapon_id == 0 && total_ammo == 0 {
            continue;
        }
        weapons.push(Weapon {
            slot,
            weapon_id,
            weapon: usize::try_from(weapon_id)
                .ok()
                .and_then(|id| names::WEAPONS.get(id).copied()),
            ammo_in_clip,
            total_ammo,
        });
    }
    let fighting_style_id = *payload.get(0x1A0)?;
    Some(PlayerPed {
        health: (health * 100.0).round() / 100.0,
        armour: (armour * 100.0).round() / 100.0,
        active_weapon_slot: *payload.get(0x199)? as i8,
        fighting_style_id,
        fighting_style: names::fighting_style(fighting_style_id),
        weapons,
    })
}

/// The player's `CPedClothesDesc` in POOLS: 10 model keys, 18 texture
/// keys, then the fat and muscle stats. The Definitive Edition packs the
/// player data, so the descriptor starts at 0x1FC in revision 33 and at
/// 0x1FD in revision 41 (measured). The copy of fat and muscle at its end
/// must equal stats 21 and 23 bit for bit, which pins the offset.
pub fn worn_clothes(pools: &[u8], revision: u32, stats: &StatsBlock) -> Option<Vec<WornClothing>> {
    let candidates: [usize; 2] = if revision <= 33 {
        [0x1FC, 0x1FD]
    } else {
        [0x1FD, 0x1FC]
    };
    let fat = stats.float_bits(21)?;
    let muscle = stats.float_bits(23)?;
    let base = candidates.into_iter().find(|&base| {
        u32_le(pools, base + 112) == Some(fat) && u32_le(pools, base + 116) == Some(muscle)
    })?;
    let key = |index: usize| u32_le(pools, base + index * 4).filter(|&key| key != 0);
    let mut worn = Vec::new();
    for (slot, texture, model) in names::CLOTHES_SLOTS {
        let texture_key = match texture {
            Some(index) => key(10 + index),
            None => None,
        };
        let model_key = match model {
            Some(index) => key(index),
            None => None,
        };
        if texture_key.is_none() && model_key.is_none() {
            continue;
        }
        let item = texture_key.and_then(names::clothes);
        let model = model_key.and_then(names::clothes);
        worn.push(WornClothing {
            slot,
            item,
            model,
            item_key: texture_key.filter(|_| item.is_none()),
            model_key: model_key.filter(|_| model.is_none()),
        });
    }
    Some(worn)
}

pub struct Tags {
    pub sprayed: u32,
    pub total: u32,
    pub unsprayed: Vec<u16>,
}

/// TAGS: u32 count, then one alpha byte per tag. A tag is sprayed once its
/// alpha passes 228 (`CTagManager`).
pub fn tags(payload: &[u8]) -> Option<Tags> {
    let total = u32_le(payload, 0)?;
    if total == 0 || total > 1000 {
        return None;
    }
    let alphas = payload.get(4..4 + usize::try_from(total).ok()?)?;
    let mut unsprayed = Vec::new();
    for (index, &alpha) in alphas.iter().enumerate() {
        if alpha <= 228 {
            unsprayed.push(u16::try_from(index).ok()?);
        }
    }
    let sprayed = total - u32::try_from(unsprayed.len()).ok()?;
    Some(Tags {
        sprayed,
        total,
        unsprayed,
    })
}

/// STUNTJUMPS: u32 count, then 68-byte `CStuntJump` records: take-off box
/// (min and max corners), landing box, camera position, i32 reward at +60,
/// `done` and `found` bytes at +64 and +65.
pub fn stunt_jumps(payload: &[u8]) -> Option<StuntJumps> {
    let count = u32_le(payload, 0)?;
    if count == 0 || count > 256 {
        return None;
    }
    let (mut found, mut done) = (0, 0);
    let mut jumps = Vec::new();
    for index in 0..usize::try_from(count).ok()? {
        let record = payload.get(4 + index * 68..4 + (index + 1) * 68)?;
        let centre = |axis: usize| -> Option<f64> {
            let low = f64::from(f32_le(record, axis * 4)?);
            let high = f64::from(f32_le(record, 12 + axis * 4)?);
            let mid = (low + high) / 2.0;
            mid.is_finite().then(|| (mid * 10.0).round() / 10.0)
        };
        let jump_done = *record.get(64)? != 0;
        let jump_found = *record.get(65)? != 0;
        done += u32::from(jump_done);
        found += u32::from(jump_found);
        jumps.push(StuntJump {
            index: u8::try_from(index).ok()?,
            x: centre(0),
            y: centre(1),
            z: centre(2),
            reward: i32_le(record, 60)?,
            found: jump_found,
            done: jump_done,
        });
    }
    Some(StuntJumps {
        found,
        done,
        total: count,
        jumps,
    })
}

pub struct Zones {
    pub level: u32,
    pub grove: u32,
    pub ballas: u32,
    pub vagos: u32,
    pub cells_visited: u32,
}

/// ZONES: level, the three zone counts, navigation zones (32 bytes each),
/// zone infos (17 bytes, gang strengths first), map zones, then the 10x10
/// visited grid.
pub fn zones(payload: &[u8]) -> Option<Zones> {
    let level = u32_le(payload, 0)?;
    let count = |at: usize| u16_le(payload, at).map(usize::from);
    let (navs, infos, maps) = (count(4)?, count(6)?, count(8)?);
    if navs > 1000 || infos > 1000 || maps > 1000 {
        return None;
    }
    let info_start = 10 + navs * 32;
    let map_start = info_start + infos * 17;
    let visited_start = map_start + maps * 32;
    let visited = payload.get(visited_start..visited_start + 100)?;
    let (mut grove, mut ballas, mut vagos) = (0, 0, 0);
    for nav in 0..navs {
        let info_index = u16_le(payload, 10 + nav * 32 + 28)? as i16;
        // Index 0 is SAN_AND, the zone covering the whole map.
        let Some(info_index) = usize::try_from(info_index).ok().filter(|&index| index > 0) else {
            continue;
        };
        if info_index >= infos {
            continue;
        }
        let strength =
            payload.get(info_start + info_index * 17..info_start + info_index * 17 + 3)?;
        let (b, g, v) = (
            u32::from(*strength.first()?),
            u32::from(*strength.get(1)?),
            u32::from(*strength.get(2)?),
        );
        if g > b + v {
            grove += 1;
        } else if b > v {
            ballas += 1;
        } else if v > b {
            vagos += 1;
        }
    }
    let cells_visited = u32::try_from(visited.iter().filter(|&&cell| cell != 0).count()).ok()?;
    Some(Zones {
        level,
        grove,
        ballas,
        vagos,
        cells_visited,
    })
}

/// GANGWARS: u32 size, then `CGangWarsSaveStructure` (the original 88
/// bytes plus Definitive Edition extras). Returns whether gang wars are on
/// and the share of gang zones Grove Street holds (0-1).
pub fn gang_wars(payload: &[u8]) -> Option<(bool, f64)> {
    let size = u32_le(payload, 0)?;
    if size < 88 {
        return None;
    }
    let active = *payload.get(4)? != 0;
    let share = f64::from(f32_le(payload, 4 + 80)?);
    share.is_finite().then_some((active, share))
}

/// GARAGES: counters, then 80 `CStoredCar` records written place-major
/// (4 places x 20 garages), then the garages.
pub fn garage_cars(payload: &[u8]) -> Option<Vec<GarageCar>> {
    const HEADER: usize = 4 + 3 + 3 * 4 + 4 * 4 + 4;
    let mut cars = Vec::new();
    for index in 0..80usize {
        let record = payload.get(HEADER + index * 64..HEADER + (index + 1) * 64)?;
        let model_id = u16_le(record, 18)?;
        if model_id == 0 {
            continue;
        }
        let mut mods = Vec::new();
        for part in 0..15 {
            let id = u16_le(record, 20 + part * 2)?;
            if id == 0 || id == 0xFFFF {
                continue;
            }
            let known = names::car_mod(id);
            mods.push(CarMod {
                id,
                part: known.map(|(_, part, _)| part),
                name: known.map(|(_, _, name)| name),
                model: known.map(|(model, _, _)| model),
            });
        }
        let colour = |at: usize| -> Option<CarColor> {
            let id = *record.get(at)?;
            let known = names::car_colour(id);
            Some(CarColor {
                id,
                name: known.map(|(name, _)| name),
                rgb: known.map(|(_, rgb)| rgb),
            })
        };
        let flags = *record.get(16)?;
        let radio_station_id = *record.get(54)?;
        let bomb_type_id = *record.get(57)?;
        let position = |at: usize| -> Option<f64> {
            let value = f64::from(f32_le(record, at)?);
            value.is_finite().then(|| (value * 10.0).round() / 10.0)
        };
        cars.push(GarageCar {
            garage: u8::try_from(index % 20).ok()?,
            place: u8::try_from(index / 20).ok()?,
            safehouse: names::GARAGE_SAFEHOUSES.get(index % 20).copied().flatten(),
            x: position(0),
            y: position(4),
            z: position(8),
            model_id,
            model: names::vehicle(model_id),
            primary_color: colour(50)?,
            secondary_color: colour(51)?,
            tertiary_color: colour(52)?,
            quaternary_color: colour(53)?,
            paint_job: *record.get(58)?,
            nitro_boosts: *record.get(59)?,
            radio_station_id,
            radio_station: names::RADIO_STATIONS
                .get(usize::from(radio_station_id))
                .copied(),
            bomb_type_id,
            bomb_type: names::BOMB_TYPES.get(usize::from(bomb_type_id)).copied(),
            mod_count: u8::try_from(mods.len()).ok()?,
            mods,
            bulletproof: flags & 0x01 != 0,
            fireproof: flags & 0x02 != 0,
            explosion_proof: flags & 0x04 != 0,
            collision_proof: flags & 0x08 != 0,
            melee_proof: flags & 0x10 != 0,
            bass_boost: flags & 0x20 != 0,
            hydraulics: flags & 0x40 != 0,
            nitro: flags & 0x80 != 0,
            flags,
        });
    }
    Some(cars)
}

pub struct ShoppingFlags {
    /// (item key, price) pairs set by the scripts.
    pub price_modifiers: Vec<(u32, i32)>,
    pub buyable_items: u32,
    /// Indexes of the items bought.
    pub bought: Vec<u16>,
}

/// SHOPPING: price modifiers (8 bytes each), then one bought flag per item.
pub fn shopping(payload: &[u8]) -> Option<ShoppingFlags> {
    let modifiers = usize::try_from(u32_le(payload, 0)?).ok()?;
    if modifiers > 10_000 {
        return None;
    }
    let mut price_modifiers = Vec::new();
    for index in 0..modifiers {
        let at = 4 + index * 8;
        price_modifiers.push((u32_le(payload, at)?, i32_le(payload, at + 4)?));
    }
    let items_at = 4 + modifiers * 8;
    let items = usize::try_from(u32_le(payload, items_at)?).ok()?;
    if items > 10_000 {
        return None;
    }
    let flags = payload.get(items_at + 4..items_at + 4 + items)?;
    let mut bought = Vec::new();
    for (index, &flag) in flags.iter().enumerate() {
        if flag != 0 {
            bought.push(u16::try_from(index).ok()?);
        }
    }
    Some(ShoppingFlags {
        price_modifiers,
        buyable_items: u32::try_from(items).ok()?,
        bought,
    })
}
