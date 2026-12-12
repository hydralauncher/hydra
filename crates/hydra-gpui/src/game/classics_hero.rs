//! The classics hero: the cover blurred into the backdrop under a 0.48
//! shade, the box art with its layered shadows, the title, the platform chip
//! with the emulator's icon, and the rainbow bookmark in the top-right
//! corner, its five bands sliding in one after another.
//!
//! The bands play tv-effect.mp4 as they slide in and after (bookmark_video.rs).

use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, Bounds, BoxShadow, Corners, FontWeight, IntoElement, ParentElement, PathBuilder,
    Pixels, RenderImage, SharedString, Styled, Window, div, img, point, prelude::*, px,
};

use super::classics_data::Classics;
use super::{GamePage, Recipe};
use crate::theme::{self, black, hex, white};

/// What the classics hero shows besides its images.
pub struct ClassicsHero {
    pub title: String,
    pub label: Option<SharedString>,
    pub emulator: Option<Arc<RenderImage>>,
    pub cover: Option<String>,
}

pub const CLASSICS_HERO_HEIGHT: f32 = 400.0;
pub(super) const CLASSICS_SHADE: f32 = 0.48;

/// The blurred cover's placement: 1.1x the hero width, 20px above it.
pub(super) fn backdrop_bounds(bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    let w = f32::from(bounds.size.width);
    Bounds {
        origin: point(bounds.origin.x - px(w * 0.05), bounds.origin.y - px(20.)),
        size: gpui::size(px(w * 1.1), px(CLASSICS_HERO_HEIGHT + 40.)),
    }
}

/// One bookmark band: its centre from the hero's top-right corner, width,
/// colour and the end it grows from.
pub(super) struct Band {
    pub(super) dx: f32,
    pub(super) cy: f32,
    pub(super) width: f32,
    pub(super) color: u32,
    pub(super) rtl: bool,
}

pub(super) const BANDS: [Band; 5] = [
    Band {
        dx: 32.9205,
        cy: 56.3105,
        width: 382.0,
        color: 0xf8c802,
        rtl: true,
    },
    Band {
        dx: 44.1505,
        cy: 71.1505,
        width: 382.0,
        color: 0xfc5812,
        rtl: false,
    },
    Band {
        dx: 58.9205,
        cy: 82.3105,
        width: 382.0,
        color: 0xfb0026,
        rtl: true,
    },
    Band {
        dx: 71.9205,
        cy: 95.3105,
        width: 382.0,
        color: 0xc80078,
        rtl: false,
    },
    Band {
        dx: 84.9205,
        cy: 108.3105,
        width: 500.0,
        color: 0x7300a4,
        rtl: true,
    },
];
pub(super) const BAND_HEIGHT: f32 = 14.405;

/// cubic-bezier(0.33, 1, 0.68, 1)
fn ease_out_cubic(t: f32) -> f32 {
    theme::cubic_bezier(0.33, 1.0, 0.68, 1.0, t)
}

/// The quad of a band's slice from `from` to `to` (in its own length, 0 at
/// its left end) and `top`..`bottom` (across it), turned 45deg about its centre.
fn band_quad(
    origin: gpui::Point<Pixels>,
    cx: f32,
    cy: f32,
    width: f32,
    (from, to): (f32, f32),
    (top, bottom): (f32, f32),
) -> PathBuilder {
    let (s, c) = std::f32::consts::FRAC_PI_4.sin_cos();
    let at = |x: f32, y: f32| {
        // local coordinates centred on the band
        let (lx, ly) = (x - width / 2.0, y - BAND_HEIGHT / 2.0);
        point(
            origin.x + px(cx + lx * c - ly * s),
            origin.y + px(cy + lx * s + ly * c),
        )
    };
    let mut path = PathBuilder::fill();
    path.move_to(at(from, top));
    path.line_to(at(to, top));
    path.line_to(at(to, bottom));
    path.line_to(at(from, bottom));
    path.close();
    path
}

