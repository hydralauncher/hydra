//! The Souvenirs tab: the paged souvenirs, the cards (rare/platinum edges,
//! content-warning blur, private eye, likes rolling over in 400ms),
//! grouping by game with folding groups, the sort, the privacy and limit
//! notices and the empty states.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, BoxShadow, Context, Div, FontWeight, InteractiveElement, IntoElement,
    MotionDurationExt, ParentElement, RenderImage, SharedString, StatefulInteractiveElement,
    Styled, Window, div, img, millis, prelude::*, px, svg,
};
use serde_json::Value;

use super::{ProfilePage, opt_text, text};
use crate::app::{self, tr};
use crate::assets::icon;
use crate::components::dropdown::{self, Item};
use crate::components::focus;
use crate::components::skeleton::skeleton;
use crate::nav::NavEvent;
use crate::theme::{self, black, ease, hex, white};
use crate::ui_thread;

/// SteamContentDescriptor.AdultOnlySexualContent
pub(crate) const ADULT_ONLY_SEXUAL_CONTENT: i64 = 3;
const PAGE_SIZE: usize = 24;

#[derive(Default)]
pub(super) struct Souvenirs {
    pub items: Vec<Value>,
    pub total: i64,
    pub has_reached_limit: bool,
    pub hidden_reason: Option<String>,
    pub loading: bool,
    pub request: u64,
    pub sort: &'static str,
    pub grouping: &'static str,
    pub liking: HashSet<String>,
    /// per souvenir: the like count before the last change, and when
    pub like_roll: HashMap<String, (i64, Instant)>,
    pub collapsed: HashSet<String>,
    pub thumbs: HashMap<String, Option<Arc<RenderImage>>>,
    /// ?souvenir= waiting for its page, the pages tried for it, the route
    /// to put back without it, and the souvenir to open on the next frame
    pub requested: Option<String>,
    pub attempted_pages: HashSet<String>,
    pub clear_route: Option<String>,
    pub pending_open: Option<String>,
    pub grouping_anchor: super::BoundsCell,
    pub sort_anchor: super::BoundsCell,
}

/// The souvenir's primary achievement.
pub(crate) fn primary(item: &Value) -> Value {
    let name = text(item, "primaryAchievementName").to_uppercase();
    let list = item
        .get("achievements")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    list.iter()
        .find(|a| text(a, "name").to_uppercase() == name)
        .or_else(|| list.first())
        .cloned()
        .unwrap_or_else(|| {
            serde_json::json!({
                "displayName": text(item, "primaryAchievementName"),
                "unlockTime": item.get("capturedAt").cloned().unwrap_or(Value::Null),
            })
        })
}

pub(super) fn millis_of(value: Option<&Value>) -> i64 {
    match value {
        Some(Value::Number(n)) => n.as_f64().unwrap_or_default() as i64,
        Some(Value::String(s)) => hydra_core::library::parse_iso_millis(s).unwrap_or_default(),
        _ => 0,
    }
}

/// Whether the souvenir shows the content warning.
pub(crate) fn warn(item: &Value) -> bool {
    let disabled = crate::services::prefs::flag(&crate::services::prefs::get(), "disableNsfwAlert");
    !disabled
        && item
            .get("gameContentDescriptorIds")
            .and_then(Value::as_array)
            .is_some_and(|ids| {
                ids.iter()
                    .any(|v| v.as_i64() == Some(ADULT_ONLY_SEXUAL_CONTENT))
            })
}

/// The `enableAchievementSouvenirs` preference; unset, on everywhere but
/// Linux.
fn enabled() -> bool {
    match crate::services::prefs::get()
        .get("enableAchievementSouvenirs")
        .and_then(Value::as_bool)
    {
        Some(value) => value,
        None => !cfg!(target_os = "linux"),
    }
}

/// The like button's rolling count (old out in the first half of 400ms,
/// new in during the second).
fn rolling(count: i64, roll: Option<(i64, Instant)>, now: Instant) -> (Div, bool) {
    let (prev, t) = match roll {
        Some((prev, at)) => (prev, (now.duration_since(at).as_secs_f32() / 0.4).min(1.0)),
        None => (count, 1.0),
    };
    let exit = (t * 2.0).min(1.0);
    let enter = (t * 2.0 - 1.0).max(0.0);
    let el = div()
        .relative()
        .h(px(22.))
        .flex()
        .items_center()
        .overflow_hidden()
        .when(t < 0.5, |d| {
            d.child(
                div()
                    .relative()
                    .top(px(10. * exit))
                    .opacity(1.0 - exit)
                    .child(prev.to_string()),
            )
        })
        .when(t >= 0.5, |d| {
            d.child(
                div()
                    .relative()
                    .top(px(-10. * (1.0 - enter)))
                    .opacity(enter)
                    .child(count.to_string()),
            )
        });
    (el, t < 1.0)
}

impl ProfilePage {
    /// A profile opened: forget the last one and fetch the first page.
    pub(super) fn open_souvenirs(&mut self, cx: &mut Context<Self>) {
        let s = &mut self.souvenirs;
        s.items.clear();
        s.total = 0;
        s.has_reached_limit = false;
        s.hidden_reason = None;
        s.liking.clear();
        s.like_roll.clear();
        s.collapsed.clear();
        s.thumbs.clear();
        s.sort = hydra_core::profile::souvenir_sort(
            app::storage_get("profile-souvenir-sort-by").as_deref(),
        );
        s.grouping = if app::storage_get("profile-souvenir-grouping").as_deref() == Some("game") {
            "game"
        } else {
            "none"
        };
        self.load_souvenirs(0, cx);
    }

