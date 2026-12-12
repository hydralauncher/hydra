//! A screenshot's comments in the viewer's panel, behind
//! SCREENSHOT_COMMENTS: the count and the Recent / Top toggle, the comments
//! (avatar, author, the Author badge, when, edited, the text, the votes)
//! paged 20 at a time with "Load more comments", the skeleton, failed and
//! empty states, and the composer or the notice saying why there is none.
//!
//! The composer is the rich text editor in its composer chrome: a 38px pill
//! that opens on focus, the marks under the text, Post in the corner,
//! Ctrl+Enter to post. Posting is optimistic (a pending comment first, the
//! count everywhere +1, rolled back on error). Your own comments are edited
//! in place with the same editor (Save / Cancel, Escape cancels); comments
//! you may delete (`canDelete`) ask first; other people's can be reported
//! once.

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use gpui::{
    AnyElement, App, Context, ElementId, Entity, FontWeight, InteractiveElement, IntoElement,
    MotionDurationExt, ObjectFit, ParentElement, SharedString, StatefulInteractiveElement, Styled,
    Window, div, img, millis, prelude::*, px, svg,
};
use hydra_core::api::Options;
use hydra_core::screenshots::comments::{self as logic, Comment, CommentPatch, CommentsPage};
use hydra_core::screenshots::feed::{self as feed_logic, Author, Edit, Screenshot};

use super::hub::{self, hub};
use super::viewer::Viewer;
use super::{format_distance, t, viewer_id};
use crate::assets::icon;
use crate::components::modal::{self, Confirm};
use crate::components::rich_editor::{self, RichEditor, RichEditorEvent};
use crate::components::title_tip::title;
use crate::components::toast;
use crate::components::tooltip::{self, Place};
use crate::components::{ButtonTheme, button};
use crate::theme::{self, ease, hex, white};

/// SCREENSHOT_COMMENTS_PAGE_SIZE
const PAGE: usize = feed_logic::COMMENTS_PAGE_SIZE;
/// $new-comment-highlight-duration
const HIGHLIGHT_MS: f32 = 1600.0;
/// VOTE_UNLOCK_DELAY_MS
const VOTE_UNLOCK_MS: u64 = 400;
/// The vote button: the count's roll (0.2s) and the pulse when
/// a vote turns on (scale 1, 1.2, 1 over 0.3s).
const ROLL_MS: f32 = 200.0;
const PULSE_MS: f32 = 300.0;

/// The section is drawn (the flag is checked by the caller).
pub fn enabled() -> bool {
    true
}

// ---- the comment writes' requests (this viewer's and Big Picture's) -------

/// POST /users/:owner/screenshots/:id/comments: the comment the server
/// made.
pub fn request_post(
    owner: &str,
    screenshot: &str,
    body: String,
    done: impl FnOnce(Result<Option<Comment>, String>, &mut App) + Send + 'static,
) {
    let api = crate::app::api();
    let (path, _) = feed_logic::comments_path(owner, screenshot, None, None, None);
    crate::ui_thread::spawn(
        "screenshot-comment-post",
        move || {
            api.post(
                &path,
                &serde_json::json!({ "bodyHtml": body }),
                Options::default(),
            )
            .map(|v| Comment::from_value(&v))
            .map_err(|e| e.to_string())
        },
        done,
    );
}

/// PUT /users/:owner/screenshots/:id/comments/:comment/votes/:kind.
pub fn request_vote(
    owner: &str,
    screenshot: &str,
    comment: &str,
    kind: &str,
    done: impl FnOnce(Result<(), String>, &mut App) + Send + 'static,
) {
    let api = crate::app::api();
    let path = feed_logic::comment_vote_path(owner, screenshot, comment, kind);
    crate::ui_thread::spawn(
        "screenshot-comment-vote",
        move || {
            api.put(&path, &serde_json::Value::Null, Options::default())
                .map(|_| ())
                .map_err(|e| e.to_string())
        },
        done,
    );
}

/// PATCH the comment's body: the comment as saved.
pub fn request_edit(
    owner: &str,
    screenshot: &str,
    comment: &str,
    body: String,
    done: impl FnOnce(Result<Option<Comment>, String>, &mut App) + Send + 'static,
) {
    let api = crate::app::api();
    let path = feed_logic::comment_path(owner, screenshot, comment);
    crate::ui_thread::spawn(
        "screenshot-comment-edit",
        move || {
            api.patch(
                &path,
                &serde_json::json!({ "bodyHtml": body }),
                Options::default(),
            )
            .map(|v| Comment::from_value(&v))
            .map_err(|e| e.to_string())
        },
        done,
    );
}

/// DELETE the comment.
pub fn request_comment_delete(
    owner: &str,
    screenshot: &str,
    comment: &str,
    done: impl FnOnce(Result<(), String>, &mut App) + Send + 'static,
) {
    let api = crate::app::api();
    let path = feed_logic::comment_path(owner, screenshot, comment);
    crate::ui_thread::spawn(
        "screenshot-comment-delete",
        move || {
            api.delete(&path, Options::default())
                .map(|_| ())
                .map_err(|e| e.to_string())
        },
        done,
    );
}

/// POST the comment's report (`normalize_report`'s body).
pub fn request_comment_report(
    owner: &str,
    screenshot: &str,
    comment: &str,
    body: serde_json::Value,
    done: impl FnOnce(Result<(), String>, &mut App) + Send + 'static,
) {
    let api = crate::app::api();
    let path = feed_logic::comment_report_path(owner, screenshot, comment);
    crate::ui_thread::spawn(
        "screenshot-comment-report",
        move || {
            api.post(&path, &body, Options::default())
                .map(|_| ())
                .map_err(|e| e.to_string())
        },
        done,
    );
}

pub struct State {
    screenshot_id: String,
    owner_id: String,
    sort: &'static str,
    items: Vec<Comment>,
    total: Option<i64>,
    next_cursor: Option<String>,
    loading: bool,
    failed: bool,
    loaded: bool,
    request: u64,
    pending: HashSet<String>,
    /// the comment just posted and when (the 1.6s highlight)
    new_comment: Option<(String, Instant)>,
    /// The composer (the comment editor without Cancel).
    composer: Entity<RichEditor>,
    /// The comment being edited and its editor.
    editing: Option<Editing>,
    /// the comments reported this session
    reported: HashSet<String>,
    /// the latest edit per comment (an older answer
    /// doesn't undo a newer edit).
    edit_versions: HashMap<String, u64>,
    scroll: gpui::ScrollHandle,
    pending_seq: u64,
    /// The vote buttons' animations, by comment id.
    vote_fx: HashMap<String, VoteFx>,
    _subs: Vec<gpui::Subscription>,
}

