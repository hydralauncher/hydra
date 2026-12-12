//! The Reviews tab: the user's reviews with the score and playtime pills,
//! the translation toggle, votes (optimistic, the counts rolling over in
//! 400ms) and the own reviews' delete button. Items fade and rise in
//! (300ms) when the tab shows.
//!
//! A profile can hold hundreds of reviews: each one's text is parsed once
//! (not per frame), and only the reviews near the viewport are built; the
//! others keep their measured height as an empty box.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, RenderImage, SharedString, StatefulInteractiveElement, Styled, Window, canvas,
    div, millis, prelude::*, px, svg,
};
use hydra_core::api::Options;
use serde_json::Value;

use super::{ProfilePage, Tab, flag, num, opt_text, play_time, text};
use crate::app::{self, tr};
use crate::assets::icon;
use crate::components::modal::{self, Confirm};
use crate::components::selectable_text::SelectableText;
use crate::components::skeleton::skeleton;
use crate::game::rich::{self, Line};
use crate::nav::NavEvent;
use crate::theme::{self, ease, hex, white};
use crate::ui_thread;

/// A review and its vote state.
#[derive(Default)]
pub(super) struct Review {
    pub raw: Value,
    pub upvotes: i64,
    pub downvotes: i64,
    pub has_upvoted: bool,
    pub has_downvoted: bool,
    pub prev_upvotes: i64,
    pub prev_downvotes: i64,
    pub up_changed: Option<Instant>,
    pub down_changed: Option<Instant>,
    pub show_original: bool,
    pub icon: Option<Arc<RenderImage>>,
    icon_requested: Cell<bool>,
    /// The text as shown, parsed for the UI language it was parsed in.
    parsed: Option<Parsed>,
    /// Its height when last built (0: never); off screen it keeps the space.
    height: Rc<Cell<f32>>,
}

struct Parsed {
    language: String,
    own: bool,
    content: Vec<Line>,
    original: Option<Vec<Line>>,
    translation_label: Option<String>,
}

/// A review not built yet: its space until it is (a short one's height).
const ESTIMATED_HEIGHT: f32 = 180.;
/// The column's gap between reviews.
const REVIEW_GAP: f32 = 32.;

impl Review {
    /// Parses the text for `language` unless it already is.
    fn parse(&mut self, language: &str, me: Option<&str>) {
        if self.parsed.as_ref().is_some_and(|p| p.language == language) {
            return;
        }
        let base_lang = |l: &str| l.split('-').next().unwrap_or_default().to_ascii_lowercase();
        let r = &self.raw;
        let own = me.is_some()
            && me
                == r.get("user")
                    .and_then(|u| u.get("id"))
                    .and_then(Value::as_str);
        let detected = opt_text(r, "detectedLanguage").unwrap_or_default();
        let translation = (!own && base_lang(detected) != base_lang(language))
            .then(|| {
                r.get("translations")
                    .and_then(|t| t.get(base_lang(language)))
                    .and_then(Value::as_str)
                    .filter(|t| !t.is_empty())
            })
            .flatten();
        let html = text(r, "reviewHtml");
        let translation_label = translation.map(|_| {
            app::i18n().t_with(
                "game_details.show_original_translated_from",
                &[("language", language_display_name(detected, language).into())],
            )
        });
        self.parsed = Some(Parsed {
            language: language.to_string(),
            own,
            content: rich::review(translation.unwrap_or(&html)),
            original: translation.is_some().then(|| rich::review(&html)),
            translation_label,
        });
    }

    pub fn new(raw: Value) -> Self {
        Review {
            upvotes: num(&raw, "upvotes") as i64,
            downvotes: num(&raw, "downvotes") as i64,
            prev_upvotes: num(&raw, "upvotes") as i64,
            prev_downvotes: num(&raw, "downvotes") as i64,
            has_upvoted: flag(&raw, "hasUpvoted"),
            has_downvoted: flag(&raw, "hasDownvoted"),
            raw,
            ..Review::default()
        }
    }

    fn set_votes(&mut self, upvotes: i64, downvotes: i64, has_up: bool, has_down: bool) {
        let now = Instant::now();
        if upvotes != self.upvotes {
            self.prev_upvotes = self.upvotes;
            self.up_changed = Some(now);
        }
        if downvotes != self.downvotes {
            self.prev_downvotes = self.downvotes;
            self.down_changed = Some(now);
        }
        self.upvotes = upvotes;
        self.downvotes = downvotes;
        self.has_upvoted = has_up;
        self.has_downvoted = has_down;
    }
}

