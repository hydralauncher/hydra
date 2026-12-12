//! Static game data: names for the save's ids, journal kill targets and the
//! collectible catalogue. Facts only; sources are listed in `mod.rs`.

/// `GlobalEnums.MapZone`, in enum order (index = the save's integer).
pub const MAP_ZONES: [&str; 52] = [
    "none",
    "test_area",
    "kings_pass",
    "cliffs",
    "town",
    "crossroads",
    "green_path",
    "royal_gardens",
    "fog_canyon",
    "wastes",
    "deepnest",
    "hive",
    "bone_forest",
    "palace_grounds",
    "mines",
    "resting_grounds",
    "city",
    "dream_world",
    "colosseum",
    "abyss",
    "royal_quarter",
    "white_palace",
    "shaman_temple",
    "waterways",
    "queens_station",
    "outskirts",
    "kings_station",
    "mage_tower",
    "tram_upper",
    "tram_lower",
    "final_boss",
    "soul_society",
    "acid_lake",
    "noeyes_temple",
    "monomon_archive",
    "mantis_village",
    "ruined_tramway",
    "distant_village",
    "abyss_deep",
    "ismas_grove",
    "wyrmskin",
    "luriens_tower",
    "love_tower",
    "glade",
    "blue_lake",
    "peak",
    "joni_grave",
    "overgrown_mound",
    "crystal_mound",
    "beasts_den",
    "gods_glory",
    "godseeker_waste",
];

/// `GlobalEnums.EnvironmentType`.
pub const ENVIRONMENTS: [&str; 7] = ["dust", "grass", "bone", "spa", "metal", "no_effect", "wet"];

/// Charm number (1-based index) to its base name. Numbers 23-25, 36 and 40
/// have other forms; `mod.rs` picks the right one from PlayerData.
pub const CHARMS: [&str; 40] = [
    "gathering_swarm",
    "wayward_compass",
    "grubsong",
    "stalwart_shell",
    "baldur_shell",
    "fury_of_the_fallen",
    "quick_focus",
    "lifeblood_heart",
    "lifeblood_core",
    "defenders_crest",
    "flukenest",
    "thorns_of_agony",
    "mark_of_pride",
    "steady_body",
    "heavy_blow",
    "sharp_shadow",
    "spore_shroom",
    "longnail",
    "shaman_stone",
    "soul_catcher",
    "soul_eater",
    "glowing_womb",
    "fragile_heart",
    "fragile_greed",
    "fragile_strength",
    "nailmasters_glory",
    "jonis_blessing",
    "shape_of_unn",
    "hiveblood",
    "dream_wielder",
    "dashmaster",
    "quick_slash",
    "spell_twister",
    "deep_focus",
    "grubberflys_elegy",
    "kingsoul",
    "sprintmaster",
    "dreamshield",
    "weaversong",
    "grimmchild",
];

/// Every charm form the document can name.
#[cfg(feature = "schemas")]
pub const CHARM_FORMS: [&str; 46] = [
    "gathering_swarm",
    "wayward_compass",
    "grubsong",
    "stalwart_shell",
    "baldur_shell",
    "fury_of_the_fallen",
    "quick_focus",
    "lifeblood_heart",
    "lifeblood_core",
    "defenders_crest",
    "flukenest",
    "thorns_of_agony",
    "mark_of_pride",
    "steady_body",
    "heavy_blow",
    "sharp_shadow",
    "spore_shroom",
    "longnail",
    "shaman_stone",
    "soul_catcher",
    "soul_eater",
    "glowing_womb",
    "fragile_heart",
    "unbreakable_heart",
    "fragile_greed",
    "unbreakable_greed",
    "fragile_strength",
    "unbreakable_strength",
    "nailmasters_glory",
    "jonis_blessing",
    "shape_of_unn",
    "hiveblood",
    "dream_wielder",
    "dashmaster",
    "quick_slash",
    "spell_twister",
    "deep_focus",
    "grubberflys_elegy",
    "white_fragment",
    "kingsoul",
    "void_heart",
    "sprintmaster",
    "dreamshield",
    "weaversong",
    "grimmchild",
    "carefree_melody",
];

/// One Hunter's Journal entry: PlayerData suffix (`killed<X>`, `kills<X>`,
/// `newData<X>`), our id, and the kills the game starts `kills<X>` at (the
/// count it takes for the Hunter's notes; the counter goes down to 0).
pub struct JournalEntry {
    pub key: &'static str,
    pub id: &'static str,
    pub kills_for_notes: i64,
}

const fn j(key: &'static str, id: &'static str, kills_for_notes: i64) -> JournalEntry {
    JournalEntry {
        key,
        id,
        kills_for_notes,
    }
}

