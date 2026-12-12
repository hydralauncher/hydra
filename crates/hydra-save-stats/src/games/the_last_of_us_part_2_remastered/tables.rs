//! Name tables. Engine names are stored as their string id, so the tables
//! keep the text and hash it at compile time.

use crate::formats::nd_save::sid;

/// Difficulty ids on the 0-5 scale the per-axis settings, the completion
/// records and the No Return run records use.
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
const DIFFICULTY_NAMES: [(u64, &str); 7] = [
    (sid("DIFFICULTY_ULTRA_EASY"), "very_light"),
    (sid("DIFFICULTY_EASY"), "light"),
    (sid("DIFFICULTY_NORMAL"), "moderate"),
    (sid("DIFFICULTY_HARD"), "hard"),
    (sid("DIFFICULTY_ULTRA_HARD"), "survivor"),
    (sid("DIFFICULTY_GROUNDED"), "grounded"),
    (sid("DIFFICULTY_CUSTOM"), "custom"),
];

/// The 45 achievements in the game's Steam schema order, which is also the
/// bit order of a save's `trophies` mask: the No Return slot adds exactly
/// bits 28-43, the 16 No Return achievements, to the story bits, and the
/// story bits only ever hold a "find all" or "learn all" achievement
/// together with its first step. Steam API
/// names are hex string ids.
pub const ACHIEVEMENTS: [(&str, &str); 45] = [
    ("a737812719505877", "every_last_one_of_them"),
    ("1138aa8adde81250", "what_i_had_to_do"),
    ("2f682b37a2b25139", "survival_expert"),
    ("5277dc4b24372152", "arms_master"),
    ("184195e5ee9a6256", "archivist"),
    ("c0d24f9fb9077a92", "master_set"),
    ("f790fb4c2a2a9b49", "numismatist"),
    ("5843b084be7082dc", "prepared_for_the_worst"),
    ("fc5a4394a4d0be88", "mechanist"),
    ("fbd1da865d471d2d", "specialist"),
    ("33de1de1d726fc49", "safecracker"),
    ("b2a79af5f233bb5b", "sightseer"),
    ("a099b15586491172", "journeyman"),
    ("fc83fac37f883617", "survival_training"),
    ("8ffc8f4d799425ea", "high_caliber"),
    ("45bba2c391f00d12", "in_the_field"),
    ("2da134a5e6bc978d", "tools_of_the_trade"),
    ("e14d12d8927fbd2c", "tinkerer"),
    ("204e4c1ee51b6a07", "apprentice"),
    ("2d6569ede7d17770", "starter_set"),
    ("e3c4431765a23351", "mint_condition"),
    ("5dc6d6f47a272277", "looks_good_on_you"),
    ("8891ee926ae1b565", "sharpshooter"),
    ("18d9354036db6ce9", "put_my_name_up"),
    ("a766d6827fc49df6", "relic_of_the_sages"),
    ("f8918ec19b87ee8b", "so_great_and_small"),
    ("e8bc687bba578315", "dig_two_graves"),
    ("93fdd2aa441b3810", "you_cant_stop_this"),
    ("2d739b55e48b842b", "mixed_bag"),
    ("4b5ae3618151cff6", "become_the_hunter"),
    ("3c3aa67c51e27182", "got_your_back"),
    ("12cfb1c7fbbbb9f6", "burglar"),
    ("7da7a21ceef09e7c", "roll_call"),
    ("5d0f395078b72f79", "modded"),
    ("0b6ff02570a96ef4", "risk_taker"),
    ("7c639d8b14cdda67", "good_riddance"),
    ("a88b004b212d9783", "team_ellie"),
    ("daab7f22a6c14e26", "team_abby"),
    ("da06055935f48b2d", "true_strength"),
    ("17dd99fd1f7cef57", "may_your_survival_be_long"),
    ("d24303ab9bc23650", "may_your_death_be_swift"),
    ("ba6f10c110fb474c", "this_make_you_all_nostalgic"),
    ("a354908d55bee4da", "biology_lesson"),
    ("bf716ef3df16eb2b", "queen_firefly"),
    ("d4401d9ef9c06ed7", "i_would_do_it_all_over_again"),
];

