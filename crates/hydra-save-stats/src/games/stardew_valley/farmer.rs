//! One farmer (`<player>` or a `<farmhands><Farmer>`): wallet, skills,
//! professions, mastery, stats, friendships, collections, flags and quests.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use super::read::{
    El, dict, flag, num, numbers, own_flag, own_num, own_text, plain_item_id, string_num_dict,
    strings, text,
};
use super::tables;

const MAX_FLAGS: usize = 8192;
const MAX_ENTRIES: usize = 4096;
const MAX_ITEMS: usize = 1024;

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Player {
    /// 0 for the host, then farmhands in file order.
    #[cfg_attr(feature = "schemas", schemars(range(max = 255)))]
    pub index: u32,
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["host", "farmhand"])))]
    pub role: &'static str,
    /// The name the player typed for the farmer.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub favorite_thing: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["male", "female", "undefined"])))]
    pub gender: Option<&'static str>,
    /// `isCustomized`: false for a farmhand slot nobody has joined yet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub customized: Option<bool>,
    pub wallet: Wallet,
    /// `millisecondsPlayed` (a `uint`), in seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 4_294_967)))]
    pub play_time_seconds: Option<u64>,
    /// `saveTime`: when the game last saved, from its minutes since 2012-06-22 UTC.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 1_340_323_200_000i64, max = 8_640_000_000_000_000i64))
    )]
    pub saved_at_ms: Option<i64>,
    /// `gameVersion` the farmer was last saved with.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub game_version: Option<String>,
    /// In-game date stored with the farmer (`*ForSaveGame`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<super::GameDate>,
    pub skills: Skills,
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub professions: Vec<Profession>,
    pub mastery: Mastery,
    pub vitals: Vitals,
    pub home: Home,
    pub mines: Mines,
    pub powers: Powers,
    pub stardrops: Stardrops,
    /// Every counter of `stats` (`Values` in 1.6, one element per stat
    /// before), keyed as the game writes them.
    #[cfg_attr(feature = "schemas", schemars(extend("maxProperties" = 4096)))]
    pub stats: BTreeMap<String, u32>,
    /// `stats.specificMonstersKilled`, by monster name.
    #[cfg_attr(feature = "schemas", schemars(extend("maxProperties" = 1024)))]
    pub monsters_killed: BTreeMap<String, u32>,
    pub monster_slayer: MonsterSlayer,
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub friendships: Vec<Friendship>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub spouse: Option<String>,
    pub collections: Collections,
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub achievements: Vec<Achievement>,
    pub flags: Flags,
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub quests: Vec<Quest>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub inventory: Vec<ItemStack>,
    pub equipment: Equipment,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prairie_king: Option<PrairieKing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pet: Option<PetChoice>,
    /// Bobber style chosen at the tackle menu (1.6 writes it as `bibberstyke`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 1024)))]
    pub bobber_style: Option<i32>,
    pub checks: PlayerChecks,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Wallet {
    /// `money`; with a shared wallet every farmer holds the same value.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub money: Option<i64>,
    /// `totalMoneyEarned` (a `uint`), the farm's lifetime earnings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_money_earned: Option<u32>,
    /// `qiGems`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub qi_gems: Option<i64>,
    /// `clubCoins`, Casino coins.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub club_coins: Option<i64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Skills {
    pub farming: Skill,
    pub fishing: Skill,
    pub foraging: Skill,
    pub mining: Skill,
    pub combat: Skill,
    /// Luck has no way to gain experience in the base game.
    pub luck: Skill,
    /// `Farmer.Level`: the six skill levels summed and halved, 0 to 30.
    #[cfg_attr(feature = "schemas", schemars(range(max = 30)))]
    pub farmer_level: u32,
    /// Skills at level 10, 0 to 5 (luck excluded).
    #[cfg_attr(feature = "schemas", schemars(range(max = 5)))]
    pub maxed: u32,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Skill {
    /// Base level without buffs, 0 to 10.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub level: i64,
    /// `experiencePoints[i]`; keeps growing past level 10.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub xp: i64,
    /// The level the experience alone earns.
    #[cfg_attr(feature = "schemas", schemars(range(max = 10)))]
    pub level_from_xp: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Profession {
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648, max = 2_147_483_647)))]
    pub id: i64,
    /// Null for professions added by mods.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["farming", "fishing", "foraging", "mining", "combat"])))]
    pub skill: Option<&'static str>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Mastery {
    /// Stat `MasteryExp`, gained once every skill is at 10.
    pub xp: u32,
    /// Mastery level from the experience, 0 to 5.
    #[cfg_attr(feature = "schemas", schemars(range(max = 5)))]
    pub level: u32,
    /// Stat `masteryLevelsSpent`: levels traded for perks.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 5)))]
    pub levels_spent: Option<u32>,
    /// Skills whose mastery perk was claimed (stats `mastery_0` .. `mastery_4`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 5), extend("uniqueItems" = true), extend("items" = {"enum": ["farming", "fishing", "foraging", "mining", "combat"]})))]
    pub perks: Vec<&'static str>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Vitals {
    /// `maxHealth`: 100 plus combat levels, professions and Iridium Snake Milk.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub max_health: Option<i64>,
    /// `maxStamina`: 270 plus 34 per stardrop eaten.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub max_stamina: Option<i64>,
    /// `maxItems`: backpack slots, 12, 24 or 36 in the base game.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub max_items: Option<i64>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Home {
    /// `houseUpgradeLevel`, 0 to 3.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3)))]
    pub house_upgrade_level: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 2_147_483_647)))]
    pub days_until_house_upgrade: Option<i64>,
    /// `trashCanLevel`, 0 to 4.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4)))]
    pub trash_can_level: Option<i64>,
    /// Tool at Clint's (`toolBeingUpgraded`) and days left.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub tool_being_upgraded: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 2_147_483_647)))]
    pub days_left_for_tool_upgrade: Option<i64>,
    /// `caveChoice`: 1 fruit bats, 2 mushrooms, 0 not chosen.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2)))]
    pub cave_choice: Option<i64>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Mines {
    /// `deepestMineLevel`: 1-120 are the Mines, 121 and up the Skull Cavern.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub deepest_mine_level: Option<i64>,
    /// Deepest Skull Cavern floor (`deepestMineLevel - 120`), 0 when never entered.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub deepest_skull_cavern_level: i64,
    /// Mine levels whose treasure chest was taken (`chestConsumedLevels`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub chests_consumed: Vec<i64>,
    /// `timesReachedMineBottom`: visits to floor 120.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub times_reached_bottom: Option<i64>,
    /// Last day Gil handed out an Adventurer's Guild prize (`lastGotPrizeFromGil`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_gil_prize: Option<super::GameDate>,
}

