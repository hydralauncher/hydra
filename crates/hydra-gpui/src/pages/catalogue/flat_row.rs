use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    Bounds, Canvas, PaintQuad, Pixels, RenderImage, ShapedLine, SharedString, Styled, TextAlign,
    Window, canvas, point, px, size,
};

use crate::geom::{cover_fit, image_aspect, radii};
use crate::theme::{self, hex, white};

const LINE_HEIGHT: f32 = 1.362;
const ONE_LINE: f32 = 1.5;
const CUT_TOLERANCE: f32 = 0.5;
const HOVER_ALPHA: f32 = 0.05;
const DIVIDER: f32 = 1.0;

type Slot = Rc<Cell<Option<Bounds<Pixels>>>>;

#[derive(Clone, Default)]
pub struct Places {
    key: Rc<Cell<u64>>,
    row: Slot,
    cover: Slot,
    title: Slot,
    genres: Slot,
    badges: Slot,
    cut: Rc<Cell<bool>>,
}

#[derive(Clone, Copy)]
pub enum Part {
    Row,
    Cover,
    Genres,
    Badges,
}

#[derive(Clone, Copy)]
struct Measured {
    row: Bounds<Pixels>,
    cover: Bounds<Pixels>,
    title: Bounds<Pixels>,
    genres: Bounds<Pixels>,
    badges: Bounds<Pixels>,
}

impl Places {
    fn slot(&self, part: Part) -> &Slot {
        match part {
            Part::Row => &self.row,
            Part::Cover => &self.cover,
            Part::Genres => &self.genres,
            Part::Badges => &self.badges,
        }
    }

    pub fn probe(&self, part: Part, key: u64) -> Canvas<()> {
        let slot = self.slot(part).clone();
        let stamp = self.key.clone();
        canvas(
            move |bounds, _, _| {
                slot.set(Some(bounds));
                stamp.set(key);
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }

    pub fn title_probe(&self, title: SharedString, key: u64) -> Canvas<()> {
        let slot = self.title.clone();
        let stamp = self.key.clone();
        let cut = self.cut.clone();
        canvas(
            move |bounds, window, _| {
                let (line, _) = shape(title, theme::BODY_SIZE, hex(theme::MUTED), window);
                cut.set(line.width() > bounds.size.width + px(CUT_TOLERANCE));
                slot.set(Some(bounds));
                stamp.set(key);
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }

    fn measured(&self, key: u64) -> Option<Measured> {
        if self.key.get() != key || self.cut.get() {
            return None;
        }
        let measured = Measured {
            row: self.row.get()?,
            cover: self.cover.get()?,
            title: self.title.get()?,
            genres: self.genres.get()?,
            badges: self.badges.get()?,
        };
        let one_line = |bounds: Bounds<Pixels>, font: f32| {
            f32::from(bounds.size.height) < font * LINE_HEIGHT * ONE_LINE
        };
        one_line(measured.genres, theme::SMALL_SIZE).then_some(measured)
    }
}

pub struct Row {
    pub title: SharedString,
    pub genres: SharedString,
    pub badges: Vec<SharedString>,
    pub cover: Option<Arc<RenderImage>>,
    pub lit: f32,
}

pub fn flat(places: &Places, key: u64, row: Row) -> Option<(f32, Canvas<()>)> {
    let measured = places.measured(key)?;
    let height = f32::from(measured.row.size.height);
    let picture = canvas(
        |_, _, _| (),
        move |bounds, _, window, cx| {
            let at = |part: Bounds<Pixels>| {
                Bounds::new(
                    bounds.origin + (part.origin - measured.row.origin),
                    part.size,
                )
            };
            if row.lit > 0.0 {
                window.paint_quad(PaintQuad::new(bounds).background(white(HOVER_ALPHA * row.lit)));
            }
            let cover = at(measured.cover);
            if let Some(image) = row.cover {
                let fit = cover_fit(cover, image_aspect(&image));
                let _ = window.paint_image(cover, fit, radii(0.), 0.0, image, 0, false);
            }
            let edge = Bounds::new(
                point(cover.origin.x + cover.size.width, cover.origin.y),
                size(px(DIVIDER), cover.size.height),
            );
            window.paint_quad(PaintQuad::new(edge).background(theme::border()));
            line(
                row.title,
                theme::BODY_SIZE,
                hex(theme::MUTED),
                at(measured.title),
                window,
                cx,
            );
            line(
                row.genres,
                theme::SMALL_SIZE,
                hex(theme::BODY),
                at(measured.genres),
                window,
                cx,
            );
            crate::components::badge::paint_flat_badges(
                &row.badges,
                at(measured.badges),
                window,
                cx,
            );
        },
    );
    Some((height, picture.absolute().inset_0()))
}

fn line(
    text: SharedString,
    font: f32,
    color: gpui::Rgba,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut gpui::App,
) {
    let (shaped, line_height) = shape(text, font, color, window);
    let _ = shaped.paint(
        bounds.origin,
        line_height,
        TextAlign::Left,
        None,
        window,
        cx,
    );
}

fn shape(
    text: SharedString,
    font: f32,
    color: gpui::Rgba,
    window: &Window,
) -> (ShapedLine, Pixels) {
    let mut style = window.text_style();
    style.color = theme::hsla(color);
    style.font_size = px(font).into();
    let line_height = style.line_height_in_pixels(window.rem_size());
    let run = style.to_run(text.len());
    let shaped = window.text_system().shape_line(text, px(font), &[run]);
    (shaped, line_height)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(genres_height: f32) -> Places {
        let places = Places::default();
        let at = |height: f32| {
            Some(Bounds::new(
                point(px(0.), px(0.)),
                size(px(100.), px(height)),
            ))
        };
        places.row.set(at(103.));
        places.cover.set(at(103.));
        places.title.set(at(19.));
        places.genres.set(at(genres_height));
        places.badges.set(at(25.));
        places.key.set(7);
        places
    }

    #[test]
    fn a_row_measured_in_this_layout_is_painted() {
        assert!(places(16.).measured(7).is_some());
    }

    #[test]
    fn a_row_never_measured_or_measured_in_another_layout_is_built() {
        assert!(Places::default().measured(0).is_none());
        assert!(places(16.).measured(8).is_none());
    }

    #[test]
    fn a_row_with_wrapped_or_cut_text_is_built() {
        assert!(places(33.).measured(7).is_none());
        let cut = places(16.);
        cut.cut.set(true);
        assert!(cut.measured(7).is_none());
    }
}
