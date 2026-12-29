//! The hero: art, logo, the glass edit button and the frosted panel with the
//! play/download actions.
//!
//! The panel and the glass buttons paint the matching slice of the
//! pre-blurred hero: GPUI's `backdrop_blur` redid a blur per element on
//! every frame, over half the page's GPU time while the trailer plays.
//! `--native-blur` brings it back to compare.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    Bounds, BoxShadow, Context, Corners, Div, FontWeight, InteractiveElement, IntoElement,
    MotionDurationExt, PaintQuad, ParentElement, Pixels, RenderImage, SharedString,
    StatefulInteractiveElement, Styled, Window, canvas, div, millis, point, prelude::*, px, size,
    svg,
};

use super::actions::LibraryAction;
use super::widgets::{outline_button_in, paint_skeleton};
use super::{GamePage, Recipe};
use crate::assets::icon;
use crate::gradients::paint_vertical;
use crate::theme::{self, black, ease, hex, white};

const CLOUD_ACTION_HORIZONTAL_PADDING: f32 = 18.;

type HeroBounds = Rc<Cell<Option<Bounds<Pixels>>>>;

/// `position_y` places taller art: 0 shows its top, 1 its bottom.
fn cover_rect(b: Bounds<Pixels>, aspect: f32, position_y: f32) -> Bounds<Pixels> {
    let (bw, bh) = (f32::from(b.size.width), f32::from(b.size.height));
    let (w, h) = if aspect > bw / bh {
        (bh * aspect, bh)
    } else {
        (bw, bw / aspect)
    };
    let y = (bh - h) * position_y;
    Bounds {
        origin: point(b.origin.x + px((bw - w) / 2.0), b.origin.y + px(y)),
        size: size(px(w), px(h)),
    }
}

#[derive(Clone, Copy)]
enum FrostMap {
    Cover { aspect: f32, position_y: f32 },
    Classics,
}

impl FrostMap {
    fn rect(self, hero: Bounds<Pixels>) -> Bounds<Pixels> {
        match self {
            Self::Cover { aspect, position_y } => cover_rect(hero, aspect, position_y),
            Self::Classics => super::classics_hero::backdrop_bounds(hero),
        }
    }

    fn shade(self) -> Option<f32> {
        match self {
            Self::Cover { .. } => None,
            Self::Classics => Some(super::classics_hero::CLASSICS_SHADE),
        }
    }
}

/// A frosted surface: GPUI's backdrop_blur, or the matching slice of the
/// pre-blurred hero (`frost`), under `tint`.
fn frosted(
    native: bool,
    blur: f32,
    frost: Option<(Arc<RenderImage>, FrostMap)>,
    hero: HeroBounds,
    tint: gpui::Rgba,
    radius: f32,
) -> Div {
    div()
        .relative()
        .rounded(px(radius))
        .when(native, |d| d.backdrop_blur(px(blur)))
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    if let (Some((image, map)), Some(hero)) = (frost, hero.get()) {
                        let rect = map.rect(hero);
                        let _ = window.paint_image(
                            bounds,
                            rect,
                            Corners::all(px(radius)),
                            0.0,
                            image,
                            0,
                            false,
                        );
                        if let Some(shade) = map.shade() {
                            window.paint_quad(
                                PaintQuad::new(bounds)
                                    .background(black(shade))
                                    .corner_radii(Corners::all(px(radius))),
                            );
                        }
                    }
                    window.paint_quad(
                        PaintQuad::new(bounds)
                            .background(tint)
                            .corner_radii(Corners::all(px(radius))),
                    );
                },
            )
            .absolute()
            .inset_0(),
        )
}

