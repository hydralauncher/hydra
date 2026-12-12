//! The farm-wide part of `SaveGame`: players, buildings, animals, Community
//! Center, museum, Ginger Island, special orders, mines, perfection and
//! grandpa's evaluation.

use std::collections::{BTreeMap, BTreeSet};

use super::document::*;
use super::farmer::{self, NameCount, Player};
use super::read::{El, dict, flag, flags, num, own_num, own_text, string_num_dict, strings, text};
use super::{GameDate, season_index, tables};
use crate::SaveFile;

const MAX_PLAYERS: usize = 256;
const MAX_LIST: usize = 4096;

/// Location classes of the base game (`xsi:type` of `locations/GameLocation`).
const KNOWN_LOCATION_TYPES: [&str; 59] = [
    "AnimalHouse",
    "BuildableGameLocation",
    "Cabin",
    "DecoratableLocation",
    "IslandForestLocation",
    "IslandSecret",
    "MineShaft",
    "Shed",
    "ShopLocation",
    "SlimeHutch",
    "VolcanoDungeon",
    "AbandonedJojaMart",
    "AdventureGuild",
    "BathHousePool",
    "Beach",
    "BeachNightMarket",
    "BoatTunnel",
    "BugLand",
    "BusStop",
    "Caldera",
    "Cellar",
    "Club",
    "CommunityCenter",
    "Desert",
    "DesertFestival",
    "FarmCave",
    "Farm",
    "FarmHouse",
    "FishShop",
    "Forest",
    "IslandEast",
    "IslandFarmCave",
    "IslandFarmHouse",
    "IslandFieldOffice",
    "IslandHut",
    "IslandLocation",
    "IslandNorth",
    "IslandShrine",
    "IslandSouth",
    "IslandSouthEast",
    "IslandSouthEastCave",
    "IslandWest",
    "IslandWestCave1",
    "JojaMart",
    "LibraryMuseum",
    "ManorHouse",
    "MermaidHouse",
    "Mine",
    "Mountain",
    "MovieTheater",
    "Railroad",
    "SeedShop",
    "Sewer",
    "Submarine",
    "Summit",
    "Town",
    "WizardHouse",
    "Woods",
    "Greenhouse",
];

/// One-time Ginger Island repairs and puzzles: location class and field.
const ISLAND_FLAGS: [(&str, &str); 22] = [
    ("IslandEast", "bananaShrineComplete"),
    ("IslandFieldOffice", "centerSkeletonRestored"),
    ("IslandFieldOffice", "snakeRestored"),
    ("IslandFieldOffice", "batRestored"),
    ("IslandFieldOffice", "frogRestored"),
    ("IslandFieldOffice", "plantsRestoredLeft"),
    ("IslandFieldOffice", "plantsRestoredRight"),
    ("IslandHut", "treeNutObtained"),
    ("IslandNorth", "caveOpened"),
    ("IslandNorth", "traderActivated"),
    ("IslandNorth", "treeNutShot"),
    ("IslandShrine", "puzzleFinished"),
    ("IslandSouth", "resortRestored"),
    ("IslandSouth", "westernTurtleMoved"),
    ("IslandSouthEast", "fishedWalnut"),
    ("IslandSouthEast", "mermaidPuzzleFinished"),
    ("IslandWest", "farmhouseRestored"),
    ("IslandWest", "farmhouseMailbox"),
    ("IslandWest", "farmObelisk"),
    ("IslandWest", "sandDuggy"),
    ("IslandWest", "firstParrotDone"),
    ("IslandWestCave1", "completed"),
];

/// Every farm starts with 500g that `totalMoneyEarned` does not count.
const STARTING_GOLD: i64 = 500;
/// Sleeping straight away still takes several seconds of play per day.
const MIN_SECONDS_PER_DAY: u64 = 10;

const OBELISKS: [&str; 4] = [
    "Earth Obelisk",
    "Water Obelisk",
    "Desert Obelisk",
    "Island Obelisk",
];