fn rating_text(score: i64) -> String {
    let key = match score {
        1 => "rating_very_negative",
        2 => "rating_negative",
        3 => "rating_neutral",
        4 => "rating_positive",
        5 => "rating_very_positive",
        _ => return String::new(),
    };
    app::i18n().t(&format!("game_details.{key}"))
}

/// Intl.DisplayNames(language).of(code), for the languages reviews come in.
fn language_display_name(code: &str, ui_language: &str) -> String {
    let base = code.split('-').next().unwrap_or(code).to_ascii_lowercase();
    if ui_language.starts_with("en") {
        let name = match base.as_str() {
            "en" => "English",
            "pt" => "Portuguese",
            "es" => "Spanish",
            "fr" => "French",
            "de" => "German",
            "it" => "Italian",
            "ru" => "Russian",
            "pl" => "Polish",
            "tr" => "Turkish",
            "uk" => "Ukrainian",
            "zh" => "Chinese",
            "ja" => "Japanese",
            "ko" => "Korean",
            "ar" => "Arabic",
            "nl" => "Dutch",
            "cs" => "Czech",
            "hu" => "Hungarian",
            "ro" => "Romanian",
            "sv" => "Swedish",
            "id" => "Indonesian",
            "vi" => "Vietnamese",
            _ => "",
        };
        if !name.is_empty() {
            return name.to_string();
        }
    }
    hydra_i18n::language_name(&base).unwrap_or_else(|| base.to_ascii_uppercase())
}

fn review_body(
    texts: &mut HashMap<String, SelectableText>,
    seen: &mut HashSet<String>,
    key: String,
    lines: &[Line],
    color: gpui::Rgba,
    cx: &mut Context<ProfilePage>,
) -> Div {
    let joined = rich::joined(lines);
    seen.insert(key.clone());
    if !texts.contains_key(&key) {
        texts.insert(key.clone(), SelectableText::new(cx));
    }
    let text = &texts[&key];
    text.set_text(&joined.text, cx);
    div()
        .flex()
        .flex_col()
        .line_height(px(20.))
        .text_color(color)
        .child(text.element(
            SharedString::from(format!("profile-review-text-{key}")),
            joined.runs,
        ))
}

fn pill(glyph: &str, label: String) -> Div {
    div()
        .px(px(7.))
        .py(px(3.))
        .flex()
        .items_center()
        .gap(px(4.))
        .rounded(px(8.))
        .border_1()
        .border_color(white(0.1))
        .bg(white(0.05))
        .child(svg().path(icon(glyph)).size(px(12.)).text_color(white(0.7)))
        .child(
            div()
                .text_size(px(theme::TINY_SIZE))
                .font_weight(FontWeight::MEDIUM)
                .text_color(white(0.7))
                .child(label),
        )
}

/// A vote button's rolling count: the old number slides down and fades in the
/// first half of 400ms, the new one drops in during the second.
fn rolling_count(count: i64, prev: i64, changed: Option<Instant>, now: Instant) -> (Div, bool) {
    let t = changed
        .map(|at| (now.duration_since(at).as_secs_f32() / 0.4).min(1.0))
        .unwrap_or(1.0);
    let exit = (t * 2.0).min(1.0);
    let enter = (t * 2.0 - 1.0).max(0.0);
    let running = t < 1.0;
    let el = div()
        .relative()
        .h(px(20.))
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
    (el, running)
}

