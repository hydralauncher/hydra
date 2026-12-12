//! Name tables for ids the save stores as UUIDs.
//!
//! Class and subclass UUIDs are the game's `ClassDescriptions.lsx` ids, as
//! listed by BG3-Community-Library-Team/BG3-Community-Library
//! (`IdDictionary/StaticData/ClassDescriptions.lua`, MIT) and
//! DanFinchUK/bg3-savefile-parser (`gamedata.py`, no license, facts only).
//! The twelve Patch 8 subclasses come from the vanilla entries a mod
//! overrides in HaVeNII7/Home-Brew---Comprehensive-Reworks (no license, facts
//! only); five of them match Yoonmoonsik/bg3dnd as well, and three were
//! checked against the class names `SaveInfo.json` shows. Feat UUIDs come
//! from the DanFinch table. Race, deity, ruleset and ruleset modifier ids are
//! the game's `Shared` data files as published in Interzoneism/qdnd
//! (`BG3_Data/Shared`, no license, facts only). Background, origin and
//! action resource sources are noted at each table. Ids missing here stay
//! raw.

use super::document::{Act, Skill};

/// `(uuid, class or subclass id, parent class id)`; base classes have no parent.
pub const CLASSES: &[(&str, &str, Option<&str>)] = &[
    ("d8cadb42-0ff9-4049-afaf-e5d78d06a399", "Barbarian", None),
    (
        "32eee7d8-1b2f-4de5-b9ee-78fbd286c6ef",
        "BerserkerPath",
        Some("Barbarian"),
    ),
    (
        "2e585948-d775-451d-b58b-15b75321d11e",
        "TotemWarriorPath",
        Some("Barbarian"),
    ),
    (
        "d6bf00fc-3518-4d63-ba8b-03532c1abc4d",
        "WildMagicPath",
        Some("Barbarian"),
    ),
    ("92cd50b6-eb1b-4824-8adb-853e90c34c90", "Bard", None),
    (
        "d21368ac-c776-465c-9dcf-6123dd52734f",
        "LoreCollege",
        Some("Bard"),
    ),
    (
        "2b46330d-0ada-4eb5-a131-3d250a41ca6a",
        "ValorCollege",
        Some("Bard"),
    ),
    (
        "c4bd5252-d68a-4330-9431-5e8ab24c5f29",
        "SwordsCollege",
        Some("Bard"),
    ),
    ("114e7aee-d1d4-4371-8d90-8a2080592faf", "Cleric", None),
    (
        "4b5da2f5-b999-4623-8bff-a63df5560fb3",
        "LifeDomain",
        Some("Cleric"),
    ),
    (
        "c54d7591-b305-4f22-b2a7-1bf5c4a3470a",
        "LightDomain",
        Some("Cleric"),
    ),
    (
        "f013d01b-3310-43f7-81bf-a51130442b5e",
        "TrickeryDomain",
        Some("Cleric"),
    ),
    (
        "ebe18794-b5e1-41c4-befa-4b9d6922b0ec",
        "KnowledgeDomain",
        Some("Cleric"),
    ),
    (
        "6dec76d0-df22-411c-8a78-3d6fb843ae50",
        "NatureDomain",
        Some("Cleric"),
    ),
    (
        "89bacf1b-8f15-4972-ada7-bf59c7c78441",
        "TempestDomain",
        Some("Cleric"),
    ),
    (
        "b9ccf90e-b35b-4b73-b896-8ed2d32ae8c6",
        "WarDomain",
        Some("Cleric"),
    ),
    ("457d0a6e-9da8-4f95-a225-18382f0e94b5", "Druid", None),
    (
        "7458da78-34b7-4150-a42f-37197ab04510",
        "CircleOfTheLand",
        Some("Druid"),
    ),
    (
        "3eab0689-e51b-4634-a690-0375d3cb2716",
        "CircleOfTheMoon",
        Some("Druid"),
    ),
    (
        "4b61af6c-4a44-436e-aa0a-0d11a2d6b8ee",
        "CircleOfTheSpores",
        Some("Druid"),
    ),
    ("721dfac3-92d4-41f5-b773-b7072a86232f", "Fighter", None),
    (
        "e668c6f1-5149-4b10-ab7e-3637ed444066",
        "BattleMaster",
        Some("Fighter"),
    ),
    (
        "0a01dc6b-ab1a-4c0e-8a5e-4787fe1f2caf",
        "Champion",
        Some("Fighter"),
    ),
    (
        "b722614a-303f-411a-bb19-a1882ad1f4cc",
        "EldritchKnight",
        Some("Fighter"),
    ),
    ("c4598bdb-fc07-40dd-a62c-90cc138bd76f", "Monk", None),
    (
        "22894c32-54cf-49ea-b366-44bfcf01bb2a",
        "FourElements",
        Some("Monk"),
    ),
    (
        "2a5e3097-384c-4d29-8d6e-054fdfd26b80",
        "OpenHand",
        Some("Monk"),
    ),
    (
        "bf46d73f-d406-4cb8-9a1d-e6e758ca02c7",
        "Shadow",
        Some("Monk"),
    ),
    ("ff4d9497-023c-434a-bd14-82fc367e991c", "Paladin", None),
    (
        "b36d247e-d39f-4ae9-9476-3ec315c55789",
        "Ancients",
        Some("Paladin"),
    ),
    (
        "1c761ad0-6f5f-409e-ac1d-ddf6f85c1fc4",
        "Devotion",
        Some("Paladin"),
    ),
    (
        "3cc3d397-c47d-4966-87ae-88827f73f645",
        "Vengeance",
        Some("Paladin"),
    ),
    (
        "6fb3831e-45d8-4b30-9714-6fe73988921b",
        "Oathbreaker",
        Some("Paladin"),
    ),
    ("36be18ba-23db-4dff-bfa6-ae105ce43144", "Ranger", None),
    (
        "6fd9547d-cc28-400e-bfa9-3a85baa70f24",
        "BeastMaster",
        Some("Ranger"),
    ),
    (
        "d5f10e55-84e3-409b-aa64-2098c9550319",
        "GloomStalker",
        Some("Ranger"),
    ),
    (
        "0aa1cff9-c45f-4d00-a95b-99a7aa96dd06",
        "Hunter",
        Some("Ranger"),
    ),
    ("e8b1eab0-ef11-40a2-8a0b-cee8d062bf2a", "Rogue", None),
    (
        "ede4778e-7602-440f-9075-b4bc8dc31cea",
        "ArcaneTrickster",
        Some("Rogue"),
    ),
    (
        "b53a8061-f31d-4985-adfe-d4d691a918d9",
        "Assassin",
        Some("Rogue"),
    ),
    (
        "32c7b8df-a6ec-4848-a9db-c0dce781beb9",
        "Thief",
        Some("Rogue"),
    ),
    ("784001e2-c96d-4153-beb6-2adbef5abc92", "Sorcerer", None),
    (
        "36286b0a-26f9-4b4e-9311-fd1404301d20",
        "DraconicBloodline",
        Some("Sorcerer"),
    ),
    (
        "d379fdae-b401-4731-8d50-277c73919ae3",
        "StormSorcery",
        Some("Sorcerer"),
    ),
    (
        "14374d37-a70e-41a8-9dc5-85a23f8b5dd2",
        "WildMagic",
        Some("Sorcerer"),
    ),
    ("b4225a4b-4bbe-4d97-9e3c-4719dbd1487c", "Warlock", None),
    (
        "733ddf8c-9ec4-4c5a-85e3-c70fd3df3c24",
        "Archfey",
        Some("Warlock"),
    ),
    (
        "8866db28-7dda-4fd6-93ed-20eca16314f0",
        "Fiend",
        Some("Warlock"),
    ),
    (
        "e1e4a21f-9405-46ec-81a0-ccc8d58d9736",
        "GreatOldOne",
        Some("Warlock"),
    ),
    ("a865965f-501b-46e9-9eaa-7748e8c04d09", "Wizard", None),
    (
        "e6a0eb75-7a01-4f40-8563-24ba2615e99b",
        "AbjurationSchool",
        Some("Wizard"),
    ),
    (
        "7a3feb8d-dda7-46ec-9029-1f302f537432",
        "ConjurationSchool",
        Some("Wizard"),
    ),
    (
        "7577b0e1-a517-4f82-8f72-05a227dc5e88",
        "DivinationSchool",
        Some("Wizard"),
    ),
    (
        "46d31950-6917-444e-ac87-706702825215",
        "EnchantmentSchool",
        Some("Wizard"),
    ),
    (
        "c059dca1-c17d-4dce-8260-83ede5070eac",
        "EvocationSchool",
        Some("Wizard"),
    ),
    (
        "436c9e1a-3a39-48dd-b753-7cee1bd19c00",
        "IllusionSchool",
        Some("Wizard"),
    ),
    (
        "fbb8347b-20e3-4846-ba91-0552cd12fc5f",
        "NecromancySchool",
        Some("Wizard"),
    ),
    (
        "a12f2924-30b4-4185-9db9-2c5b383ff449",
        "TransmutationSchool",
        Some("Wizard"),
    ),
    // Patch 8 subclasses.
    (
        "07234f31-c239-4a57-aeb4-868f3e1a318e",
        "GiantPath",
        Some("Barbarian"),
    ),
    (
        "a06241d2-c432-472c-8c7d-84228d530cfa",
        "GlamourCollege",
        Some("Bard"),
    ),
    (
        "b927a22a-d64b-48d6-bc7c-38c5f7f6a061",
        "DeathDomain",
        Some("Cleric"),
    ),
    (
        "fe416267-36f0-4346-90fc-4aeb7f25ec07",
        "CircleOfStars",
        Some("Druid"),
    ),
    (
        "1be5aa5a-e221-4f0e-a1bf-be25f5d23224",
        "ArcaneArcher",
        Some("Fighter"),
    ),
    (
        "d8d9e1e3-cbd6-4240-ab1e-bd3626cb5532",
        "DrunkenMaster",
        Some("Monk"),
    ),
    (
        "eaad98ec-026b-429e-aa24-8274dfd1ecb7",
        "Crown",
        Some("Paladin"),
    ),
    (
        "29dc22b5-5e22-46d8-99f9-02e348f0b0b2",
        "Swarmkeeper",
        Some("Ranger"),
    ),
    (
        "f87d7b0e-bc56-4f22-b347-9ef63bfa5220",
        "Swashbuckler",
        Some("Rogue"),
    ),
    (
        "b443a7fa-b36a-4cbc-9e4b-f3167de34d1b",
        "ShadowMagic",
        Some("Sorcerer"),
    ),
    (
        "8fb57960-eb92-48f5-b99d-ab36519e4d4f",
        "Hexblade",
        Some("Warlock"),
    ),
    (
        "8047cf29-2c79-4f12-a4bf-d965a023be63",
        "BladesingingSchool",
        Some("Wizard"),
    ),
];

