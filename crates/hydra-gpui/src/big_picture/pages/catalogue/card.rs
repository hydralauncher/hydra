//! The catalogue's cards: the standard card, the classics card and the
//! skeleton.
//!
//! A card: a 1px transparent border, radius 8, gap 8, the 2:1 image
//! (min-height 120, radius 4) with its 35deg sheen, the title and up to
//! three genres, then the download sources (three anchors and "+N"). Lit
//! (hovered or focused): the surface background, the secondary border, the
//! body padded 8px on the sides, the sheen at full opacity and shifted up
//! 20%; a visible focus adds the 2px outline 3px out. Transitions:
//! background / border / outline colour 200ms ease-in-out, the sheen's
//! opacity and position 300ms ease, the body's padding 200ms ease-in-out.

use gpui::{
    AnyElement, FontWeight, ImageSource, InteractiveElement, IntoElement, ObjectFit, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, StyledImage, Window, div, img, prelude::*,
    px,
};

use super::data::{Edge, Mode};
use crate::big_picture::components::source_anchor::{self, SourceAnchor};
use crate::big_picture::components::vertical_game_card::cover_art;
use crate::big_picture::components::{css, fx, icon, outline_around_border, skeleton::skeleton};
use crate::big_picture::nav::{self, Handler};
use crate::big_picture::pages::library::art::{self, Made, Premul};
use crate::big_picture::theme;

/// The image's height: half the image's width, at least 120px.
pub fn image_height(card_width: f32) -> f32 {
    ((card_width - 2.) / 2.).max(120.)
}

/// A text row of the card's body (14px, normal line height).
fn text_row(text: SharedString, weight: FontWeight, color: gpui::Rgba) -> gpui::Div {
    div()
        .w_full()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .text_size(px(14.))
        .line_height(theme::normal_line_height(14.))
        .h(theme::normal_line_height_for(&text, 14.))
        .font_weight(weight)
        .text_color(color)
        .child(text)
}

/// The standard card's sheen over its image (the store cards' gradient:
/// 35deg, 172% of the image's height).
fn sheen(w: u32, h: u32) -> art::Art {
    art::art(&format!("bp-card-sheen:{w}x{h}"), move |_| {
        let stops = [
            (Premul::rgba(0, 0, 0, 0.1), 0.),
            (Premul::rgba(0, 0, 0, 0.07), 0.515),
            (Premul::rgba(255, 255, 255, 0.15), 0.64),
            (Premul::rgba(255, 255, 255, 0.1), 1.),
        ];
        Some(Made::from(art::linear_gradient_image(
            w,
            h,
            35.,
            &stops,
            &[None, None, None],
        )))
    })
}

/// A catalogue card: the classics card for a LaunchBox game, else the
/// standard one.
pub struct CatalogueCard<'a> {
    pub item_id: &'a str,
    pub game: &'a Edge,
    pub width: f32,
    /// Lit by the focus (on the card or inside it).
    pub lit: bool,
    pub focus_visible: bool,
    /// Opens the game's page (a click on the image).
    pub on_open: Handler,
}

