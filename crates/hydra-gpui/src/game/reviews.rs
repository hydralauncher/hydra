//! The reviews section of the game page: the form (the editor with its bold /
//! italic / underline marks, the stars, the playtime gate), the sort options,
//! the list with votes (the number roll and the scale pulse), your own
//! review's removal, blocked users' reviews, translations, and the reply
//! threads (view all, load more, hide, the composer, reply votes and
//! removal). API calls live in `hydra_core::reviews`.
//!
//! The section is `ReviewsState` (its state, requests and drawing) hosted by
//! a page through [`ReviewsHost`]: the game page, and the recompilation page
//! with its port's slug (`recompilationSlug`). The review prompt, the
//! playtime and the first load stay the game page's.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement,
    MotionDurationExt, ParentElement, SharedString, StatefulInteractiveElement, Styled, Window,
    div, img, millis, prelude::*, px, svg,
};
use hydra_core::reviews::{self as api, Reply, Review, Votes};

use super::widgets::outline_button;
use super::{GamePage, rich};
use crate::app;
use crate::assets::icon;
use crate::components::rich_editor::{self, RichEditor, RichEditorEvent};
use crate::components::selectable_text::SelectableText;
use crate::components::title_tip;
use crate::components::tooltip::{self, Place};
use crate::components::{ButtonTheme, button, toast};
use crate::theme::{self, Tween, black, ease, hex, white};
use crate::ui_thread;

/// Votes stay locked this long after the request settles.
const VOTE_FEEDBACK: Duration = Duration::from_millis(500);
pub const REVIEW_MIN_PLAYTIME_IN_MS: f64 = 60.0 * 60.0 * 1000.0;
/// The vote count's roll and the button's pulse.
const ROLL_MS: f32 = 400.0;
const PULSE_MS: f32 = 300.0;

const COLLAPSED_REVIEW_ROWS: usize = 10;
const COLLAPSED_REVIEW_BYTES: usize = 1200;

thread_local! {
    /// The review check's last answer per game and user, so a revisit shows
    /// the right state before the check returns.
    static STATUS_CACHE: RefCell<HashMap<String, bool>> = RefCell::new(HashMap::new());
}

/// A review's or a reply's text, parsed once.
pub struct Parsed {
    pub lines: Vec<rich::Line>,
    pub original: Option<Vec<rich::Line>>,
    pub translated_from: Option<SharedString>,
    pub long: bool,
    pub playtime: Option<SharedString>,
}

fn translated_label(detected: Option<&str>, i18n: &hydra_i18n::I18n) -> SharedString {
    i18n.t_with(
        "game_details.show_original_translated_from",
        &[(
            "language",
            hydra_i18n::names::language_display_name(detected, i18n.language()).into(),
        )],
    )
    .into()
}

impl Parsed {
    fn text(
        html: &str,
        translations: &[(String, String)],
        detected: Option<&str>,
        own: bool,
        i18n: &hydra_i18n::I18n,
    ) -> Self {
        let translation = api::translation(translations, detected, i18n.language(), own);
        let lines = rich::review(translation.unwrap_or(html));
        Parsed {
            long: lines
                .iter()
                .map(|line| match line {
                    rich::Line::Paragraph(r) | rich::Line::Bullet(r) => r.text.split('\n').count(),
                })
                .sum::<usize>()
                > COLLAPSED_REVIEW_ROWS
                || html.len() > COLLAPSED_REVIEW_BYTES,
            lines,
            original: translation.map(|_| rich::review(html)),
            translated_from: translation.map(|_| translated_label(detected, i18n)),
            playtime: None,
        }
    }

    fn review(review: &Review, own: bool, i18n: &hydra_i18n::I18n) -> Self {
        let mut parsed = Parsed::text(
            &review.html,
            &review.translations,
            review.detected_language.as_deref(),
            own,
            i18n,
        );
        // the reviewer's playtime (seconds): minutes under two hours, else hours
        parsed.playtime = review.play_time_in_seconds.filter(|s| *s > 0.0).map(|s| {
            let minutes = s / 60.0;
            if minutes < 120.0 {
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
            }
            .into()
        });
        parsed
    }

    fn reply(reply: &Reply, own: bool, i18n: &hydra_i18n::I18n) -> Self {
        Parsed::text(
            &reply.html,
            &reply.translations,
            reply.detected_language.as_deref(),
            own,
            i18n,
        )
    }
}

/// A vote count's roll (the old number leaves, the new one comes in).
#[derive(Default, Clone)]
pub struct Roll {
    prev: i64,
    started: Option<Instant>,
    increasing: bool,
}

/// One review's thread: its replies and their state.
#[derive(Default)]
pub struct Thread {
    replies: Vec<Reply>,
    total: i64,
    expanded: bool,
    hidden: bool,
    loading: bool,
    server_loaded: usize,
    voting: HashSet<String>,
    show_original: HashSet<String>,
    /// The vote buttons' pulse, by reply id (up, down).
    pulses: HashMap<String, (Option<Instant>, Option<Instant>)>,
    submitting: bool,
    parsed: HashMap<String, Rc<Parsed>>,
}

impl Thread {
    /// The replies on screen: all when expanded, the first five otherwise,
    /// none when hidden.
    fn displayed(&self) -> &[Reply] {
        if self.hidden {
            &[]
        } else if self.expanded {
            &self.replies
        } else {
            &self.replies[..self.replies.len().min(api::REPLIES_PREVIEW_LIMIT)]
        }
    }
}

/// What the list keeps per review besides the review itself.
#[derive(Default)]
pub struct Extra {
    blocked_visible: bool,
    voting: bool,
    up: Roll,
    down: Roll,
    up_pulse: Option<Instant>,
    down_pulse: Option<Instant>,
    thread: Thread,
}

/// The review form: the editor, the score, the stars' hover.
pub struct Form {
    editor: Entity<RichEditor>,
    score: i64,
    stars: [Tween; 5],
    _sub: gpui::Subscription,
}

#[derive(Default)]
pub struct ReviewsState {
    pub list: Vec<Review>,
    pub total: i64,
    pub sort: &'static str,
    pub page: usize,
    pub loading: bool,
    pub request: u64,
    pub expanded: HashSet<String>,
    pub show_original: HashSet<String>,
    pub has_more: bool,
    /// Parsed bodies by review id (markdown parsing stays out of the frame).
    pub parsed: HashMap<String, Rc<Parsed>>,
    pub extra: HashMap<String, Extra>,
    /// Bumped on navigation, so late answers are dropped.
    pub generation: u64,
    pub user_id: Option<String>,
    /// The game's playtime for the gate (library, or the removed record).
    pub play_time: f64,
    pub has_reviewed: bool,
    pub checking: bool,
    pub submitting: bool,
    /// The review whose reply composer is open (one at a time).
    pub open_composer: Option<String>,
    pub form: Option<Form>,
    pub composer: Option<(Entity<RichEditor>, gpui::Subscription)>,
    /// The list dims to 0.5 while a re-sort loads (0.2s).
    pub dim: Option<Tween>,
    /// The review prompt fades in once the check answered (0.2s).
    pub prompt_fade: Option<Tween>,
    /// The prompt's Yes or Later dismissed it for this visit.
    pub prompt_dismissed: bool,
    /// The review was posted: the form starts over on its next frame.
    pub form_reset_pending: bool,
    /// A composer just opened: it takes the focus on its first frame.
    pub focus_composer: bool,
    /// reviews_open ran (the user, the gate, the check).
    pub opened: bool,
    /// The reviewed game (set when the host opens the section).
    pub shop: String,
    pub object_id: String,
    /// A recompilation port's reviews (`recompilationSlug`).
    pub recompilation_slug: Option<String>,
    pub selectable: HashMap<String, SelectableText>,
    pub selectable_seen: HashSet<String>,
}

/// A page that hosts the reviews section.
pub(crate) trait ReviewsHost:
    gpui::EventEmitter<crate::nav::NavEvent> + Sized + 'static
{
    fn reviews(&mut self) -> &mut ReviewsState;
    /// The host asks for a page of reviews (the first one on `reset`); the
    /// answer goes to `ReviewsState::on_reviews_page` (or
    /// `reviews_set_loading(false)`).
    fn reload_reviews(&mut self, reset: bool, cx: &mut Context<Self>);
}

/// What drawing the section borrows from its host: the page's image cache
/// (avatars and banners), its lazy parts (the game page's; none elsewhere)
/// and its animation frame request.
pub(crate) struct Frame<'a> {
    pub images: &'a mut super::media::PageImages,
    pub lazy: Option<&'a mut super::lazy::LazyParts>,
    pub needs_frame: &'a mut bool,
}

fn tr(key: &str) -> SharedString {
    app::i18n().t(key).into()
}

/// The review check cache's key (the slug last).
fn status_identity(
    shop: &str,
    object_id: &str,
    user_id: Option<&str>,
    recompilation_slug: Option<&str>,
) -> String {
    format!(
        "{shop}:{object_id}:{}:{}",
        user_id.unwrap_or_default(),
        recompilation_slug.unwrap_or_default()
    )
}

fn now_ms() -> i64 {
    app::now_ms()
}

const REVIEW_PROMPT_DISMISSED_STORAGE_KEY: &str = "reviewPromptDismissedAt";
const REVIEW_PROMPT_DISMISS_MS: i64 = 7 * 24 * 60 * 60 * 1000;

static REVIEW_PROMPT_DISMISSED_AT: std::sync::LazyLock<std::sync::atomic::AtomicI64> =
    std::sync::LazyLock::new(|| {
        app::storage_get(REVIEW_PROMPT_DISMISSED_STORAGE_KEY)
            .and_then(|v| v.trim_matches('"').parse::<i64>().ok())
            .unwrap_or_default()
            .into()
    });

/// The prompt's "Maybe later" holds for 7 days.
fn review_prompt_dismissed() -> bool {
    let at = REVIEW_PROMPT_DISMISSED_AT.load(std::sync::atomic::Ordering::Relaxed);
    now_ms() - at < REVIEW_PROMPT_DISMISS_MS
}

/// A number in compact notation, one fraction digit.
pub fn format_compact(value: i64) -> String {
    let i18n = app::i18n();
    let abs = value.unsigned_abs() as f64;
    if abs < 1000.0 {
        return i18n.format_number(value as f64);
    }
    let (divisor, suffix) = if abs < 1e6 {
        (1e3, "K")
    } else if abs < 1e9 {
        (1e6, "M")
    } else {
        (1e9, "B")
    };
    let scaled = (value as f64 / divisor * 10.0).round() / 10.0;
    let text = if scaled.fract() == 0.0 {
        i18n.format_number(scaled)
    } else {
        let whole = i18n.format_number(scaled.trunc());
        let decimal = i18n.format_number(0.5).chars().nth(1).unwrap_or('.');
        format!(
            "{whole}{decimal}{}",
            ((scaled.fract().abs() * 10.0).round() as i64)
        )
    };
    format!("{text}{suffix}")
}

fn rating_text(score: usize) -> SharedString {
    app::tr(match score {
        1 => "game_details.rating_very_negative",
        2 => "game_details.rating_negative",
        3 => "game_details.rating_neutral",
        4 => "game_details.rating_positive",
        _ => "game_details.rating_very_positive",
    })
}

/// The signed-in user's id (none signed out).
fn current_user_id() -> Option<String> {
    app::user_details()
        .and_then(|u| {
            u.get("id")
                .and_then(serde_json::Value::as_str)
                .map(str::to_string)
        })
        .filter(|_| app::api().is_logged_in())
}

// ---- state and requests -------------------------------------------------------

impl ReviewsState {
    fn reviews_locked(&self) -> bool {
        // HYDRA_DEV_REVIEW_FORM=1: the form without the playtime gate, to
        // check the editor (nothing is sent unless Submit is pressed)
        if std::env::var_os("HYDRA_DEV_REVIEW_FORM").is_some() {
            return false;
        }
        self.user_id.is_none() || self.play_time < REVIEW_MIN_PLAYTIME_IN_MS
    }

