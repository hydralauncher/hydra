//! The screenshot lightbox on the game page's media viewer frame
//! (`pages/game/media_viewer.rs`): the screenshot over black (contained,
//! the thumbnail under the full picture), the 460px sidebar (the
//! description field with its dashed outline, the owner and game, the date
//! and the visibility tag, the like button, the owner's manage / delete
//! buttons or another user's Report), the comments (header and count, each
//! comment with its votes and menu) and the composer.
//!
//! Every control of the sidebar is a focus item: the description field,
//! the owner and game links (they close the viewer and navigate), like,
//! manage / delete / report, the votes and menus, the composer's field,
//! format buttons and send. Like runs the main app's `toggle_like`; the
//! description is an `InlineTextField` saved through the main app's update;
//! manage and report open their modals; delete asks first
//! (`ConfirmationModal`), deletes through the main app's delete and closes
//! the viewer after the confirmation's exit; the comments are
//! `comments.rs`. Every write is refused in test mode and never pressed in
//! a test. B closes it. The stage holds the focus.
//!
//! The frame is the shared media viewer: LB / RB and PageUp / PageDown step
//! through the list (not past its ends), Y hides / shows the sidebar (its
//! spring and the content's slide), the chrome shows on input and hides
//! after 1s, the open fade.
//!
//! A step past the last screenshot of a feed that pages ([`open_paged`]:
//! the profile's screenshots row, the View all modal's community tab;
//! [`open_entries_paged`]: My Screenshots and the modal's own tab) loads
//! the next page and opens its first once [`sync`] / [`sync_entries`]
//! brings it; after a failed page a notice shows over the stage, and A or
//! its Retry asks the page again.
//!
//! My Screenshots' viewer ([`open_entries`]) browses local and uploaded
//! entries; a local one shows the local sidebar
//! (`pages/game/local_sidebar.rs`).

use std::cell::RefCell;

use gpui::{
    AnyElement, App, FontWeight, ImageSource, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div, img, prelude::*,
    px,
};
use hydra_core::api::Options;
use hydra_core::screenshots::LocalScreenshot;
use hydra_core::screenshots::comments::CommentsPage;
use hydra_core::screenshots::feed::Screenshot;

use super::super::library::art::{self, Made};
use crate::app::tr;
use crate::big_picture::components::button::{Button, Size, Variant};
use crate::big_picture::components::icon;
use crate::big_picture::nav::elements::{FocusItem, Group};
use crate::big_picture::nav::{self, Handler};
use crate::big_picture::pages::game::media_viewer::{self, Hooks, Viewer, ViewerItem};
use crate::big_picture::theme;
use crate::theme::white;
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};

const LAYER_ID: &str = "screenshot-lightbox";
/// The viewer sidebar's width.
const SIDEBAR_W: f32 = 460.;

/// What My Screenshots' viewer browses (its local slot's entries).
#[derive(Clone)]
pub enum Entry {
    Local(LocalScreenshot),
    Uploaded(Screenshot),
}

/// My Screenshots' local slot, while a local one can be shown: the entries
/// (local and uploaded, in the opener's order), the local one open and the
/// focus after a local delete, per client id.
struct LocalSlot {
    entries: Vec<Entry>,
    open: Option<LocalScreenshot>,
    focus_after_delete: std::collections::HashMap<String, Option<String>>,
}

struct Open {
    /// The uploaded screenshots (`items`); `index` is the one shown while
    /// no local one is.
    items: Vec<Screenshot>,
    index: usize,
    /// My Screenshots' local slot.
    local: Option<LocalSlot>,
    /// The media viewer's own state.
    viewer: Viewer,
    /// The comments loaded so far (`Err` when the first page failed).
    comments: Option<Result<CommentsPage, ()>>,
    generation: u64,
    /// The comments' sort: newest (the default) or top.
    sort: &'static str,
    /// A comments page loading, the last one failed.
    loading_more: bool,
    load_more_error: bool,
    /// The opener's feed when it pages, and the screenshot a step past the
    /// end asked for the next of.
    paging: Option<Paging>,
    pending_after: Option<String>,
}

/// The opener's feed when it pages: more to load, a failed page and the
/// loader, kept current by [`sync`].
#[derive(Clone, Copy)]
pub struct Paging {
    /// Which feed it is (`sync` from another one is ignored).
    pub source: &'static str,
    pub has_more: bool,
    pub failed: bool,
    /// Loads the next page, or retries a failed one (one call here).
    pub load_more: fn(&mut App),
}

/// Opens the lightbox on a feed that pages: a step past the last
/// screenshot loads the next page and opens its first.
pub fn open_paged(items: Vec<Screenshot>, index: usize, paging: Paging, cx: &mut App) {
    open(items, index, cx);
    STATE.with(|s| {
        if let Some(open) = s.borrow_mut().as_mut() {
            open.paging = Some(paging);
        }
    });
}

/// The opener's feed changed (a page arrived or failed): the lightbox's
/// list follows it, and the screenshot after the one a step past the end
/// asked for opens once it is there.
pub fn sync(source: &str, items: &[Screenshot], has_more: bool, failed: bool, cx: &mut App) {
    let next = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let open = s.as_mut()?;
        let paging = open.paging.as_mut().filter(|p| p.source == source)?;
        paging.has_more = has_more;
        paging.failed = failed;
        let current = open.items.get(open.index).map(|i| i.id.clone());
        open.items = items.to_vec();
        let local_shown = open.local.as_ref().is_some_and(|slot| slot.open.is_some());
        if let Some(at) = current.and_then(|id| open.items.iter().position(|i| i.id == id)) {
            open.index = at;
            if !local_shown {
                open.viewer.index = viewer_index_of(open, at);
            }
        }
        let after = open.pending_after.as_deref()?;
        let position = open.items.iter().position(|i| i.id == after)?;
        let next = position + 1;
        open.items.get(next)?;
        open.pending_after = None;
        if let Some(slot) = open.local.as_mut() {
            slot.open = None;
        }
        open.viewer.index = viewer_index_of(open, next);
        Some(next)
    });
    match next {
        // the next one: the viewer moved, its comments load
        Some(next) => shown_uploaded(next, cx),
        None => redraw(cx),
    }
}

/// The viewer's index of the uploaded `items[index]` (its place in the
/// local slot's entries when there is one).
fn viewer_index_of(open: &Open, index: usize) -> usize {
    match (&open.local, open.items.get(index)) {
        (Some(slot), Some(shot)) => slot
            .entries
            .iter()
            .position(|e| matches!(e, Entry::Uploaded(s) if s.id == shot.id))
            .unwrap_or(index),
        _ => index,
    }
}

/// [`open_entries`] on a feed that pages.
pub fn open_entries_paged(
    entries: Vec<Entry>,
    index: usize,
    focus_after_delete: std::collections::HashMap<String, Option<String>>,
    paging: Option<Paging>,
    cx: &mut App,
) {
    open_entries(entries, index, focus_after_delete, cx);
    if let Some(paging) = paging {
        STATE.with(|s| {
            if let Some(open) = s.borrow_mut().as_mut() {
                open.paging = Some(paging);
            }
        });
    }
}

