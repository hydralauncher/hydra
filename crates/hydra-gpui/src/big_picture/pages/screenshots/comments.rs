//! The lightbox's comments.
//!
//! The header (the count, the Recent / Popular sort when there are two or
//! more), the list (skeletons while the first page loads, the failure with
//! Retry, the empty state), each comment (the author, when, "edited", the
//! text, the votes and the options menu), Load more, and the composer: the
//! main app's rich text editor drawn in Big Picture's box, its B / I / U
//! toggles, the counter, Send (Save and Cancel while editing a comment).
//!
//! Writes, all through the main app's requests (`screenshot_ui::request_*`)
//! and refused by the API client in a test run (tests never press them):
//! a vote (optimistic, the buttons wait 500ms after the answer), a new
//! comment (a pending one first, the count everywhere +1; a failure puts
//! the text back as a restored draft), an edit (shown at once, the confirmed
//! text back on failure unless a newer edit replaced it), a delete (after
//! its confirmation) and a report (the report modal with the comment
//! reasons). The options menu holds Edit (your own, while comments are
//! allowed), Delete (when the comment can be deleted) and Report (someone
//! else's).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Entity, FocusHandle, Focusable, FontWeight, HighlightStyle,
    InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement,
    Styled, Subscription, Window, div, prelude::*, px,
};
use gpui_elements::editable_text::{EditableTextState, text_area};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_core::rich_text::{BOLD, ITALIC, Marks, UNDERLINE};
use hydra_core::screenshots::comments::{self as logic, Comment, CommentPatch, CommentsPage};
use hydra_core::screenshots::feed::{self as feed_logic, Author, Edit, Patch, Screenshot};

use crate::app::tr;
use crate::big_picture::components::button::{Button, Size, Variant};
use crate::big_picture::components::context_menu::{self, ContextMenu, ContextMenuItem};
use crate::big_picture::components::input::{self, FieldInfo};
use crate::big_picture::components::modal::ModalMotion;
use crate::big_picture::components::{exact, icon, outline, toast, virtual_keyboard};
use crate::big_picture::nav::{self, Handler, elements::FocusItem, elements::Group};
use crate::big_picture::theme;
use crate::components::input_viewport::boxed_area_viewport;
use crate::components::rich_editor::{self, RichEditor};
use crate::theme::white;

/// How long the vote buttons wait after an answer.
const VOTE_UNLOCK_MS: u64 = 500;
/// How long a comment just posted stays highlighted.
const HIGHLIGHT_MS: f32 = 1600.;
/// The skeletons shown while the first page loads.
const SKELETONS: usize = 3;

/// The panel's navigation order.
const ORDER_SORT: f64 = -1.;
const ORDER_STATUS: f64 = 0.;
const ORDER_FIRST_COMMENT: f64 = 1.;
const ORDER_LOAD_MORE: f64 = 1_000_000.;
const ORDER_COMPOSER_INPUT: f64 = 1_000_001.;
const ORDER_COMPOSER_TOOLBAR: f64 = 1_000_002.;

/// The comments panel's focus ids.
pub struct PanelIds {
    pub region: String,
    pub composer_region: String,
    pub input: String,
    pub bold: String,
    pub italic: String,
    pub underline: String,
    pub send: String,
    pub cancel_edit: String,
    pub sign_in: String,
    pub load_more: String,
    pub retry: String,
    pub sort: String,
}

pub fn panel_ids(screenshot_id: &str) -> PanelIds {
    let id = |name: &str| format!("screenshot-comments-{name}:{screenshot_id}");
    PanelIds {
        region: format!("screenshot-comments:{screenshot_id}"),
        composer_region: id("composer"),
        input: id("input"),
        bold: id("bold"),
        italic: id("italic"),
        underline: id("underline"),
        send: id("send"),
        cancel_edit: id("cancel-edit"),
        sign_in: id("sign-in"),
        load_more: id("load-more"),
        retry: id("retry"),
        sort: id("sort"),
    }
}

/// One comment's focus ids.
struct CommentIds {
    region: String,
    upvote: String,
    downvote: String,
    more: String,
}

fn comment_ids(comment_id: &str) -> CommentIds {
    CommentIds {
        region: format!("screenshot-comment:{comment_id}"),
        upvote: format!("screenshot-comment-upvote:{comment_id}"),
        downvote: format!("screenshot-comment-downvote:{comment_id}"),
        more: format!("screenshot-comment-more:{comment_id}"),
    }
}

/// What the panel draws of an editor, kept current by its observer (the
/// lightbox renders without the app context).
#[derive(Clone, Default)]
struct EditorView {
    highlights: Vec<(Range<usize>, HighlightStyle)>,
    count: usize,
    html_len: usize,
    active: Marks,
    html: String,
}

/// A rich text editor of the panel and its registration as a field.
struct Editor {
    entity: Entity<RichEditor>,
    text: Entity<EditableTextState>,
    focus: FocusHandle,
    info: Rc<RefCell<FieldInfo>>,
    view: Rc<RefCell<EditorView>>,
    scroll: gpui::ScrollHandle,
    _sub: Subscription,
}

/// The confirmed text of a comment with edits in flight.
struct Confirmed {
    body: String,
    edited_at: Option<i64>,
    version: u64,
    in_flight: u32,
}

#[derive(Default)]
struct State {
    /// The screenshot the panel is for.
    screenshot: Option<String>,
    /// The comments with a vote in flight.
    voting: HashSet<String>,
    /// The open menu: the comment and where it opens.
    menu: Option<(Comment, (f32, f32))>,
    /// The comment to delete, whether the delete runs, and the confirmation's
    /// motion.
    deleting: Option<Comment>,
    delete_busy: bool,
    delete_motion: ModalMotion,
    /// The comment being edited and its editor.
    editing: Option<Comment>,
    edit_editor: Option<Editor>,
    /// The new comment's editor (its draft stays while one is edited).
    composer: Option<Editor>,
    /// The comment just posted and when (the highlight).
    new_comment: Option<(String, Instant)>,
    pending_seq: u64,
    edit_versions: HashMap<String, u64>,
    confirmed: HashMap<String, Confirmed>,
    /// The drafts of failed posts by `viewer id:screenshot id`, oldest first.
    drafts: HashMap<String, VecDeque<String>>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn redraw(cx: &mut App) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |_, cx| cx.notify());
    }
}

fn t(key: &str) -> SharedString {
    exact(&tr(&format!("big_picture.{key}")))
}

fn viewer_id() -> Option<String> {
    crate::app::user_details()
        .and_then(|u| u.get("id").and_then(|v| v.as_str()).map(str::to_string))
}

fn draft_key(screenshot_id: &str) -> String {
    format!("{}:{screenshot_id}", viewer_id().unwrap_or_default())
}

fn show_error(error: &str, cx: &mut App) {
    toast::show_error(
        super::error_message(feed_logic::api_error_code(error)),
        super::settings_toast(),
        cx,
    );
}

fn show_success(key: &str, cx: &mut App) {
    toast::show_success(t(key).to_string(), super::settings_toast(), cx);
}

fn snapshot(editor: &Entity<RichEditor>, cx: &App) -> EditorView {
    let e = editor.read(cx);
    EditorView {
        highlights: e.mark_highlights(),
        count: e.char_count(),
        html_len: e.html_len(),
        active: e.active_marks(cx),
        html: e.html(),
    }
}