    fn reviews_can_reply(&self) -> bool {
        self.user_id.is_some() && (self.play_time >= REVIEW_MIN_PLAYTIME_IN_MS || self.has_reviewed)
    }

    /// Whether the user reviewed the game: `/reviews/check` for signed-in
    /// users.
    pub(crate) fn reviews_check_status<H: ReviewsHost>(&mut self, cx: &mut Context<H>) {
        let Some(user_id) = self.user_id.clone() else {
            self.has_reviewed = false;
            self.checking = false;
            return;
        };
        let (shop, object_id) = (self.shop.clone(), self.object_id.clone());
        let slug = self.recompilation_slug.clone();
        let identity = status_identity(&shop, &object_id, Some(&user_id), slug.as_deref());
        let cached = STATUS_CACHE.with(|c| c.borrow().get(&identity).copied());
        self.has_reviewed = cached.unwrap_or(false);
        self.checking = cached.is_none();
        let generation = self.generation;
        let api = app::api();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "review-check",
            move || api::has_reviewed(&api, &shop, &object_id, slug.as_deref()),
            move |result, cx| {
                let has_reviewed = match result {
                    Ok(value) => {
                        STATUS_CACHE.with(|c| c.borrow_mut().insert(identity, value));
                        value
                    }
                    Err(error) => {
                        log::error!(target: "renderer", "Failed to check user review: {error}");
                        false
                    }
                };
                let _ = weak.update(cx, |page, cx| {
                    if page.reviews().generation == generation {
                        page.reviews().reviews_set_has_reviewed(has_reviewed);
                        cx.notify();
                    }
                });
            },
        );
    }

    /// Records whether the user reviewed the game, in the cache too.
    fn reviews_set_has_reviewed(&mut self, value: bool) {
        let identity = status_identity(
            &self.shop,
            &self.object_id,
            self.user_id.as_deref(),
            self.recompilation_slug.as_deref(),
        );
        STATUS_CACHE.with(|c| c.borrow_mut().insert(identity, value));
        self.has_reviewed = value;
        self.checking = false;
        if value && let Some(form) = self.form.as_mut() {
            form.score = 0;
        }
        self.form_reset_pending = value;
    }

    /// A page of reviews arrived: parse them, set up their threads.
    pub(crate) fn on_reviews_page(&mut self, page: api::ReviewPage, reset: bool) {
        let i18n = app::i18n();
        let user = self.user_id.clone().or_else(current_user_id);
        let count = page.reviews.len();
        for review in &page.reviews {
            let own = user.as_deref() == Some(review.user.id.as_str());
            self.parsed.insert(
                review.id.clone(),
                Rc::new(Parsed::review(review, own, &i18n)),
            );
            let mut thread = Thread {
                replies: review.answers.clone(),
                total: review.answer_count,
                ..Default::default()
            };
            for reply in &review.answers {
                let own = user.as_deref() == Some(reply.user.id.as_str());
                thread
                    .parsed
                    .insert(reply.id.clone(), Rc::new(Parsed::reply(reply, own, &i18n)));
            }
            self.extra.insert(
                review.id.clone(),
                Extra {
                    up: Roll {
                        prev: review.votes.upvotes,
                        ..Default::default()
                    },
                    down: Roll {
                        prev: review.votes.downvotes,
                        ..Default::default()
                    },
                    thread,
                    ..Default::default()
                },
            );
        }
        if reset {
            self.list = page.reviews;
            self.page = 0;
            self.total = page.total_count;
        } else {
            for review in page.reviews {
                if !self.list.iter().any(|r| r.id == review.id) {
                    self.list.push(review);
                }
            }
        }
        self.has_more = count == api::REVIEWS_PAGE_SIZE;
        self.reviews_set_loading(false);
    }

    pub(crate) fn reviews_set_loading(&mut self, loading: bool) {
        self.loading = loading;
        // opacity 0.5 while a re-sort loads (transition 0.2s)
        let target = if loading && !self.list.is_empty() {
            1.0
        } else {
            0.0
        };
        let dim = self.dim.get_or_insert_with(|| Tween::new(0.0, 200.0, ease));
        dim.set(target, Instant::now());
    }

    /// The sort changed: the host loads the first page again (true).
    fn reviews_change_sort(&mut self, sort: &'static str) -> bool {
        if self.sort == sort {
            return false;
        }
        self.sort = sort;
        self.page = 0;
        self.has_more = true;
        true
    }

    /// A vote on a review: optimistic, rolled back on failure, locked for
    /// 500ms after the request.
    fn reviews_vote<H: ReviewsHost>(&mut self, id: String, up: bool, cx: &mut Context<H>) {
        if self.user_id.is_none() {
            // the vote needs auth: signed out it fails at once
            toast::error(app::tr("game_details.vote_failed"), cx);
            return;
        }
        let Some(review) = self.list.iter().find(|r| r.id == id) else {
            return;
        };
        if self.extra.get(&id).is_some_and(|e| e.voting) {
            return;
        }
        let original = review.votes.clone();
        let next = api::toggle_review_vote(&original, up);
        self.reviews_apply_votes(&id, next);
        if let Some(extra) = self.extra.get_mut(&id) {
            extra.voting = true;
        }
        let (shop, object_id) = (self.shop.clone(), self.object_id.clone());
        let generation = self.generation;
        let api = app::api();
        let weak = cx.entity().downgrade();
        let vote_id = id.clone();
        ui_thread::spawn(
            "review-vote",
            move || api::vote_review(&api, &shop, &object_id, &vote_id, up),
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if page.reviews().generation != generation {
                        return;
                    }
                    if let Err(error) = result {
                        log::error!(target: "renderer", "Failed to {} review: {error}", api::vote_kind(up));
                        page.reviews().reviews_apply_votes(&id, original);
                        toast::error(app::tr("game_details.vote_failed"), cx);
                    }
                    cx.notify();
                    cx.spawn(async move |page, cx| {
                        cx.background_executor().timer(VOTE_FEEDBACK).await;
                        let _ = page.update(cx, |page, cx| {
                            if page.reviews().generation == generation
                                && let Some(extra) = page.reviews().extra.get_mut(&id)
                            {
                                extra.voting = false;
                                cx.notify();
                            }
                        });
                    })
                    .detach();
                });
            },
        );
        cx.notify();
    }

    /// New vote counts: the changed count rolls from its previous value, and
    /// a vote turning on pulses its button.
    fn reviews_apply_votes(&mut self, id: &str, next: Votes) {
        let Some(review) = self.list.iter_mut().find(|r| r.id == id) else {
            return;
        };
        let extra = self.extra.entry(id.to_string()).or_default();
        let now = Instant::now();
        let current = &review.votes;
        if next.upvotes != current.upvotes {
            extra.up = Roll {
                prev: current.upvotes,
                started: Some(now),
                increasing: next.upvotes > current.upvotes,
            };
        }
        if next.downvotes != current.downvotes {
            extra.down = Roll {
                prev: current.downvotes,
                started: Some(now),
                increasing: next.downvotes > current.downvotes,
            };
        }
        if next.has_upvoted && !current.has_upvoted {
            extra.up_pulse = Some(now);
        }
        if next.has_downvoted && !current.has_downvoted {
            extra.down_pulse = Some(now);
        }
        review.votes = next;
    }

    /// Deletes the user's review (no confirmation).
    fn reviews_delete<H: ReviewsHost>(&mut self, id: String, cx: &mut Context<H>) {
        let (shop, object_id) = (self.shop.clone(), self.object_id.clone());
        let generation = self.generation;
        let api = app::api();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "review-delete",
            move || api::delete_review(&api, &shop, &object_id, &id),
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if page.reviews().generation != generation {
                        return;
                    }
                    match result {
                        Ok(_) => {
                            page.reload_reviews(true, cx);
                            page.reviews().reviews_set_loading(true);
                            page.reviews().reviews_set_has_reviewed(false);
                            toast::success(app::tr("game_details.review_deleted_successfully"), cx);
                        }
                        Err(error) => {
                            log::error!(target: "renderer", "Failed to delete review: {error}");
                            toast::error(app::tr("game_details.review_deletion_failed"), cx);
                        }
                    }
                    cx.notify();
                });
            },
        );
    }

    /// Submits the review: POST the editor's HTML and score.
    fn reviews_submit<H: ReviewsHost>(&mut self, cx: &mut Context<H>) {
        if self.reviews_locked() {
            return;
        }
        let Some(form) = self.form.as_ref() else {
            return;
        };
        let (html, blank, chars) = {
            let editor = form.editor.read(cx);
            (editor.html(), editor.is_blank(), editor.char_count())
        };
        let score = form.score;
        if blank {
            toast::error(app::tr("game_details.review_cannot_be_empty"), cx);
            return;
        }
        if self.submitting || chars > api::MAX_CHARS || score <= 0 {
            return;
        }
        self.submitting = true;
        let (shop, object_id) = (self.shop.clone(), self.object_id.clone());
        let slug = self.recompilation_slug.clone();
        let generation = self.generation;
        let api = app::api();
        let weak = cx.entity().downgrade();
        let sent = html.clone();
        ui_thread::spawn(
            "review-submit",
            move || api::submit_review(&api, &shop, &object_id, &html, score, slug.as_deref()),
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if page.reviews().generation == generation {
                        match result {
                            Ok(_) => {
                                toast::success(
                                    app::tr("game_details.review_submitted_successfully"),
                                    cx,
                                );
                                if let Some(form) = page.reviews().form.as_ref() {
                                    // cleared unless it was edited while posting
                                    let sent = sent.clone();
                                    form.editor
                                        .update(cx, |e, cx| e.clear_if_unchanged(&sent, cx));
                                }
                                page.reviews().reviews_reset_form(cx);
                                page.reload_reviews(true, cx);
                                page.reviews().reviews_set_loading(true);
                                page.reviews().reviews_set_has_reviewed(true);
                            }
                            Err(error) => {
                                log::error!(target: "renderer", "Failed to submit review: {error}");
                                toast::error(app::tr("game_details.review_submission_failed"), cx);
                            }
                        }
                    }
                    page.reviews().submitting = false;
                    cx.notify();
                });
            },
        );
        cx.notify();
    }

    fn reviews_reset_form<H: ReviewsHost>(&mut self, cx: &mut Context<H>) {
        if let Some(form) = self.form.as_mut() {
            form.score = 0;
        }
        cx.notify();
    }

    /// Opens a reply composer: one open at a time.
    fn reviews_reply_to<H: ReviewsHost>(&mut self, id: String, cx: &mut Context<H>) {
        if !self.reviews_can_reply() {
            return;
        }
        self.open_composer = Some(id);
        // the reply's character limit, the 72px input
        let mut opts = rich_editor::Options::new("reply-editor", api::MAX_CHARS);
        opts.min_height = 72.0;
        let editor = cx.new(|cx| RichEditor::new(opts, "", cx));
        let sub = cx.subscribe(&editor, |_: &mut H, _, _: &RichEditorEvent, cx| cx.notify());
        self.composer = Some((editor, sub));
        self.focus_composer = true;
        cx.notify();
    }

    fn reviews_reply_cancel<H: ReviewsHost>(&mut self, cx: &mut Context<H>) {
        self.open_composer = None;
        self.composer = None;
        cx.notify();
    }

    /// Loads a review's replies: from the start on `replace`, else after the
    /// ones already loaded.
    fn reviews_fetch_replies<H: ReviewsHost>(
        &mut self,
        id: String,
        replace: bool,
        cx: &mut Context<H>,
    ) {
        let Some(extra) = self.extra.get_mut(&id) else {
            return;
        };
        if extra.thread.loading {
            return;
        }
        let skip = if replace {
            0
        } else {
            extra.thread.server_loaded
        };
        extra.thread.loading = true;
        if replace {
            extra.thread.hidden = false;
        }
        let (shop, object_id) = (self.shop.clone(), self.object_id.clone());
        let generation = self.generation;
        let api = app::api();
        let weak = cx.entity().downgrade();
        let review_id = id.clone();
        ui_thread::spawn(
            "review-replies",
            move || api::fetch_replies(&api, &shop, &object_id, &review_id, skip),
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if page.reviews().generation != generation {
                        return;
                    }
                    let user = page.reviews().user_id.clone();
                    let Some(extra) = page.reviews().extra.get_mut(&id) else {
                        return;
                    };
                    let t = &mut extra.thread;
                    t.loading = false;
                    match result {
                        Ok(reply_page) => {
                            let fetched = reply_page.answers.len();
                            if let Some(total) = reply_page.total_count {
                                t.total = total;
                            }
                            t.replies = if replace {
                                reply_page.answers
                            } else {
                                api::merge_replies(&t.replies, reply_page.answers)
                            };
                            t.server_loaded = if replace {
                                fetched
                            } else {
                                t.server_loaded + fetched
                            };
                            t.expanded = true;
                            let i18n = app::i18n();
                            for reply in &t.replies {
                                if !t.parsed.contains_key(&reply.id) {
                                    let own = user.as_deref() == Some(reply.user.id.as_str());
                                    t.parsed.insert(
                                        reply.id.clone(),
                                        Rc::new(Parsed::reply(reply, own, &i18n)),
                                    );
                                }
                            }
                        }
                        Err(error) => {
                            log::error!(target: "renderer", "Failed to load replies: {error}");
                            toast::error(app::tr("game_details.replies_load_failed"), cx);
                        }
                    }
                    cx.notify();
                });
            },
        );
        cx.notify();
    }

    /// Hides a review's replies.
    fn reviews_hide_replies<H: ReviewsHost>(&mut self, id: &str, cx: &mut Context<H>) {
        if let Some(extra) = self.extra.get_mut(id) {
            extra.thread.hidden = true;
            extra.thread.expanded = false;
        }
        cx.notify();
    }

    /// A vote on a reply: optimistic, then the server's counts.
    fn reviews_vote_reply<H: ReviewsHost>(
        &mut self,
        review_id: String,
        answer_id: String,
        up: bool,
        cx: &mut Context<H>,
    ) {
        if self.user_id.is_none() {
            return;
        }
        let Some(extra) = self.extra.get_mut(&review_id) else {
            return;
        };
        if extra.thread.voting.contains(&answer_id) {
            return;
        }
        let Some(reply) = extra.thread.replies.iter().find(|r| r.id == answer_id) else {
            return;
        };
        let original = reply.votes.clone();
        let next = api::toggle_reply_vote(&original, up);
        extra.thread.voting.insert(answer_id.clone());
        set_reply_votes(&mut extra.thread, &answer_id, next);
        let (shop, object_id) = (self.shop.clone(), self.object_id.clone());
        let generation = self.generation;
        let api = app::api();
        let weak = cx.entity().downgrade();
        let (rid, aid) = (review_id.clone(), answer_id.clone());
        ui_thread::spawn(
            "reply-vote",
            move || api::vote_reply(&api, &shop, &object_id, &rid, &aid, up),
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if page.reviews().generation != generation {
                        return;
                    }
                    let Some(extra) = page.reviews().extra.get_mut(&review_id) else {
                        return;
                    };
                    match result {
                        Ok(Some((upvotes, downvotes))) => {
                            if let Some(reply) =
                                extra.thread.replies.iter_mut().find(|r| r.id == answer_id)
                            {
                                reply.votes.upvotes = upvotes;
                                reply.votes.downvotes = downvotes;
                            }
                        }
                        Ok(None) => {}
                        Err(error) => {
                            log::error!(target: "renderer", "Failed to {} reply: {error}", api::vote_kind(up));
                            set_reply_votes(&mut extra.thread, &answer_id, original);
                            toast::error(app::tr("game_details.vote_failed"), cx);
                        }
                    }
                    cx.notify();
                    cx.spawn(async move |page, cx| {
                        cx.background_executor().timer(VOTE_FEEDBACK).await;
                        let _ = page.update(cx, |page, cx| {
                            if page.reviews().generation == generation
                                && let Some(extra) = page.reviews().extra.get_mut(&review_id)
                            {
                                extra.thread.voting.remove(&answer_id);
                                cx.notify();
                            }
                        });
                    })
                    .detach();
                });
            },
        );
        cx.notify();
    }

    /// Deletes the user's reply.
    fn reviews_delete_reply<H: ReviewsHost>(
        &mut self,
        review_id: String,
        answer_id: String,
        cx: &mut Context<H>,
    ) {
        let (shop, object_id) = (self.shop.clone(), self.object_id.clone());
        let generation = self.generation;
        let api = app::api();
        let weak = cx.entity().downgrade();
        let (rid, aid) = (review_id.clone(), answer_id.clone());
        ui_thread::spawn(
            "reply-delete",
            move || api::delete_reply(&api, &shop, &object_id, &rid, &aid),
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if page.reviews().generation != generation {
                        return;
                    }
                    match result {
                        Ok(_) => {
                            if let Some(extra) = page.reviews().extra.get_mut(&review_id) {
                                let t = &mut extra.thread;
                                t.replies.retain(|r| r.id != answer_id);
                                t.total = (t.total - 1).max(0);
                                t.server_loaded = t.server_loaded.saturating_sub(1);
                            }
                            toast::success(app::tr("game_details.reply_deleted_successfully"), cx);
                        }
                        Err(error) => {
                            log::error!(target: "renderer", "Failed to delete reply: {error}");
                            toast::error(app::tr("game_details.reply_deletion_failed"), cx);
                        }
                    }
                    cx.notify();
                });
            },
        );
    }

    /// Posts a reply: POST, close the composer, then fetch the replies after
    /// the ones already counted.
    fn reviews_post_reply<H: ReviewsHost>(&mut self, review_id: String, cx: &mut Context<H>) {
        let Some((editor, _)) = self.composer.as_ref() else {
            return;
        };
        let html = editor.read(cx).html();
        if editor.read(cx).is_blank() {
            toast::error(app::tr("game_details.reply_cannot_be_empty"), cx);
            return;
        }
        if !self.reviews_can_reply() {
            return;
        }
        let Some(extra) = self.extra.get_mut(&review_id) else {
            return;
        };
        if extra.thread.submitting {
            return;
        }
        extra.thread.submitting = true;
        let total = extra.thread.total;
        let (shop, object_id) = (self.shop.clone(), self.object_id.clone());
        let generation = self.generation;
        let api = app::api();
        let weak = cx.entity().downgrade();
        let rid = review_id.clone();
        ui_thread::spawn(
            "reply-post",
            move || {
                let posted = api::post_reply(&api, &shop, &object_id, &rid, &html);
                let refreshed = posted.as_ref().ok().map(|_| {
                    api::fetch_replies(&api, &shop, &object_id, &rid, total.max(0) as usize)
                });
                (posted.map(|_| ()), refreshed)
            },
            move |(posted, refreshed), cx| {
                let _ = weak.update(cx, |page, cx| {
                    if page.reviews().generation != generation {
                        return;
                    }
                    if let Err(error) = posted {
                        log::error!(target: "renderer", "Failed to submit reply: {error}");
                        toast::error(app::tr("game_details.reply_submission_failed"), cx);
                        if let Some(extra) = page.reviews().extra.get_mut(&review_id) {
                            extra.thread.submitting = false;
                        }
                        cx.notify();
                        return;
                    }
                    if page.reviews().open_composer.as_deref() == Some(review_id.as_str()) {
                        page.reviews().open_composer = None;
                        page.reviews().composer = None;
                    }
                    toast::success(app::tr("game_details.reply_submitted_successfully"), cx);
                    let user = page.reviews().user_id.clone();
                    if let Some(extra) = page.reviews().extra.get_mut(&review_id) {
                        let t = &mut extra.thread;
                        t.total += 1;
                        t.hidden = false;
                        t.expanded = true;
                        t.submitting = false;
                        match refreshed {
                            Some(Ok(reply_page)) => {
                                if let Some(total) = reply_page.total_count {
                                    t.total = total;
                                }
                                t.replies = api::merge_replies(&t.replies, reply_page.answers);
                                let i18n = app::i18n();
                                for reply in &t.replies {
                                    if !t.parsed.contains_key(&reply.id) {
                                        let own = user.as_deref() == Some(reply.user.id.as_str());
                                        t.parsed.insert(
                                            reply.id.clone(),
                                            Rc::new(Parsed::reply(reply, own, &i18n)),
                                        );
                                    }
                                }
                            }
                            Some(Err(error)) => log::error!(
                                target: "renderer",
                                "Failed to refresh replies after posting: {error}"
                            ),
                            None => {}
                        }
                    }
                    cx.notify();
                });
            },
        );
        cx.notify();
    }
}

