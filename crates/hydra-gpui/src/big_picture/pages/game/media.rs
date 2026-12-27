//! The game page's media carousel: the trailers and screenshots (80%
//! slides, 16px apart, the selected one centred within the scroll bounds),
//! the arrows and the dots.
//!
//! Trailers play inline through the main window's player
//! (`game::media::Player`, in its inline variant): each trailer gets its
//! own player when it is first selected; with `autoplayGameTrailers` the
//! selected one plays (looping) and the others pause, without it nothing
//! loads (the slide keeps its play overlay). The frames are drawn
//! contained in the slide over the poster. A page that stops rendering
//! pauses them (`pause_if_hidden`).
//!
//! A slide's click (A clicks it) and F open the media viewer
//! (`media_viewer.rs`) on it; Space plays / pauses a focused trailer, M
//! mutes the selected one (the window's key presses, through the
//! navigation's key interceptor).

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, Bounds, ImageSource, InteractiveElement, IntoElement, ObjectFit, ParentElement,
    Pixels, Styled, StyledImage, Window, div, img, prelude::*, px,
};

use super::media_viewer::{self, Hooks, VideoAction, Viewer, ViewerItem};
use hydra_bp_data::Obj;
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use serde_json::Value;

use super::super::library::art::{self, Made};
use super::ids;
use crate::big_picture::components::{icon, outline};
use crate::big_picture::motion::Tween;
use crate::big_picture::nav::{
    self, Handler, elements::FocusItem, elements::Group, layout as nav_ids,
};
use crate::game::media::Player;
use crate::theme::{rgba8, white};

/// A slide's share of the viewport (80%), padded by the ring space (2px
/// outline + 4px offset).
const SLIDE_FRACTION: f32 = 0.8;
const RING_SPACE: f32 = 6.;
const SLIDE_GAP: f32 = 16.;
const LEAST_HEIGHT: u32 = if cfg!(windows) { 1080 } else { 0 };
/// A dot's transition.
const DOT_MS: f32 = 300.;
/// The carousel's settle: a 300ms ease-out.
const SCROLL_MS: f32 = 300.;

pub fn item_id(index: usize) -> String {
    format!("game-media-carousel-item-{index}")
}

/// One media item: a trailer (its poster and stream) or a screenshot.
#[derive(Clone, Debug, PartialEq)]
pub struct MediaItem {
    pub video: bool,
    pub src: String,
    /// The thumbnail (a trailer's is its poster).
    pub thumb: String,
    /// The alt text: the trailer's name or "Video N", "Screenshot N".
    pub alt: String,
    /// The trailer's stream: HLS, DASH, then MP4 / WebM's `max`.
    pub stream: Option<String>,
    /// "HD" and "480p" for a progressive trailer with two files.
    pub sources: Vec<(gpui::SharedString, String)>,
}

/// The media items: the trailers with a playable source, then the
/// screenshots.
pub fn media_items(details: &Obj) -> Vec<MediaItem> {
    let list = |key: &str| {
        details
            .get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).map(str::to_string);
    let mut items = Vec::new();
    for (video_index, movie) in list("movies").into_iter().enumerate() {
        // the stream: HLS, DASH, then MP4 / WebM's `max`
        let pointer = |path: &str| {
            movie
                .pointer(path)
                .and_then(Value::as_str)
                .map(str::to_string)
        };
        let adaptive = text(&movie, "hls_h264")
            .or_else(|| text(&movie, "dash_h264"))
            .or_else(|| text(&movie, "dash_av1"));
        let progressive = if pointer("/mp4/max").is_some() {
            Some(("/mp4/max", "/mp4/480"))
        } else if pointer("/webm/max").is_some() {
            Some(("/webm/max", "/webm/480"))
        } else {
            None
        };
        let stream = adaptive
            .clone()
            .or_else(|| progressive.and_then(|(max, _)| pointer(max)));
        let Some(stream) = stream else {
            continue;
        };
        // the progressive sources: both files, or none (one leaves the
        // quality menu out)
        let mut sources = Vec::new();
        if adaptive.is_none()
            && let Some((max, sd)) = progressive
            && let (Some(max), Some(sd)) = (pointer(max), pointer(sd))
            && max != sd
        {
            sources.push(("HD".into(), max));
            sources.push(("480p".into(), sd));
        }
        let poster = text(&movie, "thumbnail").unwrap_or_default();
        items.push(MediaItem {
            video: true,
            thumb: poster.clone(),
            src: poster,
            alt: text(&movie, "name")
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| numbered("game_details.video", video_index)),
            stream: Some(stream),
            sources,
        });
    }
    for (image_index, shot) in list("screenshots").into_iter().enumerate() {
        if let Some(src) = text(&shot, "path_full") {
            items.push(MediaItem {
                video: false,
                thumb: text(&shot, "path_thumbnail").unwrap_or_default(),
                src,
                alt: numbered("game_details.screenshot", image_index),
                stream: None,
                sources: Vec::new(),
            });
        }
    }
    items
}

