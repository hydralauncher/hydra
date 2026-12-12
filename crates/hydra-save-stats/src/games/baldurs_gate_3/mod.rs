//! Baldur's Gate 3 (Steam 1086940).
//!
//! Each save is a folder holding `<name>.lsv` and a `.WebP` thumbnail. The
//! `.lsv` is a Larian LSPK v18 package (`formats::lspk`) whose members are
//! zstd-compressed: `SaveInfo.json` (what the load menu shows), `meta.lsf`
//! (save metadata, difficulty, mods), `Globals.lsf` (world state, with the
//! entity-component store in its `NewAge` attribute, see `newage`),
//! `StorySave.bin` (the Osiris story database, `formats::osiris`) and one
//! `LevelCache/*.lsf` per visited level. Profiles live next to the saves in
//! `PlayerProfiles/<profile>/profile8.lsf`.
//!
//! Sources (facts only, no code copied):
//! - LSLib, github.com/Norbyte/lslib (MIT): package, LSF and story layouts,
//!   the package hash, the GUID byte order and the packed module version.
//! - bg3-newage, github.com/NodeJSmith/bg3-newage (MIT): the NewAge store and
//!   the stats, experience, health, class, level-up, level-up selector,
//!   prepared spell, inventory and equipment slot layouts (`items`,
//!   `sheet`).
//! - bg3-to-5e, github.com/nSimonFR/bg3-to-5e (MIT): character creation
//!   stats and the gold template id.
//! - bg3-savefile-parser, github.com/DanFinchUK/bg3-savefile-parser (no
//!   license, facts only): feat ids, the gold stack layout, inventory
//!   ownership and the meta.lsf field list.
//! - BG3-Community-Library, github.com/BG3-Community-Library-Team (MIT):
//!   class, subclass and action resource ids.
//! - justin-elliott/bg3, github.com/justin-elliott/bg3 (MIT) and
//!   akintos/bg3-data (no license, facts only): origin ids.
//! - Interzoneism/qdnd and HaVeNII7/Home-Brew---Comprehensive-Reworks (no
//!   license, facts only): the game's race, deity, ruleset, ruleset modifier
//!   and Patch 8 subclass ids (see `tables`).
//! - bg3.wiki: level cap, XP table, ability cap, approval range, difficulty
//!   modes, act and level ids, background skills, when each action resource
//!   refills, and item names and rarity (`item_names`, generated from the
//!   item page infoboxes; facts only).
//!
//! Checked on the corpus: `meta.lsf` TimeStamp equals the journal's
//! CurrentGameTime and grows with wall-clock time between saves of one
//! campaign, so it is play time in seconds. Osiris flag GUIDs match the
//! `Globals.lsf` flag map keys once those are read in LSLib's UUID text form.

mod document;
mod item_names;
mod items;
mod newage;
mod sheet;
mod tables;

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use crate::formats::lsf::{self, NodeId, Resource};
use crate::formats::osiris::{self, Keep, Story};
use crate::formats::{lspk, md5};
use crate::{Game, SaveFile};
use document::*;
use newage::NewAge;

