//! pages/shop: the profile frame shop, behind GAMIFICATION and
//! GAMIFICATION_SHOP (`/` once the flags are known and off). The featured
//! frame on your banner and avatar with your level and coins pills, the
//! category tabs with their counts, "Hide the ones you own", the grid of
//! frames, and the item modal (your mini profile wearing the frame, the
//! price ticket, the hints and actions). Interface only: there is no shop
//! API yet, so Buy, Equip and Remove do nothing, and the catalog is the
//! prototype's (`catalog.rs`).

pub mod catalog;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Bounds, Context, Corners, FontWeight, InteractiveElement, IntoElement,
    MotionDurationExt, ParentElement, PathBuilder, PathStyle, Pixels, Render, RenderImage,
    ScrollWheelEvent, SharedString, StatefulInteractiveElement, StrokeOptions, Styled, Task,
    Window, canvas, div, img, millis, point, prelude::*, px, relative, size, svg,
};
use hydra_core::gamification::Progress;
use lyon::tessellation::{LineCap, LineJoin};
use serde_json::Value;

use self::catalog::{Category, FEATURED_ITEM, SHOP_ITEMS, ShopItem, State};
use crate::app::{self, tr};
use crate::assets::icon;
use crate::components::gamification::frame::{self, AuroraFrames, framed_avatar};
use crate::components::gamification::{coin_icon, number, reduced_motion, xp_bar};
use crate::components::modal::{ModalAnim, ModalSpec, modal_frame};
use crate::components::{ButtonTheme, ScrollArea, button};
use crate::nav::NavEvent;
use crate::pages::profile::pills::{Pills, coins_pill, level_pill};
use crate::services::gamification;
use crate::theme::{self, Tween, ease, hex, rgba8, white};

/// $ink, $chrome, $body, $muted (the missions tab's tokens)
const INK: u32 = theme::MUTED;
const CHROME: u32 = theme::DARK_BACKGROUND;
const MUTED: u32 = theme::SUBTLE;
/// $row
const ROW: u32 = 0x161618;
/// $locked
const LOCKED: u32 = 0x2a2a2e;
/// $line-strong
fn line_strong() -> gpui::Rgba {
    white(0.24)
}
/// $overlay
fn overlay() -> gpui::Rgba {
    white(0.08)
}
/// A button's default text size (the cards don't set one)
const BUTTON_TEXT: f32 = theme::BUTTON_SIZE;
/// `page-max-width(720px)`: the featured block stacks
const NARROW_PAGE: f32 = 720.0;
/// The widest grid cell (`minmax(220px, 1fr)` adds a column before 456px).
const DOTS_WIDTH: f32 = 456.0;

fn ts(key: &str) -> SharedString {
    tr(&format!("shop.{key}"))
}

fn ts_with(key: &str, args: &[(&str, hydra_i18n::Arg)]) -> SharedString {
    app::tr_with(&format!("shop.{key}"), args)
}

type BoundsCell = Rc<Cell<Option<Bounds<Pixels>>>>;

pub struct ShopPage {
    category: Category,
    hide_owned: bool,
    /// the switch's knob and track (0.2s ease)
    switch: Tween,
    /// the item in the modal and the modal's open / close
    open: Option<(ShopItem, ModalAnim)>,
    /// the reset already refetched for the "not enough coins" hint
    refetched_reset: Option<String>,
    missions_loading: bool,
    pills: Pills,
    frames: AuroraFrames,
    avatar: Option<(String, Option<Arc<RenderImage>>)>,
    banner: Option<(String, Option<Arc<RenderImage>>)>,
    glows: Option<(Arc<RenderImage>, Arc<RenderImage>)>,
    dots: Option<(f32, Arc<RenderImage>)>,
    featured: BoundsCell,
    grid: BoundsCell,
    scroll: ScrollArea,
    /// the Aurora's next frame (30 a second)
    tick: Option<Task<()>>,
    redirected: bool,
}

impl gpui::EventEmitter<NavEvent> for ShopPage {}

fn pills_of(page: &mut ShopPage) -> &mut Pills {
    &mut page.pills
}

