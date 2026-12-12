//! Image caches owned by the Big Picture root (the sidebar's icons, the
//! avatar): each delivers its decoded pictures back to the root view.

use futures::StreamExt;
use gpui::Context;

use super::app::BigPicture;
use crate::images::ImageCache;

/// A cache whose finished jobs land in `pick(root)` and redraw the window.
pub fn cache(
    cx: &mut Context<BigPicture>,
    pick: fn(&mut BigPicture) -> &mut ImageCache,
) -> ImageCache {
    let (tx, mut rx) = futures::channel::mpsc::unbounded();
    cx.spawn(async move |this, cx| {
        while let Some(done) = rx.next().await {
            let alive = this.update(cx, |root, cx| {
                if pick(root).finish(done) {
                    cx.notify();
                }
            });
            if alive.is_err() {
                break;
            }
        }
    })
    .detach();
    ImageCache::new(crate::app::loader(), tx)
}

/// `object-fit: cover` into `px` x `px` device pixels, sampled as Chromium
/// samples an `<img>` (`crate::images::Recipe::ChromiumSquare`).
pub fn chromium_square(image: &image::DynamicImage, px: u32) -> image::RgbaImage {
    super::pages::library::art::cover_fill(image, px, px)
}
