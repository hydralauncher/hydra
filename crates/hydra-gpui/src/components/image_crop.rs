//! The image crop modal: the crop stage over the modal that opened it (the
//! profile picture and banner, the game's Customization). The frame drags
//! and zooms (the wheel at the pointer, the slider, the buttons, 100-400%),
//! the arrow keys pan it (10px, 40 with Shift) while it has the focus, it
//! rotates a quarter turn, shows the thirds grid while moving or when
//! pinned, and its toolbar rises in (250ms). Apply crops through
//! `profile_image::crop` and hands the file to the caller; a failure toasts
//! and keeps it open.
//!
//! One crop at a time, drawn by the shell over the modals.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, AppContext, Bounds, BoxShadow, Context, Entity, FocusHandle, Global,
    InteractiveElement, IntoElement, KeyDownEvent, MotionDurationExt, MouseButton, MouseDownEvent,
    MouseMoveEvent, ParentElement, Pixels, Render, ScrollWheelEvent, SharedString,
    StatefulInteractiveElement, Styled, Window, canvas, div, img, millis, prelude::*, px, svg,
};
use hydra_core::profile_image::{self, Crop, CropError};
use image::DynamicImage;
const PREVIEW_MAX_SIDE: u32 = 2048;
static NEXT_PREVIEW: AtomicU32 = AtomicU32::new(1);

use crate::anim_image::Picture;
use crate::assets::icon;
use crate::components::modal::{ModalAnim, ModalSpec, modal_frame_pinned};
use crate::components::{title_tip, toast};
use crate::theme::{self, black, ease, hex, white};
use crate::ui_thread;

const MAX_ZOOM: f32 = 4.0;
const MIN_ZOOM: f32 = 1.0;
const ZOOM_STEP: f32 = 0.25;
const KEYBOARD_PAN_STEP: f32 = 10.0;

type BoundsCell = Rc<std::cell::Cell<Option<Bounds<Pixels>>>>;

/// The crop's button labels.
pub struct Labels {
    pub apply: SharedString,
    pub applying: SharedString,
    pub cancel: SharedString,
    pub reset: SharedString,
    pub rotate: SharedString,
    pub toggle_grid: SharedString,
    pub zoom_in: SharedString,
    pub zoom_out: SharedString,
}

impl Labels {
    /// The profile's labels (user_profile), which the game's crop uses too.
    pub fn profile() -> Self {
        let t = |k: &str| crate::app::tr(&format!("user_profile.{k}"));
        Labels {
            apply: t("apply_crop"),
            applying: t("applying_crop"),
            cancel: t("cancel"),
            reset: t("reset"),
            rotate: t("rotate"),
            toggle_grid: t("toggle_grid"),
            zoom_in: t("zoom_in"),
            zoom_out: t("zoom_out"),
        }
    }
}

type Applied = Box<dyn FnOnce(PathBuf, &mut App)>;
type Closed = Box<dyn FnOnce(&mut App)>;

/// The picture to crop, the output and the callbacks.
pub struct Request {
    pub path: PathBuf,
    pub output: (u32, u32),
    /// the frame and the output take the picture's shape, the output fitted
    /// inside `output`
    pub preserve_source_aspect: bool,
    pub max_frame_width: Option<f32>,
    pub title: SharedString,
    pub description: Option<SharedString>,
    pub error_message: SharedString,
    pub max_bytes: Option<u64>,
    pub too_large_message: SharedString,
    pub dimensions_message: SharedString,
    pub unsupported_message: SharedString,
    pub labels: Labels,
    /// gets the cropped file (the modal closes)
    pub on_apply: Applied,
    /// runs on Cancel, the X, Escape, or a picture that can't be read
    pub on_close: Closed,
}

struct CropState {
    request: Request,
    image: Option<DynamicImage>,
    preview: Option<Picture>,
    source_size: (u32, u32),
    animated: bool,
    preview_generation: u32,
    /// the full image's size after the rotation
    natural: (f32, f32),
    rotation: i32,
    zoom: f32,
    pos: (f32, f32),
    /// the frame size the position was set for
    frame: (f32, f32),
    centered: bool,
    interacting_until: Option<Instant>,
    dragging: Option<((f32, f32), (f32, f32))>,
    slider_drag: bool,
    grid_pinned: bool,
    applying: bool,
    /// closed through apply: `on_close` doesn't run
    applied: bool,
    anim: ModalAnim,
    shown_at: Instant,
    frame_bounds: BoundsCell,
    slider_bounds: BoundsCell,
}

fn toolbar_curve(t: f32) -> f32 {
    theme::cubic_bezier(0.33, 1.0, 0.68, 1.0, t)
}

