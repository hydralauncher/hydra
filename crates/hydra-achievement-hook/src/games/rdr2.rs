use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use super::{OnlineGuard, elapsed_ms, found, hook_at_call};
use crate::log::info;
use crate::memory::rip;
use crate::natives::{self, Handler};
use crate::store;

const REGISTRATION_PATTERN: &str = "4C 8B 05 ? ? ? ? 4C 8B C9 49 F7 D1";
const RUN_THREAD_PATTERN: &str = "E8 ? ? ? ? 65 48 8B 0C 25 ? ? ? ? 48 85 F6";
const WRITE_TASK_PATTERN: &str =
    "48 8B 43 08 48 63 48 14 8B 50 10 83 F9 64 75 ? 48 8D 0D ? ? ? ? E8";
const WRITE_CALL_OFFSET: usize = 0x18;
const MAX_WRITTEN: usize = 64;
const CHAL_ACHIEVEMENT_IS_COMPLETE: u64 = 0x77B9_7A82_7739_D434;
const CHAL_ACHIEVEMENT_GET_PROGRESS_INT: u64 = 0x8087_12E4_28F6_97B8;
const STAT_ID_GET_FLOAT: u64 = 0xD7AE_6C9C_9C6A_C54D;
const BIGGEST_FISH_STAT: &str = "BIGGEST_FISH_CAUGHT";
const FISH_CODE: &str = "ACH_FISH";
const FISH_POUNDS: f32 = 16.0;
const NETWORK_IS_GAME_IN_PROGRESS: u64 = 0x10FA_B354_28CC_C9D7;
const POLL_MS: u64 = 250;
const CHALLENGE: &str = "SP_ACHIEVEMENTS";
const LIVE_BATCH: usize = 1;
const CODES: [&str; 51] = [
    "ACH_CHP1",
    "ACH_WNT2",
    "ACH_CHP2",
    "ACH_CHP3",
    "ACH_CHP4",
    "ACH_CHP5",
    "ACH_BE22",
    "ACH_FIN1",
    "ACH_UPGRADE_C",
    "ACH_ENDLESS",
    "ACH_LEND_HAND",
    "ACH_BESTWEST",
    "ACH_GOLDRUSH",
    "ACH_FWB",
    "ACH_MINIGAMES",
    "ACH_B_AND_E",
    "ACH_RCKPT",
    "ACH_FROM_RICH",
    "ACH_TO_POOR",
    "ACH_DST5",
    "ACH_HONOR",
    "ACH_RC",
    "ACH_BOUNTY",
    "ACH_COLLECT",
    "ACH_RESPECT",
    "ACH_COMP_REQS",
    "ACH_ART",
    "ACH_CRAFT",
    "ACH_SKIN",
    "ACH_ZOOLOGIST",
    "ACH_FISH",
    "ACH_UPGR_W",
    "ACH_BEAR",
    "ACH_MP_BONDING",
    "ACH_MP_INTRO",
    "ACH_MP_SERIES",
    "ACH_MP_GUN4HIRE",
    "ACH_MP_FREEMODE",
    "ACH_MP_BUCKLE",
    "ACH_MP_MVP",
    "ACH_MP_HORSES",
    "ACH_MP_RANK10",
    "ACH_MP_RANK50",
    "ACH_MP_COUNTER",
    "ACH_MP_HOME",
    "ACH_MP_CRAFTAMMO",
    "ACH_MP_PERSISTENT",
    "ACH_MP_CRAFT",
    "ACH_MP_BUTCHER",
    "ACH_MP_HERBS",
    "ACH_MP_POSSE",
];

type RunThread = unsafe extern "C" fn(usize, usize, usize, usize, usize) -> u32;
type WriteAchievement = unsafe extern "C" fn(usize, u32) -> u8;

static ORIGINAL_RUN: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_WRITE: AtomicUsize = AtomicUsize::new(0);
static WRITTEN: Mutex<Vec<u32>> = Mutex::new(Vec::new());
static IS_COMPLETE: AtomicUsize = AtomicUsize::new(0);
static GET_PROGRESS: AtomicUsize = AtomicUsize::new(0);
static GET_FLOAT_STAT: AtomicUsize = AtomicUsize::new(0);
static BIGGEST_FISH: Mutex<Option<f32>> = Mutex::new(None);
static PROGRESS: Mutex<Vec<Option<i32>>> = Mutex::new(Vec::new());
static ONLINE: OnlineGuard = OnlineGuard::new();
static NEXT_POLL: AtomicU64 = AtomicU64::new(0);
static POLLING: AtomicBool = AtomicBool::new(false);
static REPORTED: AtomicU64 = AtomicU64::new(0);
static STORE_GENERATION: AtomicUsize = AtomicUsize::new(0);
static CHECKED: AtomicBool = AtomicBool::new(false);
static HASHES: OnceLock<(u32, Vec<u32>)> = OnceLock::new();

