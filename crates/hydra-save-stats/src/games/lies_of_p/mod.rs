//! Lies of P (Neowiz / Round8 Studio, Unreal Engine 4.27).
//!
//! Saves live in `<install>/LiesofP/Saved/SaveGames/<steam id>/`, all plain
//! GVAS files (no compression, encryption or checksum):
//! - `SaveData-<n>_Character_<k>.sav` (`/Script/ProjectP.LCharacterSaveGame`):
//!   character `<n>`. The game alternates between two copies `<k>` = 1, 2;
//!   the newer one (by `UtcDateTime`) is the live save.
//! - `Account_<k>.sav` (`LAccountSaveGame`): the account, also in two
//!   rotating copies. Its `CharacterStorageList` entry for a character names
//!   the copy (`SaveIndex`) it was written with, which lets us cross-check
//!   level and play time. It also holds the Steam id (`AccountName`), which
//!   is never read.
//! - `OptionSlot.sav` (`LOptionSaveGame`): settings.
//!
//! Unreal writes a property only when it differs from the class default, so
//! a missing counter is 0 (deaths, Ergo, humanity, NG+ round).
//!
//! Field names come from the saves. Names and meanings were checked against
//! the Lies of P Save Editor by xcier (https://github.com/xcier/Lies-of-P-Save-Editor,
//! no license: field names and meanings only, no code) and the Fextralife
//! wiki. Steam emulator files in the snapshot (`achievements.ini`) are not
//! the game's and are not read.

mod document;
mod item_names;
mod names;

use std::collections::{BTreeMap, BTreeSet};

use crate::formats::gvas::{self, Native, Property, SaveGame, Value, field};
use crate::source::SaveFile;
use document::*;
use names::Category;

pub const GAME: crate::Game = crate::Game {
    slug: "lies-of-p",
    contract_version: 1,
    steam_app_ids: &["1627720"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// Character saves are 0.2-1.5 MB; anything far bigger is not a save.
const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;
/// Every save starts at level 10; each level is one attribute point.
const BASE_LEVEL: u32 = 10;

struct CharacterCopy {
    dir: String,
    character_slot: u32,
    copy: u32,
    save: SaveGame,
    file: String,
    bytes: Vec<u8>,
}

struct AccountCopy {
    file: String,
    dir: String,
    save: SaveGame,
}

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let mut characters: Vec<CharacterCopy> = Vec::new();
    let mut accounts: Vec<AccountCopy> = Vec::new();
    let mut options: Option<(i64, SaveGame)> = None;

    for file in files {
        let name = file.file_name();
        if let Some((character_slot, copy)) = character_file(name) {
            let Some((bytes, save)) = read_gvas(file, "LCharacterSaveGame") else {
                continue;
            };
            // Snapshots can hold one folder per Steam id; identical copies
            // count once.
            if characters.iter().any(|seen| seen.bytes == bytes) {
                continue;
            }
            characters.push(CharacterCopy {
                dir: file.parent_dir().to_owned(),
                character_slot,
                copy,
                save,
                // The file name only: the folder above can be a Steam id.
                file: name.to_owned(),
                bytes,
            });
        } else if account_file(name) {
            if let Some((_, save)) = read_gvas(file, "LAccountSaveGame") {
                accounts.push(AccountCopy {
                    file: name.to_owned(),
                    dir: file.parent_dir().to_owned(),
                    save,
                });
            }
        } else if name.eq_ignore_ascii_case("OptionSlot.sav")
            && let Some((_, save)) = read_gvas(file, "LOptionSaveGame")
        {
            let modified = file.modified_at_ms.unwrap_or(0);
            if options.as_ref().is_none_or(|(at, _)| modified >= *at) {
                options = Some((modified, save));
            }
        }
    }
    if characters.is_empty() && accounts.is_empty() {
        return None;
    }

    // Group copies by (folder, character) and keep the newest of each.
    let mut groups: BTreeMap<(String, u32), Vec<usize>> = BTreeMap::new();
    for (index, copy) in characters.iter().enumerate() {
        groups
            .entry((copy.dir.clone(), copy.character_slot))
            .or_default()
            .push(index);
    }
    let mut slots = Vec::new();
    for ((dir, _), indexes) in &groups {
        let Some(&newest) = indexes.iter().max_by_key(|&&index| {
            characters.get(index).map(|copy| {
                (
                    saved_ticks(&copy.save),
                    seconds(copy_char(copy).and_then(|cs| field(cs, "CharacterPlayTime"))),
                )
            })
        }) else {
            continue;
        };
        let Some(live) = characters.get(newest) else {
            continue;
        };
        let older: Vec<&CharacterCopy> = indexes
            .iter()
            .filter(|&&index| index != newest)
            .filter_map(|&index| characters.get(index))
            .collect();
        let entry = storage_entry_for(&accounts, dir, live.character_slot, live.copy);
        slots.push(read_slot(live, &older, entry, count(indexes.len())));
    }
    slots.sort_by(|a, b| {
        b.saved_at_ms
            .cmp(&a.saved_at_ms)
            .then(a.character_slot.cmp(&b.character_slot))
    });
    slots.truncate(16);

    let profile = accounts
        .iter()
        .max_by_key(|account| saved_ticks(&account.save))
        .map(read_profile);
    let settings = options.map(|(_, save)| read_settings(&save));

    serde_json::to_value(Document {
        slots,
        profile,
        settings,
    })
    .ok()
}

fn read_gvas(file: &SaveFile, class: &str) -> Option<(Vec<u8>, SaveGame)> {
    let bytes = file.read_prefix(MAX_FILE_BYTES).ok()?;
    if !gvas::is_gvas(&bytes) {
        return None;
    }
    let save = gvas::parse(&bytes)?;
    save.header
        .save_class
        .ends_with(class)
        .then_some((bytes, save))
}

/// `SaveData-<n>_Character_<k>.sav` to `(n, k)`.
fn character_file(name: &str) -> Option<(u32, u32)> {
    let stem = name.strip_suffix(".sav")?;
    let rest = stem.strip_prefix("SaveData-")?;
    let (slot, copy) = rest.split_once("_Character_")?;
    let (slot, copy) = (digits(slot)?, digits(copy)?);
    // The game rotates two copies; larger numbers are not its files.
    (slot <= 99 && copy <= 9).then_some((slot, copy))
}

fn account_file(name: &str) -> bool {
    name.strip_suffix(".sav")
        .and_then(|stem| stem.strip_prefix("Account_"))
        .and_then(digits)
        .is_some()
}

fn digits(text: &str) -> Option<u32> {
    if text.is_empty() || text.len() > 4 || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

// ---- small readers over the property tree ----

fn get<'a>(properties: &'a [Property], name: &str) -> Option<&'a Value> {
    field(properties, name)
}