/// In the journal's own order. `Crawler` backs both the Crawlid and the
/// Shade entries; the game starts it at killed with no kills left.
pub const JOURNAL: &[JournalEntry] = &[
    j("Crawler", "crawlid", 0),                      // Crawlid
    j("Buzzer", "vengefly", 45),                     // Vengefly
    j("BigBuzzer", "vengefly_king", 2),              // Vengefly King
    j("Bouncer", "gruzzer", 25),                     // Gruzzer
    j("BigFly", "gruz_mother", 3),                   // Gruz Mother
    j("Climber", "tiktik", 30),                      // Tiktik
    j("Spitter", "aspid_hunter", 20),                // Aspid Hunter
    j("Hatcher", "aspid_mother", 15),                // Aspid Mother
    j("Hatchling", "aspid_hatchling", 30),           // Aspid Hatchling
    j("Worm", "goam", 10),                           // Goam
    j("ZombieRunner", "wandering_husk", 35),         // Wandering Husk
    j("ZombieHornhead", "husk_hornhead", 35),        // Husk Hornhead
    j("ZombieLeaper", "leaping_husk", 35),           // Leaping Husk
    j("ZombieBarger", "husk_bully", 35),             // Husk Bully
    j("ZombieShield", "husk_warrior", 10),           // Husk Warrior
    j("ZombieGuard", "husk_guard", 6),               // Husk Guard
    j("Mummy", "entombed_husk", 10),                 // Entombed Husk
    j("FalseKnight", "false_knight", 1),             // False Knight
    j("PrayerSlug", "maggot", 2),                    // Maggot
    j("MenderBug", "menderbug", 1),                  // Menderbug
    j("HealthScuttler", "lifeseed", 10),             // Lifeseed
    j("Roller", "baldur", 20),                       // Baldur
    j("Blocker", "elder_baldur", 1),                 // Elder Baldur
    j("MossWalker", "mosscreep", 30),                // Mosscreep
    j("MossFlyer", "mossfly", 25),                   // Mossfly
    j("MossmanRunner", "mosskin", 25),               // Mosskin
    j("MossmanShaker", "volatile_mosskin", 25),      // Volatile Mosskin
    j("SnapperTrap", "fool_eater", 15),              // Fool Eater
    j("Mosquito", "squit", 25),                      // Squit
    j("BlobFlyer", "obble", 20),                     // Obble
    j("PlantShooter", "gulka", 15),                  // Gulka
    j("Pigeon", "maskfly", 15),                      // Maskfly
    j("MossCharger", "moss_charger", 15),            // Moss Charger
    j("MegaMossCharger", "massive_moss_charger", 1), // Massive Moss Charger
    j("MossKnight", "moss_knight", 8),               // Moss Knight
    j("MossKnightFat", "mossy_vagabond", 10),        // Mossy Vagabond
    j("AcidWalker", "durandoo", 8),                  // Durandoo
    j("AcidFlyer", "duranda", 8),                    // Duranda
    j("LazyFlyer", "aluba", 1),                      // Aluba
    j("ZapBug", "charged_lumafly", 1),               // Charged Lumafly
    j("JellyCrawler", "uoma", 20),                   // Uoma
    j("Jellyfish", "ooma", 12),                      // Ooma
    j("MegaJellyfish", "uumuu", 1),                  // Uumuu
    j("FungCrawler", "ambloom", 15),                 // Ambloom
    j("FungoonBaby", "fungling", 30),                // Fungling
    j("FungusFlyer", "fungoon", 20),                 // Fungoon
    j("MushroomTurret", "sporg", 20),                // Sporg
    j("FungifiedZombie", "fungified_husk", 10),      // Fungified Husk
    j("MushroomBaby", "shrumeling", 20),             // Shrumeling
    j("MushroomRoller", "shrumal_warrior", 20),      // Shrumal Warrior
    j("MushroomBrawler", "shrumal_ogre", 8),         // Shrumal Ogre
    j("MantisFlyerChild", "mantis_youth", 25),       // Mantis Youth
    j("Mantis", "mantis_warrior", 25),               // Mantis Warrior
    j("MantisLord", "mantis_lords", 1),              // Mantis Lords
    j("Sentry", "husk_sentry", 25),                  // Husk Sentry
    j("SentryFat", "heavy_sentry", 20),              // Heavy Sentry
    j("FlyingSentrySword", "winged_sentry", 30),     // Winged Sentry
    j("FlyingSentryJavelin", "lance_sentry", 25),    // Lance Sentry
    j("MageBlob", "mistake", 25),                    // Mistake
    j("MageBalloon", "folly", 15),                   // Folly
    j("Mage", "soul_twister", 20),                   // Soul Twister
    j("MageKnight", "soul_warrior", 2),              // Soul Warrior
    j("MageLord", "soul_master", 1),                 // Soul Master
    j("RoyalDandy", "husk_dandy", 25),               // Husk Dandy
    j("RoyalCoward", "cowardly_husk", 25),           // Cowardly Husk
    j("RoyalPlumper", "gluttonous_husk", 25),        // Gluttonous Husk
    j("GorgeousHusk", "gorgeous_husk", 1),           // Gorgeous Husk
    j("GreatShieldZombie", "great_husk_sentry", 10), // Great Husk Sentry
    j("BlackKnight", "watcher_knight", 10),          // Watcher Knight
    j("JarCollector", "the_collector", 1),           // The Collector
    j("CeilingDropper", "belfly", 15),               // Belfly
    j("FlipHopper", "pilflip", 20),                  // Pilflip
    j("Inflater", "hwurmp", 20),                     // Hwurmp
    j("EggSac", "bluggsac", 5),                      // Bluggsac
    j("DungDefender", "dung_defender", 1),           // Dung Defender
    j("WhiteDefender", "white_defender", 1),         // White Defender
    j("Flukefly", "flukefey", 15),                   // Flukefey
    j("Flukeman", "flukemon", 20),                   // Flukemon
    j("FatFluke", "flukemunga", 8),                  // Flukemunga
    j("FlukeMother", "flukemarm", 1),                // Flukemarm
    j("MinesCrawler", "shardmite", 15),              // Shardmite
    j("CrystalCrawler", "glimback", 15),             // Glimback
    j("CrystalFlyer", "crystal_hunter", 20),         // Crystal Hunter
    j("LaserBug", "crystal_crawler", 15),            // Crystal Crawler
    j("ZombieMiner", "husk_miner", 20),              // Husk Miner
    j("BeamMiner", "crystallised_husk", 15),         // Crystallised Husk
    j("MegaBeamMiner", "crystal_guardian", 2),       // Crystal Guardian
    j("AngryBuzzer", "furious_vengefly", 15),        // Furious Vengefly
    j("BurstingBouncer", "volatile_gruzzer", 15),    // Volatile Gruzzer
    j("BurstingZombie", "violent_husk", 15),         // Violent Husk
    j("SpittingZombie", "slobbering_husk", 15),      // Slobbering Husk
    j("BabyCentipede", "dirtcarver", 35),            // Dirtcarver
    j("CentipedeHatcher", "carver_hatcher", 15),     // Carver Hatcher
    j("BigCentipede", "garpede", 10),                // Garpede
    j("SpiderCorpse", "corpse_creeper", 15),         // Corpse Creeper
    j("MiniSpider", "deepling", 25),                 // Deepling
    j("ShootSpider", "deephunter", 20),              // Deephunter
    j("SpiderFlyer", "little_weaver", 20),           // Little Weaver
    j("SlashSpider", "stalking_devout", 15),         // Stalking Devout
    j("MimicSpider", "nosk", 1),                     // Nosk
    j("AbyssCrawler", "shadow_creeper", 20),         // Shadow Creeper
    j("LesserMawlek", "lesser_mawlek", 10),          // Lesser Mawlek
    j("MawlekTurret", "mawlurk", 10),                // Mawlurk
    j("Mawlek", "brooding_mawlek", 1),               // Brooding Mawlek
    j("OrangeScuttler", "lightseed", 20),            // Lightseed
    j("OrangeBalloon", "infected_balloon", 10),      // Infected Balloon
    j("InfectedKnight", "broken_vessel", 1),         // Broken Vessel
    j("BlowFly", "boofly", 20),                      // Boofly
    j("SuperSpitter", "primal_aspid", 25),           // Primal Aspid
    j("Hopper", "hopper", 25),                       // Hopper
    j("GiantHopper", "great_hopper", 10),            // Great Hopper
    j("GrubMimic", "grub_mimic", 5),                 // Grub Mimic
    j("BeeHatchling", "hiveling", 30),               // Hiveling
    j("BeeStinger", "hive_soldier", 15),             // Hive Soldier
    j("BigBee", "hive_guardian", 12),                // Hive Guardian
    j("ZombieHive", "husk_hive", 10),                // Husk Hive
    j("HiveKnight", "hive_knight", 1),               // Hive Knight
    j("GardenZombie", "spiny_husk", 20),             // Spiny Husk
    j("GrassHopper", "loodle", 15),                  // Loodle
    j("MantisHeavyFlyer", "mantis_petra", 16),       // Mantis Petra
    j("HeavyMantis", "mantis_traitor", 15),          // Mantis Traitor
    j("TraitorLord", "traitor_lord", 1),             // Traitor Lord
    j("ColRoller", "sharp_baldur", 20),              // Sharp Baldur
    j("ColMosquito", "armoured_squit", 15),          // Armoured Squit
    j("Blobble", "battle_obble", 15),                // Battle Obble
    j("Oblobble", "oblobble", 3),                    // Oblobble
    j("ColShield", "shielded_fool", 25),             // Shielded Fool
    j("ColMiner", "sturdy_fool", 25),                // Sturdy Fool
    j("ColFlyingSentry", "winged_fool", 25),         // Winged Fool
    j("ColWorm", "heavy_fool", 20),                  // Heavy Fool
    j("ColHopper", "death_loodle", 15),              // Death Loodle
    j("ElectricMage", "volt_twister", 6),            // Volt Twister
    j("LobsterLancer", "god_tamer", 1),              // God Tamer
    j("PaleLurker", "pale_lurker", 1),               // Pale Lurker
    j("Zote", "zote", 1),                            // Zote
    j("GreyPrince", "grey_prince_zote", 1),          // Grey Prince Zote
    j("ZotelingBuzzer", "winged_zoteling", 1),       // Winged Zoteling
    j("ZotelingHopper", "hopping_zoteling", 1),      // Hopping Zoteling
    j("ZotelingBalloon", "volatile_zoteling", 1),    // Volatile Zoteling
    j("GhostXero", "xero", 1),                       // Xero
    j("GhostAladar", "gorb", 1),                     // Gorb
    j("GhostHu", "elder_hu", 1),                     // Elder Hu
    j("GhostMarmu", "marmu", 1),                     // Marmu
    j("GhostNoEyes", "no_eyes", 1),                  // No Eyes
    j("GhostGalien", "galien", 1),                   // Galien
    j("GhostMarkoth", "markoth", 1),                 // Markoth
    j("FlameBearerSmall", "grimmkin_novice", 3),     // Grimmkin Novice
    j("FlameBearerMed", "grimmkin_master", 4),       // Grimmkin Master
    j("FlameBearerLarge", "grimmkin_nightmare", 5),  // Grimmkin Nightmare
    j("Grimm", "grimm", 1),                          // Grimm
    j("NightmareGrimm", "nightmare_king", 1),        // Nightmare King
    j("NailBros", "nailmasters_oro_and_mato", 1),    // Nailmasters Oro & Mato
    j("Paintmaster", "paintmaster_sheo", 1),         // Paintmaster Sheo
    j("Nailsage", "great_nailsage_sly", 1),          // Great Nailsage Sly
    j("PalaceFly", "wingmould", 10),                 // Wingmould
    j("WhiteRoyal", "royal_retainer", 10),           // Royal Retainer
    j("RoyalGuard", "kingsmould", 2),                // Kingsmould
    j("Sibling", "sibling", 25),                     // Sibling
    j("AbyssTendril", "void_tendrils", 10),          // Void Tendrils
    j("Hornet", "hornet", 2),                        // Hornet
    j("HollowKnight", "hollow_knight", 1),           // Hollow Knight
    j("HollowKnightPrime", "pure_vessel", 1),        // Pure Vessel
    j("FinalBoss", "radiance", 1),                   // Radiance
    j("HunterMark", "hunters_mark", 1),              // Hunter's Mark
    j("BindingSeal", "seal_of_binding", 1),          // Seal of Binding
    j("VoidIdol_1", "void_idol_1", 1),               // Void Idol
    j("VoidIdol_2", "void_idol_2", 1),               // Void Idol
    j("VoidIdol_3", "void_idol_3", 1),               // Void Idol
    j("GodseekerMask", "weathered_mask", 1),         // Weathered Mask
];

/// Journal ids the document can name.
#[cfg(feature = "schemas")]
pub const JOURNAL_IDS: [&str; 169] = {
    let mut ids = [""; 169];
    let mut i = 0;
    while i < 169 {
        ids[i] = JOURNAL[i].id;
        i += 1;
    }
    ids
};

/// Hall of Gods statues: `statueState<X>` suffix and our id.
pub const STATUES: [(&str, &str); 45] = [
    ("GruzMother", "gruz_mother"),
    ("Vengefly", "vengefly_king"),
    ("BroodingMawlek", "brooding_mawlek"),
    ("FalseKnight", "false_knight"),
    ("FailedChampion", "failed_champion"),
    ("Hornet1", "hornet_protector"),
    ("Hornet2", "hornet_sentinel"),
    ("MegaMossCharger", "massive_moss_charger"),
    ("MantisLords", "mantis_lords"),
    ("MantisLordsExtra", "sisters_of_battle"),
    ("Oblobbles", "oblobbles"),
    ("GreyPrince", "grey_prince_zote"),
    ("BrokenVessel", "broken_vessel"),
    ("LostKin", "lost_kin"),
    ("Nosk", "nosk"),
    ("NoskHornet", "winged_nosk"),
    ("Flukemarm", "flukemarm"),
    ("Collector", "the_collector"),
    ("WatcherKnights", "watcher_knights"),
    ("SoulMaster", "soul_master"),
    ("SoulTyrant", "soul_tyrant"),
    ("GodTamer", "god_tamer"),
    ("CrystalGuardian1", "crystal_guardian"),
    ("CrystalGuardian2", "enraged_guardian"),
    ("Uumuu", "uumuu"),
    ("DungDefender", "dung_defender"),
    ("WhiteDefender", "white_defender"),
    ("HiveKnight", "hive_knight"),
    ("TraitorLord", "traitor_lord"),
    ("Grimm", "troupe_master_grimm"),
    ("NightmareGrimm", "nightmare_king_grimm"),
    ("HollowKnight", "pure_vessel"),
    ("ElderHu", "elder_hu"),
    ("Galien", "galien"),
    ("Markoth", "markoth"),
    ("Marmu", "marmu"),
    ("NoEyes", "no_eyes"),
    ("Xero", "xero"),
    ("Gorb", "gorb"),
    ("Radiance", "absolute_radiance"),
    ("Sly", "great_nailsage_sly"),
    ("Nailmasters", "oro_and_mato"),
    ("MageKnight", "soul_warrior"),
    ("Paintmaster", "paintmaster_sheo"),
    ("Zote", "zote"),
];

