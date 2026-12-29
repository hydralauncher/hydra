//! The notifications list beside the bell, in a navigation layer of its own:
//! the account's and this device's notifications, with the bell's unread
//! count. The texts, links, order and paging are the desktop page's
//! (`pages::notifications_data`), the reads and writes
//! `services::notification_store`.
//!
//! A notification's page opens over the closed list, and going back from it
//! opens the list again on the same row ([`Return`]).

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use gpui::{App, Context, ScrollHandle, SharedString, Window, px};
use hydra_core::checkout;
use serde_json::Value;

use crate::app::tr;
use crate::big_picture::app::BigPicture;
use crate::big_picture::components::modal::ModalMotion;
use crate::big_picture::nav::{self, Handler, layout as ids};
use crate::big_picture::pages::COMMENTS_PARAM;
use crate::big_picture::pages::profile_souvenir_lightbox as souvenir_lightbox;
use crate::big_picture::pages::screenshots::lightbox;
use crate::big_picture::router::Route;
use crate::images::ImageCache;
use crate::pages::notifications_data::{
    self as data, ApiRows, content, id_of, is_read, stays_until_answered, text, visible,
};
use crate::services::notification_store as store;
use crate::ui_thread;

mod view;

const LAYER_ID: &str = "navigation-layer-sidebar-notifications";
const ITEM_PREFIX: &str = "sidebar-notifications-dropdown-item:";
const MARK_ALL_ID: &str = "sidebar-notifications-mark-all";
const CLEAR_ALL_ID: &str = "sidebar-notifications-clear-all";
/// The rows that are not notifications.
const LOADING_ID: &str = "sidebar-notifications-loading";
const RETRY_ID: &str = "sidebar-notifications-retry";
const RETRY_OLDER_ID: &str = "sidebar-notifications-retry-older";
const CLOSE_ID: &str = "sidebar-notifications-close";
/// The next page loads when this few rows are left after the focused one.
const ROWS_AHEAD: usize = 6;
/// The same for the wheel, as a share of the list's height.
const HEIGHT_AHEAD: f32 = 0.5;
/// A row that moved less than this (px) is in its place.
const SETTLED: f32 = 0.5;
const STATUS_TIME: Duration = Duration::from_secs(6);
/// Frames drawn after the list closed on a page, for the page's own focus.
const LEAVE_FRAMES: u8 = 10;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Load {
    Loading,
    Ready,
    Failed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Older {
    Idle,
    Loading,
    Failed,
}

/// One row: its key (`api:<id>` or `local:<id>`) and the notification.
#[derive(Clone)]
struct Row {
    key: String,
    value: Value,
}

impl Row {
    fn local(&self) -> bool {
        self.key.starts_with("local:")
    }

    fn id(&self) -> String {
        id_of(&self.value)
    }

    fn kind(&self) -> String {
        text(&self.value, "type")
    }

    fn focus_id(&self) -> String {
        format!("{ITEM_PREFIX}{}", self.key)
    }

    fn friend_request(&self) -> bool {
        !self.local() && self.kind() == "FRIEND_REQUEST_RECEIVED"
    }

    /// Where it leads on the desktop.
    fn destination(&self) -> Option<String> {
        let me = user_id();
        data::destination(&self.value, self.local(), me.as_deref())
    }

    fn target(&self) -> Target {
        target(&self.value, self.local(), self.destination())
    }
}

/// What A on a notification does.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Target {
    Page(String),
    Gift,
    Update,
    /// No page in Big Picture: a dialog with the full text.
    Details,
    /// A type this version doesn't know.
    Nothing,
}

fn target(n: &Value, local: bool, destination: Option<String>) -> Target {
    let kind = text(n, "type");
    if local && kind == "UPDATE_AVAILABLE" {
        return Target::Update;
    }
    if !local && checkout::gift_id_of(n).is_some() {
        return Target::Gift;
    }
    if !local && content(n, false, &[]).unknown() {
        return Target::Nothing;
    }
    if kind.starts_with("LEADERBOARD_") {
        return Target::Details;
    }
    let Some(path) = destination else {
        return Target::Details;
    };
    let path = match path.strip_prefix("/big-picture") {
        Some("") => "/".to_string(),
        Some(rest) => rest.to_string(),
        None => path,
    };
    // Big Picture's settings have none of the parts a notification is about
    if matches!(Route::parse(&path), Route::NotFound | Route::Settings) {
        return Target::Details;
    }
    if kind.starts_with("SCREENSHOT_COMMENT") && path.contains('?') {
        return Target::Page(format!("{path}&{COMMENTS_PARAM}=true"));
    }
    Target::Page(path)
}

