//! Turns one decoded save (`{ playerData, sceneData }`) into a slot.

use std::collections::BTreeSet;

use serde_json::{Map, Value};

use super::doc::{
    AreaMap, Bellhome, Checklist, Cocoon, Collectibles, Completion, CompletionBreakdown, CountedId,
    Counter, Crest, Crests, Currency, Ending, GameMode, Health, Integrity, Inventory, Journal,
    JournalEntry, Liquid, Location, Map as MapDoc, MapItem, Minigames, NamedInt, Needle, Npc,
    Progress, Quest, Quests, Relic, Silk, Slot, SlotSource, SlotTool, StoryEvent, StoryEventKind,
    Summary, Tool, ToolKindId, Tools, Travel, World,
};
use super::tables::{self, Check, ToolKind};

/// Caps every list we walk so a hostile file cannot blow up the document.
const MAX_LIST: usize = 1024;
/// `sceneData` lists hold a few thousand entries in a finished save.
const MAX_SCENE_ENTRIES: usize = 50_000;
const MAX_FLAGS: usize = 2000;
/// `scenesVisited` holds every scene entered (about 1,100 exist);
/// `scenesMapped` only map pieces (835).
const MAX_SCENES: usize = 2000;
const MAX_MAPPED: usize = 1000;
const MAX_COUNTERS: usize = 500;
/// The Shell Shard cap before Tool Pouch upgrades, and what each upgrade adds
/// (`Gameplay.currencyCaps` 400 and `toolPouchUpgradeIncrease` 25%).
const SHARD_CAP_BASE: i64 = 400;
const SHARD_CAP_PER_POUCH: i64 = 100;
const NEEDLES: &[&str] = &[
    "needle",
    "sharpened_needle",
    "shining_needle",
    "hivesteel_needle",
    "pale_steel_needle",
];
/// Rosary strings and shard bundles and what breaking one pays.
const ROSARY_STRINGS: &[(&str, i64)] = &[
    ("Rosary_Set_Frayed", 30),
    ("Rosary_Set_Small", 60),
    ("Rosary_Set_Medium", 120),
    ("Rosary_Set_Large", 220),
    ("Rosary_Set_Huge_White", 340),
];
const SHARD_BUNDLES: &[(&str, i64)] = &[
    ("Shard Pouch", 80),
    ("Fixer Idol", 60),
    ("Great Shard", 140),
    ("Pristine Core", 220),
];

/// What the file around the JSON told us.
pub struct FileInfo {
    pub file: String,
    pub root: u32,
    pub slot: u32,
    pub source: SlotSource,
    pub modified_at_ms: Option<i64>,
    pub container_valid: bool,
}

/// Read access to one save.
pub struct Save<'a> {
    pd: &'a Map<String, Value>,
    sd: Option<&'a Map<String, Value>>,
}

impl<'a> Save<'a> {
    /// `root` is `{ playerData, sceneData }`.
    pub fn new(root: &'a Value) -> Option<Self> {
        let root = root.as_object()?;
        Some(Save {
            pd: root.get("playerData")?.as_object()?,
            sd: root.get("sceneData").and_then(Value::as_object),
        })
    }

    /// A save read without its `sceneData` (restore point summaries).
    pub fn player_only(pd: &'a Map<String, Value>) -> Self {
        Save { pd, sd: None }
    }

