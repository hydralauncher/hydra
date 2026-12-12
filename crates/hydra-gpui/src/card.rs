//! One library card.
//!
//! The cover, sheen and fades are painted in canvases with `paint_image` /
//! `paint_quad`; the badges and text are ordinary divs. Effects GPUI CE lacks
//! are drawn another way:
//! - `transform: scale(1.02)` on hover: an element transform around the
//!   card's center (everything on it scales, as in CSS);
//! - `backdrop-filter: blur(8px)` on badges: the matching slice of a
//!   pre-blurred copy of the cover (`paint_image` with the cover's bounds,
//!   clipped and rounded to the badge);
//! - the 4-stop 35deg sheen, the platinum bar and the conic rainbow borders:
//!   CPU-rendered textures (gradients.rs).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    Bounds, BoxShadow, Corners, Div, FontWeight, IntoElement, PaintQuad, ParentElement, Pixels,
    RenderImage, SharedString, Styled, canvas, div, img, point, prelude::*, px, size, svg,
};

use crate::assets::icon;
use crate::data::{ArtMode, CardInfo};
use crate::gradients::{GradientCache, paint_vertical};
use crate::images::Art;
use crate::theme::{self, black, hex, rgba8, white};

pub struct CardArt<'a> {
    pub mode: ArtMode,
    pub art: Option<&'a Art>,
    pub placeholder: Option<Arc<RenderImage>>,
    /// An animated cover playing (its frames and the one due), drawn in
    /// place of the still.
    pub playing: Option<(Arc<RenderImage>, usize)>,
}

/// The cards' bar widths easing (0.3s ease) when a value changes on screen;
/// a bar seen for the first time starts at its value.
#[derive(Default)]
pub struct BarTweens {
    map: RefCell<std::collections::HashMap<String, crate::theme::Tween>>,
    running: Cell<bool>,
}

impl BarTweens {
    pub fn value(&self, key: String, target: f32) -> f32 {
        let now = std::time::Instant::now();
        let mut map = self.map.borrow_mut();
        let t = map
            .entry(key)
            .or_insert_with(|| crate::theme::Tween::new(target, 300.0, crate::theme::ease));
        if t.target() != target {
            t.set(target, now);
        }
        if t.running(now) {
            self.running.set(true);
        }
        t.value(now)
    }

    /// Whether a bar eased this frame (reset after reading).
    pub fn take_running(&self) -> bool {
        self.running.replace(false)
    }
}

pub struct CardCtx<'a> {
    /// the bars' easing widths
    pub bars: &'a BarTweens,
    pub grads: &'a Rc<RefCell<GradientCache>>,
    pub sheen: Arc<RenderImage>,
    pub emulator: Option<Arc<RenderImage>>,
    pub installed_label: &'a SharedString,
    pub scale_factor: f32,
    /// `--native-backdrop`: GPUI CE's own backdrop_blur(8px) on every badge.
    pub native_backdrop: bool,
    /// A drag's source card: how far its art has gone gray (0..1).
    pub gray: f32,
    /// A drag overlay's clip radius (its `overflow: hidden` corners).
    pub radius: Option<f32>,
}

/// The cover's window bounds, shared from the media canvas to the badges.
pub(crate) type CoverBounds = Rc<Cell<Option<Bounds<Pixels>>>>;

use crate::geom::{contain_fit, cover_fit, image_aspect, radii, scaled};

/// A badge with `backdrop-filter: blur(8px)` drawn from the pre-blurred cover,
/// `rgba(0,0,0,.4)`, a 1px white .15 border and `0 2px 4px rgba(0,0,0,.2)`.
pub(crate) fn frost_badge(
    frost: Option<Arc<RenderImage>>,
    cover: CoverBounds,
    native: bool,
) -> Div {
    let frost = if native { None } else { frost };
    div()
        .relative()
        .flex_none()
        .rounded(px(4.))
        .shadow(vec![
            BoxShadow::new(px(0.), px(2.), black(0.2)).blur_radius(px(4.)),
        ])
        // GPUI CE's real backdrop filter (each one blurs a full-window snapshot).
        .when(native, |d| d.backdrop_blur(px(8.)))
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    if let (Some(frost), Some(cover)) = (frost, cover.get()) {
                        let _ = window.paint_image(bounds, cover, radii(4.), 0.0, frost, 0, false);
                    }
                    window.paint_quad(
                        PaintQuad::new(bounds)
                            .background(black(0.4))
                            .border_widths(gpui::Edges::all(px(1.)))
                            .border_color(white(0.15))
                            .corner_radii(radii(4.)),
                    );
                },
            )
            .absolute()
            // inset 0: the padding box (size_full would be the content box).
            .inset_0(),
        )
}