/// The `key` string with `number` set to `index + 1`.
fn numbered(key: &str, index: usize) -> String {
    crate::app::tr_with_string(key, &[("number", (index + 1).to_string().into())])
}

pub type TrailerFrame = (
    crate::game::media::VideoFrame,
    Rc<Cell<(u32, u32)>>,
    Rc<Cell<bool>>,
);

#[derive(Default)]
pub struct Carousel {
    selected: usize,
    /// The container's scroll (px), animated.
    scroll: Option<Tween>,
    /// Each dot's active level.
    dots: Vec<Tween>,
    focused: Option<usize>,
    /// The trailers' players, by item (made when first selected).
    players: HashMap<usize, Player>,
    /// When the carousel was last drawn: a page that is not drawn any more
    /// pauses its trailers.
    drawn_at: Option<Instant>,
    drawn_in: u64,
    is_polling: bool,
    rest: Option<gpui::Task<()>>,
    /// The pause watcher runs.
    watching: bool,
    was_hidden: bool,
    /// The media viewer while open.
    viewer: Option<Viewer>,
    /// A trailer to start once its player exists.
    pending_play: Option<usize>,
    /// The next scroll jumps.
    jump: bool,
    /// The carousel's rectangle on screen.
    bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// The inline players' decode height.
    inline_height: u32,
    autoplay: bool,
    /// The selection the playback was last synced for.
    synced: Option<usize>,
    /// Which items are trailers (the key handlers read it).
    videos: Vec<bool>,
    /// The items last drawn (the viewer shows them).
    items: Vec<MediaItem>,
    /// The borrowed player's chrome in the viewer (its fullscreen variant).
    chrome: crate::game::player_ui::Chrome,
    /// The player's fullscreen button asked the viewer to close.
    close_request: bool,
}

/// The viewer borrows the carousel's player: Big Picture's window keeps
/// it, as the main window's game page keeps its own.
impl crate::game::player_ui::Host for crate::big_picture::app::BigPicture {
    fn parts(&mut self) -> crate::game::player_ui::Parts<'_> {
        let carousel = &mut self.pages.game.carousel;
        let index = carousel.viewer.as_ref().map(|v| v.index);
        crate::game::player_ui::Parts {
            player: index.and_then(|i| carousel.players.get_mut(&i)),
            chrome: &mut carousel.chrome,
        }
    }

    /// The player's fullscreen button: the viewer closes.
    fn toggle_video_fullscreen(&mut self, _: crate::game::player_ui::Variant, _: Instant) {
        self.pages.game.carousel.close_request = true;
    }
}

impl Carousel {
    /// Pauses every trailer when the carousel hasn't been drawn for a while
    /// (the page was left). True while a watcher is still needed.
    pub fn pause_if_hidden(&mut self) -> bool {
        let hidden = self
            .drawn_at
            .is_none_or(|at| at.elapsed().as_millis() > 300);
        let is_gone = std::mem::replace(&mut self.was_hidden, hidden) && hidden;
        if is_gone {
            for player in self.players.values_mut() {
                player.pause();
            }
            self.watching = false;
        }
        !is_gone
    }

    /// Starts the watcher once a trailer plays (the caller spawns it).
    pub fn needs_watcher(&mut self) -> bool {
        let playing = self.players.values().any(|p| p.playing);
        if playing && !self.watching {
            self.watching = true;
            self.was_hidden = false;
            return true;
        }
        false
    }

