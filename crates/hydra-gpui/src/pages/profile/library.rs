//! The Library tab: the platform and sort filters, the pinned games, and
//! the library grid in row chunks (only the cards near the viewport are
//! built). Cards scale on hover (1.05, 200ms), fade in their achievement
//! block and cycle between the unlocked count and the points every 7s.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, BoxShadow, Context, Div, FontWeight, InteractiveElement, IntoElement,
    MotionDurationExt, ParentElement, RenderImage, SharedString, StatefulInteractiveElement,
    Styled, Window, canvas, div, img, linear_color_stop, linear_gradient, prelude::*, px, svg,
};
use hydra_core::profile::{self, Platform, Sort};
use serde_json::Value;

use super::hero::visibility_badge;
use super::{ProfilePage, flag, format_number, game_details_path, num, opt_text, play_time, text};
use crate::app::{self, tr};
use crate::assets::icon;
use crate::components::dropdown::{self, Item};
use crate::components::skeleton::skeleton;
use crate::theme::{self, Tween, black, hex, white};

/// div.user-library-game__playtime's theme slot.
const PLAYTIME: &str = crate::custom_theme::slot::LIBRARY_GAME_PLAYTIME;
const COVER_WIDTH_STEP: u32 = 64;
const COVER_HEIGHT_PER_WIDTH: f32 = 1.5;
const GRID_POSITION_EPSILON: f32 = 0.5;
const KEEP_CLOSED_BYTES: usize = 16 * 1024 * 1024;