impl GamePage {
    pub(super) fn render_hero(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let loaded = self.loaded;
        let wide = self
            .viewport
            .get()
            .is_some_and(|b| f32::from(b.size.width) >= 1000.0);
        let position_y = if wide { self.hero_position_y() } else { 0.0 };
        let hero = self.images.get("hero").cloned();
        let logo = self.images.get("logo").cloned();
        // a classic in the regular hero layout (its cover when it has no
        // hero art); with `hideClassicsBookmark`, no bookmark
        let hero_layout = self.classics_hero_layout();
        let hide_bookmark = self.classics.is_some()
            && crate::services::prefs::flag(&crate::services::prefs::get(), "hideClassicsBookmark");
        let classics = self.classics.is_some() && !hero_layout;
        let frost = (!self.native_blur && loaded)
            .then(|| {
                if classics {
                    self.images
                        .get("classics-backdrop")
                        .map(|i| (i.image.still(), FrostMap::Classics))
                } else {
                    self.images.get("hero-blur").map(|i| {
                        (
                            i.image.still(),
                            FrostMap::Cover {
                                aspect: i.aspect(),
                                position_y,
                            },
                        )
                    })
                }
            })
            .flatten();
        let native = self.native_blur;
        let hero_bounds: HeroBounds = Rc::new(Cell::new(None));
        let started = self.skeleton_started;
        let hero_h = self.hero_height();
        // the hero art, else the LaunchBox cover
        let cover_url = self
            .classics
            .as_ref()
            .filter(|_| hero_layout && self.assets.as_ref().is_some_and(|a| a.hero.is_none()))
            .and_then(|c| c.cover.clone());
        if let Some(url) = &cover_url {
            self.images.request("classics-hero", url, Recipe::Full);
            // the cover stands in for the hero: the panel and the glass
            // buttons frost it too
            if !self.native_blur {
                self.images.request(
                    "hero-blur",
                    url,
                    Recipe::Blur {
                        sigma: super::HERO_BLUR_SIGMA,
                    },
                );
            }
        }
        let hero = hero.or_else(|| {
            cover_url
                .is_some()
                .then(|| self.images.get("classics-hero").cloned())
                .flatten()
        });
        let backdrop = self
            .images
            .get("classics-backdrop")
            .map(|i| i.image.still());

        // .game-details__hero-image: cover, radius 0 0 8px 8px
        let art = {
            let hero_bounds = hero_bounds.clone();
            canvas(
                move |b, _, _| {
                    hero_bounds.set(Some(b));
                    b
                },
                move |_, bounds, window, cx| {
                    let radii = Corners {
                        bottom_left: px(8.),
                        bottom_right: px(8.),
                        ..Default::default()
                    };
                    if !loaded {
                        paint_skeleton(window, bounds, 0.0, started);
                        return;
                    }
                    if classics {
                        GamePage::paint_classics_art(window, bounds, radii, backdrop.clone());
                        return;
                    }
                    paint_vertical(
                        window,
                        bounds,
                        &[(hex(0x101010), 0.0), (hex(0x0a0a0a), 1.0)],
                        radii,
                    );
                    if let Some(hero) = hero {
                        let rect = cover_rect(bounds, hero.aspect(), position_y);
                        let shown = hero.image.frame_in(bounds, window, cx);
                        let _ = window.paint_image(bounds, rect, radii, 0.0, shown, 0, false);
                    }
                },
            )
            .absolute()
            .inset_0()
        };

        // The logo: 300x150, contain, bottom-left, its bottom 104px above the hero's.
        let content_bottom = hero_h - 88.0 - 16.0;
        // the hero's meta: the logo (else the title), then the classics chips,
        // 8px apart
        let chips = (loaded && !classics)
            .then(|| self.classics_chips())
            .flatten();
        let meta_bottom = content_bottom - if chips.is_some() { 32.0 } else { 0.0 };
        let chips = chips.map(|chips| {
            div()
                .absolute()
                .left(px(24.))
                .top(px(content_bottom - 24.0))
                .child(chips)
        });
        // the logo's place without a logo: the title as text
        let logo_text = (loaded
            && !classics
            && self.assets.as_ref().is_some_and(|a| a.logo.is_none())
            && !self.title.is_empty())
        .then(|| {
            super::widgets::shadowed_text(self.title.clone(), 40.0, 1.2, 300.0)
                .absolute()
                .left(px(24.))
                .bottom(px(hero_h - meta_bottom))
        });
        let logo_el = (loaded && !classics && logo.is_some()).then(|| {
            let logo = logo.unwrap();
            canvas(
                |_, _, _| (),
                move |bounds, _, window, cx| {
                    let (bw, bh) = (300.0f32, 150.0f32);
                    let a = logo.aspect();
                    let (w, h) = if a > bw / bh {
                        (bw, bw / a)
                    } else {
                        (bh * a, bh)
                    };
                    let rect = Bounds {
                        origin: point(bounds.origin.x, bounds.origin.y + px(bh - h)),
                        size: size(px(w), px(h)),
                    };
                    let shown = logo.image.frame_in(rect, window, cx);
                    let _ =
                        window.paint_image(rect, rect, Corners::default(), 0.0, shown, 0, false);
                },
            )
            .absolute()
            .left(px(24.))
            .top(px(meta_bottom - 150.0))
            .w(px(300.))
            .h(px(150.))
        });

        // the slide-in: up from 56px below and opacity 0 -> 1, 0.3s
        let t = self.slide_in.value(now);
        let in_library = self.entry.is_some();
        let cloud_widget = if in_library {
            crate::cloud_save::hero_widget(window)
        } else {
            None
        };
        // the "Cloud save" button of a classics game's emulation saves (it
        // opens them in the options)
        let emulation_cloud = in_library
            && crate::emulation_saves::game_platform(&self.route.shop, &self.route.object_id)
                .is_some();
        let (route_shop, route_id) = (self.route.shop.clone(), self.route.object_id.clone());
        let edit = (loaded && in_library).then(|| {
            // the glass button: the tint lightens to .5 on hover and a press
            // dims it to .9 (0.2s); the frost is tinted .5 and a .2 veil
            // over it makes the resting .6
            // `slot`: the theme slot the button stands for; a theme's own
            // background replaces the frost's tint and veil (the blur stays
            // under it)
            let glass = |id: &'static str, slot: Option<&'static str>| {
                let themed = slot.is_some_and(crate::custom_theme::apply::has_background);
                frosted(
                    native,
                    20.0,
                    frost.clone(),
                    hero_bounds.clone(),
                    if themed { black(0.0) } else { black(0.5) },
                    8.0,
                )
                .when(!themed, |d| {
                    d.child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(px(8.))
                            .bg(black(0.2))
                            .transitions(|t| t.bg(millis(200).with_easing(ease)))
                            .group_hover(id, |s| s.bg(black(0.0))),
                    )
                })
                .id(id)
                .h(px(40.))
                .shadow(vec![
                    BoxShadow::new(px(0.), px(0.), black(0.8)).blur_radius(px(10.)),
                ])
                .cursor_pointer()
                .transitions(move |t| {
                    let t = t
                        .opacity(millis(200).with_easing(ease))
                        .border_color(millis(200).with_easing(ease));
                    match slot {
                        Some(slot) => crate::custom_theme::apply::eased(t, slot),
                        None => t,
                    }
                })
                .active(move |s| {
                    let s = s.opacity(0.9);
                    match slot {
                        Some(slot) => crate::custom_theme::apply::active(s, slot),
                        None => s,
                    }
                })
                .group(id)
                .flex()
                .items_center()
                .justify_center()
                .when_some(slot, |d, slot| {
                    crate::custom_theme::apply::with_hover(
                        crate::custom_theme::apply::surface(d, slot, 8.),
                        slot,
                    )
                })
            };
            // the edit button: the options on Customization
            let (edit_shop, edit_id) = (route_shop.clone(), route_id.clone());
            let (hovered_shop, hovered_id) = (route_shop.clone(), route_id.clone());
            let button = glass(
                "hero-edit",
                Some(crate::custom_theme::slot::EDIT_CUSTOM_GAME_BUTTON),
            )
            .w(px(40.))
            .on_hover(move |is_hovered, _, _| {
                if *is_hovered {
                    super::assets::decode_prefetched(&hovered_shop, &hovered_id);
                }
            })
            .on_click(move |_, _, _| {
                crate::game::request_modal(
                    &edit_shop,
                    &edit_id,
                    crate::game::PageModal::Options("assets"),
                )
            })
            .child(
                svg()
                    .path(icon("pencil"))
                    .size(px(16.))
                    .text_color(hex(theme::MUTED))
                    .transitions(|t| t.text_color(millis(200).with_easing(ease)))
                    .group_hover("hero-edit", |s| s.text_color(hex(theme::BODY))),
            );
            // the cloud save widget: a neutral trigger (the hero's
            // .game-details__cloud-sync-button look wins over the v2 tones),
            // the sync's progress bar at the bottom
            let now = Instant::now();
            let bar = cloud_widget.as_ref().and_then(|w| w.2).map(|p| {
                let p = p.clamp(0.0, 1.0);
                if self.hero_bars[3].target() != p {
                    self.hero_bars[3].set(p, now);
                }
                self.hero_bars[3].value(now)
            });
            let cloud = cloud_widget.map(|(label, status_icon, _)| {
                // button.game-details__cloud-sync-button (glass's border
                // color, under the theme's)
                glass(
                    "hero-cloud",
                    Some(crate::custom_theme::slot::GAME_DETAILS_CLOUD_SYNC),
                )
                .relative()
                .px(px(CLOUD_ACTION_HORIZONTAL_PADDING))
                .gap(px(8.))
                .on_click(|_, _, _| crate::cloud_save::widget_clicked())
                .child(status_icon)
                .child(
                    div()
                        .id("hero-cloud-label")
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(hex(theme::MUTED))
                        .map(|d| {
                            crate::custom_theme::apply::text(
                                d,
                                crate::custom_theme::slot::GAME_DETAILS_CLOUD_SYNC,
                            )
                        })
                        .child(label),
                )
                .children(bar.map(|p| {
                    div()
                        .absolute()
                        .left(px(1.))
                        .bottom(px(1.))
                        .h(px(3.))
                        .w(gpui::relative(p))
                        .bg(hex(0xffffff))
                }))
            });
            // .game-details__cloud-sync-button: signed out it opens the sign-in
            let emulation = emulation_cloud.then(|| {
                let (shop, id) = (route_shop.clone(), route_id.clone());
                glass(
                    "hero-emulation-cloud",
                    Some(crate::custom_theme::slot::GAME_DETAILS_CLOUD_SYNC),
                )
                .on_click(move |_, _, _| emulation_cloud_clicked(&shop, &id))
                .child(emulation_cloud_content())
            });
            let wrapper = div()
                .absolute()
                .right(px(24.))
                .top(px(content_bottom - 40.0 + 56.0 * (1.0 - t)))
                .flex()
                .gap(px(8.))
                .child(crate::components::tooltip::attach(
                    button,
                    "hero-edit",
                    crate::app::tr("game_details.edit_game_modal_button"),
                    crate::components::tooltip::Place::Top,
                ))
                .children(emulation)
                .children(cloud);
            // Element opacity is an offscreen pass in GPUI CE: only while it slides in.
            if t < 0.999 {
                wrapper.opacity(t).into_any_element()
            } else {
                wrapper.into_any_element()
            }
        });

