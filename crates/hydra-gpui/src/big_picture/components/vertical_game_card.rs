//! A 268/400 cover with its sheen, the title, subtitle and achievement
//! progress, and an action that slides in while the card is lit (hover,
//! focus, or forced lit).
//!
//! The card is presentational: the caller wraps it in its focus item and
//! says whether it is lit and shows the focus ring. Every change of the
//! lit state animates with the card's transitions
//! (background / border 200ms ease-in-out, the sheen's opacity and
//! translate 300ms ease, the body's padding and the action's width and
//! opacity 200ms ease-in-out); hover lights it through a group.

use std::sync::Arc;

use gpui::{
    AnyElement, FontWeight, ImageSource, InteractiveElement, IntoElement, ObjectFit, ParentElement,
    RenderImage, Rgba, SharedString, Styled, StyledImage, Window, div, img, prelude::*, px,
};

use super::{css, icon};
use crate::big_picture::nav;
use crate::big_picture::pages::library::art::{self, Made, Premul};
use crate::big_picture::theme;
use crate::theme::white;

/// What the cover shows.
pub enum Cover {
    /// The cover picture, already fitted to the cover box (see
    /// [`cover_art`]).
    Image(Arc<RenderImage>),
    /// The caller's element, laid over the cover box.
    Media(AnyElement),
    /// The picture is still loading: the cover's `--surface` only.
    Loading,
    /// The placeholder (no picture).
    Placeholder,
}

pub struct VerticalGameCard {
    /// The element id; the card's parts derive theirs from it.
    pub id: SharedString,
    /// The card's border-box width (`width: 100%` of its parent).
    pub width: f32,
    pub cover: Cover,
    pub cover_overlay: Option<AnyElement>,
    pub title: SharedString,
    pub subtitle: SharedString,
    /// The progress's label and value (0..=1).
    pub progress: Option<(SharedString, f32)>,
    /// The progress's color (`--alert` by default).
    pub progress_color: Rgba,
    pub action: Option<AnyElement>,
    /// Lit without the mouse: the focus inside, focused in gamepad mode, or
    /// forced lit.
    pub lit: bool,
    /// Focus-visible: the 2px primary outline.
    pub focus_visible: bool,
    /// The cover's height from its aspect ratio in 1/64 px (519.39px for a
    /// 350px card) instead of a whole pixel (the profile's library row).
    pub fractional_cover: bool,
    /// How visible the part under the cover is.
    pub body_opacity: f32,
}

impl VerticalGameCard {
    pub fn new(
        id: impl Into<SharedString>,
        width: f32,
        title: impl Into<SharedString>,
        subtitle: impl Into<SharedString>,
    ) -> Self {
        VerticalGameCard {
            id: id.into(),
            width,
            cover: Cover::Placeholder,
            cover_overlay: None,
            title: title.into(),
            subtitle: subtitle.into(),
            progress: None,
            progress_color: theme::alert(),
            action: None,
            lit: false,
            focus_visible: false,
            fractional_cover: false,
            body_opacity: 1.,
        }
    }

    pub fn body_opacity(mut self, opacity: f32) -> Self {
        self.body_opacity = opacity;
        self
    }

    pub fn fractional_cover(mut self, on: bool) -> Self {
        self.fractional_cover = on;
        self
    }

    pub fn cover(mut self, cover: Cover) -> Self {
        self.cover = cover;
        self
    }

    pub fn cover_overlay(mut self, el: AnyElement) -> Self {
        self.cover_overlay = Some(el);
        self
    }

    pub fn progress(mut self, label: impl Into<SharedString>, value: f32) -> Self {
        self.progress = Some((label.into(), value));
        self
    }

    pub fn progress_color(mut self, color: Rgba) -> Self {
        self.progress_color = color;
        self
    }

    pub fn action(mut self, el: AnyElement) -> Self {
        self.action = Some(el);
        self
    }

    pub fn lit(mut self, lit: bool) -> Self {
        self.lit = lit;
        self
    }

