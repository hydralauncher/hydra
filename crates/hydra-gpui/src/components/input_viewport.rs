use std::cell::Cell;
use std::sync::Arc;

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, ContentMask, Element, ElementId, Entity, Focusable,
    GlobalElementId, Hitbox, HitboxBehavior, Hsla, InspectorElementId, IntoElement, LayoutId,
    ParentElement, Pixels, ScrollHandle, SharedString, Size, StatefulInteractiveElement, Styled,
    TextAlign, Window, div, point, px, size,
};
use gpui_elements::editable_text::{EditableTextElement, EditableTextState};

use super::scroll_area::{GUTTER, Thumb, scrollbar_track};
use super::smooth_wheel::SmoothWheel;

const SCROLLBAR_RADIUS: f32 = 7.;
const SCROLLBAR_SPACE: f32 = GUTTER + 3.;
const MIN_OVERFLOW: Pixels = px(0.5);

pub(crate) fn input_viewport(
    input: EditableTextElement,
    state: &Entity<EditableTextState>,
) -> InputViewport {
    viewport(input, state, Follow::Line)
}

pub(crate) fn area_viewport(
    input: EditableTextElement,
    state: &Entity<EditableTextState>,
) -> InputViewport {
    viewport(input, state, Follow::Area)
}

pub(crate) fn boxed_area_viewport(
    input: EditableTextElement,
    state: &Entity<EditableTextState>,
    scroll: &ScrollHandle,
    padding: Pixels,
) -> InputViewport {
    viewport(
        input,
        state,
        Follow::Box {
            scroll: scroll.clone(),
            padding,
        },
    )
}

fn viewport(
    input: EditableTextElement,
    state: &Entity<EditableTextState>,
    follow: Follow,
) -> InputViewport {
    let id = input.id().expect("editable input has an id");
    InputViewport {
        id: ElementId::NamedChild(Arc::new(id), "viewport".into()),
        input: Some(input),
        state: state.clone(),
        follow,
        margin: Size::default(),
        reserved: px(0.),
        mask: None,
    }
}

enum Follow {
    Line,
    Area,
    Box {
        scroll: ScrollHandle,
        padding: Pixels,
    },
}

pub(crate) struct InputViewport {
    id: ElementId,
    input: Option<EditableTextElement>,
    state: Entity<EditableTextState>,
    follow: Follow,
    margin: Size<Pixels>,
    reserved: Pixels,
    mask: Option<PasswordMask>,
}

struct PasswordMask {
    text: SharedString,
    font: SharedString,
    size: Pixels,
    color: Hsla,
}

impl InputViewport {
    pub(crate) fn scrollbar_margin(mut self, right: Pixels, vertical: Pixels) -> Self {
        self.margin = size(right, vertical);
        self
    }

    fn scroller(&self, viewport: &ViewportState) -> Option<ScrollHandle> {
        match &self.follow {
            Follow::Line => None,
            Follow::Area => Some(viewport.scroll.clone()),
            Follow::Box { scroll, .. } => Some(scroll.clone()),
        }
    }

    fn scrollbar(
        &self,
        scroll: &ScrollHandle,
        bounds: Bounds<Pixels>,
        thumb: Thumb,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        let max = scroll.max_offset().y;
        if max <= MIN_OVERFLOW {
            return None;
        }
        let track = bounds.size.height;
        let gutter = size(px(GUTTER), track);
        let mut bar = div()
            .relative()
            .w(gutter.width)
            .h(gutter.height)
            .cursor_default()
            .child(scrollbar_track(
                f32::from(track),
                f32::from(track + max),
                f32::from(-scroll.offset().y),
                f32::from(max),
                thumb,
                SCROLLBAR_RADIUS,
            ))
            .into_any_element();
        bar.prepaint_as_root(
            point(bounds.right() - gutter.width, bounds.top()),
            gutter.map(AvailableSpace::Definite),
            window,
            cx,
        );
        Some(bar)
    }

    pub(crate) fn password_mask(
        mut self,
        len: usize,
        font: SharedString,
        size: Pixels,
        color: Hsla,
    ) -> Self {
        if len > 0 {
            self.mask = Some(PasswordMask {
                text: "\u{2022}".repeat(len).into(),
                font,
                size,
                color,
            });
        }
        self
    }

