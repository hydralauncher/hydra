//! Vehicles the player keeps, with their look and upgrades:
//!
//! - Safehouse garages, from the engine's `CSaveGarages` (`SafeHouses[]` of
//!   `CSavedVehiclesInSafeHouse`, each car a `CSavedVehicle` with its `variation`: six paint
//!   numbers, tyre smoke and neon colours, window tint, wheel type, mod kit, and a map of
//!   `vmt_<part>` to the fitted option, 255 for stock).
//! - Each character's script-kept vehicles (`PP_INFO_STRUCT/STORED_VEH_DATA`): the personal
//!   car and bike, and the last car parked in the garage and at the mod shop.
//! - Vehicles bought for properties (hangar, helipad, marina, garage) in
//!   `VEHICLE_GEN_SAVED_DATA_STRUCT/DYANMIC_DATA` (the scripts' spelling).
//!
//! Script vehicles store mods as `VEH_MOD_ID<n>`, part n in the game's mod-type order: 0 is
//! stock and n is option n - 1, on/off parts (17-22) use 1 for fitted. Every one of the 854
//! corpus property records holds 0 or more there (never -1), and where a script copy and a
//! garage car are the same car the values agree that way. The engine garage instead stores
//! each part's index in the car's mod kit list (255 stock), so the option is the index minus
//! the part's first index for that model (`MOD_STARTS`); rims use the design number as is.
//!
//! Sources (facts only, no code copied): nikankad/GtaVEditor (Apache-2.0) `Garages.cs`,
//! `VehicleLook.cs` and `Data/VehicleData.txt` for the layouts and kit indexes;
//! alexguirre/rage-parser-dumps (MIT) for the engine member names. Model and paint names are
//! in `vehicle_names.rs`.

use serde::Serialize;

use super::pso::{Node, Pso};
use super::tables::{GARAGES, VEHICLE_PARTS, WHEEL_TYPES, WINDOW_TINTS};
use super::vehicle_names::{CLASSES, PAINTS, mod_starts, vehicles};
use crate::formats::rage::{joaat, joaat_lower};

const MAX_GARAGES: usize = 64;
const MAX_GARAGE_VEHICLES: usize = 16;
/// Property vehicle generators (23 in every corpus save).
const MAX_PROPERTY_VEHICLES: usize = 64;
/// Script mod lists hold 49 parts.
const MAX_MOD_PARTS: usize = 64;
/// Script vehicles have 12 extras.
const MAX_EXTRAS: usize = 16;
/// Engine mod maps mark a stock part with this.
const STOCK: u8 = 255;
/// On/off mod parts (nitrous, turbo, subwoofer, tyre smoke, hydraulics, xenon lights).
const TOGGLES: std::ops::RangeInclusive<usize> = 17..=22;
/// Front and rear rims: the engine stores the design number itself.
const WHEEL_PARTS: [usize; 2] = [23, 24];

fn h(name: &str) -> u32 {
    joaat(name)
}

fn round(value: f64, scale: f64) -> f64 {
    (value * scale).round() / scale
}

/// In-game name and class of a vehicle model hash.
pub fn model_name(hash: u32) -> Option<(&'static str, &'static str)> {
    let table = vehicles();
    let index = table.binary_search_by_key(&hash, |row| row.0).ok()?;
    let (_, name, class) = table.get(index)?;
    Some((*name, CLASSES.get(usize::from(*class))?))
}

/// Name of a paint number.
pub fn paint_name(index: u32) -> Option<&'static str> {
    PAINTS.get(index as usize).copied()
}

