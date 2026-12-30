use std::cell::Cell;
use std::collections::HashMap;
use std::ffi::CStr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use hydra_overlay_client::clock::now_ms;
use hydra_overlay_client::gl::{Orphan, Outcome, Painter, Probe};
use hydra_overlay_client::guard::guarded;
use hydra_overlay_client::{frame, link};
use hydra_overlay_protocol::{Api, ProcessKind, hooks, reason};

const MAX_ORPHANS: usize = 256;

#[derive(Default)]
struct Entry {
    painter: Painter,
    orphans_seen: u64,
}

type Contexts = Mutex<HashMap<usize, Arc<Mutex<Entry>>>>;

static CONTEXTS: OnceLock<Contexts> = OnceLock::new();
static ORPHANS: Mutex<Vec<(u64, Orphan)>> = Mutex::new(Vec::new());
static LAST_ORPHAN: AtomicU64 = AtomicU64::new(0);

impl Entry {
    fn reclaim_orphans(&mut self) {
        if !self.painter.holds_objects() || self.orphans_seen == LAST_ORPHAN.load(Ordering::Acquire)
        {
            return;
        }
        let Ok(mut orphans) = ORPHANS.try_lock() else {
            return;
        };
        orphans.retain(|(serial, orphan)| {
            *serial <= self.orphans_seen || !self.painter.reclaim(orphan)
        });
        self.orphans_seen = LAST_ORPHAN.load(Ordering::Acquire);
    }
}

fn keep_orphan(orphan: Orphan) {
    let mut orphans = ORPHANS.lock().unwrap_or_else(PoisonError::into_inner);
    if orphans.len() == MAX_ORPHANS {
        orphans.remove(0);
    }
    let serial = LAST_ORPHAN.load(Ordering::Acquire) + 1;
    orphans.push((serial, orphan));
    LAST_ORPHAN.store(serial, Ordering::Release);
}

thread_local! {
    static SWAPPING: Cell<bool> = const { Cell::new(false) };
}

pub(crate) struct Swapping;

impl Swapping {
    pub(crate) fn enter() -> Option<Self> {
        SWAPPING
            .try_with(|swapping| (!swapping.replace(true)).then(|| Self))
            .ok()
            .flatten()
    }
}

impl Drop for Swapping {
    fn drop(&mut self) {
        let _ = SWAPPING.try_with(|swapping| swapping.set(false));
    }
}

fn contexts() -> &'static Contexts {
    CONTEXTS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) struct Surface {
    pub(crate) context: usize,
    pub(crate) size: Option<(u32, u32)>,
    pub(crate) resolve: fn(&CStr) -> Option<usize>,
}

/// `target` is the window or surface being swapped.
pub(crate) fn before_swap(target: usize, surface: impl FnOnce() -> Option<Surface>) -> bool {
    guarded(|| {
        let link = link::current(ProcessKind::Gl)?;
        let now = now_ms();
        link.note_present(now, target as u64);
        if let Some(surface) = surface() {
            paint(&link, now, &surface);
        }
        Some(())
    })
    .flatten()
    .is_some()
}

fn paint(link: &link::Link, now: u32, surface: &Surface) {
    let entry = {
        let Ok(mut contexts) = contexts().try_lock() else {
            return;
        };
        contexts.entry(surface.context).or_default().clone()
    };
    let Ok(mut entry) = entry.try_lock() else {
        return;
    };
    let painter = &mut entry.painter;
    match painter.probe(&surface.resolve) {
        Probe::Unavailable => return,
        Probe::First { supported } => {
            let (width, height) = surface.size.unwrap_or_default();
            link.note_hooks(hooks::GL);
            link.note_api(Api::OpenGL, width, height);
            if !supported {
                link.note_error(reason::GL_UNSUPPORTED);
            }
        }
        Probe::Known => {}
    }
    if !painter.usable(now) || !link.drawable(now) {
        return;
    }
    let Some(frame) = frame::current(link.view()) else {
        return;
    };
    match painter.paint(&surface.resolve, &frame, surface.size, now) {
        Outcome::Drawn(width, height) => link.note_gl_draw(now, width, height, frame.seq),
        Outcome::Skipped => {}
        Outcome::Failed(code) => link.note_error(code),
    }
    entry.reclaim_orphans();
}

pub(crate) fn forget(context: usize, current: bool) {
    guarded(|| {
        let entry = CONTEXTS
            .get()?
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&context)?;
        let mut entry = entry.lock().unwrap_or_else(PoisonError::into_inner);
        if current {
            entry.painter.discard();
        } else if let Some(orphan) = entry.painter.abandon() {
            keep_orphan(orphan);
        }
        Some(())
    });
}
