//! Reads the document sections out of a decoded save.

use std::collections::{BTreeMap, BTreeSet};

use super::doc::{
    CardCount, Character, Content, Counter, Deck, Difficulty, Dlc, EntryStatus, EquippedItem,
    Expansion, Facts, GameClock, Gwent, Horse, Inventory, Item, Journal, JournalFile, KindCounts,
    Location, MapState, ModEntry, Mods, MutagenSlot, Mutation, Mutations, NewGamePlus, PathPoints,
    Points, Position, Quest, QuestKind, RawId, SaveHistory, Skill, SkillSlot, Stat, StatusCounts,
    Story, Times, Version,
};
use super::facts::{self, FactTable};
use super::gwent_cards;
use super::inventory;
use super::journal::{self, Section};
use super::payload::{Save, Tag};
use super::quest_titles;
use super::stream::{self, Record, Val};
use super::tables;

/// Top-level blocks a light read decodes.
pub const LIGHT_BLOCKS: &[&str] = &[
    "saveInfo",
    "gameProp",
    "timeManger",
    "worldInfo",
    "NewGamePlus",
    "CModHandlerSystem",
];

/// The player's static `IdTag` and the player horse's.
const PLAYER_TAG: [u8; 17] = [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0];
const HORSE_TAG: [u8; 17] = [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0];

const MAX_COUNTERS: usize = 256;
const MAX_EPILOGUE: usize = 512;

/// What both light and deep reads take from the small header blocks.
#[derive(Default)]
pub struct Common {
    pub playthrough_id: Option<String>,
    pub history: Option<History>,
    pub play_time_seconds: Option<u64>,
    pub engine_time_seconds: Option<u64>,
    pub game_clock_seconds: Option<u64>,
    pub last_scene_game_seconds: Option<u64>,
    pub zone: Option<String>,
    pub world: Option<RawId>,
    pub ngp_unlocked: Option<bool>,
    pub ngp_active: Option<bool>,
    pub mods: Option<Mods>,
}

pub struct History {
    pub summary: SaveHistory,
    pub first_ms: Option<i64>,
    pub last_raw: Option<u64>,
    pub monotonic: bool,
    pub count_matches: bool,
}

pub fn common(save: &Save) -> Common {
    let mut out = Common::default();
    if let Some(info) = save.top("saveInfo") {
        read_save_info(save, info, &mut out);
    }
    if let Some(prop) = save.top("gameProp") {
        out.play_time_seconds = save
            .var(prop, "GameTime")
            .and_then(|k| seconds(save.f64_of(k)));
        out.engine_time_seconds = save
            .var(prop, "EngineTime")
            .and_then(|k| seconds(save.f64_of(k)));
        out.zone = save
            .var(prop, "zoneName")
            .and_then(|k| save.cname_of(k))
            .filter(|zone| !zone.is_empty())
            .map(|zone| clip(zone, 128));
        out.last_scene_game_seconds = save
            .var(prop, "recentDialogOrCutsceneEndGameTime")
            .and_then(|k| save.game_time_of(k))
            .and_then(|v| u64::try_from(v).ok());
    }
    if let Some(time) = save.top("timeManger") {
        out.game_clock_seconds = save
            .var(time, "time")
            .and_then(|k| save.game_time_of(k))
            .and_then(|v| u64::try_from(v).ok());
    }
    if let Some(world) = save.top("worldInfo") {
        out.world = save
            .var(world, "world")
            .and_then(|k| save.string_of(k))
            .and_then(|path| tables::world(&path));
    }
    if let Some(ngp) = save.top("NewGamePlus") {
        out.ngp_unlocked = save.var(ngp, "Enable").and_then(|k| save.bool_of(k));
        out.ngp_active = save.var(ngp, "active").and_then(|k| save.bool_of(k));
    }
    if let Some(mods) = save.top("CModHandlerSystem") {
        out.mods = read_mods(save, mods);
    }
    out
}

fn seconds(value: Option<f64>) -> Option<u64> {
    value
        .filter(|v| v.is_finite() && *v >= 0.0 && *v < 1e12)
        .map(|v| v.floor() as u64)
}

