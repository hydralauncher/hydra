//! Decoders for the data blocks other than Stats. Offsets are from each block's body (after
//! `BLOCK` and the size dword), per the GTAMods "Saves (GTA 4)" tables and checked on the
//! corpus where the wiki was off by a byte (stunt jump header).

use std::collections::BTreeMap;

use serde::Serialize;

use crate::bytes::{f32_le, i32_le, u16_le, u32_le};

use super::Collectible;
use super::stats::Episode;
use super::tables::{car_colour, vehicle_name};
use super::text::ascii_name;

/// eWeather in the scripting headers.
const WEATHER: [&str; 10] = [
    "extra_sunny",
    "sunny",
    "sunny_windy",
    "cloudy",
    "raining",
    "drizzle",
    "foggy",
    "lightning",
    "extra_sunny_2",
    "sunny_windy_2",
];

/// eWeapon 0-20 in the scripting headers; 21-44 are EPISODIC_1-24, 45 camera, 46 object.
const WEAPONS: [&str; 21] = [
    "unarmed",
    "baseball_bat",
    "pool_cue",
    "knife",
    "grenade",
    "molotov",
    "rocket",
    "pistol",
    "unused",
    "combat_pistol",
    "pump_shotgun",
    "combat_shotgun",
    "micro_smg",
    "smg",
    "assault_rifle",
    "carbine_rifle",
    "combat_sniper",
    "sniper_rifle",
    "rpg",
    "flame_thrower",
    "minigun",
];
const WEAPON_SLOTS: usize = 10;

/// Restart and safehouse town ids; the corpus places Bohan's safehouse at 1, Algonquin's
/// at 2 and Alderney's (and the TLAD clubhouse) at 3.
const TOWNS: [&str; 4] = ["broker_dukes", "bohan", "algonquin", "alderney"];

const SAFEHOUSES: usize = 6;
const SAFEHOUSE_LEN: usize = 57;
const STORED_CARS: usize = 20;
const STORED_CAR_LEN: usize = 72;
const PICKUPS: usize = 650;
const PICKUP_LEN: usize = 0x54;
const CAR_GENERATORS: usize = 25;
const CAR_GENERATOR_LEN: usize = 0x2C;
const CAR_GENERATOR_ON: u8 = 101;
const STUNT_JUMPS: usize = 64;
const STUNT_JUMP_LEN: usize = 0x64;
const EPISODES: usize = 64;
const EPISODE_LEN: usize = 65;
const IPL_SLOTS: usize = 500;
/// Mission cleanup entries precede the script globals.
const SCRIPT_GLOBALS_AT: usize = 0x4E60;

fn flag(bytes: &[u8], at: usize) -> bool {
    bytes.get(at).is_some_and(|&byte| byte != 0)
}

fn round1(value: f32) -> f64 {
    if value.is_finite() {
        (f64::from(value) * 10.0).round() / 10.0
    } else {
        0.0
    }
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Clock {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 12)))]
    pub month: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 31)))]
    pub day: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 23)))]
    pub hour: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 59)))]
    pub minute: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 6)))]
    pub day_of_week: u32,
    /// Real milliseconds per in-game minute (2000).
    #[cfg_attr(feature = "schemas", schemars(range(max = 600000)))]
    pub ms_per_game_minute: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Weather {
    #[cfg_attr(feature = "schemas", schemars(range(max = 9)))]
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<&'static str>,
}

impl Weather {
    fn new(id: u32) -> Self {
        Self {
            id,
            name: WEATHER.get(id as usize).copied(),
        }
    }
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct World {
    /// SimpleVars: the safehouse the player is closest to (index into
    /// `restarts.safehouses`).
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 5)))]
    pub closest_safehouse_index: i64,
    pub weather_old: Weather,
    pub weather_new: Weather,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weather_forced: Option<Weather>,
    /// The engine's game timer in milliseconds; the save stores and restores it.
    pub game_timer_ms: u32,
    pub frame_count: u32,
    /// SimpleVars "player has cheated" flag.
    pub has_cheated: bool,
    /// Car generators switched on by scripts (mission rewards, unlocked boats).
    #[cfg_attr(feature = "schemas", schemars(range(max = 25)))]
    pub car_generators_enabled: u32,
    /// Map sections (IPL files) a script switched on.
    #[cfg_attr(feature = "schemas", schemars(range(max = 500)))]
    pub ipl_loaded: u32,
    /// Zones the Zones block holds (264 in IV, 266 in TLAD).
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000)))]
    pub zones: u32,
    /// Blips the Radar block saved (mission markers, safehouses).
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000)))]
    pub saved_blips: u32,
    /// Script-owned objects the Objects block saved.
    #[cfg_attr(feature = "schemas", schemars(range(max = 1000)))]
    pub mission_objects: u32,
}