pub const FEATS: &[(&str, &str)] = &[
    ("d215b9ad-9753-4d74-8ff9-24bf1dce53d6", "AbilityImprovement"),
    ("cdcbc538-883b-401c-a8ed-1373fb6d1720", "Actor"),
    ("f57bd72c-be64-4855-9e3a-bb7d7665e656", "Alert"),
    ("d674aa33-8633-4b67-8623-b6788f0d5fc4", "Athlete"),
    ("eab25714-15d6-4e26-b809-3fad832d0484", "Charger"),
    ("94a78b4c-a8f2-404f-8cdc-2d454c13cb97", "CrossbowExpert"),
    ("661eee63-ff91-4f29-9f21-3a974c9d6fe5", "DefensiveDuelist"),
    ("f692f7b5-ffd5-4942-91a1-a71ebb2f5e7c", "DualWielder"),
    ("71b65667-0eac-4e62-b878-fa862e88ebbf", "DungeonDelver"),
    ("56c3c247-35cf-4ffd-86dd-7d249cc1808f", "Durable"),
    ("cec2d95b-451c-40f8-8e17-9e547d363e8e", "ElementalAdept"),
    ("c09815f7-282b-4ccf-bd89-a51caa1b550f", "GreatWeaponMaster"),
    ("7bc235ac-7eeb-49d3-8249-c3313d87af75", "HeavilyArmoured"),
    ("0de08fff-ab18-442f-a0b1-f53e7be04c03", "HeavyArmourMaster"),
    ("b441c722-e4d4-4702-861a-039bfd77c124", "LightlyArmoured"),
    ("d84c7f36-8c5b-4b17-b95a-e1da725f9004", "Lucky"),
    ("a533fde7-ee0a-46ce-92e2-9763201a54d2", "MageSlayer"),
    ("4f744a6e-8589-4a46-89ab-a95415a73245", "MagicInitiateBard"),
    (
        "28e5fed3-bd41-4b74-ab48-b8e824ad3443",
        "MagicInitiateCleric",
    ),
    ("1e1a9a4d-38f4-4a05-b080-d32c2b872250", "MagicInitiateDruid"),
    (
        "93d41226-d7af-495c-b023-08a6af077962",
        "MagicInitiateSorcerer",
    ),
    (
        "1e0ac3c4-5bb5-42d7-941c-9de58d919732",
        "MagicInitiateWarlock",
    ),
    (
        "26c6990b-d9f0-41a2-8108-209789fafc18",
        "MagicInitiateWizard",
    ),
    ("455fc2d5-1c77-40e7-a010-0b51044ae74b", "MartialAdept"),
    ("17ac3605-9a8a-41f3-9504-ffc17fffa03e", "MediumArmourMaster"),
    ("0a3b07bf-a806-4c77-9c8f-6e7c0965f9dd", "Mobile"),
    ("681d5307-f0ed-4c94-8cf0-db0c51116f56", "ModeratelyArmoured"),
    ("60dfd716-3ba8-4611-90ee-018b59775b1d", "Performer"),
    ("fdf0be80-cc1e-4501-bd2e-7a1ea737362c", "PolearmMaster"),
    ("b13c4744-1d45-42da-b92c-e09f598ab1c3", "Resilient"),
    ("f3370916-6b35-4c5b-af36-19ca888cb43e", "RitualCaster"),
    ("e061a323-3430-4cff-88d3-5eae7a1779a4", "SavageAttacker"),
    ("816b1554-9384-49e9-aaa0-05dd622e60f7", "Sentinel"),
    ("010f717e-c6e2-45cf-bbf9-298a72db4cad", "Sharpshooter"),
    ("3fe71254-d1b2-44c7-886c-927552fe5f2e", "ShieldMaster"),
    ("019564a0-f136-4139-94ea-040f94bbaf19", "Skilled"),
    ("c02f22c9-9a06-4001-b917-4d5cf09be399", "SpellSniper"),
    ("be0889d2-f9aa-472d-b942-592bff0f1ef3", "TavernBrawler"),
    ("e8d1e7f6-d841-48ff-a83c-f1aaa16597ff", "Tough"),
    ("ed4e367d-d136-4285-abac-077147e84cf2", "WarCaster"),
    ("b153e75c-27a2-4412-95cd-60b477121679", "WeaponMaster"),
];