    fn poll_next_frame(&mut self, window: &Window) {
        self.rest = None;
        if std::mem::replace(&mut self.is_polling, true) {
            return;
        }
        window.on_next_frame(|window, cx| {
            let Some(root) = crate::big_picture::root() else {
                return;
            };
            root.update(cx, |root, cx| {
                if root.pages.game.carousel.poll_trailers(window, cx) {
                    cx.notify();
                }
            });
        });
    }

    fn poll_after(
        &mut self,
        rest: std::time::Duration,
        window: &Window,
        cx: &mut gpui::Context<crate::big_picture::app::BigPicture>,
    ) {
        self.rest = Some(cx.spawn_in(window, async move |root, cx| {
            cx.background_executor().timer(rest).await;
            let _ = root.update_in(cx, |root, window, cx| {
                if root.pages.game.carousel.poll_trailers(window, cx) {
                    cx.notify();
                }
            });
        }));
    }

    fn poll_trailers(
        &mut self,
        window: &mut Window,
        cx: &mut gpui::Context<crate::big_picture::app::BigPicture>,
    ) -> bool {
        self.is_polling = false;
        if self.drawn_in != crate::big_picture::motion::draws() {
            return false;
        }
        let now = Instant::now();
        self.drawn_at = Some(now);
        let still = self.viewer.is_none() || self.chrome.still_over_video(now);
        let is_covered = crate::services::covered::is_covered(window);
        let (mut is_playing, mut has_frame) = (false, false);
        let mut rest = Some(std::time::Duration::MAX);
        for player in self.players.values_mut().filter(|player| player.playing) {
            let on_screen = player.on_screen() && !is_covered;
            let had_frame = player.frame.is_some();
            #[cfg(windows)]
            player.present_apart(window, on_screen);
            match player.poll_change() {
                crate::game::media::Change::SlotFrame if on_screen && still => has_frame = true,
                crate::game::media::Change::None => {}
                crate::game::media::Change::Presented if still || !on_screen => {}
                _ if on_screen || !had_frame => return true,
                _ => {}
            }
            if !on_screen {
                player.drop_retired(window);
            }
            is_playing |= player.playing;
            if player.playing {
                rest = rest.min(player.rests_for(on_screen, still));
            }
        }
        if has_frame {
            window.request_present();
        }
        match rest {
            _ if !is_playing => {}
            Some(rest) => self.poll_after(rest, window, cx),
            None => self.poll_next_frame(window),
        }
        false
    }

    /// Scrolls the carousel to `index`.
    pub fn scroll_to(&mut self, index: usize) {
        self.selected = index;
    }

    fn snap(&self, index: usize, count: usize, viewport: f32) -> f32 {
        // centred, the snaps trimmed to the scroll bounds
        let slide = viewport * SLIDE_FRACTION;
        let content = count as f32 * slide + count.saturating_sub(1) as f32 * SLIDE_GAP;
        let max = (content - viewport).max(0.);
        let left = index as f32 * (slide + SLIDE_GAP);
        (left - (viewport - slide) / 2.).clamp(0., max)
    }
}

pub struct CarouselProps {
    /// The main column's width.
    pub width: f32,
    pub down: Option<FocusOverrideTarget>,
    pub sidebar_entry: FocusOverrideTarget,
}

