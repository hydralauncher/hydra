//! The media viewer: fullscreen over the window (black, on top, a 0.2s
//! ease-out fade in). The stage holds one layer per shown item: a new
//! item's layer fades in (280ms ease-out) once its picture is ready while
//! the one under it fades out (280ms `cubic-bezier(0.55, 0, 1, 0.45)`),
//! and is dropped 320ms later. The chrome (top bar with the counter and
//! title, the side buttons with their LB / RB badges, the footer's
//! filmstrip, sidebar toggle and exit) starts hidden, shows on any input
//! (`wake`) and hides 1s after the last one (`idle`) unless the pointer
//! rests on it or the video holds it; it fades in 0.3s.
//!
//! Inputs: without a sidebar, D-pad / arrows (keyboard: straight to the
//! item, gamepad: only while the chrome shows) step items (a trailer: seek
//! and volume), A plays / pauses a trailer (else the owner's stage
//! action), X mutes, B closes, LB / RB step and hide the chrome, M mutes,
//! F closes. With a sidebar (the screenshot lightbox): Y toggles it (the
//! 460px panel's spring, its content's 0.26s slide and fade), PageUp /
//! PageDown step, every pad input wakes the chrome.
//!
//! The state is the owner's ([`Viewer`]); the owner hands the viewer its
//! items, the trailers' frames and [`Hooks`] that reach the state again.
//!
//! A trailer's own controls are the main window's `game::player_ui` in its
//! fullscreen variant, drawn over the trailer's layer by the owner
//! ([`Props::video_chrome`]); they hide with the viewer's chrome.
//!
//! The footer's sidebar toggle and exit buttons show a hover tooltip above
//! them ([`with_hover_tooltip`]), drawn last in the viewer (over the
//! lightbox's sidebar panel too). The filmstrip scrolls by press and drag
//! (a 5px threshold, then the momentum).
//!
//! Y opens the trailer's quality menu (the main window's player chrome,
//! `player_ui::toggle_quality_menu`): up / down move its focus, A picks, B
//! or Y closes it.
//!
//! Not here: hiding the cursor while the chrome is hidden (GPUI has no
//! hidden cursor style).

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Bounds, FontWeight, ImageSource, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, Pixels, RenderImage, SharedString, StatefulInteractiveElement, Styled, Window,
    div, img, linear_color_stop, linear_gradient, prelude::*, px,
};
use hydra_bp_nav::FocusOverrides;
use hydra_bp_nav::screen_actions::{ScreenActionDefinition, ScreenActions};

use super::super::library::art::{self, Made};
use crate::app::tr;
use crate::big_picture::components::{bumper_badge::bumper_badge, icon, window_portal};
use crate::big_picture::motion::{Spring, Tween};
use crate::big_picture::nav::{
    self, Handler, audio,
    elements::{FocusItem, Group, Layer},
    input::{Listen, PadButton},
};
use crate::big_picture::theme;
use crate::theme::{rgba8, white};

/// The stage's focus id.
pub const STAGE_ID: &str = "game-media-viewer-stage";
const STAGE_REGION_ID: &str = "game-media-viewer";
const SIDEBAR_ROOT_REGION_ID: &str = "game-media-viewer-root";
/// The chrome hides after this long without input.
const IDLE_MS: u64 = 1000;
/// A layer's fade, and the margin before it is dropped.
const LAYER_FADE_MS: f32 = 280.;
const LAYER_CLEANUP_MS: u64 = 320;
/// The viewer's fade in: 0.2s ease-out.
const OPEN_FADE_MS: f32 = 200.;
/// The chrome's fade: 0.3s ease.
const CHROME_FADE_MS: f32 = 300.;
/// The sidebar's width: its minimum, maximum and share of the window.
const SIDEBAR_MIN: f32 = 340.;
const SIDEBAR_MAX: f32 = 460.;
const SIDEBAR_RATIO: f32 = 0.3;
/// The sidebar content's slide offset.
const SIDEBAR_OFFSET: f32 = 48.;
/// A trailer's seek step (seconds) and volume step.
const SEEK_STEP: f64 = 5.;
const VOLUME_STEP: f32 = 0.05;
/// The filmstrip's thumbnails: 72px tall, 16 / 9, 12px apart.
const THUMB_H: f32 = 72.;
const THUMB_W: f32 = 128.;
const THUMB_GAP: f32 = 12.;
/// The muted icon colour.
const MUTED: (u8, u8, u8) = (240, 241, 247);

/// One media item.
#[derive(Clone, Debug, PartialEq)]
pub struct ViewerItem {
    pub video: bool,
    /// The full picture (a trailer's poster).
    pub src: String,
    /// The thumbnail: its own, else the poster, else the picture.
    pub thumb: String,
    pub alt: String,
}

/// What the viewer asks of the trailer on the stage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum VideoAction {
    TogglePlay,
    ToggleMute,
    SeekBy(f64),
    ChangeVolume(f32),
    /// Opens or closes the quality menu: true when it did.
    ToggleQualityMenu,
    /// Whether the quality menu is open: the answer.
    IsQualityMenuOpen,
    /// Moves the quality menu's focus by `delta`.
    MoveQualityFocus(isize),
    /// Picks the focused quality.
    SelectFocusedQuality,
    /// Closes an open menu: true when one closed.
    DismissMenu,
}

/// The owner's side: how to reach the [`Viewer`] again from a handler, and
/// what the viewer's events do.
#[derive(Clone, Copy)]
pub struct Hooks {
    /// Runs `f` on the open viewer and redraws.
    pub access: fn(&mut App, &mut dyn FnMut(&mut Viewer)),
    /// The viewer moved to `index`: the owner hears it.
    pub navigate: fn(usize, &mut Window, &mut App),
    /// Stepped past the last item.
    pub past_end: Option<fn(&mut Window, &mut App)>,
    /// The viewer closes at `index`: the owner drops it.
    pub close: fn(usize, &mut Window, &mut App),
    /// The stage's primary action (A on a picture).
    pub primary: Option<fn(&mut Window, &mut App)>,
    /// The trailer on the stage; false when there is none.
    pub video: Option<fn(VideoAction, &mut App) -> bool>,
    /// The pointer moved (`Some(x)`) or was released (`None`) over the
    /// viewer: the trailer's scrubbing and volume drags.
    pub drag: Option<fn(Option<Pixels>, &mut App)>,
}

struct StageLayer {
    key: u64,
    index: usize,
    /// When the layer's picture was first drawn ready (the first layer is
    /// ready from the start, without a fade).
    ready_at: Option<Instant>,
    fade: Tween,
    leave: Option<Tween>,
}

/// The viewer's own state, kept by its owner while it is open.
pub struct Viewer {
    pub index: usize,
    layer_id: String,
    /// What has the focus when the viewer opens: the stage by default.
    pub initial_focus: String,
    opened: Tween,
    layers: Vec<StageLayer>,
    next_key: u64,
    /// The chrome idles or is suppressed, and the idle timer (from `woke`,
    /// unless the pointer was over the chrome then)
    idle: bool,
    suppressed: bool,
    woke: Instant,
    timer: bool,
    chrome: Tween,
    pointer_over_chrome: bool,
    chrome_bounds: Rc<Cell<[Option<Bounds<Pixels>>; 3]>>,
    sidebar_hidden: bool,
    sidebar: Spring,
    sidebar_content: Tween,
    /// The filmstrip's scroll (smooth).
    filmstrip: Tween,
    filmstrip_for: Option<usize>,
    /// The filmstrip's drag scroll: the press, the momentum after it, and the
    /// last frame's scroll range (the handlers clamp to it).
    strip_drag: Option<StripDrag>,
    strip_momentum: Option<(f32, Instant)>,
    strip_max: f32,
    /// What the last frame drew (the handlers read them).
    count: usize,
    past_end: bool,
    has_sidebar: bool,
    video: bool,
    video_holds: bool,
}