pub const GAME: Game = Game {
    slug: "baldurs-gate-3",
    contract_version: 1,
    steam_app_ids: &["1086940"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// The largest member seen is the story at about 64 MiB.
const MAX_MEMBER: usize = 256 * 1024 * 1024;
const MAX_PROFILE_BYTES: u64 = 16 * 1024 * 1024;
/// Template of the gold coin item (bg3-to-5e).
const GOLD_TEMPLATE: &str = "1c3c9c74-34a1-4685-989e-410dc080be6f";
/// Caps for lists read from the save.
const MAX_LIST: usize = 4096;
/// Total bytes decoded from one package (all members, hashed for the
/// checksum). Real saves decode to a few hundred MB at most.
const MAX_PACKAGE_DECODED: usize = 1024 * 1024 * 1024;
const MAX_CAMP_CHESTS: usize = 8;
const MAX_CAMP_CHEST_ITEMS: usize = 8192;
const MAX_RULESETS: usize = 16;
const MAX_CUSTOM_MODIFIERS: usize = 256;
const MAX_MODS: usize = 1024;
const MAX_DIFFICULTY_IDS: usize = 16;
/// Party members in SaveInfo.json.
const MAX_PARTY: usize = 64;
/// Characters listed in the roster (party first, then the rest).
const MAX_ROSTER: usize = 64;
/// Classes of one character (multiclassing).
const MAX_CLASSES: usize = 12;
/// Level-ups of one character (the level cap is 12; respecs add more).
const MAX_LEVEL_UPS: usize = 20;
const MAX_ILLITHID_POWERS: usize = 64;
const MAX_EQUIPPED: usize = 64;
/// Spells, passives and other picks of one level-up history.
const MAX_PICKS: usize = 512;
const MAX_FLAG_OBJECTS: usize = 1 << 16;
const MAX_CHARACTERS: usize = 1 << 16;
const MAX_QUESTS: usize = 2048;
const MAX_APPROVALS: usize = 512;
const MAX_ROMANCES: usize = 64;

fn parse(files: &[SaveFile]) -> Option<Value> {
    let mut slots = Vec::new();
    let mut profiles = Vec::new();
    for file in files {
        let name = file.file_name().to_ascii_lowercase();
        if name.ends_with(".lsv") {
            if let Some(save) = read_save(file) {
                slots.push(save);
            }
        } else if is_profile(&name)
            && let Some(profile) = read_profile(file)
        {
            profiles.push(profile);
        }
    }
    if slots.is_empty() && profiles.is_empty() {
        return None;
    }
    slots.sort_by(|a, b| b.saved_at.cmp(&a.saved_at).then(a.file.cmp(&b.file)));
    serde_json::to_value(Document { slots, profiles }).ok()
}

fn is_profile(name: &str) -> bool {
    name.strip_prefix("profile")
        .and_then(|rest| rest.strip_suffix(".lsf"))
        .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}

fn read_profile(file: &SaveFile) -> Option<Profile> {
    let bytes = file.read_prefix(MAX_PROFILE_BYTES).ok()?;
    let res = lsf::parse(&bytes)?;
    let root = res.region("PlayerProfile")?;
    let count = |name: &str| {
        res.child(root, name)
            .map_or(0, |node| res.children(node).count())
    };
    let tutorial_entries_shown = res.child(root, "TutorialEntriesShown").map_or(0, |node| {
        res.children_named(node, "TutorialEntryShown").count()
    });
    Some(Profile {
        file: file.relative_path.clone(),
        file_modified_at_ms: file.modified_at_ms,
        tutorial_entries_shown: to_u32(tutorial_entries_shown),
        tutorial_completed: attr_bool(&res, root, "TutorialCompletedWithProfile"),
        has_sign_up_dlcs: attr_bool(&res, root, "HasSignUpDLCs"),
        unlocked_dlc_count: to_u32(count("UnlockedDLC")),
        twitch_drops_received: to_u32(count("TwitchDropsReceived")),
        disabled_single_save_sessions: to_u32(count("DisabledSingleSaveSessions")),
    })
}

fn to_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

/// The members one save needs, read while hashing the whole package.
#[derive(Default)]
struct Members {
    meta: Option<Vec<u8>>,
    info: Option<Vec<u8>>,
    globals: Option<Vec<u8>>,
    story: Option<Vec<u8>>,
}

fn read_save(file: &SaveFile) -> Option<Save> {
    let bytes = file.read().ok()?;
    let package = lspk::parse(&bytes)?;

    // Hash members in file order (the order the package MD5 uses), keeping
    // the ones decoded below so nothing is decompressed twice.
    let mut members = Members::default();
    let mut order: Vec<&lspk::Entry> = package.entries.iter().collect();
    // Larian stores each member once: members that share bytes mark a
    // crafted package, which could decode one range many times over.
    let mut by_place: Vec<&lspk::Entry> = order.clone();
    by_place.sort_by_key(|entry| (entry.archive_part, entry.offset));
    let overlapping = by_place.windows(2).any(|pair| match pair {
        [first, second] => {
            first.archive_part == second.archive_part
                && first.offset.saturating_add(first.size_on_disk) > second.offset
        }
        _ => false,
    });
    if overlapping {
        return None;
    }
    order.sort_by_key(|entry| entry.offset);
    let mut hasher = md5::Hasher::default();
    let mut hash_ok = true;
    let mut decoded_left = MAX_PACKAGE_DECODED;
    for entry in order {
        let size = usize::try_from(entry.uncompressed_size).unwrap_or(usize::MAX);
        let Some(left) = decoded_left.checked_sub(size) else {
            hash_ok = false;
            break;
        };
        decoded_left = left;
        let Some(data) = package.extract(entry, MAX_MEMBER) else {
            hash_ok = false;
            continue;
        };
        if hash_ok {
            hasher.update(&data);
        }
        let slot = match entry.name.to_ascii_lowercase().as_str() {
            "meta.lsf" => &mut members.meta,
            "saveinfo.json" => &mut members.info,
            "globals.lsf" => &mut members.globals,
            "storysave.bin" => &mut members.story,
            _ => continue,
        };
        *slot = Some(data);
    }
    let digest = hasher.finish().map(|byte| byte.wrapping_add(1));

    let mut integrity = Integrity {
        package_md5_valid: hash_ok.then_some(digest == package.md5),
        package_version: package.version,
        ..Integrity::default()
    };
    for (name, present) in [
        ("meta.lsf", members.meta.is_some()),
        ("SaveInfo.json", members.info.is_some()),
        ("Globals.lsf", members.globals.is_some()),
        ("StorySave.bin", members.story.is_some()),
    ] {
        if !present {
            integrity.missing_members.push(name.to_owned());
        }
    }

    let mut save = Save {
        file: file.relative_path.clone(),
        file_modified_at_ms: file.modified_at_ms,
        save_name: None,
        saved_at: None,
        save_kind: None,
        save_game_type: None,
        save_number: None,
        game_version: None,
        platform: None,
        original_platform: None,
        campaign_id: None,
        seed: None,
        playtime_seconds: None,
        level: None,
        act: None,
        sub_region: None,
        leader_name: None,
        difficulty: None,
        tutorial_finished: None,
        modded: None,
        has_unofficial_mods: None,
        crossplay: None,
        disabled_single_save: None,
        mods: Vec::new(),
        active_party: Vec::new(),
        characters: Vec::new(),
        story: None,
        world: None,
        integrity: Integrity::default(),
    };

    let info: Option<Value> = members.info.as_deref().and_then(|raw| {
        let text = std::str::from_utf8(crate::bytes::strip_bom(raw)).ok()?;
        serde_json::from_str(text).ok()
    });
    if let Some(meta) = members.meta.as_deref().and_then(lsf::parse) {
        read_meta(&meta, &mut save);
    }
    if let Some(info) = &info {
        read_info(info, &mut save);
    }

    let story = members
        .story
        .as_deref()
        .and_then(|raw| osiris::read(raw, story_keep));
    drop(members.story.take());

    let globals = members.globals.as_deref().and_then(lsf::parse);
    let mut flags = Flags::default();
    if let Some(globals) = &globals {
        integrity.lsf_version = Some(globals.version);
        flags = read_flags(globals);
        let blob = globals
            .region("NewAge")
            .and_then(|node| globals.attr(node, "NewAge"));
        let store = match &blob {
            Some(lsf::Value::Bytes(raw)) => NewAge::parse(raw),
            _ => None,
        };
        if let Some(store) = &store {
            integrity.entity_store_checksum_valid = Some(store.checksum_valid);
        }
        let mut world = read_world(globals, &flags);
        if let Some(store) = &store {
            let items = items::Items::read(globals, store);
            let party = read_party(store, &items, story.as_ref());
            for chest in store
                .owners("game.camp.v1.ChestComponent")
                .into_iter()
                .take(MAX_CAMP_CHESTS)
            {
                world.camp_chest.extend(items.contents(chest));
            }
            world.camp_chest.truncate(MAX_CAMP_CHEST_ITEMS);
            if let Some(raw) = store.single("game.party.v1.RecipesComponent") {
                let recipes = store.range_at(raw, 0, 24);
                world.recipes_known = recipes.len() as u64;
                world.recipes = recipes
                    .into_iter()
                    .take(MAX_LIST)
                    .filter_map(|recipe| store.string_at(recipe, 0))
                    .filter(|id| is_script_id(id) && id.len() <= 128)
                    .map(str::to_owned)
                    .collect();
            }
            world.days_passed = store
                .single("game.calendar.v0.DaysPassedComponent")
                .and_then(|raw| crate::bytes::i32_le(raw, 0))
                .map(i64::from);
            world.camp_supplies = store
                .single("game.camp.v0.TotalSuppliesComponent")
                .and_then(|raw| crate::bytes::i32_le(raw, 0))
                .map(i64::from);
            let members = party.iter().filter(|character| character.in_party);
            world.party_gold = (!party.is_empty()).then(|| members.map(|c| c.gold).sum());
            save.characters = party;
        }
        save.world = Some(world);
    }
    if let Some(story) = &story {
        save.story = Some(read_story(story, &flags));
    }
    save.integrity = integrity;
    Some(save)
}

fn attr_bool(res: &Resource, node: NodeId, name: &str) -> Option<bool> {
    res.attr(node, name).and_then(|value| value.as_bool())
}

fn attr_i64(res: &Resource, node: NodeId, name: &str) -> Option<i64> {
    res.attr(node, name).and_then(|value| value.as_i64())
}

fn attr_string(res: &Resource, node: NodeId, name: &str) -> Option<String> {
    res.attr(node, name)
        .and_then(|value| value.as_uuid_string())
        .filter(|text| !text.is_empty())
}

fn is_uuid(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit() && !b.is_ascii_uppercase(),
        })
}