    /// The first page again behind the list a kept profile still shows.
    pub(super) fn refresh_souvenirs(&mut self, cx: &mut Context<Self>) {
        self.load_souvenirs(0, cx);
    }

    /// The first page (skip 0) or the next page, deduplicated.
    fn load_souvenirs(&mut self, skip: usize, cx: &mut Context<Self>) {
        let s = &mut self.souvenirs;
        if skip == 0 {
            s.request += 1;
        }
        s.loading = true;
        let (api, user_id, sort, request) = (app::api(), self.user_id.clone(), s.sort, s.request);
        let language = app::i18n()
            .language()
            .split('-')
            .next()
            .unwrap_or("en")
            .to_string();
        let signed_in = app::session(cx).read(cx).signed_in;
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "profile-souvenirs",
            move || {
                hydra_core::profile::fetch_souvenirs(
                    &api,
                    &user_id,
                    PAGE_SIZE,
                    skip,
                    &sort.to_string(),
                    Some(&language),
                    signed_in,
                )
            },
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    let s = &mut page.souvenirs;
                    if s.request != request {
                        return;
                    }
                    s.loading = false;
                    match result {
                        Ok(response) => {
                            let items = response
                                .get("items")
                                .and_then(Value::as_array)
                                .cloned()
                                .unwrap_or_default();
                            if skip == 0 {
                                s.items = items;
                            } else {
                                let existing: HashSet<String> =
                                    s.items.iter().map(|i| text(i, "id")).collect();
                                s.items.extend(
                                    items
                                        .into_iter()
                                        .filter(|i| !existing.contains(&text(i, "id"))),
                                );
                            }
                            s.total = response
                                .get("total")
                                .and_then(Value::as_i64)
                                .unwrap_or(s.total);
                            s.has_reached_limit = response
                                .get("hasReachedLimit")
                                .and_then(Value::as_bool)
                                .unwrap_or(false);
                            s.hidden_reason =
                                opt_text(&response, "hiddenReason").map(str::to_string);
                        }
                        Err(error) => {
                            log::error!(target: "renderer", "souvenirs: {error}");
                            if skip == 0 {
                                s.items.clear();
                                s.total = 0;
                                s.has_reached_limit = false;
                                s.hidden_reason = None;
                            }
                        }
                    }
                    page.open_requested_souvenir(cx);
                    cx.notify();
                });
            },
        );
        cx.notify();
    }

    /// ?souvenir= (souvenir like notifications): open it once a loaded page
    /// has it, paging on while there are more (each page tried once), then
    /// drop the parameter.
    pub(super) fn request_souvenir(
        &mut self,
        target: String,
        clear_route: String,
        cx: &mut Context<Self>,
    ) {
        self.souvenirs.requested = Some(target);
        self.souvenirs.attempted_pages.clear();
        self.souvenirs.clear_route = Some(clear_route);
        self.open_requested_souvenir(cx);
    }

    fn open_requested_souvenir(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.souvenirs.requested.clone() else {
            return;
        };
        if self.user_id.is_empty() {
            return;
        }
        // the souvenir id, or the legacy gameId:achievementName
        let wanted = target.to_lowercase();
        let found = self.souvenirs.items.iter().find_map(|item| {
            let legacy = format!(
                "{}:{}",
                text(item, "gameId"),
                text(item, "primaryAchievementName")
            );
            (text(item, "id").to_lowercase() == wanted || legacy.to_lowercase() == wanted)
                .then(|| text(item, "id"))
        });
        if let Some(id) = found {
            self.souvenirs.requested = None;
            self.souvenirs.pending_open = Some(id);
            self.clear_requested_souvenir(cx);
            cx.notify();
            return;
        }
        if self.souvenirs.loading {
            return;
        }
        let page_key = format!("{wanted}:{}", self.souvenirs.items.len());
        let more = (self.souvenirs.items.len() as i64) < self.souvenirs.total
            && self.souvenirs.attempted_pages.insert(page_key);
        if more {
            self.load_more_souvenirs(cx);
            return;
        }
        self.souvenirs.requested = None;
        self.clear_requested_souvenir(cx);
    }

    /// The route without `souvenir`, replacing the entry.
    fn clear_requested_souvenir(&mut self, cx: &mut Context<Self>) {
        if let Some(route) = self.souvenirs.clear_route.take() {
            crate::shell::replace_current(route, cx);
        }
    }

    pub(super) fn load_more_souvenirs(&mut self, cx: &mut Context<Self>) {
        let s = &self.souvenirs;
        if s.loading || (s.items.len() as i64) >= s.total {
            return;
        }
        let skip = s.items.len();
        self.load_souvenirs(skip, cx);
    }

    /// The like action: optimistic, rolled back on error.
    pub(super) fn like_souvenir(&mut self, id: String, cx: &mut Context<Self>) {
        if !app::session(cx).read(cx).signed_in {
            crate::services::auth::sign_in(cx);
            return;
        }
        let s = &mut self.souvenirs;
        if s.liking.contains(&id) {
            return;
        }
        let Some(item) = s.items.iter_mut().find(|i| text(i, "id") == id) else {
            return;
        };
        let count = item.get("likeCount").and_then(Value::as_i64).unwrap_or(0);
        let liked = item
            .get("likedByMe")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        item["likeCount"] = Value::from((count + if liked { -1 } else { 1 }).max(0));
        item["likedByMe"] = Value::Bool(!liked);
        s.like_roll.insert(id.clone(), (count, Instant::now()));
        s.liking.insert(id.clone());
        cx.notify();
        let owner = self.user_id.clone();
        let weak = cx.entity().downgrade();
        let request_id = id.clone();
        super::souvenir_requests::like(&owner, &request_id, move |result, cx| {
            let _ = weak.update(cx, |page, cx| {
                let s = &mut page.souvenirs;
                s.liking.remove(&id);
                if let Err(error) = &result {
                    log::error!(target: "renderer", "Failed to like souvenir: {error}");
                    if let Some(item) = s.items.iter_mut().find(|i| text(i, "id") == id) {
                        let shown = item.get("likeCount").and_then(Value::as_i64).unwrap_or(0);
                        item["likeCount"] = Value::from(count);
                        item["likedByMe"] = Value::Bool(liked);
                        s.like_roll.insert(id.clone(), (shown, Instant::now()));
                    }
                    crate::components::toast::error(tr("user_profile.souvenir_like_failed"), cx);
                }
                cx.notify();
            });
        });
    }

    /// A thumbnail at the card's width (blurred 18px for the content warning).
    fn souvenir_thumb(
        &mut self,
        url: &str,
        blurred: bool,
        card_px: u32,
        cx: &mut Context<Self>,
    ) -> Option<Arc<RenderImage>> {
        let key = if blurred {
            format!("blur:{url}")
        } else {
            url.to_string()
        };
        if let Some(image) = self.souvenirs.thumbs.get(&key) {
            return image.clone();
        }
        self.souvenirs.thumbs.insert(key.clone(), None);
        let scale = app::scale();
        let weak = cx.entity().downgrade();
        crate::images::load_processed(
            url.to_string(),
            move |img| {
                let width = (card_px as f32 * 1.12).ceil() as u32;
                let img = if img.width() > width {
                    hydra_anim::resize::resize(
                        &img,
                        width,
                        u32::MAX,
                        image::imageops::FilterType::CatmullRom,
                    )
                } else {
                    img
                };
                if blurred {
                    let per_px = card_px as f32 / img.width().max(1) as f32;
                    let sigma = (18.0 * scale / per_px.max(1e-3)).max(0.5);
                    img.blur(sigma).to_rgba8()
                } else {
                    img.to_rgba8()
                }
            },
            move |image, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if let Some(thumb) = page.souvenirs.thumbs.get_mut(&key) {
                        *thumb = Some(image);
                        cx.notify();
                    }
                });
            },
        );
        None
    }

    fn souvenir_card(
        &mut self,
        item: &Value,
        show_game: bool,
        w: f32,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (AnyElement, bool) {
        let id = text(item, "id");
        // liking needs a sign-in
        let can_like = app::session(cx).read(cx).signed_in;
        let achievement = primary(item);
        let others = item
            .get("achievements")
            .and_then(Value::as_array)
            .map(|a| a.len().saturating_sub(1))
            .unwrap_or(0);
        let icon_url = opt_text(&achievement, "achievementIcon").map(str::to_string);
        let game_icon_url = opt_text(item, "gameIconUrl").map(str::to_string);
        let image_url = opt_text(item, "imageUrl").map(str::to_string);
        let blurred = warn(item);
        let card_px = (w * app::scale()).round() as u32;
        let thumb = image_url
            .as_deref()
            .and_then(|u| self.souvenir_thumb(u, blurred, card_px, cx));
        let icon_img = icon_url
            .as_deref()
            .and_then(|u| self.small_image(u, 32.0, cx));
        let game_icon = game_icon_url
            .as_deref()
            .and_then(|u| self.small_image(u, 16.0, cx));
        let variant = if achievement.get("isPlatinum").and_then(Value::as_bool) == Some(true) {
            Some((
                theme::rgba8(12, 241, 202, 0.85),
                theme::rgba8(12, 241, 202, 0.2),
            ))
        } else if achievement.get("isRare").and_then(Value::as_bool) == Some(true) {
            Some((
                theme::rgba8(244, 165, 16, 0.85),
                theme::rgba8(244, 165, 16, 0.2),
            ))
        } else {
            None
        };
        let private = text(item, "visibility") == "PRIVATE";
        let liked = item
            .get("likedByMe")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let likes = item.get("likeCount").and_then(Value::as_i64).unwrap_or(0);
        let liking = self.souvenirs.liking.contains(&id);
        let (count, rolling_now) = rolling(likes, self.souvenirs.like_roll.get(&id).copied(), now);
        let language = app::i18n().language().to_string();
        let time = hydra_i18n::date::format_distance(
            &language,
            millis_of(achievement.get("unlockTime")),
            app::now_ms(),
            true,
        );
        let title = text(&achievement, "displayName");
        let game_title = opt_text(item, "gameTitle")
            .map(str::to_string)
            .unwrap_or_else(|| tr("user_profile.unknown_game").to_string());
        let picture_h = (w - 2.0) * 9.0 / 16.0;
        let group: SharedString = format!("souvenir-{id}").into();
        let like_group: SharedString = format!("souvenir-like-{id}").into();
        // scale 1.05 on hover, 0.95 pressed (a 200ms ease-out)
        let (like_scale, like_grow) = crate::components::grow::grow(
            SharedString::from(format!("souvenir-like-grow-{id}")),
            crate::components::grow::GrowSpec {
                hover: 1.05,
                press: 0.95,
                ms: 200.0,
                easing: theme::ease_out,
            },
            !liking,
            window,
            cx,
        );
        let (like_id, game_item) = (id.clone(), item.clone());
        let fg = white(0.8);
        let el = div()
            .relative()
            .w(px(w))
            .rounded(px(8.))
            .overflow_hidden()
            .bg(hex(theme::BACKGROUND))
            .when_some(variant, |d, (_, glow)| {
                d.shadow(vec![
                    BoxShadow::new(px(0.), px(0.), glow).blur_radius(px(12.)),
                ])
            })
            .p(px(1.))
            .flex()
            .flex_col()
            .child(
                div()
                    .id(SharedString::from(format!("souvenir-pic-{id}")))
                    // __souvenir-image-button: the ring (clipped by the card)
                    .map(focus::keyboard_button)
                    .group(group.clone())
                    .relative()
                    .w_full()
                    .h(px(picture_h))
                    .overflow_hidden()
                    .cursor_pointer()
                    .on_click({
                        let id = id.clone();
                        cx.listener(move |page, _, window, cx| {
                            page.open_souvenir(id.clone(), window, cx);
                        })
                    })
                    .map(|d| {
                        if image_url.is_none() {
                            d.rounded_t(px(7.))
                                .bg(white(0.04))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    svg()
                                        .path(icon("image"))
                                        .size(px(32.))
                                        .text_color(hex(theme::BODY)),
                                )
                        } else {
                            let (bw, bh) = if blurred {
                                (w * 1.12, picture_h * 1.12)
                            } else {
                                (w - 2.0, picture_h)
                            };
                            d.children(thumb.map(|t| {
                                img(t)
                                    .absolute()
                                    .left(px((w - 2.0 - bw) / 2.0))
                                    .top(px((picture_h - bh) / 2.0))
                                    .w(px(bw))
                                    .h(px(bh))
                                    .rounded_t(px(7.))
                                    .object_fit(gpui::ObjectFit::Cover)
                            }))
                            .child(
                                div()
                                    .id("souvenir-shade")
                                    .absolute()
                                    .inset_0()
                                    .rounded_t(px(7.))
                                    .bg(black(if blurred { 0.45 } else { 0.0 }))
                                    .transitions(|t| t.bg(millis(200).with_easing(ease)))
                                    .group_hover(group.clone(), |s| {
                                        s.bg(black(if blurred { 0.58 } else { 0.45 }))
                                    }),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        svg()
                                            .path(icon("search-24"))
                                            .id("souvenir-zoom")
                                            .size(px(24.))
                                            .text_color(theme::with_alpha(hex(theme::MUTED), 0.0))
                                            .transitions(|t| {
                                                t.text_color(millis(200).with_easing(ease))
                                            })
                                            .group_hover(group.clone(), |s| {
                                                s.text_color(hex(theme::MUTED))
                                            }),
                                    ),
                            )
                        }
                    }),
            )
            .child(
                div()
                    .absolute()
                    .top(px(8.))
                    .right(px(8.))
                    .h(px(24.))
                    .flex()
                    .gap(px(4.))
                    .when(private, |d| {
                        // its `title` (private_souvenir)
                        d.child(crate::components::title_tip::title(
                            div()
                                .id(SharedString::from(format!("souvenir-private-{id}")))
                                .size(px(24.))
                                .rounded(px(4.))
                                .border_1()
                                .border_color(white(0.15))
                                .bg(black(0.4))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    svg()
                                        .path(icon("eye-closed"))
                                        .size(px(14.))
                                        .text_color(white(0.8)),
                                ),
                            tr("user_profile.private_souvenir"),
                        ))
                    })
                    .child(
                        div()
                            .id(SharedString::from(format!("souvenir-like-{id}")))
                            // a <button>, disabled while liking
                            .when(!liking, focus::keyboard_button)
                            .group(like_group.clone())
                            .map(|d| crate::components::grow::scaled(d, like_scale))
                            .h(px(24.))
                            .px(px(9.))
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
                            .transitions(|t| t.bg(millis(200).with_easing(ease)))
                            .when(!liking, |d| {
                                d.hover(|s| s.bg(black(0.6)).text_color(hex(theme::MUTED)))
                                    .cursor_pointer()
                            })
                            .text_size(px(theme::BUTTON_SIZE))
                            .text_color(fg)
                            // the picture under it opens the souvenir: a like
                            // only likes
                            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                                cx.stop_propagation()
                            })
                            .on_click(cx.listener(move |page, _, _, cx| {
                                cx.stop_propagation();
                                page.like_souvenir(like_id.clone(), cx)
                            }))
                            // after the press that stops propagation (bubble runs newest first)
                            .map(|d| crate::components::grow::track(d, &like_grow))
                            .map(|d| {
                                if can_like {
                                    d
                                } else {
                                    crate::components::tooltip::attach(
                                        d,
                                        format!("souvenir-like-{id}"),
                                        tr("user_profile.sign_in_to_like_souvenir"),
                                        crate::components::tooltip::Place::Top,
                                    )
                                }
                            })
                            .child(
                                svg()
                                    .path(icon(if liked { "heart-fill" } else { "heart" }))
                                    .size(px(14.))
                                    .text_color(fg)
                                    .when(!liking, |s| {
                                        s.group_hover(like_group.clone(), |st| {
                                            st.text_color(hex(theme::MUTED))
                                        })
                                    }),
                            )
                            .child(count),
                    ),
            )
            .child(
                div()
                    .p(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .size(px(32.))
                            .flex_none()
                            .rounded(px(4.))
                            .overflow_hidden()
                            .bg(theme::border())
                            .flex()
                            .items_center()
                            .justify_center()
                            .map(|d| match icon_img {
                                Some(i) => d.child(crate::components::cover::cover_rounded(i, 4.0)),
                                None if icon_url.is_some() => d,
                                None => d.child(
                                    svg()
                                        .path(icon("trophy"))
                                        .size(px(16.))
                                        .text_color(hex(theme::BODY)),
                                ),
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .h(px(19.))
                                    .flex()
                                    .items_start()
                                    .child(
                                        div()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(hex(theme::BODY))
                                            .child(title),
                                    )
                                    .when(others > 0, |d| {
                                        d.child(
                                            div()
                                                .text_size(px(theme::SMALL_SIZE))
                                                .text_color(hex(theme::BODY))
                                                .child(format!("+{others}")),
                                        )
                                    }),
                            )
                            .map(|d| {
                                if show_game {
                                    let path = format!(
                                        "/game/{}/{}?title={}",
                                        text(&game_item, "shop"),
                                        text(&game_item, "objectId"),
                                        crate::nav::encode(&game_title)
                                    );
                                    d.child(
                                        div()
                                            .h(px(18.))
                                            .flex()
                                            .items_center()
                                            .gap(px(4.))
                                            .child(
                                                div()
                                                    .size(px(16.))
                                                    .flex_none()
                                                    .rounded(px(4.))
                                                    .overflow_hidden()
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .map(|d| match (&game_icon_url, game_icon) {
                                                        (Some(_), Some(i)) => d.child(
                                                            crate::components::cover::cover_rounded(
                                                                i, 4.0,
                                                            ),
                                                        ),
                                                        (Some(_), None) => d,
                                                        (None, _) => d.child(
                                                            svg()
                                                                .path(icon("image"))
                                                                .size(px(12.))
                                                                .text_color(hex(theme::BODY)),
                                                        ),
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .id(SharedString::from(format!(
                                                        "souvenir-game-{id}"
                                                    )))
                                                    // a link
                                                    .map(focus::keyboard_link)
                                                    .min_w_0()
                                                    .overflow_hidden()
                                                    .whitespace_nowrap()
                                                    .text_ellipsis()
                                                    .text_size(px(11.67))
                                                    .text_color(hex(theme::BODY))
                                                    .cursor_pointer()
                                                    .hover(|s| s.underline())
                                                    .on_click(cx.listener(move |_, _, _, cx| {
                                                        cx.emit(NavEvent::Navigate(path.clone()))
                                                    }))
                                                    .child(game_title.clone()),
                                            ),
                                    )
                                } else {
                                    d.child(
                                        div()
                                            .h(px(18.))
                                            .flex()
                                            .items_center()
                                            .text_size(px(11.67))
                                            .text_color(hex(theme::BODY))
                                            .child(time),
                                    )
                                }
                            }),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(variant.map(|(edge, _)| edge).unwrap_or_else(theme::border)),
            )
            .into_any_element();
        (el, rolling_now)
    }

    fn notice(
        id: &'static str,
        glyph: &'static str,
        title: SharedString,
        body: SharedString,
        dismiss: Option<gpui::Stateful<Div>>,
    ) -> Div {
        let _ = id;
        div()
            .px(px(17.))
            .py(px(13.))
            .flex()
            .items_center()
            .gap(px(12.))
            .rounded(px(8.))
            .border_1()
            .border_color(theme::border())
            .bg(white(0.04))
            .child(
                div()
                    .size(px(36.))
                    .flex_none()
                    .rounded_full()
                    .bg(white(0.06))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        svg()
                            .path(icon(glyph))
                            .size(px(18.))
                            .text_color(hex(theme::MUTED)),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(theme::MUTED))
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::BODY))
                            .child(body),
                    ),
            )
            .children(dismiss)
    }

    pub(super) fn empty_copy(
        glyph: Option<&'static str>,
        title: SharedString,
        body: Option<SharedString>,
        action: Option<gpui::Stateful<Div>>,
    ) -> Div {
        div()
            .pt(px(36.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.))
            .children(glyph.map(|g| {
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
                            .path(icon(g))
                            .size(px(24.))
                            .text_color(hex(theme::MUTED)),
                    )
            }))
            .child(
                div()
                    .text_size(px(21.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(hex(theme::BODY))
                    .text_center()
                    .child(title),
            )
            .children(body.map(|b| div().text_color(hex(theme::BODY)).text_center().child(b)))
            .children(action.map(|a| div().pt(px(8.)).child(a)))
    }

    pub(super) fn render_souvenirs(
        &mut self,
        width: f32,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let since = now.duration_since(self.tab_shown_at).as_secs_f32();
        let tab_t = theme::ease((since / 0.2).min(1.0));
        let mut animating = since < 0.2;
        let Some(profile) = self.profile.clone() else {
            return div().into_any_element();
        };
        // the upload worker's news: a synced souvenir reloads the list,
        // missing screenshots toast
        if crate::souvenir_sync::take_news(self.is_me(), cx) {
            self.load_souvenirs(0, cx);
        }
        let me = self.is_me();
        let subscribed = self.subscribed();
        let s = &self.souvenirs;
        let empty = if !s.items.is_empty() {
            ""
        } else if s.loading {
            "loading"
        } else if !me && s.hidden_reason.is_some() {
            "locked"
        } else if !me {
            "other"
        } else if !subscribed {
            "cloud"
        } else if enabled() {
            "none"
        } else {
            "disabled"
        };
        // the visibility notice: own profile with Hydra Cloud, not PUBLIC, not acknowledged
        let privacy = if me {
            let visibility = text(&profile, "souvenirsVisibility");
            let key = format!("souvenir-visibility-acknowledged:{}", text(&profile, "id"));
            if visibility == "PUBLIC" {
                if app::storage_get(&key).as_deref() != Some("PUBLIC") {
                    app::storage_set(&key, "PUBLIC");
                }
                None
            } else if !subscribed || app::storage_get(&key).as_deref() == Some(visibility.as_str())
            {
                None
            } else {
                Some((visibility, key))
            }
        } else {
            None
        };
        let limit = me && s.has_reached_limit;
        let tracks = (((width + 12.0) / 232.0).floor() as usize).max(1);
        let card_w = (width - 12.0 * (tracks as f32 - 1.0)) / tracks as f32;
        let mut column = div()
            .relative()
            .left(px(-10. * (1.0 - tab_t)))
            .when(tab_t < 1.0, |d| d.opacity(tab_t))
            .flex()
            .flex_col();
        if let Some((visibility, key)) = privacy {
            let private = visibility == "PRIVATE";
            let dismiss = div()
                .id("souvenirs-privacy-dismiss")
                // :focus-visible { outline: 2px solid $muted; offset: 2px }
                .map(|d| focus::keyboard_button_muted(d, 2.))
                .size(px(28.))
                .flex_none()
                .rounded(px(6.))
                .flex()
                .items_center()
                .justify_center()
                .transitions(|t| t.bg(millis(200).with_easing(ease)))
                .hover(|s| s.bg(white(0.08)))
                .cursor_pointer()
                .on_click(cx.listener(move |_, _, _, cx| {
                    app::storage_set(&key, &visibility);
                    cx.notify();
                }))
                .child(
                    svg()
                        .path(icon("x-16"))
                        .size(px(16.))
                        .text_color(hex(theme::BODY)),
                );
            // its `title` (dismiss_souvenirs_visibility_notice)
            let dismiss = crate::components::title_tip::title(
                dismiss,
                tr("user_profile.dismiss_souvenirs_visibility_notice"),
            );
            column = column.child(div().pb(px(16.)).child(Self::notice(
                "privacy",
                if private { "lock-16" } else { "people" },
                tr(if private {
                    "user_profile.souvenirs_visibility_private_title"
                } else {
                    "user_profile.souvenirs_visibility_friends_title"
                }),
                tr(if private {
                    "user_profile.souvenirs_visibility_private_description"
                } else {
                    "user_profile.souvenirs_visibility_friends_description"
                }),
                Some(dismiss),
            )));
        }
        if limit {
            column = column.child(div().pb(px(16.)).child(Self::notice(
                "limit",
                "alert-16",
                tr("user_profile.souvenir_limit_reached_title"),
                tr("user_profile.souvenir_limit_reached_description"),
                None,
            )));
        }
        // the upload queue's banner (own profile with Hydra Cloud, issues pending)
        let subscribed = self
            .profile
            .as_ref()
            .and_then(|p| p.get("hasActiveSubscription"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if let Some(banner) = crate::souvenir_sync::banner(self.is_me(), subscribed, window) {
            column = column.child(div().pb(px(16.)).child(banner));
        }
        let outline_button = |id: &'static str, glyph: &'static str, label: SharedString| {
            div()
                .id(id)
                .map(focus::keyboard_button)
                .h(px(40.))
                .px(px(17.))
                .flex()
                .items_center()
                .gap(px(8.))
                .rounded(px(8.))
                .border_1()
                .border_color(theme::border())
                .hover(|s| s.bg(white(0.1)))
                .cursor_pointer()
                .text_size(px(theme::BUTTON_SIZE))
                .text_color(hex(theme::MUTED))
                .when(!glyph.is_empty(), |d| {
                    d.child(
                        svg()
                            .path(icon(glyph))
                            .size(px(18.))
                            .text_color(hex(theme::MUTED)),
                    )
                })
                .child(label)
        };
        match empty {
            "loading" => {
                let base = hex(0x444444);
                let card_h = (card_w - 2.0) * 9.0 / 16.0 + 54.0 + 2.0;
                column = column.child(div().flex().flex_wrap().gap(px(12.)).children((0..8).map(
                    |_| {
                        div()
                            .w(px(card_w.floor()))
                            .h(px(card_h))
                            .rounded(px(8.))
                            .border_1()
                            .border_color(theme::border())
                            .bg(hex(theme::BACKGROUND))
                            .overflow_hidden()
                            .flex()
                            .flex_col()
                            .child(skeleton(
                                None,
                                (card_w - 2.0) * 9.0 / 16.0,
                                0.,
                                self.started,
                                base,
                            ))
                            .child(
                                div()
                                    .p(px(12.))
                                    .flex()
                                    .gap(px(8.))
                                    .child(skeleton(Some(28.), 28., 14., self.started, base))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(4.))
                                            .child(skeleton(
                                                Some((card_w - 62.0) * 0.7),
                                                14.,
                                                4.,
                                                self.started,
                                                base,
                                            ))
                                            .child(skeleton(
                                                Some((card_w - 62.0) * 0.45),
                                                12.,
                                                4.,
                                                self.started,
                                                base,
                                            )),
                                    ),
                            )
                    },
                )));
            }
            "locked" => {
                column = column.child(Self::empty_copy(
                    Some("lock-24"),
                    tr("user_profile.locked_souvenirs"),
                    None,
                    None,
                ))
            }
            "other" => {
                column = column.child(Self::empty_copy(
                    None,
                    tr("user_profile.no_user_souvenirs"),
                    Some(tr("user_profile.no_user_souvenirs_description")),
                    None,
                ))
            }
            "cloud" => {
                column = column.child(Self::empty_copy(
                    Some("lock-24"),
                    tr("user_profile.souvenirs_cloud_title"),
                    Some(tr("user_profile.souvenirs_cloud_description")),
                    Some(
                        outline_button(
                            "souvenirs-cloud",
                            "hydra-source",
                            tr("hydra_cloud.learn_more"),
                        )
                        .on_click(|_, _, _| {
                            crate::hydra_cloud::show("achievements");
                        }),
                    ),
                ))
            }
            "none" => {
                column = column.child(Self::empty_copy(
                    None,
                    tr("user_profile.no_souvenirs"),
                    Some(tr("user_profile.no_souvenirs_description")),
                    None,
                ))
            }
            "disabled" => {
                column = column.child(Self::empty_copy(
                    None,
                    tr("user_profile.souvenirs_disabled_title"),
                    Some(tr("user_profile.souvenirs_disabled_description")),
                    Some(
                        outline_button(
                            "souvenirs-settings",
                            "",
                            tr("user_profile.open_souvenir_settings"),
                        )
                        .on_click(cx.listener(|_, _, _, cx| {
                            cx.emit(NavEvent::Navigate(
                                "/settings?tab=content_gameplay#achievement-souvenirs".into(),
                            ))
                        })),
                    ),
                ))
            }
            _ => {
                let grouping = self.souvenirs.grouping;
                let sort = self.souvenirs.sort;
                let (g_anchor, s_anchor) = (
                    self.souvenirs.grouping_anchor.clone(),
                    self.souvenirs.sort_anchor.clone(),
                );
                let filters = div()
                    .pb(px(16.))
                    .flex()
                    .gap(px(8.))
                    .child(
                        self.filter_trigger(
                            "souvenir-grouping",
                            tr("user_profile.group_by"),
                            if grouping == "game" {
                                "stack-14"
                            } else {
                                "search"
                            },
                            if grouping == "game" {
                                tr("user_profile.group_by_game")
                            } else {
                                tr("user_profile.no_grouping")
                            },
                            self.souvenirs.grouping_anchor.clone(),
                            window,
                            cx,
                        )
                        .on_click(cx.listener(move |_, _, _, cx| {
                            let Some(anchor) = g_anchor.get() else { return };
                            let items = vec![
                                Item::new("none", tr("user_profile.no_grouping"), "search")
                                    .checked(grouping == "none"),
                                Item::new("game", tr("user_profile.group_by_game"), "stack-14")
                                    .checked(grouping == "game"),
                            ];
                            let weak = cx.entity().downgrade();
                            dropdown::show_filter(
                                items,
                                anchor,
                                move |id, _, cx| {
                                    let _ = weak.update(cx, |page, cx| {
                                        let grouping = if id == "game" { "game" } else { "none" };
                                        app::storage_set("profile-souvenir-grouping", grouping);
                                        page.souvenirs.grouping = grouping;
                                        cx.notify();
                                    });
                                },
                                cx,
                            );
                        })),
                    )
                    .child(
                        self.filter_trigger(
                            "souvenir-sort",
                            tr("user_profile.sort_by"),
                            if sort == "rare" {
                                "trophy-14"
                            } else {
                                "history-14"
                            },
                            match sort {
                                "oldest" => tr("user_profile.oldest_first"),
                                "rare" => tr("user_profile.rarest_first"),
                                _ => tr("user_profile.most_recent"),
                            },
                            self.souvenirs.sort_anchor.clone(),
                            window,
                            cx,
                        )
                        .on_click(cx.listener(move |_, _, _, cx| {
                            let Some(anchor) = s_anchor.get() else { return };
                            let items = vec![
                                Item::new("recent", tr("user_profile.most_recent"), "history-14")
                                    .checked(sort == "recent"),
                                Item::new("oldest", tr("user_profile.oldest_first"), "history-14")
                                    .checked(sort == "oldest"),
                                Item::new("rare", tr("user_profile.rarest_first"), "trophy-14")
                                    .checked(sort == "rare"),
                            ];
                            let weak = cx.entity().downgrade();
                            dropdown::show_filter(
                                items,
                                anchor,
                                move |id, _, cx| {
                                    let _ = weak.update(cx, |page, cx| {
                                        let sort = hydra_core::profile::souvenir_sort(Some(id));
                                        app::storage_set("profile-souvenir-sort-by", sort);
                                        page.souvenirs.sort = sort;
                                        page.load_souvenirs(0, cx);
                                    });
                                },
                                cx,
                            );
                        })),
                    );
                column = column.child(filters);
                let items = self.souvenirs.items.clone();
                let grid =
                    |cards: Vec<AnyElement>| div().flex().flex_wrap().gap(px(12.)).children(cards);
                if grouping == "game" {
                    // grouped by gameId, in first-seen order
                    let mut order: Vec<String> = Vec::new();
                    let mut by_game: HashMap<String, Vec<Value>> = HashMap::new();
                    for item in &items {
                        let game = text(item, "gameId");
                        if !by_game.contains_key(&game) {
                            order.push(game.clone());
                        }
                        by_game.entry(game).or_default().push(item.clone());
                    }
                    for game in order {
                        let group_items = &by_game[&game];
                        let head = &group_items[0];
                        let expanded = !self.souvenirs.collapsed.contains(&game);
                        let icon_url = opt_text(head, "gameIconUrl").map(str::to_string);
                        let group_icon = icon_url
                            .as_deref()
                            .and_then(|u| self.small_image(u, 24.0, cx));
                        let mut cards = Vec::new();
                        if expanded {
                            for item in group_items {
                                let (card, rolling) = self.souvenir_card(
                                    item,
                                    false,
                                    card_w.floor(),
                                    now,
                                    window,
                                    cx,
                                );
                                animating |= rolling;
                                cards.push(card);
                            }
                        }
                        let toggle_game = game.clone();
                        column = column.child(
                            div()
                                .pb(px(24.))
                                .flex()
                                .flex_col()
                                .gap(px(16.))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.))
                                        .child(
                                            div()
                                                .id(SharedString::from(format!(
                                                    "souvenir-group-{game}"
                                                )))
                                                // __souvenirs-group-toggle (the ring)
                                                .map(focus::keyboard_button)
                                                .flex()
                                                .items_center()
                                                .gap(px(8.))
                                                .cursor_pointer()
                                                .on_click(cx.listener(move |page, _, _, cx| {
                                                    if !page
                                                        .souvenirs
                                                        .collapsed
                                                        .remove(&toggle_game)
                                                    {
                                                        page.souvenirs
                                                            .collapsed
                                                            .insert(toggle_game.clone());
                                                    }
                                                    cx.notify();
                                                }))
                                                .child(
                                                    svg()
                                                        .path(icon(if expanded {
                                                            "chevron-down"
                                                        } else {
                                                            "chevron-right"
                                                        }))
                                                        .size(px(16.))
                                                        .text_color(hex(theme::MUTED)),
                                                )
                                                .child(
                                                    div()
                                                        .size(px(24.))
                                                        .flex_none()
                                                        .rounded(px(4.))
                                                        .overflow_hidden()
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .map(|d| match (&icon_url, group_icon) {
                                                            (Some(_), Some(i)) => d.child(
                                                                img(i)
                                                                    .rounded(px(4.))
                                                                    .size_full()
                                                                    .object_fit(
                                                                        gpui::ObjectFit::Cover,
                                                                    ),
                                                            ),
                                                            (Some(_), None) => d,
                                                            (None, _) => d.child(
                                                                svg()
                                                                    .path(icon("image"))
                                                                    .size(px(14.))
                                                                    .text_color(hex(theme::BODY)),
                                                            ),
                                                        }),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(16.))
                                                        .font_weight(FontWeight::BOLD)
                                                        .text_color(hex(theme::MUTED))
                                                        .child(
                                                            opt_text(head, "gameTitle")
                                                                .map(str::to_string)
                                                                .unwrap_or_else(|| {
                                                                    tr("user_profile.unknown_game")
                                                                        .to_string()
                                                                }),
                                                        ),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .h(px(25.))
                                                .min_w(px(24.))
                                                .px(px(8.))
                                                .rounded(px(6.))
                                                .bg(white(0.1))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .text_size(px(theme::SMALL_SIZE))
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(hex(theme::BODY))
                                                .child(group_items.len().to_string()),
                                        ),
                                )
                                .when(expanded, |d| d.child(grid(cards))),
                        );
                    }
                } else {
                    let mut cards = Vec::new();
                    for item in &items {
                        let (card, rolling) =
                            self.souvenir_card(item, true, card_w.floor(), now, window, cx);
                        animating |= rolling;
                        cards.push(card);
                    }
                    column = column.child(grid(cards));
                }
                if self.souvenirs.loading && !self.souvenirs.items.is_empty() {
                    column = column.child(
                        div()
                            .h(px(19. + 32.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(hex(theme::BODY))
                            .child(tr("user_profile.loading_souvenirs")),
                    );
                }
            }
        }
        if animating {
            window.request_animation_frame();
            crate::shell::animating();
        }
        column.into_any_element()
    }
}