impl Viewer {
    pub fn new(index: usize, layer_id: impl Into<String>) -> Self {
        let now = Instant::now();
        let mut opened = Tween::new(0., OPEN_FADE_MS, ease_out);
        opened.set(1., now);
        Viewer {
            index,
            layer_id: layer_id.into(),
            initial_focus: STAGE_ID.into(),
            opened,
            layers: vec![StageLayer {
                key: 0,
                index,
                ready_at: Some(now),
                fade: Tween::new(1., LAYER_FADE_MS, ease_out),
                leave: None,
            }],
            next_key: 1,
            idle: true,
            suppressed: true,
            woke: now,
            timer: false,
            chrome: Tween::new(0., CHROME_FADE_MS, crate::theme::ease),
            pointer_over_chrome: false,
            chrome_bounds: Rc::default(),
            sidebar_hidden: false,
            sidebar: Spring::new(340., 36., 0.9),
            sidebar_content: Tween::new(1., 260., ease_overlay),
            filmstrip: Tween::new(0., 300., crate::big_picture::motion::css_ease_in_out),
            filmstrip_for: None,
            strip_drag: None,
            strip_momentum: None,
            strip_max: 0.,
            count: 0,
            past_end: false,
            has_sidebar: false,
            video: false,
            video_holds: false,
        }
    }

    /// The chrome shows; it idles out 1s later unless the pointer is over it.
    pub fn wake(&mut self) {
        self.idle = false;
        self.suppressed = false;
        self.woke = Instant::now();
        self.timer = !self.pointer_over_chrome;
    }

    /// Hides the chrome.
    pub fn hide_chrome(&mut self) {
        self.idle = true;
        self.suppressed = true;
        self.timer = false;
    }

    fn is_idle(&self, now: Instant) -> bool {
        self.idle || (self.timer && now.duration_since(self.woke) >= Duration::from_millis(IDLE_MS))
    }

    /// The chrome is suppressed, or idle unless a trailer holds it.
    fn chrome_hidden(&self, now: Instant, video_holds: bool) -> bool {
        self.suppressed || (self.is_idle(now) && !video_holds)
    }

    /// [`Self::chrome_hidden`] with what the last frame saw of the trailer.
    pub fn chrome_hidden_now(&self, now: Instant) -> bool {
        self.chrome_hidden(now, self.video_holds)
    }

    /// The item shown changed: a new layer on top, not ready yet.
    fn sync_layers(&mut self) {
        if self.layers.last().map(|l| l.index) != Some(self.index) {
            self.layers.push(StageLayer {
                key: self.next_key,
                index: self.index,
                ready_at: None,
                fade: Tween::new(0., LAYER_FADE_MS, ease_out),
                leave: None,
            });
            self.next_key += 1;
        }
    }

    /// What the key handler needs, read before it runs the hooks.
    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            layer_id: self.layer_id.clone(),
            has_sidebar: self.has_sidebar,
            index: self.index,
            count: self.count,
            past_end: self.past_end,
            video: self.video,
        }
    }
}

/// [`Viewer::snapshot`]
pub struct Snapshot {
    layer_id: String,
    has_sidebar: bool,
    index: usize,
    count: usize,
    past_end: bool,
    video: bool,
}

/// The ease-out curve.
fn ease_out(t: f32) -> f32 {
    crate::theme::cubic_bezier(0.0, 0.0, 0.58, 1.0, t)
}

/// The leaving layer's curve.
fn ease_leave(t: f32) -> f32 {
    crate::theme::cubic_bezier(0.55, 0.0, 1.0, 0.45, t)
}

/// The sidebar content's curve: cubic-bezier(0.22, 1, 0.36, 1).
fn ease_overlay(t: f32) -> f32 {
    crate::theme::cubic_bezier(0.22, 1.0, 0.36, 1.0, t)
}

/// The sidebar's width for the window's width.
pub(in crate::big_picture) fn sidebar_width(viewport_w: f32) -> f32 {
    (viewport_w * SIDEBAR_RATIO)
        .clamp(SIDEBAR_MIN, SIDEBAR_MAX)
        .round()
}

/// What the owner hands the viewer for one frame.
pub struct Props<'a> {
    pub items: &'a [ViewerItem],
    pub hooks: Hooks,
    pub show_filmstrip: bool,
    pub show_counter: bool,
    pub can_navigate_past_end: bool,
    /// The sidebar panel's content (the viewer adds the panel).
    pub sidebar: Option<AnyElement>,
    pub stage_overrides: Option<FocusOverrides>,
    /// The trailers' current frames, by item index.
    pub frames: HashMap<usize, crate::big_picture::pages::game::media::TrailerFrame>,
    /// The trailer on the stage holds the chrome.
    pub video_holds_chrome: bool,
    /// Show the item's thumbnail until its full picture is ready.
    pub thumb_preview: bool,
    /// The trailer's own controls over its layer (the player's chrome).
    pub video_chrome: Option<AnyElement>,
    /// The screenshot lightbox's spoiler / sensitive gate: these items'
    /// pictures draw blurred and dimmed (a 64px blur, brightness 0.5) with the
    /// overlay over them.
    pub blur_gate: Option<BlurGate>,
    /// Drawn over that item's layer (the screenshot lightbox's load-more error
    /// notice).
    pub stage_notice: Option<(usize, AnyElement)>,
    /// The sidebar built inside the viewer's root group (its focus items
    /// then belong to the viewer's layer), in place of `sidebar`.
    pub build_sidebar: Option<Box<dyn FnOnce(&mut Window) -> AnyElement + 'a>>,
}

/// [`Props::blur_gate`]
pub struct BlurGate {
    pub indices: Vec<usize>,
    pub overlay: Rc<dyn Fn(usize) -> AnyElement>,
}

/// Navigates to `next`: past the end asks the owner for more, else the
/// viewer moves and tells the owner.
fn navigate(
    hooks: Hooks,
    count: usize,
    past_end: bool,
    next: isize,
    window: &mut Window,
    cx: &mut App,
) {
    if next == count as isize && past_end {
        if let Some(f) = hooks.past_end {
            f(window, cx);
        }
        return;
    }
    if next < 0 || next as usize >= count {
        return;
    }
    let mut moved = false;
    (hooks.access)(cx, &mut |v| {
        if v.index != next as usize {
            v.index = next as usize;
            moved = true;
        }
    });
    if moved {
        (hooks.navigate)(next as usize, window, cx);
    }
}

fn close(hooks: Hooks, window: &mut Window, cx: &mut App) {
    let mut index = 0;
    (hooks.access)(cx, &mut |v| index = v.index);
    (hooks.close)(index, window, cx);
}

