//! Name tables for the ids Sekiro stats need. Everything else stays a raw id.
//!
//! Sources (facts only, no code copied):
//! - Boss defeat flags 9301-9317: FrankvdStam/SoulSplitter `SoulMemory/Sekiro/Boss.cs`
//!   (GPL-3.0, ids only) and darthdemono/sl2-analyzer `db_sdt/boss_flags.json` (Apache-2.0).
//! - Ending flags 6830-6833, Sculptor's Idol flags, the miniboss roster and its
//!   map-state fallbacks, item ids and English names: darthdemono/sl2-analyzer `db_sdt/`
//!   (Apache-2.0; its names come from the game's own msg files).
//! - Prayer Bead and Gourd Seed pickup flags: cadenbrannan2004-pixel/Sekiro-Tracker
//!   `bead_map.py` and `gourd_map.py` (MIT).
//! - Skill tree membership: the Fextralife "Skills and Skill Trees" page.
//! - Map names: the Souls Modding Wiki SDT map name list.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Boss {
    GyoubuMasatakaOniwa,
    LadyButterfly,
    GenichiroAshina,
    GuardianApe,
    FoldingScreenMonkeys,
    CorruptedMonk,
    HeadlessApe,
    GreatShinobiOwl,
    TrueCorruptedMonk,
    DivineDragon,
    IsshinTheSwordSaint,
    DemonOfHatred,
    EmmaTheGentleBlade,
    IsshinAshina,
    OwlFather,
}

