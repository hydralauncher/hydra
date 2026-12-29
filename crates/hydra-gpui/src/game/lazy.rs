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
//! Everything is built again after anything but the scroll may have changed
//! what the parts hold or how tall they are: data or an image arrived, a
//! click or a key (`refresh`), the page's size, a running layout animation
//! (`begin(.., build_all)`). It takes one frame, except that a refresh builds
//! the parts out of view one per frame while the page itself shows a playing
//! trailer's pictures. Parts that weren't drawn in the last frame are
//! forgotten, so one that went away isn't held as a placeholder.

use std::cell::Cell;
use std::collections::{HashMap, HashSet, VecDeque};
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
    stale: VecDeque<SharedString>,
    turn: Option<SharedString>,
    /// Parts drawn as placeholders in the last frame (for the frame stats).
    pub skipped: usize,
}

impl LazyParts {
    /// Start a frame scrolled to `offset` in `view`. `build_all` when
    /// something other than the scroll offset may have changed the parts.
    pub fn begin(
        &mut self,
        offset: f32,
        view: Option<Bounds<Pixels>>,
        build_all: bool,
        is_spread: bool,
    ) {
        let touched = std::mem::take(&mut self.touched);
        self.slots.retain(|key, _| touched.contains(key));
        let resized = match (self.view, view) {
            (Some(a), Some(b)) => a.size != b.size,
            _ => true,
        };
        self.last_offset = self.offset;
        self.offset = offset;
        self.view = view;
        self.build_all = build_all || resized || (self.is_refreshing() && !is_spread);
        if self.build_all {
            self.stale.clear();
        }
        self.turn = self.next_stale();
        self.skipped = 0;
    }

    /// Build every part again: in the next frame, or when `begin` is told to
    /// spread it, the ones near the viewport then and the others one by one in
    /// the frames that follow.
    pub fn refresh(&mut self) {
        for key in self.slots.keys() {
            if !self.stale.contains(key) {
                self.stale.push_back(key.clone());
            }
        }
    }

    pub fn is_refreshing(&self) -> bool {
        !self.stale.is_empty()
    }

    fn next_stale(&mut self) -> Option<SharedString> {
        while let Some(key) = self.stale.pop_front() {
            if self.slots.contains_key(&key) && !self.is_in_view(&key) {
                return Some(key);
            }
        }
        None
    }

    /// Whether `key` is built in this frame: it is near the viewport, was
    /// never measured, or this frame builds it anyway.
    pub fn near(&self, key: &str) -> bool {
        self.build_all
            || self.turn.as_ref().is_some_and(|turn| turn.as_ref() == key)
            || self.is_in_view(key)
    }

    fn is_in_view(&self, key: &str) -> bool {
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

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, size};

    const VIEW: Bounds<Pixels> = Bounds {
        origin: gpui::Point {
            x: px(0.0),
            y: px(0.0),
        },
        size: gpui::Size {
            width: px(800.0),
            height: px(600.0),
        },
    };

    fn drawn(lazy: &mut LazyParts, is_spread: bool) -> Vec<&'static str> {
        lazy.begin(0.0, Some(VIEW), false, is_spread);
        let built = ["near", "far", "farther"]
            .into_iter()
            .filter(|key| lazy.near(key))
            .collect();
        for (key, top) in [("near", 0.0), ("far", 2000.0), ("farther", 3000.0)] {
            let _ = lazy.track(key, div().into_any_element());
            let bounds = Bounds::new(point(px(0.0), px(top)), size(px(800.0), px(500.0)));
            lazy.slots[key].set(Some(bounds));
        }
        built
    }

    #[test]
    fn a_refresh_builds_everything_in_one_frame() {
        let mut lazy = LazyParts::default();
        drawn(&mut lazy, false);
        assert_eq!(drawn(&mut lazy, false), ["near"]);
        lazy.refresh();
        assert_eq!(drawn(&mut lazy, false), ["near", "far", "farther"]);
        assert!(!lazy.is_refreshing());
        assert_eq!(drawn(&mut lazy, false), ["near"]);
    }

    #[test]
    fn a_spread_refresh_builds_one_part_out_of_view_per_frame() {
        let mut lazy = LazyParts::default();
        drawn(&mut lazy, true);
        drawn(&mut lazy, true);
        lazy.refresh();
        let mut built: Vec<_> = (0..2)
            .flat_map(|_| {
                let frame = drawn(&mut lazy, true);
                assert_eq!(frame.len(), 2);
                frame
            })
            .filter(|key| *key != "near")
            .collect();
        built.sort_unstable();
        assert_eq!(built, ["far", "farther"]);
        drawn(&mut lazy, true);
        assert!(!lazy.is_refreshing());
        assert_eq!(drawn(&mut lazy, true), ["near"]);
    }

    #[test]
    fn a_spread_that_ends_builds_the_rest_at_once() {
        let mut lazy = LazyParts::default();
        drawn(&mut lazy, true);
        drawn(&mut lazy, true);
        lazy.refresh();
        assert_eq!(drawn(&mut lazy, true).len(), 2);
        assert_eq!(drawn(&mut lazy, false), ["near", "far", "farther"]);
    }
}