impl ShopPage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        // the progress and the flags arrive later
        if let Some(state) = gamification::entity(cx) {
            cx.observe(&state, |_, _, cx| cx.notify()).detach();
        }
        cx.observe(&app::session(cx), |_, _, cx| cx.notify())
            .detach();
        ShopPage {
            category: Category::All,
            hide_owned: false,
            switch: Tween::new(0.0, 200.0, ease),
            open: None,
            refetched_reset: None,
            missions_loading: false,
            pills: Pills::default(),
            frames: AuroraFrames::default(),
            avatar: None,
            banner: None,
            glows: None,
            dots: None,
            featured: Default::default(),
            grid: Default::default(),
            scroll: ScrollArea::new(),
            tick: None,
            redirected: false,
        }
    }

    /// The route mounts the page afresh (its tab, filter and modal).
    pub fn open(&mut self, cx: &mut Context<Self>) {
        self.category = Category::All;
        self.hide_owned = false;
        self.switch.jump(0.0);
        self.open = None;
        self.redirected = false;
        self.scroll.reset();
        cx.notify();
    }

    /// Leaving the route: the frame's clock stops.
    pub fn close(&mut self) {
        self.tick = None;
        self.open = None;
    }

    fn open_item(&mut self, item: ShopItem, cx: &mut Context<Self>) {
        self.open = Some((item, ModalAnim::opening()));
        cx.notify();
    }

    fn close_modal(&mut self, cx: &mut Context<Self>) {
        if let Some((_, anim)) = self.open.as_mut() {
            anim.close();
        }
        cx.notify();
    }

    /// The picture at `url` once (a new url loads again).
    fn load_images(&mut self, user: &Value, cx: &mut Context<Self>) {
        let text = |k: &str| {
            user.get(k)
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        };
        let avatar_url = text("profileImageUrl");
        if self.avatar.as_ref().map(|(u, _)| u) != avatar_url.as_ref() {
            self.avatar = avatar_url.clone().map(|u| (u, None));
            if let Some(url) = avatar_url {
                let weak = cx.entity().downgrade();
                let key = url.clone();
                crate::images::load_square(url, 132, cx, move |image, cx| {
                    let _ = weak.update(cx, |page, cx| {
                        if let Some((u, slot)) = page.avatar.as_mut()
                            && *u == key
                        {
                            *slot = Some(image);
                            cx.notify();
                        }
                    });
                });
            }
        }
        let banner_url = text("backgroundImageUrl");
        if self.banner.as_ref().map(|(u, _)| u) != banner_url.as_ref() {
            self.banner = banner_url.clone().map(|u| (u, None));
            if let Some(url) = banner_url {
                let weak = cx.entity().downgrade();
                let key = url.clone();
                let width = (1600.0 * app::scale()).ceil() as u32;
                crate::images::load_max_width(url, width, move |image, cx| {
                    let _ = weak.update(cx, |page, cx| {
                        if let Some((u, slot)) = page.banner.as_mut()
                            && *u == key
                        {
                            *slot = Some(image);
                            cx.notify();
                        }
                    });
                });
            }
        }
    }

    /// The item modal's refetch: the hint counts today's unclaimed dailies,
    /// so missing missions, or cached ones from before the daily reset,
    /// load again (once per expired reset).
    fn refetch_missions(&mut self, cx: &mut Context<Self>) {
        if self.missions_loading {
            return;
        }
        let refetch = match gamification::missions() {
            None => true,
            Some(missions) => {
                let expired = daily_expired(&missions.daily.resets_at);
                if expired && self.refetched_reset.as_deref() != Some(&missions.daily.resets_at) {
                    self.refetched_reset = Some(missions.daily.resets_at.clone());
                    true
                } else {
                    false
                }
            }
        };
        if !refetch {
            return;
        }
        self.missions_loading = true;
        let weak = cx.entity().downgrade();
        gamification::refresh_missions(move |_, cx| {
            let _ = weak.update(cx, |page, cx| {
                page.missions_loading = false;
                cx.notify();
            });
        });
    }

    /// The Aurora's clock: the next frame in 1/30s.
    fn schedule_frame(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.tick.is_some() {
            return;
        }
        self.tick = Some(cx.spawn_in(window, async move |page, cx| {
            cx.background_executor()
                .timer(Duration::from_secs_f32(frame::FRAME_MS / 1000.0))
                .await;
            let _ = page.update_in(cx, |page, window, cx| {
                page.tick = None;
                page.show_next_frame(window, cx);
            });
        }));
    }

    fn show_next_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if crate::services::covered::is_covered(window) {
            return;
        }
        if !crate::theme::software_rendering() && !reduced_motion() && self.frames.advance(window) {
            self.schedule_frame(window, cx);
        } else {
            cx.notify();
        }
    }

    fn aurora_probe(&self, size: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let overhang = px((frame::canvas_size(size) - size) / 2.0);
        let page = cx.entity().downgrade();
        let animating = self.frames.animating;
        canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                if animating
                    && !crate::services::covered::is_covered(window)
                    && window
                        .content_mask()
                        .bounds
                        .intersects(&bounds.dilate(overhang))
                {
                    let _ = page.update(cx, |page, cx| page.schedule_frame(window, cx));
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size(px(size))
    }

    fn textures(&mut self, scale: f32) -> (Arc<RenderImage>, Arc<RenderImage>, Arc<RenderImage>) {
        let (featured, modal) = self
            .glows
            .get_or_insert_with(|| {
                (
                    glow_texture([70, 100, 160], 0.45),
                    glow_texture([70, 100, 160], 0.5),
                )
            })
            .clone();
        if self.dots.as_ref().is_none_or(|(s, _)| *s != scale) {
            self.dots = Some((scale, dots_texture(scale)));
        }
        let dots = self.dots.as_ref().map(|(_, d)| d.clone()).expect("dots");
        (featured, modal, dots)
    }
}

/// `resetsAt` has passed.
fn daily_expired(resets_at: &str) -> bool {
    chrono::DateTime::parse_from_rfc3339(resets_at)
        .map(|t| t.timestamp_millis() <= app::now_ms())
        .unwrap_or(false)
}