/// The bookmark: the five shadows, then the bands sliding in (320ms
/// each, 120ms apart).
pub fn paint_bookmark(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    started: Instant,
    video: Option<Arc<RenderImage>>,
) {
    let w = f32::from(bounds.size.width);
    let origin = bounds.origin;
    let elapsed = started.elapsed().as_secs_f32() * 1000.0;
    // the shadows sit under every band, whole from the start
    for band in &BANDS {
        let cx = w - band.dx;
        if let Ok(path) = band_quad(
            origin,
            cx,
            band.cy,
            band.width,
            (0.0, band.width),
            (0.0, BAND_HEIGHT),
        )
        .build()
        {
            window.paint_path(path, black(0.55));
        }
    }
    let image = Bounds::new(
        point(origin.x + px(w - super::bookmark_video::BOX_W), origin.y),
        gpui::size(
            px(super::bookmark_video::BOX_W),
            px(super::bookmark_video::BOX_H),
        ),
    );
    // every band in: the clip's composited frame (the bands with the
    // overlay) takes the flat colours' place
    if elapsed >= 120.0 * (BANDS.len() - 1) as f32 + 320.0
        && let Some(frame) = &video
    {
        let _ = window.paint_image(
            image,
            image,
            Corners::default(),
            0.0,
            frame.clone(),
            0,
            false,
        );
        return;
    }
    for (i, band) in BANDS.iter().enumerate() {
        let t = ((elapsed - 120.0 * i as f32) / 320.0).clamp(0.0, 1.0);
        let reveal = ease_out_cubic(t);
        if reveal <= 0.0 {
            continue;
        }
        let span = if band.rtl {
            ((1.0 - reveal) * band.width, band.width)
        } else {
            (0.0, reveal * band.width)
        };
        // the flat band: alone until the clip's first frame, then under the
        // frame's columns while the band slides (it fills the sliding end
        // they leave out)
        if video.is_none() || reveal < 1.0 {
            let cx = w - band.dx;
            if let Ok(path) =
                band_quad(origin, cx, band.cy, band.width, span, (0.0, BAND_HEIGHT)).build()
            {
                window.paint_path(path, hex(band.color));
            }
            // the 1.5px light edge along the band's bottom
            if let Ok(path) = band_quad(
                origin,
                cx,
                band.cy,
                band.width,
                span,
                (BAND_HEIGHT - 1.5, BAND_HEIGHT),
            )
            .build()
            {
                window.paint_path(path, white(0.12));
            }
        }
        // the video plays in the band while it slides in too (clipped to
        // the band)
        if let Some(frame) = &video {
            paint_band_frame(window, frame, image, band, span);
        }
    }
}

/// The revealed slice `from..to` of one band, cut from the clip's
/// composited frame (`frame`, drawn over `image`): GPUI clips to rectangles,
/// so the band goes in columns about 4px wide. Each column reaches past the
/// band's long edges (the frame is clear there, and the next band is 4px
/// away across) but stays inside the slice at its sliding end, where the
/// flat band under it shows.
fn paint_band_frame(
    window: &mut Window,
    frame: &Arc<RenderImage>,
    image: Bounds<Pixels>,
    band: &Band,
    (from, to): (f32, f32),
) {
    let scale = window.scale_factor();
    let (box_w, box_h) = (f32::from(image.size.width), f32::from(image.size.height));
    let sqrt2 = std::f32::consts::SQRT_2;
    let edge = BAND_HEIGHT / sqrt2;
    // the band's centre in the frame
    let (cx, cy) = (box_w - band.dx, band.cy);
    let half = band.width / 2.0;
    // device-pixel columns, so each one samples whole texels
    let texels = (box_w * scale).ceil() as i32;
    let step = ((4.0 * scale).round() as i32).max(1);
    let mut k = 0;
    while k < texels {
        let k1 = (k + step).min(texels);
        let (x0, x1) = (k as f32 / scale, k1 as f32 / scale);
        let (dx0, dx1) = (x0 - cx, x1 - cx);
        // y = cy + dx ± H/√2 along the long edges (taken wide), and
        // cy + √2·(u − W/2) − dx at a slice end u (taken narrow)
        let top = (cy + dx0 - edge).max(cy + sqrt2 * (from - half) - dx0);
        let bottom = (cy + dx1 + edge).min(cy + sqrt2 * (to - half) - dx1);
        let (t0, t1) = (
            (top.max(0.0) * scale).floor(),
            (bottom.min(box_h) * scale).ceil(),
        );
        if t1 > t0 {
            let column = Bounds::new(
                point(image.origin.x + px(x0), image.origin.y + px(t0 / scale)),
                gpui::size(px(x1 - x0), px((t1 - t0) / scale)),
            );
            let _ = window.paint_image(
                column,
                image,
                Corners::default(),
                0.0,
                frame.clone(),
                0,
                false,
            );
        }
        k = k1;
    }
}

impl GamePage {
    /// The hero's height: 400px for the classics hero.
    pub(super) fn hero_height(&self) -> f32 {
        if (self.classics.is_some() || self.route.shop == "launchbox")
            && !self.classics_hero_layout()
        {
            CLASSICS_HERO_HEIGHT
        } else {
            super::HERO_HEIGHT
        }
    }