/// [`sync`] for a local slot's opener: the entries follow the feed too.
pub fn sync_entries(source: &str, entries: Vec<Entry>, has_more: bool, failed: bool, cx: &mut App) {
    let current_upload = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let open = s.as_mut()?;
        if !open.paging.is_some_and(|p| p.source == source) {
            return None;
        }
        let slot = open.local.as_mut()?;
        slot.entries = entries.clone();
        // a local one shown keeps its place in the new list
        if let Some(local) = &slot.open
            && let Some(at) = slot
                .entries
                .iter()
                .position(|e| matches!(e, Entry::Local(l) if l.client_id == local.client_id))
        {
            open.viewer.index = at;
        }
        Some(slot.open.as_ref().and_then(|local| {
            local
                .screenshot_id
                .as_ref()
                .filter(|_| local.is_published())
                .cloned()
        }))
    });
    let Some(current_upload) = current_upload else {
        return;
    };
    let items: Vec<Screenshot> = entries
        .into_iter()
        .filter_map(|e| match e {
            Entry::Uploaded(s) => Some(s),
            Entry::Local(_) => None,
        })
        .collect();
    if let Some(index) = current_upload.and_then(|id| items.iter().position(|shot| shot.id == id)) {
        STATE.with(|s| {
            if let Some(open) = s.borrow_mut().as_mut() {
                open.items = items;
                if let Some(paging) = open.paging.as_mut() {
                    paging.has_more = has_more;
                    paging.failed = failed;
                }
                if let Some(slot) = open.local.as_mut() {
                    slot.open = None;
                }
                open.viewer.index = viewer_index_of(open, index);
            }
        });
        shown_uploaded(index, cx);
        return;
    }
    sync(source, &items, has_more, failed, cx);
}

pub fn update_local_snapshot(list: &[LocalScreenshot]) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let Some(selected) = s
            .as_mut()
            .and_then(|open| open.local.as_mut())
            .and_then(|slot| slot.open.as_mut())
        else {
            return;
        };
        if let Some(latest) = list.iter().find(|s| s.client_id == selected.client_id)
            && latest != selected
        {
            selected.clone_from(latest);
        }
    });
}

/// A step past the end: remember the screenshot, then load the next page
/// (or retry a failed one).
fn navigate_past_end(cx: &mut App) {
    let load = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let open = s.as_mut()?;
        let paging = open.paging?;
        open.pending_after = Some(open.items.get(open.index)?.id.clone());
        // a retry clears the page error while it runs
        if let Some(p) = open.paging.as_mut() {
            p.failed = false;
        }
        Some(paging.load_more)
    });
    if let Some(load) = load {
        load(cx);
    }
}

thread_local! {
    static STATE: RefCell<Option<Open>> = const { RefCell::new(None) };
    static GENERATION: RefCell<u64> = const { RefCell::new(0) };
    /// The comments list's scroll box.
    static COMMENTS_SCROLL: gpui::ScrollHandle = gpui::ScrollHandle::new();
    /// The focus to give back on close.
    static OPENER: RefCell<Option<String>> = const { RefCell::new(None) };
}

fn redraw(cx: &mut App) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |_, cx| cx.notify());
    }
}

pub fn is_open() -> bool {
    STATE.with(|s| s.borrow().is_some())
}

/// The viewer, or the panel in its place while a screenshot loads by id.
pub fn is_showing() -> bool {
    is_open() || STATUS.with(|s| s.borrow().is_some())
}

/// The viewer's copies of a screenshot a write changed (a like: the main
/// app's optimistic patch, then its answer or the rollback).
pub(in crate::big_picture) fn apply_edit(id: &str, edit: &hydra_core::screenshots::feed::Edit) {
    STATE.with(|s| {
        if let Some(open) = s.borrow_mut().as_mut() {
            for shot in open.items.iter_mut().filter(|s| s.id == id) {
                edit.apply(shot);
            }
            if let Some(slot) = open.local.as_mut() {
                for entry in slot.entries.iter_mut() {
                    if let Entry::Uploaded(shot) = entry
                        && shot.id == id
                    {
                        edit.apply(shot);
                    }
                }
            }
        }
    });
}

/// Opens the lightbox: the list it browses and the one shown.
pub fn open(items: Vec<Screenshot>, index: usize, cx: &mut App) {
    let generation = next_generation();
    OPENER.with(|o| *o.borrow_mut() = nav::current_focus_id());
    let shown = items.get(index).cloned();
    STATE.with(|s| {
        *s.borrow_mut() = Some(Open {
            items,
            index,
            local: None,
            viewer: Viewer::new(index, LAYER_ID),
            comments: None,
            generation,
            sort: "newest",
            loading_more: false,
            load_more_error: false,
            paging: None,
            pending_after: None,
        })
    });
    fetch_comments(shown, generation, "newest", None, cx);
    redraw(cx);
}

/// Opens My Screenshots' viewer at `entries[index]` with its local slot:
/// the viewer browses `entries` (local and uploaded); a local one shows the
/// local sidebar, an uploaded one the usual sidebar and comments.
/// `focus_after_delete` is the focus after a local delete, by client id.
pub fn open_entries(
    entries: Vec<Entry>,
    index: usize,
    focus_after_delete: std::collections::HashMap<String, Option<String>>,
    cx: &mut App,
) {
    // the local sidebar's drafts saved first
    crate::big_picture::pages::game::local_sidebar::flush_drafts();
    let items: Vec<Screenshot> = entries
        .iter()
        .filter_map(|e| match e {
            Entry::Uploaded(s) => Some(s.clone()),
            Entry::Local(_) => None,
        })
        .collect();
    let (open_local, items_index) = match entries.get(index) {
        Some(Entry::Local(l)) => (Some(l.clone()), 0),
        Some(Entry::Uploaded(s)) => (None, items.iter().position(|i| i.id == s.id).unwrap_or(0)),
        None => return,
    };
    let generation = next_generation();
    OPENER.with(|o| *o.borrow_mut() = nav::current_focus_id());
    let shown = open_local
        .is_none()
        .then(|| items.get(items_index).cloned())
        .flatten();
    STATE.with(|s| {
        *s.borrow_mut() = Some(Open {
            items,
            index: items_index,
            local: Some(LocalSlot {
                entries,
                open: open_local,
                focus_after_delete,
            }),
            viewer: Viewer::new(index, LAYER_ID),
            comments: None,
            generation,
            sort: "newest",
            loading_more: false,
            load_more_error: false,
            paging: None,
            pending_after: None,
        })
    });
    fetch_comments(shown, generation, "newest", None, cx);
    redraw(cx);
}

/// An entry's id (`local:` and the client id for a local one).
fn entry_id(entry: &Entry) -> String {
    match entry {
        Entry::Local(l) => format!("local:{}", l.client_id),
        Entry::Uploaded(s) => s.id.clone(),
    }
}

fn next_generation() -> u64 {
    GENERATION.with(|g| {
        *g.borrow_mut() += 1;
        *g.borrow()
    })
}

