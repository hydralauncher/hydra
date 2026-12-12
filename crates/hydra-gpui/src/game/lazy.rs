//! Parts of the game page far from the viewport are a placeholder of their
//! last height, like the friends window's rows: building, laying out and
//! painting the whole page each frame cost ~11 ms a frame while scrolling,
//! most of it in parts nobody could see.
//!
//! Each part (the hero, the body's gallery, description, similar games and
//! reviews, each review, each sidebar section) is wrapped in a div whose
//! bounds are measured every frame. A part whose bounds, moved by this
//! frame's scroll, lie more than `MARGIN` outside the viewport is replaced by
//! an empty div of its height, so the page keeps its height and the parts in
//! view keep their place. A part comes back (and is measured again) as soon
//! as it nears the viewport, in the same frame its offset gets there, so a
//! scrollbar jump never shows a placeholder.
//!
//! Everything is built for a frame after anything but the scroll may have
//! changed what the parts hold or how tall they are: data or an image
//! arrived, a click or a key, the page's size, a running layout animation
//! (`invalidate` / `begin(.., build_all)`). Parts that weren't drawn in the
//! last frame are forgotten, so one that went away isn't held as a
//! placeholder.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::{
    AnyElement, Bounds, IntoElement, ParentElement, Pixels, SharedString, Styled, canvas, div, px,
};

/// Parts this close to the viewport (above or below) are built.
pub(super) const MARGIN: f32 = 400.0;

type Measured = Rc<Cell<Option<Bounds<Pixels>>>>;

#[derive(Default)]
pub(crate) struct LazyParts {
    /// Each part's bounds in the last drawn frame (window coordinates).
    slots: HashMap<SharedString, Measured>,
    /// Parts drawn (built or placeholder) in this frame.
    touched: HashSet<SharedString>,
    /// The scroll offset of the last frame and of this one.
    last_offset: f32,
    offset: f32,
    /// The page's viewport in this frame.
    view: Option<Bounds<Pixels>>,
    build_all: bool,
    dirty: bool,
    /// Parts drawn as placeholders in the last frame (for the frame stats).
    pub skipped: usize,
}

impl LazyParts {
    /// Start a frame scrolled to `offset` in `view`. `build_all` when
    /// something other than the scroll offset may have changed the parts.
    pub fn begin(&mut self, offset: f32, view: Option<Bounds<Pixels>>, build_all: bool) {
        let touched = std::mem::take(&mut self.touched);
        self.slots.retain(|key, _| touched.contains(key));
        let resized = match (self.view, view) {
            (Some(a), Some(b)) => a.size != b.size,
            _ => true,
        };
        self.last_offset = self.offset;
        self.offset = offset;
        self.view = view;
        self.build_all = build_all || resized || std::mem::take(&mut self.dirty);
        self.skipped = 0;
    }

    /// Build every part in the next frame.
    pub fn invalidate(&mut self) {
        self.dirty = true;
    }

    /// Whether `key` is built in this frame: it is near the viewport, was
    /// never measured, or this frame builds everything.
    pub fn near(&self, key: &str) -> bool {
        if self.build_all {
            return true;
        }
        let (Some(view), Some(bounds)) = (self.view, self.slots.get(key).and_then(|m| m.get()))
        else {
            return true;
        };
        let top = f32::from(bounds.top()) - (self.offset - self.last_offset);
        near(
            top,
            f32::from(bounds.size.height),
            f32::from(view.top()),
            f32::from(view.bottom()),
        )
    }

    /// `el`, measured as the part `key`.
    pub fn track(&mut self, key: impl Into<SharedString>, el: AnyElement) -> AnyElement {
        let key = key.into();
        let measured = self.slots.entry(key.clone()).or_default().clone();
        self.touched.insert(key);
        div()
            .relative()
            .w_full()
            .child(el)
            .child(
                canvas(move |b, _, _| measured.set(Some(b)), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .into_any_element()
    }

    /// The part `key` far from the viewport: an empty div of its last height.
    pub fn placeholder(&mut self, key: impl Into<SharedString>) -> AnyElement {
        let key = key.into();
        let height = self
            .slots
            .get(&key)
            .and_then(|m| m.get())
            .map(|b| f32::from(b.size.height))
            .unwrap_or(0.0);
        self.skipped += 1;
        self.track(key, div().w_full().h(px(height)).into_any_element())
    }
}

impl super::GamePage {
    /// The part `key`: `build` when it is near the viewport, else its
    /// placeholder (`None` when `build` gives nothing).
    pub(super) fn lazy_part(
        &mut self,
        key: &'static str,
        build: impl FnOnce(&mut Self) -> Option<AnyElement>,
    ) -> Option<AnyElement> {
        if self.lazy.near(key) {
            let el = build(self)?;
            Some(self.lazy.track(key, el))
        } else {
            Some(self.lazy.placeholder(key))
        }
    }
}

/// A part from `top` to `top + height` (window y) is near a viewport from
/// `view_top` to `view_bottom` when they come within `MARGIN`.
fn near(top: f32, height: f32, view_top: f32, view_bottom: f32) -> bool {
    top + height >= view_top - MARGIN && top <= view_bottom + MARGIN
}
