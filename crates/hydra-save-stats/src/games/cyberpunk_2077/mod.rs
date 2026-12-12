//! Cyberpunk 2077 (Steam 1091500), base game and Phantom Liberty.
//!
//! Saves live in `<home>/Saved Games/CD Projekt Red/Cyberpunk 2077/`, one
//! folder per save (`ManualSave-3`, `AutoSave-0`, `QuickSave-1`,
//! `PointOfNoReturnSave-0`, `EndGameSave-0`), each with `metadata.9.json`,
//! `screenshot.png` and `sav.dat`.
//!
//! Players keep dozens to hundreds of folders, and a `sav.dat` decompresses to
//! 10-30 MB, so the parser reads every metadata file (a few KB each) but
//! decodes `sav.dat` only for a selection: per playthrough (`playthroughID`)
//! the newest save, the newest point-of-no-return save and the newest
//! end-game save, for the newest `MAX_PLAYTHROUGHS` playthroughs. Inside a
//! `sav.dat` only the chunks under the nodes it reads are decompressed.
//!
//! Format sources (facts only; no code copied from any of them):
//! - RED Modding wiki, "Save file: .dat" (no license stated): header, chunk
//!   table, node table, packed ints, date/time packing.
//! - CyberCAT (github.com/WolvenKit/CyberCAT, MIT): node names, inventory and
//!   item layout, facts tables, time system node.
//! - CyberCAT-SimpleGUI (github.com/Deweh/CyberCAT-SimpleGUI, MIT): where the
//!   2.x editor finds stats, garage and facts; vehicle names; fact names.
//! - WolvenKit (github.com/WolvenKit/WolvenKit, GPL-3.0): read for the 2.x
//!   header, package and `PersistencySystem2` layouts and the RTTI class and
//!   enum names only.
//! - CDPR-Modding-Documentation/Cyberpunk-Tweaks (CDPR tweak sources, no
//!   license file): district and attachment slot record names.
//! - Item, perk and fast-travel names: see `names.rs` (CyberCAT-SimpleGUI,
//!   MIT). The 2.5 `StatsSystem` slices: see `stats.rs`.
//!
//! Every layout was checked against the corpus: all nodes read here frame
//! exactly (item headers match their child nodes, facts are sorted, the
//! garage entry stream ends on the node end).

mod catalog;
mod csav;
mod doc;
mod facts;
mod hash;
mod inventory;
mod metadata;
mod names;
mod package;
mod persistency;
mod stats;
mod systems;
mod tables;
mod text;

use std::collections::{BTreeMap, BTreeSet};

use crate::source::SaveFile;

use doc::{
    Apartment, CatalogItem, Components, ContainerInfo, DistrictActivities, DistrictGigs, Document,
    Ending, Integrity, InventoryItem, InventorySummary, ItemMod, LifePath, Metadata, NodeInfo,
    PhantomLiberty, Profile, Quality, QuestProgress, QuestTitle, Romance, SaveData, SaveEntry,
    Slot, SlotKind, Story, StoryFact, SubInventorySummary, TweakRef, Vehicles,
};
use hash::{tweak_db_id, tweak_name};

