//! The page column: description header, gallery slider (screenshots and
//! trailers), the description, similar games and reviews.

use std::time::Instant;

use gpui::{
    Bounds, BoxShadow, Context, Corners, FontWeight, InteractiveElement, IntoElement,
    MotionDurationExt, PaintQuad, ParentElement, SharedString, StatefulInteractiveElement, Styled,
    Window, canvas, div, img, millis, point, prelude::*, px, size, svg,
};

use super::widgets::{paint_skeleton, round_button, round_button_in, skeleton};
use super::{DescBlock, GamePage, Lightbox, track_bounds};
use crate::assets::icon;
use crate::nav::{GameRoute, NavEvent};
use crate::theme::{self, Tween, black, ease, hex, white};

const DESCRIPTION_PARAGRAPH_GAP: f32 = 8.;

pub(super) fn cover_rect(b: Bounds<gpui::Pixels>, aspect: f32) -> Bounds<gpui::Pixels> {
    let (bw, bh) = (f32::from(b.size.width), f32::from(b.size.height));
    let (w, h) = if aspect > bw / bh {
        (bh * aspect, bh)
    } else {
        (bw, bw / aspect)
    };
    Bounds {
        origin: point(
            b.origin.x + px((bw - w) / 2.0),
            b.origin.y + px((bh - h) / 2.0),
        ),
        size: size(px(w), px(h)),
    }
}

fn contain_rect(b: Bounds<gpui::Pixels>, aspect: f32) -> Bounds<gpui::Pixels> {
    let (bw, bh) = (f32::from(b.size.width), f32::from(b.size.height));
    let (w, h) = if aspect > bw / bh {
        (bw, bw / aspect)
    } else {
        (bh * aspect, bh)
    };
    Bounds {
        origin: point(
            b.origin.x + px((bw - w) / 2.0),
            b.origin.y + px((bh - h) / 2.0),
        ),
        size: size(px(w), px(h)),
    }
}