fn clip(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

fn read_save_info(save: &Save, info: usize, out: &mut Common) {
    let mut declared = None;
    let mut entries = 0u32;
    let mut types = [0u32; 4];
    let mut versions: Vec<u32> = Vec::new();
    let mut first_ms = None;
    let mut last_raw = None;
    let mut monotonic = true;
    for k in save.children(Some(info)) {
        if save.tag(k) != Tag::Var {
            continue;
        }
        match save.name(k) {
            "playthroughId" => {
                out.playthrough_id = save
                    .string_of(k)
                    .map(|id| {
                        id.trim_matches(|c: char| c == '\0' || c.is_whitespace())
                            .to_owned()
                    })
                    .filter(|id| {
                        !id.is_empty()
                            && id.len() <= 32
                            && id
                                .bytes()
                                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                    });
            }
            "count" => declared = save.u32_of(k),
            "time" => {
                let Some(raw) = save.u64_of(k) else { continue };
                if last_raw.is_some_and(|last| raw < last) {
                    monotonic = false;
                }
                if first_ms.is_none() {
                    first_ms = stamp_ms(raw);
                }
                last_raw = Some(raw);
                entries += 1;
            }
            "type" => {
                let kind = save.u32_of(k).unwrap_or(0) as usize;
                let slot = if (1..=3).contains(&kind) { kind } else { 0 };
                if let Some(count) = types.get_mut(slot) {
                    *count += 1;
                }
            }
            "v" => {
                if let Some(version) = save.u32_of(k)
                    && versions.last() != Some(&version)
                    && versions.len() < 32
                {
                    versions.push(version);
                }
            }
            _ => {}
        }
    }
    if entries == 0 {
        return;
    }
    out.history = Some(History {
        summary: SaveHistory {
            entries,
            new_games: types[1],
            saves: types[2],
            loads: types[3],
            other: types[0],
            save_versions: versions,
        },
        first_ms,
        last_raw,
        monotonic,
        count_matches: declared == Some(entries),
    });
}

/// The packed local date and time of the save history and the file name:
/// high word `year<<20 | (month-1)<<15 | (day-1)<<10`, low word
/// `hour<<22 | minute<<16 | second<<10 | millisecond`. Read as UTC.
pub fn stamp_ms(raw: u64) -> Option<i64> {
    let (high, low) = ((raw >> 32) as u32, raw as u32);
    let year = i64::from(high >> 20);
    let month = i64::from((high >> 15) & 0x1f) + 1;
    let day = i64::from((high >> 10) & 0x1f) + 1;
    let hour = i64::from(low >> 22);
    let minute = i64::from((low >> 16) & 0x3f);
    let second = i64::from((low >> 10) & 0x3f);
    let milli = i64::from(low & 0x3ff);
    if !(2015..=2099).contains(&year)
        || month > 12
        || hour > 23
        || minute > 59
        || second > 59
        || milli > 999
        || high & 0x3ff != 0
    {
        return None;
    }
    let days = days_from_civil(year, month, day);
    Some(((days * 24 + hour) * 60 + minute) * 60_000 + second * 1000 + milli)
}

/// Days since 1970-01-01 for a proleptic Gregorian date.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn read_mods(save: &Save, system: usize) -> Option<Mods> {
    let data = save.child(system, "ModNameSaveData")?;
    let modded = save
        .var(data, "IsModdedSave")
        .and_then(|k| save.bool_of(k))?;
    let mut list: Vec<ModEntry> = Vec::new();
    let mut pending_id = None;
    for k in save.descendants(data) {
        if save.tag(k) != Tag::Var {
            continue;
        }
        match save.name(k) {
            "ModID" => pending_id = save.u64_of(k).map(|v| v as i64),
            "ModName" => {
                if let Some(name) = save.string_of(k).filter(|n| !n.is_empty())
                    && list.len() < 256
                {
                    list.push(ModEntry {
                        name: clip(&name, 256),
                        id: pending_id.take().filter(|&id| id >= -1),
                    });
                }
            }
            _ => {}
        }
    }
    Some(Mods { modded, list })
}

pub fn version(save: &Save) -> Version {
    let initial_build = save
        .top("InitialBuildIDBlock")
        .and_then(|k| save.var(k, "InitialBuildID"))
        .and_then(|k| save.string_of(k))
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
        .map(|text| clip(&text, 128));
    Version {
        save_version: save.header[0],
        game_version: save.header[1],
        build_version: save.header[2],
        initial_build,
    }
}

pub fn times(common: &Common) -> Times {
    Times {
        play_time_seconds: common.play_time_seconds,
        engine_time_seconds: common.engine_time_seconds,
        game_clock: common.game_clock_seconds.map(|total| GameClock {
            total_seconds: total,
            days_elapsed: total / 86_400,
            hour: ((total % 86_400) / 3600) as u32,
            minute: ((total % 3600) / 60) as u32,
        }),
        last_scene_game_seconds: common.last_scene_game_seconds,
    }
}

pub fn location(save: &Save, common: &Common, player: Option<&PlayerData>) -> Location {
    let mut out = Location {
        world: common.world.clone(),
        zone: common.zone.clone(),
        ..Location::default()
    };
    if let Some(info) = save.top("AdditionalSaveInfo") {
        out.loading_screen = save
            .var(info, "LoadingScreenName")
            .and_then(|k| save.cname_of(k))
            .filter(|n| !n.is_empty())
            .map(|n| clip(n, 128));
        out.quest_loading_video = save
            .var(info, "QuestLoadingVideo")
            .and_then(|k| save.string_of(k))
            .filter(|n| !n.is_empty())
            .map(|n| clip(&n, 256));
    }
    if let Some(player) = save.top("universe").and_then(|u| save.child(u, "Player")) {
        out.position = save
            .var(player, "position")
            .and_then(|k| save.vector_of(k))
            .filter(|v| v.iter().all(|c| c.is_finite() && c.abs() <= 100_000.0))
            .map(|[x, y, z]| Position {
                x: round2(x),
                y: round2(y),
                z: round2(z),
            });
        out.player_template = save
            .var(player, "template")
            .and_then(|k| save.string_of(k))
            .map(|path| journal::stem(&path).to_owned())
            .filter(|stem| !stem.is_empty())
            .map(|stem| clip(&stem, 128));
    }
    if let Some(player) = player {
        out.on_horse = player.on_horse;
        out.on_boat = player.on_boat;
    }
    if let Some(cached) = save
        .top("CCommonMapManager")
        .and_then(|m| save.child(m, "CachedWorldDataMap"))
    {
        let mut path = None;
        let mut seen = BTreeSet::new();
        for k in save.descendants(cached) {
            match save.name(k) {
                "CachedWorldDataPath" => path = save.string_of(k),
                "CachedWorldVisited" => {
                    if save.bool_of(k) == Some(true)
                        && let Some(world) = path.take().and_then(|p| tables::world(&p))
                        && world.id != "dummy"
                        && out.visited_worlds.len() < 64
                        && seen.insert(world.id.clone())
                    {
                        out.visited_worlds.push(world);
                    }
                }
                _ => {}
            }
        }
    }
    out
}

fn round2(v: f32) -> f64 {
    (f64::from(v) * 100.0).round() / 100.0
}