    fn follow_caret(
        &self,
        bounds: Bounds<Pixels>,
        viewport: &Entity<ViewportState>,
        window: &mut Window,
        cx: &mut App,
    ) -> Pixels {
        let state = self.state.read(cx);
        let viewport_state = viewport.read(cx);
        let line = matches!(self.follow, Follow::Line);
        let (scroll, view) = match &self.follow {
            Follow::Line | Follow::Area => (viewport_state.scroll.clone(), bounds),
            Follow::Box { scroll, padding } => {
                let mut view = scroll.bounds();
                view.origin.y += *padding;
                view.size.height = (view.size.height - *padding * 2.).max(px(0.));
                (scroll.clone(), view)
            }
        };
        let line_offset = if line { scroll.offset().x } else { px(0.) };
        if !state.focus_handle(cx).is_focused(window) {
            viewport_state.caret.set(None);
            return line_offset;
        }

        let max_offset = scroll.max_offset();
        let (offset, max_offset) = if line {
            (scroll.offset().x, max_offset.x)
        } else {
            (scroll.offset().y, max_offset.y)
        };
        let Some(caret) = state.caret_bounds() else {
            return line_offset;
        };
        let edge = px(1.);
        let mut layout = CaretLayout {
            version: state.version(),
            selection: state.selection_bytes(),
            size: view.size,
            line_offset: line.then_some(offset),
            max_offset,
            row: (!line).then(|| caret.top() - view.top() - offset),
            row_height: caret.size.height,
            in_view: line
                || max_offset <= px(0.)
                || (caret.top() >= view.top() - edge && caret.bottom() <= view.bottom() + edge),
        };
        let previous = viewport_state.caret.get();
        let edited = previous.is_none_or(|previous| !previous.same_caret(&layout));
        let follows = edited
            || previous.is_some_and(|previous| previous.in_view && !previous.same_layout(&layout));
        layout.in_view |= follows;
        viewport_state.caret.set(Some(layout));
        if !follows || max_offset <= px(0.) {
            return line_offset;
        }

        let target = if line {
            follow_offset(
                offset,
                max_offset,
                (caret.left(), caret.left()),
                (view.left(), (view.right() - px(1.)).max(view.left())),
            )
        } else {
            follow_offset(
                offset,
                max_offset,
                (caret.top(), caret.bottom()),
                (view.top(), view.bottom()),
            )
        };
        let scrolls = (target - offset).abs() >= px(0.01);
        if !line && (edited || scrolls) {
            viewport_state.wheel.jump(target);
        }
        if scrolls {
            scroll.set_offset(if line {
                point(target, px(0.))
            } else {
                point(scroll.offset().x, target)
            });
            window.request_animation_frame();
        }
        line_offset
    }
}

#[derive(Clone, Copy)]
struct CaretLayout {
    version: u16,
    selection: (usize, usize),
    size: Size<Pixels>,
    line_offset: Option<Pixels>,
    max_offset: Pixels,
    row: Option<Pixels>,
    row_height: Pixels,
    in_view: bool,
}

impl CaretLayout {
    fn same_caret(&self, other: &Self) -> bool {
        self.version == other.version && self.selection == other.selection
    }

    fn same_layout(&self, other: &Self) -> bool {
        let same_row = match (self.row, other.row) {
            (Some(row), Some(other_row)) => (row - other_row).abs() < other.row_height / 2.,
            (row, other_row) => row == other_row,
        };
        same_row
            && self.size == other.size
            && self.line_offset == other.line_offset
            && self.max_offset == other.max_offset
    }
}

fn follow_offset(
    offset: Pixels,
    max_offset: Pixels,
    (caret_start, caret_end): (Pixels, Pixels),
    (view_start, view_end): (Pixels, Pixels),
) -> Pixels {
    let delta = if caret_start < view_start {
        view_start - caret_start
    } else if caret_end > view_end {
        (view_end - caret_end).max(view_start - caret_start)
    } else {
        px(0.)
    };
    (offset + delta).clamp(-max_offset, px(0.))
}

pub(crate) struct Scroller {
    scroll: ScrollHandle,
    hitbox: Hitbox,
    bar: Option<AnyElement>,
}

#[derive(Default)]
pub(crate) struct ViewportState {
    scroll: ScrollHandle,
    wheel: SmoothWheel,
    thumb: Thumb,
    caret: Cell<Option<CaretLayout>>,
}