pub fn simple_vars(body: &[u8]) -> Option<(Clock, World)> {
    let word = |at| u32_le(body, at);
    let clock = Clock {
        month: word(0x28)?,
        day: word(0x2C)?,
        hour: word(0x30)?,
        minute: word(0x34)?,
        day_of_week: word(0x38)?,
        ms_per_game_minute: word(0x20)?,
    };
    let forced = i32_le(body, 0x50)?;
    let world = World {
        closest_safehouse_index: i64::from(i32_le(body, 0)?),
        weather_old: Weather::new(word(0x48)?),
        weather_new: Weather::new(word(0x4C)?),
        weather_forced: u32::try_from(forced).ok().map(Weather::new),
        game_timer_ms: word(0x40)?,
        frame_count: word(0x44)?,
        has_cheated: flag(body, 0x3C),
        car_generators_enabled: 0,
        ipl_loaded: 0,
        zones: 0,
        saved_blips: 0,
        mission_objects: 0,
    };
    Some((clock, world))
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Position {
    #[cfg_attr(feature = "schemas", schemars(range(min = -10000, max = 10000)))]
    pub x: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = -10000, max = 10000)))]
    pub y: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = -10000, max = 10000)))]
    pub z: f64,
}

/// Liberty City spans about 4 km; anything far outside is not a map position.
const MAP_LIMIT: f64 = 10_000.0;

/// Three floats at `at`, rounded to 0.1, or `None` when one is off the map.
fn position(bytes: &[u8], at: usize) -> Option<Position> {
    let coordinate = |offset: usize| {
        f32_le(bytes, at.checked_add(offset)?)
            .filter(|value| value.is_finite())
            .map(round1)
            .filter(|value| value.abs() <= MAP_LIMIT)
    };
    Some(Position {
        x: coordinate(0)?,
        y: coordinate(4)?,
        z: coordinate(8)?,
    })
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct WeaponSlot {
    /// 0 unarmed, 1 melee, 2 handgun, 3 shotgun, 4 SMG, 5 rifle, 6 sniper, 7 heavy,
    /// 8 thrown, 9 special.
    #[cfg_attr(feature = "schemas", schemars(range(max = 9)))]
    pub slot: u8,
    /// eWeapon id: 0-20 base weapons, 21-44 episodic, 45 camera, 46 object.
    #[cfg_attr(feature = "schemas", schemars(range(max = 46)))]
    pub weapon: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,32}$")))]
    pub name: Option<String>,
    pub ammo: u16,
}