/// Keys, special items and powers (`Data/Powers` and the old key fields).
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Powers {
    pub rusty_key: bool,
    pub skull_key: bool,
    pub club_card: bool,
    pub special_charm: bool,
    pub dark_talisman: bool,
    pub magic_ink: bool,
    pub magnifying_glass: bool,
    pub town_key: bool,
    pub bears_knowledge: bool,
    pub spring_onion_mastery: bool,
    pub forest_magic: bool,
    pub dwarvish_translation_guide: bool,
    /// Power books read (stats `Book_*`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 19), extend("uniqueItems" = true)))]
    pub books_read: Vec<&'static str>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Stardrops {
    /// The seven stardrops found, by source.
    #[cfg_attr(feature = "schemas", schemars(length(max = 7), extend("uniqueItems" = true), extend("items" = {"enum": ["fair", "mines", "spouse", "sewer", "secret_woods", "master_angler", "museum"]})))]
    pub found: Vec<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 7)))]
    pub count: u32,
    /// Mail flag `gotMaxStamina`, set when the last one is eaten.
    pub got_max_stamina: bool,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MonsterSlayer {
    #[cfg_attr(feature = "schemas", schemars(length(max = 12)))]
    pub goals: Vec<MonsterGoal>,
    #[cfg_attr(feature = "schemas", schemars(range(max = 12)))]
    pub goals_completed: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MonsterGoal {
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["slimes", "void_spirits", "bats", "skeletons", "cave_insects", "duggies", "dust_sprites", "rock_crabs", "mummies", "pepper_rex", "serpents", "magma_sprites"])))]
    pub id: &'static str,
    pub kills: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 30, max = 1000)))]
    pub goal: u64,
    pub completed: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Friendship {
    /// NPC internal name (a child's is the name the player typed).
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub npc: String,
    /// `Points`, 250 per heart; capped at 3749 (14 hearts) by `changeFriendship`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3749)))]
    pub points: i64,
    #[cfg_attr(feature = "schemas", schemars(range(max = 14)))]
    pub hearts: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["friendly", "dating", "engaged", "married", "divorced", "roommate"])))]
    pub status: Option<&'static str>,
    /// Two a week, plus a birthday gift; a spouse can take one every day.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 7)))]
    pub gifts_this_week: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1)))]
    pub gifts_today: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub talked_to_today: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proposal_rejected: Option<bool>,
    /// Wedding date (`WeddingDate`) when married or engaged.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wedding_date: Option<super::GameDate>,
    /// Last day a gift was given (`LastGiftDate`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_gift_date: Option<super::GameDate>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Collections {
    /// `basicShipped`: item id and count shipped.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub shipped: Vec<IdCount>,
    /// `fishCaught`: item id, count and largest size (inches).
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub fish: Vec<FishRecord>,
    /// `mineralsFound`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub minerals: Vec<IdCount>,
    /// `archaeologyFound`: item id and times found.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub artifacts: Vec<IdCount>,
    /// `recipesCooked`: output item id and times cooked.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub cooked: Vec<IdCount>,
    /// `cookingRecipes`: names of known cooking recipes.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub cooking_recipes_known: Vec<String>,
    /// `craftingRecipes`: known recipe and times crafted.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub crafting: Vec<NameCount>,
    /// `tailoredItems`: item and times tailored.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub tailored: Vec<NameCount>,
    /// `giftedItems`: every item given to each villager.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub gifted: Vec<GiftLog>,
    pub progress: CollectionProgress,
}

/// Counts against the base-game lists behind the collections tab,
/// achievements and perfection.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CollectionProgress {
    /// Distinct items of the 155 that count for Full Shipment.
    #[cfg_attr(feature = "schemas", schemars(range(max = 155)))]
    pub shipped: u32,
    /// Distinct fish of the 72 that count for Master Angler.
    #[cfg_attr(feature = "schemas", schemars(range(max = 72)))]
    pub fish: u32,
    /// Distinct fish caught at all (including mod fish and the legendary
    /// family), the number behind the bobber styles.
    pub fish_distinct: u32,
    /// Total catches summed over `fishCaught`.
    pub fish_total_caught: u64,
    /// Distinct recipes of the 81 cooked at least once.
    #[cfg_attr(feature = "schemas", schemars(range(max = 81)))]
    pub cooked: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 81)))]
    pub cooking_known: u32,
    /// Distinct recipes of the 149 crafted at least once.
    #[cfg_attr(feature = "schemas", schemars(range(max = 149)))]
    pub crafted: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 149)))]
    pub crafting_known: u32,
    /// Villagers of the 34 at max hearts for Great Friends (8 for dateable).
    #[cfg_attr(feature = "schemas", schemars(range(max = 34)))]
    pub great_friends: u32,
    /// Friendships at 5+ and 10+ hearts (any NPC).
    pub five_heart_friends: u32,
    pub ten_heart_friends: u32,
    /// Crops shipped 15+ times of the 28 Polyculture crops.
    #[cfg_attr(feature = "schemas", schemars(range(max = 28)))]
    pub polyculture: u32,
    /// Most units of one crop shipped (Monoculture needs 300).
    pub monoculture_best: u64,
    pub minerals_distinct: u32,
    pub artifacts_distinct: u32,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct IdCount {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub id: String,
    /// English name of an object id; absent for ids added by mods.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub name: Option<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648, max = 2_147_483_647)))]
    pub count: i64,
}