        let panel = self.render_panel(frost, hero_bounds, native, cx);
        if self.favorite_fx.animating(now) {
            window.request_animation_frame();
        }
        // the classics content and the bookmark's bands (sliding in once)
        let classics_content = (loaded && classics)
            .then(|| self.classics_content())
            .flatten();
        let bookmark = (loaded && self.classics.is_some() && !hide_bookmark).then(|| {
            let shown = *self.classics_shown.get_or_insert_with(Instant::now);
            if shown.elapsed().as_millis() < 900 {
                window.request_animation_frame();
            }
            // the bands' tv-effect.mp4: decoded once, composited per frame
            // while the hero is on screen (it loops, muted, even while the
            // window is unfocused); not on software rendering, where each
            // frame is drawn on the CPU
            if self.bookmark_video.is_none() && !crate::theme::software_rendering() {
                self.bookmark_video = Some(super::bookmark_video::start(
                    window.scale_factor(),
                    cx.entity().downgrade(),
                ));
            }
            let in_view = self.scroll.offset(now) < hero_h;
            let video = self.bookmark_video.as_mut().and_then(|v| {
                v.set_visible(in_view);
                v.drop_retired(window);
                v.current.clone()
            });
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    window.with_content_mask(
                        Some(gpui::ContentMask {
                            bounds,
                            ..Default::default()
                        }),
                        |window| super::classics_hero::paint_bookmark(window, bounds, shown, video),
                    )
                },
            )
            .absolute()
            .inset_0()
        });
        // div.game-details__hero
        div()
            .relative()
            .w_full()
            .h(px(hero_h))
            .flex_none()
            .map(|d| {
                crate::custom_theme::apply::surface(
                    d,
                    crate::custom_theme::slot::GAME_DETAILS_HERO,
                    0.,
                )
            })
            .child(art)
            .children(bookmark)
            .children(classics_content)
            .children(logo_el)
            .children(logo_text)
            .children(chips)
            .children(edit)
            .child(panel)
    }

    fn render_panel(
        &mut self,
        frost: Option<(Arc<RenderImage>, FrostMap)>,
        hero_bounds: HeroBounds,
        native: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let started = self.skeleton_started;
        let i18n = crate::app::i18n();
        let mut info: Vec<gpui::AnyElement> = Vec::new();
        let label = |text: SharedString, bold: bool| {
            div()
                .text_size(px(theme::SMALL_SIZE))
                .text_color(hex(theme::MUTED))
                .when(bold, |d| d.font_weight(FontWeight::BOLD))
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .min_w_0()
                .child(text)
                .into_any_element()
        };
        let download = self.hero_download_state(cx);
        match &self.entry {
            Some(entry) => {
                let game = &entry.game;
                let ms = game.displayed_play_time();
                let last = game
                    .str("lastTimePlayed")
                    .and_then(hydra_core::library::parse_iso_millis);
                let operational = &entry.members[entry.operational];
                let running = crate::services::games::is_running(
                    &format!("{}:{}", operational.shop(), operational.object_id()),
                    cx,
                );
                let not_played = last.is_none() && ms <= 0.0;
                // a manually changed playtime: the warning icon and its
                // tooltip on the play time line only
                let manual = !running && !not_played && game.flag("hasManuallyUpdatedPlaytime");
                let text: SharedString = if running {
                    self.tr("game_details.playing_now")
                } else if not_played {
                    i18n.t_with(
                        "game_details.not_played_yet",
                        &[("title", self.title.to_string().into())],
                    )
                    .into()
                } else {
                    let minutes = ms / 60000.0;
                    let amount = if minutes < 120.0 {
                        i18n.t_with(
                            "game_details.amount_minutes",
                            &[("amount", format!("{minutes:.0}").into())],
                        )
                    } else {
                        i18n.t_with(
                            "game_details.amount_hours",
                            &[(
                                "amount",
                                i18n.format_number((minutes / 60.0).round()).into(),
                            )],
                        )
                    };
                    i18n.t_with("game_details.play_time", &[("amount", amount.into())])
                        .into()
                };
                if manual {
                    // the manual playtime: flex, gap 8px, the alert icon (16, the warning
                    // color); the tooltip on the right
                    let row = div()
                        .id("hero-manual-playtime")
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            svg()
                                .path(icon("alert-fill-16"))
                                .size(px(16.))
                                .flex_none()
                                .text_color(hex(theme::WARNING)),
                        )
                        .child(label(text, true));
                    info.push(
                        crate::components::tooltip::attach(
                            row,
                            "hero-manual-playtime",
                            crate::app::tr("game_details.manual_playtime_tooltip"),
                            crate::components::tooltip::Place::Right,
                        )
                        .into_any_element(),
                    );
                } else {
                    info.push(label(text, true));
                }
                // an extraction or download in progress: a link to Downloads
                // and the percentage
                let link_row = |key: &str, percent: String| {
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .id("hero-download-link")
                                .text_size(px(theme::BODY_SIZE))
                                .text_color(hex(theme::BODY))
                                .underline()
                                .cursor_pointer()
                                .whitespace_nowrap()
                                .on_click(|_, _, cx| crate::shell::navigate("/downloads", cx))
                                .map(|d| {
                                    crate::custom_theme::apply::text(
                                        d,
                                        crate::custom_theme::slot::CONTENT_LINK,
                                    )
                                })
                                .map(|d| {
                                    crate::custom_theme::apply::with_hover(
                                        d,
                                        crate::custom_theme::slot::CONTENT_LINK,
                                    )
                                })
                                .child(crate::app::tr(key)),
                        )
                        // small
                        .child(
                            div()
                                .text_size(px(11.67))
                                .text_color(hex(theme::BODY))
                                .map(|d| {
                                    crate::custom_theme::apply::text(
                                        d,
                                        crate::custom_theme::slot::CONTENT_SMALL,
                                    )
                                })
                                .child(percent),
                        )
                        .into_any_element()
                };
                if let Some(progress) = download.extraction {
                    info.push(link_row(
                        "game_details.extracting",
                        crate::pages::downloads::format_progress(progress, 2),
                    ));
                } else if download.has_download {
                    info.push(link_row(
                        if download.active {
                            "game_details.download_in_progress"
                        } else {
                            "game_details.download_paused"
                        },
                        crate::pages::downloads::format_progress(download.shown, 2),
                    ));
                }
                let quiet = !running && !download.has_download && download.extraction.is_none();
                if let Some(at) = last.filter(|_| quiet) {
                    let now = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_millis() as i64)
                        .unwrap_or_default();
                    let period = hydra_i18n::date::format_distance(i18n.language(), at, now, true);
                    info.push(label(
                        i18n.t_with(
                            "game_details.last_time_played",
                            &[("period", period.into())],
                        )
                        .into(),
                        false,
                    ));
                }
            }
            None => match self.download_summary() {
                Some((date, count)) => {
                    info.push(label(
                        i18n.t_with("game_details.updated_at", &[("updated_at", date.into())])
                            .into(),
                        true,
                    ));
                    info.push(label(
                        i18n.t_count("game_details.download_options", count as f64, &[])
                            .into(),
                        false,
                    ));
                }
                None => info.push(label(self.tr("game_details.no_downloads"), true)),
            },
        }

        let border = hex(theme::MUTED);
        // the Epic update states take Play's place
        let epic_buttons = self
            .entry
            .as_ref()
            .filter(|_| self.loaded)
            .map(|entry| entry.members[entry.operational].clone())
            .and_then(|member| Some((self.epic_hero(&member, cx)?, member)))
            .map(|(state, member)| self.render_epic_hero(state, &member, border, cx));
        // the download member's finished step (the group's download game,
        // else the operational one), shown instead of Download
        let finished_button = self
            .entry
            .as_ref()
            .filter(|_| self.loaded)
            .and_then(|entry| {
                let member = entry
                    .game
                    .str("downloadGameId")
                    .and_then(|id| entry.members.iter().find(|m| m.id() == id))
                    .unwrap_or(&entry.members[entry.operational])
                    .clone();
                Some((super::finished_step::step(&member)?, member))
            })
            .map(|(step, member)| self.render_finished_step(step, &member, border, cx));
        let open_modal = cx.listener(|this: &mut GamePage, _, _, cx| {
            this.want_focus = true;
            this.open_repacks(cx);
        });
        let actions = if !self.loaded {
            div()
                .flex()
                .items_center()
                .gap(px(16.))
                .child(skel(36.0, 36.0, started))
                .child(skel(36.0, 36.0, started))
                .child(skel(100.0, 36.0, started))
                .into_any_element()
        } else if let Some(entry) = &self.entry {
            let operational = &entry.members[entry.operational];
            let playable = operational.is_playable();
            let favorite = entry.game.flag("favorite");
            let pinned = entry.game.flag("isPinned");
            let show_pin =
                entry.game.shop() != "custom" && crate::app::session(cx).read(cx).signed_in;
            let (op_shop, op_id) = (
                operational.shop().to_string(),
                operational.object_id().to_string(),
            );
            let running = crate::services::games::is_running(&format!("{op_shop}:{op_id}"), cx);
            let members: Vec<(String, String)> = entry
                .members
                .iter()
                .map(|m| (m.shop().to_string(), m.object_id().to_string()))
                .collect();
            let busy = self.library_action_pending;
            // a transfer in progress: the move's percentage (an English-only
            // label), opening Locations
            let transfer = crate::services::game_transfer::state(&op_shop, &op_id)
                .or_else(|| {
                    crate::services::game_transfer::state(&self.route.shop, &self.route.object_id)
                })
                .filter(|s| s.transferring());
            div()
                .flex()
                .items_center()
                .gap(px(16.))
                .child(if let Some(transfer) = transfer {
                    outline_button_in(
                        crate::custom_theme::slot::HERO_PANEL_ACTION_FIRST,
                        "hero-transfer",
                        None,
                        Some(
                            format!("Transferring {}%", (transfer.progress * 100.0).round()).into(),
                        ),
                        border,
                        true,
                    )
                    .on_click(cx.listener(|page: &mut GamePage, _, window, cx| {
                        page.open_options("locations", window, cx)
                    }))
                    .into_any_element()
                } else if running {
                    let (shop, id) = (op_shop.clone(), op_id.clone());
                    outline_button_in(
                        crate::custom_theme::slot::HERO_PANEL_ACTION_FIRST,
                        "hero-close",
                        Some("x-circle"),
                        Some(self.tr("game_details.close")),
                        border,
                        true,
                    )
                    .on_click(move |_, _, _| crate::services::games::close(&shop, &id))
                    .into_any_element()
                } else if let Some(epic) = epic_buttons {
                    epic
                } else if playable {
                    // Play launches the member; it waits while a PS4 PKG is
                    // extracted or applied (the game files are being written)
                    let member = operational.clone();
                    let pkg_job =
                        crate::services::ps4_pkg::is_job_running_for(&op_shop, &op_id, cx);
                    outline_button_in(
                        crate::custom_theme::slot::HERO_PANEL_ACTION_FIRST,
                        "hero-play",
                        Some("play"),
                        Some(self.tr("game_details.play")),
                        border,
                        !pkg_job,
                    )
                    .map(|b| {
                        if pkg_job {
                            // the disabled button look
                            b.opacity(crate::theme::DISABLED_OPACITY)
                        } else {
                            b.on_click(cx.listener(move |page: &mut GamePage, _, _, cx| {
                                page.launch_member(&member, Default::default(), cx)
                            }))
                        }
                    })
                    .into_any_element()
                } else if let Some(finished) = finished_button {
                    finished
                } else {
                    // disabled while the download member downloads; dimmed
                    // (opacity .5, still clickable) with no repacks, no Steam
                    // import to download and no Epic import
                    let download_member = entry
                        .game
                        .str("downloadGameId")
                        .and_then(|id| entry.members.iter().find(|m| m.id() == id))
                        .unwrap_or(operational);
                    let downloading = hydra_core::library::is_downloading(download_member);
                    let has_repacks = self
                        .download
                        .repacks_state
                        .as_ref()
                        .is_some_and(|r| !r.list.is_empty());
                    let active = || entry.members.iter().filter(|m| !m.flag("isDeleted"));
                    // the Steam import can still download on Steam (no
                    // executable yet)
                    let steam = active()
                        .find(|m| m.shop() == "steam" && m.flag("hasActiveSteamImport"))
                        .is_some_and(|m| m.str("executablePath").is_none_or(str::is_empty));
                    let epic =
                        active().any(|m| m.shop() == "epic" && m.flag("hasActiveEpicImport"));
                    let dim = !has_repacks && !steam && !epic;
                    // disabled while downloading: no hover, the not-allowed
                    // cursor
                    super::widgets::outline_button_in(
                        crate::custom_theme::slot::HERO_PANEL_ACTION_FIRST,
                        "hero-download",
                        Some("download"),
                        Some(self.tr("game_details.download")),
                        border,
                        !downloading,
                    )
                    .when(dim || downloading, |b| b.opacity(theme::DISABLED_OPACITY))
                    .when(!downloading, |b| b.on_click(open_modal))
                    .into_any_element()
                })
                .child(
                    // div.hero-panel-actions__separator
                    div()
                        .w(px(1.))
                        .h(px(40.))
                        .bg(theme::with_alpha(hex(theme::MUTED), 0.2))
                        .map(|d| {
                            let slot = crate::custom_theme::slot::HERO_PANEL_ACTIONS_SEPARATOR;
                            crate::custom_theme::apply::boxed(
                                crate::custom_theme::apply::surface(d, slot, 0.),
                                slot,
                                crate::custom_theme::apply::BoxProps::SIZE,
                            )
                        }),
                )
                // the heart fills, pops and bursts (like_burst.rs); the
                // library shows the change at once (services/favorites.rs)
                .child(
                    outline_button_in(
                        crate::custom_theme::slot::HERO_PANEL_ACTION,
                        "hero-favorite",
                        None,
                        None,
                        border,
                        true,
                    )
                    .child(
                        self.favorite_fx
                            .render(favorite, hex(theme::MUTED), Instant::now()),
                    )
                    .on_click({
                        let members = members.clone();
                        cx.listener(move |page: &mut GamePage, _, _, cx| {
                            page.toggle_favorite(members.clone(), !favorite, cx)
                        })
                    }),
                )
                // Pin: signed in and not a custom game
                .when(show_pin, |d| {
                    d.child(
                        outline_button_in(
                            crate::custom_theme::slot::HERO_PANEL_ACTION,
                            "hero-pin",
                            Some(if pinned { "pin-slash" } else { "pin" }),
                            None,
                            border,
                            true,
                        )
                        .when(!busy, |b| {
                            let members = members.clone();
                            b.on_click(cx.listener(move |page: &mut GamePage, _, _, cx| {
                                page.library_group_action(
                                    members.clone(),
                                    LibraryAction::Pin(!pinned),
                                    cx,
                                )
                            }))
                        }),
                    )
                })
                .child(
                    outline_button_in(
                        crate::custom_theme::slot::HERO_PANEL_ACTION,
                        "hero-options",
                        Some("gear"),
                        Some(self.tr("game_details.options")),
                        border,
                        true,
                    )
                    .on_hover(cx.listener(|page: &mut GamePage, is_hovered, _, _| {
                        if *is_hovered {
                            super::assets::decode_prefetched(
                                &page.route.shop,
                                &page.route.object_id,
                            );
                        }
                    }))
                    .on_click(cx.listener(
                        |page: &mut GamePage, _, window, cx| {
                            page.open_options("general", window, cx)
                        },
                    )),
                )
                .into_any_element()
        } else {
            // not in the library: Add to library and Open download options;
            // with no repacks only Add to library
            let has_repacks = self
                .download
                .repacks_state
                .as_ref()
                .is_some_and(|r| !r.list.is_empty());
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    outline_button_in(
                        crate::custom_theme::slot::HERO_PANEL_ACTION_FIRST,
                        "hero-add",
                        Some("plus-circle"),
                        Some(self.tr("game_details.add_to_library")),
                        border,
                        true,
                    )
                    .on_click(cx.listener(|page: &mut GamePage, _, _, cx| page.add_to_library(cx))),
                )
                .when(has_repacks, |d| {
                    d.child(
                        outline_button_in(
                            crate::custom_theme::slot::HERO_PANEL_ACTION,
                            "hero-download-options",
                            None,
                            Some(self.tr("game_details.open_download_options")),
                            border,
                            true,
                        )
                        .on_click(open_modal),
                    )
                })
                .into_any_element()
        };
        // .hero-panel__content
        let content = |d: Div| {
            crate::custom_theme::apply::surface(
                d.relative(),
                crate::custom_theme::slot::HERO_PANEL_CONTENT,
                0.,
            )
        };
        let left = if self.loaded {
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .map(content)
                .children(info)
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .map(content)
                .child(skel(150.0, 16.0, started))
                .child(skel(120.0, 16.0, started))
                .into_any_element()
        };

        // .hero-panel__progress-bar(--extraction): 3px along the bottom, the
        // width easing 0.2s, the download's dimmed while paused
        let now = Instant::now();
        let mut bars: Vec<gpui::AnyElement> = Vec::new();
        if let Some(progress) = download.extraction {
            let t = &mut self.hero_bars[0];
            if t.target() != progress as f32 {
                t.set(progress as f32, now);
            }
            bars.push(bottom_bar(t.value(now), hex(0xffffff), 1.0));
        }
        if download.show_bar {
            let want = download.shown as f32;
            if self.hero_bars[1].target() != want {
                self.hero_bars[1].set(want, now);
            }
            let dim = if download.active {
                1.0
            } else {
                theme::DISABLED_OPACITY
            };
            if self.hero_bars[2].target() != dim {
                self.hero_bars[2].set(dim, now);
            }
            bars.push(bottom_bar(
                self.hero_bars[1].value(now),
                hex(theme::MUTED),
                self.hero_bars[2].value(now),
            ));
        }
        // .game-details__hero-panel > .hero-panel: blur(10px), rgba(0,0,0,.6)
        // (a theme's own background replaces the tint; the blur stays)
        let tint =
            if crate::custom_theme::apply::has_background(crate::custom_theme::slot::HERO_PANEL) {
                black(0.0)
            } else {
                black(0.6)
            };
        frosted(native, 10.0, frost, hero_bounds, tint, 8.0)
            .absolute()
            .left(px(24.))
            .right(px(24.))
            .top(px(self.hero_height() - 88.0 + 8.0))
            .h(px(72.))
            .border_1()
            .border_color(white(0.15))
            .shadow(vec![
                BoxShadow::new(px(0.), px(4.), black(0.1)).blur_radius(px(6.)),
            ])
            .map(|d| {
                crate::custom_theme::apply::surface(d, crate::custom_theme::slot::HERO_PANEL, 8.)
            })
            .map(|d| {
                crate::custom_theme::apply::text(d, crate::custom_theme::slot::HERO_PANEL_TEXT)
            })
            .flex()
            .items_center()
            .justify_between()
            .px(px(24.))
            .child(left)
            .child(div().flex_none().child(actions))
            // the bars over the theme's background layer
            .children(bars)
    }
}