fn weapon_name(id: u32) -> Option<String> {
    match id {
        0..=20 => WEAPONS.get(id as usize).map(|name| (*name).to_owned()),
        21..=44 => Some(format!("episodic_{}", id - 20)),
        45 => Some("camera".to_owned()),
        46 => Some("object".to_owned()),
        _ => None,
    }
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Outfit {
    pub prop_index: u32,
    /// Drawable and texture variation per body component (11 components).
    #[cfg_attr(feature = "schemas", schemars(length(min = 11, max = 11)))]
    pub drawables: Vec<u8>,
    #[cfg_attr(feature = "schemas", schemars(length(min = 11, max = 11)))]
    pub textures: Vec<u8>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Player {
    /// Cash on hand, a signed 32-bit value in the save.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub money: i64,
    /// The HUD counter, which rolls toward `money`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub display_money: i64,
    /// 200 is full health (the HUD shows health above 100).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 200)))]
    pub health: f64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub armour: f64,
    #[cfg_attr(feature = "schemas", schemars(range(max = 200)))]
    pub max_health: u16,
    #[cfg_attr(feature = "schemas", schemars(range(max = 100)))]
    pub max_armour: u16,
    /// Wanted level cap the story allows so far (4 early on, 6 later).
    #[cfg_attr(feature = "schemas", schemars(range(max = 6)))]
    pub max_wanted_level: u32,
    /// Chaos points for that cap.
    pub max_chaos: u32,
    pub never_tired: bool,
    pub fast_reload: bool,
    pub fire_proof: bool,
    pub keep_weapons_after_busted: bool,
    pub free_health_care: bool,
    pub can_drive_by: bool,
    pub can_be_hassled_by_gangs: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<Position>,
    /// Absent when the value is not one of the 10 slots (no weapon selected).
    /// The parser sends 0-9 only; the schema keeps the earlier `u8` range so
    /// documents from Hydra builds before this check still pass.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = u8::MAX)))]
    pub current_weapon_slot: Option<u32>,
    /// Slots that hold a weapon or ammo.
    #[cfg_attr(feature = "schemas", schemars(length(max = 10)))]
    pub weapons: Vec<WeaponSlot>,
    pub outfit: Outfit,
}

pub fn player(body: &[u8]) -> Option<Player> {
    // PlayerInfo (192 bytes) follows the position and its own size dword.
    let info = body.get(0x10..0x10 + 0xC0)?;
    let float = |bytes: &[u8], at| f32_le(bytes, at).map(round1);
    let weapons = (0..WEAPON_SLOTS)
        .filter_map(|slot| {
            let weapon = u32_le(info, 0x5C + slot * 4)?;
            let ammo = u16_le(info, 0x84 + slot * 2)?;
            (weapon != 0 || ammo != 0).then(|| WeaponSlot {
                slot: slot as u8,
                weapon,
                name: weapon_name(weapon),
                ammo,
            })
        })
        .collect();
    Some(Player {
        money: i64::from(i32_le(info, 0x08)?),
        display_money: i64::from(i32_le(info, 0x10)?),
        health: float(info, 0x50)?,
        armour: float(info, 0x54)?,
        max_health: u16_le(info, 0x24)?,
        max_armour: u16_le(info, 0x26)?,
        max_wanted_level: u32_le(info, 0x30)?,
        max_chaos: u32_le(info, 0x34)?,
        never_tired: flag(info, 0x20),
        fast_reload: flag(info, 0x21),
        fire_proof: flag(info, 0x22),
        keep_weapons_after_busted: flag(info, 0x28),
        free_health_care: flag(info, 0x29),
        can_drive_by: flag(info, 0x2A),
        can_be_hassled_by_gangs: flag(info, 0x2B),
        position: position(body, 0),
        current_weapon_slot: Some(u32_le(info, 0x58)?)
            .filter(|&slot| (slot as usize) < WEAPON_SLOTS),
        weapons,
        outfit: Outfit {
            prop_index: u32_le(info, 0xA4)?,
            drawables: info.get(0xA8..0xB3)?.to_vec(),
            textures: info.get(0xB3..0xBE)?.to_vec(),
        },
    })
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct InstalledEpisode {
    pub id: u8,
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: String,
}

/// ExtraContent: the episode packs known to the game and which ones were active.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ExtraContent {
    /// Set bits of the active-episode mask (2 for The Lost and Damned).
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 64), inner(range(max = 63)))
    )]
    pub active_bits: Vec<u8>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub installed: Vec<InstalledEpisode>,
}

