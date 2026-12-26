use std::cell::{Cell, RefCell};
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, DispatchPhase, Element, ElementId, FocusHandle, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, MouseDownEvent, MouseUpEvent, ParentElement, Pixels,
    Styled, Window, canvas, div, px,
};

pub const AT_REST: f32 = 160.0;
pub const MOVING: f32 = 16.0;
const FOCUS_NEIGHBOURS: usize = 1;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    top: f32,
    height: f32,
}

#[derive(Default)]
struct Measured {
    places: RefCell<Vec<Option<Place>>>,
    pressed: Cell<Option<usize>>,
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
    scopes: Vec<FocusHandle>,
    focused: Option<usize>,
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

impl BlockWindow {
    pub fn begin(&mut self, key: u64, count: usize, view: Option<View>, window: &Window, cx: &App) {
        self.resize(key, count, view);
        self.scopes.resize_with(count, || cx.focus_handle());
        self.focused = self
            .scopes
            .iter()
            .position(|scope| scope.contains_focused(window, cx));
    }

    fn resize(&mut self, key: u64, count: usize, view: Option<View>) {
        if self.key != key {
            self.key = key;
            self.measured = Rc::default();
        }
        self.measured.places.borrow_mut().resize(count, None);
        self.view = view.filter(|view| view.height > 0.0);
    }

    pub fn holds_focus(&self, index: usize) -> bool {
        self.focused == Some(index)
    }

    fn is_kept(&self, index: usize) -> bool {
        self.measured.pressed.get() == Some(index)
            || self
                .focused
                .is_some_and(|focused| focused.abs_diff(index) <= FOCUS_NEIGHBOURS)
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
        if self.is_kept(index) {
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
                        measured.pressed.set(Some(index));
                    }
                });
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, _| {
                    if phase == DispatchPhase::Capture && released.pressed.get() == Some(index) {
                        released.pressed.set(None);
                    }
                });
            },
        );
        match content {
            Some(content) => FocusScope {
                handle: self.scopes[index].clone(),
                child: div()
                    .relative()
                    .flex()
                    .flex_col()
                    .child(probe.absolute().inset_0())
                    .child(content)
                    .into_any_element(),
            }
            .into_any_element(),
            None => probe
                .w_full()
                .flex_none()
                .h(px(height.unwrap_or_default()))
                .into_any_element(),
        }
    }
}

struct FocusScope {
    handle: FocusHandle,
    child: AnyElement,
}

impl IntoElement for FocusScope {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for FocusScope {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        window.set_focus_handle(&self.handle, cx);
        self.child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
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
        blocks.measured.pressed.set(Some(2));
        assert!(blocks.skipped_height(2).is_none());
        assert!(blocks.skipped_height(3).is_some());
    }

    #[test]
    fn a_focused_block_and_its_neighbours_stay_built() {
        let mut blocks = window_of(&rows(30), 2000.0);
        blocks.focused = Some(5);
        assert_eq!(&built(&blocks, 30)[..4], &[4, 5, 6, 18]);
    }

    #[test]
    fn everything_is_built_before_the_first_layout() {
        let mut blocks = window_of(&rows(30), 0.0);
        blocks.view = None;
        assert_eq!(built(&blocks, 30).len(), 30);
    }
}
