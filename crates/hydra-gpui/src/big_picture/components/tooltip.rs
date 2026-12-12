//! A label shown on hover or focus next to its trigger (top, bottom, left
//! or right, `offset` px away, with a 5px arrow), fading in over 300ms
//! `ease` while sliding 2px.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Instant;

use gpui::{
    AnyElement, ElementTransform, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, canvas, div, point, prelude::*, px,
};

use crate::big_picture::theme;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Position {
    Top,
    Bottom,
    Left,
    Right,
}

thread_local! {
    /// Tooltips shown, by id: since when (the fade's start).
    static SHOWN: RefCell<HashMap<SharedString, Instant>> = RefCell::new(HashMap::new());
    /// Tooltips under the pointer.
    static HOVERED: RefCell<HashMap<SharedString, bool>> = RefCell::new(HashMap::new());
}

pub struct Tooltip {
    pub id: SharedString,
    pub content: SharedString,
    pub position: Position,
    pub offset: f32,
    pub show_arrow: bool,
    pub active: bool,
    /// A focus item inside has the focus.
    pub focused: bool,
    /// The wrapper fills its row and may shrink (the disk item's path).
    pub fill: bool,
    /// An element as the content, with the bubble's box from [`Rich`],
    /// instead of the text.
    pub rich: Option<(AnyElement, Rich)>,
}

/// A rich tooltip's bubble: a `width` (also its max), a `max_height`,
/// `padding` on every side, a 1px `--border` border, `white-space: normal`,
/// the content stretched from the start.
#[derive(Clone, Copy, Debug)]
pub struct Rich {
    pub width: f32,
    pub max_height: f32,
    pub padding: f32,
}

impl Tooltip {
    pub fn new(id: impl Into<SharedString>, content: impl Into<SharedString>) -> Self {
        Tooltip {
            id: id.into(),
            content: content.into(),
            position: Position::Top,
            offset: 8.,
            show_arrow: true,
            active: true,
            focused: false,
            fill: false,
            rich: None,
        }
    }

    /// `content` as an element in a bubble boxed as `rich` says.
    pub fn rich(mut self, content: AnyElement, rich: Rich) -> Self {
        self.rich = Some((content, rich));
        self
    }

    pub fn position(mut self, position: Position) -> Self {
        self.position = position;
        self
    }

    /// False renders the trigger alone.
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    pub fn fill(mut self, fill: bool) -> Self {
        self.fill = fill;
        self
    }

    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    /// The tooltip around `trigger`.
    pub fn render(self, trigger: AnyElement, window: &mut Window) -> AnyElement {
        let _ = window;
        self.render_any(trigger)
    }

