//! Names for the ids the slots use, once per document: vehicle models, paints, clothing
//! items and weapons. Slots carry only the ids, so a document with many slots does not repeat
//! the same names in every one. Only ids some slot uses are listed.

use std::collections::BTreeSet;

use serde::Serialize;

use super::loadout::{clothing_name, clothing_slot_name, weapon_display_name};
use super::vehicles::{Vehicle, model_name, paint_name};
use super::{CHARACTER_IDS, Slot};

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct VehicleName {
    pub model: u32,
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 48)))]
    pub name: String,
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 32)))]
    pub class: String,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PaintName {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub index: u32,
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 48)))]
    pub name: String,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ClothingName {
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^(michael|franklin|trevor)$"))
    )]
    pub character: String,
    /// Ped component (`torso`...) or `prop`.
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{3,24}$")))]
    pub slot: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2047)))]
    pub item: u32,
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: String,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct WeaponName {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{2,32}$")))]
    pub id: String,
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 32)))]
    pub name: String,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub vehicles: Vec<VehicleName>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub paints: Vec<PaintName>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 2048)))]
    pub clothing: Vec<ClothingName>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub weapons: Vec<WeaponName>,
}

#[derive(Default)]
struct Used {
    vehicles: BTreeSet<u32>,
    paints: BTreeSet<u32>,
    clothing: BTreeSet<(usize, u8, u32)>,
    weapons: BTreeSet<String>,
}

impl Used {
    fn vehicle(&mut self, vehicle: &Vehicle) {
        self.vehicles.insert(vehicle.model);
        let paints = [
            vehicle.primary_colour,
            vehicle.secondary_colour,
            vehicle.pearl_colour,
            vehicle.wheel_colour,
            vehicle.interior_colour,
            vehicle.dashboard_colour,
        ];
        self.paints.extend(paints.into_iter().flatten());
    }
}

pub fn build(slots: &[Slot]) -> Catalog {
    let mut used = Used::default();
    for slot in slots {
        slot.garage_vehicles
            .iter()
            .chain(&slot.property_vehicles)
            .for_each(|vehicle| used.vehicle(vehicle));
        used.vehicles
            .extend(slot.vehicle_records.iter().map(|record| record.model));
        for character in &slot.characters {
            let Some(index) = CHARACTER_IDS.iter().position(|id| *id == character.id) else {
                continue;
            };
            character
                .personal_vehicles
                .iter()
                .for_each(|vehicle| used.vehicle(vehicle));
            if let Some(model) = character
                .vehicles
                .as_ref()
                .and_then(|stats| stats.fastest_car_model)
            {
                used.vehicles.insert(model);
            }
            for group in &character.wardrobe {
                for item in &group.items {
                    used.clothing.insert((index, group.clothing_slot, *item));
                }
            }
            for worn in &character.outfit {
                if let Some(item) = worn.item {
                    used.clothing.insert((index, worn.clothing_slot, item));
                }
            }
            for (slot, item) in [(2, character.hair_item), (1, character.beard_item)] {
                if let Some(item) = item.and_then(|item| u32::try_from(item).ok()) {
                    used.clothing.insert((index, slot, item));
                }
            }
            used.weapons.extend(
                character
                    .loadout
                    .iter()
                    .filter_map(|weapon| weapon.id.clone())
                    .chain(character.weapon_wheel.iter().cloned())
                    .chain(character.gun_shop_unlocks.iter().cloned()),
            );
        }
    }
    Catalog {
        vehicles: used
            .vehicles
            .into_iter()
            .filter_map(|model| {
                let (name, class) = model_name(model)?;
                Some(VehicleName {
                    model,
                    name: name.to_owned(),
                    class: class.to_owned(),
                })
            })
            .collect(),
        paints: used
            .paints
            .into_iter()
            .filter_map(|index| {
                Some(PaintName {
                    index,
                    name: paint_name(index)?.to_owned(),
                })
            })
            .collect(),
        clothing: used
            .clothing
            .into_iter()
            .filter_map(|(character, slot, item)| {
                Some(ClothingName {
                    character: (*CHARACTER_IDS.get(character)?).to_owned(),
                    slot: clothing_slot_name(slot).to_owned(),
                    item,
                    name: clothing_name(character, slot, item)?.to_owned(),
                })
            })
            .collect(),
        weapons: used
            .weapons
            .into_iter()
            .filter_map(|id| {
                let name = weapon_display_name(&id)?.to_owned();
                Some(WeaponName { id, name })
            })
            .collect(),
    }
}
