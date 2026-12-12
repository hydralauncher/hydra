//! The document one snapshot produces. Field order follows the save; ids are
//! the game's own row names unless a field says otherwise. Names are the
//! English names from the public tables in `tables.rs` and `names.rs`.

use serde::Serialize;

/// A row id with its English name when a public table has one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Named {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub name: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub slots: Vec<Slot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<Profile>,
}

/// One `EXPEDITION_<n>.sav`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    /// The `<n>` of `EXPEDITION_<n>.sav`, the in-game save slot.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9)))]
    pub slot_index: u32,
    pub build: Build,
    /// The game's save clock (`SaveDateTime`): local wall-clock time with no
    /// zone, written as if it were UTC milliseconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8640000000000000_i64))
    )]
    pub saved_at_local_ms: Option<i64>,
    /// `TimePlayed`, the in-game play clock.
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 9007199254740991_i64))
    )]
    pub playtime_seconds: u64,
    /// `FinishedGameCount`: completed runs carried into this one, so 0 is the
    /// first playthrough and 1 is NG+1.
    pub new_game_plus: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub difficulty: Option<Difficulty>,
    /// `Gold`, shown in game as Chroma.
    #[cfg_attr(feature = "schemas", schemars(range(min = -2147483647, max = 2147483647)))]
    pub chroma: i64,
    pub story: Story,
    pub location: Location,
    #[cfg_attr(feature = "schemas", schemars(length(max = 3)))]
    pub party: Vec<PartyMember>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 10)))]
    pub characters: Vec<Character>,
    pub gear: Gear,
    pub inventory: Inventory,
    pub collectibles: Collectibles,
    pub combat: Combat,
    pub quests: Quests,
    pub exploration: Exploration,
    /// The 10 `E_CharacterList` keys plus Noco.
    #[cfg_attr(feature = "schemas", schemars(length(max = 11)))]
    pub relationships: Vec<Relationship>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub endless_tower: Option<EndlessTower>,
    pub world: World,
    /// `EntitlementData.AddedEntitlementIDs` as snake_case ids
    /// (`deluxe_edition`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^[a-z0-9_]{1,64}$")))
    )]
    pub entitlements: Vec<String>,
    /// The slot's entry in `SavesContainer.sav`, when one matches.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub container: Option<ContainerEntry>,
    pub integrity: Integrity,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Build {
    /// `5.4.4`.
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^\d+\.\d+\.\d+$")))]
    pub engine: String,
    /// Engine changelist without the licensee bit: the game build number
    /// the main menu shows (56289 is patch 1.2.2). It only grows.
    pub changelist: u32,
    /// The `N` of the save class `BP_SaveGameObject_V<N>_C`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub save_object_version: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Difficulty {
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^(story|expeditioner|expert)$"))
    )]
    pub current: String,
    /// The easiest difficulty this run was ever played on.
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^(story|expeditioner|expert)$"))
    )]
    pub lowest: String,
    /// Battle challenge modifiers set at an Expedition Flag (patch 1.3.0).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub challenges: Option<Challenges>,
}

