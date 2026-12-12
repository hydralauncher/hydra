//! Name tables. Engine names are stored as their string id, so the tables
//! keep the text and hash it at compile time.

use crate::formats::nd_save::sid;

pub const CHAPTERS: [&str; 12] = [
    "Hometown",
    "The Quarantine Zone",
    "The Outskirts",
    "Bill's Town",
    "Pittsburgh",
    "The Suburbs",
    "Tommy's Dam",
    "The University",
    "Lakeside Resort",
    "Bus Depot",
    "The Firefly Lab",
    "Jackson",
];

/// Main story sections in play order with their chapter index. The save's
/// section index counts these; one past the end means the story is done.
pub const SECTIONS: [(u8, &str); 29] = [
    (0, "Prologue"),
    (1, "20 Years Later"),
    (1, "Beyond The Wall"),
    (1, "The Slums"),
    (1, "The Cargo"),
    (2, "Outside"),
    (2, "Downtown"),
    (2, "Museum"),
    (2, "The Capitol Building"),
    (3, "The Woods"),
    (3, "Safehouse"),
    (3, "Graveyard"),
    (3, "High School Escape"),
    (4, "Alone and Forsaken"),
    (4, "Hotel Lobby"),
    (4, "Financial District"),
    (4, "Escape the City"),
    (5, "Sewers"),
    (5, "Suburbs"),
    (6, "Hydroelectric Dam"),
    (6, "Ranch House"),
    (7, "Go Big Horns"),
    (7, "Science Building"),
    (8, "The Hunt"),
    (8, "Cabin Resort"),
    (9, "Highway Exit"),
    (9, "Underground Tunnel"),
    (10, "The Hospital"),
    (11, "Epilogue"),
];

pub const LEFT_BEHIND_SECTIONS: [&str; 6] = [
    "Back in a Flash",
    "Mallrats",
    "So Close",
    "Fun and Games",
    "The Enemy of My Enemy",
    "Escape from Liberty Gardens",
];

/// Difficulty ids on the 0-5 scale the per-axis settings and the completion
/// records use.
pub const DIFFICULTY_SCALE: [&str; 6] = [
    "very_light",
    "light",
    "moderate",
    "hard",
    "survivor",
    "grounded",
];

pub const DIFFICULTY_IDS: [&str; 7] = [
    "very_light",
    "light",
    "moderate",
    "hard",
    "survivor",
    "grounded",
    "custom",
];

/// `game-difficulty-v2` names.
pub const DIFFICULTY_NAMES: [(u64, &str); 7] = [
    (sid("DIFFICULTY_ULTRA_EASY"), "very_light"),
    (sid("DIFFICULTY_EASY"), "light"),
    (sid("DIFFICULTY_NORMAL"), "moderate"),
    (sid("DIFFICULTY_HARD"), "hard"),
    (sid("DIFFICULTY_ULTRA_HARD"), "survivor"),
    (sid("DIFFICULTY_GROUNDED"), "grounded"),
    (sid("DIFFICULTY_CUSTOM"), "custom"),
];