/// One comment's vote animations: each count's roll (the count it leaves,
/// whether it grew, since when) and each button's pulse.
#[derive(Default)]
struct VoteFx {
    up: Option<(i64, bool, Instant)>,
    down: Option<(i64, bool, Instant)>,
    up_pulse: Option<Instant>,
    down_pulse: Option<Instant>,
}

impl VoteFx {
    /// A vote changed `before` into `after` (the optimistic vote or its
    /// rollback): the changed counts roll, a vote turning on pulses.
    fn note(&mut self, before: &Comment, after: &Comment) {
        let now = Instant::now();
        if after.upvotes != before.upvotes {
            self.up = Some((before.upvotes, after.upvotes > before.upvotes, now));
        }
        if after.downvotes != before.downvotes {
            self.down = Some((before.downvotes, after.downvotes > before.downvotes, now));
        }
        let on = |c: &Comment, kind: &str| c.my_vote.as_deref() == Some(kind);
        if on(after, "UPVOTE") && !on(before, "UPVOTE") {
            self.up_pulse = Some(now);
        }
        if on(after, "DOWNVOTE") && !on(before, "DOWNVOTE") {
            self.down_pulse = Some(now);
        }
    }
}

/// An animation's progress 0..1 while it runs.
fn progress(started: Option<Instant>, ms: f32, now: Instant) -> Option<f32> {
    let t = now.saturating_duration_since(started?).as_secs_f32() * 1000.0 / ms;
    (t < 1.0).then_some(t)
}

struct Editing {
    id: String,
    editor: Entity<RichEditor>,
    /// The field takes the focus on its first frame.
    focus: bool,
    _sub: gpui::Subscription,
}

/// The comment editor: at most `COMMENT_MAX_LENGTH` characters of plain
/// text, the HTML under `COMMENT_HTML_MAX_LENGTH`, Ctrl+Enter submits.
fn comment_options(id: &str, placeholder: SharedString) -> rich_editor::Options {
    let mut opts = rich_editor::Options::new(id.to_string(), feed_logic::COMMENT_MAX_LENGTH);
    opts.measure = rich_editor::Measure::PlainHtml;
    opts.html_max = Some(feed_logic::COMMENT_HTML_MAX_LENGTH);
    opts.placeholder = Some(placeholder);
    opts.submit_shortcut = true;
    opts
}

impl State {
    fn new(s: &Screenshot, cx: &mut Context<Viewer>) -> Self {
        // the composer: a 38px pill, the marks under the text, Post
        let mut opts = comment_options("comment-composer", t("comment_placeholder"));
        opts.variant = rich_editor::Variant::Composer;
        opts.min_height = 37.0;
        opts.padding = (8.0, 16.0);
        opts.max_height = Some(200.0);
        opts.submit_label = Some(t("post_comment"));
        opts.submit_tooltip = Some(t("comment_submit_shortcut"));
        let composer = cx.new(|cx| RichEditor::new(opts, "", cx));
        let screenshot = s.clone();
        let sub = cx.subscribe(
            &composer,
            move |_: &mut Viewer, _, ev: &RichEditorEvent, cx| match ev {
                RichEditorEvent::Submit => {
                    // the viewer is mid-update here
                    let weak = cx.entity().downgrade();
                    let screenshot = screenshot.clone();
                    cx.defer(move |cx| post(weak, screenshot, cx));
                }
                _ => cx.notify(),
            },
        );
        State {
            screenshot_id: s.id.clone(),
            owner_id: s.owner.id.clone(),
            sort: "newest",
            items: Vec::new(),
            total: None,
            next_cursor: None,
            loading: false,
            failed: false,
            loaded: false,
            request: 0,
            pending: HashSet::new(),
            new_comment: None,
            composer,
            editing: None,
            reported: HashSet::new(),
            edit_versions: HashMap::new(),
            scroll: gpui::ScrollHandle::new(),
            pending_seq: 0,
            vote_fx: HashMap::new(),
            _subs: vec![sub],
        }
    }

    /// A comment editor has the focus (keys are for it).
    pub fn editor_focused(&self, window: &Window, cx: &App) -> bool {
        let focused = |e: &Entity<RichEditor>| {
            gpui::Focusable::focus_handle(e.read(cx), cx).is_focused(window)
        };
        focused(&self.composer) || self.editing.as_ref().is_some_and(|e| focused(&e.editor))
    }
}

fn with_state(
    viewer: &gpui::WeakEntity<Viewer>,
    cx: &mut App,
    f: impl FnOnce(&mut State, &mut Context<Viewer>),
) {
    let _ = viewer.update(cx, |v, cx| {
        if let Some(state) = v.comments.as_mut() {
            f(state, cx);
            cx.notify();
        }
    });
}

/// GET the comments (the first page when `cursor` is None).
fn load(v: &mut Viewer, cursor: Option<String>, cx: &mut Context<Viewer>) {
    let Some(state) = v.comments.as_mut() else {
        return;
    };
    if cursor.is_none() {
        state.request += 1;
    }
    let request = state.request;
    state.loading = true;
    state.failed = false;
    let (path, query) = feed_logic::comments_path(
        &state.owner_id,
        &state.screenshot_id,
        cursor.as_deref(),
        Some(PAGE),
        Some(state.sort),
    );
    let api = crate::app::api();
    let signed_in = viewer_id().is_some();
    let weak = cx.entity().downgrade();
    let first = cursor.is_none();
    crate::ui_thread::spawn(
        "screenshot-comments",
        move || {
            api.get(
                &path,
                &query,
                Options {
                    needs_auth: signed_in,
                    timeout: None,
                },
            )
            .map(|v| CommentsPage::from_value(&v))
            .map_err(|e| e.to_string())
        },
        move |result, cx| {
            with_state(&weak, cx, |state, _| {
                if state.request != request {
                    return;
                }
                state.loading = false;
                state.loaded = true;
                match result {
                    Ok(page) => {
                        if first {
                            // the pending ones stay on top
                            let pending: Vec<Comment> = state
                                .items
                                .iter()
                                .filter(|c| c.is_pending())
                                .cloned()
                                .collect();
                            state.items = pending;
                        }
                        let known: HashSet<String> =
                            state.items.iter().map(|c| c.id.clone()).collect();
                        state
                            .items
                            .extend(page.items.into_iter().filter(|c| !known.contains(&c.id)));
                        state.total = Some(page.total);
                        state.next_cursor = page.next_cursor;
                    }
                    Err(error) => {
                        log::error!(target: "renderer", "Failed to load screenshot comments: {error}");
                        if first {
                            state.failed = true;
                        }
                    }
                }
            });
        },
    );
}