/// Race and subrace ids (`Races.lsx`).
pub const RACES: &[(&str, &str)] = &[
    ("4bd6dcba-b21c-4d83-90fe-21bf84ecd50b", "Aberration"),
    ("84ddccc7-653e-4236-84c4-ca2f5aac719a", "AdamantineGolem"),
    ("5577163c-d258-4e12-ab0e-f2e32f0437ae", "AnimatedArmor"),
    ("318e4b03-b7b6-4851-a36d-56fb08f146aa", "Automaton"),
    ("582707ec-f902-4888-8601-06bb5a01c557", "Azer"),
    ("b4edc21c-93cd-471e-8cdb-33fa95e6257d", "Badger"),
    ("cc00854c-e17b-4b54-866e-62e23f27e8e5", "Bear"),
    ("27a5799e-1f5c-4c2c-9adf-fe1c0276a64e", "Beast"),
    ("5c0db546-e63b-4f80-be9e-ac00097f360d", "Beholder"),
    ("c55c2eb7-81bb-46e1-89d7-9edf7b3788b7", "Bird"),
    ("d7ef9866-7b0c-4a7c-b60a-d7b7273f3f21", "Boar"),
    ("241b8b4d-763f-48e6-b1f8-a261ec0ef36b", "Bugbear"),
    ("95bd2d11-37c8-4cbc-b066-1dec40264b95", "Bulette"),
    ("b278457e-a3ee-45b1-8ff4-620b868c9193", "Cambion"),
    ("a71d0a73-074d-4859-8b9e-f81c0d90060c", "Celestial"),
    ("959e884c-d96c-4f09-91ea-e94a5835bf71", "Construct"),
    ("593235de-6e72-4f86-842e-6fd33109ce1e", "Crab"),
    ("7f8790f2-12be-49db-a6e3-ffac5d4b220e", "Critter"),
    ("41b32332-c437-4a45-8e5d-6894fba06791", "Demon"),
    ("490ed21e-07b7-4692-9765-fc526f89c2d6", "Devil"),
    ("eed2c9e5-d1b4-4010-99c4-0e96939867a0", "Dragon"),
    ("4f5d1434-5175-4fa9-b7dc-ab24fba37929", "Drow"),
    ("c5f8ebdd-f4a5-4d2d-9eab-4a8d1b1dd724", "Drow_LolthSworn"),
    ("4d30b4f9-7bb2-4fc2-a7bc-080f116e325a", "Drow_Seldarine"),
    ("fe584d14-71ea-4bee-8ba0-99f780d4c957", "Duergar"),
    ("0ab2874d-cfdc-405e-8a97-d37bfbb23c52", "Dwarf"),
    ("78f5e3e8-a9f8-4249-8007-84dc922640b2", "Dwarf_GoldHill"),
    (
        "6e455d3b-293a-420b-baae-74260ed9aebf",
        "Dwarf_ShieldMountain",
    ),
    ("0fcfa622-a3c9-4a03-aab4-2a74904b62eb", "EMPTY"),
    ("24dfab7b-7d7e-4df9-aa23-7212b4ef8980", "Elemental"),
    ("7184530f-5384-4da4-9097-9e98403f8249", "Elemental_Lava"),
    ("3b637556-32cd-4831-ac89-acf726df55c5", "Elemental_Mud"),
    ("6c038dcb-7eb5-431d-84f8-cecfaf1c0c5a", "Elf"),
    ("4fda6bce-0b91-4427-901f-690c2d091c47", "Elf_HighElf"),
    ("a459ba68-a9ec-4c8e-b127-602615f5b4c0", "Elf_WoodElf"),
    ("3acbe536-b157-471a-9919-611576da8ff6", "Ettercap"),
    ("632746dc-dcab-4b16-9e7e-029a04aafb59", "Fey"),
    ("99c33978-f236-4f5b-a8d8-59aeeaf6140f", "Fiend"),
    ("bdd8f564-cbfd-4ca0-a92f-1dbc5545549d", "Frog"),
    ("177b5c65-3f54-48a0-9e3b-edd74c0685a7", "Giant"),
    ("bdf9b779-002c-4077-b377-8ea7c1faa795", "Githyanki"),
    ("2a873c76-fb44-404a-982e-5b9c57256b4f", "Gnoll"),
    ("4f2fd01e-fa57-4c3f-81e2-408d6fd4fdd0", "Gnoll Flind"),
    ("f1b3f884-4029-4f0f-b158-1f9fe0ae5a0d", "Gnome"),
    ("3560f4a2-c0b8-4f8b-baf8-6b6eaef0c160", "Gnome_Deep"),
    ("0c6f801e-74fc-492a-ab25-3ca9604156b4", "Gnome_Forest"),
    ("2cf6c770-24ab-4608-9617-d1e46c11ab55", "Gnome_Rock"),
    ("54fb4eb9-2cb9-4925-a94f-c16d15e20999", "Goblin"),
    ("e2798930-512f-4205-b87a-05b39b569752", "Hag"),
    ("45f4ac10-3c89-4fb2-b37d-f973bb9110c0", "HalfElf"),
    ("e966f47f-998a-41df-ad86-d83b44299efb", "HalfElf_Drow"),
    ("30fafb0b-7c8b-4917-bd2a-536233b35d3c", "HalfElf_High"),
    ("76057327-da03-4398-aaf0-c59345ef3a8b", "HalfElf_Wood"),
    ("78cd3bcc-1c43-4a2a-aa80-c34322c16a04", "Halfling"),
    ("a8828cb9-589d-489e-8373-6495eb31ffc1", "Halfling_Lightfoot"),
    (
        "24e075cc-b21e-4639-ac60-fc513083b0e7",
        "Halfling_Strongheart",
    ),
    ("34afb07e-44d1-4d00-b2eb-aff508a87718", "Harpy"),
    ("94343b04-974d-44bd-bdd5-34de45d1d058", "Hellsboar"),
    ("a234ff21-6324-4ce2-977a-ae921475c046", "Hobgoblin"),
    ("e154d373-8317-47af-b88f-0fb444677fc9", "Hook Horror"),
    ("0eb594cb-8820-4be6-a58d-8be7a1a98fba", "Human"),
    ("899d275e-9893-490a-9cd5-be856794929f", "Humanoid"),
    ("3c7d3cf6-1a23-49ad-9fd0-cd00b1df5276", "Hyena"),
    ("7efb6df1-4f74-4d83-aeba-031b52d003a1", "Imp"),
    ("ef9802b4-e872-4dec-bdb2-1cc0038b6856", "Kuotoa"),
    ("8317a985-dcd7-4758-b11d-a6b39b170b03", "MagicalSpecter"),
    ("7cfa46e7-b17e-4d08-b8d1-f10e89c06bda", "Mephit"),
    ("0fff84f9-f614-49a1-81d6-2c9e82eb241e", "Merregon"),
    ("d4361929-70b8-4610-8073-2c827bf6d2fc", "Mindflayer"),
    ("31e1a2fe-0322-4540-95c3-9a28ad7fb202", "Monstrosity"),
    ("509af6eb-26a7-4c85-bd5f-410e6af8d6fb", "Myconid"),
    ("40af3916-df35-4e6e-aa8b-276cfc2c4f6f", "Ogre"),
    ("889ca85e-9263-4086-aeab-352dd1eed3a0", "Ooze"),
    ("b7a80e95-eb5a-4602-b235-8ae612ffe09d", "PhaseSpider"),
    ("eb48ad96-0676-439d-ab44-83a2495550f8", "Plant"),
    ("80d7f493-0adb-43e7-a4ad-59095b5d80df", "Rat"),
    ("4973e85f-f3c7-442f-9673-f876b2db54bb", "Raven"),
    ("b0957b33-4a99-48d9-9f2e-36b029c91a30", "Redcap"),
    ("9a2fa9f4-f39f-42f4-b747-82a56a5bd815", "ScryingEye"),
    ("ad533889-a032-41f2-b90c-592575b4e21c", "Skeleton"),
    ("b5e411bd-a0ed-45ca-a679-b4b3ba571f3e", "Spider"),
    ("b6dccbed-30f3-424b-a181-c4540cf38197", "Tiefling"),
    ("3f30547c-248c-4781-b0e3-6ef2ab99426b", "Tiefling_Asmodeus"),
    (
        "b03bdf0f-876d-4567-a0a3-28627319c919",
        "Tiefling_Mephistopeles",
    ),
    ("88d0d219-9dcb-462b-aab6-ccf31eeee2e3", "Tiefling_Zariel"),
    ("02e5c59e-80e7-4176-a289-1d08699583f5", "Undead"),
    (
        "f4792c5f-8740-4f22-b77d-5df1e5753c46",
        "UndeadHighElfHidden",
    ),
    (
        "6cd07c7c-cf18-4c82-87ee-113d40601edd",
        "UndeadHighElfRevealed",
    ),
    ("faaaf3f6-4f9e-4042-92bf-a0645dcac232", "Werewolf"),
    ("63d47507-0398-4ef2-a217-66098b633e72", "Wolf"),
    ("56b3ae88-2b72-4838-9f3b-00929aeae6e1", "Zombie"),
];

