//! The window's toast host over `hydra_bp_data::toast`: one toast at a time
//! in the bottom-right corner, with its picture (or a fallback icon), title,
//! message, an optional action, a close button and a progress bar that
//! closes it when it runs out. It enters and leaves with 260ms
//! cubic-bezier(0.22, 1, 0.36, 1) (opacity, y, scale); a new toast waits
//! for the old one to leave. A toast that celebrates fires the confetti
//! (`components::confetti`) from its box.

use std::time::Instant;

use gpui::{
    AnyElement, App, Context, ElementTransform, FontWeight, ImageSource, InteractiveElement,
    IntoElement, ParentElement, Rgba, SharedString, StatefulInteractiveElement, Styled, Window,
    div, img, prelude::*, px,
};
use hydra_bp_data::toast::{FallbackVisual, ToastOptions, ToastState, ToastType};
use hydra_bp_nav::screen_actions::ScreenActionDefinition;

use super::modal::out_quint;
use super::tv_dialog::{Pad, Sizes, pad_glyph};
use super::{css, icon};
use crate::big_picture::app::BigPicture;
use crate::big_picture::motion::Tween;
use crate::big_picture::nav::{self, Handler};
use crate::big_picture::pages::library::art::{self, Made, Premul};
use crate::big_picture::theme;
use crate::big_picture::theme::{black, rgba8, white};

/// The enter / exit duration (cubic-bezier(0.22, 1, 0.36, 1)).
const MOTION_MS: f32 = 260.;
/// How long a toast with an action stays: time to read it and press Menu.
const ACTION_MS: u64 = 8000;

/// The store with the UI's action handlers.
pub type ToastStore = ToastState<Handler>;

/// What the host shows: a toast's snapshot (one per version) while it is
/// present or leaving.
struct Shown {
    toast: ToastStore,
    /// When its progress started (when it was first shown).
    started: Instant,
}

pub struct ToastHost {
    pub store: ToastStore,
    shown: Option<Shown>,
    /// 0 gone, 1 in place.
    motion: Tween,
    exiting: bool,
    hovered_close: bool,
    /// The host's confetti canvas.
    confetti: super::confetti::Confetti,
    /// The toast version the confetti was fired for.
    confetti_version: Option<u64>,
    /// The shown toast laid out last frame (its box is in the probe).
    laid_out: Option<u64>,
}

impl Default for ToastHost {
    fn default() -> Self {
        ToastHost {
            store: ToastState::default(),
            shown: None,
            motion: Tween::new(0., MOTION_MS, out_quint),
            exiting: false,
            hovered_close: false,
            confetti: Default::default(),
            confetti_version: None,
            laid_out: None,
        }
    }
}

/// The probe of the toast container's box.
const CONTAINER_PROBE: &str = "big-picture-toast-host__toast";

/// Shows a toast from anywhere (outside the root's own update).
pub fn show(
    toast_type: ToastType,
    title: impl Into<String>,
    options: ToastOptions<Handler>,
    cx: &mut App,
) {
    let title = title.into();
    cx.defer(move |cx| {
        if let Some(root) = crate::big_picture::root() {
            root.update(cx, |root, cx| {
                root.toast_show(toast_type, title, options, cx)
            });
        }
    });
}

/// Shows a success toast.
pub fn show_success(title: impl Into<String>, options: ToastOptions<Handler>, cx: &mut App) {
    show(ToastType::Success, title, options, cx);
}

/// Shows an error toast.
pub fn show_error(title: impl Into<String>, options: ToastOptions<Handler>, cx: &mut App) {
    show(ToastType::Error, title, options, cx);
}

/// Shows a warning toast.
pub fn show_warning(title: impl Into<String>, options: ToastOptions<Handler>, cx: &mut App) {
    show(ToastType::Warning, title, options, cx);
}

/// Closes the shown toast early if it has this title (what it said is over).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn close_titled(title: impl Into<String>, cx: &mut App) {
    let title = title.into();
    cx.defer(move |cx| {
        if let Some(root) = crate::big_picture::root() {
            root.update(cx, |root, cx| {
                let store = &root.toast.store;
                if store.visible && store.title == title {
                    let version = store.version;
                    root.toast_close(version, cx);
                }
            });
        }
    });
}