/// Post: a pending comment, the count +1 everywhere, then POST.
fn post(viewer: gpui::WeakEntity<Viewer>, s: Screenshot, cx: &mut App) {
    let Some(me) = crate::app::user_details() else {
        crate::services::auth::sign_in(cx);
        return;
    };
    let author = Author {
        id: me
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string(),
        display_name: me
            .get("displayName")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string(),
        profile_image_url: me
            .get("profileImageUrl")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        background_image_url: None,
    };
    let Ok(Some((pending_id, body))) = viewer.update(cx, |v, cx| {
        let state = v.comments.as_mut()?;
        // the editor's HTML, normalized
        let sent = state.composer.read(cx).html();
        let body = logic::normalize_body(&sent);
        if body.is_empty() {
            return None;
        }
        state.pending_seq += 1;
        let pending_id = format!("pending:{}", state.pending_seq);
        let comment = logic::pending_comment(
            pending_id.clone(),
            body.clone(),
            author,
            crate::app::now_ms(),
        );
        state.items.insert(0, comment);
        state.pending.insert(pending_id.clone());
        state.new_comment = Some((pending_id.clone(), Instant::now()));
        state.total = Some(state.total.unwrap_or(0) + 1);
        // cleared at once: the comment is pending already
        state
            .composer
            .update(cx, |e, cx| e.clear_if_unchanged(&sent, cx));
        cx.notify();
        Some((pending_id, body))
    }) else {
        return;
    };
    hub::apply_everywhere(&s.id, &Edit::CommentDelta(1), cx);
    let screenshot = s.clone();
    request_post(&s.owner.id, &s.id, body, move |result, cx| match result {
        Ok(created) => {
            let hidden = created.as_ref().is_some_and(|c| c.is_hidden);
            with_state(&viewer, cx, |state, _| {
                state.pending.remove(&pending_id);
                if let Some(created) = created
                    && let Some(slot) = state.items.iter_mut().find(|c| c.id == pending_id)
                {
                    if let Some((id, _)) = state.new_comment.as_mut()
                        && *id == pending_id
                    {
                        *id = created.id.clone();
                    }
                    *slot = created;
                }
            });
            if hidden {
                hub::apply_everywhere(&screenshot.id, &Edit::CommentDelta(-1), cx);
            }
            toast::success(t("comment_posted"), cx);
        }
        Err(error) => {
            log::error!(target: "renderer", "Failed to post screenshot comment: {error}");
            with_state(&viewer, cx, |state, _| {
                state.pending.remove(&pending_id);
                state.items.retain(|c| c.id != pending_id);
                state.total = state.total.map(|t| (t - 1).max(0));
                state.new_comment = None;
            });
            hub::apply_everywhere(&screenshot.id, &Edit::CommentDelta(-1), cx);
            let code = feed_logic::api_error_code(&error);
            toast::error(t(logic::write_error_key(code, "comment_post_failed")), cx);
        }
    });
}

/// Vote: optimistic, the buttons wait 400ms after the answer.
fn vote(
    viewer: gpui::WeakEntity<Viewer>,
    s: &Screenshot,
    comment: &Comment,
    kind: &'static str,
    cx: &mut App,
) {
    if viewer_id().is_none() {
        crate::services::auth::sign_in(cx);
        return;
    }
    let id = comment.id.clone();
    let previous = CommentPatch {
        upvotes: Some(comment.upvotes),
        downvotes: Some(comment.downvotes),
        my_vote: Some(comment.my_vote.clone()),
        ..CommentPatch::default()
    };
    let voted = logic::voted(comment, kind);
    let mut started = false;
    with_state(&viewer, cx, |state, _| {
        if state.pending.contains(&id) {
            return;
        }
        started = true;
        state.pending.insert(id.clone());
        if let Some(c) = state.items.iter_mut().find(|c| c.id == id) {
            let before = c.clone();
            voted.apply(c);
            state
                .vote_fx
                .entry(id.clone())
                .or_default()
                .note(&before, c);
        }
    });
    if !started {
        return;
    }
    request_vote(&s.owner.id, &s.id, &comment.id, kind, move |result, cx| {
        if let Err(error) = result {
            log::error!(target: "renderer", "Failed to vote on screenshot comment: {error}");
            with_state(&viewer, cx, |state, _| {
                if let Some(c) = state.items.iter_mut().find(|c| c.id == id) {
                    let before = c.clone();
                    previous.apply(c);
                    state
                        .vote_fx
                        .entry(id.clone())
                        .or_default()
                        .note(&before, c);
                }
            });
            let code = feed_logic::api_error_code(&error);
            toast::error(t(logic::write_error_key(code, "comment_vote_failed")), cx);
        }
        let weak = viewer.clone();
        cx.spawn(async move |cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(VOTE_UNLOCK_MS))
                .await;
            let _ = cx.update(|cx| {
                with_state(&weak, cx, |state, _| {
                    state.pending.remove(&id);
                })
            });
        })
        .detach();
    });
}