impl IdCount {
    pub fn new(id: String, count: i64) -> Self {
        IdCount {
            name: super::read::object_name(&id),
            id,
            count,
        }
    }
}

/// Gifts given to one villager (`giftedItems`).
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GiftLog {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub npc: String,
    /// Each item given, with how many times.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub items: Vec<IdCount>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct NameCount {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub name: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648, max = 2_147_483_647)))]
    pub count: i64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FishRecord {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub name: Option<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648, max = 2_147_483_647)))]
    pub count: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648, max = 2_147_483_647)))]
    pub max_size: Option<i64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Achievement {
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648, max = 2_147_483_647)))]
    pub id: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<&'static str>,
}

/// String flag lists the game keeps per farmer.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Flags {
    /// `mailReceived`: letters read and most world/progress flags.
    #[cfg_attr(feature = "schemas", schemars(length(max = 8192)))]
    pub mail_received: Vec<String>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 8192)))]
    pub mail_for_tomorrow: Vec<String>,
    /// Letters waiting in the mailbox.
    #[cfg_attr(feature = "schemas", schemars(length(max = 8192)))]
    pub mailbox: Vec<String>,
    /// `eventsSeen`: cutscene ids.
    #[cfg_attr(feature = "schemas", schemars(length(max = 8192)))]
    pub events_seen: Vec<String>,
    /// `secretNotesSeen`: secret notes (1 to 999) and journal scraps (1000+).
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub secret_notes_seen: Vec<i64>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub songs_heard: Vec<String>,
    /// `dialogueQuestionsAnswered`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 8192)))]
    pub dialogue_questions_answered: Vec<String>,
    /// `activeDialogueEvents`: conversation topic and days left.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub active_dialogue_events: Vec<NameCount>,
    /// `specialItems` / `specialBigCraftables` received once.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub special_items: Vec<String>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub special_big_craftables: Vec<String>,
    /// Secret notes read (ids below 1000; 1.6 has 27).
    #[cfg_attr(feature = "schemas", schemars(range(max = 1024)))]
    pub secret_notes_count: u32,
    /// Journal scraps read on Ginger Island (ids 1000 and up; 1.6 has 11).
    #[cfg_attr(feature = "schemas", schemars(range(max = 1024)))]
    pub journal_scraps_count: u32,
    /// `locationsVisited` (1.6).
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub locations_visited: Vec<String>,
    /// `triggerActionsRun` (1.6): one-time trigger actions already applied.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub trigger_actions_run: Vec<String>,
    /// `previousActiveDialogueEvents`: conversation topics already had, with
    /// the days since.
    #[cfg_attr(feature = "schemas", schemars(length(max = 8192)))]
    pub previous_dialogue_events: Vec<NameCount>,
    /// `theaterBuildDate`: day number the movie theater opened, -1 before.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 2_147_483_647)))]
    pub theater_build_day: Option<i64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Quest {
    /// Runtime class (`xsi:type`), for example `ItemDeliveryQuest`.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub daily: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648, max = 2_147_483_647)))]
    pub days_left: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648, max = 2_147_483_647)))]
    pub money_reward: Option<i64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ItemStack {
    /// Position in the list the game keeps (inventory or chest slot).
    #[cfg_attr(feature = "schemas", schemars(range(max = 4095)))]
    pub slot: u32,
    /// Runtime class (`xsi:type`): `Object`, `Tool` subclasses, `Ring`, ...
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648, max = 2_147_483_647)))]
    pub stack: Option<i64>,
    /// 0 normal, 1 silver, 2 gold, 4 iridium.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4)))]
    pub quality: Option<i64>,
    /// Tool upgrade: 0 basic, 1 copper, 2 steel, 3 gold, 4 iridium (rods
    /// differ); -1 on items without levels.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 255)))]
    pub upgrade_level: Option<i64>,
    /// What an artisan good was made from (`preservedParentSheetIndex`),
    /// for example the fruit of a wine.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub preserved_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub preserved_name: Option<&'static str>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Equipment {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub hat: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub shirt: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub pants: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub boots: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub left_ring: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub right_ring: Option<String>,
    /// Trinkets worn (`trinketItem`, one element per slot).
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub trinkets: Vec<String>,
}

/// Journey of the Prairie King run saved mid-game (`JOTPKProgress`).
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PrairieKing {
    /// `whichRound`: times the game was beaten in this run (new game plus).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2_147_483_647)))]
    pub round: Option<i64>,
    /// `world`: 0 to 2.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub world: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 255)))]
    pub wave: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub died: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648, max = 2_147_483_647)))]
    pub coins: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648, max = 2_147_483_647)))]
    pub score: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -2_147_483_648, max = 2_147_483_647)))]
    pub lives: Option<i64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PetChoice {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub breed: Option<String>,
}