/// The player entity's decoded stream.
pub struct PlayerData {
    pub records: Vec<Record>,
    pub inventory: Option<inventory::Inventory>,
    pub on_horse: Option<bool>,
    pub on_boat: Option<bool>,
}

/// Finds an `entityData` block by its static `IdTag` and decodes its stream.
fn entity_stream(
    save: &Save,
    tag: &[u8; 17],
    streams_ok: &mut bool,
) -> Option<(Vec<Record>, Option<inventory::Inventory>)> {
    for k in 0..save.len() {
        if save.tag(k) != Tag::Block || save.name(k) != "entityData" {
            continue;
        }
        if save.var(k, "idTag").map(|v| save.value(v)) != Some(&tag[..]) {
            continue;
        }
        let Some(ss) = save.child_stream(k) else {
            continue;
        };
        let Some((body, version)) = stream::body(save.value(ss)) else {
            *streams_ok = false;
            continue;
        };
        // Entities of unloaded areas keep the stream of the save that last
        // wrote them, so only the player's must carry the current version.
        if tag == &PLAYER_TAG {
            *streams_ok &= version == save.header;
        }
        let (records, used) = stream::records(save, body);
        let tail = body.get(used..).unwrap_or(&[]);
        let items = inventory::parse(save, tail, version[0]);
        return Some((records, items));
    }
    None
}

pub fn player(save: &Save, streams_ok: &mut bool) -> Option<PlayerData> {
    let (records, inventory) = entity_stream(save, &PLAYER_TAG, streams_ok)?;
    let ai = stream::block(&records, "ai");
    let on_horse = ai
        .and_then(|ai| stream::prop(ai, "wasMountedWhenSaving"))
        .and_then(Val::bool)
        .or(ai.map(|_| false));
    let on_boat = ai
        .and_then(|ai| stream::prop(ai, "wasMountedOnBoatWhenSaving"))
        .and_then(Val::bool)
        .or(ai.map(|_| false));
    Some(PlayerData {
        records,
        inventory,
        on_horse,
        on_boat,
    })
}

pub fn horse(save: &Save, streams_ok: &mut bool) -> Option<Horse> {
    let (_, inventory) = entity_stream(save, &HORSE_TAG, streams_ok)?;
    let inventory = inventory?;
    Some(Horse {
        inventory_complete: inventory.complete,
        items: inventory
            .items
            .iter()
            .map(|item| item_doc(item, None))
            .collect(),
    })
}

/// One decoded record as a document item.
fn item_doc(item: &inventory::Item, equipped_slot: Option<u32>) -> Item {
    let names = |list: &[String], max: usize| -> Vec<String> {
        list.iter()
            .filter(|n| !n.is_empty())
            .take(max)
            .map(|n| clip(n, 128))
            .collect()
    };
    let named = |name: &str| (!name.is_empty()).then(|| clip(name, 128));
    Item {
        item: if item.name.is_empty() {
            "?".to_owned()
        } else {
            clip(&item.name, 128)
        },
        quantity: item.quantity,
        durability: (item.durability.is_finite() && item.durability >= 0.0)
            .then(|| f64::from(item.durability)),
        sockets: (item.sockets > 0).then(|| u32::from(item.sockets)),
        upgrades: names(&item.upgrades, 3),
        enchantment: item.enchantment.as_deref().and_then(named),
        // `Dye Default` is the undyed state.
        dye: named(&item.dye).filter(|dye| dye != "Dye Default"),
        equipped_slot,
        mounted: item
            .mounted
            .as_deref()
            .and_then(named)
            .map(|m| clip(&m, 64)),
        modifiers: item
            .modifiers
            .iter()
            .filter(|(name, _)| !name.is_empty())
            .take(64)
            .map(|(name, value)| Counter {
                name: clip(name, 256),
                value: i64::from(*value).min(10_000_000),
            })
            .collect(),
        abilities: names(&item.abilities, 64),
    }
}

/// The names in an array-of-CName property.
fn name_list(entity: &[Record], name: &str, max: usize) -> Vec<String> {
    stream::prop(entity, name).map_or_else(Vec::new, |v| {
        v.items()
            .iter()
            .filter_map(Val::name)
            .filter(|n| !n.is_empty())
            .take(max)
            .map(|n| clip(n, 128))
            .collect()
    })
}

fn int(value: Option<&Val>) -> Option<i64> {
    value.and_then(Val::int)
}

/// 999999 marks slots opened by mutation research, not by level.
fn unlock_level(value: Option<&Val>) -> Option<u32> {
    int(value)
        .filter(|&level| level != 999_999)
        .and_then(|level| u32::try_from(level).ok())
}

fn count_names(entity: &[Record], name: &str) -> u32 {
    stream::prop(entity, name).map_or(0, |v| v.items().len() as u32)
}

fn find_block_deep<'a>(records: &'a [Record], name: &str, depth: usize) -> Option<&'a [Record]> {
    if depth > 8 {
        return None;
    }
    for record in records {
        if let Record::Block(block, inner) = record {
            if block == name {
                return Some(inner);
            }
            if let Some(found) = find_block_deep(inner, name, depth + 1) {
                return Some(found);
            }
        }
    }
    None
}