fn props(value: Option<&Value>) -> &[Property] {
    value.and_then(Value::as_struct).unwrap_or(&[])
}

fn int(value: Option<&Value>) -> Option<i64> {
    value.and_then(Value::as_i64)
}

fn uint(value: Option<&Value>) -> u32 {
    int(value)
        .and_then(|value| u32::try_from(value.max(0)).ok())
        .unwrap_or(0)
}

fn i32_of(value: Option<&Value>) -> i32 {
    int(value)
        .and_then(|value| i32::try_from(value).ok())
        .unwrap_or(0)
}

fn non_negative(value: Option<&Value>) -> i64 {
    int(value).unwrap_or(0).max(0)
}

fn gauge(value: Option<&Value>) -> Option<i64> {
    int(value).map(|value| value.max(0))
}

fn flag(value: Option<&Value>) -> bool {
    value.and_then(Value::as_bool).unwrap_or(false)
}

/// A name or string, without the engine's `None` and empty values. Names
/// are capped so one hostile string cannot blow up the document.
fn string(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty() && *text != "None")
        .map(|text| text.chars().take(128).collect())
}

/// A code name that fits the document's id pattern.
fn id(value: Option<&Value>) -> Option<String> {
    string(value).filter(|text| {
        text.bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
    })
}

fn list(value: Option<&Value>) -> &[Value] {
    value.and_then(Value::as_list).unwrap_or(&[])
}

fn map(value: Option<&Value>) -> &[(Value, Value)] {
    value.and_then(Value::as_map).unwrap_or(&[])
}

fn ids(value: Option<&Value>, cap: usize) -> Vec<String> {
    let mut out: Vec<String> = list(value)
        .iter()
        .filter_map(|item| id(Some(item)))
        .collect();
    out.truncate(cap);
    out
}

fn count(len: usize) -> u32 {
    u32::try_from(len).unwrap_or(u32::MAX)
}

fn seconds(value: Option<&Value>) -> u64 {
    value
        .and_then(Value::as_f64)
        .filter(|seconds| seconds.is_finite() && *seconds > 0.0)
        .map_or(0, |seconds| seconds.min(u32::MAX as f64) as u64)
}

fn utc_ms(value: Option<&Value>) -> Option<i64> {
    gvas::ticks_to_unix_ms(value?.as_ticks()?)
}

fn saved_ticks(save: &SaveGame) -> i64 {
    save.get("UtcDateTime")
        .and_then(Value::as_ticks)
        .unwrap_or(0)
}

fn copy_char(copy: &CharacterCopy) -> Option<&[Property]> {
    copy.save
        .get("CharacterSaveData")
        .and_then(Value::as_struct)
}

/// The `<n>` of `SaveData-<n>`.
fn character_number(name: &str) -> Option<u32> {
    digits(name.strip_prefix("SaveData-")?).filter(|slot| *slot <= 99)
}

fn build(save: &SaveGame) -> Build {
    let engine = &save.header.engine;
    let version = save.get("Savedata_Version").and_then(Value::as_i64);
    let version = version.and_then(|value| u32::try_from(value).ok());
    Build {
        engine: format!("{}.{}.{}", engine.major, engine.minor, engine.patch),
        branch: engine.branch.chars().take(64).collect(),
        save_data_version: version,
        save_data_version_text: version.map(|value| {
            let [a, b, c, d] = value.to_be_bytes();
            format!("{a}.{b}.{c}.{d}")
        }),
    }
}

// ---- the character ----