/// The 29 trophies in the order of the save's trophy bit masks, with their
/// Steam API names (from the game's public Steam schema).
pub const ACHIEVEMENTS: [(&str, &str); 29] = [
    ("0cc86a431a4a8154", "it_cant_be_for_nothing"),
    ("284b17b75ee9e837", "no_matter_what"),
    ("d8be398c779c55da", "dont_go"),
    ("09a57ae84324b621", "look_for_the_light"),
    ("0cb661f85a2415f9", "endure_and_survive"),
    ("8b77f28f25db173c", "chronicles"),
    ("8e2d13fc783f696f", "getting_to_know_you"),
    ("48d13f3e8665916e", "thats_all_i_got"),
    ("429d91ec6e991fa7", "something_to_fight_for"),
    ("2c22acdebba9a201", "combat_ready"),
    ("50acf882e84c2895", "master_of_unlocking"),
    ("5843b084be7082dc", "prepared_for_the_worst"),
    ("60dbb44ccacb0121", "sticky_fingers"),
    ("33d7ce435071bec5", "sharpest_tool_in_the_shed"),
    ("981b469d0676aa7b", "build_em_up_break_em_down"),
    ("71d5d57326f5b8f1", "fallen_firefly"),
    ("2143304396bed9b2", "self_help"),
    ("d6637d641c0a684f", "savage_starlight_fan"),
    ("5d6eea83aff89166", "geared_up"),
    ("44d4de56b74c610b", "in_memoriam"),
    ("c87c609f99e09e9e", "lights_out"),
    ("fb3aefb32ef01d3f", "waterlogged"),
    ("628588a6ffd82ada", "left_hanging"),
    ("f6bbd883545b7634", "whos_a_good_boy"),
    ("b1c7582cb4bdbe80", "nobodys_perfect"),
    ("2a0b62cab5f059d9", "brick_master"),
    ("0461a39547e3a2a3", "angel_knives"),
    ("80b0d9d2f5a006fa", "skillz"),
    ("af668020bf9cc65b", "live_bait"),
];

/// Steam stats: the API name is the hex string id of a profile stat. Each
/// with our id and the maximum the Steam schema sets.
pub const STEAM_STATS: [(u64, &str, i64); 26] = [
    (0x9321_aa94_785c_72da, "all_trophies", 1),
    (0x1ace_987a_cf00_f80e, "finish_main_story", 1),
    (0xc2c3_81be_e6b8_7f65, "finish_left_behind", 1),
    (0x1e59_f910_d9b8_9038, "firefly_pendants", 30),
    (0x97e9_f69b_3b05_1cf1, "comics", 13),
    (0x6b26_7c72_32cb_b1fc, "artifacts", 97),
    (0x30bf_1bb4_14c3_c9dc, "optional_conversations", 54),
    (0x1df4_1173_1c62_35e4, "jokes", 3),
    (0x9ba1_0aa8_b8ab_b298, "training_manuals", 12),
    (0x8bb1_f051_49da_f973, "weapon_fully_upgraded", 1),
    (0xfc2c_90f6_7ddf_6b91, "shiv_doors", 13),
    (0xdca4_ba91_db9d_0d2a, "workbenches", 11),
    (0xc3f5_bf7a_c86c_b732, "safes", 1),
    (0x6b89_864b_6f44_3bbf, "workbench_tools", 5),
    (0xea74_535d_f842_2205, "melee_upgraded_and_broken", 5),
    (0x00c4_6f10_48fe_5db2, "items_crafted", 6),
    (0x6608_4073_4184_9a80, "franks_note", 1),
    (0xc644_fffa_0e20_d306, "spotlight_generator", 1),
    (0xe94a_4298_9293_0d3c, "sewer_ride", 1),
    (0x9aa7_1899_6f9f_5eee, "ellie_left_hanging", 1),
    (0x2576_e6cf_bdd4_b706, "pet_buckley", 1),
    (0x6091_4da9_8059_36c0, "arcade_game", 1),
    (0xdc51_4261_a303_2b8e, "brick_contest", 1),
    (0xa83f_dffc_722e_d4a8, "black_fang", 1),
    (0x0ba6_e05b_4285_d77b, "water_gun_fight", 1),
    (0x6872_c76a_f30e_1493, "live_bait", 1),
];

/// Slot stat for shiv doors opened; Steam reads the same id from the profile.
pub const SHIV_DOORS_STAT: u64 = 0xfc2c_90f6_7ddf_6b91;