    pub fn focus_visible(mut self, visible: bool) -> Self {
        self.focus_visible = visible;
        self
    }

    /// The cover box in CSS px: inside the 1px border, 268/400.
    pub fn cover_size(width: f32) -> (f32, f32) {
        let w = width - 2.;
        (w, w * 400. / 268.)
    }

    pub fn render(self, window: &mut Window) -> AnyElement {
        let scale = window.scale_factor();
        let id = self.id.clone();
        let group: SharedString = format!("{id}-vgc").into();
        let hover = nav::pointer_events();
        let lit = self.lit;
        let (cover_w, cover_h) = Self::cover_size(self.width);
        let ease_in_out = || css(200, crate::theme::ease_in_out);
        let ease = || css(300, crate::theme::ease);
        let part = |name: &str| SharedString::from(format!("{id}-{name}"));

        let has_progress = self
            .progress
            .as_ref()
            .is_some_and(|(_, value)| !value.is_nan());
        let value = self
            .progress
            .as_ref()
            .map(|(_, v)| v.clamp(0., 1.))
            .unwrap_or(0.);
        let completed = has_progress && value >= 1.;

        let cover_media: Option<AnyElement> = match self.cover {
            Cover::Image(image) => Some(
                img(ImageSource::Render(image))
                    .absolute()
                    .inset_0()
                    .size_full()
                    .rounded(px(theme::SPACING_UNIT))
                    .object_fit(ObjectFit::Fill)
                    .into_any_element(),
            ),
            Cover::Media(el) => Some(el),
            Cover::Loading => None,
            Cover::Placeholder => Some(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(theme::SPACING_UNIT))
                    .bg(theme::secondary())
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(px(theme::SPACING_UNIT))
                            .bg(gpui::linear_gradient(
                                180.,
                                gpui::linear_color_stop(white(0.08), 0.),
                                gpui::linear_color_stop(white(0.02), 1.),
                            )),
                    )
                    .into_any_element(),
            ),
        };

        // the sheen: 172% tall, translateY(-36%) -> (-20%), opacity .5 -> 1
        let sheen_h = cover_h * 1.72;
        let sheen = sheen(
            (cover_w * scale).round() as u32,
            (sheen_h * scale).round() as u32,
        )
        .image()
        .map(|image| {
            div()
                .id(part("sheen"))
                .absolute()
                .left_0()
                .w(px(cover_w))
                .h(px(sheen_h))
                .top(px(-sheen_h * 0.36))
                .opacity(0.5)
                .when(lit, |d| d.top(px(-sheen_h * 0.2)).opacity(1.))
                .when(hover, |d| {
                    d.group_hover(group.clone(), |s| s.top(px(-sheen_h * 0.2)).opacity(1.))
                })
                .transitions(|t| t.top(ease()).opacity(ease()))
                .child(
                    img(ImageSource::Render(image))
                        .size_full()
                        .object_fit(ObjectFit::Fill),
                )
        });

        let color = self.progress_color;
        let label_color = crate::theme::mix(color, white(1.), 0.3);
        let shine = completed.then(|| {
            // the completed shine: 1.7s cubic-bezier(0.4, 0, 0.2, 1),
            // looping; the timing function runs per keyframe interval
            window.request_animation_frame();
            let ease = |t: f32| crate::theme::cubic_bezier(0.4, 0., 0.2, 1., t);
            let p = ((crate::big_picture::motion::clock_ms() % 1700.) / 1700.) as f32;
            let opacity = if p < 0.14 {
                0.5 * ease(p / 0.14)
            } else if p < 0.82 {
                0.5
            } else {
                0.5 * (1. - ease((p - 0.82) / 0.18))
            };
            let w = 100. * 0.62;
            shine((w * scale).round() as u32, (4. * scale).round() as u32)
                .image()
                .map(|image| {
                    img(ImageSource::Render(image))
                        .absolute()
                        .top_0()
                        .left(px(-w + 2.62 * w * ease(p)))
                        .w(px(w))
                        .h(px(4.))
                        .rounded_full()
                        .opacity(opacity)
                        .object_fit(ObjectFit::Fill)
                })
        });
        let progress_label = self
            .progress
            .as_ref()
            .map(|(label, _)| label.clone())
            .unwrap_or_else(|| "0/0".into());
        let progress_row = div()
            .flex()
            .items_center()
            .gap(px(theme::spacing(2.)))
            .when(!has_progress, |d| d.invisible())
            .child(
                div()
                    .flex()
                    .items_center()
                    .min_w_0()
                    .overflow_hidden()
                    .gap(px(theme::SPACING_UNIT))
                    .text_color(label_color)
                    .whitespace_nowrap()
                    .text_size(px(14.))
                    .line_height(theme::normal_line_height(14.))
                    .child(icon(
                        if completed {
                            "sparkle-fill"
                        } else {
                            "trophy-fill"
                        },
                        16.,
                        label_color,
                    ))
                    .child(progress_label),
            )
            .child(
                div()
                    .relative()
                    .flex_none()
                    .w(px(100.))
                    .h(px(4.))
                    .rounded_full()
                    .overflow_hidden()
                    .bg(theme::with_alpha(color, color.alpha * 0.2))
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .left_0()
                            .w(px(100. * value))
                            .rounded_full()
                            .bg(color),
                    )
                    .children(shine.flatten()),
            );

        let text = |s: SharedString, weight: FontWeight, color: Rgba| {
            div()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(14.))
                .line_height(theme::normal_line_height(14.))
                .font_weight(weight)
                .text_color(color)
                .child(s)
        };
        let action = self.action.map(|action| {
            // the action: max-width 0 -> 44px, opacity 0 -> 1
            div()
                .id(part("action"))
                .relative()
                .flex_none()
                .h(px(44.))
                .overflow_hidden()
                .w(px(0.))
                .opacity(0.)
                .when(lit, |d| d.w(px(44.)).opacity(1.))
                .when(hover, |d| {
                    d.group_hover(group.clone(), |s| s.w(px(44.)).opacity(1.))
                })
                .transitions(|t| t.w(ease_in_out()).opacity(ease_in_out()))
                .child(div().absolute().top_0().left_0().child(action))
        });
        let body = div()
            .id(part("body"))
            .opacity(self.body_opacity)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(theme::spacing(2.)))
            .w_full()
            .min_w_0()
            .pb(px(theme::spacing(2.)))
            .px(px(0.))
            .when(lit, |d| d.px(px(theme::spacing(2.))))
            .when(hover, |d| {
                d.group_hover(group.clone(), |s| s.px(px(theme::spacing(2.))))
            })
            .transitions(|t| t.px(ease_in_out()))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .gap(px(theme::spacing(2.)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .gap(px(theme::SPACING_UNIT))
                            .child(text(self.title.clone(), FontWeight::BOLD, theme::text()))
                            .child(text(
                                self.subtitle.clone(),
                                FontWeight::NORMAL,
                                theme::text_secondary(),
                            )),
                    )
                    .child(progress_row),
            )
            .children(action);

        let lit_card = |s: gpui::StyleRefinement| {
            s.bg(theme::surface())
                .border_color(theme::secondary_border())
        };
        div()
            .id(id.clone())
            .group(group.clone())
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(theme::spacing(2.)))
            .w(px(self.width))
            .rounded(px(theme::spacing(2.)))
            .border_1()
            .border_color(gpui::transparent_black())
            .when(lit, |d| {
                d.bg(theme::surface())
                    .border_color(theme::secondary_border())
            })
            .when(hover, |d| d.hover(lit_card))
            .transitions(|t| t.bg(ease_in_out()).border_color(ease_in_out()))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .w(px(cover_w))
                    .map(|d| {
                        if self.fractional_cover {
                            d.aspect_ratio(crate::big_picture::pages::screenshots::exact_ratio(
                                cover_w, cover_h,
                            ))
                        } else {
                            d.h(px(cover_h))
                        }
                    })
                    .rounded(px(theme::SPACING_UNIT))
                    .overflow_hidden()
                    .bg(theme::surface())
                    .children(cover_media)
                    .children(sheen)
                    .when_some(self.cover_overlay, |d, overlay| {
                        d.child(div().absolute().inset_0().child(overlay))
                    }),
            )
            .child(body)
            // `outline-color 0.2s ease-in-out` from `currentColor`
            .child(super::outline_transition(
                part("outline"),
                self.focus_visible,
                (2., 3., theme::spacing(2.), 0.),
                theme::text(),
                theme::primary(),
                200,
            ))
            .into_any_element()
    }
}