impl CatalogueCard<'_> {
    /// The card's div, for the caller's focus item to wrap.
    pub fn render(self, window: &mut Window) -> gpui::Stateful<gpui::Div> {
        let scale = window.scale_factor();
        let id = self.item_id.to_string();
        let group: SharedString = format!("{id}-card").into();
        let hover = nav::pointer_events();
        let lit = self.lit;
        let classics = self.game.shop == "launchbox";
        let image_w = self.width - 2.;
        let image_h = image_height(self.width);
        let part = |name: &str| SharedString::from(format!("{id}-{name}"));
        let ease_in_out = || css(200, crate::theme::ease_in_out);
        let ease = || css(300, crate::theme::ease);

        let media = if classics {
            classics_media(self.game, image_w, image_h, scale)
        } else {
            standard_media(self.game, image_w, image_h, scale)
        };

        // 172% tall, shifted up 36% -> 20%, opacity .5 -> 1; the classics cover
        // has its own vignette instead (always at 1)
        let sheen = if classics {
            // the classics cover's vignette is drawn under its case
            None
        } else {
            let sheen_h = image_h * 1.72;
            sheen(
                (image_w * scale).round() as u32,
                (sheen_h * scale).round() as u32,
            )
            .image()
            .map(|image| {
                div()
                    .id(part("sheen"))
                    .absolute()
                    .left_0()
                    .w(px(image_w))
                    .h(px(sheen_h))
                    .top(px(-sheen_h * 0.36))
                    .opacity(0.5)
                    .when(lit, |d| d.top(px(-sheen_h * 0.2)).opacity(1.))
                    .when(hover, |d| {
                        d.group_hover(group.clone(), |s| s.top(px(-sheen_h * 0.2)).opacity(1.))
                    })
                    .transitions(|t| t.top(ease()).opacity(ease()))
                    .child(
                        img(ImageSource::Render(image))
                            .size_full()
                            .object_fit(ObjectFit::Fill),
                    )
                    .into_any_element()
            })
        };

        // the unique download sources: three, then "+N"
        let mut unique: Vec<&String> = Vec::new();
        for source in &self.game.download_sources {
            if !unique.contains(&source) {
                unique.push(source);
            }
        }
        let hidden = unique.len().saturating_sub(3);
        let sources = (!unique.is_empty() || classics).then(|| {
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .flex_none()
                .gap(px(theme::spacing(2.)))
                .when(classics, |d| d.min_h(px(32.)))
                .when(unique.is_empty(), |d| d.w_full())
                .children(unique.iter().take(3).map(|source| {
                    SourceAnchor::new(source.to_string())
                        .size(source_anchor::Size::Medium)
                        .background(theme::secondary())
                        .render()
                }))
                .when(hidden > 0, |d| {
                    d.child(
                        SourceAnchor::new(format!("+{hidden}"))
                            .size(source_anchor::Size::Medium)
                            .background(theme::secondary())
                            .render(),
                    )
                })
        });

        let genres: String = self
            .game
            .genres
            .iter()
            .take(3)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        let body = div()
            .id(part("body"))
            .w_full()
            .flex()
            .flex_col()
            .gap(px(theme::spacing(2.)))
            .pb(px(theme::spacing(2.)))
            .px(px(0.))
            .when(lit, |d| d.px(px(theme::spacing(2.))))
            .when(hover, |d| {
                d.group_hover(group.clone(), |s| s.px(px(theme::spacing(2.))))
            })
            .transitions(|t| t.px(ease_in_out()))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .gap(px(theme::SPACING_UNIT))
                    .child(text_row(
                        self.game.title.clone().into(),
                        FontWeight::BOLD,
                        theme::text(),
                    ))
                    .child({
                        // the classics card's genres row: 17px tall and line height
                        let row =
                            text_row(genres.into(), FontWeight::NORMAL, theme::text_secondary());
                        if classics {
                            row.line_height(px(17.)).h(px(17.))
                        } else {
                            row
                        }
                    }),
            )
            .children(sources);

        // the outline's colour, 200ms: from the text's to the primary
        let ring = fx::level(
            &format!("{id}-outline"),
            self.focus_visible,
            200.,
            crate::big_picture::motion::css_ease_in_out,
            window,
        );
        let lit_card = |s: gpui::StyleRefinement| {
            s.bg(theme::surface())
                .border_color(theme::secondary_border())
        };
        div()
            .id(group.clone())
            .group(group.clone())
            .relative()
            .flex()
            .flex_col()
            .gap(px(theme::spacing(2.)))
            .w(px(self.width))
            .rounded(px(theme::spacing(2.)))
            .border_1()
            .border_color(gpui::transparent_black())
            .when(lit, |d| {
                d.bg(theme::surface())
                    .border_color(theme::secondary_border())
            })
            .when(hover, |d| d.hover(lit_card))
            .transitions(|t| t.bg(ease_in_out()).border_color(ease_in_out()))
            .child(
                // the image button
                div()
                    .id(part("image"))
                    .relative()
                    .flex_none()
                    .w(px(image_w))
                    .h(px(image_h))
                    .rounded(px(theme::SPACING_UNIT))
                    .overflow_hidden()
                    .when(hover, |d| {
                        let open = self.on_open.clone();
                        d.cursor_pointer().on_click(move |_, window, cx| {
                            (open.0)(window, cx);
                            window.refresh();
                        })
                    })
                    .children(media)
                    .children(sheen),
            )
            .child(
                // clips the body, not the outline
                div().w_full().overflow_hidden().child(body),
            )
            .when(self.focus_visible, |d| {
                d.child(outline_around_border(
                    2.,
                    3.,
                    theme::spacing(2.),
                    1.,
                    crate::theme::mix(theme::text(), theme::primary(), ring),
                ))
            })
    }
}

pub fn load_ahead(game: &Edge, width: f32, scale: f32) {
    let (w, h) = (width - 2., image_height(width));
    if game.shop == "launchbox" {
        classics_media(game, w, h, scale);
    } else {
        standard_media(game, w, h, scale);
    }
}

/// The standard card's media: the library image, covering the box, or the
/// question icon placeholder on the surface colour.
fn standard_media(game: &Edge, w: f32, h: f32, scale: f32) -> Option<AnyElement> {
    let placeholder = || {
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(theme::SPACING_UNIT))
            .bg(theme::surface())
            .child(icon("question", 28., theme::text_secondary()))
            .into_any_element()
    };
    let Some(url) = game.library_image_url.as_deref() else {
        return Some(placeholder());
    };
    match cover_art(url, w, h, scale) {
        art::Art::Ready { image, .. } => Some(
            img(ImageSource::Render(image))
                .absolute()
                .inset_0()
                .size_full()
                .rounded(px(theme::SPACING_UNIT))
                .object_fit(ObjectFit::Fill)
                .into_any_element(),
        ),
        // a broken image shows nothing over the transparent button
        _ => None,
    }
}

