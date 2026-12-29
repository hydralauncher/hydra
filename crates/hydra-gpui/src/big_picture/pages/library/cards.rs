//! The library's game cards (the grid's vertical card, the list view's
//! horizontal card) and their cover presentation.

use std::collections::HashMap;
use std::time::Instant;

use gpui::{
    AnyElement, ElementTransform, FontWeight, ImageSource, InteractiveElement, IntoElement,
    ObjectFit, ParentElement, SharedString, Styled, StyledImage, Window, div, img, prelude::*, px,
};
use hydra_bp_data::helpers::game::achievement_progress;
use hydra_bp_data::helpers::image::resolve_image_source;
use hydra_bp_nav::{FocusOverrides, NavigationNodeState};
use hydra_core::library::{LibraryGame, Presentation};

use super::art::{self, Canvas, Made, Premul};
use super::{LibraryPage, fade, page_handler, string_color};
use crate::big_picture::components::vertical_game_card::{Cover, VerticalGameCard};
use crate::big_picture::components::{fx, icon};
use crate::big_picture::nav::{self, elements::FocusItem};
use crate::big_picture::theme;
use crate::theme::{black, rgba8, white};

/// The grid's card box at a column width.
#[derive(Clone, Copy, Debug)]
pub struct CardGeom {
    pub width: f32,
    pub cover_w: f32,
    pub cover_h: f32,
    pub height: f32,
    /// The list view's horizontal card.
    pub horizontal: bool,
    /// The card's top left in px from a whole-pixel origin (the grid's), when
    /// known: the cover is sampled at its fractional place.
    pub origin: Option<(f32, f32)>,
    /// The library page's grid and list: the cover image is fitted into its
    /// pixel-snapped box there (`art::Snap::img_dest`). Elsewhere (the
    /// profile's carousel, in a translated track) the fractional box still fits
    /// best.
    pub img_dest: bool,
}

impl CardGeom {
    /// The vertical card: a 1px border around the 268/400 cover, 8px, then
    /// the 74px body (two 18px lines, 4px apart, 8px, the progress row, 8px of
    /// padding).
    pub fn new(width: f32) -> Self {
        let cover_w = width - 2.;
        let cover_h = cover_w * 400. / 268.;
        CardGeom {
            width,
            cover_w,
            cover_h,
            height: 1. + cover_h + 8. + 74. + 1.,
            horizontal: false,
            origin: None,
            img_dest: false,
        }
    }

    /// The horizontal card: the 460/215 cover, 16px, the body.
    pub fn horizontal(width: f32) -> Self {
        let cover_w = width - 2.;
        let cover_h = cover_w * 215. / 460.;
        CardGeom {
            width,
            cover_w,
            cover_h,
            height: 1. + cover_h + 16. + 74. + 1.,
            horizontal: true,
            origin: None,
            img_dest: false,
        }
    }
}

/// The hover / focus fades of each card: `(lit, since)`.
#[derive(Default)]
pub struct CardFx {
    states: HashMap<String, (bool, Instant)>,
}

impl CardFx {
    /// How far (0..=1) toward lit a property with `ms` and `ease` is.
    pub(super) fn level(
        &self,
        id: &str,
        now: Instant,
        ms: f32,
        ease: fn(f32) -> f32,
    ) -> (f32, bool) {
        match self.states.get(id) {
            None => (0., false),
            Some((lit, since)) => {
                let t = (now.duration_since(*since).as_secs_f32() * 1000. / ms).min(1.);
                let v = ease(t);
                (if *lit { v } else { 1. - v }, t < 1.)
            }
        }
    }

    pub(super) fn update(&mut self, id: &str, lit: bool, now: Instant) {
        match self.states.get_mut(id) {
            Some(state) if state.0 != lit => *state = (lit, now),
            Some(_) => {}
            // a card that mounts lit starts lit
            None => {
                let long_ago = now
                    .checked_sub(std::time::Duration::from_secs(5))
                    .unwrap_or(now);
                self.states.insert(id.to_string(), (lit, long_ago));
            }
        }
    }
}

/// The vertical card's image sources, in order.
pub(super) fn vertical_sources(game: &LibraryGame) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for key in [
        "customCoverImageUrl",
        "coverImageUrl",
        "libraryImageUrl",
        "iconUrl",
    ] {
        let source = resolve_image_source(game.str(key));
        if !source.is_empty() && !out.contains(&source) {
            out.push(source);
        }
    }
    out
}

/// The horizontal card's image sources, in order.
fn horizontal_sources(game: &LibraryGame) -> Vec<String> {
    let keys: &[&str] = if game.shop() == "launchbox" {
        &[
            "customHeroImageUrl",
            "libraryHeroImageUrl",
            "libraryImageUrl",
            "customIconUrl",
            "iconUrl",
        ]
    } else {
        &[
            "customHeroImageUrl",
            "libraryHeroImageUrl",
            "coverImageUrl",
            "libraryImageUrl",
            "customIconUrl",
            "iconUrl",
        ]
    };
    let mut out: Vec<String> = Vec::new();
    for key in keys {
        let source = resolve_image_source(game.str(key));
        if !source.is_empty() && !out.contains(&source) {
            out.push(source);
        }
    }
    out
}

/// The horizontal cover's sheen: a white top fade and a black bottom
/// fade.
fn horizontal_sheen(w: u32, h: u32) -> art::Art {
    art::art(&format!("bp-hcard-sheen:{w}x{h}"), move |_| {
        let top = [
            (Premul::rgba(255, 255, 255, 0.14), 0.),
            (Premul::rgba(0, 0, 0, 0.), 0.42),
        ];
        let bottom = [
            (Premul::rgba(0, 0, 0, 0.24), 0.),
            (Premul::rgba(0, 0, 0, 0.), 0.5),
        ];
        let mut out = image::RgbaImage::new(w.max(1), h.max(1));
        for (_, y, px) in out.enumerate_pixels_mut() {
            let t = (y as f32 + 0.5) / h.max(1) as f32;
            let a = art::gradient_at(&top, &[None], t);
            let b = art::gradient_at(&bottom, &[None], 1. - t);
            // the first layer over the second
            let p: [f32; 4] = std::array::from_fn(|c| a.0[c] + b.0[c] * (1. - a.0[3]));
            px.0 = art::unpremultiply(Premul(p));
        }
        Some(Made::from(out))
    })
}