fn paint(index: Option<i64>) -> Option<u32> {
    u32::try_from(index?).ok().filter(|index| *index <= 255)
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct VehicleMod {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{2,16}$")))]
    pub part: String,
    /// Option fitted, 0 for the first one after stock; missing for on/off parts (fitted).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub option: Option<u32>,
    /// Garage cars whose kit layout is unknown: the index in the car's mod kit list.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 254)))]
    pub kit_index: Option<u32>,
}

/// First kit index of a mod part's options for a model.
fn mod_start(model: u32, part: usize) -> Option<u32> {
    let key = (model, u8::try_from(part).ok()?);
    let table = mod_starts();
    let index = table
        .binary_search_by(|(m, p, _)| (*m, *p).cmp(&key))
        .ok()?;
    table.get(index).map(|(.., start)| u32::from(*start))
}

/// A garage car's mod from its kit index.
fn engine_mod(model: u32, part: usize, index: u8) -> Option<VehicleMod> {
    let name = (*VEHICLE_PARTS.get(part)?).to_owned();
    let index = u32::from(index);
    let option = if TOGGLES.contains(&part) {
        None
    } else if WHEEL_PARTS.contains(&part) {
        Some(index)
    } else {
        match mod_start(model, part).and_then(|start| index.checked_sub(start)) {
            Some(option) => Some(option),
            None => {
                return Some(VehicleMod {
                    part: name,
                    option: None,
                    kit_index: Some(index),
                });
            }
        }
    };
    Some(VehicleMod {
        part: name,
        option,
        kit_index: None,
    })
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Vehicle {
    /// Where it is kept: `garage` (safehouse), `personal_car`, `personal_bike`,
    /// `last_garaged`, `last_modded` (script copies kept per character) or `property`.
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z_]{3,16}$")))]
    pub kind: String,
    /// Safehouse garage id (`michael_house`...), for garage cars.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z_]{3,24}$")))]
    pub garage: Option<String>,
    /// `NameHashOfGarage` as saved, for garage cars.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub garage_hash: Option<u32>,
    /// The character the garage or record belongs to.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^(michael|franklin|trevor)$"))
    )]
    pub owner: Option<String>,
    /// Vehicle generator number, for property vehicles.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 63)))]
    pub index: Option<u32>,
    /// Model hash (joaat of the lower-case model id), named in `catalog.vehicles`.
    pub model: u32,
    /// Number plate text as the player set it (up to 8 characters).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 8)))]
    pub plate: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub plate_style: Option<i64>,
    /// Paint numbers, named in `catalog.paints`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub primary_colour: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub secondary_colour: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub pearl_colour: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub wheel_colour: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub interior_colour: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub dashboard_colour: Option<u32>,
    /// Tyre smoke colour, RGB.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(length(min = 3, max = 3), inner(range(min = 0, max = 255)))
    )]
    pub tyre_smoke: Option<Vec<u32>>,
    /// Neon colour, RGB.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(length(min = 3, max = 3), inner(range(min = 0, max = 255)))
    )]
    pub neon: Option<Vec<u32>>,
    /// Neon tubes fitted: bits 0-3 left, right, front, back (garage cars).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub neon_sides: Option<u32>,
    /// `factory`, `none`, `pure_black`, `dark_smoke`, `light_smoke`, `stock`, `limo`,
    /// `green`, or `tint_<n>` for another number.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{3,16}$")))]
    pub window_tint: Option<String>,
    /// Rim type (`sport`, `muscle`...), or `type_<n>` for another number.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{3,16}$")))]
    pub wheel_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 255)))]
    pub livery: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 255)))]
    pub roof_livery: Option<i64>,
    /// The model's mod kit (65,535 for none).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65535)))]
    pub mod_kit: Option<i64>,
    /// Fitted (non-stock) mods.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub mods: Vec<VehicleMod>,
    /// Script copies: extras switched on (numbers 1-12).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 16), inner(range(min = 1, max = 16)))
    )]
    pub extras: Vec<u32>,
    /// Garage cars: extras switched off (`nDisableExtras` bits 1-12).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 16), inner(range(min = 1, max = 16)))
    )]
    pub disabled_extras: Vec<u32>,
    /// Bulletproof tyres (garage cars: the tyres can't burst).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bulletproof_tyres: Option<bool>,
    /// Body health 0-1,000 (script copies).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -4000, max = 10000)))]
    pub health: Option<f64>,
}

/// Window tint name; script copies use -1 for the factory glass, the engine 255.
fn window_tint(tint: Option<i64>) -> Option<String> {
    let tint = tint?;
    Some(match tint {
        ..=-1 | 255 => "factory".to_owned(),
        _ => usize::try_from(tint)
            .ok()
            .and_then(|tint| WINDOW_TINTS.get(tint))
            .map_or_else(
                || format!("tint_{}", tint.clamp(0, 9999)),
                |name| (*name).to_owned(),
            ),
    })
}

/// Rim type name; a negative number (none set) is left out.
fn wheel_type(kind: Option<i64>) -> Option<String> {
    let kind = usize::try_from(kind?).ok()?;
    Some(WHEEL_TYPES.get(kind).map_or_else(
        || format!("type_{}", kind.min(9999)),
        |name| (*name).to_owned(),
    ))
}