/// The covers' width / height ratios, noted by the backdrop's job on a
/// loader worker.
static COVER_RATIOS: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<String, f32>>> =
    std::sync::LazyLock::new(Default::default);

fn cover_ratio(url: &str) -> Option<f32> {
    COVER_RATIOS.lock().ok()?.get(url).copied()
}

/// Rounds to a whole pixel, ties up, as the Big Picture window snaps edges.
fn snap(v: f32) -> f32 {
    (v + 0.5).floor()
}

/// A box laid out at a fractional `exact` (x, y, w, h, px in its parent)
/// with the transform `linear` around `origin` (px from its top left): the
/// whole-pixel box to lay it out at, and the transform that maps that box
/// onto the exact one before applying `linear`, so the painted result is
/// exact to the sub-pixel.
fn exact_box(
    exact: [f32; 4],
    linear: [[f32; 2]; 2],
    origin: (f32, f32),
) -> ([f32; 4], gpui::ElementTransform) {
    let [x, y, w, h] = exact;
    let (l, t) = (snap(x), snap(y));
    let (sw, sh) = ((snap(x + w) - l).max(1.), (snap(y + h) - t).max(1.));
    let (fx, fy) = (w / sw, h / sh);
    // the origin on the snapped box, and where it must land
    let (osx, osy) = (origin.0 / fx, origin.1 / fy);
    let transform = gpui::ElementTransform {
        linear: [
            [linear[0][0] * fx, linear[0][1] * fy],
            [linear[1][0] * fx, linear[1][1] * fy],
        ],
        translation: gpui::point(px(x + origin.0 - l - osx), px(y + origin.1 - t - osy)),
        origin: gpui::point(px(osx).into(), px(osy).into()),
    };
    ([l, t, sw, sh], transform)
}

/// A transformed element drawn as its own layer (the case, for its drop
/// shadow): its paint offset is rounded to whole pixels and, the transform
/// not being a translation, the rest is dropped: the box is drawn from its
/// rounded origin, at its exact size, and its layer rasters on the
/// whole-pixel grid (an image contained in it is snapped on that grid). The
/// returned box is that raster, one pixel wider on each side (the edges'
/// antialiasing), with `linear` applied around `origin` (px from the box's
/// top left); the box sits at (1 + s.0, 1 + s.1) in it (s is zero; kept
/// for a translation's case). `exact` is relative to a parent on the pixel
/// grid (the cards are).
fn layer_box(
    exact: [f32; 4],
    linear: [[f32; 2]; 2],
    origin: (f32, f32),
) -> ([f32; 4], gpui::ElementTransform, (f32, f32)) {
    let [x, y, w, h] = exact;
    let (l, t) = (snap(x), snap(y));
    let s = (0f32, 0f32);
    let (bw, bh) = ((s.0 + w).ceil() + 2., (s.1 + h).ceil() + 2.);
    let transform = gpui::ElementTransform {
        linear,
        translation: gpui::point(px(0.), px(0.)),
        origin: gpui::point(
            px(1. + s.0 + origin.0).into(),
            px(1. + s.1 + origin.1).into(),
        ),
    };
    ([l - 1., t - 1., bw, bh], transform, s)
}

fn placed(b: [f32; 4]) -> gpui::Div {
    div()
        .absolute()
        .left(px(b[0]))
        .top(px(b[1]))
        .w(px(b[2]))
        .h(px(b[3]))
}

/// Saturation and brightness filters on a picture's pixels (sRGB colour
/// matrices; they commute with the blur but for the clamp).
fn color_filter(image: &mut image::RgbaImage, brightness: f32, saturate: f32) {
    let s = saturate;
    let m = [
        [0.213 + 0.787 * s, 0.715 - 0.715 * s, 0.072 - 0.072 * s],
        [0.213 - 0.213 * s, 0.715 + 0.285 * s, 0.072 - 0.072 * s],
        [0.213 - 0.213 * s, 0.715 - 0.715 * s, 0.072 + 0.928 * s],
    ];
    for p in image.pixels_mut() {
        let c = [p[0] as f32, p[1] as f32, p[2] as f32].map(|v| v * brightness);
        for (i, row) in m.iter().enumerate() {
            p[i] = (row[0] * c[0] + row[1] * c[1] + row[2] * c[2])
                .round()
                .clamp(0., 255.) as u8;
        }
    }
}