pub fn render(
    state: &mut Carousel,
    items: &[MediaItem],
    props: CarouselProps,
    window: &mut Window,
) -> Option<AnyElement> {
    if items.is_empty() {
        return None;
    }
    let now = Instant::now();
    let count = items.len();
    if state.selected >= count {
        state.selected = 0;
    }
    // the focused slide becomes the selected one
    let focused = (0..count).find(|i| nav::is_focused(&item_id(*i)));
    if focused != state.focused {
        if let Some(index) = focused {
            state.selected = index;
        }
        state.focused = focused;
    }
    let target = state.snap(state.selected, count, props.width);
    let scroll = state
        .scroll
        .get_or_insert_with(|| Tween::new(target, SCROLL_MS, crate::big_picture::motion::ease_out));
    if std::mem::take(&mut state.jump) {
        scroll.jump(target);
    }
    scroll.set(target, now);
    let offset = scroll.value(now);
    if scroll.running(now) {
        window.request_animation_frame();
    }

    let scale = window.scale_factor();
    let slide_w = props.width * SLIDE_FRACTION;
    let surface_w = slide_w - 2. * RING_SPACE;
    let surface_h = surface_w * 9. / 16.;
    let (pw, ph) = (
        (surface_w * scale).round() as u32,
        (surface_h * scale).round() as u32,
    );
    let autoplay = crate::services::prefs::get()
        .get("autoplayGameTrailers")
        .and_then(Value::as_bool)
        != Some(false);

    // the playback sync: the selected trailer plays (with autoplay), the
    // others pause; a trailer's player is made when it is first selected (or
    // shown in the viewer). Nothing is synced while the viewer is open.
    state.drawn_at = Some(now);
    state.drawn_in = crate::big_picture::motion::draws();
    state.autoplay = autoplay;
    state.inline_height = ((surface_h * scale).round() as u32).max(LEAST_HEIGHT);
    state.videos = items.iter().map(|i| i.video).collect();
    if state.items != items {
        state.items = items.to_vec();
    }
    install_keys();
    let selected = state.selected;
    let viewer_index = state.viewer.as_ref().map(|v| v.index);
    let viewer_height = (f32::from(window.viewport_size().height) * scale).round() as u32;
    let viewer_height = viewer_height.max(LEAST_HEIGHT);
    for wanted in [Some(selected), viewer_index].into_iter().flatten() {
        if let Some(item) = items.get(wanted).filter(|i| i.video)
            && let Some(url) = item.stream.clone()
            && !state.players.contains_key(&wanted)
        {
            let height = if Some(wanted) == viewer_index {
                viewer_height
            } else {
                state.inline_height
            };
            let play = autoplay && (viewer_index.is_none() || Some(wanted) == viewer_index);
            let next = items[wanted + 1..]
                .iter()
                .find_map(|item| item.stream.clone().filter(|_| item.video));
            state.players.insert(
                wanted,
                Player::open(wanted, url, item.sources.clone(), height, play, next),
            );
        }
    }
    if let Some(index) = state.pending_play.take() {
        if let Some(player) = state.players.get_mut(&index) {
            if !player.playing {
                player.play();
            }
        } else if items.get(index).is_some_and(|i| i.video) {
            state.pending_play = Some(index);
        }
    }
    // the playback syncs when the selection changes (not every frame: Space
    // may have paused the selected trailer)
    let sync = viewer_index.is_none() && state.synced != Some(selected);
    if sync {
        state.synced = Some(selected);
    }
    let mut frames: HashMap<usize, TrailerFrame> = HashMap::new();
    let mut is_playing = false;
    let mut failed = Vec::new();
    for (index, player) in state.players.iter_mut() {
        // the viewer asks for the view's height
        player.set_auto_height(if Some(*index) == viewer_index {
            viewer_height
        } else {
            state.inline_height
        });
        if sync {
            if *index == selected && autoplay {
                player.play();
            } else if *index != selected {
                player.pause();
            }
        }
        player.tick();
        player.drop_retired(window);
        is_playing |= player.playing;
        if let Some(frame) = player.frame.clone() {
            frames.insert(*index, (frame, player.fit.clone(), player.seen.clone()));
        }
        if player.failed {
            failed.push(*index);
        }
    }
    if is_playing {
        state.poll_next_frame(window);
    }

    let slides = Group::horizontal(ids::MEDIA_CAROUSEL_REGION_ID).scope(|| {
        let mut slides = Vec::new();
        for (index, item) in items.iter().enumerate() {
            let id = item_id(index);
            let left = if index == 0 {
                nav::get_item_focus_target(nav_ids::sidebar_item_ids::HOME)
            } else {
                FocusOverrideTarget::item(item_id(index - 1))
            };
            let right = if index + 1 == count {
                props.sidebar_entry.clone()
            } else {
                FocusOverrideTarget::item(item_id(index + 1))
            };
            let overrides = FocusOverrides::new()
                .with(FocusDirection::Left, left)
                .with(FocusDirection::Right, right)
                .with(
                    FocusDirection::Up,
                    FocusOverrideTarget::Region {
                        region_id: ids::HERO_ACTIONS_REGION_ID.into(),
                        entry_direction: None,
                        initial_focus_id: None,
                        prefer_remembered_focus: Some(true),
                    },
                )
                .with(
                    FocusDirection::Down,
                    props.down.clone().unwrap_or(FocusOverrideTarget::Block),
                );
            let picture = (!item.src.is_empty()).then(|| {
                art::picture(
                    &format!("bp-game-media:{pw}x{ph}:{}", item.src),
                    &item.src,
                    move |image| Made::from(art::cover_fill(&image, pw, ph)),
                )
            });
            let focus_visible = nav::is_focus_visible(&id);
            let failed = failed.contains(&index);
            let surface = div()
                .id(gpui::SharedString::from(id.clone()))
                .relative()
                .w(px(surface_w))
                .h(px(surface_h))
                .rounded(px(8.))
                .cursor_pointer()
                .map(|d| match picture.as_ref().and_then(art::Art::image) {
                    Some(image) => d.child(
                        img(ImageSource::Render(image))
                            .size_full()
                            .rounded(px(8.))
                            .object_fit(ObjectFit::Fill),
                    ),
                    // the placeholder
                    None => d.bg(rgba8(17, 17, 17, 1.)),
                })
                // the trailer's frame over its poster (contained)
                .children(frames.get(&index).cloned().map(|(frame, fit, seen)| {
                    gpui::canvas(
                        |_, _, _| (),
                        move |bounds, _, window, _| {
                            crate::game::media::mark_seen(window, bounds, &seen);
                            let size = frame.size();
                            let aspect = size.width.0 as f32 / size.height.0.max(1) as f32;
                            let (bw, bh) =
                                (f32::from(bounds.size.width), f32::from(bounds.size.height));
                            let (w, h) = if bw / bh > aspect {
                                (bh * aspect, bh)
                            } else {
                                (bw, bw / aspect)
                            };
                            let rect = gpui::Bounds::new(
                                gpui::point(
                                    bounds.origin.x + px((bw - w) / 2.),
                                    bounds.origin.y + px((bh - h) / 2.),
                                ),
                                gpui::size(px(w), px(h)),
                            );
                            crate::game::media::paint_frame(
                                window,
                                bounds,
                                rect,
                                gpui::Corners::all(px(8.)),
                                frame.clone(),
                                &fit,
                            );
                        },
                    )
                    .absolute()
                    .inset_0()
                    .size_full()
                }))
                // the play button: without autoplay, and over a trailer that broke
                .when(item.video && (!autoplay || failed), |d| {
                    d.child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .flex_col()
                            .gap(px(12.))
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .size(px(64.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_full()
                                    .bg(crate::theme::black(0.6))
                                    .child(icon("play-fill", 28., white(1.))),
                            )
                            .when(failed, |d| {
                                d.child(crate::game::player_ui::failed_label(16.))
                            }),
                    )
                })
                .when(focus_visible, |d| d.child(outline(2., 4., 8., white(1.))));
            // the surface's click (A clicks it): selects the item
            let open = Handler::new(move |_, cx| select_item(index, true, cx));
            let surface = FocusItem::new(id)
                .navigation_overrides(overrides)
                .primary(open.clone())
                .on_click(open)
                .wrap(surface);
            slides.push(
                div()
                    .flex_none()
                    .w(px(slide_w))
                    .p(px(RING_SPACE))
                    // 4px under the slide: the font's descent below its line
                    // box
                    .pb(px(RING_SPACE + 4.))
                    .child(surface)
                    .into_any_element(),
            );
        }
        // the container: the viewport's width, translated; its
        // rectangle is the group's scroll anchor
        div()
            .relative()
            .flex()
            .gap(px(SLIDE_GAP))
            .w(px(props.width))
            .ml(px(-offset))
            .child(nav::elements::region_probe(ids::MEDIA_CAROUSEL_REGION_ID))
            .children(slides)
            .into_any_element()
    });

    // dots: 10px (24px wide when active), 8px apart, under 20 items
    let (size, active_w, gap) = if count > 48 {
        (4., 10., 3.)
    } else if count > 32 {
        (6., 14., 4.)
    } else if count > 20 {
        (8., 18., 6.)
    } else {
        (10., 24., 8.)
    };
    state
        .dots
        .resize_with(count, || Tween::new(0., DOT_MS, crate::theme::ease));
    let mut dots = Vec::new();
    for (index, dot) in state.dots.iter_mut().enumerate() {
        dot.set(if index == state.selected { 1. } else { 0. }, now);
        let level = dot.value(now);
        if dot.running(now) {
            window.request_animation_frame();
        }
        let grey = 85. + (255. - 85.) * level;
        dots.push(
            div()
                .id(("bp-game-media-dot", index))
                .flex_none()
                .w(px(size + (active_w - size) * level))
                .h(px(size))
                .rounded_full()
                .bg(rgba8(grey as u8, grey as u8, grey as u8, 1.))
                .cursor_pointer()
                .on_click(move |_, _, cx| select(Some(index), 0, cx))
                .into_any_element(),
        );
    }
    let arrow = |name: &'static str, delta: isize| {
        div()
            .id(name)
            .flex_none()
            .p(px(4.))
            .h(px(36.))
            .cursor_pointer()
            .child(icon(name, 24., white(1.)))
            .on_click(move |_, _, cx| select(None, delta, cx))
    };
    let controls = div()
        .flex()
        .justify_center()
        .items_center()
        .gap(px(16.))
        .mt(px(8.))
        .child(arrow("caret-left", -1))
        .child(
            div()
                .flex()
                .justify_center()
                .gap(px(gap))
                .overflow_hidden()
                .children(dots),
        )
        .child(arrow("caret-right", 1));

    let bounds = state.bounds.clone();
    let in_view_probe = gpui::canvas(move |b, _, _| bounds.set(Some(b)), |_, _, _, _| {})
        .absolute()
        .inset_0();
    Some(
        div()
            .id("game-media-carousel")
            .relative()
            .w_full()
            .mb(px(32.))
            .overflow_hidden()
            .child(in_view_probe)
            .child(div().w_full().overflow_hidden().child(slides))
            .child(controls)
            .into_any_element(),
    )
}

