//! Theme backgrounds GPUI's `bg` can't hold: images (animated GIFs and
//! WebPs play), several layers, gradients with any number of stops and
//! CSS's angle math, radial gradients; sized (`cover`, `contain`, lengths),
//! positioned and tiled as CSS does, `fixed` ones against the window.
//!
//! Images load through the media loader (its disk cache) at most
//! [`MAX_IMAGE_WIDTH`] device pixels wide; `data:` URLs decode in place.
//! Gradients are rendered on the CPU at a reduced size and stretched (they
//! are smooth), cached per size bucket.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use gpui::{
    App, Bounds, Corners, IntoElement, Pixels, RenderImage, Rgba, Styled, Window, canvas, point,
    px, size,
};
use hydra_anim::resize::resize;
use hydra_media::images::{self as media, Source};
use hydra_media::original::Original;
use hydra_theme::values::{Background, ColorStop, Image, Layer, Length, Size};
use image::{DynamicImage, RgbaImage, imageops::FilterType};

use super::apply::rgba;
use crate::anim_image::{AnimatedImage, Picture};

/// Wider images are scaled down when decoded (a 4K wallpaper behind a
/// 1440p window).
const MAX_IMAGE_WIDTH: u32 = 2560;
/// Gradients are rendered at most this many pixels on their long side.
const GRADIENT_SIZE: f32 = 384.0;
/// A tiled image draws at most this many tiles.
const MAX_TILES: usize = 400;

enum Loaded {
    Loading,
    Ready(Picture),
    Failed,
}

thread_local! {
    static IMAGES: RefCell<HashMap<String, Loaded>> = RefCell::new(HashMap::new());
    static GRADIENTS: RefCell<HashMap<(String, u32, u32), Arc<RenderImage>>> =
        RefCell::new(HashMap::new());
}

/// Drops the cached images and gradients (another theme, or none).
pub fn forget_images() {
    IMAGES.with(|i| i.borrow_mut().clear());
    GRADIENTS.with(|g| g.borrow_mut().clear());
    MASKS.with(|m| m.borrow_mut().clear());
}

fn resolve_url(url: &str) -> String {
    if url.starts_with("data:") || url.starts_with("http://") || url.starts_with("https://") {
        return url.to_string();
    }
    super::current()
        .and_then(|a| a.base_url.clone())
        .and_then(|base| base.join(url).ok())
        .map(|u| u.to_string())
        .unwrap_or_else(|| url.to_string())
}

fn shrink(img: DynamicImage) -> RgbaImage {
    if img.width() > MAX_IMAGE_WIDTH {
        resize(&img, MAX_IMAGE_WIDTH, u32::MAX, FilterType::CatmullRom).into_rgba8()
    } else {
        img.into_rgba8()
    }
}

/// The picture at `url` once it loaded (the windows redraw then).
fn picture(url: &str) -> Option<Picture> {
    let url = resolve_url(url);
    let state = IMAGES.with(|images| match images.borrow().get(&url) {
        Some(Loaded::Ready(p)) => Some(Some(p.clone())),
        Some(_) => Some(None),
        None => None,
    });
    if let Some(found) = state {
        return found;
    }
    IMAGES.with(|images| images.borrow_mut().insert(url.clone(), Loaded::Loading));
    let key = url.clone();
    crate::app::loader().run(move |http| {
        let original = if let Some(data) = url.strip_prefix("data:") {
            hydra_theme::fetch::decode_data_url(data).map(Original::from)
        } else if url.starts_with("http") {
            media::fetch_original(http, &Source::from(url.clone()))
        } else {
            std::fs::read(&url).ok().map(Original::from)
        };
        let picture = original.and_then(|original| {
            let bytes = original.bytes()?;
            if let Some(img) = svg_raster(&bytes) {
                return Some(Picture::Still(crate::images::render_image(img)));
            }
            match AnimatedImage::open(&original, |frame| shrink(DynamicImage::ImageRgba8(frame))) {
                Some(anim) => Some(Picture::Animated(anim)),
                None => crate::images::render_processed(&original, shrink).map(Picture::Still),
            }
        });
        if picture.is_none() {
            log::warn!("theme: couldn't load the image {}", short(&key));
        }
        crate::ui_thread::invoke(move |cx| {
            IMAGES.with(|images| {
                let mut images = images.borrow_mut();
                // a theme switch dropped this load
                if images.contains_key(&key) {
                    images.insert(
                        key,
                        match picture {
                            Some(p) => Loaded::Ready(p),
                            None => Loaded::Failed,
                        },
                    );
                }
            });
            cx.refresh_windows();
        });
    });
    None
}

