//! What the farm grows and makes: crops (hoed dirt and garden pots), giant
//! crops, fruit trees, wild trees, fish ponds and placed machines with what
//! they hold. Crops, trees and machines are grouped per location because big
//! farms hold thousands of them; fruit trees and fish ponds are listed one by
//! one.
//!
//! Sources (facts only): the base-game tree types and the fruit tree
//! saplings, their 1.5 `treeType` index and their fruit come from the
//! Stardew Valley wiki (Trees, Fruit Trees, Modding:Fruit trees). Item names
//! come from the stardew-checkup table in `items.rs` (MIT).

use std::collections::BTreeMap;

use serde::Serialize;

use super::farmer::{ItemStack, item_stack};
use super::read::{El, dict, flag, num, numbers, object_name, own_flag, own_num, own_text, text};
use super::storage::{Place, Tile, building_tile, buildings, objects, places, tile_of};

const MAX_GROUPS: usize = 4096;
const MAX_LISTED: usize = 4096;
const MAX_PRODUCTS: usize = 256;

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Production {
    /// Crops by location and kind.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub crops: Vec<CropGroup>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 10_000_000)))]
    pub crop_total: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub giant_crops: Vec<GiantCrop>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub fruit_trees: Vec<FruitTree>,
    /// Wild trees (oak, maple, pine, mahogany, ...) by location and kind.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub trees: Vec<TreeGroup>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub fish_ponds: Vec<FishPond>,
    /// Placed big craftables (machines, scarecrows, ...), crab pots and
    /// anything holding an item, by location and kind.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub machines: Vec<MachineGroup>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 10_000_000)))]
    pub machine_total: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CropGroup {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub location: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub building: Option<String>,
    /// `indexOfHarvest`: the item the crop yields.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub harvest_id: Option<String>,
    /// Its English name; forage crops are named from `whichForageCrop`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub name: Option<&'static str>,
    /// `seedIndex`: the seed planted.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub seed_id: Option<String>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 10_000_000)))]
    pub count: u32,
    /// In their last growth phase.
    #[cfg_attr(feature = "schemas", schemars(range(max = 10_000_000)))]
    pub mature: u32,
    /// Mature and ready to pick today.
    #[cfg_attr(feature = "schemas", schemars(range(max = 10_000_000)))]
    pub ready: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 10_000_000)))]
    pub dead: u32,
    /// In soil with fertilizer, speed-gro or retaining soil.
    #[cfg_attr(feature = "schemas", schemars(range(max = 10_000_000)))]
    pub fertilized: u32,
    /// Planted in a garden pot.
    #[cfg_attr(feature = "schemas", schemars(range(max = 10_000_000)))]
    pub in_pots: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GiantCrop {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub location: String,
    /// 1.6 giant crop id (`Cauliflower`, `Melon`, `Pumpkin`, ...) or the
    /// harvest item id of older saves.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub name: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tile: Option<Tile>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FruitTree {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub location: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub building: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tile: Option<Tile>,
    /// `treeId` (the sapling id) in 1.6, the `treeType` index before.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub tree_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub sapling_name: Option<&'static str>,
    /// The fruit it bears (`fruit` items in 1.6, `indexOfFruit` before).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub fruit_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub fruit_name: Option<String>,
    /// 0 seed to 4 mature.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub growth_stage: Option<i64>,
    /// Days left to maturity; negative once mature (every 112 days past
    /// maturity raises fruit quality by one step).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648, max = 2_147_483_647)))]
    pub days_until_mature: Option<i64>,
    /// Fruit hanging on the tree, 0 to 3.
    #[cfg_attr(feature = "schemas", schemars(range(max = 255)))]
    pub fruit_on_tree: u32,
    pub struck_by_lightning: bool,
    pub stump: bool,
    pub greenhouse: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TreeGroup {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub location: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub building: Option<String>,
    /// `treeType` as written.
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub tree_type: String,
    /// Named kind for the base-game types 1 to 13.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["oak", "maple", "pine", "winter_tree_1", "winter_tree_2", "palm", "mushroom", "mahogany", "palm_2", "green_rain_bushy", "green_rain_leafy", "green_rain_fern", "mystic"])))]
    pub kind: Option<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 10_000_000)))]
    pub count: u32,
    /// Fully grown (growth stage 5 or more).
    #[cfg_attr(feature = "schemas", schemars(range(max = 10_000_000)))]
    pub mature: u32,
    /// With a tapper on it.
    #[cfg_attr(feature = "schemas", schemars(range(max = 10_000_000)))]
    pub tapped: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 10_000_000)))]
    pub stumps: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 10_000_000)))]
    pub mossy: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 10_000_000)))]
    pub fertilized: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FishPond {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub location: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tile: Option<Tile>,
    /// `fishType`; absent for an empty pond.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub fish_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub fish_name: Option<&'static str>,
    /// `currentOccupants`, up to `maxOccupants` (10 at most in the base game).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub occupants: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub max_occupants: Option<i64>,
    /// `lastUnlockedPopulationGate`: the last population quest passed.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 2_147_483_647)))]
    pub population_gate: Option<i64>,
    /// The item the fish asked for to grow the pond, and how many (the
    /// game writes -1 when there is no request; that is left out).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub needed_item: Option<ItemStack>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub needed_count: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_completed: Option<bool>,
    /// The item waiting to be collected.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<ItemStack>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub golden_animal_cracker: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub days_since_spawn: Option<i64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MachineGroup {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub location: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub building: Option<String>,
    /// The object's `name` (`Keg`, `Cask`, `Preserves Jar`, `Crab Pot`, ...).
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub item_id: Option<String>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 10_000_000)))]
    pub count: u32,
    /// Processing an item.
    #[cfg_attr(feature = "schemas", schemars(range(max = 10_000_000)))]
    pub working: u32,
    /// Done and waiting to be emptied (`readyForHarvest`).
    #[cfg_attr(feature = "schemas", schemars(range(max = 10_000_000)))]
    pub ready: u32,
    /// What these machines hold, grouped by item, quality and ingredient.
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub products: Vec<Product>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Product {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4)))]
    pub quality: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub preserved_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub preserved_name: Option<&'static str>,
    /// Machines holding it.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 10_000_000)))]
    pub count: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 10_000_000)))]
    pub ready: u32,
    /// Items summed over those machines (crab pots and tappers can hold more
    /// than one).
    #[cfg_attr(feature = "schemas", schemars(range(max = 9_007_199_254_740_991u64)))]
    pub stack_total: u64,
}

