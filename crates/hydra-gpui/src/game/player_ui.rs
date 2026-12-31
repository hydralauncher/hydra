//! The trailer's chrome: the seek bar (buffered range, hover range, a knob
//! that grows while hovered or scrubbing, the time stamp above the
//! pointer), play/pause, mute with the volume slider that opens on hover,
//! the time, the quality menu, fullscreen; the big play button, the spinner,
//! and the flash / seek / volume indicators. The controls hide 2.5s after
//! the last pointer activity while playing, unless something holds them.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Bounds, BoxShadow, Context, FontWeight, InteractiveElement, IntoElement,
    MotionDurationExt, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement,
    Pixels, SharedString, StatefulInteractiveElement, Styled, Transformation, Window, canvas, div,
    linear_color_stop, linear_gradient, millis, prelude::*, px, radians, svg,
};

use super::GamePage;
use crate::app::tr;
use crate::assets::icon;
use crate::theme::{self, Tween, black, ease, hex, white};

/// ease-out-quint
fn ease_out_quint(t: f32) -> f32 {
    theme::cubic_bezier(0.22, 1.0, 0.36, 1.0, t)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Variant {
    Inline,
    Viewer,
    Fullscreen,
}

struct Metrics {
    button: f32,
    icon: f32,
    pad_top: f32,
    pad_side: f32,
    pad_bottom: f32,
    big_play: f32,
    flash: f32,
    seek: f32,
    fs_button: f32,
    fs_icon: f32,
}

fn metrics(v: Variant) -> Metrics {
    match v {
        Variant::Inline => Metrics {
            button: 32.,
            icon: 20.,
            pad_top: 32.,
            pad_side: 8.,
            pad_bottom: 4.,
            big_play: 56.,
            flash: 52.,
            seek: 64.,
            fs_button: 36.,
            fs_icon: 24.,
        },
        Variant::Viewer => Metrics {
            button: 36.,
            icon: 20.,
            pad_top: 40.,
            pad_side: 16.,
            pad_bottom: 8.,
            big_play: 72.,
            flash: 64.,
            seek: 80.,
            fs_button: 40.,
            fs_icon: 26.,
        },
        Variant::Fullscreen => Metrics {
            button: 48.,
            icon: 26.,
            pad_top: 64.,
            pad_side: 32.,
            pad_bottom: 16.,
            big_play: 72.,
            flash: 64.,
            seek: 104.,
            fs_button: 52.,
            fs_icon: 34.,
        },
    }
}

struct SeekBadge {
    dir: i32,
    amount: u32,
    /// When the latest step landed (the arrows' 800ms pulse restarts).
    at: Instant,
    shown: Tween,
}

const CONTROLS_IDLE: Duration = Duration::from_millis(2500);
const JUST_AFTER: Duration = Duration::from_millis(1);
const VOLUME_BADGE: Duration = Duration::from_millis(700);

/// The chrome's own state (one trailer plays at a time).
pub struct Chrome {
    pub quality_open: bool,
    /// The focused option while the menu was opened from a controller;
    /// None for the mouse.
    pub quality_focus: Option<usize>,
    quality_in: Tween,
    gear: Tween,
    pub scrubbing: bool,
    scrub_ratio: f32,
    hover_ratio: Option<f32>,
    preview_pending: bool,
    expand: Tween,
    volume_hover: bool,
    volume_open: Tween,
    /// The volume slider's opacity (0.2s ease, its width eases with
    /// volume_open)
    volume_fade: Tween,
    pub adjusting_volume: bool,
    flash: Option<(Instant, bool)>,
    seek: Option<SeekBadge>,
    volume_badge: Tween,
    volume_badge_at: Option<Instant>,
    volume_pulse: Option<Instant>,
    big_play_hover: Tween,
    controls: Tween,
    /// When the spinner appeared: its spin runs from there, whatever the
    /// pointer does.
    spinner_since: Option<Instant>,
    /// The pointer is over the controls bar: no idle timer runs, so the bar
    /// stays while the pointer rests on it.
    pub over_controls: bool,
    pub last_activity: Instant,
    alarm: crate::pace::Alarm,
    progress: Rc<Cell<Option<Bounds<Pixels>>>>,
    slider: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl Default for Chrome {
    fn default() -> Self {
        Chrome {
            quality_open: false,
            quality_focus: None,
            quality_in: Tween::new(0.0, 180.0, ease_out_quint),
            gear: Tween::new(0.0, 300.0, ease_out_quint),
            scrubbing: false,
            scrub_ratio: 0.0,
            hover_ratio: None,
            preview_pending: false,
            expand: Tween::new(0.0, 150.0, ease),
            volume_hover: false,
            volume_open: Tween::new(0.0, 200.0, ease_out_quint),
            volume_fade: Tween::new(0.0, 200.0, ease),
            adjusting_volume: false,
            flash: None,
            seek: None,
            volume_badge: Tween::new(0.0, 250.0, ease),
            volume_badge_at: None,
            volume_pulse: None,
            big_play_hover: Tween::new(0.0, 200.0, ease_out_quint),
            controls: Tween::new(1.0, 300.0, ease),
            spinner_since: None,
            over_controls: false,
            last_activity: Instant::now(),
            alarm: Default::default(),
            progress: Default::default(),
            slider: Default::default(),
        }
    }
}

/// The player and its chrome, borrowed from the view that keeps them.
pub struct Parts<'a> {
    pub player: Option<&'a mut super::media::Player>,
    pub chrome: &'a mut Chrome,
}

/// The view that keeps the player and its chrome: the main window's game
/// page, or Big Picture's window (its media viewer borrows the carousel's
/// player in the viewer variant).
pub trait Host: 'static + Sized {
    fn parts(&mut self) -> Parts<'_>;
    /// The chrome's fullscreen button.
    fn toggle_video_fullscreen(&mut self, variant: Variant, now: Instant);
    /// The pointer entered or left the controls bar.
    fn controls_hovered(&mut self, _hovered: bool, _now: Instant) {}
    fn note_press(&mut self) {}
    fn take_activating_press(&mut self) -> bool {
        false
    }
}

