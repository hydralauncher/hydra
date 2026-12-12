//! The player stat table (`PlayerStatType`): 205 float counters in save
//! order. Profile versions 38 to 43 store the first 105, version 46 and
//! later all of them. Names from lanchelms/fch-decoder `valheim/names.go`
//! (MIT), checked against the corpus (index order and value kinds).

use serde::Serialize;

/// Number of stats this table names.
pub const STAT_COUNT: usize = 205;

/// A float32 counter stops growing by +1 at 2^24 (16,777,216), so no stat
/// the game adds to can pass it; that is the bound on every stat.
fn is_zero(value: &f64) -> bool {
    *value == 0.0
}

macro_rules! player_stats {
    ($($index:literal $field:ident;)*) => {
        /// Every `PlayerStatType` counter; zero counters are left out.
        #[derive(Debug, Default, Clone, Serialize)]
        #[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
        #[serde(rename_all = "camelCase")]
        pub struct PlayerStats {
            $(
                #[serde(skip_serializing_if = "is_zero")]
                #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 16_777_216)))]
                pub $field: f64,
            )*
        }

        impl PlayerStats {
            /// Stores the stat at save index `index`; false for an index past the table.
            pub fn set(&mut self, index: usize, value: f64) -> bool {
                match index {
                    $($index => self.$field = value,)*
                    _ => return false,
                }
                true
            }

            pub fn is_empty(&self) -> bool {
                $(self.$field == 0.0)&&*
            }
        }
    };
}

player_stats! {
    0 deaths;
    1 crafts_or_upgrades;
    2 builds;
    3 jumps;
    4 cheats;
    5 enemy_hits;
    6 enemy_kills;
    7 enemy_kills_last_hits;
    8 player_hits;
    9 player_kills;
    10 hits_taken_enemies;
    11 hits_taken_players;
    12 items_picked_up;
    13 crafts;
    14 upgrades;
    15 portals_used;
    16 distance_traveled;
    17 distance_walk;
    18 distance_run;
    19 distance_sail;
    20 distance_air;
    21 time_in_base;
    22 time_out_of_base;
    23 sleep;
    24 item_stand_uses;
    25 armor_stand_uses;
    26 world_loads;
    27 tree_chops;
    28 tree;
    29 tree_tier0;
    30 tree_tier1;
    31 tree_tier2;
    32 tree_tier3;
    33 tree_tier4;
    34 tree_tier5;
    35 log_chops;
    36 logs;
    37 mine_hits;
    38 mines;
    39 mine_tier0;
    40 mine_tier1;
    41 mine_tier2;
    42 mine_tier3;
    43 mine_tier4;
    44 mine_tier5;
    45 raven_hits;
    46 raven_talk;
    47 raven_appear;
    48 creature_tamed;
    49 food_eaten;
    50 skeleton_summons;
    51 arrows_shot;
    52 tombstones_opened_own;
    53 tombstones_opened_other;
    54 tombstones_fit;
    55 death_by_undefined;
    56 death_by_enemy_hit;
    57 death_by_player_hit;
    58 death_by_fall;
    59 death_by_drowning;
    60 death_by_burning;
    61 death_by_freezing;
    62 death_by_poisoned;
    63 death_by_smoke;
    64 death_by_water;
    65 death_by_edge_of_world;
    66 death_by_impact;
    67 death_by_cart;
    68 death_by_tree;
    69 death_by_self;
    70 death_by_structural;
    71 death_by_turret;
    72 death_by_boat;
    73 death_by_stalagtite;
    74 doors_opened;
    75 doors_closed;
    76 bees_harvested;
    77 sap_harvested;
    78 turret_ammo_added;
    79 turret_trophy_set;
    80 trap_armed;
    81 trap_triggered;
    82 place_stacks;
    83 portal_dungeon_in;
    84 portal_dungeon_out;
    85 boss_kills;
    86 boss_last_hits;
    87 set_guardian_power;
    88 set_power_eikthyr;
    89 set_power_elder;
    90 set_power_bonemass;
    91 set_power_moder;
    92 set_power_yagluth;
    93 set_power_queen;
    94 set_power_ashlands;
    95 set_power_deep_north;
    96 use_guardian_power;
    97 use_power_eikthyr;
    98 use_power_elder;
    99 use_power_bonemass;
    100 use_power_moder;
    101 use_power_yagluth;
    102 use_power_queen;
    103 use_power_ashlands;
    104 use_power_deep_north;
    105 death_by_catapult;
    106 death_by_cinder_fire;
    107 death_by_ashlands_ocean;
    108 death_by_incinerator;
    109 craft_food;
    110 craft_food_bonus;
    111 craft_grill;
    112 craft_grill_burnt;
    113 craft_grill_bonus;
    114 craft_weapon;
    115 craft_armor;
    116 craft_trinket;
    117 craft_ammo;
    118 craft_material;
    119 craft_tool;
    120 craft_torch;
    121 craft_bait;
    122 craft_other;
    123 harvest_crop;
    124 harvest_berry;
    125 harvest_mushroom;
    126 harvest_vine;
    127 harvest_bonus;
    128 consecutive_days_survived;
    129 consecutive_days_survived_max;
    130 max_building_height;
    131 max_building_height_world;
    132 max_comfort;
    133 treasure_buried_found;
    134 treasure_dungeon_found;
    135 treasure_location_found;
    136 leviathan_sink;
    137 lava_leviathan_sink;
    138 explore_north;
    139 explore_south;
    140 explore_east;
    141 explore_west;
    142 explore_north_no_map;
    143 explore_south_no_map;
    144 explore_east_no_map;
    145 explore_west_no_map;
    146 boss_kill_multiplayer;
    147 boss_kill_solo;
    148 village_points_max;
    149 deepest_dungeon;
    150 distance_sail_helm;
    151 player_spawn;
    152 death_by_tree_tier0;
    153 death_by_tree_tier1;
    154 death_by_tree_tier2;
    155 death_by_tree_tier3;
    156 death_by_tree_tier4;
    157 death_by_tree_tier5;
    158 fish_hooked;
    159 fish_lost;
    160 fish_caught;
    161 fish_caught_tier0;
    162 fish_caught_tier1;
    163 fish_caught_tier2;
    164 fish_caught_tier3;
    165 fish_caught_tier4;
    166 fish_caught_tier5;
    167 fish_caught_tier6;
    168 built_pieces;
    169 built_pieces_no_debt;
    170 build_pieces_removed;
    171 build_cluster_misc;
    172 build_cluster_crafting;
    173 build_cluster_building;
    174 build_cluster_floor;
    175 build_cluster_wall;
    176 build_cluster_roof;
    177 build_cluster_architecture;
    178 build_cluster_furniture;
    179 build_cluster_lighting;
    180 build_cluster_decor;
    181 build_cluster_storage;
    182 build_cluster_transport;
    183 build_cluster_food;
    184 build_cluster_meads;
    185 build_cluster_feasts;
    186 build_cluster_defense;
    187 build_cluster_stacks;
    188 build_cluster_stairs;
    189 build_cluster_doors;
    190 build_cluster_seasonal;
    191 tamed_petting;
    192 tamed_command;
    193 tree_fir;
    194 tree_oak;
    195 tree_pine;
    196 tree_ashlands;
    197 tree_yggdrasil_shoot;
    198 tree_swamp;
    199 tree_beech;
    200 tree_birch;
    201 tree_snow_fir;
    202 tree_snow_pine;
    203 death_by_draw_bridge;
    204 death_by_ashlands_lava;
}