pub fn read_save_game(
    root: El<'_, '_>,
    file: &SaveFile,
    source: &'static str,
    element_count: usize,
) -> Option<Save> {
    let host_el = root.child("player")?;
    let locations: Vec<El<'_, '_>> = root
        .child("locations")
        .into_iter()
        .flat_map(|l| l.children())
        .take(MAX_LIST)
        .collect();
    let location = |kind: &str| {
        locations
            .iter()
            .copied()
            .find(|l| l.xsi_type().is_some_and(|t| t == kind))
    };

    // Farmhands: 1.6 keeps them in `farmhands`, older saves in their cabin.
    let mut farmer_els = vec![host_el];
    if let Some(list) = root.child("farmhands") {
        farmer_els.extend(list.children_named("Farmer"));
    } else {
        for loc in &locations {
            for building in buildings_of(*loc) {
                if let Some(hand) = building.child("indoors").and_then(|i| i.child("farmhand")) {
                    farmer_els.push(hand);
                }
            }
        }
    }
    farmer_els.truncate(MAX_PLAYERS);
    let root_stats = root.child("stats");
    let players: Vec<Player> = farmer_els
        .iter()
        .enumerate()
        .map(|(i, el)| farmer::read_player(*el, i as u32, root_stats.filter(|_| i == 0)))
        .collect();
    // Multiplayer ids only map children and farmer friendships to players.
    let ids: BTreeMap<String, u32> = farmer_els
        .iter()
        .enumerate()
        .filter_map(|(i, el)| Some((text(*el, "UniqueMultiplayerID")?, i as u32)))
        .collect();

    let host = players.first()?;
    let mail: BTreeSet<&str> = host
        .flags
        .mail_received
        .iter()
        .map(String::as_str)
        .collect();
    let events: BTreeSet<&str> = host.flags.events_seen.iter().map(String::as_str).collect();

    let farm = read_farm(root, &locations, host, &ids);
    let world = read_world(root, location, &mail, &events, &ids);
    let perfection = perfection(&players, &farm, &world);
    let grandpa = grandpa(host, &farm, &world, &mail, &events, &ids, root);

    let game_version = text(root, "gameVersion").or_else(|| host.game_version.clone());
    let unknown_location_types: BTreeSet<String> = locations
        .iter()
        .filter_map(|l| l.xsi_type())
        .filter(|t| !KNOWN_LOCATION_TYPES.contains(&t.as_ref()))
        .map(|t| super::read::cap(&t))
        .take(256)
        .collect();

    let game_id: Option<String> = text(root, "uniqueIDForThisGame");
    let folder = file.parent_dir().rsplit('/').next().unwrap_or("");
    let checks = SaveChecks {
        date_matches_days_played: farm
            .date
            .as_ref()
            .zip(farm.days_played)
            .map(|(date, days)| date.total_days == days),
        backup_is_older: None,
        folder_matches_game_id: game_id
            .as_ref()
            .filter(|_| !folder.is_empty())
            .map(|id| folder.rsplit_once('_').is_some_and(|(_, tail)| tail == id)),
        walnuts_in_hand_fit_found: world
            .walnuts
            .found
            .zip(world.walnuts.in_hand)
            .map(|(found, hand)| hand <= found),
        money_within_earnings: host
            .wallet
            .money
            .zip(host.wallet.total_money_earned)
            .map(|(money, earned)| money <= i64::from(earned) + STARTING_GOLD),
        play_time_fits_days: farm
            .days_played
            .filter(|days| *days > 1)
            .zip(host.play_time_seconds)
            .map(|(days, seconds)| seconds >= u64::from(days) * MIN_SECONDS_PER_DAY),
    };

    Some(Save {
        file: file.relative_path.clone(),
        source,
        file_modified_at_ms: file.modified_at_ms,
        saved_at_ms: host.saved_at_ms,
        format: Format {
            era: super::era(game_version.as_deref(), root),
            file_bytes: file.size,
            element_count: u32::try_from(element_count).unwrap_or(u32::MAX),
            has_save_game_info: false,
            save_game_info_matches: None,
            unknown_location_types: unknown_location_types.into_iter().collect(),
        },
        game_version,
        farm: Some(farm),
        world: Some(world),
        storage: Some(super::storage::read(root, &locations)),
        production: Some(super::production::read(&locations)),
        perfection: Some(perfection),
        grandpa: Some(grandpa),
        backup: None,
        checks,
        players,
    })
}