/// Named stats in a slot's stat table (and, for some, the profile's).
pub const STAT_NAMES: &[&str] = &[
    "time-playing",
    "time-standing-still",
    "time-in-air",
    "time-running",
    "time-sprinting",
    "time-moving",
    "time-crouched-moving",
    "time-crouched-sprinting",
    "time-crouched-still",
    "time-other-states",
    "time-hit-offscreen",
    "time-not-marked",
    "time-since-shoulder-swap",
    "time-since-blindfire",
    "time-since-grenade-blindfire",
    "distance-running",
    "distance-driving",
    "kill-total",
    "kill-no-death-chain",
    "kill-no-death-chain-max",
    "kill-vehicle",
    "kill-swimming",
    "kill-melee",
    "kill-melee-chain",
    "kill-melee-chain-max",
    "kill-melee-stealth",
    "kill-melee-stealth-chain",
    "kill-melee-stealth-chain-max",
    "kill-melee-armored",
    "kill-melee-buddy",
    "kill-melee-strangle",
    "kill-machete-stealth",
    "kill-bow-stealth",
    "kill-stealth-stalker",
    "kill-gun-combat",
    "kill-headshot",
    "kill-headshot-chain",
    "kill-headshot-max-chain",
    "kill-rifle-bolt-headshot",
    "kill-run-n-gun",
    "kill-sidearm-chain",
    "kill-shotgun-pump-multi",
    "kill-no-auto-reload-chain",
    "kill-explosion",
    "kill-explosion-multi",
    "kill-explosion-max-at-once",
    "kill-flamethrower-multi",
    "kill-grenade-count",
    "kill-dynamite-count",
    "kill-butane-tank-count",
    "kill-molotov",
    "kill-molotov-multi",
    "kill-nail-bomb",
    "kill-nail-bomb-multi",
    "kill-pipe",
    "kill-pipe-consecutive",
    "kill-rethrow",
    "kill-rethrow-multi",
    "kill-shiv",
    "kill-shiv-infected-consecutive",
    "kill-upgrade-melee-consecutive",
    "kill-human-shield",
    "kill-human-shield-execute",
    "kill-consecutive-human-shield",
    "kill-seq-gun-melee-alt",
    "kill-seq-grenade-launcher",
    "kill-seq-rushing-roulette",
    "kill-seq-run-the-table",
    "death-count",
    "task-death-count",
    "hit-ratio",
    "shots-fired",
    "shots-fired-hanging",
    "shots-hit",
    "shots-hit-headshot",
    "blindfire-shots-fired",
    "blindfire-shots-fired-cover",
    "blindfire-ground",
    "blindfire-air",
    "blindfire-rehints",
    "grenade-blindfire-rehints",
    "unzoomed-sniper-shots",
    "zoom-count",
    "zoom-rehints",
    "reload-count",
    "gun-side-switch-count",
    "switched-weapon-count",
    "throw-grenade-count",
    "npc-drop-grenade",
    "evade-laser-count",
    "melee-counters-success",
    "melee-counters-failure",
    "melee-grab-break-success",
    "melee-grab-break-failure",
    "damage-taken",
    "pickup",
    "pickup-ammo-count",
    "roll-pickup-chain",
    "propane-tank",
    "propane-tank-drop",
    "pistol-uber",
    "sniper-rifle-bolt",
    "rocket-launcher",
    "heavy-weapon-basic",
    "grenade-basic",
    "game-hint",
    "finish-game",
    "crafted-recipe-all-items",
    "crafted-recipe-bomb",
    "crafted-recipe-health-kit",
    "crafted-recipe-melee-weapon",
    "crafted-recipe-molotov",
    "crafted-recipe-shiv",
    "crafted-recipe-smoke-bomb",
    "player-unlocked-upgrades-page?",
    "hint-l3-prompt-tutorialized?",
    "hun-checkpoint-bookstore",
    "kill-total-profile",
    "trophy-craft-everything",
    "trophy-finish-game",
    "trophy-finish-grounded",
    "trophy-finish-permadeath",
    "trophy-pendants-found",
    "trophy-artifacts-found",
    "trophy-comics-found",
    "trophy-manuals-found",
    "trophy-all-workbench-tools",
    "trophy-collectibles-found",
    "use-every-weapon",
    "pick-up-artifact",
    "pick-up-note",
    "kill-vehicle-rope",
    "pick-up-artifact-all",
    "pick-up-journal-entry",
    "pick-up-journal-entry-all",
    "pick-up-conversation",
    "pick-up-conversation-all",
    "shiv-doors-found",
    "safes-found",
    "workbenches-found",
    "optional-convos-found-1",
    "optional-convos-found-2",
    "optional-convos-found-3",
    "jokes-found",
    "trophy-complete-skill-tree",
    "trophy-find-all-guns",
    "trophy-first-weapon-upgrade",
    "trophy-fully-upgrade-all-guns",
    // Found by hashing names built from the game's string-id list.
    "backpack-opened",
    "bil-get-guns-load",
    "bil-mainstreet-central-load",
    "bil-residential-backyards-load",
    "bills-complete",
    "buddy-death-count",
    "combat-audio-tutorial",
    "combat-distraction-tutorial",
    "distraction-tutorialized?",
    "dlc-beat-arcade",
    "dlc-conversation-all",
    "dlc-win-waterfight",
    "enter-cover-count",
    "halloween-mask",
    "health-kit-crafting-tutorial",
    "hom-clock-minutes",
    "hun-camp-toystore-load",
    "hun-hotel-all-load",
    "hunter-city-complete",
    "journal-opened",
    "kill-blind-fire",
    "kill-bloater-close",
    "kill-bow-range",
    "kill-hanging-cover",
    "kill-headshot-rope",
    "kill-melee-kick",
    "kill-melee-vertical",
    "kill-upgrade-melee",
    "lab-complete",
    "lab-floor1-load",
    "lak-ellie-escape-load",
    "lakeside-complete",
    "main-menu-sunset",
    "mal-done-reload-tutorial",
    "mal-intro-load",
    "mil-escape-alley-load",
    "mil-rooftop-start-load",
    "military-city-complete",
    "open-shiv-door-all",
    "outskirts-complete",
    "pick-up-treasure",
    "pistol-auto",
    "pistol-sniper",
    "player-found-parts",
    "player-holster-tts-tutorial",
    "player-options-tutorial",
    "run-cover-count",
    "sam-robot",
    "sniper-rifle-auto",
    "sub-exploration-load",
    "suburbs-complete",
    "time-driving",
    "time-in-cinematics",
    "time-in-cover",
    "tommys-dam-complete",
    "tool-level-tutorialized?",
    "university-complete",
    "weapon-upgrade-full-all",
    "wild-combat-kills-complete",
    "wild-complete",
    "wild-giraffe-load",
    "wild-tunnel-load",
];