/// `radial-gradient(ellipse …, rgba(rgb, alpha), transparent 70%)` over
/// the ellipse's box (the img stretches it to the ellipse).
fn glow_texture(rgb: [u8; 3], alpha: f32) -> Arc<RenderImage> {
    let side = 128u32;
    let mut image = image::RgbaImage::new(side, side);
    let half = side as f32 / 2.0;
    for (x, y, p) in image.enumerate_pixels_mut() {
        let d = ((x as f32 + 0.5 - half) / half).hypot((y as f32 + 0.5 - half) / half);
        let a = alpha * (1.0 - d / 0.7).max(0.0);
        p.0 = [rgb[0], rgb[1], rgb[2], (a * 255.0).round() as u8];
    }
    crate::images::render_image(image)
}

/// `radial-gradient(circle, rgba(255,255,255,.04) .6px, transparent 1px)
/// 0 0 / 8px 8px` over the widest card's art, at the window scale.
fn dots_texture(scale: f32) -> Arc<RenderImage> {
    let (w, h) = (
        (DOTS_WIDTH * scale).ceil() as u32,
        (140.0 * scale).ceil() as u32,
    );
    let mut image = image::RgbaImage::new(w.max(1), h.max(1));
    for (x, y, p) in image.enumerate_pixels_mut() {
        let (cx, cy) = (
            (x as f32 + 0.5) / scale % 8.0,
            (y as f32 + 0.5) / scale % 8.0,
        );
        let d = (cx - 4.0).hypot(cy - 4.0);
        let a = if d <= 0.6 {
            0.04
        } else if d < 1.0 {
            0.04 * (1.0 - (d - 0.6) / 0.4)
        } else {
            0.0
        };
        p.0 = [255, 255, 255, (a * 255.0).round() as u8];
    }
    crate::images::render_image(image)
}

/// A horizontal multi-stop gradient as 2-stop bands (`stops` left to
/// right, offsets 0..1 of `bounds`); the outer bands keep the corners.
fn paint_horizontal(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    stops: &[(gpui::Rgba, f32)],
    radius: f32,
) {
    let w = f32::from(bounds.size.width);
    let last = stops.len().saturating_sub(2);
    for (i, pair) in stops.windows(2).enumerate() {
        let ((a, ta), (b, tb)) = (pair[0], pair[1]);
        if tb <= ta || (a.alpha == 0.0 && b.alpha == 0.0) {
            continue;
        }
        let band = Bounds {
            origin: point(bounds.origin.x + px(w * ta), bounds.origin.y),
            size: size(px(w * (tb - ta)), bounds.size.height),
        };
        let left = if i == 0 && ta <= 0.0 { radius } else { 0.0 };
        let right = if i == last && tb >= 1.0 { radius } else { 0.0 };
        window.paint_quad(
            gpui::PaintQuad::new(band)
                .background(
                    gpui::linear_gradient(
                        90.0,
                        gpui::linear_color_stop(a, 0.0),
                        gpui::linear_color_stop(b, 1.0),
                    )
                    .color_space(gpui::ColorSpace::Srgb),
                )
                .corner_radii(Corners {
                    top_left: px(left),
                    bottom_left: px(left),
                    top_right: px(right),
                    bottom_right: px(right),
                }),
        );
    }
}

/// `linear-gradient(90deg, #2a1a0f, #1a1410 45%, #0f1830)`
fn ember_stops() -> Vec<(gpui::Rgba, f32)> {
    vec![
        (hex(0x2a1a0f), 0.0),
        (hex(0x1a1410), 0.45),
        (hex(0x0f1830), 1.0),
    ]
}

/// The check in a circle (`M4 8.4 6.8 11 12 5.2`, 16 viewBox at 12px).
fn owned_check() -> AnyElement {
    canvas(
        |_, _, _| {},
        |bounds, _, window, _| {
            let k = 12.0 / 16.0;
            let at =
                |x: f32, y: f32| point(bounds.origin.x + px(x * k), bounds.origin.y + px(y * k));
            let mut path = PathBuilder::stroke(px(2.0 * k)).with_style(PathStyle::Stroke(
                StrokeOptions::default()
                    .with_line_width(2.0 * k)
                    .with_line_cap(LineCap::Round)
                    .with_line_join(LineJoin::Round),
            ));
            path.move_to(at(4.0, 8.4));
            path.line_to(at(6.8, 11.0));
            path.line_to(at(12.0, 5.2));
            if let Ok(path) = path.build() {
                window.paint_path(path, hex(CHROME));
            }
        },
    )
    .size(px(12.))
    .into_any_element()
}

fn lock_icon() -> AnyElement {
    svg()
        .path(icon("lock-14"))
        .size(px(14.))
        .flex_none()
        .text_color(hex(MUTED))
        .into_any_element()
}

/// `.shop__count`
fn count(n: usize) -> AnyElement {
    div()
        .px(px(4.))
        .py(px(1.))
        .rounded(px(6.))
        .bg(overlay())
        .text_size(px(theme::TINY_SIZE))
        .text_color(hex(INK))
        .child(n.to_string())
        .into_any_element()
}

/// `.shop__price` (bold, ink) or `--muted` (regular, $muted).
fn price(muted: bool) -> gpui::Div {
    div()
        .mt(px(8.))
        .flex()
        .items_center()
        .gap(px(4.))
        .text_size(px(theme::HINT_SIZE))
        .map(|d| {
            if muted {
                d.text_color(hex(MUTED))
            } else {
                d.font_weight(FontWeight::BOLD).text_color(hex(INK))
            }
        })
}