/// The horizontal card's logo: contained in `w` x `h` with a `0 4px 12px`
/// rgba(0, 0, 0, 0.35) drop shadow baked around it (`pad` device pixels on
/// each side).
fn horizontal_logo(source: &str, w: u32, h: u32, scale: f32) -> art::Art {
    art::picture(
        &format!("bp-hcard-logo:{w}x{h}:{source}"),
        source,
        move |image| {
            let logo = art::contain_fit(&image, w, h);
            let pad = (12. * scale * 1.5).ceil() as usize;
            let (lw, lh) = (logo.width() as usize, logo.height() as usize);
            let mut shadow = Canvas::new(lw + 2 * pad, lh + 2 * pad);
            let dy = (4. * scale).round() as usize;
            for y in 0..lh {
                for x in 0..lw {
                    let a = logo.get_pixel(x as u32, y as u32).0[3] as f32 / 255. * 0.35;
                    let yy = y + pad + dy;
                    if yy < shadow.h {
                        shadow.px[yy * shadow.w + x + pad] = [0., 0., 0., a];
                    }
                }
            }
            // a drop-shadow blur of 12px is a gaussian of sigma 6
            shadow.blur(6. * scale);
            let mut over = Canvas::new(lw + 2 * pad, lh + 2 * pad);
            over.draw_scaled(
                &logo,
                [0., 0., lw as f32, lh as f32],
                [pad as f32, pad as f32, lw as f32, lh as f32],
            );
            shadow.draw_over(&over, 1.);
            Made::from(shadow.to_image())
        },
    )
}

/// Whether `source` is the game's chosen cover.
fn is_chosen_cover(game: &LibraryGame, source: &str) -> bool {
    let grid_chosen = game
        .get("selectedArtworkTypes")
        .and_then(|v| v.as_array())
        .is_some_and(|types| types.iter().any(|t| t.as_str() == Some("grid")));
    let candidates = [
        game.str("customCoverImageUrl"),
        if grid_chosen {
            game.str("coverImageUrl")
        } else {
            None
        },
    ];
    candidates
        .into_iter()
        .flatten()
        .any(|candidate| !candidate.is_empty() && resolve_image_source(Some(candidate)) == source)
}

/// The `play_time` label of the game's play time, or "Never played".
pub fn playtime_label(game: &LibraryGame, language: &str) -> SharedString {
    let ms = game.displayed_play_time();
    if ms <= 0. {
        return crate::app::tr("big_picture.never_played");
    }
    let label = hydra_bp_data::format::play_time_label(language, ms / 1000.);
    let count: hydra_i18n::Arg = match label.formatted_count {
        Some(text) => text.into(),
        None => label.count.into(),
    };
    let amount = crate::app::tr_count(
        &format!("big_picture.{}", label.key),
        label.count,
        &[("count", count)],
    );
    crate::app::tr_with(
        "game_details.play_time",
        &[("amount", amount.to_string().into())],
    )
}

/// The cover picture: covering the cover box, with the art's dominant
/// color.
fn cover_art(source: &str, w: u32, h: u32, snap: art::Snap) -> art::Art {
    art::picture(
        &format!("bp-cover:{w}x{h}:{}:{source}", snap.key()),
        source,
        move |image| Made {
            color: hydra_core::dominant_color::dominant_color(&image),
            image: art::cover_fill_box(&image, w, h, snap),
        },
    )
}

/// The classics backdrop (cover, scale 1.25, blur 16px, saturate 1.1,
/// opacity .65 over #0a0a0a) baked into one opaque picture.
fn classics_backdrop(source: &str, w: u32, h: u32, scale: f32) -> art::Art {
    art::picture(
        &format!("bp-classics-bd:{w}x{h}:{source}"),
        source,
        move |image| {
            const Q: u32 = 2;
            let (qw, qh) = ((w / Q).max(1), (h / Q).max(1));
            let big = art::cover_fill(&image, (qw as f32 * 1.25) as u32, (qh as f32 * 1.25) as u32);
            let pad = (16. * scale / Q as f32 * 3.).ceil() as usize;
            let mut canvas = Canvas::new(qw as usize + 2 * pad, qh as usize + 2 * pad);
            let (bw, bh) = (big.width() as f32, big.height() as f32);
            canvas.draw_scaled(
                &big,
                [0., 0., bw, bh],
                [
                    pad as f32 - (bw - qw as f32) / 2.,
                    pad as f32 - (bh - qh as f32) / 2.,
                    bw,
                    bh,
                ],
            );
            canvas.blur(16. * scale / Q as f32);
            canvas.saturate(1.1);
            let canvas = canvas.crop(pad, pad, qw as usize, qh as usize);
            let base = Premul::rgba(10, 10, 10, 1.);
            let mut out = Canvas::new(qw as usize, qh as usize);
            for (dst, src) in out.px.iter_mut().zip(&canvas.px) {
                for c in 0..4 {
                    dst[c] = src[c] * 0.65 + base.0[c] * (1. - src[3] * 0.65);
                }
            }
            let image = out.to_image();
            Made::from(hydra_anim::resize::resize_rgba(
                &image,
                w,
                h,
                image::imageops::FilterType::Triangle,
            ))
        },
    )
}

/// The classics image: its natural size, at most 80% x 80% (it only
/// shrinks: a 282x281 case in a 362 px wide cover at 2560 stays 282x281).
fn classics_image(source: &str, w: u32, h: u32, scale: f32) -> art::Art {
    art::picture(
        &format!("bp-classics-img2:{w}x{h}:{source}"),
        source,
        move |image| {
            // at most 80% of the border box: the picture is the content box,
            // 1px in
            let (bw, bh) = (w as f32 * 0.8 - 2. * scale, h as f32 * 0.8 - 2. * scale);
            let (iw, ih) = (image.width().max(1) as f32, image.height().max(1) as f32);
            let natural =
                (iw * scale <= bw && ih * scale <= bh).then_some((iw * scale, ih * scale));
            let (cw, ch) = natural.unwrap_or((bw, bh));
            Made {
                color: hydra_core::dominant_color::dominant_color(&image),
                image: art::contain_fit(&image, cw.round() as u32, ch.round() as u32),
            }
        },
    )
}