    fn get(&self, key: &str) -> Option<&'a Value> {
        self.pd.get(key)
    }

    fn flag(&self, key: &str) -> bool {
        self.get(key).and_then(Value::as_bool).unwrap_or(false)
    }

    fn int(&self, key: &str) -> i64 {
        self.get(key).and_then(Value::as_i64).unwrap_or(0)
    }

    fn float(&self, key: &str) -> f64 {
        self.get(key)
            .and_then(Value::as_f64)
            .filter(|value| value.is_finite())
            .unwrap_or(0.0)
    }

    fn text(&self, key: &str) -> Option<&'a str> {
        self.get(key).and_then(Value::as_str)
    }

    fn list(&self, key: &str) -> &'a [Value] {
        capped(self.get(key).and_then(Value::as_array), MAX_LIST)
    }

    /// The `{ savedData: [{ Name, Data }] }` wrapper the game uses for its
    /// named collections.
    fn saved(&self, key: &str) -> impl Iterator<Item = (&'a str, &'a Value)> {
        let items = capped(
            self.get(key)
                .and_then(|value| value.get("savedData"))
                .and_then(Value::as_array),
            MAX_LIST,
        );
        items.iter().filter_map(|item| {
            let name = item.get("Name")?.as_str()?;
            Some((name, item.get("Data")?))
        })
    }

    fn saved_data(&self, key: &str, name: &str) -> Option<&'a Value> {
        self.saved(key)
            .find(|(entry, _)| *entry == name)
            .map(|(_, data)| data)
    }

    fn collectable(&self, name: &str) -> i64 {
        self.saved_data("Collectables", name)
            .map_or(0, |data| data_int(data, "Amount"))
    }

    fn quest_completed(&self, name: &str) -> bool {
        self.saved_data("QuestCompletionData", name)
            .is_some_and(|data| data_flag(data, "IsCompleted"))
    }

    fn scene_list(&self, key: &str) -> &'a [Value] {
        capped(
            self.sd
                .and_then(|sd| sd.get(key))
                .and_then(|value| value.get("serializedList"))
                .and_then(Value::as_array),
            MAX_SCENE_ENTRIES,
        )
    }

    fn scene_bool(&self, scene: &str, id: &str) -> bool {
        self.scene_list("persistentBools").iter().any(|entry| {
            entry.get("SceneName").and_then(Value::as_str) == Some(scene)
                && entry.get("ID").and_then(Value::as_str) == Some(id)
                && data_flag(entry, "Value")
        })
    }

    fn journal(&self) -> &'a [Value] {
        capped(
            self.get("EnemyJournalKillData")
                .and_then(|value| value.get("list"))
                .and_then(Value::as_array),
            MAX_LIST,
        )
    }

    fn has_journal_entry(&self, name: &str) -> bool {
        self.journal()
            .iter()
            .any(|entry| entry.get("Name").and_then(Value::as_str) == Some(name))
    }

    fn check(&self, check: &Check) -> bool {
        match check {
            Check::Flag(name) => self.flag(name),
            Check::FlagMin(name, min) => self.int(name) >= *min,
            Check::AnyFlag(names) => names.iter().any(|name| self.flag(name)),
            Check::Quest(name) => self.quest_completed(name),
            Check::SceneBool(scene, id) => self.scene_bool(scene, id),
            Check::Journal(name) => self.has_journal_entry(name),
            Check::Deposited(name) => self
                .saved_data("MementosDeposited", name)
                .is_some_and(|data| data_flag(data, "IsDeposited")),
            Check::Any(checks) => checks.iter().any(|check| self.check(check)),
        }
    }

    fn checklist(&self, table: &'static [(&'static str, Check)]) -> Checklist {
        let items: Vec<&'static str> = table
            .iter()
            .filter(|(_, check)| self.check(check))
            .map(|(id, _)| *id)
            .collect();
        Checklist {
            found: len_u32(items.len()),
            total: len_u32(table.len()),
            items,
        }
    }

    fn act(&self) -> u32 {
        if self.flag("blackThreadWorld") {
            3
        } else if self.flag("act2Started") {
            2
        } else {
            1
        }
    }

    fn game_mode(&self) -> GameMode {
        if self.int("permadeathMode") == 0 {
            GameMode::Classic
        } else {
            GameMode::SteelSoul
        }
    }

    fn map_zone(&self) -> NamedInt {
        named(self.int("mapZone"), tables::MAP_ZONES)
    }

    fn unlocked_tools(&self) -> impl Iterator<Item = &'a str> {
        self.saved("Tools")
            .filter(|(_, data)| data_flag(data, "IsUnlocked"))
            .map(|(name, _)| name)
    }

    /// `PlayerData.CountGameCompletion`.
    fn completion_breakdown(&self) -> CompletionBreakdown {
        let mut groups = BTreeSet::new();
        for id in self.unlocked_tools() {
            match tables::tool_info(id) {
                Some(info) => {
                    if let Some(group) = info.group {
                        groups.insert(group);
                    }
                }
                // A tool newer than this table counts on its own.
                None => {
                    groups.insert(id);
                }
            }
        }
        let base_crests = self.base_crests_unlocked();
        let mut abilities = tables::COMPLETION_ABILITIES
            .iter()
            .filter(|flag| self.flag(flag))
            .count();
        if self.collectable("White Flower") > 0 {
            abilities += 1;
        }
        CompletionBreakdown {
            tools: len_u32(groups.len()),
            crests: base_crests.saturating_sub(1),
            needle_upgrades: clamp_u32(self.int("nailUpgrades")),
            crafting_kit_upgrades: clamp_u32(self.int("ToolKitUpgrades")),
            tool_pouch_upgrades: clamp_u32(self.int("ToolPouchUpgrades")),
            silk_hearts: clamp_u32(self.int("silkRegenMax")),
            abilities: len_u32(abilities),
            masks: clamp_u32(self.int("maxHealthBase").saturating_sub(5)),
            silk: clamp_u32(self.int("silkMax").saturating_sub(9)),
        }
    }

    fn base_crests_unlocked(&self) -> u32 {
        let count = tables::CRESTS
            .iter()
            .filter(|(_, _, base)| *base)
            .filter(|(id, _, _)| {
                self.saved_data("ToolEquips", id)
                    .is_some_and(|data| data_flag(data, "IsUnlocked"))
            })
            .count();
        len_u32(count)
    }

    pub fn summary(&self) -> Summary {
        Summary {
            play_time_seconds: seconds(self.float("playTime")),
            completion_percent: self.float("completionPercentage"),
            act: self.act(),
            rosaries: self.int("geo"),
            shell_shards: self.int("ShellShards"),
            max_masks: self.int("maxHealthBase"),
            spool_size: self.int("silkMax"),
            needle_upgrades: self.int("nailUpgrades"),
            journal_entries: len_u32(self.journal().len()),
            tools_unlocked: len_u32(self.unlocked_tools().count()),
            map_zone: self.map_zone(),
            game_mode: self.game_mode(),
        }
    }

    pub fn version(&self) -> Option<String> {
        self.text("version").and_then(clean_version)
    }

    pub fn saved_on(&self) -> Option<String> {
        self.text("date").and_then(iso_date)
    }

    pub fn play_time_seconds(&self) -> u64 {
        seconds(self.float("playTime"))
    }

    pub fn build(&self, info: FileInfo) -> Slot {
        let breakdown = self.completion_breakdown();
        let computed = [
            breakdown.tools,
            breakdown.crests,
            breakdown.needle_upgrades,
            breakdown.crafting_kit_upgrades,
            breakdown.tool_pouch_upgrades,
            breakdown.silk_hearts,
            breakdown.abilities,
            breakdown.masks,
            breakdown.silk,
        ]
        .into_iter()
        .fold(0u32, u32::saturating_add);
        let stored = self.float("completionPercentage");
        let completion = Completion {
            percent: stored,
            computed_percent: computed,
            breakdown,
            shown_in_menu: self.flag("ConstructedFarsight"),
        };

        let currency = self.currency();
        let health = self.health();
        let silk = self.silk();
        let story_events = self.story_events();
        let play_time = self.play_time_seconds();

        let story_events_ordered = story_events.windows(2).all(|pair| match pair {
            [first, second] => first.play_time_seconds <= second.play_time_seconds,
            _ => true,
        }) && story_events
            .iter()
            .all(|event| event.play_time_seconds <= play_time);
        let story_events_match_counts = self.get("StoryEvents").map(|_| {
            let count = |kind: StoryEventKind| {
                story_events
                    .iter()
                    .filter(|event| {
                        std::mem::discriminant(&event.kind) == std::mem::discriminant(&kind)
                    })
                    .count()
            };
            i64::try_from(count(StoryEventKind::MaskShard)).ok() == Some(health.mask_shards)
                && i64::try_from(count(StoryEventKind::SpoolFragment)).ok()
                    == Some(silk.spool_fragments)
        });

        let (flags, counters) = self.flags_and_counters();
        let integrity = Integrity {
            container_valid: info.container_valid,
            completion_matches: (stored - f64::from(computed)).abs() < 0.5,
            shell_shards_within_cap: currency.shell_shards <= currency.shell_shard_cap,
            story_events_ordered,
            story_events_match_counts,
            older_copies_behind: true,
            profile_id_matches: self.int("profileID") == i64::from(info.slot),
            debug_switches_off: !self.flag("isInvincible")
                && !self.flag("infiniteAirJump")
                && !self.flag("mapAllRooms"),
            field_count: len_u32(self.pd.len()),
        };

        Slot {
            file: info.file,
            root: info.root,
            slot: info.slot,
            source: info.source,
            profile_id: self.int("profileID"),
            game_version: self.version(),
            revision_break: self.int("RevisionBreak"),
            saved_on: self.saved_on(),
            file_modified_at_ms: info.modified_at_ms,
            play_time_seconds: play_time,
            completion,
            game_mode: self.game_mode(),
            steel_soul_broken: self.int("permadeathMode") == 2,
            boss_rush_mode: self.flag("bossRushMode"),
            progress: self.progress(),
            location: self.location(),
            currency,
            health,
            silk,
            needle: Needle {
                upgrades: self.int("nailUpgrades"),
                name: usize::try_from(self.int("nailUpgrades"))
                    .ok()
                    .and_then(|index| NEEDLES.get(index))
                    .copied()
                    .unwrap_or("unknown"),
            },
            abilities: self.abilities(),
            crests: self.crests(),
            tools: self.tools(),
            quests: self.quests(),
            journal: self.journal_doc(),
            bosses: self.checklist(tables::BOSSES),
            collectibles: self.collectibles(),
            map: self.map(),
            travel: self.travel(),
            npcs: self.npcs(),
            bellhome: Bellhome {
                state: named(self.int("BelltownHouseState"), tables::HOUSE_STATES),
                paint: named(self.int("BelltownHouseColour"), tables::PAINT_COLOURS),
                furnishings: self.checklist(tables::BELLHOME),
            },
            inventory: self.inventory(),
            minigames: Minigames {
                flea_juggling_best: self.int("fleaGames_juggling_highscore"),
                flea_bouncing_best: self.int("fleaGames_bouncing_highscore"),
                flea_dodging_best: self.int("fleaGames_dodging_highscore"),
                pin_galleries_completed: self.int("pinGalleriesCompleted"),
                sprintmaster_race: self.int("SprintMasterCurrentRace"),
                sprintmaster_extra_race_won: self.flag("SprintMasterExtraRaceWon"),
                weave_sprint_completed: self.flag("CompletedWeaveSprintChallenge"),
                weave_sprint_max: self.flag("CompletedWeaveSprintChallengeMax"),
                halfway_drinks: self.int("HalfwayDrinksPurchased"),
            },
            world: self.world(),
            story_events,
            restore_points: Vec::new(),
            backups: Vec::new(),
            flags,
            counters,
            integrity,
        }
    }

    fn progress(&self) -> Progress {
        let raw = self.int("CompletedEndings");
        let endings = tables::ENDINGS
            .iter()
            .filter(|(bit, _)| raw & bit != 0)
            .filter_map(|(bit, _)| ending(*bit))
            .collect();
        let last = self.int("LastCompletedEnding");
        Progress {
            act: self.act(),
            endings,
            last_ending: ending(last),
            endings_raw: raw,
            melodies: flags_set(self, tables::MELODIES),
            hearts: flags_set(self, tables::HEARTS),
            cursed: self.flag("gainedCurse"),
            act3_intro_done: self.flag("blackThreadWorld")
                && self.flag("act3_enclaveWakeSceneCompleted"),
        }
    }

    fn location(&self) -> Location {
        let extra = self.int("extraRestZone");
        Location {
            map_zone: self.map_zone(),
            extra_rest_zone: (extra != 0).then(|| named(extra, tables::EXTRA_REST_ZONES)),
            respawn_scene: self.text("respawnScene").and_then(clean_id),
            current_area: self.text("currentArea").and_then(clean_id),
            at_bench: self.flag("atBench"),
        }
    }

    fn currency(&self) -> Currency {
        let pouches = self.int("ToolPouchUpgrades").clamp(0, 4);
        let worth = |table: &[(&str, i64)]| {
            table
                .iter()
                .map(|(id, value)| self.collectable(id).max(0).saturating_mul(*value))
                .fold(0i64, i64::saturating_add)
        };
        let cocoon = self
            .text("HeroCorpseScene")
            .and_then(clean_id)
            .map(|scene| {
                let kind = self.int("HeroCorpseType");
                Cocoon {
                    scene,
                    rosaries: self.int("HeroCorpseMoneyPool"),
                    purse_split: kind & 1 != 0,
                    cursed: kind & 2 != 0,
                }
            });
        let crawbell = self.list("CrawbellCurrency");
        let crawbell_at = |index: usize| crawbell.get(index).and_then(Value::as_i64).unwrap_or(0);
        Currency {
            rosaries: self.int("geo"),
            shell_shards: self.int("ShellShards"),
            shell_shard_cap: SHARD_CAP_BASE + SHARD_CAP_PER_POUCH * pouches,
            rosaries_in_strings: worth(ROSARY_STRINGS),
            shards_in_bundles: worth(SHARD_BUNDLES),
            cocoon,
            crawbell_rosaries: crawbell_at(0),
            crawbell_shell_shards: crawbell_at(1),
        }
    }

    fn health(&self) -> Health {
        let max = self.int("maxHealthBase");
        let pending = self.int("heartPieces");
        Health {
            max_masks: max,
            mask_shards: max
                .saturating_sub(5)
                .saturating_mul(4)
                .saturating_add(pending),
            pending_shards: pending,
            current: self.int("health"),
            lifeblood: self.int("healthBlue"),
        }
    }

    fn silk(&self) -> Silk {
        let size = self.int("silkMax");
        let pending = self.int("silkSpoolParts");
        Silk {
            spool_size: size,
            spool_fragments: size
                .saturating_sub(9)
                .saturating_mul(2)
                .saturating_add(pending),
            pending_fragments: pending,
            silk_hearts: self.int("silkRegenMax"),
            spool_broken: self.flag("IsSilkSpoolBroken"),
            current: self.int("silk"),
        }
    }

    fn abilities(&self) -> Vec<&'static str> {
        let mut list = flags_set(self, tables::ABILITIES);
        if self.collectable("White Flower") > 0 {
            list.push("everbloom");
        }
        list
    }

    fn crests(&self) -> Crests {
        let list = self
            .saved("ToolEquips")
            .filter_map(|(id, data)| {
                let slots = capped(data.get("Slots").and_then(Value::as_array), 64);
                Some(Crest {
                    id: clean_id(id)?,
                    name: tables::CRESTS
                        .iter()
                        .find(|(save_id, _, _)| *save_id == id)
                        .map(|(_, name, _)| *name),
                    unlocked: data_flag(data, "IsUnlocked"),
                    slots_unlocked: len_u32(
                        slots
                            .iter()
                            .filter(|slot| data_flag(slot, "IsUnlocked"))
                            .count(),
                    ),
                    equipped: slots
                        .iter()
                        .filter_map(|slot| slot.get("EquippedTool")?.as_str())
                        .filter_map(clean_id)
                        .take(16)
                        .collect(),
                })
            })
            .take(24)
            .collect();
        let extra_equipped = self
            .saved("ExtraToolEquips")
            .filter_map(|(slot, data)| {
                let tool = data.get("EquippedTool")?.as_str().and_then(clean_id)?;
                Some(SlotTool {
                    slot: clean_id(slot)?,
                    tool,
                })
            })
            .take(4)
            .collect();
        Crests {
            current: self.text("CurrentCrestID").and_then(clean_id),
            previous: self.text("PreviousCrestID").and_then(clean_id),
            list,
            base_unlocked: self.base_crests_unlocked(),
            extra_yellow_slot: self.flag("UnlockedExtraYellowSlot"),
            extra_blue_slot: self.flag("UnlockedExtraBlueSlot"),
            extra_equipped,
            unused_memory_lockets: self.collectable("Crest Socket Unlocker"),
        }
    }

    fn tools(&self) -> Tools {
        let list: Vec<Tool> = self
            .saved("Tools")
            .filter_map(|(id, data)| {
                let info = tables::tool_info(id);
                Some(Tool {
                    id: clean_id(id)?,
                    name: info.map(|info| info.name),
                    kind: info.map(|info| match info.kind {
                        ToolKind::Skill => ToolKindId::SilkSkill,
                        ToolKind::Red => ToolKindId::Red,
                        ToolKind::Blue => ToolKindId::Blue,
                        ToolKind::Yellow => ToolKindId::Yellow,
                    }),
                    unlocked: data_flag(data, "IsUnlocked"),
                    amount_left: data_int(data, "AmountLeft"),
                })
            })
            .take(96)
            .collect();
        let silk_skills = self
            .unlocked_tools()
            .filter_map(tables::tool_info)
            .filter(|info| info.kind == ToolKind::Skill)
            .map(|info| info.name)
            .collect();
        let liquids = self
            .saved("ToolLiquids")
            .filter_map(|(id, data)| {
                Some(Liquid {
                    id: clean_id(id)?,
                    refills_left: data_int(data, "RefillsLeft"),
                    used_extra: data_flag(data, "UsedExtra"),
                })
            })
            .take(8)
            .collect();
        Tools {
            unlocked: len_u32(list.iter().filter(|tool| tool.unlocked).count()),
            list,
            silk_skills,
            pouch_upgrades: self.int("ToolPouchUpgrades"),
            crafting_kit_upgrades: self.int("ToolKitUpgrades"),
            liquids,
        }
    }

    fn quests(&self) -> Quests {
        let list: Vec<Quest> = self
            .saved("QuestCompletionData")
            .filter_map(|(id, data)| {
                Some(Quest {
                    kind: tables::QUESTS
                        .iter()
                        .find(|(quest, _)| *quest == id)
                        .map(|(_, kind)| *kind),
                    id: clean_id(id)?,
                    seen: data_flag(data, "HasBeenSeen"),
                    accepted: data_flag(data, "IsAccepted"),
                    completed: data_flag(data, "IsCompleted"),
                    ever_completed: data_flag(data, "WasEverCompleted"),
                    completed_count: data_int(data, "CompletedCount"),
                })
            })
            .take(128)
            .collect();
        let is_main = |quest: &&Quest| quest.kind == Some("main");
        let is_wish = |quest: &&Quest| quest.kind.is_some_and(|kind| kind != "main");
        Quests {
            main_completed: len_u32(list.iter().filter(is_main).filter(|q| q.completed).count()),
            wishes_completed: len_u32(list.iter().filter(is_wish).filter(|q| q.completed).count()),
            wishes_active: len_u32(
                list.iter()
                    .filter(is_wish)
                    .filter(|q| q.accepted && !q.completed)
                    .count(),
            ),
            rumours: self
                .saved("QuestRumourData")
                .filter_map(|(id, _)| clean_id(id))
                .take(128)
                .collect(),
            list,
        }
    }

    fn journal_doc(&self) -> Journal {
        let entries: Vec<JournalEntry> = self
            .journal()
            .iter()
            .filter_map(|entry| {
                let id = entry.get("Name")?.as_str()?;
                let record = entry.get("Record")?;
                Some(JournalEntry {
                    kills_required: tables::JOURNAL
                        .iter()
                        .find(|info| info.id == id)
                        .map(|info| info.kills_required),
                    id: clean_id(id)?,
                    kills: data_int(record, "Kills"),
                    seen: data_flag(record, "HasBeenSeen"),
                })
            })
            .take(300)
            .collect();
        let done = |entry: &&JournalEntry| {
            entry
                .kills_required
                .is_some_and(|required| entry.kills >= i64::from(required))
        };
        let required_completed = entries
            .iter()
            .filter(done)
            .filter(|entry| {
                tables::JOURNAL
                    .iter()
                    .any(|info| info.id == entry.id && info.required)
            })
            .count();
        Journal {
            encountered: len_u32(entries.len()),
            completed: len_u32(entries.iter().filter(done).count()),
            required_completed: len_u32(required_completed),
            required_total: len_u32(tables::JOURNAL.iter().filter(|info| info.required).count()),
            total_kills: entries
                .iter()
                .map(|entry| entry.kills.max(0))
                .fold(0i64, i64::saturating_add),
            entries,
        }
    }

    fn collectibles(&self) -> Collectibles {
        Collectibles {
            mask_shards: self.checklist(tables::MASK_SHARDS),
            spool_fragments: self.checklist(tables::SPOOL_FRAGMENTS),
            memory_lockets: self.checklist(tables::MEMORY_LOCKETS),
            craftmetal: self.checklist(tables::CRAFTMETAL),
            silkeaters: self.checklist(tables::SILKEATERS),
            keys: self.checklist(tables::KEYS),
            mossberries: self.checklist(tables::MOSSBERRIES),
            pale_oil: self.checklist(tables::PALE_OIL),
            fleas: self.checklist(tables::FLEAS),
            mementos: self.checklist(tables::MEMENTOS),
            relics: self
                .saved("Relics")
                .filter_map(|(id, data)| {
                    Some(Relic {
                        id: clean_id(id)?,
                        collected: data_flag(data, "IsCollected"),
                        deposited: data_flag(data, "IsDeposited"),
                    })
                })
                .take(48)
                .collect(),
            materium: self
                .saved("MateriumCollected")
                .filter(|(_, data)| data_flag(data, "IsCollected"))
                .filter_map(|(id, _)| clean_id(id))
                .take(64)
                .collect(),
        }
    }

    fn map(&self) -> MapDoc {
        let markers = self
            .list("placedMarkers")
            .iter()
            .map(|colour| capped(colour.get("list").and_then(Value::as_array), MAX_LIST).len())
            .sum::<usize>();
        let areas_visited = self
            .pd
            .iter()
            .filter(|(key, value)| key.starts_with("visited") && value.as_bool() == Some(true))
            .filter_map(|(key, _)| clean_field(key))
            .take(64)
            .collect();
        let scenes = |key: &str, max: usize| -> Vec<String> {
            capped(self.get(key).and_then(Value::as_array), MAX_SCENES)
                .iter()
                .filter_map(Value::as_str)
                .filter_map(clean_id)
                .take(max)
                .collect()
        };
        let scenes_visited = scenes("scenesVisited", MAX_SCENES);
        let scenes_mapped = scenes("scenesMapped", MAX_MAPPED);
        MapDoc {
            areas: area_maps(&scenes_visited, &scenes_mapped),
            scenes_visited,
            scenes_mapped,
            maps: tables::MAP_ITEMS
                .iter()
                .filter(|(flag, _)| self.flag(flag))
                .map(|(id, name)| MapItem { id, name })
                .collect(),
            areas_visited,
            pins: tables::MAP_PINS
                .iter()
                .filter(|flag| self.flag(flag))
                .copied()
                .collect(),
            markers_placed: len_u32(markers),
            all_rooms_debug: self.flag("mapAllRooms"),
        }
    }

    /// Groups the playerData fields of each character in `tables::NPCS`.
    fn npcs(&self) -> Vec<Npc> {
        let mut npcs: Vec<Npc> = tables::NPCS
            .iter()
            .map(|info| Npc {
                id: info.id,
                name: info.name,
                met: false,
                met_act3: false,
                killed: false,
                purchases: Vec::new(),
                flags: Vec::new(),
                values: Vec::new(),
            })
            .collect();
        for (key, value) in self.pd {
            if key.len() > 64 {
                continue;
            }
            let lower = key.to_ascii_lowercase();
            let Some(index) = tables::NPCS
                .iter()
                .position(|info| info.prefixes.iter().any(|prefix| lower.starts_with(prefix)))
            else {
                continue;
            };
            let Some(npc) = npcs.get_mut(index) else {
                continue;
            };
            match value {
                Value::Bool(true) => {
                    if let Some((_, _, item)) =
                        tables::PURCHASES.iter().find(|(flag, _, _)| flag == key)
                    {
                        if npc.purchases.len() < 8 {
                            npc.purchases.push(item);
                        }
                        continue;
                    }
                    let words = camel_words(key);
                    if words
                        .iter()
                        .any(|word| matches!(word.as_str(), "met" | "meet" | "introduced"))
                    {
                        npc.met = true;
                        if words.iter().any(|word| word == "act3") {
                            npc.met_act3 = true;
                        }
                    }
                    if words.iter().any(|word| word == "killed") {
                        npc.killed = true;
                    }
                    if npc.flags.len() < 64
                        && let Some(field) = clean_field(key)
                    {
                        npc.flags.push(field);
                    }
                }
                Value::Number(number) => {
                    if let Some(value) = number.as_i64().filter(|value| *value != 0)
                        && i32::try_from(value).is_ok()
                        && npc.values.len() < 16
                        && let Some(id) = clean_field(key)
                    {
                        npc.values.push(Counter { id, value });
                    }
                }
                _ => {}
            }
        }
        npcs.retain(|npc| {
            npc.met
                || npc.killed
                || !npc.purchases.is_empty()
                || !npc.flags.is_empty()
                || !npc.values.is_empty()
        });
        npcs
    }

    fn travel(&self) -> Travel {
        Travel {
            bellways_open: self.flag("UnlockedFastTravel"),
            bellways: flags_set(self, tables::BELLWAYS),
            ventricas: flags_set(self, tables::VENTRICAS),
            bell_beast_station: self.int("FastTravelNPCLocation"),
            flea_caravan: named(self.int("CaravanTroupeLocation"), tables::CARAVAN_LOCATIONS),
        }
    }

    fn inventory(&self) -> Inventory {
        Inventory {
            items: self
                .saved("Collectables")
                .filter_map(|(id, data)| {
                    let count = data_int(data, "Amount");
                    (count != 0).then_some(())?;
                    Some(CountedId {
                        id: clean_id(id)?,
                        count,
                    })
                })
                .take(128)
                .collect(),
            mementos_deposited: self
                .saved("MementosDeposited")
                .filter(|(_, data)| data_flag(data, "IsDeposited"))
                .filter_map(|(id, _)| clean_id(id))
                .take(16)
                .collect(),
        }
    }

    fn world(&self) -> World {
        let bools = self
            .scene_list("persistentBools")
            .iter()
            .filter(|entry| data_flag(entry, "Value"))
            .count();
        let rocks = self
            .scene_list("geoRocks")
            .iter()
            .filter(|entry| entry.get("Value").and_then(Value::as_i64) == Some(0))
            .count();
        World {
            persistent_bools_set: len_u32(bools),
            persistent_ints: len_u32(self.scene_list("persistentInts").len()),
            rosary_rocks_mined: len_u32(rocks),
        }
    }

    fn story_events(&self) -> Vec<StoryEvent> {
        self.list("StoryEvents")
            .iter()
            .filter_map(|event| {
                let kind = match event.get("EventType")?.as_i64()? {
                    0 => StoryEventKind::MaskShard,
                    1 => StoryEventKind::SpoolFragment,
                    2 => StoryEventKind::SimpleKey,
                    3 => StoryEventKind::MemoryLocket,
                    _ => return None,
                };
                Some(StoryEvent {
                    kind,
                    scene: event.get("SceneName")?.as_str().and_then(clean_id)?,
                    play_time_seconds: seconds(
                        event.get("PlayTime").and_then(Value::as_f64).unwrap_or(0.0),
                    ),
                })
            })
            .take(128)
            .collect()
    }

    fn flags_and_counters(&self) -> (Vec<String>, Vec<Counter>) {
        let mut flags = Vec::new();
        let mut counters = Vec::new();
        for (key, value) in self.pd {
            match value {
                Value::Bool(true) if flags.len() < MAX_FLAGS => {
                    if let Some(key) = clean_field(key) {
                        flags.push(key);
                    }
                }
                Value::Number(number) if counters.len() < MAX_COUNTERS => {
                    // Floats are timers and positions; ints are the counters.
                    let Some(value) = number.as_i64() else {
                        continue;
                    };
                    if value != 0
                        && i32::try_from(value).is_ok()
                        && let Some(id) = clean_field(key)
                    {
                        counters.push(Counter { id, value });
                    }
                }
                _ => {}
            }
        }
        (flags, counters)
    }
}