fn set_reply_votes(thread: &mut Thread, answer_id: &str, next: Votes) {
    let Some(reply) = thread.replies.iter_mut().find(|r| r.id == answer_id) else {
        return;
    };
    let now = Instant::now();
    let pulses = thread.pulses.entry(answer_id.to_string()).or_default();
    if next.has_upvoted && !reply.votes.has_upvoted {
        pulses.0 = Some(now);
    }
    if next.has_downvoted && !reply.votes.has_downvoted {
        pulses.1 = Some(now);
    }
    reply.votes = next;
}

// ---- rendering ------------------------------------------------------------------

impl ReviewsState {
    fn body<H: ReviewsHost>(
        &mut self,
        key: String,
        lines: &[rich::Line],
        color: gpui::Rgba,
        cx: &mut Context<H>,
    ) -> gpui::Div {
        let joined = rich::joined(lines);
        self.selectable_seen.insert(key.clone());
        if !self.selectable.contains_key(&key) {
            self.selectable.insert(key.clone(), SelectableText::new(cx));
        }
        let text = &self.selectable[&key];
        text.set_text(&joined.text, cx);
        div()
            .flex()
            .flex_col()
            .text_size(px(theme::BODY_SIZE))
            .line_height(px(20.))
            .text_color(color)
            .child(text.element(
                SharedString::from(format!("review-text-{key}")),
                joined.runs,
            ))
    }
}

/// The primary button: white with black text (disabled at .5).
fn primary_button(
    id: &'static str,
    label: SharedString,
    enabled: bool,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .h(px(40.))
        .px(px(17.))
        .rounded(px(8.))
        .flex()
        .items_center()
        .justify_center()
        .bg(if enabled { white(1.0) } else { white(0.5) })
        .text_size(px(theme::BUTTON_SIZE))
        .text_color(black(1.0))
        .transitions(|t| t.bg(millis(200).with_easing(ease)))
        .when(enabled, |d| {
            d.cursor_pointer().hover(|s| s.bg(hex(0xdadbe1)))
        })
        .child(label)
}

/// What one vote button shows.
struct VoteView {
    key: String,
    glyph: &'static str,
    label: SharedString,
    /// The roll: the previous label, whether the count grew, progress 0..1.
    roll: Option<(SharedString, bool, f32)>,
    /// The pulse's progress 0..1.
    pulse: Option<f32>,
    active: bool,
    busy: bool,
    compact: bool,
    enabled: bool,
}

/// The roll's and the pulse's progress, and whether they still run.
fn progress(started: Option<Instant>, ms: f32, now: Instant) -> Option<f32> {
    let t = now.saturating_duration_since(started?).as_secs_f32() * 1000.0 / ms;
    (t < 1.0).then_some(t)
}