fn user_id() -> Option<String> {
    crate::app::user_details()
        .map(|u| text(&u, "id"))
        .filter(|id| !id.is_empty())
}

enum Dialog {
    Clear { requests: bool },
    Update(Row),
    Details(Row),
}

/// A page opened from the list: going back from it opens the list again.
struct Return {
    /// The page's place in the history.
    index: usize,
    row: Option<String>,
    /// The page only shows a viewer over it, and closing that goes back too.
    viewer: bool,
    viewer_seen: bool,
}

/// The dropdown's state: it is mounted with the sidebar and fetches on
/// mount and each time it opens.
pub struct NotificationsState {
    pub(in crate::big_picture) open: bool,
    api: ApiRows,
    local: Vec<Value>,
    badges: Vec<Value>,
    badges_asked: bool,
    api_unread: u32,
    /// The account the rows are of.
    user: Option<String>,
    load: Load,
    older: Older,
    /// The last request: the answers to those before it are dropped.
    request: u64,
    refreshing: bool,
    /// Fetch again once the request or the writes on their way are done.
    again: bool,
    /// Writes on their way: a list asked for meanwhile may miss them.
    writes: u32,
    /// Friend requests being answered.
    answering: HashSet<String>,
    clearing: bool,
    pub(in crate::big_picture) images: ImageCache,
    /// The leaderboard games' pictures by `shop:objectId`, None while asked.
    game_pictures: HashMap<String, Option<String>>,
    scroll: ScrollHandle,
    /// The list's row that has, or last had, the focus, and its place.
    row: Option<(String, usize)>,
    /// The layer's initial focus: fixed while the list is open, because a
    /// layer that changes is registered again, over a dialog's.
    initial_focus: Option<String>,
    /// The focus goes to that row once the list can take it.
    want_row: bool,
    /// The focused row and its place on screen before the rows changed, and
    /// whether the changed rows were drawn.
    anchor: Option<(String, f32, bool)>,
    status: Option<(SharedString, Instant)>,
    /// After a close: frames left before the bell takes the focus, then
    /// before `restoring` clears.
    restore_frames: u8,
    pub(in crate::big_picture) restoring: bool,
    leave_frames: u8,
    /// The sync count the last fetch answered (a change fetches again).
    pub(in crate::big_picture) seen_sync: Option<u32>,
    /// The notification whose menu is open and where the menu opened.
    menu: Option<(String, (f32, f32))>,
    dialog: Option<Dialog>,
    dialog_motion: ModalMotion,
    returns: Vec<Return>,
    dev_opened: bool,
}

impl NotificationsState {
    pub fn new(cx: &mut Context<BigPicture>) -> Self {
        NotificationsState {
            open: false,
            api: ApiRows::default(),
            local: Vec::new(),
            badges: Vec::new(),
            badges_asked: false,
            api_unread: 0,
            user: None,
            load: Load::Loading,
            older: Older::Idle,
            request: 0,
            refreshing: false,
            again: false,
            writes: 0,
            answering: HashSet::new(),
            clearing: false,
            images: super::super::images::cache(cx, |root| &mut root.sidebar.notifications.images),
            game_pictures: HashMap::new(),
            scroll: ScrollHandle::new(),
            row: None,
            initial_focus: None,
            want_row: false,
            anchor: None,
            status: None,
            restore_frames: 0,
            restoring: false,
            leave_frames: 0,
            seen_sync: None,
            menu: None,
            dialog: None,
            dialog_motion: ModalMotion::new(),
            returns: Vec::new(),
            dev_opened: false,
        }
    }

    pub fn unread_count(&self) -> u32 {
        self.api_unread + self.local.iter().filter(|n| !is_read(n)).count() as u32
    }