/// Deity ids (`Gods.lsx`).
pub const DEITIES: &[(&str, &str)] = &[
    ("7f990c80-7c33-4e29-a73c-0317f46e9dc6", "Selune"),
    ("2eb3557f-7ada-41d6-a892-e02def72ef77", "Shar"),
    ("614180f6-1887-4a54-920b-b0428ebca99e", "Tempus"),
    ("e32d20f7-a46f-40f1-ae4a-c47b45d6d348", "Tyr"),
    ("a6b25ccc-4df9-4a28-a599-7f409d9fbc4f", "Helm"),
    ("ac739c37-99c5-4e8f-9658-de6bd84ba969", "Ilmater"),
    ("3e1c9bfc-f15c-46c1-8c2d-725da5e4d896", "Mystra"),
    ("182b6754-ca35-436a-a17a-8d30fe8e8179", "Oghma"),
    ("4dded16c-9936-4c54-9454-957d4ba9583a", "Kelemvor"),
    ("468fbf60-95c5-4b75-a315-dd4064ee39d8", "Moradin"),
    ("c3fdb44c-1743-458d-a688-15a25fda4c06", "Corellon_Larethian"),
    ("f48231ce-96d1-4ff6-b974-d3bead8302c5", "Garl_Glittergold"),
    ("4bf364ec-f3ac-4ec1-9269-40a7f2a39a63", "Yondalla"),
    ("751cddf4-4aa1-40d8-9c49-b8cd8e48b52d", "Lolth"),
    ("eba713d1-bfa3-4117-8680-6d07ce1f29f0", "Laduguer"),
    ("5d733ec3-ad9a-4d26-bc9c-46a597b109b3", "Vlaakith"),
    ("f7c7d010-40c4-4f32-baa0-433f8b0eb6e1", "Eilistraee"),
    ("a3f608b1-2190-4761-8844-e5a398b37384", "Lathander"),
    ("acb14573-c20c-41d7-9d63-007f0afe582b", "Talos"),
    ("24fe5266-6ec9-4864-83ab-de2d374638e3", "Tymora"),
    ("8985ae89-0e72-4ebb-b4f6-14e4ecdd2c74", "Mielikki"),
];