pub fn character(player: &PlayerData) -> Option<Character> {
    let entity = stream::block(&player.records, "Entity")?;
    let levels = stream::prop(entity, "levelManager")?;
    let level = int(levels.get("level")).and_then(|v| u32::try_from(v).ok())?;
    let points = levels.get("points").map(Val::items).unwrap_or(&[]);
    let pair = |index: usize| {
        let point = points.get(index)?;
        let free = u32::try_from(int(point.get("free")).unwrap_or(0)).ok()?;
        let used = u32::try_from(int(point.get("used")).unwrap_or(0)).ok()?;
        Some(Points {
            free,
            used,
            total: free.saturating_add(used),
        })
    };
    let ability = stream::prop(entity, "abilityManager");
    let get = |name: &str| ability.and_then(|a| a.get(name));

    let mut vitality = None;
    let (mut stamina, mut toxicity, mut adrenaline) = (None, None, None);
    for stat in get("statPoints").map(Val::items).unwrap_or(&[]) {
        let value = Stat {
            current: stat
                .get("current")
                .and_then(Val::float)
                .filter(|v| v.is_finite()),
            max: stat
                .get("max")
                .and_then(Val::float)
                .filter(|v| v.is_finite())
                .unwrap_or(0.0),
        };
        match stat.get("type").and_then(Val::name) {
            None => vitality = Some(value),
            Some("BCS_Stamina") => stamina = Some(value),
            Some("BCS_Toxicity") => toxicity = Some(value),
            Some("BCS_Focus") => adrenaline = Some(value),
            _ => {}
        }
    }

    let path_points = get("pathPointsSpent").map(|v| {
        let at = |i: usize| v.items().get(i).and_then(Val::int).unwrap_or(0) as i32;
        PathPoints {
            combat: at(1),
            signs: at(2),
            alchemy: at(3),
            general: at(4),
        }
    });

    let mut skills = Vec::new();
    for skill in get("skills").map(Val::items).unwrap_or(&[]) {
        let level = int(skill.get("level")).unwrap_or(0);
        let Some(id) = skill.get("skillType").and_then(Val::name) else {
            continue;
        };
        if level > 0 && skills.len() < 400 {
            skills.push(Skill {
                id: clip(id, 64),
                level: level as u32,
                path: skill
                    .get("skillPath")
                    .and_then(Val::name)
                    .map(|p| clip(p, 64)),
            });
        }
    }

    let mut skill_slots = Vec::new();
    for slot in get("skillSlots")
        .map(Val::items)
        .unwrap_or(&[])
        .iter()
        .take(64)
    {
        skill_slots.push(SkillSlot {
            slot: int(slot.get("id")).unwrap_or(0).clamp(0, 64) as u32,
            skill: slot
                .get("socketedSkill")
                .and_then(Val::name)
                .filter(|s| !s.is_empty() && *s != "S_SUndefined")
                .map(|s| clip(s, 64)),
            unlocked: slot.get("unlocked").and_then(Val::bool).unwrap_or(false),
            unlock_level: unlock_level(slot.get("unlockedOnLevel")),
        });
    }

    let names_by_uid: BTreeMap<u32, &str> = player
        .inventory
        .as_ref()
        .map(|inv| {
            inv.items
                .iter()
                .map(|item| (item.unique_id, item.name.as_str()))
                .collect()
        })
        .unwrap_or_default();
    let mut mutagen_slots = Vec::new();
    for (index, slot) in get("mutagenSlots")
        .map(Val::items)
        .unwrap_or(&[])
        .iter()
        .take(16)
        .enumerate()
    {
        let uid = slot.get("item").and_then(Val::unique_id).unwrap_or(0);
        mutagen_slots.push(MutagenSlot {
            slot: index as u32 + 1,
            item: (uid != 0)
                .then(|| names_by_uid.get(&uid).map(|n| clip(n, 128)))
                .flatten(),
            unlock_level: unlock_level(slot.get("unlockedAtLevel")),
        });
    }

    let mutations = get("mutations").map(|list| {
        let mut out = Vec::new();
        let (mut researched, mut started) = (0, 0);
        for mutation in list.items().iter().take(16) {
            let Some(id) = mutation.get("type").and_then(Val::name) else {
                continue;
            };
            // Research spends mutagens of each colour and skill points;
            // `overallProgress` stays -1 even on researched mutations.
            let progress = mutation.get("progress");
            let field = |name: &str| {
                progress
                    .and_then(|p| p.get(name))
                    .and_then(Val::int)
                    .unwrap_or(0)
                    .clamp(0, 1000)
            };
            let (mut used, mut required, mut complete) = (0, 0, true);
            for colour in ["red", "blue", "green", "skillpoints"] {
                let need = field(&format!("{colour}Required"));
                let have = field(&format!("{colour}Used")).min(need);
                used += have;
                required += need;
                complete &= have >= need;
            }
            let done = complete && required > 0;
            researched += u32::from(done);
            started += u32::from(used > 0);
            out.push(Mutation {
                id: clip(id, 64),
                researched: done,
                progress: if required > 0 {
                    (used * 100 / required) as u32
                } else {
                    0
                },
            });
        }
        Mutations {
            // Fields equal to their default are left out of the stream.
            enabled: Some(
                get("isMutationSystemEnabled")
                    .and_then(Val::bool)
                    .unwrap_or(false),
            ),
            researched,
            started,
            list: out,
            equipped: get("equippedMutation")
                .and_then(Val::name)
                .filter(|m| !m.is_empty() && *m != "EPMT_None")
                .map(|m| clip(m, 64)),
        }
    });

    let head = find_block_deep(entity, "HeadManager", 0);
    let head_flag = |name: &str| {
        head.and_then(|h| stream::prop(h, name))
            .and_then(Val::bool)
            .or(head.map(|_| false))
    };

    Some(Character {
        level,
        skill_points: pair(0),
        experience: pair(1),
        difficulty: get("usedDifficultyMode")
            .and_then(Val::name)
            .and_then(Difficulty::from_game),
        vitality,
        stamina,
        toxicity,
        adrenaline,
        path_points,
        skills,
        skill_slots,
        mutagen_slots,
        mutations,
        known_schematics: count_names(entity, "craftingSchematics"),
        known_recipes: count_names(entity, "alchemyRecipes"),
        books_read: count_names(entity, "booksRead"),
        unlocked_appearances: count_names(entity, "unlockedAppearances"),
        schematics: name_list(entity, "craftingSchematics", 10_000),
        recipes: name_list(entity, "alchemyRecipes", 10_000),
        books: name_list(entity, "booksRead", 10_000),
        appearances: name_list(entity, "unlockedAppearances", 10_000),
        equipped_sign: stream::prop(entity, "equippedSign")
            .and_then(Val::name)
            .filter(|n| !n.is_empty())
            .map(|n| clip(n, 64)),
        has_tattoo: head_flag("HasTattoo"),
        has_demon_mark: head_flag("HasDemonMark"),
        has_scar: head_flag("HasScar"),
        immortality_flags: int(stream::prop(entity, "immortalityFlags")).map(|v| v as u32),
    })
}

