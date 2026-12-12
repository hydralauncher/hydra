//! Builders for each part of a slot, one per save file kind.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::doc::*;
use super::items::{self, Names, Stock};
use super::json::{
    Stash, array_of, bool_of, cents, float_of, get, int_of, nested, slug, snake, str_of, text,
    walk_stash,
};

/// Caps every list the document copies, so a hostile file cannot blow it up.
pub const MAX_LIST: usize = 4096;
const MAX_NPCS: usize = 1024;
const MAX_QUESTS: usize = 256;
const MAX_OBJECT_IDS: usize = 256;
/// Containers, plants and operations kept per property.
const MAX_CONTAINERS: usize = 1024;
const MAX_VARIABLES: usize = 1024;

pub const RANKS: [&str; 11] = [
    "street_rat",
    "hoodlum",
    "peddler",
    "hustler",
    "bagman",
    "enforcer",
    "shot_caller",
    "block_boss",
    "underlord",
    "baron",
    "kingpin",
];
const REGIONS: [&str; 6] = [
    "northtown",
    "westville",
    "downtown",
    "docks",
    "suburbia",
    "uptown",
];
const QUEST_STATES: [&str; 6] = [
    "inactive",
    "active",
    "completed",
    "failed",
    "expired",
    "cancelled",
];
const DRUG_TYPES: [&str; 6] = [
    "marijuana",
    "methamphetamine",
    "cocaine",
    "mdma",
    "shrooms",
    "heroin",
];
const DAYS: [&str; 7] = [
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
];
/// Property and business codes the base game ships.
const VANILLA_PROPERTIES: [&str; 13] = [
    "rv",
    "motelroom",
    "sweatshop",
    "storageunit",
    "bungalow",
    "barn",
    "dockswarehouse",
    "seweroffice",
    "manor",
    "laundromat",
    "postoffice",
    "carwash",
    "tacoticklers",
];

fn pick(table: &[&'static str], index: Option<i64>) -> Option<&'static str> {
    table.get(usize::try_from(index?).ok()?).copied()
}

fn region(index: Option<i64>) -> Option<&'static str> {
    pick(&REGIONS, index)
}

fn quest_state(index: Option<i64>) -> &'static str {
    pick(&QUEST_STATES, index).unwrap_or("inactive")
}

fn strings(value: &Value, key: &str) -> Vec<String> {
    array_of(value, key)
        .iter()
        .filter_map(Value::as_str)
        .filter(|entry| !entry.is_empty())
        .take(MAX_LIST)
        .map(text)
        .collect()
}