fn rgb(node: &Node<'_, '_>, names: [&str; 3]) -> Option<Vec<u32>> {
    names
        .iter()
        .map(|name| {
            node.int(h(name))
                .and_then(|value| u32::try_from(value).ok())
        })
        .map(|value| value.filter(|value| *value <= 255))
        .collect()
}

fn plate(text: Option<String>) -> Option<String> {
    text.map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty() && text.len() <= 8)
}

/// Cars parked in the safehouse garages (empty spaces left out).
pub fn garages(pso: &Pso<'_>) -> Vec<Vehicle> {
    let Some(garages) = pso
        .first(h("CSaveGarages"))
        .and_then(|node| node.array(h("SafeHouses")))
    else {
        return Vec::new();
    };
    let parts: Vec<u32> = VEHICLE_PARTS
        .iter()
        .map(|part| joaat_lower(&format!("vmt_{part}")))
        .collect();
    let mut out = Vec::new();
    for garage in garages.nodes().take(MAX_GARAGES) {
        let id = garage.int(h("NameHashOfGarage")).unwrap_or(0) as u32;
        let known = GARAGES.iter().find(|(hash, ..)| *hash == id);
        let Some(cars) = garage.array(h("VehiclesSavedInThisSafeHouse")) else {
            continue;
        };
        for car in cars.nodes().take(MAX_GARAGE_VEHICLES) {
            let model = car.int(h("ModelHashKey")).unwrap_or(0) as u32;
            if model == 0 {
                continue;
            }
            let look = car.child(h("variation"));
            let byte = |name: &str| look.as_ref().and_then(|look| look.int(h(name)));
            let mods = look
                .as_ref()
                .map(|look| {
                    let mut mods: Vec<(usize, u8)> = look
                        .byte_map(h("mods"))
                        .into_iter()
                        .filter(|(_, value)| *value != STOCK)
                        .filter_map(|(key, value)| {
                            Some((parts.iter().position(|part| *part == key)?, value))
                        })
                        .collect();
                    mods.sort_unstable();
                    mods.into_iter()
                        .filter_map(|(part, index)| engine_mod(model, part, index))
                        .collect()
                })
                .unwrap_or_default();
            let text = car
                .array(h("LicencePlateText"))
                .and_then(|array| array.bytes())
                .map(|bytes| {
                    bytes
                        .iter()
                        .take_while(|byte| **byte != 0)
                        .filter(|byte| byte.is_ascii_alphanumeric() || **byte == b' ')
                        .map(|byte| char::from(*byte))
                        .collect::<String>()
                });
            let extras_off = car.int(h("nDisableExtras")).unwrap_or(0) as u32;
            let vehicle = Vehicle {
                kind: "garage".to_owned(),
                garage: known.map(|(_, name, _)| (*name).to_owned()),
                garage_hash: Some(id),
                owner: known.map(|(.., owner)| (*owner).to_owned()),
                model,
                plate: plate(text),
                plate_style: car.int(h("LicensePlateTexIndex")),
                primary_colour: paint(byte("color1")),
                secondary_colour: paint(byte("color2")),
                pearl_colour: paint(byte("color3")),
                wheel_colour: paint(byte("color4")),
                interior_colour: paint(byte("color5")),
                dashboard_colour: paint(byte("color6")),
                tyre_smoke: look
                    .as_ref()
                    .and_then(|look| rgb(look, ["smokeColR", "smokeColG", "smokeColB"])),
                neon: look
                    .as_ref()
                    .and_then(|look| rgb(look, ["neonColR", "neonColG", "neonColB"])),
                neon_sides: byte("neonFlags").and_then(|flags| u32::try_from(flags).ok()),
                window_tint: window_tint(byte("windowTint")),
                wheel_type: wheel_type(byte("wheelType")),
                livery: car.int(h("LiveryId")).map(|value| value.clamp(-1, 255)),
                roof_livery: car.int(h("Livery2Id")).map(|value| value.clamp(-1, 255)),
                mod_kit: byte("kitID_U16"),
                mods,
                disabled_extras: (1..=12)
                    .filter(|extra| extras_off >> extra & 1 == 1)
                    .collect(),
                bulletproof_tyres: car.int(h("bTyresDontBurst")).map(|value| value != 0),
                ..Vehicle::default()
            };
            out.push(vehicle);
        }
    }
    out
}