fn read_slot(
    live: &CharacterCopy,
    older: &[&CharacterCopy],
    entry: Option<StorageEntry>,
    copies: u32,
) -> Slot {
    let save = &live.save;
    let cs = props(save.get("CharacterSaveData"));
    let item_data = props(get(cs, "CharacterItem"));
    let items = collect_items(item_data);

    let attributes = read_attributes(cs);
    let level = uint(get(cs, "PlayerLevel"));
    let playtime_seconds = seconds(get(cs, "CharacterPlayTime"));
    let deaths = uint(get(cs, "YouDieCount"));

    let account_consistent = entry.as_ref().map(|entry| {
        entry.level == level && entry.playtime_seconds.abs_diff(playtime_seconds) <= 2
    });
    let copies_consistent = (!older.is_empty()).then(|| {
        older.iter().all(|other| {
            let Some(other_cs) = copy_char(other) else {
                return true;
            };
            seconds(get(other_cs, "CharacterPlayTime")) <= playtime_seconds
                && uint(get(other_cs, "PlayerLevel")) <= level
                && uint(get(other_cs, "YouDieCount")) <= deaths
        })
    });

    let legion_arms = read_legion_arms(cs, &items);
    let bosses = read_bosses(save, cs);
    let story = read_story(save, cs);
    let stargazers = read_stargazers(save);
    let collectibles = read_collectibles(cs, item_data, &items);
    let completion = Completion {
        stargazers: Stargazers82::new(stargazers.activated),
        records: Records24::new(count(collectibles.records.len())),
        gestures: Gestures25::new(count(collectibles.gestures.len())),
        legion_arms: LegionArms10::new(count(legion_arms.owned.len())),
        wishstones: Wishstones13::new(count(collectibles.wishstones.len())),
        main_bosses: MainBosses13::new(count(
            bosses.main.iter().filter(|boss| boss.killed).count(),
        )),
        dlc_bosses: DlcBosses8::new(bosses.dlc_killed),
        endings: Endings4::new(count(story.endings.len())),
    };

    let difficulty_index =
        int(save.get("GameDifficulty")).and_then(|value| u32::try_from(value).ok());
    let difficulty = entry.as_ref().and_then(|entry| entry.difficulty.clone());

    Slot {
        file: live.file.clone(),
        character_slot: live.character_slot,
        copy: live.copy,
        copies,
        saved_at_ms: utc_ms(save.get("UtcDateTime")),
        build: build(save),
        difficulty,
        difficulty_index,
        playtime_seconds,
        level,
        ergo: non_negative(get(cs, "AcquisitionSoul")),
        next_level_ergo: non_negative(get(cs, "NextLevelUpRequireSoul")),
        deaths,
        damage_taken: non_negative(get(cs, "TotalReceiveDamage")),
        new_game_plus_round: uint(get(cs, "NewGamePlus_Round")),
        starting_style: string(get(cs, "DefaultStatCodeName"))
            .map(|style| names::snake_case(&style)),
        humanity: Humanity {
            level: uint(get(cs, "HumanityLevel")),
            points: non_negative(get(cs, "AcquisitionHumanity")),
        },
        vitals: Vitals {
            hp: gauge(get(cs, "SecondStat_HeadthPoint").or(get(cs, "SecondStat_HealthPoint"))),
            frenzy: gauge(get(cs, "SecondStat_FrenzyPoint")),
            legion: gauge(get(cs, "SecondStat_SlaveMagazinePoint")),
            pulse_recharge: gauge(get(cs, "SecondStat_PulseRechargePoint")),
            lamp_attached: flag(get(cs, "bAttachedPCLamp")),
        },
        location: read_location(cs),
        lost_ergo: get(cs, "ErgoDropData")
            .and_then(Value::as_struct)
            .map(|drop| LostErgo {
                amount: non_negative(get(drop, "RemainErgo")),
                base: non_negative(get(drop, "BaseErgo")),
                level: id(get(drop, "PersistentLevelName")),
            }),
        p_organ: read_p_organ(cs, &items),
        weapons: read_weapons(&items),
        legion_arms,
        amulets: read_amulets(&items),
        equipment: read_equipment(item_data, &items),
        completion,
        bosses,
        story,
        stargazers,
        collectibles,
        golden_tree: GoldenTree {
            reached: flag(get(cs, "IsPlayerReachedGoldenTree")),
            harvestable: uint(get(cs, "GoldenTreeHarvestableCount")),
            fruit_held: held(&items, |item| item.category == Category::GoldCoinFruit),
        },
        inventory: read_inventory(&items),
        shops: list(get(item_data, "DealedShopData"))
            .iter()
            .filter_map(|shop| {
                Some(Shop {
                    shop: id(shop.get("ShopCodeName"))?,
                    products_bought: count(list(shop.get("DealedProductDatas")).len()),
                })
            })
            .take(128)
            .collect(),
        world: read_world(save),
        buffs: read_buffs(cs),
        dlcs: read_dlcs(save.get("DLCSaveData_Character")),
        patch_rewards: patch_rewards(save.get("PatchRewardSaveData_Character")),
        account_entry: entry,
        integrity: Integrity {
            has_checksum: false,
            complete: save.complete,
            unknown_values: save.unknown_values,
            trailing_bytes: count(save.trailing_bytes),
            level_matches_attributes: level == BASE_LEVEL.saturating_add(attributes.spent),
            account_consistent,
            copies_consistent,
        },
        attributes,
    }
}