/// `GameDifficultyData.ActivatedChallengeIDs`, a map of challenge id to the
/// option picked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Challenges {
    /// `BATTLECHALLENGE_LIMITDAMAGE`: the player damage cap, 99,999
    /// (`LIMIT_100K`) or 999,999 (`LIMIT_1M`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 99999, max = 999999)))]
    pub damage_limit: Option<u32>,
    /// `BATTLECHALLENGE_ENEMYLIFEMULT`: enemy HP multiplier `MULT_<n>`, x2 to
    /// x100.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 2, max = 100)))]
    pub enemy_hp_multiplier: Option<u32>,
    /// Challenge entries we cannot name, as `<id>=<option>`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    #[cfg_attr(feature = "schemas", schemars(inner(length(min = 1, max = 256))))]
    pub other: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Story {
    /// `prologue`, `act_1`, `act_2`, `act_3` or `epilogue`, from the main
    /// quest's objectives.
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^(prologue|act_1|act_2|act_3|epilogue)$"))
    )]
    pub act: &'static str,
    /// Objectives of `Main_GoldenPath` completed, of `main_objectives_total`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 17)))]
    pub main_objectives_completed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 17)))]
    pub main_objectives_total: u32,
    /// The main objective in progress (`7_SeaCliff`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub current_objective: Option<String>,
    /// The story step `current_objective` stands for.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub current_objective_name: Option<&'static str>,
    /// Final boss beaten (`17_RenoirDefeated`).
    pub renoir_defeated: bool,
    /// Endings seen in this run: `maelle`, `verso`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 2)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^(maelle|verso)$")))
    )]
    pub endings: Vec<&'static str>,
    /// `InteractedCinematics` that played.
    #[cfg_attr(feature = "schemas", schemars(length(max = 300)))]
    #[cfg_attr(feature = "schemas", schemars(inner(length(min = 1, max = 256))))]
    pub cinematics_seen: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Location {
    /// `MapToLoad`, the level the save loads into (`WorldMap`,
    /// `Level_Goblu_Main_V5`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 256)))]
    pub map: String,
    /// The place `map` is in (`Flying Waters`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub map_name: Option<&'static str>,
    /// `LastUsedSavePoint`: the last Expedition Flag rested at.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_flag: Option<SpawnPoint>,
    /// `ReturnSpawnPointTag`, where leaving the current level returns to.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub return_spawn_point: Option<String>,
    /// The character walking the world (`CurrentCharacterWorld`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub world_character: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SpawnPoint {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub level: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub level_name: Option<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub spawn_point: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PartyMember {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub character: String,
    /// `E_jRPG_FormationType` index.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 8)))]
    pub formation: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Character {
    /// Snake_case id (`gustave`); the save calls Gustave `Frey`.
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub character: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 99)))]
    pub level: u32,
    /// Experience into the current level (0 at the cap).
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 9007199254740991_i64))
    )]
    pub experience: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000000)))]
    pub current_hp: f64,
    /// Points spent per attribute.
    pub attributes: Attributes,
    /// Colours of Lumina consumed on this character (+1 Lumina point each).
    pub lumina_from_consumables: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub skills_unlocked: Vec<Named>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 6)))]
    pub skills_equipped: Vec<Named>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weapon: Option<Named>,
    /// Pictos in the three Picto slots, in slot order. Their effects are
    /// active for free.
    #[cfg_attr(feature = "schemas", schemars(length(max = 3)))]
    pub pictos: Vec<Named>,
    /// Luminas equipped with Lumina points: `EquippedPassiveEffects` minus
    /// the slotted Pictos and the weapon's passives.
    #[cfg_attr(feature = "schemas", schemars(length(max = 400)))]
    pub luminas: Vec<Lumina>,
    /// Sum of `luminas[].cost`; absent when a cost is unknown.
    #[serde(skip_serializing_if = "Option::is_none")]
    // Every Lumina together costs 1,975 points (Fextralife Pictos page).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2000)))]
    pub lumina_points_spent: Option<u32>,
    /// Passives of the equipped weapon (unlocked at weapon level 4, 10 and
    /// 20), also listed in `EquippedPassiveEffects`. The game shows only
    /// their effect text, so they have no name.
    #[cfg_attr(feature = "schemas", schemars(length(max = 3)))]
    #[cfg_attr(feature = "schemas", schemars(inner(length(min = 1, max = 256))))]
    pub weapon_passives: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outfit: Option<Named>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub haircut: Option<Named>,
    /// Out of the active roster (`IsExcluded`).
    pub excluded: bool,
}

/// An equipped Lumina and its cost in Lumina points.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Lumina {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub name: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    // Fextralife Pictos page: costs are 1 to 40.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 40)))]
    pub cost: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Attributes {
    // 3 points per level, 99 per attribute, level cap 99.
    #[cfg_attr(feature = "schemas", schemars(range(max = 99)))]
    pub vitality: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 99)))]
    pub might: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 99)))]
    pub agility: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 99)))]
    pub defense: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 99)))]
    pub luck: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = 297)))]
    pub total: u32,
}