impl IntoElement for InputViewport {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for InputViewport {
    type RequestLayoutState = (AnyElement, Entity<ViewportState>);
    type PrepaintState = (Pixels, Option<Scroller>);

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
    ) -> (LayoutId, Self::RequestLayoutState) {
        let viewport = window.use_keyed_state(self.id.clone(), cx, |_, _| ViewportState::default());
        let input = self
            .input
            .take()
            .expect("input layout requested once per frame");
        let viewport_state = viewport.read(cx);
        if let Some(scroll) = self.scroller(viewport_state) {
            viewport_state.thumb.set_view(window.current_view());
            if let Some(dragged) = viewport_state.thumb.take_pending() {
                scroll.set_offset(point(scroll.offset().x, px(-dragged)));
                viewport_state.wheel.jump(px(-dragged));
            }
        }
        let scroll = &viewport_state.scroll;
        if matches!(self.follow, Follow::Area) && scroll.max_offset().y > MIN_OVERFLOW {
            self.reserved = (px(SCROLLBAR_SPACE) - self.margin.width).max(px(0.));
        }
        let mut input = match &self.follow {
            Follow::Line => input
                .min_w_0()
                .whitespace_nowrap()
                .overflow_x_scroll()
                .pr(px(1.))
                .track_scroll(scroll),
            Follow::Area => input
                .min_w_0()
                .whitespace_normal()
                .overflow_y_scroll()
                .pr(self.reserved)
                .track_scroll(scroll),
            Follow::Box { .. } => input,
        }
        .into_any_element();
        let layout = input.request_layout(window, cx);
        (layout, (input, viewport))
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (input, viewport): &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        input.prepaint(window, cx);
        let offset = self.follow_caret(bounds, viewport, window, cx);
        let viewport_state = viewport.read(cx);
        let thumb = viewport_state.thumb.clone();
        let Some(scroll) = self.scroller(viewport_state) else {
            return (offset, None);
        };
        let area = match &self.follow {
            Follow::Box { .. } => scroll.bounds(),
            _ => Bounds::from_corners(
                point(bounds.left(), bounds.top() - self.margin.height),
                point(
                    bounds.right() + self.margin.width,
                    bounds.bottom() + self.margin.height,
                ),
            ),
        };
        let hitbox = window.insert_hitbox(area, HitboxBehavior::Normal);
        let bar = self.scrollbar(&scroll, area, thumb, window, cx);
        let reserves =
            matches!(self.follow, Follow::Area) && self.margin.width < px(SCROLLBAR_SPACE);
        if reserves && bar.is_some() != (self.reserved > px(0.)) {
            window.request_animation_frame();
        }
        (
            offset,
            Some(Scroller {
                scroll,
                hitbox,
                bar,
            }),
        )
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (input, viewport): &mut Self::RequestLayoutState,
        (offset, scroller): &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        input.paint(window, cx);
        if let Some(scroller) = scroller.take() {
            let wheel = viewport.read(cx).wheel.clone();
            wheel.paint(scroller.scroll, scroller.hitbox, window);
            if let Some(mut bar) = scroller.bar {
                bar.paint(window, cx);
            }
        }
        if let Some(mask) = &self.mask {
            let mut run = window.text_style().to_run(mask.text.len());
            run.font.family = mask.font.clone();
            run.color = mask.color;
            let line = window
                .text_system()
                .shape_line(mask.text.clone(), mask.size, &[run]);
            let clip = ContentMask {
                bounds,
                ..Default::default()
            };
            window.with_content_mask(Some(clip), |window| {
                let _ = line.paint(
                    bounds.origin + point(*offset, px(0.)),
                    bounds.size.height,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::follow_offset;
    use gpui::px;

    #[test]
    fn a_caret_below_the_view_scrolls_up_to_the_last_line() {
        let offset = follow_offset(px(0.), px(20.), (px(100.), px(120.)), (px(0.), px(100.)));
        assert_eq!(offset, px(-20.));
    }

    #[test]
    fn a_caret_above_the_view_scrolls_back_to_it() {
        let offset = follow_offset(px(-60.), px(60.), (px(-40.), px(-20.)), (px(0.), px(100.)));
        assert_eq!(offset, px(-20.));
    }

    #[test]
    fn a_visible_caret_keeps_the_offset() {
        let offset = follow_offset(px(-30.), px(60.), (px(20.), px(40.)), (px(0.), px(100.)));
        assert_eq!(offset, px(-30.));
    }

    #[test]
    fn the_offset_stays_inside_the_content() {
        let offset = follow_offset(px(0.), px(15.), (px(100.), px(120.)), (px(0.), px(100.)));
        assert_eq!(offset, px(-15.));
    }

    #[test]
    fn a_line_taller_than_the_view_shows_its_top() {
        let offset = follow_offset(px(0.), px(40.), (px(5.), px(45.)), (px(0.), px(20.)));
        assert_eq!(offset, px(-5.));
    }
}