fn read_attributes(cs: &[Property]) -> Attributes {
    let mut out = Attributes {
        vitality: 0,
        vigor: 0,
        tenacity: 0,
        capacity: 0,
        motivity: 0,
        technique: 0,
        advance: 0,
        spent: 0,
    };
    for stat in list(get(cs, "FirstStatSimpleList")) {
        let Some(kind) = stat.get("StatType").and_then(Value::as_str) else {
            continue;
        };
        let points = uint(stat.get("StatData"));
        let target = match names::attribute(kind) {
            Some(names::Attribute::Vitality) => &mut out.vitality,
            Some(names::Attribute::Vigor) => &mut out.vigor,
            Some(names::Attribute::Tenacity) => &mut out.tenacity,
            Some(names::Attribute::Capacity) => &mut out.capacity,
            Some(names::Attribute::Motivity) => &mut out.motivity,
            Some(names::Attribute::Technique) => &mut out.technique,
            Some(names::Attribute::Advance) => &mut out.advance,
            None => continue,
        };
        *target = points;
    }
    out.spent = [
        out.vitality,
        out.vigor,
        out.tenacity,
        out.capacity,
        out.motivity,
        out.technique,
        out.advance,
    ]
    .iter()
    .fold(0u32, |sum, value| sum.saturating_add(*value));
    out
}

fn read_location(cs: &[Property]) -> Location {
    let position = get(cs, "LatestTransform")
        .and_then(|transform| transform.get("Translation"))
        .and_then(|value| match value {
            Value::Native(Native::Floats(xyz)) if xyz.len() == 3 => Some(
                xyz.iter()
                    .map(|axis| if axis.is_finite() { axis.round() } else { 0.0 })
                    .collect(),
            ),
            _ => None,
        });
    let area = id(get(cs, "LatestLocationName"));
    let stargazer = id(get(cs, "RegistTorsionCoilName"));
    Location {
        level: id(get(cs, "LatestPersistentLevelName")),
        region: area.as_deref().and_then(names::region),
        area,
        stargazer_name: stargazer.as_deref().and_then(names::stargazer),
        stargazer,
        respawn_stargazer: id(get(cs, "RespawnTeleportObject")),
        departure_stargazer: id(get(cs, "DepartureTeleportObject")),
        stargazer_category: int(get(cs, "LatestTorsionCoilCategoty"))
            .and_then(|value| u32::try_from(value).ok()),
        weather: id(get(cs, "WeatherCodeName")),
        dlc_weather: id(get(cs, "DLC_WeatherCodeName")),
        position,
    }
}

// ---- inventory ----

struct ItemEntry {
    first: String,
    second: Option<String>,
    category: Category,
    count: u32,
    upgrade: u32,
    second_upgrade: u32,
    crank: Crank,
    slot: Option<String>,
    durability: i64,
    in_storage: bool,
}

/// `PlayerItems` then `LockerItems` (the Hotel Krat storage box).
fn collect_items(item_data: &[Property]) -> Vec<ItemEntry> {
    let mut out = Vec::new();
    for (list_name, in_storage) in [("PlayerItems", false), ("LockerItems", true)] {
        for item in list(get(item_data, list_name)) {
            let Some(first) = id(item.get("FirstCodeName")) else {
                continue;
            };
            let slot = item
                .get("EquipItemSlotType")
                .and_then(Value::as_str)
                .map(names::enum_snake)
                .filter(|slot| !slot.is_empty() && slot != "none");
            out.push(ItemEntry {
                category: names::category(&first),
                second: id(item.get("SecondCodeName")),
                count: uint(item.get("Count")),
                upgrade: uint(item.get("ReinforceLevel")),
                second_upgrade: uint(item.get("SecondReinforceLevel")),
                crank: Crank {
                    motivity: i32_of(item.get("HandleCorrectionLevel_Motivity")),
                    technique: i32_of(item.get("HandleCorrectionLevel_Technique")),
                    advance: i32_of(item.get("HandleCorrectionLevel_Advance")),
                },
                slot,
                durability: non_negative(item.get("SharpnessPoint")),
                in_storage,
                first,
            });
        }
    }
    out
}

fn held(items: &[ItemEntry], wanted: impl Fn(&ItemEntry) -> bool) -> u32 {
    items
        .iter()
        .filter(|item| wanted(item))
        .fold(0u32, |sum, item| sum.saturating_add(item.count))
}

/// A code name with its display name.
fn named(id: String) -> Named {
    Named {
        name: names::item(&id),
        id,
    }
}

/// Distinct ids of one category, sorted.
fn owned(items: &[ItemEntry], category: Category, cap: usize) -> Vec<Named> {
    let set: BTreeSet<&str> = items
        .iter()
        .filter(|item| item.category == category)
        .map(|item| item.first.as_str())
        .collect();
    set.into_iter()
        .take(cap)
        .map(|id| named(id.to_owned()))
        .collect()
}