/// A CSS color the toast takes (`#rgb`, `#rrggbb`, `rgb(r, g, b)`).
fn parse_color(color: &str) -> Option<(u8, u8, u8)> {
    let color = color.trim();
    if let Some(hex) = color.strip_prefix('#') {
        let hex = if hex.len() == 3 {
            hex.chars().flat_map(|c| [c, c]).collect::<String>()
        } else {
            hex.to_string()
        };
        let value = u32::from_str_radix(hex.get(..6)?, 16).ok()?;
        return Some(((value >> 16) as u8, (value >> 8) as u8, value as u8));
    }
    let inner = color
        .strip_prefix("rgba(")
        .or_else(|| color.strip_prefix("rgb("))?
        .strip_suffix(')')?;
    let mut parts = inner
        .split([',', ' '])
        .filter(|p| !p.is_empty())
        .map(|p| p.trim().parse::<f32>().ok());
    Some((
        parts.next()?? as u8,
        parts.next()?? as u8,
        parts.next()?? as u8,
    ))
}

/// The toast's picture (`object-fit: cover`, centred): a crop, so it is
/// sampled from level 0 with no mips (see `art::chromium_mip_level`).
fn cover_without_mips(image: &image::DynamicImage, w: u32, h: u32) -> image::RgbaImage {
    art::cover_fill(image, w.max(1), h.max(1))
}

/// A toast's or a dialog's square picture, `size` pixels wide.
pub(in crate::big_picture) fn cover(url: &str, size: f32, window: &Window) -> art::Art {
    let pixels = (size * window.scale_factor()).round() as u32;
    art::picture(&format!("toast:{url}:{pixels}:l0"), url, move |image| {
        Made::from(cover_without_mips(&image, pixels, pixels))
    })
}

/// The accent color's `radial-gradient(circle at left top, color 10% 0%,
/// 6.5% 36%, 3% 56%, transparent 75%)` over the padding box (the circle
/// reaches the farthest corner), painted on the CPU.
fn accent_gradient(r: u8, g: u8, b: u8, w: u32, h: u32, scale: f32) -> Made {
    let stops = [
        (Premul::rgba(r, g, b, 0.10), 0.),
        (Premul::rgba(r, g, b, 0.065), 0.36),
        (Premul::rgba(r, g, b, 0.03), 0.56),
        (Premul([0.; 4]), 0.75),
    ];
    let radius = ((w as f32).powi(2) + (h as f32).powi(2)).sqrt();
    let mut out = image::RgbaImage::new(w.max(1), h.max(1));
    for (x, y, px) in out.enumerate_pixels_mut() {
        let d = ((x as f32 + 0.5).powi(2) + (y as f32 + 0.5).powi(2)).sqrt();
        px.0 = art::unpremultiply(art::gradient_at(&stops, &[], d / radius));
    }
    let _ = scale;
    Made::from(out)
}

impl ToastHost {
    /// A toast shows, waits for its turn or still leaves.
    pub(in crate::big_picture) fn on_screen(&self) -> bool {
        self.store.visible || self.shown.is_some()
    }
}

impl BigPicture {
    /// Shows a toast inside the root.
    pub(in crate::big_picture) fn toast_show(
        &mut self,
        toast_type: ToastType,
        title: String,
        mut options: ToastOptions<Handler>,
        cx: &mut Context<Self>,
    ) {
        if options.action.is_some() {
            options.duration.get_or_insert(ACTION_MS);
        }
        self.toast.store.show(toast_type, title, options);
        cx.notify();
    }

    /// Closes the toast of `version`.
    fn toast_close(&mut self, version: u64, cx: &mut Context<Self>) {
        self.toast.store.close(Some(version));
        cx.notify();
    }