fn count_u32(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

pub fn game(value: &Value) -> GameInfo {
    let settings = get(value, "Settings");
    GameInfo {
        organisation_name: text(str_of(value, "OrganisationName").unwrap_or_default()),
        seed: int_of(value, "Seed").unwrap_or(0),
        console_enabled: settings.and_then(|settings| bool_of(settings, "ConsoleEnabled")),
        randomized_mix_maps: settings
            .and_then(|settings| bool_of(settings, "UseRandomizedMixMaps")),
    }
}

pub fn metadata(value: &Value) -> Metadata {
    Metadata {
        created_at_local_ms: get(value, "CreationDate").and_then(super::json::local_ms),
        last_played_at_local_ms: get(value, "LastPlayedDate").and_then(super::json::local_ms),
        creation_version: text(str_of(value, "CreationVersion").unwrap_or_default()),
        last_save_version: text(str_of(value, "LastSaveVersion").unwrap_or_default()),
        play_tutorial: bool_of(value, "PlayTutorial").unwrap_or(false),
    }
}

pub fn time(value: &Value) -> TimeInfo {
    let elapsed_days = int_of(value, "ElapsedDays").unwrap_or(0);
    TimeInfo {
        elapsed_days,
        // `EDay` starts on Monday and day 0 is a Monday.
        day_of_week: pick(&DAYS, Some(elapsed_days.rem_euclid(7))).unwrap_or("monday"),
        time_of_day: int_of(value, "TimeOfDay").unwrap_or(0),
        playtime_seconds: int_of(value, "Playtime").unwrap_or(0),
    }
}

pub fn money(value: &Value) -> Money {
    Money {
        online_balance_cents: cents(float_of(value, "OnlineBalance").unwrap_or(0.0)),
        networth_cents: cents(float_of(value, "Networth").unwrap_or(0.0)),
        lifetime_earnings_cents: float_of(value, "LifetimeEarnings").map(cents),
        weekly_deposit_sum_cents: float_of(value, "WeeklyDepositSum").map(cents),
    }
}

/// XP one tier of a rank costs: `Lerp(200, 2500, rank / 11)` rounded to 25
/// (`LevelManager.GetXPForTier`).
pub fn xp_for_tier(rank: u32) -> i64 {
    let lerp = 200.0 + (2500.0 - 200.0) * f64::from(rank) / 11.0;
    ((lerp / 25.0).round() * 25.0) as i64
}

/// Total XP at the start of a tier (`LevelManager.GetTotalXPForRank`).
fn xp_before(rank: u32, tier: i64) -> i64 {
    let finished: i64 = (0..rank).map(|earlier| 5 * xp_for_tier(earlier)).sum();
    finished.saturating_add(tier.saturating_sub(1).saturating_mul(xp_for_tier(rank)))
}

pub fn rank(value: &Value) -> Option<Rank> {
    let rank_index = u32::try_from(int_of(value, "Rank")?).ok()?;
    let name = *RANKS.get(usize::try_from(rank_index).ok()?)?;
    let tier = int_of(value, "Tier").unwrap_or(1);
    let xp = int_of(value, "XP").unwrap_or(0);
    let mut unlocked_regions: Vec<&'static str> = Vec::new();
    for entry in array_of(value, "UnlockedRegions").iter().take(64) {
        if let Some(name) = region(entry.as_i64())
            && !unlocked_regions.contains(&name)
        {
            unlocked_regions.push(name);
        }
    }
    Some(Rank {
        rank: name,
        rank_index,
        tier,
        xp,
        total_xp: int_of(value, "TotalXP").unwrap_or(0),
        xp_for_next_tier: xp_for_tier(rank_index),
        expected_total_xp: xp_before(rank_index, tier).saturating_add(xp),
        unlocked_regions,
    })
}

pub fn law(value: &Value) -> Option<Law> {
    Some(Law {
        intensity: float_of(value, "InternalLawIntensity")?,
    })
}

pub fn cartel(value: &Value) -> Cartel {
    let region_influence = array_of(value, "RegionInfluence")
        .iter()
        .take(16)
        .filter_map(|entry| {
            Some(RegionInfluence {
                region: region(int_of(entry, "Region"))?,
                influence: float_of(entry, "Influence")?,
            })
        })
        .collect();
    let active_regional_activities = count_u32(
        array_of(value, "RegionalActivityData")
            .iter()
            .filter(|entry| int_of(entry, "CurrentActivityIndex").is_some_and(|index| index >= 0))
            .count(),
    );
    let active_deal = get(value, "ActiveCartelDeal").and_then(|deal| {
        let product_id = str_of(deal, "RequestedProductID").filter(|id| !id.is_empty())?;
        Some(CartelDeal {
            product_id: text(product_id),
            quantity: int_of(deal, "RequestedProductQuantity").unwrap_or(0),
            payment_cents: int_of(deal, "PaymentAmount")
                .unwrap_or(0)
                .saturating_mul(100),
            due_day: get(deal, "DueTime")
                .and_then(|due| int_of(due, "elapsedDays"))
                .unwrap_or(0),
            status: if int_of(deal, "Status") == Some(1) {
                "overdue"
            } else {
                "pending"
            },
        })
    });
    Cartel {
        status: pick(
            &["unknown", "truced", "hostile", "defeated"],
            int_of(value, "Status"),
        ),
        hours_since_status_change: int_of(value, "HoursSinceStatusChange"),
        region_influence,
        active_regional_activities,
        active_deal,
    }
}

pub fn sewer(value: &Value) -> Sewer {
    Sewer {
        unlocked: bool_of(value, "IsSewerUnlocked").unwrap_or(false),
        random_world_key_collected: bool_of(value, "IsRandomWorldKeyCollected").unwrap_or(false),
        sewer_king_defeated: bool_of(value, "HasSewerKingBeenDefeated").unwrap_or(false),
        active_mushroom_locations: count_u32(
            array_of(value, "ActiveMushroomLocationIndices").len(),
        ),
    }
}

pub fn products(value: &Value) -> Products {
    let mut created = Vec::new();
    let mut counts = CreatedCounts {
        weed: 0,
        meth: 0,
        cocaine: 0,
        shrooms: 0,
        total: 0,
    };
    let mut effects_seen: BTreeSet<String> = BTreeSet::new();
    let mut max_effects = 0;
    for (key, counter) in [
        ("CreatedWeed", &mut counts.weed),
        ("CreatedMeth", &mut counts.meth),
        ("CreatedCocaine", &mut counts.cocaine),
        ("CreatedShrooms", &mut counts.shrooms),
    ] {
        let list = array_of(value, key);
        *counter = count_u32(list.len());
        for entry in list {
            let effects: Vec<String> = array_of(entry, "Properties")
                .iter()
                .filter_map(Value::as_str)
                .take(64)
                .map(|effect| text(&effect.to_ascii_lowercase()))
                .collect();
            max_effects = max_effects.max(count_u32(effects.len()));
            for effect in &effects {
                if effects_seen.len() < 256 {
                    effects_seen.insert(effect.clone());
                }
            }
            if created.len() < MAX_LIST {
                created.push(CreatedProduct {
                    id: text(str_of(entry, "ID").unwrap_or_default()),
                    name: text(str_of(entry, "Name").unwrap_or_default()),
                    drug_type: pick(&DRUG_TYPES, int_of(entry, "DrugType")).unwrap_or("unknown"),
                    effects,
                });
            }
        }
    }
    counts.total = counts
        .weed
        .saturating_add(counts.meth)
        .saturating_add(counts.cocaine)
        .saturating_add(counts.shrooms);
    let mix_recipes = array_of(value, "MixRecipes")
        .iter()
        .take(MAX_LIST)
        .map(|entry| MixRecipe {
            product: text(str_of(entry, "Product").unwrap_or_default()),
            mixer: text(str_of(entry, "Mixer").unwrap_or_default()),
            output: text(str_of(entry, "Output").unwrap_or_default()),
        })
        .collect();
    let prices = array_of(value, "ProductPrices")
        .iter()
        .take(MAX_LIST)
        .filter_map(|entry| {
            Some(ProductPrice {
                id: text(str_of(entry, "String").filter(|id| !id.is_empty())?),
                price: int_of(entry, "Int")?,
            })
        })
        .collect();
    let active_mix = get(value, "ActiveMixOperation").and_then(|mix| {
        let product_id = str_of(mix, "ProductID").unwrap_or_default();
        let ingredient_id = str_of(mix, "IngredientID").unwrap_or_default();
        (!product_id.is_empty() || !ingredient_id.is_empty()).then(|| ActiveMix {
            product_id: text(product_id),
            ingredient_id: text(ingredient_id),
            complete: bool_of(value, "IsMixComplete").unwrap_or(false),
        })
    });
    Products {
        discovered: items::discovered(&strings(value, "DiscoveredProducts"), &created),
        listed: strings(value, "ListedProducts"),
        favourited: strings(value, "FavouritedProducts"),
        created,
        created_counts: counts,
        distinct_effects: count_u32(effects_seen.len()),
        max_effects,
        mix_recipes,
        prices,
        active_mix,
    }
}

pub fn sales(value: &Value) -> Option<Sales> {
    let receipts = get(value, "ContractReceipts")?.as_array()?;
    let mut by_party: [(u32, i64, i64); 3] = [(0, 0, 0); 3];
    let mut products: BTreeMap<String, (i64, u32)> = BTreeMap::new();
    let (mut revenue, mut units, mut largest) = (0_i64, 0_i64, 0_i64);
    let (mut first_day, mut last_day): (Option<i64>, Option<i64>) = (None, None);
    for receipt in receipts.iter().take(MAX_LIST) {
        let paid = cents(float_of(receipt, "AmountPaid").unwrap_or(0.0));
        let mut deal_units = 0_i64;
        // A receipt lists a product once per quality, so count each deal once.
        let mut in_deal: Vec<&str> = Vec::new();
        for item in array_of(receipt, "Items").iter().take(256) {
            let quantity = int_of(item, "Int").unwrap_or(0).max(0);
            deal_units = deal_units.saturating_add(quantity);
            if let Some(id) = str_of(item, "String").filter(|id| !id.is_empty())
                && (products.len() < MAX_LIST || products.contains_key(id))
            {
                let first = !in_deal.contains(&id);
                if first {
                    in_deal.push(id);
                }
                let entry = products.entry(text(id)).or_insert((0, 0));
                entry.0 = entry.0.saturating_add(quantity);
                entry.1 = entry.1.saturating_add(u32::from(first));
            }
        }
        if let Some(party) = int_of(receipt, "CompletedBy")
            .and_then(|party| usize::try_from(party).ok())
            .and_then(|party| by_party.get_mut(party))
        {
            party.0 += 1;
            party.1 = party.1.saturating_add(deal_units);
            party.2 = party.2.saturating_add(paid);
        }
        revenue = revenue.saturating_add(paid);
        units = units.saturating_add(deal_units);
        largest = largest.max(paid);
        if let Some(day) = get(receipt, "CompletionTime").and_then(|at| int_of(at, "elapsedDays")) {
            first_day = Some(first_day.map_or(day, |first| first.min(day)));
            last_day = Some(last_day.map_or(day, |last| last.max(day)));
        }
    }
    let by_party = ["player", "dealer", "cartel"]
        .iter()
        .zip(by_party)
        .filter(|(_, (deals, _, _))| *deals > 0)
        .map(|(party, (deals, units, revenue))| PartySales {
            party,
            deals,
            units,
            revenue_cents: revenue,
        })
        .collect();
    let mut products_sold: Vec<ProductSold> = products
        .into_iter()
        .map(|(id, (units, deals))| ProductSold { id, units, deals })
        .collect();
    products_sold.sort_by(|a, b| b.units.cmp(&a.units).then_with(|| a.id.cmp(&b.id)));
    Some(Sales {
        receipts: count_u32(receipts.len()),
        by_party,
        revenue_cents: revenue,
        units,
        largest_deal_cents: largest,
        first_day,
        last_day,
        products_sold,
    })
}

pub fn quests(value: &Value) -> Quests {
    let list: Vec<Quest> = array_of(value, "Quests")
        .iter()
        .take(MAX_QUESTS)
        .map(|quest| {
            let title = str_of(quest, "Title").unwrap_or_default();
            let entries = array_of(quest, "Entries");
            Quest {
                id: Some(slug(title))
                    .filter(|id| !id.is_empty())
                    .unwrap_or_else(|| "untitled".to_owned()),
                title: text(title),
                state: quest_state(int_of(quest, "State")),
                tracked: bool_of(quest, "IsTracked").unwrap_or(false),
                entries: count_u32(entries.len()),
                entries_completed: count_u32(
                    entries
                        .iter()
                        .filter(|entry| int_of(entry, "State") == Some(2))
                        .count(),
                ),
            }
        })
        .collect();
    let contracts = array_of(value, "Contracts")
        .iter()
        .take(MAX_QUESTS)
        .map(|contract| Contract {
            customer: str_of(contract, "CustomerId")
                .filter(|id| !id.is_empty())
                .map(text),
            state: quest_state(int_of(contract, "State")),
            payment_cents: cents(float_of(contract, "Payment").unwrap_or(0.0)),
            products: get(contract, "ProductList")
                .map(|list| array_of(list, "entries"))
                .unwrap_or_default()
                .iter()
                .take(32)
                .map(|entry| ContractProduct {
                    id: text(str_of(entry, "ProductID").unwrap_or_default()),
                    quality: pick(&super::json::QUALITIES, int_of(entry, "Quality"))
                        .unwrap_or("standard"),
                    quantity: int_of(entry, "Quantity").unwrap_or(0),
                })
                .collect(),
            accepted_day: get(contract, "AcceptTime").and_then(|at| int_of(at, "ElapsedDays")),
            expiry_day: bool_of(contract, "Expires")
                .unwrap_or(false)
                .then(|| get(contract, "ExpiryDate").and_then(|at| int_of(at, "ElapsedDays")))
                .flatten(),
        })
        .collect();
    Quests {
        completed: count_u32(
            list.iter()
                .filter(|quest| quest.state == "completed")
                .count(),
        ),
        active: count_u32(list.iter().filter(|quest| quest.state == "active").count()),
        list,
        contracts,
        deaddrop_quests: count_u32(array_of(value, "DeaddropQuests").len()),
    }
}

/// One NPC from its base data and its named extra records (`Relationship`,
/// `CustomerData`, `Inventory`, `MessageConversation`, `Health`).
pub struct NpcParts {
    pub base: Value,
    pub extras: Vec<(String, Value)>,
}

pub fn npcs(
    parts: &[NpcParts],
    dealer_stash: &mut Stash,
    names: &Names,
    stock: &mut Stock,
) -> Npcs {
    let mut list = Vec::new();
    for part in parts.iter().take(MAX_NPCS) {
        let Some(id) = str_of(&part.base, "ID").filter(|id| !id.is_empty()) else {
            continue;
        };
        let data_type = str_of(&part.base, "DataType").unwrap_or("NPCData");
        let kind = match data_type {
            "NPCData" => "npc".to_owned(),
            "DealerData" => "dealer".to_owned(),
            "SupplierData" => "supplier".to_owned(),
            other => Some(snake(other.strip_suffix("Data").unwrap_or(other)))
                .filter(|kind| !kind.is_empty())
                .unwrap_or_else(|| "npc".to_owned()),
        };
        let extra = |name: &str| {
            part.extras
                .iter()
                .find(|(extra, _)| extra == name)
                .map(|(_, value)| value)
        };
        let relationship = extra("Relationship").map(|value| Relationship {
            delta: float_of(value, "RelationDelta").unwrap_or(0.0),
            unlocked: bool_of(value, "Unlocked").unwrap_or(false),
            unlock_type: pick(
                &["recommendation", "direct_approach"],
                int_of(value, "UnlockType"),
            )
            .unwrap_or("unknown"),
        });
        let customer = extra("CustomerData").map(|value| Customer {
            dependence: float_of(value, "Dependence").unwrap_or(0.0),
            completed_deals: int_of(value, "CompletedDeals").unwrap_or(0),
            offered_deals: int_of(value, "OfferedDeals").unwrap_or(0),
            has_been_recommended: bool_of(value, "HasBeenRecommended").unwrap_or(false),
            contract_offered: bool_of(value, "IsContractOffered").unwrap_or(false),
            product_affinities: array_of(value, "ProductAffinities")
                .iter()
                .take(16)
                .filter_map(Value::as_f64)
                .collect(),
        });
        let (items, cash) = extra("Inventory")
            .map(|inventory| items::slot_items(inventory, names))
            .unwrap_or_default();
        let dealer = (data_type == "DealerData").then(|| {
            let recruited = bool_of(&part.base, "Recruited").unwrap_or(false);
            let overflow = get(&part.base, "OverflowItems")
                .and_then(nested)
                .map(|overflow| items::slot_items(&overflow, names).0)
                .unwrap_or_default();
            if recruited {
                if let Some(overflow) = get(&part.base, "OverflowItems") {
                    walk_stash(overflow, dealer_stash);
                }
                if let Some(inventory) = extra("Inventory") {
                    walk_stash(inventory, dealer_stash);
                }
                stock.add_all(&items);
                stock.add_all(&overflow);
            }
            Dealer {
                overflow,
                recruited,
                cash_cents: cents(float_of(&part.base, "Cash").unwrap_or(0.0)),
                customers: count_u32(array_of(&part.base, "AssignedCustomerIDs").len()),
                active_contracts: count_u32(array_of(&part.base, "ActiveContractGUIDs").len()),
                has_been_recommended: bool_of(&part.base, "HasBeenRecommended").unwrap_or(false),
            }
        });
        let supplier = (data_type == "SupplierData").then(|| Supplier {
            debt_cents: cents(float_of(&part.base, "debt").unwrap_or(0.0)),
            deaddrop_pending: int_of(&part.base, "minsUntilDeadDropReady")
                .is_some_and(|minutes| minutes >= 0),
        });
        let health = extra("Health").map(|value| Health {
            health: float_of(value, "Health").unwrap_or(0.0),
            dead: bool_of(value, "IsDead").unwrap_or(false),
            days_since_death: int_of(value, "DaysPassedSinceDeath").unwrap_or(0),
        });
        let messages = extra("MessageConversation")
            .map(|value| count_u32(array_of(value, "MessageHistory").len()));
        let cash_cents = cash.map(cents);
        list.push(Npc {
            id: text(id),
            kind,
            relationship,
            customer,
            dealer,
            supplier,
            health,
            messages,
            cash_cents,
            items: items.into_iter().take(64).collect(),
        });
    }
    let unlocked: Vec<f64> = list
        .iter()
        .filter_map(|npc| npc.relationship.as_ref())
        .filter(|relationship| relationship.unlocked)
        .map(|relationship| relationship.delta)
        .collect();
    let summary = NpcSummary {
        total: count_u32(list.len()),
        unlocked: count_u32(unlocked.len()),
        customers: count_u32(list.iter().filter(|npc| npc.customer.is_some()).count()),
        customers_unlocked: count_u32(
            list.iter()
                .filter(|npc| {
                    npc.customer.is_some() && npc.relationship.as_ref().is_some_and(|r| r.unlocked)
                })
                .count(),
        ),
        dealers_recruited: count_u32(
            list.iter()
                .filter(|npc| npc.dealer.as_ref().is_some_and(|dealer| dealer.recruited))
                .count(),
        ),
        suppliers_unlocked: count_u32(
            list.iter()
                .filter(|npc| {
                    npc.supplier.is_some() && npc.relationship.as_ref().is_some_and(|r| r.unlocked)
                })
                .count(),
        ),
        customer_deals_completed: list
            .iter()
            .filter_map(|npc| npc.customer.as_ref())
            .fold(0_i64, |sum, customer| {
                sum.saturating_add(customer.completed_deals.max(0))
            }),
        customer_deals_offered: list
            .iter()
            .filter_map(|npc| npc.customer.as_ref())
            .fold(0_i64, |sum, customer| {
                sum.saturating_add(customer.offered_deals.max(0))
            }),
        average_relationship: (!unlocked.is_empty())
            .then(|| unlocked.iter().sum::<f64>() / unlocked.len() as f64),
        dead: count_u32(
            list.iter()
                .filter(|npc| npc.health.as_ref().is_some_and(|health| health.dead))
                .count(),
        ),
    };
    Npcs { list, summary }
}

/// One property or business: its base record, and its placed objects and
/// employees as `BaseData` records (strings in 0.4, objects in old folders).
pub struct PropertyParts {
    pub business: bool,
    pub base: Value,
    pub objects: Vec<Value>,
}

/// The property and what its storage holds.
pub fn property(parts: &PropertyParts, names: &Names) -> Option<(Property, Stash)> {
    let base = &parts.base;
    let mut stash = Stash::default();
    let code = str_of(base, "PropertyCode").filter(|code| !code.is_empty())?;
    // Each placed object with its management configuration, if any.
    let mut objects: Vec<(Value, Option<Value>)> = parts
        .objects
        .iter()
        .map(|object| (object.clone(), None))
        .collect();
    let mut employees = Vec::new();
    for record in array_of(base, "Objects").iter().take(100_000) {
        let mut config = None;
        // Additional records (configuration, contents) can hold items too.
        for extra in array_of(record, "AdditionalDatas").iter().take(32) {
            let Some(contents) = get(extra, "Contents") else {
                continue;
            };
            walk_stash(contents, &mut stash);
            if str_of(extra, "Name") == Some("Configuration") {
                config = nested(contents);
            }
        }
        if let Some(object) = get(record, "BaseData").and_then(nested) {
            objects.push((object, config));
        }
    }
    for record in array_of(base, "Employees").iter().take(64) {
        let Some(employee) = get(record, "BaseData").and_then(nested) else {
            continue;
        };
        employees.push(Employee {
            kind: match str_of(&employee, "DataType").unwrap_or_default() {
                "BotanistData" => "botanist",
                "PackagerData" => "handler",
                "ChemistData" => "chemist",
                "CleanerData" => "cleaner",
                _ => "other",
            },
            paid_today: bool_of(&employee, "PaidForToday").unwrap_or(false),
        });
    }
    let mut ids: BTreeMap<String, u32> = BTreeMap::new();
    let mut containers = Vec::new();
    let mut plants = Vec::new();
    let mut operations = Vec::new();
    for (object, config) in &objects {
        walk_stash(object, &mut stash);
        let item_id = get(object, "ItemString")
            .and_then(nested)
            .and_then(|item| str_of(&item, "ID").map(text))
            .filter(|id| !id.is_empty())
            .unwrap_or_else(|| "unknown".to_owned());
        if containers.len() < MAX_CONTAINERS {
            containers.extend(items::containers(object, &item_id, names));
        }
        if plants.len() < MAX_CONTAINERS
            && let Some(plant) = items::plant(object, &item_id, config.as_ref())
        {
            plants.push(plant);
        }
        if operations.len() < MAX_CONTAINERS {
            operations.extend(items::operations(object, &item_id));
        }
        if ids.len() < MAX_OBJECT_IDS || ids.contains_key(&item_id) {
            *ids.entry(item_id).or_insert(0) += 1;
        }
    }
    containers.truncate(MAX_CONTAINERS);
    operations.truncate(MAX_CONTAINERS);
    let growing = count_u32(plants.iter().filter(|plant| plant.seed.is_some()).count());
    let mut objects_by_id: Vec<IdCount> = ids
        .into_iter()
        .map(|(id, count)| IdCount { id, count })
        .collect();
    objects_by_id.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.id.cmp(&b.id)));
    let laundering = array_of(base, "LaunderingOperations")
        .iter()
        .take(64)
        .map(|operation| Laundering {
            amount_cents: cents(float_of(operation, "Amount").unwrap_or(0.0)),
            minutes_since_started: int_of(operation, "MinutesSinceStarted").unwrap_or(0),
        })
        .collect();
    let manor = (str_of(base, "DataType") == Some("ManorData")).then(|| Manor {
        state: pick(
            &["original", "destroyed", "rebuilt"],
            int_of(base, "ManorState"),
        )
        .unwrap_or("unknown"),
        days_since_state_change: int_of(base, "DaysSinceStateChange").unwrap_or(0),
        tunnel_dug: bool_of(base, "TunnelDug").unwrap_or(false),
    });
    let property = Property {
        code: text(code),
        kind: if parts.business || str_of(base, "DataType") == Some("BusinessData") {
            "business"
        } else {
            "property"
        },
        vanilla: VANILLA_PROPERTIES.contains(&code),
        owned: bool_of(base, "IsOwned").unwrap_or(false),
        object_count: count_u32(objects.len()),
        objects: objects_by_id,
        employees,
        growing,
        laundering,
        manor,
        stored_cash_cents: cents(stash.cash),
        stored_product_units: stash.product_units,
        stored_items: stash.items,
        containers,
        plants,
        operations,
    };
    Some((property, stash))
}