/// Indices of the 16 No Return achievements in `ACHIEVEMENTS`.
pub const NO_RETURN_ACHIEVEMENTS: core::ops::Range<usize> = 28..44;

/// Steam stats: the API name is the hex string id of a profile stat. The 40
/// stats follow the achievement order, minus the five threshold achievements
/// that share their "all" achievement's stat (apprentice and survival
/// training, in the field, starter set, mint condition). Every stat whose
/// engine name is known sits on its achievement: `trophy-coins-found` on
/// numismatist, `trophy-all-safes` on safecracker, `trophy-finish-grounded`
/// on dig two graves, and so on.
pub const STEAM_STATS: [(u64, &str); 40] = [
    (0x9321_aa94_785c_72da, "every_last_one_of_them"),
    (0x1ace_987a_cf00_f80e, "what_i_had_to_do"),
    (0xbe85_6338_3ba8_7cc6, "survival_expert"),
    (0x8bb1_f051_49da_f973, "arms_master"),
    (0x6b26_7c72_32cb_b1fc, "archivist"),
    (0x8bdf_dcc8_b8ab_a5d4, "master_set"),
    (0x5379_56c1_96aa_da3d, "numismatist"),
    (0xdca4_ba91_db9d_0d2a, "prepared_for_the_worst"),
    (0x5c6e_3f59_597a_56e9, "mechanist"),
    (0x5dd9_6b9a_6096_e518, "specialist"),
    (0xc3f5_bf7a_c86c_b732, "safecracker"),
    (0x7873_42ce_57ea_c967, "sightseer"),
    (0x9ba1_0aa8_b8ab_b298, "journeyman"),
    (0x60a7_c30e_de99_5825, "high_caliber"),
    (0x00c4_6f10_48fe_5db2, "tools_of_the_trade"),
    (0x69f0_2429_fca3_8baa, "tinkerer"),
    (0x3287_9a90_d5ad_c190, "looks_good_on_you"),
    (0xb1b8_537f_2233_8472, "sharpshooter"),
    (0x299d_16fd_dc2a_af28, "put_my_name_up"),
    (0xf41e_e50b_ad08_a6ef, "relic_of_the_sages"),
    (0xbc70_bbaf_424f_f150, "so_great_and_small"),
    (0xb3db_d8c9_eff2_8676, "dig_two_graves"),
    (0xf4a8_dadb_b077_4561, "you_cant_stop_this"),
    (0xa326_0e5b_081c_a548, "mixed_bag"),
    (0x43d2_0e8e_fd61_efe2, "become_the_hunter"),
    (0x48dd_3f06_5912_12fa, "got_your_back"),
    (0xed9f_8353_7d02_4d36, "burglar"),
    (0xe3cb_6d86_570a_6ddc, "roll_call"),
    (0xae67_bdb1_ee5d_9d46, "modded"),
    (0xf198_eba9_c3eb_5aa5, "risk_taker"),
    (0x1eb9_a324_dc86_97e6, "good_riddance"),
    (0x2217_b157_11f2_9857, "team_ellie"),
    (0x8dc0_cf4e_1c6b_429a, "team_abby"),
    (0x35f7_1d3e_b955_2df7, "true_strength"),
    (0xf51b_4d64_a3cd_50c1, "may_your_survival_be_long"),
    (0x7cf0_658f_a6d8_5fe6, "may_your_death_be_swift"),
    (0x4213_666c_a994_8132, "this_make_you_all_nostalgic"),
    (0x595f_1d3b_44b6_1f50, "biology_lesson"),
    (0x6da1_2564_5397_b669, "queen_firefly"),
    (0x0a9b_9447_e5ae_d86a, "i_would_do_it_all_over_again"),
];

/// Steam stats the profile keeps as a bit mask; Steam gets the set-bit count
/// (real profiles against an emulator's stat file): tools_of_the_trade,
/// modded, roll_call, good_riddance, team_ellie, team_abby.
pub const MASK_STEAM_STATS: [u64; 6] = [
    0x00c4_6f10_48fe_5db2,
    0xae67_bdb1_ee5d_9d46,
    0xe3cb_6d86_570a_6ddc,
    0x1eb9_a324_dc86_97e6,
    0x2217_b157_11f2_9857,
    0x8dc0_cf4e_1c6b_429a,
];