/// A page of the shown screenshot's comments, on a worker: the first (no
/// `take`, the server's page size) or the one after `cursor` (appended).
fn fetch_comments(
    shown: Option<Screenshot>,
    generation: u64,
    sort: &'static str,
    cursor: Option<String>,
    cx: &mut App,
) {
    // the sidebar and the comments panel are keyed by the screenshot
    if let Some(shot) = shown.as_ref()
        && cursor.is_none()
    {
        if !super::comments::is_for(&shot.id) {
            crate::big_picture::components::inline_text_field::reset_all();
        }
        super::comments::prepare(shot, cx);
    }
    if let Some(shot) = shown.filter(|_| crate::screenshot_ui::comments_enabled()) {
        let more = cursor.is_some();
        let (path, query) = hydra_core::screenshots::feed::comments_path(
            &shot.owner.id,
            &shot.id,
            cursor.as_deref(),
            None,
            Some(sort),
        );
        let signed_in = crate::app::user_details().is_some();
        let api = crate::app::api();
        crate::ui_thread::spawn(
            "bp-screenshot-comments",
            move || {
                let query: Vec<(&str, String)> =
                    query.iter().map(|(k, v)| (*k, v.clone())).collect();
                api.get(
                    &path,
                    &query,
                    if signed_in {
                        Options::default()
                    } else {
                        Options::public()
                    },
                )
            },
            move |result, cx| {
                STATE.with(|s| {
                    if let Some(open) = s
                        .borrow_mut()
                        .as_mut()
                        .filter(|o| o.generation == generation)
                    {
                        let page = result.map(|v| CommentsPage::from_value(&v));
                        if more {
                            open.loading_more = false;
                            match (page, open.comments.as_mut()) {
                                // the new ones merged in, by id
                                (Ok(page), Some(Ok(current))) => {
                                    for comment in page.items {
                                        if !current.items.iter().any(|c| c.id == comment.id) {
                                            current.items.push(comment);
                                        }
                                    }
                                    current.total = page.total;
                                    current.next_cursor = page.next_cursor;
                                }
                                (Err(_), _) => open.load_more_error = true,
                                _ => {}
                            }
                        } else {
                            open.comments = Some(page.map_err(|_| ()));
                        }
                    }
                });
                redraw(cx);
            },
        );
    }
}

/// The sort changed: the comments load again in the new order (the count
/// stays).
pub(super) fn change_sort(sort: &'static str, cx: &mut App) {
    super::comments::sort_changed();
    let generation = next_generation();
    let shown = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let open = s.as_mut().filter(|o| o.sort != sort)?;
        open.sort = sort;
        open.comments = None;
        open.generation = generation;
        open.loading_more = false;
        open.load_more_error = false;
        open.items.get(open.index).cloned()
    });
    if shown.is_some() {
        fetch_comments(shown, generation, sort, None, cx);
    }
    redraw(cx);
}

/// Loads the comments page after the last one's cursor.
pub(super) fn load_more(cx: &mut App) {
    let next = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let open = s.as_mut()?;
        if open.loading_more {
            return None;
        }
        let cursor = open
            .comments
            .as_ref()
            .and_then(|c| c.as_ref().ok())
            .and_then(|p| p.next_cursor.clone())?;
        open.loading_more = true;
        open.load_more_error = false;
        Some((
            open.items.get(open.index).cloned(),
            open.generation,
            open.sort,
            cursor,
        ))
    });
    if let Some((shown, generation, sort, cursor)) = next {
        fetch_comments(shown, generation, sort, Some(cursor), cx);
    }
    redraw(cx);
}

pub fn close_deleted_local(client_id: &str, focus_after: Option<&str>, cx: &mut App) {
    let showing_deleted = STATE.with(|state| {
        state
            .borrow()
            .as_ref()
            .and_then(|open| open.local.as_ref())
            .and_then(|local| local.open.as_ref())
            .is_some_and(|shot| shot.client_id == client_id)
    });
    if showing_deleted && let Some(window) = crate::big_picture::window() {
        let _ = window.update(cx, |_, window, cx| {
            close(window, cx);
            if let Some(focus_after) = focus_after {
                nav::request_focus_when_available(focus_after, window);
            }
        });
    }
}

pub fn close(window: &mut Window, cx: &mut App) {
    // the local slot's close: its drafts saved first
    crate::big_picture::pages::game::local_sidebar::flush_drafts();
    STATE.with(|s| *s.borrow_mut() = None);
    STATUS.with(|s| *s.borrow_mut() = None);
    super::comments::reset();
    crate::big_picture::components::inline_text_field::reset_all();
    if let Some(id) = OPENER.with(|o| o.borrow_mut().take()) {
        nav::set_focus(&id, window);
    }
    redraw(cx);
}

/// The status while no screenshot shows: loading one by id, or why it
/// can't be shown.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Loading,
    Private,
    Unavailable,
}

thread_local! {
    /// The status panel's status and the request it is for.
    static STATUS: RefCell<Option<(Status, u64)>> = const { RefCell::new(None) };
}

const STATUS_REGION_ID: &str = "screenshot-lightbox-status";
const STATUS_CLOSE_FOCUS_ID: &str = "screenshot-lightbox-status-close";

/// Opens a screenshot by id (a notification's `?screenshot=`): the loading
/// panel, then the screenshot (the main app's `fetch_screenshot`), or the
/// private / unavailable panel. `at_comments` gives the comments the focus.
pub fn open_by_id(owner: String, id: String, at_comments: bool, cx: &mut App) {
    let generation = next_generation();
    OPENER.with(|o| *o.borrow_mut() = nav::current_focus_id());
    STATUS.with(|s| *s.borrow_mut() = Some((Status::Loading, generation)));
    redraw(cx);
    crate::screenshot_ui::fetch_screenshot(owner, id, move |result, cx| {
        let current = STATUS.with(|s| s.borrow().is_some_and(|(_, g)| g == generation));
        if !current {
            return;
        }
        let failed = match result {
            Ok(Some(shot)) => {
                STATUS.with(|s| *s.borrow_mut() = None);
                let opener = OPENER.with(|o| o.borrow().clone());
                let comments = (at_comments && crate::screenshot_ui::comments_enabled())
                    .then(|| super::comments::stage_right(&shot))
                    .flatten();
                open(vec![shot], 0, cx);
                OPENER.with(|o| *o.borrow_mut() = opener);
                if let Some(id) = comments {
                    STATE.with(|s| {
                        if let Some(open) = s.borrow_mut().as_mut() {
                            open.viewer.initial_focus = id;
                        }
                    });
                }
                return;
            }
            Ok(None) => Status::Unavailable,
            Err(error) => {
                let code = hydra_core::screenshots::feed::api_error_code(&error);
                if code != Some("screenshots/private") && code != Some("screenshots/not-found") {
                    log::error!("Failed to load screenshot: {error}");
                }
                if code == Some("screenshots/private") {
                    Status::Private
                } else {
                    Status::Unavailable
                }
            }
        };
        STATUS.with(|s| *s.borrow_mut() = Some((failed, generation)));
        redraw(cx);
    });
}