/// Edit: the comment's text in the editor, focused at its end.
fn start_edit(viewer: &gpui::WeakEntity<Viewer>, s: &Screenshot, comment: &Comment, cx: &mut App) {
    let comment = comment.clone();
    let screenshot = s.clone();
    let _ = viewer.update(cx, |v, cx| {
        let Some(state) = v.comments.as_mut() else {
            return;
        };
        let mut opts = comment_options("comment-edit", t("edit_comment_placeholder"));
        // .screenshot-comments__editor .rich-text-editor__input
        opts.min_height = 64.0;
        opts.max_height = Some(200.0);
        opts.padding = (8.0, 12.0);
        opts.escape = true;
        let editor = cx.new(|cx| RichEditor::new(opts, &comment.body_html, cx));
        let id = comment.id.clone();
        let sub = cx.subscribe(
            &editor,
            move |v: &mut Viewer, _, ev: &RichEditorEvent, cx| {
                let weak = cx.entity().downgrade();
                match ev {
                    RichEditorEvent::Submit => {
                        let target = v
                            .comments
                            .as_ref()
                            .and_then(|st| st.items.iter().find(|c| c.id == id).cloned());
                        if let Some(target) = target {
                            // the viewer is mid-update here
                            let screenshot = screenshot.clone();
                            cx.defer(move |cx| save_edit(weak, &screenshot, &target, cx));
                        }
                    }
                    RichEditorEvent::Escape => {
                        if let Some(state) = v.comments.as_mut() {
                            state.editing = None;
                        }
                        cx.notify();
                    }
                    RichEditorEvent::Changed => cx.notify(),
                }
            },
        );
        state.editing = Some(Editing {
            id: comment.id.clone(),
            editor,
            focus: true,
            _sub: sub,
        });
        cx.notify();
    });
}

/// Cancel the edit.
fn cancel_edit(viewer: &gpui::WeakEntity<Viewer>, cx: &mut App) {
    with_state(viewer, cx, |state, _| state.editing = None);
}

/// Save the edit: the new text shows at once (edited now), then PATCH; a
/// failure puts the confirmed text back unless a newer edit replaced it.
fn save_edit(viewer: gpui::WeakEntity<Viewer>, s: &Screenshot, comment: &Comment, cx: &mut App) {
    let Ok(Some((body, version))) = viewer.update(cx, |v, cx| {
        let state = v.comments.as_mut()?;
        let editing = state.editing.as_ref().filter(|e| e.id == comment.id)?;
        let body = logic::normalize_body(&editing.editor.read(cx).html());
        if body.is_empty() || state.pending.contains(&comment.id) {
            return None;
        }
        state.editing = None;
        cx.notify();
        if body == comment.body_html {
            return None;
        }
        let version = state.edit_versions.get(&comment.id).copied().unwrap_or(0) + 1;
        state.edit_versions.insert(comment.id.clone(), version);
        if let Some(c) = state.items.iter_mut().find(|c| c.id == comment.id) {
            c.body_html = body.clone();
            c.edited_at = Some(crate::app::now_ms());
        }
        Some((body, version))
    }) else {
        return;
    };
    let confirmed = CommentPatch {
        body_html: Some(comment.body_html.clone()),
        edited_at: Some(comment.edited_at),
        ..CommentPatch::default()
    };
    let id = comment.id.clone();
    request_edit(&s.owner.id, &s.id, &comment.id, body, move |result, cx| {
        let mut latest = false;
        with_state(&viewer, cx, |state, _| {
            latest = state.edit_versions.get(&id).copied() == Some(version);
        });
        match result {
            Ok(updated) => {
                if latest {
                    with_state(&viewer, cx, |state, _| {
                        if let Some(updated) = updated
                            && let Some(c) = state.items.iter_mut().find(|c| c.id == id)
                        {
                            logic::edit_patch(&updated).apply(c);
                        }
                    });
                    toast::success(t("comment_updated"), cx);
                }
            }
            Err(error) => {
                log::error!(target: "renderer", "Failed to edit screenshot comment: {error}");
                let code = feed_logic::api_error_code(&error);
                with_state(&viewer, cx, |state, _| {
                    if code == Some("screenshots/comment-not-found") {
                        state.items.retain(|c| c.id != id);
                    } else if latest && let Some(c) = state.items.iter_mut().find(|c| c.id == id) {
                        confirmed.apply(c);
                    }
                });
                toast::error(t(logic::write_error_key(code, "comment_edit_failed")), cx);
            }
        }
    });
}

/// Delete: the confirmation, then DELETE; gone already counts.
fn request_delete(
    viewer: gpui::WeakEntity<Viewer>,
    s: &Screenshot,
    comment: &Comment,
    cx: &mut App,
) {
    let (screenshot, comment) = (s.clone(), comment.clone());
    let confirm = Confirm::new(
        t("delete_comment_title"),
        t("delete_comment_description"),
        t("delete"),
        t("cancel"),
        true,
        move |_, cx| {
            let id = comment.id.clone();
            let mut started = false;
            with_state(&viewer, cx, |state, _| {
                started = state.pending.insert(id.clone());
            });
            if !started {
                modal::finish_confirm(cx);
                return;
            }
            let hidden = comment.is_hidden;
            let screenshot_id = screenshot.id.clone();
            request_comment_delete(
                &screenshot.owner.id,
                &screenshot.id,
                &comment.id,
                move |result, cx| {
                    modal::finish_confirm(cx);
                    let code = result.as_ref().err().and_then(|e| feed_logic::api_error_code(e));
                    let gone = result.is_ok() || code == Some("screenshots/comment-not-found");
                    with_state(&viewer, cx, |state, _| {
                        state.pending.remove(&id);
                        if gone {
                            state.items.retain(|c| c.id != id);
                        }
                        if result.is_ok() {
                            state.total = Some((state.total.unwrap_or(1) - 1).max(0));
                        }
                    });
                    match result {
                        Ok(()) => {
                            if !hidden {
                                hub::apply_everywhere(&screenshot_id, &Edit::CommentDelta(-1), cx);
                            }
                            toast::success(t("comment_deleted"), cx);
                        }
                        Err(error) => {
                            log::error!(target: "renderer", "Failed to delete screenshot comment: {error}");
                            toast::error(t(logic::write_error_key(code, "comment_delete_failed")), cx);
                        }
                    }
                },
            );
        },
    )
    .keep_open();
    modal::confirm(confirm, cx);
}