/// Consistency checks a hand-edited save tends to break.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlayerChecks {
    /// Every skill level equals the level its experience earns.
    pub levels_match_xp: bool,
    /// Professions fit the levels: at most one per tier and skill, none
    /// before level 5 or 10.
    pub professions_fit_levels: bool,
    /// `maxStamina == 270 + 34 * stardrops`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stamina_matches_stardrops: Option<bool>,
    /// `stats.fishCaught` does not exceed the sum of `fishCaught` counts
    /// (in real saves it trails the sum by 0 to 3).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fish_stat_within_collection: Option<bool>,
    /// The mastery perks claimed do not exceed the mastery level.
    pub mastery_perks_fit_level: bool,
}

/// `root_stats` is the save's top-level `stats`, which saves before 1.3
/// keep instead of the host's.
pub fn read_player(el: El<'_, '_>, index: u32, root_stats: Option<El<'_, '_>>) -> Player {
    let stats_el = el
        .child("stats")
        .filter(|s| s.has_children())
        .or(root_stats);
    let stats = read_stats(stats_el);
    let monsters_killed = read_monsters(stats_el);
    let mail_received = strings(el.child("mailReceived"), MAX_FLAGS);
    let mail: BTreeSet<&str> = mail_received.iter().map(String::as_str).collect();
    let events_seen = strings(el.child("eventsSeen"), MAX_FLAGS);
    let events: BTreeSet<&str> = events_seen.iter().map(String::as_str).collect();

    let skills = read_skills(el);
    let professions: Vec<Profession> = numbers::<i64>(el.child("professions"), 64)
        .into_iter()
        .map(|id| {
            let known = tables::PROFESSIONS
                .iter()
                .find(|(pid, _, _)| i64::from(*pid) == id);
            Profession {
                id,
                name: known.map(|(_, name, _)| *name),
                skill: known.map(|(_, _, skill)| *skill),
            }
        })
        .collect();

    let mastery = read_mastery(&stats);
    let stardrops = read_stardrops(el, &mail);
    let powers = read_powers(el, &mail, &events, &stats);
    let monster_slayer = read_monster_slayer(&monsters_killed);
    let friendships = read_friendships(el);
    let collections = read_collections(el, &friendships);
    let vitals = Vitals {
        max_health: num(el, "maxHealth"),
        max_stamina: num(el, "maxStamina"),
        max_items: num(el, "maxItems"),
    };

    let secret_notes_seen: Vec<i64> = numbers(el.child("secretNotesSeen"), 1024);
    let flags = Flags {
        secret_notes_count: secret_notes_seen
            .iter()
            .filter(|id| (1..1000).contains(*id))
            .count() as u32,
        journal_scraps_count: secret_notes_seen.iter().filter(|id| **id >= 1000).count() as u32,
        mail_for_tomorrow: strings(el.child("mailForTomorrow"), MAX_FLAGS),
        mailbox: strings(el.child("mailbox"), MAX_FLAGS),
        songs_heard: strings(el.child("songsHeard"), 1024),
        dialogue_questions_answered: strings(el.child("dialogueQuestionsAnswered"), MAX_FLAGS),
        active_dialogue_events: string_num_dict(el.child("activeDialogueEvents"), MAX_ENTRIES)
            .into_iter()
            .map(|(name, count)| NameCount { name, count })
            .collect(),
        special_items: strings(el.child("specialItems"), MAX_ENTRIES),
        special_big_craftables: strings(el.child("specialBigCraftables"), MAX_ENTRIES),
        locations_visited: strings(el.child("locationsVisited"), MAX_ENTRIES),
        trigger_actions_run: strings(el.child("triggerActionsRun"), MAX_ENTRIES),
        previous_dialogue_events: string_num_dict(
            el.child("previousActiveDialogueEvents"),
            MAX_FLAGS,
        )
        .into_iter()
        .map(|(name, count)| NameCount { name, count })
        .collect(),
        theater_build_day: num(el, "theaterBuildDate"),
        secret_notes_seen,
        mail_received: Vec::new(),
        events_seen: Vec::new(),
    };

    let deepest: Option<i64> = num(el, "deepestMineLevel");
    let checks = PlayerChecks {
        levels_match_xp: [
            &skills.farming,
            &skills.fishing,
            &skills.foraging,
            &skills.mining,
            &skills.combat,
        ]
        .iter()
        .all(|skill| skill.level == i64::from(skill.level_from_xp)),
        professions_fit_levels: professions_fit(&skills, &professions),
        stamina_matches_stardrops: vitals
            .max_stamina
            .map(|stamina| stamina == 270 + 34 * i64::from(stardrops.count)),
        fish_stat_within_collection: stat(&stats, "fishCaught")
            .map(|caught| u64::from(caught) <= collections.progress.fish_total_caught),
        mastery_perks_fit_level: mastery.perks.len() as u32 <= mastery.level,
    };

    let achievements = numbers::<i64>(el.child("achievements"), 256)
        .into_iter()
        .map(|id| Achievement {
            id,
            name: tables::ACHIEVEMENTS
                .iter()
                .find(|(aid, _)| i64::from(*aid) == id)
                .map(|(_, name)| *name),
        })
        .collect();

    Player {
        index,
        role: if index == 0 { "host" } else { "farmhand" },
        name: text(el, "name"),
        favorite_thing: text(el, "favoriteThing"),
        gender: read_gender(el),
        customized: flag(el, "isCustomized"),
        wallet: Wallet {
            money: num(el, "money"),
            total_money_earned: num(el, "totalMoneyEarned"),
            qi_gems: num(el, "qiGems"),
            club_coins: num(el, "clubCoins"),
        },
        play_time_seconds: num::<u64>(el, "millisecondsPlayed").map(|ms| ms / 1000),
        saved_at_ms: num::<i64>(el, "saveTime")
            .filter(|minutes| *minutes > 0)
            .map(|minutes| SAVE_TIME_EPOCH_MS + minutes * 60_000),
        game_version: text(el, "gameVersion"),
        date: super::GameDate::from_parts(
            num(el, "yearForSaveGame"),
            num(el, "seasonForSaveGame"),
            num(el, "dayOfMonthForSaveGame"),
        ),
        skills,
        professions,
        mastery,
        vitals,
        home: Home {
            house_upgrade_level: num(el, "houseUpgradeLevel"),
            days_until_house_upgrade: num(el, "daysUntilHouseUpgrade"),
            trash_can_level: num(el, "trashCanLevel"),
            tool_being_upgraded: el
                .child("toolBeingUpgraded")
                .filter(|tool| !tool.is_nil())
                .and_then(|tool| text(tool, "name")),
            days_left_for_tool_upgrade: num(el, "daysLeftForToolUpgrade"),
            cave_choice: num(el, "caveChoice"),
        },
        mines: Mines {
            deepest_mine_level: deepest,
            deepest_skull_cavern_level: deepest.map_or(0, |level| (level - 120).max(0)),
            chests_consumed: dict(el.child("chestConsumedLevels"))
                .filter(|(_, value)| own_flag(*value) == Some(true))
                .filter_map(|(key, _)| own_num(key))
                .take(1024)
                .collect(),
            times_reached_bottom: num(el, "timesReachedMineBottom"),
            last_gil_prize: el
                .child("lastGotPrizeFromGil")
                .and_then(|d| d.child("WorldDate"))
                .and_then(super::GameDate::from_world_date),
        },
        powers,
        stardrops,
        monsters_killed,
        monster_slayer,
        spouse: text(el, "spouse"),
        friendships,
        collections,
        achievements,
        flags: Flags {
            mail_received,
            events_seen,
            ..flags
        },
        quests: read_quests(el.child("questLog")),
        inventory: read_items(el.child("items")),
        equipment: Equipment {
            hat: item_name(el.child("hat")),
            shirt: item_name(el.child("shirtItem")),
            pants: item_name(el.child("pantsItem")),
            boots: item_name(el.child("boots")),
            left_ring: item_name(el.child("leftRing")),
            right_ring: item_name(el.child("rightRing")),
            trinkets: el
                .children_named("trinketItem")
                .filter_map(|item| item_name(Some(item)))
                .take(16)
                .collect(),
        },
        prairie_king: el
            .child("JOTPKProgress")
            .filter(|p| !p.is_nil())
            .map(|p| PrairieKing {
                round: p.child("whichRound").and_then(|e| num(e, "int")),
                world: p.child("world").and_then(|e| num(e, "int")),
                wave: p.child("whichWave").and_then(|e| num(e, "int")),
                died: p.child("died").and_then(|e| flag(e, "boolean")),
                coins: p.child("coins").and_then(|e| num(e, "int")),
                score: p.child("score").and_then(|e| num(e, "int")),
                lives: p.child("lives").and_then(|e| num(e, "int")),
            }),
        pet: {
            let kind = text(el, "whichPetType").or_else(|| {
                flag(el, "catPerson").map(|cat| if cat { "Cat" } else { "Dog" }.to_owned())
            });
            let breed = text(el, "whichPetBreed");
            (kind.is_some() || breed.is_some()).then_some(PetChoice { kind, breed })
        },
        bobber_style: num(el, "bibberstyke").or_else(|| num(el, "bobberStyle")),
        checks,
        stats,
    }
}

