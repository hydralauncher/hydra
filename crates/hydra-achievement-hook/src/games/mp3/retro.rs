use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::super::found;
use crate::hash::joaat;
use crate::log::info;
use crate::memory::{Scanner, read};
use crate::store;

const STATS_PATTERN: &str = "8B 0D ? ? ? ? 56 8B 74 24 08 56 E8 ? ? ? ? 85 C0 75 04 33 C0 5E C3";
const STATS_AT: usize = 2;
const GRINDS_PATTERN: &str =
    "8B 44 24 04 8B 0D ? ? ? ? 56 50 E8 ? ? ? ? 8B F0 85 F6 74 1F 8B 16 8B 42 6C";
const GRINDS_AT: usize = 6;
const CHECK_EVERY: Duration = Duration::from_secs(5);
const COLLECTABLES_PATTERN: &str = "8B 15 ? ? ? ? 83 C2 0C 52 8D 8C";
const COLLECTABLES_AT: usize = 2;
const COLLECTABLE_MAP: usize = 0xC;
const COLLECTABLE_BUCKET_COUNT: usize = 4;
const COLLECTABLE_FOUND: usize = 0x88;
const COLLECTABLE_TOURIST: usize = 0x8A;
const COLLECTABLE_NEXT: usize = 0x8C;
const MAX_COLLECTABLES: usize = 1000;
const ALL_CLUES: i32 = 71;
const ALL_TOURIST_SPOTS: i32 = 73;
const STAT_BUCKETS: usize = 4;
const STAT_BUCKET_COUNT: usize = 8;
const STAT_VALUE: usize = 4;
const STAT_NEXT: usize = 8;
const MAX_CHAIN: usize = 4096;
const GRIND_COUNT: usize = 0xFA0;
const MAX_GRINDS: usize = 1000;
const GRIND_KIND: usize = 0x8;
const GRIND_HASH: usize = 0x2C;
const GRIND_PROGRESS: usize = 0x50;
const GRIND_PARAMS: usize = 0x54;
const GRIND_PARAM_BYTES: usize = 0x10;
const GRIND_PARAM_FLAGS: usize = 0x4;
const GRIND_PARAM_VALUE: usize = 0x8;
const GRIND_PARAM_COUNT: usize = 0x114;
const MAX_GRIND_PARAMS: usize = 12;
const SCORE_PARAM: u32 = 0x100;
const PARAM_SOURCE: u32 = 0x7;
const LITERAL: u32 = 0;
const CHALLENGE: i32 = 5;
const STORY_STAT: &str = "SP_KILLS";
const HIGHEST_DIFFICULTY: &str = "SP_HIGHEST_DIFF_BEAT";
const MEDIUM: i32 = 2;
const HARD: i32 = 3;
const HARDCORE: i32 = 4;
const OLD_SCHOOL: i32 = 5;
const LEVELS_UNLOCKED: &str = "SP_ARCADE_LEVELS_UNLOCKED";
const PART_ONE_LEVELS: i32 = 7;
const PART_TWO_LEVELS: i32 = 13;
const PART_THREE_LEVELS: i32 = 17;
const HARDCORE_MINUTE: &str = "SP_NYM_HC_FINISHED";
const MINUTE_LEVELS: [&str; 17] = [
    "S_FASHION",
    "S_CLUB",
    "S_STAD",
    "S_NYC",
    "S_NYC2",
    "S_MARINA",
    "S_BOAT",
    "S_OFFICE",
    "S_FIRE",
    "S_FAV1",
    "S_CEMET",
    "S_FAV2",
    "S_BUSDEP",
    "S_PANA",
    "S_HOTEL",
    "S_POLICE",
    "S_AIR",
];
const GOLDEN_GUNS: [&str; 28] = [
    "S_AIR_GG_PD",
    "S_AIR_GG_RG",
    "S_BUS_GG_FN",
    "S_BUS_GG_M4",
    "S_CLB_GG_M3",
    "S_CLB_MS",
    "S_FAS_GG_PT",
    "S_FV1_GG_SA",
    "S_FV1_GG_SP",
    "S_FV2_GG_97",
    "S_FV2_GG_D5",
    "S_HOT_GG_G3",
    "S_HOT_GG_LA",
    "S_MAR_GG_9M",
    "S_MAR_GG_LM",
    "S_NY1_GG_19",
    "S_NY2_GG_40",
    "S_NY2_GG_M5",
    "S_NYC_GG_6M",
    "S_NYC_GG_A9",
    "S_OFF_GG_MD",
    "S_PAN_GG_AK",
    "S_PAN_GG_SS",
    "S_POL_GG_G6",
    "S_POL_GG_MP",
    "S_POL_GG_RP",
    "S_STA_GG_M1",
    "S_STA_GG_M8",
];
const GOLDEN_GUN_PARTS: usize = 3;
const GRENADES_SHOT_NEEDED: i32 = 10;
const HEADSHOTS_NEEDED: i32 = 300;
const MELEE_KILLS_NEEDED: i32 = 100;
const SHOOTDODGE_KILLS_NEEDED: i32 = 100;
const PAINKILLERS_NEEDED: i32 = 100;
const GRINDS: &[(&str, i32)] = &[
    ("SP_Out_the_Window", 25),
    ("SP_Out_the_Window_arc", 25),
    ("SP_The_One_Eyed_Man_Is_King", 26),
    ("SP_One_bullet_at_a_time", 27),
    ("SP_One_bullet_at_a_time_arc", 27),
    ("SP_That_Old_Familiar_Feeling", 28),
    ("SP_Amidst_The_Wreckage", 29),
    ("SP_So_much_for_being_subtle", 30),
    ("SP_So_much_for_being_subtle_arc", 30),
    ("SP_Death_Is_Inevitable", 31),
    ("SP_Death_Is_Inevitable_arc", 31),
    ("SP_Trouble_Had_Come_To_Me", 33),
    ("SP_Along_for_the_Ride", 34),
    ("SP_Along_for_the_Ride_arc", 34),
    ("SP_Sometimes_You_Get_Lucky", 36),
    ("SP_It_Was_Chaos_And_Luck", 37),
    ("SP_It_Was_Chaos_And_Luck_arc", 37),
    ("SP_The_Road_Kill_Behind_Me", 38),
    ("SP_Am_I_not_Mercyful", 39),
    ("SP_Old_Painless", 40),
    ("SP_Old_Painless SS", 40),
    ("SP_There_Is_No_Spoon", 41),
    ("SP_Pineapple_Express", 55),
    ("SP_A_Bullet_Always_Tells_The_Truth", 56),
    ("SPMP_Dodge_This", 57),
    ("SPMP_Im_too_old_For_This", 67),
    ("SP_The_Gunshot_Holds_No_Fear", 68),
    ("SP_Guns_Lots_of_Guns", 69),
    ("SP_Addiction", 70),
    ("SP_GoldTrigger", 75),
    ("All_Grinds_Complete", 76),
];