impl ProfilePage {
    pub(super) fn load_reviews(&mut self, cx: &mut Context<Self>) {
        self.reviews_loading = true;
        let (api, user_id, generation) = (app::api(), self.user_id.clone(), self.generation);
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "profile-reviews",
            move || api.get(&format!("/users/{user_id}/reviews"), &[], Options::public()),
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if page.generation != generation {
                        return;
                    }
                    page.reviews_loading = false;
                    if let Ok(response) = result {
                        page.reviews_total = response
                            .get("totalCount")
                            .and_then(Value::as_i64)
                            .unwrap_or(0);
                        page.reviews = response
                            .get("reviews")
                            .and_then(Value::as_array)
                            .map(|list| list.iter().cloned().map(Review::new).collect())
                            .unwrap_or_default();
                    }
                    cx.notify();
                });
            },
        );
    }

    /// The review icons (24px).
    fn load_review_icon(&self, review: &Review, id: &str, url: &str, cx: &mut Context<Self>) {
        if url.is_empty() || review.icon_requested.replace(true) {
            return;
        }
        let generation = self.generation;
        let id = id.to_string();
        let weak = cx.entity().downgrade();
        crate::images::load_max_width(
            url.to_string(),
            (24.0 * app::scale()).ceil() as u32,
            move |image, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if page.generation != generation {
                        return;
                    }
                    if let Some(review) = page.reviews.iter_mut().find(|review| {
                        review.raw.get("id").and_then(Value::as_str) == Some(id.as_str())
                    }) {
                        review.icon = Some(image);
                        if !page.parked && page.tab == Tab::Reviews {
                            cx.notify();
                        }
                    }
                });
            },
        );
    }

    /// Optimistic counts, PUT …/upvote|downvote, rollback on error.
    fn vote_review(&mut self, id: String, up: bool, cx: &mut Context<Self>) {
        if !app::session(cx).read(cx).signed_in {
            crate::services::auth::sign_in(cx);
            return;
        }
        if self.voting.contains(&id) {
            return;
        }
        let Some(review) = self.reviews.iter_mut().find(|r| text(&r.raw, "id") == id) else {
            return;
        };
        let before = (
            review.upvotes,
            review.downvotes,
            review.has_upvoted,
            review.has_downvoted,
        );
        let (was_up, was_down) = (review.has_upvoted, review.has_downvoted);
        let (mut upvotes, mut downvotes) = (review.upvotes, review.downvotes);
        let (mut has_up, mut has_down) = (was_up, was_down);
        if up {
            if was_up {
                upvotes -= 1;
                has_up = false;
            } else {
                upvotes += 1;
                has_up = true;
                if was_down {
                    downvotes -= 1;
                    has_down = false;
                }
            }
        } else if was_down {
            downvotes -= 1;
            has_down = false;
        } else {
            downvotes += 1;
            has_down = true;
            if was_up {
                upvotes -= 1;
                has_up = false;
            }
        }
        review.set_votes(upvotes, downvotes, has_up, has_down);
        let game = review.raw.get("game").cloned().unwrap_or_default();
        self.voting.insert(id.clone());
        cx.notify();
        let api = app::api();
        let endpoint = if up { "upvote" } else { "downvote" };
        let path = format!(
            "/games/{}/{}/reviews/{id}/{endpoint}",
            text(&game, "shop"),
            text(&game, "objectId")
        );
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "profile-review-vote",
            move || {
                api.put(&path, &Value::Null, Options::default())
                    .map_err(|e| e.to_string())
            },
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if let Err(error) = result {
                        log::error!(target: "renderer", "Failed to vote on review: {error}");
                        if let Some(review) =
                            page.reviews.iter_mut().find(|r| text(&r.raw, "id") == id)
                        {
                            review.set_votes(before.0, before.1, before.2, before.3);
                        }
                    }
                    // the buttons unlock 500ms after the request settles
                    let id = id.clone();
                    cx.spawn(async move |page, cx| {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(500))
                            .await;
                        let _ = page.update(cx, |page, cx| {
                            page.voting.remove(&id);
                            cx.notify();
                        });
                    })
                    .detach();
                    cx.notify();
                });
            },
        );
    }

    /// Confirms, then DELETE /games/{shop}/{objectId}/reviews/{id}.
    fn delete_review(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(game) = self
            .reviews
            .iter()
            .find(|r| text(&r.raw, "id") == id)
            .and_then(|r| r.raw.get("game").cloned())
        else {
            return;
        };
        let weak = cx.entity().downgrade();
        modal::confirm(
            Confirm::new(
                tr("game_details.delete_review_modal_title"),
                tr("game_details.delete_review_modal_description"),
                tr("game_details.delete_review_modal_delete_button"),
                tr("game_details.delete_review_modal_cancel_button"),
                true,
                move |_, cx| {
                    let api = app::api();
                    let path = format!(
                        "/games/{}/{}/reviews/{id}",
                        text(&game, "shop"),
                        text(&game, "objectId")
                    );
                    ui_thread::spawn(
                        "profile-review-delete",
                        move || {
                            api.delete(&path, Options::default())
                                .map_err(|e| e.to_string())
                        },
                        move |result, cx| match result {
                            Ok(_) => {
                                let _ = weak.update(cx, |page, cx| {
                                    page.reviews.retain(|r| text(&r.raw, "id") != id);
                                    page.reviews_total -= 1;
                                    cx.notify();
                                });
                            }
                            Err(error) => {
                                log::error!(target: "renderer", "Failed to delete review: {error}")
                            }
                        },
                    );
                },
            ),
            cx,
        );
    }

    fn vote_button(
        &self,
        id: (&'static str, usize),
        glyph: &'static str,
        active: bool,
        count: i64,
        prev: i64,
        changed: Option<Instant>,
        voting: bool,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (gpui::Stateful<Div>, bool) {
        let (label, running) = rolling_count(count, prev, changed, now);
        // hover 1.05, press 0.95 (0.15s ease-out)
        let (s, grow) = crate::components::grow::grow(
            (id.0, id.1),
            crate::components::grow::GrowSpec {
                hover: 1.05,
                press: 0.95,
                ms: 150.0,
                easing: theme::ease_out,
            },
            true,
            window,
            cx,
        );
        let fg = if active {
            hex(0xffffff)
        } else {
            hex(theme::BODY)
        };
        let el = div()
            .id(id)
            .group(SharedString::from(format!("{}-{}", id.0, id.1)))
            .when(!voting, crate::components::focus::keyboard_button)
            .px(px(12.))
            .py(px(4.))
            .text_size(px(theme::BODY_SIZE))
            .flex()
            .items_center()
            .gap(px(4.))
            .rounded(px(6.))
            .border_1()
            .border_color(if active { white(0.3) } else { white(0.1) })
            .bg(white(0.05))
            .text_color(fg)
            .transitions(|t| {
                t.bg(millis(200).with_easing(ease))
                    .border_color(millis(200).with_easing(ease))
            })
            .hover(|s| {
                s.bg(white(0.1))
                    .border_color(if active { white(0.3) } else { white(0.2) })
                    .text_color(hex(0xffffff))
            })
            .when(voting, |d| d.opacity(0.5))
            .cursor_pointer()
            .child(
                svg()
                    .path(icon(glyph))
                    .size(px(14.))
                    .text_color(fg)
                    .group_hover(format!("{}-{}", id.0, id.1), |s| {
                        s.text_color(hex(0xffffff))
                    }),
            )
            .child(label);
        let el = crate::components::grow::track(el, &grow);
        (crate::components::grow::scaled(el, s), running)
    }

    pub(super) fn render_reviews(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // the tab slides in from the left (200ms) and its items rise in (300ms)
        let since = now.duration_since(self.tab_shown_at).as_secs_f32();
        let tab_t = theme::ease((since / 0.2).min(1.0));
        let item_t = theme::cubic_bezier(0.0, 0.0, 0.58, 1.0, (since / 0.3).min(1.0));
        let mut animating = since < 0.3;
        let base = hex(0x444444);
        let mut column = div()
            .relative()
            .left(px(-10. * (1.0 - tab_t)))
            .when(tab_t < 1.0, |d| d.opacity(tab_t))
            .flex()
            .flex_col();
        // a kept profile's reviews stay while they load again
        if self.reviews_loading && self.reviews.is_empty() {
            column = column.gap(px(32.)).children((0..3).map(|_| {
                div()
                    .pb(px(16.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(skeleton(Some(24.), 24., 4., self.started, base))
                            .child(skeleton(Some(140.), 16., 4., self.started, base)),
                    )
                    .child(skeleton(Some(56.), 22., 6., self.started, base))
                    .child(skeleton(None, 14., 4., self.started, base))
                    .child(skeleton(None, 14., 4., self.started, base))
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(skeleton(Some(52.), 32., 6., self.started, base))
                            .child(skeleton(Some(52.), 32., 6., self.started, base)),
                    )
                    .child(div().h(px(1.)).bg(theme::border()))
            }));
        } else if self.reviews.is_empty() {
            column = column.child(
                div()
                    .py(px(32.))
                    .px(px(16.))
                    .flex()
                    .justify_center()
                    .text_color(white(0.6))
                    // t("no_reviews", "No reviews yet"): no locale has the key
                    .child(app::i18n().t_or("user_profile.no_reviews", "No reviews yet")),
            );
        } else {
            let me = app::user_details()
                .and_then(|u| u.get("id").and_then(Value::as_str).map(str::to_string));
            let language = app::i18n().language().to_string();
            for review in &mut self.reviews {
                review.parse(&language, me.as_deref());
            }
            // the reviews within a screen of the viewport are built; the
            // others are boxes of their last height (an estimate until drawn)
            let view_top = self.scroll.offset(now);
            let view_h = self.scroll.viewport_height().max(800.0);
            let (near_from, near_to) = (view_top - view_h, view_top + 2.0 * view_h);
            let mut y = self.reviews_top.get().unwrap_or(0.0);
            let mut items = Vec::new();
            self.review_text_seen.clear();
            for (i, review) in self.reviews.iter().enumerate() {
                let measured = review.height.get();
                let h = if measured > 0.0 {
                    measured
                } else {
                    ESTIMATED_HEIGHT
                };
                let top = y;
                y += h + REVIEW_GAP;
                let Some(parsed) = review.parsed.as_ref() else {
                    continue;
                };
                if top + h < near_from || top > near_to {
                    items.push(div().h(px(h)).flex_none().into_any_element());
                    continue;
                }
                let r = &review.raw;
                let id = text(r, "id");
                let own = parsed.own;
                let content = &parsed.content;
                let original = parsed.original.as_ref();
                let seconds = num(r, "playTimeInSeconds");
                let created = hydra_core::library::parse_iso_millis(&text(r, "createdAt"))
                    .unwrap_or_default();
                let date =
                    hydra_i18n::date::format_distance(&language, created, app::now_ms(), true);
                let game = r.get("game").cloned().unwrap_or_default();
                if let Some(url) = game.get("iconUrl").and_then(Value::as_str) {
                    self.load_review_icon(review, &id, url, cx);
                }
                let score = num(r, "score") as i64;
                // the score's `title`
                let rating = rating_text(score);
                let voting = self.voting.contains(&id);
                let (up_btn, up_running) = self.vote_button(
                    ("review-up", i),
                    if review.has_upvoted {
                        "thumbs-up-fill"
                    } else {
                        "thumbs-up"
                    },
                    review.has_upvoted,
                    review.upvotes,
                    review.prev_upvotes,
                    review.up_changed,
                    voting,
                    now,
                    window,
                    cx,
                );
                let (down_btn, down_running) = self.vote_button(
                    ("review-down", i),
                    if review.has_downvoted {
                        "thumbs-down-fill"
                    } else {
                        "thumbs-down"
                    },
                    review.has_downvoted,
                    review.downvotes,
                    review.prev_downvotes,
                    review.down_changed,
                    voting,
                    now,
                    window,
                    cx,
                );
                animating |= up_running || down_running;
                let (up_id, down_id, delete_id, toggle_id) =
                    (id.clone(), id.clone(), id.clone(), id.clone());
                let game_path = super::game_details_path(&game);
                let translation_label = parsed.translation_label.clone();
                let show_original = review.show_original;
                let height = review.height.clone();
                let body = review_body(
                    &mut self.review_text,
                    &mut self.review_text_seen,
                    format!("body:{id}"),
                    content,
                    white(0.85),
                    cx,
                );
                let original_body = if show_original {
                    original.map(|lines| {
                        review_body(
                            &mut self.review_text,
                            &mut self.review_text_seen,
                            format!("original:{id}"),
                            lines,
                            white(0.85 * 0.6),
                            cx,
                        )
                    })
                } else {
                    None
                };
                items.push(
                    div()
                        .relative()
                        // its height, for the box it leaves when off screen
                        .child(
                            canvas(move |b, _, _| height.set(f32::from(b.size.height)), |_, _, _, _| {})
                                .absolute()
                                .inset_0(),
                        )
                        .top(px(20. * (1.0 - item_t)))
                        .when(item_t < 1.0, |d| d.opacity(item_t))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .pb(px(12.))
                                .flex()
                                .flex_col()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .flex()
                                        .items_start()
                                        .child(
                                            div()
                                                .flex_1()
                                                .flex()
                                                .items_center()
                                                .gap(px(8.))
                                                .child(div().size(px(24.)).flex_none().children(
                                                    review.icon.clone().map(|i| {
                                                        crate::components::cover::cover(i)
                                                    }),
                                                ))
                                                .child(
                                                    div()
                                                        .id(("review-game", i))
                                                        .map(crate::components::focus::keyboard_button)
                                                        .text_size(px(theme::BUTTON_SIZE))
                                                        .font_weight(FontWeight::BOLD)
                                                        .text_color(white(0.9))
                                                        .cursor_pointer()
                                                        .hover(|s| s.underline())
                                                        .on_click(cx.listener(
                                                            move |_, _, _, cx| {
                                                                cx.emit(NavEvent::Navigate(
                                                                    game_path.clone(),
                                                                ))
                                                            },
                                                        ))
                                                        .child(text(&game, "title")),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(theme::SMALL_SIZE))
                                                .text_color(white(0.6))
                                                .child(date),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .gap(px(4.))
                                        .child(crate::components::tooltip::attach(
                                            pill("star-lucide-fill", format!("{score}/5"))
                                                .id(("review-score", i)),
                                            format!("profile-review-score-{i}"),
                                            rating,
                                            crate::components::tooltip::Place::Top,
                                        ))
                                        .when(seconds > 0.0, |d| {
                                            d.child(pill(
                                                "clock-12",
                                                format!(
                                                    "{} {}",
                                                    tr("game_details.review_played_for"),
                                                    play_time(seconds, false)
                                                ),
                                            ))
                                        }),
                                ),
                        )
                        .child(body)
                        .children(translation_label.map(|label| {
                            div()
                                .pt(px(12.))
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .id(("review-original", i))
                                        .map(crate::components::focus::keyboard_button)
                                        .flex()
                                        .items_center()
                                        .gap(px(8.))
                                        .text_color(white(0.6))
                                        .transitions(|t| {
                                            t.text_color(millis(200).with_easing(ease))
                                        })
                                        .hover(|s| s.text_color(white(0.9)).underline())
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |page, _, _, cx| {
                                            if let Some(r) = page
                                                .reviews
                                                .iter_mut()
                                                .find(|r| text(&r.raw, "id") == toggle_id)
                                            {
                                                r.show_original = !r.show_original;
                                            }
                                            cx.notify();
                                        }))
                                        .child(
                                            svg()
                                                .path(icon("languages"))
                                                .size(px(13.))
                                                .text_color(white(0.6)),
                                        )
                                        .child(if show_original {
                                            tr("game_details.hide_original")
                                        } else {
                                            label.into()
                                        }),
                                )
                                .when(show_original, |d| {
                                    d.children(
                                        original_body.map(|body| div().pt(px(12.)).child(body)),
                                    )
                                })
                        }))
                        .child(
                            div()
                                .pt(px(16.))
                                .child(div().h(px(1.)).bg(white(0.1)))
                                .child(
                                    div()
                                        .pt(px(8.))
                                        .flex()
                                        .items_center()
                                        .child(
                                            div()
                                                .flex_1()
                                                .flex()
                                                .gap(px(8.))
                                                .child(up_btn.on_click(cx.listener(
                                                    move |page, _, _, cx| {
                                                        page.vote_review(up_id.clone(), true, cx)
                                                    },
                                                )))
                                                .child(down_btn.on_click(cx.listener(
                                                    move |page, _, _, cx| {
                                                        page.vote_review(down_id.clone(), false, cx)
                                                    },
                                                ))),
                                        )
                                        .when(own, |d| {
                                            d.child(
                                                div()
                                                    .id(("review-delete", i))
                                                    .map(crate::components::focus::keyboard_button)
                                                    .h(px(28.))
                                                    .px(px(11.))
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(6.))
                                                    .rounded(px(6.))
                                                    .bg(hex(theme::DANGER))
                                                    .hover(|s| s.bg(hex(0xb3203f)))
                                                    .cursor_pointer()
                                                    .text_size(px(theme::SMALL_SIZE))
                                                    .text_color(hex(theme::MUTED))
                                                    .on_click(cx.listener(move |page, _, _, cx| {
                                                        page.delete_review(delete_id.clone(), cx)
                                                    }))
                                                    .child(
                                                        svg()
                                                            .path(icon("trash-lucide-14"))
                                                            .size(px(14.))
                                                            .text_color(hex(theme::MUTED)),
                                                    )
                                                    .child(tr("user_profile.delete_review")),
                                            )
                                        }),
                                ),
                        )
                        .into_any_element(),
                );
            }
            let seen = &self.review_text_seen;
            self.review_text.retain(|key, _| seen.contains(key));
            // the column's top in the scrolled content (where the boxes start)
            let (top_cell, viewport_y) = (self.reviews_top.clone(), self.scroll.viewport_top());
            column = column.gap(px(REVIEW_GAP)).children(items).child(
                canvas(
                    move |b, _, _| {
                        top_cell.set(Some(f32::from(b.origin.y) - viewport_y + view_top))
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            );
        }
        if animating {
            window.request_animation_frame();
            crate::shell::animating();
        }
        column.into_any_element()
    }
}