    /// The shown snapshot follows the store; a new toast waits for the old
    /// one to leave.
    fn toast_presence(&mut self, now: Instant) {
        let host = &mut self.toast;
        let wanted = host.store.visible.then_some(host.store.version);
        let shown = host.shown.as_ref().map(|s| s.toast.version);
        if wanted == shown && !host.exiting {
            return;
        }
        match (shown, host.exiting) {
            (None, _) => {
                if host.store.visible {
                    host.shown = Some(Shown {
                        toast: host.store.clone(),
                        started: now,
                    });
                    host.exiting = false;
                    host.motion.animate(0., 1., now);
                }
            }
            (Some(_), false) => {
                // the shown one leaves first
                host.exiting = true;
                host.motion.set(0., now);
            }
            (Some(_), true) => {
                if !host.motion.running(now) {
                    host.exiting = false;
                    host.shown = None;
                    if host.store.visible {
                        host.shown = Some(Shown {
                            toast: host.store.clone(),
                            started: now,
                        });
                        host.motion.animate(0., 1., now);
                    }
                } else if wanted == shown {
                    // the same toast is back before it finished leaving
                    host.exiting = false;
                    host.motion.set(1., now);
                }
            }
        }
    }

    /// The toast host (z-index 135): the confetti canvas, then the toast.
    pub(in crate::big_picture) fn render_toast_host(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        // the confetti once per celebrating version, from the toast
        // container's box (laid out last frame)
        let store = &self.toast.store;
        if store.visible
            && store.celebration == Some(hydra_bp_data::toast::Celebration::Confetti)
            && self.toast.confetti_version != Some(store.version)
        {
            if self.toast.laid_out == Some(store.version)
                && let Some(rect) = super::fx::bounds(CONTAINER_PROBE)
            {
                self.toast.confetti_version = Some(store.version);
                // none under reduced motion
                if !crate::components::gamification::reduced_motion() {
                    let (left, top) = (f32::from(rect.origin.x), f32::from(rect.origin.y));
                    let (w, h) = (f32::from(rect.size.width), f32::from(rect.size.height));
                    let base = super::confetti::Fire {
                        particle_count: 34,
                        angle: 90.,
                        spread: 68.,
                        start_velocity: 40.,
                        ticks: 220,
                        gravity: 1.15,
                        drift: 0.,
                        scalar: 1.02,
                        x: left + w / 2.,
                        y: top + h * 0.2,
                    };
                    let now = Instant::now();
                    self.toast.confetti.fire_at(now, base);
                    self.toast.confetti.fire_at(
                        now + std::time::Duration::from_millis(90),
                        super::confetti::Fire {
                            particle_count: 24,
                            spread: 84.,
                            start_velocity: 32.,
                            y: base.y + h * 0.02,
                            ..base
                        },
                    );
                }
            } else {
                window.request_animation_frame();
            }
        }
        let card = self.render_toast_card(window, cx);
        self.toast.laid_out = card
            .is_some()
            .then(|| self.toast.shown.as_ref().map(|s| s.toast.version))
            .flatten();
        let confetti = self.toast.confetti.render(Instant::now());
        if card.is_none() && confetti.is_none() {
            return None;
        }
        Some(
            div()
                .absolute()
                .inset_0()
                .children(confetti)
                .children(card)
                .into_any_element(),
        )
    }