pub fn vehicles(value: &Value, stash: &mut Stash, names: &Names, stock: &mut Stock) -> Vehicles {
    let list = array_of(value, "Vehicles")
        .iter()
        .take(256)
        .filter_map(|vehicle| {
            let code = text(str_of(vehicle, "VehicleCode").filter(|code| !code.is_empty())?);
            let mut own = Stash::default();
            let contents = get(vehicle, "VehicleContents").and_then(nested);
            if let Some(contents) = &contents {
                walk_stash(contents, &mut own);
            }
            stash.merge(&own);
            let (items, cash) = contents
                .map(|contents| items::slot_items(&contents, names))
                .unwrap_or_default();
            stock.add_all(&items);
            Some(Vehicle {
                code,
                color: text(str_of(vehicle, "Color").unwrap_or_default()),
                stored_items: own.items,
                cash_cents: cash.map(cents),
                items,
            })
        })
        .collect();
    Vehicles { list }
}

pub fn deliveries(value: &Value) -> Deliveries {
    let active = array_of(value, "ActiveDeliveries");
    let history = array_of(value, "DeliveryHistory");
    let mut stores: BTreeMap<String, u32> = BTreeMap::new();
    for delivery in active.iter().chain(history).take(MAX_LIST) {
        if let Some(store) = str_of(delivery, "StoreName").filter(|store| !store.is_empty())
            && (stores.len() < 64 || stores.contains_key(store))
        {
            *stores.entry(text(store)).or_insert(0) += 1;
        }
    }
    Deliveries {
        active: count_u32(active.len()),
        history: count_u32(history.len()),
        stores: stores
            .into_iter()
            .map(|(id, count)| IdCount { id, count })
            .collect(),
    }
}