impl Host for GamePage {
    fn parts(&mut self) -> Parts<'_> {
        Parts {
            player: self.player.as_mut(),
            chrome: &mut self.chrome,
        }
    }

    fn toggle_video_fullscreen(&mut self, variant: Variant, now: Instant) {
        GamePage::toggle_video_fullscreen(self, variant, now);
    }

    fn controls_hovered(&mut self, hovered: bool, now: Instant) {
        if let Some(lb) = self.lightbox.as_mut() {
            lb.set_over_chrome(2, hovered, now);
        }
    }

    fn note_press(&mut self) {
        self.activating_press = self.press_activates_trailer();
    }

    fn take_activating_press(&mut self) -> bool {
        std::mem::take(&mut self.activating_press)
    }
}

/// [`on_move`] for any host: scrubbing or dragging the volume.
pub fn drag_move(parts: Parts, x: Pixels) -> bool {
    let chrome = parts.chrome;
    if chrome.scrubbing {
        chrome.scrub_ratio = ratio_at(chrome.progress.get(), x);
        true
    } else if chrome.adjusting_volume {
        let v = ratio_at(chrome.slider.get(), x);
        if let Some(p) = parts.player {
            p.set_volume(v);
        }
        true
    } else {
        false
    }
}

/// [`on_up`] for any host.
pub fn drag_up(parts: Parts) -> bool {
    let chrome = parts.chrome;
    let mut changed = false;
    if chrome.scrubbing {
        chrome.scrubbing = false;
        let ratio = chrome.scrub_ratio as f64;
        if let Some(p) = parts.player {
            p.seek(ratio * p.duration);
            p.ended = false;
        }
        changed = true;
    }
    if chrome.adjusting_volume {
        chrome.adjusting_volume = false;
        changed = true;
    }
    changed
}

/// "Couldn't play this video" (also under Big Picture's carousel play button).
pub fn failed_label(text_size: f32) -> gpui::Div {
    div()
        .px(px(text_size))
        .py(px(text_size / 2.))
        .rounded(px(text_size / 2.))
        .bg(black(0.7))
        .text_center()
        .text_size(px(text_size))
        .text_color(white(1.0))
        .child(crate::app::tr("game_details.video_failed"))
}

pub fn format_time(t: f64) -> String {
    let total = t.max(0.0).floor() as u64;
    format!("{}:{:02}", total / 60, total % 60)
}

/// The viewer's chrome stays up for a trailer that holds it (paused after
/// playing, ended, a menu open, scrubbing, the volume, a preview).
pub(super) fn viewer_holds(chrome: &Chrome, p: &super::media::Player) -> bool {
    chrome.holds(p.playing && !p.ended, p.ended, p.started)
}

impl Chrome {
    /// Nothing over the video moves with playback: the controls (progress
    /// bar, time) have faded out and no flash, seek or volume badge shows.
    /// A new frame then changes only the video, so the page need not render
    /// (`GamePage::video_vsync` presents the last scene again).
    pub fn still_over_video(&self, now: Instant) -> bool {
        self.controls.value(now) <= 0.001
            && self.controls.target() <= 0.0
            && !self.scrubbing
            && self.seek.is_none()
            && self.volume_badge.value(now) <= 0.001
            && self
                .flash
                .is_none_or(|(at, _)| now.duration_since(at) > Duration::from_millis(700))
    }

    /// Anything that keeps the chrome up.
    fn holds(&self, playing: bool, ended: bool, has_played: bool) -> bool {
        (!playing && has_played)
            || ended
            || self.quality_open
            || self.scrubbing
            || self.adjusting_volume
            || self.hover_ratio.is_some()
    }

    pub fn wake(&mut self) {
        self.last_activity = Instant::now();
    }

    pub fn running(&self, now: Instant) -> bool {
        self.quality_in.running(now)
            || self.gear.running(now)
            || self.expand.running(now)
            || self.volume_open.running(now)
            || self.volume_fade.running(now)
            || self.volume_badge.running(now)
            || self.big_play_hover.running(now)
            || self.controls.running(now)
            || self.spinner_since.is_some()
            || self.preview_pending
            || self
                .flash
                .is_some_and(|(at, _)| now.duration_since(at) < Duration::from_millis(600))
            || self.seek.as_ref().is_some_and(|s| {
                s.shown.running(now) || now.duration_since(s.at) < Duration::from_millis(800)
            })
            || self
                .volume_pulse
                .is_some_and(|at| now.duration_since(at) < Duration::from_millis(200))
    }

    fn next_expiry(&self, now: Instant) -> Option<Instant> {
        let idle = (!self.over_controls).then(|| self.last_activity + CONTROLS_IDLE + JUST_AFTER);
        let badge = self
            .volume_badge_at
            .map(|at| at + VOLUME_BADGE + JUST_AFTER);
        [idle, badge]
            .into_iter()
            .flatten()
            .filter(|at| *at > now)
            .min()
    }

    pub fn flash(&mut self, shows_play: bool) {
        self.flash = Some((Instant::now(), shows_play));
    }

    pub fn show_volume(&mut self) {
        let now = Instant::now();
        self.volume_badge.set(1.0, now);
        self.volume_badge_at = Some(now);
        self.volume_pulse = Some(now);
    }

    pub fn show_seek(&mut self, seconds: f64) {
        let now = Instant::now();
        let dir = if seconds < 0.0 { -1 } else { 1 };
        let step = seconds.abs().round() as u32;
        match self.seek.as_mut() {
            Some(s) if s.dir == dir && s.shown.target() > 0.5 => {
                s.amount += step;
                s.at = now;
            }
            _ => {
                let mut shown = Tween::new(0.0, 250.0, theme::ease_out);
                shown.set(1.0, now);
                self.seek = Some(SeekBadge {
                    dir,
                    amount: step,
                    at: now,
                    shown,
                });
            }
        }
    }