/// The cover picture at `url` fitted to a cover box of `w` x `h` CSS px
/// (`object-fit: cover`), with its dominant color.
pub fn cover_art(url: &str, w: f32, h: f32, scale: f32) -> art::Art {
    cover_art_phased(url, w, h, scale, (0., 0.))
}

fn cover_art_phased(url: &str, w: f32, h: f32, scale: f32, (fx, fy): (f32, f32)) -> art::Art {
    let fit = CoverFit::new(
        f64::from(fx),
        f64::from(fy),
        f64::from(w * scale),
        f64::from(h * scale),
    );
    let (ow, oh) = fit.output;
    let slot = format!("{:.2}x{:.2}:{url}", w * scale, h * scale);
    let key = format!("bp-cover:{ow}x{oh}@{fx:.3},{fy:.3}:{slot}");
    let art = art::picture(&key, url, move |image| Made {
        color: hydra_core::dominant_color::dominant_color(&image),
        image: fit.fill(&image),
    });
    LAST_COVER.with(|last| {
        let mut last = last.borrow_mut();
        match &art {
            art::Art::Ready { .. } => {
                if last.get(&slot) != Some(&key) {
                    last.insert(slot, key);
                }
                art
            }
            // the previous phase's picture while this one is made
            art::Art::Loading => last
                .get(&slot)
                .and_then(|previous| art::peek(previous))
                .filter(|previous| matches!(previous, art::Art::Ready { .. }))
                .unwrap_or(art),
            art::Art::Failed => art,
        }
    })
}