/// The longer side an SVG image (a theme's `data:image/svg+xml` icon) is
/// rasterized at: crisp at any size a theme draws one.
const SVG_SIZE: f32 = 256.0;

/// An SVG document as an image, with the GPUI's own renderer (resvg).
fn svg_raster(bytes: &[u8]) -> Option<RgbaImage> {
    // an SVG document: `<svg`, or an XML prolog or comment before it
    let text = std::str::from_utf8(bytes).ok()?.trim_start();
    let svg = text.starts_with("<svg")
        || ((text.starts_with("<?xml") || text.starts_with("<!--")) && text.contains("<svg"));
    if !svg {
        return None;
    }
    let tree = resvg::usvg::Tree::from_data(bytes, &resvg::usvg::Options::default()).ok()?;
    let size = tree.size();
    let k = SVG_SIZE / size.width().max(size.height()).max(1.0);
    let (w, h) = (
        (size.width() * k).ceil().max(1.0) as u32,
        (size.height() * k).ceil().max(1.0) as u32,
    );
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(k, k),
        &mut pixmap.as_mut(),
    );
    let mut img = RgbaImage::new(w, h);
    for (dst, src) in img.pixels_mut().zip(pixmap.pixels()) {
        let c = src.demultiply();
        *dst = image::Rgba([c.red(), c.green(), c.blue(), c.alpha()]);
    }
    Some(img)
}

/// Tinted `mask-image` icons by (url, color); None when one can't be
/// drawn (not an SVG data URL).
type Masks = HashMap<(String, [u8; 4]), Option<Arc<RenderImage>>>;

/// A 0..1 color channel's top value as a byte.
const CHANNEL_MAX: f32 = 255.0;

thread_local! {
    static MASKS: RefCell<Masks> = RefCell::new(HashMap::new());
}

/// A `mask-image` SVG (a `data:` URL) as a silhouette in `color`: its
/// alpha with the color's channels.
fn mask_image(url: &str, color: hydra_theme::values::Color) -> Option<Arc<RenderImage>> {
    let key_color = [
        (color.r * CHANNEL_MAX) as u8,
        (color.g * CHANNEL_MAX) as u8,
        (color.b * CHANNEL_MAX) as u8,
        (color.a * CHANNEL_MAX) as u8,
    ];
    let key = (url.to_string(), key_color);
    if let Some(found) = MASKS.with(|m| m.borrow().get(&key).cloned()) {
        return found;
    }
    let image = url
        .strip_prefix("data:")
        .and_then(hydra_theme::fetch::decode_data_url)
        .and_then(|bytes| svg_raster(&bytes))
        .map(|mut img| {
            for p in img.pixels_mut() {
                let a = (p.0[3] as f32 * color.a) as u8;
                *p = image::Rgba([key_color[0], key_color[1], key_color[2], a]);
            }
            crate::images::render_image(img)
        });
    MASKS.with(|m| m.borrow_mut().insert(key, image.clone()));
    image
}

/// An element over its parent (absolute, inset 0) drawing the `mask-image`
/// at `url` in `color`, contained and centered (Chromium's default mask
/// is `auto` size at 0 0; icons fill their box).
pub fn mask_layer(url: String, color: hydra_theme::values::Color) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let Some(img) = mask_image(&url, color) else {
                return;
            };
            let s = img.size(0);
            let (iw, ih) = (s.width.0 as f32, s.height.0 as f32);
            let (bw, bh) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            if iw <= 0. || ih <= 0. || bw <= 0. || bh <= 0. {
                return;
            }
            let k = (bw / iw).min(bh / ih);
            let (w, h) = (iw * k, ih * k);
            let at = Bounds::new(
                point(
                    bounds.origin.x + px((bw - w) / 2.),
                    bounds.origin.y + px((bh - h) / 2.),
                ),
                size(px(w), px(h)),
            );
            let _ = window.paint_image(bounds, at, Default::default(), 0.0, img, 0, false);
        },
    )
    .absolute()
    .inset_0()
}

fn short(url: &str) -> &str {
    match url.char_indices().nth(96) {
        Some((i, _)) => &url[..i],
        None => url,
    }
}

/// An element over its parent (absolute, inset 0) painting `bg`'s layers.
pub fn layer(bg: Background, radii: Corners<Pixels>) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| paint_layers(&bg, bounds, radii, window, cx),
    )
    .absolute()
    .inset_0()
}

