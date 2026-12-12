//! The Large view's card: 300px tall, the hero filling it (or, for classics,
//! the art over its blurred backdrop), the 35deg sheen, size bars and badges
//! at the top, the logo (or the title) in the middle and the achievement bar
//! at the bottom.
//! Hover: scale 1.01, a `0 8px 16px rgba(0,0,0,.3)` shadow and a white .1
//! border (0.2s); the sheen moves from -36% to -20% and from .5 to full
//! opacity (0.3s).

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    Bounds, BoxShadow, FontWeight, IntoElement, PaintQuad, ParentElement, RenderImage,
    SharedString, Styled, canvas, div, img, linear_color_stop, linear_gradient, point, prelude::*,
    px, size, svg,
};

use crate::assets::icon;
use crate::card::{CardCtx, badge_tip, frost_badge, installed_title, rainbow_badge};
use crate::data::{ArtMode, CardInfo};
use crate::geom::{contain_fit, cover_fit, image_aspect, radii, scaled};
use crate::gradients::paint_vertical;
use crate::images::Art;
use crate::theme::{self, black, hex, white};

pub struct LargeArt<'a> {
    pub mode: ArtMode,
    pub hero: Option<&'a Art>,
    pub placeholder: Option<Arc<RenderImage>>,
    pub logo: Option<&'a Art>,
    /// The animated hero playing (library-game-card-large__animated-hero):
    /// its frames and the one due, drawn in place of the still.
    pub playing: Option<(Arc<RenderImage>, usize)>,
}

