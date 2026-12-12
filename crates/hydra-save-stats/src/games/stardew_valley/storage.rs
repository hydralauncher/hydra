//! Everything the farm stores: placed chests (and the Mini-Fridge, Big
//! Chests, Mini-Shipping Bin and other `Chest` objects), the house fridges,
//! auto-grabbers, Junimo Hut and Mill containers, the shipping bin and the
//! 1.6 global inventories (Junimo Chests).

use serde::Serialize;

use super::farmer::{ItemStack, read_items};
use super::read::{El, dict, num, own_text, text};

const MAX_CONTAINERS: usize = 4096;
const MAX_LOCATIONS: usize = 4096;

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Storage {
    /// Every container in file order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub containers: Vec<Container>,
    /// Item stacks over all containers.
    #[cfg_attr(feature = "schemas", schemars(range(max = 4_194_304)))]
    pub item_stacks: u32,
    /// Items over all containers (stack sizes summed).
    #[cfg_attr(feature = "schemas", schemars(range(max = 9_007_199_254_740_991u64)))]
    pub item_total: u64,
    /// Items in the shipping bin, sold overnight (root `shippingBin`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub shipping_bin: Vec<ItemStack>,
    /// Inventories shared by id (1.6 `globalInventories`, such as the
    /// Junimo Chests).
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub global_inventories: Vec<GlobalInventory>,
}

/// A position on a location's tile grid.
#[derive(Debug, Clone, Copy, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Tile {
    #[cfg_attr(feature = "schemas", schemars(range(min = -100_000, max = 100_000)))]
    pub x: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = -100_000, max = 100_000)))]
    pub y: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Container {
    /// The location's `name` (`Farm`, `FarmHouse`, `Cellar`, ...); for a
    /// building interior, the location the building stands on.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub location: String,
    /// `buildingType` when the container is inside or part of a building.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub building: Option<String>,
    /// The building's top-left tile on its location.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub building_tile: Option<Tile>,
    /// The container's tile (inside the building for interiors).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tile: Option<Tile>,
    /// `chest` (a placed `Chest` object), `fridge` (the house fridge),
    /// `machine_output` (an auto-grabber's store), `junimo_hut`,
    /// `mill_input`, `mill_output` or `building_chest` (1.6 `buildingChests`).
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["chest", "fridge", "machine_output", "junimo_hut", "mill_input", "mill_output", "building_chest"])))]
    pub kind: &'static str,
    /// The object's name: `Chest`, `Stone Chest`, `Mini-Fridge`,
    /// `Mini-Shipping Bin`, `Auto-Grabber`, ...
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub name: Option<String>,
    /// Big craftable id (`130` chest, `232` stone chest, `216` Mini-Fridge,
    /// `248` Mini-Shipping Bin, `BigChest`, ...).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub item_id: Option<String>,
    /// `specialChestType` other than `None` (`BigChest`, `MiniShippingBin`,
    /// `JunimoChest`, `Enricher`, `AutoLoader`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub special_type: Option<String>,
    /// `globalInventoryId`: the contents live in `globalInventories`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub global_inventory: Option<String>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub items: Vec<ItemStack>,
    /// Stack sizes summed (1024 slots of at most 2^31 - 1).
    #[cfg_attr(feature = "schemas", schemars(range(max = 2_199_023_254_528u64)))]
    pub item_total: u64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GlobalInventory {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub id: String,
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub items: Vec<ItemStack>,
}

/// A `Vector2` (`X`, `Y`, written as numbers that may carry decimals).
pub fn tile_of(vector: El<'_, '_>) -> Option<Tile> {
    let coordinate = |name: &str| {
        num::<f64>(vector, name)
            .filter(|v| v.is_finite() && v.abs() <= 100_000.0)
            .map(|v| v.round() as i64)
    };
    Some(Tile {
        x: coordinate("X")?,
        y: coordinate("Y")?,
    })
}

/// A building's `tileX` / `tileY`.
pub fn building_tile(building: El<'_, '_>) -> Option<Tile> {
    let coordinate = |name: &str| num::<i64>(building, name).filter(|v| v.abs() <= 100_000);
    Some(Tile {
        x: coordinate("tileX")?,
        y: coordinate("tileY")?,
    })
}

/// One location to scan: a top-level location or a building interior.
#[derive(Clone)]
pub struct Place<'d, 'a> {
    pub el: El<'d, 'a>,
    pub location: String,
    pub building: Option<String>,
    pub building_tile: Option<Tile>,
}