/// [`classics_image`] placed in the cover: contained in 80% x 80% of the
/// cover box (`snap`, fractional, in the `w` x `h` snapped output), centred,
/// its content box at 1/64px; the picture is painted into the pixel-snapped
/// fitted rect (`art::blink_fit_rects`), its 4px corners (3px inside the
/// border) at their coverage, transparent around it. The backdrop draws a
/// crop of the same picture, so it is uploaded at full size and the case
/// samples that texture through GPU mipmaps, trilinearly
/// (`art::chromium_resample_trilinear`).
fn classics_image_at(source: &str, w: u32, h: u32, snap: art::Snap, scale: f32) -> art::Art {
    art::picture(
        &format!("bp-classics-at2:{w}x{h}:{}:{source}", snap.key()),
        source,
        move |image| {
            let color = hydra_core::dominant_color::dominant_color(&image);
            let rgba = image.to_rgba8();
            let (iw, ih) = (rgba.width().max(1) as f64, rgba.height().max(1) as f64);
            // at most 80%, at 1/64px
            let lu = |v: f64| (v * 64.).floor() / 64.;
            // of the border box: the picture is the content box, 1px in
            let border = scale as f64;
            // the natural size unless 80% is smaller
            let s = (lu(0.8 * snap.box_w - 2. * border) / iw)
                .min(lu(0.8 * snap.box_h - 2. * border) / ih)
                .min(scale as f64);
            let (bw, bh) = (lu(iw * s), lu(ih * s));
            let left = snap.dx + lu((snap.box_w - bw - 2. * border) / 2.) + border;
            let top = snap.dy + lu((snap.box_h - bh - 2. * border) / 2.) + border;
            let (src, dest) = art::blink_fit_rects(iw, ih, [left, top, bw, bh], false);
            if dest[2] <= 0. || dest[3] <= 0. {
                return Made {
                    color,
                    image: image::RgbaImage::new(w, h),
                };
            }
            let (sx, sy) = (dest[2] / src[2], dest[3] / src[3]);
            let mut out = art::chromium_resample_trilinear(
                &rgba,
                w,
                h,
                (sx, sy),
                src[0] - dest[0] / sx,
                src[1] - dest[1] / sy,
            );
            let r = 3. * scale;
            let (l, t, rr, b) = (
                dest[0] as f32,
                dest[1] as f32,
                (dest[0] + dest[2]) as f32,
                (dest[1] + dest[3]) as f32,
            );
            for (x, y, p) in out.enumerate_pixels_mut() {
                let c = coverage(x as f32 + 0.5, y as f32 + 0.5, l, t, rr, b, r);
                p.0[3] = (p.0[3] as f32 * c).round() as u8;
            }
            Made { color, image: out }
        },
    )
}