impl ShopPage {
    fn render_price(&self, item: &ShopItem, level: i64, coins: i64) -> AnyElement {
        match catalog::state(item, level, coins) {
            State::Owned if item.is_equipped => price(true)
                .child(ts("equipped_on_profile"))
                .into_any_element(),
            // .shop__price--equip: an outlined 28px chip
            State::Owned => price(false)
                .self_start()
                .h(px(28.))
                .px(px(12.))
                .border_1()
                .border_color(hex(INK))
                .rounded(px(6.))
                .text_size(px(theme::SMALL_SIZE))
                .font_weight(FontWeight::SEMIBOLD)
                .child(ts("equip"))
                .into_any_element(),
            State::Locked => price(true)
                .child(lock_icon())
                .child(ts_with(
                    "level_required",
                    &[("level", item.level_required.unwrap_or(0).into())],
                ))
                .into_any_element(),
            State::Short => price(true)
                .child(coin_icon(16.))
                .child(ts_with(
                    "price_short",
                    &[
                        ("price", number(item.price).into()),
                        ("missing", number(item.price - coins).into()),
                    ],
                ))
                .into_any_element(),
            State::Buy => price(false)
                .child(coin_icon(16.))
                .child(number(item.price))
                .into_any_element(),
        }
    }

    fn render_tag(item: &ShopItem) -> Option<AnyElement> {
        let tag = |text: SharedString| {
            div()
                .absolute()
                .top(px(8.))
                .left(px(8.))
                .px(px(4.))
                .py(px(2.))
                .rounded(px(6.))
                .bg(hex(INK))
                .text_color(hex(CHROME))
                .text_size(px(theme::TINY_SIZE))
                .line_height(px(14.))
                .font_weight(FontWeight::BOLD)
                .child(text)
                .into_any_element()
        };
        if item.is_equipped {
            return Some(tag(ts("tag_equipped")));
        }
        if item.is_owned {
            let check = div()
                .id(SharedString::from(format!("shop-owned-{}", item.id)))
                .absolute()
                .top(px(8.))
                .right(px(8.))
                .size(px(20.))
                .rounded_full()
                .bg(hex(INK))
                .flex()
                .items_center()
                .justify_center()
                .child(owned_check());
            return Some(
                crate::components::title_tip::title(check, ts("in_collection")).into_any_element(),
            );
        }
        item.is_new.then(|| tag(ts("tag_new")))
    }

