use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::save::{self, Kind, Native};
use super::{OnlineGuard, elapsed_ms, found, hook};
use crate::log::info;
use crate::memory::{Scanner, rip};
use crate::natives::{self, Handler, NativeContext};
use crate::store;

mod retro;

const LEGACY_TABLE_PATTERN: &str = "48 8D 0D ? ? ? ? 48 8B 14 FA E8 ? ? ? ? 48 85 C0 75 0A";
const ENHANCED_TABLE_PATTERN: &str = "4C 8D 0D ? ? ? ? 4C 8D 15 ? ? ? ? 45 31 F6";
const GIVE_ACHIEVEMENT_TO_PLAYER: [u64; 2] = [0x584E_1433_98F9_661C, 0xBEC7_076D_6413_0195];
const NETWORK_IS_GAME_IN_PROGRESS: [u64; 2] = [0x76CD_105B_CAC6_EB9F, 0x10FA_B354_28CC_C9D7];
const HAS_ACHIEVEMENT_BEEN_PASSED: [u64; 2] = [0x3708_8D2C_63AC_4C01, 0x8673_65E1_11A3_B6EB];
const SC_HAS_ACHIEVEMENT_BEEN_PASSED: [u64; 2] = [0xF841_B04B_93D2_7BA9, 0x418D_C16F_AE45_2C1C];
const SAVE_NATIVES: [(&str, Kind, u64); 7] = [
    ("START_SAVE_DATA", Kind::StartData, 0xA2CD_B686_AB54_9D8A),
    (
        "START_SAVE_STRUCT_WITH_SIZE",
        Kind::StartStruct,
        0x2714_FB94_E6EA_C372,
    ),
    (
        "START_SAVE_ARRAY_WITH_SIZE",
        Kind::StartArray,
        0x54DF_1709_2B1F_59BA,
    ),
    ("REGISTER_BOOL_TO_SAVE", Kind::Bool, 0x929D_7CE0_F2CA_D21C),
    ("REGISTER_INT_TO_SAVE", Kind::Int, 0xA40F_AFA5_3DFF_4362),
    ("REGISTER_ENUM_TO_SAVE", Kind::Enum, 0x93C6_79A3_AE20_C964),
    ("REGISTER_FLOAT_TO_SAVE", Kind::Float, 0x3C17_D57F_8A1F_4336),
];
const TICK_NATIVES: [(&str, [u64; 2]); 3] = [
    (
        "GET_GAME_TIMER",
        [0x1DD0_5E81_7C89_C737, 0x9CD2_7B00_4562_8463],
    ),
    (
        "GET_FRAME_COUNT",
        [0x8034_325B_F6D6_E41F, 0xFC82_02EF_C642_E6F2],
    ),
    (
        "PLAYER_PED_ID",
        [0x4A8C_381C_258A_124D, 0xD809_58FC_74E9_88A6],
    ),
];
const FLOW_ACTIVE: &str = "FLOW_STRUCT/isGameflowActive";
const PROGRESS_POLL: Duration = Duration::from_secs(5);
const TICK_POLL_MS: u64 = 5_000;
const DUMP_AFTER: Duration = Duration::from_secs(60);
const LAYOUT_TIMEOUT: Duration = Duration::from_secs(300);
const NAMES: [&str; 77] = [
    "ACH00", "ACH01", "ACH02", "ACH03", "ACH04", "ACH05", "ACH06", "ACH42", "ACH07", "ACH08",
    "ACH09", "ACH10", "ACH11", "ACH50", "ACH12", "ACH13", "ACH14", "ACH15", "ACH16", "ACH17",
    "ACH18", "ACH19", "ACH20", "ACH21", "ACH22", "ACH23", "ACH24", "ACH25", "ACH26", "ACH27",
    "ACH28", "ACH29", "ACH30", "ACH31", "ACH32", "ACH33", "ACH34", "ACH35", "ACH36", "ACH38",
    "ACH39", "ACH40", "ACH41", "ACH43", "ACH45", "ACH46", "ACH47", "ACH48", "ACH49", "ACH51",
    "ACHH1", "ACHH2", "ACHH3", "ACHH4", "ACHH5", "ACHH6", "ACHH7", "ACHH8", "ACHH10", "ACHH11",
    "ACHR2", "ACHR3", "ACHR4", "ACHR5", "ACHR6", "ACHR7", "ACHR8", "ACHR9", "ACHR10", "ACHGO1",
    "ACHGO2", "ACHGO3", "ACHGO4", "ACHGO5", "ACHGO6", "ACHGO7", "ACHGO8",
];

#[derive(Clone, Copy)]
pub(super) enum Generation {
    Legacy,
    Enhanced,
}

impl Generation {
    fn app_id(self) -> &'static str {
        match self {
            Generation::Legacy => "271590",
            Generation::Enhanced => "3240220",
        }
    }
}