    /// The toast while one is shown.
    fn render_toast_card(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let now = Instant::now();
        self.toast_presence(now);
        let shown = self.toast.shown.as_ref()?;
        let toast = shown.toast.clone();
        let version = toast.version;
        // the progress: 100 to 0 over the duration, then the toast closes
        let elapsed = now.saturating_duration_since(shown.started).as_secs_f32() * 1000.;
        let progress = if self.toast.exiting {
            // the leaving card keeps its last progress
            (1. - (elapsed / toast.duration as f32).min(1.)).max(0.)
        } else {
            1. - (elapsed / toast.duration as f32).min(1.)
        };
        if !self.toast.exiting && progress <= 0. && self.toast.store.visible {
            let this = cx.entity().downgrade();
            cx.defer(move |cx| {
                let _ = this.update(cx, |root, cx| root.toast_close(version, cx));
            });
        }
        window.request_animation_frame();
        let t = self.toast.motion.value(now);
        let (y, scale) = if self.toast.exiting {
            (10. * (1. - t), 0.985 + 0.015 * t)
        } else {
            (18. * (1. - t), 0.96 + 0.04 * t)
        };
        if !self.toast.exiting && !self.toast.motion.running(now) && t <= 0. {
            return None;
        }

        let this = cx.entity().downgrade();
        let close = {
            let this = this.clone();
            move || {
                let this = this.clone();
                Handler::new(move |_, cx| {
                    let _ = this.update(cx, |root, cx| root.toast_close(version, cx));
                })
            }
        };
        let sizes = Sizes::of(window);
        let media_size = sizes.picture();
        let viewport = window.viewport_size();
        let viewport_w = f32::from(viewport.width);
        let card_w = if viewport_w <= 720. {
            viewport_w - theme::spacing(6.)
        } else {
            sizes.toast.min(viewport_w - theme::spacing(12.))
        };
        let scale_factor = window.scale_factor();

        // the media: the picture, or the fallback icon
        let picture = toast
            .image_url
            .as_deref()
            .map(|url| cover(url, media_size, window));
        let media: AnyElement = match picture.as_ref().and_then(|a| a.image()) {
            Some(image) => img(ImageSource::Render(image))
                .size(px(media_size))
                .rounded(px(6.))
                .into_any_element(),
            // a failed picture: the fallback; while loading, an empty box
            None if picture.as_ref().is_some_and(|a| !a.is_failed()) => {
                div().size(px(media_size)).into_any_element()
            }
            None => {
                let glyph = (media_size * 0.57).round();
                let symbol = match toast.fallback_visual {
                    FallbackVisual::Settings => icon("gear", glyph, white(0.5)),
                    FallbackVisual::Downloads => icon("download-simple", glyph, white(0.5)),
                    // the Hydra icon at opacity 0.5
                    FallbackVisual::Hydra => icon("hydra-icon", glyph, white(0.5)),
                };
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(media_size))
                    .rounded(px(6.))
                    .bg(white(0.06))
                    .child(symbol)
                    .into_any_element()
            }
        };

        // the accent's radial gradient over the padding box (its height is
        // the last frame's)
        let card_h = super::fx::bounds(CONTAINER_PROBE)
            .map_or(media_size + 2. * sizes.gap, |rect| {
                f32::from(rect.size.height)
            });
        let accent = toast
            .color
            .as_deref()
            .and_then(parse_color)
            .map(|(r, g, b)| {
                let (w, h) = (
                    (card_w * scale_factor).round() as u32,
                    (card_h * scale_factor).round() as u32,
                );
                art::art(&format!("toast-accent:{r},{g},{b}:{w}x{h}"), move |_| {
                    Some(accent_gradient(r, g, b, w, h, scale_factor))
                })
            });

