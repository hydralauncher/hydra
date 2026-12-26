//! The screenshot viewer: one viewer over the whole window for every
//! screenshot list, uploaded or local.
//!
//! The stage: rgba(0,0,0,.9) over a 6px blur,
//! fading in over 0.2s; the picture eases in from 0.96 (0.32s) and the
//! layers crossfade 0.28s between screenshots; the close button, the
//! previous / next buttons (hidden ones fade and shrink to 0.6) and the
//! side panel (min(400px, 38vw), a bottom sheet under 900px). F, a double
//! click or the corner button go fullscreen (#000, no panel, the chrome
//! hiding when idle). Escape closes, the arrows step through the list and
//! past its end the next page loads.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, FontWeight, Global,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, ObjectFit, ParentElement, Render,
    StatefulInteractiveElement, Styled, Subscription, Window, WindowControlArea, div, img,
    linear_color_stop, linear_gradient, prelude::*, px, svg,
};
use hydra_core::screenshots::LocalScreenshot;
use hydra_core::screenshots::feed::{Edit, Screenshot};

use super::feed::Feed;
use super::hub::{self, hub};
use super::{panel, t, viewer_id};
use crate::assets::icon;
use crate::components::tooltip::{self, Place};
use crate::components::{ButtonTheme, button};
use crate::game::lightbox::{circle_button, corner_button};
use crate::theme::{self, Tween, black, ease, hex, white};

/// $lightbox-titlebar-height
const TITLE_BAR: f32 = 35.0;
const TOP_BAR: f32 = 64.0;
const SIDE_GUTTER: f32 = 88.0;
/// --layer-fade-duration
const LAYER_FADE_MS: f32 = 280.0;
/// FULLSCREEN_IDLE_TIMEOUT_MS
const FULLSCREEN_IDLE: Duration = Duration::from_millis(500);
/// $lightbox-narrow-breakpoint
const NARROW: f32 = 900.0;

fn ease_out_quint(t: f32) -> f32 {
    theme::cubic_bezier(0.22, 1.0, 0.36, 1.0, t)
}

fn leaving(t: f32) -> f32 {
    theme::cubic_bezier(0.55, 0.0, 1.0, 0.45, t)
}

/// One screenshot the viewer shows.
#[derive(Clone)]
pub enum Entry {
    Local(LocalScreenshot),
    Uploaded(Screenshot),
}

impl Entry {
    /// The entry's key: `local:` or `uploaded:` and its id.
    pub fn key(&self) -> String {
        match self {
            Entry::Local(s) => format!("local:{}", s.client_id),
            Entry::Uploaded(s) => format!("uploaded:{}", s.id),
        }
    }

    pub fn time(&self) -> i64 {
        match self {
            Entry::Local(s) => s.captured_at,
            Entry::Uploaded(s) => s.captured_at,
        }
    }
}

type Items = Rc<dyn Fn(&App) -> Vec<Entry>>;

/// The list the viewer steps through (the entries) and the collection
/// behind it (its pages, the screenshots it fetched).
#[derive(Clone)]
pub struct NavList {
    pub feed: Entity<Feed>,
    items: Items,
    /// the game the local entries belong to
    local_game: Option<(String, String)>,
}

impl NavList {
    /// A feed's items, optionally filtered (hide spoilers).
    pub fn feed(feed: Entity<Feed>, filter: Option<Rc<dyn Fn(&Screenshot) -> bool>>) -> Self {
        let source = feed.clone();
        NavList {
            feed,
            items: Rc::new(move |cx| {
                source
                    .read(cx)
                    .items
                    .iter()
                    .filter(|s| filter.as_ref().is_none_or(|f| f(s)))
                    .cloned()
                    .map(Entry::Uploaded)
                    .collect()
            }),
            local_game: None,
        }
    }

    /// Entries that may be local (my screenshots of a game).
    pub fn entries(feed: Entity<Feed>, items: Items, local_game: (String, String)) -> Self {
        NavList {
            feed,
            items,
            local_game: Some(local_game),
        }
    }
}

#[derive(Clone, PartialEq)]
enum Current {
    Uploaded { id: String, owner: String },
    Local { client_id: String },
}

struct Layer {
    key: String,
    /// when its picture was ready (None: not yet); the first one is ready
    ready: Option<Instant>,
    initial: bool,
}

struct Session {
    nav: NavList,
    current: Current,
    /// the screenshot as last drawn
    last: Option<Entry>,
    layers: Vec<Layer>,
    /// stepping past the end waits for the next page
    past_end_from: Option<String>,
}

pub struct Viewer {
    session: Option<Session>,
    focus: FocusHandle,
    /// gallery-lightbox-fade-in (0.2s ease-out)
    fade: Tween,
    /// gallery-lightbox-media-in (0.32s)
    media_in: Tween,
    /// the panel's own fade-in (0.2s)
    panel_in: Tween,
    fullscreen: bool,
    os_fullscreen: bool,
    os_fullscreen_ours: bool,
    idle: bool,
    idle_at: Option<Instant>,
    alarm: crate::pace::Alarm,
    chrome: Tween,
    over_chrome: bool,
    /// close, previous, next: opacity (0.3s) and the 0.6 scale (0.2s)
    buttons: [(Tween, Tween); 3],
    detached: HashMap<String, Screenshot>,
    failures: HashMap<String, &'static str>,
    fetching: HashSet<String>,
    fetched: HashSet<String>,
    pub(super) actions: panel::Actions,
    /// the panel's comments (keyed by the screenshot)
    pub(super) comments: Option<super::comments::State>,
    /// the owner's description field (keyed by the screenshot and whether
    /// it has a description)
    /// the local screenshots' review drafts and fields
    pub(super) review: super::review::State,
    pub(super) description_edit:
        Option<(String, Entity<crate::components::inline_edit::InlineEdit>)>,
    opened: Instant,
    /// take the keys on the next frame (once: dialogs over it keep theirs)
    want_focus: bool,
    _subscriptions: Vec<Subscription>,
}