pub const GAME: crate::Game = crate::Game {
    slug: "cyberpunk-2077",
    contract_version: 1,
    steam_app_ids: &["1091500"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

const MAX_PLAYTHROUGHS: usize = 8;
const MAX_SAVE_ENTRIES: usize = 512;
/// Per list; the inventory has no item cap, this is a sanity bound.
const MAX_LISTED_ITEMS: usize = 10_000;
const MAX_MODS: usize = 32;
const MAX_EQUIPPED_AREAS: usize = 8;

/// One save folder and its files.
struct Folder<'f> {
    dir: String,
    kind: SlotKind,
    index: u32,
    metadata: Option<(&'f SaveFile, Metadata)>,
    sav: Option<&'f SaveFile>,
}

impl Folder<'_> {
    fn meta(&self) -> Option<&Metadata> {
        self.metadata.as_ref().map(|(_, meta)| meta)
    }

    /// Newest-first sort key: the game's timestamp, else the file time.
    fn time(&self) -> i64 {
        self.meta()
            .and_then(|meta| meta.saved_at_ms)
            .or_else(|| self.sav.and_then(|file| file.modified_at_ms))
            .or_else(|| {
                self.metadata
                    .as_ref()
                    .and_then(|(file, _)| file.modified_at_ms)
            })
            .unwrap_or(i64::MIN)
    }

    fn playthrough(&self) -> String {
        self.meta()
            .and_then(|meta| meta.playthrough_id.clone())
            .unwrap_or_else(|| format!("folder:{}", self.dir))
    }
}

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let mut folders = collect_folders(files);
    if folders.is_empty() {
        return None;
    }
    folders.sort_by_key(|folder| std::cmp::Reverse(folder.time()));

    let selected = select(&folders);
    let mut slots: Vec<Slot> = selected
        .iter()
        .filter_map(|&index| folders.get(index))
        .map(read_slot)
        .collect();
    slots.sort_by_key(|slot| {
        std::cmp::Reverse(
            slot.saved_at_ms
                .or_else(|| slot.metadata.as_ref().and_then(|meta| meta.saved_at_ms))
                .unwrap_or(i64::MIN),
        )
    });

    let saves: Vec<SaveEntry> = folders
        .iter()
        .enumerate()
        .take(MAX_SAVE_ENTRIES)
        .map(|(index, folder)| save_entry(folder, selected.contains(&index)))
        .collect();
    let profile = profile(&folders, &slots);
    let catalog = item_catalog(&slots);
    let quests = quest_titles(&slots);
    serde_json::to_value(Document {
        slots,
        saves,
        profile,
        catalog,
        quests,
    })
    .ok()
}

/// Titles the finished quest ids the slots list, once per document.
fn quest_titles(slots: &[Slot]) -> Vec<QuestTitle> {
    let ids: BTreeSet<&str> = slots
        .iter()
        .filter_map(|slot| slot.metadata.as_ref())
        .flat_map(|meta| meta.finished_quest_ids.iter().map(String::as_str))
        .collect();
    ids.into_iter()
        .filter_map(|id| {
            let titles: Vec<&'static str> = catalog::quest_titles(id).take(16).collect();
            (!titles.is_empty()).then(|| QuestTitle {
                id: id.to_owned(),
                titles,
            })
        })
        .collect()
}

/// Names the item records the slots list, once per document.
fn item_catalog(slots: &[Slot]) -> Vec<CatalogItem> {
    let mut ids = BTreeSet::new();
    for inventory in slots
        .iter()
        .filter_map(|slot| slot.save.as_ref()?.inventory.as_ref())
    {
        for item in inventory.items.iter().chain(&inventory.stash) {
            ids.insert(item.id);
            ids.extend(item.mods.iter().map(|part| part.id));
        }
    }
    ids.into_iter()
        .filter_map(|id| {
            let record = catalog::item(id);
            (record.name.is_some() || record.kind.is_some()).then_some(CatalogItem {
                id,
                name: record.name,
                kind: record.kind,
            })
        })
        .collect()
}

fn collect_folders(files: &[SaveFile]) -> Vec<Folder<'_>> {
    let mut by_dir: BTreeMap<&str, Vec<&SaveFile>> = BTreeMap::new();
    for file in files {
        by_dir.entry(file.parent_dir()).or_default().push(file);
    }
    by_dir
        .into_iter()
        .filter_map(|(dir, files)| {
            let (kind, index) = slot_kind(dir.rsplit('/').next().unwrap_or(dir))?;
            let metadata = files
                .iter()
                .copied()
                .filter(|file| metadata::is_metadata_file(file.file_name()))
                .find_map(|file| metadata::read(file).map(|meta| (file, meta)));
            let sav = files
                .iter()
                .copied()
                .find(|file| file.file_name() == "sav.dat");
            (metadata.is_some() || sav.is_some()).then(|| Folder {
                dir: dir.to_owned(),
                kind,
                index,
                metadata,
                sav,
            })
        })
        .collect()
}