/// The status panel: the backdrop, a centered card (the icon, the message,
/// Close) in a navigation layer of its own; B, Close or a press on the
/// overlay closes it.
fn render_status(status: Status, window: &mut Window) -> AnyElement {
    use crate::big_picture::nav::elements::Layer;
    use hydra_bp_nav::screen_actions::{ScreenActionDefinition, ScreenActions};
    let (glyph, key) = match status {
        Status::Loading => ("image", "big_picture.screenshots_loading"),
        Status::Private => ("lock-simple", "big_picture.screenshots_error_private"),
        Status::Unavailable => ("prohibit", "big_picture.screenshots_error_unavailable"),
    };
    let fade = crate::big_picture::components::fx::level(
        "screenshot-lightbox-status",
        true,
        200.,
        crate::theme::ease_in_out,
        window,
    );
    let mut actions = ScreenActions::default();
    actions.press.b = Some(ScreenActionDefinition::Handler(Handler::new(
        |window, cx| close(window, cx),
    )));
    nav::screen_actions("screenshot-lightbox-status-back", actions);
    let viewport_w = f32::from(window.viewport_size().width);
    let viewport_h = f32::from(window.viewport_size().height);
    let card = nav::elements::without_region(|| {
        Layer::new("screenshot-lightbox-status-layer")
            .generated()
            .root_region(STATUS_REGION_ID)
            .initial_focus(STATUS_CLOSE_FOCUS_ID)
            .scope(|| {
                Group::vertical(STATUS_REGION_ID).scope(|| {
                    div()
                        .relative()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(theme::spacing(3.)))
                        .w(px(440f32.min(viewport_w - 64.)))
                        .py(px(theme::spacing(8.)))
                        .px(px(theme::spacing(6.)))
                        .border_1()
                        .border_color(theme::secondary_border())
                        .rounded(px(16.))
                        .bg(theme::surface())
                        .text_color(theme::text_secondary())
                        .text_center()
                        .child(nav::elements::region_probe(STATUS_REGION_ID))
                        .child(icon(glyph, 40., theme::text_secondary()))
                        .child(
                            div()
                                .text_color(theme::text())
                                .text_size(px(18.))
                                .line_height(theme::normal_line_height(18.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(tr(key)),
                        )
                        .child(
                            Button::new(STATUS_CLOSE_FOCUS_ID, tr("big_picture.screenshots_close"))
                                .variant(Variant::Secondary)
                                .on_click(Handler::new(|window, cx| close(window, cx)))
                                .render(window),
                        )
                        .into_any_element()
                })
            })
    });
    let pad = (viewport_h * 0.04).clamp(16., 40.);
    let el = crate::big_picture::components::backdrop::backdrop(fade, None)
        .id("screenshot-lightbox-status-backdrop")
        .child(
            div()
                .id("screenshot-lightbox-status-overlay")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .p(px(pad))
                .opacity(fade)
                .on_mouse_down(gpui::MouseButton::Left, |_, window, cx| close(window, cx))
                .child(
                    div()
                        .id("screenshot-lightbox-status-card")
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(card),
                ),
        )
        .into_any_element();
    crate::big_picture::components::window_portal(el, window)
}

/// The lightbox over the whole window (the media viewer with its
/// sidebar), when open; the status panel while one loads by id.
pub fn render(window: &mut Window) -> Option<AnyElement> {
    let open = STATE.with(|s| s.borrow().is_some());
    if !open && let Some((status, _)) = STATUS.with(|s| *s.borrow()) {
        return Some(render_status(status, window));
    }
    render_viewer(window)
}

fn render_viewer(window: &mut Window) -> Option<AnyElement> {
    // the local slot's entries, else the items; the current one alone
    // when the list lacks it
    let (list, current, comments, focus_after) = STATE.with(|s| {
        let s = s.borrow();
        let open = s.as_ref()?;
        let uploaded = || open.items.get(open.index).cloned().map(Entry::Uploaded);
        let (list, current) = match &open.local {
            Some(slot) => {
                let current = match &slot.open {
                    Some(l) => Entry::Local(l.clone()),
                    None => uploaded()?,
                };
                let id = entry_id(&current);
                let list = if slot.entries.iter().any(|e| entry_id(e) == id) {
                    slot.entries
                        .iter()
                        .map(|e| {
                            if entry_id(e) == id {
                                current.clone()
                            } else {
                                e.clone()
                            }
                        })
                        .collect()
                } else {
                    vec![current.clone()]
                };
                (list, current)
            }
            None => (
                open.items.iter().cloned().map(Entry::Uploaded).collect(),
                uploaded()?,
            ),
        };
        let focus_after = match (&open.local, &current) {
            (Some(slot), Entry::Local(l)) => {
                slot.focus_after_delete.get(&l.client_id).cloned().flatten()
            }
            _ => None,
        };
        Some((
            list,
            current,
            open.comments.as_ref().map(|c| c.clone().ok()),
            focus_after,
        ))
    })?;
    let items: Vec<ViewerItem> = list
        .iter()
        .map(|entry| match entry {
            Entry::Local(l) => ViewerItem {
                video: false,
                src: l.path.clone(),
                thumb: l.preview_path.clone().unwrap_or_else(|| l.path.clone()),
                alt: crate::screenshot_ui::local_title(l).to_string(),
            },
            Entry::Uploaded(item) => ViewerItem {
                video: false,
                src: item.image_url.clone().unwrap_or_default(),
                thumb: item.thumbnail_url.clone().unwrap_or_default(),
                alt: super::game_title(item).to_string(),
            },
        })
        .collect();
    // why each item is blurred (an uploaded one): the gate over a
    // blurred picture
    let reasons: Vec<Option<BlurReason>> = list
        .iter()
        .map(|entry| match entry {
            Entry::Uploaded(s) => blur_reason(s),
            Entry::Local(_) => None,
        })
        .collect();
    let last = list.len().saturating_sub(1);
    let at_last = list
        .iter()
        .position(|e| entry_id(e) == entry_id(&current))
        .is_some_and(|i| i == last);
    let blurred: Vec<usize> = reasons
        .iter()
        .enumerate()
        .filter_map(|(i, r)| r.map(|_| i))
        .collect();
    // the comments' sort and load-more state, read before the viewer holds
    // the state (the sidebar is built inside it, in the viewer's layer)
    let status = STATE
        .with(|s| {
            s.borrow()
                .as_ref()
                .map(|o| (o.sort, o.loading_more, o.load_more_error))
        })
        .unwrap_or(("newest", false, false));
    // the stage's right: a local one's first field
    let stage_overrides = match &current {
        Entry::Local(l) => {
            crate::big_picture::pages::game::local_sidebar::entry_focus_id(l).map(|id| {
                hydra_bp_nav::FocusOverrides::new().with(
                    hydra_bp_nav::FocusDirection::Right,
                    hydra_bp_nav::FocusOverrideTarget::item(id),
                )
            })
        }
        // right to the composer (or its sign-in) while comments
        // show
        Entry::Uploaded(shot) => crate::screenshot_ui::comments_enabled()
            .then(|| super::comments::stage_right(shot))
            .flatten()
            .map(|id| {
                hydra_bp_nav::FocusOverrides::new().with(
                    hydra_bp_nav::FocusDirection::Right,
                    hydra_bp_nav::FocusOverrideTarget::item(id),
                )
            }),
    };
    let uploaded_shown = matches!(current, Entry::Uploaded(_));
    let build: Box<dyn FnOnce(&mut Window) -> AnyElement + '_> = match current {
        Entry::Uploaded(shot) => Box::new(move |window| sidebar(&shot, comments, status, window)),
        // a local one: the local sidebar
        Entry::Local(l) => Box::new(move |window| {
            crate::big_picture::pages::game::local_sidebar::render(
                &l,
                hydra_bp_nav::FocusOverrideTarget::item(media_viewer::STAGE_ID),
                focus_after,
                // the viewer's sidebar at this width (30% of the window's
                // width at 1280x720), inside its 1px border
                media_viewer::sidebar_width(f32::from(window.viewport_size().width)) - 1.,
                window,
            )
        }),
    };
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let open = s.as_mut()?;
        // a step past the end: an uploaded one shown, the feed has more,
        // and the last one is shown
        let past_end = uploaded_shown && open.paging.is_some_and(|p| p.has_more) && at_last;
        // a failed page at the end: the notice over the shown
        // screenshot
        let notice = (past_end && open.paging.is_some_and(|p| p.failed))
            .then(|| (open.viewer.index, load_error_notice()));
        Some(media_viewer::render(
            &mut open.viewer,
            media_viewer::Props {
                items: &items,
                hooks: hooks(),
                show_filmstrip: false,
                show_counter: false,
                can_navigate_past_end: past_end,
                sidebar: None,
                build_sidebar: Some(build),
                stage_overrides,
                frames: Default::default(),
                video_holds_chrome: false,
                thumb_preview: true,
                video_chrome: None,
                blur_gate: Some(media_viewer::BlurGate {
                    indices: blurred,
                    overlay: std::rc::Rc::new(move |index| {
                        gate_overlay(reasons.get(index).copied().flatten())
                    }),
                }),
                stage_notice: notice,
            },
            window,
        ))
    })
}

