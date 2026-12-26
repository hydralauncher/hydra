//! Frosted glass over a still picture, without a live blur.
//!
//! GPUI's `backdrop_blur` blurs the window behind each element again on
//! every frame it draws (a copy of what is drawn so far and the blur passes,
//! per element). Home's game cards carry a dozen download-source badges:
//! with the page redrawing for its animated pictures, the badges took about
//! eight times the GPU of everything else on it. Behind a badge there is
//! only the card's cover and its gradient, which don't change from frame to
//! frame, so the blur is made once: the cover is shrunk and blurred on a
//! worker thread, at the blur's size on screen, and the badge paints the
//! slice of it that lies behind it, then the gradient again.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Weak};

use gpui::{App, AppContext, Bounds, EntityId, FrameBytes, ImageId, Pixels, RenderImage, Window};
use image::{Frame, RgbaImage, imageops};

use crate::geom::{cover_fit, image_aspect};

/// GPUI's `backdrop_blur(10px)`: a Gaussian of half the radius.
pub const BACKDROP_SIGMA: f32 = 5.0;

/// The picture behind a frosted surface, as its painter last drew it.
#[derive(Default)]
pub struct Backdrop {
    /// The picture (object-fit: cover), when it has loaded.
    pub picture: Option<Arc<RenderImage>>,
    /// Where it was painted this frame: the box it covers and the rect the
    /// picture fills (scaled by a hover zoom, say). Set by the picture's
    /// painter, read by the surfaces painted after it.
    pub painted: Cell<Option<(Bounds<Pixels>, Bounds<Pixels>)>>,
    /// `linear-gradient(0deg, rgba(0,0,0,a) from, transparent to)` over the
    /// picture (fractions of the box from its bottom), painted again over
    /// the blur.
    pub shade: Option<(f32, f32, f32)>,
}

impl Backdrop {
    pub fn new(picture: Option<Arc<RenderImage>>, shade: Option<(f32, f32, f32)>) -> Rc<Self> {
        Rc::new(Backdrop {
            picture,
            painted: Cell::new(None),
            shade,
        })
    }

    /// Paints the blurred picture and the shade inside `bounds` (a surface
    /// painted after the picture, `radius` its corners). False while the
    /// blur isn't made yet: the surface then shows the sharp picture.
    pub fn paint(
        &self,
        bounds: Bounds<Pixels>,
        radius: f32,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let (Some(picture), Some((area, fill))) = (&self.picture, self.painted.get()) else {
            return false;
        };
        // the blur in the picture's own pixels, at its unzoomed size on screen
        let shown = f32::from(cover_fit(area, image_aspect(picture)).size.width).max(1.0);
        let sigma = BACKDROP_SIGMA * picture.size(0).width.0.max(1) as f32 / shown;
        let Some(blurred) = blurred(picture, sigma, window, cx) else {
            return false;
        };
        let radii = crate::geom::radii(radius);
        let _ = window.paint_image(bounds, fill, radii, 0.0, blurred, 0, false);
        if let Some((alpha, from, to)) = self.shade {
            shade(window, area, bounds, radii, alpha, from, to);
        }
        true
    }
}

/// The part of `linear-gradient(0deg, black(alpha) from, transparent to)`
/// over `area` that falls inside `bounds`.
fn shade(
    window: &mut Window,
    area: Bounds<Pixels>,
    bounds: Bounds<Pixels>,
    radii: gpui::Corners<Pixels>,
    alpha: f32,
    from: f32,
    to: f32,
) {
    let h = f32::from(area.size.height).max(1.0);
    let bottom = f32::from(area.origin.y) + h;
    // the gradient's position (0 at the area's bottom) at window y
    let at = |y: f32| (bottom - y) / h;
    let opacity = |p: f32| {
        if p <= from {
            alpha
        } else if p >= to {
            0.0
        } else {
            alpha * (to - p) / (to - from).max(f32::EPSILON)
        }
    };
    let top = f32::from(bounds.origin.y);
    let height = f32::from(bounds.size.height).max(f32::EPSILON);
    let (p_top, p_bottom) = (at(top), at(top + height));
    let mut stops = vec![(crate::theme::black(opacity(p_top)), 0.0)];
    // a stop where the gradient turns, if the surface spans it
    for p in [to, from] {
        if p < p_top && p > p_bottom {
            let y = bottom - p * h;
            stops.push((crate::theme::black(opacity(p)), (y - top) / height));
        }
    }
    stops.push((crate::theme::black(opacity(p_bottom)), 1.0));
    crate::gradients::paint_vertical(window, bounds, &stops, radii);
}

