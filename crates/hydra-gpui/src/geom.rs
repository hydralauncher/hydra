//! CSS box geometry the views share: object-fit, transform: scale().

use gpui::{Bounds, Corners, DevicePixels, Pixels, RenderImage, Size, point, px, size};

pub fn radii(r: f32) -> Corners<Pixels> {
    Corners::all(px(r))
}

/// `object-position: center` on either axis, as a fraction of the overflow.
pub const POSITION_CENTER: f32 = 0.5;

/// object-fit: cover of an image with aspect `a` (w/h) into `b`.
pub fn cover_fit(b: Bounds<Pixels>, a: f32) -> Bounds<Pixels> {
    cover_fit_at(b, a, POSITION_CENTER, POSITION_CENTER)
}

/// object-fit: cover with `object-position: {x} {y}` as fractions
/// (`center 45%` is 0.5, 0.45): where the overflow is cut.
pub fn cover_fit_at(b: Bounds<Pixels>, a: f32, x: f32, y: f32) -> Bounds<Pixels> {
    let (bw, bh) = (f32::from(b.size.width), f32::from(b.size.height));
    let (w, h) = if a > bw / bh {
        (bh * a, bh)
    } else {
        (bw, bw / a)
    };
    Bounds {
        origin: point(b.origin.x + px((bw - w) * x), b.origin.y + px((bh - h) * y)),
        size: size(px(w), px(h)),
    }
}

/// object-fit: contain into `b`.
pub fn contain_fit(b: Bounds<Pixels>, a: f32) -> Bounds<Pixels> {
    let (bw, bh) = (f32::from(b.size.width), f32::from(b.size.height));
    let (w, h) = if a > bw / bh {
        (bw, bw / a)
    } else {
        (bh * a, bh)
    };
    Bounds {
        origin: point(
            b.origin.x + px((bw - w) / 2.0),
            b.origin.y + px((bh - h) / 2.0),
        ),
        size: size(px(w), px(h)),
    }
}

/// `transform: scale(k)` around the center.
pub fn scaled(b: Bounds<Pixels>, k: f32) -> Bounds<Pixels> {
    let (w, h) = (f32::from(b.size.width) * k, f32::from(b.size.height) * k);
    let c = b.center();
    Bounds {
        origin: point(c.x - px(w / 2.0), c.y - px(h / 2.0)),
        size: size(px(w), px(h)),
    }
}

pub fn image_aspect(image: &RenderImage) -> f32 {
    aspect(image.size(0))
}

pub fn aspect(s: Size<DevicePixels>) -> f32 {
    s.width.0.max(1) as f32 / s.height.0.max(1) as f32
}