    /// The classics data arrived: the label, the emulator icon and the
    /// cover in its two forms.
    pub(super) fn set_classics(&mut self, classics: Classics, scale: f32) {
        let (label, emulator) =
            crate::data::classics_badge("launchbox", classics.platform.as_deref());
        let emulator = (emulator > 0)
            .then(|| crate::assets::EMULATORS.get(emulator as usize - 1))
            .flatten()
            .and_then(|bytes| crate::images::embedded_png(bytes, (16.0 * scale).ceil() as u32));
        if let Some(cover) = &classics.cover {
            self.images.request(
                "classics-cover",
                cover,
                Recipe::MaxWidth((400.0 * scale).ceil() as u32),
            );
            // blur(24px) scale(1.1) over the 1.1W x 440px box, drawn at 1/8
            let page = self
                .viewport
                .get()
                .map(|b| f32::from(b.size.width))
                .unwrap_or(1200.0);
            let box_w = ((page * 1.1) / 8.0).round().max(1.0) as u32;
            let unit = page * 1.1 / box_w as f32;
            let box_h = (440.0 / unit).round().max(1.0) as u32;
            self.images.request(
                "classics-backdrop",
                cover,
                Recipe::CoverBlur {
                    w: box_w,
                    h: box_h,
                    sigma: 24.0 * 1.1 / unit,
                },
            );
        }
        self.classics = Some(ClassicsHero {
            title: classics.title,
            label: label
                .map(SharedString::from)
                .or(classics.platform.map(SharedString::from)),
            emulator,
            cover: classics.cover,
        });
    }

    /// The backdrop: the blurred cover over 1.1 x the hero (20px above it),
    /// shaded at 0.48.
    pub(super) fn paint_classics_art(
        window: &mut Window,
        bounds: Bounds<Pixels>,
        radii: Corners<Pixels>,
        backdrop: Option<Arc<RenderImage>>,
    ) {
        if let Some(image) = backdrop {
            let rect = backdrop_bounds(bounds);
            let _ = window.paint_image(bounds, rect, radii, 0.0, image, 0, false);
        }
        window.paint_quad(
            gpui::PaintQuad::new(bounds)
                .background(black(CLASSICS_SHADE))
                .corner_radii(radii),
        );
    }

    /// The chips: the platform and the emulator icon (only with a platform
    /// label).
    pub(super) fn classics_chips(&self) -> Option<AnyElement> {
        let classics = self.classics.as_ref()?;
        let label = classics.label.clone()?;
        let chip = |child: AnyElement| {
            div()
                .h(px(24.))
                .rounded(px(4.))
                .border_1()
                .border_color(white(0.12))
                .bg(black(0.24))
                .flex()
                .items_center()
                .justify_center()
                .child(child)
        };
        Some(
            div()
                .flex()
                .gap(px(4.))
                .child(chip(
                    div()
                        .px(px(8.))
                        .text_size(px(theme::TINY_SIZE))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(0xffffff))
                        .child(label)
                        .into_any_element(),
                ))
                .children(
                    classics
                        .emulator
                        .clone()
                        .map(|icon| chip(img(icon).size(px(16.)).into_any_element()).w(px(24.))),
                )
                .into_any_element(),
        )
    }

    /// classicsUseHeroLayout: a classic in the regular hero (the preference
    /// read when drawn).
    pub(super) fn classics_hero_layout(&self) -> bool {
        self.route.shop == "launchbox"
            && crate::services::prefs::flag(&crate::services::prefs::get(), "classicsUseHeroLayout")
    }

    /// The content: the cover (200x240, contain) and the title with the
    /// platform chips, 40px apart.
    pub(super) fn classics_content(&self) -> Option<AnyElement> {
        let classics = self.classics.as_ref()?;
        let cover = self.images.get("classics-cover");
        let cover_box = cover.map(|c| {
            // object-fit: contain in 200x240
            let a = c.aspect();
            let (w, h) = if a > 200.0 / 240.0 {
                (200.0, 200.0 / a)
            } else {
                (240.0 * a, 240.0)
            };
            div()
                .w(px(w))
                .h(px(h))
                .rounded(px(4.))
                .shadow(vec![
                    BoxShadow::new(px(0.), px(20.), black(0.01)).blur_radius(px(8.)),
                    BoxShadow::new(px(0.), px(11.), black(0.05)).blur_radius(px(7.)),
                    BoxShadow::new(px(0.), px(5.), black(0.09)).blur_radius(px(5.)),
                    BoxShadow::new(px(0.), px(1.), black(0.1)).blur_radius(px(3.)),
                ])
                .relative()
                .child(img(c.image.clone()).size_full().rounded(px(4.)))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(px(4.))
                        .border_1()
                        .border_color(white(0.12)),
                )
        });
        Some(
            div()
                .absolute()
                .left(px(16.))
                .top_0()
                .right(px(200.))
                .h(px(CLASSICS_HERO_HEIGHT - 80.))
                .flex()
                .items_center()
                .gap(px(40.))
                .child(
                    div()
                        .w(px(200.))
                        .h(px(240.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .children(cover_box),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(16.))
                        .child(
                            // the title: 700 36px/44px, two lines at most
                            div()
                                .text_size(px(36.))
                                .line_height(px(44.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(hex(theme::MUTED))
                                .line_clamp(2)
                                .child(classics.title.clone()),
                        )
                        .children(self.classics_chips()),
                )
                .into_any_element(),
        )
    }
}