/// `saveTime` counts minutes from 2012-06-22 00:00 UTC.
const SAVE_TIME_EPOCH_MS: i64 = 1_340_323_200_000;

fn read_gender(el: El<'_, '_>) -> Option<&'static str> {
    if let Some(gender) = text(el, "Gender") {
        return match gender.as_str() {
            "Male" | "0" => Some("male"),
            "Female" | "1" => Some("female"),
            _ => Some("undefined"),
        };
    }
    flag(el, "isMale").map(|male| if male { "male" } else { "female" })
}

/// Stats: 1.6 keeps every counter in `Values`; older saves have one element
/// per stat (some twice, as `stepsTaken` and `StepsTaken`) plus custom ones
/// in `stat_dictionary`. All land in one map keyed in lower camel case; when
/// a stat appears twice the larger value wins, as 1.6 does when it merges.
fn read_stats(stats: Option<El<'_, '_>>) -> BTreeMap<String, u32> {
    let mut map: BTreeMap<String, u32> = BTreeMap::new();
    let Some(stats) = stats else {
        return map;
    };
    let mut add = |key: &str, value: u32| {
        let key = stat_key(key);
        if let Some(existing) = map.get_mut(&key) {
            *existing = (*existing).max(value);
        } else if map.len() < MAX_ENTRIES {
            map.insert(key, value);
        }
    };
    for (key, value) in string_num_dict::<u32>(stats.child("Values"), MAX_ENTRIES) {
        add(&key, value);
    }
    for child in stats.children().take(MAX_ENTRIES) {
        let name = child.name();
        if matches!(
            name,
            "Values" | "specificMonstersKilled" | "stat_dictionary"
        ) {
            continue;
        }
        if let Some(value) = own_num::<u32>(child) {
            add(name, value);
        }
    }
    for (key, value) in string_num_dict::<u32>(stats.child("stat_dictionary"), MAX_ENTRIES) {
        add(&key, value);
    }
    map
}