/// The hero panel's view of the open game's extraction and download.
pub(super) struct HeroDownload {
    /// the extraction's progress (0..1)
    extraction: Option<f64>,
    /// active or paused and not finished
    has_download: bool,
    active: bool,
    /// the live packet's progress while active, else the stored one
    shown: f64,
    show_bar: bool,
}

impl GamePage {
    fn hero_download_state(&self, cx: &gpui::App) -> HeroDownload {
        let id = format!("{}:{}", self.route.shop, self.route.object_id);
        let state = crate::services::downloads::state(cx);
        let extraction = state
            .as_ref()
            .and_then(|s| s.read(cx).extraction.clone())
            .filter(|(visible, _)| *visible == id)
            .map(|(_, p)| p);
        let mut out = HeroDownload {
            extraction,
            has_download: false,
            active: false,
            shown: 0.0,
            show_bar: false,
        };
        // HYDRA_DEV_HERO_DOWNLOAD=active:0.6 | paused:0.42 | extract:0.3 shows
        // a state without a download
        if let Ok(dev) = std::env::var("HYDRA_DEV_HERO_DOWNLOAD")
            && let Some((kind, value)) = dev.split_once(':')
            && let Ok(value) = value.parse::<f64>()
        {
            match kind {
                "extract" => out.extraction = Some(value),
                _ => {
                    out.has_download = true;
                    out.active = kind == "active";
                    out.shown = value;
                    out.show_bar = true;
                }
            }
            return out;
        }
        let Some(download) = hydra_downloads::layout::get(&crate::app::db(), &id) else {
            return out;
        };
        let status = hydra_downloads::layout::status(&download).to_string();
        let progress = download
            .get("progress")
            .and_then(serde_json::Value::as_f64)
            .unwrap_or(0.0);
        let live = state
            .and_then(|s| s.read(cx).last_packet.clone())
            .filter(|p| p.game_id == id && status == "active");
        out.shown = live.map_or(progress, |p| p.progress);
        out.has_download = matches!(status.as_str(), "active" | "paused") && progress != 1.0;
        out.active = status == "active";
        out.show_bar = (status == "active" && progress < 1.0) || status == "paused";
        out
    }
}