static STARTED: AtomicBool = AtomicBool::new(false);

struct Tables {
    stats: usize,
    grinds: usize,
    collectables: Option<usize>,
}

struct Collectable {
    found: bool,
    tourist: bool,
}

fn collectables(tables: &Tables) -> Option<Vec<Collectable>> {
    let manager = read::<u32>(tables.collectables?).filter(|address| *address != 0)? as usize;
    let map = manager + COLLECTABLE_MAP;
    let buckets = read::<u32>(map).filter(|address| *address != 0)? as usize;
    let count = usize::from(read::<u16>(map + COLLECTABLE_BUCKET_COUNT)?);
    let mut found = Vec::new();
    for bucket in 0..count {
        let mut node = read::<u32>(buckets + bucket * 4)? as usize;
        while node != 0 {
            if found.len() >= MAX_COLLECTABLES {
                return None;
            }
            found.push(Collectable {
                found: read::<u8>(node + COLLECTABLE_FOUND)? != 0,
                tourist: read::<u8>(node + COLLECTABLE_TOURIST)? != 0,
            });
            node = read::<u32>(node + COLLECTABLE_NEXT)? as usize;
        }
    }
    (!found.is_empty()).then_some(found)
}

struct Profile {
    stats: usize,
}

impl Profile {
    fn value(&self, name: &str) -> Option<u32> {
        let hash = joaat(name);
        let buckets = read::<u32>(self.stats + STAT_BUCKETS)? as usize;
        let size = usize::from(read::<u16>(self.stats + STAT_BUCKET_COUNT)?);
        if buckets == 0 || size == 0 {
            return None;
        }
        let mut node = read::<u32>(buckets + (hash as usize % size) * 4)? as usize;
        for _ in 0..MAX_CHAIN {
            if node == 0 {
                return None;
            }
            if read::<u32>(node)? == hash {
                let stat = read::<u32>(node + STAT_VALUE)? as usize;
                return read(stat + STAT_VALUE);
            }
            node = read::<u32>(node + STAT_NEXT)? as usize;
        }
        None
    }