impl ReviewsState {
    /// .game-details__vote-button with its scale pulse and number roll. The
    /// pulse is a transform around the button's center, so the row doesn't
    /// move.
    fn vote_button<H: ReviewsHost>(
        &self,
        v: VoteView,
        on_click: impl Fn(&mut H, &mut Context<H>) + 'static,
        cx: &mut Context<H>,
    ) -> AnyElement {
        // scale 1, 1.2, 1 over 0.3s: keyframes at 0, .5, 1, each segment
        // easing in and out
        let scale = v
            .pulse
            .map(|t| {
                if t < 0.5 {
                    1.0 + 0.2 * theme::ease_in_out(t * 2.0)
                } else {
                    1.2 - 0.2 * theme::ease_in_out(t * 2.0 - 1.0)
                }
            })
            .unwrap_or(1.0);
        let font = if v.compact {
            theme::SMALL_SIZE
        } else {
            theme::BODY_SIZE
        };
        let line = if v.compact { 16.0 } else { 20.0 };
        let glyph_size = if v.compact { 14.0 } else { 16.0 };
        let hover_ok = v.enabled && !v.busy;
        let group: SharedString = format!("vote-{}", v.key).into();
        // button.game-details__vote-button {--active}
        let slot = if v.active {
            crate::custom_theme::slot::VOTE_BUTTON_ACTIVE
        } else {
            crate::custom_theme::slot::VOTE_BUTTON
        };
        let ink = crate::custom_theme::apply::text_color(slot).unwrap_or(hex(theme::BODY));
        // span { overflow: hidden } clips the rolling digits
        let text = |label: SharedString| {
            div()
                .absolute()
                .left_0()
                .text_size(px(font))
                .line_height(px(line))
                .font_weight(FontWeight::MEDIUM)
                .text_color(ink)
                .when(hover_ok, |d| {
                    d.group_hover(group.clone(), |s| s.text_color(hex(theme::MUTED)))
                })
                .child(label)
        };
        let digits = match &v.roll {
            Some((prev, increasing, t)) => {
                let exit = (t * 2.0).min(1.0);
                let enter = (t * 2.0 - 1.0).max(0.0);
                let dir = if *increasing { 1.0 } else { -1.0 };
                div()
                    .relative()
                    .h(px(line))
                    .min_w(px(7.0))
                    .overflow_hidden()
                    // the width of the wider label holds the box
                    .child(div().invisible().text_size(px(font)).child(
                        if prev.len() > v.label.len() {
                            prev.clone()
                        } else {
                            v.label.clone()
                        },
                    ))
                    .when(*t < 0.5, |d| {
                        d.child(
                            text(prev.clone())
                                .top(px(-10.0 * dir * (1.0 - (1.0 - exit) * (1.0 - exit))))
                                .opacity(1.0 - exit),
                        )
                    })
                    .child(
                        text(v.label.clone())
                            .top(px(10.0 * dir * (1.0 - enter) * (1.0 - enter)))
                            .opacity(if *t < 0.5 { 0.0 } else { enter }),
                    )
            }
            None => div()
                .relative()
                .min_w(px(7.0))
                .text_size(px(font))
                .line_height(px(line))
                .font_weight(FontWeight::MEDIUM)
                .text_color(ink)
                .when(hover_ok, |d| {
                    d.group_hover(group.clone(), |s| s.text_color(hex(theme::MUTED)))
                })
                .child(v.label.clone()),
        };
        let glyph = if v.active {
            format!("{}-fill", v.glyph)
        } else {
            v.glyph.to_string()
        };
        let enabled = v.enabled;
        let busy = v.busy;
        let face = div()
            .id(SharedString::from(format!("vote-{}", v.key)))
            .group(group.clone())
            .py(px(5.0))
            .px(px(if v.compact { 9.0 } else { 13.0 }))
            .rounded(px(6.0))
            .border_1()
            .border_color(white(0.1))
            .bg(hex(0x1e1e1e))
            .map(|d| {
                crate::custom_theme::apply::boxed(
                    crate::custom_theme::apply::surface(d, slot, 6.),
                    slot,
                    crate::custom_theme::apply::BoxProps::INNER,
                )
            })
            .opacity(if busy { 0.5 } else { 1.0 })
            .transitions(move |t| {
                crate::custom_theme::apply::eased(
                    t.bg(millis(200).with_easing(ease))
                        .border_color(millis(200).with_easing(ease))
                        .opacity(millis(200).with_easing(ease)),
                    slot,
                )
            })
            .when(hover_ok, |d| {
                d.hover(move |s| {
                    crate::custom_theme::apply::hover(
                        s.bg(hex(0x2a2a2a)).border_color(white(0.2)),
                        slot,
                    )
                })
            })
            .when(enabled && !busy, |d| d.cursor_pointer())
            .when(enabled && busy, |d| d.cursor_not_allowed())
            .flex()
            .items_center()
            .gap(px(4.0))
            .on_click(cx.listener(move |page, _, _, cx| {
                if enabled && !busy {
                    on_click(page, cx);
                }
            }))
            .child(
                svg()
                    .path(icon(&glyph))
                    .size(px(glyph_size))
                    .text_color(ink)
                    .when(hover_ok, |d| {
                        d.group_hover(group.clone(), |s| s.text_color(hex(theme::MUTED)))
                    }),
            )
            .child(digits);
        crate::components::grow::scaled(face.flex_none(), scale).into_any_element()
    }

    /// The review form: the editor, the stars, Submit.
    fn render_review_form<H: ReviewsHost>(
        &mut self,
        now: Instant,
        frame: &mut Frame<'_>,
        _window: &mut Window,
        cx: &mut Context<H>,
    ) -> AnyElement {
        if self.form.is_none() {
            // the review's character limit, counted on the plain text
            let opts = rich_editor::Options::new("review-editor", api::MAX_CHARS);
            let editor = cx.new(|cx| RichEditor::new(opts, "", cx));
            let sub = cx.subscribe(&editor, |_: &mut H, _, _: &RichEditorEvent, cx| cx.notify());
            self.form = Some(Form {
                editor,
                score: 0,
                stars: std::array::from_fn(|_| Tween::new(0.0, 200.0, ease)),
                _sub: sub,
            });
        }
        if std::mem::take(&mut self.form_reset_pending) {
            self.reviews_reset_form(cx);
        }
        let submitting = self.submitting;
        let (editor, score) = {
            let form = self.form.as_ref().unwrap();
            (form.editor.clone(), form.score)
        };
        // an empty text still enables Submit (and gets
        // review_cannot_be_empty)
        let chars = editor.read(cx).char_count();
        let can_submit = score > 0 && !submitting && chars <= api::MAX_CHARS;
        let editable = !submitting && !self.reviews_locked();
        editor.update(cx, |e, cx| e.set_editable(editable, cx));
        // the stars: filled up to the score in white, the empty ones grey and
        // white on hover, growing 10% (0.2s)
        let mut stars = div().flex().items_center().gap(px(2.));
        for value in 1..=5usize {
            let t = {
                let form = self.form.as_ref().unwrap();
                if form.stars[value - 1].running(now) {
                    *frame.needs_frame = true;
                }
                form.stars[value - 1].value(now)
            };
            let filled = score >= value as i64;
            let star = div()
                .id(("review-star", value))
                .size(px(22.))
                .rounded(px(4.))
                .flex()
                .items_center()
                .justify_center()
                .bg(white(0.1 * t))
                .cursor_pointer()
                .on_hover(cx.listener(move |page, hovered: &bool, _, cx| {
                    if let Some(form) = page.reviews().form.as_mut() {
                        form.stars[value - 1].set(if *hovered { 1.0 } else { 0.0 }, Instant::now());
                    }
                    cx.notify();
                }))
                .on_click(cx.listener(move |page, _, _, cx| {
                    if let Some(form) = page.reviews().form.as_mut() {
                        form.score = value as i64;
                    }
                    cx.notify();
                }))
                .child(
                    // scaled 1.1x, outside the layout
                    div()
                        .flex_none()
                        .transform(gpui::ElementTransform::scale(1.0 + 0.1 * t))
                        .child(
                            svg()
                                .path(icon(if filled {
                                    "star-lucide-fill"
                                } else {
                                    "star-lucide"
                                }))
                                .size(px(18.0))
                                .text_color(if filled {
                                    hex(theme::MUTED)
                                } else {
                                    theme::mix(hex(0x666666), hex(0xffffff), t)
                                }),
                        ),
                );
            stars = stars.child(tooltip::attach(
                star,
                format!("review-star-{value}"),
                rating_text(value),
                Place::Top,
            ));
        }
        let submit_label = if submitting {
            app::tr("game_details.submitting")
        } else {
            app::tr("game_details.submit_review")
        };
        let submit = primary_button("review-submit", submit_label, can_submit)
            .when(can_submit, |d| {
                d.on_click(cx.listener(|page, _, _, cx| page.reviews().reviews_submit(cx)))
            });
        // the disabled button's wrapper carries the requirements tooltip
        let submit = if !can_submit && !submitting {
            tooltip::attach(
                div().id("review-submit-wrap").child(submit),
                "review-submit-tip",
                app::tr("game_details.review_submit_requirements"),
                Place::Top,
            )
            .into_any_element()
        } else {
            submit.into_any_element()
        };
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(editor)
            // the stars and Submit at either end, wrapping
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(16.))
                    .child(stars)
                    .child(submit),
            )
            .into_any_element()
    }

    /// The notice in the form's place: reviewing needs a sign-in and
    /// playtime.
    fn render_gate_notice(&self) -> AnyElement {
        let signed_in = self.user_id.is_some();
        div()
            .rounded(px(8.))
            .border_1()
            .border_color(white(0.05))
            .bg(white(0.02))
            .py(px(13.))
            .px(px(17.))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                svg()
                    .path(icon("lock-16"))
                    .size(px(20.))
                    .flex_none()
                    .text_color(hex(theme::MUTED)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .text_size(px(theme::SMALL_SIZE))
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(theme::BODY))
                            .child(app::tr("game_details.review_locked_title")),
                    )
                    .child(div().text_color(hex(theme::SUBTLE)).child(if signed_in {
                        app::i18n()
                            .t_count("game_details.review_requires_playtime", 1.0, &[])
                            .into()
                    } else {
                        app::tr("game_details.review_requires_sign_in")
                    })),
            )
            .into_any_element()
    }
}

/// A header's avatar: 4px radius, 1px border, the person icon at 70%.
fn avatar(image: Option<crate::anim_image::Picture>, size: f32) -> gpui::Div {
    div()
        .size(px(size))
        .flex_none()
        .rounded(px(4.))
        .border_1()
        .border_color(theme::border())
        .bg(hex(theme::BACKGROUND))
        .overflow_hidden()
        .flex()
        .items_center()
        .justify_center()
        .map(|d| match image {
            Some(a) => d.child(
                img(a)
                    .rounded(px(3.))
                    .size(px(size - 2.0))
                    .object_fit(gpui::ObjectFit::Cover),
            ),
            None => d.child(
                svg()
                    .path(icon("person"))
                    .size(px(size * 0.7))
                    .text_color(hex(theme::MUTED)),
            ),
        })
}

/// A banner's name and date cast a 5px black shadow at 60%: GPUI draws no
/// text shadows, so a black copy blurred by 2.5px (the 5px radius) sits
/// behind the text.
fn banner_text_shadow(text: SharedString) -> gpui::Div {
    div()
        .absolute()
        .inset_0()
        .whitespace_nowrap()
        .overflow_hidden()
        .text_ellipsis()
        .text_color(black(0.6))
        .blur(px(2.5))
        .child(text)
}

/// The banner behind a review/reply header with its 135deg darkening.
fn banner_layer(image: crate::anim_image::Picture) -> gpui::Div {
    div()
        .absolute()
        .inset_0()
        .rounded(px(8.))
        .overflow_hidden()
        .child(
            img(image)
                .absolute()
                .inset_0()
                .size_full()
                .object_fit(gpui::ObjectFit::Cover)
                .rounded(px(8.)),
        )
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(8.))
                .bg(gpui::linear_gradient(
                    135.0,
                    gpui::linear_color_stop(black(0.25), 0.0),
                    gpui::linear_color_stop(black(0.18), 1.0),
                )),
        )
}