fn slot_kind(folder: &str) -> Option<(SlotKind, u32)> {
    let (prefix, number) = folder.rsplit_once('-')?;
    let index = number.parse().ok()?;
    let kind = match prefix {
        "ManualSave" => SlotKind::Manual,
        "AutoSave" => SlotKind::Auto,
        "QuickSave" => SlotKind::Quick,
        "PointOfNoReturnSave" => SlotKind::PointOfNoReturn,
        "EndGameSave" => SlotKind::EndGame,
        _ => return None,
    };
    Some((kind, index))
}

/// Indexes (into the newest-first `folders`) of the saves to decode.
fn select(folders: &[Folder<'_>]) -> BTreeSet<usize> {
    let mut playthroughs: Vec<String> = Vec::new();
    let mut picked = BTreeSet::new();
    let mut seen: BTreeSet<(String, u8)> = BTreeSet::new();
    for (index, folder) in folders.iter().enumerate() {
        if folder.sav.is_none() {
            continue;
        }
        let playthrough = folder.playthrough();
        if !playthroughs.contains(&playthrough) {
            if playthroughs.len() >= MAX_PLAYTHROUGHS {
                continue;
            }
            playthroughs.push(playthrough.clone());
        }
        // 0: newest of any kind; 1, 2: newest of the two story-end kinds.
        let roles: &[u8] = match folder.kind {
            SlotKind::PointOfNoReturn => &[0, 1],
            SlotKind::EndGame => &[0, 2],
            _ => &[0],
        };
        for &role in roles {
            if seen.insert((playthrough.clone(), role)) {
                picked.insert(index);
            }
        }
    }
    picked
}

fn save_entry(folder: &Folder<'_>, deep: bool) -> SaveEntry {
    let meta = folder.meta();
    SaveEntry {
        folder: folder.dir.clone(),
        kind: folder.kind,
        index: folder.index,
        playthrough_id: meta.and_then(|meta| meta.playthrough_id.clone()),
        saved_at_ms: meta.and_then(|meta| meta.saved_at_ms),
        level: meta.and_then(|meta| meta.level),
        street_cred: meta.and_then(|meta| meta.street_cred),
        play_time_seconds: meta.and_then(|meta| meta.play_time_seconds),
        game_version: meta.and_then(|meta| meta.game_version),
        finished_quests: meta.map(|meta| meta.finished_quests.total),
        file_size_matches: meta
            .and_then(|meta| meta.file_size)
            .zip(folder.sav.map(|file| file.size))
            .map(|(expected, actual)| expected == actual),
        deep,
    }
}

fn read_slot(folder: &Folder<'_>) -> Slot {
    let metadata = folder.meta().cloned();
    let file = folder
        .sav
        .or(folder.metadata.as_ref().map(|(file, _)| *file))
        .map_or_else(|| folder.dir.clone(), |file| file.relative_path.clone());
    let save = folder
        .sav
        .and_then(|file| Some((file.read().ok()?, file.size)))
        .and_then(|(raw, size)| read_save(&raw, size, metadata.as_ref()));
    Slot {
        file,
        folder: folder.dir.clone(),
        kind: folder.kind,
        index: folder.index,
        saved_at_ms: save
            .as_ref()
            .and_then(|save| save.1)
            .or_else(|| metadata.as_ref().and_then(|meta| meta.saved_at_ms)),
        metadata,
        save: save.map(|save| save.0),
    }
}

/// Decodes one `sav.dat`; also returns the header's save time.
fn read_save(raw: &[u8], size: u64, meta: Option<&Metadata>) -> Option<(SaveData, Option<i64>)> {
    let mut save = csav::Container::open(raw)?;
    let header = save.header.clone();
    let saved_at = header.saved_at_ms();
    let mut data = SaveData {
        container: container_info(&save),
        ..SaveData::default()
    };
    let mut integrity = Integrity::default();
    let modern = header.game_version >= 2000;
    let mut equipped = Vec::new();

    if let Some(node) = save
        .find("ScriptableSystemsContainer")
        .and_then(|index| save.node_data(index))
        && let Some(systems) = systems::Systems::parse(&node)
    {
        data.character = systems.character(modern);
        data.combat = systems.combat();
        data.equipment = systems.equipment();
        data.crafting = systems.crafting();
        data.world = Some(systems.world());
        equipped = systems.equipped_items();
    }

    // Item tiers and upgrades; the 1.x stats layout is not read.
    let item_stats = if modern {
        save.find("StatsSystem")
            .and_then(|index| save.node_data(index))
            .and_then(|node| stats::read(&node))
    } else {
        None
    };
    integrity.stats_walked = item_stats.as_ref().map(|stats| stats.walked);

    if let Some(inventory) = inventory::read(&mut save) {
        integrity.inventory_consistent = Some(inventory.consistent);
        let lister = Lister {
            stats: item_stats.as_ref(),
            equipped: &equipped,
            modern,
        };
        let (money, summary) = summarize_inventory(&inventory, &lister);
        data.money = money;
        data.inventory = Some(summary);
    }

    if let Some(facts) = facts::read(&mut save) {
        integrity.facts_sorted = Some(facts.sorted);
        data.story = Some(story(&facts));
        if let Some(combat) = data.combat.as_mut() {
            combat.melee_combo_finisher_hits = facts.get("gmpl_npc_hit_by_melee_combofinal");
            combat.guard_breaks = facts.get("gmpl_npc_guardbreak");
            combat.dodges = facts.get("gmpl_player_dodged");
        }
    }

    if let Some(node) = save
        .find("PersistencySystem2")
        .and_then(|index| save.node_data(index))
        && let Some(garage) = persistency::read_garage(&node)
    {
        integrity.persistency_walked = Some(garage.entries_walked);
        // The game can list one vehicle twice; count each record once.
        let records: BTreeSet<u64> = garage
            .vehicles
            .iter()
            .map(|vehicle| vehicle.record)
            .filter(|&record| record != 0)
            .collect();
        let owned: Vec<TweakRef> = records
            .into_iter()
            .map(|record| TweakRef {
                id: record,
                name: tweak_name(record, tables::VEHICLES),
            })
            .collect();
        data.vehicles = Some(Vehicles {
            count: u32::try_from(owned.len()).unwrap_or(u32::MAX),
            owned,
        });
    }

    data.achievements = save
        .find("AchievementSystem")
        .and_then(|index| save.node_data(index))
        .and_then(|node| systems::achievements(&node));
    data.arcade_high_scores = save
        .find("ArcadeSystem")
        .and_then(|index| save.node_data(index))
        .and_then(|node| systems::arcade(&node));
    if let Some(time) = save
        .find("TimeSystem")
        .and_then(|index| save.child(index, "\"Core\""))
        .and_then(|index| save.node_data(index))
        .and_then(|node| systems::game_time(&node))
        && let Some(world) = data.world.as_mut()
    {
        world.game_time_seconds = Some(time);
    }

    let checks = &save.checks;
    integrity.chunks_contiguous = checks.chunks_contiguous;
    integrity.node_table_exact = checks.node_table_exact;
    integrity.nodes_in_bounds = checks.nodes_in_bounds;
    integrity.chunks_decoded = checks.chunks_decoded;
    integrity.bad_chunks = checks.bad_chunks;
    integrity.nodes_read = checks.nodes_read;
    integrity.bad_node_ids = checks.bad_node_ids;
    if let Some(meta) = meta {
        integrity.metadata_file_size_matches = meta.file_size.map(|expected| expected == size);
        integrity.metadata_versions_match = match (meta.save_version, meta.game_version) {
            (Some(save_version), Some(game_version)) => {
                Some(save_version == header.save_version && game_version == header.game_version)
            }
            _ => None,
        };
        integrity.metadata_time_matches = match (meta.saved_at_ms, saved_at) {
            // The metadata clock has whole seconds; the header has millis.
            (Some(meta_time), Some(header_time)) => {
                Some(meta_time == header_time - header_time.rem_euclid(1000))
            }
            _ => None,
        };
        let character = data.character.as_ref();
        integrity.metadata_level_matches = character
            .and_then(|character| character.level)
            .zip(meta.level)
            .map(|(save_level, meta_level)| save_level == meta_level);
        integrity.metadata_attributes_match = character.map(|character| {
            let (save, meta) = (character.attributes, meta.attributes);
            save.body == meta.body
                && save.reflexes == meta.reflexes
                && save.technical_ability == meta.technical_ability
                && save.intelligence == meta.intelligence
                && save.cool == meta.cool
        });
        integrity.metadata_street_cred_matches = character
            .and_then(|character| character.street_cred)
            .zip(meta.street_cred)
            .map(|(save_cred, meta_cred)| save_cred == meta_cred);
    }
    integrity.attribute_points_consistent = data
        .character
        .as_ref()
        .filter(|_| header.game_version >= 2000)
        .and_then(attribute_points_consistent);
    data.integrity = integrity;
    Some((data, saved_at))
}

fn attribute_points_consistent(character: &doc::Character) -> Option<bool> {
    let attributes = character.attributes;
    let total = [
        attributes.body?,
        attributes.reflexes?,
        attributes.technical_ability?,
        attributes.intelligence?,
        attributes.cool?,
    ]
    .iter()
    .map(|&value| i64::from(value))
    .sum::<i64>();
    let unspent = character
        .attribute_points
        .map_or(0, |points| points.unspent);
    Some(total + unspent == i64::from(character.level?) + 21)
}

fn container_info(save: &csav::Container<'_>) -> ContainerInfo {
    let header = &save.header;
    ContainerInfo {
        save_version: header.save_version,
        game_version: header.game_version,
        game_version_label: tables::game_version_label(header.game_version),
        archive_version: header.archive_version,
        game_definition: Some(header.game_definition.clone()).filter(|path| !path.is_empty()),
        compressed_bytes: save.compressed_len() as u64,
        decompressed_bytes: save.data_len as u64,
        chunk_count: u32::try_from(save.chunk_count()).unwrap_or(u32::MAX),
        node_count: u32::try_from(save.nodes.len()).unwrap_or(u32::MAX),
        nodes: save
            .roots()
            .into_iter()
            .filter_map(|index| {
                let node = save.nodes.get(index)?;
                Some(NodeInfo {
                    name: node.name.clone(),
                    size: node.size as u64,
                    children: u32::try_from(save.children(index).len()).unwrap_or(u32::MAX),
                })
            })
            .collect(),
    }
}

/// Turns inventory entries into document items.
struct Lister<'s> {
    stats: Option<&'s stats::Stats>,
    equipped: &'s [(u64, u32, String)],
    /// 2.0+: the item tables describe 2.x records, so tiers are only given
    /// for 2.0+ saves.
    modern: bool,
}