/// Stat name families with a number suffix.
pub const STAT_FAMILIES: [(&str, u8); 6] = [
    ("optional-conversation-", 64),
    ("dlc-optional-conversation-", 32),
    ("lakeside-mine-window-broken-", 16),
    ("open-shiv-door-", 16),
    ("joke-section-", 8),
    ("tutorial-message-", 8),
];

/// Bits of Joel's `playerUpgrades.bits` that are skill levels bought with
/// supplements. The game sells 15 levels (Maximum Health 2, Listen Mode
/// Distance 3, Crafting Speed 3, Healing Speed 3, Weapon Sway 2, Shiv
/// Master 2). Which bit is which skill is not stored anywhere we can read:
/// the order comes from game data, not from the menu.
pub const JOEL_SKILL_BITS: [u8; 15] = [0, 3, 4, 5, 6, 14, 15, 19, 20, 21, 22, 23, 26, 27, 28];

/// Bits of Joel's `playerUpgrades.bits` that a training manual sets, with
/// the manual's id. Matched against the manual items Joel carries; the
/// bomb and smoke bomb manuals were always found together, so their two
/// bit pairs stay unresolved.
pub const JOEL_MANUAL_BITS: [(u8, &str); 12] = [
    (1, "shiv-1"),
    (2, "shiv-2"),
    (7, "health-kit-1"),
    (8, "health-kit-2"),
    (10, "molotov-2"),
    (11, "molotov-1"),
    (12, "bomb-or-smoke-bomb-1"),
    (13, "bomb-or-smoke-bomb-2"),
    (17, "bomb-or-smoke-bomb-1"),
    (18, "bomb-or-smoke-bomb-2"),
    (24, "melee-1"),
    (25, "melee-2"),
];