pub fn inventory(player: &PlayerData) -> Option<Inventory> {
    let items = player.inventory.as_ref()?;
    let entity = stream::block(&player.records, "Entity").unwrap_or(&[]);
    let names_by_uid: BTreeMap<u32, &str> = items
        .items
        .iter()
        .map(|item| (item.unique_id, item.name.as_str()))
        .collect();
    let mut equipped = Vec::new();
    let mut slot_by_uid: BTreeMap<u32, u32> = BTreeMap::new();
    for (index, slot) in stream::prop(entity, "itemSlots")
        .map(Val::items)
        .unwrap_or(&[])
        .iter()
        .enumerate()
        .take(64)
    {
        let uid = slot.unique_id().unwrap_or(0);
        if uid == 0 {
            continue;
        }
        slot_by_uid.entry(uid).or_insert(index as u32);
        if let Some(name) = names_by_uid.get(&uid) {
            equipped.push(EquippedItem {
                slot: index as u32,
                slot_name: tables::equipment_slot(index).map(str::to_owned),
                item: clip(name, 128),
            });
        }
    }
    let mut gear = BTreeSet::new();
    let mut crowns = 0u32;
    let mut cards = 0u32;
    let mut ngp = 0u32;
    let mut total = 0u64;
    for item in &items.items {
        total += u64::from(item.quantity);
        if item.name == "Crowns" {
            crowns = crowns.saturating_add(item.quantity);
        }
        if item.name.starts_with("gwint_card_") {
            cards += 1;
        }
        if item.modifiers.iter().any(|(m, _)| m == "NGPItemAdjusted") {
            ngp += 1;
        }
        if tables::is_witcher_gear(&item.name) && gear.len() < 512 {
            gear.insert(clip(&item.name, 128));
        }
    }
    Some(Inventory {
        complete: items.complete,
        records: items.items.len() as u32,
        total_quantity: total,
        crowns: crowns.min(i32::MAX as u32),
        gwent_card_items: cards,
        new_game_plus_items: ngp,
        equipped,
        witcher_gear: gear.into_iter().collect(),
        set_pieces_equipped: stream::prop(entity, "amountOfSetPiecesEquipped")
            .map(|v| {
                v.items()
                    .iter()
                    .take(32)
                    .map(|i| i.int().unwrap_or(0) as i32)
                    .collect()
            })
            .unwrap_or_default(),
        items: items
            .items
            .iter()
            .map(|item| item_doc(item, slot_by_uid.get(&item.unique_id).copied()))
            .collect(),
    })
}

pub fn facts(save: &Save, streams_ok: &mut bool) -> Option<FactTable> {
    let block = save.top("facts")?;
    let ss = save.child_stream(block)?;
    let (body, version) = stream::body(save.value(ss))?;
    *streams_ok &= version == save.header;
    facts::parse(body)
}

pub fn facts_doc(table: &FactTable) -> Facts {
    let mut stats = Vec::new();
    let mut gwent = Vec::new();
    let mut epilogue = Vec::new();
    let (mut killed, mut contracts, mut nests, mut books, mut liberated) = (0, 0, 0, 0, 0);
    let mut contests = Vec::new();
    let (mut killed_list, mut nest_list, mut liberated_list, mut readables) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let push = |list: &mut Vec<String>, name: &str, max: usize| {
        if list.len() < max && !name.is_empty() {
            list.push(clip(name, 256));
        }
    };
    let counter = |name: &str, value: i64| Counter {
        name: clip(name, 256),
        value: value.clamp(-10_000_000, 10_000_000),
    };
    for fact in &table.facts {
        let name = fact.name.as_str();
        let set = fact.sum > 0;
        if name.starts_with("ach_")
            || name.starts_with("statistic_")
            || name.starts_with("statistics_")
        {
            if stats.len() < MAX_COUNTERS {
                stats.push(counter(name, fact.sum));
            }
        } else if name == "gwent_difficulty"
            || name.starts_with("GwentTournament")
            || name == "HasGwentTournamentDeck"
            || name.contains("gwint_game_won")
        {
            if gwent.len() < MAX_COUNTERS {
                gwent.push(counter(name, fact.sum));
            }
        } else if (name.starts_with("q505_")
            || name.starts_with("q605_")
            || name.starts_with("q705_"))
            && !name.contains("_hit")
            && epilogue.len() < MAX_EPILOGUE
        {
            epilogue.push(counter(name, fact.sum));
        }
        if is_contest(name) && contests.len() < 1024 {
            contests.push(counter(name, fact.sum));
        }
        if !set {
            continue;
        }
        if let Some(actor) = name
            .strip_prefix("actor_")
            .and_then(|n| n.strip_suffix("_was_killed"))
        {
            killed += 1;
            push(&mut killed_list, actor, 10_000);
            if actor.starts_with("mh") {
                contracts += 1;
            }
        }
        if name.ends_with("_nest_destr") || name.ends_with("_nest_destroyed") {
            nests += 1;
            push(&mut nest_list, name, 10_000);
        }
        if let Some(readable) = name.strip_prefix("BookReadState_") {
            books += 1;
            push(&mut readables, readable, 100_000);
        }
        if let Some(place) = name.strip_suffix("_liberated") {
            liberated += 1;
            push(&mut liberated_list, place, 10_000);
        }
    }
    Facts {
        complete: table.complete,
        count: table.facts.len() as u32,
        records: table.facts.iter().map(|f| f.records).sum(),
        achievement_stats: stats,
        gwent,
        epilogue,
        actors_killed: killed,
        contract_monsters_killed: contracts,
        nests_destroyed: nests,
        readables_read: books,
        places_liberated: liberated,
        contests,
        killed: killed_list,
        nests: nest_list,
        liberated: liberated_list,
        readables,
    }
}