/// The load error notice: the message and Retry 48px above the stage's
/// bottom, centered. Retry (or A) asks the page again.
fn load_error_notice() -> AnyElement {
    let pointer = nav::pointer_events();
    div()
        .absolute()
        .left_0()
        .right_0()
        .bottom(px(theme::spacing(6.)))
        .flex()
        .justify_center()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(theme::spacing(3.)))
                .py(px(theme::spacing(2.)))
                .px(px(theme::spacing(4.)))
                .border_1()
                .border_color(theme::secondary_border())
                .rounded(px(theme::spacing(2.)))
                .bg(crate::theme::black(0.7))
                .text_color(theme::text())
                .text_size(px(14.))
                .line_height(theme::normal_line_height(14.))
                .whitespace_nowrap()
                .child(tr("big_picture.screenshots_load_more_failed"))
                .child(
                    div()
                        .id("screenshot-viewer-load-retry")
                        .flex()
                        .items_center()
                        .gap(px(theme::spacing(2.)))
                        .h(px(40.))
                        .px(px(theme::spacing(4.)))
                        .border_1()
                        .border_color(theme::secondary_border())
                        .rounded(px(theme::SPACING_UNIT))
                        .bg(crate::theme::black(0.55))
                        .child(icon("arrow-clockwise", 18., theme::text()))
                        .child(tr("big_picture.screenshots_retry"))
                        .when(pointer, |d| {
                            d.cursor_pointer()
                                .hover(|s| s.bg(white(0.12)))
                                .on_click(|_, _, cx| navigate_past_end(cx))
                        }),
                ),
        )
        .into_any_element()
}

fn hooks() -> Hooks {
    Hooks {
        access: |cx, f| {
            STATE.with(|s| {
                if let Some(open) = s.borrow_mut().as_mut() {
                    f(&mut open.viewer);
                }
            });
            redraw(cx);
        },
        // the screenshot shown changes, its comments load
        navigate: |index, _, cx| shown_changed(index, cx),
        past_end: Some(|_, cx| navigate_past_end(cx)),
        close: |_, window, cx| close(window, cx),
        // the stage's A: reveal a blurred picture
        primary: Some(|window, cx| reveal_current(window, cx)),
        video: None,
        drag: None,
    }
}

/// The screenshot shown changed, its comments load.
fn shown_changed(index: usize, cx: &mut App) {
    // the local slot: the local drafts saved first, then a local one
    // opens or an uploaded one
    let in_slot = STATE.with(|s| s.borrow().as_ref().is_some_and(|o| o.local.is_some()));
    if in_slot {
        crate::big_picture::pages::game::local_sidebar::flush_drafts();
        let local = STATE.with(|s| {
            let mut s = s.borrow_mut();
            let open = s.as_mut()?;
            let slot = open.local.as_mut()?;
            match slot.entries.get(index)?.clone() {
                Entry::Local(l) => {
                    slot.open = Some(l);
                    open.comments = None;
                    Some(true)
                }
                Entry::Uploaded(shot) => {
                    slot.open = None;
                    Some(false).inspect(|_| {
                        if let Some(at) = open.items.iter().position(|i| i.id == shot.id) {
                            open.index = at;
                        }
                    })
                }
            }
        });
        match local {
            Some(true) => {
                redraw(cx);
                return;
            }
            Some(false) => {
                let at = STATE.with(|s| s.borrow().as_ref().map(|o| o.index).unwrap_or(0));
                return shown_uploaded(at, cx);
            }
            None => return,
        }
    }
    shown_uploaded(index, cx);
}

/// The uploaded screenshot at `index` of the items is shown: its comments
/// load.
fn shown_uploaded(index: usize, cx: &mut App) {
    let generation = next_generation();
    let (shown, sort) = STATE
        .with(|s| {
            let mut s = s.borrow_mut();
            let open = s.as_mut()?;
            open.index = index;
            open.comments = None;
            open.generation = generation;
            open.loading_more = false;
            open.load_more_error = false;
            Some((open.items.get(index).cloned(), open.sort))
        })
        .unwrap_or((None, "newest"));
    fetch_comments(shown, generation, sort, None, cx);
    redraw(cx);
}

/// Why a screenshot is blurred.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BlurReason {
    Sensitive,
    Spoiler,
}

/// Why the screenshot is blurred: none without a picture; the sensitive
/// gate first, then an unrevealed spoiler.
fn blur_reason(shot: &Screenshot) -> Option<BlurReason> {
    shot.image_url.as_ref()?;
    if super::sensitive_hidden(shot) {
        Some(BlurReason::Sensitive)
    } else if super::spoiler_blurred(shot) {
        Some(BlurReason::Spoiler)
    } else {
        None
    }
}

/// Reveals the shown one: a spoiler is revealed (the shared set, the cards
/// follow); a sensitive picture goes through the sensitive gate
/// (`sensitive_modal`), with nothing to run after it.
fn reveal_current(window: &mut Window, cx: &mut App) {
    // a local one shown: nothing
    let shown = STATE.with(|s| {
        s.borrow()
            .as_ref()
            .filter(|o| o.local.as_ref().is_none_or(|slot| slot.open.is_none()))
            .and_then(|o| o.items.get(o.index).cloned())
    });
    let Some(shot) = shown else { return };
    match blur_reason(&shot) {
        Some(BlurReason::Sensitive) => {
            super::sensitive_modal::guard(&shot, |_, _| {}, window, cx);
        }
        Some(BlurReason::Spoiler) => {
            super::reveal_spoiler(&shot.id);
            redraw(cx);
        }
        // else a failed page at the end loads again
        None => {
            let retry = STATE.with(|s| {
                s.borrow().as_ref().is_some_and(|o| {
                    o.paging
                        .is_some_and(|p| p.has_more && p.failed && o.index + 1 == o.items.len())
                })
            });
            if retry {
                navigate_past_end(cx);
            }
        }
    }
}