struct ViewerGlobal(Entity<Viewer>);

impl Global for ViewerGlobal {}

pub fn install(cx: &mut App) {
    let entity = cx.new(|cx| {
        let hub_sub = cx.observe(&hub(cx), |_, _, cx| cx.notify());
        Viewer {
            session: None,
            focus: cx.focus_handle(),
            fade: Tween::new(0.0, 200.0, theme::ease_out),
            media_in: Tween::new(0.0, 320.0, ease_out_quint),
            panel_in: Tween::new(0.0, 200.0, theme::ease_out),
            fullscreen: false,
            os_fullscreen: false,
            os_fullscreen_ours: false,
            idle: false,
            idle_at: None,
            alarm: Default::default(),
            chrome: Tween::new(1.0, 300.0, ease),
            over_chrome: false,
            buttons: std::array::from_fn(|_| {
                (
                    Tween::new(1.0, 300.0, ease),
                    Tween::new(1.0, 200.0, ease_out_quint),
                )
            }),
            detached: HashMap::new(),
            failures: HashMap::new(),
            fetching: HashSet::new(),
            fetched: HashSet::new(),
            actions: panel::Actions::default(),
            comments: None,
            description_edit: None,
            review: Default::default(),
            opened: Instant::now(),
            want_focus: false,
            _subscriptions: vec![hub_sub],
        }
    });
    cx.set_global(ViewerGlobal(entity));
}

pub fn entity(cx: &App) -> Option<Entity<Viewer>> {
    cx.try_global::<ViewerGlobal>().map(|g| g.0.clone())
}

/// Open the viewer on `entry` of `nav`.
pub fn open_viewer(nav: NavList, entry: Entry, _window: &mut Window, cx: &mut App) {
    let Some(viewer) = entity(cx) else { return };
    viewer.update(cx, |v, cx| v.open(nav, entry, cx));
}

/// Open a screenshot by id (the profile's ?screenshot=): fetched when it
/// isn't listed.
pub fn open_by_id(nav: NavList, owner: String, id: String, cx: &mut App) {
    let Some(viewer) = entity(cx) else { return };
    viewer.update(cx, |v, cx| {
        v.fetched.remove(&id);
        v.failures.remove(&id);
        v.detached.remove(&id);
        v.start(nav, Current::Uploaded { id, owner }, None, cx);
    });
}

/// A write reaches the screenshot the viewer fetched on its own.
pub fn patch_detached(id: &str, edit: &Edit, cx: &mut App) {
    let Some(viewer) = entity(cx) else { return };
    viewer.update(cx, |v, cx| {
        if let Some(s) = v.detached.get_mut(id) {
            edit.apply(s);
            cx.notify();
        }
        if let Some(Session {
            last: Some(Entry::Uploaded(s)),
            ..
        }) = v.session.as_mut()
            && s.id == id
        {
            edit.apply(s);
        }
    });
}

/// The screenshot can't be shown: "private" | "unavailable".
pub fn mark_failure(id: &str, failure: &'static str, cx: &mut App) {
    let Some(viewer) = entity(cx) else { return };
    viewer.update(cx, |v, cx| {
        v.failures.insert(id.to_string(), failure);
        cx.notify();
    });
}

/// Close the viewer (a link in the panel navigates away, a deletion).
pub fn close_viewer(cx: &mut App) {
    if let Some(viewer) = entity(cx) {
        viewer.update(cx, |v, cx| v.close(cx));
    }
}

impl Viewer {
    pub fn is_open(&self) -> bool {
        self.session.is_some()
    }

    /// When the viewer opened (the skeletons' shimmer).
    pub(super) fn opened_at(&self) -> Instant {
        self.opened
    }

    fn open(&mut self, nav: NavList, entry: Entry, cx: &mut Context<Self>) {
        // moving on saves the drafts
        super::review::flush(self, cx);
        let current = match &entry {
            Entry::Uploaded(s) => {
                self.failures.remove(&s.id);
                Current::Uploaded {
                    id: s.id.clone(),
                    owner: s.owner.id.clone(),
                }
            }
            Entry::Local(s) => Current::Local {
                client_id: s.client_id.clone(),
            },
        };
        self.start(nav, current, Some(entry), cx);
    }

    fn start(
        &mut self,
        nav: NavList,
        current: Current,
        entry: Option<Entry>,
        cx: &mut Context<Self>,
    ) {
        let now = Instant::now();
        let key = current_key(&current);
        match self.session.as_mut() {
            Some(session) => {
                // stepping: the new screenshot takes a new layer
                session.nav = nav;
                if session.current != current {
                    session.current = current;
                    session.last = entry;
                    if session.layers.last().is_none_or(|l| l.key != key) {
                        session.layers.push(Layer {
                            key,
                            ready: None,
                            initial: false,
                        });
                    }
                }
            }
            None => {
                self.fade = Tween::new(0.0, 200.0, theme::ease_out);
                self.fade.set(1.0, now);
                self.media_in = Tween::new(0.0, 320.0, ease_out_quint);
                self.media_in.set(1.0, now);
                self.panel_in = Tween::new(0.0, 200.0, theme::ease_out);
                self.panel_in.set(1.0, now);
                self.fullscreen = false;
                self.idle = false;
                self.idle_at = None;
                self.chrome.jump(1.0);
                self.actions = panel::Actions::default();
                self.comments = None;
                // the review drafts live as long as the lightbox
                super::review::flush(self, cx);
                self.review = Default::default();
                self.opened = now;
                self.want_focus = true;
                for (a, s) in self.buttons.iter_mut() {
                    a.jump(1.0);
                    s.jump(1.0);
                }
                let sub = cx.observe(&nav.feed, |_, _, cx| cx.notify());
                self._subscriptions.truncate(1);
                self._subscriptions.push(sub);
                self.session = Some(Session {
                    nav,
                    current,
                    last: entry,
                    layers: vec![Layer {
                        key,
                        ready: Some(now),
                        initial: true,
                    }],
                    past_end_from: None,
                });
            }
        }
        cx.notify();
    }