/// Bits set when Joel first gets his backpack; their meaning is not known.
pub const JOEL_STARTING_BITS: [u8; 2] = [9, 16];

/// Training manuals in the order of their collectible bits (114-125): our
/// id and the in-game title. Ids follow the manual item names
/// (`treasure-training-manual-*`); titles from the Last of Us wiki.
pub const TRAINING_MANUALS: [(&str, &str); 12] = [
    ("health-kit-1", "Health: Splinting"),
    ("health-kit-2", "Health: Sterilization"),
    ("shiv-1", "Shiv: Sharpening"),
    ("shiv-2", "Shiv: Reinforcement"),
    ("melee-1", "Melee: Knots"),
    ("melee-2", "Melee: Techniques"),
    ("molotov-1", "Molotov: Construction"),
    ("molotov-2", "Molotov: Deployment"),
    ("bomb-1", "Bomb: Containment"),
    ("bomb-2", "Bomb: Shrapnel"),
    ("smoke-bomb-1", "Smoke: Chemistry"),
    ("smoke-bomb-2", "Smoke: Shaping"),
];

/// The title of a training manual id.
pub fn manual_title(manual: &str) -> Option<&'static str> {
    TRAINING_MANUALS
        .iter()
        .find(|(id, _)| *id == manual)
        .map(|(_, title)| *title)
}

/// Inventory, weapon and recipe names seen in saves.
pub const ITEM_NAMES: &[&str] = &[
    "t1x-joel-fists",
    "t1x-recorder",
    "t1x-pistol-9mm",
    "t1x-pistol-revolver",
    "t1x-pistol-shotgun",
    "t1x-pistol-uber",
    "t1x-pistol-ellie",
    "t1x-rifle-bolt",
    "t1x-rifle-bolt-m24",
    "t1x-rifle-sub-mounted",
    "t1x-shotgun-pump",
    "t1x-bow",
    "t1x-bow-ellie",
    "t1x-flamethrower",
    "t1x-super-soaker",
    "pistol-revolver-hunter",
    "shotgun-pump-hunter",
    "t1x-ammo-9mm",
    "t1x-ammo-revolver",
    "t1x-ammo-rifle",
    "t1x-ammo-shotgun",
    "t1x-ammo-pistol-shotgun",
    "t1x-ammo-pistol-uber",
    "t1x-ammo-assault-rifle",
    "t1x-ammo-arrow",
    "t1x-ammo-arrow-classic",
    "t1x-ammo-flamethrower",
    "t1x-ammo-water",
    "t1x-lead-pipe",
    "t1x-two-by-four",
    "t1x-baseball-bat",
    "t1x-hatchet",
    "t1x-machete",
    "t1x-switchblade",
    "t1x-brick",
    "t1x-bottle",
    "t1x-shiv",
    "t1x-shiv-upgrade",
    "t1x-molotov",
    "t1x-nail-bomb",
    "t1x-smoke-bomb",
    "t1x-health-kit",
    "t1x-alcohol",
    "t1x-rag",
    "t1x-blade",
    "t1x-binding",
    "t1x-explosive",
    "t1x-sugar",
    "t1x-parts",
    "t1x-player-upgrade-supplements",
    "tool-level",
    "gas-canister-full",
    "recipe-t1x-health-kit",
    "recipe-t1x-molotov",
    "recipe-t1x-shiv",
    "recipe-t1x-smoke-bomb",
    "recipe-t1x-nail-bomb",
    "recipe-melee-upgrade",
    "treasure-training-manual-health-kit-1",
    "treasure-training-manual-health-kit-2",
    "treasure-training-manual-melee-upgrade-1",
    "treasure-training-manual-melee-upgrade-2",
    "treasure-training-manual-molotov-1",
    "treasure-training-manual-molotov-2",
    "treasure-training-manual-shiv-1",
    "treasure-training-manual-shiv-2",
    "treasure-training-manual-bomb-1",
    "treasure-training-manual-smoke-bomb-1",
    "t1x-ammo-box-b",
    "t1x-all-pickups",
    "t1x-all-ammo-pickups",
];