fn read_weapons(items: &[ItemEntry]) -> Weapons {
    let mut weapons = Weapons {
        assembled: Vec::new(),
        handles: Vec::new(),
        blades: Vec::new(),
        best_upgrade: 0,
    };
    for item in items {
        match (item.category, &item.second) {
            (Category::Handle, Some(blade)) if weapons.assembled.len() < 512 => {
                weapons.best_upgrade = weapons.best_upgrade.max(item.second_upgrade);
                let handle_name = names::item(&item.first);
                let blade_name = names::item(blade);
                weapons.assembled.push(Weapon {
                    name: names::weapon(handle_name, blade_name),
                    handle: item.first.clone(),
                    handle_name,
                    blade: blade.clone(),
                    blade_name,
                    upgrade: item.second_upgrade,
                    handle_upgrade: item.upgrade,
                    crank: item.crank.clone(),
                    equipped: item.slot.clone().filter(|slot| slot.starts_with("weapon")),
                    durability: item.durability,
                    in_storage: item.in_storage,
                });
            }
            (Category::Handle, None) if weapons.handles.len() < 512 => {
                weapons.handles.push(part(item));
            }
            (Category::Blade, _) if weapons.blades.len() < 512 => {
                weapons.best_upgrade = weapons.best_upgrade.max(item.upgrade);
                weapons.blades.push(part(item));
            }
            _ => {}
        }
    }
    weapons
}

fn part(item: &ItemEntry) -> WeaponPart {
    WeaponPart {
        id: item.first.clone(),
        name: names::item(&item.first),
        upgrade: item.upgrade,
        in_storage: item.in_storage,
    }
}

fn read_legion_arms(cs: &[Property], items: &[ItemEntry]) -> LegionArms {
    LegionArms {
        owned: owned(items, Category::LegionArm, 16),
        equipped: items
            .iter()
            .find(|item| {
                item.category == Category::LegionArm && item.slot.as_deref() == Some("slavearm")
            })
            .map(|item| named(item.first.clone())),
        upgrades: ids(
            get(cs, "SlaveArmTreeData").and_then(|tree| tree.get("ActivatedSlaveArmTreeList")),
            32,
        )
        .into_iter()
        .map(named)
        .collect(),
    }
}

fn read_equipment(item_data: &[Property], items: &[ItemEntry]) -> Equipment {
    let unlocked = |name: &str| -> Vec<&Value> {
        list(get(item_data, name))
            .iter()
            .filter(|slot| flag(slot.get("bUnlock")))
            .collect()
    };
    Equipment {
        equipped: items
            .iter()
            .filter(|item| !item.in_storage)
            .filter_map(|item| {
                Some(EquippedItem {
                    slot: item.slot.clone()?,
                    id: item.first.clone(),
                    name: names::item(&item.first),
                })
            })
            .take(64)
            .collect(),
        unlocked_slots: unlocked("EquipSlotSaveDatas")
            .into_iter()
            .filter_map(|slot| slot.get("EquipSlotType").and_then(Value::as_str))
            .map(names::enum_snake)
            .filter(|slot| !slot.is_empty())
            .take(64)
            .collect(),
        quick_slots_unlocked: count(unlocked("EquipUseSlotSaveDatas").len()).min(16),
    }
}

fn read_amulets(items: &[ItemEntry]) -> Amulets {
    Amulets {
        owned: owned(items, Category::Amulet, 64),
        equipped: items
            .iter()
            .filter(|item| {
                item.category == Category::Amulet
                    && item
                        .slot
                        .as_deref()
                        .is_some_and(|slot| slot.starts_with("gear"))
            })
            .map(|item| named(item.first.clone()))
            .take(5)
            .collect(),
    }
}

/// Every stack the other sections do not cover: consumables, materials,
/// defense parts, keys.
fn read_inventory(items: &[ItemEntry]) -> Vec<Item> {
    items
        .iter()
        .filter(|item| item.category == Category::Other)
        .take(2048)
        .map(|item| Item {
            id: item.first.clone(),
            name: names::item(&item.first),
            count: item.count.min(99_999),
            in_storage: item.in_storage,
        })
        .collect()
}

fn read_p_organ(cs: &[Property], items: &[ItemEntry]) -> POrgan {
    let quartz = props(get(cs, "QuartzData"));
    let effects: Vec<QuartzEffect> = list(get(quartz, "EffectSaveDataList"))
        .iter()
        .filter_map(|effect| {
            let pocket = string(effect.get("QuartzPocketCodeName"))?;
            let code = id(effect.get("QuartzEffectCodename"))?;
            let ability = names::quartz(&code);
            Some(QuartzEffect {
                pocket: pocket
                    .rsplit_once('_')
                    .and_then(|(_, number)| digits(number))
                    .unwrap_or(0),
                name: ability.as_ref().map(|ability| ability.name),
                tier: ability.as_ref().map(|ability| ability.tier),
                kind: ability.as_ref().map(|ability| ability.kind),
                effect: code,
                slot: uint(effect.get("SlotIndex")),
            })
        })
        .take(264)
        .collect();
    POrgan {
        unlocked: flag(get(quartz, "ActivateQuartzSystem")),
        phase: uint(get(quartz, "CoreLevel")),
        levelup_type: uint(get(quartz, "CoreLevelupType")),
        effects_picked: count(effects.len()),
        effects,
        quartz_held: held(items, |item| item.category == Category::Quartz),
    }
}