/// `DaysPlayed` and `daysPlayed` are one stat; keys with `_` (`Book_*`,
/// `mastery_0`) keep their spelling.
fn stat_key(raw: &str) -> String {
    let raw: String = raw.chars().take(128).collect();
    if raw.contains('_') {
        return raw;
    }
    let mut chars = raw.chars();
    match chars.next() {
        Some(first) if first.is_ascii_uppercase() => {
            let mut key = String::with_capacity(raw.len());
            key.push(first.to_ascii_lowercase());
            key.push_str(chars.as_str());
            key
        }
        _ => raw,
    }
}

/// A stat by key, matched without case the way 1.6 does.
pub fn stat(stats: &BTreeMap<String, u32>, key: &str) -> Option<u32> {
    stats.get(key).copied().or_else(|| {
        stats
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(key))
            .map(|(_, value)| *value)
    })
}

fn read_monsters(stats: Option<El<'_, '_>>) -> BTreeMap<String, u32> {
    let mut map = BTreeMap::new();
    for (name, kills) in
        string_num_dict::<i64>(stats.and_then(|s| s.child("specificMonstersKilled")), 1024)
    {
        let kills = u32::try_from(kills.max(0)).unwrap_or(u32::MAX);
        *map.entry(name).or_insert(0u32) = kills;
    }
    map
}

fn level_from_xp(xp: i64) -> u32 {
    tables::SKILL_XP
        .iter()
        .filter(|needed| xp >= **needed)
        .count() as u32
}

fn read_skills(el: El<'_, '_>) -> Skills {
    let xp: Vec<i64> = numbers(el.child("experiencePoints"), 16);
    let skill = |i: usize, level_name: &str| {
        let xp = xp.get(i).copied().unwrap_or(0);
        Skill {
            level: num(el, level_name).unwrap_or(0),
            xp,
            level_from_xp: level_from_xp(xp),
        }
    };
    let farming = skill(0, "farmingLevel");
    let fishing = skill(1, "fishingLevel");
    let foraging = skill(2, "foragingLevel");
    let mining = skill(3, "miningLevel");
    let combat = skill(4, "combatLevel");
    let luck = skill(5, "luckLevel");
    let main = [&farming, &fishing, &foraging, &mining, &combat];
    let sum: i64 = main.iter().map(|s| s.level).sum::<i64>() + luck.level;
    Skills {
        farmer_level: u32::try_from((sum / 2).max(0)).unwrap_or(0),
        maxed: main.iter().filter(|s| s.level >= 10).count() as u32,
        farming,
        fishing,
        foraging,
        mining,
        combat,
        luck,
    }
}

fn professions_fit(skills: &Skills, professions: &[Profession]) -> bool {
    let levels = [
        skills.farming.level,
        skills.fishing.level,
        skills.foraging.level,
        skills.mining.level,
        skills.combat.level,
    ];
    let mut tier_counts = [[0u32; 2]; 5];
    for profession in professions {
        let Ok(id) = usize::try_from(profession.id) else {
            continue;
        };
        if id >= 30 {
            continue;
        }
        let skill = id / 6;
        let tier = usize::from(id % 6 >= 2);
        let Some(level) = levels.get(skill) else {
            continue;
        };
        if *level < if tier == 0 { 5 } else { 10 } {
            return false;
        }
        if let Some(count) = tier_counts.get_mut(skill).and_then(|t| t.get_mut(tier)) {
            *count += 1;
        }
    }
    tier_counts.iter().flatten().all(|count| *count <= 1)
}

fn read_mastery(stats: &BTreeMap<String, u32>) -> Mastery {
    let xp = stat(stats, "MasteryExp").unwrap_or(0);
    let perks = tables::SKILLS
        .iter()
        .take(5)
        .enumerate()
        .filter(|(i, _)| stat(stats, &format!("mastery_{i}")).is_some_and(|v| v > 0))
        .map(|(_, skill)| *skill)
        .collect();
    Mastery {
        level: tables::MASTERY_XP
            .iter()
            .filter(|needed| u64::from(xp) >= **needed)
            .count() as u32,
        levels_spent: stat(stats, "masteryLevelsSpent"),
        perks,
        xp,
    }
}

fn read_stardrops(el: El<'_, '_>, mail: &BTreeSet<&str>) -> Stardrops {
    let mines_chest = dict(el.child("chestConsumedLevels"))
        .any(|(key, value)| own_num::<i64>(key) == Some(100) && own_flag(value) == Some(true));
    let found: Vec<&'static str> = tables::STARDROPS
        .iter()
        .filter(|(flag, id)| mail.contains(flag) || (*id == "mines" && mines_chest))
        .map(|(_, id)| *id)
        .collect();
    Stardrops {
        count: found.len() as u32,
        found,
        got_max_stamina: mail.contains("gotMaxStamina"),
    }
}

fn read_powers(
    el: El<'_, '_>,
    mail: &BTreeSet<&str>,
    events: &BTreeSet<&str>,
    stats: &BTreeMap<String, u32>,
) -> Powers {
    // 1.6 keeps keys as mail flags; older saves as booleans on the farmer.
    let has =
        |flag_name: &str, field: &str| mail.contains(flag_name) || flag(el, field) == Some(true);
    Powers {
        rusty_key: has("HasRustyKey", "hasRustyKey"),
        skull_key: has("HasSkullKey", "hasSkullKey"),
        club_card: has("HasClubCard", "hasClubCard"),
        special_charm: has("HasSpecialCharm", "hasSpecialCharm"),
        dark_talisman: has("HasDarkTalisman", "hasDarkTalisman"),
        magic_ink: has("HasMagicInk", "hasMagicInk"),
        magnifying_glass: has("HasMagnifyingGlass", "hasMagnifyingGlass"),
        town_key: has("HasTownKey", "HasTownKey"),
        bears_knowledge: events.contains("2120303"),
        spring_onion_mastery: events.contains("3910979"),
        forest_magic: mail.contains("canReadJunimoText"),
        dwarvish_translation_guide: mail.contains("HasDwarvishTranslationGuide"),
        books_read: tables::BOOKS
            .iter()
            .filter(|book| stat(stats, book).is_some_and(|v| v > 0))
            .copied()
            .collect(),
    }
}