/// A direction's input.
fn direction(hooks: Hooks, dir: hydra_bp_nav::FocusDirection, window: &mut Window, cx: &mut App) {
    use hydra_bp_nav::FocusDirection as D;
    let mut state = (false, false, 0usize, 0usize, false);
    (hooks.access)(cx, &mut |v| {
        let now = Instant::now();
        state = (
            v.chrome_hidden(now, v.video_holds),
            v.video,
            v.index,
            v.count,
            v.past_end,
        );
    });
    let (hidden, video, index, count, past_end) = state;
    let quality_open = video
        && hooks
            .video
            .is_some_and(|f| f(VideoAction::IsQualityMenuOpen, cx));
    if quality_open {
        // up / down move the quality menu's focus
        let step = match dir {
            D::Up => Some(-1),
            D::Down => Some(1),
            _ => None,
        };
        if let (Some(step), Some(f)) = (step, hooks.video) {
            f(VideoAction::MoveQualityFocus(step), cx);
            crate::big_picture::nav::audio::play(crate::big_picture::nav::audio::Cue::Scroll);
        }
    } else if !hidden {
        if video {
            if let Some(f) = hooks.video {
                let action = match dir {
                    D::Left => VideoAction::SeekBy(-SEEK_STEP),
                    D::Right => VideoAction::SeekBy(SEEK_STEP),
                    D::Up => VideoAction::ChangeVolume(VOLUME_STEP),
                    D::Down => VideoAction::ChangeVolume(-VOLUME_STEP),
                };
                f(action, cx);
            }
        } else {
            match dir {
                D::Left => navigate(hooks, count, past_end, index as isize - 1, window, cx),
                D::Right => navigate(hooks, count, past_end, index as isize + 1, window, cx),
                _ => {}
            }
        }
    }
    (hooks.access)(cx, &mut |v| v.wake());
}

/// The viewer's keys: true when the key was used. Called by the owner's
/// key interceptor while it is open.
pub fn key_down(
    viewer: Snapshot,
    hooks: Hooks,
    event: &gpui::KeyDownEvent,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let k = &event.keystroke;
    // modified or repeated keys
    if k.modifiers.control || k.modifiers.platform || k.modifiers.alt || event.is_held {
        return false;
    }
    if nav::active_layer_id().as_deref() != Some(viewer.layer_id.as_str()) {
        return false;
    }
    let has_sidebar = viewer.has_sidebar;
    if has_sidebar && crate::big_picture::components::input::any_focused(window) {
        return false;
    }
    let key = k.key.to_lowercase();
    // the keyboard's step
    let step = if has_sidebar {
        match key.as_str() {
            "pageup" => -1,
            "pagedown" => 1,
            _ => 0,
        }
    } else {
        match key.as_str() {
            "left" | "a" => -1,
            "right" | "d" => 1,
            _ => 0,
        }
    };
    let (index, count, past_end) = (viewer.index, viewer.count, viewer.past_end);
    if step != 0 && (k.modifiers.shift || !viewer.video) {
        navigate(hooks, count, past_end, index as isize + step, window, cx);
        (hooks.access)(cx, &mut |v| v.hide_chrome());
        return true;
    }
    match key.as_str() {
        "m" => {
            // mute
            if viewer.video
                && let Some(f) = hooks.video
                && f(VideoAction::ToggleMute, cx)
            {
                (hooks.access)(cx, &mut |v| v.wake());
            }
            true
        }
        "f" => {
            close(hooks, window, cx);
            true
        }
        _ => false,
    }
}