pub fn extra_content(body: &[u8]) -> Option<ExtraContent> {
    let mask = u64::from(u32_le(body, 0)?) | (u64::from(u32_le(body, 4)?) << 32);
    let installed = (0..EPISODES)
        .filter_map(|index| {
            let entry = body.get(8 + index * EPISODE_LEN..8 + (index + 1) * EPISODE_LEN)?;
            Some(InstalledEpisode {
                id: *entry.first()?,
                name: ascii_name(entry.get(1..)?)?,
            })
        })
        .collect();
    Some(ExtraContent {
        active_bits: (0..64u8).filter(|bit| mask >> bit & 1 == 1).collect(),
        installed,
    })
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StoredCar {
    #[cfg_attr(feature = "schemas", schemars(range(max = 19)))]
    pub index: u8,
    /// Index into the game's model table (depends on the loaded episode and mods).
    pub model_index: u16,
    /// The `vehicles.ide` model name, when the story's model order is known (IV, and TLAD
    /// for IV's vehicles plus two of its own).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,16}$")))]
    pub model: Option<&'static str>,
    /// Body colour 1, body colour 2 and the two specular colours, as `carcols.dat` ids.
    #[cfg_attr(feature = "schemas", schemars(length(min = 4, max = 4)))]
    pub colors: Vec<CarColor>,
    /// Livery (paint job) number; absent when the car has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 31)))]
    pub livery: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<Position>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CarColor {
    pub id: u8,
    /// Absent for ids past the table (modded colours).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^#[0-9a-f]{6}$")))]
    pub rgb: Option<String>,
    /// Rockstar's name for the colour in `carcols.dat`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 40)))]
    pub name: Option<&'static str>,
    /// The words the police scanner uses for it (`dark grey`, `bright red`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 40)))]
    pub scanner_name: Option<&'static str>,
}

impl CarColor {
    fn new(id: u8) -> Self {
        let known = car_colour(id);
        Self {
            id,
            rgb: known.map(|colour| {
                let [red, green, blue] = colour.rgb;
                format!("#{red:02x}{green:02x}{blue:02x}")
            }),
            name: known.and_then(|colour| colour.name),
            scanner_name: known.and_then(|colour| colour.scanner),
        }
    }
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Garages {
    #[cfg_attr(feature = "schemas", schemars(range(max = 40)))]
    pub garage_count: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 40)))]
    pub safehouse_garage_count: u32,
    pub free_resprays: bool,
    pub resprays_disabled: bool,
    /// Safehouse parking slots that hold a car (model set).
    #[cfg_attr(feature = "schemas", schemars(length(max = 20)))]
    pub stored_cars: Vec<StoredCar>,
}

pub fn garages(body: &[u8], episode: Episode) -> Option<Garages> {
    let stored_cars = (0..STORED_CARS)
        .filter_map(|index| {
            let car =
                body.get(0x0F + index * STORED_CAR_LEN..0x0F + (index + 1) * STORED_CAR_LEN)?;
            let model_index = u16_le(car, 0x10)?;
            if model_index == 0 {
                return None;
            }
            Some(StoredCar {
                index: index as u8,
                model_index,
                model: vehicle_name(episode, model_index),
                colors: car
                    .get(0x32..0x36)?
                    .iter()
                    .copied()
                    .map(CarColor::new)
                    .collect(),
                // -1 is no livery.
                livery: i32_le(car, 0x3C)
                    .and_then(|livery| u8::try_from(livery).ok())
                    .filter(|&livery| livery <= 31),
                position: position(car, 0),
            })
        })
        .collect();
    Some(Garages {
        garage_count: u32_le(body, 0)?,
        safehouse_garage_count: u32_le(body, 0x0B)?,
        free_resprays: flag(body, 0x05),
        resprays_disabled: flag(body, 0x06),
        stored_cars,
    })
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GameLogic {
    pub lose_money_when_wasted: bool,
    pub lose_weapons_when_busted: bool,
    /// Subtracted from cash for the $500,000 achievement check (0 on every save seen).
    pub achievement_money_offset: i64,
}

pub fn game_logic(body: &[u8]) -> Option<GameLogic> {
    Some(GameLogic {
        lose_money_when_wasted: flag(body, 0),
        lose_weapons_when_busted: flag(body, 1),
        achievement_money_offset: i64::from(i32_le(body, 2)?),
    })
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Town {
    #[cfg_attr(feature = "schemas", schemars(range(max = 3)))]
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<&'static str>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Safehouse {
    #[cfg_attr(feature = "schemas", schemars(range(max = 5)))]
    pub index: u8,
    /// The safehouse's interior id (`shitholerm`, `JersSaveApt`, `E1_Lost_grndsave`).
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[ -~]{1,32}$")))]
    pub name: String,
    pub town: Town,
    pub enabled: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Restarts {
    #[cfg_attr(feature = "schemas", schemars(range(max = 10)))]
    pub hospitals: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 20)))]
    pub police_stations: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 6)))]
    pub safehouses: Vec<Safehouse>,
}

