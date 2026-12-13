mod capture;
mod retro;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use super::{OnlineGuard, found, hook};
use crate::log::info;
use crate::memory::{Scanner, rip};
use crate::natives::{self, Handler, NativeContext};
use crate::store;

const COMMAND_TABLE_PATTERN: &str = "4C 8B 1D ? ? ? ? 41 8B C1";
const AWARD_ACHIEVEMENT: u32 = 0xCAA2_4B1A;
const HAS_ACHIEVEMENT_BEEN_PASSED: u32 = 0x136A_5BE9;
const ARE_ACHIEVEMENTS_READY: u32 = 0xC792_A9E0;
const NET_IS_IN_SESSION: u32 = 0x8CA5_4980;
const MAX_ID: i32 = 99;

static ORIGINAL_AWARD: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_PASSED: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_READY: AtomicUsize = AtomicUsize::new(0);
static ONLINE: OnlineGuard = OnlineGuard::new();
static SWEPT: AtomicBool = AtomicBool::new(false);
static SWEEPING: AtomicBool = AtomicBool::new(false);
static PASSED_SEEN: AtomicBool = AtomicBool::new(false);
static READY_SEEN: AtomicBool = AtomicBool::new(false);

pub(super) fn install(scanner: &Scanner) -> Result<String, String> {
    let site = found(scanner, COMMAND_TABLE_PATTERN, "the native command table")?;
    let table = rip(site + 3).ok_or("the native table is unreadable")?;
    let award = natives::rdr1_handler(table, AWARD_ACHIEVEMENT)
        .ok_or("AWARD_ACHIEVEMENT is not registered yet")?;
    let in_session = natives::rdr1_handler(table, NET_IS_IN_SESSION);
    if let Some(check) = in_session {
        ONLINE.arm(Some(check), "NET_IS_IN_SESSION")?;
    }
    hook(award, award_detour as *mut _, &ORIGINAL_AWARD)?;
    let mut extras = Vec::new();
    let passed_handler = natives::rdr1_handler(table, HAS_ACHIEVEMENT_BEEN_PASSED);
    let ready_handler = natives::rdr1_handler(table, ARE_ACHIEVEMENTS_READY);
    if let Some(passed) = passed_handler {
        match hook(passed, passed_detour as *mut _, &ORIGINAL_PASSED) {
            Ok(()) => extras.push("HAS_ACHIEVEMENT_BEEN_PASSED"),
            Err(error) => info!("HAS_ACHIEVEMENT_BEEN_PASSED not hooked: {error}"),
        }
    }
    if let Some(ready) = ready_handler {
        match hook(ready, ready_detour as *mut _, &ORIGINAL_READY) {
            Ok(()) => extras.push("ARE_ACHIEVEMENTS_READY"),
            Err(error) => info!("ARE_ACHIEVEMENTS_READY not hooked: {error}"),
        }
    }
    let taken = [
        award,
        passed_handler.unwrap_or(0),
        ready_handler.unwrap_or(0),
    ];
    let captured = capture::install(table, &taken);
    let saved = retro::install(scanner);
    let online_check = if in_session.is_some() {
        "online check on"
    } else {
        "no online mode in this build"
    };
    Ok(format!(
        "AWARD_ACHIEVEMENT is hooked ({online_check}), earlier unlocks read through [{}], {saved}, {captured}",
        extras.join(", ")
    ))
}

fn original(slot: &AtomicUsize) -> Option<Handler> {
    let address = slot.load(Ordering::Acquire);
    (address != 0).then(|| unsafe { std::mem::transmute::<usize, Handler>(address) })
}

unsafe extern "C" fn award_detour(context: *mut NativeContext) {
    let id = natives::first_argument(context).map(|value| value as u32 as i32);
    if let Some(original) = original(&ORIGINAL_AWARD) {
        unsafe { original(context) };
    }
    let _ = std::panic::catch_unwind(|| {
        if !ONLINE.online() {
            record(id);
        }
    });
}

unsafe extern "C" fn passed_detour(context: *mut NativeContext) {
    if let Some(original) = original(&ORIGINAL_PASSED) {
        unsafe { original(context) };
    }
    let _ = std::panic::catch_unwind(|| {
        if !PASSED_SEEN.swap(true, Ordering::Relaxed) {
            info!("The game asked HAS_ACHIEVEMENT_BEEN_PASSED");
            capture::loaded("HAS_ACHIEVEMENT_BEEN_PASSED");
        }
        sweep();
    });
}

unsafe extern "C" fn ready_detour(context: *mut NativeContext) {
    if let Some(original) = original(&ORIGINAL_READY) {
        unsafe { original(context) };
    }
    let _ = std::panic::catch_unwind(|| {
        if !READY_SEEN.swap(true, Ordering::Relaxed) {
            info!("The game asked ARE_ACHIEVEMENTS_READY");
            capture::loaded("ARE_ACHIEVEMENTS_READY");
        }
        sweep();
    });
}

fn sweep() {
    if SWEPT.load(Ordering::Acquire) || SWEEPING.swap(true, Ordering::Acquire) {
        return;
    }
    let finished = sweep_once();
    if finished {
        SWEPT.store(true, Ordering::Release);
    }
    SWEEPING.store(false, Ordering::Release);
}

fn sweep_once() -> bool {
    if ONLINE.online() {
        return true;
    }
    let (Some(ready), Some(passed)) = (original(&ORIGINAL_READY), original(&ORIGINAL_PASSED))
    else {
        return true;
    };
    if unsafe { natives::call(ready, &[]) } as u32 == 0 {
        return false;
    }
    let earned: Vec<i32> = (0..=MAX_ID)
        .filter(|id| unsafe { natives::call(passed, &[*id as u32 as u64]) } as u32 != 0)
        .collect();
    if earned.len() > MAX_ID as usize {
        info!("Every achievement reads as passed: earlier unlocks ignored");
        return true;
    }
    info!("Earlier unlocks: {earned:?}");
    for id in earned {
        store::restore(format!("ACH{id:02}"));
    }
    true
}

fn record(id: Option<i32>) {
    let Some(id) = id else {
        return;
    };
    info!("AWARD_ACHIEVEMENT({id})");
    if (0..=MAX_ID).contains(&id) {
        store::record(format!("ACH{id:02}"));
    }
}
