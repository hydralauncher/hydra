mod hooks;
mod wgl;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use hydra_overlay_client::frame;
use hydra_overlay_client::gl::{Outcome, Painter, Probe};
use hydra_overlay_protocol::{Api, reason};

use crate::clock::now_ms;
use crate::link::{Link, link};
use wgl::{Surface, Wgl, same_drawable, surface, wgl};

pub(crate) use hooks::Installation;

const DORMANT_AFTER_MS: u32 = 5000;

type Entries = Mutex<HashMap<usize, Arc<Mutex<Entry>>>>;

static ENTRIES: OnceLock<Entries> = OnceLock::new();

fn entries() -> &'static Entries {
    ENTRIES.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) struct Entry {
    painter: Painter,
    last_seen_ms: u32,
    hdc: usize,
}

impl Entry {
    fn new(now: u32) -> Self {
        Self {
            painter: Painter::default(),
            last_seen_ms: now,
            hdc: 0,
        }
    }

    fn release(&mut self, wgl: &Wgl, context: usize) {
        if !self.painter.holds_objects() {
            return;
        }
        if wgl.context() == context {
            self.painter.discard();
            return;
        }
        if self.hdc == 0 {
            return;
        }
        let Some(previous) = wgl.binding() else {
            return;
        };
        if wgl.make_current(self.hdc, context) {
            self.painter.discard();
        }
        wgl.restore(&previous);
    }

    fn swap(&mut self, wgl: &Wgl, hdc: usize, link: &Link, now: u32) {
        self.last_seen_ms = now;
        self.hdc = hdc;
        let resolve = |name: &std::ffi::CStr| wgl.resolve(name);
        match self.painter.probe(&resolve) {
            Probe::Unavailable => return,
            Probe::First { supported } => {
                let (width, height) = match surface(hdc) {
                    Surface::Window(width, height) => (width, height),
                    Surface::Hidden | Surface::Unknown => (0, 0),
                };
                link.note_api(Api::OpenGL, width, height);
                if !supported {
                    link.note_error(reason::GL_UNSUPPORTED);
                }
            }
            Probe::Known => {}
        }
        if !self.painter.usable(now) || !link.drawable(now) {
            return;
        }
        let size = match surface(hdc) {
            Surface::Hidden => return,
            Surface::Window(width, height) => Some((width, height)),
            Surface::Unknown => None,
        };
        let Some(frame) = frame::current(link.view()) else {
            return;
        };
        match self.painter.paint(&resolve, &frame, size, now) {
            Outcome::Drawn(width, height) => {
                link.note_gl_draw(now, width, height, frame.seq);
                link.note_error(reason::NONE);
            }
            Outcome::Skipped => {}
            Outcome::Failed(code) => link.note_error(code),
        }
    }
}

fn entry_for(context: usize, now: u32) -> Option<Arc<Mutex<Entry>>> {
    let mut map = entries().try_lock().ok()?;
    Some(
        map.entry(context)
            .or_insert_with(|| Arc::new(Mutex::new(Entry::new(now))))
            .clone(),
    )
}

pub(crate) fn before_swap(hdc: usize) {
    let Some(link) = link() else {
        return;
    };
    let Some(wgl) = wgl() else {
        return;
    };
    let context = wgl.context();
    if context == 0 {
        return;
    }
    let now = now_ms();
    // Not the device context: a game may take a new one for every frame.
    link.note_present(now, context);
    if !same_drawable(hdc, wgl.device_context()) {
        return;
    }
    let Some(entry) = entry_for(context, now) else {
        return;
    };
    if let Ok(mut entry) = entry.try_lock() {
        entry.swap(wgl, hdc, link, now);
    }
}

pub(crate) fn forget(context: usize) {
    let removed = entries()
        .lock()
        .ok()
        .and_then(|mut map| map.remove(&context));
    let (Some(entry), Some(wgl)) = (removed, wgl::wgl()) else {
        return;
    };
    if let Ok(mut entry) = entry.lock() {
        entry.release(wgl, context);
    }
}

pub(crate) fn prune(now: u32) -> u32 {
    let Ok(map) = entries().lock() else {
        return 0;
    };
    map.values()
        .filter(|entry| {
            entry.try_lock().map_or(true, |entry| {
                now.wrapping_sub(entry.last_seen_ms) <= DORMANT_AFTER_MS
            })
        })
        .count() as u32
}