impl Lister<'_> {
    fn item(&self, item: &inventory::Item) -> InventoryItem {
        let record = catalog::item(item.tweak);
        let saved = self
            .stats
            .filter(|_| item.gear)
            .and_then(|stats| stats.items.get(&(item.tweak, item.seed)))
            .copied()
            .unwrap_or_default();
        let mut mods = Vec::new();
        let mut iconic = false;
        for part in &item.parts {
            let slot = catalog::attachment_slot(part.slot);
            // The iconic mod is fixed per weapon record; the flag says enough.
            if slot.is_some_and(|slot| tables::ICONIC_SLOTS.contains(&slot)) {
                iconic = true;
                continue;
            }
            if part.tweak == 0
                || slot.is_some_and(|slot| tables::FIXED_PART_SLOTS.contains(&slot))
                || mods.len() >= MAX_MODS
            {
                continue;
            }
            mods.push(ItemMod {
                slot,
                slot_id: slot.is_none().then_some(part.slot),
                id: part.tweak,
            });
        }
        // A fixed tier plus the constant tier modifiers (upgrades); the game
        // caps Quality at 4 and IsItemPlus at 2.
        let tier =
            record
                .quality
                .filter(|_| self.modern && !saved.rolled)
                .map(|(quality, plus)| {
                    let base = Quality::ALL
                        .iter()
                        .position(|&known| known == quality)
                        .unwrap_or(0);
                    let quality = (base as f32 + saved.quality).round().clamp(0.0, 4.0) as usize;
                    let plus = (f32::from(plus) + saved.plus).round().clamp(0.0, 2.0) as u8;
                    (
                        Quality::ALL
                            .get(quality)
                            .copied()
                            .unwrap_or(Quality::Common),
                        plus,
                    )
                });
        let upgrades = saved.upgrades.round();
        InventoryItem {
            id: item.tweak,
            quantity: item.quantity,
            quality: tier.map(|(quality, _)| quality),
            plus: tier.map(|(_, plus)| plus).filter(|&plus| plus > 0),
            upgrades: (upgrades >= 1.0).then(|| upgrades.min(u32::MAX as f32) as u32),
            iconic,
            crafted: saved.crafted,
            quest: item.quest,
            equipped: self
                .equipped
                .iter()
                .filter(|(id, seed, _)| *id == item.tweak && *seed == item.seed)
                .map(|(_, _, area)| area.clone())
                .take(MAX_EQUIPPED_AREAS)
                .collect(),
            mods,
        }
    }
}