/// The media viewer, while open.
pub fn render(viewer: &mut Viewer, props: Props, window: &mut Window) -> AnyElement {
    let now = Instant::now();
    let Props {
        items,
        hooks,
        show_filmstrip,
        show_counter,
        can_navigate_past_end,
        sidebar,
        stage_overrides,
        frames,
        video_holds_chrome,
        thumb_preview,
        mut video_chrome,
        blur_gate,
        build_sidebar,
        mut stage_notice,
    } = props;
    let count = items.len();
    if viewer.index >= count && count > 0 {
        viewer.index = count - 1;
    }
    viewer.count = count;
    viewer.past_end = can_navigate_past_end;
    viewer.has_sidebar = sidebar.is_some() || build_sidebar.is_some();
    let item = items.get(viewer.index).cloned();
    let is_video = item.as_ref().is_some_and(|i| i.video);
    viewer.video = is_video;
    viewer.video_holds = is_video && video_holds_chrome;
    viewer.sync_layers();

    let hidden = viewer.chrome_hidden(now, viewer.video_holds);
    viewer.chrome.set(if hidden { 0. } else { 1. }, now);
    let chrome_opacity = viewer.chrome.value(now);
    if viewer.chrome.running(now)
        || viewer.opened.running(now)
        || (!hidden && viewer.timer && !viewer.is_idle(now))
    {
        window.request_animation_frame();
    }
    let opened = viewer.opened.value(now);
    // HYDRA_BP_TRACE=media: the open fade per frame
    crate::big_picture::dev::trace("media", "open", opened);
    crate::big_picture::dev::trace("media", "chrome", chrome_opacity);

    let viewport = window.viewport_size();
    let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
    let scale = window.scale_factor();
    let has_sidebar = viewer.has_sidebar;
    let side_w = sidebar_width(vw);
    viewer
        .sidebar
        .set(if viewer.sidebar_hidden { 0. } else { side_w }, now);
    let (side_now, side_moving) = viewer.sidebar.value(now);
    viewer
        .sidebar_content
        .set(if viewer.sidebar_hidden { 0. } else { 1. }, now);
    let content_t = viewer.sidebar_content.value(now);
    if side_moving || viewer.sidebar_content.running(now) {
        window.request_animation_frame();
    }
    let main_w = if has_sidebar {
        (vw - side_now.max(0.)).max(1.)
    } else {
        vw
    };

    // ---- the stage's layers
    let mut layer_els = Vec::new();
    let top_key = viewer.layers.last().map(|l| l.key);
    let top_ready = viewer.layers.last().is_some_and(|l| l.ready_at.is_some());
    let mut drop_below: Option<u64> = None;
    let layer_count = viewer.layers.len();
    for (position, layer) in viewer.layers.iter_mut().enumerate() {
        let Some(layer_item) = items.get(layer.index) else {
            continue;
        };
        let is_top = position + 1 == layer_count;
        // the spoiler gate
        let gated = blur_gate
            .as_ref()
            .filter(|g| g.indices.contains(&layer.index));
        let (element, ready) = stage_media(
            layer_item,
            layer.index,
            &frames,
            main_w,
            vh,
            scale,
            thumb_preview,
            gated.is_some(),
        );
        if ready && layer.ready_at.is_none() {
            // ready (two frames later), then revealed
            layer.ready_at = Some(now);
            layer.fade.set(1., now);
        }
        if !is_top && top_ready && layer.leave.is_none() {
            let mut leave = Tween::new(1., LAYER_FADE_MS, ease_leave);
            leave.set(0., now);
            layer.leave = Some(leave);
        }
        if is_top
            && let Some(at) = layer.ready_at
            && position > 0
            && now.duration_since(at) >= Duration::from_millis(LAYER_CLEANUP_MS)
        {
            drop_below = Some(layer.key);
        }
        let opacity = match &layer.leave {
            Some(leave) => leave.value(now),
            None => layer.fade.value(now),
        };
        // HYDRA_BP_TRACE=media: the layer crossfade
        if crate::big_picture::dev::trace_on("media") {
            crate::big_picture::dev::trace(
                "media",
                &format!("layer{} item{}", layer.key, layer.index),
                opacity,
            );
        }
        if layer.fade.running(now) || layer.leave.as_ref().is_some_and(|l| l.running(now)) {
            window.request_animation_frame();
        }
        if layer.ready_at.is_some() && position > 0 && is_top {
            window.request_animation_frame();
        }
        let _ = top_key;
        // the controls of an inactive layer are hidden
        let controls = (is_top && layer_item.video)
            .then(|| video_chrome.take())
            .flatten();
        // the spoiler's blur over the picture (its 50% black is baked in)
        let (element, gate) = match gated {
            Some(gate) => (
                div()
                    .relative()
                    .flex_none()
                    .blur(px(64.))
                    .child(element)
                    .into_any_element(),
                Some((gate.overlay)(layer.index)),
            ),
            None => (element, None),
        };
        let notice = stage_notice
            .take_if(|(index, _)| *index == layer.index)
            .map(|(_, notice)| notice);
        layer_els.push(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .opacity(opacity)
                .child(element)
                .children(gate.map(|g| div().absolute().inset_0().child(g)))
                .children(notice)
                .children(controls.map(|c| div().absolute().inset_0().child(c)))
                .into_any_element(),
        );
    }
    // the reveal: the layers under a top that turned ready this frame
    // start leaving on the same frame its fade-in starts (the loop above
    // reached them before the top was marked ready)
    if viewer.layers.last().is_some_and(|l| l.ready_at.is_some()) {
        let below = viewer.layers.len().saturating_sub(1);
        for layer in viewer.layers.iter_mut().take(below) {
            if layer.leave.is_none() {
                let mut leave = Tween::new(1., LAYER_FADE_MS, ease_leave);
                leave.set(0., now);
                layer.leave = Some(leave);
                window.request_animation_frame();
            }
        }
    }
    if let Some(key) = drop_below
        && let Some(position) = viewer.layers.iter().position(|l| l.key == key)
    {
        viewer.layers.drain(..position);
    }
    // the neighbours' pictures load ahead
    for neighbor in [viewer.index.checked_sub(1), Some(viewer.index + 1)]
        .into_iter()
        .flatten()
    {
        if let Some(next) = items.get(neighbor).filter(|i| !i.video) {
            let gated = blur_gate
                .as_ref()
                .is_some_and(|g| g.indices.contains(&neighbor));
            let _ = stage_media(next, neighbor, &frames, main_w, vh, scale, false, gated);
        }
    }

    let layer = Layer::new(viewer.layer_id.clone())
        .generated()
        .root_region(if has_sidebar {
            SIDEBAR_ROOT_REGION_ID
        } else {
            STAGE_REGION_ID
        })
        .initial_focus(viewer.initial_focus.clone());
    // ---- screen actions and pad listeners, while the viewer is on top
    let layer_id = viewer.layer_id.clone();
    declare_inputs(&layer_id, hooks, has_sidebar);
    let bounds = viewer.chrome_bounds.clone();
    // The stage, the chrome and the sidebar variant's root group are built
    // inside the layer: the navigation's declarations nest as they enter and
    // exit (built before the layer, the stage was a region of the page's
    // layer and the viewer's layer had no focus).
    let el = nav::elements::without_region(|| {
        layer.scope(|| {
            let inner = |viewer: &mut Viewer, window: &mut Window| {
                let primary = Handler::new(move |window, cx| {
                    // the primary action
                    let mut video = false;
                    (hooks.access)(cx, &mut |v| video = v.video);
                    if video {
                        if let Some(f) = hooks.video {
                            // the open quality menu takes A
                            if f(VideoAction::IsQualityMenuOpen, cx) {
                                f(VideoAction::SelectFocusedQuality, cx);
                            } else {
                                f(VideoAction::TogglePlay, cx);
                            }
                        }
                        (hooks.access)(cx, &mut |v| v.wake());
                    } else if let Some(f) = hooks.primary {
                        f(window, cx);
                    }
                });
                let stage_item = FocusItem::new(STAGE_ID).primary(primary);
                let stage_item = match stage_overrides.filter(|_| !viewer.sidebar_hidden) {
                    Some(overrides) => stage_item.navigation_overrides(overrides),
                    None => stage_item,
                };
                let stage = Group::vertical(STAGE_REGION_ID).scope(|| {
                    div()
                        .absolute()
                        .inset_0()
                        .child(nav::elements::region_probe(STAGE_REGION_ID))
                        .child(
                            stage_item
                                .wrap(div().id(STAGE_ID).absolute().inset_0().children(layer_els)),
                        )
                });

                // ---- the chrome
                let chrome = item.as_ref().map(|item| {
                    render_chrome(
                        viewer,
                        item,
                        items,
                        hooks,
                        ChromeLook {
                            width: main_w,
                            height: vh,
                            opacity: chrome_opacity,
                            hidden,
                            show_filmstrip,
                            show_counter,
                            has_sidebar,
                            scale,
                            now,
                        },
                        window,
                    )
                });

                div()
                    .relative()
                    .flex_none()
                    .w(px(main_w))
                    .h(px(vh))
                    .overflow_hidden()
                    .child(stage)
                    .children(chrome)
            };
            let body = if has_sidebar {
                let panel_w = side_now.max(0.);
                let frame = |content: AnyElement| {
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left_0()
                        .w(px(side_w))
                        .flex()
                        .flex_col()
                        .min_h_0()
                        .border_l_1()
                        .border_color(theme::secondary_border())
                        .opacity(content_t)
                        .ml(px(SIDEBAR_OFFSET * (1. - content_t)))
                        // the sidebar content is its own layer,
                        // with no opaque background, so its text
                        // is grayscale
                        .grayscale_text()
                        .child(content)
                };
                Group::horizontal(SIDEBAR_ROOT_REGION_ID).scope(|| {
                    let main = inner(viewer, window);
                    let content = sidebar
                        .or_else(|| build_sidebar.map(|build| build(window)))
                        .map(frame);
                    div()
                        .size_full()
                        .flex()
                        .child(nav::elements::region_probe(SIDEBAR_ROOT_REGION_ID))
                        .child(main)
                        .when(panel_w > 0.01 || !viewer.sidebar_hidden, |d| {
                            d.child(
                                div()
                                    .id("game-media-viewer-sidebar")
                                    .relative()
                                    .flex_none()
                                    .w(px(panel_w))
                                    .h_full()
                                    .overflow_hidden()
                                    .bg(theme::surface())
                                    .children(content),
                            )
                        })
                        .into_any_element()
                })
            } else {
                inner(viewer, window).into_any_element()
            };
            div()
                .id("media-viewer")
                .size_full()
                .overflow_hidden()
                .bg(rgba8(0, 0, 0, 1.))
                .text_color(theme::text())
                .opacity(opened)
                // over the whole window: a press ends here, so nothing under
                // it gets one (a text field there would take the focus); one
                // on nothing focusable still blurs a text field (the
                // sidebar's description commits). It doesn't occlude: the
                // root still sees the pointer (the input mode, the
                // keyboard's outside press)
                .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
                .on_any_mouse_down(|_, window, cx| nav::input::press_blur(window, cx))
                .on_mouse_move(move |event, _, cx| {
                    // is the pointer over the chrome?
                    let over = bounds
                        .get()
                        .iter()
                        .flatten()
                        .any(|b| b.contains(&event.position));
                    (hooks.access)(cx, &mut |v| {
                        v.pointer_over_chrome = over;
                        v.wake();
                    });
                    if let Some(drag) = hooks.drag {
                        drag(Some(event.position.x), cx);
                    }
                })
                .on_mouse_up(gpui::MouseButton::Left, move |_, _, cx| {
                    if let Some(drag) = hooks.drag {
                        drag(None, cx);
                    }
                })
                .on_any_mouse_down(move |_, _, cx| (hooks.access)(cx, &mut |v| v.wake()))
                .child(body)
                .children(hover_tooltips(f32::from(window.viewport_size().height)))
                .into_any_element()
        })
    });
    window_portal(el, window)
}