/// A dot (to its index) or an arrow (by `delta`).
fn select(index: Option<usize>, delta: isize, cx: &mut gpui::App) {
    let Some(root) = crate::big_picture::root() else {
        return;
    };
    root.update(cx, |root, cx| {
        let carousel = &mut root.pages.game.carousel;
        let count = carousel.dots.len();
        let next = match index {
            Some(index) => index,
            None => (carousel.selected as isize + delta).clamp(0, count as isize - 1) as usize,
        };
        carousel.scroll_to(next);
        cx.notify();
    });
}

// ---- the media viewer -------------------------------------------------------

/// Runs `f` on the carousel (outside its own update).
fn with_carousel<R>(cx: &mut gpui::App, f: impl FnOnce(&mut Carousel) -> R) -> Option<R> {
    let root = crate::big_picture::root()?;
    Some(root.update(cx, |root, cx| {
        let result = f(&mut root.pages.game.carousel);
        cx.notify();
        result
    }))
}

/// Selects an item: the carousel moves there, the other trailers pause,
/// the trailer plays, and the viewer opens on it.
fn select_item(index: usize, start_playback: bool, cx: &mut gpui::App) {
    with_carousel(cx, |carousel| {
        carousel.selected = index;
        for (i, player) in carousel.players.iter_mut() {
            if *i != index {
                player.pause();
            }
        }
        if start_playback {
            carousel.pending_play = Some(index);
        }
        carousel.viewer = Some(Viewer::new(index, "game-media-viewer-layer"));
    });
}

