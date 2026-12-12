mod lookup;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use hydra_overlay_protocol::{
    Api, HostWatch, ProcessKind, ProcessSlot, SessionView, VERSION, reason,
};
use parking_lot::{Mutex, RwLock};

use crate::clock::now_ms;
use crate::diag;

#[cfg(unix)]
use unix as platform;
#[cfg(windows)]
use windows as platform;

const RETRY_MS: u32 = 1000;
const GL_YIELD_MS: u32 = 1000;

static CURRENT: RwLock<Option<Arc<Link>>> = RwLock::new(None);
static LAST_LOOKUP: AtomicU32 = AtomicU32::new(0);
static LOOKUP: Mutex<bool> = Mutex::new(false);

struct Mapping {
    view: SessionView,
    address: usize,
}

impl Drop for Mapping {
    fn drop(&mut self) {
        platform::unmap(self.address);
    }
}

pub(crate) struct Link {
    mapping: Mapping,
    pid: u32,
    watch: Mutex<HostWatch>,
    slot: Mutex<Option<usize>>,
}

impl Link {
    fn new(mapping: Mapping) -> Self {
        Self {
            mapping,
            pid: std::process::id(),
            watch: Mutex::new(HostWatch::new()),
            slot: Mutex::new(None),
        }
    }

    pub(crate) fn view(&self) -> &SessionView {
        &self.mapping.view
    }

    pub(crate) fn host_alive(&self, now: u32) -> bool {
        match self.watch.try_lock() {
            Some(mut watch) => watch.is_alive(self.view(), now),
            None => true,
        }
    }

    pub(crate) fn drawable(&self, now: u32) -> bool {
        self.view().visible() && self.view().frame_seq() != 0 && self.host_alive(now)
    }

    fn slot(&self) -> Option<ProcessSlot<'_>> {
        let mut held = self.slot.lock();
        if let Some(slot) = held
            .and_then(|index| self.view().process_slot(index))
            .filter(|slot| slot.pid() == self.pid)
        {
            return Some(slot);
        }
        let claimed = self.view().claim_process_slot(
            self.pid,
            now_ms() ^ self.pid,
            ProcessKind::Vulkan,
            VERSION,
        );
        *held = claimed.map(|(index, _)| index);
        claimed.map(|(_, slot)| slot)
    }

    pub(crate) fn yields_to_gl(&self, now: u32) -> bool {
        self.slot().is_some_and(|slot| {
            let last = slot.gl_draw();
            last != 0 && now.wrapping_sub(last) < GL_YIELD_MS
        })
    }

    pub(crate) fn note_present(&self, now: u32) {
        if let Some(slot) = self.slot() {
            slot.record_present(now);
        }
    }

    pub(crate) fn note_extent(&self, width: u32, height: u32) {
        if let Some(slot) = self.slot() {
            slot.set_api(Api::Vulkan, width, height);
        }
    }

    pub(crate) fn note_composite(&self, now: u32) {
        if let Some(slot) = self.slot() {
            slot.set_vulkan_present(now.max(1));
        }
    }

    pub(crate) fn note_draw(&self, now: u32, width: u32, height: u32, seq: u32) {
        if let Some(slot) = self.slot() {
            slot.record_draw(now, Api::Vulkan, width, height, seq);
            if slot.last_error() != reason::NONE {
                slot.set_error(reason::NONE);
            }
        }
    }

    pub(crate) fn note_swap_chains(&self, count: u32) {
        if let Some(slot) = self.slot() {
            slot.set_swap_chains(count);
        }
    }

    pub(crate) fn note_error(&self, code: u32) {
        if let Some(slot) = self.slot() {
            slot.set_error(code);
        }
    }
}

fn due(now: u32) -> bool {
    let last = LAST_LOOKUP.load(Ordering::Acquire);
    last == 0 || now.max(1).wrapping_sub(last) >= RETRY_MS
}

pub(crate) fn current() -> Option<Arc<Link>> {
    if std::env::var_os(hydra_overlay_protocol::ENV_DISABLE).is_some() {
        return None;
    }
    let now = now_ms();
    let held = CURRENT.read().clone();
    match &held {
        Some(link) if link.host_alive(now) => return held,
        _ if !due(now) => return held,
        _ => {}
    }
    refresh(held, now)
}

fn refresh(held: Option<Arc<Link>>, now: u32) -> Option<Arc<Link>> {
    let Some(mut searching) = LOOKUP.try_lock() else {
        return held;
    };
    if !due(now) {
        return held;
    }
    LAST_LOOKUP.store(now.max(1), Ordering::Release);
    let found = lookup::resolve();
    let Some((view, source)) = found.session else {
        if !*searching {
            *searching = true;
            diag::note(format_args!("no session yet: {}", found.tried));
        }
        return held;
    };
    if held
        .as_ref()
        .is_some_and(|link| link.view().heartbeat() == view.view.heartbeat())
    {
        return held;
    }
    *searching = false;
    diag::note(format_args!("session found through {source}"));
    let link = Arc::new(Link::new(view));
    *CURRENT.write() = Some(link.clone());
    Some(link)
}