/// Reads a `VariableCollectionData` into name/value pairs (values are strings
/// in the file: `True`, `12`, or a float with the player's decimal comma).
pub fn variables(value: &Value) -> Vec<(String, String)> {
    array_of(value, "Variables")
        .iter()
        .take(MAX_VARIABLES)
        .filter_map(|entry| {
            let name = str_of(entry, "Name").filter(|name| !name.is_empty())?;
            let value = match get(entry, "Value")? {
                Value::String(raw) => raw.clone(),
                other => other.to_string(),
            };
            Some((text(name), text(&value)))
        })
        .collect()
}

fn var_int(raw: &str) -> Option<i64> {
    raw.trim().parse::<i64>().ok().or_else(|| {
        let float = var_float(raw)?;
        (float.fract() == 0.0 && float.abs() < 9.0e15).then_some(float as i64)
    })
}

fn var_float(raw: &str) -> Option<f64> {
    raw.trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|float| float.is_finite())
}

fn var_bool(raw: &str) -> Option<bool> {
    match raw.trim() {
        "True" | "true" => Some(true),
        "False" | "false" => Some(false),
        _ => None,
    }
}

/// Item ids of the `<id>_acquired` counters.
const ACQUIRED: [&str; 10] = [
    "chemistrystation",
    "laboven",
    "acid",
    "phosphorus",
    "grainbag",
    "sporesyringe",
    "mushroomspawnstation",
    "mushroombed",
    "mushroomsubstrate",
    "acunit",
];

