use std::cell::RefCell;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use gpui::{
    AnyElement, DispatchPhase, FocusHandle, IntoElement, MouseDownEvent, MouseUpEvent,
    ParentElement, Styled, canvas, div, px,
};

pub const AT_REST: f32 = 160.0;
pub const MOVING: f32 = 16.0;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    top: f32,
    height: f32,
}

enum Pin {
    Pressed,
    Focused(FocusHandle),
}

#[derive(Default)]
struct Measured {
    places: RefCell<Vec<Option<Place>>>,
    pinned: RefCell<Option<(usize, Pin)>>,
}

#[derive(Clone, Copy, Debug)]
pub struct View {
    pub origin: f32,
    pub offset: f32,
    pub height: f32,
    pub around: f32,
}

#[derive(Default)]
pub struct BlockWindow {
    key: u64,
    view: Option<View>,
    measured: Rc<Measured>,
}

pub fn key_of(inputs: impl Hash) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    inputs.hash(&mut hasher);
    hasher.finish()
}

fn is_near(place: Place, view: View) -> bool {
    place.top + place.height >= view.offset - view.around
        && place.top <= view.offset + view.height + view.around
}

impl Measured {
    fn is_pinned(&self, index: usize) -> bool {
        matches!(&*self.pinned.borrow(), Some((pinned, _)) if *pinned == index)
    }
}

impl BlockWindow {
    pub fn release_unfocused(&self, focused: Option<&FocusHandle>) {
        self.measured
            .pinned
            .borrow_mut()
            .take_if(|(_, pin)| matches!(pin, Pin::Focused(handle) if Some(&*handle) != focused));
    }

    pub fn begin(&mut self, key: u64, count: usize, view: Option<View>) {
        if self.key != key {
            self.key = key;
            self.measured = Rc::default();
        }
        self.measured.places.borrow_mut().resize(count, None);
        self.view = view.filter(|view| view.height > 0.0);
    }

    pub fn view(&self) -> Option<View> {
        self.view
    }

    pub fn top_of(&self, index: usize) -> impl Fn() -> Option<f32> + use<> {
        let measured = self.measured.clone();
        move || {
            let places = measured.places.borrow();
            places.get(index).copied().flatten().map(|place| place.top)
        }
    }

    pub fn skipped_height(&self, index: usize) -> Option<f32> {
        let view = self.view?;
        if self.measured.is_pinned(index) {
            return None;
        }
        let place = (*self.measured.places.borrow().get(index)?)?;
        (!is_near(place, view)).then_some(place.height)
    }

    pub fn block(&self, index: usize, content: Option<AnyElement>) -> AnyElement {
        let height = match content {
            Some(_) => None,
            None => self.measured.places.borrow()[index].map(|place| place.height),
        };
        let measured = self.measured.clone();
        let view = self.view;
        let built = content.is_some();
        let probe = canvas(
            move |bounds, _, _| {
                if let Some(view) = view
                    && let Some(place) = measured.places.borrow_mut().get_mut(index)
                {
                    *place = Some(Place {
                        top: f32::from(bounds.origin.y) - view.origin + view.offset,
                        height: f32::from(bounds.size.height),
                    });
                }
                (bounds, measured)
            },
            move |_, (bounds, measured), window, _| {
                if !built {
                    return;
                }
                let released = measured.clone();
                window.on_mouse_event(move |event: &MouseDownEvent, phase, _, _| {
                    if phase == DispatchPhase::Capture && bounds.contains(&event.position) {
                        *measured.pinned.borrow_mut() = Some((index, Pin::Pressed));
                    }
                });
                window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture && released.is_pinned(index) {
                        *released.pinned.borrow_mut() = window
                            .focused(cx)
                            .map(|handle| (index, Pin::Focused(handle)));
                    }
                });
            },
        );
        match content {
            Some(content) => div()
                .relative()
                .flex()
                .flex_col()
                .child(probe.absolute().inset_0())
                .child(content)
                .into_any_element(),
            None => probe
                .w_full()
                .flex_none()
                .h(px(height.unwrap_or_default()))
                .into_any_element(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window_of(places: &[Option<Place>], offset: f32) -> BlockWindow {
        let blocks = BlockWindow {
            view: Some(View {
                origin: 40.0,
                offset,
                height: 800.0,
                around: AT_REST,
            }),
            ..Default::default()
        };
        *blocks.measured.places.borrow_mut() = places.to_vec();
        blocks
    }

    fn rows(count: usize) -> Vec<Option<Place>> {
        (0..count)
            .map(|i| {
                Some(Place {
                    top: i as f32 * 100.0,
                    height: 92.0,
                })
            })
            .collect()
    }

    fn built(blocks: &BlockWindow, count: usize) -> Vec<usize> {
        (0..count)
            .filter(|i| blocks.skipped_height(*i).is_none())
            .collect()
    }

    #[test]
    fn only_blocks_near_the_view_are_built() {
        let blocks = window_of(&rows(30), 1000.0);
        assert_eq!(built(&blocks, 30), (8..=19).collect::<Vec<_>>());
        assert_eq!(blocks.skipped_height(0), Some(92.0));
    }

    #[test]
    fn a_block_never_measured_is_built() {
        let mut places = rows(30);
        places[29] = None;
        assert!(built(&window_of(&places, 0.0), 30).contains(&29));
    }

    #[test]
    fn a_pressed_block_stays_built() {
        let blocks = window_of(&rows(30), 2000.0);
        *blocks.measured.pinned.borrow_mut() = Some((2, Pin::Pressed));
        blocks.release_unfocused(None);
        assert!(blocks.skipped_height(2).is_none());
        assert!(blocks.skipped_height(3).is_some());
    }

    #[test]
    fn everything_is_built_before_the_first_layout() {
        let mut blocks = window_of(&rows(30), 0.0);
        blocks.view = None;
        assert_eq!(built(&blocks, 30).len(), 30);
    }
}