/// The spoiler gate: the warning, the Reveal button (eye 18), the "Press
/// A" hint.
fn gate_overlay(reason: Option<BlurReason>) -> AnyElement {
    let (warning, reveal) = match reason {
        Some(BlurReason::Sensitive) => (
            "big_picture.screenshots_sensitive_warning",
            "big_picture.screenshots_sensitive_reveal",
        ),
        _ => (
            "big_picture.screenshots_spoiler_warning",
            "big_picture.screenshots_reveal_spoiler",
        ),
    };
    let pointer = nav::pointer_events();
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(12.))
        .p(px(16.))
        .text_color(theme::text())
        .text_size(px(18.))
        .line_height(theme::normal_line_height(18.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(tr(warning))
        .child(
            div()
                .id("screenshot-viewer-reveal")
                .flex()
                .items_center()
                .gap(px(8.))
                .h(px(40.))
                .px(px(16.))
                .border_1()
                .border_color(theme::secondary_border())
                .rounded(px(4.))
                .bg(crate::theme::black(0.55))
                .text_size(px(14.))
                .line_height(theme::normal_line_height(14.))
                .font_weight(FontWeight::NORMAL)
                .child(icon("eye", 18., theme::text()))
                .child(tr(reveal))
                .when(pointer, |d| {
                    d.cursor_pointer()
                        .hover(|s| s.bg(white(0.12)))
                        .on_click(|_, window, cx| reveal_current(window, cx))
                }),
        )
        .child(
            div()
                .text_color(theme::text_secondary())
                .text_size(px(13.))
                .line_height(theme::normal_line_height(13.))
                .font_weight(FontWeight::NORMAL)
                .child(tr("big_picture.screenshots_reveal_spoiler_hint")),
        )
        .into_any_element()
}

/// A 44px icon-only `Button` (no label).
fn icon_button(
    id: String,
    variant: Variant,
    glyph: &'static str,
    overrides: Option<FocusOverrides>,
    on_click: Handler,
    window: &mut Window,
) -> AnyElement {
    let mut button = Button::new(id, "")
        .variant(variant)
        .size(Size::Icon)
        .icon(glyph, 20.)
        .on_click(on_click);
    if let Some(overrides) = overrides {
        button = button.navigation_overrides(overrides);
    }
    button.label = None;
    button.render(window)
}

/// A small square picture (cropped to cover).
fn square(url: Option<&str>, d: f32, radius: f32, scale: f32) -> Option<AnyElement> {
    let url = url.filter(|u| !u.is_empty())?;
    let dev = (d * scale).round() as u32;
    let image = art::picture(&format!("bp-square:{dev}:{url}"), url, move |image| {
        Made::from(art::cover_fill(&image, dev, dev))
    })
    .image()?;
    Some(
        img(ImageSource::Render(image))
            .flex_none()
            .size(px(d))
            .rounded(px(radius))
            .object_fit(ObjectFit::Fill)
            .into_any_element(),
    )
}

/// The capture date in local time, as `Jan 5, 2026, 3:04 PM`.
pub(in crate::big_picture) fn capture_date(ms: i64) -> String {
    use chrono::TimeZone;
    chrono::Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|d| d.format("%b %-d, %Y, %-I:%M %p").to_string())
        .unwrap_or_default()
}