fn viewer_items(items: &[MediaItem]) -> Vec<ViewerItem> {
    items
        .iter()
        .map(|item| ViewerItem {
            video: item.video,
            src: item.src.clone(),
            thumb: item.thumb.clone(),
            alt: item.alt.clone(),
        })
        .collect()
}

fn hooks() -> Hooks {
    Hooks {
        access: |cx, f| {
            with_carousel(cx, |carousel| {
                if let Some(viewer) = carousel.viewer.as_mut() {
                    f(viewer);
                }
            });
        },
        navigate: |next, _, cx| {
            // navigate: the trailer shown pauses, the next one plays with
            // autoplay (its player is made by the next frame)
            with_carousel(cx, |carousel| {
                for (i, player) in carousel.players.iter_mut() {
                    if *i != next {
                        player.pause();
                    } else if carousel.autoplay {
                        player.play();
                    }
                }
            });
        },
        past_end: None,
        close: |index, window, cx| {
            // the viewer closes: the carousel jumps to the item, which takes
            // the focus once the viewer's layer gave it back
            with_carousel(cx, |carousel| {
                carousel.viewer = None;
                if carousel.selected != index {
                    carousel.selected = index;
                    carousel.jump = true;
                }
                carousel.synced = Some(index);
            });
            window
                .spawn(cx, async move |cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(32))
                        .await;
                    let _ = cx.update(|window, _| {
                        nav::set_focus(&item_id(index), window);
                        window.refresh();
                    });
                })
                .detach();
        },
        primary: None,
        video: Some(|action, cx| {
            use crate::game::player_ui::{self, Parts};
            // the quality menu's handle (the main window's player chrome)
            let quality = with_carousel(cx, |carousel| {
                let index = carousel.viewer.as_ref().map(|v| v.index)?;
                let chrome = &mut carousel.chrome;
                let parts = Parts {
                    player: carousel.players.get_mut(&index),
                    chrome,
                };
                let answer = match action {
                    VideoAction::IsQualityMenuOpen => player_ui::quality_menu_open(parts.chrome),
                    VideoAction::ToggleQualityMenu => player_ui::toggle_quality_menu(parts),
                    VideoAction::DismissMenu => player_ui::dismiss_quality(parts.chrome),
                    VideoAction::MoveQualityFocus(delta) => {
                        player_ui::move_quality_focus(parts, delta);
                        true
                    }
                    VideoAction::SelectFocusedQuality => {
                        player_ui::select_focused_quality(parts);
                        true
                    }
                    _ => return None,
                };
                Some(answer)
            })
            .flatten();
            if let Some(answer) = quality {
                return answer;
            }
            with_carousel(cx, |carousel| {
                let index = carousel.viewer.as_ref().map(|v| v.index)?;
                let player = carousel.players.get_mut(&index)?;
                let chrome = &mut carousel.chrome;
                // the handle's play / mute / seek / volume, with their flash and
                // indicators
                match action {
                    VideoAction::TogglePlay => {
                        if player.playing && !player.ended {
                            player.pause();
                        } else {
                            player.play();
                        }
                        chrome.flash(player.playing);
                    }
                    VideoAction::ToggleMute => {
                        player.toggle_mute();
                        chrome.show_volume();
                    }
                    VideoAction::SeekBy(seconds) => {
                        if player.duration > 0. {
                            player.seek(player.time + seconds);
                            chrome.show_seek(seconds);
                        }
                    }
                    VideoAction::ChangeVolume(step) => {
                        let level = player.level();
                        player.set_volume(level + step);
                        chrome.show_volume();
                    }
                    // answered above
                    _ => {}
                }
                chrome.wake();
                Some(())
            })
            .flatten()
            .is_some()
        }),
        drag: Some(|x, cx| {
            with_carousel(cx, |carousel| {
                let index = carousel.viewer.as_ref().map(|v| v.index);
                let parts = crate::game::player_ui::Parts {
                    player: index.and_then(|i| carousel.players.get_mut(&i)),
                    chrome: &mut carousel.chrome,
                };
                match x {
                    Some(x) => crate::game::player_ui::drag_move(parts, x),
                    None => crate::game::player_ui::drag_up(parts),
                }
            });
        }),
    }
}

