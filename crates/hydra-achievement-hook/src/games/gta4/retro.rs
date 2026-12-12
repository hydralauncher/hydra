use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::super::found;
use crate::log::info;
use crate::memory::{Scanner, read, read_bytes};
use crate::store;

const GLOBALS_PATTERN: &str = "A1 ? ? ? ? 89 44 24 4C A1 ? ? ? ? 89 44 24 44";
const GLOBALS_AT: usize = 1;
const PROTECTED_AT: usize = 10;
const STATS_PATTERN: &str = "81 F9 FD 00 00 00 7D 08 D9 04 8D ? ? ? ? C3 DB 04 8D ? ? ? ? C3";
const FLOAT_STATS_AT: usize = 11;
const INT_STATS_AT: usize = 19;
const CHECK_EVERY: Duration = Duration::from_secs(5);
const SLOT_BYTES: usize = 4;
const MISSIONS: usize = 26_758;
const MISSION_COUNT: i32 = 210;
const MISSION_WORDS: usize = 28;
const MISSION_NAME: usize = 9;
const MISSION_NAME_BYTES: usize = 24;
const MISSION_FLAGS: usize = 27;
const MISSION_PASSED: i32 = 0x8;
const FIRST_MISSION: &str = "Roman1";
const LOST_MISSIONS: usize = 20_913;
const LOST_FIRST_MISSION: &str = "Billy1";
const BALLAD_MISSIONS: usize = 22_960;
const BALLAD_FIRST_MISSION: &str = "tony1";
const EPISODE_MISSION_LIMIT: usize = 400;
const BIKERS_KNOCKED_OFF: usize = 138;
const BUDDY_STATS: usize = 11_141;
const BUDDY_MAXED: f32 = 100.0;
const GOLF_HOLES_IN_ONE: usize = 212;
const FIGHT_CLUB_WINS: usize = 10_482;
const DANCE_WINS: usize = 30_172;
const DRUG_WARS_DONE: usize = 42_919;
const DRUG_WARS_TOTAL: usize = 42_920;
const BASE_JUMPS: [usize; 3] = [43_629, 43_630, 43_631];
const BASE_JUMPS_EACH: i32 = 5;
const MISSION_FLAIR: usize = 43_463;
const MISSION_FLAIR_COUNT: usize = 26;
const FRIENDS: usize = 10_981;
const FRIEND_WORDS: usize = 84;
const FRIEND_ABILITY: usize = 41;
const ROMAN: usize = 0;
const JACOB: usize = 3;
const BRUCIE: usize = 8;
const PACKIE: usize = 13;
const ODD_JOBS: usize = 64_792;
const ODD_JOB_WORDS: usize = 3;
const DRUG_RUNS: usize = 0;
const EXOTIC_EXPORTS: usize = 1;
const ASSASSINATIONS: usize = 2;
const BRIDGES: usize = 64_626;
const BRIDGE_COUNT: usize = 14;
const ISLANDS: usize = 9_932;
const ALDERNEY: usize = 3;
const HELI_TOURS: std::ops::RangeInclusive<usize> = 8_697..=8_701;
const RANDOMS_TARGET: usize = 34_179;
const RANDOMS_MET: usize = 34_180;
const CREDITS_ROLLED: usize = 9_068;
const CREDITS_DONE: usize = 9_069;
const STORY_HOURS: usize = 9_072;
const STORY_HOURS_LIMIT: f32 = 30.0;
const FRIEND_AWARDS: usize = 64_791;
const FRIENDS_LIKE_YOU: i32 = 1 << 11;
const FLOAT_STAT_LIMIT: usize = 0xFD;
const COMPLETION: usize = 0;
const WHEELIE: usize = 84;
const DRUG_DELIVERIES: usize = 284;
const CAR_THEFTS: usize = 285;
const DATES: usize = 315;
const POOL_WINS: usize = 316;
const DART_WINS: usize = 321;
const RACE_WINS: usize = 332;
const VIGILANTE: usize = 359;
const MOST_WANTED: usize = 360;
const PIGEONS: usize = 361;
const ISLANDS_UNLOCKED: usize = 363;
const CARS_EXPORTED: usize = 469;
const STUNT_JUMPS: usize = 270;
const BIKERS_KNOCKED_OFF_NEEDED: f32 = 69.0;
const GOLF_HOLES_IN_ONE_NEEDED: f32 = 4.0;
const GOOD_FLAIR: i32 = 80;
const FULL_FLAIR: i32 = 100;
const ISLANDS_FOR_ALDERNEY: i32 = 3;
const DRUG_DELIVERIES_NEEDED: i32 = 10;
const CARS_EXPORTED_NEEDED: i32 = 10;
const CAR_THEFTS_NEEDED: i32 = 30;
const RACE_WINS_NEEDED: i32 = 20;
const VIGILANTE_NEEDED: i32 = 20;
const MOST_WANTED_NEEDED: i32 = 30;
const STUNT_JUMPS_NEEDED: i32 = 50;
const PIGEONS_NEEDED: i32 = 200;
const WHEELIE_FEET_NEEDED: f32 = 152.0;
const FULL_COMPLETION: f32 = 100.0;