    pub(super) fn close(&mut self, cx: &mut Context<Self>) {
        super::review::flush(self, cx);
        self.session = None;
        self.comments = None;
        self.description_edit = None;
        self.fullscreen = false;
        self._subscriptions.truncate(1);
        cx.notify();
    }

    fn wake(&mut self, now: Instant) {
        self.idle = false;
        self.idle_at = (self.fullscreen && !self.over_chrome).then(|| now + FULLSCREEN_IDLE);
    }

    fn toggle_fullscreen(&mut self, now: Instant) {
        self.fullscreen = !self.fullscreen;
        if self.fullscreen {
            // an image hides the chrome at once
            self.idle = true;
            self.idle_at = None;
        } else {
            self.wake(now);
        }
    }

    /// navigate(index): open the entry there; past the end, the next page.
    fn navigate(&mut self, step: i32, to_end: Option<bool>, cx: &mut Context<Self>) {
        let Some(session) = self.session.as_mut() else {
            return;
        };
        let items = (session.nav.items)(cx);
        let key = current_key(&session.current);
        let Some(index) = items.iter().position(|e| e.key() == key) else {
            return;
        };
        let target = match to_end {
            Some(true) => items.len().saturating_sub(1),
            Some(false) => 0,
            None => (index as i64 + step as i64).max(0) as usize,
        };
        if target >= items.len() {
            let feed = session.nav.feed.read(cx);
            if step > 0 && feed.has_more() && !feed.load_more_failed {
                session.past_end_from = Some(key);
                session.nav.feed.update(cx, |f, cx| f.load_more(cx));
            }
            return;
        }
        if target == index {
            return;
        }
        let nav = session.nav.clone();
        let entry = items[target].clone();
        self.open(nav, entry, cx);
    }

