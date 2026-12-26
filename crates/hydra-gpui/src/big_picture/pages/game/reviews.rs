//! The game page's comments: "Comments", the review cards (avatar, name,
//! date, the review's HTML, the votes, the score and the play time) and
//! "Load more". Fetched as Big Picture asks for them
//! (`GET /games/{shop}/{id}/reviews?take=24&skip=`, no `sortBy`, no auth;
//! `hydra_core::reviews::fetch_reviews_page`).
//!
//! The votes: the counts change at once, then the main app's `vote_review`
//! (`PUT .../reviews/{id}/{upvote|downvote}`, a write that reaches the
//! review's author: never pressed in a test, and test mode refuses any
//! `/reviews` write in the API client); a failure puts the review back;
//! the review takes no other vote for 500ms after. "Load more" asks the
//! next page (`skip = page * 24`) and appends it; it shows while the last
//! page was full.
//!
//! Navigation: each card's votes are a horizontal group; a vote's up and
//! down go to the same vote of the card before / after (the first card's
//! up to the page's top target, the last card's down to "Load More" while
//! there is more), the like's left to the sidebar's Home.

use gpui::{
    AnyElement, FontWeight, ImageSource, IntoElement, ObjectFit, ParentElement, SharedString,
    Styled, StyledImage, Window, div, img, prelude::*, px,
};
use hydra_bp_data::description::{Inline, Node, collapse_line, description_sections};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_core::reviews::Review;

use super::super::library::art::{self, Made};
use super::super::library::hero::tight_line;
use crate::big_picture::components::button::{Button, Variant};
use crate::big_picture::components::{exact, icon, outline};
use crate::big_picture::nav::{
    self, Handler, elements::FocusItem, elements::Group, layout as nav_ids,
};
use crate::big_picture::theme;
use crate::theme::white;

pub const REGION_ID: &str = "game-comments";
pub const ACTION_ROWS_REGION_ID: &str = "game-comments-action-rows";
const LOAD_MORE_ID: &str = "game-comments-load-more";
const VOTE_BUSY_OPACITY: f32 = 0.5;

/// A vote's neighbours for its overrides.
struct Around<'a> {
    previous: Option<&'a str>,
    next: Option<&'a str>,
    has_more: bool,
    top: &'a FocusOverrideTarget,
}

/// The like's / dislike's navigation overrides.
fn vote_overrides(review_id: &str, up: bool, around: &Around) -> FocusOverrides {
    let vertical = |other: Option<&str>, fallback: FocusOverrideTarget| match other {
        Some(id) => nav::get_item_focus_target(&vote_id(id, up)),
        None => fallback,
    };
    let more = if around.has_more {
        nav::get_item_focus_target(LOAD_MORE_ID)
    } else {
        FocusOverrideTarget::Block
    };
    FocusOverrides::new()
        .with(
            FocusDirection::Up,
            vertical(around.previous, around.top.clone()),
        )
        .with(FocusDirection::Down, vertical(around.next, more))
        .with(
            FocusDirection::Left,
            if up {
                nav::get_item_focus_target(nav_ids::sidebar_item_ids::HOME)
            } else {
                nav::get_item_focus_target(&vote_id(review_id, true))
            },
        )
        .with(
            FocusDirection::Right,
            if up {
                nav::get_item_focus_target(&vote_id(review_id, false))
            } else {
                FocusOverrideTarget::Block
            },
        )
}

/// The review a notification leads to: the one it names, else the user's
/// own, else the first.
pub fn landing<'a>(
    list: &'a [Review],
    named: Option<&str>,
    me: Option<&str>,
) -> Option<&'a Review> {
    list.iter()
        .find(|r| Some(r.id.as_str()) == named)
        .or_else(|| list.iter().find(|r| Some(r.user.id.as_str()) == me))
        .or(list.first())
}

pub fn vote_id(review_id: &str, up: bool) -> String {
    format!(
        "game-comment-{review_id}-{}",
        if up { "upvote" } else { "downvote" }
    )
}

/// Reviews per page on Big Picture's game page.
const REVIEWS_PER_PAGE: usize = 24;