/// Difficulty rulesets (`Rulesets.lsx`).
pub const RULESETS: &[(&str, &str)] = &[
    ("993bc2a5-ab96-4cfe-a240-4e991696af6c", "DIFFICULTY_EASY"),
    ("d6522dc4-1d76-462e-9959-e8a0fd76f4ed", "DIFFICULTY_MEDIUM"),
    ("3f777143-d1de-4035-b9e5-23763148b1fd", "DIFFICULTY_HARD"),
    ("3f1cb183-ef6e-4db6-b2ed-a703cb217264", "RULESET_LARIAN"),
    ("0dd7345a-c938-4a96-a40d-6092444fbf41", "RULESET_TEST"),
    (
        "23ef3d80-8ef3-4d6d-a777-45c6df2cad98",
        "RULESET_TEST_SCROLL_RESTRICTED",
    ),
    ("5d595a7a-6182-4559-b404-ed7cc7ad8ada", "RULESET_HONOUR"),
];

/// Custom difficulty modifiers (`RulesetModifiers.lsx`).
pub const RULESET_MODIFIERS: &[(&str, &str)] = &[
    ("338450d9-d77d-4950-9e1e-0e7f12210bb3", "IRONMAN_MODE"),
    ("968ce114-d656-407c-88c2-0c071fe2181b", "AI_LETHALITY"),
    (
        "7d788f28-1df5-474b-b106-4f8d0b6de928",
        "CHARACTER_STATS_DIFFICULTY",
    ),
    ("4a8d7b18-b6ed-42f0-b542-c06ec11ceaea", "NPC_LOADOUT"),
    (
        "cac2d8bd-c197-4a84-9df1-f86f54ad4521",
        "SCRIPTED_COMBAT_MECHANICS",
    ),
    ("226a83ca-abc9-4e98-90a2-4219471a5b15", "PROFICIENCY_BONUS"),
    (
        "ebb6a5ea-07d4-4176-b787-bbdab2758527",
        "NPC_CAN_CRITICAL_HIT",
    ),
    (
        "8a26f431-6f20-4f62-9733-160c77fe4879",
        "NO_DEATH_SAVING_THROWS",
    ),
    (
        "b2bf9487-6d94-4292-803f-1c2bdf0975c6",
        "NO_FREE_FIRST_STRIKE",
    ),
    (
        "f6fa6955-80a8-4b26-b8f4-1e39ff4cd9ed",
        "CAMP_COST_MULTIPLIER",
    ),
    (
        "1d9a608a-3885-4d48-8816-458e40d1136e",
        "SHORT_REST_FULLY_HEALS",
    ),
    (
        "f52ca62e-e7ee-435a-853f-454b2303c278",
        "TRADE_PRICE_MODIFIER",
    ),
    ("6b8b28a3-52cf-41e5-817e-0d3226135a7d", "MULTICLASSING"),
    (
        "89ef6d11-70f4-4215-bfd4-b4c9590819c2",
        "REACTION_ALWAYS_ASK",
    ),
    ("9b349f94-e520-4c49-83e1-c0a8e0543710", "HIDE_NPC_HP"),
    (
        "19e33ff1-76fc-4447-a5ff-09a001e9544f",
        "HIDE_FAILED_PERCEPTION_ROLLS",
    ),
    (
        "38fc0d10-ee64-40d6-b1d9-35f8de95b972",
        "DIALOGUE_PASSIVE_ROLL_HIDE",
    ),
    (
        "1e5d2feb-3c81-4c0e-86d8-37337603234a",
        "DIALOGUE_DC_PREVIEW",
    ),
    ("743a3998-636a-4b39-951b-f742a56b07fc", "DIALOGUE_DC_HIDE"),
    ("c8234320-35f5-44ff-85a2-4e4366de02f2", "STABLE_RANDOMNESS"),
    ("db885144-a364-4e40-bae0-778608a5d689", "CAMP_COST_GROWTH"),
    ("0bf382a5-e32a-4310-807c-6de89de471b2", "HARD_MODE"),
    ("1e8586e0-b957-4cf1-a0d4-aaf99f60d954", "STORY_MODE"),
    (
        "33bd456b-e716-4ff7-aca7-04b61aaf5d9a",
        "SCROLL_CLASS_RESTRICTION",
    ),
    ("fccef0aa-8e28-4b7b-b661-c33094c5f3f7", "LOOT_BALANCING"),
    ("ef0506df-da9f-40e2-903a-1349523c1ae4", "HONOUR_STATS"),
];