struct ChromeLook {
    width: f32,
    height: f32,
    opacity: f32,
    hidden: bool,
    show_filmstrip: bool,
    show_counter: bool,
    has_sidebar: bool,
    scale: f32,
    now: Instant,
}

/// The layer's media: a picture contained in the stage (its thumbnail
/// first when asked), or the trailer's frame. Also whether it is ready.
#[allow(clippy::too_many_arguments)]
fn stage_media(
    item: &ViewerItem,
    index: usize,
    frames: &HashMap<usize, crate::big_picture::pages::game::media::TrailerFrame>,
    w: f32,
    h: f32,
    scale: f32,
    thumb_preview: bool,
    dim: bool,
) -> (AnyElement, bool) {
    if item.video {
        // the borrowed player: its frame contained in the stage (ready at
        // once)
        let frame = frames.get(&index).cloned();
        let el = gpui::canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let Some((frame, fit, seen)) = frame.as_ref() else {
                    return;
                };
                crate::game::media::mark_seen(window, bounds, seen);
                let size = frame.size();
                let aspect = size.width.0 as f32 / size.height.0.max(1) as f32;
                let (bw, bh) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                let (fw, fh) = if bw / bh > aspect {
                    (bh * aspect, bh)
                } else {
                    (bw, bw / aspect)
                };
                let rect = gpui::Bounds::new(
                    gpui::point(
                        bounds.origin.x + px((bw - fw) / 2.),
                        bounds.origin.y + px((bh - fh) / 2.),
                    ),
                    gpui::size(px(fw), px(fh)),
                );
                crate::game::media::paint_frame(
                    window,
                    bounds,
                    rect,
                    gpui::Corners::default(),
                    frame.clone(),
                    fit,
                );
            },
        )
        .w(px(w))
        .h(px(h))
        .into_any_element();
        return (el, true);
    }
    // the picture is contained in the stage, painted into the pixel-snapped
    // fitted rect (a 480x201 thumbnail in a 1460x1080 stage is 612 rows from
    // y 234, not 611.38 from 234.31), empty around it; `dim` bakes in the
    // spoiler's 50% black over the picture's box
    let (dw, dh) = ((w * scale).round() as u32, (h * scale).round() as u32);
    let (sw, sh) = (f64::from(w * scale), f64::from(h * scale));
    let picture = |url: &str, prefix: &str| {
        (!url.is_empty()).then(|| {
            art::picture(
                &format!("{prefix}:{dw}x{dh}:{}:{url}", u8::from(dim)),
                url,
                move |image| {
                    let (iw, ih) = (
                        f64::from(image.width().max(1)),
                        f64::from(image.height().max(1)),
                    );
                    let s = (sw / iw).min(sh / ih);
                    let content = [(sw - iw * s) / 2., (sh - ih * s) / 2., iw * s, ih * s];
                    let mut out = art::contain_fill_blink(&image, dw, dh, content);
                    if dim {
                        let (_, d) = art::blink_fit_rects(iw, ih, content, false);
                        for (x, y, p) in out.enumerate_pixels_mut() {
                            let (x, y) = (f64::from(x), f64::from(y));
                            if x >= d[0] && y >= d[1] && x < d[0] + d[2] && y < d[1] + d[3] {
                                let a = f32::from(p.0[3]) / 255.;
                                let out_a = a * 0.5 + 0.5;
                                for c in 0..3 {
                                    p.0[c] = (f32::from(p.0[c]) * a * 0.5 / out_a).round() as u8;
                                }
                                p.0[3] = (out_a * 255.).round() as u8;
                            }
                        }
                    }
                    Made::from(out)
                },
            )
        })
    };
    let full = picture(&item.src, "bp-media-viewer");
    let shown = full.as_ref().and_then(art::Art::ready).or_else(|| {
        thumb_preview
            .then(|| picture(&item.thumb, "bp-media-viewer-thumb"))
            .flatten()
            .as_ref()
            .and_then(art::Art::ready)
    });
    let failed = full.as_ref().is_none_or(art::Art::is_failed);
    let ready = shown.is_some() || failed;
    let el = match shown {
        Some((image, (iw, ih))) => img(ImageSource::Render(image))
            .flex_none()
            .w(px(iw as f32 / scale))
            .h(px(ih as f32 / scale))
            .object_fit(ObjectFit::Fill)
            .into_any_element(),
        None => div().into_any_element(),
    };
    (el, ready)
}

/// The stage's screen actions and the bumpers, plus the sidebar variant's
/// wake on every pad input. Declared every frame; each handler checks that
/// the viewer is the top layer.
fn declare_inputs(layer_id: &str, hooks: Hooks, has_sidebar: bool) {
    use hydra_bp_nav::FocusDirection as D;
    let on_top = {
        let layer_id = layer_id.to_string();
        move || nav::active_layer_id().as_deref() == Some(layer_id.as_str())
    };
    let mut actions = ScreenActions::default();
    let guard = |f: fn(Hooks, &mut Window, &mut App)| {
        let on_top = on_top.clone();
        Some(ScreenActionDefinition::Handler(Handler::new(
            move |window, cx| {
                if on_top() {
                    f(hooks, window, cx);
                }
            },
        )))
    };
    // B: an open quality menu closes first
    actions.press.b = guard(|hooks, window, cx| {
        if hooks.video.is_some_and(|f| f(VideoAction::DismissMenu, cx)) {
            (hooks.access)(cx, &mut |v| v.wake());
            return;
        }
        close(hooks, window, cx)
    });
    if has_sidebar {
        actions.press.y = guard(|hooks, window, cx| toggle_sidebar(hooks, window, cx));
    } else {
        actions.press.x = guard(|hooks, _, cx| {
            if let Some(f) = hooks.video {
                let mut video = false;
                (hooks.access)(cx, &mut |v| video = v.video);
                if video && f(VideoAction::ToggleMute, cx) {
                    (hooks.access)(cx, &mut |v| v.wake());
                }
            }
        });
        // Y: the trailer's quality menu
        actions.press.y = guard(|hooks, _, cx| {
            let mut video = false;
            (hooks.access)(cx, &mut |v| video = v.video);
            if !video {
                return;
            }
            if let Some(f) = hooks.video {
                let was_open = f(VideoAction::IsQualityMenuOpen, cx);
                if f(VideoAction::ToggleQualityMenu, cx) {
                    use crate::big_picture::nav::audio::{Cue, play};
                    play(if was_open { Cue::Back } else { Cue::Select });
                }
            }
            (hooks.access)(cx, &mut |v| v.wake());
        });
        actions.direction.left = guard(|hooks, window, cx| direction(hooks, D::Left, window, cx));
        actions.direction.right = guard(|hooks, window, cx| direction(hooks, D::Right, window, cx));
        actions.direction.up = guard(|hooks, window, cx| direction(hooks, D::Up, window, cx));
        actions.direction.down = guard(|hooks, window, cx| direction(hooks, D::Down, window, cx));
    }
    nav::screen_actions(format!("{layer_id}-stage"), actions);
    for (key, button, delta) in [
        ("lb", PadButton::LeftBumper, -1isize),
        ("rb", PadButton::RightBumper, 1),
    ] {
        let on_top = on_top.clone();
        nav::input::listen(
            format!("{layer_id}-{key}"),
            Listen::Button(button),
            Handler::new(move |window, cx| {
                if !on_top() {
                    return;
                }
                let mut state = (0usize, 0usize, false);
                (hooks.access)(cx, &mut |v| state = (v.index, v.count, v.past_end));
                let (index, count, past_end) = state;
                let next = index as isize + delta;
                let is_past_end = past_end && next == count as isize;
                if (next < 0 || next as usize >= count) && !is_past_end {
                    return;
                }
                navigate(hooks, count, past_end, next, window, cx);
                (hooks.access)(cx, &mut |v| v.hide_chrome());
            }),
        );
    }
    if has_sidebar {
        // the pad inputs that wake the chrome: the D-pad, A and the left stick
        let buttons = [
            ("up", PadButton::DpadUp),
            ("down", PadButton::DpadDown),
            ("left", PadButton::DpadLeft),
            ("right", PadButton::DpadRight),
            ("a", PadButton::A),
        ];
        for (key, button) in buttons {
            let on_top = on_top.clone();
            nav::input::listen(
                format!("{layer_id}-wake-{key}"),
                Listen::Button(button),
                Handler::new(move |_, cx| {
                    if on_top() {
                        (hooks.access)(cx, &mut |v| v.wake());
                    }
                }),
            );
        }
        for (key, dir) in [
            ("up", D::Up),
            ("down", D::Down),
            ("left", D::Left),
            ("right", D::Right),
        ] {
            let on_top = on_top.clone();
            nav::input::listen(
                format!("{layer_id}-wake-stick-{key}"),
                Listen::Stick(nav::input::Stick::Left, dir),
                Handler::new(move |_, cx| {
                    if on_top() {
                        (hooks.access)(cx, &mut |v| v.wake());
                    }
                }),
            );
        }
    }
}