/// The viewer, while open.
pub fn render_viewer(
    state: &mut Carousel,
    window: &mut Window,
    cx: &mut gpui::Context<crate::big_picture::app::BigPicture>,
) -> Option<AnyElement> {
    if std::mem::take(&mut state.close_request)
        && let Some(index) = state.viewer.as_ref().map(|v| v.index)
    {
        // the player's own fullscreen button closes the viewer
        window.defer(cx, move |window, cx| (hooks().close)(index, window, cx));
    }
    let now = Instant::now();
    let chrome_hidden = state.viewer.as_ref()?.chrome_hidden_now(now);
    let index = state.viewer.as_ref()?.index;
    // the borrowed player's controls (hidden with the viewer's chrome; the
    // viewer's own timer decides, not the player's)
    let video_chrome = if state.items.get(index).is_some_and(|i| i.video) {
        if !chrome_hidden {
            state.chrome.wake();
        }
        let parts = crate::game::player_ui::Parts {
            player: state.players.get_mut(&index),
            chrome: &mut state.chrome,
        };
        let el = crate::game::player_ui::render_parts(
            parts,
            crate::game::player_ui::Variant::Fullscreen,
            !chrome_hidden,
            now,
            cx,
        );
        if state.chrome.running(now) {
            window.request_animation_frame();
        }
        el
    } else {
        None
    };
    let items = &state.items;
    let viewer = state.viewer.as_mut()?;
    // the video holds the chrome: a trailer that was played and is paused or ended
    let holds = state
        .players
        .get(&index)
        .is_some_and(|p| p.started && (!p.playing || p.ended));
    let frames = state
        .players
        .iter()
        .filter_map(|(i, p)| Some((*i, (p.frame.clone()?, p.fit.clone(), p.seen.clone()))))
        .collect();
    let viewer_items = viewer_items(items);
    Some(media_viewer::render(
        viewer,
        media_viewer::Props {
            items: &viewer_items,
            hooks: hooks(),
            show_filmstrip: true,
            show_counter: true,
            can_navigate_past_end: false,
            sidebar: None,
            stage_overrides: None,
            frames,
            video_holds_chrome: holds,
            thumb_preview: false,
            video_chrome,
            blur_gate: None,
            build_sidebar: None,
            stage_notice: None,
        },
        window,
    ))
}