/// `WeaponProgressions`: every weapon and Picto owned, with its level.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Gear {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 130)))]
    pub weapons_owned: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 210)))]
    pub pictos_owned: u32,
    /// Pictos whose Lumina is learned (`IsLearnt` in
    /// `PassiveEffectsProgressions`).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 210)))]
    pub luminas_learned: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 34)))]
    pub max_weapon_level: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 33)))]
    pub max_picto_level: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 130)))]
    pub weapons: Vec<GearItem>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 210)))]
    pub pictos: Vec<PictoItem>,
}

/// A weapon. Wielder, element and scaling are static facts for the id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GearItem {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub name: Option<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 34)))]
    pub level: u32,
    /// Who can equip it. Gustave and Verso share the sword class.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^(gustave_verso|lune|maelle|sciel|monoco)$"))
    )]
    pub wielder: Option<&'static str>,
    /// Damage element of its Base Attack.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^(physical|fire|ice|lightning|earth|light|dark|void)$"))
    )]
    pub element: Option<&'static str>,
    /// Attributes its power scales with (one or two).
    #[cfg_attr(feature = "schemas", schemars(length(max = 2)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^(vitality|might|agility|defense|luck)$")))
    )]
    pub scaling: Vec<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PictoItem {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub name: Option<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 33)))]
    pub level: u32,
    /// Battles won with it equipped (`LearntSteps`); 4 learns the Lumina.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub battles: Option<u32>,
    pub lumina_learned: bool,
    /// Lumina points its Lumina costs (the Picto's colour in the menu).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 40)))]
    pub lumina_cost: Option<u32>,
    /// Stats the Picto gives while slotted.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^(health|defense|speed|critical_rate)$")))
    )]
    pub stats: Vec<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Inventory {
    pub materials: Materials,
    /// Tint charges (`HealingTint_Shard`...) and other consumables.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub consumables: Vec<ItemCount>,
    /// `Quest_*` key items held.
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub key_items: Vec<Named>,
    /// Item ids no other field covers.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub other: Vec<ItemCount>,
    /// Distinct ids in `InventoryItems`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4096)))]
    pub distinct_items: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Materials {
    /// `UpgradeMaterial_Level1` to `_Level5`.
    pub chroma_catalyst: u32,
    pub polished_chroma_catalyst: u32,
    pub resplendent_chroma_catalyst: u32,
    pub grandiose_chroma_catalyst: u32,
    pub perfect_chroma_catalyst: u32,
    /// `Consumable_LuminaPoint`.
    pub colour_of_lumina: u32,
    /// `Consumable_Respec`.
    pub recoat: u32,
    /// `ChromaPack_Regular`, `_Large`, `_ExtraLarge` (sold for Chroma).
    pub chroma_packs: u32,
    /// `ConsumableUpgradeMaterial_Health` and `_Revive`.
    pub tint_upgrades: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ItemCount {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub name: Option<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(min = -2147483647, max = 2147483647)))]
    pub count: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Collectibles {
    /// `Journal_*` items (Expedition Journals and the named journals).
    #[cfg_attr(feature = "schemas", schemars(length(max = 49)))]
    pub journals: Vec<Named>,
    /// `MusicRecord_<n>` items, by number.
    #[cfg_attr(feature = "schemas", schemars(length(max = 33)))]
    pub music_records: Vec<MusicRecord>,
    /// `Skin*` outfits owned.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub outfits: u32,
    /// The outfits, named as in the outfit menu; the id names the
    /// character (`SkinLune_*`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 100)))]
    pub outfits_owned: Vec<Named>,
    /// `Face*` haircuts owned.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 130)))]
    pub haircuts: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 130)))]
    pub haircuts_owned: Vec<Named>,
    /// `*Foot` items: each teaches Monoco a skill.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 44)))]
    pub monoco_feet: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 44)))]
    pub monoco_feet_owned: Vec<Named>,
    /// `GradientUnlock_*` items.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 15)))]
    pub gradient_unlocks: u32,
    /// `GradientUnlock_<Character><1-3>` ids; no public table names them.
    #[cfg_attr(feature = "schemas", schemars(length(max = 15)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^GradientUnlock_[A-Za-z]{1,32}[1-9]$")))
    )]
    pub gradient_unlocks_owned: Vec<String>,
    /// Lost Gestrals found: `FindLostGestral_<n>` objectives completed.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9)))]
    pub lost_gestrals: u32,
    /// `LostGestral` items held; equals `lost_gestrals` in every corpus
    /// save.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9)))]
    pub lost_gestral_items: u32,
    /// `FestivalToken` items.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub festival_tokens: u32,
    /// `Merchant_*` items (one per merchant, count 1 to 4).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub merchant_items: u32,
    /// The `Merchant_*` items: merchant name and place.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub merchant_items_owned: Vec<Named>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MusicRecord {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 33)))]
    pub number: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub name: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Combat {
    /// Distinct encounters started (`EncounteredEnemies`).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 5000)))]
    pub encounters: u32,
    /// Distinct encounters won (`BattledEnemies`).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 5000)))]
    pub encounters_won: u32,
    /// Named boss encounters won.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub bosses_defeated: Vec<Named>,
    /// Named boss encounters started but not won.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub bosses_not_defeated: Vec<Named>,
    /// World enemies with `Alpha` in their id: Chromatic Nevrons.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub chromatic_defeated: u32,
    /// Petank encounters won.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 20)))]
    pub petanks_defeated: u32,
    /// Mimes beaten: world Mimes and the Chroma door Mimes (`_Mime_` ids),
    /// plus the Lumière prologue Mime (objective `DefeatMime`). Guides count
    /// 14 to 17 world Mimes; 40 is a sanity bound.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 40)))]
    pub mimes_defeated: u32,
    /// Gestral Village and dark arena rounds won.
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub arena_wins: Vec<Named>,
    /// Merchant duels won (`Merchant_*` encounters).
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub merchant_duels_won: Vec<Named>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Quests {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 128)))]
    pub completed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 128)))]
    pub in_progress: u32,
    /// Quests in `QuestStatuses` whose status or objectives moved.
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub list: Vec<Quest>,
    /// `Gestralbeach_*` minigames with every objective done (their quest
    /// status stays 0).
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    #[cfg_attr(feature = "schemas", schemars(inner(length(min = 1, max = 256))))]
    pub gestral_beaches_completed: Vec<String>,
    pub gestral_beach: GestralBeach,
}