    /// The indicators fade out 700ms after their last update.
    fn expire(&mut self, now: Instant) {
        if let Some(s) = self.seek.as_mut()
            && s.shown.target() > 0.5
            && now.duration_since(s.at) > Duration::from_millis(700)
        {
            s.shown = Tween::new(s.shown.value(now), 300.0, ease);
            s.shown.set(0.0, now);
        }
        if self
            .seek
            .as_ref()
            .is_some_and(|s| s.shown.target() < 0.5 && !s.shown.running(now))
        {
            self.seek = None;
        }
        if let Some(at) = self.volume_badge_at
            && now.duration_since(at) > VOLUME_BADGE
            && self.volume_badge.target() > 0.5
        {
            self.volume_badge = Tween::new(self.volume_badge.value(now), 300.0, ease);
            self.volume_badge.set(0.0, now);
        }
    }
}

fn ratio_at(bounds: Option<Bounds<Pixels>>, x: Pixels) -> f32 {
    bounds
        .map(|b| (f32::from(x - b.origin.x) / f32::from(b.size.width).max(1.0)).clamp(0.0, 1.0))
        .unwrap_or(0.0)
}

/// Page-level pointer moves while scrubbing or dragging the volume.
pub fn on_move(
    page: &mut GamePage,
    ev: &MouseMoveEvent,
    _: &mut Window,
    cx: &mut Context<GamePage>,
) {
    let chrome = &mut page.chrome;
    if chrome.scrubbing {
        chrome.scrub_ratio = ratio_at(chrome.progress.get(), ev.position.x);
        cx.notify();
    } else if chrome.adjusting_volume {
        let v = ratio_at(chrome.slider.get(), ev.position.x);
        if let Some(p) = page.player.as_mut() {
            p.set_volume(v);
        }
        cx.notify();
    }
}

pub fn on_up(page: &mut GamePage, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<GamePage>) {
    let chrome = &mut page.chrome;
    if chrome.scrubbing {
        chrome.scrubbing = false;
        let ratio = chrome.scrub_ratio as f64;
        if let Some(p) = page.player.as_mut() {
            p.seek(ratio * p.duration);
            p.ended = false;
        }
        cx.notify();
    }
    if chrome.adjusting_volume {
        chrome.adjusting_volume = false;
        cx.notify();
    }
}

/// One entry of the quality menu: an HLS rendition (0 = Auto) or a
/// progressive file.
#[derive(Clone, Copy, PartialEq)]
enum Pick {
    Level(u32),
    Source(usize),
}

/// The quality menu's options: with two or more HLS renditions, Auto ("Auto (720p)"
/// while it plays one) and each height; else the progressive files when
/// there are two; else none, and the gear isn't shown.
fn quality_options(p: &super::media::Player) -> Vec<(Pick, SharedString, bool)> {
    if p.levels.len() > 1 {
        let auto = if p.quality == 0 && p.active_height > 0 {
            format!(
                "{} ({}p)",
                tr("game_details.video_quality_auto"),
                p.active_height
            )
        } else {
            tr("game_details.video_quality_auto").to_string()
        };
        std::iter::once((Pick::Level(0), auto.into(), p.quality == 0))
            .chain(
                p.levels
                    .iter()
                    .map(|h| (Pick::Level(*h), format!("{h}p").into(), p.quality == *h)),
            )
            .collect()
    } else if p.sources.len() > 1 {
        p.sources
            .iter()
            .enumerate()
            .map(|(i, (label, _))| (Pick::Source(i), label.clone(), p.source_index == i))
            .collect()
    } else {
        Vec::new()
    }
}

/// W A S D are the arrows for the gallery's and the viewer's media keys.
pub fn resolve_media_key(key: &str) -> &str {
    match key {
        "w" => "up",
        "a" => "left",
        "s" => "down",
        "d" => "right",
        other => other,
    }
}

/// A controller's Y: closes an open quality menu, else opens it with the
/// focus on the selected option; false when there is nothing to choose.
pub fn toggle_quality_menu(parts: Parts) -> bool {
    let chrome = parts.chrome;
    if chrome.quality_open {
        chrome.quality_open = false;
        return true;
    }
    let Some(player) = parts.player else {
        return false;
    };
    let options = quality_options(player);
    if options.is_empty() {
        return false;
    }
    chrome.quality_focus = Some(options.iter().position(|o| o.2).unwrap_or(0));
    chrome.quality_open = true;
    chrome.quality_in.jump(0.0);
    chrome.quality_in.set(1.0, Instant::now());
    true
}

pub fn quality_menu_open(chrome: &Chrome) -> bool {
    chrome.quality_open
}

/// Moves the menu's focus by `delta`, clamped to the options.
pub fn move_quality_focus(parts: Parts, delta: isize) {
    let Some(player) = parts.player else { return };
    let count = quality_options(player).len();
    if count == 0 {
        return;
    }
    let current = parts.chrome.quality_focus.unwrap_or(0) as isize;
    parts.chrome.quality_focus = Some((current + delta).clamp(0, count as isize - 1) as usize);
}

/// Picks the focused option (the menu closes, as a click on it does).
pub fn select_focused_quality(parts: Parts) {
    let Some(player) = parts.player else { return };
    let options = quality_options(player);
    let Some((pick, _, _)) = parts.chrome.quality_focus.and_then(|i| options.get(i)) else {
        return;
    };
    match *pick {
        Pick::Level(height) => player.set_quality(height),
        Pick::Source(index) => player.select_source(index),
    }
    parts.chrome.quality_open = false;
}

/// [`dismiss_menu`] for any host.
pub fn dismiss_quality(chrome: &mut Chrome) -> bool {
    if !chrome.quality_open {
        return false;
    }
    chrome.quality_open = false;
    true
}

/// Escape closes an open quality menu before anything else.
pub fn dismiss_menu(page: &mut GamePage) -> bool {
    if !page.chrome.quality_open {
        return false;
    }
    page.chrome.quality_open = false;
    true
}