/// Global "boss defeated" flags. They clear when a new journey (NG+) starts.
pub const BOSSES: [(u32, Boss); 15] = [
    (9301, Boss::GyoubuMasatakaOniwa),
    (9302, Boss::LadyButterfly),
    (9303, Boss::GenichiroAshina),
    (9304, Boss::GuardianApe),
    (9305, Boss::FoldingScreenMonkeys),
    (9306, Boss::CorruptedMonk),
    (9307, Boss::HeadlessApe),
    (9308, Boss::GreatShinobiOwl),
    (9309, Boss::TrueCorruptedMonk),
    (9310, Boss::DivineDragon),
    (9312, Boss::IsshinTheSwordSaint),
    (9313, Boss::DemonOfHatred),
    (9315, Boss::EmmaTheGentleBlade),
    (9316, Boss::IsshinAshina),
    (9317, Boss::OwlFather),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Ending {
    ImmortalSeverance,
    Purification,
    Return,
    Shura,
}

/// Global ending flags. They survive New Game+, so they count every ending
/// the character has ever reached.
pub const ENDINGS: [(u32, Ending); 4] = [
    (6830, Ending::ImmortalSeverance),
    (6831, Ending::Purification),
    (6832, Ending::Return),
    (6833, Ending::Shura),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Area {
    HirataEstate,
    AshinaOutskirts,
    AshinaCastle,
    AshinaReservoir,
    AbandonedDungeon,
    MibuVillage,
    SunkenValley,
    SenpouTemple,
    FountainheadPalace,
}

/// `(area, block)` of a map id `mAA_BB_00_00`, its area, and the event flag
/// category the save files the map's flags under (checked against
/// melloXIII/sekiro-save-analyzer and sl2-analyzer, which agree on all nine).
pub const MAPS: [((u8, u8), Area, usize); 9] = [
    ((10, 0), Area::HirataEstate, 1),
    ((11, 0), Area::AshinaOutskirts, 2),
    ((11, 1), Area::AshinaCastle, 3),
    ((11, 2), Area::AshinaReservoir, 4),
    ((13, 0), Area::AbandonedDungeon, 7),
    ((15, 0), Area::MibuVillage, 8),
    ((17, 0), Area::SunkenValley, 10),
    ((20, 0), Area::SenpouTemple, 12),
    ((25, 0), Area::FountainheadPalace, 13),
];

/// Sculptor's Idol "found" flags. The idol's map entity is
/// `flag - 10_000_000 + 2950`, which is how the last idol rested at is stored.
pub const IDOLS: [(u32, &str); 55] = [
    // Ashina Outskirts
    (11100000, "Dilapidated Temple"),
    (11100001, "Outskirts Wall - Gate Path"),
    (11100002, "Outskirts Wall - Stairway"),
    (11100003, "Underbridge Valley"),
    (11100004, "Ashina Castle Fortress"),
    (11100005, "Ashina Castle Gate"),
    (11100006, "Ashina Outskirts"),
    (11100007, "Flames of Hatred"),
    // Hirata Estate
    (11000000, "Dragonspring - Hirata Estate"),
    (11000001, "Estate Path"),
    (11000002, "Bamboo Thicket Slope"),
    (11000003, "Hirata Estate - Main Hall"),
    (11000004, "Hirata Estate - Hidden Temple"),
    (11000005, "Hirata Audience Chamber"),
    // Ashina Castle
    (11110000, "Ashina Castle"),
    (11110001, "Upper Tower - Antechamber"),
    (11110002, "Castle Tower Lookout"),
    (11110003, "Upper Tower - Kuro's Room"),
    (11110004, "Great Serpent Shrine"),
    (11110005, "Abandoned Dungeon Entrance"),
    (11110006, "Old Grave"),
    (11110007, "Upper Tower - Ashina Dojo"),
    (11120000, "Near Secret Passage"),
    (11120001, "Ashina Reservoir"),
    // Abandoned Dungeon
    (11300000, "Underground Waterway"),
    (11300001, "Bottomless Hole"),
    // Senpou Temple, Mt. Kongo
    (12000000, "Senpou Temple, Mt. Kongo"),
    (12000001, "Shugendo"),
    (12000002, "Temple Grounds"),
    (12000003, "Main Hall"),
    (12000004, "Inner Sanctum"),
    (12000005, "Sunken Valley Cavern"),
    (12000006, "Bell Demon's Temple"),
    // Sunken Valley
    (11700000, "Sunken Valley"),
    (11700001, "Gun Fort"),
    (11700002, "Riven Cave"),
    (11700003, "Guardian Ape's Watering Hole"),
    (11700007, "Under-Shrine Valley"),
    (11700008, "Bodhisattva Valley"),
    // Ashina Depths
    (11500000, "Hidden Forest"),
    (11500001, "Mibu Village"),
    (11500002, "Water Mill"),
    (11500003, "Wedding Cave Door"),
    (11700004, "Poison Pool"),
    (11700005, "Ashina Depths"),
    (11700006, "Guardian Ape's Burrow"),
    // Fountainhead Palace
    (12500000, "Fountainhead Palace"),
    (12500001, "Vermilion Bridge"),
    (12500002, "Flower Viewing Stage"),
    (12500003, "Great Sakura"),
    (12500004, "Palace Grounds"),
    (12500005, "Sanctuary"),
    (12500006, "Mibu Manor"),
    (12500007, "Feeding Grounds"),
    (12500008, "Near Pot Noble"),
];

/// Miniboss defeat flags: the enemy's entity id plus 10,000,000. The corpus
/// confirms it: each one is set exactly when that miniboss's Prayer Bead flag is.
pub const MINIBOSSES: [(u32, &str); 37] = [
    // Ashina Outskirts
    (11100300, "General Naomori Kawarada"),
    (11100301, "General Tenzen Yamauchi"),
    (11100310, "Chained Ogre"),
    (11100330, "Headless"),
    (11100480, "Shigekichi of the Red Guard"),
    // Hirata Estate
    (11000300, "Juzou the Drunkard"),
    (11000301, "Juzou the Drunkard"),
    (11000330, "Shinobi Hunter Enshin of Misen"),
    (11000353, "Lone Shadow Masanaga the Spear-Bearer"),
    // Ashina Castle
    (11110305, "Lone Shadow Vilehand"),
    (11110316, "Lone Shadow Masanaga the Spear-Bearer"),
    (11110410, "General Kuranosuke Matsumoto"),
    (11110440, "Blazing Bull"),
    (11110504, "Ashina Elite - Jinsuke Saze"),
    (11110511, "Ashina Elite - Ujinari Mizuo"),
    (11110610, "Chained Ogre"),
    (11110660, "Headless"),
    // Ashina Reservoir
    (11120250, "Leader Shigenori Yamauchi"),
    (11120300, "Lone Shadow Longswordsman"),
    (11120521, "Seven Ashina Spears - Shume Masaji Oniwa"),
    (
        11120530,
        "Seven Ashina Spears - Shikibu Toshikatsu Yamauchi",
    ),
    // Abandoned Dungeon
    (11300200, "Shichimen Warrior"),
    // Senpou Temple, Mt. Kongo
    (12000279, "Long-arm Centipede Sen'un"),
    (12000400, "Armored Warrior"),
    // Sunken Valley
    (11700200, "Snake Eyes Shirafuji"),
    (11700201, "Snake Eyes Shirahagi"),
    (11700425, "Long-arm Centipede Giraffe"),
    (11700500, "Headless"),
    (11700520, "Shichimen Warrior"),
    // Ashina Depths
    (11500200, "Mist Noble"),
    (11500490, "Tokujiro the Glutton"),
    (11500680, "Headless"),
    (11500690, "O'Rin of the Water"),
    // Fountainhead Palace
    (12500406, "Okami Leader Shizu"),
    (12500550, "Headless"),
    (12500570, "Sakura Bull of the Palace"),
    (12500580, "Shichimen Warrior"),
];

/// Four minibosses lose their own flag when their map changes state; a
/// permanent reward flag stands in. The Hirata one only counts while Father's
/// Bell Charm is held, because the same flag is shared with the other Hirata.
pub const MINIBOSS_FALLBACKS: [(u32, u32, Option<u32>); 4] = [
    (11000353, 11000555, Some(FATHERS_BELL_CHARM)),
    (11110610, 6778, None),
    (11120250, 6769, None),
    (11120300, 6770, None),
];
pub const FATHERS_BELL_CHARM: u32 = 9011;

/// The 40 one-time Prayer Bead pickups and boss drops (global flags that
/// survive New Game+).
pub const PRAYER_BEAD_FLAGS: [u32; 40] = [
    6710, 6711, 6715, 6723, 6762, 6763, 6764, 6766, 6767, 6768, 6769, 6770, 6772, 6773, 6774, 6775,
    6776, 6777, 6778, 6779, 6780, 6781, 6782, 6783, 6784, 6785, 6786, 6787, 6788, 6789, 6790, 6791,
    6792, 6793, 6794, 6795, 6796, 6797, 6798, 6799,
];

/// The nine Gourd Seeds (global flags).
pub const GOURD_SEED_FLAGS: [u32; 9] = [6721, 6722, 6724, 6725, 6726, 6727, 6728, 6729, 6760];

/// Combat Arts and skills, held as weapon-type inventory rows once learned.
/// 42 skill tree entries, 12 learned outside the trees, and Mortal Draw.
pub const SKILLS: [(u32, &str); 55] = [
    (5100, "Whirlwind Slash"),
    (5200, "Nightjar Slash"),
    (5300, "Ichimonji"),
    (5400, "Dragon Flash"),
    (5500, "Ashina Cross"),
    (5600, "Floating Passage"),
    (5700, "Mortal Draw"),
    (5800, "Senpou Leaping Kicks"),
    (5900, "Praying Strikes"),
    (6000, "Shadowrush"),
    (6100, "One Mind"),
    (7000, "Nightjar Slash Reversal"),
    (7100, "Ichimonji: Double"),
    (7200, "Spiral Cloud Passage"),
    (7300, "Empowered Mortal Draw"),
    (7400, "High Monk"),
    (7500, "Praying Strikes - Exorcism"),
    (7600, "Shadowfall"),
    (7700, "Sakura Dance"),
    (200000, "Grappling Hook Attack"),
    (200100, "Mid-air Deflection"),
    (200200, "Mid-air Prosthetic Tool"),
    (200300, "Mikiri Counter"),
    (200400, "Run and Slide"),
    (200500, "Mid-air Combat Arts"),
    (200600, "Vault Over"),
    (301000, "Chasing Slice"),
    (301100, "Fang and Blade"),
    (301200, "Projected Force"),
    (301300, "Living Force"),
    (620000, "Suppress Presence"),
    (620100, "Suppress Sound"),
    (630000, "Virtuous Deed"),
    (630100, "Most Virtuous Deed"),
    (640000, "Emma's Medicine: Potency"),
    (640100, "Emma's Medicine: Aroma"),
    (640200, "Shinobi Medicine Rank 1"),
    (640300, "Shinobi Medicine Rank 2"),
    (640400, "Shinobi Medicine Rank 3"),
    (650000, "A Shinobi's Karma: Body"),
    (650100, "A Shinobi's Karma: Mind"),
    (650200, "Sculptor's Karma: Blood"),
    (650300, "Sculptor's Karma: Scars"),
    (650400, "A Beast's Karma"),
    (660000, "Breath of Life: Light"),
    (660100, "Breath of Life: Shadow"),
    (660200, "Breath of Nature: Light"),
    (660300, "Breath of Nature: Shadow"),
    (660400, "Shinobi Eyes"),
    (660500, "Devotion"),
    (660600, "Ascending Carp"),
    (660700, "Descending Carp"),
    (660800, "Flowing Water"),
    (680000, "Mibu Breathing Technique"),
    (681000, "Anti-air Deathblow"),
];

/// The five skills that each raise the Spirit Emblem limit by one.
pub const EMBLEM_SKILLS: [u32; 5] = [650000, 650100, 650200, 650300, 650400];

/// The ten base tools and their 30 upgrades. A base tool id is a multiple of 1000.
pub const PROSTHETIC_TOOLS: [(u32, &str); 40] = [
    (70000, "Loaded Shuriken"),
    (70100, "Spinning Shuriken"),
    (70200, "Gouging Top"),
    (70300, "Phantom Kunai"),
    (70400, "Sen Throw"),
    (70500, "Lazulite Shuriken"),
    (71000, "Shinobi Firecracker"),
    (71100, "Spring-load Firecracker"),
    (71200, "Long Spark"),
    (71300, "Purple Fume Spark"),
    (72000, "Flame Vent"),
    (72100, "Spring-load Flame Vent"),
    (72200, "Okinaga's Flame Vent"),
    (72300, "Lazulite Sacred Flame"),
    (73000, "Loaded Axe"),
    (73100, "Spring-load Axe"),
    (73200, "Sparking Axe"),
    (73300, "Lazulite Axe"),
    (74000, "Mist Raven"),
    (74100, "Aged Feather Mist Raven"),
    (74200, "Great Feather Mist Raven"),
    (75000, "Sabimaru"),
    (75100, "Improved Sabimaru"),
    (75200, "Piercing Sabimaru"),
    (75300, "Lazulite Sabimaru"),
    (76000, "Loaded Umbrella"),
    (76100, "Loaded Umbrella - Magnet"),
    (76200, "Suzaku's Lotus Umbrella"),
    (76300, "Phoenix's Lilac Umbrella"),
    (77000, "Divine Abduction"),
    (77100, "Double Divine Abduction"),
    (77200, "Golden Vortex"),
    (78000, "Loaded Spear"),
    (78100, "Loaded Spear Thrust type"),
    (78200, "Loaded Spear Cleave type"),
    (78300, "Spiral Spear"),
    (78400, "Leaping Flame"),
    (79000, "Finger Whistle"),
    (79100, "Mountain Echo"),
    (79200, "Malcontent"),
];

/// Unspent boss Memories (key items).
pub const BOSS_MEMORIES: [(u32, &str); 17] = [
    (5200, "Memory: Gyoubu Oniwa"),
    (5201, "Memory: Lady Butterfly"),
    (5202, "Memory: Genichiro"),
    (5203, "Memory: Screen Monkeys"),
    (5204, "Memory: Guardian Ape"),
    (5205, "Memory: Corrupted Monk"),
    (5206, "Memory: Great Shinobi"),
    (5207, "Memory: Foster Father"),
    (5208, "Memory: True Monk"),
    (5209, "Memory: Divine Dragon"),
    (5210, "Memory: Hatred Demon"),
    (5211, "Memory: Saint Isshin"),
    (5212, "Memory: Isshin Ashina"),
    (5213, "Memory: Headless Ape"),
    (5220, "Memory: Inner Genichiro"),
    (5221, "Memory: Inner Father"),
    (5222, "Memory: Inner Isshin"),
];

/// Remnants (version 1.05 boss rematches), with the stored quantity.
pub const REMNANTS: [(u32, &str); 17] = [
    (5300, "Remnant: Gyoubu"),
    (5301, "Remnant: Lady Butterfly"),
    (5302, "Remnant: Genichiro"),
    (5303, "Remnant: Screen Monkeys"),
    (5304, "Remnant: Guardian Ape"),
    (5305, "Remnant: Corrupted Monk"),
    (5306, "Remnant: Great Shinobi"),
    (5307, "Remnant: Foster Father"),
    (5308, "Remnant: True Monk"),
    (5309, "Remnant: Divine Dragon"),
    (5310, "Remnant: Hatred Demon"),
    (5311, "Remnant: Saint Isshin"),
    (5312, "Remnant: Isshin Ashina"),
    (5313, "Remnant: Headless Ape"),
    (5320, "Remnant: Inner Genichiro"),
    (5321, "Remnant: Inner Father"),
    (5322, "Remnant: Inner Isshin"),
];

/// One Rot Essence is held per NPC that currently has Dragonrot; a Dragon's
/// Blood Droplet removes them all.
pub const ROT_ESSENCES: [(u32, &str); 17] = [
    (9500, "Rot Essence: Sculptor"),
    (9501, "Rot Essence: Newcomer"),
    (9502, "Rot Essence: Black Hat"),
    (9503, "Rot Essence: Lost Child"),
    (9504, "Rot Essence: Charmed One"),
    (9505, "Rot Essence: Surgeons"),
    (9510, "Rot Essence: Fine Son"),
    (9511, "Rot Essence: Thirsty One"),
    (9515, "Rot Essence: Timid Maid"),
    (9516, "Rot Essence: Faithful One"),
    (9520, "Rot Essence: Crow Mob"),
    (9521, "Rot Essence: Wartorn Mob"),
    (9522, "Rot Essence: Jail Mob"),
    (9523, "Rot Essence: Toxic Mob"),
    (9524, "Rot Essence: Pious Mob"),
    (9525, "Rot Essence: Drunk Mob"),
    (9526, "Rot Essence: Info Broker"),
];

pub const ESOTERIC_TEXTS: [(u32, &str); 5] = [
    (2920, "Shinobi Esoteric Text"),
    (2921, "Prosthetic Esoteric Text"),
    (2922, "Ashina Esoteric Text"),
    (2923, "Senpou Esoteric Text"),
    (2924, "Mushin Esoteric Text"),
];

pub const NINJUTSU: [(u32, &str); 3] = [
    (2100, "Bloodsmoke Ninjutsu"),
    (2110, "Puppeteer Ninjutsu"),
    (2120, "Bestowal Ninjutsu"),
];

/// Attires unlocked by the version 1.05 Gauntlets.
pub const ATTIRES: [(u32, &str); 3] = [
    (9800, "Another's Memory: Shura"),
    (9810, "Another's Memory: Ashina"),
    (9820, "Another's Memory: Tengu"),
];

/// Goods ids with a meaning of their own.
pub mod goods {
    pub const SPIRIT_EMBLEM: u32 = 1000;
    pub const REGENERATIVE_POWER: u32 = 1100;
    pub const SKILL_POINT: u32 = 1200;
    pub const HEALING_GOURD: u32 = 3000;
    pub const BELL_DEMON: u32 = 3730;
    pub const PRAYER_BEAD: u32 = 4000;
    pub const PRAYER_NECKLACES: core::ops::RangeInclusive<u32> = 4100..=4109;
    pub const GOURD_SEED: u32 = 4400;
    /// Its quantity is the number of Memories consumed (Attack Power - 1).
    pub const MEMORIES_CONSUMED: u32 = 5100;
    pub const KUROS_CHARM: u32 = 9003;
    pub const TREASURE_CARP_SCALE: u32 = 10000;
    /// Empty gourds, Five-color Rice and Ceremonial Tanto: held but never logged.
    pub const EMPTY_CONTAINERS: [u32; 6] = [3001, 3301, 3311, 3321, 3581, 3801];
}