pub fn restarts(body: &[u8]) -> Option<Restarts> {
    let count = u32_le(body, 0x2D8)?.min(SAFEHOUSES as u32) as usize;
    let safehouses = (0..count)
        .filter_map(|index| {
            let entry =
                body.get(0x2DC + index * SAFEHOUSE_LEN..0x2DC + (index + 1) * SAFEHOUSE_LEN)?;
            let town = u32_le(entry, 0x34)?;
            Some(Safehouse {
                index: index as u8,
                name: ascii_name(entry.get(0x14..0x34)?)?,
                town: Town {
                    id: town,
                    name: TOWNS.get(town as usize).copied(),
                },
                enabled: flag(entry, 0x38),
            })
        })
        .collect();
    Some(Restarts {
        hospitals: u32_le(body, 0)?,
        police_stations: u32_le(body, 0xF4)?,
        safehouses,
    })
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PickupType {
    #[serde(rename = "type")]
    pub kind: u8,
    #[cfg_attr(feature = "schemas", schemars(range(max = 650)))]
    pub count: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Pickups {
    /// World pickups (weapons, health, armour) still placed.
    #[cfg_attr(feature = "schemas", schemars(range(max = 650)))]
    pub active: u32,
    /// Active pickups per placement type byte. No public list names the types; 3 holds the
    /// pigeons and seagulls (see `birds`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub by_type: Vec<PickupType>,
    /// Every pigeon (IV) or seagull (TLAD) and whether it was shot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub birds: Option<Birds>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Birds {
    pub kind: Collectible,
    #[cfg_attr(feature = "schemas", schemars(range(min = 50, max = 200)))]
    pub total: u16,
    #[cfg_attr(feature = "schemas", schemars(range(max = 200)))]
    pub remaining: u16,
    #[cfg_attr(feature = "schemas", schemars(length(min = 50, max = 200)))]
    pub list: Vec<Bird>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Bird {
    /// 1 to the total, in the order the game creates them.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 200)))]
    pub id: u16,
    pub exterminated: bool,
    /// Where a remaining bird sits; a shot bird's pickup is gone.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<Position>,
}

/// A story's birds: placement type 3 pickups with this object id and a fixed run of pickup
/// ids. The ids and positions are the same in every corpus save of the story, and the
/// missing ones match the extermination stat on all of them.
struct BirdSet {
    kind: Collectible,
    object: u16,
    first_pickup: i32,
    total: u16,
}

const PIGEONS: BirdSet = BirdSet {
    kind: Collectible::Pigeons,
    object: 2268,
    first_pickup: 177,
    total: 200,
};
const TLAD_SEAGULLS: BirdSet = BirdSet {
    kind: Collectible::Seagulls,
    object: 431,
    first_pickup: 217,
    total: 50,
};
const BIRD_PICKUP_TYPE: u8 = 3;

pub fn pickups(body: &[u8], episode: Episode) -> Option<Pickups> {
    let birds = match episode {
        Episode::Iv => Some(PIGEONS),
        Episode::Tlad => Some(TLAD_SEAGULLS),
        // No TBoGT save in the corpus to find its seagulls' ids.
        Episode::Tbogt => None,
    };
    // Per bird: `None` when its pickup is gone, else its position if on the map.
    let mut seen: Vec<Option<Option<Position>>> = birds
        .as_ref()
        .map(|set| (0..set.total).map(|_| None).collect())
        .unwrap_or_default();
    let mut by_type: BTreeMap<u8, u32> = BTreeMap::new();
    for index in 0..PICKUPS {
        let Some(entry) = body.get(4 + index * PICKUP_LEN..4 + (index + 1) * PICKUP_LEN) else {
            break;
        };
        let (Some(id), Some(&kind)) = (i32_le(entry, 0), entry.get(0x48)) else {
            continue;
        };
        if id == -1 {
            continue;
        }
        *by_type.entry(kind).or_default() += 1;
        if let Some(set) = birds.as_ref()
            && kind == BIRD_PICKUP_TYPE
            && u16_le(entry, 0x44) == Some(set.object)
            && let Some(slot) = id
                .checked_sub(set.first_pickup)
                .and_then(|at| usize::try_from(at).ok())
                .and_then(|at| seen.get_mut(at))
        {
            *slot = Some(position(entry, 0x20));
        }
    }
    let birds = birds.map(|set| {
        let list: Vec<Bird> = seen
            .into_iter()
            .enumerate()
            .map(|(at, present)| Bird {
                id: at as u16 + 1,
                exterminated: present.is_none(),
                position: present.flatten(),
            })
            .collect();
        Birds {
            kind: set.kind,
            total: set.total,
            remaining: list.iter().filter(|bird| !bird.exterminated).count() as u16,
            list,
        }
    });
    Some(Pickups {
        active: by_type.values().sum(),
        by_type: by_type
            .into_iter()
            .map(|(kind, count)| PickupType { kind, count })
            .collect(),
        birds,
    })
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StuntJumps {
    pub enabled: bool,
    /// Jumps defined (50 in IV).
    #[cfg_attr(feature = "schemas", schemars(range(max = 64)))]
    pub total: u32,
    /// The block's completed counter.
    #[cfg_attr(feature = "schemas", schemars(range(max = 50)))]
    pub completed: u32,
    /// Jumps with the found flag set.
    #[cfg_attr(feature = "schemas", schemars(range(max = 50)))]
    pub found: u32,
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 50), inner(range(max = 63)))
    )]
    pub completed_ids: Vec<u8>,
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 50), inner(range(max = 63)))
    )]
    pub found_ids: Vec<u8>,
    /// Sum of the cash rewards of completed jumps.
    pub rewards_earned: i64,
}