/// Settings that change how hard the game plays, with our id. A save with
/// any of them on is not comparable with one without.
pub const ASSISTS: [(&str, &str); 22] = [
    ("lock-on", "lock_on_aim"),
    ("auto-aim", "auto_aim"),
    ("auto-aim-throwables", "auto_aim_throwables"),
    ("invisible-while-prone", "invisible_while_prone"),
    ("infinite-breath", "infinite_breath"),
    ("slow-motion", "slow_motion"),
    ("slow-motion-on", "slow_motion_on"),
    ("skip-puzzle-option", "skip_puzzles"),
    ("no-enemy-flank", "no_enemy_flank"),
    ("reduced-enemy-accuracy-enabled", "reduced_enemy_accuracy"),
    (
        "reduced-enemy-perception-enabled",
        "reduced_enemy_perception",
    ),
    ("ally-auto-escape", "ally_auto_escape"),
    ("no-hostage-escape", "no_hostage_escape"),
    ("accessibility-combat-tuning-enabled", "combat_tuning"),
    ("navigation-assistance", "navigation_assistance"),
    ("auto-traversal", "auto_traversal"),
    ("auto-collect", "auto_collect"),
    ("aiming-melee-enabled", "aiming_melee"),
    ("melee-auto-combos", "melee_auto_combos"),
    ("evasive-dodge-enabled", "evasive_dodge"),
    ("ledge-guard", "ledge_guard"),
    ("minigame-accessibility", "minigame_accessibility"),
];

pub fn achievement_id(index: usize) -> Option<&'static str> {
    ACHIEVEMENTS.get(index).map(|(_, id)| *id)
}

pub fn achievement_by_api_name(api: &str) -> Option<&'static str> {
    ACHIEVEMENTS
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(api))
        .map(|(_, id)| *id)
}

pub fn steam_stat(id: u64) -> Option<(&'static str, i64)> {
    STEAM_STATS
        .iter()
        .find(|(key, _, _)| *key == id)
        .map(|(_, name, max)| (*name, *max))
}

pub fn difficulty_name(id: u64) -> Option<&'static str> {
    DIFFICULTY_NAMES
        .iter()
        .find(|(key, _)| *key == id)
        .map(|(_, name)| *name)
}

pub fn item_name(id: u64) -> Option<&'static str> {
    ITEM_NAMES.iter().copied().find(|name| sid(name) == id)
}

/// Names for stat ids: the fixed list plus the numbered families, hashed
/// once per parse.
pub struct StatNames {
    names: Vec<StatName>,
}

/// Id, name, and for an optional conversation whether it is from Left
/// Behind and its number.
type StatName = (u64, String, Option<(bool, u8)>);

impl StatNames {
    pub fn new() -> Self {
        let mut names: Vec<StatName> = STAT_NAMES
            .iter()
            .map(|name| (sid(name), (*name).to_owned(), None))
            .collect();
        for (prefix, count) in STAT_FAMILIES {
            for number in 1..=count {
                let name = format!("{prefix}{number}");
                let conversation = match prefix {
                    "optional-conversation-" => Some((false, number)),
                    "dlc-optional-conversation-" => Some((true, number)),
                    _ => None,
                };
                names.push((sid(&name), name, conversation));
            }
        }
        Self { names }
    }

    pub fn name(&self, id: u64) -> Option<&str> {
        self.names
            .iter()
            .find(|(key, _, _)| *key == id)
            .map(|(_, name, _)| name.as_str())
    }

    /// For an `optional-conversation-N` or `dlc-optional-conversation-N`
    /// stat: whether it is from Left Behind, and N.
    pub fn conversation(&self, id: u64) -> Option<(bool, u8)> {
        self.names
            .iter()
            .find(|(key, _, _)| *key == id)
            .and_then(|(_, _, number)| *number)
    }
}