/// Base-game `Tree.treeType` values (`Tree` constants in the game code).
const TREE_KINDS: [(&str, &str); 13] = [
    ("1", "oak"),
    ("2", "maple"),
    ("3", "pine"),
    ("4", "winter_tree_1"),
    ("5", "winter_tree_2"),
    ("6", "palm"),
    ("7", "mushroom"),
    ("8", "mahogany"),
    ("9", "palm_2"),
    ("10", "green_rain_bushy"),
    ("11", "green_rain_leafy"),
    ("12", "green_rain_fern"),
    ("13", "mystic"),
];

/// Base-game fruit trees: sapling id, its fruit and the `treeType` index
/// saves before 1.6 wrote instead of the sapling id.
const FRUIT_TREES: [(&str, &str, &str); 8] = [
    ("628", "638", "0"),
    ("629", "634", "1"),
    ("630", "635", "2"),
    ("631", "636", "3"),
    ("632", "637", "4"),
    ("633", "613", "5"),
    ("69", "91", "7"),
    ("835", "834", "8"),
];

/// Forage crops planted from mixed seeds have no harvest index
/// (`whichForageCrop`: 1 Spring Onion, 2 Ginger).
fn forage_crop_name(which: Option<String>) -> Option<&'static str> {
    match which.as_deref() {
        Some("1") => Some("Spring Onion"),
        Some("2") => Some("Ginger"),
        _ => None,
    }
}

type PlaceKey = (String, Option<String>);
/// Product id, name, quality and ingredient id.
type ProductKey = (Option<String>, Option<String>, Option<i64>, Option<String>);

