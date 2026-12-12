//! Item lists: slot items, placed-object containers, plants, station
//! operations, shop stock, the save-wide stock, and product names.

use std::collections::BTreeMap;

use serde_json::Value;

use super::doc::{
    Container, CreatedProduct, DiscoveredProduct, IdCount, Item, Operation, Plant, Shop, StockEntry,
};
use super::json::{
    ItemInfo, QUALITIES, array_of, float_of, get, int_of, nested, parse_item, snake, str_of, text,
};

/// Product id to display name.
pub type Names = BTreeMap<String, String>;

const MAX_SLOTS: usize = 256;
const MAX_CONTAINERS: usize = 1024;
const MAX_STOCK: usize = 2048;

/// A product the game starts with (not a player mix).
struct BaseProduct {
    id: &'static str,
    name: &'static str,
    drug_type: &'static str,
    effects: &'static [&'static str],
    effects_known: bool,
}

/// Base products and their fixed effects. Facts from the Schedule I wiki
/// (schedule1wiki.org/drugs: names, drug types, no effects on meth and
/// cocaine) and player guides (one effect per starting strain). The base
/// shroom's effects are not documented, so they stay unknown.
const BASE_PRODUCTS: [BaseProduct; 7] = [
    BaseProduct {
        id: "ogkush",
        name: "OG Kush",
        drug_type: "marijuana",
        effects: &["calming"],
        effects_known: true,
    },
    BaseProduct {
        id: "sourdiesel",
        name: "Sour Diesel",
        drug_type: "marijuana",
        effects: &["refreshing"],
        effects_known: true,
    },
    BaseProduct {
        id: "greencrack",
        name: "Green Crack",
        drug_type: "marijuana",
        effects: &["energizing"],
        effects_known: true,
    },
    BaseProduct {
        id: "granddaddypurple",
        name: "Granddaddy Purple",
        drug_type: "marijuana",
        effects: &["sedating"],
        effects_known: true,
    },
    BaseProduct {
        id: "meth",
        name: "Meth",
        drug_type: "methamphetamine",
        effects: &[],
        effects_known: true,
    },
    BaseProduct {
        id: "cocaine",
        name: "Cocaine",
        drug_type: "cocaine",
        effects: &[],
        effects_known: true,
    },
    BaseProduct {
        id: "shroom",
        name: "Shroom",
        drug_type: "shrooms",
        effects: &[],
        effects_known: false,
    },
];

fn quality(index: Option<i64>) -> Option<&'static str> {
    QUALITIES.get(usize::try_from(index?).ok()?).copied()
}

fn non_empty(value: Option<&str>) -> Option<String> {
    value.filter(|value| !value.is_empty()).map(text)
}

/// Names for every product id: the save's own mixes, then base products.
pub fn product_names(created: &[CreatedProduct]) -> Names {
    let mut names = Names::new();
    for product in BASE_PRODUCTS.iter() {
        names.insert(product.id.to_owned(), product.name.to_owned());
    }
    for product in created {
        if !product.name.is_empty() {
            names.insert(product.id.clone(), product.name.clone());
        }
    }
    names
}

/// Discovered product ids with drug type and effects.
pub fn discovered(ids: &[String], created: &[CreatedProduct]) -> Vec<DiscoveredProduct> {
    ids.iter()
        .map(|id| {
            if let Some(mix) = created.iter().find(|product| product.id == *id) {
                DiscoveredProduct {
                    id: id.clone(),
                    name: Some(mix.name.clone()).filter(|name| !name.is_empty()),
                    drug_type: mix.drug_type,
                    origin: "mix",
                    effects: mix.effects.clone(),
                    effects_known: true,
                }
            } else if let Some(base) = BASE_PRODUCTS.iter().find(|product| product.id == id) {
                DiscoveredProduct {
                    id: id.clone(),
                    name: Some(base.name.to_owned()),
                    drug_type: base.drug_type,
                    origin: "base",
                    effects: base
                        .effects
                        .iter()
                        .map(|&effect| effect.to_owned())
                        .collect(),
                    effects_known: base.effects_known,
                }
            } else {
                DiscoveredProduct {
                    id: id.clone(),
                    name: None,
                    drug_type: "unknown",
                    origin: "unknown",
                    effects: Vec::new(),
                    effects_known: false,
                }
            }
        })
        .collect()
}

pub fn to_item(slot: usize, info: &ItemInfo, names: &Names) -> Item {
    let product = info.is_product();
    Item {
        slot: u32::try_from(slot).unwrap_or(u32::MAX),
        id: info.id.clone(),
        name: names.get(&info.id).cloned(),
        quantity: info.quantity,
        quality: info.quality,
        packaging: info.packaging.clone(),
        units: product.then(|| info.product_units()),
        value: info.value,
        fill: info.fill,
    }
}