/// The largest size with the source's shape that fits inside `bounds`.
fn fit_within(source: (f32, f32), bounds: (u32, u32)) -> (u32, u32) {
    let (bw, bh) = bounds;
    if source.0 <= 0.0 || source.1 <= 0.0 || bw == 0 || bh == 0 {
        return bounds;
    }
    let source_aspect = source.0 / source.1;
    if source_aspect >= bw as f32 / bh as f32 {
        (bw, ((bw as f32 / source_aspect).round() as u32).max(1))
    } else {
        (((bh as f32 * source_aspect).round() as u32).max(1), bh)
    }
}

/// The frame's width for an aspect ratio, in a `vw` x `vh` viewport.
fn frame_width(aspect: f32, max: Option<f32>, vw: f32, vh: f32) -> f32 {
    match max {
        Some(max) => max.min(vw * if aspect > 2.0 { 0.8 } else { 0.72 }),
        None if aspect < 1.0 => 420f32.min(vw * 0.72).min(vh * 0.65 * aspect),
        None if aspect > 2.0 => 720f32.min(vw * 0.8),
        None => 560f32.min(vw * 0.76).min(vh * 0.65 * aspect),
    }
}

impl CropState {
    /// The cropped file's size.
    fn output(&self) -> (u32, u32) {
        if self.request.preserve_source_aspect {
            fit_within(self.natural, self.request.output)
        } else {
            self.request.output
        }
    }

    /// The frame's aspect ratio.
    fn frame_aspect(&self) -> f32 {
        if self.request.preserve_source_aspect && self.natural.0 > 0.0 {
            self.natural.0 / self.natural.1.max(1.0)
        } else {
            let (w, h) = self.output();
            w as f32 / h.max(1) as f32
        }
    }

    fn min_scale(&self) -> f32 {
        let (nw, nh) = self.natural;
        if nw <= 0.0 || nh <= 0.0 {
            return 1.0;
        }
        (self.frame.0 / nw).max(self.frame.1 / nh)
    }

    fn scale(&self) -> f32 {
        self.min_scale() * self.zoom
    }

    fn rendered(&self, scale: f32) -> (f32, f32) {
        (
            (self.natural.0 * scale).ceil(),
            (self.natural.1 * scale).ceil(),
        )
    }

    fn clamp_pos(&self, x: f32, y: f32, scale: f32) -> (f32, f32) {
        let (rw, rh) = self.rendered(scale);
        (
            x.clamp((self.frame.0 - rw).min(0.0), 0.0),
            y.clamp((self.frame.1 - rh).min(0.0), 0.0),
        )
    }

    fn recenter(&mut self) {
        self.zoom = MIN_ZOOM;
        let s = self.min_scale();
        let (nw, nh) = self.natural;
        self.pos = self.clamp_pos(
            (self.frame.0 - nw * s) / 2.0,
            (self.frame.1 - nh * s) / 2.0,
            s,
        );
    }

    /// Zooms, keeping the point under (fx, fy) in place.
    fn zoom_to(&mut self, next: f32, fx: f32, fy: f32) {
        let z = next.clamp(MIN_ZOOM, MAX_ZOOM);
        let next_scale = self.min_scale() * z;
        let ratio = next_scale / self.scale();
        let x = fx - (fx - self.pos.0) * ratio;
        let y = fy - (fy - self.pos.1) * ratio;
        self.zoom = z;
        self.pos = self.clamp_pos(x, y, next_scale);
    }

    /// The grid stays 400ms after the last move.
    fn nudge(&mut self) {
        self.interacting_until = Some(Instant::now() + Duration::from_millis(400));
    }

    /// The preview with the current rotation (clockwise), at most 2048px,
    /// and the full image's rotated size.
    fn refresh_preview(&mut self, cx: &mut Context<ImageCrop>) {
        let (width, height) = self.source_size;
        if width == 0 || height == 0 {
            return;
        }
        let quarter = self.rotation == 90 || self.rotation == 270;
        self.natural = if quarter {
            (height as f32, width as f32)
        } else {
            (width as f32, height as f32)
        };
        self.centered = false;
        let rotation = self.rotation;
        let rotate = move |image: DynamicImage| match rotation {
            90 => image.rotate90(),
            180 => image.rotate180(),
            270 => image.rotate270(),
            _ => image,
        };
        if self.animated {
            self.preview_generation = NEXT_PREVIEW.fetch_add(1, Ordering::Relaxed);
            self.preview = None;
            let generation = self.preview_generation;
            let weak = cx.entity().downgrade();
            crate::images::load_processed_animated(
                self.request.path.to_string_lossy().to_string(),
                move |frame| {
                    let fitted = crate::anim_image::fit_inside(
                        frame.into_rgba8(),
                        PREVIEW_MAX_SIDE,
                        PREVIEW_MAX_SIDE,
                    );
                    rotate(DynamicImage::ImageRgba8(fitted)).to_rgba8()
                },
                move |picture, cx| {
                    let _ = weak.update(cx, |c, cx| {
                        if let Some(crop) = c.crop.as_mut()
                            && crop.preview_generation == generation
                        {
                            crop.preview = Some(picture);
                            cx.notify();
                        }
                    });
                },
            );
            return;
        }
        let Some(image) = self.image.clone() else {
            return;
        };
        let preview = if width.max(height) > PREVIEW_MAX_SIDE {
            image.resize(
                PREVIEW_MAX_SIDE,
                PREVIEW_MAX_SIDE,
                image::imageops::FilterType::Triangle,
            )
        } else {
            image
        };
        self.preview = Some(Picture::Still(crate::images::render_image(
            rotate(preview).to_rgba8(),
        )));
    }
}