/// The lightbox's media keys for a video item.
/// Returns true when the key was used.
pub fn on_key(page: &mut GamePage, key: &str, shift: bool) -> bool {
    let Some(p) = page.player.as_mut() else {
        return false;
    };
    let chrome = &mut page.chrome;
    match key {
        "space" | "k" => {
            if p.playing && !p.ended {
                p.pause();
            } else {
                p.play();
            }
            chrome.flash(p.playing);
        }
        "m" => {
            p.toggle_mute();
            chrome.show_volume();
        }
        // seeks: nothing until the video knows its duration (a trailer
        // that hasn't been played has no source yet), though the key is
        // still taken
        "left" | "right" if !shift => {
            if p.duration > 0.0 {
                let step = if key == "left" { -5.0 } else { 5.0 };
                p.seek(p.time + step);
                chrome.show_seek(step);
            }
        }
        "up" | "down" => {
            let step = if key == "up" { 0.05 } else { -0.05 };
            let level = p.level();
            p.set_volume(level + step);
            chrome.show_volume();
        }
        "home" if p.duration > 0.0 => p.seek(0.0),
        "end" if p.duration > 0.0 => p.seek(p.duration),
        "home" | "end" => {}
        _ => return false,
    }
    chrome.wake();
    true
}

fn control_button(
    id: impl Into<gpui::ElementId>,
    glyph: &'static str,
    size: f32,
    icon_size: f32,
    rotation: f32,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .size(px(size))
        .flex_none()
        .rounded(px(6.))
        .bg(white(0.0))
        .transitions(|t| t.bg(millis(150).with_easing(ease)))
        .hover(|s| s.bg(white(0.1)))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            svg()
                .path(icon(glyph))
                .size(px(icon_size))
                .text_color(hex(0xffffff))
                .with_transformation(Transformation::rotate(radians(rotation))),
        )
}

fn speaker(level: f32) -> &'static str {
    if level == 0.0 {
        "speaker-x"
    } else if level < 0.5 {
        "speaker-low"
    } else {
        "speaker-high"
    }
}

/// The chrome over a playing item. `hovered`: the pointer is over the
/// player (inline) or the viewer; `on_fullscreen` toggles fullscreen.
pub fn render(
    page: &mut GamePage,
    variant: Variant,
    hovered: bool,
    poster: Option<std::sync::Arc<gpui::RenderImage>>,
    now: Instant,
    cx: &mut Context<GamePage>,
) -> Option<AnyElement> {
    let _ = poster;
    render_parts(page.parts(), variant, hovered, now, cx)
}

