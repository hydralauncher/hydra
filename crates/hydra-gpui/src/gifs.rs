//! The renderer's animated GIFs (flame, stars, cloud), decoded on a worker
//! at the size they're drawn and played by `anim_image` (small enough to be
//! kept whole after their first loop).

use std::cell::RefCell;
use std::collections::HashMap;

use image::imageops::FilterType;

use crate::anim_image::{AnimatedImage, Picture};

enum Slot {
    Loading,
    Ready(Picture),
    Failed,
}

thread_local! {
    static CACHE: RefCell<HashMap<(String, u32), Slot>> = RefCell::new(HashMap::new());
}

/// `gifs/<name>.gif` at most `css_px` CSS pixels wide, or None while it
/// decodes (the windows redraw once it's ready). `img(picture)` plays it.
pub fn get(name: &str, css_px: f32) -> Option<Picture> {
    let device = (css_px * crate::app::scale()).ceil() as u32;
    let key = (name.to_string(), device);
    let cached = CACHE.with(|c| match c.borrow().get(&key) {
        Some(Slot::Ready(image)) => Some(Some(image.clone())),
        Some(_) => Some(None),
        None => None,
    });
    if let Some(found) = cached {
        return found;
    }
    CACHE.with(|c| c.borrow_mut().insert(key.clone(), Slot::Loading));
    let path = format!("gifs/{name}.gif");
    let Some(bytes) = crate::assets::bytes(&path) else {
        CACHE.with(|c| c.borrow_mut().insert(key, Slot::Failed));
        return None;
    };
    crate::ui_thread::spawn(
        "gif-decode",
        move || decode(bytes, device),
        move |image, cx| {
            let slot = match image {
                Some(image) => Slot::Ready(image),
                None => Slot::Failed,
            };
            CACHE.with(|c| c.borrow_mut().insert(key, slot));
            cx.refresh_windows();
        },
    );
    None
}

/// The animation, at most `max` pixels wide.
pub fn decode(bytes: &'static [u8], max: u32) -> Option<Picture> {
    let anim = AnimatedImage::open(&bytes.into(), move |frame| {
        crate::anim_image::fit_width(frame, max)
    })?;
    Some(Picture::Animated(anim))
}

/// A still image embedded under images/ (flame-static.png), decoded once.
pub fn still(path: &str, css_px: f32) -> Option<Picture> {
    let device = (css_px * crate::app::scale()).ceil() as u32;
    let key = (path.to_string(), device);
    if let Some(Slot::Ready(image)) = CACHE.with(|c| {
        c.borrow().get(&key).map(|s| match s {
            Slot::Ready(i) => Slot::Ready(i.clone()),
            Slot::Loading => Slot::Loading,
            Slot::Failed => Slot::Failed,
        })
    }) {
        return Some(image);
    }
    let img = image::load_from_memory(crate::assets::bytes(path)?).ok()?;
    let img = if img.width() > device {
        hydra_anim::resize::resize(&img, device, device, FilterType::CatmullRom)
    } else {
        img
    };
    let image = Picture::Still(crate::images::render_image(img.to_rgba8()));
    CACHE.with(|c| c.borrow_mut().insert(key, Slot::Ready(image.clone())));
    Some(image)
}