pub struct ImageCrop {
    crop: Option<CropState>,
    focus: FocusHandle,
    /// the zoom slider
    slider_focus: FocusHandle,
}

struct CropGlobal(Entity<ImageCrop>);

impl Global for CropGlobal {}

pub fn install(cx: &mut App) {
    let entity = cx.new(|cx| ImageCrop {
        crop: None,
        focus: cx.focus_handle(),
        slider_focus: cx.focus_handle(),
    });
    cx.set_global(CropGlobal(entity));
}

pub fn entity(cx: &App) -> Option<Entity<ImageCrop>> {
    cx.try_global::<CropGlobal>().map(|g| g.0.clone())
}

/// Open the crop on `request.path`: the picture decodes on a worker, then
/// fits the frame.
pub fn open(request: Request, cx: &mut App) {
    let Some(entity) = entity(cx) else {
        (request.on_close)(cx);
        return;
    };
    let path = request.path.clone();
    entity.update(cx, |c, cx| {
        if let Some(previous) = c.crop.take()
            && !previous.applied
        {
            (previous.request.on_close)(cx);
        }
        c.crop = Some(CropState {
            request,
            image: None,
            preview: None,
            source_size: (0, 0),
            animated: false,
            preview_generation: 0,
            natural: (0.0, 0.0),
            rotation: 0,
            zoom: MIN_ZOOM,
            pos: (0.0, 0.0),
            frame: (0.0, 0.0),
            centered: false,
            interacting_until: None,
            dragging: None,
            slider_drag: false,
            grid_pinned: false,
            applying: false,
            applied: false,
            anim: ModalAnim::opening(),
            shown_at: Instant::now(),
            frame_bounds: Default::default(),
            slider_bounds: Default::default(),
        });
        cx.notify();
    });
    let weak = entity.downgrade();
    ui_thread::spawn(
        "crop-decode",
        move || {
            let reader = image::ImageReader::open(&path)
                .ok()
                .and_then(|r| r.with_guessed_format().ok())?;
            if profile_image::metadata(&path).is_animated {
                let size = reader.into_dimensions().ok()?;
                Some((path, None, size))
            } else {
                let img = reader.decode().ok()?;
                let size = (img.width(), img.height());
                Some((path, Some(img), size))
            }
        },
        move |decoded, cx| {
            let _ = weak.update(cx, |c, cx| {
                match decoded {
                    Some((path, img, size)) => {
                        if let Some(crop) = c.crop.as_mut()
                            && crop.request.path == path
                        {
                            crop.animated = img.is_none();
                            crop.image = img;
                            crop.source_size = size;
                            crop.refresh_preview(cx);
                        }
                    }
                    None => {
                        log::error!(target: "renderer", "Failed to open the image to crop");
                        if let Some(crop) = c.crop.as_ref() {
                            toast::error(crop.request.error_message.clone(), cx);
                        }
                        c.close(cx);
                    }
                }
                cx.notify();
            });
        },
    );
}

fn crop_icon_button(
    id: &'static str,
    glyph: &'static str,
    active: bool,
    enabled: bool,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .size(px(32.))
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(if active {
            theme::rgba8(22, 177, 149, 0.18)
        } else {
            white(0.0)
        })
        .transitions(|t| t.bg(millis(200).with_easing(ease)))
        // a button: the focus ring; disabled ones aren't tab stops
        .when(enabled, crate::components::focus::keyboard_button)
        .when(enabled, |d| {
            d.cursor_pointer().hover(move |s| {
                s.bg(if active {
                    theme::rgba8(22, 177, 149, 0.26)
                } else {
                    white(0.1)
                })
            })
        })
        .when(!enabled, |d| d.opacity(theme::DISABLED_OPACITY))
        .child(svg().path(icon(glyph)).size(px(16.)).text_color(if active {
            hex(theme::BRAND_TEAL)
        } else {
            hex(theme::MUTED)
        }))
}

fn divider() -> gpui::Div {
    div().w(px(1.)).h(px(20.)).bg(theme::border())
}