/// Gestral Beach minigame results. The game keeps no scores or times, only
/// these `Gestralbeach_*` objectives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GestralBeach {
    /// Best Gestral race medal (`BronzeMedal`, `SilverMedal`, `GoldMedal`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^(bronze|silver|gold)$"))
    )]
    pub race_medal: Option<&'static str>,
    /// Hardest beach volley mode beaten (`BeatEasyMode` ... `BeatHardMode`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^(easy|medium|hard)$"))
    )]
    pub volleyball: Option<&'static str>,
    /// `Gestralbeach_ClimbWall` `ReachTheTop`.
    pub climb_wall: bool,
    /// `Gestralbeach_OnlyUp` `ReachTheTop`.
    pub only_up: bool,
    /// `Gestralbeach_Wipeout` `ReachTheFinalGestral`.
    pub wipeout: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Quest {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub id: String,
    /// A short English label; the game has no quest log to take names from.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub name: Option<&'static str>,
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^(not_started|in_progress|completed|status_3|failed)$"))
    )]
    pub status: &'static str,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub objectives_completed: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 64)))]
    pub objectives_total: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Exploration {
    /// `VisitedLevelRowNames`, named by place.
    #[cfg_attr(feature = "schemas", schemars(length(max = 100)))]
    pub visited_levels: Vec<Named>,
    /// Expedition Flags unlocked (`UnlockedSpawnPoints` tags).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 300)))]
    pub flags_unlocked: u32,
    /// Levels with at least one flag.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub flag_levels: u32,
    /// `UnlockedMapSections` entries (world map fog revealed).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 256)))]
    pub map_sections: u32,
    /// `E_ExplorationCapacity` (abilities in levels: `free_aim`, `camp`...).
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(
            pattern = r"^(free_aim|attack_in_world|free_aim_teleport|overlay|game_menu|fast_travel|camp|capacity_\d{1,3})$"
        )))
    )]
    pub capacities: Vec<String>,
    /// `E_WorldMapExplorationCapacity` (Esquie: `mount`, `harden_lands`,
    /// `swim`, `swim_boost`, `fly`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(
            pattern = r"^(mount|harden_lands|swim|swim_boost|fly|ability_\d{1,3})$"
        )))
    )]
    pub esquie_abilities: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub free_aim_damage_level: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Relationship {
    /// `lune`, `maelle`, `monoco`, `sciel`, `esquie`, `noco`, or
    /// `character_<n>` for `E_CharacterList` indexes with no known name.
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^(lune|maelle|monoco|sciel|esquie|noco|character_\d{1,2})$"))
    )]
    pub character: String,
    /// `Relationship_Level`; for Noco, who has no entry there, the quest
    /// level.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 7)))]
    pub level: u32,
    /// Highest `Relationship_LvlN` objective completed in the character's
    /// `Relationship_<Name>` quest.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 7)))]
    pub quest_level: Option<u32>,
}

