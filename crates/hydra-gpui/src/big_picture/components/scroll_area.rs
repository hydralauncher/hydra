//! A box that scrolls vertically, its scrollbar hidden (Big Picture hides
//! every scrollbar). It registers itself with the navigation as a scroll
//! container, so focusing an item inside scrolls it into view.

use gpui::{
    AnyElement, Div, InteractiveElement, IntoElement, ParentElement, ScrollHandle, Stateful,
    StatefulInteractiveElement, Styled, div,
};

use crate::big_picture::nav;

/// A scroll area: `build` makes the content, with the focus items inside
/// knowing their scroll container. `id` names the container.
pub fn scroll_area(
    id: &str,
    handle: &ScrollHandle,
    build: impl FnOnce() -> AnyElement,
) -> Stateful<Div> {
    let content = nav::elements::in_scroll(id, build);
    div()
        .id(gpui::SharedString::from(format!("scroll-area-{id}")))
        .relative()
        .size_full()
        .child(nav::elements::scroll_probe(id, handle))
        .child(
            div()
                .id(gpui::SharedString::from(format!("scroll-area-box-{id}")))
                .size_full()
                .overflow_y_scroll()
                .track_scroll(handle)
                .child(content),
        )
}

/// The same for an element built elsewhere.
pub fn into_any(el: Stateful<Div>) -> AnyElement {
    el.into_any_element()
}

pub(crate) fn wheel_to_horizontal(
    handle: ScrollHandle,
) -> impl Fn(&gpui::ScrollWheelEvent, &mut gpui::Window, &mut gpui::App) + 'static {
    move |ev, window, cx| {
        if ev.delta.precise() {
            return;
        }
        let (dx, dy) = match ev.delta {
            gpui::ScrollDelta::Pixels(p) => (f32::from(p.x), f32::from(p.y)),
            gpui::ScrollDelta::Lines(l) => (
                l.x * crate::scroll::PX_PER_LINE,
                l.y * crate::scroll::PX_PER_LINE,
            ),
        };
        let max = f32::from(handle.max_offset().x);
        if dy == 0.0 || dy.abs() <= dx.abs() || max <= 0.0 {
            return;
        }
        let cur = f32::from(handle.offset().x);
        let next = (cur + dy).clamp(-max, 0.0);
        if next == cur {
            return;
        }
        handle.set_offset(gpui::point(gpui::px(next), handle.offset().y));
        window.refresh();
        cx.stop_propagation();
    }
}