pub fn read(locations: &[El<'_, '_>]) -> Production {
    let mut crops: BTreeMap<(PlaceKey, Option<String>, Option<String>), CropGroup> =
        BTreeMap::new();
    let mut trees: BTreeMap<(PlaceKey, String), TreeGroup> = BTreeMap::new();
    let mut machines: BTreeMap<(PlaceKey, String, Option<String>), MachineAcc> = BTreeMap::new();
    let mut out = Production::default();

    let all_places = places(locations);
    for place in &all_places {
        let key: PlaceKey = (place.location.clone(), place.building.clone());
        for (tile, feature) in dict(place.el.child("terrainFeatures")) {
            match feature.xsi_type().as_deref() {
                Some("HoeDirt") => add_crop(&mut crops, &key, feature, false),
                Some("FruitTree") if out.fruit_trees.len() < MAX_LISTED => {
                    out.fruit_trees
                        .push(fruit_tree(place, tile_of(tile), feature));
                }
                Some("Tree") => add_tree(&mut trees, &key, feature),
                _ => {}
            }
        }
        for clump in place
            .el
            .child("resourceClumps")
            .into_iter()
            .flat_map(|list| list.children())
            .take(MAX_LISTED)
        {
            if clump.xsi_type().is_some_and(|t| t == "GiantCrop")
                && out.giant_crops.len() < MAX_LISTED
            {
                let id = text(clump, "id")
                    .filter(|id| id != "0")
                    .or_else(|| text(clump, "parentSheetIndex"));
                out.giant_crops.push(GiantCrop {
                    location: place.location.clone(),
                    name: id.as_deref().and_then(object_name),
                    id,
                    tile: clump.child("tile").and_then(tile_of),
                });
            }
        }
        for (_, object) in objects(place.el) {
            // Chests are storage; a fence holding a torch is not a machine.
            if object
                .xsi_type()
                .is_some_and(|t| t == "Chest" || t == "Fence")
            {
                continue;
            }
            if object.xsi_type().is_some_and(|t| t == "IndoorPot")
                && let Some(dirt) = object.child("hoeDirt")
            {
                add_crop(&mut crops, &key, dirt, true);
            }
            let held = object
                .child("heldObject")
                .filter(|h| !h.is_nil() && h.has_children());
            let is_machine = flag(object, "bigCraftable") == Some(true)
                || object
                    .xsi_type()
                    .is_some_and(|t| t == "Cask" || t == "CrabPot")
                || held.is_some();
            if !is_machine {
                continue;
            }
            let name = text(object, "name").unwrap_or_else(|| "unknown".to_owned());
            let group_key = (key.clone(), name, text(object, "itemId"));
            if !machines.contains_key(&group_key) && machines.len() >= MAX_GROUPS {
                continue;
            }
            let acc = machines.entry(group_key).or_default();
            acc.count = acc.count.saturating_add(1);
            let ready = flag(object, "readyForHarvest") == Some(true);
            if ready {
                acc.ready = acc.ready.saturating_add(1);
            }
            if let Some(held) = held.filter(|h| h.xsi_type().is_none_or(|t| t != "Chest")) {
                if !ready {
                    acc.working = acc.working.saturating_add(1);
                }
                let item = item_stack(held, 0);
                let product_key = (
                    item.id.clone(),
                    item.name.clone(),
                    item.quality,
                    item.preserved_id.clone(),
                );
                if acc.products.contains_key(&product_key) || acc.products.len() < MAX_PRODUCTS {
                    let product = acc.products.entry(product_key).or_default();
                    product.count = product.count.saturating_add(1);
                    if ready {
                        product.ready = product.ready.saturating_add(1);
                    }
                    product.stack_total = product
                        .stack_total
                        .saturating_add(u64::try_from(item.stack.unwrap_or(1).max(0)).unwrap_or(0));
                }
            }
        }
        if place.building.is_none() {
            for building in buildings(place.el) {
                if building.xsi_type().is_some_and(|t| t == "FishPond")
                    && out.fish_ponds.len() < MAX_LISTED
                {
                    out.fish_ponds.push(fish_pond(place, building));
                }
            }
        }
    }

    out.crop_total = crops.values().map(|c| c.count).fold(0, u32::saturating_add);
    out.crops = crops.into_values().take(MAX_GROUPS).collect();
    out.trees = trees.into_values().take(MAX_GROUPS).collect();
    out.machine_total = machines
        .values()
        .map(|m| m.count)
        .fold(0, u32::saturating_add);
    out.machines = machines
        .into_iter()
        .map(
            |(((location, building), name, item_id), acc)| MachineGroup {
                location,
                building,
                name,
                item_id,
                count: acc.count,
                working: acc.working,
                ready: acc.ready,
                products: acc
                    .products
                    .into_iter()
                    .map(|((id, name, quality, preserved_id), p)| Product {
                        id,
                        name,
                        quality,
                        preserved_name: preserved_id.as_deref().and_then(object_name),
                        preserved_id,
                        count: p.count,
                        ready: p.ready,
                        stack_total: p.stack_total,
                    })
                    .collect(),
            },
        )
        .collect();
    out
}