        // the Menu button runs the action, from anywhere on the page
        if let Some(action) = &toast.action
            && !self.toast.exiting
            && nav::active_layer_id().as_deref() == Some(nav::layout::BIG_PICTURE_APP_LAYER_ID)
        {
            let (run, close) = (action.on_click.clone(), close());
            let mut actions = nav::ScreenActionSet::default();
            actions.press.start = Some(ScreenActionDefinition::Handler(Handler::new(
                move |window, cx| {
                    (run.0)(window, cx);
                    (close.0)(window, cx);
                },
            )));
            nav::screen_actions("toast", actions);
        }
        let text = div()
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(4.))
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .text_color(theme::primary())
                    .text_size(px(sizes.toast_title))
                    .line_height(px(sizes.toast_title * 1.3))
                    .font_weight(FontWeight::BOLD)
                    .line_clamp(2)
                    .child(super::exact(&toast.title)),
            )
            .children(toast.message.clone().filter(|m| !m.is_empty()).map(|m| {
                div()
                    .text_color(theme::text())
                    .text_size(px(sizes.small))
                    .line_height(px(sizes.small * 1.35))
                    .opacity(0.65)
                    .line_clamp(3)
                    .child(super::exact(&m))
            }));
        let action = toast.action.clone().map(|action| {
            let run = action.on_click.clone();
            let close = close();
            div()
                .id("big-picture-toast-action")
                .flex()
                .flex_none()
                .items_center()
                .gap(px(10.))
                .mt(px(sizes.gap / 2.))
                .text_color(theme::text())
                .text_size(px(sizes.small))
                .line_height(px(sizes.small * 1.6))
                .cursor_pointer()
                .hover(|s| s.text_color(white(1.)))
                .on_click(move |_, window, cx| {
                    (run.0)(window, cx);
                    (close.0)(window, cx);
                })
                .child(pad_glyph(Pad::Menu, &sizes))
                .child(super::exact(&action.label))
        });
        let text = text.children(action.map(|action| div().flex().child(action)));
        let close_button = {
            let close = close();
            let hovered = self.toast.hovered_close && crate::big_picture::nav::pointer_events();
            let this = this.clone();
            div()
                .id("big-picture-toast-close")
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(36.))
                .rounded(px(4.))
                .when(hovered, |d| d.bg(white(0.08)))
                .transitions(|t| t.bg(css(200, crate::theme::ease)))
                .cursor_pointer()
                .on_hover(move |hovered, _, cx| {
                    let hovered = *hovered;
                    let _ = this.update(cx, |root, cx| {
                        root.toast.hovered_close = hovered;
                        cx.notify();
                    });
                })
                .on_click(move |_, window, cx| (close.0)(window, cx))
                .child(icon("x", 18., white(if hovered { 0.8 } else { 0.5 })))
        };
        let content = div()
            .relative()
            .flex()
            .items_center()
            .gap(px(sizes.gap))
            .p(px(sizes.gap))
            .child(
                div()
                    .flex_none()
                    .size(px(media_size))
                    .overflow_hidden()
                    .rounded(px(6.))
                    .child(media),
            )
            .child(text)
            .child(close_button);
        // the toast's text is drawn grayscale
        let card = div()
            .id("big-picture-toast")
            .grayscale_text()
            .relative()
            .w(px(card_w))
            .overflow_hidden()
            .rounded(px(theme::spacing(3.)))
            .border_t_1()
            .border_color(theme::secondary_border())
            .bg(rgba8(14, 14, 14, 1.))
            .shadow(vec![
                gpui::BoxShadow::new(px(0.), px(4.), black(0.25)).blur_radius(px(8. / 2.)),
            ])
            .children(accent.and_then(|a| a.image()).map(|image| {
                img(ImageSource::Render(image))
                    .absolute()
                    .left_0()
                    .top_0()
                    .w(px(card_w))
                    .h(px(card_h))
                    .rounded_t(px(theme::spacing(3.) - 1.))
                    .rounded_b(px(theme::spacing(3.)))
            }))
            .child(content)
            .child(
                // the progress bar
                div()
                    .absolute()
                    .left_0()
                    .bottom_0()
                    .w_full()
                    .h(px(4.))
                    .child(
                        div()
                            .h_full()
                            .w_full()
                            .bg(rgba8(0xce, 0xce, 0xce, 1.))
                            .transform(
                                ElementTransform::scale_xy(progress.max(0.), 1.)
                                    .origin(px(0.), gpui::relative(0.5)),
                            ),
                    ),
            );
        Some(
            div()
                .absolute()
                .right(px(theme::spacing(6.)))
                .bottom(px(theme::spacing(6.)))
                .flex()
                .justify_end()
                .child(super::fx::probe(CONTAINER_PROBE))
                .child(
                    div()
                        .id(SharedString::from(format!("toast-{version}")))
                        .opacity(t)
                        .when(t < 1., |d| d.opacity_group())
                        .transform(ElementTransform::translate(px(0.), px(y)).then_scale(scale))
                        .child(card),
                )
                .into_any_element(),
        )
    }
}

#[allow(dead_code)]
fn _rgba(_: Rgba) {}