/// The viewer's sidebar: the screenshot's details and the comments.
fn sidebar(
    shot: &Screenshot,
    comments: Option<Option<CommentsPage>>,
    status: (&'static str, bool, bool),
    window: &mut Window,
) -> AnyElement {
    let scale = window.scale_factor();
    let me = crate::app::user_details()
        .and_then(|u| u.get("id").and_then(|v| v.as_str()).map(str::to_string));
    let owner = me.as_deref() == Some(shot.owner.id.as_str());
    let text_w = SIDEBAR_W - 1. - 40.;
    let secondary = theme::text_secondary();
    let id = &shot.id;
    // the sidebar's left edge goes back to the stage
    let stage = || {
        FocusOverrides::new().with(
            FocusDirection::Left,
            FocusOverrideTarget::item(media_viewer::STAGE_ID),
        )
    };
    // the description: the owner's InlineTextField, another user's text
    let description = shot.description.clone().filter(|d| !d.is_empty());
    // (built inside the summary's focus group, below: focus items join the
    // group they are made in)
    let make_field = |window: &mut Window| {
        if owner {
            use crate::big_picture::components::inline_text_field::{InlineTextField, Look};
            let target = shot.clone();
            return Some(
                InlineTextField {
                    focus_id: format!("screenshot-lightbox-description:{id}"),
                    label: tr("big_picture.screenshots_description_label"),
                    value: shot.description.clone().unwrap_or_default(),
                    placeholder: tr("big_picture.screenshots_add_description"),
                    max_length: hydra_core::screenshots::preferences::DESCRIPTION_MAX_LENGTH,
                    allow_empty: true,
                    disabled: false,
                    icon: Some(("plus-bold", 18.)),
                    navigation_overrides: Some(stage()),
                    navigation_order: Some(0.),
                    sanitize: Some(
                        hydra_core::screenshots::preferences::sanitize_description_input,
                    ),
                    on_save: std::rc::Rc::new(move |description, _, cx| {
                        save_description(&target, description, cx)
                    }),
                    look: Look::DESCRIPTION,
                    width: text_w,
                }
                .render(window),
            );
        }
        description.clone().map(|text| {
            // the description (h4)
            div()
                .text_size(px(20.))
                .line_height(px(26.))
                .font_weight(FontWeight::BOLD)
                .text_color(theme::text())
                .child(text)
                .into_any_element()
        })
    };
    // a link: close the viewer, then navigate
    let navigate_away = |path: String| {
        Handler::new(move |window, cx| {
            close(window, cx);
            crate::big_picture::navigate(&path, cx);
        })
    };
    // the owner's profile path, the id percent-encoded
    let owner_path = format!(
        "{}/profile/{}",
        hydra_bp_data::helpers::game::BASE_PATH,
        shot.owner
            .id
            .bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' => (b as char).to_string(),
                b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')' => {
                    (b as char).to_string()
                }
                _ => format!("%{b:02X}"),
            })
            .collect::<String>()
    );
    // the game's path: none for a custom game or without an object id
    let game_path = (!shot.is_custom_game)
        .then(|| shot.object_id.as_deref().filter(|o| !o.is_empty()))
        .flatten()
        .map(|object_id| {
            hydra_bp_data::helpers::game::game_details_path(
                &shot.shop,
                object_id,
                shot.game_title.as_deref(),
            )
        });
    let owner_link = div()
        .flex()
        .items_center()
        .gap(px(4.))
        // the links' -3px side margins (their hover box reaches out)
        .mx(px(-3.))
        .px(px(3.))
        .py(px(2.))
        .rounded(px(8.))
        .children(square(
            shot.owner.profile_image_url.as_deref(),
            20.,
            4.,
            scale,
        ))
        .child(
            div()
                .text_color(theme::text())
                .text_size(px(13.333))
                .line_height(theme::normal_line_height(13.333))
                .child(shot.owner.display_name.clone()),
        );
    let game_content = div()
        .flex()
        .items_center()
        .gap(px(6.))
        .mx(px(-3.))
        .px(px(3.))
        .py(px(2.))
        .rounded(px(8.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(
            div()
                .size(px(20.))
                .flex_none()
                .rounded(px(4.))
                .overflow_hidden()
                .bg(theme::secondary())
                .children(square(shot.game_icon_url.as_deref(), 20., 0., scale)),
        )
        .child(
            div()
                .line_height(theme::normal_line_height(14.))
                .child(super::game_title(shot)),
        )
        // a custom game (no game page): its tag
        .when(shot.is_custom_game, |d| {
            d.child(tag(tr("big_picture.screenshots_custom_game_tag")))
        });
    let make_byline = || {
        Group::horizontal(format!("screenshot-lightbox-byline:{id}")).scope(|| {
            let owner_id = format!("screenshot-lightbox-owner:{id}");
            let owner_press = navigate_away(owner_path);
            let owner_el = FocusItem::new(owner_id.clone())
                .navigation_overrides(stage())
                .primary(owner_press.clone())
                .on_click(owner_press)
                .wrap(owner_link.id(SharedString::from(owner_id)))
                .into_any_element();
            // the game: a link with a path, else the plain title
            let game_el = match game_path {
                Some(path) => {
                    let game_id = format!("screenshot-lightbox-game:{id}");
                    let press = navigate_away(path);
                    FocusItem::new(game_id.clone())
                        .navigation_overrides(
                            FocusOverrides::new()
                                .with(FocusDirection::Right, FocusOverrideTarget::Block),
                        )
                        .primary(press.clone())
                        .on_click(press)
                        .wrap(game_content.id(SharedString::from(game_id)))
                        .into_any_element()
                }
                None => game_content.into_any_element(),
            };
            div()
                .relative()
                .flex()
                .items_center()
                .gap(px(8.))
                .h(px(20.))
                .text_color(secondary)
                .child(nav::elements::region_probe(&format!(
                    "screenshot-lightbox-byline:{id}"
                )))
                .child(owner_el)
                .child(
                    div()
                        .size(px(4.))
                        .flex_none()
                        .rounded_full()
                        .bg(secondary)
                        .opacity(0.7),
                )
                .child(game_el)
        })
    };
    let visibility = match shot.visibility.as_deref() {
        Some("FRIENDS") => "big_picture.screenshots_visibility_friends",
        Some("PRIVATE") => "big_picture.screenshots_visibility_private",
        _ => "big_picture.screenshots_visibility_public",
    };
    // the visibility tag: the owner's only
    let date_row = div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(
            div()
                .text_color(secondary)
                .text_size(px(13.))
                .line_height(theme::normal_line_height(13.))
                .child(capture_date(shot.captured_at)),
        )
        .when(owner && shot.visibility.is_some(), |d| {
            d.child(tag(tr(visibility)))
        });
    let block_right =
        || FocusOverrides::new().with(FocusDirection::Right, FocusOverrideTarget::Block);
    let make_actions = |window: &mut Window| {
        Group::horizontal(format!("screenshot-lightbox-actions:{id}")).scope(|| {
            let like = Button::new(
                format!("screenshot-lightbox-like:{id}"),
                shot.like_count.to_string(),
            )
            .variant(Variant::Secondary)
            .size(Size::Small)
            .icon(
                if shot.liked_by_me {
                    "heart-fill"
                } else {
                    "heart"
                },
                20.,
            )
            .navigation_overrides(stage())
            // the main app's `toggle_like` (a write that reaches the owner:
            // refused in test mode)
            .on_click(super::like(shot))
            .render(window);
            let side = if owner {
                // manage (its modal) and delete (after its confirmation)
                let target = shot.clone();
                div()
                    .flex()
                    .gap(px(8.))
                    .child(icon_button(
                        format!("screenshot-lightbox-manage:{id}"),
                        Variant::Secondary,
                        "gear-six",
                        None,
                        Handler::new(move |_, cx| super::manage_modal::open(&target, cx)),
                        window,
                    ))
                    .child({
                        let target = shot.clone();
                        icon_button(
                            format!("screenshot-lightbox-delete:{id}"),
                            Variant::Danger,
                            "trash",
                            Some(block_right()),
                            Handler::new(move |_, cx| request_delete(&target, cx)),
                            window,
                        )
                    })
                    .into_any_element()
            } else {
                // Report (its modal), Reported once sent
                let reported = super::report_modal::is_reported(id);
                let target = shot.clone();
                Button::new(
                    format!("screenshot-lightbox-report:{id}"),
                    tr(if reported {
                        "big_picture.screenshots_reported"
                    } else {
                        "big_picture.screenshots_report"
                    }),
                )
                .variant(Variant::Secondary)
                .size(Size::Small)
                .icon("flag", 20.)
                .disabled(reported)
                .navigation_overrides(block_right())
                .on_click(Handler::new(move |_, cx| {
                    super::report_modal::open(&target, cx)
                }))
                .render(window)
            };
            // sized by its buttons: the owner's 44px icon buttons, else the
            // 40px small ones
            div()
                .relative()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .h(px(if owner { 44. } else { 40. }))
                .child(nav::elements::region_probe(&format!(
                    "screenshot-lightbox-actions:{id}"
                )))
                .child(like)
                .child(side)
        })
    };
    // the sidebar's vertical focus group: the summary, the actions and
    // the comments, in this order
    Group::vertical(SIDEBAR_REGION_ID).scope(|| {
        let details = div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .pt(px(24.))
            .px(px(20.))
            .pb(px(16.))
            .child({
                // the summary's vertical focus group
                let summary = format!("screenshot-lightbox-summary:{id}");
                Group::vertical(summary.clone()).scope(|| {
                    div()
                        .relative()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(nav::elements::region_probe(&summary))
                        .children(make_field(window))
                        .child(make_byline())
                        .child(date_row)
                })
            })
            .child(make_actions(window));

        let comments_el = crate::screenshot_ui::comments_enabled().then(|| {
            let scroll = COMMENTS_SCROLL.with(|h| h.clone());
            super::comments::panel(
                shot,
                comments,
                status,
                &scroll,
                FocusOverrideTarget::item(media_viewer::STAGE_ID),
                owner,
                window,
            )
        });
        div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .child(nav::elements::region_probe(SIDEBAR_REGION_ID))
            .child(details)
            .children(comments_el)
            .into_any_element()
    })
}

/// The viewer sidebar's focus region.
const SIDEBAR_REGION_ID: &str = "screenshot-viewer-sidebar";

/// A tag: the visibility and the custom game.
fn tag(text: SharedString) -> AnyElement {
    div()
        .px(px(6.))
        .py(px(2.))
        .border_1()
        .border_color(white(0.1))
        .rounded(px(6.))
        .text_color(theme::text_secondary())
        .text_size(px(12.))
        .line_height(theme::normal_line_height(12.))
        .font_weight(FontWeight::MEDIUM)
        .child(text)
        .into_any_element()
}

/// A small square picture (the comments' avatars).
pub(super) fn square_picture(
    url: Option<&str>,
    d: f32,
    radius: f32,
    scale: f32,
) -> Option<AnyElement> {
    square(url, d, radius, scale)
}

/// The uploaded screenshot shown (the comments panel's `screenshot`).
pub(super) fn shown_screenshot() -> Option<Screenshot> {
    STATE.with(|s| {
        let s = s.borrow();
        let open = s.as_ref()?;
        if open.local.as_ref().is_some_and(|slot| slot.open.is_some()) {
            return None;
        }
        open.items.get(open.index).cloned()
    })
}

/// The shown screenshot's loaded comments, for the panel's writes (None
/// while they load, after a failure or for another screenshot).
pub(super) fn with_comments<R>(
    screenshot_id: &str,
    f: impl FnOnce(&mut CommentsPage) -> R,
) -> Option<R> {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let open = s.as_mut()?;
        if open.items.get(open.index).map(|i| i.id.as_str()) != Some(screenshot_id) {
            return None;
        }
        match open.comments.as_mut()? {
            Ok(page) => Some(f(page)),
            Err(()) => None,
        }
    })
}