/// A background layer that follows its element's hover: the `:hover`
/// background while the pointer is over it (a gradient or image there, or
/// none: `background: none` takes the normal layer off), else the normal
/// one. The element repaints on hover through its own hover style.
pub fn hover_layer(
    normal: Option<Background>,
    hover: Option<Background>,
    radii: Corners<Pixels>,
) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| {
            let bg = if bounds.contains(&window.mouse_position()) {
                &hover
            } else {
                &normal
            };
            if let Some(bg) = bg {
                paint_layers(bg, bounds, radii, window, cx);
            }
        },
    )
    .absolute()
    .inset_0()
}

/// `bg` with its color (a root layer, which has no element of its own).
pub fn paint_with_color(
    bg: &Background,
    bounds: Bounds<Pixels>,
    radii: Corners<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    if let Some(c) = bg.color.filter(|c| c.a > 0.0) {
        window.paint_quad(
            gpui::PaintQuad::new(bounds)
                .background(rgba(c))
                .corner_radii(radii),
        );
    }
    paint_layers(bg, bounds, radii, window, cx);
}

/// The image layers, the last listed at the bottom.
pub fn paint_layers(
    bg: &Background,
    bounds: Bounds<Pixels>,
    radii: Corners<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    for layer in bg.layers.iter().rev() {
        paint_layer(layer, bounds, radii, window, cx);
    }
}

fn paint_layer(
    layer: &Layer,
    bounds: Bounds<Pixels>,
    radii: Corners<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    // the positioning area: the box, or the window for `fixed`
    let area = if layer.fixed {
        Bounds {
            origin: point(px(0.), px(0.)),
            size: window.viewport_size(),
        }
    } else {
        bounds
    };
    let (aw, ah) = (f32::from(area.size.width), f32::from(area.size.height));
    if aw <= 0.0 || ah <= 0.0 {
        return;
    }
    match &layer.image {
        Image::Url(url) => {
            let Some(pic) = picture(url) else { return };
            let scale = window.scale_factor();
            let natural = pic.size();
            let (iw, ih) = (
                natural.width.0 as f32 / scale,
                natural.height.0 as f32 / scale,
            );
            if iw <= 0.0 || ih <= 0.0 {
                return;
            }
            let (dw, dh) = image_size(layer.size, iw, ih, aw, ah);
            let x = offset(layer.position.0, aw, dw);
            let y = offset(layer.position.1, ah, dh);
            let frame = pic.frame_in(bounds, window, cx);
            let origin = area.origin;
            let tile = |tx: f32, ty: f32| Bounds {
                origin: point(origin.x + px(tx), origin.y + px(ty)),
                size: size(px(dw), px(dh)),
            };
            if layer.repeat && (dw < aw || dh < ah) && dw >= 4.0 && dh >= 4.0 {
                let start_x = x - (x / dw).ceil() * dw;
                let start_y = y - (y / dh).ceil() * dh;
                let mut count = 0;
                let mut ty = start_y;
                while ty < ah && count < MAX_TILES {
                    let mut tx = start_x;
                    while tx < aw && count < MAX_TILES {
                        let _ = window.paint_image(
                            bounds,
                            tile(tx, ty),
                            radii,
                            0.0,
                            frame.clone(),
                            0,
                            false,
                        );
                        count += 1;
                        tx += dw;
                    }
                    ty += dh;
                }
            } else {
                let _ = window.paint_image(bounds, tile(x, y), radii, 0.0, frame, 0, false);
            }
        }
        // a gradient has no size of its own: `background-size` against the
        // area (auto: the area), placed and repeated as an image is
        Image::Linear(_) | Image::Radial(_) => {
            let (dw, dh) = image_size(layer.size, aw, ah, aw, ah);
            if dw <= 0.0 || dh <= 0.0 {
                return;
            }
            let image = match &layer.image {
                Image::Linear(g) => gradient(&format!("l{:?}", g), dw, dh, |w, h| {
                    let stops = stops(&g.stops);
                    crate::gradients::render_linear(w, h, &[(g.angle_deg, stops)], 1.0)
                }),
                Image::Radial(g) => gradient(&format!("r{:?}", g), dw, dh, |w, h| {
                    render_radial(w, h, g.center, g.circle, &stops(&g.stops))
                }),
                Image::Url(_) => return,
            };
            let x = offset(layer.position.0, aw, dw);
            let y = offset(layer.position.1, ah, dh);
            let origin = area.origin;
            let tile = |tx: f32, ty: f32| Bounds {
                origin: point(origin.x + px(tx), origin.y + px(ty)),
                size: size(px(dw), px(dh)),
            };
            if layer.repeat && (dw < aw || dh < ah) && dw >= 4.0 && dh >= 4.0 {
                let start_x = x - (x / dw).ceil() * dw;
                let start_y = y - (y / dh).ceil() * dh;
                let mut count = 0;
                let mut ty = start_y;
                while ty < ah && count < MAX_TILES {
                    let mut tx = start_x;
                    while tx < aw && count < MAX_TILES {
                        let _ = window.paint_image(
                            bounds,
                            tile(tx, ty),
                            radii,
                            0.0,
                            image.clone(),
                            0,
                            false,
                        );
                        count += 1;
                        tx += dw;
                    }
                    ty += dh;
                }
            } else {
                // clipped to the box (a 200%-wide gradient panned by its
                // position shows the part inside)
                let _ = window.paint_image(bounds, tile(x, y), radii, 0.0, image, 0, false);
            }
        }
    }
}