/// A rich text editor held to the comment's length (counted as plain
/// text), registered for the virtual keyboard (it submits on Enter; the
/// keyboard sits on its left).
fn make_editor(initial_html: &str, input_id: &str, cx: &mut App) -> Editor {
    let mut opts = rich_editor::Options::new("bp-comment", feed_logic::COMMENT_MAX_LENGTH);
    opts.measure = rich_editor::Measure::PlainHtml;
    opts.html_max = Some(feed_logic::COMMENT_HTML_MAX_LENGTH);
    let entity = cx.new(|cx| RichEditor::new(opts, initial_html, cx));
    let text = entity.read(cx).text_state();
    let focus = text.read(cx).focus_handle(cx);
    let info = input::register(&text, &focus);
    {
        let mut info = info.borrow_mut();
        info.rich = true;
        info.focus_item = Some(input_id.to_string());
        // the composer's left: 12px left of the editor
        info.side_anchor = Some((input_id.to_string(), 12.));
        info.submit = Some(Handler::new(|window, cx| submit(window, cx)));
    }
    let view = Rc::new(RefCell::new(snapshot(&entity, cx)));
    let shown = view.clone();
    let sub = cx.observe(&entity, move |entity, cx| {
        *shown.borrow_mut() = snapshot(&entity, cx);
        redraw(cx);
    });
    Editor {
        entity,
        text,
        focus,
        info,
        view,
        scroll: gpui::ScrollHandle::new(),
        _sub: sub,
    }
}

/// The panel follows the screenshot shown: a new one starts with no menu,
/// no edit and a fresh composer holding its restored draft, if any.
pub fn prepare(shot: &Screenshot, cx: &mut App) {
    let same = STATE.with(|s| s.borrow().screenshot.as_deref() == Some(shot.id.as_str()));
    if same {
        return;
    }
    let input_id = panel_ids(&shot.id).input;
    let editor = make_editor("", &input_id, cx);
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.screenshot = Some(shot.id.clone());
        s.menu = None;
        s.editing = None;
        s.edit_editor = None;
        s.new_comment = None;
        s.composer = Some(editor);
    });
    apply_restored_draft(&shot.id, cx);
}

/// Whether the panel is for this screenshot now.
pub fn is_for(screenshot_id: &str) -> bool {
    STATE.with(|s| s.borrow().screenshot.as_deref() == Some(screenshot_id))
}

/// The viewer closed.
pub fn reset() {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let drafts = std::mem::take(&mut s.drafts);
        *s = State::default();
        s.drafts = drafts;
    });
}

/// The sort changed: no highlighted comment.
pub fn sort_changed() {
    STATE.with(|s| s.borrow_mut().new_comment = None);
}

/// The oldest failed draft into an empty composer, then off the list.
fn apply_restored_draft(screenshot_id: &str, cx: &mut App) {
    let key = draft_key(screenshot_id);
    let target = STATE.with(|s| {
        let s = s.borrow();
        let draft = s.drafts.get(&key)?.front()?.clone();
        Some((s.composer.as_ref()?.entity.clone(), draft))
    });
    let Some((entity, draft)) = target else {
        return;
    };
    if !entity.read(cx).is_blank() {
        return;
    }
    entity.update(cx, |e, cx| e.set_html(&draft, cx));
    STATE.with(|s| {
        if let Some(list) = s.borrow_mut().drafts.get_mut(&key) {
            list.pop_front();
        }
    });
}

/// The shown screenshot's comments, for a write.
fn with_page<R>(screenshot_id: &str, f: impl FnOnce(&mut CommentsPage) -> R) -> Option<R> {
    super::lightbox::with_comments(screenshot_id, f)
}

/// Patches a comment in the list.
fn replace_comment(screenshot_id: &str, id: &str, patch: &CommentPatch) {
    with_page(screenshot_id, |page| {
        for c in page.items.iter_mut().filter(|c| c.id == id) {
            patch.apply(c);
        }
    });
}

/// The comment count changed by `delta`, on every copy of the screenshot.
fn count_changed(screenshot_id: &str, delta: i64, cx: &mut App) {
    crate::big_picture::apply_screenshot_edit(screenshot_id, &Edit::CommentDelta(delta), cx);
}

/// A comment gone from the list; a counted one lowers the count.
fn drop_comment(screenshot_id: &str, id: &str, cx: &mut App) {
    let removed = with_page(screenshot_id, |page| {
        let at = page.items.iter().position(|c| c.id == id)?;
        let removed = page.items.remove(at);
        if !removed.is_hidden {
            page.total = (page.total - 1).max(0);
        }
        Some(removed)
    })
    .flatten();
    let Some(removed) = removed else { return };
    if !removed.is_hidden {
        count_changed(screenshot_id, -1, cx);
    }
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        if s.editing.as_ref().is_some_and(|c| c.id == removed.id) {
            s.editing = None;
            s.edit_editor = None;
        }
    });
}

/// Drops a pending comment.
fn remove_pending(screenshot_id: &str, pending_id: &str, cx: &mut App) {
    with_page(screenshot_id, |page| {
        let listed = page.items.iter().any(|c| c.id == pending_id);
        page.items.retain(|c| c.id != pending_id);
        if listed {
            page.total = (page.total - 1).max(0);
        }
    });
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        if s.new_comment
            .as_ref()
            .is_some_and(|(id, _)| id == pending_id)
        {
            s.new_comment = None;
        }
    });
    count_changed(screenshot_id, -1, cx);
}

/// The shown screenshot.
fn shown() -> Option<Screenshot> {
    super::lightbox::shown_screenshot()
}

/// Votes on a comment.
fn vote(comment: Comment, kind: &'static str, cx: &mut App) {
    if viewer_id().is_none() {
        crate::services::auth::sign_in(cx);
        return;
    }
    let Some(shot) = shown() else { return };
    let started = STATE.with(|s| {
        let mut s = s.borrow_mut();
        if s.voting.contains(&comment.id) || comment.is_pending() {
            return false;
        }
        s.voting.insert(comment.id.clone())
    });
    if !started {
        return;
    }
    let previous = CommentPatch {
        upvotes: Some(comment.upvotes),
        downvotes: Some(comment.downvotes),
        my_vote: Some(comment.my_vote.clone()),
        ..CommentPatch::default()
    };
    replace_comment(&shot.id, &comment.id, &logic::voted(&comment, kind));
    redraw(cx);
    let (screenshot_id, id) = (shot.id.clone(), comment.id.clone());
    crate::screenshot_ui::request_vote(
        &shot.owner.id,
        &shot.id,
        &comment.id,
        kind,
        move |result, cx| {
            if let Err(error) = result {
                log::error!("Failed to vote on the screenshot comment: {error}");
                if feed_logic::api_error_code(&error) == Some("screenshots/comment-not-found") {
                    drop_comment(&screenshot_id, &id, cx);
                } else {
                    replace_comment(&screenshot_id, &id, &previous);
                }
                show_error(&error, cx);
            }
            redraw(cx);
            cx.spawn(async move |cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(VOTE_UNLOCK_MS))
                    .await;
                let _ = cx.update(|cx| {
                    STATE.with(|s| s.borrow_mut().voting.remove(&id));
                    redraw(cx);
                });
            })
            .detach();
        },
    );
}