#[derive(Default)]
struct MachineAcc {
    count: u32,
    working: u32,
    ready: u32,
    products: BTreeMap<ProductKey, ProductAcc>,
}

#[derive(Default)]
struct ProductAcc {
    count: u32,
    ready: u32,
    stack_total: u64,
}

fn add_crop(
    crops: &mut BTreeMap<(PlaceKey, Option<String>, Option<String>), CropGroup>,
    key: &PlaceKey,
    dirt: El<'_, '_>,
    in_pot: bool,
) {
    let Some(crop) = dirt
        .child("crop")
        .filter(|c| !c.is_nil() && c.has_children())
    else {
        return;
    };
    let forage = flag(crop, "forageCrop") == Some(true);
    let harvest_id = text(crop, "indexOfHarvest").filter(|id| !(forage && id == "0"));
    let seed_id = text(crop, "seedIndex")
        .or_else(|| text(crop, "netSeedIndex"))
        .filter(|id| id != "-1");
    let group_key = (key.clone(), harvest_id.clone(), seed_id.clone());
    if !crops.contains_key(&group_key) && crops.len() >= MAX_GROUPS {
        return;
    }
    let name = if forage {
        forage_crop_name(text(crop, "whichForageCrop"))
    } else {
        harvest_id.as_deref().and_then(object_name)
    };
    let group = crops.entry(group_key).or_insert_with(|| CropGroup {
        location: key.0.clone(),
        building: key.1.clone(),
        harvest_id,
        name,
        seed_id,
        count: 0,
        mature: 0,
        ready: 0,
        dead: 0,
        fertilized: 0,
        in_pots: 0,
    });
    group.count = group.count.saturating_add(1);
    let phases = numbers::<i64>(crop.child("phaseDays"), 64).len();
    let phase: i64 = num(crop, "currentPhase").unwrap_or(0);
    let mature = phases > 0 && phase >= phases as i64 - 1;
    if mature {
        group.mature = group.mature.saturating_add(1);
        let regrowing = flag(crop, "fullyGrown") == Some(true)
            && num::<i64>(crop, "dayOfCurrentPhase").unwrap_or(0) > 0;
        if !regrowing && flag(crop, "dead") != Some(true) {
            group.ready = group.ready.saturating_add(1);
        }
    }
    if flag(crop, "dead") == Some(true) {
        group.dead = group.dead.saturating_add(1);
    }
    let fertilizer = text(dirt, "fertilizer").filter(|f| f != "0" && f != "-1");
    if fertilizer.is_some() {
        group.fertilized = group.fertilized.saturating_add(1);
    }
    if in_pot {
        group.in_pots = group.in_pots.saturating_add(1);
    }
}

fn add_tree(trees: &mut BTreeMap<(PlaceKey, String), TreeGroup>, key: &PlaceKey, tree: El<'_, '_>) {
    let tree_type = text(tree, "treeType").unwrap_or_else(|| "unknown".to_owned());
    let group_key = (key.clone(), tree_type.clone());
    if !trees.contains_key(&group_key) && trees.len() >= MAX_GROUPS {
        return;
    }
    let group = trees.entry(group_key).or_insert_with(|| TreeGroup {
        location: key.0.clone(),
        building: key.1.clone(),
        kind: TREE_KINDS
            .iter()
            .find(|(id, _)| *id == tree_type)
            .map(|(_, kind)| *kind),
        tree_type,
        count: 0,
        mature: 0,
        tapped: 0,
        stumps: 0,
        mossy: 0,
        fertilized: 0,
    });
    group.count = group.count.saturating_add(1);
    if num::<i64>(tree, "growthStage").unwrap_or(0) >= 5 {
        group.mature = group.mature.saturating_add(1);
    }
    for (field, counter) in [
        ("tapped", &mut group.tapped),
        ("stump", &mut group.stumps),
        ("hasMoss", &mut group.mossy),
        ("fertilized", &mut group.fertilized),
    ] {
        if flag(tree, field) == Some(true) {
            *counter = counter.saturating_add(1);
        }
    }
}

