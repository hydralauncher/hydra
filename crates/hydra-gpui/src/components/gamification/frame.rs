use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, IntoElement, ParentElement, RenderImage, Styled, Window, div, img, prelude::*,
    px, svg,
};
use hydra_core::frames::FrameAsset;

use crate::anim_image::Picture;
use crate::assets::icon;
use crate::theme::{self, hex, white};

/// The avatar takes 72% of the canvas; the frame draws in the margin.
const AVATAR_SHARE: f32 = 0.72;

/// The canvas' CSS size for an avatar of `size`.
pub fn canvas_size(size: f32) -> f32 {
    (size / AVATAR_SHARE).round()
}

/// The profile avatar: a 4px-rounded box with the 1px border, the picture
/// covering it, else the person glyph at 70%.
pub fn avatar(size: f32, image: Option<Arc<RenderImage>>) -> AnyElement {
    div()
        .size(px(size))
        .flex_none()
        .rounded(px(4.))
        .border_1()
        .border_color(theme::border())
        .bg(hex(theme::BACKGROUND))
        .overflow_hidden()
        .flex()
        .items_center()
        .justify_center()
        .map(|d| match image {
            Some(image) => d.child(
                img(image)
                    .size(px(size - 2.0))
                    .rounded(px(3.))
                    .object_fit(gpui::ObjectFit::Cover),
            ),
            None => d.child(
                svg()
                    .path(icon(if size * 0.7 >= 24.0 {
                        "person-24"
                    } else {
                        "person"
                    }))
                    .size(px(size * 0.7))
                    .text_color(hex(theme::MUTED)),
            ),
        })
        .into_any_element()
}

const MAX_ASSETS: usize = 48;
const ASSET_IDLE: Duration = Duration::from_secs(5);
const ASSET_RETRY: Duration = Duration::from_secs(60);

enum Slot {
    Loading,
    Ready(Picture),
    Failed(Instant),
}

struct Cached {
    slot: Slot,
    used: Instant,
}

thread_local! {
    static ASSETS: RefCell<HashMap<(String, u32), Cached>> = RefCell::new(HashMap::new());
    static EVICTED: RefCell<Vec<Arc<RenderImage>>> = const { RefCell::new(Vec::new()) };
}

fn evict_idle(cache: &mut HashMap<(String, u32), Cached>) {
    if cache.len() <= MAX_ASSETS {
        return;
    }
    let mut idle: Vec<((String, u32), Instant)> = cache
        .iter()
        .filter(|(_, c)| !matches!(c.slot, Slot::Loading) && c.used.elapsed() > ASSET_IDLE)
        .map(|(key, c)| (key.clone(), c.used))
        .collect();
    idle.sort_by_key(|(_, used)| *used);
    for (key, _) in idle.into_iter().take(cache.len() - MAX_ASSETS) {
        if let Some(Cached {
            slot: Slot::Ready(Picture::Still(image)),
            ..
        }) = cache.remove(&key)
        {
            EVICTED.with(|e| e.borrow_mut().push(image));
        }
    }
}

fn set_slot(key: (String, u32), slot: Slot, cx: &mut App) {
    ASSETS.with(|a| {
        a.borrow_mut().insert(
            key,
            Cached {
                slot,
                used: Instant::now(),
            },
        );
    });
    cx.refresh_windows();
}

fn asset_picture(frame: &FrameAsset, pixels: u32) -> Option<Picture> {
    if frame.asset_url.is_empty() {
        return None;
    }
    let key = (frame.asset_url.clone(), pixels);
    let found = ASSETS.with(|a| {
        let mut cache = a.borrow_mut();
        let cached = cache.get_mut(&key)?;
        cached.used = Instant::now();
        match &cached.slot {
            Slot::Ready(picture) => Some(Some(picture.clone())),
            Slot::Loading => Some(None),
            Slot::Failed(at) if at.elapsed() < ASSET_RETRY => Some(None),
            Slot::Failed(_) => None,
        }
    });
    if let Some(state) = found {
        return state;
    }
    ASSETS.with(|a| {
        let mut cache = a.borrow_mut();
        cache.insert(
            key.clone(),
            Cached {
                slot: Slot::Loading,
                used: Instant::now(),
            },
        );
        evict_idle(&mut cache);
    });
    let failed_key = key.clone();
    crate::images::load_processed_animated_or(
        frame.asset_url.clone(),
        move |image| crate::anim_image::fit_inside(image.into_rgba8(), pixels, pixels),
        move |picture, cx| set_slot(key, Slot::Ready(picture), cx),
        move |cx| set_slot(failed_key, Slot::Failed(Instant::now()), cx),
    );
    None
}

pub fn framed_avatar_asset(
    size: f32,
    avatar: Option<AnyElement>,
    frame: &FrameAsset,
    window: &mut Window,
) -> AnyElement {
    for image in EVICTED.with(|e| std::mem::take(&mut *e.borrow_mut())) {
        let _ = window.drop_image(image);
    }
    let canvas = canvas_size(size);
    let overhang = (canvas - size) / 2.0;
    let pixels = (canvas * window.scale_factor()).ceil().max(1.0) as u32;
    let picture = asset_picture(frame, pixels).map(|picture| {
        if super::reduced_motion() {
            Picture::Still(picture.still())
        } else {
            picture
        }
    });
    div()
        .relative()
        .size(px(size))
        .flex_none()
        .map(|d| match avatar {
            Some(avatar) => d.child(avatar),
            None => d.rounded(px(4.)).bg(white(0.035)),
        })
        .children(picture.map(|picture| {
            img(picture)
                .absolute()
                .left(px(-overhang))
                .top(px(-overhang))
                .size(px(canvas))
                .object_fit(gpui::ObjectFit::Fill)
        }))
        .into_any_element()
}

pub fn framed_avatar_asset_still(
    size: f32,
    avatar: Option<AnyElement>,
    frame: &FrameAsset,
    window: &mut Window,
) -> AnyElement {
    for image in EVICTED.with(|e| std::mem::take(&mut *e.borrow_mut())) {
        let _ = window.drop_image(image);
    }
    let canvas = canvas_size(size);
    let overhang = (canvas - size) / 2.0;
    let pixels = (canvas * window.scale_factor()).ceil().max(1.0) as u32;
    let picture = asset_picture(frame, pixels).map(|picture| Picture::Still(picture.still()));
    div()
        .relative()
        .size(px(size))
        .flex_none()
        .map(|d| match avatar {
            Some(avatar) => d.child(avatar),
            None => d.rounded(px(4.)).bg(white(0.035)),
        })
        .children(picture.map(|picture| {
            img(picture)
                .absolute()
                .left(px(-overhang))
                .top(px(-overhang))
                .size(px(canvas))
                .object_fit(gpui::ObjectFit::Fill)
        }))
        .into_any_element()
}
