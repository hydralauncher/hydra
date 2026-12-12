use std::sync::atomic::{AtomicUsize, Ordering};

use super::passed::{self, PassedList};
use super::{found, hook};
use crate::memory::{Scanner, read};

mod retro;

const AWARD_PATTERN: &str =
    "8B 0D ? ? ? ? 53 32 DB 33 C0 56 8B 74 24 0C 85 C9 7E ? 3B 34 85 ? ? ? ?";
const COUNT_OFFSET: usize = 2;
const LIST_OFFSET: usize = 23;
const CAPACITY: usize = 80;
const HIGHEST: i32 = 65;
const NAMES: [&str; 65] = [
    "THETOUR",
    "SCOREDARTGAME",
    "POOLWIN",
    "QUBBEAT",
    "MELEECOUNTER",
    "STREETRACE",
    "BIKEWHEELIE",
    "TURKEY",
    "SATAXI",
    "CARROLLS",
    "LOSERATING",
    "DRUGDONE",
    "SAGUNCAR",
    "CHAINREACTION",
    "WANTEDLEVEL6STARSURVIVAL",
    "KEYMISSION1",
    "IMPORTDONE",
    "WANTEDDONE",
    "VIGILDONE",
    "KEYMISSION0",
    "TAXIPASSANGER",
    "ALLHELITOURTAKEN",
    "DATING",
    "SAHELI",
    "HALFMILLION",
    "KEYMISSION2",
    "OPENEDALDERNEY",
    "SMSTHEFTDONE",
    "USJDONE",
    "ASSASSIN",
    "HIDDENPACKAGES",
    "UNDERALLBRIDGES",
    "SABOMBCAR",
    "KEYMISSION3",
    "FRIENDSLIKEYOU",
    "METRANDOM",
    "KEYMISSION4",
    "STORYDONE",
    "STREETLIGHTSDOWN",
    "GAMECOMPLETION100",
    "",
    "",
    "",
    "",
    "",
    "",
    "",
    "",
    "",
    "",
    "E1INTRO",
    "E1BECOMELEADER",
    "E1FINISHSTORY",
    "E1KNOCKOFF",
    "E1BUDDYSTAT",
    "E2BASEJUMP",
    "E2TRINITY",
    "E2GOLF",
    "E2FIGHTC",
    "E2DANCE",
    "E2DRUGS",
    "E2FREEFALL",
    "E2STORY",
    "E2FAIRFLAIR",
    "E2ALLFLAIR",
];

static ORIGINAL_AWARD: AtomicUsize = AtomicUsize::new(0);

type Award = unsafe extern "C" fn(i32) -> bool;

fn name(id: i32) -> Option<&'static str> {
    let index = usize::try_from(id).ok()?.checked_sub(1)?;
    NAMES.get(index).copied().filter(|name| !name.is_empty())
}

pub(super) fn install(scanner: &Scanner) -> Result<String, String> {
    let award = found(scanner, AWARD_PATTERN, "the achievement award function")?;
    let count: u32 = read(award + COUNT_OFFSET).ok_or("the earned count is unreadable")?;
    let list: u32 = read(award + LIST_OFFSET).ok_or("the earned list is unreadable")?;
    hook(award, award_detour as *mut _, &ORIGINAL_AWARD)?;
    passed::watch(
        PassedList {
            count: count as usize,
            list: list as usize,
            capacity: CAPACITY,
            highest: HIGHEST,
        },
        name,
    );
    let saved = retro::install(scanner);
    Ok(format!(
        "the award function at {award:#x} is hooked, earned list at {list:#x}, {saved}"
    ))
}

unsafe extern "C" fn award_detour(id: i32) -> bool {
    let address = ORIGINAL_AWARD.load(Ordering::Acquire);
    let result = if address == 0 {
        false
    } else {
        let original = unsafe { std::mem::transmute::<usize, Award>(address) };
        unsafe { original(id) }
    };
    let _ = std::panic::catch_unwind(|| passed::award(id, name));
    result
}