    fn rows(&self) -> Vec<Row> {
        data::merge(
            self.api.rows.iter().filter(|n| visible(n)),
            self.local.iter().filter(|n| self.api.among_loaded(n)),
        )
        .into_iter()
        .map(|(key, value)| Row { key, value })
        .collect()
    }

    fn row_of(&self, key: &str) -> Option<Row> {
        self.rows().into_iter().find(|row| row.key == key)
    }

    /// The list's focus ids, top to bottom. Never empty.
    fn stops(&self, rows: &[Row]) -> Vec<String> {
        let first = match self.load {
            Load::Loading => Some(LOADING_ID),
            Load::Failed => Some(RETRY_ID),
            Load::Ready => None,
        };
        let mut stops: Vec<String> = first.map(str::to_string).into_iter().collect();
        stops.extend(rows.iter().map(Row::focus_id));
        if self.older == Older::Failed {
            stops.push(RETRY_OLDER_ID.into());
        }
        if stops.is_empty() {
            stops.push(
                if self.api.has_more {
                    LOADING_ID
                } else {
                    CLOSE_ID
                }
                .into(),
            );
        }
        stops
    }

    fn can_mark_all(&self) -> bool {
        self.load == Load::Ready && self.unread_count() > 0
    }

    fn can_clear(&self) -> bool {
        self.load == Load::Ready
            && !self.clearing
            && (self.api.has_more
                || !self.local.is_empty()
                || self.api.rows.iter().any(|n| !stays_until_answered(n)))
    }

    fn unread_minus_one(&mut self) {
        self.api_unread = self.api_unread.saturating_sub(1);
    }

    fn next_request(&mut self) -> u64 {
        self.request += 1;
        self.request
    }

    /// Another account, or none.
    fn forget_account(&mut self) {
        self.next_request();
        self.api = ApiRows::default();
        self.api_unread = 0;
        self.load = Load::Loading;
        self.older = Older::Idle;
        self.refreshing = false;
        self.again = false;
        self.returns.clear();
    }

    /// The rows are about to change: the focused one keeps its place.
    fn hold_place(&mut self) {
        if !self.open || self.anchor.is_some() {
            return;
        }
        self.anchor = self.row.as_ref().and_then(|(id, _)| {
            let top = f32::from(nav::item_bounds(id)?.top());
            id.starts_with(ITEM_PREFIX)
                .then(|| (id.clone(), top, false))
        });
    }
}

/// The row that takes the focus: `row` itself, or what is in its place now.
fn landing(row: Option<&(String, usize)>, stops: &[String]) -> (String, usize) {
    let at = row.map_or(0, |(id, at)| {
        stops
            .iter()
            .position(|stop| stop == id)
            .unwrap_or((*at).min(stops.len() - 1))
    });
    (stops[at].clone(), at)
}

impl BigPicture {
    fn notifications(&mut self) -> &mut NotificationsState {
        &mut self.sidebar.notifications
    }

    pub fn notifications_reload_local(&mut self, cx: &mut Context<Self>) {
        let state = self.notifications();
        // the cleared ones are still stored until the server answers
        if state.clearing {
            return;
        }
        let local = store::local();
        if local != state.local {
            state.hold_place();
            state.local = local;
            cx.notify();
        }
    }