/// The composer's editor now (the edit's while editing).
fn current_editor() -> Option<(Entity<RichEditor>, FocusHandle, bool)> {
    STATE.with(|s| {
        let s = s.borrow();
        match (&s.editing, &s.edit_editor, &s.composer) {
            (Some(_), Some(e), _) => Some((e.entity.clone(), e.focus.clone(), true)),
            (None, _, Some(e)) => Some((e.entity.clone(), e.focus.clone(), false)),
            _ => None,
        }
    })
}

/// Submits the editor: the keyboard leaves the editor, then the text goes
/// out (a new comment's editor clears on success).
fn submit(window: &mut Window, cx: &mut App) {
    let Some((entity, focus, editing)) = current_editor() else {
        return;
    };
    let (can, html) = {
        let e = entity.read(cx);
        (e.can_submit(), e.html())
    };
    if !can {
        return;
    }
    virtual_keyboard::request_close(&focus, false, window);
    let Some(shot) = shown() else { return };
    let accepted = submit_body(&shot, &html, cx);
    if accepted && !editing {
        entity.update(cx, |e, cx| e.clear_if_unchanged(&html, cx));
    }
    redraw(cx);
}

/// Submits the text: an edit, or a new comment.
fn submit_body(shot: &Screenshot, html: &str, cx: &mut App) -> bool {
    let body = logic::normalize_body(html);
    if body.is_empty() {
        return false;
    }
    let editing = STATE.with(|s| s.borrow().editing.clone());
    if let Some(editing) = editing {
        let target = with_page(&shot.id, |page| {
            page.items.iter().find(|c| c.id == editing.id).cloned()
        })
        .flatten()
        .unwrap_or(editing);
        if body != target.body_html {
            save_edit(shot, &target, body);
        }
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.editing = None;
            s.edit_editor = None;
        });
        return true;
    }
    let Some(me) = crate::app::user_details() else {
        return false;
    };
    let field = |k: &str| me.get(k).and_then(|v| v.as_str()).map(str::to_string);
    let author = Author {
        id: field("id").unwrap_or_default(),
        display_name: field("displayName").unwrap_or_default(),
        profile_image_url: field("profileImageUrl"),
        background_image_url: None,
    };
    let pending_id = STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.pending_seq += 1;
        format!("pending:{}", s.pending_seq)
    });
    let pending = logic::pending_comment(
        pending_id.clone(),
        body.clone(),
        author,
        crate::app::now_ms(),
    );
    with_page(&shot.id, |page| {
        page.items.insert(0, pending.clone());
        page.total += 1;
    });
    STATE.with(|s| s.borrow_mut().new_comment = Some((pending_id.clone(), Instant::now())));
    count_changed(&shot.id, 1, cx);
    publish(shot, pending);
    true
}

/// Posts a pending comment.
fn publish(shot: &Screenshot, pending: Comment) {
    let screenshot = shot.clone();
    crate::screenshot_ui::request_post(
        &shot.owner.id,
        &shot.id,
        pending.body_html.clone(),
        move |result, cx| {
            let sid = screenshot.id.clone();
            match result {
                Ok(None) => remove_pending(&sid, &pending.id, cx),
                Ok(Some(created)) => {
                    show_success("screenshots_comment_posted", cx);
                    let shown = with_page(&sid, |page| {
                        let pending_shown = page.items.iter().any(|c| c.id == pending.id);
                        let created_shown = page.items.iter().any(|c| c.id == created.id);
                        if pending_shown {
                            page.items.retain(|c| c.id != created.id);
                            for c in page.items.iter_mut().filter(|c| c.id == pending.id) {
                                *c = created.clone();
                            }
                        } else if created_shown {
                            for c in page.items.iter_mut().filter(|c| c.id == created.id) {
                                *c = created.clone();
                            }
                        } else {
                            page.items.insert(0, created.clone());
                        }
                        (pending_shown, created_shown)
                    });
                    let newest = STATE.with(|s| {
                        let mut s = s.borrow_mut();
                        let newest = s
                            .new_comment
                            .as_ref()
                            .is_some_and(|(id, _)| *id == pending.id);
                        if newest && let Some((id, _)) = s.new_comment.as_mut() {
                            *id = created.id.clone();
                        }
                        newest && s.editing.is_none()
                    });
                    // the focus moves to the new comment when the composer kept it
                    // and holds no new text
                    let blank = STATE.with(|s| {
                        s.borrow()
                            .composer
                            .as_ref()
                            .is_none_or(|e| logic::normalize_body(&e.view.borrow().html).is_empty())
                    });
                    if newest
                        && !created.is_hidden
                        && blank
                        && nav::current_focus_id().as_deref()
                            == Some(panel_ids(&sid).input.as_str())
                        && let Some(window) = cx.active_window()
                    {
                        let upvote = comment_ids(&created.id).upvote;
                        let _ = window.update(cx, |_, window, _| {
                            nav::request_focus_when_available(&upvote, window)
                        });
                    }
                    match shown {
                        Some((true, _)) => {
                            if created.is_hidden {
                                with_page(&sid, |page| page.total = (page.total - 1).max(0));
                                count_changed(&sid, -1, cx);
                            }
                        }
                        Some((false, created_shown)) => {
                            if created.is_hidden {
                                count_changed(&sid, -1, cx);
                            } else if !created_shown {
                                with_page(&sid, |page| page.total += 1);
                            }
                        }
                        None => {}
                    }
                }
                Err(error) => {
                    log::error!("Failed to post the screenshot comment: {error}");
                    remove_pending(&sid, &pending.id, cx);
                    let key = draft_key(&sid);
                    STATE.with(|s| {
                        s.borrow_mut()
                            .drafts
                            .entry(key)
                            .or_default()
                            .push_back(pending.body_html.clone())
                    });
                    apply_restored_draft(&sid, cx);
                    if feed_logic::api_error_code(&error) == Some("screenshots/comments-disabled") {
                        crate::big_picture::apply_screenshot_edit(
                            &sid,
                            &Edit::Patch(Patch {
                                comments_enabled: Some(false),
                                can_comment: Some(false),
                                ..Patch::default()
                            }),
                            cx,
                        );
                    }
                    show_error(&error, cx);
                }
            }
            redraw(cx);
        },
    );
}