/// A box origin's fraction of a device pixel (x, y).
type Phase = (f32, f32);

thread_local! {
    /// The key of the last ready picture per url and box, shown while
    /// another phase of it is resampled (a scroll moves the box by a
    /// fraction).
    static LAST_COVER: std::cell::RefCell<std::collections::HashMap<String, String>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
    /// Per url and box: the phase drawn and the one last seen. A phase is
    /// taken once it holds for two frames, so a box that slides (a scroll,
    /// a carousel) keeps its picture until it rests.
    static COVER_PHASE: std::cell::RefCell<std::collections::HashMap<String, (Phase, Phase)>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// [`cover_art`] for a box whose unsnapped origin in the window is
/// `origin` (CSS px, last frame's layout; `None`: on a whole pixel). The
/// box and the picture's destination rect snap to device pixels in the
/// window, so the picture's rows depend on that origin's fraction.
pub fn cover_art_at(
    url: &str,
    w: f32,
    h: f32,
    window: &mut gpui::Window,
    origin: Option<(f32, f32)>,
) -> art::Art {
    let scale = window.scale_factor();
    // the fraction of a device pixel, in 1/64ths
    let phase = |v: f32| (((v * scale).rem_euclid(1.) * 64.).round() / 64.) % 1.;
    let slot = format!("{:.2}x{:.2}:{url}", w * scale, h * scale);
    let (fx, fy) = match origin {
        None => (0., 0.),
        Some((x, y)) => {
            let seen = (phase(x), phase(y));
            COVER_PHASE.with(|phases| {
                let mut phases = phases.borrow_mut();
                let entry = phases.entry(slot.clone()).or_insert((seen, seen));
                if entry.1 == seen {
                    entry.0 = seen;
                } else {
                    entry.1 = seen;
                    window.request_animation_frame();
                }
                entry.0
            })
        }
    };
    cover_art_phased(url, w, h, scale, (fx, fy))
}

/// `object-fit: cover` (centred) of a box `box_w` x `box_h` device px whose
/// top left is `(fx, fy)` past a whole pixel: the box and the picture's
/// destination rect are pixel-snapped (ties up), the whole picture is drawn
/// into its snapped rect (a scale per axis), sampled as
/// [`art::chromium_resample`].
#[derive(Clone, Copy)]
struct CoverFit {
    fx: f64,
    fy: f64,
    box_w: f64,
    box_h: f64,
    /// The snapped box's size: the picture made.
    output: (u32, u32),
}

impl CoverFit {
    fn new(fx: f64, fy: f64, box_w: f64, box_h: f64) -> Self {
        let round = |v: f64| (v + 0.5).floor();
        let output = (
            ((round(fx + box_w) - round(fx)) as u32).max(1),
            ((round(fy + box_h) - round(fy)) as u32).max(1),
        );
        CoverFit {
            fx,
            fy,
            box_w,
            box_h,
            output,
        }
    }

    fn fill(&self, image: &image::DynamicImage) -> image::RgbaImage {
        let source = image.to_rgba8();
        let (iw, ih) = (
            f64::from(source.width().max(1)),
            f64::from(source.height().max(1)),
        );
        let scale = (self.box_w / iw).max(self.box_h / ih);
        let round = |v: f64| (v + 0.5).floor();
        let (dx, dy) = (
            self.fx + (self.box_w - iw * scale) / 2.,
            self.fy + (self.box_h - ih * scale) / 2.,
        );
        let (l, t) = (round(dx), round(dy));
        let (r, b) = (round(dx + iw * scale), round(dy + ih * scale));
        let (sx, sy) = (((r - l) / iw).max(1e-6), ((b - t) / ih).max(1e-6));
        // the output's top left is the snapped box's
        let (left, top) = (round(self.fx), round(self.fy));
        // a crop is sampled without mips (`art::chromium_mip_level`)
        let crop = art::cover_source_rect(iw, ih, self.box_w, self.box_h);
        art::chromium_resample_src(
            &source,
            self.output.0,
            self.output.1,
            (sx, sy),
            (left - l) / sx,
            (top - t) / sy,
            Some(crop),
        )
    }
}

/// The cover's sheen: `linear-gradient(35deg, ...)`.
fn sheen(w: u32, h: u32) -> art::Art {
    art::art(&format!("bp-card-sheen:{w}x{h}"), move |_| {
        let stops = [
            (Premul::rgba(0, 0, 0, 0.1), 0.),
            (Premul::rgba(0, 0, 0, 0.07), 0.515),
            (Premul::rgba(255, 255, 255, 0.15), 0.64),
            (Premul::rgba(255, 255, 255, 0.1), 1.),
        ];
        Some(Made::from(art::linear_gradient_image(
            w,
            h,
            35.,
            &stops,
            &[None, None, None],
        )))
    })
}

/// The completed track's shine (`100deg`, 62% of the track wide).
fn shine(w: u32, h: u32) -> art::Art {
    art::art(&format!("bp-card-shine:{w}x{h}"), move |_| {
        let stops: Vec<art::Stop> = [
            (0., 0.),
            (0.03, 0.10),
            (0.08, 0.26),
            (0.16, 0.40),
            (0.25, 0.50),
            (0.16, 0.60),
            (0.08, 0.74),
            (0.03, 0.90),
            (0., 1.),
        ]
        .iter()
        .map(|(a, p)| (Premul::rgba(255, 255, 255, *a), *p))
        .collect();
        Some(Made::from(art::linear_gradient_image(
            w, h, 100., &stops, &[None; 8],
        )))
    })
}