    /// Fetches again: as many of the account's as are loaded, and the count.
    pub fn notifications_refresh(&mut self, cx: &mut Context<Self>) {
        self.notifications_reload_local(cx);
        let state = self.notifications();
        let user = user_id();
        if user != state.user {
            if state.user.is_some() {
                state.forget_account();
            }
            state.user = user;
        }
        cx.notify();
        if !store::signed_in() {
            state.forget_account();
            state.load = Load::Ready;
            return;
        }
        if state.refreshing || state.writes > 0 {
            state.again = true;
            return;
        }
        state.refreshing = true;
        state.again = false;
        if state.older == Older::Loading {
            state.older = Older::Idle;
        }
        let request = state.next_request();
        state.api.next_skip(false);
        let take = state.api.rows.len().max(store::PAGE_SIZE);
        let this = cx.entity().downgrade();
        ui_thread::spawn(
            "bp-notifications",
            move || (store::fetch("all", take, 0), store::fetch_unread_count()),
            move |(page, count), cx| {
                let _ = this.update(cx, |root, cx| {
                    let state = root.notifications();
                    if state.request != request {
                        return;
                    }
                    state.refreshing = false;
                    cx.notify();
                    if state.writes > 0 {
                        state.again = true;
                        return;
                    }
                    match page {
                        Ok(page) => {
                            state.hold_place();
                            if !state.api.replace(page) {
                                root.notifications_refresh(cx);
                                return;
                            }
                            state.load = Load::Ready;
                            state.older = Older::Idle;
                            state.api_unread = count.unwrap_or(state.api_unread);
                        }
                        Err(_) if state.load != Load::Ready => state.load = Load::Failed,
                        Err(_) => {}
                    }
                    if state.again {
                        root.notifications_refresh(cx);
                    }
                });
            },
        );
    }

    fn notifications_load_older(&mut self, cx: &mut Context<Self>) {
        let state = self.notifications();
        // the refresh puts Retry away, and its answer must not be dropped
        if state.refreshing {
            return;
        }
        let request = state.next_request();
        state.older = Older::Loading;
        let skip = state.api.next_skip(false);
        let this = cx.entity().downgrade();
        ui_thread::spawn(
            "bp-notifications-older",
            move || store::fetch("all", store::PAGE_SIZE, skip),
            move |page, cx| {
                let _ = this.update(cx, |root, cx| {
                    let state = root.notifications();
                    if state.request != request {
                        return;
                    }
                    // a page that missed a change is asked for again
                    state.older = match page {
                        Ok(page) => {
                            state.api.append(page);
                            Older::Idle
                        }
                        Err(_) => Older::Failed,
                    };
                    cx.notify();
                });
            },
        );
        cx.notify();
    }

    fn notifications_fetch_badges(&mut self, cx: &mut Context<Self>) {
        let state = self.notifications();
        let needed = state
            .api
            .rows
            .iter()
            .any(|n| text(n, "type") == "BADGE_RECEIVED");
        if state.badges_asked || !needed {
            return;
        }
        state.badges_asked = true;
        let language = crate::app::i18n().language().to_string();
        let this = cx.entity().downgrade();
        ui_thread::spawn(
            "bp-notification-badges",
            move || store::fetch_badges(&language),
            move |badges, cx| {
                let _ = this.update(cx, |root, cx| {
                    root.notifications().badges = badges;
                    cx.notify();
                });
            },
        );
    }

    /// Sends a write on a worker, then runs `done` with whether it succeeded.
    fn notifications_write(
        &mut self,
        write: impl FnOnce() -> Result<(), store::Failed> + Send + 'static,
        done: impl FnOnce(&mut BigPicture, bool, &mut Context<BigPicture>) + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        self.notifications().writes += 1;
        let this = cx.entity().downgrade();
        ui_thread::spawn(
            "bp-notification-write",
            move || write().is_ok(),
            move |ok, cx| {
                let _ = this.update(cx, |root, cx| {
                    let state = root.notifications();
                    state.writes = state.writes.saturating_sub(1);
                    done(root, ok, cx);
                    let state = root.notifications();
                    if state.again && state.writes == 0 {
                        root.notifications_refresh(cx);
                    }
                    cx.notify();
                });
            },
        );
        cx.notify();
    }

    /// Closes the dropdown: the bell takes the focus on the next frame, and
    /// the sidebar stops being held open one frame later.
    fn notifications_close(&mut self, cx: &mut Context<Self>) {
        let state = self.notifications();
        state.restoring = true;
        state.open = false;
        state.restore_frames = 3;
        cx.notify();
    }

    pub(in crate::big_picture) fn notifications_set_open(
        &mut self,
        open: bool,
        cx: &mut Context<Self>,
    ) {
        let state = self.notifications();
        if state.open == open {
            return;
        }
        state.open = open;
        if open {
            state.row = None;
            state.status = None;
            state.anchor = None;
            state.scroll.set_offset(gpui::point(px(0.), px(0.)));
            self.notifications_refresh(cx);
        }
        cx.notify();
    }