/// One page of `GET /games/{shop}/{id}/reviews?take=24&skip=` (no
/// `sortBy`, no auth), through the main window's fetcher (blocking: a
/// worker).
pub fn fetch(shop: &str, object_id: &str, skip: usize) -> Option<(Vec<Review>, i64)> {
    let page = hydra_core::reviews::fetch_reviews_page(
        &crate::app::api(),
        shop,
        object_id,
        REVIEWS_PER_PAGE,
        skip,
        None,
        None,
    )
    .ok()?;
    Some((page.reviews, page.total_count))
}

/// The current page, whether there is more, the loading flag and the
/// reviews being voted on.
#[derive(Default)]
pub struct More {
    pub page: usize,
    pub has_more: bool,
    pub loading: bool,
    pub voting: std::collections::HashSet<String>,
}

impl More {
    /// After the first page: more when it was full.
    pub fn first_page(len: usize) -> Self {
        More {
            has_more: len == REVIEWS_PER_PAGE,
            ..Default::default()
        }
    }
}

/// A vote on a review of the page `generation`'s reviews.
pub fn vote(
    generation: u64,
    shop: String,
    object_id: String,
    review_id: String,
    up: bool,
    cx: &mut gpui::App,
) {
    if !crate::app::api().is_logged_in() {
        crate::services::auth::sign_in(cx);
        return;
    }
    let original = super::with_page_route(cx, generation, |data| {
        if data.reviews_more.voting.contains(&review_id) {
            return None;
        }
        let (list, _) = data.reviews.as_mut()?;
        let review = list.iter_mut().find(|r| r.id == review_id)?;
        let original = review.votes.clone();
        review.votes = hydra_core::reviews::toggle_review_vote(&original, up);
        data.reviews_more.voting.insert(review_id.clone());
        Some(original)
    })
    .flatten();
    let Some(original) = original else { return };
    let api = crate::app::api();
    crate::ui_thread::spawn(
        "bp-review-vote",
        {
            let review_id = review_id.clone();
            move || hydra_core::reviews::vote_review(&api, &shop, &object_id, &review_id, up)
        },
        move |result, cx| {
            match result {
                Ok(body) => {
                    if let Some((upvotes, downvotes)) = hydra_core::reviews::vote_counts(&body) {
                        super::with_page(cx, generation, |data| {
                            if let Some((list, _)) = data.reviews.as_mut()
                                && let Some(review) = list.iter_mut().find(|r| r.id == review_id)
                            {
                                review.votes.upvotes = upvotes;
                                review.votes.downvotes = downvotes;
                            }
                        });
                    }
                }
                Err(error) => {
                    log::error!(
                        "Failed to {} review: {error}",
                        hydra_core::reviews::vote_kind(up)
                    );
                    super::with_page(cx, generation, |data| {
                        if let Some((list, _)) = data.reviews.as_mut()
                            && let Some(review) = list.iter_mut().find(|r| r.id == review_id)
                        {
                            review.votes = original;
                        }
                    });
                    crate::big_picture::components::toast::show_error(
                        crate::app::tr("game_details.vote_failed"),
                        hydra_bp_data::toast::ToastOptions::default(),
                        cx,
                    );
                }
            }
            // 500ms later: the review takes votes again
            let id = review_id.clone();
            cx.spawn(async move |cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(500))
                    .await;
                let _ = cx.update(|cx| {
                    super::with_page(cx, generation, |data| {
                        data.reviews_more.voting.remove(&id);
                    })
                });
            })
            .detach();
        },
    );
}

/// Loads the next page and appends it.
pub fn load_more(generation: u64, shop: String, object_id: String, cx: &mut gpui::App) {
    let next = super::with_page_route(cx, generation, |data| {
        let more = &mut data.reviews_more;
        if more.loading || !more.has_more {
            return None;
        }
        more.loading = true;
        Some(more.page + 1)
    })
    .flatten();
    let Some(next) = next else { return };
    crate::ui_thread::spawn(
        "bp-game-reviews-more",
        move || fetch(&shop, &object_id, next * REVIEWS_PER_PAGE),
        move |page, cx| {
            super::with_page(cx, generation, |data| {
                data.reviews_more.loading = false;
                // a failed page leaves the list and the page as they were
                let Some((items, total)) = page else { return };
                data.reviews_more.page = next;
                data.reviews_more.has_more = items.len() == REVIEWS_PER_PAGE;
                if let Some((list, count)) = data.reviews.as_mut() {
                    list.extend(items);
                    *count = total;
                }
            });
        },
    );
}