fn non_null_uuid(text: Option<String>) -> Option<String> {
    text.filter(|text| is_uuid(text) && text.bytes().any(|b| b != b'0' && b != b'-'))
}

fn is_script_id(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Packed module version: 7 bits major, 8 minor, 16 revision, 31 build.
fn module_version(packed: i64) -> String {
    let packed = packed as u64;
    format!(
        "{}.{}.{}.{}",
        (packed >> 55) & 0x7f,
        (packed >> 47) & 0xff,
        (packed >> 31) & 0xffff,
        packed & 0x7fff_ffff
    )
}

fn read_meta(res: &Resource, save: &mut Save) {
    let Some(node) = res
        .region("MetaData")
        .and_then(|region| res.child(region, "MetaData"))
    else {
        return;
    };
    save.saved_at = attr_i64(res, node, "SaveTime").filter(|&time| time > 0);
    save.playtime_seconds = attr_i64(res, node, "TimeStamp");
    save.save_game_type = attr_i64(res, node, "SaveGameType");
    save.save_kind = save.save_game_type.and_then(|kind| match kind {
        0 => Some(SaveKind::Manual),
        1 => Some(SaveKind::Quick),
        2 => Some(SaveKind::Auto),
        _ => None,
    });
    save.save_number = attr_i64(res, node, "SaveGameID");
    save.level = attr_string(res, node, "Level").filter(|id| is_script_id(id));
    save.act = save.level.as_deref().and_then(tables::act_of_level);
    save.sub_region = attr_string(res, node, "CurrentSubRegion").filter(|id| is_script_id(id));
    save.leader_name = attr_string(res, node, "LeaderName");
    save.campaign_id = attr_string(res, node, "GameID").filter(|id| is_uuid(id));
    save.seed = attr_i64(res, node, "Seed");
    save.original_platform = attr_i64(res, node, "OriginalPlatform");
    save.tutorial_finished = attr_bool(res, node, "TutorialFinished");
    save.modded = attr_bool(res, node, "Modded");
    save.has_unofficial_mods = attr_bool(res, node, "HasUnofficialMods");
    save.crossplay = attr_bool(res, node, "Crossplay");
    save.disabled_single_save = attr_bool(res, node, "DisabledSingleSave");
    save.game_version = res
        .child(node, "GameVersions")
        .and_then(|versions| res.children(versions).last())
        .and_then(|version| attr_string(res, version, "Object"));

    let rulesets: Vec<RawId> = res
        .children_named(node, "Rulesets")
        .filter_map(|ruleset| attr_string(res, ruleset, "Object"))
        .filter(|id| is_uuid(id))
        .take(MAX_RULESETS)
        .map(|id| RawId {
            name: tables::ruleset_name(&id).map(str::to_owned),
            id,
        })
        .collect();
    let mut custom_modifiers = Vec::new();
    if let Some(values) = res.child(node, "CustomRulesetValues") {
        for object in res
            .children_named(values, "Object")
            .take(MAX_CUSTOM_MODIFIERS)
        {
            let Some(id) = attr_string(res, object, "MapKey").filter(|id| is_uuid(id)) else {
                continue;
            };
            let Some(modifier) = res.path(object, &["CustomRulesetValue", "Modifier"]) else {
                continue;
            };
            let value = match res.attr(modifier, "Value") {
                Some(lsf::Value::Bool(flag)) => Value::Bool(flag),
                Some(lsf::Value::Int(number)) => Value::from(number),
                Some(lsf::Value::UInt(number)) => Value::from(number),
                Some(lsf::Value::Float(number)) => serde_json::Number::from_f64(number)
                    .map(Value::Number)
                    .unwrap_or(Value::Null),
                Some(lsf::Value::Str(text)) => Value::from(text),
                _ => Value::Null,
            };
            custom_modifiers.push(RulesetModifier {
                name: tables::ruleset_modifier_name(&id).map(str::to_owned),
                id,
                kind: attr_i64(res, modifier, "Type").unwrap_or(0),
                value,
            });
        }
    }
    save.difficulty = Some(Difficulty {
        mode: DifficultyMode::Unknown,
        ids: Vec::new(),
        rulesets,
        custom_modifiers,
        dishonor_selection: non_null_uuid(attr_string(res, node, "DishonorDifficultySelection")),
        level: attr_i64(res, node, "Difficulty"),
    });

    if let Some(mods) = res.path(node, &["ModuleSettings", "Mods"]) {
        for module in res.children_named(mods, "ModuleShortDesc").take(MAX_MODS) {
            let Some(name) = attr_string(res, module, "Name") else {
                continue;
            };
            save.mods.push(Mod {
                name,
                uuid: attr_string(res, module, "UUID").filter(|id| is_uuid(id)),
                folder: attr_string(res, module, "Folder"),
                version: attr_i64(res, module, "Version64").map(module_version),
                publish_handle: res
                    .attr(module, "PublishHandle")
                    .and_then(|value| value.as_u64())
                    .and_then(crate::safe_u64),
            });
        }
    }
}

fn read_info(info: &Value, save: &mut Save) {
    let text = |key: &str| info.get(key).and_then(Value::as_str).map(str::to_owned);
    save.save_name = text("Save Name");
    save.game_version = save.game_version.take().or_else(|| text("Game Version"));
    save.platform = text("Platform")
        .map(|platform| platform.to_ascii_lowercase())
        .filter(|platform| {
            platform
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        });
    if save.level.is_none() {
        save.level = text("Current Level").filter(|id| is_script_id(id));
        save.act = save.level.as_deref().and_then(tables::act_of_level);
    }
    let ids: Vec<String> = info
        .get("Difficulty")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(Value::as_str)
                .filter(|id| is_script_id(id))
                .take(MAX_DIFFICULTY_IDS)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let custom = save
        .difficulty
        .as_ref()
        .is_some_and(|difficulty| !difficulty.custom_modifiers.is_empty());
    // SaveInfo ids first, the ruleset names as a fallback.
    let ruleset_names: Vec<&str> = save
        .difficulty
        .as_ref()
        .map(|difficulty| {
            difficulty
                .rulesets
                .iter()
                .filter_map(|ruleset| ruleset.name.as_deref())
                .collect()
        })
        .unwrap_or_default();
    let has = |needle: &str| {
        ids.iter().any(|id| id.contains(needle))
            || ruleset_names
                .iter()
                .any(|name| name.contains(&needle.to_ascii_uppercase()))
    };
    let mode = if has("Honour") || has("Honor") {
        DifficultyMode::Honour
    } else if has("Custom") {
        DifficultyMode::Custom
    } else if has("Hard") {
        DifficultyMode::Tactician
    } else if has("Medium") {
        DifficultyMode::Balanced
    } else if has("Easy") {
        DifficultyMode::Explorer
    } else if custom {
        // Custom games list no difficulty id, only their modifiers.
        DifficultyMode::Custom
    } else {
        DifficultyMode::Unknown
    };
    let difficulty = save.difficulty.get_or_insert_with(|| Difficulty {
        mode: DifficultyMode::Unknown,
        ids: Vec::new(),
        rulesets: Vec::new(),
        custom_modifiers: Vec::new(),
        dishonor_selection: None,
        level: None,
    });
    difficulty.mode = mode;
    difficulty.ids = ids;

    let members = info
        .get("Active Party")
        .and_then(|party| party.get("Characters"))
        .and_then(Value::as_array);
    for member in members.into_iter().flatten().take(MAX_PARTY) {
        let get_text = |key: &str| member.get(key).and_then(Value::as_str);
        let get_int = |key: &str| member.get(key).and_then(Value::as_i64).unwrap_or(0);
        let classes = member
            .get("Classes")
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .take(MAX_CLASSES)
                    .filter_map(|class| {
                        Some(ActiveClass {
                            class: class.get("Main")?.as_str()?.to_owned(),
                            subclass: class
                                .get("Sub")
                                .and_then(Value::as_str)
                                .filter(|sub| !sub.is_empty())
                                .map(str::to_owned),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        save.active_party.push(ActiveMember {
            origin: get_text("Origin").unwrap_or("").to_owned(),
            race: get_text("Race").unwrap_or("").to_owned(),
            level: get_int("Level"),
            experience: get_int("Experience Points (Total)"),
            experience_current_level: get_int("Experience Points (Current level)"),
            classes,
            sub_region: get_text("Subregion")
                .filter(|id| !id.is_empty())
                .map(str::to_owned),
        });
    }
}

fn story_keep(name: &str) -> Keep {
    match name {
        "DB_Achievements_Completed"
        | "DB_Achievements_Progress"
        | "DB_Achievements_Progress_Character"
        | "DB_Achievements_Progress_User"
        | "DB_GlobalCounter"
        | "DB_ApprovalRating"
        | "DB_Avatars"
        | "DB_Players"
        | "DB_PartOfTheTeam"
        | "DB_CompanionCanPartner"
        | "DB_GLO_Tadpoled_Count"
        | "DB_GLO_Backgrounds_Completed"
        | "DB_GLO_ActivitiesPS5_CurrentActivity"
        | "DB_CampNight_Completed"
        | "DB_Achievements_BG3_Quest43_BookRead" => Keep::Facts,
        "DB_Dead" | "DB_Defeated" => Keep::Count,
        _ => Keep::Nothing,
    }
}

/// `S_Player_Karlach_2c76687d-...` becomes `S_Player_Karlach`.
fn strip_guid(name: &str) -> &str {
    match name.len().checked_sub(37) {
        Some(cut) if name.is_char_boundary(cut) && name[cut..].starts_with('_') => {
            let tail = &name[cut + 1..];
            if tail.len() == 36 && tail.bytes().filter(|&b| b == b'-').count() == 4 {
                return &name[..cut];
            }
            name
        }
        _ => name,
    }
}

/// The GUID at the end of a script name.
fn guid_suffix(name: &str) -> Option<&str> {
    let cut = name.len().checked_sub(36)?;
    let tail = name.get(cut..)?;
    is_uuid(tail).then_some(tail)
}

fn character_id(name: &str) -> Option<String> {
    let id = strip_guid(name);
    (is_script_id(id) && id.len() <= 128).then(|| id.to_owned())
}

#[derive(Default)]
struct Flags {
    /// Global flags set to true.
    global_true: u64,
    /// Every flag set to true on any character or item.
    object_true: HashSet<String>,
}

fn read_flags(res: &Resource) -> Flags {
    let mut flags = Flags::default();
    let collect = |owner: NodeId, out: &mut Vec<(String, bool)>| {
        if let Some(map) = res.path(owner, &["VariableManager", "FlagMap", "FlagContainerMap"]) {
            for object in res.children_named(map, "Object").take(MAX_FLAG_OBJECTS) {
                let Some(key) = attr_string(res, object, "MapKey") else {
                    continue;
                };
                let set = res
                    .child(object, "FlagContainerMap")
                    .and_then(|container| attr_bool(res, container, "Flags"))
                    .unwrap_or(false);
                out.push((key, set));
            }
        }
    };
    if let Some(helper) = res.region("OsirisVariableHelper") {
        let mut global = Vec::new();
        collect(helper, &mut global);
        flags.global_true = global.iter().filter(|(_, set)| *set).count() as u64;
    }
    if let Some(characters) = res
        .region("Characters")
        .and_then(|region| res.path(region, &["CharacterFactory", "Characters"]))
    {
        let mut all = Vec::new();
        for character in res
            .children_named(characters, "Character")
            .take(MAX_CHARACTERS)
        {
            collect(character, &mut all);
        }
        flags.object_true = all
            .into_iter()
            .filter(|(_, set)| *set)
            .map(|(key, _)| key)
            .collect();
    }
    flags
}

fn read_world(res: &Resource, flags: &Flags) -> World {
    let mut world = World {
        days_passed: None,
        camp_supplies: None,
        party_gold: None,
        quests: Vec::new(),
        quests_completed: 0,
        quests_closed: 0,
        recipes_known: 0,
        recipes: Vec::new(),
        camp_chest: Vec::new(),
        crimes_registered: None,
        gossips_completed: 0,
        gossips: Vec::new(),
        dialog_log_entries: 0,
        global_flags_set: flags.global_true,
        custom_books: 0,
    };
    if let Some(journal) = res.region("Journal") {
        if let Some(quests) = res.path(journal, &["Quests", "Quests"]) {
            let mut seen = HashSet::new();
            for progress in res
                .children_named(quests, "QuestsProgress")
                .take(MAX_QUESTS)
            {
                let Some(id) = attr_string(res, progress, "MapKey")
                    .filter(|id| is_script_id(id) && id.len() <= 128)
                else {
                    continue;
                };
                if !seen.insert(id.clone()) {
                    continue;
                }
                let quest = res.path(progress, &["MapValue", "Quest"]);
                let flag = |name: &str| quest.and_then(|node| attr_bool(res, node, name));
                let objective = quest
                    .and_then(|node| attr_string(res, node, "ObjectiveID"))
                    .filter(|id| is_script_id(id) && id.len() <= 160);
                let completed = objective
                    .as_deref()
                    .is_some_and(|id| id.ends_with("_COMPLETION"));
                let closed = flag("QuestDisabled").unwrap_or(false);
                world.quests_completed += u64::from(completed);
                world.quests_closed += u64::from(closed);
                world.quests.push(Quest {
                    id,
                    unlocked: flag("QuestUnlocked").unwrap_or(false),
                    closed,
                    completed,
                    objective,
                    steps: quest.map_or(0, |node| {
                        to_u32(res.children_named(node, "QuestUnlockedSteps").count())
                    }),
                });
            }
            world.quests.sort_by(|a, b| a.id.cmp(&b.id));
        }
        if let Some(logs) = res.child(journal, "DialogLogs") {
            world.dialog_log_entries = res.children_named(logs, "DialogLog").count() as u64;
        }
    }
    if let Some(crimes) = res.region("CrimeHandler") {
        world.crimes_registered = attr_i64(res, crimes, "CrimeIDCounter").filter(|&n| n >= 0);
    }
    if let Some(manager) = res
        .region("GameControl")
        .and_then(|region| res.child(region, "GossipManager"))
    {
        world.gossips_completed = res.children_named(manager, "CompletedGossips").count() as u64;
        world.gossips = res
            .children_named(manager, "CompletedGossips")
            .take(MAX_LIST)
            .filter_map(|gossip| attr_string(res, gossip, "UUID"))
            .filter(|id| is_uuid(id))
            .collect();
    }
    if let Some(books) = res
        .region("CustomBooks")
        .and_then(|region| res.child(region, "CustomBooks"))
    {
        world.custom_books = res.children_named(books, "Object").count() as u64;
    }
    world
}

fn read_story(story: &Story, flags: &Flags) -> StoryStats {
    let facts = |name: &str| story.facts.get(name).map(Vec::as_slice).unwrap_or(&[]);
    let text = |fact: &[osiris::Value], index: usize| -> Option<String> {
        fact.get(index)
            .and_then(osiris::Value::as_str)
            .map(str::to_owned)
    };
    let int =
        |fact: &[osiris::Value], index: usize| fact.get(index).and_then(osiris::Value::as_i64);
    let names = |db: &str, cap: usize| -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for fact in facts(db) {
            if let Some(id) = fact
                .first()
                .and_then(osiris::Value::as_str)
                .and_then(character_id)
                && !out.contains(&id)
            {
                out.push(id);
            }
            if out.len() >= cap {
                break;
            }
        }
        out
    };

    let mut achievements: Vec<String> = Vec::new();
    for fact in facts("DB_Achievements_Completed") {
        if let Some(id) = text(fact, 0).filter(|id| is_script_id(id) && id.len() <= 64)
            && !achievements.contains(&id)
            && achievements.len() < 128
        {
            achievements.push(id);
        }
    }
    achievements.sort();

    let mut achievement_progress = Vec::new();
    for (db, character_at) in [
        ("DB_Achievements_Progress", None),
        ("DB_Achievements_Progress_Character", Some(2)),
        // The third column is the player's user id: left out.
        ("DB_Achievements_Progress_User", None),
    ] {
        for fact in facts(db) {
            let (Some(id), Some(value)) = (text(fact, 0), int(fact, 1)) else {
                continue;
            };
            if !is_script_id(&id) || id.len() > 64 || achievement_progress.len() >= 512 {
                continue;
            }
            achievement_progress.push(AchievementProgress {
                id,
                value,
                character: character_at
                    .and_then(|at| fact.get(at))
                    .and_then(osiris::Value::as_str)
                    .and_then(character_id),
            });
        }
    }

    let mut counters = Vec::new();
    let mut long_rests = None;
    for fact in facts("DB_GlobalCounter").iter().take(MAX_LIST) {
        let (Some(id), Some(value)) = (text(fact, 0), int(fact, 1)) else {
            continue;
        };
        if id.len() > 128 || !is_script_id(&id) {
            continue;
        }
        if id == "Camp_Rest_Count" {
            long_rests = Some(value).filter(|&n| n >= 0);
        }
        counters.push(Counter { id, value });
    }
    counters.sort_by(|a, b| a.id.cmp(&b.id));

    let avatars = names("DB_Avatars", 64);
    let avatar_names: Vec<String> = facts("DB_Avatars")
        .iter()
        .filter_map(|fact| text(fact, 0))
        .collect();
    let mut approval = Vec::new();
    for fact in facts("DB_ApprovalRating").iter().take(MAX_APPROVALS) {
        let (Some(character), Some(avatar), Some(value)) = (
            fact.first()
                .and_then(osiris::Value::as_str)
                .and_then(character_id),
            text(fact, 1),
            int(fact, 2),
        ) else {
            continue;
        };
        let avatar = avatar_names
            .iter()
            .position(|name| *name == avatar)
            .unwrap_or(0);
        approval.push(Approval {
            character,
            avatar: u32::try_from(avatar).unwrap_or(0),
            value,
        });
    }

    // DB_CompanionCanPartner: companion, dating flag, partnered flag,
    // was-partnered flag, breakup flag, chose-other flag, dialog tag.
    let flag_set = |fact: &[osiris::Value], index: usize| {
        text(fact, index)
            .as_deref()
            .and_then(guid_suffix)
            .is_some_and(|key| flags.object_true.contains(key))
    };
    let mut romance = Vec::new();
    for fact in facts("DB_CompanionCanPartner").iter().take(MAX_ROMANCES) {
        let Some(character) = fact
            .first()
            .and_then(osiris::Value::as_str)
            .and_then(character_id)
        else {
            continue;
        };
        romance.push(Romance {
            character,
            dating: flag_set(fact, 1),
            partnered: flag_set(fact, 2),
            was_partnered: flag_set(fact, 3),
        });
    }

    let per_character = |db: &str| -> Vec<CharacterCount> {
        let mut out: Vec<CharacterCount> = Vec::new();
        for fact in facts(db).iter().take(MAX_LIST) {
            let (Some(character), Some(count)) = (
                fact.first()
                    .and_then(osiris::Value::as_str)
                    .and_then(character_id),
                int(fact, 1),
            ) else {
                continue;
            };
            out.push(CharacterCount { character, count });
        }
        out
    };
    let tadpoles = per_character("DB_GLO_Tadpoled_Count");
    let mut background_goals: Vec<CharacterGoals> = Vec::new();
    for fact in facts("DB_GLO_Backgrounds_Completed").iter().take(MAX_LIST) {
        let Some(character) = fact
            .first()
            .and_then(osiris::Value::as_str)
            .and_then(character_id)
        else {
            continue;
        };
        let goal = text(fact, 1).filter(|id| is_script_id(id) && id.len() <= 128);
        let index = match background_goals
            .iter()
            .position(|entry| entry.character == character)
        {
            Some(index) => index,
            None if background_goals.len() < 64 => {
                background_goals.push(CharacterGoals {
                    character,
                    count: 0,
                    goals: Vec::new(),
                });
                background_goals.len() - 1
            }
            None => continue,
        };
        if let Some(entry) = background_goals.get_mut(index) {
            entry.count += 1;
            if let Some(goal) = goal
                && entry.goals.len() < 256
            {
                entry.goals.push(goal);
            }
        }
    }
    // Camp nights: the night id with its GUID. Books: (user GUID, book id);
    // the user GUID is never kept.
    let list = |db: &str, column: usize| -> Vec<String> {
        let mut out: Vec<String> = facts(db)
            .iter()
            .take(MAX_LIST)
            .filter_map(|fact| text(fact, column))
            .map(|id| strip_guid(&id).to_owned())
            .filter(|id| is_script_id(id) && id.len() <= 128)
            .collect();
        out.sort();
        out.dedup();
        out
    };
    let camp_nights = list("DB_CampNight_Completed", 0);
    let books = list("DB_Achievements_BG3_Quest43_BookRead", 1);

    let count = |db: &str| story.counts.get(db).copied().unwrap_or(0) as u64;
    StoryStats {
        version: format!("{}.{}", story.major, story.minor),
        current_act: facts("DB_GLO_ActivitiesPS5_CurrentActivity")
            .first()
            .and_then(|fact| text(fact, 0))
            .filter(|id| is_script_id(id) && id.len() <= 64),
        achievements,
        achievement_progress,
        counters,
        long_rests,
        approval,
        romance,
        tadpoles,
        background_goals,
        party: names("DB_Players", 64),
        team: names("DB_PartOfTheTeam", 256),
        avatars,
        dead_count: count("DB_Dead"),
        defeated_count: count("DB_Defeated"),
        camp_nights_completed: facts("DB_CampNight_Completed").len() as u64,
        camp_nights,
        books_read: facts("DB_Achievements_BG3_Quest43_BookRead").len() as u64,
        books,
        goal_count: story.goal_count as u64,
        database_count: story.database_count as u64,
        complete: story.complete,
    }
}

fn raw_id(bytes: &[u8], name: Option<&str>) -> Option<RawId> {
    let bytes: [u8; 16] = bytes.get(..16)?.try_into().ok()?;
    if bytes.iter().all(|&b| b == 0) {
        return None;
    }
    Some(RawId {
        id: lsf::uuid_string(&bytes),
        name: name.map(str::to_owned),
    })
}

fn class_id(bytes: &[u8]) -> Option<RawId> {
    let mut id = raw_id(bytes, None)?;
    id.name = tables::class_name(&id.id).map(str::to_owned);
    Some(id)
}

fn feat_id(bytes: &[u8]) -> Option<RawId> {
    let mut id = raw_id(bytes, None)?;
    id.name = tables::feat_name(&id.id).map(str::to_owned);
    Some(id)
}

fn read_party(store: &NewAge, items: &items::Items, story: Option<&Story>) -> Vec<Character> {
    use crate::bytes::{i32_le, u64_le};

    let players = store.by_owner("game.v0.PlayerComponent");
    let mut party: Vec<u32> = players.keys().copied().collect();
    party.sort_unstable();
    // Recruited companions outside the party (at camp or elsewhere) follow.
    let mut others: Vec<u32> = store
        .owners("game.recruit.v0.RecruitedByComponent")
        .into_iter()
        .filter(|entity| !players.contains_key(entity))
        .collect();
    others.sort_unstable();
    others.dedup();
    let in_party: HashSet<u32> = party.iter().copied().collect();
    let mut roster = party;
    roster.extend(others);
    roster.truncate(MAX_ROSTER);
    if roster.is_empty() {
        return Vec::new();
    }
    let at_camp: HashSet<u32> = store
        .owners("game.camp.v1.PresenceComponent")
        .into_iter()
        .collect();

    // Script names by GUID, to name party members (companion templates use
    // their script GUID).
    let mut script_names: HashMap<String, String> = HashMap::new();
    let mut avatar_name: Option<String> = None;
    if let Some(story) = story {
        for db in ["DB_PartOfTheTeam", "DB_Players", "DB_Avatars"] {
            for fact in story.facts.get(db).map(Vec::as_slice).unwrap_or(&[]) {
                if let Some(name) = fact.first().and_then(osiris::Value::as_str)
                    && let (Some(guid), Some(id)) = (guid_suffix(name), character_id(name))
                {
                    script_names.insert(guid.to_owned(), id.clone());
                    if db == "DB_Avatars" && avatar_name.is_none() {
                        avatar_name = Some(id);
                    }
                }
            }
        }
    }

    let level = store.by_owner("game.stats.v0.LevelComponent");
    let available = store.by_owner("game.experience.v0.AvailableLevelComponent");
    let experience = store.by_owner("game.experience.v0.ExperienceComponent");
    let stats = store.by_owner("game.stats.v3.StatsComponent");
    let health = store.by_owner("game.stats.v0.HealthComponent");
    let classes = store.by_owner("game.stats.v0.ClassesComponent");
    let level_ups = store.by_owner("game.progression.v3.LevelUpComponent");
    let creation = store.by_owner("game.character_creation.v1.CharacterCreationStatsComponent");
    let avatars = store.by_owner("game.avatar.v0.AvatarComponent");
    let race = store.by_owner("game.race.v0.RaceComponent");
    let origin = store.by_owner("game.character_creation.v0.OriginComponent");
    let background = store.by_owner("game.character_creation.v0.BackgroundComponent");
    let god = store.by_owner("game.god.v0.GodComponent");
    let powers = store.by_owner("game.tadpole_tree.v0.PowerContainerComponent");
    let tree = store.by_owner("game.tadpole_tree.v1.TreeStateComponent");
    let tadpoled = store.by_owner("game.tadpole_tree.v0.TadpoledComponent");
    let half = store.by_owner("game.tadpole_tree.v0.HalfIllithidComponent");
    let prepared = store.by_owner("game.spell.v0.SpellBookPrepares");
    let resources = store.by_owner("game.action_resources.v1.Component");

    let abilities_at = |raw: &[u8], at: usize| -> Option<Abilities> {
        let score = |k: usize| i32_le(raw, at + 4 * k).map(i64::from);
        Some(Abilities {
            strength: score(0)?,
            dexterity: score(1)?,
            constitution: score(2)?,
            intelligence: score(3)?,
            wisdom: score(4)?,
            charisma: score(5)?,
        })
    };

    let mut out = Vec::new();
    for &entity in &roster {
        let is_avatar = avatars.contains_key(&entity);
        let id = if is_avatar {
            avatar_name.clone()
        } else {
            items
                .template(entity)
                .and_then(|template| script_names.get(template))
                .cloned()
        };
        let read_i32 = |map: &HashMap<u32, &[u8]>, at: usize| {
            map.get(&entity)
                .and_then(|raw| i32_le(raw, at))
                .map(i64::from)
        };
        let class_levels = classes
            .get(&entity)
            .map(|raw| {
                store
                    .range_at(raw, 0, 40)
                    .into_iter()
                    .take(MAX_CLASSES)
                    .filter_map(|entry| {
                        Some(ClassLevel {
                            class: class_id(entry.get(..16)?)?,
                            subclass: class_id(entry.get(16..32)?),
                            level: i64::from(i32_le(entry, 32)?),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let history: Vec<LevelUp> = level_ups
            .get(&entity)
            .map(|raw| {
                store
                    .range_at(raw, 0, 8)
                    .into_iter()
                    .take(MAX_LEVEL_UPS)
                    .filter_map(|pointer| {
                        let pointer = u64_le(pointer, 0)?;
                        let record = store.read(pointer, 96);
                        let data = record.or_else(|| store.read(pointer, 48))?;
                        Some(LevelUp {
                            class: class_id(data.get(..16)?)?,
                            subclass: class_id(data.get(16..32)?),
                            feat: feat_id(data.get(32..48)?),
                            choices: record
                                .map(|record| sheet::choices(store, record))
                                .unwrap_or_default(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let creation_raw = creation.get(&entity);
        let creation_abilities = creation_raw.and_then(|raw| {
            let increments: Vec<i64> = store
                .range_at(raw, 72, 4)
                .into_iter()
                .filter_map(|value| i32_le(value, 0).map(i64::from))
                .collect();
            // Index 0 is "no ability"; scores start at 8 before point buy.
            let score = |k: usize| increments.get(k).map(|inc| 8 + inc);
            Some(Abilities {
                strength: score(1)?,
                dexterity: score(2)?,
                constitution: score(3)?,
                intelligence: score(4)?,
                wisdom: score(5)?,
                charisma: score(6)?,
            })
        });
        let illithid_powers = powers
            .get(&entity)
            .map(|raw| {
                let mut list: Vec<String> = store
                    .range_at(raw, 0, 16)
                    .into_iter()
                    .take(MAX_ILLITHID_POWERS)
                    .filter_map(|view| store.string_at(view, 0))
                    .filter(|name| is_script_id(name) && name.len() <= 128)
                    .map(str::to_owned)
                    .collect();
                list.sort();
                list.dedup();
                list
            })
            .unwrap_or_default();

        let background = background.get(&entity).and_then(|raw| raw_id(raw, None));
        let background_info = background
            .as_ref()
            .and_then(|background| tables::background(&background.id));
        let background = background.map(|mut background| {
            background.name = background_info.map(|(name, _)| name.to_owned());
            background
        });
        // Skills: the background's two, then every skill pick.
        let mut skill_proficiencies: Vec<Skill> = background_info
            .map(|(_, skills)| skills.to_vec())
            .unwrap_or_default();
        let mut expertise: Vec<Skill> = Vec::new();
        let mut learned_spells: Vec<String> = Vec::new();
        let mut selected_passives: Vec<String> = Vec::new();
        for choice in history.iter().flat_map(|level_up| &level_up.choices) {
            match choice.kind {
                ChoiceKind::Skill => skill_proficiencies.extend(&choice.skills),
                ChoiceKind::Expertise => expertise.extend(&choice.skills),
                ChoiceKind::Spell => apply_picks(&mut learned_spells, choice),
                ChoiceKind::Passive => apply_picks(&mut selected_passives, choice),
                _ => {}
            }
        }
        skill_proficiencies.sort();
        skill_proficiencies.dedup();
        expertise.sort();
        expertise.dedup();
        learned_spells.sort();
        learned_spells.dedup();
        selected_passives.sort();
        selected_passives.dedup();

        let (mut equipment, inventory) = items.holdings(entity);
        equipment.sort_by_key(|item| item.slot);
        equipment.truncate(MAX_EQUIPPED);
        let gold = items::gold(&inventory, GOLD_TEMPLATE) + items::gold(&equipment, GOLD_TEMPLATE);
        out.push(Character {
            id,
            avatar: is_avatar,
            name: creation_raw
                .and_then(|raw| store.string_at(raw, 56))
                .map(str::to_owned),
            level: read_i32(&level, 0),
            available_level: read_i32(&available, 0),
            experience: read_i32(&experience, 0),
            abilities: stats.get(&entity).and_then(|raw| abilities_at(raw, 8)),
            hit_points: read_i32(&health, 0),
            max_hit_points: read_i32(&health, 4),
            classes: class_levels,
            level_ups: history,
            creation_abilities,
            race: race.get(&entity).and_then(|raw| {
                let mut id = raw_id(raw, None)?;
                id.name = tables::race_name(&id.id).map(str::to_owned);
                Some(id)
            }),
            origin: origin.get(&entity).and_then(|raw| {
                let mut id = raw_id(raw, None)?;
                id.name = tables::origin_name(&id.id).map(str::to_owned);
                Some(id)
            }),
            background,
            deity: god.get(&entity).and_then(|raw| {
                let mut id = raw_id(raw, None)?;
                id.name = tables::deity_name(&id.id).map(str::to_owned);
                Some(id)
            }),
            illithid_powers,
            tadpoled: tadpoled.contains_key(&entity),
            half_illithid: half.contains_key(&entity),
            tadpole_tree_state: tree
                .get(&entity)
                .and_then(|raw| u64_le(raw, 0))
                .and_then(|pointer| store.read(pointer, 1))
                .and_then(|value| value.first().copied())
                .map(i64::from),
            gold,
            in_party: in_party.contains(&entity),
            at_camp: at_camp.contains(&entity),
            equipment,
            inventory,
            skill_proficiencies,
            expertise,
            learned_spells,
            selected_passives,
            prepared_spells: prepared
                .get(&entity)
                .map(|raw| sheet::prepared_spells(store, raw))
                .unwrap_or_default(),
            resources: resources
                .get(&entity)
                .map(|raw| sheet::resources(store, raw))
                .unwrap_or_default(),
        });
    }
    out
}

/// Adds a selector's picks to a list and applies its swaps.
fn apply_picks(list: &mut Vec<String>, choice: &LevelUpChoice) {
    for swap in &choice.swaps {
        list.retain(|name| *name != swap.from);
        list.push(swap.to.clone());
    }
    list.extend(choice.picks.iter().cloned());
    list.truncate(MAX_PICKS);
}