    /// [`Tooltip::render`] where no window is at hand (the fade asks for its
    /// frames from a canvas).
    pub fn render_any(self, trigger: AnyElement) -> AnyElement {
        if !self.active {
            return trigger;
        }
        let id = self.id.clone();
        let hovered = HOVERED.with(|h| h.borrow().get(&id).copied().unwrap_or(false))
            && crate::big_picture::nav::pointer_events();
        let showing = hovered || self.focused;
        let since = SHOWN.with(|shown| {
            let mut shown = shown.borrow_mut();
            if showing {
                Some(*shown.entry(id.clone()).or_insert_with(Instant::now))
            } else {
                shown.remove(&id);
                None
            }
        });

        let wrapper = div()
            .id(SharedString::from(format!("tooltip-{id}")))
            .relative()
            .flex()
            .map(|d| {
                if self.fill {
                    d.w_full().min_w_0()
                } else {
                    d.flex_none()
                }
            })
            .on_hover({
                let id = id.clone();
                move |hovered, window, _| {
                    HOVERED.with(|h| h.borrow_mut().insert(id.clone(), *hovered));
                    window.refresh();
                }
            })
            .child(trigger);
        let Some(since) = since else {
            return wrapper.into_any_element();
        };

        // the fade: 0.3s ease
        let t = (since.elapsed().as_secs_f32() * 1000. / 300.).min(1.);
        let frames = (t < 1.).then(|| {
            canvas(
                |_, window, _| window.request_animation_frame(),
                |_, _, _, _| {},
            )
            .absolute()
            .size_0()
        });
        let eased = crate::theme::ease(t);
        let slide = 2. * (1. - eased);
        let (dx, dy) = match self.position {
            Position::Top => (0., slide),
            Position::Bottom => (0., -slide),
            Position::Left => (slide, 0.),
            Position::Right => (-slide, 0.),
        };
        let bubble = div()
            .relative()
            .flex()
            .flex_none()
            .rounded(px(theme::SPACING_UNIT))
            .bg(theme::secondary())
            .text_color(crate::big_picture::theme::white(1.))
            .text_size(px(14.))
            .line_height(theme::normal_line_height(14.))
            .map(|d| match self.rich {
                Some((content, rich)) => d
                    .justify_start()
                    .items_stretch()
                    .w(px(rich.width))
                    .max_h(px(rich.max_height))
                    .p(px(rich.padding))
                    .border_1()
                    .border_color(theme::border())
                    .overflow_hidden()
                    .child(content),
                None => d
                    .justify_center()
                    .items_center()
                    .px(px(theme::spacing(4.)))
                    .py(px(theme::spacing(2.)))
                    .whitespace_nowrap()
                    .child(self.content.clone()),
            })
            .when(self.show_arrow, |d| d.child(arrow(self.position)));
        let offset = self.offset;
        // the bubble's box, centered on the trigger's side (`left: 50%;
        // translateX(-50%)` and the like): a zero-size anchor line that the
        // bubble overflows from
        let anchor = match self.position {
            Position::Top => div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(-offset))
                .h(px(0.))
                .flex()
                .flex_col()
                .justify_end()
                .items_center(),
            Position::Bottom => div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(-offset))
                .h(px(0.))
                .flex()
                .flex_col()
                .justify_start()
                .items_center(),
            Position::Left => div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(-offset))
                .w(px(0.))
                .flex()
                .justify_end()
                .items_center(),
            Position::Right => div()
                .absolute()
                .top_0()
                .bottom_0()
                .right(px(-offset))
                .w(px(0.))
                .flex()
                .justify_start()
                .items_center(),
        };
        wrapper
            .children(frames)
            .child(
                anchor.child(
                    div()
                        .opacity(eased)
                        .transform(ElementTransform::translate(px(dx), px(dy)))
                        .child(bubble),
                ),
            )
            .into_any_element()
    }
}

/// The arrow: a 5px border triangle in `--secondary` pointing at the trigger.
fn arrow(position: Position) -> AnyElement {
    let (w, h) = match position {
        Position::Top | Position::Bottom => (10., 5.),
        Position::Left | Position::Right => (5., 10.),
    };
    let shape = canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let o = bounds.origin;
            let mut path = gpui::PathBuilder::fill();
            let p = |x: f32, y: f32| point(o.x + px(x), o.y + px(y));
            match position {
                Position::Top => {
                    path.move_to(p(0., 0.));
                    path.line_to(p(10., 0.));
                    path.line_to(p(5., 5.));
                }
                Position::Bottom => {
                    path.move_to(p(0., 5.));
                    path.line_to(p(10., 5.));
                    path.line_to(p(5., 0.));
                }
                Position::Left => {
                    path.move_to(p(0., 0.));
                    path.line_to(p(0., 10.));
                    path.line_to(p(5., 5.));
                }
                Position::Right => {
                    path.move_to(p(5., 0.));
                    path.line_to(p(5., 10.));
                    path.line_to(p(0., 5.));
                }
            }
            path.close();
            if let Ok(path) = path.build() {
                window.paint_path(path, crate::theme::hsla(theme::secondary()));
            }
        },
    )
    .absolute()
    .w(px(w))
    .h(px(h));
    let shape = match position {
        Position::Top => shape
            .top(gpui::relative(1.))
            .left(gpui::relative(0.5))
            .ml(px(-5.)),
        Position::Bottom => shape
            .bottom(gpui::relative(1.))
            .left(gpui::relative(0.5))
            .ml(px(-5.)),
        Position::Left => shape
            .left(gpui::relative(1.))
            .top(gpui::relative(0.5))
            .mt(px(-5.)),
        Position::Right => shape
            .right(gpui::relative(1.))
            .top(gpui::relative(0.5))
            .mt(px(-5.)),
    };
    shape.into_any_element()
}