    fn render_featured(
        &mut self,
        progress: &Progress,
        user: &Value,
        shown_coins: i64,
        narrow: bool,
        glow: Arc<RenderImage>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (level, coins) = (progress.level, progress.coins);
        let banner = self.banner.as_ref().and_then(|(_, i)| i.clone());
        let has_banner = self.banner.is_some();
        let avatar = self.avatar.as_ref().and_then(|(_, i)| i.clone());
        let name = user
            .get("displayName")
            .and_then(Value::as_str)
            .map(crate::app::collapse_spaces)
            .unwrap_or_default();
        let featured = &FEATURED_ITEM;
        let state = catalog::state(featured, level, coins);
        let actions: Vec<AnyElement> = match state {
            State::Owned if featured.is_equipped => vec![
                button("shop-featured-remove", ButtonTheme::Outline)
                    .label(ts("remove"))
                    .build()
                    .into_any_element(),
            ],
            State::Owned => vec![
                button("shop-featured-equip", ButtonTheme::Primary)
                    .label(ts("equip"))
                    .build()
                    .into_any_element(),
            ],
            State::Locked => vec![
                price(true)
                    .mt(px(0.))
                    .child(lock_icon())
                    .child(ts_with(
                        "level_required",
                        &[("level", featured.level_required.unwrap_or(0).into())],
                    ))
                    .into_any_element(),
            ],
            State::Short | State::Buy => {
                let mut out = vec![
                    button("shop-featured-buy", ButtonTheme::Primary)
                        .label(ts("buy_for"))
                        .child(coin_icon(16.))
                        .label(number(featured.price))
                        .on_click(cx.listener(|page, _, _, cx| page.open_item(FEATURED_ITEM, cx)))
                        .into_any_element(),
                ];
                if state == State::Short {
                    let missing = featured.price - coins;
                    out.push(
                        div()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(MUTED))
                            .child(app::tr_count(
                                "shop.missing_coins",
                                missing as f64,
                                &[("amount", number(missing).into())],
                            ))
                            .into_any_element(),
                    );
                }
                out
            }
        };
        let who = div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(12.))
            .child(
                div()
                    .text_size(px(24.))
                    .line_height(px(32.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(hex(INK))
                    .child(name),
            )
            .child(
                // the pills: the level and the coins
                div()
                    .mt(px(8.))
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(level_pill(
                        &self.pills,
                        pills_of,
                        progress.level,
                        progress.xp,
                        progress.xp_to_next_level,
                        None,
                        cx,
                    ))
                    .child(coins_pill(shown_coins, coins, false)),
            );
        let avatar_block = div()
            .relative()
            .flex()
            .items_center()
            .gap(px(24.))
            .px(px(24.))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .child(framed_avatar(132., avatar, false, &mut self.frames, window))
                    .child(self.aurora_probe(132., cx)),
            )
            .child(who);
        let text = div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(12.))
            .map(|d| {
                if narrow {
                    d.mt(px(16.))
                } else {
                    d.ml_auto().w(relative(0.52)).max_w(px(420.)).min_w_0()
                }
            })
            .child(
                // .shop__chip
                div()
                    .self_start()
                    .px(px(8.))
                    .rounded(px(4.))
                    .bg(overlay())
                    .text_size(px(theme::SMALL_SIZE))
                    .line_height(px(18.))
                    .text_color(hex(INK))
                    .child(ts("featured_chip")),
            )
            .child(
                div()
                    .text_size(px(32.))
                    .line_height(px(40.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(hex(INK))
                    .child(featured.name),
            )
            .child(
                div()
                    .text_size(px(theme::BODY_SIZE))
                    .line_height(px(22.))
                    .text_color(hex(theme::BODY))
                    .child(featured.description.unwrap_or_default()),
            )
            .child(
                div()
                    .mt(px(8.))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(12.))
                    .children(actions),
            );
        let cell = self.featured.clone();
        div()
            .relative()
            .flex()
            .map(|d| {
                if narrow {
                    d.flex_col().p(px(24.))
                } else {
                    d.items_center().px(px(40.)).py(px(32.))
                }
            })
            .min_h(px(260.))
            .mb(px(24.))
            .rounded(px(8.))
            .overflow_hidden()
            .child(
                canvas(
                    move |b, _, _| cell.set(Some(b)),
                    move |bounds, _, window, _| {
                        if !has_banner {
                            paint_horizontal(window, bounds, &ember_stops(), 8.0);
                        }
                    },
                )
                .absolute()
                .inset_0(),
            )
            // radial-gradient(ellipse 45% 90% at 30% 30%, …)
            .when(!has_banner, |d| {
                d.child(
                    img(glow)
                        .absolute()
                        .left(relative(-0.15))
                        .top(relative(-0.6))
                        .w(relative(0.9))
                        .h(relative(1.8))
                        .object_fit(gpui::ObjectFit::Fill),
                )
            })
            // __featured-banner: mask-image: linear-gradient(90deg, #000 30%,
            // transparent 80%) (the featured box has no background then)
            .when_some(banner, |d, banner| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .mask(gpui::EdgeMask::new().right(relative(0.2), relative(0.7)))
                        .child(crate::components::cover::cover_rounded(banner, 8.)),
                )
            })
            // ::after
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        if narrow {
                            crate::gradients::paint_vertical(
                                window,
                                bounds,
                                &[
                                    (rgba8(13, 13, 13, 0.0), 0.2),
                                    (rgba8(13, 13, 13, 0.85), 0.6),
                                    (rgba8(13, 13, 13, 0.85), 1.0),
                                ],
                                Corners {
                                    top_left: px(0.),
                                    top_right: px(0.),
                                    bottom_left: px(8.),
                                    bottom_right: px(8.),
                                },
                            );
                        } else {
                            paint_horizontal(
                                window,
                                bounds,
                                &[
                                    (rgba8(13, 13, 13, 0.0), 0.35),
                                    (rgba8(13, 13, 13, 0.45), 0.6),
                                    (rgba8(13, 13, 13, 0.0), 0.9),
                                ],
                                0.0,
                            );
                        }
                    },
                )
                .absolute()
                .inset_0(),
            )
            .child(avatar_block)
            .child(text)
            .into_any_element()
    }

    fn render_bar(&self, now: Instant, cx: &mut Context<Self>) -> AnyElement {
        let hide_owned = self.hide_owned;
        let tabs = Category::ALL.iter().map(|&category| {
            let active = self.category == category;
            div()
                .id(SharedString::from(format!("shop-tab-{}", category.key())))
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(12.))
                .py(px(8.))
                .border_b_2()
                .border_color(if active { hex(INK) } else { white(0.0) })
                .text_size(px(theme::BODY_SIZE))
                .text_color(hex(if active { INK } else { MUTED }))
                .hover(|s| s.text_color(hex(INK)))
                .cursor_pointer()
                .on_click(cx.listener(move |page, _, _, cx| {
                    page.category = category;
                    cx.notify();
                }))
                .child(ts(&format!("tab_{}", category.key())))
                .child(count(catalog::visible(category, hide_owned).count()))
        });
        let owned = SHOP_ITEMS.iter().filter(|i| i.is_owned).count();
        let t = self.switch.value(now);
        let toggle = div()
            .id("shop-hide-owned")
            .relative()
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(theme::SMALL_SIZE))
            .text_color(hex(theme::BODY))
            .cursor_pointer()
            .on_click(cx.listener(|page, _, _, cx| {
                page.hide_owned = !page.hide_owned;
                page.switch
                    .set(if page.hide_owned { 1.0 } else { 0.0 }, Instant::now());
                cx.notify();
            }))
            .child(
                div()
                    .relative()
                    .w(px(30.))
                    .h(px(18.))
                    .flex_none()
                    .rounded_full()
                    .bg(theme::mix(hex(LOCKED), hex(INK), t))
                    .child(
                        div()
                            .absolute()
                            .top(px(2.))
                            .left(px(2. + 12. * t))
                            .size(px(14.))
                            .rounded_full()
                            .bg(theme::mix(hex(MUTED), hex(CHROME), t)),
                    ),
            )
            .child(ts("hide_owned"))
            .child(count(owned));
        div()
            .mt(px(4.))
            .mb(px(20.))
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_x(px(20.))
            .gap_y(px(12.))
            .border_b_1()
            .border_color(theme::border())
            .child(div().flex().gap(px(4.)).children(tabs))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(20.))
                    .pb(px(8.))
                    .child(toggle),
            )
            .into_any_element()
    }

    fn render_grid(
        &mut self,
        level: i64,
        coins: i64,
        dots: Arc<RenderImage>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let items: Vec<&'static ShopItem> =
            catalog::visible(self.category, self.hide_owned).collect();
        if items.is_empty() {
            return div()
                .p(px(40.))
                .border_1()
                .border_dashed()
                .border_color(theme::border())
                .rounded(px(8.))
                .text_color(hex(MUTED))
                .flex()
                .justify_center()
                .child(ts("empty_category"))
                .into_any_element();
        }
        // repeat(auto-fill, minmax(220px, 1fr)), 16px gaps
        let width = self
            .grid
            .get()
            .map_or(crate::shell::container_width() - 57.0, |b| {
                f32::from(b.size.width)
            });
        let columns = (((width + 16.0) / (220.0 + 16.0)).floor() as usize).max(1);
        let cell_w = ((width - 16.0 * (columns - 1) as f32) / columns as f32).floor();
        let cards: Vec<AnyElement> = items
            .into_iter()
            .map(|item| {
                let art = div()
                    .relative()
                    .h(px(140.))
                    .rounded_t(px(3.))
                    .overflow_hidden()
                    .bg(hex(CHROME))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        img(dots.clone())
                            .absolute()
                            .left_0()
                            .top_0()
                            .w(px(DOTS_WIDTH))
                            .h(px(140.)),
                    )
                    .child(
                        div()
                            .relative()
                            .flex_none()
                            .child(framed_avatar(64., None, true, &mut self.frames, window))
                            .child(self.aurora_probe(64., cx)),
                    )
                    .children(Self::render_tag(item));
                let meta = div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .pt(px(12.))
                    .px(px(16.))
                    .pb(px(16.))
                    .child(
                        div()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(MUTED))
                            .child(ts(if item.is_animated {
                                "kind_animated"
                            } else {
                                "kind_simple"
                            })),
                    )
                    .child(
                        div()
                            .text_size(px(BUTTON_TEXT))
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(INK))
                            .child(item.name),
                    )
                    .child(self.render_price(item, level, coins));
                let chosen = item.clone();
                div()
                    .id(SharedString::from(format!("shop-item-{}", item.id)))
                    .w(px(cell_w))
                    .flex()
                    .flex_col()
                    .border_1()
                    .border_color(theme::border())
                    .rounded(px(4.))
                    .bg(hex(theme::BACKGROUND))
                    .cursor_pointer()
                    .transitions(|t| t.border_color(millis(200).with_easing(ease)))
                    .hover(|s| s.border_color(line_strong()))
                    .on_click(cx.listener(move |page, _, _, cx| page.open_item(chosen.clone(), cx)))
                    .child(art)
                    .child(meta)
                    .into_any_element()
            })
            .collect();
        let cell = self.grid.clone();
        div()
            .relative()
            .w_full()
            .flex()
            .flex_wrap()
            .gap(px(16.))
            .child(
                canvas(move |b, _, _| cell.set(Some(b)), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .children(cards)
            .into_any_element()
    }

    fn render_modal(
        &mut self,
        progress: &Progress,
        user: &Value,
        glow: Arc<RenderImage>,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.open.as_ref().is_some_and(|(_, anim)| anim.done(now)) {
            self.open = None;
        }
        let (item, anim) = self.open.clone()?;
        if anim.running(now) {
            window.request_animation_frame();
            crate::shell::animating();
        }
        let (level, coins) = (progress.level, progress.coins);
        let state = catalog::state(&item, level, coins);
        if state == State::Short {
            self.refetch_missions(cx);
        }
        let user_id = user
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let name = user
            .get("displayName")
            .and_then(Value::as_str)
            .map(crate::app::collapse_spaces)
            .unwrap_or_default();
        let banner = self.banner.as_ref().and_then(|(_, i)| i.clone());
        let has_banner = self.banner.is_some();
        let avatar = self.avatar.as_ref().and_then(|(_, i)| i.clone());
        // the hint counts today's unclaimed dailies
        let coins_left_today: i64 = gamification::missions()
            .filter(|m| !daily_expired(&m.daily.resets_at))
            .map(|m| {
                m.daily
                    .missions
                    .iter()
                    .filter(|mission| !mission.is_claimed)
                    .map(|mission| mission.coins)
                    .sum()
            })
            .unwrap_or(0);
        let closer = cx.entity().downgrade();
        let ticket = |short: bool| {
            let row = |label: SharedString, value: i64, total: bool| {
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .py(px(8.))
                    .text_size(px(theme::HINT_SIZE))
                    .child(div().text_color(hex(MUTED)).child(label))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(if total && short { MUTED } else { INK }))
                            .when(total, |d| d.text_size(px(24.)))
                            .child(coin_icon(if total { 20. } else { 16. }))
                            .child(number(value)),
                    )
            };
            div()
                .relative()
                .py(px(8.))
                .px(px(16.))
                .rounded(px(8.))
                .bg(hex(ROW))
                .child(row(ts("price"), item.price, false))
                .child(row(ts("current_balance"), coins, false))
                // the perforation, with a notch at each end
                .child(
                    div()
                        .relative()
                        .my(px(8.))
                        .mx(px(-16.))
                        .h(px(1.))
                        // border-top: 1px dashed (3px dashes)
                        .child(
                            canvas(
                                |_, _, _| {},
                                |bounds, _, window, _| {
                                    let w = f32::from(bounds.size.width);
                                    let mut x = 0.0;
                                    while x < w {
                                        window.paint_quad(
                                            gpui::PaintQuad::new(Bounds::new(
                                                point(bounds.origin.x + px(x), bounds.origin.y),
                                                size(px(3.0f32.min(w - x)), px(1.)),
                                            ))
                                            .background(line_strong()),
                                        );
                                        x += 6.0;
                                    }
                                },
                            )
                            .absolute()
                            .inset_0(),
                        )
                        .child(
                            div()
                                .absolute()
                                .top(px(-7.))
                                .left(px(-7.))
                                .size(px(14.))
                                .rounded_full()
                                .bg(hex(theme::BACKGROUND)),
                        )
                        .child(
                            div()
                                .absolute()
                                .top(px(-7.))
                                .right(px(-7.))
                                .size(px(14.))
                                .rounded_full()
                                .bg(hex(theme::BACKGROUND)),
                        ),
                )
                .child(row(
                    ts(if short { "missing" } else { "balance_after" }),
                    if short {
                        item.price - coins
                    } else {
                        coins - item.price
                    },
                    true,
                ))
        };
        let actions = |children: Vec<AnyElement>| {
            div()
                .flex()
                .flex_wrap()
                .justify_end()
                .gap(px(8.))
                .children(children)
        };
        let close_button = |label: &str| {
            button("shop-modal-close", ButtonTheme::Outline)
                .label(ts(label))
                .on_click({
                    let closer = closer.clone();
                    move |_, _, cx| {
                        let _ = closer.update(cx, |page, cx| page.close_modal(cx));
                    }
                })
                .into_any_element()
        };
        let body: Vec<AnyElement> = match state {
            State::Buy => vec![
                ticket(false).into_any_element(),
                actions(vec![
                    close_button("cancel"),
                    // no shop API yet: buying does nothing
                    button("shop-modal-buy", ButtonTheme::Primary)
                        .label(ts_with(
                            "buy_for_coins",
                            &[("price", number(item.price).into())],
                        ))
                        .build()
                        .into_any_element(),
                ])
                .into_any_element(),
            ],
            State::Short => vec![
                ticket(true).into_any_element(),
                div()
                    .text_size(px(theme::SMALL_SIZE))
                    .text_color(hex(MUTED))
                    .child(ts_with(
                        "short_hint",
                        &[("coins", number(coins_left_today).into())],
                    ))
                    .into_any_element(),
                actions(vec![
                    close_button("close"),
                    button("shop-modal-missions", ButtonTheme::Primary)
                        .label(ts("see_missions"))
                        .on_click(move |_, _, cx| {
                            crate::shell::navigate(format!("/profile/{user_id}?tab=missions"), cx)
                        })
                        .into_any_element(),
                ])
                .into_any_element(),
            ],
            State::Locked => vec![
                div()
                    .py(px(12.))
                    .px(px(16.))
                    .rounded(px(8.))
                    .bg(hex(ROW))
                    .text_size(px(theme::HINT_SIZE))
                    .text_color(hex(theme::BODY))
                    .child(ts_with(
                        "locked_row",
                        &[
                            ("level", item.level_required.unwrap_or(0).into()),
                            ("current", level.into()),
                        ],
                    ))
                    .into_any_element(),
                actions(vec![close_button("close")]).into_any_element(),
            ],
            State::Owned => vec![
                actions(vec![
                    close_button("close"),
                    button("shop-modal-equip", ButtonTheme::Primary)
                        .label(ts(if item.is_equipped {
                            "tag_equipped"
                        } else {
                            "equip"
                        }))
                        .build()
                        .into_any_element(),
                ])
                .into_any_element(),
            ],
        };
        // the mini profile: your banner, your avatar wearing the frame, name
        // and level
        let profile = div()
            .relative()
            .h(px(150.))
            .rounded(px(8.))
            .border_1()
            .border_color(theme::border())
            .overflow_hidden()
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        if !has_banner {
                            paint_horizontal(window, bounds, &ember_stops(), 7.0);
                        }
                    },
                )
                .absolute()
                .inset_0(),
            )
            .when(!has_banner, |d| {
                // radial-gradient(ellipse 45% 90% at 78% 30%, …), then the
                // bottom shade (transparent 40% to black .5)
                d.child(
                    img(glow)
                        .absolute()
                        .left(relative(0.33))
                        .top(relative(-0.6))
                        .w(relative(0.9))
                        .h(relative(1.8))
                        .object_fit(gpui::ObjectFit::Fill),
                )
                .child(
                    canvas(
                        |_, _, _| {},
                        |bounds, _, window, _| {
                            crate::gradients::paint_vertical(
                                window,
                                bounds,
                                &[(rgba8(0, 0, 0, 0.0), 0.4), (rgba8(0, 0, 0, 0.5), 1.0)],
                                Corners::all(px(7.)),
                            );
                        },
                    )
                    .absolute()
                    .inset_0(),
                )
            })
            .when_some(banner, |d, banner| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .child(crate::components::cover::cover_rounded(banner, 7.)),
                )
            })
            // .shop-modal__shade
            .child(
                canvas(
                    |_, _, _| {},
                    |bounds, _, window, _| {
                        paint_horizontal(
                            window,
                            bounds,
                            &[(rgba8(0, 0, 0, 0.4), 0.0), (rgba8(0, 0, 0, 0.0), 0.6)],
                            7.0,
                        );
                        crate::gradients::paint_vertical(
                            window,
                            bounds,
                            &[(rgba8(0, 0, 0, 0.1), 0.0), (rgba8(0, 0, 0, 0.7), 1.0)],
                            Corners::all(px(7.)),
                        );
                    },
                )
                .absolute()
                .inset_0(),
            )
            .child(
                div()
                    .absolute()
                    .bottom(px(18.))
                    .left(px(20.))
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .child(
                        div()
                            .relative()
                            .flex_none()
                            .child(framed_avatar(72., avatar, false, &mut self.frames, window))
                            .child(self.aurora_probe(72., cx)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_start()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_size(px(16.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(INK))
                                    .child(name),
                            )
                            .child(
                                div()
                                    .h(px(26.))
                                    .px(px(12.))
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .rounded_full()
                                    .border_1()
                                    .border_color(theme::border())
                                    .bg(rgba8(13, 13, 13, 0.6))
                                    .text_size(px(theme::SMALL_SIZE))
                                    .text_color(hex(INK))
                                    .child(
                                        div()
                                            .font_weight(FontWeight::BOLD)
                                            .child(ts_with("level", &[("level", level.into())])),
                                    )
                                    .child(
                                        div()
                                            .w(px(56.))
                                            .child(xp_bar(progress.xp, progress.xp_to_next_level)),
                                    ),
                            ),
                    ),
            );
        let content = div()
            .w(px(488.))
            .max_w_full()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(profile)
            .children(body);
        let weak = cx.entity().downgrade();
        let frame = modal_frame(
            "shop-modal",
            ModalSpec {
                title: ts_with(
                    "modal_title",
                    &[
                        (
                            "kind",
                            ts(if item.is_animated {
                                "kind_animated"
                            } else {
                                "kind_simple"
                            })
                            .to_string()
                            .into(),
                        ),
                        ("name", item.name.into()),
                    ],
                ),
                description: Some(ts("frame_hint")),
                large: false,
                no_padding: false,
                count: None,
            },
            &anim,
            now,
            content.into_any_element(),
            move |_, cx| {
                let _ = weak.update(cx, |page, cx| page.close_modal(cx));
            },
        );
        Some(crate::overlay::window_layer(
            window,
            crate::overlay::priority::MODAL,
            frame,
        ))
    }
}