fn summarize_inventory(
    inventory: &inventory::Inventory,
    lister: &Lister<'_>,
) -> (Option<u64>, InventorySummary) {
    let money_id = tweak_db_id(tables::MONEY);
    let component_ids = tables::COMPONENTS.map(tweak_db_id);
    let mut money = None;
    let mut components = [0u64; 12];
    if inventory
        .subs
        .iter()
        .any(|sub| tables::sub_inventory_role(sub.id) == Some("player"))
    {
        // No eurodollar stack means zero eurodollars.
        money = Some(0);
    }
    let mut summary = InventorySummary::default();
    for sub in &inventory.subs {
        let role = tables::sub_inventory_role(sub.id);
        let count = u32::try_from(sub.items.len()).unwrap_or(u32::MAX);
        match role {
            Some("player") => {
                summary.player_items = summary.player_items.saturating_add(count);
                for item in &sub.items {
                    if item.tweak == money_id {
                        money = Some(money.unwrap_or(0) + u64::from(item.quantity));
                    }
                    if let Some(slot) = component_ids.iter().position(|&id| id == item.tweak)
                        && let Some(total) = components.get_mut(slot)
                    {
                        *total += u64::from(item.quantity);
                    }
                    summary.gear_items += u32::from(item.gear);
                    summary.stack_items += u32::from(item.stacks);
                    summary.quest_items += u32::from(item.quest);
                    if summary.items.len() < MAX_LISTED_ITEMS {
                        summary.items.push(lister.item(item));
                    }
                }
            }
            Some("stash") => {
                summary.stash_items = summary.stash_items.saturating_add(count);
                for item in sub.items.iter().take(MAX_LISTED_ITEMS) {
                    if summary.stash.len() < MAX_LISTED_ITEMS {
                        summary.stash.push(lister.item(item));
                    }
                }
            }
            _ => {}
        }
        summary.sub_inventories.push(SubInventorySummary {
            id: sub.id.to_string(),
            role,
            items: count,
        });
    }
    let [
        item_t1,
        item_t2,
        item_t3,
        item_t4,
        item_t5,
        upgrade_t3,
        upgrade_t4,
        upgrade_t5,
        quickhack_t2,
        quickhack_t3,
        quickhack_t4,
        quickhack_t5,
    ] = components;
    summary.components = Components {
        item_t1,
        item_t2,
        item_t3,
        item_t4,
        item_t5,
        upgrade_t3,
        upgrade_t4,
        upgrade_t5,
        quickhack_t2,
        quickhack_t3,
        quickhack_t4,
        quickhack_t5,
    };
    (money, summary)
}

