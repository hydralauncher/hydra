//! A picture over a `Backdrop`, 60% of the backdrop's content width (at
//! most 1000px), its own aspect ratio.
//!
//! The backdrop fades its background from transparent to black 0.7 over
//! 200ms ease-in-out; the lightbox is not portaled (the caller places the
//! box the backdrop's `position: absolute` resolves to) and unmounts at
//! once.

use std::time::Instant;

use gpui::{
    AnyElement, ImageSource, IntoElement, ObjectFit, ParentElement, Styled, StyledImage, Window,
    img, px,
};

use super::backdrop::backdrop;
use crate::big_picture::motion::{Tween, ease_in_out};
use crate::big_picture::pages::library::art::{self, Made};
use crate::big_picture::theme;

/// The backdrop's enter fade (kept by the opener while it is mounted).
pub struct LightboxMotion(Tween);

impl Default for LightboxMotion {
    fn default() -> Self {
        let mut tween = Tween::new(0., 200., ease_in_out);
        tween.set(1., Instant::now());
        LightboxMotion(tween)
    }
}

/// The lightbox for `src` in a backdrop of `width` CSS px (on whole pixels,
/// as tall as the window).
pub fn image_lightbox(
    src: &str,
    width: f32,
    motion: &LightboxMotion,
    window: &mut Window,
) -> AnyElement {
    let now = Instant::now();
    if motion.0.running(now) {
        window.request_animation_frame();
    }
    let scale = window.scale_factor();
    let backdrop_size = (
        f64::from(width * scale),
        f64::from(f32::from(window.viewport_size().height) * scale),
        f64::from(theme::spacing(3.) * scale),
    );
    let source = src.to_string();
    let picture = art::picture(
        &format!(
            "bp-lightbox:{:.2}x{:.2}:{src}",
            backdrop_size.0, backdrop_size.1
        ),
        src,
        move |image| {
            let natural = (image.width().max(1), image.height().max(1));
            if let Ok(mut sizes) = NATURAL.lock() {
                sizes.insert(source.clone(), natural);
            }
            Made::from(fill_rect(
                &image,
                snapped_rect(picture_box(natural, backdrop_size)),
            ))
        },
    );
    let natural = NATURAL
        .lock()
        .ok()
        .and_then(|sizes| sizes.get(src).copied());
    backdrop(motion.0.value(now), None)
        .children(
            picture
                .ready()
                .zip(natural)
                .map(|((image, (pw, ph)), natural)| {
                    let [x, y, _, _] = snapped_rect(picture_box(natural, backdrop_size));
                    img(ImageSource::Render(image))
                        .absolute()
                        .left(px(x as f32 / scale))
                        .top(px(y as f32 / scale))
                        .w(px(pw as f32 / scale))
                        .h(px(ph as f32 / scale))
                        .object_fit(ObjectFit::Fill)
                }),
        )
        .into_any_element()
}

/// The pictures' natural sizes, noted by the loader job.
static NATURAL: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashMap<String, (u32, u32)>>,
> = std::sync::LazyLock::new(Default::default);

/// The picture's box (device px, in whole 1/64ths) inside a backdrop
/// `(width, height, padding)` device px on whole pixels: `width: 60%` of the
/// content box (truncated to a 1/64th), `max-width: 1000px`, the height
/// from the natural aspect ratio (truncated), centred (the free space
/// halved in 1/64ths, truncated).
fn picture_box((iw, ih): (u32, u32), (bw, bh, pad): (f64, f64, f64)) -> [i64; 4] {
    let lu = |v: f64| (v * 64.).floor() as i64;
    let (cw, ch) = (lu(bw - 2. * pad), lu(bh - 2. * pad));
    let w = lu((bw - 2. * pad) * 0.6).min(lu(1000.));
    let h = w * i64::from(ih) / i64::from(iw.max(1));
    let pad = lu(pad);
    [pad + (cw - w) / 2, pad + (ch - h) / 2, w, h]
}

/// A box in 1/64ths snapped to device pixels: each edge rounded, ties up.
fn snapped_rect([x, y, w, h]: [i64; 4]) -> [i64; 4] {
    let round = |v: i64| (v + 32).div_euclid(64);
    let (l, t) = (round(x), round(y));
    [l, t, (round(x + w) - l).max(1), (round(y + h) - t).max(1)]
}

/// The whole picture drawn into its snapped destination rect (a scale per
/// axis), resampled with `art::chromium_resample_xy`.
fn fill_rect(image: &image::DynamicImage, [_, _, w, h]: [i64; 4]) -> image::RgbaImage {
    let source = image.to_rgba8();
    let (iw, ih) = (
        f64::from(source.width().max(1)),
        f64::from(source.height().max(1)),
    );
    let (w, h) = (w.max(1) as u32, h.max(1) as u32);
    let (sx, sy) = (f64::from(w) / iw, f64::from(h) / ih);
    art::chromium_resample_xy(&source, w, h, (sx, sy), 0., 0., sx.min(sy))
}