#[cfg(feature = "schemas")]
pub const STATUE_IDS: [&str; 45] = {
    let mut ids = [""; 45];
    let mut i = 0;
    while i < 45 {
        ids[i] = STATUES[i].1;
        i += 1;
    }
    ids
};

/// `bossDoorStateTier1` ... `bossDoorStateTier5`.
pub const PANTHEONS: [&str; 5] = [
    "pantheon_of_the_master",
    "pantheon_of_the_artist",
    "pantheon_of_the_sage",
    "pantheon_of_the_knight",
    "pantheon_of_hallownest",
];

/// Bosses with a flag of their own: our id and the PlayerData bool.
pub const BOSSES: [(&str, &str); 37] = [
    ("false_knight", "killedFalseKnight"),
    ("failed_champion", "falseKnightDreamDefeated"),
    ("hornet_protector", "hornet1Defeated"),
    ("hornet_sentinel", "hornetOutskirtsDefeated"),
    ("gruz_mother", "killedBigFly"),
    ("vengefly_king", "killedBigBuzzer"),
    ("brooding_mawlek", "killedMawlek"),
    ("massive_moss_charger", "megaMossChargerDefeated"),
    ("mantis_lords", "defeatedMantisLords"),
    ("soul_warrior", "killedMageKnight"),
    ("soul_master", "mageLordDefeated"),
    ("soul_tyrant", "mageLordDreamDefeated"),
    ("broken_vessel", "killedInfectedKnight"),
    ("lost_kin", "infectedKnightDreamDefeated"),
    ("dung_defender", "defeatedDungDefender"),
    ("white_defender", "whiteDefenderDefeated"),
    ("flukemarm", "flukeMotherDefeated"),
    ("crystal_guardian", "defeatedMegaBeamMiner"),
    ("enraged_guardian", "defeatedMegaBeamMiner2"),
    ("nosk", "killedMimicSpider"),
    ("uumuu", "defeatedMegaJelly"),
    ("watcher_knights", "killedBlackKnight"),
    ("the_collector", "collectorDefeated"),
    ("traitor_lord", "killedTraitorLord"),
    ("hive_knight", "killedHiveKnight"),
    ("god_tamer", "killedLobsterLancer"),
    ("oblobbles", "killedOblobble"),
    ("grey_prince_zote", "greyPrinceDefeated"),
    ("pale_lurker", "killedPaleLurker"),
    ("troupe_master_grimm", "killedGrimm"),
    ("nightmare_king_grimm", "killedNightmareGrimm"),
    ("hollow_knight", "killedHollowKnight"),
    ("the_radiance", "killedFinalBoss"),
    ("oro_and_mato", "killedNailBros"),
    ("paintmaster_sheo", "killedPaintmaster"),
    ("great_nailsage_sly", "killedNailsage"),
    ("pure_vessel", "killedHollowKnightPrime"),
];

#[cfg(feature = "schemas")]
pub const BOSS_IDS: [&str; 37] = {
    let mut ids = [""; 37];
    let mut i = 0;
    while i < 37 {
        ids[i] = BOSSES[i].0;
        i += 1;
    }
    ids
};

/// Warrior dreams: our id, the state int (0 not beaten, 1 beaten, 2 beaten
/// and its essence taken), the encountered and map-pin bools, and the journal
/// suffix.
pub const DREAM_WARRIORS: [(&str, &str, &str, &str, &str); 7] = [
    (
        "xero",
        "xeroDefeated",
        "XERO_encountered",
        "xeroPinned",
        "GhostXero",
    ),
    (
        "gorb",
        "aladarSlugDefeated",
        "ALADAR_encountered",
        "aladarPinned",
        "GhostAladar",
    ),
    (
        "elder_hu",
        "elderHuDefeated",
        "HU_encountered",
        "huPinned",
        "GhostHu",
    ),
    (
        "marmu",
        "mumCaterpillarDefeated",
        "MUMCAT_encountered",
        "mumCaterpillarPinned",
        "GhostMarmu",
    ),
    (
        "no_eyes",
        "noEyesDefeated",
        "NOEYES_encountered",
        "noEyesPinned",
        "GhostNoEyes",
    ),
    (
        "markoth",
        "markothDefeated",
        "MARKOTH_encountered",
        "markothPinned",
        "GhostMarkoth",
    ),
    (
        "galien",
        "galienDefeated",
        "GALIEN_encountered",
        "galienPinned",
        "GhostGalien",
    ),
];

#[cfg(feature = "schemas")]
pub const DREAM_WARRIOR_IDS: [&str; 7] = [
    "xero", "gorb", "elder_hu", "marmu", "no_eyes", "markoth", "galien",
];

/// Cornifer's area maps (`map<X>`), Dirtmouth's included.
pub const AREA_MAPS: [(&str, &str); 14] = [
    ("dirtmouth", "mapDirtmouth"),
    ("forgotten_crossroads", "mapCrossroads"),
    ("greenpath", "mapGreenpath"),
    ("fog_canyon", "mapFogCanyon"),
    ("queens_gardens", "mapRoyalGardens"),
    ("fungal_wastes", "mapFungalWastes"),
    ("city_of_tears", "mapCity"),
    ("royal_waterways", "mapWaterways"),
    ("crystal_peak", "mapMines"),
    ("deepnest", "mapDeepnest"),
    ("howling_cliffs", "mapCliffs"),
    ("kingdoms_edge", "mapOutskirts"),
    ("resting_grounds", "mapRestingGrounds"),
    ("ancient_basin", "mapAbyss"),
];

/// Areas entered (`visited<X>`).
pub const AREAS: [(&str, &str); 20] = [
    ("dirtmouth", "visitedDirtmouth"),
    ("forgotten_crossroads", "visitedCrossroads"),
    ("greenpath", "visitedGreenpath"),
    ("fungal_wastes", "visitedFungus"),
    ("the_hive", "visitedHive"),
    ("infected_crossroads", "visitedCrossroadsInfected"),
    ("city_of_tears", "visitedRuins"),
    ("crystal_peak", "visitedMines"),
    ("queens_gardens", "visitedRoyalGardens"),
    ("fog_canyon", "visitedFogCanyon"),
    ("deepnest", "visitedDeepnest"),
    ("resting_grounds", "visitedRestingGrounds"),
    ("royal_waterways", "visitedWaterways"),
    ("ancient_basin", "visitedAbyss"),
    ("kingdoms_edge", "visitedOutskirts"),
    ("white_palace", "visitedWhitePalace"),
    ("howling_cliffs", "visitedCliffs"),
    ("the_abyss", "visitedAbyssLower"),
    ("godhome", "visitedGodhome"),
    ("crystal_peak_lift", "visitedMines10"),
];

/// Iselda's map pins and the free ones (`hasPin<X>`).
pub const PINS: [(&str, &str); 11] = [
    ("bench", "hasPinBench"),
    ("cocoon", "hasPinCocoon"),
    ("whispering_root", "hasPinDreamPlant"),
    ("guardian", "hasPinGuardian"),
    ("black_egg", "hasPinBlackEgg"),
    ("vendor", "hasPinShop"),
    ("hot_spring", "hasPinSpa"),
    ("stag_station", "hasPinStag"),
    ("tram", "hasPinTram"),
    ("warriors_grave", "hasPinGhost"),
    ("grub", "hasPinGrub"),
];

/// Stag stations (`opened<X>`).
pub const STATIONS: [(&str, &str); 11] = [
    ("dirtmouth", "openedTown"),
    ("forgotten_crossroads", "openedCrossroads"),
    ("greenpath", "openedGreenpath"),
    ("queens_station", "openedFungalWastes"),
    ("queens_gardens", "openedRoyalGardens"),
    ("city_storerooms", "openedRuins1"),
    ("kings_station", "openedRuins2"),
    ("resting_grounds", "openedRestingGrounds"),
    ("distant_village", "openedDeepnest"),
    ("hidden_station", "openedHiddenStation"),
    ("stag_nest", "openedStagNest"),
];

/// Relics: our id, held count, found flag, sold count, how many exist.
pub const RELICS: [(&str, &str, &str, &str, i64); 4] = [
    (
        "wanderers_journal",
        "trinket1",
        "foundTrinket1",
        "soldTrinket1",
        14,
    ),
    (
        "hallownest_seal",
        "trinket2",
        "foundTrinket2",
        "soldTrinket2",
        17,
    ),
    ("kings_idol", "trinket3", "foundTrinket3", "soldTrinket3", 8),
    ("arcane_egg", "trinket4", "foundTrinket4", "soldTrinket4", 4),
];