    /// A question over the open list closed: its row takes the focus again.
    pub(super) fn notifications_refocus_row(&mut self) {
        self.notifications().want_row = true;
    }

    /// A page opened while the list is open: the list closes, and going back
    /// from the page opens it again.
    pub(in crate::big_picture) fn notifications_page_opened(&mut self) -> bool {
        let index = self.router.index();
        let search = self.search();
        let viewer = ["screenshot", "souvenir"]
            .iter()
            .any(|name| crate::big_picture::router::search_param(search, name).is_some());
        let state = self.notifications();
        state.returns.retain(|r| r.index < index);
        if !state.open {
            return false;
        }
        state.open = false;
        state.leave_frames = LEAVE_FRAMES;
        let row = state.row.as_ref().map(|(id, _)| id.clone());
        state.returns.push(Return {
            index,
            row,
            viewer,
            viewer_seen: false,
        });
        true
    }

    /// Went back from the page at `from`. True when the list opened again.
    pub(in crate::big_picture) fn notifications_went_back(
        &mut self,
        from: usize,
        cx: &mut Context<Self>,
    ) -> bool {
        let index = self.router.index();
        let state = self.notifications();
        let left = state.returns.iter().position(|r| r.index > index);
        let Some(left) = left.map(|at| state.returns.split_off(at)) else {
            return false;
        };
        if index + 1 != from {
            return false;
        }
        let Some(back) = left.into_iter().find(|r| r.index == from) else {
            return false;
        };
        state.open = true;
        state.leave_frames = 0;
        state.status = None;
        state.anchor = None;
        // its old place, in case the row is gone
        let at = state.row.as_ref().map_or(0, |(_, at)| *at);
        state.row = back.row.map(|row| (row, at));
        state.want_row = true;
        self.notifications_refresh(cx);
        true
    }

    /// Closing a viewer that a notification opened goes back to the list.
    fn notifications_follow_viewer(&mut self, cx: &mut Context<Self>) {
        let index = self.router.index();
        let Some(back) = self
            .notifications()
            .returns
            .last_mut()
            .filter(|r| r.viewer && r.index == index)
        else {
            return;
        };
        if lightbox::is_showing() || souvenir_lightbox::is_open() {
            back.viewer_seen = true;
        } else if back.viewer_seen {
            back.viewer = false;
            let this = cx.entity().downgrade();
            cx.defer(move |cx| {
                let _ = this.update(cx, |root, cx| root.go(-1, cx));
            });
        }
    }

    /// Before the frame is built: the focus after a close, in the open list
    /// and on a page the list opened.
    pub(in crate::big_picture) fn notifications_effects(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.notifications_follow_viewer(cx);
        let state = self.notifications();
        if state.leave_frames > 0 {
            state.leave_frames -= 1;
            window.request_animation_frame();
        }
        match state.restore_frames {
            3 => {
                // this frame's commit unmounts the dropdown's layer first
                state.restore_frames = 2;
                window.request_animation_frame();
            }
            2 => {
                state.restore_frames = 1;
                nav::set_focus(ids::BIG_PICTURE_SIDEBAR_NOTIFICATIONS_ID, window);
                window.request_animation_frame();
            }
            1 => {
                state.restore_frames = 0;
                state.restoring = false;
                window.request_animation_frame();
            }
            _ => {}
        }
        if self.notifications().open {
            self.notifications_focus(window);
            self.notifications_page_ahead(cx);
            self.notifications_fetch_badges(cx);
        }
    }