/// The top-level locations and every building interior on them.
pub fn places<'d, 'a>(locations: &[El<'d, 'a>]) -> Vec<Place<'d, 'a>> {
    let mut out = Vec::new();
    for loc in locations.iter().take(MAX_LOCATIONS) {
        let location = text(*loc, "name")
            .or_else(|| loc.xsi_type().map(|t| t.into_owned()))
            .unwrap_or_else(|| "unknown".to_owned());
        out.push(Place {
            el: *loc,
            location: location.clone(),
            building: None,
            building_tile: None,
        });
        for building in buildings(*loc) {
            if let Some(indoors) = building.child("indoors").filter(|i| !i.is_nil()) {
                if out.len() >= MAX_LOCATIONS {
                    return out;
                }
                out.push(Place {
                    el: indoors,
                    location: location.clone(),
                    building: text(building, "buildingType"),
                    building_tile: building_tile(building),
                });
            }
        }
    }
    out
}

pub fn buildings<'d, 'a>(location: El<'d, 'a>) -> impl Iterator<Item = El<'d, 'a>> + use<'d, 'a> {
    location
        .child("buildings")
        .into_iter()
        .flat_map(|b| b.children_named("Building"))
        .take(MAX_LOCATIONS)
}

/// The placed objects of a location: tile and `Object` element.
pub fn objects<'d, 'a>(
    location: El<'d, 'a>,
) -> impl Iterator<Item = (Option<Tile>, El<'d, 'a>)> + use<'d, 'a> {
    dict(location.child("objects")).map(|(key, value)| (tile_of(key), value))
}

fn is_chest(el: El<'_, '_>) -> bool {
    el.xsi_type().is_some_and(|t| t == "Chest")
}

pub fn read(root: El<'_, '_>, locations: &[El<'_, '_>]) -> Storage {
    let mut containers: Vec<Container> = Vec::new();
    let mut push = |container: Container| {
        if containers.len() < MAX_CONTAINERS {
            containers.push(container);
        }
    };
    for place in places(locations) {
        let make = |chest: El<'_, '_>, kind: &'static str, tile: Option<Tile>| {
            container(chest, kind, tile, &place.location, &place)
        };
        if let Some(fridge) = place.el.child("fridge").filter(|f| !f.is_nil()) {
            push(make(fridge, "fridge", None));
        }
        for (tile, object) in objects(place.el) {
            if is_chest(object) {
                push(make(object, "chest", tile));
            } else if let Some(held) = object.child("heldObject").filter(|h| is_chest(*h)) {
                let mut output = make(held, "machine_output", tile);
                output.name = text(object, "name").or(output.name);
                output.item_id = text(object, "itemId").or(output.item_id);
                push(output);
            }
        }
        // Containers that belong to a building rather than its interior.
        if place.building.is_none() {
            for building in buildings(place.el) {
                let at = Place {
                    el: building,
                    location: place.location.clone(),
                    building: text(building, "buildingType"),
                    building_tile: building_tile(building),
                };
                let fields: &[(&str, &'static str)] = match building.xsi_type().as_deref() {
                    Some("JunimoHut") => &[("output", "junimo_hut")],
                    Some("Mill") => &[("input", "mill_input"), ("output", "mill_output")],
                    _ => &[],
                };
                for (field, kind) in fields {
                    if let Some(chest) = building.child(field).filter(|c| !c.is_nil()) {
                        push(container(chest, kind, None, &at.location, &at));
                    }
                }
                for chest in building
                    .child("buildingChests")
                    .into_iter()
                    .flat_map(|list| list.children())
                    .take(64)
                {
                    push(container(chest, "building_chest", None, &at.location, &at));
                }
            }
        }
    }

    let global_inventories = dict(root.child("globalInventories"))
        .take(256)
        .filter_map(|(key, value)| {
            Some(GlobalInventory {
                id: own_text(key)?,
                items: read_items(Some(value)),
            })
        })
        .collect();

    Storage {
        item_stacks: containers
            .iter()
            .map(|c| c.items.len() as u32)
            .fold(0u32, u32::saturating_add),
        item_total: containers.iter().map(|c| c.item_total).sum(),
        containers,
        shipping_bin: read_items(root.child("shippingBin")),
        global_inventories,
    }
}

fn container(
    chest: El<'_, '_>,
    kind: &'static str,
    tile: Option<Tile>,
    location: &str,
    place: &Place<'_, '_>,
) -> Container {
    let items = read_items(chest.child("items"));
    Container {
        location: location.to_owned(),
        building: place.building.clone(),
        building_tile: place.building_tile,
        tile,
        kind,
        name: text(chest, "name"),
        item_id: text(chest, "itemId").filter(|id| id != "-1"),
        special_type: text(chest, "specialChestType").filter(|t| t != "None"),
        global_inventory: chest
            .child("globalInventoryId")
            .and_then(|g| text(g, "string").or_else(|| own_text(g))),
        item_total: items
            .iter()
            .map(|item| u64::try_from(item.stack.unwrap_or(1).max(0)).unwrap_or(0))
            .sum(),
        items,
    }
}