static STARTED: AtomicBool = AtomicBool::new(false);

struct Tables {
    globals: usize,
    protected: usize,
    floats: usize,
    ints: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Story {
    Liberty,
    Lost,
    Ballad,
}

struct Save {
    globals: usize,
    protected: usize,
    floats: usize,
    ints: usize,
    story: Story,
}

impl Save {
    fn global(&self, index: usize) -> i32 {
        read(self.globals + index * SLOT_BYTES).unwrap_or(0)
    }

    fn element(&self, array: usize, index: usize, words: usize, word: usize) -> i32 {
        let count = usize::try_from(self.global(array)).unwrap_or(0);
        if index >= count {
            return 0;
        }
        self.global(array + 1 + index * words + word)
    }

    fn protected(&self, index: usize) -> i32 {
        match self.global(index) {
            0 => 0,
            handle => read(self.protected.wrapping_add(handle as u32 as usize)).unwrap_or(0),
        }
    }

    fn float_stat(&self, id: usize) -> f32 {
        if id >= FLOAT_STAT_LIMIT {
            return 0.0;
        }
        read(self.floats + id * SLOT_BYTES).unwrap_or(0.0)
    }

    fn int_stat(&self, id: usize) -> i32 {
        if id < FLOAT_STAT_LIMIT {
            return 0;
        }
        read(self.ints + id * SLOT_BYTES).unwrap_or(0)
    }

    fn float_global(&self, index: usize) -> f32 {
        f32::from_bits(self.global(index) as u32)
    }

    fn float_element(&self, array: usize, index: usize) -> f32 {
        f32::from_bits(self.element(array, index, 1, 0) as u32)
    }

    fn missions(&self) -> usize {
        match self.story {
            Story::Liberty => MISSIONS,
            Story::Lost => LOST_MISSIONS,
            Story::Ballad => BALLAD_MISSIONS,
        }
    }

    fn mission_count(&self, missions: usize) -> usize {
        usize::try_from(self.global(missions))
            .unwrap_or(0)
            .min(EPISODE_MISSION_LIMIT)
    }

    fn mission_name_in(&self, missions: usize, index: usize) -> Option<String> {
        let at = self.globals + (missions + 1 + index * MISSION_WORDS + MISSION_NAME) * SLOT_BYTES;
        let mut bytes = [0u8; MISSION_NAME_BYTES];
        if !read_bytes(at, &mut bytes) {
            return None;
        }
        let length = bytes.iter().position(|byte| *byte == 0)?;
        Some(String::from_utf8_lossy(&bytes[..length]).into_owned())
    }

    fn passed(&self, mission: &str) -> bool {
        let missions = self.missions();
        (0..self.mission_count(missions)).any(|index| {
            self.mission_name_in(missions, index)
                .is_some_and(|name| name.eq_ignore_ascii_case(mission))
                && self.element(missions, index, MISSION_WORDS, MISSION_FLAGS) & MISSION_PASSED != 0
        })
    }

    fn has_mission(&self, missions: usize, wanted: &str) -> bool {
        (0..self.mission_count(missions)).any(|index| {
            self.mission_name_in(missions, index)
                .is_some_and(|name| name.eq_ignore_ascii_case(wanted))
        })
    }

    fn ability(&self, friend: usize) -> bool {
        self.element(FRIENDS, friend, FRIEND_WORDS, FRIEND_ABILITY) == 1
    }

    fn odd_job(&self, index: usize) -> bool {
        self.element(ODD_JOBS, index, ODD_JOB_WORDS, 0) != 0
    }