    fn notifications_focus(&mut self, window: &mut Window) {
        let state = self.notifications();
        let stops = state.stops(&state.rows());
        let current = nav::current_focus_id();
        let on_header = match current.as_deref() {
            Some(MARK_ALL_ID) => state.can_mark_all(),
            Some(CLEAR_ALL_ID) => state.can_clear(),
            _ => false,
        };
        if !state.want_row {
            if let Some(at) = current.and_then(|id| stops.iter().position(|stop| *stop == id)) {
                state.row = Some((stops[at].clone(), at));
            } else if !on_header
                && (nav::active_layer_id().as_deref() == Some(LAYER_ID)
                    || state
                        .row
                        .as_ref()
                        .is_some_and(|(id, _)| !stops.contains(id)))
            {
                state.want_row = true;
            }
        }
        if nav::pointer_events() {
            // the mouse has no focus to place, and a focus would scroll back
            state.want_row = false;
        }
        let row = landing(state.row.as_ref(), &stops);
        if state.want_row {
            if nav::set_focus(&row.0, window).is_some() {
                state.want_row = false;
            }
            window.request_animation_frame();
        }
        state.row = Some(row);
        // rows that arrived above the focused one moved it: scroll as far
        if let Some((_, _, drawn @ false)) = &mut state.anchor {
            *drawn = true;
            window.request_animation_frame();
        } else if let Some((id, top, _)) = state.anchor.take()
            && let Some(bounds) = nav::item_bounds(&id)
        {
            let moved = f32::from(bounds.top()) - top;
            if moved.abs() > SETTLED {
                let offset = state.scroll.offset();
                let lowest = -f32::from(state.scroll.max_offset().y);
                let y = (f32::from(offset.y) - moved).clamp(lowest.min(0.), 0.);
                state.scroll.set_offset(gpui::point(offset.x, px(y)));
            }
        }
    }

    /// Loads the next page before the focus or the wheel reaches the end.
    fn notifications_page_ahead(&mut self, cx: &mut Context<Self>) {
        let state = self.notifications();
        if state.load != Load::Ready
            || !state.api.has_more
            || state.older != Older::Idle
            || state.refreshing
            || state.writes > 0
        {
            return;
        }
        let left = state.stops(&state.rows()).len()
            - state
                .row
                .as_ref()
                .map_or(0, |(_, at)| *at)
                .saturating_add(1);
        let height = f32::from(state.scroll.bounds().size.height);
        let below = f32::from(state.scroll.max_offset().y + state.scroll.offset().y);
        let scrolled = f32::from(state.scroll.offset().y) < 0.;
        if left <= ROWS_AHEAD || (scrolled && below < height * HEIGHT_AHEAD) {
            self.notifications_load_older(cx);
        }
    }

