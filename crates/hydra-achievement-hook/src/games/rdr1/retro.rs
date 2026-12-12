use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::super::found;
use crate::log::info;
use crate::memory::{Scanner, read, read_text, rip};
use crate::store;

const GLOBALS_PATTERN: &str = "48 63 0D ? ? ? ? 48 89 05";
const PROGRAMS_PATTERN: &str = "4C 8B 1D ? ? ? ? 41 8B CA";
const STATS_GLOBAL: usize = 54_086;
const SLOT_BYTES: usize = 4;
const VALUE_BYTES: usize = 8;
const STAT_COUNT: std::ops::RangeInclusive<i32> = 600..=1000;
const NAME_BYTES: usize = 160;
const CHECK_EVERY: Duration = Duration::from_secs(5);
const MAX_PROGRAMS: u32 = 4096;
const PROGRAM_COUNT_AT: usize = 8;
const PROGRAM_ENTRY_BYTES: usize = 16;
const PROGRAM_AT: usize = 8;
const OUTFITS_GLOBAL: usize = 42_265;
const OUTFIT_VALUES: usize = 9;
const OUTFIT_STATUS: usize = 8;
const OUTFIT_COMPLETE: i32 = 4;
const ELEGANT_SUIT: usize = 3;
const CHALLENGES_GLOBAL: usize = 77_932;
const CHALLENGE_VALUES: usize = 18;
const CHALLENGE_RANK: usize = 8;
const CHALLENGE_DONE: i32 = 10;
const UNDEAD_CHALLENGES: usize = 4;
const TASKS_GLOBAL: usize = 21_684;
const TASK_VALUES: usize = 7;
const MAX_TASKS: usize = 512;
const TASK_STATUS: usize = 4;
const TASK_DONE: i32 = 3;
const TASK_RANK: usize = 20;
const PALE_HORSE: i32 = 0x4001;
const TOMAHAWK: i32 = 0x1095;
const EXPLOSIVE_RIFLE: i32 = 0x10A5;
const STAT_HONOR: usize = 1;
const STAT_FAME: usize = 3;
const STAT_COMPLETION: usize = 5;
const STAT_STORY_MISSIONS: usize = 9;
const STAT_NEW_AUSTIN_MISSIONS: usize = 12;
const STAT_MEXICO_MISSIONS: usize = 13;
const STAT_WEST_ELIZABETH_MISSIONS: usize = 14;
const STAT_BEECHERS_HOPE_MISSIONS: usize = 15;
const STAT_HEADSHOTS: usize = 42;
const STAT_PISTOL_KILLS: std::ops::RangeInclusive<usize> = 183..=190;
const STAT_RIFLE_KILLS: std::ops::RangeInclusive<usize> = 191..=203;
const STAT_MOUNTED_KILLS: std::ops::RangeInclusive<usize> = 209..=211;
const STAT_GRIZZLIES_SKINNED: usize = 276;
const STAT_BUFFALO_KILLED: usize = 320;
const STAT_SPECIES_KILLED: usize = 354;
const STAT_TREASURES_FOUND: usize = 357;
const STAT_BOUNTIES_ALIVE: usize = 359;
const STAT_STRANGER_TASKS: usize = 407;
const STAT_BIGGEST_POKER_POT: usize = 413;
const STAT_FLAWLESS_LIARS_DICE: usize = 431;
const STAT_HORSESHOE_RINGERS: usize = 434;
const STAT_RARE_WEAPONS: usize = 469;
const STAT_LOCATIONS_FOUND: usize = 473;
const STAT_SASQUATCHES_KILLED: usize = 602;
const STAT_CHUPACABRAS_KILLED: usize = 679;
const STATS_EARNINGS: [usize; 2] = [597, 450];
const HIDEOUTS_TWIN_ROCKS_PIKES_GAPTOOTH: [usize; 3] = [459, 462, 463];
const HIDEOUTS_TUMBLEWEED_TESORO: [usize; 2] = [461, 465];
const HIDEOUTS_MERCER_NOSALIDA: [usize; 2] = [464, 466];
const NEW_AUSTIN_MISSIONS: f32 = 24.0;
const MEXICO_MISSIONS: f32 = 17.0;
const WEST_ELIZABETH_MISSIONS: f32 = 7.0;
const BEECHERS_HOPE_MISSIONS: f32 = 9.0;
const STORY_MISSIONS: f32 = 57.0;
const BIG_POKER_POT: f32 = 2000.0;
const STRANGER_TASKS_NEEDED: f32 = 15.0;
const GRIZZLIES_NEEDED: f32 = 18.0;
const EARNINGS_NEEDED: f32 = 10_000.0;
const TREASURES_NEEDED: f32 = 8.0;
const TOP_FAME: f32 = 10_000.0;
const TOP_HONOR: f32 = 4_500.0;
const BUFFALO_NEEDED: f32 = 20.0;
const LOCATIONS_NEEDED: f32 = 94.0;
const FULL_COMPLETION: f32 = 100.0;
const WEAPON_KILLS_NEEDED: f32 = 500.0;
const HEADSHOTS_NEEDED: f32 = 250.0;
const SPECIES_NEEDED: f32 = 26.0;

