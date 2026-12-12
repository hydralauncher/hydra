//! The running classic's disc in the sidebar profile: a 32px round disc,
//! the silver `conic-gradient(from 20deg, …)` with its 1px inset rim and
//! `0 2px 5px` shadow, the game's icon over it (object-fit: cover), the
//! overlay's rings, glints and hub on top, the whole disc turning once
//! every 8s (linear, infinite; still with reduced motion).
//!
//! The gradient and the overlay are drawn once per device size into
//! textures (GPUI has no conic gradients; the overlay is the same SVG
//! through resvg).

use std::cell::RefCell;
use std::sync::Arc;

use gpui::{
    AnyElement, BoxShadow, ElementTransform, IntoElement, ParentElement, RenderImage, Rgba, Styled,
    Window, div, img, px,
};

use crate::gradients::render_conic;
use crate::images::render_image;
use crate::theme::{black, hex};

pub const SIZE: f32 = 32.0;

/// One turn every 8s, linear, without end.
const TURN_MS: i64 = 8000;

/// The disc's rings, glints and hub (viewBox 36).
const OVERLAY_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 36 36">
<circle cx="18" cy="18" r="17.4" fill="none" stroke="rgb(255,255,255)" stroke-opacity="0.58" stroke-width="0.8"/>
<circle cx="18" cy="18" r="12.8" fill="none" stroke="rgb(255,255,255)" stroke-opacity="0.14" stroke-width="0.55"/>
<circle cx="18" cy="18" r="9.8" fill="none" stroke="rgb(255,255,255)" stroke-opacity="0.1" stroke-width="0.45"/>
<path d="M18 1a17 17 0 0 1 12.5 5.5l-8 7.4A6 6 0 0 0 18 12Z" fill="rgb(255,255,255)" fill-opacity="0.15"/>
<path d="M18 35a17 17 0 0 1-12.5-5.5l8-7.4A6 6 0 0 0 18 24Z" fill="rgb(255,255,255)" fill-opacity="0.08"/>
<circle cx="18" cy="18" r="3.2" fill="rgb(8,9,12)" fill-opacity="0.58" stroke="rgb(255,255,255)" stroke-opacity="0.48" stroke-width="0.65"/>
<circle cx="18" cy="18" r="1.35" fill="rgb(8,9,12)" fill-opacity="0.92" stroke="rgb(255,255,255)" stroke-opacity="0.34" stroke-width="0.4"/>
</svg>"#;

thread_local! {
    /// (device px, the disc's background, the overlay)
    static TEXTURES: RefCell<Option<(u32, Arc<RenderImage>, Option<Arc<RenderImage>>)>> =
        const { RefCell::new(None) };
}

/// `conic-gradient(from 20deg, #676a73, #c6cad2, #6c7079, #e1e4e9, #676a73)`
/// as stops from 0deg (the `from` angle folded into them).
fn conic_stops() -> Vec<(Rgba, f32)> {
    // 340deg of the gradient: 70/90 of the way from #e1e4e9 to #676a73
    let mix = crate::theme::mix(hex(0xe1e4e9), hex(0x676a73), 70.0 / 90.0);
    vec![
        (mix, 0.0),
        (hex(0x676a73), 20.0),
        (hex(0xc6cad2), 110.0),
        (hex(0x6c7079), 200.0),
        (hex(0xe1e4e9), 290.0),
        (mix, 360.0),
    ]
}

/// The gradient cut to the circle, with `inset 0 0 0 1px rgba(255,255,255,.12)`.
fn background(size: u32, scale: f32) -> Arc<RenderImage> {
    let mut image = render_conic(size, size, &conic_stops());
    let r = size as f32 / 2.0;
    for (x, y, p) in image.enumerate_pixels_mut() {
        let (dx, dy) = (x as f32 + 0.5 - r, y as f32 + 0.5 - r);
        let dist = (dx * dx + dy * dy).sqrt();
        let coverage = (r - dist + 0.5).clamp(0.0, 1.0);
        let rim = (dist - (r - scale) + 0.5).clamp(0.0, 1.0) * 0.12;
        for c in 0..3 {
            let v = p.0[c] as f32;
            p.0[c] = (v + (255.0 - v) * rim).round() as u8;
        }
        p.0[3] = (p.0[3] as f32 * coverage).round() as u8;
    }
    render_image(image)
}

fn overlay(size: u32) -> Option<Arc<RenderImage>> {
    let tree = resvg::usvg::Tree::from_str(OVERLAY_SVG, &resvg::usvg::Options::default()).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(size, size)?;
    let k = size as f32 / 36.0;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(k, k),
        &mut pixmap.as_mut(),
    );
    let mut image = image::RgbaImage::new(size, size);
    for (x, y, p) in image.enumerate_pixels_mut() {
        if let Some(c) = pixmap.pixel(x, y) {
            let c = c.demultiply();
            p.0 = [c.red(), c.green(), c.blue(), c.alpha()];
        }
    }
    Some(render_image(image))
}

fn textures(scale: f32) -> (Arc<RenderImage>, Option<Arc<RenderImage>>) {
    let size = (SIZE * scale).round().max(1.0) as u32;
    TEXTURES.with(|t| {
        let mut t = t.borrow_mut();
        if let Some((s, bg, ov)) = t.as_ref()
            && *s == size
        {
            return (bg.clone(), ov.clone());
        }
        let made = (background(size, scale), overlay(size));
        *t = Some((size, made.0.clone(), made.1.clone()));
        made
    })
}

/// The disc with `artwork` (the game's icon, already square) when it loaded.
pub fn disc(artwork: Option<Arc<RenderImage>>, window: &mut Window) -> AnyElement {
    let (bg, overlay) = textures(window.scale_factor());
    let turning = !crate::components::gamification::reduced_motion();
    let angle = if turning {
        window.request_animation_frame();
        crate::shell::animating();
        (crate::app::now_ms() % TURN_MS) as f32 / TURN_MS as f32 * 360.0
    } else {
        0.0
    };
    let layer = |image: Arc<RenderImage>| {
        img(image)
            .absolute()
            .inset_0()
            .size(px(SIZE))
            .rounded_full()
    };
    div()
        .relative()
        .size(px(SIZE))
        .flex_none()
        .rounded_full()
        .shadow(vec![
            BoxShadow::new(px(0.), px(2.), black(0.45)).blur_radius(px(5.)),
        ])
        .transform(ElementTransform::rotate_degrees(angle))
        .child(layer(bg))
        .children(artwork.map(layer))
        .children(overlay.map(layer))
        .into_any_element()
}