    fn on_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        if k.modifiers.control || k.modifiers.alt || k.modifiers.platform {
            return;
        }
        // typing in the composer: only Escape is the viewer's
        if self
            .comments
            .as_ref()
            .is_some_and(|c| c.editor_focused(window, cx))
            && k.key != "escape"
        {
            return;
        }
        // typing in the description field (it keeps its own Escape)
        if self
            .description_edit
            .as_ref()
            .is_some_and(|(_, e)| e.read(cx).input_focused(window, cx))
            || self.review.input_focused(window, cx)
        {
            return;
        }
        let now = Instant::now();
        match k.key.as_str() {
            "escape" => {
                if self.fullscreen {
                    self.toggle_fullscreen(now);
                } else {
                    self.close(cx);
                }
            }
            "f" => self.toggle_fullscreen(now),
            "left" | "pageup" => self.navigate(-1, None, cx),
            "right" | "pagedown" => self.navigate(1, None, cx),
            "home" => self.navigate(0, Some(false), cx),
            "end" => self.navigate(0, Some(true), cx),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// The fetch of a screenshot the list doesn't have.
    fn fetch(&mut self, owner: &str, id: &str, cx: &mut Context<Self>) {
        if self.fetched.contains(id) || self.fetching.contains(id) || self.failures.contains_key(id)
        {
            return;
        }
        self.fetched.insert(id.to_string());
        self.fetching.insert(id.to_string());
        let weak = cx.entity().downgrade();
        let key = id.to_string();
        hub::fetch_screenshot(owner.to_string(), id.to_string(), move |result, cx| {
            let _ = weak.update(cx, |v, cx| {
                v.fetching.remove(&key);
                match result {
                    Ok(Some(s)) => {
                        v.detached.insert(key, s);
                    }
                    Ok(None) => {
                        v.failures.insert(key, "unavailable");
                    }
                    Err(error) => {
                        log::error!(target: "renderer", "Failed to load screenshot: {error}");
                        let failure = hydra_core::screenshots::feed::failure_for(
                            hydra_core::screenshots::feed::api_error_code(&error),
                        )
                        .unwrap_or("unavailable");
                        v.failures.insert(key, failure);
                    }
                }
                cx.notify();
            });
        });
    }
}

fn current_key(current: &Current) -> String {
    match current {
        Current::Uploaded { id, .. } => format!("uploaded:{id}"),
        Current::Local { client_id } => format!("local:{client_id}"),
    }
}

/// What the viewer shows now.
enum Shown {
    Ready(Entry),
    Loading,
    Failure(&'static str),
}

impl Render for Viewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        // the window's fullscreen follows the viewer's
        let want_os = self.session.is_some() && self.fullscreen;
        if want_os != self.os_fullscreen {
            self.os_fullscreen = want_os;
            if want_os {
                self.os_fullscreen_ours = !window.is_fullscreen();
                if self.os_fullscreen_ours {
                    window.toggle_fullscreen();
                }
            } else if std::mem::take(&mut self.os_fullscreen_ours) && window.is_fullscreen() {
                window.toggle_fullscreen();
            }
        }
        let Some(session) = self.session.as_mut() else {
            return div().into_any_element();
        };
        let items = (session.nav.items)(cx);
        let feed_items: Vec<Screenshot> = session.nav.feed.read(cx).items.clone();
        let (has_more, more_failed, feed_loading) = {
            let f = session.nav.feed.read(cx);
            (f.has_more(), f.load_more_failed, f.loading)
        };
        // ---- the current screenshot (its status in the collection)
        let mut switch_to: Option<Current> = None;
        let mut fetch: Option<(String, String)> = None;
        let mut close = false;
        let shown = match session.current.clone() {
            Current::Uploaded { id, owner } => {
                let listed = items
                    .iter()
                    .find_map(|e| match e {
                        Entry::Uploaded(s) if s.id == id => Some(s.clone()),
                        _ => None,
                    })
                    .or_else(|| feed_items.iter().find(|s| s.id == id).cloned());
                let screenshot = listed
                    .clone()
                    .or_else(|| self.detached.get(&id).cloned())
                    .or_else(|| match &session.last {
                        Some(Entry::Uploaded(s)) if s.id == id => Some(s.clone()),
                        _ => None,
                    });
                if let Some(failure) = self.failures.get(&id) {
                    Shown::Failure(failure)
                } else if let Some(s) = screenshot.filter(|_| {
                    listed.is_some() || self.detached.contains_key(&id) || owner.is_empty()
                }) {
                    Shown::Ready(Entry::Uploaded(s))
                } else {
                    if !owner.is_empty() && listed.is_none() {
                        fetch = Some((owner, id));
                    }
                    Shown::Loading
                }
            }
            Current::Local { client_id } => {
                let local = session
                    .nav
                    .local_game
                    .clone()
                    .and_then(|(shop, object_id)| {
                        let h = hub(cx);
                        let h = h.read(cx);
                        let _ = (&shop, &object_id);
                        h.local_list(&shop, &object_id).map(|(list, loaded)| {
                            (
                                list.iter().find(|s| s.client_id == client_id).cloned(),
                                loaded,
                            )
                        })
                    });
                match local {
                    Some((Some(s), _)) => {
                        // uploaded: the uploaded screenshot takes its place
                        if s.state == "uploaded"
                            && let Some(screenshot) = s
                                .screenshot_id
                                .as_ref()
                                .and_then(|id| feed_items.iter().find(|f| &f.id == id))
                        {
                            switch_to = Some(Current::Uploaded {
                                id: screenshot.id.clone(),
                                owner: screenshot.owner.id.clone(),
                            });
                        }
                        Shown::Ready(Entry::Local(s))
                    }
                    Some((None, true)) => {
                        close = true;
                        Shown::Loading
                    }
                    _ => match &session.last {
                        Some(e @ Entry::Local(_)) => Shown::Ready(e.clone()),
                        _ => Shown::Loading,
                    },
                }
            }
        };
        if close {
            self.session = None;
            cx.notify();
            return div().into_any_element();
        }
        if let Some((owner, id)) = fetch {
            self.fetch(&owner, &id, cx);
        }
        let session = self.session.as_mut().expect("open");
        if let Some(current) = switch_to {
            session.current = current;
            cx.notify();
        }
        if let Shown::Ready(entry) = &shown {
            session.last = Some(entry.clone());
        }
        // ---- the list around it
        let key = current_key(&session.current);
        let index = items.iter().position(|e| e.key() == key);
        // the next page came in
        if let Some(from) = session.past_end_from.clone() {
            if from != key {
                session.past_end_from = None;
            } else if let Some(i) = index
                && let Some(next) = items.get(i + 1).cloned()
            {
                session.past_end_from = None;
                let nav = session.nav.clone();
                cx.defer_in(window, move |v, _, cx| v.open(nav, next, cx));
            } else if index.is_none() || more_failed || (!has_more && !feed_loading) {
                session.past_end_from = None;
            }
        }
        let ready_entry = match &shown {
            Shown::Ready(e) => Some(e.clone()),
            _ => None,
        };
        let has_previous = ready_entry.is_some() && index.is_some_and(|i| i > 0);
        let has_next = ready_entry.is_some()
            && index.is_some_and(|i| i + 1 < items.len() || (has_more && !more_failed));
        // ---- the chrome
        if self.idle_at.is_some_and(|at| now >= at) {
            self.idle = true;
            self.idle_at = None;
        }
        let fullscreen = self.fullscreen;
        let chrome_hidden = self.idle && fullscreen;
        let want = if chrome_hidden { 0.0 } else { 1.0 };
        if self.chrome.target() != want {
            self.chrome.set(want, now);
        }
        let hidden = [false, !has_previous, !has_next];
        for (k, h) in hidden.iter().enumerate() {
            let want = if *h { 0.0 } else { 1.0 };
            if self.buttons[k].0.target() != want {
                self.buttons[k].0.set(want, now);
                self.buttons[k].1.set(want, now);
            }
        }
        let viewport = window.viewport_size();
        let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
        let narrow = vw <= NARROW;
        let sidebar_open = !fullscreen && ready_entry.is_some();
        let sidebar_w = if sidebar_open && !narrow {
            (vw * 0.38).min(400.0)
        } else {
            0.0
        };
        let sheet_h = if sidebar_open && narrow {
            vh * 0.45
        } else {
            0.0
        };
        let top_offset = if fullscreen { 0.0 } else { TITLE_BAR };
        // ---- the stage's layers
        let session = self.session.as_mut().expect("open");
        let entries_by_key: HashMap<String, Entry> = items
            .iter()
            .map(|e| (e.key(), e.clone()))
            .chain(ready_entry.iter().map(|e| (e.key(), e.clone())))
            .collect();
        let top_key = key.clone();
        if session.layers.last().is_none_or(|l| l.key != top_key) {
            session.layers.push(Layer {
                key: top_key.clone(),
                ready: None,
                initial: false,
            });
        }
        let top_ready = session.layers.last().and_then(|l| l.ready);
        // the leaving layers go once the top one has faded in
        if let Some(at) = top_ready
            && now.duration_since(at).as_secs_f32() * 1000.0 >= LAYER_FADE_MS
        {
            let last = session.layers.len() - 1;
            if last > 0 {
                session.layers.drain(..last);
            }
        }
        let layer_keys: Vec<(String, Option<Instant>, bool)> = session
            .layers
            .iter()
            .map(|l| (l.key.clone(), l.ready, l.initial))
            .collect();
        let stage_t = self.media_in.value(now);
        let open_t = self.fade.value(now);
        let chrome_t = self.chrome.value(now);
        let pad = if fullscreen {
            (0.0, 0.0, 0.0)
        } else {
            (TOP_BAR + TITLE_BAR, SIDE_GUTTER, 24.0)
        };
        let stage_w = vw - sidebar_w;
        let stage_h = vh - sheet_h;
        let box_w = (stage_w - 2.0 * pad.1).max(1.0);
        let box_h = (stage_h - pad.0 - pad.2).max(1.0);
        let mut layers: Vec<AnyElement> = Vec::new();
        let mut became_ready: Vec<String> = Vec::new();
        let mut animating = false;
        let weak = cx.entity().downgrade();
        let hub_entity = hub(cx);
        for (i, (layer_key, ready, initial)) in layer_keys.iter().enumerate() {
            let is_top = i + 1 == layer_keys.len();
            let opacity = if is_top {
                match ready {
                    Some(at) if !*initial => {
                        let t = (now.duration_since(*at).as_secs_f32() * 1000.0 / LAYER_FADE_MS)
                            .min(1.0);
                        animating |= t < 1.0;
                        theme::ease_out(t)
                    }
                    Some(_) => 1.0,
                    None => 0.0,
                }
            } else {
                match top_ready {
                    Some(at) => {
                        let t = (now.duration_since(at).as_secs_f32() * 1000.0 / LAYER_FADE_MS)
                            .min(1.0);
                        animating |= t < 1.0;
                        1.0 - leaving(t)
                    }
                    None => 1.0,
                }
            };
            let stage = if is_top {
                match &shown {
                    Shown::Ready(entry) => Some(entry.clone()),
                    _ => None,
                }
            } else {
                entries_by_key.get(layer_key).cloned()
            };
            let el = match stage {
                Some(entry) => {
                    let (el, ready_now, anim) = hub_entity.update(cx, |h, hcx| {
                        stage_frame(
                            h,
                            hcx,
                            &entry,
                            (pad.1, pad.0, box_w, box_h),
                            (stage_w, stage_h),
                            stage_t,
                            fullscreen,
                            is_top,
                            chrome_t,
                            weak.clone(),
                            now,
                        )
                    });
                    animating |= anim;
                    if is_top && ready.is_none() && ready_now {
                        became_ready.push(layer_key.clone());
                    }
                    el
                }
                None if is_top => {
                    if ready.is_none() {
                        became_ready.push(layer_key.clone());
                    }
                    let status = match &shown {
                        Shown::Failure(f) => Some(*f),
                        _ => None,
                    };
                    state_stage(status, (stage_w, stage_h), top_offset, weak.clone())
                }
                None => continue,
            };
            layers.push(
                div()
                    .absolute()
                    .inset_0()
                    .when(opacity < 0.999, |d| d.opacity(opacity.max(0.0)))
                    .child(el)
                    .into_any_element(),
            );
        }
        if let Some(session) = self.session.as_mut() {
            for k in became_ready {
                if let Some(l) = session.layers.iter_mut().find(|l| l.key == k) {
                    l.ready = Some(now);
                    animating = true;
                }
            }
        }
        // ---- the top bar: the caption (fullscreen) and the close button
        let caption = if sidebar_open {
            None
        } else {
            ready_entry.as_ref().and_then(|e| match e {
                Entry::Uploaded(s) => s.description.clone().filter(|d| !d.is_empty()),
                Entry::Local(s) => s.description.clone().filter(|d| !d.is_empty()),
            })
        };
        let (close_a, close_s) = (self.buttons[0].0.value(now), self.buttons[0].1.value(now));
        let top_bar = div()
            .id("viewer-top")
            .absolute()
            .top(px(top_offset))
            .left_0()
            .w(px(stage_w))
            .h(px(TOP_BAR))
            .pl(px(24.))
            .pr(px(16.))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.))
            .when(fullscreen, |d| {
                d.bg(linear_gradient(
                    180.,
                    linear_color_stop(black(0.7), 0.),
                    linear_color_stop(black(0.0), 1.),
                ))
            })
            .when(chrome_t < 0.999, |d| d.opacity(chrome_t))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_hover(cx.listener(|v: &mut Viewer, h: &bool, _, cx| {
                v.over_chrome = *h;
                v.wake(Instant::now());
                cx.notify();
            }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .font_weight(FontWeight::BOLD)
                    .text_color(hex(theme::MUTED))
                    .children(caption),
            )
            .when(!fullscreen, |d| {
                d.child(tooltip::attach(
                    circle_button(
                        "viewer-close",
                        "x",
                        40.0,
                        20.0,
                        black(0.5),
                        close_a,
                        close_s,
                    )
                    .on_click(cx.listener(|v: &mut Viewer, _, _, cx| v.close(cx))),
                    "viewer-close",
                    format!("{} (Esc)", crate::app::tr("game_details.close")),
                    Place::Bottom,
                ))
            });
        // ---- previous / next
        let rest = if fullscreen { black(0.35) } else { black(0.5) };
        let nav_y = if narrow && sidebar_open {
            (vh - sheet_h) / 2.0 - 24.0
        } else {
            vh / 2.0 - 24.0
        };
        let nav_button = |k: usize, id: &'static str, glyph: &'static str, v: &Viewer| {
            let (a, s) = (v.buttons[k].0.value(now), v.buttons[k].1.value(now));
            (a > 0.001).then(|| {
                circle_button(id, glyph, 48.0, 28.0, rest, a, s)
                    .absolute()
                    .top(px(nav_y))
                    .when(chrome_t < 0.999, |d| d.opacity(chrome_t))
            })
        };
        let prev = nav_button(1, "viewer-prev", "chevron-left", self).map(|b| {
            b.left(px(16.))
                .on_click(cx.listener(|v: &mut Viewer, _, _, cx| {
                    v.navigate(-1, None, cx);
                    cx.notify();
                }))
        });
        let next = nav_button(2, "viewer-next", "chevron-right", self).map(|b| {
            b.right(px(16. + sidebar_w))
                .on_click(cx.listener(|v: &mut Viewer, _, _, cx| {
                    v.navigate(1, None, cx);
                    cx.notify();
                }))
        });
        // ---- the panel
        let panel_t = self.panel_in.value(now);
        let show_panel = sidebar_open && panel_t > 0.0 && open_t > 0.0;
        let side = ready_entry.clone().filter(|_| show_panel).map(|entry| {
            let body = panel::render(self, &entry, window, cx);
            div()
                .id("viewer-panel")
                .absolute()
                .when(!narrow, |d| {
                    d.top(px(TITLE_BAR))
                        .right_0()
                        .bottom_0()
                        .w(px(sidebar_w))
                        .border_l_1()
                })
                .when(narrow, |d| {
                    d.left_0().right_0().bottom_0().h(px(sheet_h)).border_t_1()
                })
                .border_color(theme::border())
                .bg(hex(theme::BACKGROUND))
                .flex()
                .flex_col()
                .map(crate::overlay::block_presses)
                .cursor_default()
                .when(panel_t < 1.0, |d| d.opacity(panel_t).opacity_group())
                .on_click(|_, _, cx| cx.stop_propagation())
                .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
                .child(body)
        });
        // ---- fullscreen's exit button (no filmstrip here)
        let exit = fullscreen.then(|| {
            tooltip::attach(
                corner_button("viewer-exit-fullscreen", "corners-in", 52.0, 34.0).on_click(
                    cx.listener(|v: &mut Viewer, _, _, cx| {
                        v.toggle_fullscreen(Instant::now());
                        cx.notify();
                    }),
                ),
                "viewer-exit-fullscreen",
                format!("{} (F)", crate::app::tr("game_details.exit_fullscreen")),
                Place::Top,
            )
            .absolute()
            .right(px(32.))
            .bottom(px(16.))
            .when(chrome_t < 0.999, |d| d.opacity(chrome_t))
        });
        self.alarm.set(self.idle_at, now, cx);
        animating |= self.fade.running(now)
            || self.media_in.running(now)
            || self.panel_in.running(now)
            || self.chrome.running(now)
            || self
                .buttons
                .iter()
                .any(|(a, b)| a.running(now) || b.running(now));
        if animating {
            window.request_animation_frame();
        }
        // the viewer takes the keys when it opens (not every frame: a
        // confirmation or the report modal over it keeps its own)
        if std::mem::take(&mut self.want_focus) {
            window.focus(&self.focus, cx);
        }
        div()
            .id("screenshot-viewer")
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(
                cx.listener(|v: &mut Viewer, ev: &KeyDownEvent, window, cx| {
                    v.on_key(ev, window, cx)
                }),
            )
            .child(
                div()
                    .id("viewer-backdrop")
                    .absolute()
                    .inset_0()
                    .map(crate::overlay::block_presses)
                    .bg(if fullscreen { black(1.0) } else { black(0.9) })
                    .when(!fullscreen, |d| d.backdrop_blur(px(6.)))
                    .when(open_t < 0.999, |d| d.opacity(open_t))
                    // (cursor: none while idle in fullscreen: GPUI has no hidden cursor style)
                    .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
                    .on_mouse_move(cx.listener(
                        |v: &mut Viewer, _: &gpui::MouseMoveEvent, _, cx| {
                            if v.fullscreen {
                                v.wake(Instant::now());
                                cx.notify();
                            }
                        },
                    ))
                    .on_click(cx.listener(|v: &mut Viewer, _, _, cx| {
                        if !v.fullscreen {
                            v.close(cx);
                        }
                    }))
                    .child(div().absolute().inset_0().children(layers))
                    // the title bar stays a drag area (gallery-lightbox--titlebar-offset)
                    .when(!fullscreen, |d| {
                        d.child(
                            div()
                                .id("viewer-drag")
                                .absolute()
                                .top_0()
                                .left_0()
                                .right_0()
                                .h(px(TITLE_BAR))
                                .window_control_area(WindowControlArea::Drag)
                                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                                    cx.stop_propagation();
                                    window.start_window_move();
                                }),
                        )
                    })
                    .child(top_bar)
                    .children(prev)
                    .children(next)
                    .children(side)
                    .children(exit),
            )
            .into_any_element()
    }
}