/// The review's translation toggle.
fn translation_toggle(id: SharedString, label: SharedString) -> gpui::Stateful<gpui::Div> {
    let group = id.clone();
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(8.))
        .cursor_pointer()
        .group(group.clone())
        .child(
            svg()
                .path(icon("languages"))
                .size(px(13.))
                .text_color(hex(theme::SUBTLE))
                .transitions(|t| t.text_color(millis(200).with_easing(ease)))
                .group_hover(group.clone(), |s| s.text_color(hex(theme::MUTED))),
        )
        .child(
            div()
                .text_color(hex(theme::SUBTLE))
                .transitions(|t| t.text_color(millis(200).with_easing(ease)))
                .group_hover(group, |s| s.text_color(hex(theme::MUTED)).underline())
                .child(label),
        )
}

/// A blocked review's show / hide link.
fn warning_link(id: SharedString, label: SharedString) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .text_size(px(theme::SMALL_SIZE))
        .text_color(hex(theme::WARNING))
        .underline()
        .transitions(|t| t.text_color(millis(200).with_easing(ease)))
        .hover(|s| s.text_color(hex(0xffeb3b)))
        .cursor_pointer()
        .child(label)
}

/// A review's replies toggle.
fn thread_toggle(
    id: SharedString,
    label: SharedString,
    enabled: bool,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .text_size(px(theme::SMALL_SIZE))
        .font_weight(FontWeight::BOLD)
        .text_color(hex(theme::BODY))
        .opacity(if enabled { 1.0 } else { 0.6 })
        .transitions(|t| t.text_color(millis(200).with_easing(ease)))
        .when(enabled, |d| {
            d.cursor_pointer()
                .hover(|s| s.text_color(hex(theme::MUTED)).underline())
        })
        .child(label)
}

