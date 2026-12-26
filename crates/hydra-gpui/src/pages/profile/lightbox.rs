//! The souvenir viewer: the screenshot and its achievement, sliding
//! left/right between souvenirs (420ms), the like button with the rolling
//! count, the owner's visibility and delete actions, the NSFW confirmation
//! before an adult-only souvenir opens, the other achievements' tooltip,
//! Escape and the arrows. Reporting goes through the shared content report
//! modal.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, Context, Div, FocusHandle, FontWeight, InteractiveElement, IntoElement,
    KeyDownEvent, MotionDurationExt, MouseButton, ParentElement, RenderImage, SharedString,
    StatefulInteractiveElement, Styled, Window, div, img, millis, prelude::*, px, svg,
};
use serde_json::Value;

use super::souvenirs::{millis_of, primary, warn};
use super::{ProfilePage, opt_text, text};
use crate::app::{self, tr};
use crate::assets::icon;
use crate::components::focus;
use crate::components::modal::{self, Confirm};
use crate::components::toast;
use crate::nav::NavEvent;
use crate::theme::{self, Tween, black, ease, hex, white};

/// The slide animation (0.42s).
const SLIDE_MS: f32 = 420.0;

struct Slide {
    id: String,
    direction: i32,
    exiting: bool,
    exit_direction: i32,
    at: Instant,
}

pub(super) struct Lightbox {
    pub open_id: Option<String>,
    revealed: HashSet<String>,
    slides: Vec<Slide>,
    navigating_until: Option<Instant>,
    /// url -> picture at display size, natural size
    pub(super) images: HashMap<String, Option<(Arc<RenderImage>, (f32, f32))>>,
    failed: HashSet<String>,
    visibility: HashSet<String>,
    deleting: HashSet<String>,
    /// Souvenir reports being sent, and already accepted
    reporting: HashSet<String>,
    reported: HashSet<String>,
    pub shown: Tween,
    prev_shown: Tween,
    next_shown: Tween,
    tip_hover: bool,
    tip: Tween,
    pub focus: Option<FocusHandle>,
    /// What had the focus (the souvenir card): it keeps it, so it has it
    /// again when the lightbox closes.
    opener: crate::components::focus::Opener,
}

impl Default for Lightbox {
    fn default() -> Self {
        Lightbox {
            open_id: None,
            revealed: HashSet::new(),
            slides: Vec::new(),
            navigating_until: None,
            images: HashMap::new(),
            failed: HashSet::new(),
            visibility: HashSet::new(),
            deleting: HashSet::new(),
            reporting: HashSet::new(),
            reported: HashSet::new(),
            shown: Tween::new(0.0, 200.0, ease),
            prev_shown: Tween::new(0.0, 200.0, |t| {
                theme::cubic_bezier(0.34, 1.56, 0.64, 1.0, t)
            }),
            next_shown: Tween::new(0.0, 200.0, |t| {
                theme::cubic_bezier(0.34, 1.56, 0.64, 1.0, t)
            }),
            tip_hover: false,
            tip: Tween::new(0.0, 150.0, ease),
            focus: None,
            opener: Default::default(),
        }
    }
}

fn slide_curve(t: f32) -> f32 {
    theme::cubic_bezier(0.4, 0.0, 0.2, 1.0, t)
}

impl ProfilePage {
    fn find_souvenir(&self, id: &str) -> Option<Value> {
        self.souvenirs
            .items
            .iter()
            .find(|i| text(i, "id") == id)
            .cloned()
    }

    /// Opens a souvenir: the content warning first for adult-only ones.
    pub(super) fn open_souvenir(
        &mut self,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(item) = self.find_souvenir(&id) else {
            return false;
        };
        if !self.lightbox.revealed.contains(&id) && warn(&item) {
            let title = opt_text(&item, "gameTitle")
                .map(str::to_string)
                .unwrap_or_else(|| tr("user_profile.unknown_game").to_string());
            let weak = cx.entity().downgrade();
            let reveal_id = id.clone();
            modal::confirm(
                Confirm::new(
                    tr("user_profile.souvenir_content_warning_title"),
                    app::i18n()
                        .t_with(
                            "user_profile.souvenir_content_warning_description",
                            &[("title", title.into())],
                        )
                        .into(),
                    tr("game_details.allow_nsfw_content"),
                    tr("game_details.refuse_nsfw_content"),
                    false,
                    move |window, cx| {
                        let _ = weak.update(cx, |page, cx| {
                            page.lightbox.revealed.insert(reveal_id.clone());
                            let was_open = page.lightbox.open_id.is_some();
                            if was_open {
                                page.lightbox.open_id = Some(reveal_id.clone());
                                page.slide_to(reveal_id.clone(), 0);
                            } else {
                                page.open_souvenir(reveal_id.clone(), window, cx);
                            }
                            cx.notify();
                        });
                    },
                ),
                cx,
            );
            return false;
        }
        let was_open = self.lightbox.open_id.is_some();
        self.lightbox.open_id = Some(id.clone());
        if !was_open {
            self.lightbox.slides = vec![Slide {
                id,
                direction: 0,
                exiting: false,
                exit_direction: 0,
                at: Instant::now(),
            }];
            self.lightbox.navigating_until = None;
            self.lightbox.shown.set(1.0, Instant::now());
            let focus = self
                .lightbox
                .focus
                .get_or_insert_with(|| cx.focus_handle())
                .clone();
            self.lightbox.opener.take(&focus, window, cx);
            window.focus(&focus, cx);
        }
        cx.notify();
        true
    }