/// The picture's frame: contained in the stage's box at the screenshot's
/// aspect, radius 8 and its shadow (none in fullscreen); the ThumbHash, the
/// thumbnail and the image fading in over each other; the spoiler blur
/// (32px at 0.5) and its reveal button; the fullscreen corner button.
#[allow(clippy::too_many_arguments)]
fn stage_frame(
    h: &mut super::Hub,
    hcx: &mut Context<super::Hub>,
    entry: &Entry,
    area: (f32, f32, f32, f32),
    stage: (f32, f32),
    stage_t: f32,
    fullscreen: bool,
    is_top: bool,
    chrome_t: f32,
    viewer: gpui::WeakEntity<Viewer>,
    now: Instant,
) -> (AnyElement, bool, bool) {
    let (x0, y0, bw, bh) = area;
    let scale = crate::app::scale();
    let (sources, hash, aspect_hint, screenshot): (
        Vec<String>,
        Option<String>,
        f32,
        Option<Screenshot>,
    ) = match entry {
        Entry::Uploaded(s) => (
            [s.thumbnail_url.clone(), s.image_url.clone()]
                .into_iter()
                .flatten()
                .filter(|u| !u.is_empty())
                .collect(),
            s.thumb_hash.clone(),
            if s.width > 0.0 && s.height > 0.0 {
                (s.width / s.height) as f32
            } else {
                0.0
            },
            Some(s.clone()),
        ),
        Entry::Local(s) => (
            s.preview_path
                .iter()
                .map(|p| format!("local:{p}"))
                .chain(std::iter::once(format!("local:{}", s.path)))
                .collect(),
            None,
            if s.width > 0 && s.height > 0 {
                s.width as f32 / s.height as f32
            } else {
                0.0
            },
            None,
        ),
    };
    let mut sources = sources;
    sources.dedup();
    // the image at the frame's width (the thumbnail as sent)
    let full_w = (bw * scale).ceil() as u32;
    let refreshing = screenshot.as_ref().is_some_and(|s| h.is_refreshing(&s.id));
    let pics: Vec<_> = sources
        .iter()
        .enumerate()
        .map(|(i, url)| {
            let width = if i + 1 == sources.len() { full_w } else { 640 };
            h.picture(url, width, now, hcx)
        })
        .collect();
    let top_failed = pics.last().is_some_and(|p| p.failed);
    let lower_loaded = pics.len() > 1 && pics[0].image.is_some();
    // the image broke: fresh URLs, the thumbnail meanwhile
    if top_failed
        && !refreshing
        && let Some(s) = screenshot.clone()
    {
        hcx.defer(move |cx| hub::refresh_image(&s, cx));
    }
    let has_image = !sources.is_empty() && !(top_failed && !lower_loaded) && !refreshing;
    let aspect = if aspect_hint > 0.0 {
        aspect_hint
    } else {
        pics.iter()
            .rev()
            .find(|p| p.size.0 > 0)
            .map(|p| p.size.0 as f32 / p.size.1.max(1) as f32)
            .unwrap_or(16.0 / 9.0)
    };
    let fw = bw.min(bh * aspect);
    let fh = fw / aspect;
    // the stage's entrance scales around the stage's center
    let s_scale = 0.96 + 0.04 * stage_t;
    let (cx0, cy0) = (stage.0 / 2.0, stage.1 / 2.0);
    let fx = x0 + (bw - fw) / 2.0;
    let fy = y0 + (bh - fh) / 2.0;
    let (fx, fy, fw, fh) = (
        cx0 + (fx - cx0) * s_scale,
        cy0 + (fy - cy0) * s_scale,
        fw * s_scale,
        fh * s_scale,
    );
    let hash_image = h.thumbhash(hash.as_deref(), now);
    let ready = hash_image.is_some()
        || pics.iter().any(|p| p.image.is_some())
        || !has_image
        || pics.iter().all(|p| p.failed);
    let animating = pics.iter().any(|p| p.fading());
    let radius = if fullscreen { 0.0 } else { 8.0 };
    let (sensitive, spoiler, reveal_p) = match &screenshot {
        Some(s) => {
            let viewer_id = viewer_id();
            let sensitive =
                h.sensitive_hidden(s, viewer_id.as_deref(), super::preferences().show_sensitive);
            let spoiler = h.spoiler_hidden(s);
            // $spoiler-reveal-duration: 0.25s
            let p = if sensitive || spoiler {
                0.0
            } else if s.is_spoiler || s.is_sensitive == Some(true) {
                (h.reveal_progress(&s.id, now) * super::widgets::TRANSITION_MS / 250.0).min(1.0)
            } else {
                1.0
            };
            (sensitive, spoiler, p)
        }
        None => (false, false, 1.0),
    };
    let hidden_t = 1.0 - ease(reveal_p);
    let veil = 0.5 * hidden_t;
    // filter: blur(32px): the ThumbHash, else a copy blurred on a worker
    // (see widgets::progressive)
    let blurred = sources
        .first()
        .filter(|_| hidden_t > 0.001 && hash_image.is_none())
        .map(|url| h.picture_blurred(url, full_w, 32.0, now, hcx));
    let mut frame = div()
        .id(gpui::ElementId::Name(
            format!("viewer-frame-{}", entry.key()).into(),
        ))
        .absolute()
        .left(px(fx))
        .top(px(fy))
        .w(px(fw))
        .h(px(fh))
        .when(stage_t < 0.999, |d| d.opacity(stage_t))
        // .gallery-lightbox__frame: overflow hidden (the spoiler's blur
        // stays inside), its shadow outside
        .overflow_hidden()
        .when(!fullscreen && has_image, |d| {
            d.rounded(px(radius)).shadow(vec![
                gpui::BoxShadow::new(px(0.), px(16.), black(0.6)).blur_radius(px(48.)),
            ])
        })
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click({
            let viewer = viewer.clone();
            move |ev: &gpui::ClickEvent, _, cx| {
                cx.stop_propagation();
                if ev.click_count() == 2 {
                    let _ = viewer.update(cx, |v, cx| {
                        v.toggle_fullscreen(Instant::now());
                        cx.notify();
                    });
                }
            }
        });
    if !has_image {
        // .screenshot-stage__placeholder
        frame = frame.child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(8.))
                .text_color(white(0.45))
                .child(
                    svg()
                        .path(icon("image-48"))
                        .size(px(48.))
                        .text_color(white(0.45)),
                )
                .child(t(if refreshing {
                    "loading_screenshot"
                } else {
                    "image_unavailable"
                })),
        );
        return (frame.into_any_element(), ready, animating);
    }
    let picture = div()
        .absolute()
        .inset_0()
        .children(hash_image.map(|hash| {
            div()
                .absolute()
                .top(gpui::relative(-0.05))
                .left(gpui::relative(-0.05))
                .w(gpui::relative(1.1))
                .h(gpui::relative(1.1))
                .child(img(hash).size_full().object_fit(ObjectFit::Fill))
        }))
        .children(pics.iter().filter_map(|p| {
            p.image.clone().map(|image| {
                let alpha = ease(p.fade) * (1.0 - hidden_t);
                img(image)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .rounded(px(radius))
                    .object_fit(ObjectFit::Contain)
                    .when(alpha < 0.999, |d| d.opacity(alpha))
            })
        }))
        .children(blurred.and_then(|p| {
            p.image.clone().map(|image| {
                let alpha = ease(p.fade) * hidden_t;
                img(image)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .rounded(px(radius))
                    .object_fit(ObjectFit::Fill)
                    .when(alpha < 0.999, |d| d.opacity(alpha))
            })
        }))
        .when(veil > 0.005, |d| {
            d.child(div().absolute().inset_0().bg(black(veil)))
        });
    frame = frame.child(picture);
    if let Some(s) = screenshot.clone().filter(|_| sensitive || spoiler) {
        // .screenshot-stage__spoiler
        frame = frame.child(
            div()
                .id("viewer-reveal")
                .absolute()
                .inset_0()
                .p(px(16.))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(8.))
                .cursor_pointer()
                .text_size(px(theme::BODY_SIZE))
                .font_weight(FontWeight::BOLD)
                .text_color(hex(theme::MUTED))
                .on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    if sensitive {
                        hub::request_sensitive_reveal(&s, None, cx);
                    } else {
                        let id = s.id.clone();
                        hub(cx).update(cx, |h, cx| h.reveal_spoiler(&id, cx));
                    }
                })
                .child(
                    svg()
                        .path(icon(if sensitive {
                            "shield-24"
                        } else {
                            "eye-closed-24"
                        }))
                        .size(px(24.))
                        .text_color(hex(theme::MUTED)),
                )
                .child(hub::hidden_label(sensitive)),
        );
    }
    if !fullscreen && is_top {
        frame = frame.child(
            tooltip::attach(
                corner_button("viewer-corner", "corners-out", 40.0, 26.0).on_click(
                    move |_, _, cx| {
                        cx.stop_propagation();
                        let _ = viewer.update(cx, |v, cx| {
                            v.toggle_fullscreen(Instant::now());
                            cx.notify();
                        });
                    },
                ),
                "viewer-corner",
                format!("{} (F)", crate::app::tr("game_details.fullscreen")),
                Place::Top,
            )
            .absolute()
            .right(px(16.))
            .bottom(px(8.))
            .when(chrome_t < 0.999, |d| d.opacity(chrome_t)),
        );
    }
    (frame.into_any_element(), ready, animating)
}