/// Report: the report modal, then the report.
fn request_report(
    viewer: gpui::WeakEntity<Viewer>,
    s: &Screenshot,
    comment: &Comment,
    cx: &mut App,
) {
    use crate::components::content_report;
    let (screenshot, comment) = (s.clone(), comment.clone());
    content_report::open(
        content_report::Spec {
            title: t("report_comment"),
            reason_label: t("report_comment_reason_label"),
            reasons: feed_logic::COMMENT_REPORT_REASONS
                .iter()
                .map(|r| (r.to_string(), t(&format!("report_reason_{r}"))))
                .collect(),
            max_description: Some(feed_logic::REPORT_DESCRIPTION_MAX_LENGTH),
        },
        move |reason, description, cx| {
            let id = comment.id.clone();
            let mut started = false;
            with_state(&viewer, cx, |state, _| {
                started = state.pending.insert(id.clone());
            });
            if !started {
                return;
            }
            content_report::set_submitting(true, cx);
            let body = feed_logic::normalize_report(&reason, description.as_deref());
            let viewer = viewer.clone();
            request_comment_report(
                &screenshot.owner.id,
                &screenshot.id,
                &comment.id,
                body,
                move |result, cx| {
                    content_report::set_submitting(false, cx);
                    let code = result
                        .as_ref()
                        .err()
                        .and_then(|e| feed_logic::api_error_code(e));
                    let reported = result.is_ok() || code == Some("screenshots/already-reported");
                    let gone = code == Some("screenshots/comment-not-found");
                    with_state(&viewer, cx, |state, _| {
                        state.pending.remove(&id);
                        if reported {
                            state.reported.insert(id.clone());
                        }
                        if gone {
                            state.items.retain(|c| c.id != id);
                        }
                    });
                    match (&result, code) {
                        (Ok(()), _) => {
                            toast::success(t("comment_reported"), cx);
                            content_report::close(cx);
                        }
                        (Err(_), Some("screenshots/already-reported")) => {
                            toast::success(t("comment_already_reported"), cx);
                            content_report::close(cx);
                        }
                        (Err(_), Some("screenshots/report-rate-limited")) => {
                            toast::error(t("report_rate_limited"), cx);
                        }
                        (Err(error), code) => {
                            log::error!(target: "renderer", "Failed to report screenshot comment: {error}");
                            toast::error(t(logic::write_error_key(code, "report_failed")), cx);
                            if gone {
                                content_report::close(cx);
                            }
                        }
                    }
                },
            );
        },
        |_| {},
        cx,
    );
}

/// .screenshot-comments__tool: 26px, radius 4, $body at .72 (1 and a white
/// .08 background on hover, the error color for --danger), 0.2s.
fn tool_button(
    id: String,
    glyph: &'static str,
    tip: SharedString,
    danger: bool,
    disabled: bool,
) -> gpui::Stateful<gpui::Div> {
    let el = div()
        .id(ElementId::Name(id.clone().into()))
        .size(px(26.))
        .rounded(px(4.))
        .flex()
        .items_center()
        .justify_center()
        .bg(white(0.0))
        .text_color(hex(theme::BODY))
        .opacity(if disabled { 0.5 } else { 0.72 })
        .transitions(|tr| {
            tr.bg(millis(200).with_easing(ease))
                .opacity(millis(200).with_easing(ease))
        })
        .map(|d| {
            if disabled {
                d.cursor(gpui::CursorStyle::OperationNotAllowed)
            } else {
                d.cursor_pointer()
                    .hover(|st| st.bg(white(0.08)).opacity(1.0))
            }
        })
        .group(SharedString::from(id.clone()))
        .child(
            svg()
                .path(icon(glyph))
                .size(px(14.))
                .text_color(hex(theme::BODY))
                .when(danger && !disabled, |d| {
                    d.group_hover(SharedString::from(id.clone()), |st| {
                        st.text_color(hex(theme::ERROR))
                    })
                }),
        );
    tooltip::attach(el, id, tip, Place::Top)
}

fn avatar(url: Option<&str>, size: f32, now: Instant, cx: &mut App) -> AnyElement {
    let device = (size * crate::app::scale()).ceil() as u32;
    let pic = url
        .filter(|u| !u.is_empty())
        .map(|u| hub(cx).update(cx, |h, hcx| h.picture(u, device, now, hcx)));
    div()
        .size(px(size))
        .flex_none()
        .rounded(px(4.))
        .overflow_hidden()
        .bg(white(0.1))
        .flex()
        .items_center()
        .justify_center()
        .map(|d| match pic.and_then(|p| p.image) {
            Some(image) => d.child(
                img(image)
                    .size_full()
                    .rounded(px(4.))
                    .object_fit(ObjectFit::Cover),
            ),
            None => d.child(
                svg()
                    .path(icon("person"))
                    .size(px(size / 2.0))
                    .text_color(hex(theme::BODY)),
            ),
        })
        .into_any_element()
}