/// Facts that record a contest's result: races, fistfights, Gwent games.
fn is_contest(name: &str) -> bool {
    name.ends_with("_won")
        || name.ends_with("_lost")
        || name.contains("_won_")
        || name.contains("race_first")
        || name.contains("defeated_in_gwint")
        || (name.contains("gwint") && name.contains("defeated"))
}

pub fn new_game_plus(common: &Common, facts: Option<&FactTable>) -> NewGamePlus {
    NewGamePlus {
        unlocked: common.ngp_unlocked,
        active: common.ngp_active,
        fact: facts.map(|f| f.get("NewGamePlus").unwrap_or(0) > 0),
        level: facts
            .and_then(|f| f.get("FinalNewGamePlusLevel"))
            .filter(|level| (0..=100).contains(level)),
    }
}

pub struct JournalRead {
    pub journal: Journal,
    pub story: Story,
}

pub fn journal(save: &Save) -> Option<JournalRead> {
    let entries = journal::entries(save)?;
    let mut quests: Vec<Quest> = Vec::new();
    let mut totals = StatusCounts::default();
    let mut objectives = StatusCounts::default();
    let mut kinds: BTreeMap<(Content, QuestKind), StatusCounts> = BTreeMap::new();
    let (mut storybook, mut tutorials, mut glossary, mut other) = (0u32, 0u32, 0u32, 0u32);
    let mut quest_guids: BTreeMap<[u8; 16], String> = BTreeMap::new();
    // Quest objectives and bestiary or character sub-entries, by the guid
    // of the level-2 entry they sit under.
    let mut quest_index: BTreeMap<[u8; 16], usize> = BTreeMap::new();
    let mut per_quest: BTreeMap<[u8; 16], StatusCounts> = BTreeMap::new();
    let mut details: BTreeMap<[u8; 16], u32> = BTreeMap::new();
    let mut bestiary: BTreeMap<String, Option<[u8; 16]>> = BTreeMap::new();
    let mut characters: BTreeMap<String, Option<[u8; 16]>> = BTreeMap::new();
    for entry in &entries {
        let section = journal::section(&entry.category);
        match section {
            Section::Quests => {
                let Some(status) = entry.status else { continue };
                if entry.depth == 2 {
                    let Some(file) = &entry.file else { continue };
                    let id = journal::stem(file);
                    let category = journal::stem(&entry.category);
                    if id.is_empty() || category.is_empty() {
                        continue;
                    }
                    let content = journal::content(&entry.category);
                    let kind = journal::kind(category, id);
                    bump(&mut totals, status);
                    bump(kinds.entry((content, kind)).or_default(), status);
                    if let Some(guid) = entry.guid {
                        quest_guids.insert(guid, id.to_owned());
                    }
                    if quests.len() < 3000 {
                        if let Some(guid) = entry.guid {
                            quest_index.insert(guid, quests.len());
                        }
                        let named = quest_titles::quest(&id.to_ascii_lowercase());
                        quests.push(Quest {
                            id: clip(id, 128),
                            category: clip(category, 128),
                            title: named.map(|(title, _)| clip(title, 128)),
                            suggested_level: named
                                .map(|(_, level)| level)
                                .filter(|level| (1..=100).contains(level)),
                            content,
                            kind,
                            status,
                            objectives: StatusCounts::default(),
                        });
                    }
                } else if entry.depth > 2 {
                    bump(&mut objectives, status);
                    // Level 3 is a phase, level 4 an objective.
                    if entry.depth >= 4
                        && let Some(guid) = entry.guid
                    {
                        bump(per_quest.entry(guid).or_default(), status);
                    }
                }
            }
            Section::Bestiary | Section::Characters => {
                if entry.depth > 2 {
                    if let Some(guid) = entry.guid {
                        let count = details.entry(guid).or_default();
                        *count = count.saturating_add(1);
                    }
                } else if entry.depth == 2
                    && let Some(file) = &entry.file
                {
                    let list = if section == Section::Bestiary {
                        &mut bestiary
                    } else {
                        &mut characters
                    };
                    let stem = journal::stem(file);
                    if list.len() < 1000 && !stem.is_empty() {
                        list.entry(clip(stem, 128)).or_insert(entry.guid);
                    }
                }
            }
            Section::Storybook => storybook += 1,
            Section::Tutorial => tutorials += 1,
            Section::Glossary => glossary += 1,
            Section::Other => other += 1,
        }
    }
    for (guid, counts) in per_quest {
        if let Some(quest) = quest_index.get(&guid).and_then(|&at| quests.get_mut(at)) {
            quest.objectives = counts;
        }
    }
    let files = |list: BTreeMap<String, Option<[u8; 16]>>| -> Vec<JournalFile> {
        list.into_iter()
            .map(|(id, guid)| JournalFile {
                details: guid
                    .and_then(|g| details.get(&g).copied())
                    .unwrap_or(0)
                    .min(10_000),
                id,
            })
            .collect()
    };
    let bestiary = files(bestiary);
    let characters = files(characters);

    // The tracked quest and the witcher journal's counters.
    let witcher = save.top("CWitcherJournalManager");
    let size_or_count = |name: &str| -> u32 {
        let Some(block) = witcher.and_then(|w| save.child(w, name)) else {
            return 0;
        };
        save.var(block, "Size")
            .and_then(|k| save.u32_of(k))
            .unwrap_or_else(|| save.children(Some(block)).count() as u32)
    };
    let tracked_quest = witcher
        .and_then(|w| save.child(w, "JTrackedQuest"))
        .and_then(|t| save.var(t, "guid"))
        .and_then(|k| <[u8; 16]>::try_from(save.value(k)).ok())
        .and_then(|guid| quest_guids.get(&guid).cloned());

    let story = story(&quests);
    let journal = Journal {
        quest_totals: totals,
        quest_kinds: kinds
            .into_iter()
            .take(64)
            .map(|((content, kind), counts)| KindCounts {
                content,
                kind,
                counts,
            })
            .collect(),
        objective_totals: objectives,
        bestiary,
        characters,
        storybook_entries: storybook,
        tutorial_entries: tutorials,
        glossary_entries: glossary,
        other_entries: other,
        entries: entries.len() as u32,
        tracked_quest: tracked_quest.map(|q| clip(&q, 128)),
        objective_counters: size_or_count("JObjectiveCounters"),
        hunting_clues: size_or_count("JHuntingClues"),
        monsters_known: size_or_count("JMonsterKnown"),
        advanced_info_entries: size_or_count("JEntryAdvancedInfo"),
        quests,
    };
    Some(JournalRead { journal, story })
}