/// Rooms mapped and visited per map zone, from `tables::MAP_ROOMS`.
fn area_maps(visited: &[String], mapped: &[String]) -> Vec<AreaMap> {
    let zone_of = |id: &str| {
        tables::MAP_ROOMS
            .binary_search_by(|(room, _)| (*room).cmp(id))
            .ok()
            .and_then(|index| tables::MAP_ROOMS.get(index))
            .map(|(_, zone)| usize::from(*zone))
    };
    let mut totals = [0u32; 64];
    for (_, zone) in tables::MAP_ROOMS {
        if let Some(total) = totals.get_mut(usize::from(*zone)) {
            *total += 1;
        }
    }
    let count = |ids: &[String]| {
        let mut counts = [0u32; 64];
        let unique: BTreeSet<&str> = ids.iter().map(String::as_str).collect();
        for zone in unique.into_iter().filter_map(zone_of) {
            if let Some(count) = counts.get_mut(zone) {
                *count += 1;
            }
        }
        counts
    };
    let visited = count(visited);
    let mapped = count(mapped);
    tables::MAP_ZONES
        .iter()
        .enumerate()
        .filter_map(|(zone, id)| {
            let total = *totals.get(zone)?;
            (total > 0).then(|| AreaMap {
                id,
                name: tables::MAP_ZONE_NAMES
                    .iter()
                    .find(|(zone_id, _)| zone_id == id)
                    .map(|(_, name)| *name),
                rooms_total: total,
                rooms_mapped: mapped.get(zone).copied().unwrap_or(0),
                rooms_visited: visited.get(zone).copied().unwrap_or(0),
            })
        })
        .collect()
}