fn read_monster_slayer(killed: &BTreeMap<String, u32>) -> MonsterSlayer {
    let goals: Vec<MonsterGoal> = tables::MONSTER_GOALS
        .iter()
        .map(|(id, goal, monsters)| {
            let kills: u64 = monsters
                .iter()
                .filter_map(|monster| killed.get(*monster))
                .map(|kills| u64::from(*kills))
                .sum();
            MonsterGoal {
                id,
                kills,
                goal: *goal,
                completed: kills >= *goal,
            }
        })
        .collect();
    MonsterSlayer {
        goals_completed: goals.iter().filter(|g| g.completed).count() as u32,
        goals,
    }
}

fn read_friendships(farmer: El<'_, '_>) -> Vec<Friendship> {
    if farmer.child("friendshipData").is_none() {
        return read_old_friendships(farmer.child("friendships"));
    }
    dict(farmer.child("friendshipData"))
        .take(MAX_ENTRIES)
        .filter_map(|(key, value)| {
            let npc = own_text(key)?;
            let points: i64 = num(value, "Points").unwrap_or(0);
            let status = text(value, "Status").map(|status| match status.as_str() {
                "Dating" => "dating",
                "Engaged" => "engaged",
                "Married" if flag(value, "RoommateMarriage") == Some(true) => "roommate",
                "Married" => "married",
                "Divorced" => "divorced",
                _ => "friendly",
            });
            Some(Friendship {
                npc,
                hearts: u32::try_from((points / 250).clamp(0, 14)).unwrap_or(0),
                points,
                status,
                gifts_this_week: num(value, "GiftsThisWeek"),
                gifts_today: num(value, "GiftsToday"),
                talked_to_today: flag(value, "TalkedToToday"),
                proposal_rejected: flag(value, "ProposalRejected"),
                wedding_date: value
                    .child("WeddingDate")
                    .and_then(super::GameDate::from_world_date),
                last_gift_date: value
                    .child("LastGiftDate")
                    .and_then(super::GameDate::from_world_date),
            })
        })
        .collect()
}

/// Saves before 1.3: `friendships` maps an NPC to `[points, gifts this
/// week, talked today, ...]`.
fn read_old_friendships(el: Option<El<'_, '_>>) -> Vec<Friendship> {
    dict(el)
        .take(MAX_ENTRIES)
        .filter_map(|(key, value)| {
            let values: Vec<i64> = numbers(Some(value), 8);
            let points = values.first().copied().unwrap_or(0);
            Some(Friendship {
                npc: own_text(key)?,
                hearts: u32::try_from((points / 250).clamp(0, 14)).unwrap_or(0),
                points,
                status: None,
                gifts_this_week: values.get(1).copied(),
                gifts_today: None,
                talked_to_today: values.get(2).map(|v| *v != 0),
                proposal_rejected: None,
                wedding_date: None,
                last_gift_date: None,
            })
        })
        .collect()
}

fn id_counts(el: Option<El<'_, '_>>) -> Vec<IdCount> {
    dict(el)
        .take(MAX_ENTRIES)
        .filter_map(|(key, value)| Some(IdCount::new(own_text(key)?, own_num(value).unwrap_or(0))))
        .collect()
}

fn name_counts(el: Option<El<'_, '_>>) -> Vec<NameCount> {
    string_num_dict(el, MAX_ENTRIES)
        .into_iter()
        .map(|(name, count)| NameCount { name, count })
        .collect()
}

/// Polyculture crops (`Stats.checkForShippingAchievements`).
const POLYCULTURE: [&str; 28] = [
    "24", "188", "190", "192", "248", "250", "256", "262", "264", "266", "270", "272", "274",
    "276", "278", "280", "284", "300", "304", "252", "254", "258", "260", "268", "282", "398",
    "400", "433",
];
/// Monoculture also counts these.
const MONOCULTURE_EXTRA: [&str; 5] = ["454", "591", "593", "595", "597"];