    /// A new souvenir slides in from `direction` (0: swaps in place).
    fn slide_to(&mut self, id: String, direction: i32) {
        let now = Instant::now();
        for slide in &mut self.lightbox.slides {
            if !slide.exiting {
                slide.exiting = true;
                slide.exit_direction = direction;
                slide.at = now;
            }
        }
        self.lightbox.slides.push(Slide {
            id,
            direction,
            exiting: false,
            exit_direction: 0,
            at: now,
        });
        self.lightbox.navigating_until =
            (direction != 0).then(|| now + std::time::Duration::from_millis(SLIDE_MS as u64));
    }

    fn navigating(&self, now: Instant) -> bool {
        self.lightbox
            .navigating_until
            .is_some_and(|until| now < until)
    }

    /// One step left or right.
    fn navigate_souvenir(&mut self, delta: i32, window: &mut Window, cx: &mut Context<Self>) {
        if self.navigating(Instant::now()) {
            return;
        }
        let Some(current) = self.lightbox.open_id.clone() else {
            return;
        };
        let Some(index) = self
            .souvenirs
            .items
            .iter()
            .position(|i| text(i, "id") == current)
        else {
            return;
        };
        let next = index as i64 + delta as i64;
        if next < 0 || next as usize >= self.souvenirs.items.len() {
            return;
        }
        let id = text(&self.souvenirs.items[next as usize], "id");
        if !self.open_souvenir(id.clone(), window, cx) {
            return;
        }
        self.slide_to(id, delta.signum());
        cx.notify();
    }

    pub(super) fn close_souvenir(&mut self, cx: &mut Context<Self>) {
        let lb = &mut self.lightbox;
        lb.open_id = None;
        lb.revealed.clear();
        lb.navigating_until = None;
        lb.tip_hover = false;
        lb.shown.set(0.0, Instant::now());
        cx.notify();
    }

    /// The open souvenir's picture and its neighbors', at the size the
    /// viewer can show them (90% of the window); the rest are dropped.
    fn load_lightbox_images(&mut self, index: usize, window: &Window, cx: &mut Context<Self>) {
        let viewport = window.viewport_size();
        let scale = app::scale();
        let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
        let reserved = if vw <= 900.0 { 260.0 } else { 196.0 };
        let box_w = ((vw * 0.9) * scale).max(1.0) as u32;
        let box_h = ((vh * 0.9 - reserved) * scale).max(1.0) as u32;
        let wanted: Vec<String> = [index.checked_sub(1), Some(index), Some(index + 1)]
            .into_iter()
            .flatten()
            .filter_map(|i| self.souvenirs.items.get(i))
            .filter_map(|item| opt_text(item, "imageUrl").map(str::to_string))
            .collect();
        self.lightbox.images.retain(|url, _| wanted.contains(url));
        for url in wanted {
            if self.lightbox.images.contains_key(&url) || self.lightbox.failed.contains(&url) {
                continue;
            }
            self.lightbox.images.insert(url.clone(), None);
            let (tx, rx) = std::sync::mpsc::channel::<(f32, f32)>();
            let weak = cx.entity().downgrade();
            let key = url.clone();
            crate::images::load_processed(
                url,
                move |img| {
                    let _ = tx.send((img.width() as f32, img.height() as f32));
                    let img = if img.width() > box_w || img.height() > box_h {
                        hydra_anim::resize::resize(
                            &img,
                            box_w,
                            box_h,
                            image::imageops::FilterType::CatmullRom,
                        )
                    } else {
                        img
                    };
                    img.to_rgba8()
                },
                move |image, cx| {
                    let _ = weak.update(cx, |page, cx| {
                        let natural = rx.try_recv().unwrap_or((1.0, 1.0));
                        page.lightbox.images.insert(key, Some((image, natural)));
                        cx.notify();
                    });
                },
            );
        }
    }

    /// PATCH /profile/souvenirs/{id}/visibility.
    fn toggle_souvenir_visibility(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.lightbox.open_id.clone() else {
            return;
        };
        let Some(item) = self.find_souvenir(&id) else {
            return;
        };
        if !self.lightbox.visibility.insert(id.clone()) {
            return;
        }
        let visibility = if text(&item, "visibility") == "PRIVATE" {
            "PUBLIC"
        } else {
            "PRIVATE"
        };
        cx.notify();
        let weak = cx.entity().downgrade();
        let request_id = id.clone();
        super::souvenir_requests::set_visibility(&request_id, visibility, move |result, cx| {
            let _ = weak.update(cx, |page, cx| {
                    page.lightbox.visibility.remove(&id);
                    match result {
                        Ok(_) => {
                            if let Some(item) = page.souvenirs.items.iter_mut().find(|i| text(i, "id") == id) {
                                item["visibility"] = Value::from(visibility);
                            }
                            toast::success(
                                tr(if visibility == "PRIVATE" {
                                    "user_profile.souvenir_hidden_successfully"
                                } else {
                                    "user_profile.souvenir_shown_successfully"
                                }),
                                cx,
                            );
                        }
                        Err(error) => {
                            log::error!(target: "renderer", "Failed to update souvenir visibility: {error}");
                            toast::error(tr("user_profile.souvenir_visibility_failed"), cx);
                        }
                    }
                    cx.notify();
                });
        });
    }