/// progress.hero-panel__progress-bar: the element, its
/// `::-webkit-progress-bar` (the track) and `::-webkit-progress-value`.
fn bottom_bar(value: f32, color: gpui::Rgba, opacity: f32) -> gpui::AnyElement {
    let slot = crate::custom_theme::slot::HERO_PANEL_PROGRESS;
    let pseudo =
        |p| crate::custom_theme::apply::pseudo_background(slot, hydra_theme::State::Normal, p);
    div()
        .absolute()
        .left_0()
        .right_0()
        .bottom_0()
        .h(px(3.))
        .when(opacity < 0.999, |d| d.opacity(opacity))
        .when_some(pseudo(hydra_theme::PseudoElement::ProgressBar), |d, c| {
            d.bg(c)
        })
        .map(|d| crate::custom_theme::apply::surface(d, slot, 0.))
        .map(|d| {
            crate::custom_theme::apply::boxed(
                d,
                slot,
                crate::custom_theme::apply::BoxProps {
                    height: true,
                    ..Default::default()
                },
            )
        })
        .child(
            div()
                .h_full()
                .w(gpui::relative(value.clamp(0.0, 1.0)))
                .bg(pseudo(hydra_theme::PseudoElement::ProgressValue).unwrap_or(color)),
        )
        .into_any_element()
}