fn read_collections(el: El<'_, '_>, friendships: &[Friendship]) -> Collections {
    let shipped = id_counts(el.child("basicShipped"));
    let fish: Vec<FishRecord> = dict(el.child("fishCaught"))
        .take(MAX_ENTRIES)
        .filter_map(|(key, value)| {
            let values: Vec<i64> = if value.has_children() {
                numbers(Some(value), 4)
            } else {
                own_num(value).into_iter().collect()
            };
            let id = own_text(key)?;
            Some(FishRecord {
                name: super::read::object_name(&id),
                id,
                count: values.first().copied().unwrap_or(0),
                max_size: values.get(1).copied(),
            })
        })
        .collect();
    let minerals = id_counts(el.child("mineralsFound"));
    let artifacts: Vec<IdCount> = dict(el.child("archaeologyFound"))
        .take(MAX_ENTRIES)
        .filter_map(|(key, value)| {
            let values: Vec<i64> = if value.has_children() {
                numbers(Some(value), 4)
            } else {
                own_num(value).into_iter().collect()
            };
            Some(IdCount::new(
                own_text(key)?,
                values.first().copied().unwrap_or(0),
            ))
        })
        .collect();
    let cooked = id_counts(el.child("recipesCooked"));
    let cooking_recipes_known: Vec<String> = dict(el.child("cookingRecipes"))
        .take(MAX_ENTRIES)
        .filter_map(|(key, _)| own_text(key))
        .collect();
    let crafting = name_counts(el.child("craftingRecipes"));
    let tailored = name_counts(el.child("tailoredItems"));
    let gifted: Vec<GiftLog> = dict(el.child("giftedItems"))
        .take(MAX_ENTRIES)
        .filter_map(|(key, value)| {
            Some(GiftLog {
                npc: own_text(key)?,
                items: id_counts(Some(value)),
            })
        })
        .collect();

    let shipped_ids: BTreeMap<&str, i64> = shipped
        .iter()
        .map(|entry| (plain_item_id(&entry.id), entry.count))
        .collect();
    let fish_ids: BTreeSet<&str> = fish
        .iter()
        .filter(|f| f.count > 0)
        .map(|f| plain_item_id(&f.id))
        .collect();
    let cooked_ids: BTreeSet<&str> = cooked
        .iter()
        .filter(|c| c.count > 0)
        .map(|c| plain_item_id(&c.id))
        .collect();
    let crafted: BTreeMap<&str, i64> = crafting
        .iter()
        .map(|c| (c.name.as_str(), c.count))
        .collect();

    let polyculture = POLYCULTURE
        .iter()
        .filter(|id| shipped_ids.get(*id).is_some_and(|count| *count >= 15))
        .count() as u32;
    let monoculture_best = POLYCULTURE
        .iter()
        .chain(MONOCULTURE_EXTRA.iter())
        .filter_map(|id| shipped_ids.get(*id))
        .map(|count| u64::try_from(*count).unwrap_or(0))
        .max()
        .unwrap_or(0);
    let known_cooking: BTreeSet<&str> = cooking_recipes_known.iter().map(String::as_str).collect();

    let progress = CollectionProgress {
        shipped: tables::SHIPPING_IDS
            .iter()
            .filter(|id| shipped_ids.get(*id).is_some_and(|count| *count > 0))
            .count() as u32,
        fish: tables::FISH_IDS
            .iter()
            .filter(|id| fish_ids.contains(*id))
            .count() as u32,
        fish_distinct: fish_ids.len() as u32,
        fish_total_caught: fish
            .iter()
            .map(|f| u64::try_from(f.count).unwrap_or(0))
            .sum(),
        cooked: tables::COOKING_IDS
            .iter()
            .filter(|id| cooked_ids.contains(*id))
            .count() as u32,
        cooking_known: (known_cooking.len() as u32).min(81),
        crafted: tables::CRAFTING_RECIPES
            .iter()
            .filter(|name| crafted.get(*name).is_some_and(|count| *count > 0))
            .count() as u32,
        crafting_known: tables::CRAFTING_RECIPES
            .iter()
            .filter(|name| crafted.contains_key(*name))
            .count() as u32,
        great_friends: tables::PERFECTION_NPCS
            .iter()
            .filter(|(npc, datable)| {
                friendships
                    .iter()
                    .any(|f| f.npc == *npc && f.points >= if *datable { 2000 } else { 2500 })
            })
            .count() as u32,
        five_heart_friends: friendships.iter().filter(|f| f.points >= 1250).count() as u32,
        ten_heart_friends: friendships.iter().filter(|f| f.points >= 2500).count() as u32,
        polyculture,
        monoculture_best,
        minerals_distinct: minerals.iter().filter(|m| m.count > 0).count() as u32,
        artifacts_distinct: artifacts.iter().filter(|a| a.count > 0).count() as u32,
    };

    Collections {
        shipped,
        fish,
        minerals,
        artifacts,
        cooked,
        cooking_recipes_known,
        crafting,
        tailored,
        gifted,
        progress,
    }
}

fn read_quests(el: Option<El<'_, '_>>) -> Vec<Quest> {
    el.into_iter()
        .flat_map(|el| el.children())
        .take(256)
        .map(|quest| Quest {
            kind: quest
                .xsi_type()
                .map_or_else(|| quest.name().to_owned(), |kind| super::read::cap(&kind)),
            id: text(quest, "id").or_else(|| text(quest, "questKey")),
            completed: flag(quest, "completed"),
            daily: flag(quest, "dailyQuest"),
            days_left: num(quest, "daysLeft"),
            money_reward: num(quest, "moneyReward"),
        })
        .collect()
}

/// Every item of an item list with its slot; empty slots (nil) are skipped
/// but still counted for the slot numbers.
pub fn read_items(el: Option<El<'_, '_>>) -> Vec<ItemStack> {
    el.into_iter()
        .flat_map(|el| el.children())
        .take(MAX_ITEMS)
        .enumerate()
        .filter(|(_, item)| !item.is_nil())
        .map(|(slot, item)| item_stack(item, slot as u32))
        .collect()
}

pub fn item_stack(item: El<'_, '_>, slot: u32) -> ItemStack {
    let preserved_id = text(item, "preservedParentSheetIndex").filter(|id| id != "-1");
    ItemStack {
        slot,
        kind: item
            .xsi_type()
            .map_or_else(|| item.name().to_owned(), |kind| super::read::cap(&kind)),
        id: text(item, "itemId").or_else(|| text(item, "parentSheetIndex")),
        name: text(item, "name"),
        stack: num(item, "stack"),
        quality: num(item, "quality"),
        upgrade_level: num(item, "upgradeLevel"),
        preserved_name: preserved_id.as_deref().and_then(super::read::object_name),
        preserved_id,
    }
}

fn item_name(el: Option<El<'_, '_>>) -> Option<String> {
    el.filter(|item| !item.is_nil())
        .and_then(|item| text(item, "name"))
}
