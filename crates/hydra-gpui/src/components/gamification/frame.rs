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
const PLACEHOLDER_RADIUS: f32 = 4.0;
const PLACEHOLDER_ALPHA: f32 = 0.035;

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

const MAX_ASSETS: usize = 160;
const ASSET_IDLE: Duration = Duration::from_secs(30);
const SWEEP_EVERY: Duration = Duration::from_secs(10);
const RETRY_AFTER: Duration = Duration::from_secs(30);
const RETRY_MAX: Duration = Duration::from_secs(600);
const MAX_ASSET_BYTES: u64 = 4 * 1024 * 1024;

type Key = (String, u32, bool);

enum Slot {
    Loading(u32),
    Ready(Picture),
    Failed { at: Instant, attempts: u32 },
}

struct Cached {
    slot: Slot,
    used: Instant,
}

fn retry_delay(attempts: u32) -> Duration {
    (RETRY_AFTER * attempts).min(RETRY_MAX)
}

impl Cached {
    fn idle(&self) -> bool {
        if self.used.elapsed() <= ASSET_IDLE {
            return false;
        }
        match &self.slot {
            Slot::Loading(_) => false,
            Slot::Ready(Picture::Animated(anim)) => !anim.seen_within(ASSET_IDLE),
            _ => true,
        }
    }
}

thread_local! {
    static ASSETS: RefCell<HashMap<Key, Cached>> = RefCell::new(HashMap::new());
    static EVICTED: RefCell<Vec<Arc<RenderImage>>> = const { RefCell::new(Vec::new()) };
    static SWEEPING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn sweep(cache: &mut HashMap<Key, Cached>) {
    let animations: Vec<Key> = cache
        .iter()
        .filter(|(_, c)| matches!(c.slot, Slot::Ready(Picture::Animated(_))) && c.idle())
        .map(|(key, _)| key.clone())
        .collect();
    for key in animations {
        cache.remove(&key);
    }
    if cache.len() > MAX_ASSETS {
        let mut idle: Vec<(Key, Instant)> = cache
            .iter()
            .filter(|(_, c)| c.idle())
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
}

fn keep_sweeping(cx: &mut App) {
    if SWEEPING.with(|s| s.replace(true)) {
        return;
    }
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(SWEEP_EVERY).await;
            let more = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let flag = more.clone();
            cx.update(move |_| {
                let left = ASSETS.with(|a| {
                    let mut cache = a.borrow_mut();
                    sweep(&mut cache);
                    !cache.is_empty()
                });
                flag.store(left, std::sync::atomic::Ordering::Relaxed);
            });
            if !more.load(std::sync::atomic::Ordering::Relaxed) {
                SWEEPING.with(|s| s.set(false));
                break;
            }
        }
    })
    .detach();
}

pub fn forget_failed_assets() {
    ASSETS.with(|a| {
        a.borrow_mut()
            .retain(|_, c| !matches!(c.slot, Slot::Failed { .. }))
    });
}

fn set_slot(key: Key, picture: Option<Picture>, cx: &mut App) {
    let retry = ASSETS.with(|a| {
        let mut cache = a.borrow_mut();
        let attempts = match cache.get(&key).map(|c| &c.slot) {
            Some(Slot::Loading(attempts)) => *attempts,
            _ => 0,
        };
        let (slot, retry) = match picture {
            Some(picture) => (Slot::Ready(picture), None),
            None => (
                Slot::Failed {
                    at: Instant::now(),
                    attempts: attempts + 1,
                },
                Some(retry_delay(attempts + 1)),
            ),
        };
        cache.insert(
            key,
            Cached {
                slot,
                used: Instant::now(),
            },
        );
        retry
    });
    keep_sweeping(cx);
    cx.refresh_windows();
    if let Some(delay) = retry {
        cx.spawn(async move |cx| {
            cx.background_executor().timer(delay).await;
            cx.update(|cx| cx.refresh_windows());
        })
        .detach();
    }
}

enum Lookup {
    Found(Option<Picture>),
    Load(u32),
}

fn asset_picture(frame: &FrameAsset, pixels: u32) -> Option<Picture> {
    if frame.asset_url.is_empty() {
        return None;
    }
    let still = super::reduced_motion();
    let key: Key = (frame.asset_url.clone(), pixels, still);
    let lookup = ASSETS.with(|a| {
        let mut cache = a.borrow_mut();
        let Some(cached) = cache.get_mut(&key) else {
            return Lookup::Load(0);
        };
        cached.used = Instant::now();
        match &cached.slot {
            Slot::Ready(picture) => Lookup::Found(Some(picture.clone())),
            Slot::Loading(_) => Lookup::Found(None),
            Slot::Failed { at, attempts } if at.elapsed() < retry_delay(*attempts) => {
                Lookup::Found(None)
            }
            Slot::Failed { attempts, .. } => Lookup::Load(*attempts),
        }
    });
    let attempts = match lookup {
        Lookup::Found(picture) => return picture,
        Lookup::Load(attempts) => attempts,
    };
    ASSETS.with(|a| {
        a.borrow_mut().insert(
            key.clone(),
            Cached {
                slot: Slot::Loading(attempts),
                used: Instant::now(),
            },
        );
    });
    crate::images::load_frame_asset(
        frame.asset_url.clone(),
        MAX_ASSET_BYTES,
        still,
        move |image| {
            crate::anim_image::fit_inside_premultiplied(image.into_rgba8(), pixels, pixels)
        },
        move |picture, cx| set_slot(key, picture, cx),
    );
    None
}

fn framed(
    size: f32,
    avatar: Option<AnyElement>,
    frame: &FrameAsset,
    still: bool,
    window: &mut Window,
) -> AnyElement {
    for image in EVICTED.with(|e| std::mem::take(&mut *e.borrow_mut())) {
        let _ = window.drop_image(image);
    }
    let canvas = canvas_size(size);
    let overhang = (canvas - size) / 2.0;
    let pixels = (canvas * window.scale_factor()).ceil().max(1.0) as u32;
    let picture = asset_picture(frame, pixels).map(|picture| {
        if still {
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
            None => d
                .rounded(px(PLACEHOLDER_RADIUS))
                .bg(white(PLACEHOLDER_ALPHA)),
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

pub fn framed_avatar_asset(
    size: f32,
    avatar: Option<AnyElement>,
    frame: &FrameAsset,
    window: &mut Window,
) -> AnyElement {
    framed(size, avatar, frame, false, window)
}

pub fn framed_avatar_asset_still(
    size: f32,
    avatar: Option<AnyElement>,
    frame: &FrameAsset,
    window: &mut Window,
) -> AnyElement {
    framed(size, avatar, frame, true, window)
}
