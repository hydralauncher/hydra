use std::cell::Cell;
use std::panic::{self, AssertUnwindSafe};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::core::{s, w};

use crate::clock::now_ms;

const FIRST_PAUSE_MS: u32 = 1000;
const LONGEST_PAUSE_MS: u32 = 60_000;

#[derive(Clone, Copy)]
pub(crate) enum Family {
    Present = 1,
    Queue = 2,
    Gl = 4,
    Release = 8,
}

thread_local! {
    static ACTIVE: Cell<u8> = const { Cell::new(0) };
    static PRESENTING: Cell<usize> = const { Cell::new(0) };
    static PRESENTED: Cell<usize> = const { Cell::new(0) };
    static SUBMITTING: Cell<bool> = const { Cell::new(false) };
}

const MAX_FAULT_EXPONENT: u32 = 16;
static FAULTS: AtomicU32 = AtomicU32::new(0);
static PAUSED_UNTIL: AtomicU32 = AtomicU32::new(0);
static PAUSED: AtomicU32 = AtomicU32::new(0);

pub(crate) struct Reentry(Family);

impl Reentry {
    pub(crate) fn enter(family: Family) -> Option<Self> {
        ACTIVE
            .try_with(|active| {
                if active.get() & family as u8 != 0 {
                    None
                } else {
                    active.set(active.get() | family as u8);
                    Some(Self(family))
                }
            })
            .ok()
            .flatten()
    }
}

impl Drop for Reentry {
    fn drop(&mut self) {
        let _ = ACTIVE.try_with(|active| active.set(active.get() & !(self.0 as u8)));
    }
}

pub(crate) struct Presenting;

impl Presenting {
    pub(crate) fn begin(swap_chain: usize) -> Self {
        let _ = PRESENTING.try_with(|presenting| presenting.set(swap_chain));
        Self
    }
}

impl Drop for Presenting {
    fn drop(&mut self) {
        let _ = PRESENTING.try_with(|presenting| {
            let _ = PRESENTED.try_with(|presented| presented.set(presenting.get()));
            presenting.set(0);
        });
    }
}

pub(crate) fn presenting() -> usize {
    PRESENTING.try_with(Cell::get).unwrap_or(0)
}

pub(crate) fn has_presented() -> bool {
    PRESENTED.try_with(Cell::get).unwrap_or(0) != 0
}

pub(crate) fn take_presented() -> usize {
    PRESENTED
        .try_with(|presented| presented.replace(0))
        .unwrap_or(0)
}

pub(crate) struct Submitting;

impl Submitting {
    pub(crate) fn begin() -> Self {
        let _ = SUBMITTING.try_with(|submitting| submitting.set(true));
        Self
    }
}

impl Drop for Submitting {
    fn drop(&mut self) {
        let _ = SUBMITTING.try_with(|submitting| submitting.set(false));
    }
}

pub(crate) fn submitting() -> bool {
    SUBMITTING.try_with(Cell::get).unwrap_or(false)
}

type ShutdownInProgress = unsafe extern "system" fn() -> u8;

static SHUTDOWN: OnceLock<Option<ShutdownInProgress>> = OnceLock::new();

pub(crate) fn prepare() {
    SHUTDOWN.get_or_init(|| {
        let ntdll = unsafe { GetModuleHandleW(w!("ntdll.dll")) }.ok()?;
        let routine = unsafe { GetProcAddress(ntdll, s!("RtlDllShutdownInProgress")) }?;
        Some(unsafe {
            std::mem::transmute::<unsafe extern "system" fn() -> isize, ShutdownInProgress>(routine)
        })
    });
}

fn exiting() -> bool {
    SHUTDOWN
        .get()
        .copied()
        .flatten()
        .is_some_and(|routine| unsafe { routine() } != 0)
}

pub(crate) fn running() -> bool {
    if exiting() {
        return false;
    }
    PAUSED.load(Ordering::Acquire) == 0
        || now_ms().wrapping_sub(PAUSED_UNTIL.load(Ordering::Acquire)) < u32::MAX / 2
}

pub(crate) fn guarded(work: impl FnOnce()) -> bool {
    if !running() {
        return false;
    }
    match panic::catch_unwind(AssertUnwindSafe(work)) {
        Ok(()) => {
            FAULTS.store(0, Ordering::Release);
            PAUSED.store(0, Ordering::Release);
            true
        }
        Err(_) => {
            let faults = FAULTS
                .fetch_add(1, Ordering::AcqRel)
                .min(MAX_FAULT_EXPONENT);
            let pause = (FIRST_PAUSE_MS << faults).min(LONGEST_PAUSE_MS);
            PAUSED_UNTIL.store(now_ms().wrapping_add(pause), Ordering::Release);
            PAUSED.store(1, Ordering::Release);
            false
        }
    }
}