pub fn render(
    reviews: &[Review],
    total: i64,
    more: &More,
    on_vote: &dyn Fn(&str, bool) -> Handler,
    on_load_more: Handler,
    top: &FocusOverrideTarget,
    window: &mut Window,
) -> AnyElement {
    let language = crate::app::i18n().language().to_string();
    let now = chrono::Utc::now().timestamp_millis();
    let header = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .pb(px(16.))
        .child(
            tight_line(24., 24.)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::text())
                .child(exact("Comments")),
        )
        .child(
            tight_line(18., 18.)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::text_secondary())
                .child(total.to_string()),
        );
    let body = if reviews.is_empty() {
        div()
            .py(px(24.))
            .child(
                div()
                    .w_full()
                    .text_center()
                    .text_size(px(16.))
                    .line_height(px(24.))
                    .text_color(theme::text_secondary())
                    .child(exact("No comments yet")),
            )
            .into_any_element()
    } else {
        let scale = window.scale_factor();
        Group::vertical(REGION_ID).scope(|| {
            let feed = Group::vertical(ACTION_ROWS_REGION_ID).scope(|| {
                let cards: Vec<AnyElement> = reviews
                    .iter()
                    .enumerate()
                    .map(|(index, review)| {
                        let around = Around {
                            previous: index
                                .checked_sub(1)
                                .and_then(|i| reviews.get(i))
                                .map(|r| r.id.as_str()),
                            next: reviews.get(index + 1).map(|r| r.id.as_str()),
                            has_more: more.has_more,
                            top,
                        };
                        let busy = more.voting.contains(&review.id);
                        card(review, &language, now, scale, on_vote, &around, busy)
                    })
                    .collect();
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .w_full()
                    .child(nav::elements::region_probe(ACTION_ROWS_REGION_ID))
                    .children(cards)
                    .into_any_element()
            });
            let _ = total;
            let more = more.has_more.then(|| {
                div().flex().justify_center().pt(px(8.)).child(
                    Button::new(LOAD_MORE_ID, exact("Load More"))
                        .variant(Variant::Rounded)
                        .loading(more.loading)
                        .disabled(more.loading)
                        .navigation_overrides(
                            FocusOverrides::new()
                                .with(
                                    FocusDirection::Up,
                                    FocusOverrideTarget::Region {
                                        region_id: ACTION_ROWS_REGION_ID.to_string(),
                                        entry_direction: Some(FocusDirection::Up),
                                        initial_focus_id: None,
                                        prefer_remembered_focus: Some(true),
                                    },
                                )
                                .with(FocusDirection::Down, FocusOverrideTarget::Block)
                                .with(
                                    FocusDirection::Left,
                                    nav::get_item_focus_target(nav_ids::sidebar_item_ids::HOME),
                                )
                                .with(FocusDirection::Right, FocusOverrideTarget::Block),
                        )
                        .on_click(on_load_more.clone())
                        .render(window),
                )
            });
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .w_full()
                .child(nav::elements::region_probe(REGION_ID))
                .child(feed)
                .children(more)
                .into_any_element()
        })
    };
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .w_full()
        .child(header)
        .child(body)
        .into_any_element()
}