    fn notifications_status(&mut self, text: SharedString, cx: &mut Context<Self>) {
        let at = Instant::now();
        self.notifications().status = Some((text, at));
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(STATUS_TIME).await;
            let _ = this.update(cx, |root, cx| {
                let status = &mut root.notifications().status;
                if status.as_ref().is_some_and(|(_, shown)| *shown == at) {
                    *status = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn notifications_open_item(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(row) = self.notifications().row_of(key) else {
            return;
        };
        self.notifications_mark_read(&row, cx);
        match row.target() {
            Target::Page(path) => self.navigate(&path, false, cx),
            Target::Gift => {
                cx.defer(move |cx| crate::cloud_gift::open_from_notification(&row.value, cx))
            }
            Target::Update => self.notifications_show(Dialog::Update(row), cx),
            Target::Details => self.notifications_show(Dialog::Details(row), cx),
            Target::Nothing => {}
        }
    }

    fn notifications_mark_read(&mut self, row: &Row, cx: &mut Context<Self>) {
        if is_read(&row.value) {
            return;
        }
        let id = row.id();
        if row.local() {
            store::read_local(&id);
            self.notifications_reload_local(cx);
            return;
        }
        let state = self.notifications();
        if state.api.mark_read(&id) {
            state.unread_minus_one();
        }
        self.notifications_write(move || store::read(&id), |_, _, _| {}, cx);
    }

    fn notifications_dismiss(&mut self, row: &Row, cx: &mut Context<Self>) {
        let id = row.id();
        if row.local() {
            store::dismiss_local(&id);
            self.notifications_reload_local(cx);
            return;
        }
        let state = self.notifications();
        let Some((at, removed)) = state.api.remove(&id) else {
            return;
        };
        let unread = !is_read(&removed);
        if unread {
            state.unread_minus_one();
        }
        self.notifications_write(
            move || store::dismiss(&id),
            move |root, ok, cx| {
                if ok {
                    return;
                }
                let state = root.notifications();
                state.hold_place();
                state.api.put_back(at, removed);
                state.api_unread += u32::from(unread);
                root.notifications_status(tr("notifications_page.failed_to_dismiss"), cx);
            },
            cx,
        );
    }

    fn notifications_answer_friend_request(
        &mut self,
        row: &Row,
        state: &'static str,
        cx: &mut Context<Self>,
    ) {
        let (id, sender) = (row.id(), data::var(&row.value, "senderId"));
        if sender.is_empty() || !self.notifications().answering.insert(id.clone()) {
            return;
        }
        self.notifications_write(
            move || store::answer_friend_request(&sender, state),
            move |root, ok, cx| {
                let notifications = root.notifications();
                notifications.answering.remove(&id);
                if !ok {
                    root.notifications_status(tr("notifications_page.friend_request_failed"), cx);
                    return;
                }
                // the server deletes it with the answer
                if notifications
                    .api
                    .remove(&id)
                    .is_some_and(|(_, n)| !is_read(&n))
                {
                    notifications.unread_minus_one();
                }
                if !store::sampled() {
                    cx.defer(move |cx| crate::services::realtime::on_friend_action(state, cx));
                }
                root.notifications_status(
                    tr(if state == "ACCEPTED" {
                        "notifications_page.friend_request_accepted"
                    } else {
                        "notifications_page.friend_request_refused"
                    }),
                    cx,
                );
            },
            cx,
        );
    }

    fn notifications_mark_all_read(&mut self, cx: &mut Context<Self>) {
        let state = self.notifications();
        state.want_row = true;
        for n in &mut state.local {
            data::set_read(n);
        }
        if !store::signed_in() {
            store::read_all_local();
            self.notifications_status(tr("notifications_page.marked_all_as_read"), cx);
            return;
        }
        let unread: HashSet<String> = state
            .api
            .rows
            .iter()
            .filter(|n| !is_read(n))
            .map(id_of)
            .collect();
        let count = std::mem::take(&mut state.api_unread);
        state.api.mark_all_read();
        self.notifications_write(
            store::read_all,
            move |root, ok, cx| {
                if ok {
                    store::read_all_local();
                    root.notifications_reload_local(cx);
                    root.notifications_status(tr("notifications_page.marked_all_as_read"), cx);
                    return;
                }
                root.notifications_reload_local(cx);
                let state = root.notifications();
                state.api_unread += count;
                state.api.mark_unread(&unread);
                root.notifications_status(tr("notifications_page.failed_to_mark_as_read"), cx);
            },
            cx,
        );
    }

    fn notifications_clear_all(&mut self, cx: &mut Context<Self>) {
        let state = self.notifications();
        if !state.can_clear() {
            return;
        }
        state.clearing = true;
        state.row = None;
        state.want_row = true;
        state.scroll.set_offset(gpui::point(px(0.), px(0.)));
        if state.older != Older::Idle {
            // its answer would bring cleared rows back
            state.next_request();
            state.older = Older::Idle;
        }
        let local = std::mem::take(&mut state.local);
        let (rows, has_more) = (state.api.rows.clone(), state.api.has_more);
        let count = state.api_unread;
        state.api.clear();
        state.api_unread = state.api.rows.iter().filter(|n| !is_read(n)).count() as u32;
        self.notifications_write(
            || {
                if store::signed_in() {
                    store::clear()
                } else {
                    Ok(())
                }
            },
            move |root, ok, cx| {
                if ok {
                    for n in &local {
                        store::dismiss_local(&id_of(n));
                    }
                }
                let state = root.notifications();
                state.clearing = false;
                if !ok {
                    state.hold_place();
                    state.api.rows = rows;
                    state.api.has_more = has_more;
                    state.api_unread = count;
                }
                root.notifications_reload_local(cx);
                root.notifications_status(
                    tr(if ok {
                        "notifications_page.cleared_all"
                    } else {
                        "notifications_page.failed_to_clear"
                    }),
                    cx,
                );
            },
            cx,
        );
    }

    fn notifications_show(&mut self, dialog: Dialog, cx: &mut Context<Self>) {
        let state = self.notifications();
        state.dialog = Some(dialog);
        state.dialog_motion.set_visible(true, Instant::now());
        cx.notify();
    }

    fn notifications_close_dialog(&mut self, cx: &mut Context<Self>) {
        self.notifications()
            .dialog_motion
            .set_visible(false, Instant::now());
        cx.notify();
    }

    fn notifications_open_menu(&mut self, key: String, at: (f32, f32), cx: &mut Context<Self>) {
        self.notifications().menu = Some((key, at));
        crate::big_picture::components::context_menu::opened();
        cx.notify();
    }

    /// `HYDRA_BP_DEV_OPEN=notifications-<name>`: the list opens by itself.
    pub(in crate::big_picture) fn notifications_dev_open(&mut self, cx: &mut Context<Self>) {
        let state = self.notifications();
        if store::sampled() && !std::mem::replace(&mut state.dev_opened, true) {
            self.notifications_set_open(true, cx);
        }
    }

    /// What the test script's dump says about the list.
    pub(in crate::big_picture) fn notifications_dump(&self) -> Value {
        let state = &self.sidebar.notifications;
        serde_json::json!({
            "open": state.open,
            "rows": state.rows().iter().map(|row| {
                let content = content(&row.value, row.local(), &state.badges);
                serde_json::json!([row.key, content.title, is_read(&row.value)])
            }).collect::<Vec<_>>(),
            "row": state.row.as_ref().map(|(id, _)| id),
            "rowTop": state.row.as_ref().and_then(|(id, _)| nav::item_bounds(id)).map(|b| f32::from(b.top())),
            "status": state.status.as_ref().map(|(text, _)| text.to_string()),
            "unread": state.unread_count(),
            "returns": state.returns.len(),
        })
    }
}

/// Runs a method of the root on a press.
fn press(
    cx: &mut Context<BigPicture>,
    f: impl Fn(&mut BigPicture, &mut Window, &mut Context<BigPicture>) + 'static,
) -> Handler {
    let this = cx.entity().downgrade();
    Handler::new(move |window, cx| {
        let _ = this.update(cx, |root, cx| f(root, window, cx));
    })
}

/// Leaves Big Picture for the desktop window, on `path`.
fn open_on_desktop(path: String, cx: &mut App) {
    cx.defer(move |cx| {
        crate::big_picture::close(cx);
        crate::shell::focus_main_and_navigate(path, cx);
    });
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn stops(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn the_focus_stays_on_its_row_when_others_arrive() {
        let row = ("b".to_string(), 1);
        let landed = landing(Some(&row), &stops(&["new", "a", "b"]));
        assert_eq!(landed, ("b".to_string(), 2));
    }

    #[test]
    fn after_a_dismissal_the_focus_takes_the_next_row_then_the_one_before() {
        let middle = ("b".to_string(), 1);
        assert_eq!(landing(Some(&middle), &stops(&["a", "c"])).0, "c");
        let last = ("c".to_string(), 2);
        assert_eq!(landing(Some(&last), &stops(&["a", "b"])).0, "b");
        let only = ("a".to_string(), 0);
        assert_eq!(landing(Some(&only), &stops(&[CLOSE_ID])).0, CLOSE_ID);
        assert_eq!(landing(None, &stops(&["a", "b"])).0, "a");
    }

    #[test]
    fn a_page_big_picture_has_opens_and_the_rest_is_a_dialog() {
        let to = |kind: &str, local: bool, destination: Option<&str>| {
            target(
                &json!({ "type": kind }),
                local,
                destination.map(str::to_string),
            )
        };
        assert_eq!(
            to("SCAN_GAMES_COMPLETE", true, Some("/big-picture/library")),
            Target::Page("/library".into())
        );
        assert_eq!(
            to("DOWNLOAD_COMPLETE", true, Some("/game/steam/1")),
            Target::Page("/game/steam/1".into())
        );
        assert_eq!(to("UPDATE_AVAILABLE", true, None), Target::Update);
        assert_eq!(to("DOWNLOAD_COMPLETE", true, None), Target::Details);
        assert_eq!(
            to("DOWNLOAD_COMPLETE", true, Some("/leaderboards/playtime")),
            Target::Details
        );
    }
}