/// div.library-game-card__playtime: the frosted badge, or a theme's own look
/// when it restyles the badge's background or border (the frost and the
/// painted border give way to it).
fn playtime_badge(frost: Option<Arc<RenderImage>>, cover: CoverBounds, native: bool) -> Div {
    use crate::custom_theme::{apply, slot};
    let s = slot::LIBRARY_CARD_PLAYTIME;
    if !apply::has_background(s) && !apply::has_border(s) {
        return apply::surface(frost_badge(frost, cover, native), s, 4.);
    }
    div()
        .relative()
        .flex_none()
        .rounded(px(4.))
        .shadow(vec![
            BoxShadow::new(px(0.), px(2.), black(0.2)).blur_radius(px(4.)),
        ])
        .when(native, |d| d.backdrop_blur(px(8.)))
        .bg(black(0.4))
        .map(|d| apply::surface(d, s, 4.))
        // the native 1px border, outside the layout as the painted one is
        .when(!apply::has_border(s), |d| {
            d.child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(white(0.15)),
            )
        })
}

/// .library-game-card__platform-badge: a 1px conic rainbow border around #1c1c1c.
pub(crate) fn rainbow_badge(grads: Rc<RefCell<GradientCache>>, scale: f32) -> Div {
    div()
        .relative()
        .flex_none()
        .h(px(24.))
        .rounded(px(6.))
        .shadow(vec![
            BoxShadow::new(px(0.), px(2.), black(0.25)).blur_radius(px(4.)),
        ])
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    let w = (f32::from(bounds.size.width) * scale).round().max(1.0) as u32;
                    let h = (f32::from(bounds.size.height) * scale).round().max(1.0) as u32;
                    let ring = grads.borrow_mut().rainbow(w, h);
                    let _ = window.paint_image(bounds, bounds, radii(6.), 0.0, ring, 0, false);
                    let inner = Bounds {
                        origin: point(bounds.origin.x + px(1.), bounds.origin.y + px(1.)),
                        size: size(bounds.size.width - px(2.), bounds.size.height - px(2.)),
                    };
                    window.paint_quad(
                        PaintQuad::new(inner)
                            .background(hex(0x1c1c1c))
                            .corner_radii(radii(5.)),
                    );
                },
            )
            .absolute()
            .inset_0(),
        )
}

/// What a card's media canvas paints, and again in gray over it for a
/// drag's source card.
#[derive(Clone)]
struct MediaPaint {
    mode: ArtMode,
    image: Option<Arc<RenderImage>>,
    frame: usize,
    backdrop: Option<Arc<RenderImage>>,
    placeholder: Option<Arc<RenderImage>>,
}