/// Background ids (`Backgrounds.lsx`, named by their `Background_*`
/// passive) and the two skills each grants (bg3.wiki "Backgrounds"). Haunted
/// One is the Dark Urge's background (`Origins.lsx`).
pub const BACKGROUNDS: &[(&str, &str, [Skill; 2])] = &[
    (
        "633aa4be-365f-4358-ba56-e2b85f9a88ec",
        "Acolyte",
        [Skill::Insight, Skill::Religion],
    ),
    (
        "76925f0b-3ec8-4f42-86a9-cd4f745af2ac",
        "Charlatan",
        [Skill::Deception, Skill::SleightOfHand],
    ),
    (
        "e8c84134-5e91-4ecc-881a-efc47680129b",
        "Criminal",
        [Skill::Deception, Skill::Stealth],
    ),
    (
        "229775c9-3044-4779-a3bb-532c39238e03",
        "Entertainer",
        [Skill::Acrobatics, Skill::Performance],
    ),
    (
        "efcb0b57-5d5a-4a54-a7b3-a618829fe379",
        "FolkHero",
        [Skill::AnimalHandling, Skill::Survival],
    ),
    (
        "e9aeac40-6c4e-4d81-9a24-e9eeb6208e85",
        "GuildArtisan",
        [Skill::Insight, Skill::Persuasion],
    ),
    (
        "7e820dee-a8fc-43b2-8661-2b404454bade",
        "Noble",
        [Skill::History, Skill::Persuasion],
    ),
    (
        "5b1e726f-52bf-4e93-a798-9f93c067ee7f",
        "Outlander",
        [Skill::Athletics, Skill::Survival],
    ),
    (
        "8807a6c6-d8cf-494b-aec2-cc01d7517a56",
        "Sage",
        [Skill::Arcana, Skill::History],
    ),
    (
        "1252a86e-9baa-4ccb-b8ce-2378ae006f0b",
        "Soldier",
        [Skill::Athletics, Skill::Intimidation],
    ),
    (
        "ac38525a-222b-4280-9c8e-60d5533b675c",
        "Urchin",
        [Skill::SleightOfHand, Skill::Stealth],
    ),
    (
        "20d865ea-03bd-47bf-97d3-777e1b36b073",
        "HauntedOne",
        [Skill::Medicine, Skill::Intimidation],
    ),
];

/// Origin ids (`Origins.lsx`): the six launch companions from
/// justin-elliott/bg3 (MIT), the later ones and the Dark Urge from
/// akintos/bg3-data (no license, facts only), `Generic` from the Shared data.
pub const ORIGINS: &[(&str, &str)] = &[
    ("a4b56492-d5ac-4a84-8e45-5437cd9da7f3", "Generic"),
    ("3780c689-d903-41c2-bf64-1e6ec6a8e1e5", "Astarion"),
    ("35c3caad-5543-4593-be75-e7deba30f062", "Gale"),
    ("b8b4a974-b045-45f6-9516-b457b8773abd", "Karlach"),
    ("fb3bc4c3-49eb-4944-b714-d0cb357bb635", "Laezel"),
    ("2bb39cf2-4649-4238-8d0c-44f62b5a3dfd", "Shadowheart"),
    ("efc9d114-0296-4a30-b701-365fc07d44fb", "Wyll"),
    ("5af0f42c-9b32-4c3c-b108-46c44196081b", "DarkUrge"),
    ("c1f137c7-a17c-47b0-826a-12e44a8ec45c", "Jaheira"),
    ("eae09670-869d-4b70-b605-33af4ee80b34", "Minthara"),
    ("e1b629bc-7340-4fe6-81a4-834a838ff5c5", "Minsc"),
    ("a36281c5-adcd-4d6e-8e5a-b5650b8f17eb", "Halsin"),
    ("38357c93-b437-4f03-88d0-a67bd4c0e3e9", "Alfira"),
];