/// [`render`] for any [`Host`], given its parts.
pub fn render_parts<H: Host>(
    page: Parts,
    variant: Variant,
    hovered: bool,
    now: Instant,
    cx: &mut Context<H>,
) -> Option<AnyElement> {
    let mut page = page;
    page.chrome.expire(now);
    let p = page.player.as_ref()?;
    let (playing, ended, started) = (p.playing && !p.ended, p.ended, p.started);
    let (time, duration, buffered) = (p.time, p.duration.max(0.001), p.buffered_to);
    let level = p.level();
    let (waiting, failed) = (p.waiting, p.failed);
    let quality_options = quality_options(p);
    let quality_open = page.chrome.quality_open;
    let frame_size = p.frame_size;
    let m = metrics(variant);
    // the seek preview: the storyboard frame under the pointer (or the scrub)
    let preview_ratio = if page.chrome.scrubbing {
        Some(page.chrome.scrub_ratio)
    } else {
        page.chrome.hover_ratio
    };
    if let Some(player) = page.player.as_mut() {
        player.point(preview_ratio.map(f64::from));
    }
    let preview =
        preview_ratio.and_then(|r| page.player.as_mut().and_then(|p| p.preview(f64::from(r))));
    let preview_pending = preview_ratio.is_some_and(|r| {
        page.player
            .as_ref()
            .is_some_and(|p| p.preview_pending(f64::from(r)))
    });
    let chrome = &mut page.chrome;
    chrome.preview_pending = preview_pending;
    // no idle timer while the pointer is over the bar
    let idle = !chrome.over_controls && now.duration_since(chrome.last_activity) > CONTROLS_IDLE;
    let expiry = chrome.next_expiry(now);
    chrome.alarm.set(expiry, now, cx);
    let hold = chrome.holds(playing, ended, started);
    let hidden = !hold && (!hovered || idle);
    chrome.controls.set(if hidden { 0.0 } else { 1.0 }, now);
    let shown = chrome.controls.value(now);
    chrome.expand.set(
        if chrome.hover_ratio.is_some() || chrome.scrubbing {
            1.0
        } else {
            0.0
        },
        now,
    );
    let expand = chrome.expand.value(now);
    let volume_target = if chrome.volume_hover || chrome.adjusting_volume {
        1.0
    } else {
        0.0
    };
    chrome.volume_open.set(volume_target, now);
    chrome.volume_fade.set(volume_target, now);
    let volume_open = chrome.volume_open.value(now);
    let volume_fade = chrome.volume_fade.value(now);
    chrome
        .gear
        .set(if chrome.quality_open { 1.0 } else { 0.0 }, now);
    let gear = chrome.gear.value(now);
    let played = if chrome.scrubbing {
        chrome.scrub_ratio
    } else {
        (time / duration) as f32
    }
    .clamp(0.0, 1.0);
    let buffered_ratio = (buffered / duration).clamp(0.0, 1.0) as f32;
    let hover_ratio = chrome.hover_ratio;
    let stamp_ratio = if chrome.scrubbing {
        Some(chrome.scrub_ratio)
    } else {
        hover_ratio
    };
    let show_big_play =
        !chrome.scrubbing && (!started || failed || (variant != Variant::Inline && ended));
    let show_spinner = started && !show_big_play && waiting;

    let mut layers: Vec<AnyElement> = Vec::new();

    // ---- spinner (0.8s linear, endless, from when it appears)
    if show_spinner {
        let since = *chrome.spinner_since.get_or_insert(now);
        let turn = now.duration_since(since).as_secs_f32().rem_euclid(0.8) / 0.8;
        layers.push(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(spinner_ring(40.0, turn * std::f32::consts::TAU))
                .into_any_element(),
        );
    } else {
        chrome.spinner_since = None;
    }

    // ---- the big play button (before the first play, after the stream broke, and after the
    // end in the viewer)
    if show_big_play {
        let hover_t = chrome.big_play_hover.value(now);
        let size = m.big_play * (1.0 + 0.08 * hover_t);
        layers.push(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .id("video-big-play")
                        .size(px(size))
                        .rounded_full()
                        .border_1()
                        .border_color(white(0.15))
                        .bg(black(0.55 + 0.15 * hover_t))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .on_hover(cx.listener(|host: &mut H, h: &bool, _, cx| {
                            let mut page = host.parts();
                            page.chrome
                                .big_play_hover
                                .set(if *h { 1.0 } else { 0.0 }, Instant::now());
                            cx.notify();
                        }))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(|host: &mut H, _, _, cx| {
                            let mut page = host.parts();
                            // play: starts (loads) it, then the flash
                            if let Some(p) = page.player.as_mut() {
                                p.play();
                                page.chrome.flash(true);
                            }
                            cx.notify();
                        }))
                        .child(
                            svg()
                                .path(icon("play-fill"))
                                .size(px(30.))
                                .ml(px(4.))
                                .text_color(hex(0xffffff)),
                        ),
                )
                .into_any_element(),
        );
    }

    if show_big_play && failed {
        layers.push(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(gpui::relative(0.5))
                .mb(px(m.big_play / 2. + 12.))
                .flex()
                .justify_center()
                .child(failed_label(theme::HINT_SIZE).max_w(gpui::relative(0.9)))
                .into_any_element(),
        );
    }

    // ---- the play/pause flash (0.6s ease-out: opacity 1 -> 0, scale 1 ->
    // 1.5)
    if let Some((at, shows_play)) = chrome.flash
        && !show_big_play
    {
        let t = (now.duration_since(at).as_secs_f32() / 0.6).min(1.0);
        if t < 1.0 {
            let eased = theme::ease_out(t);
            layers.push(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .size(px(m.flash))
                            .rounded_full()
                            .bg(black(0.5))
                            .opacity(1.0 - eased)
                            .transform(gpui::ElementTransform::scale(1.0 + 0.5 * eased))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                svg()
                                    .path(icon(if shows_play { "play-fill" } else { "pause" }))
                                    .size(px(26.))
                                    .text_color(white(1.0)),
                            ),
                    )
                    .into_any_element(),
            );
        }
    }

    // ---- the seek badge (+5s / -5s, the arrows pulse over 800ms)
    if let Some(s) = chrome.seek.as_ref() {
        let alpha = s.shown.value(now);
        if alpha > 0.001 {
            let pulse = (now.duration_since(s.at).as_secs_f32() / 0.8).min(1.0);
            let arrows = (0..3).map(|k| {
                let order = if s.dir < 0 { 2 - k } else { k } as f32;
                let u = ((pulse * 800.0 - order * 100.0) / 600.0).clamp(0.0, 1.0);
                let a = if u < 0.35 {
                    0.25 + 0.75 * u / 0.35
                } else {
                    1.0 - 0.75 * (u - 0.35) / 0.65
                };
                svg()
                    .path(icon("play-fill"))
                    .size(px(11.))
                    .text_color(white(a * alpha))
                    .when(s.dir < 0, |s| {
                        s.with_transformation(Transformation::rotate(radians(std::f32::consts::PI)))
                    })
            });
            let text_scale = 1.0 + 0.2 * (1.0 - (pulse * 4.0).min(1.0));
            let font = match variant {
                Variant::Fullscreen => 16.,
                Variant::Inline => 12.,
                Variant::Viewer => 13.,
            };
            let badge = div()
                .absolute()
                .top_0()
                .bottom_0()
                .w(px(m.seek))
                .map(|d| {
                    if s.dir < 0 {
                        d.left(gpui::relative(0.12))
                    } else {
                        d.right(gpui::relative(0.12))
                    }
                })
                .flex()
                .items_center()
                .child(
                    div()
                        .size(px(m.seek))
                        .rounded_full()
                        .bg(black(0.45 * alpha))
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(4.))
                        .child(div().flex().gap(px(2.)).children(arrows))
                        .child(
                            div()
                                .text_size(px(font * text_scale))
                                .font_weight(FontWeight::BOLD)
                                .text_color(white(alpha))
                                .child(format!(
                                    "{}{}s",
                                    if s.dir < 0 { "-" } else { "+" },
                                    s.amount
                                )),
                        ),
                );
            layers.push(badge.into_any_element());
        }
    }

    // ---- the volume badge (12% from the top)
    let vol_alpha = chrome.volume_badge.value(now);
    if vol_alpha > 0.001 {
        let pulse = chrome
            .volume_pulse
            .map(|at| (now.duration_since(at).as_secs_f32() / 0.2).min(1.0))
            .unwrap_or(1.0);
        let fs = variant == Variant::Fullscreen;
        layers.push(
            div()
                .absolute()
                .top(gpui::relative(0.12))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(if fs { 12. } else { 10. }))
                        .px(px(if fs { 18. } else { 14. }))
                        .py(px(if fs { 10. } else { 8. }))
                        .rounded_full()
                        .bg(black(0.55 * vol_alpha))
                        .child(
                            // the pulse is a scale: the pill keeps its size
                            div()
                                .flex_none()
                                .transform(gpui::ElementTransform::scale(1.0 + 0.2 * (1.0 - pulse)))
                                .child(
                                    svg()
                                        .path(icon(speaker(level)))
                                        .size(px(18.))
                                        .text_color(white(vol_alpha)),
                                ),
                        )
                        .child(
                            div()
                                .relative()
                                .w(px(if fs { 128. } else { 96. }))
                                .h(px(4.))
                                .rounded(px(2.))
                                .bg(white(0.25 * vol_alpha))
                                .overflow_hidden()
                                .child(
                                    div()
                                        .absolute()
                                        .left_0()
                                        .top_0()
                                        .h_full()
                                        .w(gpui::relative(level))
                                        .bg(white(vol_alpha)),
                                ),
                        )
                        .child(
                            div()
                                .min_w(px(40.))
                                .flex()
                                .justify_end()
                                .text_size(px(if fs { 16. } else { 13. }))
                                .font_weight(FontWeight::BOLD)
                                .text_color(white(vol_alpha))
                                .child(format!("{}%", (level * 100.0).round() as i32)),
                        ),
                )
                .into_any_element(),
        );
    }

    // ---- the controls
    if shown > 0.001 {
        let progress_bounds = chrome.progress.clone();
        let slider_bounds = chrome.slider.clone();
        let track_h = 4.0 + 2.0 * expand;
        let knob = 14.0 * expand;
        // the bar is as tall as its tallest child: the fullscreen button
        // (36 / 40 / 52) over the other buttons (32 / 36 / 48)
        let row_h = m.button.max(m.fs_button);
        let bar_h = m.pad_top + 18.0 + 2.0 + row_h + m.pad_bottom;
        // the progress tooltip: the preview frame over the time, centered on
        // the pointer and kept inside the bar (280px; 240 inline, 400 in
        // fullscreen)
        let preview_w = match variant {
            Variant::Inline => 240.0,
            Variant::Viewer => 280.0,
            Variant::Fullscreen => 400.0,
        };
        let aspect = if frame_size.0 > 0 && frame_size.1 > 0 {
            frame_size.1 as f32 / frame_size.0 as f32
        } else {
            9.0 / 16.0
        };
        let progress_w = chrome
            .progress
            .get()
            .map_or(0.0, |b| f32::from(b.size.width));
        let stamp = stamp_ratio.map(|r| {
            let half = preview_w / 2.0;
            let center = (r * progress_w).clamp(half, (progress_w - half).max(half));
            div()
                .absolute()
                .bottom(px(18. + 8.))
                .left(px(center - half))
                .w(px(preview_w))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.))
                // the preview frame: 6px corners, a 2px white border, black
                // under the picture, 0 6px 20px shadow
                .children(preview.map(|image| {
                    div()
                        .w_full()
                        .h(px(preview_w * aspect))
                        .rounded(px(6.))
                        .border_2()
                        .border_color(white(0.85))
                        .bg(black(1.0))
                        .shadow(vec![
                            BoxShadow::new(px(0.), px(6.), black(0.6)).blur_radius(px(20.)),
                        ])
                        .child(crate::components::cover::cover_rounded(image, 4.0))
                }))
                .child(
                    div()
                        .px(px(8.))
                        .py(px(3.))
                        .rounded(px(4.))
                        .border_1()
                        .border_color(theme::border())
                        .bg(black(0.85))
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(hex(theme::MUTED))
                        .whitespace_nowrap()
                        .child(format_time(r as f64 * duration)),
                )
        });
        let progress = div()
            .id("video-progress")
            .relative()
            .h(px(18.))
            .w_full()
            .cursor_pointer()
            .on_hover(cx.listener(|host: &mut H, h: &bool, _, cx| {
                let mut page = host.parts();
                if !*h {
                    page.chrome.hover_ratio = None;
                }
                cx.notify();
            }))
            .on_mouse_move(cx.listener(|host: &mut H, ev: &MouseMoveEvent, _, cx| {
                let mut page = host.parts();
                page.chrome.hover_ratio = Some(ratio_at(page.chrome.progress.get(), ev.position.x));
                page.chrome.wake();
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|host: &mut H, ev: &MouseDownEvent, _, cx| {
                    let mut page = host.parts();
                    cx.stop_propagation();
                    crate::services::analytics::pressed_on("video-progress");
                    page.chrome.scrubbing = true;
                    page.chrome.scrub_ratio = ratio_at(page.chrome.progress.get(), ev.position.x);
                    cx.notify();
                }),
            )
            .child(
                canvas(move |b, _, _| progress_bounds.set(Some(b)), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px((18.0 - track_h) / 2.0))
                    .h(px(track_h))
                    .rounded(px(2.))
                    .bg(white(0.2))
                    .overflow_hidden()
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .top_0()
                            .h_full()
                            .w(gpui::relative(buffered_ratio))
                            .bg(white(0.25)),
                    )
                    .children(hover_ratio.map(|r| {
                        div()
                            .absolute()
                            .left_0()
                            .top_0()
                            .h_full()
                            .w(gpui::relative(r))
                            .bg(white(0.2))
                    }))
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .top_0()
                            .h_full()
                            .w(gpui::relative(played))
                            .bg(hex(theme::MUTED)),
                    ),
            )
            .when(knob > 0.5, |d| {
                d.child(
                    div()
                        .absolute()
                        .top(px((18.0 - knob) / 2.0))
                        .left(gpui::relative(played))
                        .child(
                            div()
                                .ml(px(-knob / 2.0))
                                .size(px(knob))
                                .rounded_full()
                                .bg(hex(0xffffff))
                                .shadow(vec![
                                    BoxShadow::new(px(0.), px(1.), black(0.5)).blur_radius(px(4.)),
                                ]),
                        ),
                )
            })
            .children(stamp);
        let volume_group = div()
            .id("video-volume")
            .flex()
            .items_center()
            .on_hover(cx.listener(|host: &mut H, h: &bool, _, cx| {
                let mut page = host.parts();
                page.chrome.volume_hover = *h;
                cx.notify();
            }))
            .child(control_tip(
                control_button("video-mute", speaker(level), m.button, m.icon, 0.0).on_click(
                    cx.listener(|host: &mut H, _, _, cx| {
                        let mut page = host.parts();
                        if let Some(p) = page.player.as_mut() {
                            p.toggle_mute();
                        }
                        page.chrome.show_volume();
                        cx.notify();
                    }),
                ),
                "video-mute",
                // the mute label and its key
                format!(
                    "{} (M)",
                    tr(if level == 0.0 {
                        "game_details.unmute"
                    } else {
                        "game_details.mute"
                    })
                )
                .into(),
            ))
            .child(
                // the volume slider: opens from 0 to 80px wide with 4px / 8px
                // margins and fades in; nothing clips it, so the thumb at 0
                // overlaps the mute button by 2px
                div()
                    .h(px(m.button))
                    .flex()
                    .items_center()
                    .ml(px(4.0 * volume_open))
                    .mr(px(8.0 * volume_open))
                    .opacity(volume_fade)
                    .child(
                        div()
                            .id("video-volume-slider")
                            .relative()
                            .w(px(80.0 * volume_open))
                            .h(px(16.))
                            .flex_none()
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|host: &mut H, ev: &MouseDownEvent, _, cx| {
                                    let mut page = host.parts();
                                    cx.stop_propagation();
                                    crate::services::analytics::pressed_on("video-volume-slider");
                                    page.chrome.adjusting_volume = true;
                                    let v = ratio_at(page.chrome.slider.get(), ev.position.x);
                                    if let Some(p) = page.player.as_mut() {
                                        p.set_volume(v);
                                    }
                                    cx.notify();
                                }),
                            )
                            .child(
                                canvas(move |b, _, _| slider_bounds.set(Some(b)), |_, _, _, _| {})
                                    .absolute()
                                    .inset_0(),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .right_0()
                                    .top(px(6.))
                                    .h(px(4.))
                                    .rounded(px(2.))
                                    .bg(white(0.2))
                                    .overflow_hidden()
                                    .child(
                                        div()
                                            .h_full()
                                            .w(gpui::relative(level))
                                            .bg(hex(theme::MUTED)),
                                    ),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .top(px(2.))
                                    .left(gpui::relative(level))
                                    .child(
                                        div()
                                            .ml(px(-6.))
                                            .size(px(12.))
                                            .rounded_full()
                                            .bg(hex(0xffffff))
                                            .shadow(vec![
                                                BoxShadow::new(px(0.), px(1.), black(0.5))
                                                    .blur_radius(px(4.)),
                                            ]),
                                    ),
                            ),
                    ),
            );
        let time_label = format!(
            "{}  /  {}",
            format_time(if chrome.scrubbing {
                chrome.scrub_ratio as f64 * duration
            } else {
                time
            }),
            format_time(duration)
        );
        let fs = variant == Variant::Fullscreen;
        let buttons = div()
            .flex()
            .items_center()
            .gap(px(2.))
            .h(px(row_h))
            .child(control_tip(
                control_button(
                    "video-play",
                    if playing { "pause" } else { "play-fill" },
                    m.button,
                    m.icon,
                    0.0,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|host: &mut H, _, _, _| host.note_press()),
                )
                .on_click(cx.listener(|host: &mut H, _, _, cx| {
                    let is_activating = host.take_activating_press();
                    let mut page = host.parts();
                    if let Some(p) = page.player.as_mut() {
                        if p.playing && !p.ended && !is_activating {
                            p.pause();
                        } else {
                            p.play();
                        }
                    }
                    cx.notify();
                })),
                "video-play",
                // the play label and its key
                format!(
                    "{} ({})",
                    tr(if playing {
                        "game_details.pause_video"
                    } else {
                        "game_details.play_video"
                    }),
                    tr("game_details.keyboard_space")
                )
                .into(),
            ))
            .child(volume_group)
            .child(
                div()
                    .text_size(px(if fs {
                        theme::BODY_SIZE
                    } else {
                        theme::SMALL_SIZE
                    }))
                    .text_color(hex(theme::MUTED))
                    .whitespace_nowrap()
                    .child(time_label),
            )
            .child(div().flex_1())
            // the quality control, when there is a choice
            .when(!quality_options.is_empty(), |d| {
                d.child(control_tip(
                    control_button(
                        "video-quality",
                        "gear-six",
                        m.button,
                        m.icon,
                        gear * std::f32::consts::PI / 3.0,
                    )
                    .on_click(cx.listener(|host: &mut H, _, _, cx| {
                        let mut page = host.parts();
                        let c = &mut page.chrome;
                        c.quality_open = !c.quality_open;
                        // opened by the mouse: no focused option
                        c.quality_focus = None;
                        if c.quality_open {
                            c.quality_in.jump(0.0);
                            c.quality_in.set(1.0, Instant::now());
                            // the menu covers its tooltip
                            crate::components::tooltip::hide("video-quality", cx);
                        }
                        cx.notify();
                    })),
                    "video-quality",
                    if quality_open {
                        SharedString::default()
                    } else {
                        tr("game_details.video_quality")
                    },
                ))
            })
            .child(control_tip(
                control_button(
                    "video-fullscreen",
                    if fs { "corners-in" } else { "corners-out" },
                    m.fs_button,
                    m.fs_icon,
                    0.0,
                )
                .on_click(cx.listener(move |host: &mut H, _, _, cx| {
                    host.toggle_video_fullscreen(variant, Instant::now());
                    cx.notify();
                })),
                "video-fullscreen",
                format!(
                    "{} (F)",
                    tr(if fs {
                        "game_details.exit_fullscreen"
                    } else {
                        "game_details.fullscreen"
                    })
                )
                .into(),
            ));
        let controls = div()
            .id("video-controls-bar")
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            .h(px(bar_h))
            // the pointer resting on the bar keeps it (and the viewer's
            // chrome, which hides after 0.5s in fullscreen: a press on the
            // gear after a pause would hit the video instead)
            .on_hover(cx.listener(|host: &mut H, h: &bool, _, cx| {
                let mut page = host.parts();
                page.chrome.over_controls = *h;
                page.chrome.wake();
                if let Some(player) = page.player.as_mut().filter(|_| *h) {
                    player.prepare_previews();
                }
                host.controls_hovered(*h, Instant::now());
                cx.notify();
            }))
            // element opacity is an offscreen pass in GPUI CE: only while fading
            .when(shown < 0.999, |d| d.opacity(shown))
            .bg(linear_gradient(
                0.,
                linear_color_stop(black(0.8), 0.0),
                linear_color_stop(black(0.0), 1.0),
            ))
            .child(
                div()
                    .id("video-controls")
                    .absolute()
                    .left(px(m.pad_side))
                    .right(px(m.pad_side))
                    .top(px(m.pad_top))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(progress)
                    .child(buttons),
            );
        layers.push(controls.into_any_element());
    }

    // ---- the quality menu (above the gear, 180ms ease-out-quint in)
    if chrome.quality_open && !quality_options.is_empty() {
        let t = chrome.quality_in.value(now);
        let focused_option = chrome.quality_focus;
        let rows = quality_options
            .into_iter()
            .enumerate()
            .map(|(i, (pick, label, selected))| {
                // focused: rgba(255,255,255,.14), inset 2px white .8
                let focused = focused_option == Some(i);
                div()
                    .id(("video-quality-option", i))
                    // an option: 8px of padding on every side (the text
                    // 13px in from the menu's outer edge, 1 + 4 + 8)
                    .h(px(34.))
                    .px(px(8.))
                    .rounded(px(4.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .bg(white(if focused { 0.14 } else { 0.0 }))
                    // the inset ring as a 2px border inside the same box
                    // (the text keeps its place)
                    .when(focused, |d| {
                        d.px(px(6.)).border_2().border_color(white(0.8))
                    })
                    .transitions(|t| t.bg(millis(120).with_easing(ease)))
                    .hover(|s| s.bg(white(0.08)))
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |host: &mut H, _, _, cx| {
                        let mut page = host.parts();
                        if let Some(p) = page.player.as_mut() {
                            match pick {
                                Pick::Level(height) => p.set_quality(height),
                                Pick::Source(index) => p.select_source(index),
                            }
                        }
                        page.chrome.quality_open = false;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex_1()
                            .text_color(hex(if selected { theme::MUTED } else { theme::BODY }))
                            .when(selected, |d| d.font_weight(FontWeight::BOLD))
                            .child(label),
                    )
                    .when(selected, |d| {
                        d.child(
                            svg()
                                .path(icon("check"))
                                .size(px(16.))
                                .text_color(hex(theme::MUTED)),
                        )
                    })
            });
        // pops in: opacity 0 -> 1, scale .9 -> 1 from the bottom right;
        // min-width 168px, backdrop blur(8px)
        let scale = 0.9 + 0.1 * t;
        layers.push(
            div()
                .id("video-quality-menu")
                .absolute()
                .right(px(m.pad_side + m.fs_button + 2.0))
                // 8px over the gear, which sits centred in the bar
                .bottom(px(m.pad_bottom
                    + (m.button.max(m.fs_button) - m.button) / 2.
                    + m.button
                    + 8.0))
                .min_w(px(168.))
                .when(t < 0.999, |d| {
                    d.opacity(t).transform(
                        gpui::ElementTransform::scale(scale)
                            .origin(gpui::relative(1.0), gpui::relative(1.0)),
                    )
                })
                .backdrop_blur(px(8.))
                .p(px(4.))
                .rounded(px(8.))
                .border_1()
                .border_color(theme::border())
                .bg(theme::rgba8(13, 13, 13, 0.95))
                .shadow(vec![
                    BoxShadow::new(px(0.), px(8.), black(0.5)).blur_radius(px(24.)),
                ])
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down_out(cx.listener(|host: &mut H, _, _, cx| {
                    let mut page = host.parts();
                    page.chrome.quality_open = false;
                    cx.notify();
                }))
                .child(
                    // the menu's title: padding 8px 8px 4px
                    div()
                        .pl(px(8.))
                        .pt(px(6.))
                        .pb(px(4.))
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(white(0.5))
                        .child(tr("game_details.video_quality")),
                )
                .children(rows)
                .into_any_element(),
        );
    }

    Some(
        div()
            .absolute()
            .inset_0()
            .children(layers)
            .into_any_element(),
    )
}

/// A control's tooltip, above the button.
fn control_tip(
    el: gpui::Stateful<gpui::Div>,
    owner: &'static str,
    text: SharedString,
) -> gpui::Stateful<gpui::Div> {
    crate::components::tooltip::attach(el, owner, text, crate::components::tooltip::Place::Top)
}

/// The spinner: a 40px circle with a 3px border of white .15 whose top side
/// is the muted color, turned by `angle`. On a round border the top side is
/// the quarter of the ring between the corner diagonals, its ends cut along
/// them. Drawn as paths: a rotated SVG sprite would sample past its atlas
/// tile.
fn spinner_ring(size: f32, angle: f32) -> impl IntoElement {
    use gpui::{PathBuilder, PathStyle, StrokeOptions};
    use lyon::tessellation::LineCap;
    let track = theme::hsla(white(0.15));
    let color = theme::hsla(hex(theme::MUTED));
    gpui::canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            // the border's middle: 1.5px inside the 40px box
            let width = 3.0;
            let r = size / 2.0 - width / 2.0;
            let center = bounds.center();
            let arc = |start: f32, sweep: f32, steps: usize| {
                let mut path = PathBuilder::stroke(px(width)).with_style(PathStyle::Stroke(
                    StrokeOptions::default()
                        .with_line_width(width)
                        .with_line_cap(LineCap::Butt),
                ));
                for k in 0..=steps {
                    let a = start + sweep * k as f32 / steps as f32;
                    let p = gpui::point(center.x + px(r * a.cos()), center.y + px(r * a.sin()));
                    if k == 0 {
                        path.move_to(p);
                    } else {
                        path.line_to(p);
                    }
                }
                path.build()
            };
            // the faint ring, then the top quarter (-135deg to -45deg, y down)
            if let Ok(path) = arc(0.0, std::f32::consts::TAU, 64) {
                window.paint_path(path, track);
            }
            let start = (-135.0f32).to_radians() + angle;
            if let Ok(path) = arc(start, std::f32::consts::FRAC_PI_2, 16) {
                window.paint_path(path, color);
            }
        },
    )
    .size(px(size))
}