fn card(
    review: &Review,
    language: &str,
    now: i64,
    scale: f32,
    on_vote: &dyn Fn(&str, bool) -> Handler,
    around: &Around,
    busy: bool,
) -> AnyElement {
    let name = if review.user.display_name.is_empty() {
        "Anonymous".to_string()
    } else {
        review.user.display_name.clone()
    };
    let avatar_px = (40. * scale).round() as u32;
    let avatar = match review
        .user
        .profile_image_url
        .as_deref()
        .filter(|u| !u.is_empty())
    {
        Some(src) => {
            let art = art::picture(
                &format!("bp-review-avatar:{avatar_px}:{src}"),
                src,
                move |image| Made::from(art::cover_fill(&image, avatar_px, avatar_px)),
            );
            div()
                .flex_none()
                .size(px(40.))
                .rounded(px(6.))
                .children(art.image().map(|image| {
                    img(ImageSource::Render(image))
                        .size_full()
                        .rounded(px(6.))
                        .object_fit(ObjectFit::Fill)
                }))
        }
        None => div()
            .flex_none()
            .size(px(40.))
            .rounded(px(6.))
            .flex()
            .items_center()
            .justify_center()
            .bg(white(0.08))
            .child(icon("user", 20., theme::text_secondary())),
    };
    let created = chrono::DateTime::parse_from_rfc3339(&review.created_at)
        .map(|d| d.timestamp_millis())
        .unwrap_or(now);
    let date = hydra_bp_data::format::format_distance(language, created, now, true);
    let header = div()
        .flex()
        .items_start()
        .justify_between()
        .gap(px(16.))
        .w_full()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(16.))
                .w_full()
                .min_w_0()
                .child(avatar)
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .items_center()
                        .justify_between()
                        .gap(px(16.))
                        .min_w_0()
                        .text_size(px(16.))
                        .line_height(px(17.6))
                        .child(
                            div()
                                .min_w_0()
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::text())
                                .child(name),
                        )
                        .child(
                            div()
                                .flex_none()
                                .whitespace_nowrap()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme::text_secondary())
                                .child(date),
                        ),
                ),
        );

    let vote = |up: bool| {
        let id = vote_id(&review.id, up);
        let active = if up {
            review.votes.has_upvoted
        } else {
            review.votes.has_downvoted
        };
        let count = if up {
            review.votes.upvotes
        } else {
            review.votes.downvotes
        };
        let focused = nav::is_focused(&id);
        let lit = focused || active;
        let name = match (up, active) {
            (true, true) => "thumbs-up-fill",
            (true, false) => "thumbs-up",
            (false, true) => "thumbs-down-fill",
            (false, false) => "thumbs-down",
        };
        let color = if lit {
            theme::text()
        } else {
            theme::text_secondary()
        };
        let press = on_vote(&review.id, up);
        FocusItem::new(id.clone())
            .navigation_overrides(vote_overrides(&review.id, up, around))
            // the vote: a write, never pressed in a test
            .primary(press.clone())
            .on_click(press)
            .wrap(
                div()
                    .id(SharedString::from(id.clone()))
                    .relative()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .px(px(8.))
                    .py(px(6.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .text_color(color)
                    .when(busy, |d| d.opacity(VOTE_BUSY_OPACITY))
                    .when(focused, |d| d.bg(white(0.1)))
                    .hover(|s| s.bg(white(0.1)))
                    .child(icon(name, 20., color))
                    .child(
                        tight_line(16., 16.)
                            .font_weight(FontWeight::MEDIUM)
                            .child(count.to_string()),
                    )
                    .when(nav::is_focus_visible(&id), |d| {
                        d.child(outline(2., 4., 8., white(1.)))
                    }),
            )
    };
    let played = review
        .play_time_in_seconds
        .filter(|s| *s > 0.)
        .map(|seconds| {
            let label = hydra_bp_data::format::play_time_label(language, seconds);
            let count: hydra_i18n::Arg = match label.formatted_count {
                Some(text) => text.into(),
                None => label.count.into(),
            };
            let time = crate::app::tr_count(
                &format!("big_picture.{}", label.key),
                label.count,
                &[("count", count)],
            );
            crate::app::tr_with(
                "big_picture.game_review_played_for",
                &[("time", time.to_string().into())],
            )
        })
        .unwrap_or_else(|| crate::app::tr("big_picture.game_review_rating_only"));
    // the votes' horizontal group
    let group_id = format!("game-comment-{}-feedback", review.id);
    let bottom = Group::horizontal(group_id.clone()).generated().scope(|| {
        div()
            .relative()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.))
            .pt(px(10.))
            .pb(px(10.))
            .pr(px(16.))
            .pl(px(8.))
            .rounded_b(px(12.))
            .bg(theme::secondary())
            .child(nav::elements::region_probe(&group_id))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .child(vote(true))
                    .child(vote(false)),
            )
            .child(
                div().flex().items_center().justify_end().min_w_0().child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .min_w_0()
                        .text_size(px(15.))
                        .line_height(px(18.))
                        .text_color(theme::text_secondary())
                        // the filled star
                        .child(icon("star-fill", 20., theme::text_secondary()))
                        .child(
                            div()
                                .text_color(theme::text())
                                .child(format!("{}/5", review.score)),
                        )
                        .child(div().child(played)),
                ),
            )
            .into_any_element()
    });
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .p(px(16.))
                .rounded_t(px(12.))
                .bg(theme::secondary())
                .child(header)
                .child(review_body(&review.html)),
        )
        .child(bottom)
        .into_any_element()
}