/// The cover's sheen: a 35deg linear gradient, 172% tall.
pub(in crate::big_picture::pages) fn sheen(w: u32, h: u32) -> art::Art {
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

/// The completed track's shine (`100deg`, 62% of the track wide).
fn shine(w: u32, h: u32) -> art::Art {
    art::art(&format!("bp-card-shine:{w}x{h}"), move |_| {
        let stops: Vec<art::Stop> = [
            (0., 0.),
            (0.03, 0.10),
            (0.08, 0.26),
            (0.16, 0.40),
            (0.25, 0.50),
            (0.16, 0.60),
            (0.08, 0.74),
            (0.03, 0.90),
            (0., 1.),
        ]
        .iter()
        .map(|(a, p)| (Premul::rgba(255, 255, 255, *a), *p))
        .collect();
        Some(Made::from(art::linear_gradient_image(
            w, h, 100., &stops, &[None; 8],
        )))
    })
}

/// A classics badge's box: the surface over a conic rainbow border, 1px,
/// 6px corners.
fn rainbow_box(w: u32, h: u32, scale: f32) -> art::Art {
    art::art(&format!("bp-rainbow:{w}x{h}"), move |_| {
        const STOPS: [(f32, [u8; 3]); 6] = [
            (5., [0xfb, 0x00, 0x26]),
            (70., [0xc8, 0x00, 0x78]),
            (145., [0x73, 0x00, 0xa4]),
            (220., [0xf8, 0xc8, 0x02]),
            (290., [0xfc, 0x58, 0x12]),
            (365., [0xfb, 0x00, 0x26]),
        ];
        let (fw, fh) = (w as f32, h as f32);
        let radius = 6. * scale;
        let border = scale;
        let mut out = image::RgbaImage::new(w.max(1), h.max(1));
        for (x, y, px) in out.enumerate_pixels_mut() {
            let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
            let outer = coverage(cx, cy, 0., 0., fw, fh, radius);
            let inner = coverage(
                cx,
                cy,
                border,
                border,
                fw - border,
                fh - border,
                radius - border,
            );
            let angle = ((cx - fw / 2.).atan2(-(cy - fh / 2.)).to_degrees() + 360.) % 360.;
            let rainbow = conic(&STOPS, angle);
            let surface = Premul::rgba(14, 14, 14, 1.);
            let p: [f32; 4] = std::array::from_fn(|c| {
                surface.0[c] * inner + rainbow.0[c] * (outer - inner).max(0.)
            });
            px.0 = art::unpremultiply(Premul(p));
        }
        Some(Made::from(out))
    })
}

fn conic(stops: &[(f32, [u8; 3])], angle: f32) -> Premul {
    let color = |c: [u8; 3]| Premul::rgba(c[0], c[1], c[2], 1.);
    if angle <= stops[0].0 {
        return color(stops[0].1);
    }
    for pair in stops.windows(2) {
        let ((a0, c0), (a1, c1)) = (pair[0], pair[1]);
        if angle <= a1 {
            let t = (angle - a0) / (a1 - a0);
            let (c0, c1) = (color(c0), color(c1));
            return Premul(std::array::from_fn(|i| c0.0[i] + (c1.0[i] - c0.0[i]) * t));
        }
    }
    color(stops[stops.len() - 1].1)
}

/// Anti-aliased coverage of a pixel center by a rounded rectangle.
fn coverage(x: f32, y: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> f32 {
    let r = r.max(0.);
    let (cx, cy) = ((x0 + x1) / 2., (y0 + y1) / 2.);
    let (hw, hh) = ((x1 - x0) / 2., (y1 - y0) / 2.);
    let (qx, qy) = ((x - cx).abs() - (hw - r), (y - cy).abs() - (hh - r));
    let outside = (qx.max(0.).powi(2) + qy.max(0.).powi(2)).sqrt() + qx.max(qy).min(0.) - r;
    (0.5 - outside).clamp(0., 1.)
}

/// An emulator's icon, `px` device pixels square.
fn emulator_icon(emulator: i32, px_size: u32) -> Option<std::sync::Arc<gpui::RenderImage>> {
    let bytes = crate::assets::EMULATORS.get(emulator.checked_sub(1)? as usize)?;
    art::art(&format!("bp-emulator:{emulator}:{px_size}"), move |_| {
        let image = image::load_from_memory(bytes).ok()?;
        Some(Made::from(art::contain_fit(&image, px_size, px_size)))
    })
    .image()
}

/// What a vertical library card shows in its cover: the media (the
/// picture, the classics backdrop, or the placeholder), the badges (the
/// cover overlay) and the dominant colour.
pub(in crate::big_picture::pages) struct CoverParts {
    pub is_preview: bool,
    pub media: Option<AnyElement>,
    pub badges: Vec<AnyElement>,
    pub dominant: Option<gpui::Rgba>,
}

struct CoverPicture {
    source: String,
    url: String,
    art: art::Art,
    blurred: Option<String>,
    classics: bool,
}

struct CoverSize {
    cw: u32,
    ch: u32,
    pw: u32,
    ph: u32,
    snap: art::Snap,
    img_snap: art::Snap,
}

impl CoverSize {
    fn new(geom: CardGeom, scale: f32) -> Self {
        let (cw, ch) = (
            (geom.cover_w * scale).round() as u32,
            (geom.cover_h * scale).round() as u32,
        );
        // the cover sits inside the card's 1px border. The picture is made at
        // the size GPUI paints the cover box (its rounded size, at the rounded
        // origin: measured with HYDRA_BP_DEBUG_COVERS), sampled at the
        // fractional box (`snap`): a picture of the edges-rounded size
        // (`Snap::of`'s, a pixel more on some cards) was scaled again by the
        // GPU, and came out blurrier.
        let ((ew, eh), snap) = match geom.origin {
            Some((x, y)) => art::Snap::of(x + 1., y + 1., geom.cover_w, geom.cover_h, scale),
            None => ((cw, ch), art::Snap::whole(cw, ch)),
        };
        // the image itself is fitted into its pixel-snapped box
        let img_snap = match geom.origin {
            Some((x, y)) if geom.img_dest => {
                art::Snap::img_dest(x + 1., y + 1., geom.cover_w, geom.cover_h, scale)
            }
            _ => snap,
        };
        // the library grid paints the cover box at its rounded size; the
        // profile's carousel (a card at a fractional top in its track) at its
        // edges-rounded size (HYDRA_BP_DEBUG_COVERS: 348x520 for a 519.40 box at
        // .34)
        let (pw, ph) = if geom.img_dest { (cw, ch) } else { (ew, eh) };
        CoverSize {
            cw,
            ch,
            pw,
            ph,
            snap,
            img_snap,
        }
    }
}

fn cover_picture(
    game: &LibraryGame,
    horizontal: bool,
    size: &CoverSize,
    scale: f32,
) -> Option<CoverPicture> {
    let sources = if horizontal {
        horizontal_sources(game)
    } else {
        vertical_sources(game)
    };
    let fill = crate::data::Fill::Cover(size.pw as f32, size.ph as f32);
    sources.into_iter().find_map(|source| {
        let classics = !horizontal && game.shop() == "launchbox" && !is_chosen_cover(game, &source);
        let (copy, blurred) = crate::data::resized_copy(game, &source, fill);
        copy.into_iter()
            .chain([source.clone()])
            .find_map(|url| {
                let art = if classics {
                    classics_image(&url, size.cw, size.ch, scale)
                } else {
                    cover_art(&url, size.pw, size.ph, size.img_snap)
                };
                (!art.is_failed()).then_some((url, art))
            })
            .map(|(url, art)| CoverPicture {
                source,
                url,
                art,
                blurred,
                classics,
            })
    })
}

pub(super) fn load_ahead(row: &Presentation, geom: CardGeom, scale: f32) {
    let size = CoverSize::new(geom, scale);
    if let Some(picture) = cover_picture(&row.game, geom.horizontal, &size, scale)
        && picture.classics
    {
        classics_backdrop(&picture.url, size.cw, size.ch, scale);
        if geom.origin.is_some() {
            classics_image_at(&picture.url, size.pw, size.ph, size.snap, scale);
        }
    }
    if geom.horizontal {
        list_logo(&row.game, geom, scale);
    }
}

fn list_logo(game: &LibraryGame, geom: CardGeom, scale: f32) -> Option<art::Art> {
    let source = resolve_image_source(
        game.str("customLogoImageUrl")
            .or_else(|| game.str("logoImageUrl")),
    );
    if source.is_empty() {
        return None;
    }
    let (w, h) = (
        ((geom.cover_w * 0.58).min(320.) * scale).round() as u32,
        (100. * scale).round() as u32,
    );
    let fill = crate::data::Fill::Contain(w as f32);
    let (copy, _) = crate::data::resized_copy(game, &source, fill);
    let art = copy.map(|url| horizontal_logo(&url, w, h, scale));
    Some(match art {
        Some(art) if !art.is_failed() => art,
        _ => horizontal_logo(&source, w, h, scale),
    })
}

/// A vertical library card's cover (the grid's and the list's cards, the
/// profile's library row).
pub(in crate::big_picture::pages) fn library_cover(
    row: &Presentation,
    geom: CardGeom,
    window: &mut Window,
) -> CoverParts {
    cover_parts(row, geom, false, window)
}

pub(in crate::big_picture::pages) fn playing_cover(
    row: &Presentation,
    geom: CardGeom,
    lit: bool,
    window: &mut Window,
) -> CoverParts {
    let play = lit || art::autoplay();
    cover_parts(row, geom, play, window)
}

fn animation(picture: &CoverPicture, size: &CoverSize) -> Option<crate::anim_image::Picture> {
    let CoverPicture { source, art, .. } = picture;
    if picture.classics
        || crate::theme::software_rendering()
        || !matches!(art, art::Art::Ready { .. })
        || !crate::images::is_animated_candidate(source)
    {
        return None;
    }
    let (w, h) = (size.pw, size.ph);
    match art::animated(
        &format!("bp-cover-anim:{w}x{h}:{source}"),
        source,
        move |f| crate::anim_image::fill(f, w, h),
    ) {
        art::Animated::Playing(picture, _) => Some(picture),
        _ => None,
    }
}

fn cover_parts(row: &Presentation, geom: CardGeom, play: bool, window: &mut Window) -> CoverParts {
    let game = &row.game;
    let scale = window.scale_factor();
    let size = CoverSize::new(geom, scale);
    let CoverSize { cw, ch, pw, ph, .. } = size;
    let active = cover_picture(game, geom.horizontal, &size, scale);
    let dominant = active
        .as_ref()
        .and_then(|picture| picture.art.color())
        .and_then(string_color);
    let blurred = active
        .as_ref()
        .filter(|picture| matches!(picture.art, art::Art::Loading))
        .and_then(|picture| art::blurred(picture.blurred.as_deref()?));
    let is_preview = blurred.is_some();
    let playing = active
        .as_ref()
        .filter(|_| play)
        .and_then(|picture| animation(picture, &size));
    let cover_media: Option<AnyElement> = match &active {
        Some(_) if blurred.is_some() => blurred.map(|image| {
            img(ImageSource::Render(image))
                .absolute()
                .inset_0()
                .size_full()
                .rounded(px(4.))
                .object_fit(ObjectFit::Cover)
                .into_any_element()
        }),
        Some(CoverPicture {
            url: source,
            art: image,
            classics: true,
            ..
        }) => {
            let backdrop = classics_backdrop(source, cw, ch, scale);
            // with a known origin, the picture is sampled at its fractional
            // box in a cover-sized picture; the shadow and the 12% border
            // stay on the snapped box
            let placed = geom
                .origin
                .and_then(|_| classics_image_at(source, pw, ph, size.snap, scale).image());
            let size = image
                .ready()
                .map(|(_, (w, h))| (w as f32 / scale + 2., h as f32 / scale + 2.));
            let centered = |el: gpui::Div| {
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(el)
            };
            if let (Some(placed), Some((w, h))) = (placed, size) {
                Some(
                    div()
                        .absolute()
                        .inset_0()
                        .overflow_hidden()
                        .rounded(px(4.))
                        .bg(rgba8(10, 10, 10, 1.))
                        .children(backdrop.image().map(|bd| {
                            img(ImageSource::Render(bd))
                                .absolute()
                                .inset_0()
                                .size_full()
                                .rounded(px(4.))
                                .object_fit(ObjectFit::Fill)
                        }))
                        .child(centered(div().w(px(w)).h(px(h)).rounded(px(4.)).shadow(
                            vec![
                                crate::big_picture::components::css_shadow(
                                    0.,
                                    11.,
                                    7.,
                                    black(0.05),
                                ),
                                crate::big_picture::components::css_shadow(0., 5., 5., black(0.09)),
                                crate::big_picture::components::css_shadow(0., 1., 3., black(0.1)),
                            ],
                        )))
                        .child(
                            img(ImageSource::Render(placed))
                                .absolute()
                                .inset_0()
                                .size_full()
                                .object_fit(ObjectFit::Fill),
                        )
                        .child(centered(
                            div()
                                .w(px(w))
                                .h(px(h))
                                .rounded(px(4.))
                                .border_1()
                                .border_color(white(0.12)),
                        ))
                        .into_any_element(),
                )
            } else {
                Some(
                    div()
                        .absolute()
                        .inset_0()
                        .overflow_hidden()
                        .rounded(px(4.))
                        .bg(rgba8(10, 10, 10, 1.))
                        .children(backdrop.image().map(|bd| {
                            img(ImageSource::Render(bd))
                                .absolute()
                                .inset_0()
                                .size_full()
                                .rounded(px(4.))
                                .object_fit(ObjectFit::Fill)
                        }))
                        .child(
                            div()
                                .absolute()
                                .inset_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .children(image.ready().map(|(image, (w, h))| {
                                    // the picture is the content box, inside
                                    // the image's own 1px border
                                    let (w, h) = (w as f32 / scale, h as f32 / scale);
                                    div()
                                        .relative()
                                        .w(px(w + 2.))
                                        .h(px(h + 2.))
                                        .rounded(px(4.))
                                        .shadow(vec![
                                            crate::big_picture::components::css_shadow(
                                                0.,
                                                11.,
                                                7.,
                                                black(0.05),
                                            ),
                                            crate::big_picture::components::css_shadow(
                                                0.,
                                                5.,
                                                5.,
                                                black(0.09),
                                            ),
                                            crate::big_picture::components::css_shadow(
                                                0.,
                                                1.,
                                                3.,
                                                black(0.1),
                                            ),
                                        ])
                                        .child(
                                            img(ImageSource::Render(image))
                                                .absolute()
                                                .left(px(1.))
                                                .top(px(1.))
                                                .w(px(w))
                                                .h(px(h))
                                                .rounded(px(3.))
                                                .object_fit(ObjectFit::Fill),
                                        )
                                        .child(
                                            div()
                                                .absolute()
                                                .inset_0()
                                                .rounded(px(4.))
                                                .border_1()
                                                .border_color(white(0.12)),
                                        )
                                })),
                        )
                        .into_any_element(),
                )
            }
        }
        Some(CoverPicture {
            source,
            art: picture,
            ..
        }) => picture.image().map(|image| {
            if let Some(playing) = playing {
                return img(playing)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .rounded(px(4.))
                    .object_fit(ObjectFit::Fill)
                    .into_any_element();
            }
            // HYDRA_BP_DEBUG_COVERS=1: each cover's picture size against the
            // bounds GPUI paints it in (they must match: a picture of another
            // size is scaled again on the GPU)
            let debug = crate::big_picture::dev::debug_covers().then(|| {
                format!(
                    "{} origin={:?} picture={:?} snap={:?} source={source}",
                    game.title(),
                    geom.origin,
                    image.size(0),
                    size.img_snap
                )
            });
            let cover = img(ImageSource::Render(image))
                .absolute()
                .inset_0()
                .size_full()
                .rounded(px(4.))
                .object_fit(ObjectFit::Fill);
            match debug {
                None => cover.into_any_element(),
                Some(info) => div()
                    .absolute()
                    .inset_0()
                    .child(cover)
                    .child(
                        gpui::canvas(
                            move |bounds, window, _| {
                                let s = window.scale_factor();
                                eprintln!(
                                    "bp cover {info} bounds=({:.3},{:.3} {:.3}x{:.3})dev",
                                    f32::from(bounds.origin.x) * s,
                                    f32::from(bounds.origin.y) * s,
                                    f32::from(bounds.size.width) * s,
                                    f32::from(bounds.size.height) * s
                                );
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .inset_0()
                        .size_full(),
                    )
                    .into_any_element(),
            }
        }),
        None => Some(
            // the placeholder
            div()
                .absolute()
                .inset_0()
                .bg(theme::secondary())
                .child(div().absolute().inset_0().bg(gpui::linear_gradient(
                    180.,
                    gpui::linear_color_stop(white(0.08), 0.),
                    gpui::linear_color_stop(white(0.02), 1.),
                )))
                .into_any_element(),
        ),
    };

    // the cover overlay: the classics or store badges
    let prefs = crate::app::preferences();
    let pref = |key: &str| prefs.get(key).and_then(|v| v.as_bool()).unwrap_or(false);
    let mut badges: Vec<AnyElement> = Vec::new();
    let (platform, emulator) = crate::data::classics_badge(game.shop(), game.str("platform"));
    if let Some(platform) = platform.filter(|_| !pref("hideLibraryClassicsBadges")) {
        let label = if emulator == 5 { "GC/Wii" } else { platform };
        let text_w = text_width_12(label, window);
        let badge_w = (text_w + 22.).min(108.);
        let bg = rainbow_box(
            (badge_w * scale).round() as u32,
            (28. * scale).round() as u32,
            scale,
        );
        let mut row_el = div().flex().items_center().gap(px(4.)).child(
            rainbow_badge(bg.image(), badge_w, 28.)
                .px(px(10.))
                .text_color(rgba8(0xfa, 0xfa, 0xfa, 1.))
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .line_height(px(12.))
                .whitespace_nowrap()
                .child(label),
        );
        if let Some(icon_image) = emulator_icon(emulator, (17. * scale).round() as u32) {
            let bg = rainbow_box(
                (28. * scale).round() as u32,
                (28. * scale).round() as u32,
                scale,
            );
            row_el = row_el.child(
                rainbow_badge(bg.image(), 28., 28.).child(
                    img(ImageSource::Render(icon_image))
                        .size(px(17.))
                        .rounded(px(3.))
                        .object_fit(ObjectFit::Contain),
                ),
            );
        }
        badges.push(
            div()
                .absolute()
                .top(px(8.))
                .right(px(8.))
                .child(row_el)
                .into_any_element(),
        );
    }
    if let Some(source) = hydra_core::library::badge_source(row) {
        let hidden = if source == "steam" {
            pref("hideSteamLibraryBadges")
        } else {
            pref("hideEpicLibraryBadges")
        };
        if !hidden {
            let (icon_path, size) = if source == "steam" {
                ("bi-steam", 12.)
            } else {
                ("epic-integration-logo", 13.)
            };
            badges.push(
                div()
                    .absolute()
                    .top(px(8.))
                    .right(px(8.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(24.))
                            .rounded(px(4.))
                            .bg(black(0.4))
                            .border_1()
                            .border_color(white(0.15))
                            .shadow(vec![crate::big_picture::components::css_shadow(
                                0.,
                                2.,
                                4.,
                                black(0.2),
                            )])
                            .backdrop_blur(px(8.))
                            .child(
                                gpui::svg()
                                    .path(crate::assets::icon(icon_path))
                                    .size(px(size))
                                    .text_color(white(0.8)),
                            ),
                    )
                    .into_any_element(),
            );
        }
    }

    CoverParts {
        is_preview,
        media: cover_media,
        badges,
        dominant,
    }
}

pub(super) fn moving_cover(
    row: &Presentation,
    geom: CardGeom,
    lit: bool,
    window: &mut Window,
) -> CoverParts {
    let fitted = playing_cover(row, geom, lit, window);
    if fitted.media.is_some() && !fitted.is_preview {
        return fitted;
    }
    let whole = CardGeom {
        origin: None,
        img_dest: false,
        ..geom
    };
    let whole = playing_cover(row, whole, lit, window);
    if whole.media.is_some() && !whole.is_preview {
        whole
    } else {
        fitted
    }
}

/// How a card of the page is drawn.
#[derive(Clone, Copy)]
pub(super) struct CardLook {
    /// How visible (0..=1) its words are.
    pub label: f32,
    /// It moves: it shows the cover it moved with until the one fitted to
    /// its place is there.
    pub moved: bool,
    /// The page scrolls for it by itself.
    pub own_scroll: bool,
}

/// A card of the page, how lit (0..=1) it is and its cover's colour.
pub(super) struct BuiltCard {
    pub element: AnyElement,
    pub level: f32,
    pub dominant: Option<gpui::Rgba>,
}

impl LibraryPage {
    /// The vertical library card inside its focus item.
    pub(super) fn vertical_card(
        &mut self,
        row: &Presentation,
        geom: CardGeom,
        overrides: FocusOverrides,
        look: CardLook,
        window: &mut Window,
    ) -> BuiltCard {
        let CardLook {
            label,
            moved,
            own_scroll,
        } = look;
        let now = Instant::now();
        let game = &row.game;
        let scale = window.scale_factor();
        let focus_id = if geom.horizontal {
            format!("library-focus-list-item-{}", game.id())
        } else {
            format!("library-focus-grid-item-{}", game.id())
        };
        let menu_open = self
            .context_menu
            .as_ref()
            .is_some_and(|menu| menu.game_id == game.id());
        // lit while focused, or while its menu is open
        let lit = nav::is_focused(&focus_id) || menu_open;
        self.card_fx.update(&focus_id, lit, now);
        let ease = crate::big_picture::motion::css_ease_in_out;
        let (level, a1) = self.card_fx.level(&focus_id, now, 200., ease);
        let (sheen_level, a2) = self.card_fx.level(&focus_id, now, 300., crate::theme::ease);
        if a1 || a2 {
            window.request_animation_frame();
        }
        let focus_visible = nav::is_focus_visible(&focus_id);
        let hover_key = format!("{focus_id}-hover");
        let playing = lit || (nav::pointer_events() && fx::hovered(&hover_key));

        let (cw, ch) = (
            (geom.cover_w * scale).round() as u32,
            (geom.cover_h * scale).round() as u32,
        );
        let CoverParts {
            media: cover_media,
            badges,
            dominant,
            ..
        } = if moved {
            moving_cover(row, geom, playing, window)
        } else {
            playing_cover(row, geom, playing, window)
        };
        // the sheen
        let sheen_h = geom.cover_h * 1.72;
        let sheen_art = sheen(cw, (sheen_h * scale).round() as u32);
        let sheen_y = -sheen_h * (0.36 - 0.16 * sheen_level);
        let sheen_el = if geom.horizontal {
            horizontal_sheen(cw, ch).image().map(|image| {
                img(ImageSource::Render(image))
                    .absolute()
                    .inset_0()
                    .size_full()
                    .rounded(px(theme::SPACING_UNIT))
                    .opacity(0.65 + 0.35 * sheen_level)
                    .object_fit(ObjectFit::Fill)
                    .into_any_element()
            })
        } else {
            sheen_art.image().map(|image| {
                img(ImageSource::Render(image))
                    .absolute()
                    .left_0()
                    .top(px(sheen_y))
                    .w(px(geom.cover_w))
                    .h(px(sheen_h))
                    .opacity(0.5 + 0.5 * sheen_level)
                    .object_fit(ObjectFit::Fill)
                    .into_any_element()
            })
        };
        // the logo: left 16px, centered, at most min(58%, 320px) x 100px
        let logo_el = geom.horizontal.then(|| {
            let box_w = (geom.cover_w * 0.58).min(320.);
            let logo = list_logo(game, geom, scale);
            let pad = (12. * scale * 1.5).ceil() / scale;
            div()
                .absolute()
                .left(px(16.))
                .top(px(geom.cover_h / 2. - 50.))
                .w(px(box_w))
                .h(px(100.))
                .flex()
                .items_center()
                .map(|d| match logo.as_ref().and_then(|l| l.ready()) {
                    Some((image, (w, h))) => {
                        let (w, h) = (w as f32 / scale, h as f32 / scale);
                        d.child(
                            div()
                                .relative()
                                .w(px(w - 2. * pad))
                                .h(px(h - 2. * pad))
                                .child(
                                    img(ImageSource::Render(image))
                                        .absolute()
                                        .left(px(-pad))
                                        .top(px(-pad))
                                        .w(px(w))
                                        .h(px(h))
                                        .object_fit(ObjectFit::Fill),
                                ),
                        )
                    }
                    None if logo.is_some() => d,
                    None => d.child(
                        div()
                            .text_color(white(1.))
                            .text_size(px(22.))
                            .font_weight(FontWeight::BOLD)
                            .line_height(px(22. * 1.05))
                            .line_clamp(2)
                            // text-shadow: 0 3px 10px rgba(0, 0, 0, 0.45)
                            .text_shadow(gpui::TextShadow::new(
                                px(0.),
                                px(3.),
                                px(10.),
                                crate::theme::black(0.45),
                            ))
                            .child(game.title().to_string()),
                    ),
                })
        });

        // the body
        let language = crate::app::i18n().language().to_string();
        let subtitle = playtime_label(game, &language);
        let progress = achievement_progress(
            game.number("achievementCount"),
            game.number("unlockedAchievementCount"),
        );
        let has_progress = progress.label.is_some() && progress.value.is_some_and(|v| !v.is_nan());
        let value = progress.value.unwrap_or(0.).clamp(0., 1.) as f32;
        let completed = has_progress && value >= 1.;
        let color = dominant.unwrap_or_else(theme::alert);
        let label_color = crate::theme::mix(color, white(1.), 0.3);
        let open_menu = {
            let id = game.id().to_string();
            let focus = focus_id.clone();
            page_handler(&self.this, move |page, _, _| {
                // Y: the menu button's centre, as a click on it; the anchor
                // isn't a focus item, a probe keeps its box
                let key = format!("{focus}-menu-anchor");
                let at = crate::big_picture::components::fx::bounds(&key)
                    .or_else(|| nav::item_bounds(&key))
                    .map(|b| (f32::from(b.center().x), f32::from(b.center().y)));
                page.open_context_menu(&id, at, &focus);
            })
        };
        // a right click opens the menu where it happened
        let on_right_click = {
            let id = game.id().to_string();
            let focus = focus_id.clone();
            let this = self.this.clone();
            move |event: &gpui::MouseDownEvent, window: &mut Window, cx: &mut gpui::App| {
                let at = (f32::from(event.position.x), f32::from(event.position.y));
                let open = page_handler(&this, {
                    let id = id.clone();
                    let focus = focus.clone();
                    move |page, _, _| page.open_context_menu(&id, Some(at), &focus)
                });
                (open.0)(window, cx);
            }
        };
        let card: AnyElement = if geom.horizontal {
            let track = 200.;
            let shine_el = completed.then(|| {
                let w = track * 0.62;
                shine((w * scale).round() as u32, (4. * scale).round() as u32)
                    .image()
                    .map(|image| crate::big_picture::drift::shine(image, track, false, window))
            });
            let progress_row = div()
                .flex()
                .items_center()
                .gap(px(theme::spacing(2.)))
                .when(geom.horizontal, |d| d.flex_1().min_w_0())
                .when(!has_progress, |d| d.invisible())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .min_w_0()
                        .overflow_hidden()
                        .gap(px(theme::spacing(1.)))
                        .text_color(label_color)
                        .whitespace_nowrap()
                        .child(icon(
                            if completed {
                                "sparkle-fill"
                            } else {
                                "trophy-fill"
                            },
                            16.,
                            label_color,
                        ))
                        .child(progress.label.clone().unwrap_or_else(|| "0/0".into())),
                )
                .child(
                    div()
                        .relative()
                        .flex_none()
                        .w(px(track))
                        .h(px(4.))
                        .rounded_full()
                        .overflow_hidden()
                        .bg(fade(color, 0.2))
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .bottom_0()
                                .left_0()
                                .w(px(track * value))
                                .rounded_full()
                                .bg(color),
                        )
                        .children(shine_el.flatten()),
                );

            // the action button: a plain secondary icon button, not a focus
            // item
            let action = div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(44.))
                .rounded(px(theme::SPACING_UNIT))
                .border_1()
                .border_color(theme::secondary_border())
                .bg(theme::secondary())
                .child(icon("dots-three-vertical", 24., theme::text()));
            let action_w = 44. * level;
            let body = div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(if geom.horizontal {
                    theme::spacing(3.)
                } else {
                    theme::spacing(2.)
                }))
                .w_full()
                .min_w_0()
                .pb(px(theme::spacing(2.)))
                .px(px(theme::spacing(2.) * level))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .when(geom.horizontal, |d| d.flex_1())
                        .gap(px(theme::spacing(2.)))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .min_w_0()
                                .gap(px(theme::spacing(1.)))
                                .child(
                                    div()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .text_size(px(14.))
                                        .line_height(theme::normal_line_height(14.))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(theme::text())
                                        .child(game.title().to_string()),
                                )
                                .child(
                                    div()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .text_size(px(14.))
                                        .line_height(theme::normal_line_height(14.))
                                        .text_color(theme::text_secondary())
                                        .child(subtitle),
                                ),
                        )
                        .child(progress_row),
                )
                .child(
                    // the action: max width 0 -> 44, opacity 0 -> 1
                    div()
                        .id(SharedString::from(format!("{focus_id}-menu-anchor")))
                        .relative()
                        .flex_none()
                        .w(px(action_w))
                        .h(px(44.))
                        .overflow_hidden()
                        .opacity(level)
                        .child(div().absolute().top_0().left_0().child(action))
                        .child(crate::big_picture::components::fx::probe(format!(
                            "{focus_id}-menu-anchor"
                        )))
                        .when(nav::pointer_events() && lit, |d| {
                            let open_menu = open_menu.clone();
                            d.cursor_pointer().on_click(move |_, window, cx| {
                                cx.stop_propagation();
                                (open_menu.0)(window, cx)
                            })
                        }),
                );

            let surface = theme::surface();
            let border = theme::secondary_border();
            let card = div()
                .id(SharedString::from(format!("{focus_id}-card")))
                .relative()
                .flex()
                .flex_col()
                .gap(px(if geom.horizontal {
                    theme::spacing(4.)
                } else {
                    theme::spacing(2.)
                }))
                .w(px(geom.width))
                .h(px(geom.height))
                .rounded(px(theme::spacing(2.)))
                .border_1()
                .border_color(fade(border, level))
                .bg(fade(surface, level))
                .child(
                    div()
                        .relative()
                        .flex_none()
                        .w(px(geom.cover_w))
                        .h(px(geom.cover_h))
                        .rounded(px(theme::SPACING_UNIT))
                        .overflow_hidden()
                        .bg(theme::surface())
                        .children(cover_media)
                        .children(sheen_el)
                        .children(logo_el)
                        .children(badges),
                )
                .child(body)
                // the outline's colour, 0.2s ease-in-out, from the text's
                .child(crate::big_picture::components::outline_transition(
                    SharedString::from(format!("{focus_id}-outline")),
                    focus_visible,
                    (2., 3., theme::spacing(2.), 0.),
                    theme::text(),
                    theme::primary(),
                    200,
                ))
                .on_mouse_down(gpui::MouseButton::Right, on_right_click);
            card.into_any_element()
        } else {
            // the shell's vertical game card, with the library's cover media,
            // badges and menu button
            let action = div()
                .id(SharedString::from(format!("{focus_id}-menu-anchor")))
                .flex()
                .items_center()
                .justify_center()
                .size(px(44.))
                .rounded(px(theme::SPACING_UNIT))
                .border_1()
                .border_color(theme::secondary_border())
                .bg(theme::secondary())
                .relative()
                .child(icon("dots-three-vertical", 24., theme::text()))
                .child(crate::big_picture::components::fx::probe(format!(
                    "{focus_id}-menu-anchor"
                )))
                .when(nav::pointer_events() && lit, |d| {
                    let open_menu = open_menu.clone();
                    d.cursor_pointer().on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        (open_menu.0)(window, cx)
                    })
                });
            let mut card = VerticalGameCard::new(
                format!("{focus_id}-card"),
                geom.width,
                game.title().to_string(),
                subtitle,
            )
            .cover(match cover_media {
                Some(el) => Cover::Media(el),
                None => Cover::Loading,
            })
            .progress_color(dominant.unwrap_or_else(theme::alert))
            .action(action.into_any_element())
            .lit(lit)
            .focus_visible(focus_visible)
            .body_opacity(label);
            if !badges.is_empty() {
                card = card.cover_overlay(
                    div()
                        .relative()
                        .size_full()
                        .children(badges)
                        .into_any_element(),
                );
            }
            if let (Some(label), Some(value)) = (progress.label.clone(), progress.value) {
                card = card.progress(label, value as f32);
            }
            let _ = (sheen_el, logo_el);
            div()
                .relative()
                .h(px(geom.height))
                .child(card.render(window))
                .on_mouse_down(gpui::MouseButton::Right, on_right_click)
                .into_any_element()
        };
        let details = {
            let (shop, object_id) = (row.catalogue_shop.clone(), row.catalogue_object_id.clone());
            let title = game.title().to_string();
            hydra_bp_data::helpers::game::game_details_path(&shop, &object_id, Some(&title))
        };
        let open_details = crate::big_picture::nav::Handler::new(move |_, cx| {
            crate::big_picture::navigate(&details, cx);
        });
        let mut actions = hydra_bp_nav::item_actions::FocusItemActions {
            primary: hydra_bp_nav::item_actions::FocusItemPrimaryAction::Handler(
                open_details.clone(),
            ),
            ..Default::default()
        };
        actions.press.y = Some(open_menu);
        let element = FocusItem::new(focus_id.clone())
            .navigation_state(NavigationNodeState::Active)
            .suppress_auto_scroll(own_scroll)
            // the card's fractional size (546.66 x 346.56): the auto-scroll
            // centres on it
            .exact_size(geom.width, geom.height)
            .navigation_overrides(overrides)
            .actions(actions)
            .on_click(open_details)
            .wrap(
                fx::track_hover(div().id(SharedString::from(focus_id)), hover_key)
                    .relative()
                    .child(card),
            )
            .into_any_element();
        BuiltCard {
            element,
            level,
            dominant,
        }
    }
}

/// A classics badge: the rainbow box behind its content.
fn rainbow_badge(bg: Option<std::sync::Arc<gpui::RenderImage>>, w: f32, h: f32) -> gpui::Div {
    div()
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .flex_none()
        .w(px(w))
        .h(px(h))
        .rounded(px(6.))
        .shadow(vec![crate::big_picture::components::css_shadow(
            0.,
            2.,
            4.,
            black(0.25),
        )])
        .children(bg.map(|bg| {
            img(ImageSource::Render(bg))
                .absolute()
                .inset_0()
                .size_full()
                .object_fit(ObjectFit::Fill)
        }))
}

/// The width of a 12px medium label.
fn text_width_12(text: &str, window: &mut Window) -> f32 {
    let mut style = window.text_style();
    style.font_family = theme::FONT.into();
    style.font_size = px(12.).into();
    style.font_weight = FontWeight::MEDIUM;
    let run = style.to_run(text.len());
    let line =
        window
            .text_system()
            .shape_line(SharedString::from(text.to_string()), px(12.), &[run]);
    f32::from(line.width)
}

#[allow(unused)]
fn _unused(_: ElementTransform) {}