fn read_collectibles(cs: &[Property], item_data: &[Property], items: &[ItemEntry]) -> Collectibles {
    let mut records: BTreeSet<String> = owned(items, Category::Record, 24)
        .into_iter()
        .map(|record| record.id)
        .collect();
    records.extend(ids(get(cs, "CollectedRecordList"), 24));
    Collectibles {
        records: records.into_iter().take(24).map(named).collect(),
        records_played: ids(get(cs, "PlayedRecordList"), 24),
        humanity_records: ids(get(cs, "AcquiredHumanityRecordList"), 24),
        gestures: owned(items, Category::Gesture, 32),
        outfits: owned(items, Category::Outfit, 64),
        letters: held(items, |item| item.category == Category::Letter).min(1024),
        letters_read: count(list(get(item_data, "CheckedLettersPage")).len()).min(1024),
        boss_ergo: items
            .iter()
            .filter(|item| item.category == Category::BossErgo)
            .take(32)
            .map(|item| Item {
                id: item.first.clone(),
                name: names::item(&item.first),
                count: item.count.min(99_999),
                in_storage: item.in_storage,
            })
            .collect(),
        wishstones: owned(items, Category::Wishstone, 16),
        curios: owned(items, Category::Curio, 128),
        last_played_record: id(get(cs, "LastPlayedRecord")),
    }
}

// ---- progress ----

/// `QuestSaveData.QuestList` as (id, state label).
fn quests(save: &SaveGame) -> Vec<(String, String)> {
    list(get(props(save.get("QuestSaveData")), "QuestList"))
        .iter()
        .filter_map(|quest| {
            let id = id(quest.get("QuestCodeName"))?;
            let state = quest
                .get("QuestState")
                .and_then(Value::as_str)
                .map(names::enum_snake)
                .unwrap_or_default();
            Some((id, state))
        })
        .collect()
}

fn read_bosses(save: &SaveGame, cs: &[Property]) -> Bosses {
    let mut killed = Vec::new();
    let (mut main_killed, mut dlc_killed) = (0u32, 0u32);
    let mut seen = BTreeSet::new();
    let mut stages = BTreeSet::new();
    let mut other_kills = Vec::new();
    for (quest, state) in quests(save) {
        if state != "complete_success" || !seen.insert(quest.clone()) {
            continue;
        }
        if let Some(stage) = quest
            .strip_prefix("CH")
            .and_then(|rest| rest.strip_suffix("_boss_kill"))
            .and_then(digits)
        {
            main_killed = main_killed.saturating_add(1);
            stages.insert(stage);
            let boss = names::main_boss(stage);
            killed.push(BossKill {
                id: quest,
                boss: boss.map(|(boss, _)| boss),
                name: boss.map(|(_, name)| name),
                dlc: false,
            });
        } else if quest.starts_with("DLC_CH") && quest.ends_with("_Boss_Kill") {
            dlc_killed = dlc_killed.saturating_add(1);
            killed.push(BossKill {
                id: quest,
                boss: None,
                name: None,
                dlc: true,
            });
        } else if quest.starts_with("CH") && quest.ends_with("_kill") && other_kills.len() < 64 {
            other_kills.push(quest);
        }
    }
    killed.truncate(64);
    let main = names::MAIN_BOSSES
        .iter()
        .map(|(stage, boss, name)| MainBoss {
            stage: *stage,
            boss,
            name,
            killed: stages.contains(stage),
        })
        .collect();
    let spots = props(save.get("SpotSaveData"));
    let rooms = list(get(spots, "BossRoomSpotList"))
        .iter()
        .filter_map(|room| {
            let spot = string(room.get("SpotUniqueID"))?;
            let level = spot_level(&spot)?;
            let boss = names::boss_room(&level).and_then(names::main_boss);
            Some(BossRoom {
                id: level,
                cleared: flag(room.get("BossIsDead")),
                boss: boss.map(|(boss, _)| boss),
                name: boss.map(|(_, name)| name),
            })
        })
        .take(128)
        .collect();
    Bosses {
        main_killed,
        dlc_killed,
        main,
        killed,
        other_kills,
        rooms,
        themes_heard: ids(get(cs, "PlayedBGMList"), 256),
    }
}

/// `BossRoom-LV_Inner_Factory_DSN-1` to `LV_Inner_Factory_DSN`.
fn spot_level(spot: &str) -> Option<String> {
    let (_, rest) = spot.split_once('-')?;
    let level = rest.rsplit_once('-').map_or(rest, |(level, _)| level);
    id(Some(&Value::Str(level.to_owned())))
}