pub fn global_stats(pairs: &[(String, String)]) -> (GlobalStats, Vec<Variable>) {
    let mut stats = GlobalStats::default();
    let mut other = Vec::new();
    for (name, raw) in pairs {
        let int = || var_int(raw);
        let flag = || var_bool(raw);
        let known = match name.as_str() {
            "Completed_Contracts_Count" => set(&mut stats.completed_contracts, int()),
            "HarvestedPlantCount" => set(&mut stats.harvested_plants, int()),
            "PackagedProductCount" => set(&mut stats.packaged_products, int()),
            "SownSeedsCount" => set(&mut stats.sown_seeds, int()),
            "WateredPotsCount" => set(&mut stats.watered_pots, int()),
            "SuccessfulSampleCount" => set(&mut stats.successful_samples, int()),
            "SampleRejectionCount" => set(&mut stats.sample_rejections, int()),
            "Deaddrops_Ordered" => set(&mut stats.deaddrops_ordered, int()),
            "ShirleyDeaddropOrders" => set(&mut stats.shirley_deaddrop_orders, int()),
            "ListedProductsCount" => set(&mut stats.listed_products, int()),
            "Benji_CompletedDealCount" => set(&mut stats.benji_completed_deals, int()),
            "ContainedTrashItems" => set(&mut stats.contained_trash_items, int()),
            "TrashContainersBagged" => set(&mut stats.trash_containers_bagged, int()),
            "Mixing_Operations_Started" => set(&mut stats.mixing_operations_started, int()),
            "Mixing_Operations_Completed" => set(&mut stats.mixing_operations_completed, int()),
            "Mixing_Operations_Collected" => set(&mut stats.mixing_operations_collected, int()),
            "Chemical_Operations_Started" => set(&mut stats.chemical_operations_started, int()),
            "Chemical_Operations_Completed" => set(&mut stats.chemical_operations_completed, int()),
            "Oven_Cooks_Completed" => set(&mut stats.oven_cooks_completed, int()),
            "LaunderingOperationsStarted" => set(&mut stats.laundering_operations_started, int()),
            "LaunderingOperationsCompleted" => {
                set(&mut stats.laundering_operations_completed, int())
            }
            "LifetimeEmployeesRecruited" => set(&mut stats.lifetime_employees_recruited, int()),
            "SprayPaintsPurchased" => set(&mut stats.spray_paints_purchased, int()),
            "InocculatedGrainBagCount" => set(&mut stats.inoculated_grain_bags, int()),
            "AppliedShroomSpawnCount" => set(&mut stats.applied_shroom_spawn, int()),
            "RunGameHighScore" => set(&mut stats.run_game_high_score, var_float(raw)),
            "Days_Since_Tutorial_Completed" => set(&mut stats.days_since_tutorial_completed, int()),
            "Hours_Since_LoanSharks_Arrived" => {
                set(&mut stats.hours_since_loan_sharks_arrived, int())
            }
            "Hours_Since_Cartel_Handover" => set(&mut stats.hours_since_cartel_handover, int()),
            "Hours_Until_CartelContract_Due" => {
                set(&mut stats.hours_until_cartel_contract_due, int())
            }
            "Mins_Since_First_Plants_Done" => set(&mut stats.mins_since_first_plants_done, int()),
            "Loan_Sharks_Arrived" => set(&mut stats.loan_sharks_arrived, flag()),
            "SecondUniqueProductDiscovered" => {
                set(&mut stats.second_unique_product_discovered, flag())
            }
            "RayIntroSent" => set(&mut stats.ray_intro_sent, flag()),
            "WarehouseUnlocked" => set(&mut stats.warehouse_unlocked, flag()),
            "ClipboardAcquired" => set(&mut stats.clipboard_acquired, flag()),
            "TemperatureSystemEnabled" => set(&mut stats.temperature_system_enabled, flag()),
            _ => match name
                .strip_suffix("_acquired")
                .filter(|id| ACQUIRED.contains(id))
            {
                Some(id) => match int().and_then(|count| u32::try_from(count).ok()) {
                    Some(count) => {
                        stats.acquired.push(IdCount {
                            id: id.to_owned(),
                            count,
                        });
                        true
                    }
                    None => false,
                },
                None => false,
            },
        };
        if !known {
            other.push(Variable {
                name: name.clone(),
                value: raw.clone(),
            });
        }
    }
    (stats, other)
}