/// Toggles the sidebar: the stage takes the focus when the sidebar goes.
fn toggle_sidebar(hooks: Hooks, window: &mut Window, cx: &mut App) {
    let mut hidden = false;
    (hooks.access)(cx, &mut |v| hidden = v.sidebar_hidden);
    if !hidden && nav::current_focus_id().as_deref() != Some(STAGE_ID) {
        nav::set_focus(STAGE_ID, window);
    }
    (hooks.access)(cx, &mut |v| {
        v.sidebar_hidden = !v.sidebar_hidden;
        v.wake();
    });
    audio::play(audio::Cue::Select);
}

/// The top bar, the side buttons and the footer.
fn render_chrome(
    viewer: &mut Viewer,
    item: &ViewerItem,
    items: &[ViewerItem],
    hooks: Hooks,
    look: ChromeLook,
    window: &mut Window,
) -> AnyElement {
    let ChromeLook {
        width,
        height,
        opacity,
        hidden,
        show_filmstrip,
        show_counter,
        has_sidebar,
        scale,
        now,
    } = look;
    let index = viewer.index;
    let count = items.len();
    let has_previous = index > 0;
    let has_next = index + 1 < count || viewer.past_end;
    let interactive = !hidden;
    let bounds = viewer.chrome_bounds.clone();
    let probe = move |slot: usize| {
        let bounds = bounds.clone();
        gpui::canvas(
            move |b, _, _| {
                let mut all = bounds.get();
                all[slot] = Some(b);
                bounds.set(all);
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    };
    if hidden {
        viewer.chrome_bounds.set([None; 3]);
    }

    // the top bar
    let top = div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .flex()
        .gap(px(16.))
        .pt(px(32.))
        .px(px(48.))
        .pb(px(64.))
        .bg(linear_gradient(
            180.,
            linear_color_stop(rgba8(0, 0, 0, 0.7), 0.),
            linear_color_stop(rgba8(0, 0, 0, 0.), 1.),
        ))
        .opacity(opacity)
        .when(show_counter, |d| {
            d.child(
                div()
                    .flex_none()
                    // baseline-aligned under the 22px title
                    .mt(px(6.))
                    .text_size(px(16.))
                    .line_height(theme::normal_line_height(16.))
                    // tabular numbers
                    .font_features(gpui::FontFeatures(Arc::new(vec![("tnum".into(), 1)])))
                    .text_color(theme::text_secondary())
                    .child(format!("{} / {}", index + 1, count)),
            )
        })
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(22.))
                .line_height(theme::normal_line_height(22.))
                .font_weight(FontWeight::BOLD)
                .text_color(theme::primary())
                .child(SharedString::from(item.alt.clone())),
        );

    // the side buttons
    let side =
        |id: &'static str, glyph: &'static str, badge: &'static str, shown: bool, delta: isize| {
            let button = div()
                .id(id)
                .flex()
                .items_center()
                .justify_center()
                .size(px(64.))
                .flex_none()
                .rounded_full()
                .border_1()
                .border_color(theme::secondary_border())
                .bg(rgba8(0, 0, 0, 0.5))
                .text_color(theme::primary())
                .child(icon(glyph, 32., theme::primary()));
            let button = if interactive && shown {
                button
                    .cursor_pointer()
                    .transitions(|t| {
                        t.bg(crate::big_picture::components::css(150, crate::theme::ease))
                    })
                    .hover(|s| s.bg(theme::secondary_hover()))
                    .on_click(move |_, window, cx| {
                        let mut state = (0usize, 0usize, false);
                        (hooks.access)(cx, &mut |v| state = (v.index, v.count, v.past_end));
                        navigate(
                            hooks,
                            state.1,
                            state.2,
                            state.0 as isize + delta,
                            window,
                            cx,
                        );
                    })
            } else {
                button
            };
            div()
                .absolute()
                .top(px(height / 2. - 49.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(10.))
                .opacity(if shown { opacity } else { 0. })
                .child(button)
                .child(bumper_badge(badge, false))
        };
    let left = side(
        "media-viewer-previous",
        "caret-left-bold",
        "LB",
        has_previous,
        -1,
    )
    .left(px(32.))
    .child(probe(0));
    let right = side("media-viewer-next", "caret-right-bold", "RB", has_next, 1)
        .right(px(32.))
        .child(probe(1));

    // the footer (not for a trailer)
    let footer = (!item.video).then(|| {
        let mut row = div()
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            .flex()
            .gap(px(12.))
            .pt(px(24.))
            .px(px(32.))
            .pb(px(32.))
            .bg(linear_gradient(
                0.,
                linear_color_stop(rgba8(0, 0, 0, 0.75), 0.),
                linear_color_stop(rgba8(0, 0, 0, 0.), 1.),
            ))
            .opacity(opacity)
            .map(|d| {
                if has_sidebar {
                    d.items_start().justify_end()
                } else {
                    d.items_center()
                }
            })
            .child(probe(2));
        if show_filmstrip {
            row = row.child(filmstrip(
                viewer,
                items,
                hooks,
                width,
                interactive,
                scale,
                now,
                window,
            ));
        }
        if has_sidebar {
            let label = tr(if viewer.sidebar_hidden {
                "big_picture.media_viewer_show_sidebar"
            } else {
                "big_picture.media_viewer_hide_sidebar"
            });
            let toggle = footer_button(
                "media-viewer-sidebar-toggle",
                "sidebar-simple-bold",
                30.,
                true,
                interactive,
                move |window, cx| toggle_sidebar(hooks, window, cx),
            );
            row = row.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(10.))
                    .child(with_hover_tooltip(
                        "media-viewer-sidebar-toggle",
                        label,
                        interactive,
                        toggle,
                        window,
                    ))
                    .child(bumper_badge("Y", true)),
            );
        }
        let exit = footer_button(
            "media-viewer-exit",
            "corners-in-bold",
            34.,
            false,
            interactive,
            move |window, cx| close(hooks, window, cx),
        );
        row.child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(10.))
                .child(with_hover_tooltip(
                    "media-viewer-exit",
                    format!("{} (F)", tr("game_details.exit_fullscreen")),
                    interactive,
                    exit,
                    window,
                ))
                .child(bumper_badge("B", true)),
        )
    });

    div()
        .absolute()
        .inset_0()
        .child(top)
        .child(left)
        .child(right)
        .children(footer)
        .into_any_element()
}