fn buildings_of<'d, 'a>(location: El<'d, 'a>) -> impl Iterator<Item = El<'d, 'a>> + use<'d, 'a> {
    location
        .child("buildings")
        .into_iter()
        .flat_map(|b| b.children_named("Building"))
        .take(MAX_LIST)
}

/// Every NPC on the map and inside its buildings.
fn characters_of<'d, 'a>(location: El<'d, 'a>) -> Vec<El<'d, 'a>> {
    let mut out: Vec<El<'d, 'a>> = location
        .child("characters")
        .into_iter()
        .flat_map(|c| c.children())
        .take(MAX_LIST)
        .collect();
    for building in buildings_of(location) {
        if let Some(chars) = building
            .child("indoors")
            .and_then(|i| i.child("characters"))
        {
            out.extend(chars.children().take(MAX_LIST));
        }
    }
    out
}

fn read_farm(
    root: El<'_, '_>,
    locations: &[El<'_, '_>],
    host: &Player,
    ids: &BTreeMap<String, u32>,
) -> Farm {
    let farm_loc = locations
        .iter()
        .copied()
        .find(|l| l.xsi_type().is_some_and(|t| t == "Farm"));
    let type_id: Option<i64> = num(root, "whichFarm");

    // Buildings anywhere (the farm, and the island farm in 1.6).
    let mut buildings: BTreeMap<String, (u32, u32)> = BTreeMap::new();
    let mut animals: BTreeMap<String, AnimalAcc> = BTreeMap::new();
    let mut pets = Vec::new();
    let mut horses = 0u32;
    let mut children = Vec::new();
    for loc in locations {
        for building in buildings_of(*loc) {
            if let Some(kind) = text(building, "buildingType") {
                let entry = buildings.entry(kind).or_insert((0, 0));
                entry.0 += 1;
                let building_now = num::<i64>(building, "daysOfConstructionLeft").unwrap_or(0) > 0
                    || num::<i64>(building, "daysUntilUpgrade").unwrap_or(0) > 0;
                if building_now {
                    entry.1 += 1;
                }
            }
            if let Some(indoors) = building.child("indoors") {
                add_animals(&mut animals, indoors.child("animals"));
            }
        }
        add_animals(&mut animals, loc.child("animals"));
        for npc in characters_of(*loc) {
            let kind = npc.xsi_type().map(|t| t.into_owned()).unwrap_or_default();
            match kind.as_str() {
                "Cat" | "Dog" | "Pet" if pets.len() < 256 => {
                    pets.push(Pet {
                        kind: text(npc, "petType").unwrap_or_else(|| kind.clone()),
                        breed: text(npc, "whichBreed"),
                        friendship: num(npc, "friendshipTowardFarmer"),
                        times_pet: num(npc, "timesPet"),
                    });
                }
                "Horse" => horses = horses.saturating_add(1),
                "Child" if children.len() < 256 => {
                    children.push(Child {
                        name: text(npc, "name"),
                        age: num(npc, "age"),
                        days_old: num(npc, "daysOld"),
                        parent: text(npc, "idOfParent").and_then(|id| ids.get(&id).copied()),
                    });
                }
                _ => {}
            }
        }
    }

    let obelisks: Vec<&'static str> = OBELISKS
        .iter()
        .filter(|name| buildings.contains_key(**name))
        .copied()
        .collect();
    let gold_clock = buildings.contains_key("Gold Clock");
    let building_total = buildings.values().map(|(count, _)| *count).sum();
    let animal_total = animals.values().map(|a| a.count).sum();

    let weather = Weather {
        raining: flag(root, "isRaining"),
        snowing: flag(root, "isSnowing"),
        lightning: flag(root, "isLightning"),
        debris: flag(root, "isDebrisWeather"),
        green_rain: super::read::dict(root.child("locationWeather"))
            .find(|(key, _)| own_text(*key).as_deref() == Some("Default"))
            .and_then(|(_, value)| {
                flag(value, "isGreenRain").or_else(|| flag(value, "IsGreenRain"))
            }),
        tomorrow: text(root, "weatherForTomorrow"),
    };

    Farm {
        name: host_farm_name(root),
        farm_type: type_id
            .and_then(|id| usize::try_from(id).ok())
            .map(|id| tables::FARM_TYPES.get(id).copied().unwrap_or("custom")),
        type_id,
        mod_farm: text(root, "whichModFarm"),
        date: GameDate::from_parts(
            num(root, "year"),
            text(root, "currentSeason").map(|s| season_index(&s)),
            num(root, "dayOfMonth"),
        ),
        days_played: farmer::stat(&host.stats, "daysPlayed"),
        daily_luck: num::<f64>(root, "dailyLuck").filter(|l| l.is_finite() && l.abs() <= 1.0),
        weather,
        grandpa_candles: farm_loc.and_then(|f| num(f, "grandpaScore")),
        farm_cave_ready: farm_loc.and_then(|f| flag(f, "farmCaveReady")),
        hay: farm_loc.and_then(|f| num(f, "piecesOfHay")),
        buildings: buildings
            .into_iter()
            .map(
                |(building_type, (count, under_construction))| BuildingCount {
                    building_type: super::read::cap(&building_type),
                    count,
                    under_construction,
                },
            )
            .collect(),
        building_total,
        obelisks,
        gold_clock,
        animals: animals
            .into_iter()
            .map(|(animal_type, acc)| AnimalGroup {
                average_friendship: (acc.friendship / u64::from(acc.count.max(1))) as u32,
                average_happiness: (acc.happiness / u64::from(acc.count.max(1))) as u32,
                animal_type: super::read::cap(&animal_type),
                count: acc.count,
                max_hearts: acc.max_hearts,
                golden_crackers: acc.crackers,
            })
            .collect(),
        animal_total,
        pets,
        horses,
        children,
        constructed_buildings: strings(root.child("constructedBuildings"), 1024),
    }
}