fn set<T>(slot: &mut Option<T>, value: Option<T>) -> bool {
    let known = value.is_some();
    if known {
        *slot = value;
    }
    known
}

const PLAYER_FLAGS: [(&str, &str); 18] = [
    ("Dan_Greeting_Done", "dan_greeting_done"),
    ("BodySearchTutorialDone", "body_search_tutorial_done"),
    ("BaseballBatPickedUp", "baseball_bat_picked_up"),
    ("PickupTutorialDone", "pickup_tutorial_done"),
    ("InputHintsTutorialDone", "input_hints_tutorial_done"),
    ("MixingHintsShown", "mixing_hints_shown"),
    ("PickpocketTutorialDone", "pickpocket_tutorial_done"),
    (
        "ItemAmountSelectionTutorialDone",
        "item_amount_selection_tutorial_done",
    ),
    (
        "PackagingStationMk2TutorialDone",
        "packaging_station_mk2_tutorial_done",
    ),
    ("StanGreeted", "stan_greeted"),
    ("OscarGreeted", "oscar_greeted"),
    ("FixerGreeted", "fixer_greeted"),
    ("RayGreeted", "ray_greeted"),
    ("JeremyGreeted", "jeremy_greeted"),
    ("MarcoGreeted", "marco_greeted"),
    ("PawnShopAngeredToday", "pawn_shop_angered_today"),
    (
        "MushroomTemperatureHintShown",
        "mushroom_temperature_hint_shown",
    ),
    ("ACToggleHintShown", "ac_toggle_hint_shown"),
];