fn story(quests: &[Quest]) -> Story {
    let done = |prefix: &str| {
        quests.iter().any(|q| {
            q.kind == QuestKind::Main
                && q.id.starts_with(prefix)
                && q.status == EntryStatus::Success
        })
    };
    let expansion = |content: Content, last: &str| {
        let main: Vec<&Quest> = quests
            .iter()
            .filter(|q| q.content == content && q.kind == QuestKind::Main)
            .collect();
        (!main.is_empty()).then(|| Expansion {
            main_quests_completed: main
                .iter()
                .filter(|q| q.status == EntryStatus::Success)
                .count() as u32,
            main_quests_seen: main.len() as u32,
            completed: done(last),
        })
    };
    Story {
        main_story_completed: Some(done("q502")),
        epilogue: quests
            .iter()
            .filter(|q| q.category == "questactepilogue")
            .take(16)
            .map(|q| q.id.clone())
            .collect(),
        hearts_of_stone: expansion(Content::HeartsOfStone, "q605"),
        blood_and_wine: expansion(Content::BloodAndWine, "q705"),
    }
}

pub fn gwent(save: &Save) -> Option<Gwent> {
    let manager = save.top("CR4GwintManager")?;
    let cards = |list: &str, item: &str, max: usize| -> Vec<CardCount> {
        let Some(block) = save.child(manager, list) else {
            return Vec::new();
        };
        save.descendants(block)
            .filter(|&k| save.tag(k) == Tag::Block && save.name(k) == item)
            .take(max)
            .map(|k| {
                card_count(
                    save.var(k, "cardIndex")
                        .and_then(|v| save.i32_of(v))
                        .unwrap_or(0),
                    save.var(k, "numCopies")
                        .and_then(|v| save.i32_of(v))
                        .unwrap_or(0),
                )
            })
            .collect()
    };
    let collection = cards("SBCollectionCardSize", "SBCollectionCard", 1000);
    let leader_collection = cards("SBLeaderCollectionCardSize", "SBLeaderCollectionCard", 100);
    let mut decks = Vec::new();
    if let Some(list) = save.child(manager, "GwintDecks") {
        for (index, deck) in save
            .children(Some(list))
            .filter(|&k| save.tag(k) == Tag::Block && save.name(k) == "GwintDeck")
            .take(16)
            .enumerate()
        {
            // `GwintDeckCard` blocks, one per copy; grouped by card in the
            // order each card first appears.
            let mut order: Vec<i32> = Vec::new();
            let mut copies: BTreeMap<i32, i32> = BTreeMap::new();
            for card in save
                .children(Some(deck))
                .filter(|&k| save.tag(k) == Tag::Block && save.name(k) == "GwintDeckCard")
                .take(1000)
            {
                let Some(id) = save.var(card, "cardIndex").and_then(|k| save.i32_of(k)) else {
                    continue;
                };
                let count = copies.entry(id).or_insert(0);
                if *count == 0 {
                    order.push(id);
                }
                *count = count.saturating_add(1);
            }
            let leader = save.var(deck, "LeaderIndex").and_then(|k| save.i32_of(k));
            let leader_card = leader.and_then(gwent_cards::card);
            decks.push(Deck {
                index: index as u32,
                unlocked: save
                    .var(deck, "DeckUnlocked")
                    .and_then(|k| save.bool_of(k))
                    .unwrap_or(false),
                leader,
                leader_name: leader_card.and_then(|card| card.1).map(str::to_owned),
                faction: leader_card.and_then(|card| card.2),
                cards: save
                    .var(deck, "CardCount")
                    .and_then(|k| save.u32_of(k))
                    .unwrap_or(0),
                card_list: order
                    .into_iter()
                    .map(|id| card_count(id, copies.get(&id).copied().unwrap_or(0)))
                    .collect(),
            });
        }
    }
    let tutorials = save.child(manager, "GwintTutorials");
    let flag = |name: &str| {
        tutorials
            .and_then(|t| save.var(t, name))
            .and_then(|k| save.bool_of(k))
    };
    Some(Gwent {
        cards: collection.iter().map(|c| c.copies.max(0) as u32).sum(),
        unique_cards: collection.iter().filter(|c| c.copies > 0).count() as u32,
        leaders: leader_collection.iter().filter(|c| c.copies > 0).count() as u32,
        selected_faction: save
            .child(manager, "SBSelectedDeckIndex")
            .and_then(|k| save.var(k, "deckIndex"))
            .and_then(|k| save.cname_of(k))
            .filter(|n| !n.is_empty())
            .map(|n| clip(n, 64)),
        decks,
        collection,
        leader_collection,
        tutorials_done: flag("GwintTutorialsDone"),
        deck_tutorials_done: flag("GwintDeckTutorialsDone"),
    })
}