    /// The report modal (sign in first), then the report.
    fn request_report_souvenir(&mut self, cx: &mut Context<Self>) {
        if !app::api().is_logged_in() {
            crate::services::auth::sign_in(cx);
            return;
        }
        let Some(id) = self.lightbox.open_id.clone() else {
            return;
        };
        const REPORT_REASONS: [&str; 5] = ["hate", "sexual_content", "violence", "spam", "other"];
        let weak = cx.entity().downgrade();
        crate::components::content_report::open(
            crate::components::content_report::Spec {
                title: tr("user_profile.report_souvenir"),
                reason_label: tr("user_profile.report_souvenir_reason_label"),
                reasons: REPORT_REASONS
                    .iter()
                    .map(|r| {
                        (
                            r.to_string(),
                            tr(&format!("user_profile.report_reason_{r}")),
                        )
                    })
                    .collect(),
                max_description: None,
            },
            move |reason, description, cx| {
                let _ = weak.update(cx, |page, cx| {
                    page.report_souvenir(&id, reason, description, cx)
                });
            },
            |_| {},
            cx,
        );
    }

    /// POST /users/{owner}/souvenirs/{id}/report; 201
    /// reported, 404 gone (removed), 429 rate limited.
    fn report_souvenir(
        &mut self,
        id: &str,
        reason: String,
        description: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if !app::api().is_logged_in() || self.is_me() {
            return;
        }
        if self.lightbox.reporting.contains(id) || self.lightbox.reported.contains(id) {
            return;
        }
        self.lightbox.reporting.insert(id.to_string());
        crate::components::content_report::set_submitting(true, cx);
        cx.notify();
        let owner = self.user_id.clone();
        let id = id.to_string();
        let weak = cx.entity().downgrade();
        super::souvenir_requests::report(
            &owner,
            &id.clone(),
            reason,
            description,
            move |(status, error), cx| {
                crate::components::content_report::set_submitting(false, cx);
                let _ = weak.update(cx, |page, cx| {
                    page.lightbox.reporting.remove(&id);
                    match status {
                        200..=299 => {
                            page.lightbox.reported.insert(id.clone());
                            toast::success(tr("user_profile.souvenir_reported"), cx);
                            crate::components::content_report::close(cx);
                        }
                        404 => {
                            page.souvenirs.items.retain(|i| text(i, "id") != id);
                            page.souvenirs.total = (page.souvenirs.total - 1).max(0);
                            toast::error(tr("user_profile.souvenir_report_unavailable"), cx);
                            crate::components::content_report::close(cx);
                        }
                        429 => toast::error(tr("user_profile.souvenir_report_rate_limited"), cx),
                        _ => {
                            if let Some(error) = &error {
                                log::error!(target: "renderer", "Failed to report souvenir: {error}");
                            }
                            toast::error(tr("user_profile.souvenir_report_failed"), cx);
                        }
                    }
                    cx.notify();
                });
            },
        );
    }

    fn request_delete_souvenir(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.lightbox.open_id.clone() else {
            return;
        };
        let weak = cx.entity().downgrade();
        modal::confirm(
            Confirm::new(
                tr("user_profile.delete_souvenir_modal_title"),
                tr("user_profile.delete_souvenir_modal_description"),
                tr("user_profile.delete_souvenir_modal_delete_button"),
                tr("user_profile.delete_souvenir_modal_cancel_button"),
                true,
                move |_, cx| {
                    let _ = weak.update(cx, |page, cx| {
                        if !page.lightbox.deleting.insert(id.clone()) {
                            return;
                        }
                        cx.notify();
                        let delete_id = id.clone();
                        let weak = cx.entity().downgrade();
                        super::souvenir_requests::delete(
                            &delete_id,
                            move |result, cx| {
                                let _ = weak.update(cx, |page, cx| {
                                    page.lightbox.deleting.remove(&id);
                                    match result {
                                        Ok(_) => {
                                            page.souvenirs.items.retain(|i| text(i, "id") != id);
                                            page.souvenirs.total = (page.souvenirs.total - 1).max(0);
                                            toast::success(tr("user_profile.souvenir_deleted_successfully"), cx);
                                            page.close_souvenir(cx);
                                        }
                                        Err(error) => {
                                            log::error!(target: "renderer", "Failed to delete souvenir: {error}");
                                            toast::error(tr("user_profile.souvenir_deletion_failed"), cx);
                                        }
                                    }
                                    cx.notify();
                                });
                            },
                        );
                    });
                },
            ),
            cx,
        );
    }

    fn icon_box(
        image: Option<Arc<RenderImage>>,
        loading: bool,
        size: f32,
        radius: f32,
        fallback: &str,
        fallback_size: f32,
    ) -> Div {
        div()
            .size(px(size))
            .flex_none()
            .rounded(px(radius))
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .map(|d| match image {
                // GPUI clips square: the picture rounds itself
                Some(i) => d.child(crate::components::cover::cover_rounded(i, radius)),
                None if loading => d,
                None => d.child(
                    svg()
                        .path(icon(fallback))
                        .size(px(fallback_size))
                        .text_color(hex(theme::BODY)),
                ),
            })
    }