/// The review's body: 16px, line height 1.5, paragraphs 16px apart.
fn review_body(html: &str) -> AnyElement {
    let html = hydra_core::html_sanitizer::sanitize_html(html);
    let html = html.as_str();
    let mut paragraphs: Vec<Vec<Inline>> = Vec::new();
    fn walk(nodes: &[Node], out: &mut Vec<Vec<Inline>>) {
        for node in nodes {
            match node {
                Node::Inline(line) => out.push(line.clone()),
                Node::Block { children, .. } => walk(children, out),
                _ => {}
            }
        }
    }
    for section in description_sections(html) {
        walk(&section, &mut paragraphs);
    }
    let texts: Vec<String> = paragraphs
        .into_iter()
        .map(|line| {
            collapse_line(&line)
                .into_iter()
                .map(|i| match i {
                    Inline::Text { text, .. } => text,
                    Inline::Break => "\n".into(),
                })
                .collect()
        })
        .collect();
    // 16px between paragraphs: an empty <p> has no line, its margin
    // collapses with its neighbours' (one 16px gap however many there are),
    // and a trailing one still adds its 16px at the end
    let mut children: Vec<AnyElement> = Vec::new();
    let empties = top_level_paragraphs(html);
    let non_empty = empties.iter().filter(|e| !**e).count();
    if non_empty == texts.len() && !empties.is_empty() {
        let mut texts = texts.into_iter();
        let mut pending = false;
        for (index, empty) in empties.into_iter().enumerate() {
            if index > 0 {
                pending = true;
            }
            if empty {
                continue;
            }
            if pending {
                children.push(div().h(px(16.)).into_any_element());
                pending = false;
            }
            if let Some(text) = texts.next() {
                children.push(div().min_w_0().child(text).into_any_element());
            }
        }
        if pending {
            children.push(div().h(px(16.)).into_any_element());
        }
    } else {
        for (index, text) in texts.into_iter().enumerate() {
            if index > 0 {
                children.push(div().h(px(16.)).into_any_element());
            }
            children.push(div().min_w_0().child(text).into_any_element());
        }
    }
    div()
        .flex()
        .flex_col()
        .text_size(px(16.))
        .line_height(px(24.))
        .text_color(theme::text())
        .children(children)
        .into_any_element()
}

/// The review's top-level `<p>` elements in order, true for an empty one
/// (no text once the tags are out). Empty when the HTML has other blocks.
fn top_level_paragraphs(html: &str) -> Vec<bool> {
    let mut out = Vec::new();
    let mut rest = html.trim();
    while !rest.is_empty() {
        let Some(after) = rest.strip_prefix("<p") else {
            return Vec::new();
        };
        if !after.starts_with('>') && !after.starts_with(' ') {
            return Vec::new();
        }
        let Some(close) = after.find("</p>") else {
            return Vec::new();
        };
        let inner = &after[after.find('>').map_or(0, |i| i + 1).min(close)..close];
        let mut text = String::new();
        let mut in_tag = false;
        for c in inner.chars() {
            match c {
                '<' => in_tag = true,
                '>' => in_tag = false,
                c if !in_tag => text.push(c),
                _ => {}
            }
        }
        let has_break = inner.contains("<br");
        out.push(text.trim().is_empty() && !has_break);
        rest = after[close + 4..].trim_start();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notification_leads_to_the_named_review_then_the_own_then_the_first() {
        let review = |id: &str, author: &str| Review {
            id: id.into(),
            user: hydra_core::reviews::Author {
                id: author.into(),
                ..Default::default()
            },
            ..Default::default()
        };
        let list = [review("a", "ana"), review("b", "ben"), review("c", "me")];
        let landed = |named, me| landing(&list, named, me).map(|r| r.id.as_str());
        assert_eq!(landed(Some("b"), Some("me")), Some("b"));
        assert_eq!(landed(Some("not loaded"), Some("me")), Some("c"));
        assert_eq!(landed(None, Some("eve")), Some("a"));
        assert!(landing(&[], None, None).is_none());
    }
}