fn format_time(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// `h2.game-details__description-title` (and the page's other h2 titles).
pub fn section_title(text: SharedString) -> impl IntoElement {
    div()
        .text_size(px(20.))
        .font_weight(FontWeight::BOLD)
        .text_color(hex(theme::BODY))
        .map(|d| crate::custom_theme::apply::text(d, crate::custom_theme::slot::CONTENT_H2))
        .map(|d| {
            crate::custom_theme::apply::text(
                d,
                crate::custom_theme::slot::GAME_DETAILS_DESCRIPTION_TITLE,
            )
        })
        .child(text)
}

impl GamePage {
    /// A custom game only has the screenshots and the IGDB times there.
    pub(super) fn has_sidebar(&self) -> bool {
        self.route.shop != "custom"
            || crate::screenshot_ui::enabled()
            || self.hltb.as_ref().is_some_and(|times| !times.is_empty())
    }

    /// The page layout's widths (container queries on the page).
    pub(super) fn widths(&self) -> (f32, f32, f32) {
        let page = self
            .viewport
            .get()
            .map(|b| f32::from(b.size.width))
            .unwrap_or(1200.0);
        let container = page - 9.0 - 48.0;
        if !self.has_sidebar() {
            return (0.0, container, container.min(800.0));
        }
        let sidebar = (container * 0.28).clamp(280.0, 380.0);
        let content = container - 24.0 - sidebar;
        let column = content.min(800.0);
        (sidebar, content, column)
    }

    pub(super) fn render_body(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (_, content_w, column) = self.widths();
        let started = self.skeleton_started;
        let is_custom = self.route.shop == "custom";
        // div.description-header > section.description-header__info > p ×2
        let header = div()
            .relative()
            .w_full()
            // without a sidebar the column is centered in a wider page
            .when(!self.has_sidebar(), |d| d.max_w(px(column)))
            .h(px(72.))
            .flex_none()
            .rounded(px(8.))
            .border_1()
            .border_color(white(0.05))
            .bg(hex(theme::BACKGROUND))
            .shadow(vec![
                BoxShadow::new(px(0.), px(4.), black(0.1)).blur_radius(px(12.)),
            ])
            .map(|d| {
                crate::custom_theme::apply::surface(
                    d,
                    crate::custom_theme::slot::DESCRIPTION_HEADER,
                    8.,
                )
            })
            .map(|d| {
                crate::custom_theme::apply::text(
                    d,
                    crate::custom_theme::slot::DESCRIPTION_HEADER_TEXT,
                )
            })
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(4.))
            .px(px(17.))
            // section.description-header__info: the lines' direction and
            // alignment (a theme may run them on one row); the header and
            // the info are one element here
            .map(|d| {
                let info = crate::custom_theme::slot::DESCRIPTION_HEADER_INFO;
                let d = crate::custom_theme::apply::flex_layout(d, info);
                crate::custom_theme::apply::boxed(
                    d,
                    crate::custom_theme::slot::DESCRIPTION_HEADER,
                    crate::custom_theme::apply::BoxProps::INNER,
                )
            })
            .when(
                crate::custom_theme::apply::is_row(
                    crate::custom_theme::slot::DESCRIPTION_HEADER_INFO,
                ),
                |d| d.flex_wrap().items_center().justify_start().gap_x(px(16.)),
            )
            .map(|d| {
                if self.loaded {
                    let i18n = crate::app::i18n();
                    let shows = |text: &str| !is_custom || !text.is_empty();
                    d.when(shows(&self.release_date), |d| {
                        d.child(
                            div()
                                .text_size(px(theme::SMALL_SIZE))
                                .font_weight(FontWeight::BOLD)
                                .child(i18n.t_with(
                                    "game_details.release_date",
                                    &[("date", self.release_date.to_string().into())],
                                )),
                        )
                    })
                    .when(shows(&self.publisher), |d| {
                        d.child(div().text_size(px(theme::SMALL_SIZE)).child(i18n.t_with(
                            "game_details.publisher",
                            &[("publisher", self.publisher.to_string().into())],
                        )))
                    })
                } else {
                    d.child(skeleton(Some(200.0), 16.0, 4.0, started))
                        .child(skeleton(Some(150.0), 16.0, 4.0, started))
                }
            });

        // parts far from the viewport are their height (lazy.rs)
        let gallery = if self.loaded && !self.media.is_empty() {
            self.lazy_part("gallery", |p| {
                Some(p.render_gallery(column, now, window, cx).into_any_element())
            })
            .unwrap_or_else(|| div().into_any_element())
        } else if !self.loaded {
            div()
                .py(px(12.))
                .child(skeleton(Some(column), 250.0, 8.0, started))
                .into_any_element()
        } else {
            div().into_any_element()
        };
        // the description header needs shop details, similar games only
        // take Steam and LaunchBox games (IGDB's for a custom game), and
        // custom games have no reviews
        let shop = self.route.shop.clone();
        let show_header = !self.loaded
            || (self.details.is_some()
                && !(is_custom && self.release_date.is_empty() && self.publisher.is_empty()));
        let scale = window.scale_factor();
        let description = self.lazy_part("description", |p| {
            Some(p.render_description(column, scale, cx).into_any_element())
        });
        let has_similar = shop == "steam"
            || shop == "launchbox"
            || self.similar.as_ref().is_some_and(|games| !games.is_empty());
        let similar = if has_similar {
            self.lazy_part("similar", |p| {
                p.render_similar(column, now, scale, cx)
                    .map(IntoElement::into_any_element)
            })
        } else {
            None
        };
        let reviews = if shop != "custom" {
            self.lazy_part("reviews", |p| {
                p.render_reviews(column, window, cx)
                    .map(IntoElement::into_any_element)
            })
        } else {
            None
        };
        let reviews_anchor = self.reviews_anchor.clone();
        let prompt = self.render_review_prompt(column, now, cx);
        let custom_notices = self.render_custom_notices(window, cx);
        // "Wrong game?" opens it under the details, where the click was
        let (match_above, match_below) = match self.render_custom_match(cx) {
            Some(ask) if self.details.is_some() => (None, Some(ask)),
            ask => (ask, None),
        };
        let custom_source = self.render_custom_change(cx);
        let _ = content_w;

        // .game-details__description-content: gap 12px, the 800px column, centered
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .map(|d| {
                crate::custom_theme::apply::surface(
                    d,
                    crate::custom_theme::slot::GAME_DETAILS_DESCRIPTION_CONTENT,
                    0.,
                )
            })
            .flex()
            .flex_col()
            .items_center()
            .gap(px(12.))
            .when(show_header, |d| d.child(header))
            .children(prompt)
            .children(custom_notices.map(|notices| div().w(px(column)).child(notices)))
            .children(match_above.map(|ask| div().w(px(column)).child(ask)))
            .child(div().w(px(column)).child(gallery))
            .child(div().w(px(column)).children(description))
            .children(custom_source.map(|source| div().w(px(column)).child(source)))
            .children(match_below.map(|ask| div().w(px(column)).child(ask)))
            .children(similar.map(|s| div().w(px(column)).child(s)))
            .children(reviews.map(|r| track_bounds(div().w(px(column)).child(r), &reviews_anchor)))
    }

    fn render_gallery(
        &mut self,
        width: f32,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let count = self.media.len();
        let window_h = f32::from(window.viewport_size().height);
        // aspect-ratio 16/9, max-height 60vh
        let height = (width * 9.0 / 16.0).min(window_h * 0.6);
        let index = self.gallery.index;
        // dragging, the track follows the pointer (with the edge friction)
        let track = match self.gallery.drag.filter(|d| d.dragging) {
            Some(d) => index as f32 - self.gallery_resisted(d.dx) / width.max(1.0),
            None => self.gallery.track.value(now),
        };
        let hover = self.gallery.hover.value(now);
        let corner_alpha = hover * (1.0 - self.gallery.drag_hide.value(now));

        // img.gallery-slider__media: the theme's corners
        let media_radii =
            crate::custom_theme::apply::radii(crate::custom_theme::slot::GALLERY_MEDIA, 4.);
        // Slides near the current one: screenshots, or the trailer's frame.
        let mut slides = Vec::new();
        for i in index.saturating_sub(1)..=(index + 1).min(count - 1) {
            let item = &self.media[i];
            let image = self
                .images
                .get(&format!("full:{i}"))
                .or_else(|| self.images.get(&format!("thumb:{i}")))
                .cloned();
            let frame = self
                .player
                .as_ref()
                .filter(|p| p.index == i && item.is_video)
                .and_then(|p| p.frame.clone());
            let fit = self
                .player
                .as_ref()
                .map(|p| p.fit.clone())
                .unwrap_or_default();
            let seen = self
                .player
                .as_ref()
                .filter(|p| p.index == i && item.is_video)
                .map(|p| p.seen.clone());
            let x = (i as f32 - track) * width;
            slides.push(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, cx| {
                        if let Some(seen) = &seen {
                            super::media::mark_seen(window, bounds, seen);
                        }
                        let radii = media_radii;
                        window.paint_quad(
                            PaintQuad::new(bounds)
                                .background(hex(0x0d0d0d))
                                .corner_radii(radii),
                        );
                        if let Some(frame) = frame {
                            let s = frame.size();
                            let rect =
                                contain_rect(bounds, s.width.0 as f32 / s.height.0.max(1) as f32);
                            super::media::paint_frame(window, bounds, rect, radii, frame, &fit);
                        } else if let Some(image) = image {
                            let rect = cover_rect(bounds, image.aspect());
                            let shown = image.image.frame_in(bounds, window, cx);
                            let _ = window.paint_image(bounds, rect, radii, 0.0, shown, 0, false);
                        }
                    },
                )
                .absolute()
                .left(px(x))
                .top_0()
                .w(px(width))
                .h(px(height)),
            );
        }

        let item_is_video = self.media[index].is_video;
        let player_here = item_is_video && self.player.as_ref().is_some_and(|p| p.index == index);
        let hovering = self.gallery.hovering;
        let video_chrome = if player_here {
            super::player_ui::render(
                self,
                super::player_ui::Variant::Inline,
                hovering,
                None,
                Instant::now(),
                cx,
            )
        } else {
            None
        };

        // prev/next: slide in from +-100px with the opacity, 300ms
        let arrow_alpha = hover;
        // the gallery doesn't loop: both arrows show but do nothing at the
        // ends
        let prev = (count > 1).then(|| {
            round_button_in(
                Some(crate::custom_theme::slot::GALLERY_BUTTON_LEFT),
                "gallery-prev",
                "chevron-left",
                48.0,
                36.0,
                arrow_alpha,
            )
            .absolute()
            .left(px(8.0 - 100.0 * (1.0 - hover)))
            .top(px((height - 48.0) / 2.0))
            .on_click(cx.listener(move |this, _, _, cx| {
                if index > 0 {
                    this.go_to(index - 1, Instant::now());
                    cx.notify();
                }
            }))
        });
        let next = (count > 1).then(|| {
            round_button_in(
                Some(crate::custom_theme::slot::GALLERY_BUTTON_RIGHT),
                "gallery-next",
                "chevron-right",
                48.0,
                36.0,
                arrow_alpha,
            )
            .absolute()
            .right(px(8.0 - 100.0 * (1.0 - hover)))
            .top(px((height - 48.0) / 2.0))
            .on_click(cx.listener(move |this, _, _, cx| {
                if index + 1 < count {
                    this.go_to(index + 1, Instant::now());
                    cx.notify();
                }
            }))
        });
        let corner = (!item_is_video && corner_alpha > 0.001).then(|| {
            let el = div()
                .id("gallery-fullscreen")
                .absolute()
                .right(px(8.))
                .bottom(px(4.))
                .size(px(36.))
                .rounded(px(6.))
                .bg(white(0.0))
                .transitions(|t| t.bg(millis(150).with_easing(ease)))
                .hover(|s| s.bg(white(0.1)))
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_center()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_lightbox(index, true, Instant::now());
                    cx.notify();
                }))
                .child(
                    svg()
                        .path(icon("corners-out"))
                        .size(px(24.))
                        .text_color(white(corner_alpha)),
                );
            crate::components::tooltip::attach(
                el,
                "gallery-fullscreen",
                format!("{} (F)", crate::app::tr("game_details.fullscreen")),
                crate::components::tooltip::Place::Top,
            )
        });

        let viewport = div()
            .id("gallery-viewport")
            .relative()
            .w(px(width))
            .h(px(height))
            .mt(px(12.))
            .rounded(px(8.))
            .overflow_hidden()
            // div.gallery-slider__viewport
            .map(|d| {
                crate::custom_theme::apply::surface(
                    d,
                    crate::custom_theme::slot::GALLERY_VIEWPORT,
                    8.,
                )
            })
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                // --hover (screenshots driven by posted input): the posted
                // move's immediate mouse-leave is ignored, like in the library
                if !*hovered && this.args.hover.is_some() {
                    return;
                }
                this.gallery.hovering = *hovered;
                this.chrome.wake();
                this.gallery
                    .hover
                    .set(if *hovered { 1.0 } else { 0.0 }, Instant::now());
                this.gallery.last_activity = Instant::now();
                cx.notify();
            }))
            .on_mouse_move(cx.listener(|this, ev: &gpui::MouseMoveEvent, _, cx| {
                // (before the drag layer is up; the same move twice is ignored)
                this.gallery_drag_move(f32::from(ev.position.x), Instant::now());
                this.gallery.last_activity = Instant::now();
                this.chrome.wake();
                cx.notify();
            }))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |this, ev: &gpui::MouseDownEvent, _, cx| {
                    this.gallery.suppress_click = false;
                    this.activating_press = this.press_activates_trailer();
                    this.gallery.drag = Some(super::Drag::new(f32::from(ev.position.x), width));
                    // the drag layer joins on the next frame
                    cx.notify();
                }),
            )
            .on_click(cx.listener(move |this, ev: &gpui::ClickEvent, _, cx| {
                // the release that ended a drag
                if std::mem::take(&mut this.gallery.suppress_click) {
                    return;
                }
                if this.media[index].is_video {
                    // each click toggles playback (the second one undoes the
                    // first); a double click also goes fullscreen
                    // (the press that brought the window back already resumed
                    // it: toggling would pause it again)
                    let activating = std::mem::take(&mut this.activating_press);
                    if let Some(p) = this.player.as_mut().filter(|p| p.index == index) {
                        if activating {
                            p.play();
                        } else if p.playing && !p.ended {
                            p.pause();
                        } else {
                            p.play();
                        }
                        let playing = p.playing;
                        this.chrome.flash(playing);
                        this.chrome.wake();
                        if ev.click_count() == 2 {
                            this.toggle_video_fullscreen(
                                super::player_ui::Variant::Inline,
                                Instant::now(),
                            );
                        }
                    }
                } else {
                    this.open_lightbox(index, false, Instant::now());
                }
                cx.notify();
            }))
            .children(slides)
            .children(video_chrome)
            .children(prev)
            .children(next)
            .children(corner)
            .children(self.gallery.drag.is_some().then(|| {
                drag_layer(
                    cx.entity().downgrade(),
                    |page, x, now| page.gallery_drag_move(x, now),
                    |page, now| page.gallery_drag_end(now),
                )
            }));

        // The preview strip: square thumbs at 12% of the width, gap 4,
        // opacity 0.3 / hover 0.8 / current 1 (200ms).
        let thumb = width * 0.12;
        let strip_w = count as f32 * thumb + count.saturating_sub(1) as f32 * 4.0;
        let strip_max = (strip_w - width).max(0.0);
        // the strip scrolls on its own (drag, fling, horizontal wheel); a
        // clicked thumb out of view eases to the middle
        self.gallery.strip.max = strip_max;
        self.gallery.strip.tick(now, strip_max);
        let strip_offset = self.gallery.strip.offset(now, strip_max);
        let strip_x = -strip_offset;
        let mut thumbs = Vec::new();
        for i in 0..count {
            let image = self.images.get(&format!("thumb:{i}")).cloned();
            let is_video = self.media[i].is_video;
            let current = i == index;
            let group: SharedString = format!("thumb-{i}").into();
            // button.gallery-slider__preview-button(--active)
            let slot = if current {
                crate::custom_theme::slot::GALLERY_PREVIEW_BUTTON_ACTIVE
            } else {
                crate::custom_theme::slot::GALLERY_PREVIEW_BUTTON
            };
            // a theme's opacity stands in for the veil (and its border for
            // the veil's line, drawn around the image)
            let themed_opacity =
                crate::custom_theme::with_style(slot, hydra_theme::State::Normal, |s| {
                    s.opacity.is_some()
                })
                .unwrap_or(false);
            let themed_border = crate::custom_theme::apply::has_border(slot);
            // img.gallery-slider__preview-image: the theme's corners
            let thumb_radii = crate::custom_theme::apply::radii(
                if current {
                    crate::custom_theme::slot::GALLERY_PREVIEW_IMAGE_ACTIVE
                } else {
                    crate::custom_theme::slot::GALLERY_PREVIEW_IMAGE
                },
                4.,
            );
            thumbs.push(
                div()
                    .id(("gallery-thumb", i))
                    .group(group.clone())
                    .absolute()
                    .left(px(strip_x + i as f32 * (thumb + 4.0)))
                    .top_0()
                    .size(px(thumb))
                    .rounded(px(4.))
                    .overflow_hidden()
                    .cursor_pointer()
                    .map(|d| crate::custom_theme::apply::surface(d, slot, 4.))
                    .transitions(move |t| {
                        crate::custom_theme::apply::eased(
                            t.opacity(millis(200).with_easing(ease)),
                            slot,
                        )
                    })
                    .map(|d| {
                        if themed_opacity && !current {
                            // :hover { opacity: 0.8 }, over the theme's plain rule
                            d.hover(move |s| {
                                crate::custom_theme::apply::hover(s.opacity(0.8), slot)
                            })
                        } else {
                            crate::custom_theme::apply::with_hover(d, slot)
                        }
                    })
                    .on_hover(cx.listener(move |this, is_hovered, _, _| {
                        this.point_at_slide(i, *is_hovered);
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        // the release that ended a drag
                        if std::mem::take(&mut this.gallery.strip.suppress_click) {
                            return;
                        }
                        let now = Instant::now();
                        this.go_to(i, now);
                        let max = this.gallery.strip.max;
                        this.gallery
                            .strip
                            .reveal(i as f32 * (thumb + 4.0), thumb, width, now, max);
                        cx.notify();
                    }))
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, window, cx| {
                                if let Some(image) = image {
                                    let rect = cover_rect(bounds, image.aspect());
                                    let shown = image.image.frame_in(bounds, window, cx);
                                    let _ = window.paint_image(
                                        bounds,
                                        rect,
                                        thumb_radii,
                                        0.0,
                                        shown,
                                        0,
                                        false,
                                    );
                                }
                            },
                        )
                        .absolute()
                        .inset_0(),
                    )
                    .when(is_video, |d| {
                        d.child(
                            div()
                                .absolute()
                                .inset_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    // ids of their own: GPUI derives the same id for every
                                    // id-less `transitions()` element, so this circle and
                                    // the veil below shared one transition, chased each
                                    // other's colors and asked for a frame every vsync
                                    div()
                                        .id("play")
                                        .size(px(40.))
                                        .rounded(px(20.))
                                        .bg(black(0.4))
                                        .transitions(|t| t.bg(millis(200).with_easing(ease)))
                                        .group_hover(group.clone(), |s| s.bg(black(0.6)))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            svg()
                                                .path(icon("play-fill"))
                                                .size(px(18.))
                                                .text_color(white(1.0)),
                                        ),
                                ),
                        )
                    })
                    // opacity over the flat page background: a veil of the background
                    // color (GPUI CE has no per-image opacity).
                    .child(
                        div()
                            .id("veil")
                            .absolute()
                            .inset_0()
                            .rounded(px(4.))
                            .when(!themed_border, |d| {
                                d.border_1().border_color(theme::border())
                            })
                            .bg(theme::with_alpha(
                                hex(0x0f0f0f),
                                if current || themed_opacity { 0.0 } else { 0.7 },
                            ))
                            .transitions(|t| t.bg(millis(200).with_easing(ease)))
                            .when(!current && !themed_opacity, |d| {
                                d.group_hover(group.clone(), |s| {
                                    s.bg(theme::with_alpha(hex(0x0f0f0f), 0.2))
                                })
                            }),
                    ),
            );
        }
        let strip = div()
            .id("gallery-strip")
            .relative()
            .w(px(width))
            .h(px(thumb))
            .mt(px(8.))
            .mb(px(8.))
            .overflow_hidden()
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, ev: &gpui::MouseDownEvent, _, cx| {
                    let max = this.gallery.strip.max;
                    this.gallery
                        .strip
                        .press(f32::from(ev.position.x), Instant::now(), max);
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, ev: &gpui::MouseMoveEvent, _, cx| {
                let max = this.gallery.strip.max;
                if this
                    .gallery
                    .strip
                    .drag_move(f32::from(ev.position.x), Instant::now(), max)
                {
                    cx.notify();
                }
            }))
            // horizontal deltas scroll the strip, unscaled; vertical ones
            // scroll the page
            .on_scroll_wheel(cx.listener(|this, ev: &gpui::ScrollWheelEvent, _, cx| {
                let dx = match ev.delta {
                    gpui::ScrollDelta::Pixels(p) => f32::from(p.x),
                    gpui::ScrollDelta::Lines(l) => l.x * crate::scroll::PX_PER_LINE,
                };
                if dx == 0.0 || this.gallery.strip.max <= 0.0 {
                    return;
                }
                let max = this.gallery.strip.max;
                this.gallery.strip.wheel(dx, Instant::now(), max);
                cx.stop_propagation();
                cx.notify();
            }))
            .children(thumbs)
            .children(self.gallery.strip.drag.is_some().then(|| {
                drag_layer(
                    cx.entity().downgrade(),
                    |page, x, now| {
                        let max = page.gallery.strip.max;
                        page.gallery.strip.drag_move(x, now, max)
                    },
                    |page, now| page.gallery.strip.release(now),
                )
            }));
        // a 10px scrollbar with the global thumb style (0.25 on hover): the
        // thumb drags the strip, a press on the track beside it pages toward
        // the press
        let scrollbar = (strip_max > 0.0).then(|| {
            let thumb_w = (width * width / strip_w).max(24.0).min(width);
            let thumb_left = (width - thumb_w) * (strip_offset / strip_max);
            let ratio = strip_max / (width - thumb_w).max(1.0);
            let held = self.gallery.strip.bar.is_some();
            let track = |id: &'static str, left: f32, w: f32, forward: bool| {
                div()
                    .id(id)
                    .absolute()
                    .top_0()
                    .left(px(left))
                    .w(px(w.max(0.0)))
                    .h(px(10.))
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(move |this, _: &gpui::MouseDownEvent, _, cx| {
                            let max = this.gallery.strip.max;
                            this.gallery.strip.page(forward, width, Instant::now(), max);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
            };
            div()
                .relative()
                .w(px(width))
                .h(px(10.))
                .bg(black(0.2))
                .child(track("gallery-bar-before", 0.0, thumb_left, false))
                .child(track(
                    "gallery-bar-after",
                    thumb_left + thumb_w,
                    width - thumb_left - thumb_w,
                    true,
                ))
                .child(
                    div()
                        .id("gallery-bar-thumb")
                        .absolute()
                        .top_0()
                        .left(px(thumb_left))
                        .w(px(thumb_w))
                        .h(px(10.))
                        .rounded(px(24.))
                        .bg(white(if held { 0.25 } else { 0.15 }))
                        .hover(|s| s.bg(white(0.25)))
                        .on_mouse_down(
                            gpui::MouseButton::Left,
                            cx.listener(move |this, ev: &gpui::MouseDownEvent, _, cx| {
                                let max = this.gallery.strip.max;
                                this.gallery.strip.bar_press(
                                    f32::from(ev.position.x),
                                    ratio,
                                    Instant::now(),
                                    max,
                                );
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                )
                .children(held.then(|| {
                    drag_layer(
                        cx.entity().downgrade(),
                        |page, x, _| {
                            let max = page.gallery.strip.max;
                            page.gallery.strip.bar_move(x, max)
                        },
                        |page, _| page.gallery.strip.bar_release(),
                    )
                }))
        });

        // div.gallery-slider__container
        div()
            .relative()
            .flex()
            .flex_col()
            .pb(px(12.))
            .map(|d| {
                crate::custom_theme::apply::surface(
                    d,
                    crate::custom_theme::slot::GALLERY_SLIDER,
                    0.,
                )
            })
            .child(viewport)
            .child(strip)
            .children(scrollbar)
    }

    /// Opens the viewer on `index`: the video and corner buttons open the
    /// fullscreen viewer (black, no blur), a click on a screenshot the dimmed one.
    pub(super) fn open_lightbox(&mut self, index: usize, fullscreen: bool, now: Instant) {
        self.want_focus = true;
        let video = self.media.get(index).is_some_and(|m| m.is_video);
        let ready = self.images.get(&format!("full:{index}")).is_some();
        self.lightbox = Some(Lightbox::new(index, fullscreen, video, ready, now));
        // the inline controls bar is under the viewer now
        self.chrome.over_controls = false;
        self.update_media_window();
    }

    fn render_description(
        &mut self,
        width: f32,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let started = self.skeleton_started;
        if !self.loaded {
            return div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .children((0..8).map(|_| skeleton(None, 22.0, 4.0, started)))
                .child(
                    div().flex().child(
                        div()
                            .w(gpui::relative(0.6))
                            .child(skeleton(None, 22.0, 4.0, started)),
                    ),
                )
                .into_any_element();
        }
        // the about_this_game title and text only with a description
        if self.desc.is_empty() {
            return div().into_any_element();
        }
        // Description images and clip posters load at the widest the column
        // gets (800px) in device pixels: they are drawn no wider than the
        // column, and a 1600px decode (every frame of a GIF) held tens of MB
        // more on long Steam descriptions at 100% scale.
        let device_w = ((800.0 * scale).ceil() as u32).max(1);
        for block in &self.desc {
            match block.uncentered() {
                DescBlock::Image(key, src)
                | DescBlock::Video {
                    key,
                    poster: Some(src),
                    ..
                } => self
                    .images
                    .request(key, src, super::Recipe::MaxWidth(device_w)),
                _ => {}
            }
        }
        let mut blocks = Vec::new();
        for (i, block) in self.desc.iter().enumerate() {
            let centered = matches!(block, DescBlock::Centered(_));
            let follows_paragraph =
                i > 0 && matches!(self.desc[i - 1].uncentered(), DescBlock::Paragraph(_));
            let element = match block.uncentered() {
                DescBlock::Heading(text) => div()
                    .py(px(16.))
                    .text_size(px(21.))
                    .line_height(px(28.))
                    .font_weight(FontWeight::BOLD)
                    .child(text.clone())
                    .into_any_element(),
                DescBlock::Paragraph(rich) => div()
                    .when(follows_paragraph, |d| d.pt(px(DESCRIPTION_PARAGRAPH_GAP)))
                    .child(rich.interactive(("desc-text", i)))
                    .into_any_element(),
                DescBlock::Bullet(rich) => div()
                    .flex()
                    .pl(px(22.))
                    .gap(px(10.))
                    .when(centered, |d| d.justify_center())
                    .child(
                        div()
                            .pt(px(8.))
                            .child(div().size(px(5.)).rounded(px(2.5)).bg(hex(theme::BODY))),
                    )
                    .child(
                        div()
                            .when(!centered, |d| d.flex_1())
                            .min_w_0()
                            .child(rich.interactive(("desc-bullet", i))),
                    )
                    .into_any_element(),
                DescBlock::Image(key, src) => match self.images.get(key) {
                    // an AVIF sequence plays like a clip
                    Some(image) if super::desc_clip::is_avif_url(src) => {
                        let image = image.clone();
                        let page = cx.entity().downgrade();
                        self.desc_clips.avif_element(key, src, &image, width, page)
                    }
                    Some(image) => {
                        let w = (image.width as f32).min(width);
                        let h = w / image.aspect();
                        div()
                            .pt(px(8.))
                            .pb(px(24.))
                            .child(
                                img(image.image.clone())
                                    .id(("desc-image", i))
                                    .w(px(w))
                                    .h(px(h))
                                    .rounded(px(5.)),
                            )
                            .into_any_element()
                    }
                    None => div().into_any_element(),
                },
                DescBlock::Video { key, src, .. } => {
                    let poster = self.images.get(key).cloned();
                    let page = cx.entity().downgrade();
                    self.desc_clips
                        .element(key, src, poster.as_ref(), width, page)
                }
                DescBlock::Spacer => div().h(px(22.)).into_any_element(),
                DescBlock::Centered(_) => div().into_any_element(),
            };
            blocks.push(match (centered, block.uncentered()) {
                (false, _) => element,
                (true, DescBlock::Image(..) | DescBlock::Video { .. }) => div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(element)
                    .into_any_element(),
                (true, _) => div().text_center().child(element).into_any_element(),
            });
        }
        let measured = self.desc_height.clone();
        let full = measured.get();
        let overflowing = full > 300.0;
        let expanded = self.desc_expanded;
        // div.game-details__description
        let body = div()
            .relative()
            .w_full()
            .when(overflowing && !expanded, |d| d.h(px(300.)))
            .overflow_hidden()
            .map(|d| {
                crate::custom_theme::apply::surface(
                    d,
                    crate::custom_theme::slot::GAME_DETAILS_DESCRIPTION,
                    0.,
                )
            })
            .map(|d| {
                crate::custom_theme::apply::boxed(
                    d,
                    crate::custom_theme::slot::GAME_DETAILS_DESCRIPTION,
                    crate::custom_theme::apply::BoxProps::INNER,
                )
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .text_size(px(theme::BODY_SIZE))
                    .line_height(px(22.))
                    .text_color(hex(theme::BODY))
                    .map(|d| {
                        crate::custom_theme::apply::text(
                            d,
                            crate::custom_theme::slot::GAME_DETAILS_DESCRIPTION,
                        )
                    })
                    .children(blocks)
                    .child(
                        canvas(
                            move |b, _, _| measured.set(f32::from(b.size.height)),
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .inset_0(),
                    ),
            )
            .when(overflowing && !expanded, |d| {
                d.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .h(px(60.))
                        .bg(gpui::linear_gradient(
                            180.0,
                            gpui::linear_color_stop(theme::rgba8(18, 18, 18, 0.0), 0.0),
                            gpui::linear_color_stop(hex(theme::BACKGROUND), 1.0),
                        )
                        .color_space(gpui::ColorSpace::Srgb)),
                )
            });
        let toggle = overflowing.then(|| {
            div().flex().justify_center().child(
                div()
                    .id("description-toggle")
                    .px(px(13.))
                    .py(px(7.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(theme::border())
                    .bg(white(0.0))
                    .transitions(|t| {
                        t.bg(millis(200).with_easing(ease))
                            .border_color(millis(200).with_easing(ease))
                    })
                    .cursor_pointer()
                    .text_size(px(theme::BODY_SIZE))
                    .text_color(hex(theme::BODY))
                    // button.game-details__description-toggle
                    .map(|d| {
                        let slot = crate::custom_theme::slot::DESCRIPTION_TOGGLE;
                        crate::custom_theme::apply::boxed(
                            crate::custom_theme::apply::text(
                                crate::custom_theme::apply::surface(d, slot, 4.),
                                slot,
                            ),
                            slot,
                            crate::custom_theme::apply::BoxProps::INNER,
                        )
                    })
                    .hover(|s| {
                        crate::custom_theme::apply::hover(
                            s.bg(white(0.1)).border_color(white(0.1)),
                            crate::custom_theme::slot::DESCRIPTION_TOGGLE,
                        )
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.desc_expanded = !this.desc_expanded;
                        cx.notify();
                    }))
                    .child(if expanded {
                        self.tr("game_details.show_less")
                    } else {
                        self.tr("game_details.show_more")
                    }),
            )
        });
        // the title needs the details' `about_the_game` (not the
        // no_shop_details text)
        let titled = self
            .details
            .as_ref()
            .is_some_and(|d| !d.about_the_game.is_empty());
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .when(titled, |d| {
                d.child(section_title(self.tr("game_details.about_this_game")))
            })
            .child(body)
            .children(toggle)
            .into_any_element()
    }

    fn render_similar(
        &mut self,
        width: f32,
        now: Instant,
        scale_factor: f32,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if !self.loaded {
            return None;
        }
        let per_page = 3usize;
        let slide = (width + 16.0) / per_page as f32;
        let card_w = slide - 16.0;
        let card_h = card_w * 1.5;
        let started = self.skeleton_started;
        let body = match &self.similar {
            None => div()
                .relative()
                .h(px(card_h + 6.0))
                .children((0..3).map(|i| {
                    div()
                        .absolute()
                        .left(px(i as f32 * slide))
                        .top(px(3.))
                        .child(skeleton(Some(card_w), card_h, 4.0, started))
                }))
                .into_any_element(),
            Some(list) if list.is_empty() => div()
                .h(px(width / 2.0))
                .rounded(px(6.))
                .bg(white(0.03))
                .flex()
                .items_center()
                .justify_center()
                .text_color(hex(theme::MUTED))
                .child(self.tr("game_details.no_similar_games"))
                .into_any_element(),
            Some(list) => {
                let list = list.clone();
                let pages = list.len().div_ceil(per_page).max(1);
                let page = self.similar_page.min(pages - 1);
                // the last page sits at the end, with no space after it
                let min_x = -((list.len() as f32 * slide - (width + 16.0)).max(0.0));
                let page_x = move |p: usize| (-(p as f32) * per_page as f32 * slide).max(min_x);
                let can_prev = page > 0;
                let can_next = page + 1 < pages;
                // dragging, the track follows (a quarter of the pull at the ends)
                let track = match self.similar_drag.filter(|d| d.dragging) {
                    Some(d) => {
                        let free = (can_prev || d.dx < 0.0) && (can_next || d.dx > 0.0);
                        page_x(page) + d.dx * if free { 1.0 } else { 0.25 }
                    }
                    None if self.similar_track.running(now) => self.similar_track.value(now),
                    None => page_x(page),
                };
                // the clip reaches 14px further while a card is hovered (held
                // 0.2s after), so the 1.05x card isn't cut
                let margin = if self.similar_hovered.is_some()
                    || self
                        .similar_hover_out
                        .is_some_and(|at| now.duration_since(at).as_millis() < 200)
                {
                    14.0
                } else {
                    0.0
                };
                if self.similar_scale.len() != list.len() {
                    self.similar_scale = (0..list.len())
                        .map(|_| Tween::new(1.0, 200.0, ease))
                        .collect();
                }

                let mut cards = Vec::new();
                for (i, game) in list.iter().enumerate() {
                    let cover = self.similar_cover(game, card_w, card_h, scale_factor);
                    let missing = cover.missing;
                    let route = GameRoute {
                        shop: game.shop.clone(),
                        object_id: game.object_id.clone(),
                        title: game.title.clone(),
                    };
                    let hovered = self.similar_hovered == Some(i);
                    let tween = &mut self.similar_scale[i];
                    let want = if hovered { 1.05 } else { 1.0 };
                    if tween.target() != want {
                        tween.set(want, now);
                    }
                    let s = tween.value(now);
                    let (w, h) = (card_w * s, card_h * s);
                    let x = margin + i as f32 * slide + track - (w - card_w) / 2.0;
                    let y = margin + 3.0 - (h - card_h) / 2.0;
                    cards.push(
                        div()
                            .id(("similar", i))
                            .absolute()
                            .left(px(x))
                            .top(px(y))
                            .w(px(w))
                            .h(px(h))
                            .cursor_pointer()
                            .transitions(|t| t.opacity(millis(200).with_easing(ease)))
                            .active(|st| st.opacity(theme::ACTIVE_OPACITY))
                            .on_hover(cx.listener(move |this, h: &bool, _, cx| {
                                if *h {
                                    this.similar_hovered = Some(i);
                                } else if this.similar_hovered == Some(i) {
                                    this.similar_hovered = None;
                                    this.similar_hover_out = Some(Instant::now());
                                }
                                cx.notify();
                            }))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                // the release that ended a drag
                                if std::mem::take(&mut this.similar_suppress_click) {
                                    return;
                                }
                                cx.emit(NavEvent::game(route.clone()));
                            }))
                            .child(
                                canvas(
                                    |_, _, _| (),
                                    move |bounds, _, window, _| cover.paint(bounds, window),
                                )
                                .absolute()
                                .inset_0(),
                            )
                            .when(missing, |d| d.child(missing_cover())),
                    );
                }
                // the arrows: in with the pointer (slide 16px and fade, 300ms), hidden at
                // the ends
                let hover_area = self.similar_area_hover;
                let mut arrow_t = [0.0f32; 2];
                for (k, show) in [hover_area && can_prev, hover_area && can_next]
                    .into_iter()
                    .enumerate()
                {
                    let want = if show { 1.0 } else { 0.0 };
                    if self.similar_arrows[k].target() != want {
                        self.similar_arrows[k].set(want, now);
                    }
                    arrow_t[k] = self.similar_arrows[k].value(now);
                }
                let arrow_top = margin + (card_h + 6.0 - 40.0) / 2.0;
                let prev = (arrow_t[0] > 0.001).then(|| {
                    round_button("similar-prev", "chevron-left", 40.0, 24.0, arrow_t[0])
                        .absolute()
                        .left(px(margin + 8.0 - 16.0 * (1.0 - arrow_t[0])))
                        .top(px(arrow_top))
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.similar_go(page.saturating_sub(1), page_x(page.saturating_sub(1)));
                            cx.notify();
                        }))
                });
                let last = pages - 1;
                let next_x = page_x((page + 1).min(last));
                let next = (arrow_t[1] > 0.001).then(|| {
                    round_button("similar-next", "chevron-right", 40.0, 24.0, arrow_t[1])
                        .absolute()
                        .left(px(margin + width - 40.0 - 8.0 + 16.0 * (1.0 - arrow_t[1])))
                        .top(px(arrow_top))
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.similar_go((page + 1).min(last), next_x);
                            cx.notify();
                        }))
                });
                let page_xs: Vec<f32> = (0..pages).map(page_x).collect();
                let clip = div()
                    .id("similar-carousel")
                    .absolute()
                    .left(px(-margin))
                    .top(px(-margin))
                    .w(px(width + 2.0 * margin))
                    .h(px(card_h + 6.0 + 2.0 * margin))
                    .rounded(px(6.))
                    .overflow_hidden()
                    .on_hover(cx.listener(|this, h: &bool, _, cx| {
                        this.similar_area_hover = *h;
                        cx.notify();
                    }))
                    // the drag: past 5px it follows; let go past 40px it turns the page
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(|this, ev: &gpui::MouseDownEvent, _, cx| {
                            this.similar_suppress_click = false;
                            this.similar_drag =
                                Some(super::Drag::new(f32::from(ev.position.x), 0.0));
                            cx.notify();
                        }),
                    )
                    .on_mouse_move(cx.listener(|this, ev: &gpui::MouseMoveEvent, _, cx| {
                        if this.similar_drag_move(f32::from(ev.position.x), Instant::now()) {
                            cx.notify();
                        }
                    }))
                    .children(cards)
                    .children(prev)
                    .children(next)
                    .children(self.similar_drag.is_some().then(|| {
                        drag_layer(
                            cx.entity().downgrade(),
                            |page, x, now| page.similar_drag_move(x, now),
                            |page, _| page.similar_drag_end(),
                        )
                    }));
                self.similar_page_xs = page_xs;
                self.similar_track_now = track;
                div()
                    .relative()
                    .h(px(card_h + 6.0))
                    .child(clip)
                    .into_any_element()
            }
        };
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(section_title(self.tr("game_details.similar_games")))
                .child(body),
        )
    }
}