/// Splits a camelCase or snake_case field name into lowercase words
/// (`metGarmondAct3` gives `met`, `garmond`, `act3`).
fn camel_words(name: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut previous_lower = false;
    for c in name.chars().take(64) {
        if c == '_' {
            if !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
            previous_lower = false;
            continue;
        }
        if c.is_ascii_uppercase() && previous_lower && !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
        previous_lower = c.is_ascii_lowercase() || c.is_ascii_digit();
        word.push(c.to_ascii_lowercase());
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

fn ending(bit: i64) -> Option<Ending> {
    match bit {
        1 => Some(Ending::WeaverQueen),
        2 => Some(Ending::TwistedChild),
        4 => Some(Ending::SnaredSilk),
        8 => Some(Ending::SisterOfTheVoid),
        _ => None,
    }
}

fn flags_set(save: &Save<'_>, table: &[(&str, &'static str)]) -> Vec<&'static str> {
    table
        .iter()
        .filter(|(flag, _)| save.flag(flag))
        .map(|(_, id)| *id)
        .collect()
}

pub fn named(id: i64, names: &[&'static str]) -> NamedInt {
    NamedInt {
        id,
        name: usize::try_from(id)
            .ok()
            .and_then(|index| names.get(index))
            .copied(),
    }
}

fn capped(list: Option<&Vec<Value>>, max: usize) -> &[Value] {
    let items = list.map_or(&[][..], Vec::as_slice);
    items.get(..max).unwrap_or(items)
}

fn data_flag(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn data_int(value: &Value, key: &str) -> i64 {
    value.get(key).and_then(Value::as_i64).unwrap_or(0)
}

fn len_u32(len: usize) -> u32 {
    u32::try_from(len).unwrap_or(u32::MAX)
}

fn clamp_u32(value: i64) -> u32 {
    u32::try_from(value.max(0)).unwrap_or(u32::MAX)
}

/// Whole seconds of a float play clock; negative or broken values read as 0.
pub fn seconds(value: f64) -> u64 {
    if value.is_finite() && value > 0.0 {
        value as u64
    } else {
        0
    }
}

/// A raw id the document may carry: 1 to 64 characters of the set the game
/// uses for scene, item and quest names.
pub fn clean_id(text: &str) -> Option<String> {
    let ok = !text.is_empty()
        && text.chars().count() <= 64
        && text.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(c, '_' | ' ' | '(' | ')' | '&' | '\'' | '.' | ',' | '-')
        });
    ok.then(|| text.to_owned())
}

fn clean_field(text: &str) -> Option<String> {
    let mut chars = text.chars();
    let ok = text.len() <= 64
        && chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
    ok.then(|| text.to_owned())
}

pub fn clean_version(text: &str) -> Option<String> {
    let parts: Vec<&str> = text.split('.').collect();
    let ok = parts.len() == 3
        && parts.iter().zip([3usize, 3, 6]).all(|(part, max)| {
            !part.is_empty() && part.len() <= max && part.bytes().all(|b| b.is_ascii_digit())
        });
    ok.then(|| text.to_owned())
}

/// `yyyy/MM/dd` in the player's culture (the separator varies) to ISO.
pub fn iso_date(text: &str) -> Option<String> {
    let parts: Vec<&str> = text
        .split(|c: char| !c.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .collect();
    let [year, month, day] = parts.as_slice() else {
        return None;
    };
    let year: u32 = year.parse().ok()?;
    let month: u32 = month.parse().ok()?;
    let day: u32 = day.parse().ok()?;
    let valid =
        (2000..=9999).contains(&year) && (1..=12).contains(&month) && (1..=31).contains(&day);
    valid.then(|| format!("{year:04}-{month:02}-{day:02}"))
}