    /// One slide: the screenshot (contained) and the info bar below it.
    fn render_slide(
        &mut self,
        slide_index: usize,
        room: (f32, f32),
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (AnyElement, bool) {
        let (room_w, room_h) = room;
        let slide = &self.lightbox.slides[slide_index];
        let (id, direction, exiting, exit_direction, at) = (
            slide.id.clone(),
            slide.direction,
            slide.exiting,
            slide.exit_direction,
            slide.at,
        );
        let t = (now.duration_since(at).as_secs_f32() * 1000.0 / SLIDE_MS).min(1.0);
        let eased = slide_curve(t);
        let x = if exiting {
            -(exit_direction as f32) * room_w * eased
        } else {
            direction as f32 * room_w * (1.0 - eased)
        };
        let running = t < 1.0 && (exiting || direction != 0);
        let interactive = !exiting && !self.navigating(now);
        let item = self.find_souvenir(&id).unwrap_or_default();
        let achievement = primary(&item);
        let primary_name = text(&achievement, "name").to_uppercase();
        let others: Vec<Value> = item
            .get("achievements")
            .and_then(Value::as_array)
            .map(|l| {
                l.iter()
                    .filter(|a| text(a, "name").to_uppercase() != primary_name)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let image_url = opt_text(&item, "imageUrl").map(str::to_string);
        let picture = image_url
            .as_ref()
            .and_then(|u| self.lightbox.images.get(u).cloned().flatten());
        let failed = image_url
            .as_ref()
            .is_some_and(|u| self.lightbox.failed.contains(u));
        let icon_url = opt_text(&achievement, "achievementIcon").map(str::to_string);
        let icon_img = icon_url
            .as_deref()
            .and_then(|u| self.small_image(u, 80.0, cx));
        let game_icon_url = opt_text(&item, "gameIconUrl").map(str::to_string);
        let game_icon = game_icon_url
            .as_deref()
            .and_then(|u| self.small_image(u, 22.0, cx));
        let variant = if achievement.get("isPlatinum").and_then(Value::as_bool) == Some(true) {
            "platinum"
        } else if achievement.get("isRare").and_then(Value::as_bool) == Some(true) {
            "rare"
        } else {
            ""
        };
        let language = app::i18n().language().to_string();
        let unlocked = app::i18n().t_with(
            "user_profile.souvenir_unlocked_on",
            &[(
                "date",
                hydra_i18n::date::format_date_time(
                    &language,
                    millis_of(achievement.get("unlockTime")),
                )
                .into(),
            )],
        );
        let game_title = opt_text(&item, "gameTitle")
            .map(str::to_string)
            .unwrap_or_else(|| tr("user_profile.unknown_game").to_string());
        let liked = item
            .get("likedByMe")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let likes = item.get("likeCount").and_then(Value::as_i64).unwrap_or(0);
        let liking = self.souvenirs.liking.contains(&id);
        let private = text(&item, "visibility") == "PRIVATE";
        let me = self.is_me();
        let can_like = app::session(cx).read(cx).signed_in;
        // sizes: the picture fits 90% of the window minus the info bar
        let reserved = if room_w <= 900.0 { 260.0 } else { 196.0 };
        let max_w = room_w * 0.9;
        let max_h = (room_h * 0.9 - reserved).max(1.0);
        let (frame_w, frame_h) = match &picture {
            Some((_, (nw, nh))) if *nw > 0.0 && *nh > 0.0 => {
                let s = (max_w / nw).min(max_h / nh);
                (nw * s, nh * s)
            }
            _ => {
                let w = max_w.min(1120.0);
                (w, (w * 9.0 / 16.0).min(max_h))
            }
        };
        let content_w = max_w.min(frame_w.max(640.0));
        // the like button's rolling count
        let roll = self.souvenirs.like_roll.get(&id).copied();
        let (rt, prev) = match roll {
            Some((prev, at)) => ((now.duration_since(at).as_secs_f32() / 0.4).min(1.0), prev),
            None => (1.0, likes),
        };
        let exit = (rt * 2.0).min(1.0);
        let enter = (rt * 2.0 - 1.0).max(0.0);
        let running = running || rt < 1.0;
        let like_enabled = interactive && !liking && can_like;
        let fg = if liked {
            hex(theme::MUTED)
        } else {
            hex(theme::BODY)
        };
        let like_id = id.clone();
        // motion.button: hover 1.05, tap 0.95 (0.15s ease-out)
        let (like_scale, like_grow) = crate::components::grow::grow(
            ("lightbox-like-grow", slide_index),
            crate::components::grow::GrowSpec {
                hover: 1.05,
                press: 0.95,
                ms: 150.0,
                easing: theme::ease_out,
            },
            like_enabled,
            window,
            cx,
        );
        let like = div()
            .id(("lightbox-like", slide_index))
            // a <button> (the ring), disabled while liking or without a like
            .when(like_enabled, focus::keyboard_button)
            .h(px(40.))
            .px(px(13.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(8.))
            .border_1()
            .border_color(theme::border())
            .bg(white(0.06))
            .text_size(px(theme::BUTTON_SIZE))
            .text_color(fg)
            .when(!like_enabled, |d| d.opacity(theme::DISABLED_OPACITY))
            .map(|d| crate::components::grow::track(d, &like_grow))
            .when(like_enabled, |d| {
                d.cursor_pointer()
                    .hover(|s| s.bg(white(0.12)).text_color(hex(theme::MUTED)))
                    .on_click(
                        cx.listener(move |page, _, _, cx| page.like_souvenir(like_id.clone(), cx)),
                    )
            })
            .child(
                svg()
                    .path(icon(if liked { "heart-fill" } else { "heart" }))
                    .size(px(16.))
                    .text_color(fg),
            )
            .child(
                div()
                    .relative()
                    .h(px(20.))
                    .overflow_hidden()
                    .when(rt < 0.5, |d| {
                        d.child(
                            div()
                                .relative()
                                .top(px(10. * exit))
                                .opacity(1.0 - exit)
                                .child(prev.to_string()),
                        )
                    })
                    .when(rt >= 0.5, |d| {
                        d.child(
                            div()
                                .relative()
                                .top(px(-10. * (1.0 - enter)))
                                .opacity(enter)
                                .child(likes.to_string()),
                        )
                    }),
            );
        let outline =
            |id: &'static str, glyph: &'static str, label: SharedString, enabled: bool| {
                div()
                    .id((id, slide_index))
                    // the shared Button (the ring)
                    .when(enabled && interactive, focus::keyboard_button)
                    .h(px(40.))
                    .px(px(17.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(theme::border())
                    .text_size(px(theme::BUTTON_SIZE))
                    .text_color(hex(theme::MUTED))
                    .when(!enabled, |d| d.opacity(theme::DISABLED_OPACITY))
                    .when(enabled, |d| d.cursor_pointer().hover(|s| s.bg(white(0.1))))
                    .child(
                        svg()
                            .path(icon(glyph))
                            .size(px(16.))
                            .text_color(hex(theme::MUTED)),
                    )
                    .child(label)
            };
        let mut actions = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(crate::components::grow::scaled(like, like_scale));
        if me {
            let updating = self.lightbox.visibility.contains(&id);
            let deleting = self.lightbox.deleting.contains(&id);
            actions = actions
                .child(
                    outline(
                        "lightbox-visibility",
                        if private { "eye-closed-16" } else { "eye-16" },
                        tr(if private {
                            "user_profile.show_souvenir"
                        } else {
                            "user_profile.hide_souvenir"
                        }),
                        !updating,
                    )
                    .when(!updating && interactive, |d| {
                        d.on_click(
                            cx.listener(|page, _, _, cx| page.toggle_souvenir_visibility(cx)),
                        )
                    }),
                )
                .child(
                    div()
                        .id(("lightbox-delete", slide_index))
                        .when(!deleting && interactive, focus::keyboard_button)
                        .size(px(40.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(hex(theme::ERROR))
                        .bg(theme::rgba8(225, 29, 72, 0.12))
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(deleting, |d| d.opacity(theme::DISABLED_OPACITY))
                        .when(!deleting && interactive, |d| {
                            d.cursor_pointer()
                                .hover(|s| s.bg(theme::rgba8(225, 29, 72, 0.22)))
                                .on_click(
                                    cx.listener(|page, _, _, cx| page.request_delete_souvenir(cx)),
                                )
                        })
                        .child(
                            svg()
                                .path(icon("trash-lucide-14"))
                                .size(px(16.))
                                .text_color(hex(theme::ERROR)),
                        ),
                );
        } else {
            actions = actions.child(
                outline("lightbox-report", "report", tr("user_profile.report"), true).on_click(
                    cx.listener(|page: &mut ProfilePage, _, _, cx| {
                        page.request_report_souvenir(cx)
                    }),
                ),
            );
        }
        let others_label = (!others.is_empty()).then(|| {
            app::i18n().t_count(
                "user_profile.souvenir_other_achievements",
                others.len() as f64,
                &[],
            )
        });
        let game_path = format!(
            "/game/{}/{}?title={}",
            text(&item, "shop"),
            text(&item, "objectId"),
            crate::nav::encode(&game_title)
        );
        let rarity = (!variant.is_empty()).then(|| {
            let rare = variant == "rare";
            let ink = if rare { hex(0xffd36d) } else { hex(0x052d26) };
            div()
                .relative()
                .h(px(27.))
                .px(px(9.))
                .flex()
                .items_center()
                .gap(px(4.))
                .rounded(px(4.))
                .overflow_hidden()
                .map(|d| {
                    if rare {
                        d.bg(theme::rgba8(48, 32, 4, 0.88))
                    } else {
                        // the platinum gradient: three layers with up to
                        // five stops, past GPUI's 2-stop gradients; drawn
                        // into a texture at the badge's size, its own 4px
                        // corners (GPUI clips square)
                        d.child(
                            gpui::canvas(
                                |_, _, _| (),
                                |bounds, _, window, _| {
                                    let image = crate::gradients::platinum_texture(
                                        f32::from(bounds.size.width),
                                        f32::from(bounds.size.height),
                                        window,
                                    );
                                    let _ = window.paint_image(
                                        bounds,
                                        bounds,
                                        gpui::Corners::all(px(4.)),
                                        0.0,
                                        image,
                                        0,
                                        false,
                                    );
                                },
                            )
                            .absolute()
                            .inset_0(),
                        )
                    }
                })
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(px(4.))
                        .border_1()
                        .border_color(if rare {
                            theme::rgba8(244, 165, 16, 0.65)
                        } else {
                            theme::rgba8(12, 241, 202, 0.7)
                        }),
                )
                .child(svg().path(icon("trophy")).size(px(12.)).text_color(ink))
                .child(
                    div()
                        .relative()
                        .text_size(px(theme::SMALL_SIZE))
                        .font_weight(FontWeight::BOLD)
                        .text_color(ink)
                        .child(tr(if rare {
                            "user_profile.rare_souvenir"
                        } else {
                            "user_profile.platinum_souvenir"
                        })),
                )
        });
        // the box's 12px corners: GPUI clips square, so the info and the
        // picture's frame round their own
        let info = div()
            .w_full()
            .rounded_b(px(12.))
            .border_t_1()
            .border_color(theme::border())
            .bg(hex(theme::BACKGROUND))
            .p(px(24.))
            .flex()
            // __info: align-items center (like and report on the middle)
            .items_center()
            .gap(px(24.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .gap(px(16.))
                    .child(
                        Self::icon_box(icon_img, icon_url.is_some(), 80., 8., "trophy-24", 24.)
                            .bg(hex(theme::DARK_BACKGROUND)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .flex_wrap()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .max_h(px(48.))
                                            .overflow_hidden()
                                            .text_size(px(20.))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(hex(theme::MUTED))
                                            .child(text(&achievement, "displayName")),
                                    )
                                    .children(others_label.map(|label| {
                                        div()
                                            .id(("lightbox-others", slide_index))
                                            // a <button>: :focus-visible {
                                            // outline: 2px solid $muted;
                                            // offset: 2px; radius: 4px }
                                            .rounded(px(4.))
                                            .when(interactive, |d| {
                                                focus::keyboard_button_muted(d, 2.)
                                            })
                                            .text_size(px(theme::SMALL_SIZE))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(hex(theme::BODY))
                                            .cursor(gpui::CursorStyle::Arrow)
                                            .on_hover(cx.listener(|page, hovered: &bool, _, cx| {
                                                page.lightbox.tip_hover = *hovered;
                                                cx.notify();
                                            }))
                                            .child(label)
                                    }))
                                    .children(rarity),
                            )
                            .when_some(
                                opt_text(&achievement, "description").map(str::to_string),
                                |d, desc| {
                                    d.child(
                                        div()
                                            .max_h(px(60.))
                                            .overflow_hidden()
                                            .text_color(hex(theme::BODY))
                                            .child(desc),
                                    )
                                },
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .flex_wrap()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .id(("lightbox-game", slide_index))
                                            // one group per slide: the slides
                                            // beside it shared the name, and
                                            // the hover read their bounds
                                            .group(SharedString::from(format!(
                                                "lightbox-game-{slide_index}"
                                            )))
                                            .h(px(22.))
                                            .flex()
                                            .items_center()
                                            .gap(px(8.))
                                            .cursor_pointer()
                                            // a link (the ring, Enter only)
                                            .when(interactive, focus::keyboard_link)
                                            .when(interactive, |d| {
                                                d.on_click(cx.listener(move |page, _, _, cx| {
                                                    page.close_souvenir(cx);
                                                    cx.emit(NavEvent::Navigate(game_path.clone()));
                                                }))
                                            })
                                            .child(Self::icon_box(
                                                game_icon,
                                                game_icon_url.is_some(),
                                                22.,
                                                4.,
                                                "image",
                                                14.,
                                            ))
                                            // __game-name: muted with a 1px
                                            // border under it on hover (its
                                            // own id, or the group hover
                                            // waits for the next repaint)
                                            .child(
                                                div()
                                                    .id(("lightbox-game-name", slide_index))
                                                    .min_w_0()
                                                    .overflow_hidden()
                                                    .whitespace_nowrap()
                                                    .text_ellipsis()
                                                    .border_b_1()
                                                    .border_color(white(0.0))
                                                    .text_size(px(theme::SMALL_SIZE))
                                                    .text_color(hex(theme::BODY))
                                                    .group_hover(
                                                        format!("lightbox-game-{slide_index}"),
                                                        |s| {
                                                            s.text_color(hex(theme::MUTED))
                                                                .border_color(hex(theme::MUTED))
                                                        },
                                                    )
                                                    .child(game_title.clone()),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .size(px(3.))
                                            .rounded_full()
                                            .bg(hex(theme::BODY))
                                            .opacity(0.65),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(theme::SMALL_SIZE))
                                            .text_color(hex(theme::BODY))
                                            .opacity(0.65)
                                            .child(unlocked),
                                    ),
                            ),
                    ),
            )
            .child(actions);
        let fills_width = frame_w >= content_w;
        let frame = div()
            .w_full()
            .h(px(frame_h))
            .rounded_t(px(12.))
            .bg(hex(theme::DARK_BACKGROUND))
            .flex()
            .items_center()
            .justify_center()
            .map(|d| match (&picture, image_url.is_some() && !failed) {
                (Some((image, _)), true) => d.child(
                    img(image.clone())
                        .w(px(frame_w.min(content_w)))
                        .h(px(frame_h))
                        .when(fills_width, |d| d.rounded_t(px(12.)))
                        .object_fit(gpui::ObjectFit::Contain),
                ),
                _ => d.child(
                    svg()
                        .path(icon("image-24"))
                        .size(px(56.))
                        .text_color(white(0.3)),
                ),
            });
        let el = div()
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(x))
            .w(px(room_w))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .id(("lightbox-content", slide_index))
                    .w(px(content_w))
                    .max_h(px(room_h * 0.9))
                    .rounded(px(12.))
                    .overflow_hidden()
                    .bg(hex(theme::DARK_BACKGROUND))
                    .flex()
                    .flex_col()
                    // clicks on the content don't close the viewer
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(frame)
                    .child(info),
            )
            .into_any_element();
        (el, running)
    }

    /// The souvenir viewer, over the window.
    pub(super) fn render_lightbox(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let shown = self.lightbox.shown.value(now);
        if shown <= 0.0 && self.lightbox.open_id.is_none() {
            if let Some(own) = self.lightbox.focus.clone() {
                self.lightbox.opener.give_back(&[&own], window, cx);
            }
            if !self.lightbox.slides.is_empty() {
                self.lightbox.slides.clear();
                self.lightbox.images.clear();
            }
            return None;
        }
        let mut animating = self.lightbox.shown.running(now);
        // the finished exits leave
        self.lightbox.slides.retain(|s| {
            !(s.exiting && now.duration_since(s.at).as_secs_f32() * 1000.0 >= SLIDE_MS)
        });
        let index = self.lightbox.open_id.as_ref().and_then(|id| {
            self.souvenirs
                .items
                .iter()
                .position(|i| text(i, "id") == *id)
        });
        if let Some(index) = index {
            self.load_lightbox_images(index, window, cx);
        }
        let has_previous = index.is_some_and(|i| i > 0);
        let has_next = index.is_some_and(|i| i + 1 < self.souvenirs.items.len());
        self.lightbox
            .prev_shown
            .set(if has_previous { 1.0 } else { 0.0 }, now);
        self.lightbox
            .next_shown
            .set(if has_next { 1.0 } else { 0.0 }, now);
        self.lightbox
            .tip
            .set(if self.lightbox.tip_hover { 1.0 } else { 0.0 }, now);
        animating |= self.lightbox.prev_shown.running(now)
            || self.lightbox.next_shown.running(now)
            || self.lightbox.tip.running(now);
        let viewport = window.viewport_size();
        let room = (f32::from(viewport.width), f32::from(viewport.height));
        let mut slides = Vec::new();
        for i in 0..self.lightbox.slides.len() {
            let (el, running) = self.render_slide(i, room, now, window, cx);
            animating |= running;
            slides.push(el);
        }
        let navigating = self.navigating(now);
        let (close_scale, close_grow) = crate::components::grow::grow(
            "lightbox-close-grow",
            crate::components::grow::GrowSpec {
                hover: 1.1,
                press: 1.1,
                ms: 200.0,
                easing: ease,
            },
            true,
            window,
            cx,
        );
        // a press shrinks a nav button to 0.95 (0.2s, with the overshoot)
        let nav_spec = crate::components::grow::GrowSpec {
            hover: 1.0,
            press: 0.95,
            ms: 200.0,
            easing: |t| theme::cubic_bezier(0.34, 1.56, 0.64, 1.0, t),
        };
        let (prev_press, prev_grow) = crate::components::grow::grow(
            "lightbox-prev-grow",
            nav_spec,
            has_previous && !navigating,
            window,
            cx,
        );
        let (next_press, next_grow) = crate::components::grow::grow(
            "lightbox-next-grow",
            nav_spec,
            has_next && !navigating,
            window,
            cx,
        );
        // the dialog's backdrop button, close, previous and next come before
        // the slides in the document; they paint over them
        let place = gpui::TabAnchor::default();
        let nav_button = |id: &'static str,
                          glyph: &'static str,
                          t: f32,
                          press: f32,
                          grow: &gpui::Entity<crate::components::grow::Grow>,
                          delta: i32,
                          enabled: bool,
                          cx: &mut Context<Self>| {
            // translateY(-50%) scale(.5 hidden, .95 pressed, 1)
            let s = (0.5 + 0.5 * t) * press;
            div()
                .id(id)
                // a <button>, disabled while hidden or navigating
                .when(enabled, crate::components::focus::keyboard_button)
                .tab_before(&place)
                .absolute()
                .top(px(room.1 / 2.0 - 24.0))
                .when(delta < 0, |d| d.left(px(32.)))
                .when(delta > 0, |d| d.right(px(32.)))
                .size(px(48.))
                .map(|d| crate::components::grow::scaled(d, s))
                .rounded_full()
                .border_1()
                .border_color(theme::border())
                .bg(black(0.5))
                .transitions(|t| t.bg(millis(200).with_easing(ease)))
                .hover(|st| st.bg(black(0.8)))
                .opacity(t.clamp(0.0, 1.0))
                .flex()
                .items_center()
                .justify_center()
                .when(enabled, |d| {
                    d.cursor_pointer()
                        .on_click(cx.listener(move |page, _, window, cx| {
                            page.navigate_souvenir(delta, window, cx)
                        }))
                })
                .map(|d| crate::components::grow::track(d, grow))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    svg()
                        .path(icon(glyph))
                        .size(px(28.))
                        .text_color(hex(theme::BODY)),
                )
        };
        let prev = nav_button(
            "lightbox-prev",
            "chevron-left",
            self.lightbox.prev_shown.value(now),
            prev_press,
            &prev_grow,
            -1,
            has_previous && !navigating,
            cx,
        );
        let next = nav_button(
            "lightbox-next",
            "chevron-right",
            self.lightbox.next_shown.value(now),
            next_press,
            &next_grow,
            1,
            has_next && !navigating,
            cx,
        );
        // the other achievements' tooltip
        let tip_t = self.lightbox.tip.value(now);
        let tip = (tip_t > 0.0)
            .then(|| {
                let id = self.lightbox.open_id.clone()?;
                let item = self.find_souvenir(&id)?;
                let primary_name = text(&primary(&item), "name").to_uppercase();
                let others: Vec<Value> = item
                    .get("achievements")
                    .and_then(Value::as_array)
                    .map(|l| {
                        l.iter()
                            .filter(|a| text(a, "name").to_uppercase() != primary_name)
                            .cloned()
                            .collect()
                    })
                    .unwrap_or_default();
                let mut rows = Vec::new();
                for other in &others {
                    let url = opt_text(other, "achievementIcon").map(str::to_string);
                    let image = url.as_deref().and_then(|u| self.small_image(u, 30.0, cx));
                    rows.push(
                        div()
                            .min_h(px(34.))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                Self::icon_box(image, url.is_some(), 30., 4., "trophy-14", 14.)
                                    .bg(theme::border()),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .text_size(px(theme::SMALL_SIZE))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(hex(theme::MUTED))
                                            .child(crate::app::collapse_spaces(&text(
                                                other,
                                                "displayName",
                                            ))),
                                    )
                                    .when_some(
                                        opt_text(other, "description").map(str::to_string),
                                        |d, desc| {
                                            d.child(
                                                div()
                                                    .overflow_hidden()
                                                    .whitespace_nowrap()
                                                    .text_ellipsis()
                                                    .text_size(px(11.67))
                                                    .text_color(hex(theme::BODY))
                                                    .child(desc),
                                            )
                                        },
                                    ),
                            ),
                    );
                }
                Some(
                    div()
                        .absolute()
                        .bottom(px(room.1 * 0.05 + 140.))
                        .left(px((room.0 - 440.0_f32.min(room.0 - 48.0)) / 2.0))
                        .w(px(440.0_f32.min(room.0 - 48.0)))
                        .max_h(px(320.))
                        .p(px(13.))
                        .rounded(px(3.))
                        .border_1()
                        .border_color(theme::border())
                        .bg(hex(theme::BACKGROUND))
                        .overflow_hidden()
                        .opacity(tip_t)
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .children(rows),
                )
            })
            .flatten();
        if animating {
            window.request_animation_frame();
            crate::shell::animating();
        }
        let focus = self
            .lightbox
            .focus
            .get_or_insert_with(|| cx.focus_handle())
            .clone();
        let blocked = navigating || self.lightbox.open_id.is_none();
        let layer = div()
            .id("souvenir-lightbox")
            .absolute()
            .inset_0()
            .map(crate::overlay::block_presses)
            .track_focus(&focus)
            .tab_anchor(&place)
            .when(shown < 0.999, |d| d.opacity(shown))
            .backdrop_blur(px(4.))
            .bg(black(0.82))
            .on_key_down(cx.listener(|page, ev: &KeyDownEvent, window, cx| {
                match ev.keystroke.key.as_str() {
                    "escape" => {
                        page.close_souvenir(cx);
                        cx.stop_propagation();
                    }
                    "left" => page.navigate_souvenir(-1, window, cx),
                    "right" => page.navigate_souvenir(1, window, cx),
                    _ => {}
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|page, _, _, cx| {
                    if !page.navigating(Instant::now()) {
                        page.close_souvenir(cx);
                    }
                }),
            )
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            // __backdrop-button: the whole dialog, a tab stop with the ring
            // (disabled while navigating); the pointer closes it through the
            // layer's press above
            .child(
                div()
                    .id("lightbox-backdrop")
                    .absolute()
                    .inset_0()
                    .when(!blocked, crate::components::focus::keyboard_button)
                    .tab_before(&place)
                    .on_click(cx.listener(|page, ev: &gpui::ClickEvent, _, cx| {
                        if ev.is_keyboard() && !page.navigating(Instant::now()) {
                            page.close_souvenir(cx);
                        }
                    })),
            )
            .children(slides)
            .child(
                div()
                    .id("lightbox-close")
                    .map(crate::components::focus::keyboard_button)
                    .tab_before(&place)
                    .absolute()
                    // scale(1.1) on hover (0.2s), around its center
                    .top(px(40.))
                    .right(px(32.))
                    .size(px(42.))
                    .map(|d| crate::components::grow::scaled(d, close_scale))
                    .map(|d| crate::components::grow::track(d, &close_grow))
                    .rounded_full()
                    .border_1()
                    .border_color(theme::border())
                    .bg(black(0.65))
                    .transitions(|t| t.bg(millis(200).with_easing(ease)))
                    .hover(|s| s.bg(black(0.8)))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|page, _, _, cx| page.close_souvenir(cx)))
                    .child(
                        svg()
                            .path(icon("x"))
                            .size(px(24.))
                            .text_color(hex(theme::BODY)),
                    ),
            )
            .child(prev)
            .child(next)
            .children(tip);
        Some(crate::overlay::window_layer(
            window,
            crate::overlay::priority::MODAL,
            layer,
        ))
    }
}