impl ImageCrop {
    /// Closes, but not while applying.
    fn close(&mut self, cx: &mut Context<Self>) {
        if let Some(crop) = self.crop.as_mut()
            && !crop.applying
        {
            crop.anim.close();
        }
        cx.notify();
    }

    /// The crop rectangle in the rotated picture, cropped on a worker; then
    /// `on_apply` with the file, or the error toast.
    fn apply(&mut self, cx: &mut Context<Self>) {
        let Some(crop) = self.crop.as_mut() else {
            return;
        };
        if crop.applying || crop.natural.0 <= 0.0 {
            return;
        }
        let scale = crop.scale();
        let (out_w, out_h) = crop.output();
        let spec = Crop {
            left: (-crop.pos.0 / scale) as f64,
            top: (-crop.pos.1 / scale) as f64,
            width: (crop.frame.0 / scale) as f64,
            height: (crop.frame.1 / scale) as f64,
            output_width: out_w,
            output_height: out_h,
            rotation: crop.rotation,
        };
        crop.applying = true;
        crop.preview = crop.preview.take().map(|p| Picture::Still(p.still()));
        crop.preview_generation = NEXT_PREVIEW.fetch_add(1, Ordering::Relaxed);
        let source = crop.request.path.clone();
        let max_bytes = crop.request.max_bytes;
        cx.notify();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "crop-apply",
            move || {
                let (path, _) = profile_image::crop(&source, &spec, max_bytes)?;
                Ok::<_, CropError>(path)
            },
            move |result, cx| {
                let _ = weak.update(cx, |c, cx| {
                    let Some(crop) = c.crop.as_mut() else {
                        return;
                    };
                    crop.applying = false;
                    match result {
                        Ok(path) => {
                            crop.applied = true;
                            crop.anim.close();
                            let on_apply =
                                std::mem::replace(&mut crop.request.on_apply, Box::new(|_, _| {}));
                            cx.defer(move |cx| on_apply(path, cx));
                        }
                        Err(error) => {
                            log::error!(target: "renderer", "Failed to crop image: {error}");
                            let message = match error {
                                CropError::TooLarge => crop.request.too_large_message.clone(),
                                CropError::FrameTooBig => crop.request.dimensions_message.clone(),
                                CropError::Unsupported(_) => {
                                    crop.request.unsupported_message.clone()
                                }
                                CropError::Failed(_) => crop.request.error_message.clone(),
                            };
                            toast::error(message, cx);
                            if crop.animated {
                                crop.refresh_preview(cx);
                            }
                        }
                    }
                    cx.notify();
                });
            },
        );
    }

    fn slide_zoom(&mut self, x: f32, cx: &mut Context<Self>) {
        let Some(crop) = self.crop.as_mut() else {
            return;
        };
        if crop.applying {
            return;
        }
        let Some(b) = crop.slider_bounds.get() else {
            return;
        };
        let t =
            ((x - f32::from(b.origin.x) - 8.0) / (f32::from(b.size.width) - 16.0)).clamp(0.0, 1.0);
        let (cx_, cy_) = (crop.frame.0 / 2.0, crop.frame.1 / 2.0);
        crop.zoom_to(MIN_ZOOM + (MAX_ZOOM - MIN_ZOOM) * t, cx_, cy_);
        crop.nudge();
        cx.notify();
    }

    /// The zoom range's keys (step 0.01; Page Up / Down a tenth of the range,
    /// Home / End its ends), zooming around the frame's center.
    fn zoom_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let Some(crop) = self.crop.as_mut() else {
            return false;
        };
        if crop.applying {
            return false;
        }
        let step = 0.01_f32;
        let big = ((MAX_ZOOM - MIN_ZOOM) / 10.0).max(step);
        let z = crop.zoom;
        let next = match ev.keystroke.key.as_str() {
            "left" | "down" => z - step,
            "right" | "up" => z + step,
            "pageup" => z + big,
            "pagedown" => z - big,
            "home" => MIN_ZOOM,
            "end" => MAX_ZOOM,
            _ => return false,
        };
        // within the range, on a step from the minimum
        let next = MIN_ZOOM + ((next.clamp(MIN_ZOOM, MAX_ZOOM) - MIN_ZOOM) / step).round() * step;
        if (next - z).abs() > f32::EPSILON {
            let (fx, fy) = (crop.frame.0 / 2.0, crop.frame.1 / 2.0);
            crop.zoom_to(next, fx, fy);
            cx.notify();
        }
        true
    }

    /// The arrows pan 10px (40 with Shift).
    fn pan_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        let Some(crop) = self.crop.as_mut() else {
            return;
        };
        if crop.applying || crop.natural.0 <= 0.0 {
            return;
        }
        let step = KEYBOARD_PAN_STEP
            * if ev.keystroke.modifiers.shift {
                4.0
            } else {
                1.0
            };
        let (dx, dy) = match ev.keystroke.key.as_str() {
            "down" => (0.0, step),
            "left" => (-step, 0.0),
            "right" => (step, 0.0),
            "up" => (0.0, -step),
            _ => return,
        };
        let scale = crop.scale();
        crop.pos = crop.clamp_pos(crop.pos.0 + dx, crop.pos.1 + dy, scale);
        crop.nudge();
        cx.stop_propagation();
        cx.notify();
    }

    /// The stage (frame and toolbar) and the actions.
    fn body(&mut self, now: Instant, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let viewport = window.viewport_size();
        let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
        let Some(crop) = self.crop.as_mut() else {
            return div().into_any_element();
        };
        let aspect = crop.frame_aspect();
        let frame_w = frame_width(aspect, crop.request.max_frame_width, vw, vh);
        let frame = (frame_w, frame_w / aspect);
        let has_image = crop.natural.0 > 0.0;
        if crop.frame != frame || (has_image && !crop.centered) {
            crop.frame = frame;
            if has_image {
                crop.recenter();
                crop.centered = true;
            }
        }
        let scale = crop.scale();
        let (rw, rh) = crop.rendered(scale);
        let interacting =
            crop.dragging.is_some() || crop.interacting_until.is_some_and(|until| now < until);
        let show_grid = crop.grid_pinned || interacting;
        let applying = crop.applying;
        let zoom = crop.zoom;
        let toolbar_t =
            toolbar_curve((now.duration_since(crop.shown_at).as_secs_f32() / 0.25).min(1.0));
        let mut animating = toolbar_t < 1.0
            || crop
                .interacting_until
                .is_some_and(|until| now < until + Duration::from_millis(150));
        let preview = crop.preview.clone();
        let (px_, py_) = crop.pos;
        let frame_cell = crop.frame_bounds.clone();
        let slider_cell = crop.slider_bounds.clone();
        let fill = (zoom - MIN_ZOOM) / (MAX_ZOOM - MIN_ZOOM);
        let slider_focus = self.slider_focus.clone().tab_stop(!applying);
        let slider_visible = slider_focus.is_focused(window) && window.last_input_was_keyboard();
        let labels = &crop.request.labels;
        let (l_grid, l_out, l_in, l_rotate, l_reset) = (
            labels.toggle_grid.clone(),
            labels.zoom_out.clone(),
            labels.zoom_in.clone(),
            labels.rotate.clone(),
            labels.reset.clone(),
        );
        let (l_cancel, l_apply) = (
            labels.cancel.clone(),
            if applying {
                labels.applying.clone()
            } else {
                labels.apply.clone()
            },
        );
        let grid_pinned = crop.grid_pinned;
        let dragging = crop.dragging.is_some();
        animating |= crop.anim.running(now);
        if animating {
            window.request_animation_frame();
            crate::shell::animating();
        }
        let teal = hex(theme::BRAND_TEAL);
        let stage = div()
            .relative()
            .h(px(frame.1))
            .flex()
            .justify_center()
            .child(
                div()
                    .id("crop-frame")
                    // a tab stop whose arrows pan the picture, the teal
                    // border and ring on keyboard focus
                    .tab_index(0)
                    .relative()
                    .w(px(frame.0))
                    .h(px(frame.1))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(theme::border())
                    .transitions(|t| t.border_color(millis(200).with_easing(ease)))
                    .hover(|s| s.border_color(white(0.16)))
                    .focus_visible(move |s| {
                        s.border_color(teal).shadow(vec![
                            BoxShadow::new(px(0.), px(12.), black(0.45)).blur_radius(px(32.)),
                            gpui::BoxShadow {
                                color: theme::rgba8(22, 177, 149, 0.35).into(),
                                offset: gpui::point(px(0.), px(0.)),
                                blur_radius: px(0.),
                                spread_radius: px(3.),
                                inset: false,
                            },
                        ])
                    })
                    .bg(hex(theme::DARK_BACKGROUND))
                    .shadow(vec![
                        BoxShadow::new(px(0.), px(12.), black(0.45)).blur_radius(px(32.)),
                    ])
                    .overflow_hidden()
                    .cursor(if dragging {
                        gpui::CursorStyle::ClosedHand
                    } else {
                        gpui::CursorStyle::OpenHand
                    })
                    .on_key_down(cx.listener(|c, ev: &KeyDownEvent, _, cx| c.pan_key(ev, cx)))
                    .child(
                        // the 20px checker (10px squares at white .05), tiled
                        canvas(
                            |_, _, _| (),
                            |bounds, _, window, _| {
                                let (x0, y0) =
                                    (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
                                let (w, h) =
                                    (f32::from(bounds.size.width), f32::from(bounds.size.height));
                                let mut row = 0;
                                let mut y = 0.0;
                                while y < h {
                                    let mut x = if row % 2 == 0 { 0.0 } else { 10.0 };
                                    while x < w {
                                        window.paint_quad(
                                            gpui::PaintQuad::new(gpui::Bounds {
                                                origin: gpui::point(px(x0 + x), px(y0 + y)),
                                                size: gpui::size(
                                                    px(10f32.min(w - x)),
                                                    px(10f32.min(h - y)),
                                                ),
                                            })
                                            .background(white(0.05)),
                                        );
                                        x += 20.0;
                                    }
                                    y += 10.0;
                                    row += 1;
                                }
                            },
                        )
                        .absolute()
                        .inset_0(),
                    )
                    .children(preview.filter(|_| has_image).map(|p| {
                        img(p)
                            .absolute()
                            .left(px(px_))
                            .top(px(py_))
                            .w(px(rw))
                            .h(px(rh))
                            .object_fit(gpui::ObjectFit::Fill)
                    }))
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .opacity(if show_grid { 1. } else { 0. })
                            .children((1..3).map(|i| {
                                div()
                                    .absolute()
                                    .top_0()
                                    .bottom_0()
                                    .left(px(frame.0 * i as f32 / 3.0))
                                    .w(px(1.))
                                    .bg(white(0.28))
                            }))
                            .children((1..3).map(|i| {
                                div()
                                    .absolute()
                                    .left_0()
                                    .right_0()
                                    .top(px(frame.1 * i as f32 / 3.0))
                                    .h(px(1.))
                                    .bg(white(0.28))
                            })),
                    )
                    .child(
                        canvas(move |b, _, _| frame_cell.set(Some(b)), |_, _, _, _| {})
                            .absolute()
                            .inset_0(),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|c, ev: &MouseDownEvent, _, cx| {
                            if let Some(crop) = c.crop.as_mut()
                                && !crop.applying
                            {
                                let m = (f32::from(ev.position.x), f32::from(ev.position.y));
                                crop.dragging = Some((m, crop.pos));
                                cx.notify();
                            }
                        }),
                    )
                    .on_mouse_move(cx.listener(|c, ev: &MouseMoveEvent, _, cx| {
                        let Some(crop) = c.crop.as_mut() else {
                            return;
                        };
                        if ev.pressed_button != Some(MouseButton::Left) {
                            if crop.dragging.take().is_some() {
                                crop.nudge();
                                cx.notify();
                            }
                            return;
                        }
                        if let Some((start, origin)) = crop.dragging {
                            let (mx, my) = (f32::from(ev.position.x), f32::from(ev.position.y));
                            let scale = crop.scale();
                            crop.pos = crop.clamp_pos(
                                origin.0 + mx - start.0,
                                origin.1 + my - start.1,
                                scale,
                            );
                            cx.notify();
                        }
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|c, _, _, cx| {
                            if let Some(crop) = c.crop.as_mut() {
                                crop.dragging = None;
                                crop.nudge();
                                cx.notify();
                            }
                        }),
                    )
                    .on_scroll_wheel(cx.listener(|c, ev: &ScrollWheelEvent, window, cx| {
                        let Some(crop) = c.crop.as_mut() else {
                            return;
                        };
                        if crop.applying || crop.natural.0 <= 0.0 {
                            return;
                        }
                        let dy = f32::from(ev.delta.pixel_delta(window.line_height()).y);
                        let origin = crop
                            .frame_bounds
                            .get()
                            .map(|b| (f32::from(b.origin.x), f32::from(b.origin.y)))
                            .unwrap_or_default();
                        let (fx, fy) = (
                            f32::from(ev.position.x) - origin.0,
                            f32::from(ev.position.y) - origin.1,
                        );
                        crop.zoom_to(crop.zoom + dy * 0.002, fx, fy);
                        crop.nudge();
                        cx.stop_propagation();
                        cx.notify();
                    })),
            )
            .child(
                // the toolbar rises in over the frame's bottom
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom(px(16. - 12. * (1.0 - toolbar_t)))
                    .flex()
                    .justify_center()
                    .opacity(toolbar_t)
                    .child(
                        div()
                            .id("crop-toolbar")
                            .px(px(13.))
                            .py(px(5.))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .rounded_full()
                            .border_1()
                            .border_color(theme::border())
                            .bg(theme::with_alpha(hex(theme::BACKGROUND), 0.9))
                            .shadow(vec![
                                BoxShadow::new(px(0.), px(8.), black(0.4)).blur_radius(px(24.)),
                            ])
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .child(title_tip::title(
                                crop_icon_button("crop-grid", "grid-2x2", grid_pinned, !applying)
                                    .when(!applying, |d| {
                                        d.on_click(cx.listener(|c, _, _, cx| {
                                            if let Some(crop) = c.crop.as_mut() {
                                                crop.grid_pinned = !crop.grid_pinned;
                                            }
                                            cx.notify();
                                        }))
                                    }),
                                l_grid,
                            ))
                            .child(divider())
                            .child(title_tip::title(
                                crop_icon_button(
                                    "crop-zoom-out",
                                    "minus-lucide",
                                    false,
                                    !applying && zoom > MIN_ZOOM,
                                )
                                .when(
                                    !applying && zoom > MIN_ZOOM,
                                    |d| {
                                        d.on_click(cx.listener(|c, _, _, cx| {
                                            if let Some(crop) = c.crop.as_mut() {
                                                let (cx_, cy_) =
                                                    (crop.frame.0 / 2.0, crop.frame.1 / 2.0);
                                                crop.zoom_to(crop.zoom - ZOOM_STEP, cx_, cy_);
                                            }
                                            cx.notify();
                                        }))
                                    },
                                ),
                                l_out,
                            ))
                            .child(
                                div()
                                    .id("crop-slider")
                                    // a tab stop (outline: none) taking the
                                    // range keys; disabled while applying
                                    .track_focus(&slider_focus)
                                    .on_key_down(cx.listener(|c, ev: &KeyDownEvent, _, cx| {
                                        if c.zoom_key(ev, cx) {
                                            cx.stop_propagation();
                                        }
                                    }))
                                    .relative()
                                    .w(px(200.))
                                    .h(px(32.))
                                    .when(applying, |d| d.opacity(theme::DISABLED_OPACITY))
                                    .cursor_pointer()
                                    .child(
                                        div()
                                            .absolute()
                                            .left_0()
                                            .right_0()
                                            .top(px(13.))
                                            .h(px(6.))
                                            .rounded(px(3.))
                                            .bg(white(0.12))
                                            .child(
                                                div()
                                                    .h_full()
                                                    .w(gpui::relative(fill))
                                                    .rounded(px(3.))
                                                    .bg(hex(theme::MUTED)),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .id("crop-thumb")
                                            .absolute()
                                            .left(px(184. * fill))
                                            .top(px(8.))
                                            .size(px(16.))
                                            .rounded_full()
                                            .border_2()
                                            .border_color(hex(theme::MUTED))
                                            .bg(hex(theme::BACKGROUND))
                                            .shadow({
                                                let mut shadows = vec![
                                                    BoxShadow::new(px(0.), px(2.), black(0.45))
                                                        .blur_radius(px(6.)),
                                                ];
                                                // the thumb's ring on keyboard focus
                                                if slider_visible {
                                                    shadows.push(gpui::BoxShadow {
                                                        color: theme::rgba8(22, 177, 149, 0.4)
                                                            .into(),
                                                        offset: gpui::point(px(0.), px(0.)),
                                                        blur_radius: px(0.),
                                                        spread_radius: px(4.),
                                                        inset: false,
                                                    });
                                                }
                                                shadows
                                            }),
                                    )
                                    .child(
                                        canvas(
                                            move |b, _, _| slider_cell.set(Some(b)),
                                            |_, _, _, _| {},
                                        )
                                        .absolute()
                                        .inset_0(),
                                    )
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|c, ev: &MouseDownEvent, _, cx| {
                                            c.slide_zoom(f32::from(ev.position.x), cx);
                                            if let Some(crop) = c.crop.as_mut() {
                                                crop.slider_drag = true;
                                            }
                                        }),
                                    )
                                    .on_mouse_move(cx.listener(|c, ev: &MouseMoveEvent, _, cx| {
                                        let dragging =
                                            c.crop.as_ref().is_some_and(|c| c.slider_drag);
                                        if dragging && ev.pressed_button == Some(MouseButton::Left)
                                        {
                                            c.slide_zoom(f32::from(ev.position.x), cx);
                                        } else if let Some(crop) = c.crop.as_mut() {
                                            crop.slider_drag = false;
                                        }
                                    }))
                                    .on_mouse_up(
                                        MouseButton::Left,
                                        cx.listener(|c, _, _, _| {
                                            if let Some(crop) = c.crop.as_mut() {
                                                crop.slider_drag = false;
                                            }
                                        }),
                                    ),
                            )
                            .child(title_tip::title(
                                crop_icon_button(
                                    "crop-zoom-in",
                                    "plus-lucide",
                                    false,
                                    !applying && zoom < MAX_ZOOM,
                                )
                                .when(
                                    !applying && zoom < MAX_ZOOM,
                                    |d| {
                                        d.on_click(cx.listener(|c, _, _, cx| {
                                            if let Some(crop) = c.crop.as_mut() {
                                                let (cx_, cy_) =
                                                    (crop.frame.0 / 2.0, crop.frame.1 / 2.0);
                                                crop.zoom_to(crop.zoom + ZOOM_STEP, cx_, cy_);
                                            }
                                            cx.notify();
                                        }))
                                    },
                                ),
                                l_in,
                            ))
                            .child(
                                div()
                                    .min_w(px(42.))
                                    .flex()
                                    .justify_end()
                                    .text_size(px(theme::SMALL_SIZE))
                                    .text_color(hex(theme::BODY))
                                    .child(format!("{}%", (zoom * 100.0).round() as i32)),
                            )
                            .child(divider())
                            .child(title_tip::title(
                                crop_icon_button(
                                    "crop-rotate",
                                    "rotate-ccw-square",
                                    false,
                                    !applying,
                                )
                                .when(!applying, |d| {
                                    d.on_click(cx.listener(|c, _, _, cx| {
                                        if let Some(crop) = c.crop.as_mut() {
                                            crop.rotation = (crop.rotation + 270) % 360;
                                            crop.refresh_preview(cx);
                                        }
                                        cx.notify();
                                    }))
                                }),
                                l_rotate,
                            ))
                            .child(title_tip::title(
                                crop_icon_button("crop-reset", "rotate-ccw", false, !applying)
                                    .when(!applying, |d| {
                                        d.on_click(cx.listener(|c, _, _, cx| {
                                            if let Some(crop) = c.crop.as_mut() {
                                                crop.rotation = 0;
                                                crop.refresh_preview(cx);
                                            }
                                            cx.notify();
                                        }))
                                    }),
                                l_reset,
                            )),
                    ),
            );
        let button = |id: &'static str, primary: bool, label: SharedString, enabled: bool| {
            div()
                .id(id)
                // the shared Button (the ring)
                .when(enabled, crate::components::focus::keyboard_button)
                .h(px(40.))
                .px(px(17.))
                .flex()
                .items_center()
                .rounded(px(8.))
                .border_1()
                .text_size(px(theme::BUTTON_SIZE))
                .map(|d| {
                    if primary {
                        d.border_color(white(0.0))
                            .bg(hex(theme::MUTED))
                            .text_color(hex(0x000000))
                    } else {
                        d.border_color(theme::border())
                            .text_color(hex(theme::MUTED))
                    }
                })
                .when(!enabled, |d| d.opacity(theme::DISABLED_OPACITY))
                .when(enabled, |d| d.cursor_pointer())
                .child(label)
        };
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(stage)
            .child(
                div()
                    .border_t_1()
                    .border_color(theme::border())
                    .pt(px(16.))
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(
                        button("crop-cancel", false, l_cancel, !applying).when(!applying, |d| {
                            d.on_click(cx.listener(|c, _, _, cx| c.close(cx)))
                        }),
                    )
                    .child(
                        button("crop-apply", true, l_apply, !applying && has_image)
                            .when(!applying && has_image, |d| {
                                d.on_click(cx.listener(|c, _, _, cx| c.apply(cx)))
                            }),
                    ),
            )
            .into_any_element()
    }
}