/// A script-kept vehicle record (`STORED_*_DATA` entries and `DYANMIC_DATA` entries share
/// most member names; the model is `model` in one and `eModel` in the other).
fn script_vehicle(node: &Node<'_, '_>, kind: &str) -> Option<Vehicle> {
    let model = node
        .int(h("model"))
        .or_else(|| node.int(h("eModel")))
        .unwrap_or(0) as u32;
    if model == 0 {
        return None;
    }
    let mods = node
        .child(h("VEH_MOD_ID"))
        .map(|list| {
            list.scalars()
                .iter()
                .take(MAX_MOD_PARTS)
                .enumerate()
                .filter_map(|(part, value)| {
                    let value = u32::try_from(value.as_int()?)
                        .ok()
                        .filter(|value| *value > 0)?;
                    Some(VehicleMod {
                        part: (*VEHICLE_PARTS.get(part)?).to_owned(),
                        option: (!TOGGLES.contains(&part)).then(|| (value - 1).min(255)),
                        kit_index: None,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let extras = node
        .child(h("EXTRAS"))
        .map(|list| {
            list.scalars()
                .iter()
                .take(MAX_EXTRAS)
                .enumerate()
                .filter(|(_, value)| value.as_int().is_some_and(|on| on != 0))
                .map(|(extra, _)| extra as u32 + 1)
                .collect()
        })
        .unwrap_or_default();
    Some(Vehicle {
        kind: kind.to_owned(),
        model,
        plate: plate(
            node.text(h("tlNumberPlate"), 16)
                .or_else(|| node.text(h("tlPlateText"), 16)),
        ),
        plate_style: node
            .int(h("iPlateBack"))
            .or_else(|| node.int(h("iPlateIndex")))
            .filter(|style| (0..=255).contains(style)),
        primary_colour: paint(node.int(h("iColour1"))),
        secondary_colour: paint(node.int(h("iColour2"))),
        pearl_colour: paint(node.int(h("iColourExtra1"))),
        wheel_colour: paint(node.int(h("iColourExtra2"))),
        tyre_smoke: rgb(node, ["iTyreR", "iTyreG", "iTyreB"]),
        neon: rgb(node, ["iNeonR", "iNeonG", "iNeonB"]),
        window_tint: window_tint(node.int(h("iWindowTintColour"))),
        wheel_type: wheel_type(node.int(h("iWheelType"))),
        livery: node.int(h("iLivery")).map(|value| value.clamp(-1, 255)),
        mods,
        extras,
        bulletproof_tyres: node.int(h("bTyresCanBurst")).map(|value| value == 0),
        // Saved as a whole number in current builds despite the `f` prefix.
        health: node
            .value(h("fHealth"))
            .and_then(|value| value.as_float().or_else(|| Some(value.as_int()? as f64)))
            .map(|value| round(value.clamp(-4000.0, 10_000.0), 10.0)),
        ..Vehicle::default()
    })
}

/// One character's script-kept vehicles: personal car and bike, last garaged, last modded.
pub fn personal(globals: &Node<'_, '_>, character: usize, owner: &str) -> Vec<Vehicle> {
    let Some(stored) = globals.path(&[h("PP_INFO_STRUCT"), h("STORED_VEH_DATA")]) else {
        return Vec::new();
    };
    [
        ("STORED_CAR_DATA", "personal_car"),
        ("STORED_BIK_DATA", "personal_bike"),
        ("STORED_GAR_DATA", "last_garaged"),
        ("STORED_MOD_DATA", "last_modded"),
    ]
    .iter()
    .filter_map(|(name, kind)| {
        let (_, record) = stored
            .child(h(name))?
            .structs()
            .into_iter()
            .nth(character)?;
        let mut vehicle = script_vehicle(&record, kind)?;
        vehicle.owner = Some(owner.to_owned());
        Some(vehicle)
    })
    .collect()
}

/// Vehicles bought for properties: hangar, helipad, marina and garage spaces.
pub fn property(globals: &Node<'_, '_>) -> Vec<Vehicle> {
    let Some(list) = globals.path(&[h("VEHICLE_GEN_SAVED_DATA_STRUCT"), h("DYANMIC_DATA")]) else {
        return Vec::new();
    };
    list.structs()
        .iter()
        .take(MAX_PROPERTY_VEHICLES)
        .enumerate()
        .filter_map(|(index, (_, record))| {
            let mut vehicle = script_vehicle(record, "property")?;
            vehicle.index = Some(index as u32);
            Some(vehicle)
        })
        .collect()
}