impl MediaPaint {
    /// The cover, the placeholder or the classics framing in `bounds`.
    fn paint(
        &self,
        window: &mut gpui::Window,
        bounds: Bounds<Pixels>,
        r: Corners<Pixels>,
        grayscale: bool,
    ) {
        let (mode, frame) = (self.mode, self.frame);
        let (image, backdrop, placeholder) = (
            self.image.clone(),
            self.backdrop.clone(),
            self.placeholder.clone(),
        );
        match mode {
            ArtMode::Cover => {
                if let Some(image) = image {
                    let _ = window.paint_image(bounds, bounds, r, 0.0, image, frame, grayscale);
                } else if let Some(ph) = placeholder {
                    let fit = cover_fit(bounds, image_aspect(&ph));
                    let _ = window.paint_image(bounds, fit, r, 0.0, ph, 0, grayscale);
                }
            }
            ArtMode::Contain => {
                window.paint_quad(
                    PaintQuad::new(bounds)
                        .background(hex(0x0a0a0a))
                        .corner_radii(r),
                );
                match (image, placeholder) {
                    (Some(image), _) => {
                        let fit = contain_fit(bounds, image_aspect(&image));
                        let _ = window.paint_image(bounds, fit, r, 0.0, image, frame, grayscale);
                    }
                    (None, Some(ph)) => {
                        let fit = cover_fit(bounds, image_aspect(&ph));
                        let _ = window.paint_image(bounds, fit, r, 0.0, ph, 0, grayscale);
                    }
                    _ => {}
                }
            }
            ArtMode::Classics => {
                window.paint_quad(
                    PaintQuad::new(bounds)
                        .background(hex(0x0a0a0a))
                        .corner_radii(r),
                );
                // blur(16px) saturate(1.1), scale(1.25), opacity 0.65 (baked in)
                if let Some(backdrop) = backdrop {
                    let fit = scaled(cover_fit(bounds, image_aspect(&backdrop)), 1.25);
                    let _ = window.paint_image(bounds, fit, r, 0.0, backdrop, 0, grayscale);
                }
                if let Some(image) = image {
                    let boxed = scaled(bounds, 0.8);
                    let fit = contain_fit(boxed, image_aspect(&image));
                    window.paint_drop_shadows(
                        fit,
                        radii(4.),
                        0.0,
                        &[
                            BoxShadow::new(px(0.), px(11.), black(0.05)).blur_radius(px(7.)),
                            BoxShadow::new(px(0.), px(5.), black(0.09)).blur_radius(px(5.)),
                            BoxShadow::new(px(0.), px(1.), black(0.1)).blur_radius(px(3.)),
                        ],
                    );
                    let _ = window.paint_image(fit, fit, radii(4.), 0.0, image, 0, grayscale);
                    window.paint_quad(
                        PaintQuad::new(fit)
                            .background(white(0.0))
                            .border_widths(gpui::Edges::all(px(1.)))
                            .border_color(white(0.12))
                            .corner_radii(radii(4.)),
                    );
                }
            }
            ArtMode::None => {
                // __cover-placeholder: 90deg .08 / .04 / .08 white
                let half = Bounds {
                    origin: bounds.origin,
                    size: size(bounds.size.width / 2.0, bounds.size.height),
                };
                let right = Bounds {
                    origin: point(bounds.origin.x + bounds.size.width / 2.0, bounds.origin.y),
                    size: half.size,
                };
                let g = |a: f32, b: f32| {
                    gpui::linear_gradient(
                        90.0,
                        gpui::linear_color_stop(white(a), 0.0),
                        gpui::linear_color_stop(white(b), 1.0),
                    )
                    .color_space(gpui::ColorSpace::Srgb)
                };
                window.paint_quad(PaintQuad::new(half).background(g(0.08, 0.04)).corner_radii(
                    Corners {
                        top_left: r.top_left,
                        bottom_left: r.bottom_left,
                        ..Default::default()
                    },
                ));
                window.paint_quad(
                    PaintQuad::new(right)
                        .background(g(0.04, 0.08))
                        .corner_radii(Corners {
                            top_right: r.top_right,
                            bottom_right: r.bottom_right,
                            ..Default::default()
                        }),
                );
            }
        }
    }
}