    fn int(&self, name: &str) -> i32 {
        self.value(name).map_or(0, |value| value as i32)
    }

    fn float(&self, name: &str) -> f32 {
        self.value(name).map_or(0.0, f32::from_bits)
    }
}

type Rule = (i32, &'static str, fn(&Profile) -> bool);

const RULES: &[Rule] = &[
    (6, "the profile has the story beaten on Medium", |p| {
        p.int(HIGHEST_DIFFICULTY) >= MEDIUM
    }),
    (7, "the profile has the story beaten on Hard", |p| {
        p.int(HIGHEST_DIFFICULTY) >= HARD
    }),
    (9, "the profile has the story beaten on Hardcore", |p| {
        p.int(HIGHEST_DIFFICULTY) >= HARDCORE
    }),
    (8, "the profile has the story beaten on Old School", |p| {
        p.int(HIGHEST_DIFFICULTY) >= OLD_SCHOOL
    }),
    (12, "the profile has Part I finished", |p| {
        p.int(LEVELS_UNLOCKED) >= PART_ONE_LEVELS
    }),
    (13, "the profile has Part II finished", |p| {
        p.int(LEVELS_UNLOCKED) >= PART_TWO_LEVELS
    }),
    (19, "the profile has Part III finished", |p| {
        p.int(LEVELS_UNLOCKED) >= PART_THREE_LEVELS
    }),
    (
        22,
        "the profile has a New York Minute time on every chapter",
        |p| {
            MINUTE_LEVELS
                .iter()
                .all(|level| p.float(&format!("SP_NY_MINUTE_BEST_TIME_{level}")) > 0.0)
        },
    ),
    (
        23,
        "the profile has New York Minute Hardcore finished",
        |p| p.int(HARDCORE_MINUTE) != 0,
    ),
    (55, "the profile has 10 grenades shot out of the air", |p| {
        p.int("SP_GRENADES_SHOT_OUT_OF_AIR") >= GRENADES_SHOT_NEEDED
    }),
    (56, "the profile has 300 headshots", |p| {
        p.int("SP_HEADSHOTS") >= HEADSHOTS_NEEDED
    }),
    (57, "the profile has 100 melee kills", |p| {
        p.int("SP_KILLS_WITH_MELEE") >= MELEE_KILLS_NEEDED
    }),
    (67, "the profile has 100 shootdodge kills", |p| {
        p.int("SP_KILLS_SHOOT_DODGE") >= SHOOTDODGE_KILLS_NEEDED
    }),
    (70, "the profile has 100 painkillers taken", |p| {
        p.int("SP_PILLS_TAKEN") >= PAINKILLERS_NEEDED
    }),
    (75, "the profile has every golden gun part", |p| {
        GOLDEN_GUNS.iter().all(|gun| {
            (1..=GOLDEN_GUN_PARTS).all(|part| {
                p.value(&format!("SP_STAT_CL_{gun}_{part:02}"))
                    .is_some_and(|value| value != 0)
            })
        })
    }),
];

pub(super) fn install(scanner: &Scanner) -> String {
    let stats = found(scanner, STATS_PATTERN, "the stats manager")
        .ok()
        .and_then(|site| read::<u32>(site + STATS_AT));
    let grinds = found(scanner, GRINDS_PATTERN, "the grinds manager")
        .ok()
        .and_then(|site| read::<u32>(site + GRINDS_AT));
    let Some((stats, grinds)) = stats.zip(grinds) else {
        return "earlier unlocks from the profile are off (stats not found)".into();
    };
    let collectables = found(scanner, COLLECTABLES_PATTERN, "the collectables manager")
        .ok()
        .and_then(|site| read::<u32>(site + COLLECTABLES_AT))
        .map(|address| address as usize);
    let tables = Tables {
        stats: stats as usize,
        grinds: grinds as usize,
        collectables,
    };
    if !STARTED.swap(true, Ordering::AcqRel) {
        let _ = std::thread::Builder::new()
            .name("hydra-mp3-profile-check".into())
            .spawn(move || watch(tables));
    }
    "earlier unlocks read from the profile".into()
}

fn profile(tables: &Tables) -> Option<Profile> {
    let stats = read::<u32>(tables.stats).filter(|address| *address != 0)? as usize;
    let profile = Profile { stats };
    profile.value(STORY_STAT).map(|_| profile)
}

fn target(grind: usize) -> i32 {
    if read::<i32>(grind + GRIND_KIND) == Some(CHALLENGE) {
        return 1;
    }
    let count = read::<i32>(grind + GRIND_PARAM_COUNT)
        .and_then(|count| usize::try_from(count).ok())
        .unwrap_or(0)
        .min(MAX_GRIND_PARAMS);
    (0..count)
        .filter_map(|index| {
            let param = grind + GRIND_PARAMS + index * GRIND_PARAM_BYTES;
            let flags: u32 = read(param + GRIND_PARAM_FLAGS)?;
            (flags & SCORE_PARAM != 0 && flags & PARAM_SOURCE == LITERAL)
                .then(|| read::<i32>(param + GRIND_PARAM_VALUE))
                .flatten()
        })
        .fold(1, i32::max)
}

fn finished_grinds(tables: &Tables) -> Vec<i32> {
    let wanted: HashMap<u32, i32> = GRINDS.iter().map(|(name, id)| (joaat(name), *id)).collect();
    let Some(manager) = read::<u32>(tables.grinds).filter(|address| *address != 0) else {
        return Vec::new();
    };
    let manager = manager as usize;
    let count = read::<i32>(manager + GRIND_COUNT)
        .and_then(|count| usize::try_from(count).ok())
        .unwrap_or(0)
        .min(MAX_GRINDS);
    (0..count)
        .filter_map(|index| {
            let grind = read::<u32>(manager + index * 4).filter(|address| *address != 0)? as usize;
            let id = *wanted.get(&read::<u32>(grind + GRIND_HASH)?)?;
            let progress: i32 = read(grind + GRIND_PROGRESS)?;
            (progress >= target(grind)).then_some(id)
        })
        .collect()
}

fn watch(tables: Tables) {
    let mut reported: HashSet<i32> = HashSet::new();
    let mut announced = false;
    loop {
        std::thread::sleep(CHECK_EVERY);
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let Some(profile) = profile(&tables) else {
                return;
            };
            if !announced {
                announced = true;
                info!("Reading the profile for earlier unlocks");
            }
            let mut restore = |id: i32, reason: &str| {
                let Some(name) = super::name(id) else {
                    return;
                };
                if reported.contains(&id) || store::earned(name) {
                    return;
                }
                reported.insert(id);
                info!("{name} was already earned: {reason}");
                store::restore(name.to_string());
            };
            for (id, reason, holds) in RULES {
                if holds(&profile) {
                    restore(*id, reason);
                }
            }
            for id in finished_grinds(&tables) {
                restore(id, "the profile has its challenge finished");
            }
            if let Some(items) = collectables(&tables) {
                if items.iter().all(|item| item.found) {
                    restore(ALL_CLUES, "the profile has every clue found");
                }
                let mut tourist = items.iter().filter(|item| item.tourist).peekable();
                if tourist.peek().is_some() && tourist.all(|item| item.found) {
                    restore(
                        ALL_TOURIST_SPOTS,
                        "the profile has every tourist spot found",
                    );
                }
            }
        }));
    }
}