/// A hover tooltip on a footer button: shown while the pointer is on the
/// button, 10px above it, centred; 8px 16px padding, 4px corners, the
/// secondary colour, 14px white, one line, with an 8px arrow (a square
/// turned 45deg, 4px below the box); its opacity eases in and out over
/// 150ms.
fn with_hover_tooltip(
    id: &'static str,
    label: impl Into<SharedString>,
    interactive: bool,
    button: gpui::Stateful<gpui::Div>,
    window: &mut Window,
) -> AnyElement {
    use crate::big_picture::components::fx;
    let key = format!("{id}-tooltip");
    let button = fx::track_hover(button, key.clone());
    let hovered = interactive && fx::hovered(&key);
    let level = fx::level(
        &format!("{key}-fade"),
        hovered,
        150.,
        crate::theme::ease_out,
        window,
    );
    let label: SharedString = label.into();
    // the tooltip is drawn last, over the lightbox's sidebar panel too, at
    // the button's place (`hover_tooltips`)
    let anchor = format!("{key}-anchor");
    if level > 0. {
        HOVER_TOOLTIPS.with(|t| t.borrow_mut().push((anchor.clone(), label, level)));
    }
    div()
        .relative()
        .child(button)
        .child(fx::probe(anchor))
        .into_any_element()
}

thread_local! {
    /// The footer tooltips to draw this frame: (anchor key, label, opacity).
    static HOVER_TOOLTIPS: std::cell::RefCell<Vec<(String, SharedString, f32)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// The footer's hover tooltips, drawn after everything in the viewer, each
/// 10px above its button and centred on it.
fn hover_tooltips(viewport_h: f32) -> Vec<AnyElement> {
    use crate::big_picture::components::fx;
    HOVER_TOOLTIPS
        .with(|t| std::mem::take(&mut *t.borrow_mut()))
        .into_iter()
        .filter_map(|(anchor, label, level)| {
            let bounds = fx::bounds(&anchor)?;
            let (x, y, w) = (
                f32::from(bounds.origin.x),
                f32::from(bounds.origin.y),
                f32::from(bounds.size.width),
            );
            Some(tooltip_box(label, level, x, w, viewport_h - y))
        })
        .collect()
}

fn tooltip_box(label: SharedString, level: f32, x: f32, w: f32, from_bottom: f32) -> AnyElement {
    let tooltip = Some(()).map(|_| {
        let secondary = theme::secondary();
        // centred on the button through a box wider than any label
        div()
            .absolute()
            .left(px(x - 300.))
            .w(px(w + 600.))
            .bottom(px(from_bottom + 10.))
            .flex()
            .justify_center()
            .opacity(level)
            // the arrow overlaps the box: fade them as one picture
            .opacity_group()
            .child(
                div()
                    .relative()
                    .px(px(theme::spacing(4.)))
                    .py(px(theme::spacing(2.)))
                    .rounded(px(theme::SPACING_UNIT))
                    .bg(secondary)
                    .text_color(white(1.))
                    .text_size(px(14.))
                    .line_height(theme::normal_line_height(14.))
                    .whitespace_nowrap()
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .bottom(px(-4.))
                            .flex()
                            .justify_center()
                            .child(
                                div()
                                    .size(px(8.))
                                    .bg(secondary)
                                    .transform(gpui::ElementTransform::rotate_degrees(45.)),
                            ),
                    )
                    .child(label),
            )
    });
    div()
        .absolute()
        .inset_0()
        .children(tooltip)
        .into_any_element()
}