pub fn stunt_jumps(body: &[u8]) -> Option<StuntJumps> {
    let total = u32_le(body, 5)?;
    let (mut completed_ids, mut found_ids, mut rewards_earned) = (Vec::new(), Vec::new(), 0i64);
    for index in 0..(total as usize).min(STUNT_JUMPS) {
        let Some(jump) =
            body.get(0x0D + index * STUNT_JUMP_LEN..0x0D + (index + 1) * STUNT_JUMP_LEN)
        else {
            break;
        };
        if flag(jump, 0x58) {
            completed_ids.push(index as u8);
            rewards_earned += i64::from(i32_le(jump, 0x54)?);
        }
        if flag(jump, 0x59) {
            found_ids.push(index as u8);
        }
    }
    Some(StuntJumps {
        enabled: flag(body, 0),
        total,
        completed: u32_le(body, 1)?,
        found: found_ids.len() as u32,
        completed_ids,
        found_ids,
        rewards_earned,
    })
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Radio {
    /// The GTAMods "Lazlow locked" flag; what it gates in game is unconfirmed.
    pub lazlow_station_locked: bool,
    pub taxi_garage_radio_on: bool,
    /// Stations the Radio block holds history for (20 before the Complete Edition, 23 after).
    #[cfg_attr(feature = "schemas", schemars(range(max = 64)))]
    pub station_count: u32,
}

pub fn radio(block_size: u32, body: &[u8]) -> Option<Radio> {
    const STATION_LEN: u32 = 144;
    // Body: three flags, the news/weather/advert histories (3 x 41 bytes plus 256 story
    // flags), then one 144-byte history per station.
    let fixed = 9 + 3 + 3 * 41 + 256;
    Some(Radio {
        lazlow_station_locked: flag(body, 0),
        taxi_garage_radio_on: flag(body, 2),
        station_count: block_size.checked_sub(fixed)? / STATION_LEN,
    })
}

pub fn car_generators_enabled(body: &[u8]) -> u32 {
    (0..CAR_GENERATORS)
        .filter(|index| body.get(index * CAR_GENERATOR_LEN + 0x2B) == Some(&CAR_GENERATOR_ON))
        .count() as u32
}

pub fn ipl_loaded(body: &[u8]) -> u32 {
    // The count says 500 but the block stores 499 flags, so stop at the block's end.
    let count = u32_le(body, 0).unwrap_or(0).min(IPL_SLOTS as u32) as usize;
    body.get(4..).map_or(0, |flags| {
        flags.iter().take(count).filter(|&&on| on != 0).count() as u32
    })
}

pub fn script_global_count(body: &[u8]) -> Option<u32> {
    u32_le(body, SCRIPT_GLOBALS_AT)
}

pub fn first_word(body: &[u8], at: usize) -> u32 {
    u32_le(body, at).unwrap_or(0)
}