impl Render for ShopPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.frames.begin();
        let now = Instant::now();
        // off: home once the flags are known, nothing before
        if !gamification::shop_enabled() {
            if crate::services::features::loaded() && !self.redirected {
                self.redirected = true;
                cx.defer(|cx| crate::shell::replace_current("/", cx));
            }
            return div().into_any_element();
        }
        let (Some(progress), Some(user)) = (gamification::progress(), app::user_details()) else {
            return div().into_any_element();
        };
        self.load_images(&user, cx);
        let reduced = reduced_motion();
        self.pills.step_halo(now, reduced);
        let (shown_coins, counting) = self.pills.count_coins(progress.coins, now, reduced);
        let narrow = crate::shell::container_width() <= NARROW_PAGE;
        let (featured_glow, modal_glow, dots) = self.textures(window.scale_factor());
        let featured = self.render_featured(
            &progress,
            &user,
            shown_coins,
            narrow,
            featured_glow,
            window,
            cx,
        );
        let bar = self.render_bar(now, cx);
        let grid = self.render_grid(progress.level, progress.coins, dots, window, cx);
        let modal = self.render_modal(&progress, &user, modal_glow, now, window, cx);
        if self.pills.halo_moving() || counting || self.switch.running(now) {
            window.request_animation_frame();
            crate::shell::animating();
        }
        let column = div()
            .w_full()
            .p(px(24.))
            .flex()
            .flex_col()
            .child(featured)
            .child(bar)
            .child(grid);
        let content = self.scroll.render(now, window, column);
        div()
            .id("shop-page")
            .size_full()
            .on_scroll_wheel(cx.listener(|page, ev: &ScrollWheelEvent, _, cx| {
                if page.scroll.wheel(ev) {
                    cx.notify();
                }
            }))
            .child(content)
            .children(modal)
            .into_any_element()
    }
}