static ORIGINAL_GIVE: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_PASSED: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_SC_PASSED: AtomicUsize = AtomicUsize::new(0);
static ONLINE: OnlineGuard = OnlineGuard::new();
static ORIGINAL_TICK: AtomicUsize = AtomicUsize::new(0);
static NOTED: Mutex<Option<HashSet<(&'static str, i32)>>> = Mutex::new(None);
static STATS: OnceLock<retro::Natives> = OnceLock::new();
static FLOW: AtomicBool = AtomicBool::new(false);
static RESTORED: AtomicBool = AtomicBool::new(false);
static NEXT_TICK: AtomicU64 = AtomicU64::new(0);
static TICKING: AtomicBool = AtomicBool::new(false);

pub(super) fn install(scanner: &Scanner, generation: Generation) -> Result<String, String> {
    let pattern = match generation {
        Generation::Legacy => LEGACY_TABLE_PATTERN,
        Generation::Enhanced => ENHANCED_TABLE_PATTERN,
    };
    let site = found(scanner, pattern, "the native registration table")?;
    let table = rip(site + 3).ok_or("the native table is unreadable")?;
    let (hash, give) = GIVE_ACHIEVEMENT_TO_PLAYER
        .iter()
        .find_map(|hash| natives::gta5_handler(table, *hash).map(|handler| (*hash, handler)))
        .ok_or("GIVE_ACHIEVEMENT_TO_PLAYER is not registered yet")?;
    let in_progress = NETWORK_IS_GAME_IN_PROGRESS
        .iter()
        .find_map(|hash| natives::gta5_handler(table, *hash));
    ONLINE.arm(in_progress, "NETWORK_IS_GAME_IN_PROGRESS")?;
    hook(give, give_detour as *mut _, &ORIGINAL_GIVE)?;
    let answered: Vec<&str> = [
        (
            "HAS_ACHIEVEMENT_BEEN_PASSED",
            &HAS_ACHIEVEMENT_BEEN_PASSED,
            passed_detour as *mut _,
            &ORIGINAL_PASSED,
        ),
        (
            "SC_HAS_ACHIEVEMENT_BEEN_PASSED",
            &SC_HAS_ACHIEVEMENT_BEEN_PASSED,
            sc_passed_detour as *mut _,
            &ORIGINAL_SC_PASSED,
        ),
    ]
    .into_iter()
    .filter_map(|(native, hashes, detour, slot)| {
        let handler = hashes
            .iter()
            .find_map(|hash| natives::gta5_handler(table, *hash))?;
        match hook(handler, detour, slot) {
            Ok(()) => Some(native),
            Err(error) => {
                info!("{native} not hooked: {error}");
                None
            }
        }
    })
    .collect();
    let saved: Vec<Native> = SAVE_NATIVES
        .iter()
        .map(|(name, kind, hash)| Native {
            name,
            kind: *kind,
            handler: natives::gta5_handler(table, *hash),
        })
        .collect();
    let watched = save::install(generation.app_id(), &saved);
    let stats = watch_stats(table);
    let _ = std::thread::Builder::new()
        .name("hydra-achievements-save".into())
        .spawn(watch_save);
    Ok(format!(
        "GIVE_ACHIEVEMENT_TO_PLAYER ({hash:#018x}) is hooked (online check on), earlier unlocks answered through [{}], save layout read through {} of {} natives, {stats}",
        answered.join(", "),
        watched.len(),
        SAVE_NATIVES.len()
    ))
}

fn watch_stats(table: usize) -> String {
    let resolved = retro::Natives::resolve(|hash| natives::gta5_handler(table, hash));
    let missing = resolved.missing();
    if !missing.is_empty() {
        info!(
            "Natives not registered for earlier unlocks: [{}]",
            missing.join(", ")
        );
    }
    let _ = STATS.set(resolved);
    for (name, hashes) in TICK_NATIVES {
        let Some(target) = hashes
            .iter()
            .find_map(|hash| natives::gta5_handler(table, *hash))
        else {
            continue;
        };
        match hook(target, tick_detour as *mut _, &ORIGINAL_TICK) {
            Ok(()) => return format!("earlier unlocks from stats checked through {name}"),
            Err(error) => info!("{name} not hooked: {error}"),
        }
    }
    "earlier unlocks from stats off (no game thread hook)".to_string()
}

fn watch_save() {
    let started = Instant::now();
    let mut flow_since: Option<Instant> = None;
    let mut dumped = false;
    let mut warned = false;
    loop {
        std::thread::sleep(PROGRESS_POLL);
        if save::captured() == 0 {
            if !warned && started.elapsed() > LAYOUT_TIMEOUT {
                info!("The save layout was not seen: earlier unlocks from the save are off");
                warned = true;
            }
            continue;
        }
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if ONLINE.online() {
                FLOW.store(false, Ordering::Release);
                return;
            }
            let active = save::int(FLOW_ACTIVE).is_some_and(|value| value != 0);
            FLOW.store(active, Ordering::Release);
            if !active {
                flow_since = None;
                return;
            }
            let since = *flow_since.get_or_insert_with(Instant::now);
            for (mission, id, completed) in retro::missions() {
                restore(
                    id,
                    &format!("the save has mission {mission} completed"),
                    || completed,
                );
            }
            for (id, reason, holds) in retro::SAVED {
                restore(id, reason, holds);
            }
            RESTORED.store(true, Ordering::Release);
            if !dumped && since.elapsed() > DUMP_AFTER {
                let unmet: Vec<&str> = retro::SAVED
                    .iter()
                    .filter_map(|(id, _, _)| name_for(*id))
                    .filter(|name| !store::earned(name))
                    .collect();
                info!("Not earned from the save yet: [{}]", unmet.join(", "));
                save::dump("Grand Theft Auto V saved values (path = value as an integer)");
                dumped = true;
            }
        }));
    }
}