impl ReviewsState {
    /// The section, once its host opened it.
    pub(crate) fn render_reviews<H: ReviewsHost>(
        &mut self,
        width: f32,
        frame: &mut Frame<'_>,
        window: &mut Window,
        cx: &mut Context<H>,
    ) -> Option<impl IntoElement + use<H>> {
        self.selectable_seen.clear();
        let now = Instant::now();
        let i18n = app::i18n();
        // the 700px / 900px breakpoints measure the app container, not the
        // column
        let page_width = crate::shell::container_width();
        let narrow = page_width <= 700.0;
        let sort = self.sort;
        // the sort options: date and score toggle direction; "most voted" is one-way
        let sort_option = |id: &'static str,
                           glyph: &'static str,
                           label: SharedString,
                           active: bool,
                           next: &'static str,
                           cx: &mut Context<H>| {
            // button.review-sort-options__option {.active}
            let slot = if active {
                crate::custom_theme::slot::REVIEW_SORT_OPTION_ACTIVE
            } else {
                crate::custom_theme::slot::REVIEW_SORT_OPTION
            };
            let color = crate::custom_theme::apply::text_color(slot).unwrap_or(if active {
                hex(theme::MUTED)
            } else {
                white(0.4)
            });
            div()
                .id(id)
                .h(px(27.))
                .map(|d| crate::custom_theme::apply::surface(d, slot, 0.))
                .flex()
                .items_center()
                .gap(px(if narrow { 0. } else { 4. }))
                .cursor_pointer()
                .group(id)
                .on_click(cx.listener(move |page, _, _, cx| {
                    if page.reviews().reviews_change_sort(next) {
                        page.reload_reviews(true, cx);
                        page.reviews().reviews_set_loading(true);
                        cx.notify();
                    }
                }))
                .child(
                    svg()
                        .path(icon(glyph))
                        .size(px(16.))
                        .text_color(color)
                        .transitions(|t| t.text_color(millis(200).with_easing(ease)))
                        .when(!active, |d| {
                            d.group_hover(id, |s| s.text_color(hex(theme::SUBTLE)))
                        }),
                )
                .when(!narrow, |d| {
                    d.child(
                        div()
                            .text_size(px(theme::BODY_SIZE))
                            .font_weight(if active {
                                FontWeight::MEDIUM
                            } else {
                                FontWeight::LIGHT
                            })
                            .text_color(color)
                            .map(|d| crate::custom_theme::apply::text(d, slot))
                            .transitions(move |t| {
                                crate::custom_theme::apply::eased(
                                    t.text_color(millis(200).with_easing(ease)),
                                    slot,
                                )
                            })
                            .when(!active, |d| {
                                d.group_hover(id, move |s| {
                                    crate::custom_theme::apply::hover(
                                        s.text_color(hex(theme::SUBTLE)),
                                        slot,
                                    )
                                })
                            })
                            .child(label),
                    )
                })
        };
        let separator = || div().text_color(white(0.3)).child("|");
        let header = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .pb(px(8.))
            .child(
                div()
                    .text_size(px(20.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(hex(theme::MUTED))
                    // h3.game-details__reviews-title
                    .map(|d| {
                        crate::custom_theme::apply::text(d, crate::custom_theme::slot::CONTENT_H3)
                    })
                    .map(|d| {
                        crate::custom_theme::apply::text(
                            d,
                            crate::custom_theme::slot::REVIEWS_TITLE,
                        )
                    })
                    .child(tr("game_details.reviews")),
            )
            .child(
                div()
                    .min_w(px(24.))
                    .px(px(8.))
                    .py(px(4.))
                    .rounded(px(6.))
                    .bg(white(0.1))
                    .flex()
                    .justify_center()
                    .text_size(px(theme::SMALL_SIZE))
                    .font_weight(FontWeight::BOLD)
                    .text_color(white(0.7))
                    // span.game-details__reviews-badge
                    .map(|d| {
                        let slot = crate::custom_theme::slot::REVIEWS_BADGE;
                        crate::custom_theme::apply::boxed(
                            crate::custom_theme::apply::text(
                                crate::custom_theme::apply::surface(d, slot, 6.),
                                slot,
                            ),
                            slot,
                            crate::custom_theme::apply::BoxProps::INNER,
                        )
                    })
                    .child(self.total.to_string()),
            );
        let sorts = div()
            .flex()
            .items_center()
            .gap(px(if page_width <= 900.0 { 6. } else { 8. }))
            .pb(px(24.))
            .child(sort_option(
                "sort-date",
                if sort == "newest" {
                    "chevron-down"
                } else {
                    "chevron-up"
                },
                if sort == "oldest" {
                    tr("game_details.sort_oldest")
                } else {
                    tr("game_details.sort_newest")
                },
                sort == "newest" || sort == "oldest",
                if sort == "newest" { "oldest" } else { "newest" },
                cx,
            ))
            .when(!narrow, |d| d.child(separator()))
            .child(sort_option(
                "sort-score",
                if sort == "score_high" {
                    "chevron-down"
                } else {
                    "chevron-up"
                },
                if sort == "score_low" {
                    tr("game_details.sort_lowest_score")
                } else {
                    tr("game_details.sort_highest_score")
                },
                sort == "score_high" || sort == "score_low",
                if sort == "score_high" {
                    "score_low"
                } else {
                    "score_high"
                },
                cx,
            ))
            .when(!narrow, |d| d.child(separator()))
            .child(sort_option(
                "sort-votes",
                "thumbs-up",
                tr("game_details.sort_most_voted"),
                sort == "most_voted",
                "most_voted",
                cx,
            ));

        let now_ms = app::now_ms();
        let date = |at: &str| -> SharedString {
            hydra_core::library::parse_iso_millis(at)
                .map(|at| hydra_i18n::date::format_distance(i18n.language(), at, now_ms, true))
                .unwrap_or_default()
                .into()
        };
        // the dates' hover title: the full date and time
        let date_title = |at: &str| -> SharedString {
            hydra_core::library::parse_iso_millis(at)
                .map(|at| hydra_i18n::date::format_date_time(i18n.language(), at))
                .unwrap_or_default()
                .into()
        };
        let user_id = self.user_id.clone();
        let signed_in = user_id.is_some();
        let can_reply = self.reviews_can_reply();
        let mut items = Vec::new();
        let list = self.list.clone();
        for (i, review) in list.iter().enumerate() {
            let Some(parsed) = self.parsed.get(&review.id).cloned() else {
                continue;
            };
            let id = review.id.clone();
            // a review far from the viewport is its height (lazy.rs); not
            // one whose reply box is open (it holds the keyboard focus)
            let part: SharedString = format!("review:{id}").into();
            if frame.lazy.as_deref().is_some_and(|lazy| !lazy.near(&part))
                && self.open_composer.as_deref() != Some(review.id.as_str())
            {
                items.push(
                    frame
                        .lazy
                        .as_deref_mut()
                        .expect("checked")
                        .placeholder(part),
                );
                continue;
            }
            let own = user_id.as_deref() == Some(review.user.id.as_str());
            let (blocked_visible, voting, up, down, up_pulse, down_pulse) = {
                let e = self.extra.entry(id.clone()).or_default();
                (
                    e.blocked_visible,
                    e.voting,
                    e.up.clone(),
                    e.down.clone(),
                    e.up_pulse,
                    e.down_pulse,
                )
            };
            let collapsed = review.is_blocked && !blocked_visible;
            if collapsed {
                let id = id.clone();
                let item = div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::SUBTLE))
                            .child(tr("game_details.review_from_blocked_user")),
                    )
                    .child(
                        warning_link(format!("review-show-{i}").into(), tr("game_details.show"))
                            .on_click(cx.listener(move |page, _, _, cx| {
                                if let Some(e) = page.reviews().extra.get_mut(&id) {
                                    e.blocked_visible = true;
                                }
                                cx.notify();
                            })),
                    )
                    .into_any_element();
                items.push(match frame.lazy.as_deref_mut() {
                    Some(lazy) => lazy.track(part, item),
                    None => item,
                });
                continue;
            }
            let avatar_key = review
                .user
                .profile_image_url
                .as_ref()
                .map(|u| (format!("avatar:{u}"), u.clone()));
            if let Some((key, url)) = &avatar_key {
                frame.images.request(key, url, super::Recipe::Fill(56, 56));
            }
            let face = avatar_key.and_then(|(k, _)| frame.images.get(&k).map(|i| i.image.clone()));
            let banner_key = review
                .user
                .background_image_url
                .as_ref()
                .map(|u| (format!("banner:{u}"), u.clone()));
            if let Some((key, url)) = &banner_key {
                frame.images.request(key, url, super::Recipe::MaxWidth(960));
            }
            let banner =
                banner_key.and_then(|(k, _)| frame.images.get(&k).map(|b| b.image.clone()));
            let has_banner = banner.is_some();
            let expanded = self.expanded.contains(&review.id);
            let show_original = self.show_original.contains(&review.id);
            // div.game-details__review-score-stars / __review-playtime
            let pill = |glyph: &'static str, text: SharedString, dim: bool, slot: &'static str| {
                div()
                    .h(px(22.))
                    .px(px(9.))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(if has_banner { white(0.2) } else { white(0.1) })
                    .bg(if has_banner { black(0.35) } else { white(0.05) })
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .map(|d| {
                        crate::custom_theme::apply::boxed(
                            crate::custom_theme::apply::surface(d, slot, 6.),
                            slot,
                            crate::custom_theme::apply::BoxProps::INNER_HEIGHT,
                        )
                    })
                    .child(svg().path(icon(glyph)).size(px(12.)).text_color(
                        if let Some(c) = crate::custom_theme::apply::icon_color(slot) {
                            c
                        } else if has_banner {
                            white(0.9)
                        } else if dim {
                            white(0.6)
                        } else {
                            white(0.7)
                        },
                    ))
                    .child(
                        div()
                            .text_size(px(theme::TINY_SIZE))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if has_banner {
                                white(1.0)
                            } else if dim {
                                white(0.7)
                            } else {
                                hex(theme::BODY)
                            })
                            .map(|d| crate::custom_theme::apply::text(d, slot))
                            .child(text),
                    )
            };
            let header_h = has_banner.then(|| (width * 56.0 / 388.0).clamp(76.0, 132.0));
            let name: SharedString = if review.user.display_name.is_empty() {
                "Anonymous".into()
            } else {
                crate::app::collapse_spaces(&review.user.display_name).into()
            };
            let profile_id = review.user.id.clone();
            let profile_id2 = review.user.id.clone();
            let recompilation = review
                .recompilation_name
                .as_ref()
                .filter(|_| crate::services::features::enabled("RECOMPILATIONS"))
                .map(|name| {
                    i18n.t_with(
                        "game_details.review_played_with",
                        &[("name", name.clone().into())],
                    )
                });
            let header = div()
                .relative()
                .flex()
                .items_center()
                .gap(px(8.))
                .when_some(header_h, |d, h| {
                    d.h(px(h)).px(px(12.)).rounded(px(8.)).overflow_hidden()
                })
                .children(banner.map(banner_layer))
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(title_tip::title(
                            avatar(face, 56.0)
                                .id(("review-avatar", i))
                                .cursor_pointer()
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.emit(crate::nav::NavEvent::Navigate(format!(
                                        "/profile/{profile_id}"
                                    )))
                                })),
                            review.user.display_name.clone(),
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(4.))
                                .child(
                                    div()
                                        .flex()
                                        .relative()
                                        .when(has_banner, |d| {
                                            d.child(
                                                banner_text_shadow(name.clone())
                                                    .font_weight(FontWeight::BOLD),
                                            )
                                        })
                                        .child(
                                            div()
                                                .id(("review-name", i))
                                                .min_w_0()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(if has_banner {
                                                    white(1.0)
                                                } else {
                                                    hex(theme::MUTED)
                                                })
                                                .whitespace_nowrap()
                                                .overflow_hidden()
                                                .text_ellipsis()
                                                .cursor_pointer()
                                                // button.game-details__review-display-name
                                                .map(|d| {
                                                    crate::custom_theme::apply::text(
                                                        d,
                                                        crate::custom_theme::slot::REVIEW_DISPLAY_NAME,
                                                    )
                                                })
                                                .hover(|s| {
                                                    crate::custom_theme::apply::hover(
                                                        s.underline(),
                                                        crate::custom_theme::slot::REVIEW_DISPLAY_NAME,
                                                    )
                                                })
                                                .on_click(cx.listener(move |_, _, _, cx| {
                                                    cx.emit(crate::nav::NavEvent::Navigate(
                                                        format!("/profile/{profile_id2}"),
                                                    ))
                                                }))
                                                .child(name),
                                        ),
                                )
                                .child(
                                    div()
                                        .min_h(px(22.))
                                        .flex()
                                        .items_center()
                                        .gap(px(4.))
                                        .child(tooltip::attach(
                                            pill(
                                                "star-lucide-fill",
                                                format!("{}/5", review.score).into(),
                                                false,
                                                crate::custom_theme::slot::REVIEW_SCORE_STARS,
                                            )
                                            .id(("review-score", i)),
                                            format!("review-score-{i}"),
                                            rating_text(review.score as usize),
                                            Place::Top,
                                        ))
                                        .children(
                                            parsed
                                                .playtime
                                                .clone()
                                                .map(|p| {
                                                    pill(
                                                        "clock-12",
                                                        p,
                                                        true,
                                                        crate::custom_theme::slot::REVIEW_PLAYTIME,
                                                    )
                                                }),
                                        )
                                        .children(recompilation.map(|text| {
                                            div()
                                                .text_size(px(theme::TINY_SIZE))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(white(0.7))
                                                .child(text)
                                        })),
                                ),
                        ),
                )
                .child(title_tip::title(
                    div()
                        .id(("review-date", i))
                        .relative()
                        .self_start()
                        .when(!has_banner, |d| d.pr(px(16.)))
                        .when(has_banner, |d| d.pr(px(4.)).mt(px(12.)))
                        .text_size(px(theme::SMALL_SIZE))
                        .line_height(px(12.))
                        .text_color(if has_banner {
                            white(1.0)
                        } else {
                            hex(theme::SUBTLE)
                        })
                        // div.game-details__review-date
                        .map(|d| {
                            crate::custom_theme::apply::text(
                                d,
                                crate::custom_theme::slot::REVIEW_DATE,
                            )
                        })
                        .when(has_banner, |d| {
                            d.child(banner_text_shadow(date(&review.created_at)))
                        })
                        .child(date(&review.created_at)),
                    date_title(&review.created_at),
                ));

            // div.game-details__review-content
            let content_color =
                crate::custom_theme::apply::text_color(crate::custom_theme::slot::REVIEW_CONTENT)
                    .unwrap_or(hex(theme::BODY));
            let text = self
                .body(
                    format!("body:{}", review.id),
                    &parsed.lines,
                    content_color,
                    cx,
                )
                .when(parsed.long && !expanded, |d| {
                    d.max_h(px(200.)).overflow_hidden()
                });
            let toggle_id = review.id.clone();
            let translation = parsed.translated_from.clone().map(|label| {
                let label = if show_original {
                    tr("game_details.hide_original")
                } else {
                    label
                };
                div().pt(px(12.)).flex().child(
                    translation_toggle(format!("review-original-{i}").into(), label).on_click(
                        cx.listener(move |page, _, _, cx| {
                            if !page.reviews().show_original.remove(&toggle_id) {
                                page.reviews().show_original.insert(toggle_id.clone());
                            }
                            cx.notify();
                        }),
                    ),
                )
            });
            // the original at 60%: the text colour carries the opacity
            let original = parsed
                .original
                .as_ref()
                .filter(|_| show_original)
                .map(|lines| {
                    div().pt(px(12.)).child(self.body(
                        format!("original:{}", review.id),
                        lines,
                        theme::with_alpha(content_color, 0.6),
                        cx,
                    ))
                });

            // the votes: the count rolls (0.4s), a vote turning on pulses (0.3s)
            let roll_view = |roll: &Roll, count: i64| {
                progress(roll.started, ROLL_MS, now)
                    .map(|t| (format_compact(roll.prev).into(), roll.increasing, t))
                    .filter(|_| roll.prev != count)
            };
            let up_roll = roll_view(&up, review.votes.upvotes);
            let down_roll = roll_view(&down, review.votes.downvotes);
            let up_pulse_t = progress(up_pulse, PULSE_MS, now);
            let down_pulse_t = progress(down_pulse, PULSE_MS, now);
            if up_roll.is_some()
                || down_roll.is_some()
                || up_pulse_t.is_some()
                || down_pulse_t.is_some()
            {
                *frame.needs_frame = true;
            }
            let up_id = id.clone();
            let down_id = id.clone();
            let up_button = self.vote_button(
                VoteView {
                    key: format!("{id}-up"),
                    glyph: "thumbs-up",
                    label: format_compact(review.votes.upvotes).into(),
                    roll: up_roll,
                    pulse: up_pulse_t,
                    active: review.votes.has_upvoted,
                    busy: voting,
                    compact: false,
                    enabled: true,
                },
                move |page, cx| page.reviews().reviews_vote(up_id.clone(), true, cx),
                cx,
            );
            let down_button = self.vote_button(
                VoteView {
                    key: format!("{id}-down"),
                    glyph: "thumbs-down",
                    label: format_compact(review.votes.downvotes).into(),
                    roll: down_roll,
                    pulse: down_pulse_t,
                    active: review.votes.has_downvoted,
                    busy: voting,
                    compact: false,
                    enabled: true,
                },
                move |page, cx| page.reviews().reviews_vote(down_id.clone(), false, cx),
                cx,
            );
            let composer_open = self.open_composer.as_deref() == Some(review.id.as_str());
            let show_inline_reply = signed_in && !composer_open;
            let reply_id = id.clone();
            let reply_link = show_inline_reply.then(|| {
                let el = div()
                    .id(("review-reply", i))
                    // a reply action: padding 4px 8px, everything easing over 0.2s
                    .px(px(8.))
                    .py(px(4.))
                    .rounded(px(6.))
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .opacity(if can_reply { 1.0 } else { 0.45 })
                    .bg(white(0.0))
                    .transitions(|t| {
                        t.bg(millis(200).with_easing(ease))
                            .text_color(millis(200).with_easing(ease))
                    })
                    .text_size(px(theme::SMALL_SIZE))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(hex(theme::BODY))
                    .when(can_reply, |d| {
                        d.cursor_pointer()
                            .hover(|s| s.bg(white(0.12)).text_color(hex(theme::MUTED)))
                            .on_click(cx.listener(move |page, _, _, cx| {
                                page.reviews().reviews_reply_to(reply_id.clone(), cx)
                            }))
                    })
                    .when(!can_reply, |d| d.cursor_not_allowed())
                    .child(
                        svg()
                            .path(icon("reply"))
                            .size(px(14.))
                            .text_color(hex(theme::BODY)),
                    )
                    .child(i18n.t("game_details.reply"));
                if can_reply {
                    el.into_any_element()
                } else {
                    tooltip::attach(
                        el,
                        format!("review-reply-tip-{i}"),
                        i18n.t_count("game_details.reply_requires_playtime", 1.0, &[]),
                        Place::Top,
                    )
                    .into_any_element()
                }
            });
            let delete_id = id.clone();
            let hide_id = id.clone();
            // div.game-details__review-actions
            let actions = div()
                .mt(px(12.))
                .pt(px(8.))
                .border_t_1()
                .border_color(white(0.1))
                .flex()
                .items_center()
                .gap(px(12.))
                .map(|d| {
                    let slot = crate::custom_theme::slot::REVIEW_ACTIONS;
                    crate::custom_theme::apply::boxed(
                        crate::custom_theme::apply::surface(d, slot, 0.),
                        slot,
                        crate::custom_theme::apply::BoxProps::INNER,
                    )
                })
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(up_button)
                        .child(down_button)
                        .children(reply_link),
                )
                .when(own, |d| {
                    d.child(
                        button(("review-delete", i), ButtonTheme::Danger)
                            .small(true)
                            .glyph("trash", 14.0)
                            .label(i18n.t("game_details.remove_review"))
                            .on_click(cx.listener(move |page, _, _, cx| {
                                page.reviews().reviews_delete(delete_id.clone(), cx)
                            })),
                    )
                })
                .when(review.is_blocked && blocked_visible, |d| {
                    d.child(
                        warning_link(format!("review-hide-{i}").into(), tr("game_details.hide"))
                            .on_click(cx.listener(move |page, _, _, cx| {
                                if let Some(e) = page.reviews().extra.get_mut(&hide_id) {
                                    e.blocked_visible = false;
                                }
                                cx.notify();
                            })),
                    )
                });
            let thread =
                self.render_thread(review, i, width, composer_open, now, frame, window, cx);
            // div.game-details__review-item
            let item = div()
                .flex()
                .flex_col()
                .map(|d| {
                    let slot = crate::custom_theme::slot::REVIEW_ITEM;
                    crate::custom_theme::apply::boxed(
                        crate::custom_theme::apply::surface(d, slot, 0.),
                        slot,
                        crate::custom_theme::apply::BoxProps::INNER,
                    )
                })
                .child(header)
                .child(div().h(px(12.)))
                .child(text)
                .children(parsed.long.then(|| {
                    let id = id.clone();
                    div()
                        .id(("review-expand", i))
                        .pt(px(8.))
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(hex(theme::MUTED))
                        .cursor_pointer()
                        .hover(|s| s.text_color(white(1.0)))
                        .on_click(cx.listener(move |page, _, _, cx| {
                            if !page.reviews().expanded.remove(&id) {
                                page.reviews().expanded.insert(id.clone());
                            }
                            cx.notify();
                        }))
                        .child(if expanded {
                            tr("game_details.show_less")
                        } else {
                            tr("game_details.show_more")
                        })
                }))
                .children(translation)
                .children(original)
                .child(actions)
                .children(thread)
                .into_any_element();
            items.push(match frame.lazy.as_deref_mut() {
                Some(lazy) => lazy.track(part, item),
                None => item,
            });
        }

        let loading = self.loading;
        let empty = self.list.is_empty();
        let dim = self.dim.as_ref().map(|t| {
            if t.running(now) {
                *frame.needs_frame = true;
            }
            t.value(now)
        });
        let list = div()
            .flex()
            .flex_col()
            .gap(px(32.))
            .opacity(1.0 - 0.5 * dim.unwrap_or(0.0))
            .children(items);
        let loading_text = |key: &str| {
            div()
                .h(px(51.))
                .flex()
                .items_center()
                .justify_center()
                .text_color(hex(theme::SUBTLE))
                .child(tr(key))
        };
        let before = if loading && empty {
            Some(loading_text("game_details.loading_reviews").into_any_element())
        } else if !loading && empty {
            Some(
                div()
                    .pt(px(32.))
                    .pb(px(48.))
                    .px(px(16.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(
                        svg()
                            .path(icon("note"))
                            .size(px(48.))
                            .text_color(white(0.6)),
                    )
                    .child(div().h(px(16.)))
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(theme::MUTED))
                            .child(tr("game_details.no_reviews_yet")),
                    )
                    .child(div().h(px(8.)))
                    .child(
                        div()
                            .text_center()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::SUBTLE))
                            .child(tr("game_details.be_first_to_review")),
                    )
                    .into_any_element(),
            )
        } else {
            None
        };
        let after = if self.has_more && !loading {
            Some(
                div()
                    .pt(px(16.))
                    .child(
                        outline_button(
                            "reviews-more",
                            None,
                            Some(tr("game_details.load_more_reviews")),
                            theme::border(),
                        )
                        .on_click(cx.listener(|page, _, _, cx| {
                            if !page.reviews().loading && page.reviews().has_more {
                                page.reviews().page += 1;
                                page.reload_reviews(false, cx);
                                page.reviews().reviews_set_loading(true);
                                cx.notify();
                            }
                        })),
                    )
                    .into_any_element(),
            )
        } else if loading && !empty {
            Some(loading_text("game_details.loading_more_reviews").into_any_element())
        } else {
            None
        };

        // the review form: hidden (its space kept) while the check runs
        let form_shown = !self.has_reviewed;
        let checking = self.checking;
        let locked = self.reviews_locked();
        let form = form_shown.then(|| {
            let content = if locked {
                self.render_gate_notice()
            } else {
                self.render_review_form(now, frame, window, cx)
            };
            div()
                .flex()
                .flex_col()
                .when(checking, |d| d.invisible())
                .child(
                    div()
                        .text_size(px(20.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(theme::MUTED))
                        // h3.game-details__reviews-title
                        .map(|d| {
                            crate::custom_theme::apply::text(
                                crate::custom_theme::apply::text(
                                    d,
                                    crate::custom_theme::slot::CONTENT_H3,
                                ),
                                crate::custom_theme::slot::REVIEWS_TITLE,
                            )
                        })
                        .child(tr("game_details.leave_a_review")),
                )
                .child(div().h(px(16.)))
                .child(content)
                // the separator
                .child(div().py(px(24.)).child(div().h(px(1.)).bg(white(0.1))))
        });
        let seen = std::mem::take(&mut self.selectable_seen);
        self.selectable.retain(|k, _| seen.contains(k));
        Some(
            div()
                .flex()
                .flex_col()
                .child(div().h(px(24.)))
                .child(div().h(px(1.)).bg(white(0.1)))
                .child(div().h(px(24.)))
                // div.game-details__reviews-section
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .map(|d| {
                            let slot = crate::custom_theme::slot::REVIEWS_SECTION;
                            crate::custom_theme::apply::boxed(
                                crate::custom_theme::apply::surface(d, slot, 0.),
                                slot,
                                crate::custom_theme::apply::BoxProps::INNER,
                            )
                        })
                        .children(form)
                        .child(header)
                        .child(sorts)
                        .children(before)
                        .child(list)
                        .children(after),
                ),
        )
    }

    /// A review's thread: the replies beside the thread line, the toggles,
    /// the composer.
    #[allow(clippy::too_many_arguments)]
    fn render_thread<H: ReviewsHost>(
        &mut self,
        review: &Review,
        i: usize,
        width: f32,
        composer_open: bool,
        now: Instant,
        frame: &mut Frame<'_>,
        window: &mut Window,
        cx: &mut Context<H>,
    ) -> Option<AnyElement> {
        let user_id = self.user_id.clone();
        let signed_in = user_id.is_some();
        let i18n = app::i18n();
        let review_id = review.id.clone();
        let (
            shown,
            parsed,
            total,
            has_replies,
            loading,
            hidden,
            expanded,
            all_len,
            voting,
            show_original,
            pulses,
            submitting,
        ) = {
            let extra = self.extra.get(&review.id)?;
            let t = &extra.thread;
            (
                t.displayed().to_vec(),
                t.parsed.clone(),
                t.total,
                !t.replies.is_empty(),
                t.loading,
                t.hidden,
                t.expanded,
                t.replies.len(),
                t.voting.clone(),
                t.show_original.clone(),
                t.pulses.clone(),
                t.submitting,
            )
        };
        if !has_replies && !composer_open {
            return None;
        }
        let effective_total = total.max(all_len as i64);
        let can_view_all = !expanded && has_replies && (shown.len() as i64) < effective_total;
        let can_load_more = !hidden && expanded && (all_len as i64) < total;
        let show_hide = !hidden && has_replies;
        let now_ms = app::now_ms();
        let mut replies = Vec::new();
        for (r, reply) in shown.iter().enumerate() {
            let Some(text) = parsed.get(&reply.id).cloned() else {
                continue;
            };
            let key = reply
                .user
                .profile_image_url
                .as_ref()
                .map(|u| (format!("avatar44:{u}"), u.clone()));
            if let Some((k, url)) = &key {
                frame.images.request(k, url, super::Recipe::Fill(44, 44));
            }
            let face = key.and_then(|(k, _)| frame.images.get(&k).map(|i| i.image.clone()));
            let banner_key = reply
                .user
                .background_image_url
                .as_ref()
                .map(|u| (format!("banner:{u}"), u.clone()));
            if let Some((k, url)) = &banner_key {
                frame.images.request(k, url, super::Recipe::MaxWidth(960));
            }
            let banner =
                banner_key.and_then(|(k, _)| frame.images.get(&k).map(|b| b.image.clone()));
            let has_banner = banner.is_some();
            let own = user_id.as_deref() == Some(reply.user.id.as_str());
            let date: SharedString = hydra_core::library::parse_iso_millis(&reply.created_at)
                .map(|at| hydra_i18n::date::format_distance(i18n.language(), at, now_ms, true))
                .unwrap_or_default()
                .into();
            let date_title: SharedString = hydra_core::library::parse_iso_millis(&reply.created_at)
                .map(|at| hydra_i18n::date::format_date_time(i18n.language(), at))
                .unwrap_or_default()
                .into();
            let name: SharedString = if reply.user.display_name.is_empty() {
                "Anonymous".into()
            } else {
                crate::app::collapse_spaces(&reply.user.display_name).into()
            };
            let profile = reply.user.id.clone();
            let profile2 = reply.user.id.clone();
            let banner_h = ((width - 36.0) * 56.0 / 388.0).clamp(64.0, 110.0);
            let header = div()
                .relative()
                .flex()
                .items_center()
                .gap(px(12.))
                .when(has_banner, |d| {
                    d.h(px(banner_h))
                        .px(px(12.))
                        .rounded(px(8.))
                        .overflow_hidden()
                })
                .children(banner.map(banner_layer))
                .child(title_tip::title(
                    avatar(face, 44.0)
                        .relative()
                        .id(("reply-avatar", i * 1000 + r))
                        .cursor_pointer()
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(crate::nav::NavEvent::Navigate(format!(
                                "/profile/{profile}"
                            )))
                        })),
                    reply.user.display_name.clone(),
                ))
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .when(has_banner, |d| {
                            d.child(banner_text_shadow(name.clone()).font_weight(FontWeight::BOLD))
                        })
                        .child(
                            div()
                                .id(("reply-name", i * 1000 + r))
                                .min_w_0()
                                .font_weight(FontWeight::BOLD)
                                .text_color(if has_banner {
                                    white(1.0)
                                } else {
                                    hex(theme::MUTED)
                                })
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_ellipsis()
                                .cursor_pointer()
                                .hover(|s| s.underline())
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.emit(crate::nav::NavEvent::Navigate(format!(
                                        "/profile/{profile2}"
                                    )))
                                }))
                                .child(name),
                        ),
                )
                .child(title_tip::title(
                    div()
                        .id(("reply-date", i * 1000 + r))
                        .relative()
                        .self_start()
                        // reply-date: the top of the centered avatar row, not
                        // the banner's edge
                        .when(has_banner, |d| {
                            d.mt(px(((banner_h - 44.0) / 2.0).max(12.0)))
                        })
                        .pr(px(if has_banner { 4. } else { 16. }))
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(if has_banner {
                            white(1.0)
                        } else {
                            hex(theme::SUBTLE)
                        })
                        .when(has_banner, |d| d.child(banner_text_shadow(date.clone())))
                        .child(date),
                    date_title,
                ));
            let show_orig = show_original.contains(&reply.id);
            let (rid, aid) = (review_id.clone(), reply.id.clone());
            let translation = text.translated_from.clone().map(|label| {
                let label = if show_orig {
                    app::tr("game_details.hide_original")
                } else {
                    label
                };
                div().pt(px(12.)).flex().child(
                    translation_toggle(format!("reply-original-{i}-{r}").into(), label).on_click(
                        cx.listener(move |page, _, _, cx| {
                            if let Some(e) = page.reviews().extra.get_mut(&rid) {
                                let set = &mut e.thread.show_original;
                                if !set.remove(&aid) {
                                    set.insert(aid.clone());
                                }
                            }
                            cx.notify();
                        }),
                    ),
                )
            });
            let original = text.original.as_ref().filter(|_| show_orig).map(|lines| {
                div().pt(px(8.)).child(self.body(
                    format!("reply-original:{}", reply.id),
                    lines,
                    theme::with_alpha(hex(theme::BODY), 0.6),
                    cx,
                ))
            });
            let busy = voting.contains(&reply.id);
            let (up_p, down_p) = pulses.get(&reply.id).copied().unwrap_or_default();
            let (up_t, down_t) = (
                progress(up_p, PULSE_MS, now),
                progress(down_p, PULSE_MS, now),
            );
            if up_t.is_some() || down_t.is_some() {
                *frame.needs_frame = true;
            }
            let (r1, a1, r2, a2) = (
                review_id.clone(),
                reply.id.clone(),
                review_id.clone(),
                reply.id.clone(),
            );
            let up_button = self.vote_button(
                VoteView {
                    key: format!("{}-up", reply.id),
                    glyph: "thumbs-up",
                    label: format_compact(reply.votes.upvotes).into(),
                    roll: None,
                    pulse: up_t,
                    active: reply.votes.has_upvoted,
                    busy,
                    compact: true,
                    enabled: signed_in,
                },
                move |page, cx| {
                    page.reviews()
                        .reviews_vote_reply(r1.clone(), a1.clone(), true, cx)
                },
                cx,
            );
            let down_button = self.vote_button(
                VoteView {
                    key: format!("{}-down", reply.id),
                    glyph: "thumbs-down",
                    label: format_compact(reply.votes.downvotes).into(),
                    roll: None,
                    pulse: down_t,
                    active: reply.votes.has_downvoted,
                    busy,
                    compact: true,
                    enabled: signed_in,
                },
                move |page, cx| {
                    page.reviews()
                        .reviews_vote_reply(r2.clone(), a2.clone(), false, cx)
                },
                cx,
            );
            let (dr, da) = (review_id.clone(), reply.id.clone());
            replies.push(
                div()
                    .flex()
                    .flex_col()
                    .child(header)
                    .child(div().h(px(8.)))
                    .child(self.body(
                        format!("reply:{}", reply.id),
                        &text.lines,
                        hex(theme::BODY),
                        cx,
                    ))
                    .children(translation)
                    .children(original)
                    .child(
                        div()
                            .mt(px(8.))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .gap(px(12.))
                                    .child(up_button)
                                    .child(down_button),
                            )
                            .when(own, |d| {
                                d.child(title_tip::title(
                                    div()
                                        .id(("reply-delete", i * 1000 + r))
                                        .size(px(24.))
                                        .rounded(px(6.))
                                        .border_1()
                                        .border_color(gpui::rgba(0xe11d484d))
                                        .bg(gpui::rgba(0xe11d481a))
                                        .transitions(|t| {
                                            t.bg(millis(200).with_easing(ease))
                                                .border_color(millis(200).with_easing(ease))
                                        })
                                        .hover(|s| {
                                            s.bg(gpui::rgba(0xe11d4833))
                                                .border_color(hex(theme::ERROR))
                                        })
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .on_click(cx.listener(move |page, _, _, cx| {
                                            page.reviews().reviews_delete_reply(
                                                dr.clone(),
                                                da.clone(),
                                                cx,
                                            )
                                        }))
                                        .child(
                                            svg()
                                                .path(icon("trash"))
                                                .size(px(14.))
                                                .text_color(hex(theme::ERROR)),
                                        ),
                                    app::tr("game_details.delete_reply"),
                                ))
                            }),
                    )
                    .into_any_element(),
            );
        }
        let (e1, e2, e3, e4) = (
            review_id.clone(),
            review_id.clone(),
            review_id.clone(),
            review_id.clone(),
        );
        let toggles = (can_view_all || can_load_more || show_hide).then(|| {
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .when(can_view_all, |d| {
                    d.child(
                        thread_toggle(
                            format!("replies-all-{i}").into(),
                            if loading {
                                app::tr("game_details.loading_replies")
                            } else {
                                i18n.t_with(
                                    "game_details.view_all_replies",
                                    &[("count", effective_total.to_string().into())],
                                )
                                .into()
                            },
                            !loading,
                        )
                        .on_click(cx.listener(move |page, _, _, cx| {
                            page.reviews().reviews_fetch_replies(e1.clone(), true, cx)
                        })),
                    )
                })
                .when(can_load_more, |d| {
                    d.child(
                        thread_toggle(
                            format!("replies-more-{i}").into(),
                            if loading {
                                app::tr("game_details.loading_replies")
                            } else {
                                app::tr("game_details.load_more_replies")
                            },
                            !loading,
                        )
                        .on_click(cx.listener(move |page, _, _, cx| {
                            page.reviews().reviews_fetch_replies(e2.clone(), false, cx)
                        })),
                    )
                })
                .when(show_hide, |d| {
                    d.child(
                        thread_toggle(
                            format!("replies-hide-{i}").into(),
                            app::tr("game_details.hide_replies"),
                            true,
                        )
                        .on_click(cx.listener(move |page, _, _, cx| {
                            page.reviews().reviews_hide_replies(&e3, cx)
                        })),
                    )
                })
        });
        let composer = (composer_open && signed_in)
            .then(|| self.render_composer(&review_id, submitting, window, cx));
        Some(
            div()
                .pt(px(16.))
                .pl(px(20.))
                .child(
                    div()
                        .relative()
                        .pl(px(16.))
                        .flex()
                        .flex_col()
                        .gap(px(16.))
                        // the thread line: a 2px line in a 10px hit area
                        .when(has_replies, |d| {
                            d.child(
                                div()
                                    .id(("thread-line", i))
                                    .absolute()
                                    .left(px(-4.))
                                    .top_0()
                                    .bottom_0()
                                    .w(px(10.))
                                    .group("thread-line")
                                    .when(!loading, |d| {
                                        d.cursor_pointer().on_click(cx.listener(
                                            move |page, _, _, cx| {
                                                // replies-toggle: hidden -> fetch, shown -> hide
                                                let hidden = page
                                                    .reviews()
                                                    .extra
                                                    .get(&e4)
                                                    .map(|e| e.thread.hidden)
                                                    .unwrap_or(false);
                                                if hidden {
                                                    page.reviews().reviews_fetch_replies(
                                                        e4.clone(),
                                                        true,
                                                        cx,
                                                    );
                                                } else {
                                                    page.reviews().reviews_hide_replies(&e4, cx);
                                                }
                                            },
                                        ))
                                    })
                                    .child(
                                        div()
                                            .absolute()
                                            .left(px(4.))
                                            .top_0()
                                            .bottom_0()
                                            .w(px(2.))
                                            .bg(white(0.12))
                                            .transitions(|t| t.bg(millis(200).with_easing(ease)))
                                            .when(!loading, |d| {
                                                d.group_hover("thread-line", |s| s.bg(white(0.32)))
                                            }),
                                    ),
                            )
                        })
                        .when(!replies.is_empty(), |d| {
                            d.child(div().flex().flex_col().gap(px(28.)).children(replies))
                        })
                        .children(toggles)
                        .children(composer),
                )
                .into_any_element(),
        )
    }

    /// The reply composer: the editor (72px), Cancel and Post.
    fn render_composer<H: ReviewsHost>(
        &mut self,
        review_id: &str,
        submitting: bool,
        window: &mut Window,
        cx: &mut Context<H>,
    ) -> AnyElement {
        let Some(editor) = self.composer.as_ref().map(|(e, _)| e.clone()) else {
            return div().into_any_element();
        };
        if std::mem::take(&mut self.focus_composer) {
            // the caret at the end
            RichEditor::focus_end(&editor, window, cx);
        }
        editor.update(cx, |e, cx| e.set_editable(!submitting, cx));
        let (blank, chars) = {
            let e = editor.read(cx);
            (e.is_blank(), e.char_count())
        };
        let can_post = !blank && !submitting && chars <= api::MAX_CHARS;
        let id = review_id.to_string();
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(editor)
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(
                        button("reply-cancel", ButtonTheme::Outline)
                            .disabled(submitting)
                            .label(app::tr("game_details.cancel"))
                            .on_click(cx.listener(|page, _, _, cx| {
                                page.reviews().reviews_reply_cancel(cx)
                            })),
                    )
                    .child(
                        primary_button(
                            "reply-post",
                            if submitting {
                                app::tr("game_details.posting_reply")
                            } else {
                                app::tr("game_details.post_reply")
                            },
                            can_post,
                        )
                        .when(can_post, |d| {
                            d.on_click(cx.listener(move |page, _, _, cx| {
                                page.reviews().reviews_post_reply(id.clone(), cx)
                            }))
                        }),
                    ),
            )
            .into_any_element()
    }
}