/// Key items and equipment the inventory shows: our id and its bool.
pub const KEY_ITEMS: [(&str, &str); 24] = [
    ("mothwing_cloak", "hasDash"),
    ("shade_cloak", "hasShadowDash"),
    ("mantis_claw", "hasWalljump"),
    ("monarch_wings", "hasDoubleJump"),
    ("crystal_heart", "hasSuperDash"),
    ("ismas_tear", "hasAcidArmour"),
    ("dream_nail", "hasDreamNail"),
    ("awoken_dream_nail", "dreamNailUpgraded"),
    ("dreamgate", "hasDreamGate"),
    ("lumafly_lantern", "hasLantern"),
    ("kings_brand", "hasKingsBrand"),
    ("city_crest", "hasCityKey"),
    ("shopkeepers_key", "hasSlykey"),
    ("elegant_key", "hasWhiteKey"),
    ("love_key", "hasLoveKey"),
    ("tram_pass", "hasTramPass"),
    ("map_and_quill", "hasQuill"),
    ("delicate_flower", "hasXunFlower"),
    ("godtuner", "hasGodfinder"),
    ("hunters_journal", "hasJournal"),
    ("hunters_mark", "hasHuntersMark"),
    ("queens_white_fragment", "gotQueenFragment"),
    ("kings_white_fragment", "gotKingFragment"),
    ("collectors_map", "hasPinGrub"),
];

#[cfg(feature = "schemas")]
pub const KEY_ITEM_IDS: [&str; 24] = {
    let mut ids = [""; 24];
    let mut i = 0;
    while i < 24 {
        ids[i] = KEY_ITEMS[i].0;
        i += 1;
    }
    ids
};

/// The Seer's rewards in essence order (100, 200, 300, 500, 700, 900, 1200,
/// 1500, 1800, 2400), as ItemChanger's `SeerRewards` enum names them.
pub const SEER_REWARDS: [(&str, &str); 10] = [
    ("hallownest_seal", "dreamReward1"),
    ("spirits_glade", "dreamReward2"),
    ("pale_ore", "dreamReward3"),
    ("dream_wielder", "dreamReward4"),
    ("vessel_fragment", "dreamReward5"),
    ("dreamgate", "dreamReward5b"),
    ("arcane_egg", "dreamReward6"),
    ("mask_shard", "dreamReward7"),
    ("awoken_dream_nail", "dreamReward8"),
    ("ascension", "dreamReward9"),
];

#[cfg(feature = "schemas")]
pub const SEER_REWARD_IDS: [&str; 10] = {
    let mut ids = [""; 10];
    let mut i = 0;
    while i < 10 {
        ids[i] = SEER_REWARDS[i].0;
        i += 1;
    }
    ids
};

/// Developer switches a shipped game never sets.
pub const DEBUG_FLAGS: [&str; 6] = [
    "awardAllAchievements",
    "isInvincible",
    "infiniteAirJump",
    "invinciTest",
    "fillJournal",
    "betaEnd",
];

/// The game's 63 achievement keys (Steam API names), from its
/// "Achievements List" as betorzdev/hallownest-calculator extracted it.
pub const ACHIEVEMENTS: [&str; 63] = [
    "CHARMED",
    "ENCHANTED",
    "BLESSED",
    "PROTECTED",
    "MASKED",
    "SOULFUL",
    "WORLDSOUL",
    "FK_DEFEAT",
    "DREAM_FK",
    "HORNET_1",
    "HORNET_2",
    "SOUL_MASTER_DEFEAT",
    "DREAM_SOUL_MASTER_DEFEAT",
    "BROKEN_VESSEL",
    "DREAM_BROKEN_VESSEL",
    "DUNG_DEFENDER",
    "MANTIS_LORDS",
    "COLLECTOR",
    "TRAITOR_LORD",
    "ZOTE",
    "ATTUNEMENT",
    "AWAKENING",
    "ASCENSION",
    "GRUBFRIEND",
    "METAMORPHOSIS",
    "STAG_STATION_HALF",
    "STAG_STATION_ALL",
    "NEGLECT",
    "QUIRREL_EPILOGUE",
    "NAILSMITH_KILL",
    "NAILSMITH_SPARE",
    "MOURNER",
    "VOID",
    "TEACHER",
    "WATCHER",
    "BEAST",
    "MAP",
    "COMPLETION",
    "SPEED_COMPLETION",
    "HUNTER_1",
    "HUNTER_2",
    "STEELSOUL",
    "STEELSOUL_COMPLETION",
    "SPEEDRUN_1",
    "SPEEDRUN_2",
    "COLOSSEUM_1",
    "COLOSSEUM_2",
    "COLOSSEUM_3",
    "ENDING_A",
    "ENDING_B",
    "ENDING_C",
    "MR_MUSHROOM",
    "WHITE_DEFENDER",
    "GREY_PRINCE",
    "GRIMM",
    "NIGHTMARE_GRIMM",
    "BANISHMENT",
    "PANTHEON1",
    "PANTHEON2",
    "PANTHEON3",
    "PANTHEON4",
    "ENDINGD",
    "COMPLETIONGG",
];

/// Kinds of collectible in the catalogue, with how many the game has.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Grub,
    MaskShard,
    VesselFragment,
    PaleOre,
    CharmNotch,
    SimpleKey,
    RancidEgg,
    WanderersJournal,
    HallownestSeal,
    KingsIdol,
    ArcaneEgg,
    WhisperingRoot,
    GrimmkinFlame,
    Map,
    Stag,
}

pub const KINDS: [(Kind, &str); 15] = [
    (Kind::Grub, "grub"),
    (Kind::MaskShard, "mask_shard"),
    (Kind::VesselFragment, "vessel_fragment"),
    (Kind::PaleOre, "pale_ore"),
    (Kind::CharmNotch, "charm_notch"),
    (Kind::SimpleKey, "simple_key"),
    (Kind::RancidEgg, "rancid_egg"),
    (Kind::WanderersJournal, "wanderers_journal"),
    (Kind::HallownestSeal, "hallownest_seal"),
    (Kind::KingsIdol, "kings_idol"),
    (Kind::ArcaneEgg, "arcane_egg"),
    (Kind::WhisperingRoot, "whispering_root"),
    (Kind::GrimmkinFlame, "grimmkin_flame"),
    (Kind::Map, "map"),
    (Kind::Stag, "stag"),
];