/// The stacks of one `ItemSet` (`{"Items": [...]}`) with their slot index,
/// and the cash in it. Empty slots are skipped.
pub fn slot_items(item_set: &Value, names: &Names) -> (Vec<Item>, Option<f64>) {
    let mut items = Vec::new();
    let mut cash: Option<f64> = None;
    for (slot, entry) in array_of(item_set, "Items")
        .iter()
        .enumerate()
        .take(MAX_SLOTS)
    {
        let Some(info) = parse_item(entry) else {
            continue;
        };
        match info.cash {
            Some(balance) => *cash.get_or_insert(0.0) += balance.max(0.0),
            None => items.push(to_item(slot, &info, names)),
        }
    }
    (items, cash)
}

/// `InputContents` to `input`, `Contents` to `contents`.
fn role(key: &str) -> String {
    let name = snake(key);
    match name.strip_suffix("_contents") {
        Some(stripped) if !stripped.is_empty() => stripped.to_owned(),
        _ => name,
    }
}

/// Every item set of a placed object that holds something.
pub fn containers(object: &Value, object_id: &str, names: &Names) -> Vec<Container> {
    let Some(map) = object.as_object() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (key, value) in map {
        if key == "ItemString" || out.len() >= MAX_CONTAINERS {
            continue;
        }
        let Some(item_set) = nested(value) else {
            continue;
        };
        if !get(&item_set, "Items").is_some_and(Value::is_array) {
            continue;
        }
        let (items, cash) = slot_items(&item_set, names);
        if items.is_empty() && cash.is_none() {
            continue;
        }
        let role = role(key);
        out.push(Container {
            object: object_id.to_owned(),
            role: if role.is_empty() {
                "contents".to_owned()
            } else {
                role.chars().take(64).collect()
            },
            cash_cents: cash.map(super::json::cents),
            items,
        });
    }
    out
}

/// A pot, grow tent or mushroom bed; `None` for other objects.
pub fn plant(object: &Value, object_id: &str, config: Option<&Value>) -> Option<Plant> {
    let data_type = str_of(object, "DataType").unwrap_or_default();
    let pot = get(object, "PlantData");
    let colony = get(object, "ShroomColonyData");
    let (kind, growing, seed_key, quality_key, buds_key) =
        if data_type == "MushroomBedData" || colony.is_some() {
            (
                "mushroom_bed",
                colony,
                "MushroomSpawnID",
                "Quality",
                "ActiveMushroomAlignmentIndices",
            )
        } else if data_type == "PotData" || pot.is_some() {
            ("pot", pot, "SeedID", "QualityLevel", "ActiveBuds")
        } else {
            return None;
        };
    let seed = growing.and_then(|growing| non_empty(str_of(growing, seed_key)));
    let planted = |value: Option<f64>| value.filter(|_| seed.is_some());
    let growth_percent = planted(growing.and_then(|growing| float_of(growing, "GrowthProgress")))
        .map(|progress| progress * 100.0);
    let quality_level = planted(growing.and_then(|growing| float_of(growing, quality_key)));
    let yield_level = planted(growing.and_then(|growing| float_of(growing, "YieldLevel")));
    let buds = growing
        .filter(|_| seed.is_some())
        .and_then(|growing| get(growing, buds_key))
        .and_then(Value::as_array)
        .map(|list| u32::try_from(list.len()).unwrap_or(u32::MAX));
    let assigned_seed = config.and_then(|config| {
        ["Seed", "Spawn"]
            .iter()
            .find_map(|key| get(config, key).and_then(|slot| non_empty(str_of(slot, "ItemID"))))
    });
    Some(Plant {
        container: object_id.to_owned(),
        kind,
        seed,
        growth_percent,
        quality_level,
        yield_level,
        buds,
        soil: non_empty(str_of(object, "SoilID")),
        soil_level: float_of(object, "SoilLevel"),
        soil_uses_left: int_of(object, "RemainingSoilUses"),
        water_level: float_of(object, "WaterLevel"),
        additives: array_of(object, "AppliedAdditives")
            .iter()
            .filter_map(Value::as_str)
            .filter(|additive| !additive.is_empty())
            .take(16)
            .map(text)
            .collect(),
        assigned_seed,
    })
}