// ---- the game page's host ---------------------------------------------------

impl GamePage {
    /// The game page opened `/game/:shop/:objectId`: the user, the gate, the
    /// review check (custom games have no reviews).
    pub(super) fn reviews_open(&mut self, cx: &mut Context<Self>) {
        let user_id = current_user_id();
        self.reviews.user_id = user_id;
        self.reviews.shop = self.route.shop.clone();
        self.reviews.object_id = self.route.object_id.clone();
        if self.route.shop == "custom" || self.route.object_id.is_empty() {
            return;
        }
        self.reviews_refresh_playtime();
        self.reviews.reviews_check_status(cx);
    }

    /// The section, opened on its first frame.
    pub(super) fn render_reviews(
        &mut self,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if !self.loaded {
            return None;
        }
        if !self.reviews.opened {
            self.reviews.opened = true;
            self.reviews_open(cx);
        }
        let mut frame = Frame {
            images: &mut self.images,
            lazy: Some(&mut self.lazy),
            needs_frame: &mut self.needs_frame,
        };
        self.reviews
            .render_reviews(width, &mut frame, window, cx)
            .map(IntoElement::into_any_element)
    }

    pub(super) fn on_reviews_page(&mut self, page: api::ReviewPage, reset: bool) {
        self.reviews.on_reviews_page(page, reset);
    }