/// A separable `[k, 1 - 2k, k]` pass across (`kx`) and down (`ky`) on a
/// premultiplied canvas, transparent past its edges.
fn soften(canvas: &mut art::Canvas, kx: f32, ky: f32) {
    let (w, h) = (canvas.w as i64, canvas.h as i64);
    for (k, across) in [(kx, true), (ky, false)] {
        if k <= 0. {
            continue;
        }
        let source = canvas.px.clone();
        let at = |x: i64, y: i64| {
            if x < 0 || y < 0 || x >= w || y >= h {
                [0.; 4]
            } else {
                source[(y * w + x) as usize]
            }
        };
        for y in 0..h {
            for x in 0..w {
                let (a, b) = if across {
                    (at(x - 1, y), at(x + 1, y))
                } else {
                    (at(x, y - 1), at(x, y + 1))
                };
                let c = at(x, y);
                let out = &mut canvas.px[(y * w + x) as usize];
                for i in 0..4 {
                    out[i] = k * a[i] + (1. - 2. * k) * c[i] + k * b[i];
                }
            }
        }
    }
}

/// Coverage of the pixel at (`x`, `y`) by a rounded rectangle (device px).
fn rounded_coverage(x: u32, y: u32, rect: [f32; 4], radius: f32) -> f32 {
    let [l, t, r, b] = rect;
    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
    let (cx, cy) = ((l + r) / 2., (t + b) / 2.);
    let (hx, hy) = ((r - l) / 2. - radius, (b - t) / 2. - radius);
    let (qx, qy) = ((px - cx).abs() - hx, (py - cy).abs() - hy);
    let outside = (qx.max(0.).powi(2) + qy.max(0.).powi(2)).sqrt();
    let sdf = outside + qx.max(qy).min(0.) - radius;
    (0.5 - sdf).clamp(0., 1.)
}

/// The case's front, rastered as its layer is before the turn. Radius 4,
/// `#111` under a 1px rgba(255,255,255,.22) border, the cover contained in
/// the padding box (radius 3), the two gradients over it. The case is then
/// sampled twice (its tiles into the drop shadow's surface, the surface
/// through the shear): [`soften`] stands in for that, `[0.2, 0.6, 0.2]`
/// across and `[0.1, 0.8, 0.1]` down on top of GPUI's own sampling.
///
/// The raster is the case layer's (`layer_box`): `cw` x `ch` device px with
/// the case's exact box (`w` x `h`) at `at` (device px, fractional: the
/// one-pixel margin plus the subpixel accumulation). The box's background
/// and border are antialiased at that fractional place; the cover goes into
/// its contained rect, pixel-snapped on the layer's grid.
fn classics_front(
    image: &image::DynamicImage,
    (cw, ch): (u32, u32),
    (w, h): (f32, f32),
    at: (f32, f32),
    scale: f32,
    soft_edges: bool,
) -> image::RgbaImage {
    let source = image.to_rgba8();
    let (iw, ih) = (source.width().max(1) as f64, source.height().max(1) as f64);
    let b = scale.max(1.).round();
    let outer = [at.0, at.1, at.0 + w, at.1 + h];
    let inner = [outer[0] + b, outer[1] + b, outer[2] - b, outer[3] - b];
    // contained in the content box, then snapped (round each edge)
    let (fw_e, fh_e) = (f64::from(w - 2. * b), f64::from(h - 2. * b));
    let k = (fw_e / iw).min(fh_e / ih);
    let fit_l = f64::from(inner[0]) + (fw_e - iw * k) / 2.;
    let fit_t = f64::from(inner[1]) + (fh_e - ih * k) / 2.;
    let (dl, dt) = (fit_l.round(), fit_t.round());
    let (dr, db) = ((fit_l + iw * k).round(), (fit_t + ih * k).round());
    let (fw, fh) = ((dr - dl).max(1.) as u32, (db - dt).max(1.) as u32);
    let (dl, dt) = (dl as i64, dt as i64);
    let k_fit = (fw as f64 / iw, fh as f64 / ih);
    let cover = art::chromium_resample_src(&source, fw, fh, k_fit, 0., 0., None);
    let soft: [art::Stop; 3] = [
        (Premul::rgba(255, 255, 255, 0.14), 0.),
        (Premul::rgba(255, 255, 255, 0.03), 0.14),
        (Premul::rgba(0, 0, 0, 0.), 0.28),
    ];
    let sweep: [art::Stop; 4] = [
        (Premul::rgba(255, 255, 255, 0.22), 0.),
        (Premul::rgba(255, 255, 255, 0.04), 0.27),
        (Premul::rgba(0, 0, 0, 0.16), 0.68),
        (Premul::rgba(255, 255, 255, 0.08), 1.),
    ];
    // the two gradients over the padding box (the cover fills it: the case
    // takes the cover's ratio), on the cover's snapped rect
    let light = gradients(fw, fh, &[(90., &soft), (115., &sweep)]);
    let mut canvas = art::Canvas::new(cw as usize, ch as usize);
    let premul = |p: [u8; 4]| {
        let a = p[3] as f32 / 255.;
        [
            p[0] as f32 / 255. * a,
            p[1] as f32 / 255. * a,
            p[2] as f32 / 255. * a,
            a,
        ]
    };
    let over = |dst: &mut [f32; 4], src: [f32; 4], coverage: f32| {
        let a = src[3] * coverage;
        for i in 0..4 {
            dst[i] = src[i] * coverage + dst[i] * (1. - a);
        }
    };
    for y in 0..ch {
        for x in 0..cw {
            let co = rounded_coverage(x, y, outer, 4. * scale);
            if co <= 0. {
                continue;
            }
            let ci = rounded_coverage(x, y, inner, 3. * scale);
            let dst = &mut canvas.px[(y * cw + x) as usize];
            over(dst, premul([17, 17, 17, 255]), co);
            over(dst, [0.22, 0.22, 0.22, 0.22], (co - ci).max(0.));
            let (ix, iy) = (x as i64 - dl, y as i64 - dt);
            if ci > 0. && ix >= 0 && iy >= 0 && (ix as u32) < fw && (iy as u32) < fh {
                let (ix, iy) = (ix as u32, iy as u32);
                over(dst, premul(cover.get_pixel(ix, iy).0), ci);
                over(dst, premul(light.get_pixel(ix, iy).0), ci);
            }
        }
    }
    if soft_edges {
        soften(&mut canvas, 0.2, 0.1);
    }
    canvas.to_image()
}