/// The first comments page again after it failed.
pub(super) fn retry_comments(cx: &mut App) {
    let generation = next_generation();
    let next = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let open = s.as_mut()?;
        open.comments = None;
        open.generation = generation;
        open.loading_more = false;
        open.load_more_error = false;
        Some((open.items.get(open.index).cloned(), open.sort))
    });
    if let Some((shown, sort)) = next {
        fetch_comments(shown, generation, sort, None, cx);
    }
    redraw(cx);
}

/// Saves the description: the screenshot's settings with the new
/// description (`read_settings`, `settings_update`) through the main app's
/// update, with Big Picture's toasts.
fn save_description(shot: &Screenshot, description: String, cx: &mut App) -> bool {
    use hydra_core::screenshots::feed as logic;
    let mut values = logic::read_settings(shot);
    values.description = description;
    let update = logic::settings_update(shot, &values);
    if update.is_empty() {
        return true;
    }
    let done: crate::screenshot_ui::UpdateDone = Box::new(|result, cx| {
        let hidden = |r: &serde_json::Value, field: &str| {
            r.get("textModeration")
                .and_then(|m| m.get(field))
                .and_then(|v| v.as_str())
                == Some("hidden")
        };
        let options = super::settings_toast();
        match result {
            Ok(r) if hidden(r, "title") => crate::big_picture::components::toast::show_warning(
                tr("screenshots.title_not_allowed").to_string(),
                options,
                cx,
            ),
            Ok(r) if hidden(r, "description") => {
                crate::big_picture::components::toast::show_warning(
                    tr("screenshots.description_only_visible_to_you").to_string(),
                    options,
                    cx,
                )
            }
            Ok(_) => crate::big_picture::components::toast::show_success(
                tr("big_picture.screenshots_saved").to_string(),
                options,
                cx,
            ),
            Err(code) => crate::big_picture::components::toast::show_error(
                super::error_message(code),
                options,
                cx,
            ),
        }
    });
    crate::screenshot_ui::update_screenshot_with(shot, update, Some(done), cx);
    true
}

/// The screenshot delete's state: its confirmation's motion, the
/// screenshot asked about, whether the delete runs, and the removal
/// waiting for the confirmation's exit.
#[derive(Default)]
struct Delete {
    motion: crate::big_picture::components::modal::ModalMotion,
    target: Option<Screenshot>,
    busy: bool,
    removed: bool,
}

thread_local! {
    static DELETE: RefCell<Delete> = RefCell::new(Delete::default());
}

/// Asks before deleting the screenshot.
fn request_delete(shot: &Screenshot, cx: &mut App) {
    DELETE.with(|d| {
        let mut d = d.borrow_mut();
        d.target = Some(shot.clone());
        d.removed = false;
        d.motion.set_visible(true, std::time::Instant::now());
    });
    redraw(cx);
}

fn close_delete(cx: &mut App) {
    DELETE.with(|d| {
        let mut d = d.borrow_mut();
        if !d.busy {
            d.motion.set_visible(false, std::time::Instant::now());
        }
    });
    redraw(cx);
}

/// Deletes through the main app's delete (gone already counts), the toast;
/// once removed the confirmation closes, and the viewer closes after its
/// exit.
fn confirm_delete(cx: &mut App) {
    let Some(shot) = DELETE.with(|d| d.borrow().target.clone()) else {
        return;
    };
    DELETE.with(|d| d.borrow_mut().busy = true);
    redraw(cx);
    crate::screenshot_ui::delete_screenshot(shot.id.clone(), move |result, cx| {
        let code = result
            .as_ref()
            .err()
            .and_then(|e| hydra_core::screenshots::feed::api_error_code(e));
        let gone = result.is_ok() || code == Some("screenshots/not-found");
        match &result {
            Ok(()) => crate::big_picture::components::toast::show_success(
                tr("big_picture.screenshots_deleted").to_string(),
                super::settings_toast(),
                cx,
            ),
            Err(error) if !gone => {
                log::error!("Failed to delete screenshot: {error}");
                crate::big_picture::components::toast::show_error(
                    super::error_message(code),
                    super::settings_toast(),
                    cx,
                );
            }
            Err(_) => {}
        }
        DELETE.with(|d| {
            let mut d = d.borrow_mut();
            d.busy = false;
            if gone {
                d.removed = true;
                d.motion.set_visible(false, std::time::Instant::now());
            }
        });
        redraw(cx);
    });
}

/// The screenshot delete's `ConfirmationModal` (over the viewer); after a
/// removal its exit closes the viewer.
pub fn render_delete(window: &mut Window) -> Option<AnyElement> {
    use crate::big_picture::modals::confirmation::{self, ConfirmationModal};
    let now = std::time::Instant::now();
    let (mounted, busy, removed) = DELETE.with(|d| {
        let d = d.borrow();
        (d.motion.mounted(now), d.busy, d.removed)
    });
    if !mounted {
        if removed {
            DELETE.with(|d| *d.borrow_mut() = Delete::default());
            window.on_next_frame(|window, cx| close(window, cx));
        }
        return None;
    }
    let motion = DELETE.with(|d| std::mem::take(&mut d.borrow_mut().motion));
    let t = |key: &str| crate::big_picture::components::exact(&tr(&format!("big_picture.{key}")));
    let modal = ConfirmationModal {
        layer_id: "screenshot-lightbox-delete-confirmation".into(),
        title: t("screenshots_delete_title"),
        description: t("screenshots_delete_description"),
        confirm_label: t("screenshots_delete"),
        cancel_label: t("screenshots_cancel"),
        on_close: Handler::new(|_, cx| close_delete(cx)),
        on_confirm: Handler::new(|_, cx| confirm_delete(cx)),
        loading: busy,
        danger: true,
        close_on_backdrop: true,
        style: confirmation::style(window),
        power_buttons: false,
    }
    .render(&motion, window);
    DELETE.with(|d| d.borrow_mut().motion = motion);
    modal.map(|m| crate::big_picture::components::window_portal(m, window))
}