fn stops(stops: &[ColorStop]) -> Vec<(Rgba, f32)> {
    stops.iter().map(|s| (rgba(s.color), s.position)).collect()
}

/// A gradient texture for an `aw`Ã—`ah` box, rendered at a reduced size
/// with the box's aspect (so the angle stays CSS's), cached per bucket.
fn gradient(
    key: &str,
    aw: f32,
    ah: f32,
    render: impl FnOnce(u32, u32) -> RgbaImage,
) -> Arc<RenderImage> {
    let k = (GRADIENT_SIZE / aw.max(ah)).min(1.0);
    // 16px buckets, so a resize doesn't render every frame
    let bucket = |v: f32| (((v * k) / 16.0).round().max(1.0) * 16.0) as u32;
    let (w, h) = (bucket(aw), bucket(ah));
    let cache_key = (key.to_string(), w, h);
    if let Some(found) = GRADIENTS.with(|g| g.borrow().get(&cache_key).cloned()) {
        return found;
    }
    let image = crate::images::render_image(render(w, h));
    GRADIENTS.with(|g| g.borrow_mut().insert(cache_key, image.clone()));
    image
}

/// `radial-gradient` to the farthest corner, centered at `center` (fractions).
fn render_radial(
    w: u32,
    h: u32,
    center: (f32, f32),
    circle: bool,
    stops: &[(Rgba, f32)],
) -> RgbaImage {
    let mut img = RgbaImage::new(w.max(1), h.max(1));
    let (fw, fh) = (w as f32, h as f32);
    let (cx0, cy0) = (fw * center.0, fh * center.1);
    let far_x = cx0.max(fw - cx0);
    let far_y = cy0.max(fh - cy0);
    let (rx, ry) = if circle {
        let r = (far_x * far_x + far_y * far_y).sqrt();
        (r, r)
    } else {
        // an ellipse through the farthest corner with the box's proportions
        (
            far_x * std::f32::consts::SQRT_2,
            far_y * std::f32::consts::SQRT_2,
        )
    };
    for (x, y, out) in img.enumerate_pixels_mut() {
        let dx = (x as f32 + 0.5 - cx0) / rx.max(0.5);
        let dy = (y as f32 + 0.5 - cy0) / ry.max(0.5);
        let t = (dx * dx + dy * dy).sqrt();
        *out = crate::gradients::to_straight(crate::gradients::sample(stops, t));
    }
    img
}

/// `background-size` against the positioning area.
fn image_size(size: Size, iw: f32, ih: f32, aw: f32, ah: f32) -> (f32, f32) {
    match size {
        Size::Cover => {
            let k = (aw / iw).max(ah / ih);
            (iw * k, ih * k)
        }
        Size::Contain => {
            let k = (aw / iw).min(ah / ih);
            (iw * k, ih * k)
        }
        Size::Auto => (iw, ih),
        Size::Explicit(w, h) => {
            let w = w.map(|l| l.resolve(aw));
            let h = h.map(|l| l.resolve(ah));
            match (w, h) {
                (Some(w), Some(h)) => (w, h),
                (Some(w), None) => (w, ih * w / iw),
                (None, Some(h)) => (iw * h / ih, h),
                (None, None) => (iw, ih),
            }
        }
    }
}

/// `background-position` on one axis: a percentage aligns that point of the
/// image with that point of the area.
fn offset(pos: Length, area: f32, image: f32) -> f32 {
    match pos {
        Length::Percent(p) => (area - image) * p / 100.0,
        Length::Px(v) => v,
    }
}