pub(super) fn install(scanner: &crate::memory::Scanner) -> Result<String, String> {
    let site = found(
        scanner,
        REGISTRATION_PATTERN,
        "the native registration table",
    )?;
    let seed = rip(site + 3).ok_or("the native seed is unreadable")?;
    let table = rip(site + 0x24 + 3).ok_or("the native table is unreadable")?;
    let is_complete = natives::rdr3_handler(seed, table, CHAL_ACHIEVEMENT_IS_COMPLETE)
        .ok_or("CHAL_ACHIEVEMENT_IS_COMPLETE is not registered yet")?;
    let in_progress = natives::rdr3_handler(seed, table, NETWORK_IS_GAME_IN_PROGRESS);
    let get_progress =
        natives::rdr3_handler(seed, table, CHAL_ACHIEVEMENT_GET_PROGRESS_INT).unwrap_or(0);
    let call_site = found(scanner, RUN_THREAD_PATTERN, "the script thread runner")?;
    let run_thread = rip(call_site + 1).ok_or("the script thread runner is unreadable")?;
    HASHES.get_or_init(|| {
        (
            natives::joaat(CHALLENGE),
            CODES.iter().map(|code| natives::joaat(code)).collect(),
        )
    });
    IS_COMPLETE.store(is_complete, Ordering::Release);
    GET_PROGRESS.store(get_progress, Ordering::Release);
    GET_FLOAT_STAT.store(
        natives::rdr3_handler(seed, table, STAT_ID_GET_FLOAT).unwrap_or(0),
        Ordering::Release,
    );
    ONLINE.arm(in_progress, "NETWORK_IS_GAME_IN_PROGRESS")?;
    hook_at_call(
        call_site,
        run_thread,
        run_thread_detour as *mut _,
        &ORIGINAL_RUN,
    )?;
    Ok(format!(
        "polling {} achievements every {POLL_MS} ms (online check on), {}",
        CODES.len(),
        watch_writes(scanner)
    ))
}

fn watch_writes(scanner: &crate::memory::Scanner) -> String {
    let Some((call, write)) = found(scanner, WRITE_TASK_PATTERN, "the achievement write task")
        .ok()
        .and_then(|site| Some((site + WRITE_CALL_OFFSET - 1, rip(site + WRITE_CALL_OFFSET)?)))
    else {
        return "live unlocks from the write task off (not found)".to_string();
    };
    match hook_at_call(call, write, write_detour as *mut _, &ORIGINAL_WRITE) {
        Ok(()) => "live unlocks caught at the write task".to_string(),
        Err(error) => format!("live unlocks from the write task off ({error})"),
    }
}

unsafe extern "C" fn write_detour(manager: usize, id: u32) -> u8 {
    let original = ORIGINAL_WRITE.load(Ordering::Acquire);
    if original == 0 {
        return 0;
    }
    let original: WriteAchievement = unsafe { std::mem::transmute(original) };
    let accepted = unsafe { original(manager, id) };
    let _ = std::panic::catch_unwind(|| {
        let mut written = WRITTEN.lock().unwrap_or_else(|error| error.into_inner());
        if written.len() < MAX_WRITTEN {
            written.push(id);
        }
    });
    accepted
}

unsafe extern "C" fn run_thread_detour(
    stack: usize,
    globals: usize,
    blocks: usize,
    program: usize,
    context: usize,
) -> u32 {
    let original = ORIGINAL_RUN.load(Ordering::Acquire);
    if original == 0 {
        return 0;
    }
    let original: RunThread = unsafe { std::mem::transmute(original) };
    let state = unsafe { original(stack, globals, blocks, program, context) };
    let _ = std::panic::catch_unwind(poll);
    state
}