/// How the case is drawn (`HYDRA_BP_CASE_GROUP`): per primitive with the CPU
/// softening (the default), through a transform group (`1`:
/// `Styled::transform_group`, the case painted in its surface's space and
/// composited through its turn, the second sample), or both (`soft`). The
/// group alone samples at the transform's own phase, where the two samples
/// carry a constant fractional offset (the softening's `[0.2, 0.6, 0.2]` /
/// `[0.1, 0.8, 0.1]` is bilinear at 0.28 then 0.72, and 0.11 then 0.89).
fn case_group() -> (bool, bool) {
    if !cfg!(target_os = "windows") {
        return (false, true);
    }
    match std::env::var("HYDRA_BP_CASE_GROUP").as_deref() {
        Ok("1") => (true, false),
        Ok("soft") => (true, true),
        _ => (false, true),
    }
}

/// The classics backdrop in a `bw` x `bh` box (device px): the picture
/// covering a box-sized image at -10% / -10%, scaled 1.04 around its
/// centre, then blurred 20px and saturated 1.08 (a blur in the element's
/// space, so 20.8px here), transparent past the picture, clipped to the
/// box. The caller draws it at 0.78.
fn classics_backdrop(
    image: &image::DynamicImage,
    bw: u32,
    bh: u32,
    scale: f32,
) -> image::RgbaImage {
    let source = image.to_rgba8();
    let (iw, ih) = (source.width().max(1) as f64, source.height().max(1) as f64);
    let (bwf, bhf) = (bw as f64, bh as f64);
    let sigma = 20. * 1.04 * scale;
    let m = (3. * sigma).ceil() as u32;
    let (cw, ch) = (bw + 2 * m, bh + 2 * m);
    // cover in the image's own box, then the scale
    let kc = (bwf / iw).max(bhf / ih);
    let k = kc * 1.04;
    // the image's box after the transform, in box px: -12% .. 92%
    let (left, top) = (-0.12 * bwf, -0.12 * bhf);
    let (right, bottom) = (0.92 * bwf, 0.92 * bhf);
    // the source point under the canvas's top left (box point -m, -m)
    let src = |p: f64, size: f64, isize: f64| {
        let q = (p - 0.4 * size) / 1.04 + size / 2.;
        (q - (size - isize * kc) / 2.) / kc
    };
    let x0 = src(-(m as f64), bwf, iw);
    let y0 = src(-(m as f64), bhf, ih);
    // a crop: sampled without mips (`art::chromium_mip_level`)
    let crop = art::cover_source_rect(iw, ih, bwf, bhf);
    let drawn = art::chromium_resample_src(&source, cw, ch, (k, k), x0, y0, Some(crop));
    let mut canvas = art::Canvas::new(cw as usize, ch as usize);
    let cover = |i: u32, lo: f64, hi: f64| {
        let a = i as f64 - m as f64;
        ((a + 1.).min(hi) - a.max(lo)).clamp(0., 1.) as f32
    };
    for y in 0..ch {
        let cy = cover(y, top, bottom);
        if cy <= 0. {
            continue;
        }
        for x in 0..cw {
            let coverage = cover(x, left, right) * cy;
            if coverage <= 0. {
                continue;
            }
            let p = drawn.get_pixel(x, y).0;
            let a = p[3] as f32 / 255. * coverage;
            canvas.px[(y * cw + x) as usize] = [
                p[0] as f32 / 255. * a,
                p[1] as f32 / 255. * a,
                p[2] as f32 / 255. * a,
                a,
            ];
        }
    }
    canvas.blur(sigma as f32);
    canvas.saturate(1.08);
    canvas
        .crop(m as usize, m as usize, bw as usize, bh as usize)
        .to_image()
}