/// What a station is making now.
pub fn operations(object: &Value, station: &str) -> Vec<Operation> {
    let operation = |kind: &'static str| Operation {
        station: station.to_owned(),
        kind,
        product_id: None,
        ingredient_id: None,
        recipe_id: None,
        quantity: None,
        quality: None,
        elapsed_minutes: None,
        remaining_minutes: None,
    };
    match str_of(object, "DataType").unwrap_or_default() {
        "MixingStationData" => get(object, "CurrentMixOperation")
            .and_then(|mix| {
                let product_id = non_empty(str_of(mix, "ProductID"))?;
                Some(Operation {
                    product_id: Some(product_id),
                    ingredient_id: non_empty(str_of(mix, "IngredientID")),
                    quantity: int_of(mix, "Quantity"),
                    quality: quality(int_of(mix, "ProductQuality")),
                    elapsed_minutes: int_of(object, "CurrentMixTime"),
                    ..operation("mixing")
                })
            })
            .into_iter()
            .collect(),
        "LabOvenData" => non_empty(str_of(object, "CurrentIngredientID"))
            .map(|ingredient| Operation {
                ingredient_id: Some(ingredient),
                product_id: non_empty(str_of(object, "CurrentProductID")),
                quantity: int_of(object, "CurrentIngredientQuantity"),
                quality: quality(int_of(object, "CurrentIngredientQuality")),
                elapsed_minutes: int_of(object, "CurrentCookProgress"),
                ..operation("oven")
            })
            .into_iter()
            .collect(),
        "ChemistryStationData" => non_empty(str_of(object, "CurrentRecipeID"))
            .map(|recipe| Operation {
                recipe_id: Some(recipe),
                quality: quality(int_of(object, "ProductQuality")),
                elapsed_minutes: int_of(object, "CurrentTime"),
                ..operation("chemistry")
            })
            .into_iter()
            .collect(),
        "CauldronData" => int_of(object, "RemainingCookTime")
            .filter(|&minutes| minutes > 0)
            .map(|minutes| Operation {
                quality: quality(int_of(object, "InputQuality")),
                remaining_minutes: Some(minutes),
                ..operation("cauldron")
            })
            .into_iter()
            .collect(),
        "DryingRackData" => array_of(object, "DryingOperations")
            .iter()
            .take(64)
            .filter_map(|drying| {
                Some(Operation {
                    product_id: Some(non_empty(str_of(drying, "ItemID"))?),
                    quantity: int_of(drying, "Quantity"),
                    quality: quality(int_of(drying, "StartQuality")),
                    elapsed_minutes: float_of(drying, "Time")
                        .filter(|minutes| (0.0..2.0e9).contains(minutes))
                        .map(|minutes| minutes as i64),
                    ..operation("drying")
                })
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// `Shops.json`: stock left per gas station.
pub fn shops(value: &Value) -> Vec<Shop> {
    array_of(value, "Shops")
        .iter()
        .take(64)
        .filter_map(|shop| {
            let code = non_empty(str_of(shop, "ShopCode"))?;
            let stock = array_of(shop, "ItemStockQuantities")
                .iter()
                .take(256)
                .filter_map(|entry| {
                    Some(IdCount {
                        id: non_empty(str_of(entry, "String"))?,
                        count: u32::try_from(int_of(entry, "Int")?).ok()?,
                    })
                })
                .collect();
            Some(Shop {
                code: code.chars().take(64).collect(),
                stock,
            })
        })
        .collect()
}

type StockKey = (String, Option<&'static str>, Option<String>);

/// The save-wide stock, summed by id, quality and packaging.
#[derive(Default)]
pub struct Stock {
    lines: BTreeMap<StockKey, (i64, Option<i64>, u32)>,
}

impl Stock {
    pub fn add(&mut self, item: &Item) {
        let key = (item.id.clone(), item.quality, item.packaging.clone());
        if self.lines.len() >= MAX_STOCK && !self.lines.contains_key(&key) {
            return;
        }
        let line = self.lines.entry(key).or_insert((0, None, 0));
        line.0 = line.0.saturating_add(item.quantity.max(0));
        if let Some(units) = item.units {
            line.1 = Some(line.1.unwrap_or(0).saturating_add(units.max(0)));
        }
        line.2 = line.2.saturating_add(1);
    }

    pub fn add_all(&mut self, items: &[Item]) {
        for item in items {
            self.add(item);
        }
    }

    /// Most product units first, then most items.
    pub fn entries(self, names: &Names) -> Vec<StockEntry> {
        let mut entries: Vec<StockEntry> = self
            .lines
            .into_iter()
            .map(
                |((id, quality, packaging), (quantity, units, stacks))| StockEntry {
                    name: names.get(&id).cloned(),
                    id,
                    quality,
                    packaging,
                    quantity: quantity.min(2_147_483_647),
                    units: units.map(|units| units.min(2_147_483_647)),
                    stacks,
                },
            )
            .collect();
        entries.sort_by(|a, b| {
            b.units
                .unwrap_or(0)
                .cmp(&a.units.unwrap_or(0))
                .then_with(|| b.quantity.cmp(&a.quantity))
                .then_with(|| a.id.cmp(&b.id))
        });
        entries
    }
}