fn poll() {
    let now = elapsed_ms();
    if now < NEXT_POLL.load(Ordering::Relaxed) || POLLING.swap(true, Ordering::Acquire) {
        return;
    }
    NEXT_POLL.store(now + POLL_MS, Ordering::Relaxed);
    let checked = std::panic::catch_unwind(check);
    POLLING.store(false, Ordering::Release);
    if checked.is_err() {
        info!("The achievement check failed");
    }
}

fn check() {
    let Some((challenge, codes)) = HASHES.get() else {
        return;
    };
    if ONLINE.online() {
        return;
    }
    let is_complete: Handler = unsafe { std::mem::transmute(IS_COMPLETE.load(Ordering::Acquire)) };
    let generation = store::generation();
    if STORE_GENERATION.swap(generation, Ordering::Relaxed) != generation {
        info!("Hydra's achievement record was reset: checking every achievement again");
        REPORTED.store(0, Ordering::Relaxed);
        CHECKED.store(false, Ordering::Relaxed);
    }
    let mut reported = REPORTED.load(Ordering::Relaxed);
    let mut completed: Vec<usize> = Vec::new();
    for (index, code) in codes.iter().enumerate() {
        let bit = 1u64 << index;
        if reported & bit != 0 {
            continue;
        }
        let complete =
            unsafe { natives::call(is_complete, &[u64::from(*challenge), u64::from(*code)]) }
                as u32;
        if complete != 0 {
            reported |= bit;
            completed.push(index);
        } else {
            note_progress(index, *challenge, *code);
        }
    }
    let written = std::mem::take(&mut *WRITTEN.lock().unwrap_or_else(|error| error.into_inner()));
    for id in written {
        let Some(index) = (id as usize)
            .checked_sub(1)
            .filter(|index| *index < CODES.len())
        else {
            info!("The game wrote achievement {id}, which is not in the list");
            continue;
        };
        info!("The game wrote {} (achievement {id})", CODES[index]);
        let bit = 1u64 << index;
        if reported & bit == 0 {
            reported |= bit;
            completed.push(index);
        }
    }
    if let Some(index) = CODES.iter().position(|code| *code == FISH_CODE)
        && reported & (1u64 << index) == 0
        && biggest_fish().is_some_and(|pounds| pounds >= FISH_POUNDS)
    {
        reported |= 1u64 << index;
        completed.push(index);
    }
    REPORTED.store(reported, Ordering::Relaxed);
    let first = !CHECKED.swap(true, Ordering::Relaxed);
    let live = !first && completed.len() <= LIVE_BATCH;
    for index in completed {
        let name = format!("Achievement{}", index + 1);
        if live {
            info!("{} is complete", CODES[index]);
            store::record(name);
        } else {
            info!("{} was already complete", CODES[index]);
            store::restore(name);
        }
    }
}

fn note_progress(index: usize, challenge: u32, code: u32) {
    let handler = GET_PROGRESS.load(Ordering::Acquire);
    if handler == 0 {
        return;
    }
    let handler: Handler = unsafe { std::mem::transmute(handler) };
    let value = unsafe { natives::call(handler, &[u64::from(challenge), u64::from(code)]) } as i32;
    let mut progress = PROGRESS.lock().unwrap_or_else(|error| error.into_inner());
    if progress.len() < CODES.len() {
        progress.resize(CODES.len(), None);
    }
    let previous = progress[index].replace(value);
    if previous.is_some_and(|previous| previous != value) {
        info!(
            "{} progress {} -> {value}",
            CODES[index],
            previous.unwrap_or_default()
        );
    }
}

fn biggest_fish() -> Option<f32> {
    let handler = GET_FLOAT_STAT.load(Ordering::Acquire);
    if handler == 0 {
        return None;
    }
    let handler: Handler = unsafe { std::mem::transmute(handler) };
    let stat: [u64; 2] = [u64::from(natives::joaat(BIGGEST_FISH_STAT)), 0];
    let mut pounds: f32 = 0.0;
    let found = unsafe {
        natives::call(
            handler,
            &[stat.as_ptr() as u64, &mut pounds as *mut f32 as u64],
        )
    } as u32;
    let pounds = (found != 0).then_some(pounds)?;
    let mut previous = BIGGEST_FISH
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if *previous != Some(pounds) {
        info!("{BIGGEST_FISH_STAT} is {pounds:.2} lb");
        *previous = Some(pounds);
    }
    Some(pounds)
}