fn read_story(save: &SaveGame, cs: &[Property]) -> Story {
    let quests = quests(save);
    let (mut completed, mut failed, mut in_progress) = (0u32, 0u32, 0u32);
    let mut endings: Vec<&'static str> = Vec::new();
    let mut npc_quests: Vec<NpcQuest> = Vec::new();
    let mut chapter_events = Vec::new();
    let mut tutorials = Vec::new();
    let mut loading_screens = Vec::new();
    let mut other_completed = Vec::new();
    let mut other_failed = Vec::new();
    for (quest, state) in &quests {
        let done = match state.as_str() {
            "complete_success" => true,
            "complete_fail" => false,
            _ => {
                in_progress = in_progress.saturating_add(1);
                continue;
            }
        };
        if done {
            completed = completed.saturating_add(1);
            if let Some(ending) = quest
                .strip_prefix("CH14_boss_kill_Ending_")
                .and_then(names::ending)
                && !endings.contains(&ending)
            {
                endings.push(ending);
            }
        } else {
            failed = failed.saturating_add(1);
        }
        let quest = quest.clone();
        match names::quest_kind(&quest) {
            names::QuestKind::Npc(npc, name) => {
                let index = match npc_quests.iter().position(|group| group.npc == npc) {
                    Some(index) => index,
                    None if npc_quests.len() < 128 => {
                        npc_quests.push(NpcQuest {
                            npc,
                            name,
                            completed: Vec::new(),
                            failed: Vec::new(),
                        });
                        npc_quests.len() - 1
                    }
                    None => continue,
                };
                if let Some(group) = npc_quests.get_mut(index) {
                    let steps = if done {
                        &mut group.completed
                    } else {
                        &mut group.failed
                    };
                    if steps.len() < 256 {
                        steps.push(quest);
                    }
                }
            }
            kind => {
                let (list, cap) = match (kind, done) {
                    (names::QuestKind::Chapter, true) => (&mut chapter_events, 1024),
                    (names::QuestKind::Tutorial, true) => (&mut tutorials, 1024),
                    (names::QuestKind::LoadingScreen, true) => (&mut loading_screens, 256),
                    (_, true) => (&mut other_completed, 1024),
                    (_, false) => (&mut other_failed, 1024),
                };
                if list.len() < cap {
                    list.push(quest);
                }
            }
        }
    }
    let cinematic = props(save.get("CinematicSaveData"));
    Story {
        endings,
        quests_completed: completed,
        quests_failed: failed,
        quests_in_progress: in_progress,
        npc_quests,
        chapter_events,
        tutorials,
        loading_screens,
        other_completed,
        other_failed,
        world_events: list(get(
            props(save.get("WorldEventSaveData")),
            "WorldEventDataList",
        ))
        .iter()
        .filter_map(|event| {
            Some(WorldEvent {
                id: id(event.get("CodeName"))?,
                step: i32_of(event.get("DetailIndex")),
                callbacks: i32_of(event.get("CallbackCount")),
            })
        })
        .take(1024)
        .collect(),
        variables: list(get(
            props(save.get("VariableSaveData")),
            "GlobalVariableList",
        ))
        .iter()
        .filter_map(|variable| {
            Some(Variable {
                id: id(variable.get("CodeName"))?,
                value: i32_of(variable.get("Value")),
            })
        })
        .take(1024)
        .collect(),
        cinematics: ids(get(cinematic, "PlayedSequenceCodeNames"), 1024),
        movies: ids(get(cinematic, "PlayedMovieCodeNames"), 256),
        tutorials_seen: count(
            list(get(props(save.get("TutorialSaveData")), "DetailInfoList")).len(),
        ),
        after_starter_pack: flag(get(cs, "AfterStarterPack")),
    }
}

fn read_stargazers(save: &SaveGame) -> Stargazers {
    let spots = props(save.get("SpotSaveData"));
    let list: Vec<Stargazer> = list(get(spots, "TeleportObjectSpotList"))
        .iter()
        .filter_map(|spot| {
            let code = id(spot.get("TeleportObjectCodeName"))?;
            let state = spot
                .get("StargazerType")
                .and_then(Value::as_str)
                .map(names::enum_snake)
                .filter(|state| !state.is_empty())
                .unwrap_or_else(|| "none".to_owned());
            let name = names::stargazer(&code);
            Some(Stargazer {
                name,
                region: names::region(&code),
                // Hotel Krat doors and the start point have no Stargazer
                // type; a named one counts even before it is lit.
                stargazer: name.is_some() || state != "none",
                id: code,
                activated: flag(spot.get("TorsionCoilActivate")),
                state,
            })
        })
        .take(128)
        .collect();
    let activated: BTreeSet<&str> = list
        .iter()
        .filter(|stargazer| stargazer.stargazer && stargazer.activated)
        .map(|stargazer| stargazer.id.as_str())
        .collect();
    Stargazers {
        activated: count(activated.len()),
        list,
    }
}

fn read_world(save: &SaveGame) -> World {
    let spots = props(save.get("SpotSaveData"));
    let mut world = World {
        spots: Vec::new(),
        npcs_dead: 0,
        objects_destroyed: 0,
    };
    for property in spots {
        let Some(items) = property.value.as_list() else {
            continue;
        };
        let kind = if property.name == "SpotEventDataList" {
            "event".to_owned()
        } else {
            names::spot_kind(&property.name)
        };
        if kind.is_empty() || world.spots.len() >= 32 {
            continue;
        }
        match property.name.as_str() {
            "NpcSpotList" => {
                world.npcs_dead = count(
                    items
                        .iter()
                        .filter(|spot| flag(spot.get("IsDeadState")))
                        .count(),
                );
            }
            "DestructionSpotList" => {
                world.objects_destroyed = count(
                    items
                        .iter()
                        .filter(|spot| flag(spot.get("DestructionObjectCrashed")))
                        .count(),
                );
            }
            _ => {}
        }
        world.spots.push(SpotCount {
            kind,
            count: count(items.len()),
        });
    }
    world
}

fn read_buffs(cs: &[Property]) -> Vec<String> {
    let abnormals = list(get(props(get(cs, "CharacterAbnormal")), "PlayerAbnormals"))
        .iter()
        .filter_map(|abnormal| id(abnormal.get("AbnormalName")));
    let special = list(get(props(get(cs, "SpecialBuffData")), "SpecialBuffList"))
        .iter()
        .filter_map(|buff| id(buff.get("SpecialBuffCodeName")));
    abnormals.chain(special).take(256).collect()
}

