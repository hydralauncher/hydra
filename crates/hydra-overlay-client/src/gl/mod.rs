mod api;
mod profile;
mod renderer;
mod state;

use std::ffi::CStr;

use hydra_overlay_protocol::reason;

use crate::backoff::Backoff;
use crate::frame::StagedFrame;
use api::{Basics, Extras, Functions};
use profile::Profile;
pub use renderer::Orphan;
use renderer::Renderer;
use state::Saved;

const FIRST_BACKOFF_MS: u32 = 1000;
const LONGEST_BACKOFF_MS: u32 = 60_000;

struct Probed {
    basics: Basics,
    profile: Profile,
}

struct Ready {
    functions: Functions,
    extras: Extras,
    renderer: Option<Renderer>,
}

pub enum Probe {
    Unavailable,
    First { supported: bool },
    Known,
}

pub enum Outcome {
    Drawn(u32, u32),
    Skipped,
    Failed(u32),
}

pub struct Painter {
    probed: Option<Probed>,
    ready: Option<Ready>,
    backoff: Backoff,
}

impl Default for Painter {
    fn default() -> Self {
        Self {
            probed: None,
            ready: None,
            backoff: Backoff::new(FIRST_BACKOFF_MS, LONGEST_BACKOFF_MS),
        }
    }
}

impl Painter {
    pub fn probe(&mut self, resolve: &impl Fn(&CStr) -> Option<usize>) -> Probe {
        if self.probed.is_some() {
            return Probe::Known;
        }
        let Some(basics) = Basics::load(resolve) else {
            return Probe::Unavailable;
        };
        let Some(mut profile) = Profile::detect(&basics) else {
            return Probe::Unavailable;
        };
        profile.refine(&basics, &Extras::load(resolve));
        let supported = profile.supported();
        self.probed = Some(Probed { basics, profile });
        Probe::First { supported }
    }

    pub fn usable(&self, now: u32) -> bool {
        self.probed
            .as_ref()
            .is_some_and(|probed| probed.profile.supported())
            && self.backoff.ready(now)
    }

    pub fn paint(
        &mut self,
        resolve: &impl Fn(&CStr) -> Option<usize>,
        frame: &StagedFrame,
        size: Option<(u32, u32)>,
        now: u32,
    ) -> Outcome {
        let Some(probed) = self.probed.as_ref() else {
            return Outcome::Skipped;
        };
        if self.ready.is_none() {
            let Some(functions) = Functions::load(resolve) else {
                self.backoff.fail(now);
                return Outcome::Failed(reason::RENDERER_FAILED);
            };
            self.ready = Some(Ready {
                functions,
                extras: Extras::load(resolve).gated(&probed.profile, &probed.basics),
                renderer: None,
            });
        }
        let Some(ready) = self.ready.as_mut() else {
            return Outcome::Skipped;
        };
        let outcome = ready.draw(probed, frame, size);
        match outcome {
            Outcome::Drawn(..) => self.backoff.succeed(),
            Outcome::Skipped => {}
            Outcome::Failed(_) => self.backoff.fail(now),
        }
        outcome
    }

    pub fn holds_objects(&self) -> bool {
        self.ready
            .as_ref()
            .is_some_and(|ready| ready.renderer.is_some())
    }

    pub fn abandon(&mut self) -> Option<Orphan> {
        self.ready.as_mut()?.renderer.take().map(Renderer::orphan)
    }

    pub fn reclaim(&self, orphan: &Orphan) -> bool {
        self.ready
            .as_ref()
            .is_some_and(|ready| unsafe { orphan.release(&ready.functions) })
    }

    pub fn discard(&mut self) {
        if let Some(ready) = self.ready.as_mut() {
            ready.discard();
        }
    }
}

impl Ready {
    fn draw(&mut self, probed: &Probed, frame: &StagedFrame, size: Option<(u32, u32)>) -> Outcome {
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

    fn render(&mut self, probed: &Probed, frame: &StagedFrame, w: u32, h: u32) -> Outcome {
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