unsafe extern "C" fn tick_detour(context: *mut NativeContext) {
    if let Some(original) = original(&ORIGINAL_TICK) {
        unsafe { original(context) };
    }
    let _ = std::panic::catch_unwind(tick);
}

fn tick() {
    if !FLOW.load(Ordering::Acquire) {
        return;
    }
    let now = elapsed_ms();
    if now < NEXT_TICK.load(Ordering::Relaxed) || TICKING.swap(true, Ordering::Acquire) {
        return;
    }
    NEXT_TICK.store(now + TICK_POLL_MS, Ordering::Relaxed);
    let checked = std::panic::catch_unwind(check_stats);
    TICKING.store(false, Ordering::Release);
    if checked.is_err() {
        info!("The stats check failed");
    }
}

fn check_stats() {
    let Some(stats) = STATS.get() else {
        return;
    };
    if ONLINE.online() {
        return;
    }
    for (id, reason, holds) in retro::NATIVE {
        restore(id, reason, || holds(stats));
    }
}

fn restore(id: i32, reason: &str, holds: impl FnOnce() -> bool) {
    let Some(name) = name_for(id) else {
        return;
    };
    if store::earned(name) || !holds() || !first_time("restored", id) {
        return;
    }
    info!("{name} was already earned: {reason}");
    store::restore(name.to_string());
}

fn original(slot: &AtomicUsize) -> Option<Handler> {
    let address = slot.load(Ordering::Acquire);
    (address != 0).then(|| unsafe { std::mem::transmute::<usize, Handler>(address) })
}

fn name_for(id: i32) -> Option<&'static str> {
    usize::try_from(id)
        .ok()
        .and_then(|id| id.checked_sub(1))
        .and_then(|index| NAMES.get(index))
        .copied()
}

fn achievement_id(context: *mut NativeContext) -> Option<i32> {
    natives::first_argument(context).map(|value| value as u32 as i32)
}

fn name_of(id: Option<i32>) -> Option<(i32, &'static str)> {
    let id = id?;
    let name = name_for(id);
    if name.is_none() && first_time("unknown", id) {
        info!("Unknown achievement id {id}");
    }
    name.map(|name| (id, name))
}

fn first_time(what: &'static str, id: i32) -> bool {
    let mut noted = NOTED.lock().unwrap_or_else(|error| error.into_inner());
    noted.get_or_insert_with(HashSet::new).insert((what, id))
}

unsafe extern "C" fn give_detour(context: *mut NativeContext) {
    let id = achievement_id(context);
    if let Some(original) = original(&ORIGINAL_GIVE) {
        unsafe { original(context) };
    }
    let _ = std::panic::catch_unwind(|| {
        if !ONLINE.online() {
            record(context, id);
        }
    });
}

fn record(context: *mut NativeContext, id: Option<i32>) {
    let Some((id, name)) = name_of(id) else {
        return;
    };
    let accepted = natives::result(context).is_some_and(|value| value != 0);
    if store::earned(name) {
        if first_time("given again", id) {
            info!("The game gave {name} again (Social Club answered {accepted})");
        }
    } else {
        info!("The game gave {name} (Social Club answered {accepted})");
        store::record(name.to_string());
    }
    natives::set_result(context, 1);
}

unsafe extern "C" fn passed_detour(context: *mut NativeContext) {
    answer(context, &ORIGINAL_PASSED, "HAS_ACHIEVEMENT_BEEN_PASSED");
}

unsafe extern "C" fn sc_passed_detour(context: *mut NativeContext) {
    answer(
        context,
        &ORIGINAL_SC_PASSED,
        "SC_HAS_ACHIEVEMENT_BEEN_PASSED",
    );
}

fn answer(context: *mut NativeContext, slot: &AtomicUsize, native: &'static str) {
    let id = achievement_id(context);
    if let Some(original) = original(slot) {
        unsafe { original(context) };
    }
    let _ = std::panic::catch_unwind(|| {
        if ONLINE.online() {
            return;
        }
        let Some((id, name)) = name_of(id) else {
            return;
        };
        let platform = natives::result(context).is_some_and(|value| value != 0);
        let earned = store::earned(name);
        if first_time(native, id) {
            info!("The game asked {native}({name}): Social Club {platform}, recorded {earned}");
        }
        if earned != platform && (earned || RESTORED.load(Ordering::Acquire)) {
            natives::set_result(context, u32::from(earned));
        }
    });
}