/// Layered linear gradients (the first one on top) painted into `w` x `h`
/// device px.
fn gradients(w: u32, h: u32, layers: &[(f32, &[art::Stop])]) -> image::RgbaImage {
    let (w, h) = (w.max(1), h.max(1));
    let mut out = image::RgbaImage::new(w, h);
    for (x, y, pixel) in out.enumerate_pixels_mut() {
        let mut acc = [0f32; 4];
        for (angle, stops) in layers.iter().rev() {
            let a = angle.to_radians();
            let (dx, dy) = (a.sin(), -a.cos());
            let length = (w as f32 * a.sin()).abs() + (h as f32 * a.cos()).abs();
            let (px_x, px_y) = (
                x as f32 + 0.5 - w as f32 / 2.,
                y as f32 + 0.5 - h as f32 / 2.,
            );
            let t = (px_x * dx + px_y * dy) / length + 0.5;
            let c = art::gradient_at(stops, &[], t).0;
            for i in 0..4 {
                acc[i] = c[i] + acc[i] * (1. - c[3]);
            }
        }
        pixel.0 = art::unpremultiply(Premul(acc));
    }
    out
}

/// The classics card's image: the blurred backdrop and the case on its
/// stage.
///
/// The case's drop shadow flattens it, and nothing sets a perspective, so
/// every 3D rotation here is an affine map of the plane: the case's turn
/// (-10deg about Y, 1.5deg about X) is
/// `[[cos 10, -sin 1.5 sin 10], [0, cos 1.5]]` around its centre, the
/// spine's 78deg about Y a squeeze to cos 78 from its left edge, the
/// edge's 74deg about X one to cos 74 from its bottom.
fn classics_media(game: &Edge, w: f32, h: f32, scale: f32) -> Option<AnyElement> {
    use crate::theme::{rgba8, white};
    let stage_w = (w - 8.).max(0.);
    let stage_h = (h - 8.).max(0.);
    // the button's rounded clip, on each layer (GPUI's overflow clip is square)
    let radius = px(theme::SPACING_UNIT);
    let background = div()
        .absolute()
        .inset_0()
        .rounded(radius)
        .bg(rgba8(12, 12, 15, 0.98))
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(radius)
                .bg(gpui::linear_gradient(
                    180.,
                    gpui::linear_color_stop(white(0.035), 0.),
                    gpui::linear_color_stop(white(0.), 0.45),
                )),
        );
    let Some(url) = game.library_image_url.as_deref() else {
        // the placeholder: 2/3 at the stage's height
        let ph_h = stage_h;
        let ph_w = (ph_h * 2. / 3.).min(stage_w);
        return Some(
            div()
                .absolute()
                .inset_0()
                .child(background)
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .p(px(4.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            div()
                                .w(px(ph_w))
                                .h(px(ph_h))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(6.))
                                .border_1()
                                .border_color(white(0.16))
                                .bg(rgba8(38, 38, 42, 0.9))
                                .shadow(vec![crate::big_picture::components::css_shadow(
                                    0.,
                                    12.,
                                    20.,
                                    crate::theme::black(0.28),
                                )])
                                .child(icon("question", 28., theme::text_secondary())),
                        ),
                )
                .into_any_element(),
        );
    };
    let device = |v: f32| ((v * scale).round() as u32).max(1);

    // the backdrop: 10% past the box on each side, the picture at the box's
    // size, cover, scaled 1.04, blurred 20px, saturated 1.08, at 0.78.
    // Painted on the CPU: the whole picture is blurred and the result clipped
    // to the button, where GPUI's filter group would get the picture already
    // clipped (the card's left and top edges, where the picture runs past
    // the box, came out darker).
    let (bw, bh) = (device(w), device(h));
    let ratio_url = url.to_string();
    let backdrop = art::picture(
        &format!("bp-classics-backdrop:{bw}x{bh}:{url}"),
        url,
        move |image| {
            if let Ok(mut ratios) = COVER_RATIOS.lock() {
                ratios.insert(
                    ratio_url.clone(),
                    image.width().max(1) as f32 / image.height().max(1) as f32,
                );
            }
            Made::from(classics_backdrop(&image, bw, bh, scale))
        },
    );
    let backdrop = backdrop.image().map(|image| {
        img(ImageSource::Render(image))
            .absolute()
            .inset_0()
            .size_full()
            // the button's rounded clip (GPUI's overflow clip is square)
            .rounded(px(theme::SPACING_UNIT))
            .opacity(0.78)
            .object_fit(ObjectFit::Fill)
    });

    // the case: the stage's content box fitted to the cover's ratio (2/3
    // until the picture loads), centred
    let ratio = cover_ratio(url).unwrap_or(2. / 3.);
    let (cw, ch) = if stage_h * ratio <= stage_w {
        (stage_h * ratio, stage_h)
    } else {
        (stage_w, stage_w / ratio)
    };
    let (rx, ry) = ((10f32).to_radians(), (1.5f32).to_radians());
    let (case_box, case_transform, sub) = layer_box(
        [4. + (stage_w - cw) / 2., 4. + (stage_h - ch) / 2., cw, ch],
        [[rx.cos(), -ry.sin() * rx.sin()], [0., ry.cos()]],
        (cw / 2., ch / 2.),
    );
    // the case's box in its layer's raster (the margin and the subpixel
    // accumulation)
    let (ox, oy) = (1. + sub.0, 1. + sub.1);
    let (sw, sh) = (cw, ch);

    // the case's front, rastered whole (see `classics_front`)
    let (fw, fh) = (device(case_box[2]), device(case_box[3]));
    let (group, soft_edges) = case_group();
    let front = (backdrop.is_some())
        .then(|| {
            let at = (ox * scale, oy * scale);
            let size = (cw * scale, ch * scale);
            art::picture(
                &format!(
                    "bp-classics-front2:{fw}x{fh}:{:.3}x{:.3}@{:.3},{:.3}:{soft_edges}:{url}",
                    size.0, size.1, at.0, at.1
                ),
                url,
                move |image| {
                    let front = classics_front(&image, (fw, fh), size, at, scale, soft_edges);
                    Made::from(front)
                },
            )
            .image()
        })
        .flatten();

    // the spine: top 2%, right -10%, 12% x 96%, the cover at the spine's
    // height from its left, brightness 0.45 and saturation 0.8, the two inset
    // shadows (under the filter too), turned 78deg about Y from its left
    let (spine_box, spine_transform) = exact_box(
        [ox + sw * 0.98, oy + sh * 0.02, sw * 0.12, sh * 0.96],
        [[(78f32).to_radians().cos(), 0.], [0., 1.]],
        (0., sh * 0.96 / 2.),
    );
    let (pw, ph) = (device(spine_box[2]), device(spine_box[3]));
    let spine_picture = (front.is_some())
        .then(|| {
            art::picture(
                &format!("bp-classics-spine:{pw}x{ph}:{url}"),
                url,
                move |image| {
                    let source = image.to_rgba8();
                    let (iw, ih) = (
                        f64::from(source.width().max(1)),
                        f64::from(source.height().max(1)),
                    );
                    let k = ph as f64 / ih;
                    // the cover at full height from the left: only the
                    // visible subset is drawn, a crop, so no mips
                    // (`art::chromium_mip_level`)
                    let subset = [0., 0., (f64::from(pw) / k).min(iw), ih];
                    let mut strip =
                        art::chromium_resample_src(&source, pw, ph, (k, k), 0., 0., Some(subset));
                    color_filter(&mut strip, 0.45, 0.8);
                    Made::from(strip)
                },
            )
            .image()
        })
        .flatten();
    let spine = spine_picture.map(|image| {
        let lit = |c: u8| rgba8(c, c, c, 0.14);
        placed(spine_box)
            .transform(spine_transform)
            .rounded(px(4.))
            .overflow_hidden()
            .child(
                img(ImageSource::Render(image))
                    .absolute()
                    .inset_0()
                    .size_full()
                    .rounded(px(4.))
                    .object_fit(ObjectFit::Fill),
            )
            .child(div().absolute().inset_0().rounded(px(4.)).shadow(vec![
                // white .14 through brightness 0.45
                crate::big_picture::components::css_shadow(8., 0., 10., lit(115)).inset(),
                crate::big_picture::components::css_shadow(-8., 0., 10., crate::theme::black(0.5))
                    .inset(),
            ]))
    });

    // the edge: top -2%, left 5%, 88% x 6%, its 90deg gradient at 0.7,
    // turned 74deg about X from its bottom
    let (edge_box, edge_transform) = exact_box(
        [ox + sw * 0.05, oy - sh * 0.02, sw * 0.88, sh * 0.06],
        [[1., 0.], [0., (74f32).to_radians().cos()]],
        (sw * 0.88 / 2., sh * 0.06),
    );
    let (ew, eh) = (device(edge_box[2]), device(edge_box[3]));
    let edge = art::art(&format!("bp-classics-edge:{ew}x{eh}"), move |_| {
        let stops: [art::Stop; 3] = [
            (Premul::rgba(255, 255, 255, 0.2), 0.),
            (Premul::rgba(255, 255, 255, 0.06), 0.42),
            (Premul::rgba(0, 0, 0, 0.36), 1.),
        ];
        Some(Made::from(gradients(ew, eh, &[(90., &stops)])))
    })
    .image()
    .map(|image| {
        placed(edge_box)
            .transform(edge_transform)
            .opacity(0.7)
            .child(
                img(ImageSource::Render(image))
                    .size_full()
                    .rounded(px(4.))
                    .object_fit(ObjectFit::Fill),
            )
    });

    // the case's own box in the layer box (snapped by layout: the shadow
    // and the placeholder)
    let case_rect = || {
        div()
            .absolute()
            .left(px(ox))
            .top(px(oy))
            .w(px(sw))
            .h(px(sh))
    };
    let front = match front {
        Some(image) => img(ImageSource::Render(image))
            .absolute()
            .inset_0()
            .size_full()
            .object_fit(ObjectFit::Fill)
            .into_any_element(),
        // until the cover loads: the box itself
        None => case_rect()
            .rounded(px(4.))
            .border_1()
            .border_color(white(0.22))
            .bg(rgba8(17, 17, 17, 1.))
            .into_any_element(),
    };
    let case = placed(case_box)
        .transform(case_transform)
        // the case is a layer (its drop-shadow filter): rastered in its own
        // space, then drawn through the turn
        .when(group, |d| d.transform_group())
        // the drop shadow: 0 12px 18px rgba(0,0,0,.42), the blur taken as the
        // standard deviation
        .child(case_rect().rounded(px(4.)).shadow(vec![
            crate::big_picture::components::css_shadow(0., 12., 36., crate::theme::black(0.42)),
        ]))
        .child(front)
        .children(spine)
        .children(edge);

    Some(
        div()
            .absolute()
            .inset_0()
            .child(background)
            .children(backdrop)
            .children(classics_vignette(device(w), device(h)))
            .child(case)
            .into_any_element(),
    )
}