    pub(super) fn reviews_set_loading(&mut self, loading: bool) {
        self.reviews.reviews_set_loading(loading);
    }

    /// The library changed (playtime, added or removed): the gate follows.
    pub(super) fn reviews_refresh_playtime(&mut self) {
        let play_time = match &self.entry {
            Some(entry) => entry.game.displayed_play_time() as f64,
            // the record's playtime, even after it left the library
            None => self
                .shared
                .db
                .get_in::<serde_json::Map<String, serde_json::Value>>(
                    hydra_db::keys::GAMES,
                    &hydra_db::keys::game(&self.route.shop, &self.route.object_id),
                )
                .map(|record| hydra_core::library::LibraryGame(record.into()).displayed_play_time())
                .unwrap_or(0.0),
        };
        self.reviews.play_time = play_time;
    }

    /// The prompt's Yes: dismissed for this visit, the reviews scrolled into
    /// view.
    fn review_prompt_yes(&mut self, cx: &mut Context<Self>) {
        self.reviews.prompt_dismissed = true;
        self.scroll_to_reviews(cx);
    }

    /// The prompt's Later: hidden for 7 days.
    fn review_prompt_later(&mut self, cx: &mut Context<Self>) {
        let now = now_ms();
        app::storage_set(REVIEW_PROMPT_DISMISSED_STORAGE_KEY, &now.to_string());
        REVIEW_PROMPT_DISMISSED_AT.store(now, std::sync::atomic::Ordering::Relaxed);
        self.reviews.prompt_dismissed = true;
        cx.notify();
    }

    /// The prompt: 0 hidden, 1 holding its space while the check runs, 2 shown.
    pub(super) fn review_prompt_state(&self) -> u8 {
        let eligible = self.route.shop != "custom"
            && !self.route.object_id.is_empty()
            && self.reviews.user_id.is_some()
            && self.entry.is_some()
            && !self.reviews.prompt_dismissed
            && !review_prompt_dismissed()
            && self.reviews.play_time >= REVIEW_MIN_PLAYTIME_IN_MS;
        if !eligible || (!self.reviews.checking && self.reviews.has_reviewed) {
            0
        } else if self.reviews.checking {
            1
        } else {
            2
        }
    }
    /// The review prompt banner: invisible while the check runs (it holds
    /// its space), then fading in over 0.2s.
    pub(super) fn render_review_prompt(
        &mut self,
        column: f32,
        now: Instant,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.loaded {
            return None;
        }
        let state = self.review_prompt_state();
        if state == 0 {
            self.reviews.prompt_fade = None;
            return None;
        }
        let fade = self
            .reviews
            .prompt_fade
            .get_or_insert_with(|| Tween::new(0.0, 200.0, ease));
        if state == 2 {
            fade.set(1.0, now);
        }
        if fade.running(now) {
            self.needs_frame = true;
        }
        let alpha = fade.value(now);
        let pending = state == 1;
        Some(
            div()
                .w(px(column))
                .p(px(16.))
                .rounded(px(8.))
                .border_1()
                .border_color(white(0.05))
                .bg(white(0.02))
                .flex()
                .items_center()
                .gap(px(20.))
                .opacity(alpha)
                .when(pending, |d| d.invisible())
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .text_color(hex(theme::BODY))
                                .child(self.tr("game_details.you_seemed_to_enjoy_this_game")),
                        )
                        .child(
                            div()
                                .text_size(px(theme::SMALL_SIZE))
                                .text_color(hex(theme::MUTED))
                                .child(self.tr("game_details.would_you_recommend_this_game")),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(
                            outline_button(
                                "prompt-later",
                                None,
                                Some(self.tr("game_details.maybe_later")),
                                theme::border(),
                            )
                            .on_click(cx.listener(|page, _, _, cx| page.review_prompt_later(cx))),
                        )
                        .child(
                            primary_button("prompt-yes", self.tr("game_details.yes"), true)
                                .on_click(cx.listener(|page, _, _, cx| page.review_prompt_yes(cx))),
                        ),
                )
                .into_any_element(),
        )
    }
}

impl ReviewsHost for GamePage {
    fn reviews(&mut self) -> &mut ReviewsState {
        &mut self.reviews
    }

    fn reload_reviews(&mut self, reset: bool, _cx: &mut Context<Self>) {
        self.load_reviews(reset);
    }
}