/// The large card at `slot`, hover progress `t` (0 -> 1).
pub fn card_large(
    info: &CardInfo,
    slot: (f32, f32, f32, f32),
    t: f32,
    sheen_t: f32,
    art: LargeArt,
    ctx: &CardCtx,
) -> gpui::Div {
    let (x, y, w, h) = slot;
    let (bx, by, bw, bh) = (x, y, w, h);
    let classics = art.mode == ArtMode::Classics;
    let hero = art.hero.map(|a| a.image.clone());
    let frost = if classics {
        None
    } else {
        art.hero.and_then(|a| a.frost.clone())
    };
    let backdrop = art.hero.and_then(|a| a.backdrop.clone());
    let placeholder = art.placeholder.clone();
    let playing = art.playing.clone().filter(|_| !classics);
    let hero_bounds: crate::card::CoverBounds = Rc::new(Cell::new(None));
    let native = ctx.native_backdrop;
    let fade = !classics && info.has_achievements();
    let sheen = ctx.sheen.clone();

    // ---- background, sheen, gradient, border (the second pass is a drag
    // source's filter: grayscale(), the same with the pictures in gray)
    let paint = Rc::new(
        move |window: &mut gpui::Window, b: Bounds<gpui::Pixels>, grayscale: bool| {
            // hover: 0 8px 16px rgba(0,0,0,.3)
            if t > 0.001 && !grayscale {
                window.paint_drop_shadows(
                    b,
                    radii(8.),
                    0.0,
                    &[BoxShadow::new(px(0.), px(8. * t), black(0.3 * t)).blur_radius(px(16. * t))],
                );
            }
            window.paint_quad(
                PaintQuad::new(b)
                    .background(hex(theme::BACKGROUND))
                    .corner_radii(radii(8.)),
            );
            if classics {
                // blur(18px) saturate(1.1), scale(1.2), opacity .6 (baked)
                if let Some(backdrop) = backdrop.clone() {
                    let fit = scaled(cover_fit(b, image_aspect(&backdrop)), 1.2);
                    let _ = window.paint_image(b, fit, radii(8.), 0.0, backdrop, 0, grayscale);
                }
                if let Some(hero) = hero.clone() {
                    let boxed = Bounds::centered_at(
                        b.center(),
                        size(b.size.width * 0.6, b.size.height * 0.8),
                    );
                    let fit = contain_fit(boxed, image_aspect(&hero));
                    window.paint_drop_shadows(
                        fit,
                        radii(6.),
                        0.0,
                        &[
                            BoxShadow::new(px(0.), px(11.), black(0.05)).blur_radius(px(7.)),
                            BoxShadow::new(px(0.), px(5.), black(0.09)).blur_radius(px(5.)),
                            BoxShadow::new(px(0.), px(1.), black(0.1)).blur_radius(px(3.)),
                        ],
                    );
                    let _ = window.paint_image(fit, fit, radii(6.), 0.0, hero, 0, grayscale);
                    window.paint_quad(
                        PaintQuad::new(fit)
                            .corner_radii(radii(6.))
                            .border_widths(gpui::Edges::all(px(1.)))
                            .border_color(white(0.12)),
                    );
                }
            } else if let Some((anim, frame)) = playing.clone() {
                let fit = cover_fit(b, image_aspect(&anim));
                let _ = window.paint_image(b, fit, radii(8.), 0.0, anim, frame, grayscale);
            } else if let Some(hero) = hero.clone() {
                let fit = cover_fit(b, image_aspect(&hero));
                let _ = window.paint_image(b, fit, radii(8.), 0.0, hero, 0, grayscale);
            } else if let Some(ph) = placeholder.clone() {
                let fit = cover_fit(b, image_aspect(&ph));
                let _ = window.paint_image(b, fit, radii(8.), 0.0, ph, 0, grayscale);
            }
            // ::before: 172% tall, translateY(-36% -> -20%), opacity .5 -> 1.
            // The texture carries .5; a second pass adds the rest (the
            // band's alpha is small, so the two stack to about `a`).
            let sh = f32::from(b.size.height) * 1.72;
            let sheen_bounds = Bounds {
                origin: point(b.origin.x, b.origin.y + px((-0.36 + 0.16 * sheen_t) * sh)),
                size: size(b.size.width, px(sh)),
            };
            let _ = window.paint_image(b, sheen_bounds, radii(8.), 0.0, sheen.clone(), 0, false);
            if sheen_t > 0.01 {
                let _ =
                    window.paint_image(b, sheen_bounds, radii(8.), 0.0, sheen.clone(), 0, false);
            }
            if fade {
                // linear-gradient(0deg, .42 0%, .26 7%, .09 14%, transparent 20%)
                paint_vertical(
                    window,
                    b,
                    &[
                        (black(0.0), 0.8),
                        (black(0.09), 0.86),
                        (black(0.26), 0.93),
                        (black(0.42), 1.0),
                    ],
                    radii(8.),
                );
            }
            window.paint_quad(
                PaintQuad::new(b)
                    .corner_radii(radii(8.))
                    .border_widths(gpui::Edges::all(px(1.)))
                    .border_color(white(0.05 + 0.05 * t)),
            );
        },
    );
    let gray = (ctx.gray > 0.001).then(|| {
        let paint = paint.clone();
        div().absolute().inset_0().opacity(ctx.gray.min(1.0)).child(
            canvas(|_, _, _| (), move |b, _, window, _| paint(window, b, true))
                .absolute()
                .inset_0(),
        )
    });
    let media = {
        let hero_bounds = hero_bounds.clone();
        canvas(
            move |b, _, _| {
                hero_bounds.set(Some(b));
                b
            },
            move |_, b, window, _| paint(window, b, false),
        )
        .absolute()
        .inset_0()
    };

    // ---- size bars (top left)
    let sizes =
        (!info.size_bars.is_empty()).then(|| {
            frost_badge(frost.clone(), hero_bounds.clone(), native)
                .absolute()
                .left(px(13.))
                .top(px(13.))
                .min_h(px(28.))
                .px(px(13.))
                .py(px(5.))
                .flex()
                .flex_col()
                .justify_center()
                .gap(px(4.))
                .children(info.size_bars.iter().map(|(kind, label, width)| {
                    // the bar's width eases (0.3s)
                    let width = &ctx.bars.value(format!("{}:size-{kind}", info.id), *width);
                    // each bar's `title` (installer_size_tooltip / disk_usage_tooltip)
                    let tip = crate::app::tr(if *kind == 0 {
                        "library.installer_size_tooltip"
                    } else {
                        "library.disk_usage_tooltip"
                    });
                    let bar =
                        div()
                            .id(SharedString::from(format!("{}:size-{kind}", info.id)))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                svg()
                                    .path(icon(if *kind == 0 {
                                        "file-zip-11"
                                    } else {
                                        "database-11"
                                    }))
                                    .size(px(11.))
                                    .text_color(white(0.95)),
                            )
                            .child(div().w(px(*width)).h(px(4.)).rounded(px(4.)).bg(
                                linear_gradient(
                                    90.,
                                    linear_color_stop(white(0.5), 0.),
                                    linear_color_stop(white(0.8), 1.),
                                ),
                            ))
                            .child(
                                div()
                                    .text_size(px(theme::SMALL_SIZE))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(white(0.95))
                                    .child(label.clone()),
                            );
                    if crate::card::is_inert() {
                        bar
                    } else {
                        crate::components::title_tip::title(bar, tip)
                    }
                }))
        });

    // ---- top right: visibility, playtime, imports, platform, installed
    let badge = || frost_badge(frost.clone(), hero_bounds.clone(), native).h(px(28.));
    let mut right: Vec<gpui::AnyElement> = Vec::new();
    if info.concealed || info.hidden_from_others {
        // the visibility badge's tooltip
        right.push(
            badge_tip(
                format!("card-large-hidden-{}", info.id),
                if info.concealed {
                    "library.hidden_game_tooltip"
                } else {
                    "library.hidden_from_others_tooltip"
                },
                badge()
                    .w(px(37.))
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
                            .text_color(white(0.95)),
                    ),
            )
            .into_any_element(),
        );
    }
    if info.show_playtime {
        right.push(
            badge()
                .px(px(13.))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    svg()
                        .path(icon(if info.manual_playtime {
                            "alert-fill-11"
                        } else {
                            "clock-11"
                        }))
                        .size(px(11.))
                        .text_color(if info.manual_playtime {
                            hex(theme::WARNING)
                        } else {
                            white(0.95)
                        }),
                )
                .child(
                    div()
                        .whitespace_nowrap()
                        .text_size(px(theme::SMALL_SIZE))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(white(0.95))
                        .child(info.playtime_long.clone()),
                )
                .into_any_element(),
        );
    }
    if info.steam_badge || info.epic_badge {
        let mut imports = div().flex().items_center().gap(px(4.));
        // the import badges' tooltips (imported_from_steam / _epic)
        for (show, glyph, source, key) in [
            (
                info.steam_badge,
                "bi-steam",
                "steam",
                "library.imported_from_steam",
            ),
            (
                info.epic_badge,
                "epic-integration-logo",
                "epic",
                "library.imported_from_epic",
            ),
        ] {
            if show {
                imports = imports.child(badge_tip(
                    format!("card-large-{source}-{}", info.id),
                    key,
                    badge()
                        .w(px(28.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            svg()
                                .path(icon(glyph))
                                .size(px(13.))
                                .text_color(white(0.95)),
                        ),
                ));
            }
        }
        right.push(imports.into_any_element());
    }
    if !info.platform_label.is_empty() {
        right.push(
            rainbow_badge(ctx.grads.clone(), ctx.scale_factor)
                .h(px(28.))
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
                        .text_color(hex(theme::MUTED))
                        .child(info.platform_label.clone()),
                )
                .into_any_element(),
        );
    }
    if info.ready && info.emulator == 0 {
        right.push(
            installed_title(
                &info.id,
                badge()
                    .px(px(13.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        svg()
                            .path(icon("check-circle-fill-12"))
                            .size(px(12.))
                            .text_color(hex(0xffffff)),
                    )
                    .child(
                        div()
                            .whitespace_nowrap()
                            .text_size(px(theme::SMALL_SIZE))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(white(0.95))
                            .child(ctx.installed_label.clone()),
                    ),
            )
            .into_any_element(),
        );
    }
    if info.ready && info.emulator > 0 {
        right.push(
            installed_title(
                &info.id,
                rainbow_badge(ctx.grads.clone(), ctx.scale_factor)
                    .h(px(28.))
                    .px(px(9.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .when_some(ctx.emulator.clone(), |d, emu| {
                        d.child(img(emu).size(px(16.)).rounded(px(4.)).flex_none())
                    })
                    .child(
                        div()
                            .whitespace_nowrap()
                            .text_size(px(theme::SMALL_SIZE))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(hex(theme::MUTED))
                            .child(ctx.installed_label.clone()),
                    ),
            )
            .into_any_element(),
        );
    }
    let top_right = div()
        .absolute()
        .right(px(13.))
        .top(px(13.))
        .h(px(28.))
        .flex()
        .items_center()
        .gap(px(8.))
        .children(right);

    // ---- achievement progress (bottom)
    let progress_h = 20.0 + 8.0 + 4.0;
    let achievements = info.has_achievements().then(|| {
        let completed = info.completed();
        let ratio = ctx.bars.value(
            format!("{}:achievements-large", info.id),
            (info.unlocked as f32 / info.achievements.max(1) as f32).min(1.0),
        );
        let percent = (ratio * 100.0).round() as i32;
        let bar_w = (bw - 26.0) * ratio;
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
        // div.library-game-card-large__info-bar (around the achievement
        // progress)
        div()
            .absolute()
            .left(px(13.))
            .right(px(13.))
            .bottom(px(13.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .map(|d| {
                crate::custom_theme::apply::surface(
                    d,
                    crate::custom_theme::slot::LIBRARY_CARD_LARGE_INFO,
                    0.,
                )
            })
            .child(
                div()
                    .h(px(20.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(theme::BODY_SIZE))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .when(!completed, |d| {
                                d.child(
                                    svg()
                                        .path(icon("trophy-14"))
                                        .size(px(14.))
                                        .text_color(hex(0xffffff)),
                                )
                            })
                            .child(
                                div()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(white(0.9))
                                    .child(format!("{} / {}", info.unlocked, info.achievements)),
                            ),
                    )
                    .child(if completed {
                        svg()
                            .path(icon("trophy-14"))
                            .size(px(14.))
                            .text_color(hex(theme::BRAND_TEAL))
                            .into_any_element()
                    } else {
                        div()
                            .text_color(white(0.85))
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
                    .bg(white(0.08))
                    .overflow_hidden()
                    .child(bar),
            )
    });

    // ---- the logo (or the title), centered between the badges and the bar
    let logo_top = 13.0 + 28.0;
    let logo_bottom = if info.has_achievements() {
        bh - 13.0 - progress_h
    } else {
        bh - 13.0
    };
    let middle = match art.logo {
        Some(logo) => {
            let sf = ctx.scale_factor.max(1.0);
            let image = logo.image.clone();
            let shadow = logo.backdrop.clone();
            let (lw0, lh0) = {
                let s = image.size(0);
                (s.width.0 as f32 / sf, s.height.0 as f32 / sf)
            };
            // max-width 400px, max-height 120px, also within the card
            let k = (400.0 / lw0.max(1.0))
                .min(120.0 / lh0.max(1.0))
                .min((bw - 26.0) / lw0.max(1.0))
                .min(1.0);
            let (lw, lh) = (lw0 * k, lh0 * k);
            let pad = logo.pad / sf * k;
            let top = logo_top + (logo_bottom - logo_top - lh) / 2.0;
            div()
                .absolute()
                .left(px(13.))
                .top(px(top))
                .w(px(lw))
                .h(px(lh))
                .child(
                    canvas(
                        |_, _, _| (),
                        move |b, _, window, _| {
                            if let Some(shadow) = shadow {
                                let sb = Bounds {
                                    origin: point(b.origin.x - px(pad), b.origin.y + px(4. - pad)),
                                    size: size(
                                        b.size.width + px(2. * pad),
                                        b.size.height + px(2. * pad),
                                    ),
                                };
                                let _ =
                                    window.paint_image(sb, sb, radii(0.), 0.0, shadow, 0, false);
                            }
                            let _ = window.paint_image(b, b, radii(0.), 0.0, image, 0, false);
                        },
                    )
                    .size_full(),
                )
                .into_any_element()
        }
        None => div()
            .absolute()
            .left(px(13.))
            .right(px(13.))
            .top(px(logo_top))
            .h(px(logo_bottom - logo_top))
            .flex()
            .items_center()
            .child(
                div()
                    .text_size(px(28.))
                    .font_weight(FontWeight::BOLD)
                    .line_height(gpui::relative(1.36))
                    .text_color(white(0.95))
                    .line_clamp(2)
                    .text_ellipsis()
                    .child(info.title.clone()),
            )
            .into_any_element(),
    };

    div()
        .absolute()
        .left(px(bx))
        .top(px(by))
        .w(px(bw))
        .h(px(bh))
        // :hover transform: scale(1.01), around the center
        .map(|d| crate::components::grow::scaled(d, 1.0 + 0.01 * t))
        // div.library-game-card-large
        .map(|d| {
            crate::custom_theme::apply::surface(
                d,
                crate::custom_theme::slot::LIBRARY_CARD_LARGE,
                8.,
            )
        })
        .child(media)
        .children(gray)
        .children(crate::custom_theme::apply::overlay(
            crate::custom_theme::slot::LIBRARY_CARD_LARGE_OVERLAY,
            8.,
        ))
        .children(sizes)
        .child(top_right)
        .child(middle)
        .children(achievements)
}
