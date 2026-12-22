use std::cell::Cell;
use std::collections::HashMap;
use std::ffi::CStr;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use hydra_overlay_client::clock::now_ms;
use hydra_overlay_client::gl::{Outcome, Painter, Probe};
use hydra_overlay_client::guard::guarded;
use hydra_overlay_client::{frame, link};
use hydra_overlay_protocol::{Api, ProcessKind, hooks, reason};

type Contexts = Mutex<HashMap<usize, Arc<Mutex<Painter>>>>;

static CONTEXTS: OnceLock<Contexts> = OnceLock::new();

thread_local! {
    static SWAPPING: Cell<bool> = const { Cell::new(false) };
}

pub(crate) struct Swapping;

impl Swapping {
    pub(crate) fn enter() -> Option<Self> {
        SWAPPING
            .try_with(|swapping| (!swapping.replace(true)).then_some(Self))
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

pub(crate) fn before_swap(surface: impl FnOnce() -> Option<Surface>) -> bool {
    guarded(|| {
        let link = link::current(ProcessKind::Gl)?;
        let now = now_ms();
        link.note_present(now);
        if let Some(surface) = surface() {
            paint(&link, now, &surface);
        }
        Some(())
    })
    .flatten()
    .is_some()
}

fn paint(link: &link::Link, now: u32, surface: &Surface) {
    let painter = {
        let Ok(mut contexts) = contexts().try_lock() else {
            return;
        };
        contexts.entry(surface.context).or_default().clone()
    };
    let Ok(mut painter) = painter.try_lock() else {
        return;
    };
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
}

pub(crate) fn forget(context: usize, current: bool) {
    guarded(|| {
        let painter = CONTEXTS
            .get()?
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&context)?;
        if current && let Ok(mut painter) = painter.lock() {
            painter.discard();
        }
        Some(())
    });
}