/// Profile stats with no engine name, named by the achievement whose Steam
/// stat they are.
pub const TRADING_CARDS_STAT: u64 = 0x8bdf_dcc8_b8ab_a5d4;
pub const WORKBENCHES_STAT: u64 = 0xdca4_ba91_db9d_0d2a;
pub const PLAYER_UPGRADES_STAT: u64 = 0xbe85_6338_3ba8_7cc6;

/// Hash every name of a list once, at compile time.
const fn hashed<const N: usize>(names: [&'static str; N]) -> [(u64, &'static str); N] {
    let mut out = [(0u64, ""); N];
    let mut index = 0;
    while index < N {
        out[index] = (sid(names[index]), names[index]);
        index += 1;
    }
    out
}

/// Stat names of the slot stat tables and the profile `stats` map that the
/// public TLOU2 and T1X string-id lists resolve, plus profile counters whose
/// names were confirmed by hashing.
const STAT_NAMES: [(u64, &str); 112] = hashed([
    "blindfire-air",
    "blindfire-ground",
    "blindfire-rehints",
    "blindfire-shots-fired",
    "blindfire-shots-fired-cover",
    "buddy-joel",
    "buddy-tommy",
    "damage-taken",
    "death-count",
    "distance-driving",
    "distance-running",
    "evade-laser-count",
    "fob-stadium-get-weapons",
    "game-hint",
    "grenade-basic",
    "grenade-blindfire-rehints",
    "gun-side-switch-count",
    "heavy-weapon-basic",
    "hit-ratio",
    "kill-butane-tank-count",
    "kill-dynamite-count",
    "kill-explosion",
    "kill-explosion-max-at-once",
    "kill-explosion-multi",
    "kill-grenade-count",
    "kill-gun-combat",
    "kill-headshot",
    "kill-headshot-chain",
    "kill-headshot-max-chain",
    "kill-melee",
    "kill-melee-armored",
    "kill-melee-chain",
    "kill-melee-chain-max",
    "kill-melee-stealth",
    "kill-melee-stealth-chain",
    "kill-melee-stealth-chain-max",
    "kill-no-auto-reload-chain",
    "kill-no-death-chain",
    "kill-no-death-chain-max",
    "kill-rethrow",
    "kill-rethrow-multi",
    "kill-run-n-gun",
    "kill-seq-grenade-launcher",
    "kill-seq-gun-melee-alt",
    "kill-seq-run-the-table",
    "kill-seq-rushing-roulette",
    "kill-sidearm-chain",
    "kill-swimming",
    "kill-total",
    "kill-vehicle",
    "melee-counters-failure",
    "melee-counters-success",
    "melee-grab-break-failure",
    "melee-grab-break-success",
    "npc-drop-grenade",
    "pickup",
    "pickup-ammo-count",
    "pistol-uber",
    "propane-tank",
    "propane-tank-drop",
    "reload-count",
    "rocket-launcher",
    "roll-pickup-chain",
    "sea-horse-finding-gas",
    "shots-fired",
    "shots-fired-hanging",
    "shots-hit",
    "shots-hit-headshot",
    "sniper-rifle-bolt",
    "switched-weapon-count",
    "task-death-count",
    "throw-grenade-count",
    "time-hit-offscreen",
    "time-in-air",
    "time-not-marked",
    "time-playing",
    "time-running",
    "time-since-blindfire",
    "time-since-grenade-blindfire",
    "time-since-shoulder-swap",
    "time-standing-still",
    "unzoomed-sniper-shots",
    "wat-infected-tunnels-facility-door-shadow-blocker",
    "zoom-count",
    "zoom-rehints",
    // Profile.
    "kill-total-profile",
    "kill-vehicle-rope",
    "pick-up-artifact",
    "pick-up-artifact-all",
    "pick-up-conversation",
    "pick-up-conversation-all",
    "pick-up-journal-entry",
    "pick-up-journal-entry-all",
    "pick-up-treasure",
    "safes-found",
    "trophy-all-locations-visited",
    "trophy-all-safes",
    "trophy-archery-high-score",
    "trophy-artifacts-found",
    "trophy-coins-found",
    "trophy-complete-skill-tree",
    "trophy-craft-everything",
    "trophy-find-all-guns",
    "trophy-finish-game",
    "trophy-finish-grounded",
    "trophy-finish-permadeath",
    "trophy-first-weapon-upgrade",
    "trophy-fully-upgrade-all-guns",
    "trophy-manuals-found",
    "trophy-strange-artifact",
    "use-every-weapon",
    "workbenches-found",
]);