fn fruit_tree(place: &Place<'_, '_>, tile: Option<Tile>, tree: El<'_, '_>) -> FruitTree {
    let tree_id = text(tree, "treeId");
    let tree_type = tree_id.clone().or_else(|| text(tree, "treeType"));
    let sapling = tree_id.or_else(|| {
        let index = text(tree, "treeType")?;
        FRUIT_TREES
            .iter()
            .find(|(_, _, old)| *old == index)
            .map(|(sapling, _, _)| (*sapling).to_owned())
    });
    let known = sapling
        .as_deref()
        .and_then(|s| FRUIT_TREES.iter().find(|(id, _, _)| *id == s));
    let fruit_items: Vec<El<'_, '_>> = tree
        .child("fruit")
        .into_iter()
        .flat_map(|list| list.children())
        .filter(|item| !item.is_nil())
        .take(16)
        .collect();
    let first_fruit = fruit_items.first().copied();
    let fruit_id = first_fruit
        .and_then(|f| text(f, "itemId"))
        .or_else(|| text(tree, "indexOfFruit").filter(|id| id != "-1" && id != "0"))
        .or_else(|| known.map(|(_, fruit, _)| (*fruit).to_owned()));
    let fruit_name = first_fruit
        .and_then(|f| text(f, "name"))
        .or_else(|| fruit_id.as_deref().and_then(object_name).map(str::to_owned));
    let fruit_on_tree = if fruit_items.is_empty() {
        num::<i64>(tree, "fruitsOnTree").unwrap_or(0).clamp(0, 255) as u32
    } else {
        fruit_items.len() as u32
    };
    FruitTree {
        location: place.location.clone(),
        building: place.building.clone(),
        tile,
        sapling_name: sapling.as_deref().and_then(object_name),
        tree_type,
        fruit_id,
        fruit_name,
        growth_stage: num(tree, "growthStage"),
        days_until_mature: num(tree, "daysUntilMature"),
        fruit_on_tree,
        struck_by_lightning: num::<i64>(tree, "struckByLightningCountdown").unwrap_or(0) > 0,
        stump: flag(tree, "stump") == Some(true),
        greenhouse: flag(tree, "greenHouseTree") == Some(true),
    }
}

/// A field that older saves wrap in a type element
/// (`<fishType><int>..</int></fishType>`, `<output><Item ..>`).
fn field<'d, 'a>(parent: El<'d, 'a>, name: &str) -> Option<El<'d, 'a>> {
    let el = parent.child(name).filter(|el| !el.is_nil())?;
    let mut children = el.children();
    match (children.next(), children.next()) {
        (Some(inner), None) if el.xsi_type().is_none() => Some(inner).filter(|i| !i.is_nil()),
        _ => Some(el),
    }
}

fn fish_pond(place: &Place<'_, '_>, pond: El<'_, '_>) -> FishPond {
    let field_text = |name: &str| field(pond, name).and_then(own_text);
    let field_num = |name: &str| field(pond, name).and_then(own_num::<i64>);
    let field_flag = |name: &str| field(pond, name).and_then(own_flag);
    let fish_id = field_text("fishType").filter(|id| id != "-1");
    let item = |name: &str| {
        field(pond, name)
            .filter(|item| item.has_children())
            .map(|item| item_stack(item, 0))
    };
    FishPond {
        location: place.location.clone(),
        tile: building_tile(pond),
        fish_name: fish_id.as_deref().and_then(object_name),
        fish_id,
        occupants: field_num("currentOccupants"),
        max_occupants: field_num("maxOccupants"),
        population_gate: field_num("lastUnlockedPopulationGate"),
        needed_item: item("neededItem"),
        needed_count: field_num("neededItemCount").filter(|n| *n >= 0),
        request_completed: field_flag("hasCompletedRequest"),
        output: item("output"),
        golden_animal_cracker: field_flag("goldenAnimalCracker"),
        days_since_spawn: field_num("daysSinceSpawn"),
    }
}