/// How a save says a collectible was taken.
pub enum How {
    /// The room's object is activated in `sceneData.persistentBoolItems`.
    Object(&'static str),
    /// A PlayerData bool.
    Flag(&'static str),
    /// The Seer's reward flag.
    Seer(&'static str),
    /// The Grubfather's reward for n grubs (`grubRewards` or the reward
    /// object in his room).
    Grubs(i64),
    /// The room's Whispering Root completed.
    Root,
    /// The room's Grimmkin flame taken.
    Flame,
}

pub struct Collectible {
    pub id: &'static str,
    pub kind: Kind,
    pub scene: &'static str,
    pub how: How,
}

#[allow(non_snake_case)]
const fn C(id: &'static str, kind: Kind, scene: &'static str, how: How) -> Collectible {
    Collectible {
        id,
        kind,
        scene,
        how,
    }
}

/// Every collectible of the kingdom, ported from the catalogue of
/// betorzdev/hallownest-calculator (`js/collectibles.js`, MIT). Its Seer
/// numbers for the pale ore and the vessel fragment were one off; they follow
/// ItemChanger's reward order here.
pub const COLLECTIBLES: [Collectible; 202] = [
    C(
        "grub_crossroads_acid",
        Kind::Grub,
        "Crossroads_35",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_crossroads_center",
        Kind::Grub,
        "Crossroads_05",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_crossroads_stag",
        Kind::Grub,
        "Crossroads_03",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_crossroads_spike",
        Kind::Grub,
        "Crossroads_31",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_crossroads_guarded",
        Kind::Grub,
        "Crossroads_48",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_greenpath_cornifer",
        Kind::Grub,
        "Fungus1_06",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_greenpath_journal",
        Kind::Grub,
        "Fungus1_07",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_greenpath_mmc",
        Kind::Grub,
        "Fungus1_13",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_greenpath_stag",
        Kind::Grub,
        "Fungus1_21",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_fog_canyon",
        Kind::Grub,
        "Fungus3_47",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_fungal_bouncy",
        Kind::Grub,
        "Fungus2_18",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_fungal_spore_shroom",
        Kind::Grub,
        "Fungus2_20",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_deepnest_mimic",
        Kind::Grub,
        "Deepnest_36",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_deepnest_nosk",
        Kind::Grub,
        "Deepnest_31",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_deepnest_spike",
        Kind::Grub,
        "Deepnest_03",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_dark_deepnest",
        Kind::Grub,
        "Deepnest_39",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_beasts_den",
        Kind::Grub,
        "Deepnest_Spider_Town",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_kingdoms_edge_oro",
        Kind::Grub,
        "Deepnest_East_14",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_kingdoms_edge_camp",
        Kind::Grub,
        "Deepnest_East_11",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_hive_external",
        Kind::Grub,
        "Hive_03",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_hive_internal",
        Kind::Grub,
        "Hive_04",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_basin_requires_wings",
        Kind::Grub,
        "Abyss_19",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_basin_requires_dive",
        Kind::Grub,
        "Abyss_17",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_waterways_main",
        Kind::Grub,
        "Waterways_04",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_ismas_grove",
        Kind::Grub,
        "Waterways_13",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_waterways_requires_tram",
        Kind::Grub,
        "Waterways_14",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_city_of_tears_left",
        Kind::Grub,
        "Ruins1_05",
        How::Object("Grub Bottle (1)"),
    ),
    C(
        "grub_soul_sanctum",
        Kind::Grub,
        "Ruins1_32",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_watchers_spire",
        Kind::Grub,
        "Ruins2_03",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_city_of_tears_guarded",
        Kind::Grub,
        "Ruins_House_01",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_kings_station",
        Kind::Grub,
        "Ruins2_07",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_resting_grounds",
        Kind::Grub,
        "RestingGrounds_10",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_crystal_peak_below_chest",
        Kind::Grub,
        "Mines_04",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_crystallized_mound",
        Kind::Grub,
        "Mines_35",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_crystal_peak_spike",
        Kind::Grub,
        "Mines_03",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_crystal_peak_mimic",
        Kind::Grub,
        "Mines_16",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_crystal_peak_crushers",
        Kind::Grub,
        "Mines_19",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_crystal_heart",
        Kind::Grub,
        "Mines_31",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_hallownest_crown",
        Kind::Grub,
        "Mines_24",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_howling_cliffs",
        Kind::Grub,
        "Fungus1_28",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_queens_gardens_stag",
        Kind::Grub,
        "Fungus3_10",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_queens_gardens_marmu",
        Kind::Grub,
        "Fungus3_48",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_queens_gardens_top",
        Kind::Grub,
        "Fungus3_22",
        How::Object("Grub Bottle"),
    ),
    C(
        "grub_collector_1",
        Kind::Grub,
        "Ruins2_11",
        How::Flag("collectorDefeated"),
    ),
    C(
        "grub_collector_2",
        Kind::Grub,
        "Ruins2_11",
        How::Flag("collectorDefeated"),
    ),
    C(
        "grub_collector_3",
        Kind::Grub,
        "Ruins2_11",
        How::Flag("collectorDefeated"),
    ),
    C(
        "mask_shard_seer",
        Kind::MaskShard,
        "RestingGrounds_07",
        How::Seer("dreamReward7"),
    ),
    C(
        "mask_shard_5_grubs",
        Kind::MaskShard,
        "Crossroads_38",
        How::Grubs(5),
    ),
    C(
        "mask_shard_brooding_mawlek",
        Kind::MaskShard,
        "Crossroads_09",
        How::Object("Heart Piece"),
    ),
    C(
        "mask_shard_crossroads_goam",
        Kind::MaskShard,
        "Crossroads_13",
        How::Object("Heart Piece"),
    ),
    C(
        "mask_shard_stone_sanctuary",
        Kind::MaskShard,
        "Fungus1_36",
        How::Object("Heart Piece"),
    ),
    C(
        "mask_shard_queens_station",
        Kind::MaskShard,
        "Fungus2_01",
        How::Object("Heart Piece"),
    ),
    C(
        "mask_shard_deepnest",
        Kind::MaskShard,
        "Fungus2_25",
        How::Object("Heart Piece"),
    ),
    C(
        "mask_shard_waterways",
        Kind::MaskShard,
        "Waterways_04b",
        How::Object("Heart Piece"),
    ),
    C(
        "mask_shard_enraged_guardian",
        Kind::MaskShard,
        "Mines_32",
        How::Object("Heart Piece"),
    ),
    C(
        "mask_shard_hive",
        Kind::MaskShard,
        "Hive_04",
        How::Object("Heart Piece"),
    ),
    C(
        "mask_shard_grey_mourner",
        Kind::MaskShard,
        "Room_Mansion",
        How::Object("Heart Piece"),
    ),
    C(
        "mask_shard_bretta",
        Kind::MaskShard,
        "Room_Bretta",
        How::Object("Heart Piece"),
    ),
    C(
        "mask_shard_sly_1",
        Kind::MaskShard,
        "Room_shop",
        How::Flag("slyShellFrag1"),
    ),
    C(
        "mask_shard_sly_2",
        Kind::MaskShard,
        "Room_shop",
        How::Flag("slyShellFrag2"),
    ),
    C(
        "mask_shard_sly_3",
        Kind::MaskShard,
        "Room_shop",
        How::Flag("slyShellFrag3"),
    ),
    C(
        "mask_shard_sly_4",
        Kind::MaskShard,
        "Room_shop",
        How::Flag("slyShellFrag4"),
    ),
    C(
        "vessel_fragment_seer",
        Kind::VesselFragment,
        "RestingGrounds_07",
        How::Seer("dreamReward5"),
    ),
    C(
        "vessel_fragment_greenpath",
        Kind::VesselFragment,
        "Fungus1_13",
        How::Object("Vessel Fragment"),
    ),
    C(
        "vessel_fragment_city",
        Kind::VesselFragment,
        "Ruins2_09",
        How::Object("Vessel Fragment"),
    ),
    C(
        "vessel_fragment_crossroads",
        Kind::VesselFragment,
        "Crossroads_37",
        How::Object("Vessel Fragment"),
    ),
    C(
        "vessel_fragment_basin",
        Kind::VesselFragment,
        "Abyss_04",
        How::Object("Vessel Fragment"),
    ),
    C(
        "vessel_fragment_deepnest",
        Kind::VesselFragment,
        "Deepnest_38",
        How::Object("Vessel Fragment"),
    ),
    C(
        "vessel_fragment_stag_nest",
        Kind::VesselFragment,
        "Cliffs_03",
        How::Flag("vesselFragStagNest"),
    ),
    C(
        "vessel_fragment_sly_1",
        Kind::VesselFragment,
        "Room_shop",
        How::Flag("slyVesselFrag1"),
    ),
    C(
        "vessel_fragment_sly_2",
        Kind::VesselFragment,
        "Room_shop",
        How::Flag("slyVesselFrag2"),
    ),
    C(
        "pale_ore_basin",
        Kind::PaleOre,
        "Abyss_17",
        How::Object("Shiny Item Stand"),
    ),
    C(
        "pale_ore_crystal_peak",
        Kind::PaleOre,
        "Mines_34",
        How::Object("Shiny Item Stand"),
    ),
    C(
        "pale_ore_nosk",
        Kind::PaleOre,
        "Deepnest_32",
        How::Object("Shiny Item Stand"),
    ),
    C(
        "pale_ore_seer",
        Kind::PaleOre,
        "RestingGrounds_07",
        How::Seer("dreamReward3"),
    ),
    C(
        "pale_ore_grubs",
        Kind::PaleOre,
        "Crossroads_38",
        How::Grubs(31),
    ),
    C(
        "pale_ore_colosseum",
        Kind::PaleOre,
        "Room_Colosseum_Silver",
        How::Flag("colosseumSilverCompleted"),
    ),
    C(
        "charm_notch_shrumal_ogres",
        Kind::CharmNotch,
        "Fungus2_05",
        How::Flag("notchShroomOgres"),
    ),
    C(
        "charm_notch_fog_canyon",
        Kind::CharmNotch,
        "Fungus3_28",
        How::Flag("notchFogCanyon"),
    ),
    C(
        "charm_notch_colosseum",
        Kind::CharmNotch,
        "Room_Colosseum_Bronze",
        How::Flag("colosseumBronzeCompleted"),
    ),
    C(
        "charm_notch_grimm",
        Kind::CharmNotch,
        "Grimm_Main_Tent",
        How::Flag("gotGrimmNotch"),
    ),
    C(
        "charm_notch_salubra_1",
        Kind::CharmNotch,
        "Room_Charm_Shop",
        How::Flag("salubraNotch1"),
    ),
    C(
        "charm_notch_salubra_2",
        Kind::CharmNotch,
        "Room_Charm_Shop",
        How::Flag("salubraNotch2"),
    ),
    C(
        "charm_notch_salubra_3",
        Kind::CharmNotch,
        "Room_Charm_Shop",
        How::Flag("salubraNotch3"),
    ),
    C(
        "charm_notch_salubra_4",
        Kind::CharmNotch,
        "Room_Charm_Shop",
        How::Flag("salubraNotch4"),
    ),
    C(
        "simple_key_basin",
        Kind::SimpleKey,
        "Abyss_20",
        How::Object("Shiny Item Stand"),
    ),
    C(
        "simple_key_city",
        Kind::SimpleKey,
        "Ruins1_17",
        How::Object("Shiny Item"),
    ),
    C(
        "simple_key_lurker",
        Kind::SimpleKey,
        "GG_Lurker",
        How::Flag("gotLurkerKey"),
    ),
    C(
        "simple_key_sly",
        Kind::SimpleKey,
        "Room_shop",
        How::Flag("slySimpleKey"),
    ),
    C(
        "rancid_egg_grubs",
        Kind::RancidEgg,
        "Crossroads_38",
        How::Grubs(16),
    ),
    C(
        "rancid_egg_sheo",
        Kind::RancidEgg,
        "Fungus1_15",
        How::Object("Shiny Item"),
    ),
    C(
        "rancid_egg_fungal_core",
        Kind::RancidEgg,
        "Fungus2_29",
        How::Object("Shiny Item"),
    ),
    C(
        "rancid_egg_queens_gardens",
        Kind::RancidEgg,
        "Fungus3_34",
        How::Object("Egg Sac"),
    ),
    C(
        "rancid_egg_blue_lake",
        Kind::RancidEgg,
        "Crossroads_50",
        How::Object("Egg Sac"),
    ),
    C(
        "rancid_egg_crystal_peak_dive_entrance",
        Kind::RancidEgg,
        "Mines_01",
        How::Object("Egg Sac"),
    ),
    C(
        "rancid_egg_crystal_peak_dark_room",
        Kind::RancidEgg,
        "Mines_29",
        How::Object("Shiny Item"),
    ),
    C(
        "rancid_egg_crystal_peak_tall_room",
        Kind::RancidEgg,
        "Mines_20",
        How::Object("Egg Sac"),
    ),
    C(
        "rancid_egg_city_of_tears_left",
        Kind::RancidEgg,
        "Ruins1_05c",
        How::Object("Shiny Item"),
    ),
    C(
        "rancid_egg_city_of_tears_pleasure_house",
        Kind::RancidEgg,
        "Ruins_Elevator",
        How::Object("Shiny Item"),
    ),
    C(
        "rancid_egg_beasts_den",
        Kind::RancidEgg,
        "Deepnest_Spider_Town",
        How::Object("Egg Sac"),
    ),
    C(
        "rancid_egg_dark_deepnest",
        Kind::RancidEgg,
        "Deepnest_39",
        How::Object("Egg Sac"),
    ),
    C(
        "rancid_egg_weavers_den",
        Kind::RancidEgg,
        "Deepnest_45_v02",
        How::Object("Shiny Item"),
    ),
    C(
        "rancid_egg_near_quick_slash",
        Kind::RancidEgg,
        "Deepnest_East_14",
        How::Object("Egg Sac"),
    ),
    C(
        "rancid_egg_upper_kingdoms_edge",
        Kind::RancidEgg,
        "Deepnest_East_07",
        How::Object("Shiny Item (1)"),
    ),
    C(
        "rancid_egg_waterways_east",
        Kind::RancidEgg,
        "Waterways_07",
        How::Object("Egg Sac"),
    ),
    C(
        "rancid_egg_waterways_main",
        Kind::RancidEgg,
        "Waterways_02",
        How::Object("Egg Sac"),
    ),
    C(
        "rancid_egg_waterways_west_bluggsac",
        Kind::RancidEgg,
        "Waterways_04",
        How::Object("Egg Sac"),
    ),
    C(
        "rancid_egg_waterways_west_pickup",
        Kind::RancidEgg,
        "Waterways_04b",
        How::Object("Shiny Item"),
    ),
    C(
        "rancid_egg_tuk_defenders_crest",
        Kind::RancidEgg,
        "Waterways_03",
        How::Flag("tukDungEgg"),
    ),
    C(
        "rancid_egg_sly",
        Kind::RancidEgg,
        "Room_shop",
        How::Flag("slyRancidEgg"),
    ),
    C(
        "wanderers_journal_cliffs",
        Kind::WanderersJournal,
        "Cliffs_01",
        How::Object("Shiny Item (1)"),
    ),
    C(
        "wanderers_journal_greenpath_stag",
        Kind::WanderersJournal,
        "Fungus1_22",
        How::Object("Shiny Item"),
    ),
    C(
        "wanderers_journal_greenpath_lower",
        Kind::WanderersJournal,
        "Fungus1_11",
        How::Object("Shiny Item"),
    ),
    C(
        "wanderers_journal_fungal_wastes_thorns_gauntlet",
        Kind::WanderersJournal,
        "Fungus2_04",
        How::Object("Shiny Item"),
    ),
    C(
        "wanderers_journal_above_mantis_village",
        Kind::WanderersJournal,
        "Fungus2_17",
        How::Object("Shiny Item"),
    ),
    C(
        "wanderers_journal_crystal_peak_crawlers",
        Kind::WanderersJournal,
        "Mines_20",
        How::Object("Shiny Item (1)"),
    ),
    C(
        "wanderers_journal_resting_grounds_catacombs",
        Kind::WanderersJournal,
        "RestingGrounds_10",
        How::Object("Shiny Item"),
    ),
    C(
        "wanderers_journal_kings_station",
        Kind::WanderersJournal,
        "Ruins2_05",
        How::Object("Shiny Item"),
    ),
    C(
        "wanderers_journal_pleasure_house",
        Kind::WanderersJournal,
        "Ruins_Elevator",
        How::Object("Shiny Item (1)"),
    ),
    C(
        "wanderers_journal_city_storerooms",
        Kind::WanderersJournal,
        "Ruins1_28",
        How::Object("Shiny Item"),
    ),
    C(
        "wanderers_journal_ancient_basin",
        Kind::WanderersJournal,
        "Abyss_02",
        How::Object("Shiny Item"),
    ),
    C(
        "wanderers_journal_kingdoms_edge_entrance",
        Kind::WanderersJournal,
        "Deepnest_East_07",
        How::Object("Shiny Item"),
    ),
    C(
        "wanderers_journal_kingdoms_edge_camp",
        Kind::WanderersJournal,
        "Deepnest_East_13",
        How::Object("Shiny Item"),
    ),
    C(
        "wanderers_journal_kingdoms_edge_requires_dive",
        Kind::WanderersJournal,
        "Deepnest_East_18",
        How::Object("Shiny Item"),
    ),
    C(
        "hallownest_seal_crossroads_well",
        Kind::HallownestSeal,
        "Crossroads_01",
        How::Object("Shiny Item"),
    ),
    C(
        "hallownest_seal_grubs",
        Kind::HallownestSeal,
        "Crossroads_38",
        How::Grubs(23),
    ),
    C(
        "hallownest_seal_greenpath",
        Kind::HallownestSeal,
        "Fungus1_10",
        How::Object("Shiny Item"),
    ),
    C(
        "hallownest_seal_fog_canyon_west",
        Kind::HallownestSeal,
        "Fungus3_30",
        How::Object("Shiny Item"),
    ),
    C(
        "hallownest_seal_fog_canyon_east",
        Kind::HallownestSeal,
        "Fungus3_26",
        How::Object("Shiny Item"),
    ),
    C(
        "hallownest_seal_queens_station",
        Kind::HallownestSeal,
        "Fungus2_34",
        How::Object("Shiny Item"),
    ),
    C(
        "hallownest_seal_fungal_wastes_sporgs",
        Kind::HallownestSeal,
        "Fungus2_03",
        How::Object("Shiny Item"),
    ),
    C(
        "hallownest_seal_mantis_lords",
        Kind::HallownestSeal,
        "Fungus2_31",
        How::Object("Mantis Chest (1)"),
    ),
    C(
        "hallownest_seal_seer",
        Kind::HallownestSeal,
        "RestingGrounds_07",
        How::Seer("dreamReward1"),
    ),
    C(
        "hallownest_seal_resting_grounds_catacombs",
        Kind::HallownestSeal,
        "RestingGrounds_10",
        How::Object("Shiny Item (1)"),
    ),
    C(
        "hallownest_seal_kings_station",
        Kind::HallownestSeal,
        "Ruins2_08",
        How::Object("Shiny Item"),
    ),
    C(
        "hallownest_seal_city_rafters",
        Kind::HallownestSeal,
        "Ruins1_03",
        How::Object("Shiny Item"),
    ),
    C(
        "hallownest_seal_soul_sanctum",
        Kind::HallownestSeal,
        "Ruins1_32",
        How::Object("Shiny Item"),
    ),
    C(
        "hallownest_seal_watcher_knight",
        Kind::HallownestSeal,
        "Ruins2_03",
        How::Object("Shiny Item"),
    ),
    C(
        "hallownest_seal_deepnest_by_mantis_lords",
        Kind::HallownestSeal,
        "Deepnest_16",
        How::Object("Shiny Item"),
    ),
    C(
        "hallownest_seal_beasts_den",
        Kind::HallownestSeal,
        "Deepnest_Spider_Town",
        How::Object("Shiny Item"),
    ),
    C(
        "hallownest_seal_queens_gardens",
        Kind::HallownestSeal,
        "Fungus3_48",
        How::Object("Shiny Item"),
    ),
    C(
        "kings_idol_grubs",
        Kind::KingsIdol,
        "Crossroads_38",
        How::Grubs(38),
    ),
    C(
        "kings_idol_cliffs",
        Kind::KingsIdol,
        "Cliffs_01",
        How::Object("Shiny Item"),
    ),
    C(
        "kings_idol_crystal_peak",
        Kind::KingsIdol,
        "Mines_30",
        How::Object("Shiny Item Stand"),
    ),
    C(
        "kings_idol_glade_of_hope",
        Kind::KingsIdol,
        "RestingGrounds_08",
        How::Object("Shiny Item"),
    ),
    C(
        "kings_idol_dung_defender",
        Kind::KingsIdol,
        "Waterways_15",
        How::Object("Shiny Item Stand"),
    ),
    C(
        "kings_idol_great_hopper",
        Kind::KingsIdol,
        "Deepnest_East_08",
        How::Object("Shiny Item"),
    ),
    C(
        "kings_idol_pale_lurker",
        Kind::KingsIdol,
        "GG_Lurker",
        How::Object("Shiny Item"),
    ),
    C(
        "kings_idol_deepnest",
        Kind::KingsIdol,
        "Deepnest_33",
        How::Object("Shiny Item"),
    ),
    C(
        "arcane_egg_seer",
        Kind::ArcaneEgg,
        "RestingGrounds_07",
        How::Seer("dreamReward6"),
    ),
    C(
        "arcane_egg_lifeblood_core",
        Kind::ArcaneEgg,
        "Abyss_08",
        How::Object("Shiny Item (1)"),
    ),
    C(
        "arcane_egg_shade_cloak",
        Kind::ArcaneEgg,
        "Abyss_10",
        How::Object("Shiny Item"),
    ),
    C(
        "arcane_egg_birthplace",
        Kind::ArcaneEgg,
        "Abyss_15",
        How::Object("Shiny Item"),
    ),
    C(
        "whispering_root_crossroads",
        Kind::WhisperingRoot,
        "Crossroads_07",
        How::Root,
    ),
    C(
        "whispering_root_greenpath",
        Kind::WhisperingRoot,
        "Fungus1_13",
        How::Root,
    ),
    C(
        "whispering_root_leg_eater",
        Kind::WhisperingRoot,
        "Fungus2_33",
        How::Root,
    ),
    C(
        "whispering_root_mantis_village",
        Kind::WhisperingRoot,
        "Fungus2_17",
        How::Root,
    ),
    C(
        "whispering_root_deepnest",
        Kind::WhisperingRoot,
        "Deepnest_39",
        How::Root,
    ),
    C(
        "whispering_root_queens_gardens",
        Kind::WhisperingRoot,
        "Fungus3_11",
        How::Root,
    ),
    C(
        "whispering_root_kingdoms_edge",
        Kind::WhisperingRoot,
        "Deepnest_East_07",
        How::Root,
    ),
    C(
        "whispering_root_waterways",
        Kind::WhisperingRoot,
        "Abyss_01",
        How::Root,
    ),
    C(
        "whispering_root_city",
        Kind::WhisperingRoot,
        "Ruins1_17",
        How::Root,
    ),
    C(
        "whispering_root_resting_grounds",
        Kind::WhisperingRoot,
        "RestingGrounds_05",
        How::Root,
    ),
    C(
        "whispering_root_spirits_glade",
        Kind::WhisperingRoot,
        "RestingGrounds_08",
        How::Root,
    ),
    C(
        "whispering_root_crystal_peak",
        Kind::WhisperingRoot,
        "Mines_23",
        How::Root,
    ),
    C(
        "whispering_root_howling_cliffs",
        Kind::WhisperingRoot,
        "Cliffs_01",
        How::Root,
    ),
    C(
        "whispering_root_ancestral_mound",
        Kind::WhisperingRoot,
        "Crossroads_ShamanTemple",
        How::Root,
    ),
    C(
        "whispering_root_hive",
        Kind::WhisperingRoot,
        "Hive_02",
        How::Root,
    ),
    C(
        "grimmkin_flame_city_storerooms",
        Kind::GrimmkinFlame,
        "Ruins1_28",
        How::Flame,
    ),
    C(
        "grimmkin_flame_greenpath",
        Kind::GrimmkinFlame,
        "Fungus1_10",
        How::Flame,
    ),
    C(
        "grimmkin_flame_crystal_peak",
        Kind::GrimmkinFlame,
        "Mines_10",
        How::Flame,
    ),
    C(
        "grimmkin_flame_kings_pass",
        Kind::GrimmkinFlame,
        "Tutorial_01",
        How::Flame,
    ),
    C(
        "grimmkin_flame_resting_grounds",
        Kind::GrimmkinFlame,
        "RestingGrounds_06",
        How::Flame,
    ),
    C(
        "grimmkin_flame_kingdoms_edge",
        Kind::GrimmkinFlame,
        "Deepnest_East_03",
        How::Flame,
    ),
    C(
        "grimmkin_flame_fungal_core",
        Kind::GrimmkinFlame,
        "Fungus2_30",
        How::Flame,
    ),
    C(
        "grimmkin_flame_ancient_basin",
        Kind::GrimmkinFlame,
        "Abyss_02",
        How::Flame,
    ),
    C(
        "grimmkin_flame_hive",
        Kind::GrimmkinFlame,
        "Hive_03",
        How::Flame,
    ),
    C(
        "grimmkin_flame_brumm",
        Kind::GrimmkinFlame,
        "Room_spider_small",
        How::Flag("gotBrummsFlame"),
    ),
    C(
        "crossroads_map",
        Kind::Map,
        "Crossroads_33",
        How::Flag("mapCrossroads"),
    ),
    C(
        "greenpath_map",
        Kind::Map,
        "Fungus1_06",
        How::Flag("mapGreenpath"),
    ),
    C(
        "fog_canyon_map",
        Kind::Map,
        "Fungus3_25",
        How::Flag("mapFogCanyon"),
    ),
    C(
        "fungal_wastes_map",
        Kind::Map,
        "Fungus2_18",
        How::Flag("mapFungalWastes"),
    ),
    C(
        "deepnest_map",
        Kind::Map,
        "Deepnest_01b",
        How::Flag("mapDeepnest"),
    ),
    C(
        "ancient_basin_map",
        Kind::Map,
        "Abyss_04",
        How::Flag("mapAbyss"),
    ),
    C(
        "kingdoms_edge_map",
        Kind::Map,
        "Deepnest_East_03",
        How::Flag("mapOutskirts"),
    ),
    C(
        "city_of_tears_map",
        Kind::Map,
        "Ruins1_31",
        How::Flag("mapCity"),
    ),
    C(
        "royal_waterways_map",
        Kind::Map,
        "Waterways_09",
        How::Flag("mapWaterways"),
    ),
    C(
        "howling_cliffs_map",
        Kind::Map,
        "Cliffs_01",
        How::Flag("mapCliffs"),
    ),
    C(
        "crystal_peak_map",
        Kind::Map,
        "Mines_30",
        How::Flag("mapMines"),
    ),
    C(
        "queens_gardens_map",
        Kind::Map,
        "Fungus1_24",
        How::Flag("mapRoyalGardens"),
    ),
    C(
        "resting_grounds_map",
        Kind::Map,
        "RestingGrounds_09",
        How::Flag("mapRestingGrounds"),
    ),
    C(
        "dirtmouth_stag",
        Kind::Stag,
        "Room_Town_Stag_Station",
        How::Flag("openedTown"),
    ),
    C(
        "crossroads_stag",
        Kind::Stag,
        "Crossroads_47",
        How::Flag("openedCrossroads"),
    ),
    C(
        "greenpath_stag",
        Kind::Stag,
        "Fungus1_16_alt",
        How::Flag("openedGreenpath"),
    ),
    C(
        "queens_station_stag",
        Kind::Stag,
        "Fungus2_02",
        How::Flag("openedFungalWastes"),
    ),
    C(
        "queens_gardens_stag",
        Kind::Stag,
        "Fungus3_40",
        How::Flag("openedRoyalGardens"),
    ),
    C(
        "city_storerooms_stag",
        Kind::Stag,
        "Ruins1_29",
        How::Flag("openedRuins1"),
    ),
    C(
        "kings_station_stag",
        Kind::Stag,
        "Ruins2_08",
        How::Flag("openedRuins2"),
    ),
    C(
        "resting_grounds_stag",
        Kind::Stag,
        "RestingGrounds_09",
        How::Flag("openedRestingGrounds"),
    ),
    C(
        "distant_village_stag",
        Kind::Stag,
        "Deepnest_09",
        How::Flag("openedDeepnest"),
    ),
    C(
        "hidden_station_stag",
        Kind::Stag,
        "Abyss_22",
        How::Flag("openedHiddenStation"),
    ),
    C(
        "stag_nest_stag",
        Kind::Stag,
        "Cliffs_03",
        How::Flag("openedStagNest"),
    ),
];

#[cfg(feature = "schemas")]
pub const COLLECTIBLE_IDS: [&str; 202] = {
    let mut ids = [""; 202];
    let mut i = 0;
    while i < 202 {
        ids[i] = COLLECTIBLES[i].id;
        i += 1;
    }
    ids
};

/// The rooms each area map covers, as `PlayerData.InitMapBools` lists them
/// (decompiled game code; game facts): a room in this list is drawn only once
/// its area's map is bought. The index is into `AREA_MAPS`, which follows the
/// game's `MapBools` order. Rooms outside the list (houses, dream rooms,
/// cinematics) the game counts as mapped from the start.
pub const MAP_ROOMS: [(&str, usize); 334] = [
    ("Town", 0),
    ("Tutorial_01", 0),
    ("Crossroads_01", 1),
    ("Crossroads_02", 1),
    ("Crossroads_03", 1),
    ("Crossroads_04", 1),
    ("Crossroads_05", 1),
    ("Crossroads_06", 1),
    ("Crossroads_07", 1),
    ("Crossroads_08", 1),
    ("Crossroads_09", 1),
    ("Crossroads_10", 1),
    ("Crossroads_11_alt", 1),
    ("Crossroads_12", 1),
    ("Crossroads_13", 1),
    ("Crossroads_14", 1),
    ("Crossroads_15", 1),
    ("Crossroads_16", 1),
    ("Crossroads_18", 1),
    ("Crossroads_19", 1),
    ("Crossroads_21", 1),
    ("Crossroads_22", 1),
    ("Crossroads_25", 1),
    ("Crossroads_27", 1),
    ("Crossroads_30", 1),
    ("Crossroads_31", 1),
    ("Crossroads_33", 1),
    ("Crossroads_35", 1),
    ("Crossroads_36", 1),
    ("Crossroads_37", 1),
    ("Crossroads_38", 1),
    ("Crossroads_39", 1),
    ("Crossroads_40", 1),
    ("Crossroads_42", 1),
    ("Crossroads_43", 1),
    ("Crossroads_45", 1),
    ("Crossroads_46", 1),
    ("Crossroads_47", 1),
    ("Crossroads_48", 1),
    ("Crossroads_49", 1),
    ("Crossroads_52", 1),
    ("Fungus1_01", 2),
    ("Fungus1_01b", 2),
    ("Fungus1_02", 2),
    ("Fungus1_03", 2),
    ("Fungus1_04", 2),
    ("Fungus1_05", 2),
    ("Fungus1_06", 2),
    ("Fungus1_07", 2),
    ("Fungus1_08", 2),
    ("Fungus1_09", 2),
    ("Fungus1_09_b", 2),
    ("Fungus1_10", 2),
    ("Fungus1_11", 2),
    ("Fungus1_12", 2),
    ("Fungus1_13", 2),
    ("Fungus1_14", 2),
    ("Fungus1_14_b", 2),
    ("Fungus1_15", 2),
    ("Fungus1_16_alt", 2),
    ("Fungus1_17", 2),
    ("Fungus1_19", 2),
    ("Fungus1_20_v02", 2),
    ("Fungus1_21", 2),
    ("Fungus1_22", 2),
    ("Fungus1_25", 2),
    ("Fungus1_26", 2),
    ("Fungus1_29", 2),
    ("Fungus1_30", 2),
    ("Fungus1_31", 2),
    ("Fungus1_32", 2),
    ("Fungus1_34", 2),
    ("Fungus1_37", 2),
    ("Fungus1_Slug", 2),
    ("Fungus3_01", 3),
    ("Fungus3_02", 3),
    ("Fungus3_03", 3),
    ("Fungus3_24", 3),
    ("Fungus3_25", 3),
    ("Fungus3_25b", 3),
    ("Fungus3_26", 3),
    ("Fungus3_27", 3),
    ("Fungus3_28", 3),
    ("Fungus3_30", 3),
    ("Fungus3_35", 3),
    ("Fungus3_44", 3),
    ("Fungus3_47", 3),
    ("Deepnest_43", 4),
    ("Deepnest_43_b", 4),
    ("Fungus1_23", 4),
    ("Fungus1_24", 4),
    ("Fungus3_04", 4),
    ("Fungus3_05", 4),
    ("Fungus3_08", 4),
    ("Fungus3_10", 4),
    ("Fungus3_11", 4),
    ("Fungus3_13", 4),
    ("Fungus3_21", 4),
    ("Fungus3_22", 4),
    ("Fungus3_22_b", 4),
    ("Fungus3_23", 4),
    ("Fungus3_23_b", 4),
    ("Fungus3_34", 4),
    ("Fungus3_39", 4),
    ("Fungus3_40", 4),
    ("Fungus3_48", 4),
    ("Fungus3_48_bot", 4),
    ("Fungus3_48_left", 4),
    ("Fungus3_48_top", 4),
    ("Fungus3_49", 4),
    ("Fungus3_50", 4),
    ("Deepnest_01", 5),
    ("Fungus2_01", 5),
    ("Fungus2_02", 5),
    ("Fungus2_03", 5),
    ("Fungus2_04", 5),
    ("Fungus2_05", 5),
    ("Fungus2_06", 5),
    ("Fungus2_07", 5),
    ("Fungus2_08", 5),
    ("Fungus2_09", 5),
    ("Fungus2_10", 5),
    ("Fungus2_11", 5),
    ("Fungus2_12", 5),
    ("Fungus2_13", 5),
    ("Fungus2_14", 5),
    ("Fungus2_14_b", 5),
    ("Fungus2_14_c", 5),
    ("Fungus2_15", 5),
    ("Fungus2_17", 5),
    ("Fungus2_18", 5),
    ("Fungus2_19", 5),
    ("Fungus2_20", 5),
    ("Fungus2_21", 5),
    ("Fungus2_23", 5),
    ("Fungus2_26", 5),
    ("Fungus2_28", 5),
    ("Fungus2_29", 5),
    ("Fungus2_29_b", 5),
    ("Fungus2_30", 5),
    ("Fungus2_31", 5),
    ("Fungus2_32", 5),
    ("Fungus2_33", 5),
    ("Fungus2_34", 5),
    ("Crossroads_49b", 6),
    ("Ruins1_01", 6),
    ("Ruins1_02", 6),
    ("Ruins1_03", 6),
    ("Ruins1_04", 6),
    ("Ruins1_05", 6),
    ("Ruins1_05b", 6),
    ("Ruins1_05c", 6),
    ("Ruins1_06", 6),
    ("Ruins1_09", 6),
    ("Ruins1_17", 6),
    ("Ruins1_18", 6),
    ("Ruins1_18_b", 6),
    ("Ruins1_23", 6),
    ("Ruins1_24", 6),
    ("Ruins1_25", 6),
    ("Ruins1_27", 6),
    ("Ruins1_28", 6),
    ("Ruins1_29", 6),
    ("Ruins1_30", 6),
    ("Ruins1_31", 6),
    ("Ruins1_31_top", 6),
    ("Ruins1_31_top_2", 6),
    ("Ruins1_31b", 6),
    ("Ruins1_32", 6),
    ("Ruins2_01", 6),
    ("Ruins2_01_b", 6),
    ("Ruins2_03", 6),
    ("Ruins2_03b", 6),
    ("Ruins2_04", 6),
    ("Ruins2_05", 6),
    ("Ruins2_06", 6),
    ("Ruins2_07", 6),
    ("Ruins2_07_left", 6),
    ("Ruins2_07_right", 6),
    ("Ruins2_08", 6),
    ("Ruins2_09", 6),
    ("Ruins2_10_b", 6),
    ("Ruins2_11", 6),
    ("Ruins2_11_b", 6),
    ("Ruins2_Watcher_Room", 6),
    ("Ruins_Bathhouse", 6),
    ("Ruins_Elevator", 6),
    ("Abyss_01", 7),
    ("Abyss_02", 7),
    ("Waterways_01", 7),
    ("Waterways_02", 7),
    ("Waterways_02b", 7),
    ("Waterways_03", 7),
    ("Waterways_04", 7),
    ("Waterways_04_part_b", 7),
    ("Waterways_04b", 7),
    ("Waterways_05", 7),
    ("Waterways_06", 7),
    ("Waterways_07", 7),
    ("Waterways_08", 7),
    ("Waterways_09", 7),
    ("Waterways_12", 7),
    ("Waterways_13", 7),
    ("Waterways_14", 7),
    ("Waterways_15", 7),
    ("Mines_01", 8),
    ("Mines_02", 8),
    ("Mines_03", 8),
    ("Mines_04", 8),
    ("Mines_05", 8),
    ("Mines_06", 8),
    ("Mines_07", 8),
    ("Mines_10", 8),
    ("Mines_11", 8),
    ("Mines_13", 8),
    ("Mines_16", 8),
    ("Mines_17", 8),
    ("Mines_18", 8),
    ("Mines_19", 8),
    ("Mines_20", 8),
    ("Mines_20_b", 8),
    ("Mines_23", 8),
    ("Mines_24", 8),
    ("Mines_25", 8),
    ("Mines_28", 8),
    ("Mines_28_b", 8),
    ("Mines_29", 8),
    ("Mines_30", 8),
    ("Mines_31", 8),
    ("Mines_32", 8),
    ("Mines_34", 8),
    ("Mines_36", 8),
    ("Mines_37", 8),
    ("Abyss_03_b", 9),
    ("Deepnest_01b", 9),
    ("Deepnest_02", 9),
    ("Deepnest_03", 9),
    ("Deepnest_09", 9),
    ("Deepnest_10", 9),
    ("Deepnest_14", 9),
    ("Deepnest_16", 9),
    ("Deepnest_17", 9),
    ("Deepnest_26", 9),
    ("Deepnest_26b", 9),
    ("Deepnest_30", 9),
    ("Deepnest_30_b", 9),
    ("Deepnest_31", 9),
    ("Deepnest_32", 9),
    ("Deepnest_33", 9),
    ("Deepnest_34", 9),
    ("Deepnest_35", 9),
    ("Deepnest_36", 9),
    ("Deepnest_37", 9),
    ("Deepnest_38", 9),
    ("Deepnest_39", 9),
    ("Deepnest_40", 9),
    ("Deepnest_41", 9),
    ("Deepnest_41_b", 9),
    ("Deepnest_42", 9),
    ("Deepnest_44", 9),
    ("Deepnest_44_b", 9),
    ("Fungus2_25", 9),
    ("Room_Mask_maker", 9),
    ("Cliffs_01", 10),
    ("Cliffs_01_b", 10),
    ("Cliffs_02", 10),
    ("Cliffs_02_b", 10),
    ("Cliffs_04", 10),
    ("Cliffs_05", 10),
    ("Cliffs_06", 10),
    ("Cliffs_06_b", 10),
    ("Fungus1_28", 10),
    ("Fungus1_28_b", 10),
    ("Abyss_03_c", 11),
    ("Deepnest_East_01", 11),
    ("Deepnest_East_02", 11),
    ("Deepnest_East_02b", 11),
    ("Deepnest_East_03", 11),
    ("Deepnest_East_04", 11),
    ("Deepnest_East_06", 11),
    ("Deepnest_East_07", 11),
    ("Deepnest_East_08", 11),
    ("Deepnest_East_09", 11),
    ("Deepnest_East_09_b", 11),
    ("Deepnest_East_10", 11),
    ("Deepnest_East_11", 11),
    ("Deepnest_East_12", 11),
    ("Deepnest_East_13", 11),
    ("Deepnest_East_14", 11),
    ("Deepnest_East_15", 11),
    ("Deepnest_East_16", 11),
    ("Deepnest_East_18", 11),
    ("Deepnest_East_Hornet", 11),
    ("Deepnest_East_Hornet_b", 11),
    ("Hive_01", 11),
    ("Hive_02", 11),
    ("Hive_03", 11),
    ("Hive_03_b", 11),
    ("Hive_03_c", 11),
    ("Hive_04", 11),
    ("Hive_04_b", 11),
    ("Hive_05", 11),
    ("Crossroads_46b", 12),
    ("Crossroads_50", 12),
    ("RestingGrounds_02", 12),
    ("RestingGrounds_04", 12),
    ("RestingGrounds_05", 12),
    ("RestingGrounds_06", 12),
    ("RestingGrounds_08", 12),
    ("RestingGrounds_09", 12),
    ("RestingGrounds_10", 12),
    ("RestingGrounds_10_b", 12),
    ("RestingGrounds_10_c", 12),
    ("RestingGrounds_10_d", 12),
    ("RestingGrounds_12", 12),
    ("RestingGrounds_17", 12),
    ("Ruins2_10", 12),
    ("Abyss_03", 13),
    ("Abyss_04", 13),
    ("Abyss_05", 13),
    ("Abyss_06_Core", 13),
    ("Abyss_06_Core_b", 13),
    ("Abyss_08", 13),
    ("Abyss_09", 13),
    ("Abyss_10", 13),
    ("Abyss_12", 13),
    ("Abyss_16", 13),
    ("Abyss_17", 13),
    ("Abyss_18", 13),
    ("Abyss_18_b", 13),
    ("Abyss_19", 13),
    ("Abyss_20", 13),
    ("Abyss_21", 13),
    ("Abyss_22", 13),
];