static STARTED: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Base,
    UndeadNightmare,
}

struct Stats {
    globals: usize,
    first: usize,
}

impl Stats {
    fn get(&self, index: usize) -> f32 {
        read::<f32>(self.first + index * VALUE_BYTES).unwrap_or(0.0)
    }

    fn sum(&self, indices: std::ops::RangeInclusive<usize>) -> f32 {
        indices.map(|index| self.get(index).max(0.0)).sum()
    }

    fn total(&self, indices: &[usize]) -> f32 {
        indices.iter().map(|index| self.get(*index)).sum()
    }

    fn cleared(&self, hideouts: &[usize]) -> bool {
        hideouts.iter().all(|index| self.get(*index) > 0.0)
    }

    fn field(&self, global: usize, element: usize, size: usize, offset: usize) -> Option<i32> {
        let array = self.globals + global * SLOT_BYTES;
        let count = usize::try_from(read::<i32>(array)?).ok()?;
        if element >= count {
            return None;
        }
        read(array + VALUE_BYTES + element * size * VALUE_BYTES + offset)
    }

    fn task(&self, key: i32, offset: usize) -> Option<i32> {
        let array = self.globals + TASKS_GLOBAL * SLOT_BYTES;
        let count = usize::try_from(read::<i32>(array)?).ok()?.min(MAX_TASKS);
        (0..count)
            .map(|element| array + VALUE_BYTES + element * TASK_VALUES * VALUE_BYTES)
            .find(|entry| read::<i32>(*entry) == Some(key))
            .and_then(|entry| read(entry + offset))
    }
}