/// The Endless Tower (`BattleTowerSaveData`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct EndlessTower {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 33)))]
    pub unlocked_battle_index: u32,
    /// Distinct `<stage>_<battle>` fights won.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 33)))]
    pub battles_won: u32,
    /// Wins summed over repeats.
    pub victories: u32,
    /// Highest stage with a win.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 11)))]
    pub highest_stage: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct World {
    /// `InteractedObjects` entries set to true.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub objects_interacted: u32,
    /// `ChestID_*` entries among them.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub chests_opened: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000)))]
    pub tutorials_seen: u32,
    /// `InteractedDialogues` entries.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub dialogues_seen: u32,
    /// Merchants with saved stock (`MerchantStates`).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub merchants_visited: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ContainerEntry {
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 9007199254740991_i64))
    )]
    pub playtime_seconds: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8640000000000000_i64))
    )]
    pub saved_at_local_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 256)))]
    pub last_map: Option<String>,
    pub new_game_plus: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 3)))]
    #[cfg_attr(
        feature = "schemas",
        schemars(inner(regex(pattern = r"^[a-z0-9_]{1,64}$")))
    )]
    pub party: Vec<String>,
    /// Backups the game keeps in `Backup/` for this slot.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 20)))]
    pub backups: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    /// GVAS saves carry no checksum or signature.
    pub has_checksum: bool,
    /// Every property up to the terminator was read.
    pub complete: bool,
    /// Values we could not decode and skipped by size.
    pub unknown_values: u32,
    /// Bytes after the save object.
    pub trailing_bytes: u32,
    /// Main objectives were completed in order (see `Story`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub main_objectives_in_order: Option<bool>,
    /// `BattledEnemies` ids missing from `EncounteredEnemies` (0 in every
    /// corpus save).
    pub won_not_encountered: u32,
    /// The container entry agrees with the slot: same save time, NG+ count,
    /// map and party, play clocks within 5 seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub container_consistent: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    /// Slots in `SavesContainer.sav` with a save.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub slots_in_use: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<Settings>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// Text language (`en`, `pt-BR`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 16)))]
    pub voice_language: Option<String>,
    /// The accessibility option that plays battle QTEs automatically.
    pub automatic_battle_qte: bool,
}