/// The window's keys for the carousel and its viewer, through the
/// navigation's key interceptor.
fn install_keys() {
    nav::input::set_key_interceptor(Some(Rc::new(intercept)));
}

fn intercept(event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut gpui::App) -> bool {
    let Some(root) = crate::big_picture::root() else {
        return false;
    };
    let (on_page, viewer, selected, focused, in_view, items) = {
        let root = root.read(cx);
        let path = root.pathname();
        let on_page = path.starts_with("/game/") && !path.ends_with("/achievements");
        let carousel = &root.pages.game.carousel;
        let viewport = window.viewport_size();
        let in_view = carousel.bounds.get().is_some_and(|b| {
            b.bottom() > px(0.) && b.top() < viewport.height && b.size.height > px(0.)
        });
        let focused = (0..carousel.dots.len()).find(|i| nav::is_focused(&item_id(*i)));
        let videos = carousel.videos.clone();
        (
            on_page,
            carousel.viewer.as_ref().map(Viewer::snapshot),
            carousel.selected,
            focused,
            in_view,
            videos,
        )
    };
    if !on_page {
        return false;
    }
    if let Some(snapshot) = viewer {
        return media_viewer::key_down(snapshot, hooks(), event, window, cx);
    }
    let k = &event.keystroke;
    if k.modifiers.control || k.modifiers.platform || k.modifiers.alt || k.modifiers.shift {
        return false;
    }
    if event.is_held || crate::big_picture::components::input::any_focused(window) {
        return false;
    }
    let is_video = |i: usize| items.get(i).copied().unwrap_or(false);
    match k.key.to_lowercase().as_str() {
        // Space: a focused trailer plays / pauses
        "space" => {
            let Some(index) = focused.filter(|i| is_video(*i)) else {
                return false;
            };
            with_carousel(cx, |carousel| {
                if let Some(player) = carousel.players.get_mut(&index) {
                    player.toggle();
                }
            });
            nav::audio::play(nav::audio::Cue::Select);
            true
        }
        // F opens the viewer on the selected item, M mutes its trailer
        // (while the carousel is on screen and no dialog is open)
        key @ ("f" | "m") => {
            let layer = nav::active_layer_id();
            let dialog = layer.is_some_and(|l| l != hydra_bp_nav::layout::BIG_PICTURE_APP_LAYER_ID);
            if !in_view || dialog {
                return false;
            }
            if key == "f" {
                select_item(selected, false, cx);
            } else if is_video(selected) {
                with_carousel(cx, |carousel| {
                    if let Some(player) = carousel.players.get_mut(&selected) {
                        player.toggle_mute();
                    }
                });
            }
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn one_slow_frame_is_not_leaving_the_page() {
        let long_ago = Instant::now() - Duration::from_secs(1);
        let mut carousel = Carousel {
            drawn_at: Some(long_ago),
            watching: true,
            ..Carousel::default()
        };
        assert!(carousel.pause_if_hidden());
        carousel.drawn_at = Some(Instant::now());
        assert!(carousel.pause_if_hidden());
        carousel.drawn_at = Some(long_ago);
        assert!(carousel.pause_if_hidden());
        assert!(!carousel.pause_if_hidden());
        assert!(!carousel.watching);
    }
}
