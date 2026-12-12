mod api;
mod hooks;
mod profile;
mod renderer;
mod state;
mod wgl;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use hydra_overlay_protocol::{Api, reason};

use crate::backoff::Backoff;
use crate::clock::now_ms;
use crate::frame;
use crate::link::{Link, link};
use api::{Basics, Extras, Functions};
use profile::Profile;
use renderer::Renderer;
use state::Saved;
use wgl::{Surface, Wgl, same_drawable, surface, wgl};

pub(crate) use hooks::Installation;

const DORMANT_AFTER_MS: u32 = 5000;
const FIRST_BACKOFF_MS: u32 = 1000;
const LONGEST_BACKOFF_MS: u32 = 60_000;

type Entries = Mutex<HashMap<usize, Arc<Mutex<Entry>>>>;

static ENTRIES: OnceLock<Entries> = OnceLock::new();

fn entries() -> &'static Entries {
    ENTRIES.get_or_init(|| Mutex::new(HashMap::new()))
}

struct Probed {
    basics: Basics,
    profile: Profile,
}

struct Ready {
    functions: Functions,
    extras: Extras,
    renderer: Option<Renderer>,
}

pub(crate) struct Entry {
    probed: Option<Probed>,
    ready: Option<Ready>,
    last_seen_ms: u32,
    hdc: usize,
    backoff: Backoff,
}

impl Entry {
    fn new(now: u32) -> Self {
        Self {
            probed: None,
            ready: None,
            last_seen_ms: now,
            hdc: 0,
            backoff: Backoff::new(FIRST_BACKOFF_MS, LONGEST_BACKOFF_MS),
        }
    }

    fn release(&mut self, wgl: &Wgl, context: usize) {
        let Some(ready) = self.ready.as_mut().filter(|ready| ready.renderer.is_some()) else {
            return;
        };
        if wgl.context() == context {
            ready.discard();
            return;
        }
        if self.hdc == 0 {
            return;
        }
        let Some(previous) = wgl.binding() else {
            return;
        };
        if wgl.make_current(self.hdc, context) {
            ready.discard();
        }
        wgl.restore(&previous);
    }

    fn probe(&mut self, wgl: &Wgl, hdc: usize, link: &Link) -> bool {
        if self.probed.is_some() {
            return true;
        }
        let resolve = |name: &std::ffi::CStr| wgl.resolve(name);
        let Some(basics) = Basics::load(&resolve) else {
            return false;
        };
        let Some(mut profile) = Profile::detect(&basics) else {
            return false;
        };
        profile.refine(&basics, &Extras::load(&resolve));
        let (width, height) = match surface(hdc) {
            Surface::Window(width, height) => (width, height),
            Surface::Hidden | Surface::Unknown => (0, 0),
        };
        link.note_api(Api::OpenGL, width, height);
        if !profile.supported() {
            link.note_error(reason::GL_UNSUPPORTED);
        }
        self.probed = Some(Probed { basics, profile });
        true
    }

    fn swap(&mut self, wgl: &Wgl, hdc: usize, link: &Link, now: u32) {
        self.last_seen_ms = now;
        self.hdc = hdc;
        if !self.probe(wgl, hdc, link) {
            return;
        }
        let Some(probed) = self.probed.as_ref() else {
            return;
        };
        if !probed.profile.supported() || !link.drawable(now) || !self.backoff.ready(now) {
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
        if self.ready.is_none() {
            let resolve = |name: &std::ffi::CStr| wgl.resolve(name);
            match Functions::load(&resolve) {
                Some(functions) => {
                    self.ready = Some(Ready {
                        functions,
                        extras: Extras::load(&resolve).gated(&probed.profile, &probed.basics),
                        renderer: None,
                    });
                }
                None => {
                    self.backoff.fail(now);
                    link.note_error(reason::RENDERER_FAILED);
                    return;
                }
            }
        }
        let (Some(probed), Some(ready)) = (self.probed.as_ref(), self.ready.as_mut()) else {
            return;
        };
        match ready.draw(probed, &frame, size) {
            Outcome::Drawn(width, height) => {
                self.backoff.succeed();
                link.note_gl_draw(now, width, height, frame.seq);
                link.note_error(reason::NONE);
            }
            Outcome::Skipped => {}
            Outcome::Failed(code) => {
                self.backoff.fail(now);
                link.note_error(code);
            }
        }
    }
}

enum Outcome {
    Drawn(u32, u32),
    Skipped,
    Failed(u32),
}

impl Ready {
    fn draw(
        &mut self,
        probed: &Probed,
        frame: &frame::StagedFrame,
        size: Option<(u32, u32)>,
    ) -> Outcome {
        let saved = unsafe {
            Saved::capture(
                &probed.basics,
                &self.functions,
                &self.extras,
                &probed.profile,
            )
        };
        let (width, height) = size.unwrap_or_else(|| saved.viewport_size());
        let placement = frame
            .placement
            .target(frame.width, frame.height, width, height);
        let outcome = if placement.width < 1.0 || placement.height < 1.0 {
            Outcome::Skipped
        } else {
            unsafe {
                saved.apply(
                    &self.functions,
                    &self.extras,
                    [
                        placement.x.round() as i32,
                        (height as f32 - placement.y - placement.height).round() as i32,
                        placement.width.round() as i32,
                        placement.height.round() as i32,
                    ],
                );
            }
            self.render(probed, frame, width, height)
        };
        unsafe { saved.restore(&self.functions, &self.extras) };
        if matches!(outcome, Outcome::Failed(_)) {
            self.discard();
        }
        outcome
    }

    fn render(&mut self, probed: &Probed, frame: &frame::StagedFrame, w: u32, h: u32) -> Outcome {
        let usable = self
            .renderer
            .as_ref()
            .is_some_and(|renderer| unsafe { renderer.is_valid(&self.functions) });
        if !usable {
            self.renderer = None;
            self.renderer = unsafe { Renderer::build(&self.functions, &probed.profile) };
        }
        let Some(renderer) = self.renderer.as_mut() else {
            return Outcome::Failed(reason::RENDERER_FAILED);
        };
        if unsafe { renderer.draw(&self.functions, frame) } {
            Outcome::Drawn(w, h)
        } else {
            Outcome::Failed(reason::UPLOAD_FAILED)
        }
    }

    fn discard(&mut self) {
        if let Some(renderer) = self.renderer.take() {
            unsafe { renderer.release(&self.functions) };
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
    link.note_present(now);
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