#[allow(dead_code)]
fn _unused() {
    let _ = paint_skeleton;
}

/// While a press is down: the pointer's moves and its release anywhere in
/// the window. `on_move` returns true when it changed what is drawn.
pub(super) fn drag_layer(
    page: gpui::WeakEntity<GamePage>,
    on_move: fn(&mut GamePage, f32, Instant) -> bool,
    on_end: fn(&mut GamePage, Instant),
) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |_, _, window, _| {
            let moved = page.clone();
            window.on_mouse_event(move |ev: &gpui::MouseMoveEvent, phase, _, cx| {
                if phase != gpui::DispatchPhase::Capture {
                    return;
                }
                let _ = moved.update(cx, |page, cx| {
                    let now = Instant::now();
                    if ev.pressed_button != Some(gpui::MouseButton::Left) {
                        // released outside the window
                        on_end(page, now);
                        cx.notify();
                    } else if on_move(page, f32::from(ev.position.x), now) {
                        cx.notify();
                    }
                });
            });
            let released = page.clone();
            window.on_mouse_event(move |ev: &gpui::MouseUpEvent, phase, _, cx| {
                if phase != gpui::DispatchPhase::Capture || ev.button != gpui::MouseButton::Left {
                    return;
                }
                let _ = released.update(cx, |page, cx| {
                    on_end(page, Instant::now());
                    cx.notify();
                });
            });
        },
    )
    .absolute()
    .size_0()
}