/// The classics image's vignette: its two multi-stop gradients (180deg on
/// top of 90deg) as one picture.
fn classics_vignette(w: u32, h: u32) -> Option<gpui::Img> {
    art::art(&format!("bp-classics-vignette:{w}x{h}"), move |_| {
        let down: [art::Stop; 3] = [
            (Premul::rgba(0, 0, 0, 0.16), 0.),
            (Premul::rgba(0, 0, 0, 0.24), 0.4),
            (Premul::rgba(0, 0, 0, 0.58), 1.),
        ];
        let across: [art::Stop; 4] = [
            (Premul::rgba(0, 0, 0, 0.5), 0.),
            (Premul::rgba(0, 0, 0, 0.16), 0.18),
            (Premul::rgba(0, 0, 0, 0.16), 0.82),
            (Premul::rgba(0, 0, 0, 0.5), 1.),
        ];
        Some(Made::from(gradients(
            w,
            h,
            &[(180., &down), (90., &across)],
        )))
    })
    .image()
    .map(|image| {
        img(ImageSource::Render(image))
            .absolute()
            .inset_0()
            .size_full()
            .rounded(px(theme::SPACING_UNIT))
            .object_fit(ObjectFit::Fill)
    })
}
pub fn skeleton_card(mode: Mode, width: f32, window: &mut Window) -> AnyElement {
    let image_w = width - 2.;
    let image_h = image_height(width);
    let image = if mode == Mode::Classics {
        div()
            .relative()
            .flex_none()
            .w(px(image_w))
            .h(px(image_h))
            .rounded(px(theme::SPACING_UNIT))
            .overflow_hidden()
            .bg(crate::theme::rgba8(12, 12, 15, 0.98))
            // the cover backdrop: blurred, at 0.68
            .child(skeleton(2800., window).absolute().inset_0().opacity(0.68))
    } else {
        div()
            .relative()
            .flex_none()
            .w(px(image_w))
            .h(px(image_h))
            .rounded(px(theme::SPACING_UNIT))
            .overflow_hidden()
            .child(skeleton(2800., window).size_full())
    };
    let bar = |w: f32, h: f32, window: &mut Window| {
        skeleton(2800., window)
            .w(gpui::relative(w))
            .h(px(h))
            .rounded(px(theme::spacing(0.75)))
    };
    let anchor = |window: &mut Window| {
        // a medium source anchor's skeleton: 92 x 32
        skeleton(2800., window)
            .flex_none()
            .w(px(92.))
            .min_h(px(32.))
            .rounded(px(theme::SPACING_UNIT))
    };
    div()
        .flex()
        .flex_col()
        .gap(px(theme::spacing(2.)))
        .w(px(width))
        .border_1()
        .border_color(gpui::transparent_black())
        .rounded(px(theme::spacing(2.)))
        .overflow_hidden()
        .child(image)
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(theme::spacing(2.)))
                .pb(px(theme::spacing(2.)))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(theme::SPACING_UNIT))
                        .child(div().w_full().child(bar(0.72, 20., window)))
                        .child(div().w_full().min_h(px(17.)).child(bar(0.56, 17., window))),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .min_h(px(32.))
                        .gap(px(theme::spacing(2.)))
                        .child(anchor(window))
                        .child(anchor(window)),
                ),
        )
        .into_any_element()
}