/// Action resource ids (`ActionResourceDefinitions.lsx`) from
/// BG3-Community-Library `IdDictionary/StaticData/ActionResources.lua` (MIT).
pub const ACTION_RESOURCES: &[(&str, &str)] = &[
    ("734cbcfb-8922-4b6d-8330-b2a7e4c14b6a", "ActionPoint"),
    ("420c8df5-45c2-4253-93c2-7ec44e127930", "BonusActionPoint"),
    (
        "45ff0f48-b210-4024-972f-b64a44dc6985",
        "ReactionActionPoint",
    ),
    ("d6b2369d-84f0-4ca4-a3a7-62d2d192a185", "Movement"),
    ("d136c5d9-0ff0-43da-acce-a74a07f8d6bf", "SpellSlot"),
    ("6740f9f4-125d-4321-89e0-771fccd64622", "Rage"),
    ("46bbeb43-9973-40fb-a11f-e386bc425a8e", "BardicInspiration"),
    ("028304ef-e4b7-4dfb-a7ec-cd87865cdb16", "ChannelDivinity"),
    ("f82e9e53-1391-4555-95b3-ad52c3b8e259", "SuperiorityDie"),
    ("46d3d228-04e0-4a43-9a2e-78137e858c14", "KiPoint"),
    ("46886ba5-6505-4875-a747-ac14118e1e08", "SorceryPoint"),
    ("a9c98304-08e7-44b5-aaf9-da2ef5a50672", "InspirationPoint"),
    ("e9127b70-22b7-42a1-b172-d02f828f260a", "WarlockSpellSlot"),
    (
        "e92b57fe-78c0-4eb1-a92f-833aa2c20df2",
        "EyeStalkActionPoint",
    ),
    ("d59999b2-3e77-42f6-96e8-b021a17a9e1c", "HitDice"),
    ("5a7331f8-e08f-4810-84f7-6d4d7bd1516e", "ExtraActionPoint"),
    ("a24ca5e2-01e1-48fd-a4c8-79b8817f0a18", "ShortRestPoint"),
    (
        "74737a08-7a77-457b-9740-ae363be2b80f",
        "ArcaneRecoveryPoint",
    ),
    (
        "d1abb9dc-817c-4a4c-8044-d86c6670b937",
        "NaturalRecoveryPoint",
    ),
    ("68542019-178b-4f43-b9d3-51ab8e7b286b", "WildShape"),
    ("ae36a457-2903-4142-a266-c9c71e096e1d", "RitualPoint"),
    ("efd09352-551d-4f4f-9382-2e510a0f6dba", "WeaponActionPoint"),
    ("733e3365-082c-4a0a-8df9-98273c23186e", "TidesOfChaos"),
    ("c2d059f8-7369-4701-9a4c-f85c55d04db3", "LayOnHandsCharge"),
    ("c0503ecf-c3cd-4719-9cfd-05460a1db95a", "ChannelOath"),
    (
        "b399bf6b-0294-4a92-b81c-7a711da2a315",
        "Interrupt_HellishRebukeTiefling_Charge",
    ),
    (
        "ed49e9a0-8730-4df2-b113-cda9dca68fe3",
        "Interrupt_HellishRebukeWarlockMI_Charge",
    ),
    ("1531b6ec-4ba8-4b0d-8411-422d8f51855f", "SneakAttack_Charge"),
    ("77fcde9b-9cda-4fbc-8806-393e26b2f3e1", "ShadowSpellSlot"),
    ("5b85d943-5735-4469-bcce-401526ca1fe2", "AstralPlanePoint"),
    ("8b047f9c-ed68-4e00-87e0-c7eded6dcf09", "TadpolePowerPoint"),
    (
        "281f289d-3c0b-433a-a7ed-0505be88ec9e",
        "FungalInfestationCharge",
    ),
    (
        "30cca4c5-a808-4c96-bd1c-f57bbb92dc1d",
        "WarPriestActionPoint",
    ),
    ("754141b8-98d5-4345-8031-eaa5a0df214d", "LuckPoint"),
    (
        "621126c6-a9f7-422c-9a0c-822503719ce4",
        "Interrupt_LuckOfTheFarRealms_Charge",
    ),
    (
        "2b8021f4-99ac-42d4-87ce-96a7c5505aee",
        "DeflectMissiles_Charge",
    ),
    (
        "732e23a8-bb1d-4bec-a4df-1dd0e03b56c4",
        "LegendaryResistanceCharge",
    ),
    (
        "d1b02f9c-9d6e-4eac-905d-ccd9e7876c7c",
        "Interrupt_TAD_PsionicDominance_Charge",
    ),
    (
        "af221a83-7ac8-4ee2-8cbe-2ff437711205",
        "Interrupt_EntropicWard_Charge",
    ),
    (
        "8052b721-3a96-4baf-82c0-6dfa27da6c05",
        "Interrupt_Indomitable",
    ),
    (
        "666eed8f-adb0-4805-a6a8-abd90ae5c7f1",
        "Interrupt_DivineStrike",
    ),
    (
        "9192ed73-bb9f-4fe3-b437-a45c1c205580",
        "Interrupt_Portent_1",
    ),
    (
        "12cd6971-2efd-4780-b7a0-0cdba87045b9",
        "Interrupt_Portent_2",
    ),
    (
        "aac1dc3f-1334-4f6e-9dd1-40629edaf3cd",
        "Interrupt_Portent_3",
    ),
    (
        "efe9e301-bcd3-43df-b192-4ecc5e106d29",
        "Interrupt_Portent_4",
    ),
    (
        "24001acb-b1e8-43c8-b6e4-011873f6e049",
        "Interrupt_Portent_5",
    ),
    (
        "12ec676a-00cf-4ff8-ae6f-2193a00606eb",
        "Interrupt_Portent_6",
    ),
    (
        "504b4d64-5832-45f7-b09a-ba994b0939ce",
        "Interrupt_Portent_7",
    ),
    (
        "0287dbc3-575e-4476-8045-7890b69f71f6",
        "Interrupt_Portent_8",
    ),
    (
        "edf90ccc-d8d0-426b-925f-3cd78b85f397",
        "Interrupt_Portent_9",
    ),
    (
        "b79a0c10-d83d-4b77-ae23-45f736e9e054",
        "Interrupt_Portent_10",
    ),
    (
        "05a3ed67-d31d-4c1b-ab71-81627440976f",
        "Interrupt_Portent_11",
    ),
    (
        "3d1663d2-311f-499b-909c-7d22221af59e",
        "Interrupt_Portent_12",
    ),
    (
        "1ca1fc70-22ee-4177-87b7-f0c904ce7d48",
        "Interrupt_Portent_13",
    ),
    (
        "6caf524a-f46a-4e55-b725-2aa9a79f7083",
        "Interrupt_Portent_14",
    ),
    (
        "700f2c7b-f7d9-48e8-ad12-b34d7996ca67",
        "Interrupt_Portent_15",
    ),
    (
        "0622ec54-6f4f-41cb-a3be-3312d193ed93",
        "Interrupt_Portent_16",
    ),
    (
        "2871ea7b-f9e7-47d8-9e2d-819f8841a06b",
        "Interrupt_Portent_17",
    ),
    (
        "1d766f02-04e4-4086-9b75-cb0621130e06",
        "Interrupt_Portent_18",
    ),
    (
        "32dc0c71-b26e-482c-b439-4b261823373f",
        "Interrupt_Portent_19",
    ),
    (
        "42bef9f7-1a38-4e2e-99dd-37d08f75ec45",
        "Interrupt_Portent_20",
    ),
    (
        "668207a2-5f4b-401c-a12f-b180cc81cd5e",
        "Interrupt_MistyEscape",
    ),
    (
        "6195dce8-d706-4671-9de3-d85ad25968f8",
        "Interupt_CounterSpell_MindFlayer",
    ),
    (
        "7bd0ceb4-9191-4208-b924-909897948fb6",
        "Interupt_Shield_MindFlayer",
    ),
    (
        "cb54a933-4e77-4e6f-8b7a-9b6b4082f4a2",
        "Interrupt_MAG_CriticalExecution",
    ),
    (
        "78236f5a-94d5-4f8b-bb54-16f5508723e6",
        "Interrupt_MAG_ParalyzingCritical",
    ),
    (
        "c6eb8069-00e5-4b46-869c-6f1c542d6427",
        "Interrupt_MAG_Shield",
    ),
    (
        "6f74ea30-96c3-45e4-9820-fbb3cc16b9bc",
        "Interrupt_MAG_Shield_LeatherArmor",
    ),
    (
        "0d157939-3ede-45aa-a153-e8c2e47edb74",
        "Interrupt_MAG_Shield_HarpersAmulet",
    ),
    (
        "7410e905-71a2-483d-8689-57b6e5b7d534",
        "Interrupt_MAG_SecondChance",
    ),
    (
        "f3ef1ec5-ca2f-48f6-9317-25bf50e1ef39",
        "Passive_MAG_Extended_Target_Cantrip",
    ),
    (
        "a8770e1c-7fed-443e-9927-4c305535e87d",
        "Passive_MAG_ClosQuarterRangedSpell",
    ),
    (
        "dc2cfa76-6a9d-4a9c-8a79-cbb12adcd34b",
        "Passive_MAG_Warlock_Quickened_Cantrips",
    ),
    (
        "1c188f7f-556e-4d2e-b1b2-e239fc2d79d3",
        "Interrupt_MAG_Counterspell",
    ),
    (
        "c55c135f-4e35-42f8-9ebd-a11e890def01",
        "Interrupt_Scarab_Of_Protection",
    ),
    (
        "67581067-020c-4e0d-814f-963714479f8a",
        "Interrupt_Legendary_InfernalResistance",
    ),
    (
        "4ebba3a3-f42e-42a6-87af-d36592ba8d49",
        "Interrupt_LegendaryEvasion_Protection",
    ),
    (
        "6275ca19-95d9-469c-a649-b26f990882fa",
        "Interrupt_AbsorbElements",
    ),
    ("a4477ee1-f0e4-4945-b5f5-682443ae0060", "CL_ChannelAura"),
    (
        "bbfcdf30-3618-45f2-a038-ccc518dadf52",
        "CL_PsionicEnergyDice",
    ),
    (
        "89cc7450-2fc1-42a4-a525-abe61e1957be",
        "CL_StuntedSpellSlot",
    ),
    ("947b6171-9d56-4cc2-ac9b-7ceb070eb653", "CL_TrappedSoul"),
    (
        "aa939ea4-fca0-4db2-8828-d9402dc72d45",
        "CL_RacialProficiency",
    ),
    ("ad424027-b2ea-4d05-8366-77b8e340b1de", "Spite"),
];