thread_local! {
    /// The filter triggers' chevron turns, by trigger id.
    static CHEVRONS: std::cell::RefCell<std::collections::HashMap<&'static str, Tween>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// One card's picture plan: the URL to load (the catalogue copy at the
/// card's width when the API sent one), its ThumbHash, classics framing.
struct Plan {
    url: String,
    catalogue_url: Option<String>,
    custom: bool,
    hash: Option<String>,
    classics: bool,
}

struct CoverAnimation {
    active: bool,
    picture: Option<crate::anim_image::Picture>,
}

type CoverImages = (Arc<RenderImage>, Option<Arc<RenderImage>>);

struct DecodedCover {
    width: u32,
    url: String,
    images: CoverImages,
}

#[derive(Default)]
struct CoverEntry {
    decoded: Option<DecodedCover>,
    loading: bool,
    drawn: u64,
    drawn_at_top: Option<u64>,
}

impl CoverEntry {
    fn bytes(&self) -> usize {
        self.decoded.as_ref().map_or(0, |cover| {
            std::iter::once(&cover.images.0)
                .chain(cover.images.1.as_ref())
                .map(|image| crate::images::decoded_bytes(image))
                .sum()
        })
    }
}

#[derive(Default)]
pub(super) struct Covers {
    images: HashMap<(String, bool), CoverEntry>,
    failed: HashSet<String>,
    retired: Vec<Arc<RenderImage>>,
    animations: HashMap<(String, u32), CoverAnimation>,
    pinned_top: Rc<Cell<Option<f32>>>,
    frame: u64,
    top_frame: Option<u64>,
    /// The ThumbHash placeholders of the cards still waiting for their
    /// cover, by hash (None: the hash didn't decode). Decoded once: a new
    /// image on every draw entered the atlas and left it the next frame, and
    /// an image leaving the atlas redraws every cached view.
    placeholders: HashMap<String, Option<Arc<RenderImage>>>,
}

impl Covers {
    /// A card's placeholder, decoded the first time it is drawn.
    fn placeholder(&mut self, hash: &str) -> Option<Arc<RenderImage>> {
        if let Some(image) = self.placeholders.get(hash) {
            return image.clone();
        }
        let image = crate::images::thumbhash_image(hash);
        self.placeholders.insert(hash.to_owned(), image.clone());
        image
    }

    /// The card shows its cover: the placeholder leaves the atlas.
    fn release_placeholder(&mut self, hash: &str) {
        if let Some(image) = self.placeholders.remove(hash).flatten() {
            self.retired.push(image);
        }
    }

    fn begin_frame(&mut self, at_top: bool) {
        self.frame += 1;
        if at_top {
            self.top_frame = Some(self.frame);
        }
    }

    pub(super) fn trim(&mut self) {
        let top_frame = self.top_frame;
        let first_screens =
            |entry: &CoverEntry| entry.drawn_at_top.is_some() && entry.drawn_at_top == top_frame;
        let mut others: Vec<(u64, usize)> = self
            .images
            .values()
            .filter(|entry| entry.decoded.is_some() && !first_screens(entry))
            .map(|entry| (entry.drawn, entry.bytes()))
            .collect();
        others.sort_unstable_by_key(|(drawn, _)| std::cmp::Reverse(*drawn));
        let mut held = 0;
        let oldest = others
            .iter()
            .take_while(|(_, bytes)| {
                held += bytes;
                held <= KEEP_CLOSED_BYTES
            })
            .last()
            .map(|(drawn, _)| *drawn);
        self.images.retain(|_, entry| {
            entry.decoded.is_none()
                || first_screens(entry)
                || oldest.is_some_and(|oldest| entry.drawn >= oldest)
        });
    }

    pub(super) fn stop_animations(&mut self) {
        self.animations.clear();
    }

    pub(super) fn drop_retired(&mut self, window: &mut Window) {
        for image in self.retired.drain(..) {
            let _ = window.drop_image(image);
        }
    }

    fn has_decoded(&self, url: &str, classics: bool) -> bool {
        self.images
            .get(&(url.to_owned(), classics))
            .is_some_and(|entry| entry.decoded.is_some())
    }

    pub(super) fn retry_failed(&mut self) {
        self.failed.clear();
    }
}

fn resolve_source(url: &str) -> String {
    let trimmed = url.trim();
    if trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("data:")
    {
        return trimmed.to_string();
    }
    if let Some(path) = trimmed.strip_prefix("local:") {
        return format!("local:{}", path.replace('\\', "/"));
    }
    let normalized = trimmed.replace('\\', "/");
    let bytes = normalized.as_bytes();
    if (bytes.len() > 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'/')
        || normalized.starts_with('/')
    {
        return format!("local:{normalized}");
    }
    normalized
}

const STATS_CYCLE_MS: u64 = 7000;
const STATS_UP_MS: u64 = 3500;
const STATS_DOWN_MS: u64 = 6501;

/// user-library-game-stats-cycle: the column is up from 50% to 92.86% of
/// each 7s period, on the wall clock (every card shares the phase).
pub(super) fn stats_up() -> bool {
    let phase = (app::now_ms().rem_euclid(7000)) as f64 / 7000.0;
    (0.5..0.9286).contains(&phase)
}

pub(super) fn next_stats_flip() -> std::time::Duration {
    let at = app::now_ms().rem_euclid(STATS_CYCLE_MS as i64) as u64;
    let flip = [STATS_UP_MS, STATS_DOWN_MS]
        .into_iter()
        .find(|flip| *flip > at)
        .unwrap_or(STATS_CYCLE_MS + STATS_UP_MS);
    std::time::Duration::from_millis(flip - at)
}

/// Marks a game the user added by hand.
fn custom_pill() -> Div {
    div()
        .h(px(24.))
        .px(px(8.))
        .flex_none()
        .flex()
        .items_center()
        .rounded(px(6.))
        .bg(black(0.72))
        .text_size(px(theme::TINY_SIZE))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(hex(theme::MUTED))
        .child(tr("screenshots.custom_game_tag"))
}

fn tracks(width: f32) -> usize {
    (((width + 16.0) / 216.0).floor() as usize).max(1)
}

impl ProfilePage {
    fn cover_plan(&self, game: &Value, card_px: u32) -> Option<Plan> {
        if let Some(custom) = opt_text(game, "customLibraryImageUrl").map(resolve_source)
            && !custom.is_empty()
            && (!self.covers.failed.contains(&custom) || self.covers.has_decoded(&custom, false))
        {
            return Some(Plan {
                url: custom,
                catalogue_url: None,
                custom: true,
                hash: None,
                classics: false,
            });
        }
        let raw = opt_text(game, "coverImageUrl")?.trim();
        let classics = text(game, "shop") == "launchbox";
        if !classics
            && let Some(variants) = game
                .get("images")
                .and_then(|i| i.get(raw))
                .and_then(Value::as_object)
            && let Some(base) = variants.get("base").and_then(Value::as_str)
            && let Some(widths) = variants.get("widths").and_then(Value::as_array)
            && !widths.is_empty()
        {
            let mut widths: Vec<u64> = widths.iter().filter_map(Value::as_u64).collect();
            widths.sort_unstable();
            let original = resolve_source(raw);
            let variant_url = |width: u64| format!("{base}/w{width}.webp");
            let url = match widths.iter().copied().find(|w| *w >= card_px.max(1) as u64) {
                Some(width) => Some(variant_url(width)),
                None if !original.is_empty() && !self.covers.failed.contains(&original) => {
                    Some(original.clone())
                }
                None => widths.last().copied().map(variant_url),
            };
            if let Some(url) = url
                && !self.covers.failed.contains(&url)
            {
                let hash = variants
                    .get("thumbHash")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                return Some(Plan {
                    url,
                    catalogue_url: Some(original),
                    custom: false,
                    hash,
                    classics,
                });
            }
        }
        let url = resolve_source(raw);
        (!url.is_empty()
            && (!self.covers.failed.contains(&url) || self.covers.has_decoded(&url, classics)))
        .then_some(Plan {
            url,
            catalogue_url: None,
            custom: false,
            hash: None,
            classics,
        })
    }

    /// A cover at the card's width; classics also get a blurred backdrop.
    fn cover(
        &mut self,
        plan: &Plan,
        card_px: u32,
        cx: &mut Context<Self>,
    ) -> (Option<Arc<RenderImage>>, Option<Arc<RenderImage>>) {
        let width = card_px.max(1).div_ceil(COVER_WIDTH_STEP) * COVER_WIDTH_STEP;
        let height = (width as f32 * COVER_HEIGHT_PER_WIDTH) as u32;
        let key = (
            plan.catalogue_url.as_ref().unwrap_or(&plan.url).clone(),
            plan.classics,
        );
        let (frame, top_frame) = (self.covers.frame, self.covers.top_frame);
        let entry = self.covers.images.entry(key.clone()).or_default();
        entry.drawn = frame;
        if top_frame == Some(frame) {
            entry.drawn_at_top = top_frame;
        }
        let current = entry
            .decoded
            .as_ref()
            .map(|cover| (Some(cover.images.0.clone()), cover.images.1.clone()))
            .unwrap_or_default();
        if entry.loading
            || self.covers.failed.contains(&plan.url)
            || entry
                .decoded
                .as_ref()
                .is_some_and(|cover| cover.width >= width && cover.url == plan.url)
        {
            return current;
        }
        entry.loading = true;
        let weak = cx.entity().downgrade();
        let generation = self.generation;
        let classics = plan.classics;
        let hash = plan.hash.clone();
        let (tx, rx) = std::sync::mpsc::channel::<image::RgbaImage>();
        let url = plan.url.clone();
        crate::images::load_processed_result(
            url.clone(),
            move |img| {
                if classics {
                    // blur(16px) saturate(1.1), drawn at 1.25x (a small copy
                    // blurred): its middle 80%, so it fits the card and can
                    // round its own corners (the card's clip is square)
                    let small = hydra_anim::resize::resize_to_fill(
                        &img,
                        96,
                        144,
                        image::imageops::FilterType::Triangle,
                    );
                    let blurred = image::imageops::blur(&small.to_rgba8(), 6.0);
                    let _ =
                        tx.send(image::imageops::crop_imm(&blurred, 10, 14, 76, 116).to_image());
                }
                if !classics && img.width() > width && img.height() > height {
                    hydra_anim::resize::resize_to_fill(
                        &img,
                        width,
                        height,
                        image::imageops::FilterType::CatmullRom,
                    )
                    .into_rgba8()
                } else if classics && img.width() > width {
                    hydra_anim::resize::resize(
                        &img,
                        width,
                        u32::MAX,
                        image::imageops::FilterType::CatmullRom,
                    )
                    .into_rgba8()
                } else {
                    img.into_rgba8()
                }
            },
            move |image, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if page.generation != generation {
                        return;
                    }
                    let Some(entry) = page.covers.images.get_mut(&key) else {
                        return;
                    };
                    entry.loading = false;
                    if let Some(image) = image {
                        let backdrop = rx.try_recv().ok().map(crate::images::render_image);
                        if let Some(previous) = entry.decoded.replace(DecodedCover {
                            width,
                            url: url.clone(),
                            images: (image, backdrop),
                        }) {
                            page.covers.retired.push(previous.images.0);
                            page.covers.retired.extend(previous.images.1);
                        }
                    } else {
                        page.covers.failed.insert(url);
                        // the card falls back to a plan with no hash (the
                        // placeholder goes with the variants): the
                        // placeholder leaves the atlas
                        if let Some(hash) = &hash {
                            page.covers.release_placeholder(hash);
                        }
                    }
                    cx.notify();
                });
            },
        );
        current
    }

    fn animated_cover(
        &mut self,
        plan: &Plan,
        card_px: u32,
        cx: &mut Context<Self>,
    ) -> Option<crate::anim_image::Picture> {
        if !plan.custom
            || theme::software_rendering()
            || !crate::images::is_animated_candidate(&plan.url)
        {
            return None;
        }
        let width = card_px.max(1).div_ceil(COVER_WIDTH_STEP) * COVER_WIDTH_STEP;
        let key = (plan.url.clone(), width);
        if let Some(animation) = self.covers.animations.get_mut(&key) {
            animation.active = true;
            return animation.picture.clone();
        }
        self.covers.animations.insert(
            key.clone(),
            CoverAnimation {
                active: true,
                picture: None,
            },
        );
        let height = (width as f32 * COVER_HEIGHT_PER_WIDTH) as u32;
        let weak = cx.entity().downgrade();
        let generation = self.generation;
        crate::images::load_processed_animated(
            plan.url.clone(),
            move |img| crate::anim_image::fill(img.into_rgba8(), width, height),
            move |picture, cx| {
                if !matches!(&picture, crate::anim_image::Picture::Animated(_)) {
                    return;
                }
                let _ = weak.update(cx, |page, cx| {
                    if page.generation == generation
                        && let Some(animation) = page.covers.animations.get_mut(&key)
                    {
                        animation.picture = Some(picture);
                        cx.notify();
                    }
                });
            },
        );
        None
    }

    /// Only the owner of a custom game has a page for it.
    fn can_open(&self, game: &Value) -> bool {
        self.is_me() || text(game, "shop") != "custom"
    }

    /// The achievements page (with the user) for subscribers' games that
    /// have achievements, else the game page.
    fn open_game(&mut self, game: &Value, cx: &mut Context<Self>) {
        if !self.can_open(game) {
            return;
        }
        if !self.subscribed() || num(game, "achievementCount") as i64 == 0 {
            cx.emit(crate::nav::NavEvent::Navigate(game_details_path(game)));
            return;
        }
        cx.emit(crate::nav::NavEvent::Navigate(
            crate::nav::achievements_path(
                &text(game, "shop"),
                &text(game, "objectId"),
                &text(game, "title"),
                Some(&self.user_id),
            ),
        ));
    }

    #[allow(clippy::too_many_arguments)]
    fn game_card(
        &mut self,
        game: &Value,
        key: String,
        left: f32,
        top: f32,
        w: f32,
        h: f32,
        autoplay: bool,
        up: bool,
        now: Instant,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let scale_px = app::scale();
        let card_px = (w * scale_px).round() as u32;
        let plan = self.cover_plan(game, card_px);
        let (cover, backdrop) = match &plan {
            Some(p) => self.cover(p, card_px, cx),
            None => (None, None),
        };
        let mode = match &plan {
            None => 2,
            Some(p) if p.classics => 1,
            _ => 0,
        };
        let achievements = num(game, "achievementCount") as i64;
        let unlocked = num(game, "unlockedAchievementCount") as i64;
        let completed = profile::is_completed(achievements, unlocked);
        let show_achievements = self.subscribed() && achievements > 0;
        let points = num(game, "achievementsPointsEarnedSum");
        let points = (points > 0.0).then(|| profile::achievement_points(points, format_number));
        let seconds = num(game, "playTimeInSeconds");
        let narrow = w <= 140.0;
        let manual = flag(game, "hasManuallyUpdatedPlaytime");
        let concealed = flag(game, "isConcealed");
        let hidden = flag(game, "isHiddenFromOthers");
        let fade = mode != 1 && show_achievements;
        // a theme's div.user-library-game__overlay background replaces the fade
        let themed_overlay = crate::custom_theme::apply::has_background(
            crate::custom_theme::slot::LIBRARY_GAME_OVERLAY,
        );
        // .user-library-game__wrapper: transform scale(1.05) on hover,
        // scale(1.02) while pressed (transition: all ease 0.2s)
        let can_open = self.can_open(game);
        let custom = text(game, "shop") == "custom";
        let hovered = can_open && self.hovered_card.as_deref() == Some(key.as_str());
        let cover_source = ((autoplay || hovered) && cover.is_some())
            .then(|| {
                plan.as_ref()
                    .and_then(|p| self.animated_cover(p, card_px, cx))
            })
            .flatten()
            .map(gpui::ImageSource::from)
            .or_else(|| cover.clone().map(gpui::ImageSource::Render));
        let placeholder = match plan.as_ref().and_then(|p| p.hash.as_deref()) {
            Some(hash) if cover_source.is_none() => self.covers.placeholder(hash),
            Some(hash) => {
                self.covers.release_placeholder(hash);
                None
            }
            None => None,
        };
        let pressed = hovered && self.pressed_card.as_deref() == Some(key.as_str());
        let tween = self
            .card_tweens
            .entry(key.clone())
            .or_insert_with(|| Tween::new(1.0, 200.0, theme::ease));
        tween.set(
            match (hovered, pressed) {
                (_, true) => 1.02,
                (true, false) => 1.05,
                _ => 1.0,
            },
            now,
        );
        let card_scale = tween.value(now);
        // the stats column: 0 = unlocked, 1 = points (500ms ease-in-out)
        let stats_key = format!("stats|{key}");
        let stats = self
            .card_tweens
            .entry(stats_key)
            .or_insert_with(|| Tween::new(0.0, 500.0, theme::ease_in_out));
        stats.set(if up && points.is_some() { 1.0 } else { 0.0 }, now);
        let stats_y = -18.0 * stats.value(now);
        let percent = if achievements > 0 {
            crate::pages::downloads::format_progress(unlocked as f64 / achievements as f64, 1)
        } else {
            "0%".into()
        };
        let fraction = if achievements > 0 {
            (unlocked as f32 / achievements as f32).min(1.0)
        } else {
            0.0
        };
        let game_value = game.clone();
        let hover_key = key.clone();
        let (down_key, up_key) = (key.clone(), key.clone());
        let media: AnyElement = match mode {
            0 => div()
                .absolute()
                .inset_0()
                // the card's overflow clip is square: each image rounds its
                // own corners (border-radius: 4px), the placeholder too
                .when(cover_source.is_none(), |d| {
                    d.children(placeholder.map(|p| crate::components::cover::cover_rounded(p, 4.)))
                })
                .children(cover_source.map(|source| {
                    img(source)
                        .absolute()
                        .inset_0()
                        .size_full()
                        .rounded(px(4.))
                        .object_fit(gpui::ObjectFit::Cover)
                }))
                .into_any_element(),
            1 => {
                let fitted = cover.map(|c| {
                    let size = c.size(0);
                    let (nw, nh) = (
                        size.width.0 as f32 / scale_px,
                        size.height.0 as f32 / scale_px,
                    );
                    let fit = f32::min(1.0, f32::min(w * 0.8 / nw.max(1.0), h * 0.8 / nh.max(1.0)));
                    div()
                        .relative()
                        .w(px(nw * fit))
                        .h(px(nh * fit))
                        .rounded(px(4.))
                        .overflow_hidden()
                        .shadow(vec![
                            BoxShadow::new(px(0.), px(5.), black(0.09)).blur_radius(px(5.)),
                        ])
                        .child(img(c).size_full().rounded(px(4.)))
                        .child(
                            div()
                                .absolute()
                                .inset_0()
                                .rounded(px(4.))
                                .border_1()
                                .border_color(white(0.12)),
                        )
                });
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(4.))
                    .bg(hex(theme::DARK_BACKGROUND))
                    .flex()
                    .items_center()
                    .justify_center()
                    // the backdrop's middle 80% (cover()): the 1.25x zoom,
                    // inside the card's rounded corners
                    .children(backdrop.map(|b| {
                        img(b)
                            .absolute()
                            .inset_0()
                            .size_full()
                            .rounded(px(4.))
                            .object_fit(gpui::ObjectFit::Cover)
                            .opacity(0.65)
                    }))
                    .children(fitted)
                    .into_any_element()
            }
            _ => div()
                .absolute()
                .inset_0()
                .rounded(px(4.))
                .bg(white(0.06))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    svg()
                        .path(icon("image-48"))
                        .size(px(48.))
                        .text_color(white(0.3)),
                )
                .into_any_element(),
        };
        div()
            .id(SharedString::from(format!("profile-card-{key}")))
            .when(can_open, crate::components::focus::keyboard_button)
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(w))
            .h(px(h))
            .map(|d| crate::components::grow::scaled(d, card_scale))
            .rounded(px(4.))
            .overflow_hidden()
            .bg(hex(theme::BACKGROUND))
            // li.user-library-game__wrapper
            .map(|d| {
                crate::custom_theme::apply::surface(d, crate::custom_theme::slot::LIBRARY_GAME, 4.)
            })
            .when(can_open, |d| {
                d.cursor_pointer()
                    .active(|s| s.opacity(theme::ACTIVE_OPACITY))
            })
            .on_hover(cx.listener(move |page, hovered: &bool, _, cx| {
                if *hovered {
                    page.hovered_card = Some(hover_key.clone());
                } else if page.hovered_card.as_deref() == Some(hover_key.as_str()) {
                    page.hovered_card = None;
                    page.pressed_card = None;
                }
                cx.notify();
            }))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |page, _, _, cx| {
                    page.pressed_card = Some(down_key.clone());
                    cx.notify();
                }),
            )
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(move |page, _, _, cx| {
                    if page.pressed_card.as_deref() == Some(up_key.as_str()) {
                        page.pressed_card = None;
                        cx.notify();
                    }
                }),
            )
            // the game context menu (own profile only, with the library entry)
            .when(self.is_me(), |d| {
                let (shop, object_id) = (text(game, "shop"), text(game, "objectId"));
                d.on_mouse_down(
                    gpui::MouseButton::Right,
                    move |ev: &gpui::MouseDownEvent, _, cx| {
                        if let Some(local) = app::find_library_game(&shop, &object_id) {
                            crate::services::game_menu::show(
                                std::rc::Rc::new(local),
                                f32::from(ev.position.x),
                                f32::from(ev.position.y),
                                None,
                                cx,
                            );
                        }
                    },
                )
            })
            .on_click(cx.listener(move |page, _, _, cx| page.open_game(&game_value, cx)))
            .child(media)
            // div.user-library-game__overlay: the theme's background stands
            // in for the native fade (a theme's rule beats --no-fade too)
            .when(fade && !themed_overlay, |d| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .flex_col()
                        .justify_end()
                        .child(div().w_full().h(gpui::relative(0.2)).bg(linear_gradient(
                            0.,
                            linear_color_stop(black(0.42), 0.),
                            linear_color_stop(black(0.0), 1.),
                        ))),
                )
            })
            .children(crate::custom_theme::apply::overlay(
                crate::custom_theme::slot::LIBRARY_GAME_OVERLAY,
                4.,
            ))
            .child(
                div()
                    .absolute()
                    .left(px(8.))
                    .top(px(8.))
                    .h(px(27.))
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .when(custom, |d| d.child(custom_pill()))
                    .when(concealed || hidden, |d| {
                        // the hidden game badge's tooltip
                        let owner = format!("profile-game-hidden-{key}");
                        d.child(crate::components::tooltip::attach(
                            visibility_badge(concealed).id(SharedString::from(owner.clone())),
                            owner,
                            app::tr(if concealed {
                                "library.hidden_game_tooltip"
                            } else {
                                "library.hidden_from_others_tooltip"
                            }),
                            crate::components::tooltip::Place::Top,
                        ))
                    })
                    .child(
                        div()
                            .id(SharedString::from(format!("profile-game-playtime-{key}")))
                            .p(px(5.))
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .rounded(px(4.))
                            .border_1()
                            .border_color(white(0.15))
                            .bg(black(0.4))
                            .shadow(vec![
                                BoxShadow::new(px(0.), px(2.), black(0.2)).blur_radius(px(4.)),
                            ])
                            // div.user-library-game__playtime
                            .map(|d| {
                                crate::custom_theme::apply::boxed(
                                    crate::custom_theme::apply::surface(d, PLAYTIME, 4.),
                                    PLAYTIME,
                                    crate::custom_theme::apply::BoxProps::INNER,
                                )
                            })
                            .child(
                                svg()
                                    .path(icon(if manual { "alert-fill-11" } else { "clock-11" }))
                                    .size(px(11.))
                                    .text_color(if manual {
                                        hex(theme::WARNING)
                                    } else {
                                        crate::custom_theme::apply::icon_color(PLAYTIME)
                                            .unwrap_or(white(0.8))
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(px(theme::SMALL_SIZE))
                                    .text_color(white(0.8))
                                    .map(|d| crate::custom_theme::apply::text(d, PLAYTIME))
                                    .child(play_time(seconds, narrow)),
                            )
                            // the manual playtime's tooltip
                            .map(|d| {
                                if manual {
                                    crate::components::tooltip::attach(
                                        d,
                                        format!("profile-game-playtime-{key}"),
                                        tr("user_profile.manual_playtime_tooltip"),
                                        crate::components::tooltip::Place::Top,
                                    )
                                } else {
                                    d
                                }
                            }),
                    ),
            )
            .when(show_achievements, |d| {
                d.child(
                    div()
                        .absolute()
                        .left(px(8.))
                        .right(px(8.))
                        .bottom(px(8.))
                        .h(px(30.))
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .right_0()
                                .h(px(18.))
                                .overflow_hidden()
                                .child(
                                    div()
                                        .absolute()
                                        .left_0()
                                        .top(px(stats_y))
                                        .flex()
                                        .flex_col()
                                        .child(
                                            div()
                                                .h(px(18.))
                                                .flex()
                                                .items_center()
                                                .gap(px(8.))
                                                .when(!completed, |d| {
                                                    d.child(
                                                        svg()
                                                            .path(icon("trophy-13"))
                                                            .size(px(13.))
                                                            .text_color(hex(theme::MUTED)),
                                                    )
                                                })
                                                .child(
                                                    div()
                                                        .text_size(px(theme::BUTTON_SIZE))
                                                        .text_color(hex(theme::MUTED))
                                                        .child(format!(
                                                            "{unlocked} / {achievements}"
                                                        )),
                                                ),
                                        )
                                        .children(points.clone().map(|p| {
                                            div()
                                                .h(px(18.))
                                                .flex()
                                                .items_center()
                                                .gap(px(8.))
                                                .child(
                                                    svg()
                                                        .path(icon("hydra-source"))
                                                        .size(px(16.))
                                                        .text_color(hex(theme::MUTED)),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(theme::BUTTON_SIZE))
                                                        .text_color(hex(theme::MUTED))
                                                        .child(p),
                                                )
                                        })),
                                )
                                .child(
                                    div()
                                        .absolute()
                                        .right_0()
                                        .top_0()
                                        .h(px(18.))
                                        .flex()
                                        .items_center()
                                        .map(|d| {
                                            if completed {
                                                d.child(
                                                    svg()
                                                        .path(icon("trophy-13"))
                                                        .size(px(13.))
                                                        .text_color(hex(theme::BRAND_TEAL)),
                                                )
                                            } else {
                                                d.child(
                                                    div()
                                                        .text_size(px(theme::BUTTON_SIZE))
                                                        .text_color(hex(theme::MUTED))
                                                        .child(percent),
                                                )
                                            }
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .absolute()
                                .left_0()
                                .right_0()
                                .top(px(26.))
                                .h(px(4.))
                                .rounded(px(4.))
                                .overflow_hidden()
                                .bg(white(0.15))
                                .child(
                                    div()
                                        .h_full()
                                        .w(gpui::relative(fraction))
                                        .rounded(px(4.))
                                        .map(|d| {
                                            if completed {
                                                d.child(crate::gradients::platinum_fill())
                                            } else {
                                                d.bg(hex(theme::MUTED))
                                            }
                                        }),
                                ),
                        ),
                )
            })
            .into_any_element()
    }

    /// A filter dropdown's trigger: brighter on hover and while its menu
    /// is open (0.15s), its chevron turning over while open (0.15s ease).
    pub(super) fn filter_trigger(
        &self,
        id: &'static str,
        placeholder: SharedString,
        glyph: &'static str,
        label: SharedString,
        anchor: super::BoundsCell,
        window: &mut Window,
        cx: &gpui::App,
    ) -> gpui::Stateful<Div> {
        let open = anchor
            .get()
            .is_some_and(|b| dropdown::open_anchor(cx) == Some(b));
        let now = Instant::now();
        let turn = CHEVRONS.with(|c| {
            let mut c = c.borrow_mut();
            let tween = c
                .entry(id)
                .or_insert_with(|| Tween::new(0.0, 150.0, theme::ease));
            tween.set(if open { 1.0 } else { 0.0 }, now);
            if tween.running(now) {
                window.request_animation_frame();
            }
            tween.value(now)
        });
        let motion = gpui::millis(150).with_easing(theme::ease);
        div()
            .id(id)
            .map(crate::components::focus::keyboard_button)
            .relative()
            .h(px(36.))
            .px(px(13.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(8.))
            .border_1()
            .border_color(if open { white(0.2) } else { theme::border() })
            .bg(white(if open { 0.07 } else { 0.04 }))
            .transitions(move |t| t.bg(motion.clone()).border_color(motion.clone()))
            .when(!open, |d| {
                d.hover(|s| s.bg(white(0.07)).border_color(white(0.14)))
            })
            .cursor_pointer()
            .text_size(px(theme::HINT_SIZE))
            .child(div().text_color(white(0.45)).child(placeholder))
            .child(if glyph == "classics" {
                // the classics icon carries its own gradient stroke
                img(icon(glyph))
                    .size(px(14.))
                    .flex_none()
                    .into_any_element()
            } else {
                svg()
                    .path(icon(glyph))
                    .size(px(14.))
                    .flex_none()
                    .text_color(white(0.95))
                    .into_any_element()
            })
            .child(
                div()
                    .max_w(px(220.))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(white(0.95))
                    .child(label),
            )
            .child(
                div().pl(px(2.)).child(
                    svg()
                        .path(icon("chevron-down-14"))
                        .size(px(14.))
                        .text_color(white(0.5))
                        .with_transformation(gpui::Transformation::rotate(gpui::radians(
                            std::f32::consts::PI * turn,
                        ))),
                ),
            )
            .child(
                canvas(move |b, _, _| anchor.set(Some(b)), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
    }

    /// div.profile-content__section-header > h2 + badge
    fn section_header(title: SharedString, count: String) -> Div {
        div()
            .relative()
            .h(px(28.))
            .flex()
            .items_center()
            .gap(px(8.))
            .map(|d| {
                crate::custom_theme::apply::surface(
                    d,
                    crate::custom_theme::slot::PROFILE_SECTION_HEADER,
                    0.,
                )
            })
            .child(
                div()
                    .text_size(px(21.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(hex(theme::BODY))
                    .map(|d| {
                        crate::custom_theme::apply::text(d, crate::custom_theme::slot::CONTENT_H2)
                    })
                    .child(title),
            )
            .when(!count.is_empty(), |d| {
                // __section-badge: 4px 8px around the line, weight 600
                d.child(
                    div()
                        .min_w(px(24.))
                        .px(px(8.))
                        .py(px(4.))
                        .rounded(px(6.))
                        .bg(white(0.1))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(theme::SMALL_SIZE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(white(0.7))
                        .child(count),
                )
            })
    }

    pub(super) fn render_library(
        &mut self,
        width: f32,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let has_any = !self.library.is_empty() || !self.pinned.is_empty();
        // correcting the prefetched sort, not loaded yet, or loading with
        // nothing to show
        let effective = self
            .profile
            .as_ref()
            .map(|p| self.sort.effective(flag(p, "hasActiveSubscription")));
        let correcting = self.profile.is_some()
            && Some(self.sort) == self.prefetched_sort
            && effective != self.prefetched_sort
            && self.loaded_sort != effective;
        let awaiting = correcting || !self.loaded_library || (self.loading_library && !has_any);
        let platform = self.platform;
        let sort = self.effective_sort();
        let subscribed = self.subscribed();
        let (platform_label, platform_glyph) = match platform {
            Platform::Pc => (tr("user_profile.platform_pc"), "device-desktop-14"),
            Platform::Classics => (tr("user_profile.platform_classics"), "classics"),
            Platform::All => (tr("user_profile.platform_all"), "stack-14"),
        };
        let (sort_label, sort_glyph) = match sort {
            Sort::Playtime => (tr("user_profile.playtime"), "clock-14"),
            Sort::AchievementCount => (tr("user_profile.achievements_earned"), "trophy-14"),
            Sort::PlayedRecently => (tr("user_profile.played_recently"), "history-14"),
        };
        let platform_anchor = self.platform_anchor.clone();
        let sort_anchor = self.sort_anchor.clone();
        // .profile-content__library-filters: flex-wrap, so a narrow column
        // takes the sort trigger to the next line instead of clipping it
        let filters = div()
            .pb(px(16.))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(
                self.filter_trigger(
                    "profile-platform",
                    tr("user_profile.platform"),
                    platform_glyph,
                    platform_label,
                    self.platform_anchor.clone(),
                    window,
                    cx,
                )
                .on_click(cx.listener(move |_, _, _, cx| {
                    let Some(anchor) = platform_anchor.get() else {
                        return;
                    };
                    let items = vec![
                        Item::new("all", tr("user_profile.platform_all"), "stack-14")
                            .checked(platform == Platform::All),
                        Item::new("pc", tr("user_profile.platform_pc"), "device-desktop-14")
                            .checked(platform == Platform::Pc),
                        // the classics icon: the gamepad in its gradient
                        Item::new("classics", tr("user_profile.platform_classics"), "classics")
                            .color_icon()
                            .checked(platform == Platform::Classics),
                    ];
                    let weak = cx.entity().downgrade();
                    // the filter dropdown's menu
                    dropdown::show_filter(
                        items,
                        anchor,
                        move |id, _, cx| {
                            let _ = weak.update(cx, |page, cx| {
                                let next = Platform::parse(Some(id));
                                if next != page.platform {
                                    page.platform = next;
                                    app::storage_set("profile-platform", next.as_str());
                                    page.load_stats(cx);
                                    page.load_library(true, cx);
                                }
                            });
                        },
                        cx,
                    );
                })),
            )
            .when(has_any, |d| {
                d.child(
                    self.filter_trigger(
                        "profile-sort",
                        tr("user_profile.sort_by"),
                        sort_glyph,
                        sort_label,
                        self.sort_anchor.clone(),
                        window,
                        cx,
                    )
                    .on_click(cx.listener(move |_, _, _, cx| {
                        let Some(anchor) = sort_anchor.get() else {
                            return;
                        };
                        let mut items = vec![
                            Item::new(
                                "playedRecently",
                                tr("user_profile.played_recently"),
                                "history-14",
                            )
                            .checked(sort == Sort::PlayedRecently),
                            Item::new("playtime", tr("user_profile.playtime"), "clock-14")
                                .checked(sort == Sort::Playtime),
                        ];
                        if subscribed {
                            items.push(
                                Item::new(
                                    "achievementCount",
                                    tr("user_profile.achievements_earned"),
                                    "trophy-14",
                                )
                                .checked(sort == Sort::AchievementCount),
                            );
                        }
                        let weak = cx.entity().downgrade();
                        // the filter dropdown's menu
                        dropdown::show_filter(
                            items,
                            anchor,
                            move |id, _, cx| {
                                let _ = weak.update(cx, |page, cx| {
                                    let next = Sort::parse(Some(id));
                                    if next != page.sort {
                                        page.sort = next;
                                        app::storage_set("profile-sort-by", next.as_str());
                                        page.load_library(true, cx);
                                    }
                                });
                            },
                            cx,
                        );
                    })),
                )
            });
        let cols = tracks(width);
        let card_w = (width - 16.0 * (cols as f32 - 1.0)) / cols as f32;
        let card_h = card_w * COVER_HEIGHT_PER_WIDTH;
        let base = hex(0x444444);
        let mut column = div().flex().flex_col().child(filters);
        if awaiting {
            let rows = 12usize.div_ceil(cols);
            column = column.child(
                div()
                    .relative()
                    .h(px(rows as f32 * (card_h + 16.0) - 16.0))
                    .children((0..12).map(|i| {
                        div()
                            .absolute()
                            .left(px((i % cols) as f32 * (card_w + 16.0)))
                            .top(px((i / cols) as f32 * (card_h + 16.0)))
                            .child(skeleton(Some(card_w), card_h, 4., self.started, base))
                    })),
            );
        } else if !has_any {
            column = column.child(
                div()
                    .py(px(32.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .mb(px(16.))
                            .size(px(60.))
                            .rounded_full()
                            .bg(white(0.06))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                svg()
                                    .path(icon("telescope-24"))
                                    .size(px(24.))
                                    .text_color(hex(theme::MUTED)),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(21.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(theme::BODY))
                            .child(tr("user_profile.no_recent_activity_title")),
                    )
                    .when(self.is_me(), |d| {
                        d.child(
                            div()
                                .text_color(hex(theme::BODY))
                                .child(tr("user_profile.no_recent_activity_description")),
                        )
                    }),
            );
        }
        let up = stats_up();
        let mut animating = false;
        // the viewport, in the grid's coordinates (the cards near it are built)
        let viewport_top = self.scroll.offset(now);
        let viewport_height = self.scroll.viewport_height();
        let viewport_h = viewport_height.max(800.0);
        let viewport_y = self.scroll.viewport_top();
        self.covers.begin_frame(viewport_top <= 0.0);
        let autoplay = self.autoplay_animated && !theme::software_rendering();
        let visible = |section_top: Option<f32>, y: f32| {
            autoplay
                && section_top.is_some_and(|section_top| {
                    let card_top = section_top + y - viewport_top;
                    card_top < viewport_height && card_top + card_h > 0.
                })
        };
        let measure_top = |top: Rc<Cell<Option<f32>>>| {
            canvas(
                move |bounds, window, _| {
                    let measured = f32::from(bounds.origin.y) - viewport_y + viewport_top;
                    let previous = top.replace(Some(measured));
                    if autoplay
                        && previous.is_none_or(|previous| {
                            (previous - measured).abs() > GRID_POSITION_EPSILON
                        })
                    {
                        window.request_animation_frame();
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0()
        };
        for animation in self.covers.animations.values_mut() {
            animation.active = false;
        }
        if !awaiting && !self.pinned.is_empty() {
            let pinned_top = self.covers.pinned_top.get();
            let pinned = self.pinned.clone();
            let rows = pinned.len().div_ceil(cols);
            let mut cards = Vec::new();
            for (i, game) in pinned.iter().enumerate() {
                let (x, y) = (
                    (i % cols) as f32 * (card_w + 16.0),
                    (i / cols) as f32 * (card_h + 16.0),
                );
                let key = format!("pinned-{}", text(game, "objectId"));
                cards.push(self.game_card(
                    game,
                    key,
                    x,
                    y,
                    card_w,
                    card_h,
                    visible(pinned_top, y),
                    up,
                    now,
                    cx,
                ));
            }
            column = column.child(
                div()
                    .pb(px(32.))
                    .flex()
                    .flex_col()
                    .child(Self::section_header(
                        tr("user_profile.pinned"),
                        pinned.len().to_string(),
                    ))
                    .child(div().h(px(16.)))
                    .child(
                        div()
                            .relative()
                            .h(px(rows as f32 * (card_h + 16.0) - 16.0))
                            .children(cards)
                            .child(measure_top(self.covers.pinned_top.clone())),
                    ),
            );
        }
        if !awaiting && !self.library.is_empty() {
            let row_step = card_h + 16.0;
            let library = self.library.clone();
            let rows = library.len().div_ceil(cols);
            let grid_top = self.grid_top.get().unwrap_or(0.0);
            let view_top = viewport_top - grid_top;
            let first_row = ((view_top / row_step).floor() as i64 - 2).max(0) as usize;
            let shown_rows = ((viewport_h / row_step).ceil() as usize) + 5;
            let first = first_row * cols;
            let last = ((first_row + shown_rows) * cols).min(library.len());
            let mut cards = Vec::new();
            for index in first..last {
                let game = &library[index];
                let x = (index % cols) as f32 * (card_w + 16.0);
                let y = (index / cols) as f32 * row_step;
                let key = format!("lib-{}-{index}", text(game, "objectId"));
                cards.push(self.game_card(
                    game,
                    key,
                    x,
                    y,
                    card_w,
                    card_h,
                    visible(self.grid_top.get(), y),
                    up,
                    now,
                    cx,
                ));
            }
            let count = self
                .stats
                .as_ref()
                .and_then(|st| st.get("libraryCount"))
                .and_then(Value::as_f64)
                .map(|games| format_number(games + self.custom_games_count))
                .unwrap_or_default();
            column = column
                .child(Self::section_header(tr("user_profile.library"), count))
                .child(div().h(px(16.)))
                .child(
                    div()
                        .relative()
                        .h(px(rows as f32 * row_step))
                        .children(cards)
                        .child(
                            // the grid's top in the scrolled content (for the visible rows)
                            measure_top(self.grid_top.clone()),
                        ),
                );
        }
        self.covers
            .animations
            .retain(|_, animation| animation.active);
        animating |= self.card_tweens.values().any(|t| t.running(now));
        if animating {
            window.request_animation_frame();
            crate::shell::animating();
        }
        column.into_any_element()
    }
}