pub fn player_stats(pairs: &[(String, String)]) -> (PlayerStats, Vec<Variable>) {
    let mut stats = PlayerStats::default();
    let mut other = Vec::new();
    for (name, raw) in pairs {
        let known = match name.as_str() {
            "Sleep_Count" => set(&mut stats.sleep_count, var_int(raw)),
            "TrashRecycled" => set(&mut stats.trash_recycled, var_int(raw)),
            "Inventory_Weed_Count" => set(&mut stats.inventory_weed_count, var_int(raw)),
            "Inventory_Trimmers" | "Inventory_WateringCan" | "Inventory_GrowTent" => {
                match var_int(raw) {
                    Some(count) => {
                        let flag = match name.as_str() {
                            "Inventory_Trimmers" => "has_trimmers",
                            "Inventory_WateringCan" => "has_watering_can",
                            _ => "has_grow_tent",
                        };
                        if count > 0 && !stats.flags.contains(&flag) {
                            stats.flags.push(flag);
                        }
                        true
                    }
                    None => false,
                }
            }
            _ => match PLAYER_FLAGS.iter().find(|(game, _)| game == name) {
                Some((_, flag)) => match var_bool(raw) {
                    Some(set) => {
                        if set && !stats.flags.contains(flag) {
                            stats.flags.push(flag);
                        }
                        true
                    }
                    None => false,
                },
                None => false,
            },
        };
        if !known {
            other.push(Variable {
                name: name.clone(),
                value: raw.clone(),
            });
        }
    }
    (stats, other)
}