/// Saves an edit: the new text shows at once, the confirmed one comes back
/// on a failure unless a newer edit replaced it.
fn save_edit(shot: &Screenshot, target: &Comment, body: String) {
    let version = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let version = s.edit_versions.get(&target.id).copied().unwrap_or(0) + 1;
        s.edit_versions.insert(target.id.clone(), version);
        let confirmed = s.confirmed.entry(target.id.clone()).or_insert(Confirmed {
            body: target.body_html.clone(),
            edited_at: target.edited_at,
            version: 0,
            in_flight: 0,
        });
        confirmed.in_flight += 1;
        version
    });
    replace_comment(
        &shot.id,
        &target.id,
        &CommentPatch {
            body_html: Some(body.clone()),
            edited_at: Some(Some(crate::app::now_ms())),
            ..CommentPatch::default()
        },
    );
    let (sid, id, was_hidden) = (shot.id.clone(), target.id.clone(), target.is_hidden);
    let sent = body.clone();
    crate::screenshot_ui::request_edit(
        &shot.owner.id,
        &shot.id,
        &target.id,
        body,
        move |result, cx| {
            let latest =
                STATE.with(|s| s.borrow().edit_versions.get(&id).copied() == Some(version));
            match result {
                Ok(updated) => {
                    STATE.with(|s| {
                        if let Some(c) = s.borrow_mut().confirmed.get_mut(&id)
                            && version > c.version
                        {
                            c.body = updated
                                .as_ref()
                                .map_or(sent.clone(), |u| u.body_html.clone());
                            c.edited_at = updated
                                .as_ref()
                                .and_then(|u| u.edited_at)
                                .or(Some(crate::app::now_ms()));
                            c.version = version;
                        }
                    });
                    if latest {
                        show_success("screenshots_comment_updated", cx);
                        if let Some(updated) = &updated {
                            replace_comment(&sid, &id, &logic::edit_patch(updated));
                            if updated.is_hidden != was_hidden {
                                let delta = if updated.is_hidden { -1 } else { 1 };
                                with_page(&sid, |page| page.total = (page.total + delta).max(0));
                                count_changed(&sid, delta, cx);
                            }
                        }
                    }
                }
                Err(error) => {
                    log::error!("Failed to edit the screenshot comment: {error}");
                    if feed_logic::api_error_code(&error) == Some("screenshots/comment-not-found") {
                        drop_comment(&sid, &id, cx);
                    } else if latest {
                        let back = STATE.with(|s| {
                            s.borrow()
                                .confirmed
                                .get(&id)
                                .map(|c| (c.body.clone(), c.edited_at))
                        });
                        if let Some((body, edited_at)) = back {
                            replace_comment(
                                &sid,
                                &id,
                                &CommentPatch {
                                    body_html: Some(body),
                                    edited_at: Some(edited_at),
                                    ..CommentPatch::default()
                                },
                            );
                        }
                    }
                    show_error(&error, cx);
                }
            }
            // the last answer in: the confirmed text stays
            let done = STATE.with(|s| {
                let mut s = s.borrow_mut();
                let c = s.confirmed.get_mut(&id)?;
                c.in_flight = c.in_flight.saturating_sub(1);
                if c.in_flight > 0 {
                    return None;
                }
                s.confirmed.remove(&id).map(|c| (c.body, c.edited_at))
            });
            if let Some((body, edited_at)) = done {
                let differs = with_page(&sid, |page| {
                    page.items.iter().any(|c| c.id == id && c.body_html != body)
                })
                .unwrap_or(false);
                if differs {
                    replace_comment(
                        &sid,
                        &id,
                        &CommentPatch {
                            body_html: Some(body),
                            edited_at: Some(edited_at),
                            ..CommentPatch::default()
                        },
                    );
                }
            }
            redraw(cx);
        },
    );
}

/// Edits a comment in the composer, the focus on its field.
fn start_edit(comment: Comment, window: &mut Window, cx: &mut App) {
    let Some(shot) = shown() else { return };
    let input_id = panel_ids(&shot.id).input;
    let editor = make_editor(&comment.body_html, &input_id, cx);
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.editing = Some(comment);
        s.edit_editor = Some(editor);
    });
    // on the next frame, after the menu's layer is gone (it gives the
    // focus back to the more button first)
    window.on_next_frame(move |window, _| {
        window.on_next_frame(move |window, _| {
            nav::set_focus(&input_id, window);
        });
    });
    redraw(cx);
}

/// Cancels the edit.
fn cancel_edit(cx: &mut App) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.editing = None;
        s.edit_editor = None;
    });
    redraw(cx);
}

/// Opens a comment's menu: under the more button, 200px to its left.
fn open_menu(comment: Comment, cx: &mut App) {
    let at = nav::item_bounds(&comment_ids(&comment.id).more)
        .map(|b| (f32::from(b.left()) - 200., f32::from(b.bottom()) + 8.))
        .unwrap_or((0., 0.));
    context_menu::opened();
    STATE.with(|s| s.borrow_mut().menu = Some((comment, at)));
    redraw(cx);
}

fn close_menu(cx: &mut App) {
    STATE.with(|s| s.borrow_mut().menu = None);
    redraw(cx);
}

/// The delete confirmed.
fn confirm_delete(cx: &mut App) {
    let Some(comment) = STATE.with(|s| s.borrow().deleting.clone()) else {
        return;
    };
    let Some(shot) = shown() else { return };
    STATE.with(|s| s.borrow_mut().delete_busy = true);
    redraw(cx);
    let ids = panel_ids(&shot.id);
    let refocus = if viewer_id().is_some() {
        ids.input
    } else {
        ids.sign_in
    };
    let sid = shot.id.clone();
    let cid = comment.id.clone();
    crate::screenshot_ui::request_comment_delete(
        &shot.owner.id,
        &shot.id,
        &cid,
        move |result, cx| {
            let close_after_removal = |cx: &mut App| {
                drop_comment(&sid, &comment.id, cx);
                if let Some(window) = cx.active_window() {
                    let refocus = refocus.clone();
                    let _ = window.update(cx, |_, window, _| {
                        nav::request_focus_when_available(&refocus, window)
                    });
                }
                STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    s.deleting = None;
                    s.delete_motion.set_visible(false, Instant::now());
                });
            };
            match result {
                Ok(()) => {
                    close_after_removal(cx);
                    show_success("screenshots_comment_deleted", cx);
                }
                Err(error) => {
                    log::error!("Failed to delete the screenshot comment: {error}");
                    if feed_logic::api_error_code(&error) == Some("screenshots/comment-not-found") {
                        close_after_removal(cx);
                    }
                    show_error(&error, cx);
                }
            }
            STATE.with(|s| s.borrow_mut().delete_busy = false);
            redraw(cx);
        },
    );
}

/// Whether a comment has the options menu.
fn has_menu(comment: &Comment, can_comment: bool, signed_in: bool) -> bool {
    !comment.is_pending()
        && ((comment.is_own && can_comment) || comment.can_delete || (!comment.is_own && signed_in))
}

/// The menu's items.
fn menu_items(comment: &Comment, shot: &Screenshot) -> Vec<ContextMenuItem> {
    let mut items = Vec::new();
    if comment.is_own && shot.can_comment {
        let target = comment.clone();
        items.push(
            ContextMenuItem::new("edit", t("screenshots_comment_edit"))
                .icon("pencil-simple", 18.)
                .restore_focus_on_close(false)
                .on_select(Handler::new(move |window, cx| {
                    start_edit(target.clone(), window, cx)
                })),
        );
    }
    if comment.can_delete {
        let target = comment.clone();
        items.push(
            ContextMenuItem::new("delete", t("screenshots_comment_delete"))
                .icon("trash", 18.)
                .danger(true)
                .on_select(Handler::new(move |_, cx| {
                    STATE.with(|s| {
                        let mut s = s.borrow_mut();
                        s.deleting = Some(target.clone());
                        s.delete_motion.set_visible(true, Instant::now());
                    });
                    redraw(cx);
                })),
        );
    }
    if !comment.is_own && viewer_id().is_some() {
        let (target, shot) = (comment.clone(), shot.clone());
        items.push(
            ContextMenuItem::new("report", t("screenshots_comment_report"))
                .icon("flag", 18.)
                .on_select(Handler::new(move |_, cx| {
                    super::report_modal::open_comment(&shot, &target.id, cx)
                })),
        );
    }
    items
}