type Rule = (i32, Mode, &'static str, fn(&Stats) -> bool);

const RULES: &[Rule] = &[
    (
        1,
        Mode::Base,
        "the save has a New Austin mission done",
        |s| s.get(STAT_NEW_AUSTIN_MISSIONS) >= 1.0,
    ),
    (
        2,
        Mode::Base,
        "the save has every New Austin mission done",
        |s| s.get(STAT_NEW_AUSTIN_MISSIONS) >= NEW_AUSTIN_MISSIONS,
    ),
    (
        3,
        Mode::Base,
        "the save has every Mexico mission done",
        |s| s.get(STAT_MEXICO_MISSIONS) >= MEXICO_MISSIONS,
    ),
    (
        4,
        Mode::Base,
        "the save has every Mexico mission done",
        |s| s.get(STAT_MEXICO_MISSIONS) >= MEXICO_MISSIONS,
    ),
    (
        5,
        Mode::Base,
        "the save has every West Elizabeth mission done",
        |s| s.get(STAT_WEST_ELIZABETH_MISSIONS) >= WEST_ELIZABETH_MISSIONS,
    ),
    (
        6,
        Mode::Base,
        "the save has a Beecher's Hope mission done",
        |s| {
            s.get(STAT_WEST_ELIZABETH_MISSIONS) >= WEST_ELIZABETH_MISSIONS
                && s.get(STAT_BEECHERS_HOPE_MISSIONS) >= 1.0
        },
    ),
    (
        7,
        Mode::Base,
        "the save has every Beecher's Hope mission done",
        |s| s.get(STAT_BEECHERS_HOPE_MISSIONS) >= BEECHERS_HOPE_MISSIONS,
    ),
    (
        8,
        Mode::Base,
        "the save has all 57 story missions done",
        |s| s.get(STAT_STORY_MISSIONS) >= STORY_MISSIONS,
    ),
    (
        9,
        Mode::Base,
        "the save's biggest poker pot is over 2000",
        |s| s.get(STAT_BIGGEST_POKER_POT) > BIG_POKER_POT,
    ),
    (
        10,
        Mode::Base,
        "the save has a Liar's Dice game won without losing a die",
        |s| s.get(STAT_FLAWLESS_LIARS_DICE) >= 1.0,
    ),
    (11, Mode::Base, "the save has a horseshoes ringer", |s| {
        s.get(STAT_HORSESHOE_RINGERS) >= 1.0
    }),
    (
        12,
        Mode::Base,
        "the save has Twin Rocks, Pike's Basin and Gaptooth Breach cleared",
        |s| s.cleared(&HIDEOUTS_TWIN_ROCKS_PIKES_GAPTOOTH),
    ),
    (
        13,
        Mode::Base,
        "the save has Tumbleweed and Tesoro Azul cleared",
        |s| s.cleared(&HIDEOUTS_TUMBLEWEED_TESORO),
    ),
    (
        14,
        Mode::Base,
        "the save has Fort Mercer and Nosalida cleared",
        |s| s.cleared(&HIDEOUTS_MERCER_NOSALIDA),
    ),
    (16, Mode::Base, "the save has a stranger task done", |s| {
        s.get(STAT_STRANGER_TASKS) >= 1.0
    }),
    (17, Mode::Base, "the save has 15 stranger tasks done", |s| {
        s.get(STAT_STRANGER_TASKS) >= STRANGER_TASKS_NEEDED
    }),
    (
        19,
        Mode::Base,
        "the save has a bounty brought in alive",
        |s| s.get(STAT_BOUNTIES_ALIVE) >= 1.0,
    ),
    (21, Mode::Base, "the save has a rare weapon bought", |s| {
        s.get(STAT_RARE_WEAPONS) >= 1.0
    }),
    (22, Mode::Base, "the save has 18 grizzlies skinned", |s| {
        s.get(STAT_GRIZZLIES_SKINNED) >= GRIZZLIES_NEEDED
    }),
    (23, Mode::Base, "the save has the Elegant Suit", |s| {
        s.field(OUTFITS_GLOBAL, ELEGANT_SUIT, OUTFIT_VALUES, OUTFIT_STATUS)
            .is_some_and(|status| status & OUTFIT_COMPLETE != 0)
    }),
    (24, Mode::Base, "the save earned over $10,000", |s| {
        s.total(&STATS_EARNINGS) > EARNINGS_NEEDED
    }),
    (
        25,
        Mode::Base,
        "the save has the treasure hunter challenge done",
        |s| s.get(STAT_TREASURES_FOUND) > TREASURES_NEEDED,
    ),
    (
        27,
        Mode::Base,
        "the save has top fame and top or bottom honor",
        |s| {
            s.get(STAT_FAME) >= TOP_FAME
                && (s.get(STAT_HONOR) > TOP_HONOR || s.get(STAT_HONOR) <= -TOP_HONOR)
        },
    ),
    (29, Mode::Base, "the save has 20 buffalo killed", |s| {
        s.get(STAT_BUFFALO_KILLED) >= BUFFALO_NEEDED
    }),
    (30, Mode::Base, "the save has every location found", |s| {
        s.get(STAT_LOCATIONS_FOUND) >= LOCATIONS_NEEDED
    }),
    (32, Mode::Base, "the save reached 100% completion", |s| {
        s.get(STAT_COMPLETION) >= FULL_COMPLETION
    }),
    (
        35,
        Mode::Base,
        "the save has 500 mounted weapon kills",
        |s| s.sum(STAT_MOUNTED_KILLS) >= WEAPON_KILLS_NEEDED,
    ),
    (
        36,
        Mode::Base,
        "the save has 500 pistol and revolver kills",
        |s| s.sum(STAT_PISTOL_KILLS) >= WEAPON_KILLS_NEEDED,
    ),
    (
        37,
        Mode::Base,
        "the save has 500 rifle, repeater and shotgun kills",
        |s| s.sum(STAT_RIFLE_KILLS) >= WEAPON_KILLS_NEEDED,
    ),
    (38, Mode::Base, "the save has 250 headshots", |s| {
        s.get(STAT_HEADSHOTS) >= HEADSHOTS_NEEDED
    }),
    (39, Mode::Base, "the save has every species killed", |s| {
        s.get(STAT_SPECIES_KILLED) >= SPECIES_NEEDED
    }),
    (
        47,
        Mode::UndeadNightmare,
        "the save reached 100% completion",
        |s| s.get(STAT_COMPLETION) >= FULL_COMPLETION,
    ),
];

const UNDEAD_RULES: &[Rule] = &[
    (
        35,
        Mode::UndeadNightmare,
        "the save has 500 mounted weapon kills",
        |s| s.sum(STAT_MOUNTED_KILLS) >= WEAPON_KILLS_NEEDED,
    ),
    (
        36,
        Mode::UndeadNightmare,
        "the save has 500 pistol and revolver kills",
        |s| s.sum(STAT_PISTOL_KILLS) >= WEAPON_KILLS_NEEDED,
    ),
    (
        37,
        Mode::UndeadNightmare,
        "the save has 500 rifle, repeater and shotgun kills",
        |s| s.sum(STAT_RIFLE_KILLS) >= WEAPON_KILLS_NEEDED,
    ),
    (
        38,
        Mode::UndeadNightmare,
        "the save has 250 headshots",
        |s| s.get(STAT_HEADSHOTS) >= HEADSHOTS_NEEDED,
    ),
    (
        40,
        Mode::UndeadNightmare,
        "the save has every tomahawk challenge done",
        |s| {
            s.task(TOMAHAWK, TASK_RANK)
                .is_some_and(|rank| rank >= CHALLENGE_DONE)
        },
    ),
    (
        41,
        Mode::UndeadNightmare,
        "the save has the explosive rifle challenge done",
        |s| {
            s.task(EXPLOSIVE_RIFLE, TASK_RANK)
                .is_some_and(|rank| rank >= CHALLENGE_DONE)
        },
    ),
    (
        45,
        Mode::UndeadNightmare,
        "the save has On a Pale Horse completed",
        |s| s.task(PALE_HORSE, TASK_STATUS) == Some(TASK_DONE),
    ),
    (
        48,
        Mode::UndeadNightmare,
        "the save has every Undead Nightmare challenge at rank 5",
        |s| {
            (0..UNDEAD_CHALLENGES).all(|challenge| {
                s.field(
                    CHALLENGES_GLOBAL,
                    challenge,
                    CHALLENGE_VALUES,
                    CHALLENGE_RANK,
                ) == Some(CHALLENGE_DONE)
            })
        },
    ),
    (
        50,
        Mode::UndeadNightmare,
        "the save has a chupacabra killed",
        |s| s.get(STAT_CHUPACABRAS_KILLED) >= 1.0,
    ),
    (
        51,
        Mode::UndeadNightmare,
        "the save has a sasquatch killed",
        |s| s.get(STAT_SASQUATCHES_KILLED) >= 1.0,
    ),
];

struct Tables {
    globals: usize,
    programs: usize,
}

pub(super) fn install(scanner: &Scanner) -> String {
    let tables = found(scanner, GLOBALS_PATTERN, "the script globals")
        .ok()
        .and_then(|site| rip(site + 7 + 3))
        .zip(
            found(scanner, PROGRAMS_PATTERN, "the script programs")
                .ok()
                .and_then(|site| rip(site + 3)),
        )
        .map(|(globals, programs)| Tables { globals, programs });
    let Some(tables) = tables else {
        return "earlier unlocks from the save are off (script tables not found)".into();
    };
    if !STARTED.swap(true, Ordering::AcqRel) {
        let _ = std::thread::Builder::new()
            .name("hydra-rdr1-save-check".into())
            .spawn(move || watch(tables));
    }
    "earlier unlocks read from the save's stats".into()
}

fn stats(tables: &Tables) -> Option<Stats> {
    let globals: usize = read(tables.globals).filter(|address| *address != 0)?;
    let array = globals + STATS_GLOBAL * SLOT_BYTES;
    let count: i32 = read(array)?;
    STAT_COUNT.contains(&count).then_some(Stats {
        globals,
        first: array + VALUE_BYTES,
    })
}

fn mode(tables: &Tables) -> Option<Mode> {
    let entries: usize = read(tables.programs).filter(|address| *address != 0)?;
    let size: u32 = read(tables.programs + PROGRAM_COUNT_AT)?;
    let mut base = false;
    for index in 0..size.min(MAX_PROGRAMS) as usize {
        let Some(program) =
            read::<usize>(entries + index * PROGRAM_ENTRY_BYTES + PROGRAM_AT).filter(|p| *p != 0)
        else {
            continue;
        };
        let Some(name) = read::<usize>(program).and_then(|text| read_text(text, NAME_BYTES)) else {
            continue;
        };
        let name = name.to_ascii_lowercase().replace('\\', "/");
        if name.ends_with("/main_z") {
            return Some(Mode::UndeadNightmare);
        }
        if name.ends_with("content/main") {
            base = true;
        }
    }
    base.then_some(Mode::Base)
}

fn watch(tables: Tables) {
    let mut reported: HashSet<(i32, bool)> = HashSet::new();
    let mut last_mode = None;
    loop {
        std::thread::sleep(CHECK_EVERY);
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let (Some(stats), Some(mode)) = (stats(&tables), mode(&tables)) else {
                return;
            };
            if last_mode != Some(mode) {
                last_mode = Some(mode);
                info!(
                    "Reading {} saves for earlier unlocks",
                    match mode {
                        Mode::Base => "story",
                        Mode::UndeadNightmare => "Undead Nightmare",
                    }
                );
            }
            for (id, rule_mode, reason, holds) in RULES.iter().chain(UNDEAD_RULES.iter()) {
                if *rule_mode != mode || !holds(&stats) {
                    continue;
                }
                let undead = mode == Mode::UndeadNightmare;
                if reported.insert((*id, undead)) {
                    info!("ACH{id:02}: {reason}");
                }
                store::restore(format!("ACH{id:02}"));
            }
        }));
    }
}