fn skel(w: f32, h: f32, started: Instant) -> impl IntoElement {
    super::widgets::skeleton(Some(w), h, 6.0, started)
}

/// The emulation saves button's content: the animated cloud (26px over a
/// 20x16 box) and "Cloud save".
fn emulation_cloud_content() -> gpui::AnyElement {
    div()
        .px(px(CLOUD_ACTION_HORIZONTAL_PADDING))
        .flex()
        .items_center()
        .gap(px(8.))
        .child(div().relative().w(px(20.)).h(px(16.)).flex_none().children(
            crate::gifs::get("cloud-animated", 26.).map(|gif| {
                gpui::img(gif)
                    .absolute()
                    .left(px(-3.))
                    .top(px(-3.))
                    .size(px(26.))
            }),
        ))
        .child(
            div()
                .text_size(px(theme::SMALL_SIZE))
                .text_color(hex(theme::MUTED))
                .map(|d| {
                    crate::custom_theme::apply::text(
                        d,
                        crate::custom_theme::slot::GAME_DETAILS_CLOUD_SYNC,
                    )
                })
                .child(crate::app::tr("game_details.cloud_save")),
        )
        .into_any_element()
}

/// The emulation saves button: signed out the sign-in, else the options on
/// the emulation saves category.
fn emulation_cloud_clicked(shop: &str, object_id: &str) {
    if !crate::app::api().is_logged_in() {
        crate::ui_thread::invoke(|cx| crate::services::auth::sign_in(cx));
        return;
    }
    crate::game::request_modal(
        shop,
        object_id,
        crate::game::PageModal::Options(
            hydra_core::cloud_save_visibility::EMULATION_SAVES_CATEGORY,
        ),
    );
}