/// `AppliedDLCs`: `Map<Str, Name>`, the DLC's Steam app id as a string.
fn read_dlcs(data: Option<&Value>) -> Vec<Dlc> {
    map(get(props(data), "AppliedDLCs"))
        .iter()
        .filter_map(|(app, code)| {
            let app_id = match app {
                Value::Str(text) => text.parse().ok()?,
                other => u32::try_from(other.as_i64()?).ok()?,
            };
            Some(Dlc {
                app_id,
                id: id(Some(code))?,
            })
        })
        .take(32)
        .collect()
}

fn patch_rewards(data: Option<&Value>) -> Vec<String> {
    map(get(props(data), "AppliedPatchRewards"))
        .iter()
        .filter_map(|(_, reward)| id(Some(reward)))
        .take(64)
        .collect()
}

// ---- the account ----

fn read_storage_entry(entry: &Value) -> StorageEntry {
    StorageEntry {
        character_slot: string(entry.get("CharacterName")).and_then(|name| character_number(&name)),
        copy: uint(entry.get("SaveIndex")),
        level: uint(entry.get("CharacterLevel")),
        playtime_seconds: seconds(entry.get("CharacterPlayTime")),
        saved_at_ms: utc_ms(entry.get("UtcDateTime")),
        journey: uint(entry.get("NewGamePlus")),
        difficulty: entry
            .get("GameDifficulty")
            .and_then(Value::as_str)
            .map(names::enum_snake)
            .filter(|difficulty| !difficulty.is_empty()),
        area: id(entry.get("LastLocation")),
        stargazer: id(entry.get("TeleportObjectName")),
        entered_dlc: flag(entry.get("EnterDLC")),
        in_boss_challenge: flag(entry.get("IsEnterBossChallenge")),
        hotel_b_active: flag(entry.get("IsActiveHotelB")),
        after_starter_pack: flag(entry.get("AfterStarterPack")),
    }
}

/// The account entry for character `slot` written with character copy
/// `copy`, from any account copy in the same folder.
fn storage_entry_for(
    accounts: &[AccountCopy],
    dir: &str,
    slot: u32,
    copy: u32,
) -> Option<StorageEntry> {
    accounts
        .iter()
        .filter(|account| account.dir == dir)
        .flat_map(|account| list(account.save.get("CharacterStorageList")))
        .map(read_storage_entry)
        .filter(|entry| entry.character_slot == Some(slot) && entry.copy == copy)
        .max_by_key(|entry| entry.saved_at_ms)
}

fn read_profile(account: &AccountCopy) -> Profile {
    let save = &account.save;
    let data = props(save.get("AccountData"));
    Profile {
        file: account.file.clone(),
        saved_at_ms: utc_ms(save.get("UtcDateTime")),
        build: build(save),
        last_character_slot: string(get(data, "LastPlayCharacterName"))
            .and_then(|name| character_number(&name)),
        normal_shutdown: flag(get(data, "bIsNormalShutDown")),
        eula_version: id(get(data, "EULA_Version")).map(|text| text.chars().take(32).collect()),
        dlc_eula_agreed: ids(get(data, "DLC_EULA_AgreeCodeNameList"), 32),
        characters: list(save.get("CharacterStorageList"))
            .iter()
            .map(read_storage_entry)
            .take(16)
            .collect(),
        achievements: list(get(
            props(save.get("AchievementSaveData")),
            "StatusInfoList",
        ))
        .iter()
        .filter_map(|status| {
            let steps = list(status.get("StatusList"));
            Some(Achievement {
                id: id(status.get("AchievementCodeName"))?,
                complete: flag(status.get("AllComplete")),
                progress: count(
                    steps
                        .iter()
                        .filter(|step| step.as_bool() == Some(true))
                        .count(),
                )
                .min(1024),
                total: count(steps.len()).min(1024),
            })
        })
        .take(128)
        .collect(),
        dlcs: read_dlcs(save.get("DLCSaveData_Account")),
        patch_rewards: patch_rewards(save.get("PatchRewardSaveData_Account")),
        boss_challenges: map(get(
            props(save.get("ChallengeModeUnlockInfo_Account")),
            "BossChallengeUnlockRoundInfo",
        ))
        .iter()
        .filter_map(|(boss, rounds)| {
            Some(BossChallenge {
                id: id(Some(boss))?,
                rounds: u32::try_from(rounds.as_i64()?).ok()?,
            })
        })
        .take(64)
        .collect(),
        cinematics_seen: count(list(save.get("SequencePlayList")).len()).min(4096),
    }
}

// ---- settings ----

fn read_settings(save: &SaveGame) -> Settings {
    let data = props(save.get("OptionData"));
    Settings {
        language: string(get(data, "Language")).filter(|text| {
            text.len() <= 32
                && text
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
        }),
        auto_targeting: flag(get(data, "UseAutoTargeting")),
        tutorials: flag(get(data, "bEnableTutorial")),
        blood: flag(get(data, "bEnableBlood")),
        camera_shake: flag(get(data, "bEnableCameraShake")),
        keyboard_preset: id(get(data, "KeyboardInputPresetName")),
        gamepad_preset: id(get(data, "GamepadInputPresetName")),
        custom_key_bindings: count(
            list(get(
                props(get(data, "CustomizedInputInfo_Keyboard")),
                "CustomizedInputArray",
            ))
            .len(),
        )
        .min(1024),
    }
}