/// A similar game card's media, painted: the cover; the classics layout
/// (the contained cover over its blurred copy); or nothing (the placeholder
/// is drawn over it).
pub(super) struct SimilarCover {
    image: Option<super::media::Img>,
    backdrop: Option<super::media::Img>,
    classics: bool,
    pub missing: bool,
}

impl SimilarCover {
    fn paint(&self, bounds: Bounds<gpui::Pixels>, window: &mut Window) {
        let radii = Corners::all(px(4.));
        window.paint_drop_shadows(
            bounds,
            radii,
            0.0,
            &[BoxShadow::new(px(0.), px(8.), black(0.5))
                .blur_radius(px(10.))
                .spread_radius(px(-2.))],
        );
        window.paint_quad(
            PaintQuad::new(bounds)
                .background(hex(theme::BACKGROUND))
                .corner_radii(radii),
        );
        let Some(image) = self.image.clone() else {
            return;
        };
        if !self.classics {
            let rect = cover_rect(bounds, image.aspect());
            let _ = window.paint_image(bounds, rect, radii, 0.0, image.image.still(), 0, false);
            return;
        }
        window.paint_quad(
            PaintQuad::new(bounds)
                .background(hex(theme::DARK_BACKGROUND))
                .corner_radii(radii),
        );
        // blur(16px), scale(1.25), opacity .65: the copy under a veil of the
        // dark background (GPUI CE has no image opacity)
        if let Some(backdrop) = self.backdrop.clone() {
            let grown = Bounds {
                origin: point(
                    bounds.origin.x - bounds.size.width * 0.125,
                    bounds.origin.y - bounds.size.height * 0.125,
                ),
                size: size(bounds.size.width * 1.25, bounds.size.height * 1.25),
            };
            let rect = cover_rect(grown, backdrop.aspect());
            let _ = window.paint_image(bounds, rect, radii, 0.0, backdrop.image.still(), 0, false);
            window.paint_quad(
                PaintQuad::new(bounds)
                    .background(theme::with_alpha(hex(theme::DARK_BACKGROUND), 0.35))
                    .corner_radii(radii),
            );
        }
        // max 80% each way, contained, a 1px border and a soft shadow
        let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        let aspect = image.aspect().max(0.01);
        let fit_w = (w * 0.8).min(h * 0.8 * aspect);
        let fit_h = fit_w / aspect;
        let fit = Bounds {
            origin: point(
                bounds.origin.x + px((w - fit_w) / 2.0),
                bounds.origin.y + px((h - fit_h) / 2.0),
            ),
            size: size(px(fit_w), px(fit_h)),
        };
        window.paint_drop_shadows(
            fit,
            radii,
            0.0,
            &[BoxShadow::new(px(0.), px(5.), black(0.09)).blur_radius(px(5.))],
        );
        let _ = window.paint_image(fit, fit, radii, 0.0, image.image.still(), 0, false);
        window.paint_quad(
            PaintQuad::new(fit)
                .corner_radii(radii)
                .border_widths(gpui::Edges::all(px(1.)))
                .border_color(white(0.12)),
        );
    }
}