/// A comment's HTML, sanitized (a plain-text body is one paragraph per
/// line), laid out with paragraphs 4px apart, quotes behind their line,
/// lists, code and pre.
fn rich_text(html: &str, window: &Window) -> AnyElement {
    let html = hydra_core::html_sanitizer::sanitize_comment_html(
        &hydra_core::rich_text::to_rich_text_html(html),
    );
    crate::screenshot_ui::rich_body::render(
        &html,
        crate::screenshot_ui::rich_body::Profile::big_picture(),
        window,
    )
}

/// A focus item drawn as a button: the hover / focused background, the
/// 2px white outline 2px out.
fn focus_button(
    focus_id: String,
    radius: f32,
    overrides: Option<FocusOverrides>,
    disabled: bool,
    press: Handler,
    el: impl FnOnce(bool, bool) -> gpui::Div,
) -> AnyElement {
    let focused = nav::is_focused(&focus_id);
    let pointer = nav::pointer_events();
    let hover_key = format!("{focus_id}-hover");
    let hovered = pointer && !disabled && crate::big_picture::components::fx::hovered(&hover_key);
    let lit = focused || hovered;
    let body = el(lit, focused)
        .relative()
        .rounded(px(radius))
        .when(lit && !disabled, |d| d.bg(white(0.1)))
        .when(focused, |d| d.child(outline(2., 2., radius, theme::text())))
        .when(disabled, |d| d.opacity(0.5));
    let body = crate::big_picture::components::fx::track_hover(
        body.id(SharedString::from(format!("{focus_id}-el"))),
        hover_key,
    )
    .when(pointer && !disabled, |d| d.cursor_pointer());
    let mut item = FocusItem::new(focus_id)
        .primary(press.clone())
        .on_click(press);
    if let Some(overrides) = overrides {
        item = item.navigation_overrides(overrides);
    }
    if disabled {
        item = item.navigation_state(hydra_bp_nav::NavigationNodeState::Disabled);
    }
    item.wrap(body).into_any_element()
}

/// Up and down to the same control (`key`) of the previous and next
/// comments.
fn vertical_overrides(
    previous: Option<(&str, bool)>,
    next: Option<(&str, bool)>,
    key: &str,
) -> FocusOverrides {
    let target = |neighbor: Option<(&str, bool)>| {
        neighbor.map(|(id, has_menu)| {
            let ids = comment_ids(id);
            FocusOverrideTarget::item(match key {
                "upvote" => ids.upvote,
                "more" if has_menu => ids.more,
                _ => ids.downvote,
            })
        })
    };
    let mut overrides = FocusOverrides::new();
    if let Some(up) = target(previous) {
        overrides = overrides.with(FocusDirection::Up, up);
    }
    if let Some(down) = target(next) {
        overrides = overrides.with(FocusDirection::Down, down);
    }
    overrides
}

/// One comment.
#[allow(clippy::too_many_arguments)]
fn comment_item(
    c: &Comment,
    previous: Option<(&str, bool)>,
    next: Option<(&str, bool)>,
    index: usize,
    signed_in: bool,
    menu: bool,
    voting: bool,
    highlight: Option<f32>,
    left: FocusOverrideTarget,
    scale: f32,
    window: &mut Window,
) -> AnyElement {
    let secondary = theme::text_secondary();
    let language = crate::app::i18n().language().to_string();
    let now = chrono::Utc::now().timestamp_millis() as f64;
    let when = hydra_bp_data::helpers::date::format_relative_date(
        Some(hydra_bp_data::helpers::date::DateInput::Millis(
            c.created_at as f64,
        )),
        Some(&language),
        None,
        now,
    );
    let ids = comment_ids(&c.id);
    let vote = |focus_id: String, kind: &'static str, count: i64, active: bool, overrides| {
        let glyph = match (kind, active) {
            ("UPVOTE", true) => "thumbs-up-fill",
            ("UPVOTE", false) => "thumbs-up",
            (_, true) => "thumbs-down-fill",
            _ => "thumbs-down",
        };
        let target = c.clone();
        let press = Handler::new(move |_, cx| vote(target.clone(), kind, cx));
        focus_button(
            focus_id,
            8.,
            Some(overrides),
            voting,
            press,
            move |lit, _| {
                // the vote: secondary, the text color when active, lit or
                // disabled
                let color = if active || lit || voting {
                    theme::text()
                } else {
                    secondary
                };
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .px(px(8.))
                    .py(px(6.))
                    .text_color(color)
                    .text_size(px(16.))
                    .line_height(px(16.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(icon(glyph, 20., color))
                    .child(count.to_string())
            },
        )
    };
    let up = c.my_vote.as_deref() == Some("UPVOTE");
    let down = c.my_vote.as_deref() == Some("DOWNVOTE");
    let _ = signed_in;
    let upvote = vote(
        ids.upvote.clone(),
        "UPVOTE",
        c.upvotes,
        up,
        vertical_overrides(previous, next, "upvote").with(FocusDirection::Left, left),
    );
    let downvote = vote(
        ids.downvote.clone(),
        "DOWNVOTE",
        c.downvotes,
        down,
        vertical_overrides(previous, next, "downvote"),
    );
    let more = menu.then(|| {
        let target = c.clone();
        let mut overrides = vertical_overrides(previous, next, "more");
        overrides = overrides.with(FocusDirection::Right, FocusOverrideTarget::Block);
        div().ml_auto().child({
            let mut button = Button::new(ids.more.clone(), "")
                .variant(Variant::Secondary)
                .size(Size::Icon)
                .icon_square(32.)
                .icon("dots-three-vertical-bold", 18.)
                .navigation_overrides(overrides)
                .on_click(Handler::new(move |_, cx| open_menu(target.clone(), cx)));
            button.label = None;
            button.render(window)
        })
    });
    // the 1.6s highlight of a comment just posted (not while pending)
    let (border, bg) = match highlight {
        Some(p) if !c.is_pending() => {
            let e = crate::theme::ease_out(p);
            (
                white(0.35 * (1. - e)),
                crate::theme::mix(theme::secondary_hover(), theme::secondary(), e),
            )
        }
        _ => (white(0.), theme::secondary()),
    };
    let avatar =
        super::lightbox::square_picture(c.author.profile_image_url.as_deref(), 40., 6., scale)
            .unwrap_or_else(|| {
                // no avatar: the fallback
                div()
                    .size(px(40.))
                    .flex_none()
                    .rounded(px(6.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(white(0.08))
                    .child(icon("user", 20., secondary))
                    .into_any_element()
            });
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .overflow_hidden()
        .rounded(px(12.))
        .border_1()
        .border_color(border)
        .bg(bg)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .p(px(8.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .min_w_0()
                        .child(avatar)
                        .child(
                            div()
                                .flex()
                                .flex_1()
                                .min_w_0()
                                .items_center()
                                .gap(px(4.))
                                .text_size(px(16.))
                                .line_height(px(17.6))
                                .child(
                                    div()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .whitespace_nowrap()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(c.author.display_name.clone()),
                                )
                                .child(
                                    div()
                                        .flex_none()
                                        .ml_auto()
                                        .flex()
                                        .whitespace_nowrap()
                                        .text_color(secondary)
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(when)
                                        .when(c.edited_at.is_some(), |d| {
                                            d.child("\u{a0}·\u{a0}").child(
                                                div()
                                                    .italic()
                                                    .child(t("screenshots_comment_edited")),
                                            )
                                        }),
                                ),
                        ),
                )
                .child(
                    div()
                        .text_size(px(16.))
                        .line_height(px(24.))
                        .child(rich_text(&c.body_html, window)),
                ),
        )
        .child(
            Group::horizontal(ids.region.clone())
                .navigation_order(ORDER_FIRST_COMMENT + index as f64)
                .scope(|| {
                    div()
                        .relative()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.))
                        .min_w_0()
                        .pt(px(10.))
                        .pr(px(16.))
                        .pb(px(10.))
                        .pl(px(8.))
                        .border_t_1()
                        .border_color(white(0.06))
                        .child(nav::elements::region_probe(&ids.region))
                        .child(div().flex().items_center().child(upvote).child(downvote))
                        .children(more)
                }),
        )
        .into_any_element()
}

fn message(text: SharedString) -> AnyElement {
    // the status line: 16px above and below, 14px, centered
    div()
        .my(px(16.))
        .text_center()
        .text_size(px(14.))
        .text_color(theme::text_secondary())
        .child(text)
        .into_any_element()
}

/// The list's status: the skeletons, the failure with Retry, the empty
/// state.
fn list_status(
    comments: &Option<Option<CommentsPage>>,
    ids: &PanelIds,
    left: FocusOverrideTarget,
    window: &mut Window,
) -> Option<AnyElement> {
    use crate::big_picture::components::skeleton::skeleton;
    match comments {
        None => Some(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .children((0..SKELETONS).map(|_| {
                    let line = |w: Option<f32>, h: f32, window: &mut Window| {
                        skeleton(2800., window)
                            .h(px(h))
                            .rounded(px(6.))
                            .map(|d| match w {
                                Some(w) => d.w(px(w)),
                                None => d.w_full(),
                            })
                    };
                    div()
                        .flex()
                        .flex_col()
                        .rounded(px(12.))
                        .border_1()
                        .border_color(white(0.))
                        .bg(theme::secondary())
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(8.))
                                .p(px(8.))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.))
                                        .child(
                                            skeleton(2800., window).size(px(40.)).rounded(px(6.)),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .flex_col()
                                                .items_start()
                                                .gap(px(8.))
                                                .child(line(Some(120.), 14., window))
                                                .child(line(Some(72.), 11., window)),
                                        ),
                                )
                                .child(line(None, 14., window))
                                .child(div().w(gpui::relative(0.6)).child(line(None, 14., window))),
                        )
                        .child(
                            div()
                                .pt(px(10.))
                                .pr(px(16.))
                                .pb(px(10.))
                                .pl(px(8.))
                                .border_t_1()
                                .border_color(white(0.06))
                                .child(
                                    skeleton(2800., window)
                                        .w(px(112.))
                                        .h(px(28.))
                                        .rounded(px(8.)),
                                ),
                        )
                }))
                .into_any_element(),
        ),
        Some(None) => {
            let mut retry = Button::new(ids.retry.clone(), t("screenshots_retry"))
                .variant(Variant::Secondary)
                .size(Size::Small)
                .icon("arrow-clockwise", 18.)
                .navigation_overrides(FocusOverrides::new().with(FocusDirection::Left, left))
                .on_click(Handler::new(|_, cx| super::lightbox::retry_comments(cx)));
            retry.navigation_order = Some(ORDER_STATUS);
            Some(
                div()
                    .my(px(16.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(14.))
                    .text_color(theme::text_secondary())
                    .child(t("screenshots_comments_load_failed"))
                    .child(retry.render(window))
                    .into_any_element(),
            )
        }
        Some(Some(page)) if page.items.is_empty() => Some(
            div()
                .flex()
                .flex_1()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(12.))
                .py(px(24.))
                .px(px(16.))
                .text_center()
                .text_color(theme::text_secondary())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(56.))
                        .rounded_full()
                        .border_1()
                        .border_color(theme::secondary_border())
                        .bg(white(0.04))
                        .child(icon("chats-circle", 28., theme::text())),
                )
                .child(
                    div()
                        .text_size(px(14.))
                        .child(t("screenshots_comments_empty")),
                )
                .into_any_element(),
        ),
        _ => None,
    }
}