/// The state stage: loading, private or gone, in a card (and Close).
fn state_stage(
    failure: Option<&'static str>,
    stage: (f32, f32),
    top_offset: f32,
    viewer: gpui::WeakEntity<Viewer>,
) -> AnyElement {
    let (glyph, text) = match failure {
        Some("private") => ("lock-24", t("screenshot_private")),
        Some(_) => ("alert-24", t("screenshot_unavailable")),
        None => ("image-24", t("loading_screenshot")),
    };
    let glyph = if glyph == "image-24" {
        "image-24"
    } else {
        glyph
    };
    div()
        .absolute()
        .left_0()
        .top(px(top_offset + TOP_BAR))
        .w(px(stage.0))
        .h(px((stage.1 - top_offset - TOP_BAR - 24.0).max(0.0)))
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .id("viewer-state")
                .w(px(420.0_f32.min(stage.0 - 2.0 * SIDE_GUTTER)))
                .px(px(24.))
                .py(px(32.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(12.))
                .rounded(px(12.))
                .border_1()
                .border_color(theme::border())
                .bg(hex(theme::BACKGROUND))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .size(px(60.))
                        .rounded_full()
                        .bg(white(0.06))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            svg()
                                .path(icon(glyph))
                                .size(px(32.))
                                .text_color(hex(theme::MUTED)),
                        ),
                )
                .child(
                    div()
                        .text_size(px(16.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(hex(theme::MUTED))
                        .child(text),
                )
                .when(failure.is_some(), |d| {
                    d.child(
                        button("viewer-state-close", ButtonTheme::Outline)
                            .label(t("close"))
                            .on_click(move |_, _, cx| {
                                let _ = viewer.update(cx, |v, cx| v.close(cx));
                            }),
                    )
                }),
        )
        .into_any_element()
}

impl super::Hub {
    /// A game's local screenshots as loaded so far (and whether they are).
    pub fn local_list(&self, shop: &str, object_id: &str) -> Option<(&[LocalScreenshot], bool)> {
        self.local_game_ref(shop, object_id)
            .map(|g| (g.list.as_slice(), g.loaded))
    }
}