/// A card id and copy count, named from the card table.
fn card_count(id: i32, copies: i32) -> CardCount {
    let card = gwent_cards::card(id);
    CardCount {
        id,
        copies,
        name: card.and_then(|c| c.1).map(str::to_owned),
        faction: card.and_then(|c| c.2),
        kind: card.and_then(|c| c.3),
        strength: card.map(|c| c.4).filter(|&strength| strength > 0),
    }
}

pub fn map(save: &Save) -> Option<MapState> {
    let manager = save.top("CCommonMapManager")?;
    let count = |name: &str| -> u32 {
        let Some(block) = save.child(manager, name) else {
            return 0;
        };
        save.var(block, "Size")
            .and_then(|k| save.u32_of(k))
            .unwrap_or_else(|| {
                save.children(Some(block))
                    .filter(|&k| save.tag(k) == Tag::Var && save.name(k) != "Size")
                    .count() as u32
            })
    };
    let tags = |name: &str, var: &str| -> Vec<String> {
        save.child(manager, name).map_or_else(Vec::new, |block| {
            save.children(Some(block))
                .filter(|&k| save.tag(k) == Tag::Var && save.name(k) == var)
                .filter_map(|k| save.cname_of(k))
                .filter(|tag| !tag.is_empty())
                .take(100_000)
                .map(|tag| clip(tag, 128))
                .collect()
        })
    };
    // Counts of a CName type variable anywhere under the manager (the
    // shopkeeper and quest pin caches sit per world).
    let type_counts = |vars: &[&str]| -> Vec<Counter> {
        let mut counts: BTreeMap<String, i64> = BTreeMap::new();
        for k in save.descendants(manager) {
            if save.tag(k) == Tag::Var
                && vars.contains(&save.name(k))
                && let Some(kind) = save.cname_of(k).filter(|n| !n.is_empty())
            {
                if counts.len() >= 256 && !counts.contains_key(kind) {
                    continue;
                }
                *counts.entry(clip(kind, 256)).or_default() += 1;
            }
        }
        counts
            .into_iter()
            .map(|(name, value)| Counter {
                name,
                value: value.min(10_000_000),
            })
            .collect()
    };
    let tagged = |name: &str, var: &str| -> u32 {
        save.child(manager, name).map_or(0, |block| {
            save.descendants(block)
                .filter(|&k| save.name(k) == var)
                .count() as u32
        })
    };
    Some(MapState {
        known_pins: count("KnownMapPinTags"),
        discovered_pins: count("DiscoveredMapPinTags"),
        disabled_pins: count("DisabledMapPinTags"),
        discovered_agents: count("DiscoveredAgentEntityTags"),
        discovered_paths: count("DiscoveredPaths"),
        user_pins: save
            .child(manager, "UserMapPin")
            .and_then(|k| save.var(k, "UserMapPinsCount"))
            .and_then(|k| save.u32_of(k))
            .unwrap_or(0),
        quest_pin_states: count("QuestMapPinStates"),
        custom_entity_pins: tagged("CustomEntityMapPins", "CustomEntityMapPinTag"),
        custom_agent_pins: tagged("CustomAgentMapPins", "CustomAgentMapPinTag"),
        known_pin_tags: tags("KnownMapPinTags", "MapPinTag"),
        discovered_pin_tags: tags("DiscoveredMapPinTags", "MapPinTag"),
        disabled_pin_tags: tags("DisabledMapPinTags", "MapPinTag"),
        discovered_agent_tags: tags("DiscoveredAgentEntityTags", "MapPinTag"),
        custom_pin_types: type_counts(&["CustomEntityMapPinType", "CustomAgentMapPinType"]),
        shopkeepers: type_counts(&["CachedShopkeeperDataType"]),
        quest_pin_types: type_counts(&["CachedQuestMapPinType"]),
    })
}

pub fn dlc(save: &Save) -> Dlc {
    let mut out = Dlc::default();
    if let Some(content) = save.top("AdditionalContent") {
        out.installed = save
            .children(Some(content))
            .filter(|&k| save.tag(k) == Tag::Var && save.name(k) == "name")
            .filter_map(|k| save.cname_of(k))
            .filter(|n| !n.is_empty())
            .take(64)
            .map(tables::content)
            .collect();
    }
    if let Some(info) = save.top("AdditionalSaveInfo") {
        out.content_tainted_flags = save
            .var(info, "ContentTaintedFlags")
            .and_then(|k| save.u32_of(k));
        out.content_flags = save
            .children(Some(info))
            .filter(|&k| save.tag(k) == Tag::Var && save.bool_of(k) == Some(true))
            .filter_map(|k| save.name(k).strip_prefix("content")?.parse::<u32>().ok())
            .take(64)
            .collect();
    }
    out
}

fn bump(counts: &mut StatusCounts, status: EntryStatus) {
    match status {
        EntryStatus::Active => counts.active += 1,
        EntryStatus::Success => counts.success += 1,
        EntryStatus::Failed => counts.failed += 1,
        EntryStatus::Inactive => counts.inactive += 1,
    }
}