impl Render for ImageCrop {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        if self.crop.as_ref().is_some_and(|c| c.anim.done(now)) {
            let closed = self.crop.take();
            // `on_close` for a crop that wasn't applied
            if let Some(crop) = closed
                && !crop.applied
            {
                let on_close = crop.request.on_close;
                window.defer(cx, move |_, cx| on_close(cx));
            }
        }
        if self.crop.is_none() {
            return div().into_any_element();
        }
        let closing = self.crop.as_ref().is_some_and(|c| c.anim.closing);
        if !closing && !self.focus.contains_focused(window, cx) {
            window.focus(&self.focus, cx);
        }
        let body = self.body(now, window, cx);
        let Some(crop) = self.crop.as_ref() else {
            return div().into_any_element();
        };
        let weak = cx.entity().downgrade();
        let frame = modal_frame_pinned(
            "crop-image",
            ModalSpec {
                title: crop.request.title.clone(),
                description: crop.request.description.clone(),
                large: true,
                no_padding: false,
                count: None,
            },
            &crop.anim,
            now,
            body,
            move |_, cx| {
                let _ = weak.update(cx, |c, cx| c.close(cx));
            },
        );
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|c, ev: &KeyDownEvent, _, cx| {
                if ev.keystroke.key == "escape" {
                    c.close(cx);
                    cx.stop_propagation();
                }
            }))
            .child(frame)
            .into_any_element()
    }
}

pub fn dimensions_message() -> SharedString {
    crate::app::tr_with(
        "user_profile.image_dimensions_too_large",
        &[(
            "size",
            hydra_i18n::Arg::Number(f64::from(profile_image::MAX_FRAME_SIDE)),
        )],
    )
}