/// .screenshot-comments__vote: the vote button's hover, the count rolling 10px with a fade when it changes (0.2s, in from
/// below when it grows), the button pulsing when its vote turns on, and the
/// upvote_comment / downvote_comment tooltip (sign_in_to_vote signed out).
#[allow(clippy::too_many_arguments)]
fn vote_button(
    id: String,
    glyph: &'static str,
    count: i64,
    active: bool,
    disabled: bool,
    roll: Option<(i64, bool, f32)>,
    pulse: Option<f32>,
    tip: SharedString,
    on_click: Option<Box<dyn Fn(&mut App) + 'static>>,
) -> AnyElement {
    let group: SharedString = id.clone().into();
    // scale 1, 1.2, 1 over 0.3s: keyframes at 0, .5, 1, easeInOut per
    // segment
    let scale = pulse
        .map(|t| {
            if t < 0.5 {
                1.0 + 0.2 * theme::ease_in_out(t * 2.0)
            } else {
                1.2 - 0.2 * theme::ease_in_out(t * 2.0 - 1.0)
            }
        })
        .unwrap_or(1.0);
    let line = 16.0;
    let label = |n: i64| SharedString::from(n.to_string());
    // the digits take the button's color; span { overflow: hidden } clips
    // the roll
    let text = |l: SharedString| {
        div()
            .absolute()
            .left_0()
            .line_height(px(line))
            .font_weight(FontWeight::MEDIUM)
            .child(l)
    };
    let digits = match roll {
        Some((prev, increasing, t)) => {
            // the old count leaves first (to -10px when the count grows,
            // fading), then the new one comes in from the other side
            let (prev, next) = (label(prev), label(count));
            let exit = (t * 2.0).min(1.0);
            let enter = (t * 2.0 - 1.0).max(0.0);
            let dir = if increasing { 1.0 } else { -1.0 };
            div()
                .relative()
                .h(px(line))
                .min_w(px(7.0))
                .overflow_hidden()
                // the wider label holds the box
                .child(
                    div()
                        .invisible()
                        .line_height(px(line))
                        .font_weight(FontWeight::MEDIUM)
                        .child(if prev.len() > next.len() {
                            prev.clone()
                        } else {
                            next.clone()
                        }),
                )
                .when(t < 0.5, |d| {
                    d.child(
                        text(prev)
                            .top(px(-10.0 * dir * theme::ease_in_out(exit)))
                            .opacity(1.0 - exit),
                    )
                })
                .child(
                    text(next)
                        .top(px(10.0 * dir * (1.0 - theme::ease_in_out(enter))))
                        .opacity(if t < 0.5 { 0.0 } else { enter }),
                )
        }
        None => div()
            .min_w(px(7.0))
            .line_height(px(line))
            .font_weight(FontWeight::MEDIUM)
            .child(label(count)),
    };
    let el = div()
        .id(ElementId::Name(group.clone()))
        .flex()
        .items_center()
        .gap(px(4.))
        .px(px(4.))
        .py(px(2.))
        .rounded(px(6.))
        .border_1()
        .border_color(white(0.0))
        .bg(white(0.0))
        .text_size(px(theme::SMALL_SIZE))
        .text_color(hex(theme::BODY))
        .transitions(|tr| {
            tr.bg(millis(200).with_easing(ease))
                .border_color(millis(200).with_easing(ease))
                .text_color(millis(200).with_easing(ease))
        })
        .map(|d| {
            if disabled {
                d.opacity(0.5)
                    .cursor(gpui::CursorStyle::OperationNotAllowed)
            } else {
                d.cursor_pointer().hover(|s| {
                    s.bg(hex(0x2a2a2a))
                        .border_color(white(0.2))
                        .text_color(hex(theme::MUTED))
                })
            }
        })
        .when_some(on_click.filter(|_| !disabled), |d, f| {
            d.on_click(move |_, _, cx| f(cx))
        })
        .child(
            svg()
                .path(icon(if active {
                    if glyph == "thumbs-up" {
                        "thumbs-up-fill"
                    } else {
                        "thumbs-down-fill"
                    }
                } else {
                    glyph
                }))
                .size(px(14.))
                .text_color(if active {
                    hex(theme::MUTED)
                } else {
                    hex(theme::BODY)
                }),
        )
        .child(digits);
    let el = tooltip::attach(el, id, tip, Place::Top);
    crate::components::grow::scaled(el.flex_none(), scale).into_any_element()
}