pub fn background(uuid: &str) -> Option<(&'static str, [Skill; 2])> {
    BACKGROUNDS
        .iter()
        .find(|(id, _, _)| *id == uuid)
        .map(|(_, name, skills)| (*name, *skills))
}

pub fn origin_name(uuid: &str) -> Option<&'static str> {
    lookup(ORIGINS, uuid)
}

pub fn action_resource_name(uuid: &str) -> Option<&'static str> {
    lookup(ACTION_RESOURCES, uuid)
}

fn lookup(table: &[(&str, &'static str)], uuid: &str) -> Option<&'static str> {
    table
        .iter()
        .find(|(id, _)| *id == uuid)
        .map(|(_, name)| *name)
}

pub fn race_name(uuid: &str) -> Option<&'static str> {
    lookup(RACES, uuid)
}

pub fn deity_name(uuid: &str) -> Option<&'static str> {
    lookup(DEITIES, uuid)
}

pub fn ruleset_name(uuid: &str) -> Option<&'static str> {
    lookup(RULESETS, uuid)
}

pub fn ruleset_modifier_name(uuid: &str) -> Option<&'static str> {
    lookup(RULESET_MODIFIERS, uuid)
}

pub fn class_name(uuid: &str) -> Option<&'static str> {
    CLASSES
        .iter()
        .find(|(id, _, _)| *id == uuid)
        .map(|(_, name, _)| *name)
}

pub fn feat_name(uuid: &str) -> Option<&'static str> {
    lookup(FEATS, uuid)
}

/// The act a level belongs to, from the level id prefix (bg3.wiki level
/// list: TUT nautiloid, WLD/CRE act 1, SCL/INT act 2, BGO/CTY/LOW/IRN act 3,
/// END the finale, EPI the epilogue).
pub fn act_of_level(level: &str) -> Option<Act> {
    let prefix = level.split('_').next()?;
    Some(match prefix {
        "TUT" => Act::Prologue,
        "WLD" | "CRE" => Act::Act1,
        "SCL" | "INT" => Act::Act2,
        "BGO" | "CTY" | "LOW" | "IRN" => Act::Act3,
        "END" => Act::Finale,
        "EPI" => Act::Epilogue,
        "SYS" | "CC" => Act::Menu,
        _ => return None,
    })
}