/// Above this many entries, the blurs of pictures no longer alive go.
const PRUNE_ABOVE: usize = 48;

enum State {
    Making(Vec<EntityId>),
    Ready(Arc<RenderImage>),
}

struct Entry {
    source: Weak<RenderImage>,
    state: State,
}

/// Blurs are shared between sigmas within 10% of each other: the cache keys
/// on the step, and the blur is made at the step's sigma.
const SIGMA_STEP: f32 = 1.1;
/// The smallest sigma a step is taken of (the logarithm needs more than 0).
const MIN_SIGMA: f32 = 0.1;
/// The picture is shrunk by one for every 2 px of sigma, up to 8 times:
/// what the blur removes anyway.
const SIGMA_PER_SHRINK: f32 = 2.0;
const MAX_SHRINK: f32 = 8.0;

thread_local! {
    /// By picture and blur (sigma in steps of 10%).
    static BLURS: RefCell<HashMap<(ImageId, i32), Entry>> = RefCell::new(HashMap::new());
}

/// `picture` blurred by `sigma` of its own pixels, once made. The first
/// call starts it on a worker thread and redraws the view being drawn when
/// it is ready.
pub fn blurred(
    picture: &Arc<RenderImage>,
    sigma: f32,
    window: &Window,
    cx: &mut App,
) -> Option<Arc<RenderImage>> {
    let step = (sigma.max(MIN_SIGMA).ln() / SIGMA_STEP.ln()).round() as i32;
    let key = (picture.id, step);
    let view = window.current_view();
    let found = BLURS.with(|blurs| {
        let mut blurs = blurs.borrow_mut();
        match blurs.get_mut(&key).map(|e| &mut e.state) {
            Some(State::Ready(image)) => Some(Some(image.clone())),
            Some(State::Making(waiting)) => {
                if !waiting.contains(&view) {
                    waiting.push(view);
                }
                Some(None)
            }
            None => {
                if blurs.len() > PRUNE_ABOVE {
                    blurs.retain(|_, e| e.source.strong_count() > 0);
                }
                blurs.insert(
                    key,
                    Entry {
                        source: Arc::downgrade(picture),
                        state: State::Making(vec![view]),
                    },
                );
                None
            }
        }
    });
    if let Some(found) = found {
        return found;
    }
    let source = picture.clone();
    let pixels = picture.bytes_in_memory(0);
    let sigma = SIGMA_STEP.powi(step);
    crate::ui_thread::spawn_local(
        cx,
        move || make(&source, pixels, sigma),
        move |made, cx| {
            let waiting = BLURS.with(|blurs| {
                let mut blurs = blurs.borrow_mut();
                let entry = blurs.get_mut(&key)?;
                let state = match made {
                    Some(image) => State::Ready(image),
                    // nothing to show: the badge keeps its plain fill
                    None => State::Making(Vec::new()),
                };
                match std::mem::replace(&mut entry.state, state) {
                    State::Making(waiting) => Some(waiting),
                    State::Ready(_) => None,
                }
            });
            for view in waiting.unwrap_or_default() {
                cx.notify(view);
            }
        },
    );
    None
}

/// The blur, made small: past a few pixels of sigma the detail is gone, so
/// the picture is shrunk first (a 460x215 cover blurred by 7 px becomes
/// about 115x54) and the GPU scales it back up.
fn make(picture: &RenderImage, pixels: Option<FrameBytes>, sigma: f32) -> Option<Arc<RenderImage>> {
    let size = picture.size(0);
    let (w, h) = (size.width.0.max(0) as u32, size.height.0.max(0) as u32);
    // BGRA, as the atlas takes it: the blur treats the channels alike
    let pixels = pixels.or_else(|| picture.as_bytes(0))?.to_vec();
    let pixels = RgbaImage::from_raw(w, h, pixels)?;
    let shrink = (sigma / SIGMA_PER_SHRINK).floor().clamp(1.0, MAX_SHRINK);
    let (sw, sh) = (
        ((w as f32 / shrink).round() as u32).max(1),
        ((h as f32 / shrink).round() as u32).max(1),
    );
    let small = if shrink > 1.0 {
        hydra_anim::resize::resize_rgba(&pixels, sw, sh, imageops::FilterType::Triangle)
    } else {
        pixels
    };
    let blurred = imageops::blur(&small, sigma / shrink);
    Some(Arc::new(RenderImage::new(vec![Frame::new(blurred)])))
}