fn story(facts: &facts::Facts) -> Story {
    let mut endings = Vec::new();
    for (fact, ending) in [
        ("q201_done", Ending::TheDevil),
        ("q202_done", Ending::TheStar),
        ("q203_done", Ending::TheSun),
        ("q204_done", Ending::Temperance),
        ("q307_done", Ending::TheTower),
        ("q115_suicide_ending", Ending::PathOfLeastResistance),
    ] {
        if facts.is_set(fact) {
            endings.push(ending);
        }
    }
    let done = |quest: &str| facts.is_set(&format!("{quest}_done"));
    let apartments = [
        ("dlc6_apart_wat_nid_purchased", Apartment::Northside),
        ("dlc6_apart_wbr_jpn_purchased", Apartment::Japantown),
        ("dlc6_apart_hey_gle_purchased", Apartment::Glen),
        ("dlc6_apart_cct_dtn_purchased", Apartment::CorpoPlaza),
    ]
    .into_iter()
    .filter(|(fact, _)| facts.is_set(fact))
    .map(|(_, apartment)| apartment)
    .collect();
    let life_path = if facts.is_set("q000_corpo_background") {
        Some(LifePath::Corpo)
    } else if facts.is_set("q000_nomad_background") {
        Some(LifePath::Nomad)
    } else if facts.is_set("q000_street_kid_background") {
        Some(LifePath::StreetKid)
    } else {
        None
    };
    let romances = [
        ("sq030_judy_lover", Romance::Judy),
        ("sq027_panam_lover", Romance::Panam),
        ("sq029_river_lover", Romance::River),
        ("sq028_kerry_lover", Romance::Kerry),
    ]
    .into_iter()
    .filter(|(fact, _)| facts.is_set(fact))
    .map(|(_, romance)| romance)
    .collect();
    let choices = tables::STORY_FACTS
        .iter()
        .filter_map(|&name| {
            let value = facts.get(name).filter(|&value| value != 0)?;
            Some(StoryFact { name, value })
        })
        .collect();
    Story {
        fact_count: u32::try_from(facts.len()).unwrap_or(u32::MAX),
        fact_tables: u32::try_from(facts.tables).unwrap_or(u32::MAX),
        point_of_no_return_reached: facts.is_set("q115_done")
            || facts.is_set("loaded_ponr_save")
            || !endings.is_empty(),
        endings,
        main_jobs_done: u32::try_from(
            tables::BASE_MAIN_JOBS
                .iter()
                .filter(|quest| done(quest))
                .count(),
        )
        .unwrap_or(0),
        phantom_liberty: PhantomLiberty {
            installed: facts.is_set("ep1_installed"),
            active: facts.is_set("ep1_active"),
            main_jobs_done: u32::try_from(
                tables::EXPANSION_MAIN_JOBS
                    .iter()
                    .filter(|quest| done(quest))
                    .count(),
            )
            .unwrap_or(0),
            // q305 and q306 are the two branch finales; q307 is the Tower epilogue.
            finished: facts.is_set("q305_done")
                || facts.is_set("q306_done")
                || facts.is_set("q307_done"),
        },
        apartments_bought: apartments,
        cyberpsychos_killed: facts.get("ow_psychos_killed"),
        cyberpsychos_done: facts.get("ow_psychos_done"),
        gigs: district_gigs(facts),
        district_activities: district_activities(facts),
        tarot_graffiti: facts.get("mq033_grafitti_counter"),
        cars_bought: facts.get("carbought_counter"),
        courier_jobs_done: facts.get("courier_missions_done"),
        ripperdocs_visited: facts.get("number_of_ripperdocs_visited"),
        life_path,
        romances,
        choices,
    }
}