    fn detect(&mut self) -> bool {
        let story = if self.global(MISSIONS) == MISSION_COUNT
            && self.has_mission(MISSIONS, FIRST_MISSION)
        {
            Story::Liberty
        } else if self.has_mission(LOST_MISSIONS, LOST_FIRST_MISSION) {
            Story::Lost
        } else if self.has_mission(BALLAD_MISSIONS, BALLAD_FIRST_MISSION) {
            Story::Ballad
        } else {
            return false;
        };
        self.story = story;
        true
    }
}

type Rule = (i32, &'static str, fn(&Save) -> bool);

const LOST_RULES: &[Rule] = &[
    (51, "the save has Billy1 passed", |s| s.passed("Billy1")),
    (52, "the save has Billy6 passed", |s| s.passed("Billy6")),
    (53, "the save has The Lost and Damned finished", |s| {
        s.passed("E1EndCredits")
    }),
    (54, "the save has 69 bikers knocked off", |s| {
        s.float_stat(BIKERS_KNOCKED_OFF) >= BIKERS_KNOCKED_OFF_NEEDED
    }),
    (55, "the save has Terry and Clay fully upgraded", |s| {
        s.float_element(BUDDY_STATS, 0) >= BUDDY_MAXED
            && s.float_element(BUDDY_STATS, 1) >= BUDDY_MAXED
    }),
];

const BALLAD_RULES: &[Rule] = &[
    (56, "the save has every base jump done", |s| {
        BASE_JUMPS
            .iter()
            .all(|index| s.global(*index) >= BASE_JUMPS_EACH)
    }),
    (57, "the save has tony8 passed", |s| s.passed("tony8")),
    (58, "the save has 4 golf holes in one", |s| {
        s.float_stat(GOLF_HOLES_IN_ONE) >= GOLF_HOLES_IN_ONE_NEEDED
    }),
    (59, "the save has a fight club win", |s| {
        s.global(FIGHT_CLUB_WINS) >= 1
    }),
    (60, "the save has both dance mega wins", |s| {
        s.element(DANCE_WINS, 1, 1, 0) != 0 && s.element(DANCE_WINS, 2, 1, 0) != 0
    }),
    (61, "the save has every drug war done", |s| {
        let total = s.global(DRUG_WARS_TOTAL);
        total > 0 && s.global(DRUG_WARS_DONE) >= total
    }),
    (63, "the save has The Ballad of Gay Tony finished", |s| {
        s.passed("E2EndCredits")
    }),
    (64, "the save has 80% flair on every mission", |s| {
        flair_at_least(s, GOOD_FLAIR)
    }),
    (65, "the save has 100% flair on every mission", |s| {
        flair_at_least(s, FULL_FLAIR)
    }),
];

fn flair_at_least(save: &Save, wanted: i32) -> bool {
    (0..MISSION_FLAIR_COUNT).all(|index| save.element(MISSION_FLAIR, index, 1, 0) >= wanted)
}

const RULES: &[Rule] = &[
    (1, "the save has Roman1 passed", |s| s.passed("Roman1")),
    (20, "the save has Roman7 passed", |s| s.passed("Roman7")),
    (16, "the save has Roman11 passed", |s| s.passed("Roman11")),
    (26, "the save has Ray4 passed", |s| s.passed("Ray4")),
    (34, "the save has Gerry3b passed", |s| s.passed("Gerry3b")),
    (37, "the save has Roman14 passed", |s| s.passed("Roman14")),
    (38, "the save has the story finished", |s| {
        s.passed("Finale2") || (s.global(CREDITS_ROLLED) == 1 && s.global(CREDITS_DONE) == 1)
    }),
    (39, "the save finished the story within 30 hours", |s| {
        let hours = s.float_global(STORY_HOURS);
        s.global(CREDITS_ROLLED) == 1
            && s.global(CREDITS_DONE) == 1
            && hours > 0.0
            && hours <= STORY_HOURS_LIMIT
    }),
    (9, "the save has Roman's special ability", |s| {
        s.ability(ROMAN)
    }),
    (13, "the save has Jacob's special ability", |s| {
        s.ability(JACOB)
    }),
    (24, "the save has Brucie's special ability", |s| {
        s.ability(BRUCIE)
    }),
    (33, "the save has Packie's special ability", |s| {
        s.ability(PACKIE)
    }),
    (27, "the save has Alderney open", |s| {
        s.element(ISLANDS, ALDERNEY, 1, 0) == 1
            || s.int_stat(ISLANDS_UNLOCKED) >= ISLANDS_FOR_ALDERNEY
    }),
    (22, "the save has every helicopter tour taken", |s| {
        HELI_TOURS.clone().all(|index| s.global(index) != 0)
    }),
    (32, "the save has every bridge flown under", |s| {
        (0..BRIDGE_COUNT).all(|index| s.element(BRIDGES, index, 1, 0) != 0)
    }),
    (36, "the save has every random character met", |s| {
        let target = s.global(RANDOMS_TARGET);
        target > 0 && s.global(RANDOMS_MET) >= target
    }),
    (35, "the save has the friendship award flag", |s| {
        s.protected(FRIEND_AWARDS) & FRIENDS_LIKE_YOU != 0
    }),
    (12, "the save has Jacob's drug runs done", |s| {
        s.odd_job(DRUG_RUNS) || s.int_stat(DRUG_DELIVERIES) >= DRUG_DELIVERIES_NEEDED
    }),
    (17, "the save has the Exotic Exports list done", |s| {
        s.odd_job(EXOTIC_EXPORTS) || s.int_stat(CARS_EXPORTED) >= CARS_EXPORTED_NEEDED
    }),
    (30, "the save has every assassination done", |s| {
        s.odd_job(ASSASSINATIONS)
    }),
    (28, "the save has 30 Stevie cars delivered", |s| {
        s.int_stat(CAR_THEFTS) >= CAR_THEFTS_NEEDED
    }),
    (6, "the save has 20 street races won", |s| {
        s.int_stat(RACE_WINS) >= RACE_WINS_NEEDED
    }),
    (2, "the save has a darts game won", |s| {
        s.int_stat(DART_WINS) >= 1
    }),
    (23, "the save has a date done", |s| s.int_stat(DATES) >= 1),
    (3, "the save has a pool game won", |s| {
        s.int_stat(POOL_WINS) >= 1
    }),
    (19, "the save has 20 vigilante missions done", |s| {
        s.int_stat(VIGILANTE) >= VIGILANTE_NEEDED
    }),
    (18, "the save has 30 most wanted done", |s| {
        s.int_stat(MOST_WANTED) >= MOST_WANTED_NEEDED
    }),
    (29, "the save has 50 unique stunt jumps done", |s| {
        s.int_stat(STUNT_JUMPS) >= STUNT_JUMPS_NEEDED
    }),
    (31, "the save has 200 pigeons exterminated", |s| {
        s.int_stat(PIGEONS) >= PIGEONS_NEEDED
    }),
    (7, "the save has a 150 foot wheelie", |s| {
        s.float_stat(WHEELIE) >= WHEELIE_FEET_NEEDED
    }),
    (40, "the save is at 100% completion", |s| {
        s.float_stat(COMPLETION) >= FULL_COMPLETION
    }),
];

pub(super) fn install(scanner: &Scanner) -> String {
    let globals = found(scanner, GLOBALS_PATTERN, "the script globals").ok();
    let stats = found(scanner, STATS_PATTERN, "the stat getter").ok();
    let tables = globals.zip(stats).and_then(|(globals, stats)| {
        Some(Tables {
            globals: read::<u32>(globals + GLOBALS_AT)? as usize,
            protected: read::<u32>(globals + PROTECTED_AT)? as usize,
            floats: read::<u32>(stats + FLOAT_STATS_AT)? as usize,
            ints: read::<u32>(stats + INT_STATS_AT)? as usize,
        })
    });
    let Some(tables) = tables else {
        return "earlier unlocks from the save are off (script tables not found)".into();
    };
    if !STARTED.swap(true, Ordering::AcqRel) {
        let _ = std::thread::Builder::new()
            .name("hydra-gta4-save-check".into())
            .spawn(move || watch(tables));
    }
    "earlier unlocks read from the save".into()
}

fn save(tables: &Tables) -> Option<Save> {
    let globals = read::<u32>(tables.globals).filter(|address| *address != 0)? as usize;
    let protected = read::<u32>(tables.protected).unwrap_or(0) as usize;
    let mut save = Save {
        globals,
        protected,
        floats: tables.floats,
        ints: tables.ints,
        story: Story::Liberty,
    };
    save.detect().then_some(save)
}

fn label(story: Story) -> &'static str {
    match story {
        Story::Liberty => "story",
        Story::Lost => "The Lost and Damned",
        Story::Ballad => "The Ballad of Gay Tony",
    }
}

fn watch(tables: Tables) {
    let mut reported: HashSet<i32> = HashSet::new();
    let mut announced: Option<Story> = None;
    loop {
        std::thread::sleep(CHECK_EVERY);
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let Some(save) = save(&tables) else {
                return;
            };
            if announced != Some(save.story) {
                announced = Some(save.story);
                info!("Reading the {} save for earlier unlocks", label(save.story));
            }
            let rules = match save.story {
                Story::Liberty => RULES,
                Story::Lost => LOST_RULES,
                Story::Ballad => BALLAD_RULES,
            };
            for (id, reason, holds) in rules {
                let Some(name) = super::name(*id) else {
                    continue;
                };
                if reported.contains(id) || store::earned(name) || !holds(&save) {
                    continue;
                }
                reported.insert(*id);
                info!("{name} was already earned: {reason}");
                store::restore(name.to_string());
            }
        }));
    }
}