/// Inventory, weapon, recipe and manual names seen in saves.
const ITEM_NAMES: [(u64, &str); 62] = hashed([
    "abby-unarmed",
    "alcohol",
    "ammo-arrow",
    "ammo-arrow-explosive",
    "ammo-crossbow",
    "ammo-flamethrower",
    "ammo-pistol",
    "ammo-revolver",
    "ammo-rifle",
    "ammo-rifle-mpx5",
    "ammo-rifle-vepr",
    "ammo-shotgun",
    "ammo-shotgun-baserri",
    "ammo-shotgun-dragons-breath",
    "ammo-xcaliber",
    "binding",
    "blade",
    "bottle",
    "bow-ellie",
    "brick",
    "canister",
    "crossbow",
    "explosive",
    "flamethrower",
    "gas-mask-lev",
    "health-kit",
    "molotov",
    "parts",
    "pipe-bomb",
    "pistol-beretta",
    "pistol-glock",
    "pistol-revolver-taurus",
    "pistol-xcaliber",
    "player-upgrade-supplements",
    "rag",
    "recipe-melee-upgrade",
    "recipe-smoke-bomb",
    "recipe-stun-bomb",
    "rifle-mpx5",
    "rifle-remington-bolt",
    "rifle-vepr",
    "shiv",
    "shotgun-baserri-over-under",
    "shotgun-dbl-barrel-abby",
    "shotgun-remington-pump",
    "silencer",
    "smoke-bomb",
    "stun-bomb",
    "switchblade",
    "trap-bomb",
    "upgrade-manual-crafting",
    "upgrade-manual-explosives",
    "upgrade-manual-hawkeye",
    "upgrade-manual-stealth",
    "upgrade-manual-stress",
    "upgrade-manual-weapons",
    // The profile's weapon list (`collectibles.weapons`).
    "powder-keg",
    "propane-tank",
    "rifle-bolt-scar",
    "rifle-galil",
    "rifle-lever-action",
    "rifle-mini-14",
]);

/// No Return character index (`character` in run records, `rogue-character`)
/// to our id. Each index was matched by the `character-look` id its records
/// carry (`dina-player`, `joel-player`...). Indices 4, 6 and 10 have no look
/// we can name.
pub const NO_RETURN_CHARACTERS: [(u8, &str); 9] = [
    (0, "ellie"),
    (1, "abby"),
    (2, "dina"),
    (3, "joel"),
    (5, "tommy"),
    (7, "jesse"),
    (8, "manny"),
    (9, "mel"),
    (11, "bill"),
];

/// Settings that change how hard the game plays, with our id.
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

pub fn steam_stat(id: u64) -> Option<&'static str> {
    STEAM_STATS
        .iter()
        .find(|(key, _)| *key == id)
        .map(|(_, name)| *name)
}

pub fn difficulty_name(id: u64) -> Option<&'static str> {
    lookup(&DIFFICULTY_NAMES, id)
}

pub fn item_name(id: u64) -> Option<&'static str> {
    lookup(&ITEM_NAMES, id)
}

pub fn stat_name(id: u64) -> Option<&'static str> {
    lookup(&STAT_NAMES, id)
}

pub fn no_return_character(index: i64) -> Option<&'static str> {
    NO_RETURN_CHARACTERS
        .iter()
        .find(|(key, _)| i64::from(*key) == index)
        .map(|(_, name)| *name)
}

fn lookup(table: &[(u64, &'static str)], id: u64) -> Option<&'static str> {
    table
        .iter()
        .find(|(key, _)| *key == id)
        .map(|(_, name)| *name)
}