fn district_gigs(facts: &facts::Facts) -> Option<DistrictGigs> {
    let gigs = DistrictGigs {
        watson: facts.get("wat_sts_counter"),
        westbrook: facts.get("wbr_sts_counter"),
        city_center: facts.get("cct_sts_counter"),
        heywood: facts.get("hey_sts_counter"),
        santo_domingo: facts.get("std_sts_counter"),
        badlands: facts.get("bls_sts_counter"),
        dogtown: facts.get("ep1_sts_counter"),
    };
    [
        gigs.watson,
        gigs.westbrook,
        gigs.city_center,
        gigs.heywood,
        gigs.santo_domingo,
        gigs.badlands,
        gigs.dogtown,
    ]
    .iter()
    .any(Option::is_some)
    .then_some(gigs)
}

fn district_activities(facts: &facts::Facts) -> Option<DistrictActivities> {
    let counts = DistrictActivities {
        watson: facts.get("wat_achievement"),
        westbrook: facts.get("wbr_achievement"),
        city_center: facts.get("cct_achievement"),
        heywood: facts.get("hey_achievement"),
        santo_domingo: facts.get("std_achievement"),
        badlands: facts.get("bls_achievement"),
        pacifica: facts.get("pac_achievement"),
    };
    [
        counts.watson,
        counts.westbrook,
        counts.city_center,
        counts.heywood,
        counts.santo_domingo,
        counts.badlands,
        counts.pacifica,
    ]
    .iter()
    .any(Option::is_some)
    .then_some(counts)
}