fn host_farm_name(root: El<'_, '_>) -> Option<String> {
    root.child("player").and_then(|p| text(p, "farmName"))
}

#[derive(Default)]
struct AnimalAcc {
    count: u32,
    friendship: u64,
    happiness: u64,
    max_hearts: u32,
    crackers: u32,
}

fn add_animals(acc: &mut BTreeMap<String, AnimalAcc>, list: Option<El<'_, '_>>) {
    for (_, animal) in dict(list).take(MAX_LIST) {
        let kind = text(animal, "type").unwrap_or_else(|| "unknown".to_owned());
        let friendship: i64 = num(animal, "friendshipTowardFarmer").unwrap_or(0);
        let happiness: i64 = num(animal, "happiness").unwrap_or(0);
        let entry = acc.entry(kind).or_default();
        entry.count = entry.count.saturating_add(1);
        entry.friendship += u64::try_from(friendship.clamp(0, 1000)).unwrap_or(0);
        entry.happiness += u64::try_from(happiness.clamp(0, 255)).unwrap_or(0);
        if friendship >= 1000 {
            entry.max_hearts += 1;
        }
        if flag(animal, "hasEatenAnimalCracker") == Some(true) {
            entry.crackers += 1;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn read_world<'d, 'a>(
    root: El<'d, 'a>,
    location: impl Fn(&str) -> Option<El<'d, 'a>>,
    mail: &BTreeSet<&str>,
    events: &BTreeSet<&str>,
    ids: &BTreeMap<String, u32>,
) -> World {
    let cc = location("CommunityCenter");
    let community_center = read_community_center(root, cc, mail, events);

    let museum_items: Vec<MuseumPiece> =
        dict(location("LibraryMuseum").and_then(|m| m.child("museumPieces")))
            .filter_map(|(key, value)| {
                let id = own_text(value)?;
                Some(MuseumPiece {
                    name: super::read::object_name(&id),
                    id,
                    tile: super::storage::tile_of(key),
                })
            })
            .take(MAX_LIST)
            .collect();
    let museum = Museum {
        donated: museum_items.len() as u32,
        items: museum_items,
    };

    let walnuts = Walnuts {
        found: num(root, "goldenWalnutsFound"),
        in_hand: num(root, "goldenWalnuts"),
        collected: strings(root.child("collectedNutTracker"), 1024),
        limited_drops: string_num_dict(root.child("limitedNutDrops"), 256)
            .into_iter()
            .map(|(name, count)| NameCount { name, count })
            .collect(),
        buried_found: strings(root.child("foundBuriedNuts"), 1024),
        golden_coconut_cracked: flag(root, "goldenCoconutCracked"),
        golden_parrot_activated: flag(root, "activatedGoldenParrot"),
    };

    let upgrades: Vec<(&'static str, u32)> = tables::ISLAND_UPGRADES
        .iter()
        .filter(|(flag, _, _)| mail.contains(flag))
        .map(|(_, id, cost)| (*id, *cost))
        .collect();
    let mut island_flags = Vec::new();
    for (kind, field) in ISLAND_FLAGS {
        if location(kind).and_then(|l| flag(l, field)) == Some(true) {
            island_flags.push(format!("{kind}.{field}"));
        }
    }
    let island = Island {
        walnuts_spent: upgrades.iter().map(|(_, cost)| cost).sum(),
        upgrades: upgrades.into_iter().map(|(id, _)| id).collect(),
        field_office_pieces: flags(
            location("IslandFieldOffice").and_then(|l| l.child("piecesDonated")),
            64,
        )
        .iter()
        .filter(|b| **b)
        .count() as u32,
        gourmand_requests: location("IslandFarmCave")
            .and_then(|l| num(l, "gourmandRequestsFulfilled")),
        flags: island_flags,
    };

    let completed = strings(root.child("completedSpecialOrders"), 1024);
    let special_orders = SpecialOrders {
        town_completed: tables::TOWN_SPECIAL_ORDERS
            .iter()
            .filter(|id| completed.iter().any(|c| c == *id))
            .count() as u32,
        qi_completed: tables::QI_SPECIAL_ORDERS
            .iter()
            .filter(|id| completed.iter().any(|c| c == *id))
            .count() as u32,
        completed,
        active: root
            .child("specialOrders")
            .into_iter()
            .flat_map(|s| s.children_named("SpecialOrder"))
            .take(64)
            .filter_map(|order| {
                Some(ActiveOrder {
                    key: text(order, "questKey")?,
                    state: text(order, "questState"),
                    order_type: text(order, "orderType"),
                    due_day: num(order, "dueDate"),
                })
            })
            .collect(),
    };

    let mut mine_totals = [0i64; 4];
    let mine_changes = dict(root.child("mine_permanentMineChanges")).take(100_000);
    let mut floors_changed = 0u32;
    let mut floors = Vec::new();
    for (key, info) in mine_changes {
        floors_changed += 1;
        let mut values = [0i64; 4];
        for ((total, value), field) in mine_totals.iter_mut().zip(values.iter_mut()).zip([
            "chestsLeft",
            "coalCartsLeft",
            "elevator",
            "platformContainersLeft",
        ]) {
            *value = num::<i64>(info, field).unwrap_or(0);
            *total = total.saturating_add(*value);
        }
        if let (Some(floor), true) = (own_num::<i64>(key), floors.len() < MAX_LIST) {
            let [
                chests_left,
                coal_carts_left,
                elevator,
                platform_containers_left,
            ] = values;
            floors.push(MineFloor {
                floor,
                chests_left,
                coal_carts_left,
                elevator,
                platform_containers_left,
            });
        }
    }
    let [
        chests_left_total,
        coal_carts_left_total,
        elevator_total,
        platform_containers_left_total,
    ] = mine_totals;
    let mines = WorldMines {
        lowest_level_reached: num(root, "mine_lowestLevelReached"),
        lowest_level_reached_for_order: num(root, "mine_lowestLevelReachedForOrder"),
        mines_difficulty: num(root, "minesDifficulty"),
        skull_caves_difficulty: num(root, "skullCavesDifficulty"),
        mine_shrine_activated: flag(root, "mineShrineActivated"),
        skull_shrine_activated: flag(root, "skullShrineActivated"),
        floors_changed,
        chests_left_total,
        coal_carts_left_total,
        elevator_total,
        platform_containers_left_total,
        floors,
    };

    let raccoons = Raccoons {
        times_fed: num(root, "timesFedRaccoons"),
        last_bundle_day: num(root, "daysPlayedWhenLastRaccoonBundleWasFinished"),
        stump_fixed: location("Forest").and_then(|f| flag(f, "stumpFixed")),
    };

    let farmer_friendships = dict(root.child("farmerFriendships"))
        .take(MAX_LIST)
        .filter_map(|(key, value)| {
            let a = ids.get(&text(key, "Farmer1")?).copied()?;
            let b = ids.get(&text(key, "Farmer2")?).copied()?;
            let points: i64 = num(value, "Points").unwrap_or(0);
            Some(FarmerFriendship {
                a,
                b,
                points,
                status: text(value, "Status").map(|s| match s.as_str() {
                    "Dating" => "dating",
                    "Engaged" => "engaged",
                    "Married" => "married",
                    "Divorced" => "divorced",
                    _ => "friendly",
                }),
            })
        })
        .collect();

    World {
        community_center,
        museum,
        walnuts,
        island,
        special_orders,
        mines,
        raccoons,
        perfection_waivers: num(root, "perfectionWaivers"),
        farm_perfect: flag(root, "farmPerfect"),
        lost_books_found: num(root, "lostBooksFound"),
        mini_shipping_bins_obtained: num(root, "miniShippingBinsObtained"),
        treasure_totems_used: num(root, "treasureTotemsUsed"),
        garbage_checked_today: root
            .child("checkedGarbage")
            .map_or(0, |c| c.children().take(1024).count() as u32),
        world_state_ids: strings(root.child("worldStateIDs"), MAX_LIST),
        broadcasted_mail: strings(root.child("broadcastedMail"), MAX_LIST),
        junimo_kart_scores: root
            .path(&["junimoKartLeaderboards", "entries"])
            .into_iter()
            .flat_map(|e| e.children())
            .filter_map(|entry| entry.child("score").and_then(|s| num(s, "int")))
            .take(64)
            .collect(),
        minecart_high_score: num(root, "minecartHighScore"),
        highest_player_limit: num(root, "highestPlayerLimit"),
        separate_wallets: root
            .child("player")
            .and_then(|p| flag(p, "useSeparateWallets")),
        farmer_friendships,
        sam_band_name: text(root, "samBandName"),
        elliott_book_name: text(root, "elliottBookName"),
    }
}

fn read_community_center(
    root: El<'_, '_>,
    cc: Option<El<'_, '_>>,
    mail: &BTreeSet<&str>,
    events: &BTreeSet<&str>,
) -> CommunityCenter {
    let areas = flags(cc.and_then(|c| c.child("areasComplete")), 6);
    let joja_member = mail.contains("JojaMember");
    let rooms: Vec<CcRoom> = tables::CC_ROOMS
        .iter()
        .enumerate()
        .map(|(i, (id, cc_flag, joja_flag))| CcRoom {
            id,
            complete: areas.get(i).copied().unwrap_or(false) || mail.contains(cc_flag),
            joja: !joja_flag.is_empty() && mail.contains(joja_flag),
        })
        .collect();
    let rooms_by_bundles = rooms.iter().filter(|r| r.complete && !r.joja).count();

    // Donated slots per bundle id.
    let donated: BTreeMap<i64, Vec<bool>> = dict(cc.and_then(|c| c.child("bundles")))
        .take(256)
        .filter_map(|(key, value)| Some((own_num(key)?, flags(Some(value), 64))))
        .collect();
    let mut bundles = Vec::new();
    for (key, value) in string_num_dict_raw(root.child("bundleData")) {
        let Some((room, id)) = key.split_once('/') else {
            continue;
        };
        let Ok(id) = id.trim().parse::<i64>() else {
            continue;
        };
        let fields: Vec<&str> = value.split('/').collect();
        let slots = donated.get(&id);
        let tokens: Vec<&str> = fields
            .get(2)
            .map(|list| list.split_whitespace().take(3 * 64).collect())
            .unwrap_or_default();
        let bundle_items: Vec<BundleItem> = tokens
            .as_chunks::<3>()
            .0
            .iter()
            .enumerate()
            .filter_map(|(slot, [item, quantity, quality])| {
                Some(BundleItem {
                    slot: slot as u32,
                    id: (*item).to_owned(),
                    name: if *item == "-1" {
                        Some("Gold")
                    } else {
                        super::read::object_name(item)
                    },
                    quantity: quantity.parse().ok()?,
                    quality: quality.parse::<i64>().ok()?.clamp(-1, 4),
                    donated: slots.and_then(|s| s.get(slot)).copied().unwrap_or(false),
                })
            })
            .collect();
        let items = (tokens.len() / 3) as u32;
        let required = fields
            .get(4)
            .and_then(|q| q.trim().parse::<u32>().ok())
            .unwrap_or(items)
            .min(64);
        let filled = slots.map_or(0, |s| {
            s.iter().take(items as usize).filter(|b| **b).count() as u32
        });
        bundles.push(Bundle {
            id,
            room: Some(super::read::cap(room)),
            name: fields.first().map(|name| super::read::cap(name)),
            slots_filled: filled.min(64),
            slots_required: Some(required),
            complete: Some(filled >= required),
            items: bundle_items,
        });
        if bundles.len() >= 256 {
            break;
        }
    }
    // Saves before 1.5 carry no bundle definitions: keep the marked slots.
    if bundles.is_empty() {
        for (id, slots) in &donated {
            let filled = slots.iter().filter(|b| **b).count() as u32;
            bundles.push(Bundle {
                id: *id,
                room: None,
                name: None,
                slots_filled: filled.min(64),
                slots_required: None,
                complete: None,
                items: Vec::new(),
            });
        }
    }

    let rooms_completed = rooms.iter().filter(|r| r.complete || r.joja).count() as u32;
    let route = match (joja_member, rooms_by_bundles > 0) {
        (true, true) => "mixed",
        (true, false) => "joja",
        (false, true) => "community_center",
        (false, false) => "none",
    };
    CommunityCenter {
        route,
        joja_member,
        rooms_completed,
        bundles_completed: bundles.iter().filter(|b| b.complete == Some(true)).count() as u32,
        rooms,
        bundles,
        ceremony_seen: events.contains("191393"),
        joja_ceremony_seen: events.contains("502261"),
        movie_theater: mail.contains("ccMovieTheater") || mail.contains("ccMovieTheaterJoja"),
        stars_on_plaque: cc.and_then(|c| num(c, "numberOfStarsOnPlaque")),
    }
}

/// `bundleData` maps string keys to string values.
fn string_num_dict_raw(el: Option<El<'_, '_>>) -> Vec<(String, String)> {
    dict(el)
        .take(256)
        .filter_map(|(key, value)| Some((own_text(key)?, value.text().into_owned())))
        .collect()
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn perfection(players: &[Player], farm: &Farm, world: &World) -> Perfection {
    let best = |part: fn(&Player) -> f64| players.iter().map(part).fold(0.0_f64, f64::max);
    let shipped = best(|p| f64::from(p.collections.progress.shipped) / 155.0).min(1.0) * 15.0;
    let great_friends =
        best(|p| f64::from(p.collections.progress.great_friends) / 34.0).min(1.0) * 11.0;
    let farmer_level = best(|p| f64::from(p.skills.farmer_level.min(25)) / 25.0) * 5.0;
    let cooking = best(|p| f64::from(p.collections.progress.cooked) / 81.0).min(1.0) * 10.0;
    let crafting = best(|p| f64::from(p.collections.progress.crafted) / 149.0).min(1.0) * 10.0;
    let fish = best(|p| f64::from(p.collections.progress.fish) / 72.0).min(1.0) * 10.0;
    let monster_slayer = if players
        .iter()
        .any(|p| p.monster_slayer.goals_completed >= 12)
    {
        10.0
    } else {
        0.0
    };
    let stardrops = if players
        .iter()
        .any(|p| p.stardrops.count >= 7 || p.stardrops.got_max_stamina)
    {
        10.0
    } else {
        0.0
    };
    let walnuts = world.walnuts.found.unwrap_or(0).clamp(0, 130) as f64 / 130.0 * 5.0;
    let obelisks = farm.obelisks.len().min(4) as f64;
    let gold_clock = if farm.gold_clock { 10.0 } else { 0.0 };
    let waivers = world.perfection_waivers.unwrap_or(0).clamp(0, 100) as f64;
    let earned = (shipped
        + obelisks
        + gold_clock
        + monster_slayer
        + great_friends
        + farmer_level
        + stardrops
        + cooking
        + crafting
        + fish
        + walnuts)
        .min(100.0);
    Perfection {
        percent: round2((earned + waivers).min(100.0)),
        earned_percent: round2(earned),
        shipped: round2(shipped),
        obelisks,
        gold_clock,
        monster_slayer,
        great_friends: round2(great_friends),
        farmer_level: round2(farmer_level),
        stardrops,
        cooking: round2(cooking),
        crafting: round2(crafting),
        fish: round2(fish),
        walnuts: round2(walnuts),
        waivers,
    }
}

#[allow(clippy::too_many_arguments)]
fn grandpa(
    host: &Player,
    farm: &Farm,
    world: &World,
    mail: &BTreeSet<&str>,
    events: &BTreeSet<&str>,
    ids: &BTreeMap<String, u32>,
    root: El<'_, '_>,
) -> Grandpa {
    let mut score = 0u32;
    let earned = host.wallet.total_money_earned.unwrap_or(0);
    score += match earned {
        1_000_000.. => 7,
        500_000.. => 5,
        300_000.. => 4,
        200_000.. => 3,
        100_000.. => 2,
        50_000.. => 1,
        _ => 0,
    };
    for id in [5, 26, 34] {
        if host.achievements.iter().any(|a| a.id == id) {
            score += 1;
        }
    }
    if events.contains("191393") {
        score += 3;
    } else if tables::CC_ROOMS
        .iter()
        .all(|(_, cc_flag, _)| mail.contains(cc_flag))
    {
        score += 1;
    }
    score += u32::from(host.powers.rusty_key) + u32::from(host.powers.skull_key);
    let host_id = root
        .child("player")
        .and_then(|p| text(p, "UniqueMultiplayerID"));
    let married_to_farmer = host_id
        .and_then(|id| ids.get(&id).copied())
        .is_some_and(|me| {
            world
                .farmer_friendships
                .iter()
                .any(|f| (f.a == me || f.b == me) && f.status == Some("married"))
        });
    if (host.spouse.is_some() || married_to_farmer)
        && host.home.house_upgrade_level.unwrap_or(0) >= 2
    {
        score += 1;
    }
    let close_friends = host.friendships.iter().filter(|f| f.points >= 1975).count();
    score += match close_friends {
        10.. => 2,
        5.. => 1,
        _ => 0,
    };
    score += match host.skills.farmer_level {
        25.. => 2,
        15.. => 1,
        _ => 0,
    };
    let pet_love = farm.pets.iter().any(|p| p.friendship.unwrap_or(0) >= 999)
        || mail.contains("petLoveMessage");
    score += u32::from(pet_love);
    Grandpa {
        candles: match score {
            12.. => 4,
            8.. => 3,
            4.. => 2,
            _ => 1,
        },
        score: score.min(21),
    }
}