/// A card at `slot` (left, top, width, height) inside the scroll area, scaled
/// by `s` (1 -> 1.02 on hover) with the sheen at `sheen_t` (0 -> 1).
pub fn card(
    index: usize,
    info: &CardInfo,
    slot: (f32, f32, f32, f32),
    s: f32,
    sheen_t: f32,
    art: CardArt,
    ctx: &CardCtx,
) -> gpui::Div {
    let (x, y, w, h) = slot;
    let (bx, by, bw, bh) = (x, y, w, h);
    let cover_bounds: CoverBounds = Rc::new(Cell::new(None));
    let narrow_140 = w <= 140.0;
    let narrow_200 = w <= 200.0;
    let narrow_260 = w <= 260.0;
    let native = ctx.native_backdrop;
    let mode = art.mode;
    let frost = if mode == ArtMode::Cover {
        art.art.and_then(|a| a.frost.clone())
    } else {
        None
    };

    // ---- media: shadow, cover / placeholder, classics framing
    let media_radius;
    let gray_paint;
    let media = {
        let cover_bounds = cover_bounds.clone();
        // the still, or the playing animation's frame
        let (image, frame) = match art.playing.clone() {
            Some((image, frame)) => (Some(image), frame),
            None => (art.art.map(|a| a.image.clone()), 0),
        };
        let backdrop = art.art.and_then(|a| a.backdrop.clone());
        let placeholder = art.placeholder.clone();
        // the corners the cover shows: its own (img.library-game-card__game-image)
        // or the wrapper's overflow clip, whichever rounds more
        let r = {
            use crate::custom_theme::{apply, slot, with_style};
            let of = |s: &str| {
                with_style(s, hydra_theme::State::Normal, |st| apply::corners(st, 4.))
                    .unwrap_or(radii(4.))
            };
            let (a, b) = (of(slot::LIBRARY_CARD), of(slot::LIBRARY_CARD_IMAGE));
            // a drag overlay's rounder clip (overflow: hidden at its radius)
            let clip = px(ctx.radius.unwrap_or(0.0));
            let m = |x: Pixels, y: Pixels| px(f32::from(x).max(f32::from(y)).max(f32::from(clip)));
            Corners {
                top_left: m(a.top_left, b.top_left),
                top_right: m(a.top_right, b.top_right),
                bottom_right: m(a.bottom_right, b.bottom_right),
                bottom_left: m(a.bottom_left, b.bottom_left),
            }
        };
        media_radius = r;
        let paint = MediaPaint {
            mode,
            image,
            frame,
            backdrop,
            placeholder,
        };
        gray_paint = (ctx.gray > 0.001).then(|| paint.clone());
        canvas(
            move |bounds, _, _| {
                cover_bounds.set(Some(bounds));
                bounds
            },
            move |_, bounds, window, _| {
                // box-shadow: 0 8px 10px -2px rgba(0, 0, 0, 0.5)
                window.paint_drop_shadows(
                    bounds,
                    r,
                    0.0,
                    &[BoxShadow::new(px(0.), px(8.), black(0.5))
                        .blur_radius(px(10.))
                        .spread_radius(px(-2.))],
                );
                paint.paint(window, bounds, r, false);
            },
        )
        .absolute()
        .inset_0()
        // img.library-game-card__game-image: opacity, filters, transforms
        .map(|c| crate::custom_theme::apply::base(c, crate::custom_theme::slot::LIBRARY_CARD_IMAGE))
    };
    // filter: grayscale(1) on a drag's source card, eased in: the art again
    // in gray over itself (a grayscale filter is that mix)
    let gray = gray_paint.map(|paint| {
        let r = media_radius;
        div().absolute().inset_0().opacity(ctx.gray.min(1.0)).child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| paint.paint(window, bounds, r, true),
            )
            .absolute()
            .inset_0(),
        )
    });

    // ---- ::before sheen (z-index 1) and the overlay fade (z-index 3)
    let sheen = {
        let tex = ctx.sheen.clone();
        let fade = mode != ArtMode::Classics && info.has_achievements();
        let r = media_radius;
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let sh = f32::from(bounds.size.height) * 1.72;
                let image_bounds = Bounds {
                    origin: point(
                        bounds.origin.x,
                        bounds.origin.y + px((-0.36 + 0.16 * sheen_t) * sh),
                    ),
                    size: size(bounds.size.width, px(sh)),
                };
                let _ = window.paint_image(bounds, image_bounds, r, 0.0, tex, 0, false);
                if fade {
                    paint_vertical(
                        window,
                        bounds,
                        &[
                            (black(0.0), 0.8),
                            (black(0.09), 0.86),
                            (black(0.26), 0.93),
                            (black(0.42), 1.0),
                        ],
                        r,
                    );
                }
            },
        )
        .absolute()
        .inset_0()
    };

    // ---- __top-section: left badges
    let mut top_left = div()
        .absolute()
        .left(px(8.))
        .top(px(8.))
        .h(px(24.))
        .flex()
        .items_center()
        .gap(px(4.));
    if info.concealed || info.hidden_from_others {
        let owner = format!("card-hidden-{}", info.id);
        top_left = top_left.child(badge_tip(
            owner,
            if info.concealed {
                "library.hidden_game_tooltip"
            } else {
                "library.hidden_from_others_tooltip"
            },
            frost_badge(frost.clone(), cover_bounds.clone(), native)
                .w(px(29.))
                .h(px(24.))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    svg()
                        .path(icon(if info.concealed {
                            "lock-11"
                        } else {
                            "eye-closed-11"
                        }))
                        .size(px(11.))
                        .text_color(white(0.8)),
                ),
        ));
    }
    if info.show_playtime {
        let playtime_fg = crate::custom_theme::apply::text_color(
            crate::custom_theme::slot::LIBRARY_CARD_PLAYTIME,
        )
        .unwrap_or(white(0.8));
        top_left = top_left.child(
            playtime_badge(frost.clone(), cover_bounds.clone(), native)
                .h(px(24.))
                .flex()
                .items_center()
                .px(px(9.))
                .gap(px(4.))
                .child(
                    svg()
                        .path(icon(if info.manual_playtime {
                            "alert-fill-11"
                        } else {
                            "clock-11"
                        }))
                        .size(px(11.))
                        .flex_none()
                        .text_color(if info.manual_playtime {
                            hex(theme::WARNING)
                        } else {
                            playtime_fg
                        }),
                )
                .child(
                    div()
                        .whitespace_nowrap()
                        .text_size(px(theme::SMALL_SIZE))
                        .line_height(px(12.))
                        .text_color(playtime_fg)
                        .map(|d| {
                            crate::custom_theme::apply::text(
                                d,
                                crate::custom_theme::slot::LIBRARY_CARD_PLAYTIME,
                            )
                        })
                        .child(if narrow_200 {
                            info.playtime_short.clone()
                        } else {
                            info.playtime_long.clone()
                        }),
                ),
        );
    }

    // ---- __top-right: imports, platform, installed (a column at <= 260px)
    let mut right_items: Vec<gpui::AnyElement> = Vec::new();
    if info.steam_badge || info.epic_badge {
        let mut imports = div().flex().items_center().gap(px(4.));
        if info.steam_badge {
            imports = imports.child(badge_tip(
                format!("card-steam-{}", info.id),
                "library.imported_from_steam",
                frost_badge(frost.clone(), cover_bounds.clone(), native)
                    .size(px(24.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        svg()
                            .path(icon("bi-steam"))
                            .size(px(12.))
                            .text_color(white(0.8)),
                    ),
            ));
        }
        if info.epic_badge {
            imports = imports.child(badge_tip(
                format!("card-epic-{}", info.id),
                "library.imported_from_epic",
                frost_badge(frost.clone(), cover_bounds.clone(), native)
                    .size(px(24.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        svg()
                            .path(icon("epic-integration-logo"))
                            .size(px(13.))
                            .text_color(white(0.8)),
                    ),
            ));
        }
        right_items.push(imports.into_any_element());
    }
    if !info.platform_label.is_empty() {
        right_items.push(
            rainbow_badge(ctx.grads.clone(), ctx.scale_factor)
                .max_w(px(96.))
                .px(px(9.))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(px(theme::TINY_SIZE))
                        .font_weight(FontWeight::MEDIUM)
                        .line_height(px(11.))
                        .text_color(hex(theme::MUTED))
                        .child(info.platform_label.clone()),
                )
                .into_any_element(),
        );
    }
    if info.ready && info.emulator == 0 {
        // the installed badge's `title` (installed_tooltip)
        right_items.push(
            installed_title(
                &info.id,
                frost_badge(frost.clone(), cover_bounds.clone(), native)
                    .flex()
                    .items_center()
                    .p(px(5.))
                    .gap(px(4.))
                    .child(
                        svg()
                            .path(icon("check-circle-fill-11"))
                            .size(px(11.))
                            .flex_none()
                            .text_color(hex(0xffffff)),
                    )
                    .when(!narrow_140, |d| {
                        d.child(
                            div()
                                .whitespace_nowrap()
                                .text_size(px(theme::SMALL_SIZE))
                                .line_height(px(12.))
                                .text_color(white(0.8))
                                .child(ctx.installed_label.clone()),
                        )
                    }),
            )
            .into_any_element(),
        );
    }
    if info.ready && info.emulator > 0 {
        right_items.push(
            installed_title(
                &info.id,
                rainbow_badge(ctx.grads.clone(), ctx.scale_factor)
                    .px(px(9.))
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .when_some(ctx.emulator.clone(), |d, emu| {
                        d.child(img(emu).size(px(15.)).rounded(px(4.)).flex_none())
                    })
                    .when(!narrow_140, |d| {
                        d.child(
                            div()
                                .whitespace_nowrap()
                                .text_size(px(theme::TINY_SIZE))
                                .font_weight(FontWeight::MEDIUM)
                                .line_height(px(11.))
                                .text_color(hex(theme::MUTED))
                                .child(ctx.installed_label.clone()),
                        )
                    }),
            )
            .into_any_element(),
        );
    }
    let top_right = if narrow_260 {
        // column-reverse, aligned to the end
        right_items.reverse();
        div()
            .absolute()
            .right(px(8.))
            .top(px(8.))
            .flex()
            .flex_col()
            .items_end()
            .gap(px(4.))
            .children(right_items)
    } else {
        div()
            .absolute()
            .right(px(8.))
            .top(px(8.))
            .h(px(24.))
            .flex()
            .items_center()
            .gap(px(4.))
            .children(right_items)
    };

    // ---- achievement progress: an 18px header, 8px gap, a 4px bar
    let achievements = info.has_achievements().then(|| {
        let completed = info.completed();
        let ratio = ctx.bars.value(
            format!("{}:achievements", info.id),
            (info.unlocked as f32 / info.achievements.max(1) as f32).min(1.0),
        );
        let percent =
            (info.unlocked as f32 / info.achievements.max(1) as f32 * 100.0).round() as i32;
        let bar_w = (bw - 16.0) * ratio;
        let bar = if completed {
            div()
                .absolute()
                .left_0()
                .top_0()
                .h_full()
                .w(px(bar_w))
                .child(crate::gradients::platinum_fill())
        } else {
            div()
                .absolute()
                .left_0()
                .top_0()
                .h_full()
                .w(px(bar_w))
                .rounded(px(4.))
                .bg(hex(theme::MUTED))
        };
        div()
            .absolute()
            .left(px(8.))
            .bottom(px(8.))
            .w(px(bw - 16.0))
            .h(px(30.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .h(px(18.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(theme::BUTTON_SIZE))
                    .text_color(hex(theme::MUTED))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .when(!completed, |d| {
                                d.child(
                                    svg()
                                        .path(icon("trophy-13"))
                                        .size(px(13.))
                                        .text_color(hex(0xffffff)),
                                )
                            })
                            .child(
                                div()
                                    .whitespace_nowrap()
                                    .child(format!("{} / {}", info.unlocked, info.achievements)),
                            ),
                    )
                    .child(if completed {
                        svg()
                            .path(icon("trophy-13"))
                            .size(px(13.))
                            .text_color(hex(theme::BRAND_TEAL))
                            .into_any_element()
                    } else {
                        div()
                            .whitespace_nowrap()
                            .child(format!("{percent}%"))
                            .into_any_element()
                    }),
            )
            .child(
                div()
                    .relative()
                    .h(px(4.))
                    .w_full()
                    .rounded(px(4.))
                    .bg(white(0.15))
                    .child(bar),
            )
    });

    // The image icon of a card with no art at all (under the sheen).
    let no_art_icon = (mode == ArtMode::None).then(|| {
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .child(
                svg()
                    .path(icon("image-48"))
                    .size(px(48.))
                    .text_color(white(0.3)),
            )
    });

    let _ = index;
    div()
        .absolute()
        .left(px(bx))
        .top(px(by))
        .w(px(bw))
        .h(px(bh))
        // transform: scale(1.02) on hover (0.2s ease), around the center
        .map(|d| crate::components::grow::scaled(d, s))
        // button.library-game-card__wrapper
        .map(|d| {
            crate::custom_theme::apply::surface(d, crate::custom_theme::slot::LIBRARY_CARD, 4.)
        })
        .child(media)
        .children(gray)
        // div.library-game-card__overlay over the cover
        .children(crate::custom_theme::apply::overlay(
            crate::custom_theme::slot::LIBRARY_CARD_OVERLAY,
            4.,
        ))
        .children(no_art_icon)
        .child(sheen)
        .child(top_left)
        .child(top_right)
        .children(achievements)
}

pub const _UNUSED: fn(u8, u8, u8, f32) -> gpui::Rgba = rgba8;

thread_local! {
    /// A card being built for a drag overlay (pointer-events: none).
    static INERT: Cell<bool> = const { Cell::new(false) };
}

/// Builds a card that takes no pointer: a drag overlay's copy, whose badges
/// name nothing on hover (`pointer-events: none`).
pub(crate) fn inert<R>(build: impl FnOnce() -> R) -> R {
    INERT.with(|i| i.set(true));
    let built = build();
    INERT.with(|i| i.set(false));
    built
}

/// A card built by [`inert`] is being made.
pub(crate) fn is_inert() -> bool {
    INERT.with(Cell::get)
}

/// The badge names itself in a tooltip above it: the installed badge with
/// its tooltip (library.installed_tooltip).
pub(crate) fn installed_title(id: &str, badge: gpui::Div) -> gpui::Stateful<gpui::Div> {
    badge_tip(
        format!("installed-{id}"),
        "library.installed_tooltip",
        badge,
    )
}

pub(crate) fn badge_tip(owner: String, key: &str, badge: gpui::Div) -> gpui::Stateful<gpui::Div> {
    let badge = badge.id(SharedString::from(owner.clone()));
    if is_inert() {
        return badge;
    }
    crate::components::tooltip::attach(
        badge,
        owner,
        crate::app::tr(key),
        crate::components::tooltip::Place::Top,
    )
}