fn profile(folders: &[Folder<'_>], slots: &[Slot]) -> Profile {
    let metas: Vec<&Metadata> = folders.iter().filter_map(Folder::meta).collect();
    let playthroughs: BTreeSet<String> = folders.iter().map(Folder::playthrough).collect();
    let mut quests: BTreeSet<&str> = BTreeSet::new();
    for meta in &metas {
        quests.extend(meta.finished_quest_ids.iter().map(String::as_str));
    }
    let mut endings: BTreeSet<Ending> = BTreeSet::new();
    // The epilogue quests are in the finished list of every save made after them.
    for (quest, ending) in [
        ("q201", Ending::TheDevil),
        ("q202", Ending::TheStar),
        ("q203", Ending::TheSun),
        ("q204", Ending::Temperance),
        ("q307", Ending::TheTower),
    ] {
        if quests.contains(quest) {
            endings.insert(ending);
        }
    }
    for slot in slots {
        if let Some(story) = slot.save.as_ref().and_then(|save| save.story.as_ref()) {
            endings.extend(story.endings.iter().copied());
        }
    }
    Profile {
        save_count: u32::try_from(folders.len()).unwrap_or(u32::MAX),
        playthrough_count: u32::try_from(playthroughs.len()).unwrap_or(u32::MAX),
        max_level: metas.iter().filter_map(|meta| meta.level).max(),
        max_street_cred: metas.iter().filter_map(|meta| meta.street_cred).max(),
        max_play_time_seconds: metas.iter().filter_map(|meta| meta.play_time_seconds).max(),
        distinct_finished_quests: QuestProgress::from_ids(
            quests.iter().copied(),
            tables::classify_quest,
        ),
        endings: endings.into_iter().collect(),
        max_money: slots
            .iter()
            .filter_map(|slot| slot.save.as_ref()?.money)
            .max(),
        latest_game_version: metas.iter().filter_map(|meta| meta.game_version).max(),
        phantom_liberty: metas
            .iter()
            .any(|meta| meta.expansions.iter().any(|id| id == "ep1")),
        modded: metas.iter().any(|meta| meta.is_modded == Some(true)),
    }
}
