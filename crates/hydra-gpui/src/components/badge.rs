//! components/badge: 11px text in a 6px-radius chip, white .1 fill, white
//! .2 border, `backdrop-filter: blur(10px)`, `box-shadow: 0 2px 4px
//! rgba(0,0,0,.1)`.

use std::rc::Rc;

use gpui::{
    App, AvailableSpace, Bounds, BoxShadow, Edges, Element, ElementId, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, PaintQuad, ParentElement, Pixels, ShapedLine,
    SharedString, Style, Styled, TextAlign, Window, canvas, div, point, prelude::FluentBuilder, px,
    size,
};

use crate::frost::Backdrop;
use crate::theme::{self, black, hex, white};

const RADIUS: f32 = 6.0;

pub fn badge(text: impl Into<SharedString>) -> impl IntoElement {
    badge_in(crate::custom_theme::slot::BADGE, text)
}

/// A badge as the custom theme's `slot` (`.game-card__download-options
/// .badge`, `.game-item__repackers .badge`).
pub fn badge_in(slot: &'static str, text: impl Into<SharedString>) -> impl IntoElement {
    badge_box(slot, true)
        .flex_none()
        .whitespace_nowrap()
        .child(text.into())
}

/// [`badge_in`] without its own live `backdrop_blur` (the catalogue's rows,
/// where it redid a blur for every badge on every frame). Over the native
/// look's flat row it looks the same; over a theme's translucent row the
/// backdrop shows through sharp. A theme's own badge blur still applies.
pub fn flat_badge_in(slot: &'static str, text: impl Into<SharedString>) -> impl IntoElement {
    badge_box(slot, false)
        .flex_none()
        .whitespace_nowrap()
        .child(text.into())
}

/// [`badge`] in a row that wraps (the classics cards' sources): never wider
/// than its row, a name too long for it wraps inside the badge instead of
/// being cut off. On the card's flat fill, so without the live blur, as
/// [`flat_badge_in`].
pub fn wrapping_badge(text: impl Into<SharedString>) -> impl IntoElement {
    badge_box(crate::custom_theme::slot::BADGE, false)
        .min_w_0()
        .max_w_full()
        .child(text.into())
}

/// The badge's chip, without its sizing and text.
fn badge_box(slot: &'static str, blur: bool) -> gpui::Div {
    div()
        .px(px(8.))
        .py(px(4.))
        .rounded(px(RADIUS))
        .border_1()
        .border_color(white(0.2))
        .bg(white(0.1))
        .when(blur, |d| d.backdrop_blur(px(10.)))
        .shadow(vec![
            BoxShadow::new(px(0.), px(2.), black(0.1)).blur_radius(px(4.)),
        ])
        .text_size(px(theme::TINY_SIZE))
        .line_height(px(15.))
        .text_color(hex(theme::MUTED))
        .map(|d| {
            crate::custom_theme::apply::text(crate::custom_theme::apply::surface(d, slot, 6.), slot)
        })
        .map(|d| {
            crate::custom_theme::apply::boxed(d, slot, crate::custom_theme::apply::BoxProps::INNER)
        })
}

/// The badge over a still picture: its blur is the picture's pre-blurred
/// slice (frost.rs) instead of a live `backdrop_blur`, which redid the blur
/// for every badge on every frame.
pub fn frosted_badge(text: impl Into<SharedString>, backdrop: Rc<Backdrop>) -> impl IntoElement {
    div()
        .relative()
        .flex_none()
        // the padding plus the 1px border the canvas paints
        .px(px(9.))
        .py(px(5.))
        .shadow(vec![
            BoxShadow::new(px(0.), px(2.), black(0.1)).blur_radius(px(4.)),
        ])
        .rounded(px(RADIUS))
        // the blurred backdrop, then the chip's fill and border over it
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, cx| {
                    backdrop.paint(bounds, RADIUS, window, cx);
                    window.paint_quad(
                        PaintQuad::new(bounds)
                            .background(white(0.1))
                            .border_widths(Edges::all(px(1.)))
                            .border_color(white(0.2))
                            .corner_radii(crate::geom::radii(RADIUS)),
                    );
                },
            )
            .absolute()
            .inset_0(),
        )
        .child(
            div()
                .relative()
                .text_size(px(theme::TINY_SIZE))
                .line_height(px(15.))
                .text_color(hex(theme::MUTED))
                .whitespace_nowrap()
                .child(text.into()),
        )
}

pub fn flat_badges_in(slot: &'static str, texts: &[SharedString]) -> gpui::AnyElement {
    if crate::custom_theme::has_styles(slot) {
        return div()
            .flex()
            .flex_wrap()
            .gap(px(GAP))
            .children(texts.iter().map(|text| flat_badge_in(slot, text.clone())))
            .into_any_element();
    }
    FlatBadges {
        texts: texts.to_vec(),
    }
    .into_any_element()
}