/// Every source failed: the placeholder with the image icon.
fn missing_cover() -> impl IntoElement {
    div()
        .absolute()
        .inset_0()
        .rounded(px(4.))
        .overflow_hidden()
        .flex()
        .child(div().flex_1().bg(gpui::linear_gradient(
            90.0,
            gpui::linear_color_stop(white(0.08), 0.0),
            gpui::linear_color_stop(white(0.04), 1.0),
        )))
        .child(div().flex_1().bg(gpui::linear_gradient(
            90.0,
            gpui::linear_color_stop(white(0.04), 0.0),
            gpui::linear_color_stop(white(0.08), 1.0),
        )))
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    svg()
                        .path(icon("image"))
                        .size(px(48.))
                        .text_color(white(0.3)),
                ),
        )
}

impl GamePage {
    /// The first of the card's sources that hasn't failed (a failed one
    /// falls through to the next), with the classics backdrop.
    fn similar_cover(
        &mut self,
        game: &super::data::Similar,
        card_w: f32,
        card_h: f32,
        scale: f32,
    ) -> SimilarCover {
        let classics = game.shop == "launchbox";
        let mut cover = SimilarCover {
            image: None,
            backdrop: None,
            classics,
            missing: true,
        };
        for (j, url) in game.covers.iter().enumerate() {
            let key = format!("similar:{}:{j}", game.object_id);
            let recipe = if classics {
                super::Recipe::MaxWidth((card_w * 0.8 * scale).ceil() as u32)
            } else {
                super::Recipe::Fill(
                    (card_w * 1.05 * scale).ceil() as u32,
                    (card_h * 1.05 * scale).ceil() as u32,
                )
            };
            self.images.request(&key, url, recipe);
            if let Some(image) = self.images.get(&key) {
                cover.image = Some(image.clone());
                cover.missing = false;
                if classics {
                    let bd = format!("similar-bd:{}:{j}", game.object_id);
                    // a quarter size, blurred by 16px / 4
                    self.images.request(
                        &bd,
                        url,
                        super::Recipe::CoverBlur {
                            w: (card_w * 1.25 / 4.0).ceil() as u32,
                            h: (card_h * 1.25 / 4.0).ceil() as u32,
                            sigma: 4.0,
                        },
                    );
                    cover.backdrop = self.images.get(&bd).cloned();
                }
                break;
            }
            if !self.images.settled(&key) {
                // still loading
                cover.missing = false;
                break;
            }
        }
        cover
    }

    fn similar_go(&mut self, page: usize, x: f32) {
        let now = Instant::now();
        self.similar_track.jump(self.similar_track_now);
        self.similar_track.set(x, now);
        self.similar_page = page;
    }

    fn similar_drag_move(&mut self, x: f32, now: Instant) -> bool {
        self.similar_drag
            .as_mut()
            .is_some_and(|drag| drag.moved(x, now))
    }

    /// Let go past 40px: the next or the previous page, from where it is.
    fn similar_drag_end(&mut self) {
        let Some(drag) = self.similar_drag.take() else {
            return;
        };
        self.similar_suppress_click = drag.dragging;
        let pages = self.similar_page_xs.len();
        if !drag.dragging || pages == 0 {
            return;
        }
        let delta = if drag.dx < -40.0 {
            1
        } else if drag.dx > 40.0 {
            -1
        } else {
            0
        };
        let page = (self.similar_page as i32 + delta).clamp(0, pages as i32 - 1) as usize;
        let x = self.similar_page_xs[page];
        self.similar_go(page, x);
    }
}