/// The panel: `comments` is the first page's state (None while it loads,
/// `Some(None)` after a failure), `status` the sort and Load more's state.
pub fn panel(
    shot: &Screenshot,
    comments: Option<Option<CommentsPage>>,
    (sort, loading_more, load_more_error): (&'static str, bool, bool),
    scroll: &gpui::ScrollHandle,
    left: FocusOverrideTarget,
    owner: bool,
    window: &mut Window,
) -> AnyElement {
    let secondary = theme::text_secondary();
    let scale = window.scale_factor();
    let ids = panel_ids(&shot.id);
    let signed_in = viewer_id().is_some();
    let total = comments
        .as_ref()
        .and_then(|c| c.as_ref())
        .map_or(shot.comment_count, |p| p.total.max(0));
    let has_more = comments
        .as_ref()
        .and_then(|c| c.as_ref())
        .is_some_and(|p| p.next_cursor.is_some());
    let (voting, new_comment) = STATE.with(|s| {
        let s = s.borrow();
        (s.voting.clone(), s.new_comment.clone())
    });
    let now = Instant::now();
    let highlight = |id: &str| {
        new_comment
            .as_ref()
            .filter(|(n, _)| n == id)
            .and_then(|(_, since)| {
                let p = now.duration_since(*since).as_secs_f32() * 1000. / HIGHLIGHT_MS;
                (p < 1.).then_some(p)
            })
    };
    let scroll_id = format!("screenshot-comments-scroll:{}", shot.id);

    let make_header = || {
        let sort_el = (total > 1).then(|| {
            use crate::big_picture::components::segmented_control::SegmentedControl;
            div().flex_none().ml_auto().child(
                SegmentedControl::new(
                    ids.sort.clone(),
                    sort,
                    vec![
                        ("newest".to_string(), t("screenshots_comments_sort_newest")),
                        ("top".to_string(), t("screenshots_comments_sort_top")),
                    ],
                    |value, _, cx| {
                        super::lightbox::change_sort(
                            if value == "top" { "top" } else { "newest" },
                            cx,
                        )
                    },
                )
                .option_icons(vec![
                    Some(("clock-counter-clockwise-bold", 16.)),
                    Some(("fire-bold", 16.)),
                ])
                .content_width(true)
                .navigation_order(ORDER_SORT)
                .navigation_overrides(
                    FocusOverrides::new().with(FocusDirection::Left, left.clone()),
                )
                .render(),
            )
        });
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .pt(px(12.))
            .px(px(12.))
            .pb(px(8.))
            .child(
                div()
                    .text_size(px(18.))
                    .line_height(theme::normal_line_height(18.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t("screenshots_comments_title")),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .px(px(8.))
                    .py(px(2.))
                    .rounded_full()
                    .bg(theme::secondary())
                    .text_color(secondary)
                    .text_size(px(13.))
                    .line_height(theme::normal_line_height(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(icon("chat-circle", 14., secondary))
                    .child(total.to_string()),
            )
            .children(sort_el)
    };

    let make_list = |window: &mut Window| -> Vec<AnyElement> {
        nav::elements::in_scroll(&scroll_id, || {
            let mut out = Vec::new();
            out.extend(list_status(&comments, &ids, left.clone(), window));
            if let Some(Some(page)) = &comments
                && !page.items.is_empty()
            {
                let menus: Vec<bool> = page
                    .items
                    .iter()
                    .map(|c| has_menu(c, shot.can_comment, signed_in))
                    .collect();
                let neighbor = |i: Option<usize>| {
                    i.and_then(|i| page.items.get(i).map(|c| (c.id.as_str(), menus[i])))
                };
                let items: Vec<AnyElement> = page
                    .items
                    .iter()
                    .enumerate()
                    .map(|(i, c)| {
                        comment_item(
                            c,
                            neighbor(i.checked_sub(1)),
                            neighbor(Some(i + 1)),
                            i,
                            signed_in,
                            menus[i],
                            voting.contains(&c.id) || c.is_pending(),
                            highlight(&c.id),
                            left.clone(),
                            scale,
                            window,
                        )
                    })
                    .collect();
                out.push(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .children(items)
                        .into_any_element(),
                );
            }
            if has_more && load_more_error && !loading_more {
                out.push(message(t("screenshots_comments_load_more_failed")));
            }
            if has_more {
                let lit = nav::is_focused(&ids.load_more);
                let label = t(if loading_more {
                    "screenshots_comments_loading"
                } else if load_more_error {
                    "screenshots_retry"
                } else {
                    "screenshots_comments_load_more"
                });
                let button = div()
                    .id(SharedString::from(ids.load_more.clone()))
                    .flex()
                    .justify_center()
                    .w_full()
                    .mt(px(8.))
                    .p(px(8.))
                    .border_1()
                    .border_color(if lit {
                        theme::primary()
                    } else {
                        theme::secondary_border()
                    })
                    .rounded(px(8.))
                    .text_color(theme::text())
                    .when(nav::pointer_events(), |d| {
                        d.hover(|s| s.border_color(theme::primary()))
                    })
                    .child(label);
                out.push(
                    FocusItem::new(ids.load_more.clone())
                        .navigation_order(ORDER_LOAD_MORE)
                        .navigation_overrides(
                            FocusOverrides::new().with(FocusDirection::Left, left.clone()),
                        )
                        .navigation_state(if loading_more {
                            hydra_bp_nav::NavigationNodeState::Disabled
                        } else {
                            hydra_bp_nav::NavigationNodeState::Active
                        })
                        .on_click(Handler::new(|_, cx| super::lightbox::load_more(cx)))
                        .wrap(button)
                        .into_any_element(),
                );
            }
            out
        })
    };

    if highlight_running(&new_comment, now) {
        window.request_animation_frame();
    }
    let header = make_header();
    let list = make_list(window);
    let composer = composer(shot, &ids, left.clone(), owner, signed_in, window);
    let menu = render_menu(shot, window);
    let confirm = render_delete(window);
    Group::vertical(ids.region.clone()).scope(|| {
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .border_t_1()
            .border_color(white(0.1))
            .child(nav::elements::region_probe(&ids.region))
            .child(header)
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .child(nav::elements::scroll_probe(&scroll_id, scroll))
                    .child(
                        div()
                            .id("screenshot-comments-scroll")
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            // a scroller inside the viewer sidebar's layer: grayscale
                            // text
                            .grayscale_text()
                            .track_scroll(scroll)
                            .px(px(12.))
                            .pb(px(12.))
                            .children(list),
                    ),
            )
            .children(composer)
            .children(menu)
            .children(confirm)
            .into_any_element()
    })
}

fn highlight_running(new_comment: &Option<(String, Instant)>, now: Instant) -> bool {
    new_comment
        .as_ref()
        .is_some_and(|(_, since)| now.duration_since(*since).as_secs_f32() * 1000. < HIGHLIGHT_MS)
}

/// The composer's notice key, if any.
fn notice_key(shot: &Screenshot, owner: bool) -> Option<&'static str> {
    let awaiting = shot
        .moderation_status
        .as_deref()
        .is_some_and(|s| s != "APPROVED");
    if owner && awaiting {
        None
    } else if !shot.comments_enabled {
        Some("screenshots_comments_disabled")
    } else {
        Some("screenshots_comments_not_allowed")
    }
}

/// A composer notice.
fn notice(text: SharedString, sign_in: Option<AnyElement>) -> AnyElement {
    let row = sign_in.is_some();
    div()
        .flex()
        .map(|d| {
            if row {
                d.flex_row().items_center().justify_between()
            } else {
                d.flex_col().items_start()
            }
        })
        .gap(px(8.))
        .mt(px(8.))
        .mx(px(12.))
        .mb(px(12.))
        .p(px(10.))
        .border_1()
        .border_color(theme::secondary_border())
        .rounded(px(8.))
        .text_color(theme::text_secondary())
        .text_size(px(14.))
        .child(div().when(row, |d| d.flex_1().min_w_0()).child(text))
        .children(sign_in)
        .into_any_element()
}

/// The composer: the sign-in notice, the comments-off notice, or the
/// editor form (a new comment, or the comment being edited).
fn composer(
    shot: &Screenshot,
    ids: &PanelIds,
    left: FocusOverrideTarget,
    owner: bool,
    signed_in: bool,
    window: &mut Window,
) -> Option<AnyElement> {
    if !signed_in {
        let mut button = Button::new(ids.sign_in.clone(), t("screenshots_sign_in"))
            .variant(Variant::Secondary)
            .size(Size::Small)
            .icon("sign-in", 18.)
            .navigation_overrides(FocusOverrides::new().with(FocusDirection::Left, left))
            .on_click(Handler::new(|_, cx| crate::services::auth::sign_in(cx)));
        button.navigation_order = Some(ORDER_COMPOSER_INPUT);
        return Some(notice(
            t("screenshots_comments_sign_in"),
            Some(button.render(window)),
        ));
    }
    let editing = STATE.with(|s| s.borrow().editing.is_some());
    if !shot.can_comment && !editing {
        return notice_key(shot, owner).map(|key| notice(t(key), None));
    }
    let (entity, text, focus, view, info, scroll) = STATE.with(|s| {
        let s = s.borrow();
        let editor = if editing {
            s.edit_editor.as_ref()
        } else {
            s.composer.as_ref()
        }?;
        Some((
            editor.entity.clone(),
            editor.text.clone(),
            editor.focus.clone(),
            editor.view.borrow().clone(),
            editor.info.clone(),
            editor.scroll.clone(),
        ))
    })?;
    info.borrow_mut().focus_item = Some(ids.input.clone());
    let over = view.count > feed_logic::COMMENT_MAX_LENGTH
        || view.html_len > feed_logic::COMMENT_HTML_MAX_LENGTH;
    let can_submit = view.count > 0 && !over;
    let secondary = theme::text_secondary();

    // B cancels the edit
    if editing {
        let mut actions = hydra_bp_nav::screen_actions::ScreenActions::default();
        actions.press.b = Some(
            hydra_bp_nav::screen_actions::ScreenActionDefinition::Handler(Handler::new(|_, cx| {
                cancel_edit(cx)
            })),
        );
        nav::screen_actions(format!("{}-editing-back", ids.input), actions);
    }

    // the editor: a focus item whose primary focuses it and opens the
    // keyboard
    let focused_nav = nav::is_focused(&ids.input);
    let focus_visible = nav::is_focus_visible(&ids.input);
    let open = {
        let focus = focus.clone();
        Handler::new(move |window, cx| {
            focus.focus(window, cx);
            virtual_keyboard::request_open(focus.downgrade(), window);
        })
    };
    let field = text_area(SharedString::from(format!("{}-text", ids.input)))
        .state(text.downgrade())
        .caret_color(crate::theme::hsla(theme::text()))
        .caret_w(px(1.))
        .selection_color(crate::theme::hsla(theme::rgba8(0x3e, 0x62, 0xc0, 1.0)))
        .text_highlights(view.highlights.clone())
        .placeholder(t("screenshots_comment_placeholder"))
        .placeholder_color(crate::theme::hsla(secondary))
        .w_full()
        .min_h(px(40.))
        .text_size(px(14.))
        .line_height(px(20.3))
        .text_color(theme::text());
    // the box scrolls past 180px; its focus-visible outline sits outside it
    let editor_box = RichEditor::with_keys(
        &entity,
        div()
            .id(SharedString::from(format!("{}-frame", ids.input)))
            .relative()
            .child(
                div()
                    .id(SharedString::from(format!("{}-box", ids.input)))
                    .min_h(px(64.))
                    .max_h(px(180.))
                    .overflow_y_scroll()
                    .track_scroll(&scroll)
                    // (inside the sidebar's layer, as the list)
                    .grayscale_text()
                    .px(px(12.))
                    .py(px(8.))
                    .border_1()
                    .border_color(if focused_nav {
                        white(0.6)
                    } else {
                        theme::secondary_border()
                    })
                    .rounded(px(8.))
                    .bg(theme::background())
                    .cursor_text()
                    .child(boxed_area_viewport(field, &text, &scroll, px(8.))),
            )
            .when(focus_visible, |d| {
                d.child(outline(1., 2., 8., theme::primary()))
            }),
        window,
    );
    let input_item = FocusItem::new(ids.input.clone())
        .navigation_order(ORDER_COMPOSER_INPUT)
        .navigation_overrides(
            FocusOverrides::new()
                .with(FocusDirection::Left, left)
                .with(FocusDirection::Right, FocusOverrideTarget::Block),
        )
        .primary(open.clone())
        .on_click(open)
        .wrap(editor_box)
        .into_any_element();

    let format = |focus_id: &str, glyph: &'static str, mark: Marks| {
        let active = view.active & mark != 0;
        let entity = entity.clone();
        let press = Handler::new(move |window, cx| {
            entity.update(cx, |e, cx| e.toggle_mark(mark, window, cx));
        });
        focus_button(
            focus_id.to_string(),
            8.,
            None,
            false,
            press,
            move |lit, _| {
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(32.))
                    .when(active && !lit, |d| d.bg(white(0.14)))
                    .child(icon(
                        glyph,
                        18.,
                        if active || lit {
                            theme::text()
                        } else {
                            secondary
                        },
                    ))
            },
        )
    };
    let bold = format(&ids.bold, "text-b-bold", BOLD);
    let italic = format(&ids.italic, "text-italic-bold", ITALIC);
    let underline = format(&ids.underline, "text-underline-bold", UNDERLINE);
    let cancel = editing.then(|| {
        let mut button = Button::new(ids.cancel_edit.clone(), "")
            .variant(Variant::Secondary)
            .size(Size::Icon)
            .icon("x", 18.)
            .on_click(Handler::new(|_, cx| cancel_edit(cx)));
        button.label = None;
        button.render(window)
    });
    let send = {
        let mut button = Button::new(ids.send.clone(), "")
            .size(Size::Icon)
            .icon("paper-plane-right", 18.)
            .disabled(!can_submit)
            .navigation_overrides(
                FocusOverrides::new().with(FocusDirection::Right, FocusOverrideTarget::Block),
            )
            .on_click(Handler::new(|window, cx| submit(window, cx)));
        button.label = None;
        button.render(window)
    };
    let toolbar = Group::horizontal(ids.composer_region.clone())
        .navigation_order(ORDER_COMPOSER_TOOLBAR)
        .scope(|| {
            div()
                .relative()
                .flex()
                .min_w_0()
                .items_center()
                .gap(px(4.))
                .child(nav::elements::region_probe(&ids.composer_region))
                .child(bold)
                .child(italic)
                .child(underline)
                .child(
                    div()
                        .ml_auto()
                        .text_color(if over { theme::error() } else { secondary })
                        .text_size(px(12.))
                        .line_height(theme::normal_line_height(12.))
                        .child(format!("{}/{}", view.count, feed_logic::COMMENT_MAX_LENGTH)),
                )
                .children(cancel)
                .child(send)
        });
    Some(
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .pt(px(8.))
            .px(px(12.))
            .pb(px(12.))
            .border_t_1()
            .border_color(theme::secondary_border())
            .when(editing, |d| {
                d.child(
                    div()
                        .text_color(secondary)
                        .text_size(px(12.))
                        .line_height(theme::normal_line_height(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(t("screenshots_comment_editing").to_uppercase()),
                )
            })
            .child(input_item)
            .child(toolbar)
            .into_any_element(),
    )
}

/// The options menu, while open.
fn render_menu(shot: &Screenshot, window: &mut Window) -> Option<AnyElement> {
    let (comment, at) = STATE.with(|s| s.borrow().menu.clone())?;
    let items = menu_items(&comment, shot);
    if items.is_empty() {
        return None;
    }
    Some(
        ContextMenu {
            key: format!("screenshot-comment-{}", comment.id),
            items,
            position: at,
            on_close: Handler::new(|_, cx| close_menu(cx)),
            restore_focus_id: Some(comment_ids(&comment.id).more),
        }
        .render(window),
    )
}

/// The comment's delete confirmation (a `ConfirmationModal`, over the
/// lightbox).
fn render_delete(window: &mut Window) -> Option<AnyElement> {
    use crate::big_picture::modals::confirmation::{self, ConfirmationModal};
    let now = Instant::now();
    let (mounted, busy) = STATE.with(|s| {
        let s = s.borrow();
        (s.delete_motion.mounted(now), s.delete_busy)
    });
    if !mounted {
        return None;
    }
    let motion = STATE.with(|s| std::mem::take(&mut s.borrow_mut().delete_motion));
    let modal = ConfirmationModal {
        layer_id: "screenshot-comment-delete-confirmation".into(),
        title: t("screenshots_comment_delete_title"),
        description: t("screenshots_comment_delete_description"),
        confirm_label: t("screenshots_comment_delete"),
        cancel_label: t("screenshots_cancel"),
        on_close: Handler::new(|_, cx| {
            STATE.with(|s| {
                let mut s = s.borrow_mut();
                if !s.delete_busy {
                    s.deleting = None;
                    s.delete_motion.set_visible(false, Instant::now());
                }
            });
            redraw(cx);
        }),
        on_confirm: Handler::new(|_, cx| confirm_delete(cx)),
        loading: busy,
        danger: true,
        close_on_backdrop: true,
        style: confirmation::style(window),
        power_buttons: false,
    }
    .render(&motion, window);
    STATE.with(|s| s.borrow_mut().delete_motion = motion);
    modal.map(|m| crate::big_picture::components::window_portal(m, window))
}

/// The stage's right target: the composer's field (or its sign-in) while
/// comments show.
pub fn stage_right(shot: &Screenshot) -> Option<String> {
    let ids = panel_ids(&shot.id);
    if viewer_id().is_none() {
        return Some(ids.sign_in);
    }
    shot.can_comment.then_some(ids.input)
}