/// The fullscreen button's look at 72px: no background until hovered, the
/// icon in the muted colour with its two drop shadows.
fn footer_button(
    id: &'static str,
    glyph: &'static str,
    size: f32,
    mirrored: bool,
    interactive: bool,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> gpui::Stateful<gpui::Div> {
    let muted = rgba8(MUTED.0, MUTED.1, MUTED.2, 1.);
    let glyph_el = |color: gpui::Rgba| {
        let el = icon(glyph, size, color);
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .when(mirrored, |d| {
                d.transform(gpui::ElementTransform::scale_xy(-1., 1.))
            })
            .child(el)
    };
    // two drop shadows, 0 1px 3px rgba(0,0,0,.8) and 0 0 8px rgba(0,0,0,.45):
    // the blur radius is twice the standard deviation
    let shadows = div()
        .absolute()
        .inset_0()
        .child(glyph_el(rgba8(0, 0, 0, 0.45)).blur(px(4.)))
        .child(glyph_el(rgba8(0, 0, 0, 0.8)).top(px(1.)).blur(px(1.5)));
    let button = div()
        .id(id)
        .relative()
        .flex_none()
        .size(px(72.))
        .rounded(px(6.))
        .child(shadows)
        .child(glyph_el(muted));
    if interactive {
        button
            .cursor_pointer()
            .transitions(|t| t.bg(crate::big_picture::components::css(150, crate::theme::ease)))
            .hover(|s| s.bg(white(0.1)))
            .on_click(move |_, window, cx| on_click(window, cx))
    } else {
        button
    }
}

/// A press on the filmstrip.
#[derive(Clone, Copy)]
struct StripDrag {
    start_x: f32,
    start_scroll: f32,
    last_x: f32,
    last_time: Instant,
    /// px per ms
    velocity: f32,
    moved: bool,
}

/// The drag threshold, the momentum's decay, its release window and its
/// minimum velocity.
const DRAG_THRESHOLD_PX: f32 = 5.;
const MOMENTUM_DECAY: f32 = 0.92;
const MOMENTUM_RELEASE_WINDOW_MS: f32 = 80.;
const MOMENTUM_MIN_VELOCITY: f32 = 0.5;
/// One frame's step of the momentum.
const MOMENTUM_FRAME_MS: f32 = 1000. / 60.;

/// The pointer moved: past the 5px threshold the strip follows the
/// pointer (clamped to its scroll range).
fn strip_drag_move(v: &mut Viewer, x: f32, now: Instant) {
    let Some(drag) = v.strip_drag.as_mut() else {
        return;
    };
    let delta = x - drag.start_x;
    if !drag.moved {
        if delta.abs() < DRAG_THRESHOLD_PX {
            return;
        }
        drag.moved = true;
    }
    let elapsed = (now.saturating_duration_since(drag.last_time).as_secs_f32() * 1000.).max(1.);
    drag.velocity = (x - drag.last_x) / elapsed;
    drag.last_x = x;
    drag.last_time = now;
    let scroll = (drag.start_scroll - delta).clamp(0., v.strip_max);
    v.filmstrip.jump(scroll);
}

/// The pointer was released: after a drag, the momentum (`velocity * 16`
/// px a frame, decaying by 0.92) unless the pointer rested 80ms first.
fn strip_drag_end(v: &mut Viewer, now: Instant) {
    let Some(drag) = v.strip_drag.take() else {
        return;
    };
    if !drag.moved {
        return;
    }
    let rested = now.saturating_duration_since(drag.last_time).as_secs_f32() * 1000.
        > MOMENTUM_RELEASE_WINDOW_MS;
    let velocity = if rested { 0. } else { drag.velocity * 16. };
    if velocity.abs() >= MOMENTUM_MIN_VELOCITY {
        v.strip_momentum = Some((velocity, now));
    }
}

/// The filmstrip: the thumbnails, the active one centred with a smooth
/// scroll; a press and drag scrolls it (with its momentum), and the click
/// that ends a drag opens nothing.
#[allow(clippy::too_many_arguments)]
fn filmstrip(
    viewer: &mut Viewer,
    items: &[ViewerItem],
    hooks: Hooks,
    width: f32,
    interactive: bool,
    scale: f32,
    now: Instant,
    window: &mut Window,
) -> AnyElement {
    // the strip's width: the footer's padding, the gap and the 72px exit
    let strip_w = (width - 64. - THUMB_GAP - 72.).max(0.);
    let count = items.len();
    let content = count as f32 * THUMB_W + count.saturating_sub(1) as f32 * THUMB_GAP;
    let max_scroll = (content - strip_w).max(0.);
    // the thumbnail's left less half the room around it (the 2px borders
    // left out); the scroll clamps
    let target = (viewer.index as f32 * (THUMB_W + THUMB_GAP)
        - (strip_w.floor() - (THUMB_W - 4.)) / 2.)
        .clamp(0., max_scroll);
    if viewer.filmstrip_for != Some(viewer.index) {
        viewer.filmstrip_for = Some(viewer.index);
        viewer.strip_momentum = None;
        viewer.filmstrip.set(target, now);
    }
    viewer.strip_max = max_scroll;
    // the momentum's frames since the last draw
    if let Some((mut velocity, mut at)) = viewer.strip_momentum {
        let mut scroll = viewer.filmstrip.value(now);
        while now.saturating_duration_since(at).as_secs_f32() * 1000. >= MOMENTUM_FRAME_MS {
            scroll = (scroll - velocity).clamp(0., max_scroll);
            velocity *= MOMENTUM_DECAY;
            at += Duration::from_secs_f32(MOMENTUM_FRAME_MS / 1000.);
            if velocity.abs() < MOMENTUM_MIN_VELOCITY {
                break;
            }
        }
        viewer.filmstrip.jump(scroll);
        viewer.strip_momentum = (velocity.abs() >= MOMENTUM_MIN_VELOCITY).then_some((velocity, at));
        window.request_animation_frame();
    }
    let scroll = viewer.filmstrip.value(now);
    if viewer.filmstrip.running(now) {
        window.request_animation_frame();
    }
    // while dragging: grabbing, no thumbnail hover
    let dragging = viewer.strip_drag.is_some_and(|d| d.moved);
    // centred while they all fit
    let lead = ((strip_w - content) / 2.).max(0.);
    let (tw, th) = (
        ((THUMB_W - 4.) * scale).round() as u32,
        ((THUMB_H - 4.) * scale).round() as u32,
    );
    let mut thumbs = Vec::new();
    for (i, media) in items.iter().enumerate() {
        let x = lead + i as f32 * (THUMB_W + THUMB_GAP) - scroll;
        if x + THUMB_W < 0. || x > strip_w {
            continue;
        }
        let active = i == viewer.index;
        let url = if media.thumb.is_empty() {
            &media.src
        } else {
            &media.thumb
        };
        let picture = (!url.is_empty()).then(|| {
            art::picture(
                &format!("bp-media-thumb:{tw}x{th}:{url}"),
                url,
                move |image| Made::from(art::cover_fill(&image, tw, th)),
            )
        });
        let mut thumb = div()
            .id(("media-viewer-thumbnail", i))
            .absolute()
            .left(px(x))
            .top_0()
            .w(px(THUMB_W))
            .h(px(THUMB_H))
            .overflow_hidden()
            .border(px(2.))
            .rounded(px(8.))
            .bg(theme::surface())
            .border_color(if active {
                theme::primary()
            } else {
                white(0.25)
            })
            .opacity(if active { 1. } else { 0.8 })
            .children(picture.as_ref().and_then(art::Art::image).map(|image| {
                img(ImageSource::Render(image))
                    .size_full()
                    .rounded(px(6.))
                    .object_fit(ObjectFit::Fill)
            }))
            .when(media.video, |d| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            div()
                                .size(px(28.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .bg(rgba8(0, 0, 0, 0.6))
                                .child(icon("play-fill", 14., white(1.))),
                        ),
                )
            });
        if interactive {
            thumb = thumb
                .cursor_pointer()
                .transitions(|t| {
                    t.opacity(crate::big_picture::components::css(200, crate::theme::ease))
                        .border_color(crate::big_picture::components::css(200, crate::theme::ease))
                })
                .when(!active && !dragging, |d| {
                    d.hover(|s| s.opacity(1.).border_color(white(0.6)))
                })
                .on_click(move |_, window, cx| {
                    // the release that ends a drag opens
                    // nothing
                    let mut state = (0usize, false, false);
                    (hooks.access)(cx, &mut |v| {
                        state = (v.count, v.past_end, v.strip_drag.is_some_and(|d| d.moved))
                    });
                    if !state.2 {
                        navigate(hooks, state.0, state.1, i as isize, window, cx);
                    }
                });
        }
        thumbs.push(thumb.into_any_element());
    }
    div()
        .id("media-viewer-filmstrip")
        .relative()
        .flex_1()
        .min_w_0()
        .h(px(THUMB_H))
        .overflow_hidden()
        .when(dragging, |d| d.cursor(gpui::CursorStyle::ClosedHand))
        .when(interactive, |d| {
            d.on_mouse_down(gpui::MouseButton::Left, move |e, _, cx| {
                let (x, now) = (f32::from(e.position.x), Instant::now());
                (hooks.access)(cx, &mut |v| {
                    v.strip_momentum = None;
                    let scroll = v.filmstrip.value(now);
                    v.filmstrip.jump(scroll);
                    v.strip_drag = Some(StripDrag {
                        start_x: x,
                        start_scroll: scroll,
                        last_x: x,
                        last_time: now,
                        velocity: 0.,
                        moved: false,
                    });
                });
            })
            .on_mouse_move(move |e, _, cx| {
                if e.pressed_button != Some(gpui::MouseButton::Left) {
                    return;
                }
                let (x, now) = (f32::from(e.position.x), Instant::now());
                (hooks.access)(cx, &mut |v| strip_drag_move(v, x, now));
            })
            // pointer capture: a release anywhere ends the drag
            .on_mouse_up(gpui::MouseButton::Left, move |_, _, cx| {
                let now = Instant::now();
                (hooks.access)(cx, &mut |v| strip_drag_end(v, now));
            })
            .on_mouse_up_out(gpui::MouseButton::Left, move |_, _, cx| {
                let now = Instant::now();
                (hooks.access)(cx, &mut |v| strip_drag_end(v, now));
            })
        })
        .children(thumbs)
        .into_any_element()
}