const GAP: f32 = 8.0;
const LINE: f32 = 15.0;
const INSET_X: f32 = 9.0;
const INSET_Y: f32 = 5.0;
const HEIGHT: f32 = LINE + 2.0 * INSET_Y;

struct FlatBadges {
    texts: Vec<SharedString>,
}

fn shaped(texts: &[SharedString], window: &Window) -> Vec<ShapedLine> {
    let mut style = window.text_style();
    style.color = theme::hsla(hex(theme::MUTED));
    texts
        .iter()
        .map(|text| {
            let run = style.to_run(text.len());
            window
                .text_system()
                .shape_line(text.clone(), px(theme::TINY_SIZE), &[run])
        })
        .collect()
}

fn widths(lines: &[ShapedLine], scale: f32) -> Vec<f32> {
    lines
        .iter()
        .map(|line| (f32::from(line.width()) * scale).ceil() / scale + 2.0 * INSET_X)
        .collect()
}

fn wrapped(widths: &[f32], room: f32) -> (Vec<(f32, f32)>, f32, f32) {
    let (mut x, mut y, mut widest) = (0.0f32, 0.0f32, 0.0f32);
    let mut places = Vec::with_capacity(widths.len());
    for width in widths {
        if x > 0.0 && x + width > room + 0.01 {
            x = 0.0;
            y += HEIGHT + GAP;
        }
        places.push((x, y));
        widest = widest.max(x + width);
        x += width + GAP;
    }
    let height = if widths.is_empty() { 0.0 } else { y + HEIGHT };
    (places, widest, height)
}

impl IntoElement for FlatBadges {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for FlatBadges {
    type RequestLayoutState = Vec<ShapedLine>;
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
        _: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let lines = shaped(&self.texts, window);
        let widths = widths(&lines, window.scale_factor());
        let id = window.request_measured_layout(Style::default(), move |known, room, _, _| {
            let room = known.width.map(f32::from).unwrap_or(match room.width {
                AvailableSpace::Definite(width) => f32::from(width),
                AvailableSpace::MinContent => 0.0,
                AvailableSpace::MaxContent => f32::MAX,
            });
            let (_, width, height) = wrapped(&widths, room);
            size(px(width), px(height))
        });
        (id, lines)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        lines: &mut Self::RequestLayoutState,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        paint_lines(lines, bounds, window, cx);
    }
}

pub fn paint_flat_badges(
    texts: &[SharedString],
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    paint_lines(&shaped(texts, window), bounds, window, cx);
}

fn paint_lines(lines: &[ShapedLine], bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    let widths = widths(lines, window.scale_factor());
    let (places, _, _) = wrapped(&widths, f32::from(bounds.size.width));
    let corners = crate::geom::radii(RADIUS);
    let shadow = [BoxShadow::new(px(0.), px(2.), black(0.1)).blur_radius(px(4.))];
    for ((line, width), (x, y)) in lines.iter().zip(&widths).zip(places) {
        let chip = Bounds::new(
            bounds.origin + point(px(x), px(y)),
            size(px(*width), px(HEIGHT)),
        );
        window.paint_drop_shadows(chip, corners, 0.0, &shadow);
        window.paint_quad(
            PaintQuad::new(chip)
                .background(white(0.1))
                .border_color(white(0.0))
                .corner_radii(corners),
        );
        window.paint_quad(
            PaintQuad::new(chip)
                .background(white(0.0))
                .border_widths(Edges::all(px(1.)))
                .border_color(white(0.2))
                .corner_radii(corners),
        );
        let _ = line.paint(
            chip.origin + point(px(INSET_X), px(INSET_Y)),
            px(LINE),
            TextAlign::Left,
            None,
            window,
            cx,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn badges_wrap_when_the_row_is_full() {
        let (places, width, height) = wrapped(&[60.0, 60.0, 60.0], 130.0);
        assert_eq!(places, vec![(0.0, 0.0), (68.0, 0.0), (0.0, 33.0)]);
        assert_eq!((width, height), (128.0, 58.0));
    }

    #[test]
    fn a_badge_wider_than_the_row_keeps_its_own_line() {
        let (places, _, height) = wrapped(&[200.0, 60.0], 100.0);
        assert_eq!(places, vec![(0.0, 0.0), (0.0, 33.0)]);
        assert_eq!(height, 58.0);
    }

    #[test]
    fn no_badges_take_no_height() {
        assert_eq!(wrapped(&[], 100.0).2, 0.0);
    }
}