/// The section under the panel's details.
pub fn render(
    v: &mut Viewer,
    s: &Screenshot,
    window: &mut Window,
    cx: &mut Context<Viewer>,
) -> AnyElement {
    let now = Instant::now();
    if v.comments.as_ref().is_none_or(|c| c.screenshot_id != s.id) {
        v.comments = Some(State::new(s, cx));
        load(v, None, cx);
    }
    let weak = cx.entity().downgrade();
    let signed_in = viewer_id().is_some();
    // the comment editor takes the focus, caret at the end
    if let Some(editing) = v
        .comments
        .as_mut()
        .and_then(|st| st.editing.as_mut())
        .filter(|e| e.focus)
    {
        editing.focus = false;
        let editor = editing.editor.clone();
        RichEditor::focus_end(&editor, window, cx);
    }
    let state = v.comments.as_ref().expect("comments");
    let count = state.total.unwrap_or(s.comment_count);
    let heading: SharedString = if count > 0 {
        crate::app::tr_count(
            "screenshots.comments_title",
            count as f64,
            &[("count", count.to_string().into())],
        )
    } else {
        t("comments")
    };
    let sort = state.sort;
    let sort_toggle = (count > 1).then(|| {
        let weak = weak.clone();
        super::widgets::segmented_small(
            "comments-sort",
            sort,
            vec![
                ("newest", t("sort_recent"), Some("history")),
                ("top", t("sort_top"), Some("flame")),
            ],
            std::rc::Rc::new(move |value, _, cx| {
                let _ = weak.update(cx, |v, cx| {
                    if let Some(state) = v.comments.as_mut() {
                        state.sort = value;
                        state.items.retain(|c| c.is_pending());
                    }
                    load(v, None, cx);
                    cx.notify();
                });
            }),
        )
    });
    let heading = div()
        .flex_none()
        .px(px(16.))
        .py(px(12.))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.))
        .border_b_1()
        .border_color(theme::border())
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .whitespace_nowrap()
                .text_size(px(theme::BODY_SIZE))
                .font_weight(FontWeight::BOLD)
                .text_color(hex(theme::MUTED))
                .child(
                    svg()
                        .path(icon("comment"))
                        .size(px(16.))
                        .text_color(hex(theme::MUTED)),
                )
                .child(heading),
        )
        .children(sort_toggle);
    // ---- the list
    let initial = state.loading && state.items.is_empty();
    let mut feed: Vec<AnyElement> = Vec::new();
    let mut animating = false;
    if state.failed {
        let weak = weak.clone();
        feed.push(
            div()
                .p(px(16.))
                .flex()
                .flex_col()
                .items_start()
                .gap(px(8.))
                .text_size(px(theme::SMALL_SIZE))
                .text_color(hex(theme::BODY))
                .child(div().opacity(0.8).child(t("comments_load_failed")))
                .child(
                    button("comments-retry", ButtonTheme::Outline)
                        .label(t("retry"))
                        .on_click(move |_, _, cx| {
                            let _ = weak.update(cx, |v, cx| load(v, None, cx));
                        }),
                )
                .into_any_element(),
        );
    } else if initial || !state.loaded {
        // the skeleton
        let started = v.opened_at();
        for _ in 0..4 {
            let bar = |w: Option<f32>| {
                crate::components::skeleton::skeleton(w, 12.0, 4.0, started, hex(0x444444))
            };
            feed.push(
                div()
                    .px(px(16.))
                    .py(px(12.))
                    .flex()
                    .gap(px(12.))
                    .border_b_1()
                    .border_color(white(0.05))
                    .child(crate::components::skeleton::skeleton(
                        Some(32.0),
                        32.0,
                        4.0,
                        started,
                        hex(0x444444),
                    ))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(div().w(gpui::relative(0.4)).child(bar(None)))
                            .child(bar(None))
                            .child(div().w(gpui::relative(0.65)).child(bar(None))),
                    )
                    .into_any_element(),
            );
        }
        animating = true;
    } else if state.items.is_empty() {
        feed.push(
            div()
                .flex_1()
                .px(px(16.))
                .py(px(24.))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(8.))
                .child(
                    div()
                        .size(px(48.))
                        .rounded_full()
                        .bg(hex(theme::DARK_BACKGROUND))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            svg()
                                .path(icon("comment-discussion-24"))
                                .size(px(24.))
                                .text_color(hex(theme::BODY)),
                        ),
                )
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(theme::MUTED))
                        .child(t("no_comments")),
                )
                .into_any_element(),
        );
    } else {
        let items = state.items.clone();
        let pending = state.pending.clone();
        let state_reported = state.reported.clone();
        // each comment's vote animations now: (up roll, down roll, up pulse,
        // down pulse)
        type Roll = Option<(i64, bool, f32)>;
        let vote_fx: HashMap<String, (Roll, Roll, Option<f32>, Option<f32>)> = state
            .vote_fx
            .iter()
            .map(|(id, fx)| {
                let roll = |r: Option<(i64, bool, Instant)>| {
                    r.and_then(|(prev, up, at)| {
                        progress(Some(at), ROLL_MS, now).map(|t| (prev, up, t))
                    })
                };
                (
                    id.clone(),
                    (
                        roll(fx.up),
                        roll(fx.down),
                        progress(fx.up_pulse, PULSE_MS, now),
                        progress(fx.down_pulse, PULSE_MS, now),
                    ),
                )
            })
            .collect();
        let highlight = state.new_comment.clone();
        let has_more = state.next_cursor.is_some();
        let loading = state.loading;
        for c in &items {
            let is_pending = pending.contains(&c.id);
            let glow = highlight
                .as_ref()
                .filter(|(id, _)| *id == c.id && !is_pending)
                .map(|(_, at)| now.duration_since(*at).as_secs_f32() * 1000.0 / HIGHLIGHT_MS)
                .filter(|t| *t < 1.0);
            animating |= glow.is_some();
            // the body as rich text, sanitized (a plain-text body becomes one
            // paragraph per line)
            let body_html = hydra_core::html_sanitizer::sanitize_comment_html(
                &hydra_core::rich_text::to_rich_text_html(&c.body_html),
            );
            let profile = super::profile_path(&c.author.id);
            let profile_name = profile.clone();
            let when = format_distance(c.created_at);
            // .rich-text-content's own block layout (margins, lists,
            // quotes, code), not the review markdown bridge
            let body = div()
                .text_size(px(theme::BODY_SIZE))
                .line_height(gpui::relative(1.5))
                .text_color(hex(theme::MUTED))
                .child(super::rich_body::render(
                    &body_html,
                    super::rich_body::Profile::main_window(),
                    window,
                ));
            let editing = state
                .editing
                .as_ref()
                .filter(|e| e.id == c.id)
                .map(|e| e.editor.clone());
            let (s_up, s_down, c_up, c_down) = (s.clone(), s.clone(), c.clone(), c.clone());
            let (w_up, w_down) = (weak.clone(), weak.clone());
            let (up_roll, down_roll, up_pulse, down_pulse) =
                vote_fx.get(&c.id).copied().unwrap_or_default();
            animating |= up_roll.is_some()
                || down_roll.is_some()
                || up_pulse.is_some()
                || down_pulse.is_some();
            // the vote's tooltip: the action, or sign_in_to_vote signed out
            let vote_tip = |key: &str| {
                if signed_in {
                    t(key)
                } else {
                    t("sign_in_to_vote")
                }
            };
            let votes = div()
                .flex()
                .items_center()
                .gap(px(2.))
                .child(vote_button(
                    format!("comment-up-{}", c.id),
                    "thumbs-up",
                    c.upvotes,
                    c.my_vote.as_deref() == Some("UPVOTE"),
                    is_pending,
                    up_roll,
                    up_pulse,
                    vote_tip("upvote_comment"),
                    Some(Box::new(move |cx: &mut App| {
                        vote(w_up.clone(), &s_up, &c_up, "UPVOTE", cx)
                    })),
                ))
                .child(vote_button(
                    format!("comment-down-{}", c.id),
                    "thumbs-down",
                    c.downvotes,
                    c.my_vote.as_deref() == Some("DOWNVOTE"),
                    is_pending,
                    down_roll,
                    down_pulse,
                    vote_tip("downvote_comment"),
                    Some(Box::new(move |cx: &mut App| {
                        vote(w_down.clone(), &s_down, &c_down, "DOWNVOTE", cx)
                    })),
                ));
            // the tools: edit (yours), report (others', signed in), delete
            // (canDelete)
            let reported = state_reported.contains(&c.id);
            let mut tools = div().flex().items_center().gap(px(2.));
            if c.is_own {
                let (w, s2, c2) = (weak.clone(), s.clone(), c.clone());
                tools = tools.child(
                    tool_button(
                        format!("comment-edit-{}", c.id),
                        "pencil-14",
                        t("edit_comment"),
                        false,
                        is_pending,
                    )
                    .when(!is_pending, |d| {
                        d.on_click(move |_, _, cx| start_edit(&w, &s2, &c2, cx))
                    }),
                );
            }
            if !c.is_own && signed_in {
                let (w, s2, c2) = (weak.clone(), s.clone(), c.clone());
                let off = is_pending || reported;
                tools = tools.child(
                    tool_button(
                        format!("comment-report-{}", c.id),
                        "report",
                        t(if reported {
                            "reported"
                        } else {
                            "report_comment"
                        }),
                        false,
                        off,
                    )
                    .when(!off, |d| {
                        d.on_click(move |_, _, cx| request_report(w.clone(), &s2, &c2, cx))
                    }),
                );
            }
            if c.can_delete {
                let (w, s2, c2) = (weak.clone(), s.clone(), c.clone());
                tools = tools.child(
                    tool_button(
                        format!("comment-delete-{}", c.id),
                        "trash-14",
                        t("delete_comment"),
                        true,
                        is_pending,
                    )
                    .when(!is_pending, |d| {
                        d.on_click(move |_, _, cx| request_delete(w.clone(), &s2, &c2, cx))
                    }),
                );
            }
            let avatar_el = avatar(c.author.profile_image_url.as_deref(), 32.0, now, cx);
            feed.push(
                div()
                    .px(px(16.))
                    .py(px(12.))
                    .flex()
                    .gap(px(12.))
                    .border_b_1()
                    .border_color(white(0.05))
                    .when_some(glow, |d, t| d.bg(white(0.08 * (1.0 - ease(t)))))
                    .child(
                        div()
                            .id(ElementId::Name(format!("comment-avatar-{}", c.id).into()))
                            .flex_none()
                            .self_start()
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                super::viewer::close_viewer(cx);
                                crate::shell::navigate(profile.clone(), cx);
                            })
                            .child(avatar_el),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                div()
                                    .min_w_0()
                                    .flex()
                                    .flex_wrap()
                                    .items_baseline()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .id(ElementId::Name(
                                                format!("comment-author-{}", c.id).into(),
                                            ))
                                            .min_w_0()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .text_size(px(theme::HINT_SIZE))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(hex(theme::MUTED))
                                            .cursor_pointer()
                                            .hover(|s| s.underline())
                                            .on_click(move |_, _, cx| {
                                                super::viewer::close_viewer(cx);
                                                crate::shell::navigate(profile_name.clone(), cx);
                                            })
                                            .child(crate::app::collapse_spaces(
                                                &c.author.display_name,
                                            )),
                                    )
                                    .when(c.author.id == s.owner.id, |d| {
                                        d.child(
                                            div()
                                                .px(px(4.))
                                                .rounded(px(4.))
                                                .bg(white(0.08))
                                                .text_size(px(theme::TINY_SIZE))
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(hex(theme::MUTED))
                                                .child(t("comment_author_badge")),
                                        )
                                    })
                                    .child(
                                        div()
                                            .flex()
                                            .gap(px(4.))
                                            .whitespace_nowrap()
                                            .text_size(px(theme::SMALL_SIZE))
                                            .text_color(hex(theme::BODY))
                                            .opacity(0.7)
                                            // its title: the date and time (created or edited)
                                            .child(title(
                                                div()
                                                    .id(ElementId::Name(
                                                        format!("comment-when-{}", c.id).into(),
                                                    ))
                                                    .child(when),
                                                super::format_date_time(c.created_at),
                                            ))
                                            .when_some(c.edited_at, |d, edited_at| {
                                                d.child("·").child(title(
                                                    div()
                                                        .id(ElementId::Name(
                                                            format!("comment-edited-{}", c.id)
                                                                .into(),
                                                        ))
                                                        .italic()
                                                        .child(t("comment_edited")),
                                                    super::format_date_time(edited_at),
                                                ))
                                            }),
                                    ),
                            )
                            .map(|d| match &editing {
                                // the comment editor with Cancel / Save
                                Some(editor) => {
                                    // submitting while the comment is pending
                                    editor.update(cx, |e, cx| e.set_submitting(is_pending, cx));
                                    let can_save = editor.read(cx).can_submit();
                                    let (w_cancel, w_save) = (weak.clone(), weak.clone());
                                    let (s_save, c_save) = (s.clone(), c.clone());
                                    let save =
                                        div()
                                            .id(ElementId::Name(
                                                format!("comment-save-{}", c.id).into(),
                                            ))
                                            .child(
                                                button(
                                                    SharedString::from(format!(
                                                        "comment-save-btn-{}",
                                                        c.id
                                                    )),
                                                    ButtonTheme::Primary,
                                                )
                                                .disabled(!can_save)
                                                .label(t("save"))
                                                .on_click(move |_, _, cx| {
                                                    save_edit(w_save.clone(), &s_save, &c_save, cx)
                                                }),
                                            );
                                    d.child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(8.))
                                            .child(editor.clone())
                                            .child(
                                                div()
                                                    .flex()
                                                    .justify_end()
                                                    .gap(px(8.))
                                                    .child(
                                                        button(
                                                            SharedString::from(format!(
                                                                "comment-cancel-{}",
                                                                c.id
                                                            )),
                                                            ButtonTheme::Outline,
                                                        )
                                                        .disabled(is_pending)
                                                        .label(t("cancel"))
                                                        .on_click(move |_, _, cx| {
                                                            cancel_edit(&w_cancel, cx)
                                                        }),
                                                    )
                                                    .child(tooltip::attach(
                                                        save,
                                                        format!("comment-save-tip-{}", c.id),
                                                        t("comment_submit_shortcut"),
                                                        Place::Top,
                                                    )),
                                            ),
                                    )
                                }
                                None => d.child(body).child(
                                    div()
                                        .ml(px(-4.))
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(8.))
                                        .child(votes)
                                        .child(tools),
                                ),
                            }),
                    )
                    .into_any_element(),
            );
        }
        if has_more {
            let weak = weak.clone();
            let cursor = state.next_cursor.clone();
            feed.push(
                div()
                    .my(px(12.))
                    .flex()
                    .justify_center()
                    .child(
                        button("comments-more", ButtonTheme::Outline)
                            .label(t(if loading {
                                "loading_comments"
                            } else {
                                "load_more_comments"
                            }))
                            .disabled(loading)
                            .on_click(move |_, _, cx| {
                                let cursor = cursor.clone();
                                let _ = weak.update(cx, |v, cx| load(v, cursor, cx));
                            }),
                    )
                    .into_any_element(),
            );
        }
    }
    // ---- the composer
    let composer_state = logic::composer_state(s, signed_in);
    let composer: AnyElement = if composer_state == "ready" {
        state.composer.clone().into_any_element()
    } else {
        div()
            .p(px(12.))
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .rounded(px(6.))
            .border_1()
            .border_dashed()
            .border_color(theme::border())
            .text_size(px(theme::SMALL_SIZE))
            .text_color(hex(theme::BODY))
            .child(t(logic::composer_notice_key(composer_state)))
            .when(composer_state == "signed_out", |d| {
                d.child(
                    button("comments-sign-in", ButtonTheme::Outline)
                        .label(t("sign_in"))
                        .on_click(|_, _, cx| crate::services::auth::sign_in(cx)),
                )
            })
            .into_any_element()
    };
    if animating {
        window.request_animation_frame();
    }
    let scroll = state.scroll.clone();
    div()
        .flex_1()
        .min_h(px(160.))
        .flex()
        .flex_col()
        .border_t_1()
        .border_color(theme::border())
        .child(heading)
        .child(
            div()
                .id("comments-feed")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&scroll)
                .flex()
                .flex_col()
                .children(feed),
        )
        .child(
            div()
                .flex_none()
                .px(px(16.))
                .py(px(12.))
                .border_t_1()
                .border_color(theme::border())
                .bg(hex(theme::BACKGROUND))
                .child(composer),
        )
        .into_any_element()
}
