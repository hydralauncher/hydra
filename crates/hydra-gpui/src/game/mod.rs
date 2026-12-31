//! The game details page, drawn with GPUI CE.

mod actions;
mod assets;
mod content;
mod custom_details;
mod custom_notice;
pub(crate) mod data;
pub(crate) mod desc_clip;
mod download_flow;
pub(crate) mod epic_cloud;
mod epic_details;
pub(crate) use epic_cloud::available as epic_cloud_available;
pub(crate) mod epic_install;
pub(crate) mod epic_launch_ui;
pub(crate) mod epic_update;
pub(crate) mod finished_step;
pub use download_flow::{
    BoundsCell, can_write, default_downloads_path, download_directory, existing_ancestor,
    rom_folders, track_bounds,
};
pub(crate) use epic_update::update_interrupted as epic_update_interrupted;
pub use options::reveal;
mod bookmark_video;
pub(crate) mod classics_data;
mod classics_hero;
pub(crate) mod compat;
mod hero;
mod launchbox_details;
mod lazy;
mod lb;
pub(crate) mod lightbox;
pub(crate) mod media;
pub(crate) mod my_screenshots;
pub(crate) mod option_actions;
pub(crate) mod options;
mod options_discs;
mod overlay;
pub(crate) mod player_ui;
mod playtime;
pub(crate) mod port_tip;
pub(crate) mod prefetch;
pub(crate) mod randomizer;
mod reviews;
pub(crate) mod rich;
mod side;
mod side_achievements;
pub(crate) mod side_prices;
pub(crate) mod torrent_files;
mod torrent_step;
pub(crate) mod torrent_tree;
mod transfer_ui;
#[cfg(windows)]
mod video_thread;
pub(crate) mod widgets;

/// A modal the game page opens once it is up (the repacks, the options
/// modal from the game context menu).
#[derive(Clone, Copy, Debug)]
pub enum PageModal {
    Repacks,
    Options(&'static str),
}

thread_local! {
    static PENDING_MODAL: std::cell::RefCell<Option<(String, String, PageModal)>> =
        const { std::cell::RefCell::new(None) };
}

/// The game page on `route`, opening `modal` once it has loaded.
pub fn open_page_with(route: crate::nav::GameRoute, modal: PageModal, cx: &mut gpui::App) {
    PENDING_MODAL
        .with(|p| *p.borrow_mut() = Some((route.shop.clone(), route.object_id.clone(), modal)));
    crate::shell::navigate(route.path(), cx);
}

/// A classic's RetroAchievements game id, from its LaunchBox details (the
/// cache when it is fresh). Blocking: call it on a worker.
pub(crate) fn launchbox_ra_game_id(
    db: &Arc<hydra_db::Db>,
    api: &Arc<HydraApi>,
    object_id: &str,
    language: &str,
) -> Option<i64> {
    let (details, _) = classics_data::fetch(Some(db), Some(api), object_id, language);
    classics_data::classics(details.as_ref(), None, None).ra_game_id
}

/// The open game page shows `modal` on its next frame (no navigation).
pub fn request_modal(shop: &str, object_id: &str, modal: PageModal) {
    PENDING_MODAL
        .with(|p| *p.borrow_mut() = Some((shop.to_string(), object_id.to_string(), modal)));
    crate::ui_thread::invoke(|cx| cx.refresh_windows());
}

fn take_pending_modal(shop: &str, object_id: &str) -> Option<PageModal> {
    // HYDRA_DEV_GAME_OPTIONS=<category>: the first game page opens its options there
    thread_local! {
        static DEV_OPTIONS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    if !DEV_OPTIONS.with(|d| d.replace(true))
        && let Ok(category) = std::env::var("HYDRA_DEV_GAME_OPTIONS")
    {
        return Some(PageModal::Options(Box::leak(category.into_boxed_str())));
    }
    PENDING_MODAL.with(|p| {
        let mut p = p.borrow_mut();
        if p.as_ref()
            .is_some_and(|(s, o, _)| s == shop && o == object_id)
        {
            p.take().map(|(_, _, m)| m)
        } else {
            None
        }
    })
}

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::StreamExt;
use gpui::{
    Context, EventEmitter, InteractiveElement, IntoElement, ParentElement, Render,
    ScrollWheelEvent, SharedString, Styled, Window, canvas, div, prelude::*, px,
};
use hydra_core::api::HydraApi;
use hydra_core::library::Presentation;
use hydra_media::images::Loader;
use hydra_store::{html, steam};

use crate::Args;
use crate::data::Shared;
use crate::gradients::paint_vertical;
use crate::nav::{GameRoute, NavEvent};
use crate::scroll::SmoothScroll;
use crate::shell;
use crate::theme::{self, Tween, ease, hex};

pub use media::Recipe;
pub(crate) use media::{Loaded, PageImages};

const MAX_SKELETON: Duration = Duration::from_secs(4);
/// How long after the window comes back a press still counts as the one that
/// brought it back (the activation and the press are one input, a few
/// milliseconds apart).
const ACTIVATING_PRESS: Duration = Duration::from_millis(250);
/// The description fade's height is rounded up to this many pixels, so the
/// fractional wobble of its container's height while the page scrolls doesn't
/// change the painted band (see the fade's canvas).
const FADE_HEIGHT_STEP: f32 = 64.0;
pub const HERO_HEIGHT: f32 = 350.0;
/// The blur of the hero copy the panel and the glass buttons paint in place
/// of a live backdrop blur, in the copy's own pixels.
pub(crate) const HERO_BLUR_SIGMA: f32 = 2.5;
/// The visible strip's place in taller hero art, from 0 (top) to 1 (bottom).
const HERO_MIDDLE: f32 = 0.5;

pub enum DescBlock {
    Heading(SharedString),
    Paragraph(rich::Rich),
    Bullet(rich::Rich),
    /// The image's key and source; it loads at the column's device width
    /// once the description is drawn.
    Image(String, String),
    /// A `<video autoplay muted loop>` clip: its poster's source (loaded
    /// under `key` at the column's device width once the description is
    /// drawn, like an image), the clip at `src`.
    Video {
        key: String,
        src: String,
        poster: Option<String>,
    },
    Spacer,
    Centered(Box<DescBlock>),
}

impl DescBlock {
    fn uncentered(&self) -> &Self {
        match self {
            DescBlock::Centered(inner) => inner,
            block => block,
        }
    }
}

fn desc_block(block: html::Block, image_index: &mut usize) -> DescBlock {
    let mut next_key = || {
        let key = format!("desc:{image_index}");
        *image_index += 1;
        key
    };
    match block {
        html::Block::Heading(text) => DescBlock::Heading(text.into()),
        html::Block::Paragraph(md) => DescBlock::Paragraph(rich::inline(&md)),
        html::Block::Bullet(md) => DescBlock::Bullet(rich::inline(&md)),
        html::Block::Image(src) => DescBlock::Image(next_key(), src),
        html::Block::Video { src, poster } => DescBlock::Video {
            key: next_key(),
            src,
            poster,
        },
        html::Block::Spacer => DescBlock::Spacer,
        html::Block::Centered(inner) => {
            DescBlock::Centered(Box::new(desc_block(*inner, image_index)))
        }
    }
}

pub struct MediaItem {
    pub is_video: bool,
    /// the viewer's title: the trailer's name ("Video N" without one) or
    /// "Screenshot N"
    pub title: SharedString,
    pub thumb: String,
    pub full: String,
    pub stream: Option<String>,
    /// "HD" and "480p" for a progressive trailer with two files (the
    /// quality menu without HLS renditions).
    pub sources: Vec<(SharedString, String)>,
}

/// The quality menu's sources for a trailer without HLS or DASH: "HD" (max)
/// and "480p" when it's another file. One source leaves the quality menu
/// out, so a single one is dropped here.
fn progressive_sources(movie: &steam::Movie) -> Vec<(SharedString, String)> {
    if movie.hls_h264.is_some() || movie.dash_h264.is_some() || movie.dash_av1.is_some() {
        return Vec::new();
    }
    let Some(source) = movie
        .mp4
        .as_ref()
        .filter(|s| s.max.is_some())
        .or(movie.webm.as_ref().filter(|s| s.max.is_some()))
    else {
        return Vec::new();
    };
    let mut sources = Vec::new();
    if let Some(max) = &source.max {
        sources.push(("HD".into(), max.clone()));
    }
    if let Some(sd) = source
        .sd
        .as_ref()
        .filter(|sd| Some(*sd) != source.max.as_ref())
    {
        sources.push(("480p".into(), sd.clone()));
    }
    if sources.len() < 2 {
        sources.clear();
    }
    sources
}

pub use reviews::ReviewsState;
pub(crate) use reviews::{Frame, ReviewsHost};

pub struct Gallery {
    pub index: usize,
    /// The track position in slides (450ms cubic-bezier(0.25, 1, 0.5, 1)).
    pub track: Tween,
    /// Pointer over the slide: arrows and the corner button (300ms).
    pub hover: Tween,
    pub hovering: bool,
    pub last_activity: Instant,
    /// The carousel drag: armed on press, dragging past 5px.
    pub drag: Option<Drag>,
    /// The press ended a drag: its click doesn't open or play the slide.
    pub suppress_click: bool,
    /// The corner button hides while dragging (300ms).
    pub drag_hide: Tween,
    /// The preview strip's own horizontal scroll.
    pub strip: Strip,
}

/// The preview strip (.gallery-slider__preview): it follows the pointer's
/// drag and is flung with a constant deceleration, scrolled by horizontal
/// wheels, and eased to a clicked thumb that is out of view.
#[derive(Default)]
pub struct Strip {
    /// the content offset, 0 at the start
    scroll: f32,
    anim: Option<StripAnim>,
    pub drag: Option<Drag>,
    drag_from: f32,
    pub suppress_click: bool,
    /// the furthest offset, from the last layout
    pub max: f32,
    /// The scrollbar's thumb held: where the pointer pressed, the offset
    /// then, and the offset's px per px of pointer.
    pub bar: Option<(f32, f32, f32)>,
}

#[derive(Clone, Copy)]
enum StripAnim {
    /// a smooth scroll: 380ms, an ease-in-out cubic
    Ease { from: f32, to: f32, start: Instant },
    /// a flick: `velocity` px/s slowing by 2000 px/s²
    Fling {
        from: f32,
        velocity: f32,
        start: Instant,
    },
}

impl Strip {
    const DECELERATION: f32 = 2000.0;

    pub fn offset(&self, now: Instant, max: f32) -> f32 {
        let value = match self.anim {
            None => self.scroll,
            Some(StripAnim::Ease { from, to, start }) => {
                let t = (now.duration_since(start).as_secs_f32() / 0.38).min(1.0);
                let eased = if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
                };
                from + (to - from) * eased
            }
            Some(StripAnim::Fling {
                from,
                velocity,
                start,
            }) => {
                let stop = velocity.abs() / Self::DECELERATION;
                let t = now.duration_since(start).as_secs_f32().min(stop);
                from + velocity * t - velocity.signum() * 0.5 * Self::DECELERATION * t * t
            }
        };
        value.clamp(0.0, max.max(0.0))
    }

    pub fn animating(&self, now: Instant) -> bool {
        match self.anim {
            None => false,
            Some(StripAnim::Ease { start, .. }) => now.duration_since(start).as_secs_f32() < 0.38,
            Some(StripAnim::Fling {
                velocity, start, ..
            }) => now.duration_since(start).as_secs_f32() < velocity.abs() / Self::DECELERATION,
        }
    }

    /// Stop where it is (a press, a wheel).
    fn settle(&mut self, now: Instant, max: f32) {
        self.scroll = self.offset(now, max);
        self.anim = None;
    }

    pub fn press(&mut self, x: f32, now: Instant, max: f32) {
        self.settle(now, max);
        self.suppress_click = false;
        let mut drag = Drag::new(x, 0.0);
        // the strip drags past 8px
        drag.threshold = 8.0;
        self.drag = Some(drag);
        self.drag_from = self.scroll;
    }

    pub fn drag_move(&mut self, x: f32, now: Instant, max: f32) -> bool {
        let Some(drag) = self.drag.as_mut() else {
            return false;
        };
        if !drag.moved(x, now) {
            return false;
        }
        self.scroll = (self.drag_from - drag.dx).clamp(0.0, max.max(0.0));
        true
    }

    /// The release: a fling when the last move was under 100ms ago.
    pub fn release(&mut self, now: Instant) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        self.suppress_click = drag.dragging;
        if drag.dragging
            && drag.velocity != 0.0
            && now.duration_since(drag.last_t).as_millis() < 100
        {
            self.anim = Some(StripAnim::Fling {
                from: self.scroll,
                velocity: -drag.velocity * 1000.0,
                start: now,
            });
        }
    }

    /// The scrollbar's thumb pressed: it follows the pointer from here.
    pub fn bar_press(&mut self, x: f32, ratio: f32, now: Instant, max: f32) {
        self.settle(now, max);
        self.bar = Some((x, self.scroll, ratio));
    }

    pub fn bar_move(&mut self, x: f32, max: f32) -> bool {
        let Some((start_x, from, ratio)) = self.bar else {
            return false;
        };
        self.scroll = (from + (x - start_x) * ratio).clamp(0.0, max.max(0.0));
        true
    }

    pub fn bar_release(&mut self) {
        self.bar = None;
    }

    /// A press on the scrollbar's track beside the thumb: a page step
    /// (87.5% of the view) toward it, smoothly.
    pub fn page(&mut self, forward: bool, view: f32, now: Instant, max: f32) {
        let here = self.offset(now, max);
        let step = (view * 0.875).max(1.0);
        let to = (here + if forward { step } else { -step }).clamp(0.0, max.max(0.0));
        self.anim = Some(StripAnim::Ease {
            from: here,
            to,
            start: now,
        });
        self.scroll = here;
    }

    /// Horizontal wheel or trackpad deltas, unscaled.
    pub fn wheel(&mut self, dx: f32, now: Instant, max: f32) {
        self.settle(now, max);
        self.scroll = (self.scroll - dx).clamp(0.0, max.max(0.0));
    }

    /// Eases `left..left + size` to the middle when it is out of view.
    pub fn reveal(&mut self, left: f32, size: f32, view: f32, now: Instant, max: f32) {
        let here = self.offset(now, max);
        if left < here || left + size > here + view {
            self.anim = Some(StripAnim::Ease {
                from: here,
                to: (left + size / 2.0 - view / 2.0).clamp(0.0, max.max(0.0)),
                start: now,
            });
            self.scroll = here;
        }
    }

    /// A finished animation's end becomes the resting offset.
    pub fn tick(&mut self, now: Instant, max: f32) {
        if self.anim.is_some() && !self.animating(now) {
            self.settle(now, max);
        }
    }
}

/// A horizontal drag: where it started, its last move and its speed (px/ms).
#[derive(Clone, Copy)]
pub struct Drag {
    pub start_x: f32,
    pub last_x: f32,
    pub last_t: Instant,
    pub velocity: f32,
    pub dx: f32,
    pub dragging: bool,
    /// the slide width when it started
    pub width: f32,
    /// how far the pointer goes before it drags
    pub threshold: f32,
}

impl Drag {
    pub fn new(x: f32, width: f32) -> Self {
        Drag {
            start_x: x,
            last_x: x,
            last_t: Instant::now(),
            velocity: 0.0,
            dx: 0.0,
            dragging: false,
            width,
            threshold: 5.0,
        }
    }

    /// A move to `x`: true once it drags (past 5px).
    pub fn moved(&mut self, x: f32, now: Instant) -> bool {
        if self.dragging && x == self.last_x {
            // the same move seen twice (the element and the window layer)
            return true;
        }
        let dx = x - self.start_x;
        if !self.dragging && dx.abs() > self.threshold {
            self.dragging = true;
        }
        if self.dragging {
            let elapsed = (now.duration_since(self.last_t).as_secs_f32() * 1000.0).max(1.0);
            self.velocity = (x - self.last_x) / elapsed;
            self.last_x = x;
            self.last_t = now;
            self.dx = dx;
        }
        self.dragging
    }
}

pub use lightbox::Lightbox;

pub struct GamePage {
    shared: Rc<Shared>,
    api: Arc<HydraApi>,
    args: Rc<Args>,
    pub route: GameRoute,
    achievement_target: (String, String),
    entry: Option<Presentation>,
    tx: data::Tx,
    images: media::PageImages,
    opened_at: Instant,
    logged: [bool; 3],
    // ---- data
    details_done: bool,
    details: Option<steam::AppDetails>,
    title: SharedString,
    release_date: SharedString,
    publisher: SharedString,
    desc: Vec<DescBlock>,
    desc_clips: desc_clip::DescClips,
    requirements: [Vec<rich::Line>; 2],
    languages: Vec<(String, bool)>,
    controller: &'static str,
    media: Vec<MediaItem>,
    assets: Option<steam::Assets>,
    stats: Option<data::Stats>,
    /// The sponsored prices (side_prices.rs).
    prices: side_prices::Prices,
    hltb: Option<Vec<data::Hltb>>,
    /// A custom game's IGDB game.
    custom: custom_details::State,
    /// The viewer is fullscreen, and whether it made the window fullscreen.
    os_fullscreen: bool,
    os_fullscreen_ours: bool,
    /// The store's hero and logo URLs (before custom artwork overrides them).
    store_art: (Option<String>, Option<String>),
    /// ProtonDB (Linux): `None` while loading, then the answer (if any).
    protondb: Option<Option<data::ProtonDb>>,
    similar: Option<Vec<data::Similar>>,
    achievements: Option<Vec<hydra_core::achievements::Achievement>>,
    /// The RetroAchievements game id (launchbox games)
    ra_game_id: Option<i64>,
    /// The sidebar's Details section (launchbox games)
    launchbox_details: Option<classics_data::LaunchboxDetails>,
    /// The sidebar's PC versions: this classic's PC ports.
    ports: Vec<serde_json::Value>,
    /// The PC versions first-visit tip while it is up (port_tip.rs).
    port_tip: Option<port_tip::PortTip>,
    /// The tip closed: the page takes the keys back on the next frame.
    focus_page_next_frame: bool,
    /// The classics hero's title, chip and cover (launchbox games).
    classics: Option<classics_hero::ClassicsHero>,
    /// When the bookmark's bands started sliding in.
    classics_shown: Option<Instant>,
    /// the bookmark's tv-effect.mp4, composited per frame
    bookmark_video: Option<bookmark_video::BookmarkVideo>,
    reviews: ReviewsState,
    leaderboard: lb::Leaderboard,
    leaderboards_enabled: bool,
    /// The review prompt: signed in, in the library, an hour played.
    review_prompt: bool,
    // ---- UI
    loaded: bool,
    skeleton_started: Instant,
    scroll: SmoothScroll,
    content_height: Rc<Cell<f32>>,
    viewport: Rc<Cell<Option<gpui::Bounds<gpui::Pixels>>>>,
    slide_in: Tween,
    desc_expanded: bool,
    sections: Vec<(&'static str, bool, Tween)>,
    /// Each sidebar section's chevron, turning 0.2s with its open state.
    section_chevrons: std::collections::HashMap<&'static str, Tween>,
    requirements_recommended: bool,
    gallery: Gallery,
    player: Option<media::Player>,
    /// A trailer that just stopped; its frames leave the atlas next frame.
    retired_player: Option<media::Player>,
    pointed_slide: Option<(usize, hydra_media::video::Preload)>,
    /// `video_vsync` is registered for the next vsync.
    video_vsync_pending: bool,
    video_rest: Option<gpui::Task<()>>,
    desc_height: Rc<Cell<f32>>,
    lightbox: Option<Lightbox>,
    download: download_flow::DownloadFlow,
    /// A pin/add-to-library write is running (the buttons wait); favorites
    /// show at once (services/favorites.rs).
    library_action_pending: bool,
    /// The favorite heart's fill, pop and burst.
    favorite_fx: crate::components::like_burst::LikeBurst,
    /// The Customization tab's artwork was asked for (assets::prefetch).
    artwork_prefetched: bool,
    /// The game options modal.
    options: Option<options::OptionsModal>,
    options_opener: Option<crate::components::focus::Opener>,
    options_cloud: Option<crate::cloud_save::page::OptionsGame>,
    options_achievements_requested: bool,
    /// The change playtime and reset playtime modals.
    playtime: Option<playtime::PlaytimeModal>,
    modal_blur: Tween,
    similar_page: usize,
    /// The track's x (0 or less), easing 380ms between pages.
    similar_track: Tween,
    /// The similar games carousel: the drag, the card under the pointer
    /// (1.05x over 200ms), the clip margin's 200ms hold after it leaves, the
    /// pointer over the carousel and the arrows sliding in with it (300ms).
    similar_drag: Option<Drag>,
    similar_suppress_click: bool,
    similar_hovered: Option<usize>,
    similar_hover_out: Option<Instant>,
    similar_scale: Vec<Tween>,
    similar_area_hover: bool,
    similar_arrows: [Tween; 2],
    /// From the last layout: each page's track x and where the track is.
    similar_page_xs: Vec<f32>,
    similar_track_now: f32,
    /// The hero's bars: extraction width, download width, download dim
    /// while paused, the cloud widget's sync width (0.2s each).
    hero_bars: [Tween; 4],
    native_blur: bool,
    needs_frame: bool,
    /// Slow decorative motion is on screen: a frame at most at 60 fps
    /// (pace.rs), unless something else animates.
    decorative_frame: bool,
    /// Escape and the arrow keys while the lightbox or the modal is open.
    focus: gpui::FocusHandle,
    want_focus: bool,
    /// The reviews section (scrolled into view by `?reviews=true` and the
    /// review prompt's Yes).
    reviews_anchor: BoundsCell,
    /// The page scrollbar's draggable thumb.
    thumb: crate::components::scroll_area::Thumb,
    /// The trailer was paused because the window went inactive (a game in
    /// front, alt-tab, minimized): it resumes when the window comes back.
    /// Drawing 30 frames a second behind a running game costs it FPS.
    held_while_inactive: bool,
    /// When the window coming back resumed the trailer. The press that
    /// brought the window back also lands on the page: on the trailer it
    /// would pause what the window just resumed.
    resumed_on_activation: Option<Instant>,
    /// The press on the trailer is the one that brought the window back: its
    /// click doesn't toggle playback.
    pub(crate) activating_press: bool,
    _activation: Option<gpui::Subscription>,
    /// The trailer's controls and indicators.
    pub(crate) chrome: player_ui::Chrome,
    /// The sidebar's screenshots box: made the first time it shows.
    screenshots_box: Option<gpui::Entity<crate::screenshot_ui::GameBox>>,
    /// The "Next suggestion" button (a page opened with `fromRandomizer`).
    randomizer: Option<randomizer::Randomizer>,
    /// Parts far from the viewport drawn as their height (lazy.rs).
    lazy: lazy::LazyParts,
}

impl EventEmitter<NavEvent> for GamePage {}

impl GamePage {
    pub fn new(
        shared: Rc<Shared>,
        loader: Loader,
        args: Rc<Args>,
        route: GameRoute,
        entry: Option<Presentation>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // the page loads its game itself: a hover prefetch still waiting is dropped
        prefetch::cancel(&route.shop, &route.object_id);
        let mut page = Self::new_view(shared, loader, args, route, entry, cx);
        // The skeleton never stays longer than MAX_SKELETON.
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(MAX_SKELETON).await;
            let _ = this.update(cx, |p: &mut GamePage, cx| {
                if !p.loaded {
                    p.set_loaded();
                    cx.notify();
                }
            });
        })
        .detach();

        page.update_review_prompt();
        page.start_fetching();
        page.fetch_download_options(cx);
        page.fetch_ports(cx);
        // the watcher's refreshed list for this game
        page.achievement_target = page.achievement_identity();
        crate::services::achievements::viewing(
            "game",
            &page.achievement_target.0,
            &page.achievement_target.1,
        );
        if let Some(updates) = crate::services::achievements::updates(cx) {
            cx.observe(&updates, |page: &mut GamePage, updates, cx| {
                if let Some((shop, id, list)) = updates.read(cx).last.as_ref()
                    && *shop == page.achievement_target.0
                    && *id == page.achievement_target.1
                {
                    page.achievements = Some(list.clone());
                    cx.notify();
                }
            })
            .detach();
        }
        // Play turns into Close while the game runs
        if let Some(games) = crate::services::games::entity(cx) {
            cx.observe(&games, |_, _, cx| cx.notify()).detach();
        }
        // the hero panel follows this game's download and extraction
        if let Some(downloads) = crate::services::downloads::state(cx) {
            let mut seen = 0u64;
            cx.observe(&downloads, move |page: &mut GamePage, downloads, cx| {
                let d = downloads.read(cx);
                let id = format!("{}:{}", page.route.shop, page.route.object_id);
                let ours = d.last_packet.as_ref().is_some_and(|p| p.game_id == id)
                    || d.extraction.as_ref().is_some_and(|(e, _)| *e == id)
                    // a PS4 PKG job writing this game (Play waits)
                    || d.ps4_pkg_job.as_ref().is_some_and(|j| j.game_id() == id);
                if ours || d.revision != seen {
                    seen = d.revision;
                    cx.notify();
                }
            })
            .detach();
        }
        page._activation = Some(cx.observe_window_activation(window, |page, window, cx| {
            page.on_window_activation(window.is_window_active(), cx);
        }));
        // the Steam copies' playtime and achievements sync on the page
        crate::services::steam_sync::on_game_page(
            &page.route.shop,
            &page.route.object_id,
            page.entry.as_ref(),
        );
        page
    }

    pub(crate) fn new_context_options(
        shared: Rc<Shared>,
        loader: Loader,
        args: Rc<Args>,
        route: GameRoute,
        entry: Presentation,
        category: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut page = Self::new_view(shared, loader, args, route, Some(entry), cx);
        let mut opener = crate::components::focus::Opener::default();
        opener.take(&page.focus, window, cx);
        page.options_opener = Some(opener);
        page.achievement_target = page.achievement_identity();
        page.open_options(category, window, cx);
        page
    }

    fn new_view(
        shared: Rc<Shared>,
        loader: Loader,
        args: Rc<Args>,
        route: GameRoute,
        entry: Option<Presentation>,
        cx: &mut Context<Self>,
    ) -> Self {
        let opened_at = Instant::now();
        let (tx, mut rx) = futures::channel::mpsc::unbounded();
        let (itx, mut irx) = futures::channel::mpsc::unbounded::<media::Loaded>();
        cx.spawn(async move |this, cx| {
            while let Some(msg) = rx.next().await {
                if this
                    .update(cx, |p: &mut GamePage, cx| p.on_msg(msg, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            while let Some(loaded) = irx.next().await {
                if this
                    .update(cx, |p: &mut GamePage, cx| {
                        // what the skeleton waits on, for the timing log
                        if !p.loaded && matches!(loaded.key.as_str(), "hero" | "logo") {
                            eprintln!(
                                "timing: game page {} {} in {} ms, {} ms after the click",
                                loaded.key,
                                if loaded.img.is_some() {
                                    "decoded"
                                } else {
                                    "failed"
                                },
                                loaded.millis,
                                p.opened_at.elapsed().as_millis()
                            );
                        }
                        if let Some(crate::anim_image::Picture::Still(image)) =
                            loaded.img.as_ref().map(|img| &img.image)
                        {
                            crate::images::upload_ahead(image, crate::shell::main_window, cx);
                        }
                        p.images.finish(loaded);
                        p.lazy.refresh();
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let api = Arc::new(HydraApi::new(shared.db.clone(), hydra_store::http_client()));
        let title: SharedString = entry
            .as_ref()
            .map(|e| e.game.title().to_string())
            .unwrap_or_else(|| route.title.clone())
            .into();
        GamePage {
            images: media::PageImages::new(loader, itx),
            api,
            args: args.clone(),
            entry,
            tx,
            opened_at,
            logged: [false; 3],
            details_done: false,
            details: None,
            title,
            release_date: SharedString::default(),
            publisher: SharedString::default(),
            desc: Vec::new(),
            desc_clips: desc_clip::DescClips::default(),
            requirements: [Vec::new(), Vec::new()],
            languages: Vec::new(),
            controller: "none",
            media: Vec::new(),
            assets: None,
            stats: None,
            prices: Default::default(),
            hltb: None,
            os_fullscreen: false,
            os_fullscreen_ours: false,
            protondb: None,
            store_art: (None, None),
            similar: None,
            achievements: None,
            ra_game_id: None,
            launchbox_details: None,
            ports: Vec::new(),
            port_tip: None,
            focus_page_next_frame: false,
            classics: None,
            classics_shown: None,
            bookmark_video: None,
            reviews: ReviewsState {
                sort: "newest",
                loading: true,
                ..Default::default()
            },
            leaderboard: lb::Leaderboard::new(
                crate::data::local_storage(&shared.db, "leaderboard-period")
                    .map(|p| p.trim_matches('"').to_string())
                    .filter(|p| p == "week" || p == "all")
                    .unwrap_or_else(|| "week".into()),
            ),
            leaderboards_enabled: crate::data::local_storage(&shared.db, "features")
                .is_some_and(|f| f.contains("GLOBAL_LEADERBOARDS")),
            review_prompt: false,
            loaded: false,
            skeleton_started: opened_at,
            scroll: SmoothScroll::default(),
            content_height: Rc::new(Cell::new(0.0)),
            viewport: Rc::new(Cell::new(None)),
            slide_in: Tween::new(0.0, 300.0, |t| theme::cubic_bezier(0.33, 1.0, 0.68, 1.0, t)),
            desc_expanded: false,
            section_chevrons: Default::default(),
            sections: [
                "pcversions",
                "achievements",
                "leaderboard",
                "stats",
                "prices",
                "screenshots",
                "hltb",
                "controller",
                "requirements",
                "language",
            ]
            .into_iter()
            .map(|k| {
                (
                    k,
                    true,
                    // a section's content opens and closes over 0.3s, ease
                    Tween::new(1.0, 300.0, theme::ease),
                )
            })
            .collect(),
            requirements_recommended: false,
            gallery: Gallery {
                index: 0,
                track: Tween::new(0.0, 450.0, |t| theme::cubic_bezier(0.25, 1.0, 0.5, 1.0, t)),
                hover: Tween::new(0.0, 300.0, |t| theme::cubic_bezier(0.4, 0.0, 0.2, 1.0, t)),
                hovering: false,
                last_activity: Instant::now(),
                drag: None,
                suppress_click: false,
                drag_hide: Tween::new(0.0, 300.0, ease),
                strip: Strip::default(),
            },
            player: None,
            retired_player: None,
            pointed_slide: None,
            video_vsync_pending: false,
            video_rest: None,
            desc_height: Rc::new(Cell::new(0.0)),
            lightbox: None,
            download: Default::default(),
            library_action_pending: false,
            favorite_fx: Default::default(),
            artwork_prefetched: false,
            options: None,
            options_opener: None,
            options_cloud: None,
            options_achievements_requested: false,
            playtime: None,
            modal_blur: Tween::new(0.0, 300.0, ease),
            similar_page: 0,
            // 380ms between pages
            similar_track: Tween::new(0.0, 380.0, |t| theme::cubic_bezier(0.25, 1.0, 0.5, 1.0, t)),
            similar_drag: None,
            similar_suppress_click: false,
            similar_hovered: None,
            similar_hover_out: None,
            similar_scale: Vec::new(),
            similar_area_hover: false,
            similar_arrows: [
                Tween::new(0.0, 300.0, |t| theme::cubic_bezier(0.4, 0.0, 0.2, 1.0, t)),
                Tween::new(0.0, 300.0, |t| theme::cubic_bezier(0.4, 0.0, 0.2, 1.0, t)),
            ],
            similar_page_xs: Vec::new(),
            similar_track_now: 0.0,
            hero_bars: [
                Tween::new(0.0, 200.0, ease),
                Tween::new(0.0, 200.0, ease),
                Tween::new(1.0, 200.0, ease),
                Tween::new(0.0, 200.0, ease),
            ],
            native_blur: args.native_blur,
            held_while_inactive: false,
            resumed_on_activation: None,
            activating_press: false,
            _activation: None,
            chrome: player_ui::Chrome::default(),
            screenshots_box: None,
            custom: Default::default(),
            randomizer: None,
            lazy: Default::default(),
            needs_frame: false,
            decorative_frame: false,
            focus: cx.focus_handle(),
            // the page takes the keys when it opens
            want_focus: true,
            reviews_anchor: Default::default(),
            thumb: Default::default(),
            achievement_target: (route.shop.clone(), route.object_id.clone()),
            route,
            shared,
        }
    }

    /// The player's fullscreen button: inline opens the viewer fullscreen;
    /// in the viewer it toggles fullscreen.
    pub(crate) fn toggle_video_fullscreen(&mut self, variant: player_ui::Variant, now: Instant) {
        match variant {
            player_ui::Variant::Inline => {
                if let Some(index) = self.player.as_ref().map(|p| p.index) {
                    self.open_lightbox(index, true, now);
                }
            }
            _ => self.lightbox_toggle_fullscreen(now),
        }
        self.chrome.wake();
    }

    /// Whether a press now is the one that brings the window back to a held
    /// trailer. The activation comes before the press on Windows and after
    /// it elsewhere, so both orders count.
    pub(crate) fn press_activates_trailer(&self) -> bool {
        self.held_while_inactive
            || self
                .resumed_on_activation
                .is_some_and(|at| at.elapsed() < ACTIVATING_PRESS)
    }

    fn on_window_activation(&mut self, active: bool, cx: &mut Context<Self>) {
        // the cloud save status and file browser check again on focus
        if active {
            crate::cloud_save::page::on_window_focus();
        }
        let Some(player) = self.player.as_mut() else {
            self.held_while_inactive = false;
            return;
        };
        if !active && player.playing {
            player.toggle();
            log::debug!("video: paused, the window lost the focus");
            self.held_while_inactive = true;
            cx.notify();
        } else if active && std::mem::take(&mut self.held_while_inactive) && !player.playing {
            player.toggle();
            log::debug!("video: resumed, the window has the focus again");
            self.resumed_on_activation = Some(Instant::now());
            cx.notify();
        }
    }

    /// The game's custom hero and logo (Edit game > Hero / Logo) win over
    /// the store's. Re-run when the library reloads, so a change shows
    /// without leaving the page.
    fn apply_custom_art(&mut self) {
        let Some(assets) = self.assets.as_mut() else {
            return;
        };
        let record: Option<serde_json::Value> = crate::app::db().get_in(
            hydra_db::keys::GAMES,
            &hydra_db::keys::game(&self.route.shop, &self.route.object_id),
        );
        let custom = |key: &str| -> Option<String> {
            self.entry
                .as_ref()
                .and_then(|e| e.game.str(key))
                .or_else(|| record.as_ref().and_then(|r| r.get(key)?.as_str()))
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        };
        let own = |asset_type: &str| -> Option<String> {
            use hydra_core::artwork;
            let game = record.as_ref()?.as_object()?;
            let (shop, object_id) = (&self.route.shop, &self.route.object_id);
            let picks = artwork::selection(&crate::app::db(), shop, object_id);
            artwork::custom_game_url(game, picks.as_ref(), asset_type)
        };
        // a custom game has no store artwork under its own
        let (hero, logo) = if self.route.shop == "custom" {
            (own("hero"), own("logo"))
        } else {
            (
                custom("customHeroImageUrl").or_else(|| self.store_art.0.clone()),
                custom("customLogoImageUrl").or_else(|| self.store_art.1.clone()),
            )
        };
        if assets.hero != hero {
            self.images.forget("hero");
            self.images.forget("hero-blur");
            assets.hero = hero.clone();
        }
        if assets.logo != logo {
            self.images.forget("logo");
            assets.logo = logo.clone();
        }
        // the skeleton waits on these: ahead of the thumbnails already queued
        if let Some(hero) = &hero {
            self.images.request_first("hero", hero, Recipe::Full);
            if !self.native_blur {
                self.images.request_first(
                    "hero-blur",
                    hero,
                    Recipe::Blur {
                        sigma: HERO_BLUR_SIGMA,
                    },
                );
            }
        }
        if let Some(logo) = &logo {
            self.images.request_first("logo", logo, prefetch::LOGO);
        }
    }

    /// Where the hero's visible strip sits in taller art: the store hero's
    /// own position, the middle for a custom hero.
    fn hero_position_y(&self) -> f32 {
        self.assets
            .as_ref()
            .filter(|a| a.hero == self.store_art.0)
            .and_then(|a| a.hero_position_y)
            .unwrap_or(HERO_MIDDLE)
    }

    /// The viewer's fullscreen also makes the window fullscreen (over the
    /// task bar), and leaving it restores the window unless it was
    /// fullscreen before.
    fn sync_os_fullscreen(&mut self, window: &mut Window) {
        let want = self.lightbox.as_ref().is_some_and(|lb| lb.fullscreen);
        if want && !self.os_fullscreen {
            self.os_fullscreen = true;
            self.os_fullscreen_ours = !window.is_fullscreen();
            if self.os_fullscreen_ours {
                window.toggle_fullscreen();
            }
        } else if !want && self.os_fullscreen {
            self.os_fullscreen = false;
            if std::mem::take(&mut self.os_fullscreen_ours) && window.is_fullscreen() {
                window.toggle_fullscreen();
            }
        }
    }

    /// The library was (re)loaded: the hero's actions (favorite, pin, play or
    /// download, in library or not) and the review prompt follow the entry.
    /// A game removed from the library goes back to `None`.
    pub fn set_entry(&mut self, entry: Option<Presentation>, cx: &mut Context<Self>) {
        let first = self.entry.is_none() && entry.is_some();
        self.entry = entry;
        // a page opened before its library row loaded (no title in the
        // route): the title from the game's library row
        if self.title.is_empty()
            && let Some(title) = self
                .entry
                .as_ref()
                .map(|e| e.game.title().to_string())
                .filter(|t| !t.is_empty())
        {
            self.title = title.into();
        }
        let identity = self.achievement_identity();
        if identity != self.achievement_target
            && !crate::services::achievements::uses_retro_achievements(&self.api, &self.route.shop)
        {
            self.achievement_target = identity;
            self.achievements = None;
            crate::services::achievements::viewing(
                "game",
                &self.achievement_target.0,
                &self.achievement_target.1,
            );
            self.refetch_achievements();
        }
        self.lazy.refresh();
        self.apply_custom_art();
        cx.notify();
        if first {
            self.update_review_prompt();
            self.reviews_refresh_playtime();
            crate::services::steam_sync::on_game_page(
                &self.route.shop,
                &self.route.object_id,
                self.entry.as_ref(),
            );
            cx.notify();
        }
    }

    pub(crate) fn achievement_identity(&self) -> (String, String) {
        if self.route.shop != "launchbox"
            && self.route.shop != "custom"
            && let Some(member) = self
                .entry
                .as_ref()
                .and_then(|e| e.members.get(e.operational))
        {
            return (member.shop().to_string(), member.object_id().to_string());
        }
        (self.route.shop.clone(), self.route.object_id.clone())
    }

    pub(super) fn record_identity(
        &self,
        game: &serde_json::Map<String, serde_json::Value>,
    ) -> (String, String) {
        let missing = game.is_empty()
            || game.get("isDeleted").and_then(serde_json::Value::as_bool) == Some(true);
        self.entry
            .as_ref()
            .filter(|_| missing)
            .and_then(|e| e.members.get(e.operational))
            .map(|m| (m.shop().to_string(), m.object_id().to_string()))
            .unwrap_or_else(|| (self.route.shop.clone(), self.route.object_id.clone()))
    }

    fn update_review_prompt(&mut self) {
        let play_time = self
            .entry
            .as_ref()
            .map(|e| e.game.displayed_play_time() as f64)
            .unwrap_or(0.0);
        self.review_prompt = self.route.shop != "custom"
            && self.entry.is_some()
            && crate::data::cached_user(&self.shared.db).is_some()
            && play_time >= 60.0 * 60.0 * 1000.0;
    }

    fn start_fetching(&mut self) {
        let (shop, id) = (self.route.shop.clone(), self.route.object_id.clone());
        let db = self.shared.db.clone();
        let locale = crate::app::i18n().language().to_string();
        let app_id = if shop == "steam" {
            id.parse::<u64>().unwrap_or(0)
        } else {
            0
        };
        if shop == "custom" {
            // custom games have no assets of a shop, and their details come
            // from IGDB; the page skips the stats, achievements, ProtonDB,
            // leaderboard and reviews
            self.fetch_custom_details();
            let _ = self
                .tx
                .unbounded_send(data::Msg::Assets(steam::Assets::default()));
            return;
        }
        if app_id > 0 {
            data::fetch_details(db.clone(), app_id, locale.clone(), self.tx.clone());
        }
        if shop == "epic" {
            epic_details::fetch(
                db.clone(),
                self.api.clone(),
                id.clone(),
                locale.clone(),
                self.tx.clone(),
            );
        }
        // with a RetroAchievements key, a classic's achievements come from
        // RetroAchievements once its details answered
        let retro_achievements =
            crate::services::achievements::uses_retro_achievements(&self.api, &shop);
        if shop == "launchbox" {
            // a classic's LaunchBox details and assets come together
            let (api, tx) = (self.api.clone(), self.tx.clone());
            let (object_id, language) = (id.clone(), locale.clone());
            let db = db.clone();
            std::thread::spawn(move || {
                let started = Instant::now();
                let (details, assets) =
                    classics_data::fetch(Some(&db), Some(&api), &object_id, &language);
                // the position is the store hero's, not a selected one's
                let (store_hero, hero_position_y) = classics_data::store_hero(assets.as_ref());
                // the artwork selection applied over the assets (the hero,
                // logo and the classics cover's grid)
                let selection: Option<serde_json::Map<String, serde_json::Value>> = db.get_in(
                    hydra_db::keys::ARTWORK_SELECTION,
                    &hydra_db::keys::game("launchbox", &object_id),
                );
                let assets = hydra_core::library::compose_assets_with_artwork(
                    assets.and_then(|a| a.as_object().cloned()),
                    selection.as_ref(),
                )
                .map(serde_json::Value::Object);
                let parsed = details.as_ref().and_then(|data| {
                    hydra_store::steam::parse_app_details(
                        &serde_json::json!({ "0": { "success": true, "data": data } }),
                        0,
                    )
                });
                let field = |key: &str| {
                    assets
                        .as_ref()
                        .and_then(|a| a.get(key))
                        .and_then(serde_json::Value::as_str)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                };
                let hero = field("libraryHeroImageUrl");
                let artwork = hydra_store::steam::Assets {
                    hero_position_y: hero_position_y.filter(|_| hero == store_hero),
                    hero,
                    logo: field("logoImageUrl"),
                    cover: field("coverImageUrl"),
                    library: field("libraryImageUrl"),
                    icon: field("iconUrl"),
                };
                let game: Option<serde_json::Value> = db.get_in(
                    hydra_db::keys::GAMES,
                    &hydra_db::keys::game("launchbox", &object_id),
                );
                let classics =
                    classics_data::classics(details.as_ref(), assets.as_ref(), game.as_ref());
                let _ = tx.unbounded_send(data::Msg::Classics(classics));
                let _ = tx.unbounded_send(data::Msg::Assets(artwork));
                let _ =
                    tx.unbounded_send(data::Msg::Details(parsed, started.elapsed().as_millis()));
                if retro_achievements {
                    crate::services::achievements::viewing("game", "launchbox", &object_id);
                    let ra_game_id = details
                        .as_ref()
                        .and_then(|d| d.get("retroAchievementsGameId"))
                        .and_then(serde_json::Value::as_i64);
                    let list = crate::services::achievements::retro_achievements(
                        &api,
                        &db,
                        "launchbox",
                        &object_id,
                        ra_game_id,
                    );
                    let _ = tx.unbounded_send(data::Msg::Achievements {
                        shop: "launchbox".to_string(),
                        object_id: object_id.clone(),
                        list,
                    });
                }
            });
        } else {
            if app_id == 0 && shop != "epic" {
                // a shop with no details
                self.details_done = true;
            }
            data::fetch_assets(
                db.clone(),
                self.api.clone(),
                shop.clone(),
                id.clone(),
                app_id,
                self.tx.clone(),
            );
        }
        data::fetch_stats(
            self.api.clone(),
            db.clone(),
            shop.clone(),
            id.clone(),
            self.tx.clone(),
        );
        if crate::pages::catalogue::show_proton() {
            data::fetch_protondb(self.api.clone(), shop.clone(), id.clone(), self.tx.clone());
        }
        data::fetch_hltb(
            self.api.clone(),
            shop.clone(),
            id.clone(),
            crate::app::i18n().t("game_details.hours"),
            crate::app::i18n().t("game_details.minutes"),
            self.tx.clone(),
        );
        data::fetch_similar(
            self.api.clone(),
            db.clone(),
            shop.clone(),
            id.clone(),
            self.tx.clone(),
        );
        if !retro_achievements {
            self.achievement_target = self.achievement_identity();
            data::fetch_achievements(
                self.api.clone(),
                db.clone(),
                self.achievement_target.0.clone(),
                self.achievement_target.1.clone(),
                self.tx.clone(),
            );
        }
        // the ranking card loads on the next frame (it needs the App)
        self.leaderboard.open_pending = self.leaderboards_enabled;
        self.load_reviews(true);
    }

    fn load_reviews(&mut self, reset: bool) {
        self.reviews.request += 1;
        self.reviews.loading = true;
        let skip = if reset {
            0
        } else {
            self.reviews.page * hydra_core::reviews::REVIEWS_PAGE_SIZE
        };
        data::fetch_reviews(
            self.api.clone(),
            self.route.shop.clone(),
            self.route.object_id.clone(),
            skip,
            self.reviews.sort.to_string(),
            reset,
            self.reviews.request,
            self.tx.clone(),
        );
    }

    pub fn tr(&self, key: &str) -> SharedString {
        self.shared.tr(key)
    }

    fn set_loaded(&mut self) {
        self.loaded = true;
        self.slide_in.set(1.0, Instant::now());
    }

    fn on_msg(&mut self, msg: data::Msg, cx: &mut Context<Self>) {
        self.lazy.refresh();
        match msg {
            data::Msg::Details(details, millis) => {
                eprintln!(
                    "game: shop details in {millis} ms ({}), {} ms after the click",
                    if details.is_some() { "ok" } else { "none" },
                    self.opened_at.elapsed().as_millis()
                );
                self.show_details(details, cx);
            }
            data::Msg::Custom(answer) => {
                self.apply_custom_details(answer, cx);
                cx.notify();
            }
            data::Msg::Classics(classics) => {
                self.ra_game_id = classics.ra_game_id;
                self.launchbox_details = Some(classics.details.clone());
                self.set_classics(classics, crate::app::scale());
                cx.notify();
            }
            data::Msg::Assets(assets) => {
                eprintln!(
                    "timing: game page assets {} ms after the click (hero {}, logo {})",
                    self.opened_at.elapsed().as_millis(),
                    assets.hero.as_deref().unwrap_or("none"),
                    assets.logo.as_deref().unwrap_or("none")
                );
                self.store_art = (assets.hero.clone(), assets.logo.clone());
                self.assets = Some(assets);
                self.apply_custom_art();
            }
            data::Msg::Stats(stats) => self.stats = Some(stats),
            data::Msg::Prices { request, answer } => self.prices.answered(request, answer),
            data::Msg::Hltb(list) => self.hltb = Some(list),
            data::Msg::ProtonDb(answer) => self.protondb = Some(answer),
            data::Msg::Similar(list) => self.similar = Some(list),
            data::Msg::Achievements {
                shop,
                object_id,
                list,
            } => {
                if (shop, object_id) == self.achievement_target {
                    self.achievements = Some(list);
                }
            }
            data::Msg::Reviews {
                page,
                reset,
                request,
            } => {
                if request == self.reviews.request {
                    self.on_reviews_page(page, reset);
                }
            }
            data::Msg::ReviewsFailed(request) => {
                if request == self.reviews.request {
                    self.reviews_set_loading(false);
                }
            }
        }
        cx.notify();
    }

    /// The NSFW confirmation: Continue closes it; Go back, the X and Escape
    /// leave the page (no click-outside-to-close).
    fn nsfw_warning(&mut self, cx: &mut Context<Self>) {
        let i18n = crate::app::i18n();
        let page = cx.entity().downgrade();
        let shown = page.clone();
        // the page blurs 20px under it
        self.modal_blur.set(1.0, Instant::now());
        crate::components::modal::confirm(
            crate::components::modal::Confirm::new(
                i18n.t("game_details.nsfw_content_title").into(),
                i18n.t_with(
                    "game_details.nsfw_content_description",
                    &[("title", self.title.to_string().into())],
                )
                .into(),
                i18n.t("game_details.allow_nsfw_content").into(),
                i18n.t("game_details.refuse_nsfw_content").into(),
                false,
                move |_, cx| {
                    let _ = shown.update(cx, |page, cx| {
                        page.modal_blur.set(0.0, Instant::now());
                        cx.notify();
                    });
                },
            )
            .pinned_with_cancel(move |_, cx| {
                let _ = page.update(cx, |page, cx| {
                    page.modal_blur.set(0.0, Instant::now());
                    cx.emit(NavEvent::Back);
                    cx.notify();
                });
            }),
            cx,
        );
    }

    /// The about section without a description: the no_shop_details text
    /// (nothing for custom games, which never get here).
    fn no_shop_details(&self) -> DescBlock {
        DescBlock::Paragraph(rich::Rich::plain(self.tr("game_details.no_shop_details")))
    }

    fn show_details(&mut self, details: Option<steam::AppDetails>, cx: &mut Context<Self>) {
        // Steam's "Adult Only Sexual Content" descriptor (3) asks first,
        // unless Settings turned it off
        let nsfw = details
            .as_ref()
            .is_some_and(|d| d.content_descriptor_ids.contains(&3));
        self.apply_details(details);
        if nsfw && !crate::services::prefs::flag(&crate::services::prefs::get(), "disableNsfwAlert")
        {
            self.nsfw_warning(cx);
        }
    }

    fn apply_details(&mut self, details: Option<steam::AppDetails>) {
        self.details_done = true;
        let Some(details) = details else {
            self.desc = vec![self.no_shop_details()];
            return;
        };
        // a custom game keeps the title the user gave it
        if !details.name.is_empty() && self.route.shop != "custom" {
            self.title = details.name.clone().into();
        }
        self.release_date = hydra_i18n::date::format_release_date(
            crate::app::i18n().language(),
            &details.release_date,
        )
        .into();
        self.publisher = details
            .publishers
            .first()
            .cloned()
            .unwrap_or_default()
            .into();
        self.controller = match details.controller_support {
            steam::ControllerSupport::Full => "full",
            steam::ControllerSupport::Partial => "partial",
            steam::ControllerSupport::None => "none",
        };
        let requirements = |html: Option<&str>, kind: &str| {
            let md = html
                .filter(|h| !h.is_empty())
                .map(html::requirements_markdown)
                .unwrap_or_else(|| {
                    crate::app::i18n().t_with(
                        &format!("game_details.no_{kind}_requirements"),
                        &[("gameTitle", details.name.clone().into())],
                    )
                });
            rich::lines(&md)
        };
        self.requirements = [
            requirements(details.pc_requirements.minimum.as_deref(), "minimum"),
            requirements(
                details.pc_requirements.recommended.as_deref(),
                "recommended",
            ),
        ];
        self.languages = html::languages(&details.supported_languages);
        // the gallery: trailers first, then screenshots
        self.media = details
            .movies
            .iter()
            .enumerate()
            .map(|(i, m)| MediaItem {
                is_video: true,
                title: if m.name.is_empty() {
                    crate::app::tr_with(
                        "game_details.video",
                        &[("number", (i + 1).to_string().as_str().into())],
                    )
                } else {
                    m.name.clone().into()
                },
                thumb: m.thumbnail.clone(),
                full: m.thumbnail.clone(),
                stream: m.best_source().map(str::to_string),
                sources: progressive_sources(m),
            })
            .chain(
                details
                    .screenshots
                    .iter()
                    .enumerate()
                    .map(|(i, s)| MediaItem {
                        is_video: false,
                        title: crate::app::tr_with(
                            "game_details.screenshot",
                            &[("number", (i + 1).to_string().as_str().into())],
                        ),
                        thumb: s.thumbnail.clone(),
                        full: s.full.clone(),
                        stream: None,
                        sources: Vec::new(),
                    }),
            )
            .collect();
        if self.player.is_none() && self.pointed_slide.is_none() {
            self.point_at_slide(self.gallery.index, true);
        }
        let mut image_index = 0;
        self.desc = html::about_to_blocks(&details.about_the_game)
            .into_iter()
            .map(|block| desc_block(block, &mut image_index))
            .collect();
        if details.about_the_game.is_empty() && self.route.shop != "custom" {
            self.desc = vec![self.no_shop_details()];
        }
        // HYDRA_DEV_DESC_IMAGE=<url or path>: a description image first (dev)
        if let Ok(src) = std::env::var("HYDRA_DEV_DESC_IMAGE") {
            self.desc
                .insert(0, DescBlock::Image("desc:dev".into(), src));
        }
        for (i, item) in self.media.iter().enumerate() {
            let thumb = item.thumb.clone();
            self.images
                .request(&format!("thumb:{i}"), &thumb, Recipe::MaxWidth(320));
        }
        self.details = Some(details);
    }

    fn startup_settled(&self) -> bool {
        let Some(assets) = &self.assets else {
            return false;
        };
        (assets.hero.is_none() || self.images.settled("hero"))
            && (assets.logo.is_none() || self.images.settled("logo"))
    }

    /// Keep full-size frames only around the carousel slide and the viewer slide.
    fn update_media_window(&mut self) {
        let count = self.media.len();
        let mut wanted = HashSet::new();
        for center in [
            Some(self.gallery.index),
            self.lightbox.as_ref().map(|l| l.index),
        ]
        .into_iter()
        .flatten()
        {
            for i in center.saturating_sub(1)..=(center + 1).min(count.saturating_sub(1)) {
                wanted.insert(i);
            }
        }
        // the viewer's leaving layer keeps its image while it fades
        if let Some(lb) = self.lightbox.as_ref() {
            wanted.extend(lb.slots.iter().copied().filter(|i| *i < count));
        }
        for key in self.images.keys_with_prefix("full:") {
            let i: usize = key[5..].parse().unwrap_or(usize::MAX);
            if !wanted.contains(&i) {
                self.images.forget(&key);
            }
        }
        for i in wanted {
            if let Some(item) = self.media.get(i) {
                let url = item.full.clone();
                self.images
                    .request(&format!("full:{i}"), &url, Recipe::Full);
            }
        }
    }

    /// Check the playing trailer at the next vsync (`video_vsync`).
    fn schedule_video_vsync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.video_rest = None;
        if std::mem::replace(&mut self.video_vsync_pending, true) {
            return;
        }
        let page = cx.entity().downgrade();
        window.on_next_frame(move |window, cx| {
            let _ = page.update(cx, |page, cx| page.video_vsync(window, cx));
        });
    }

    /// The trailer's presenter between draws. A 30 fps trailer used to ask
    /// for every animation frame, so the whole page (and its blurs) was drawn
    /// at the display's rate, 144-240 times a second on fast monitors. Now
    /// each vsync only polls the player, and the page draws when what it
    /// shows changed and it is on screen: once per video frame, as a
    /// browser's compositor does, and not at all while it is scrolled away.
    fn video_vsync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.video_vsync_pending = false;
        let still = self.chrome.still_over_video(Instant::now());
        let Some(player) = self.player.as_mut().filter(|p| p.playing) else {
            return;
        };
        let on_screen = player.on_screen() && !crate::services::covered::is_covered(window);
        #[cfg(windows)]
        player.present_apart(window, on_screen);
        match player.poll_change() {
            // Only the video moved (its frame is in the slot the scene
            // paints): the last scene is drawn again, with no render, layout
            // or paint of the page.
            media::Change::SlotFrame if on_screen && still => window.request_present(),
            media::Change::None => {}
            media::Change::Presented if still || !on_screen => {}
            _ if on_screen => {
                // the render presents it and checks again at the next vsync
                cx.notify();
                return;
            }
            _ => {}
        }
        if !on_screen {
            // frames due while nobody sees them leave right away
            player.drop_retired(window);
        }
        if !player.playing {
            return;
        }
        let Some(rest) = player.rests_for(on_screen, still) else {
            self.schedule_video_vsync(window, cx);
            return;
        };
        self.video_rest = Some(cx.spawn_in(window, async move |page, cx| {
            cx.background_executor().timer(rest).await;
            let _ = page.update_in(cx, |page, window, cx| page.video_vsync(window, cx));
        }));
    }

    /// The trailer on the current slide plays (muted autoplay), others stop.
    fn sync_video(&mut self) {
        let index = self
            .lightbox
            .as_ref()
            .map(|l| l.index)
            .unwrap_or(self.gallery.index);
        let Some(item) = self.media.get(index) else {
            return;
        };
        if !item.is_video {
            if let Some(p) = self.player.as_mut()
                && p.playing
            {
                p.toggle();
            }
            return;
        }
        if self.player.as_ref().is_some_and(|p| p.index == index) {
            return;
        }
        if let Some(url) = item.stream.clone() {
            // with `autoplayGameTrailers` off, the trailer waits for its big
            // play button. It waits on software rendering too: each video
            // frame is drawn on the CPU.
            let autoplay = crate::services::prefs::get()
                .get("autoplayGameTrailers")
                .and_then(serde_json::Value::as_bool)
                != Some(false)
                && !crate::theme::software_rendering();
            let next = self.media[index + 1..]
                .iter()
                .find_map(|item| item.stream.clone().filter(|_| item.is_video));
            self.retired_player = self.player.take();
            self.player = Some(media::Player::open(
                index,
                url,
                item.sources.clone(),
                self.args.video_height,
                autoplay,
                next,
            ));
        }
    }

    pub fn point_at_slide(&mut self, index: usize, is_pointed: bool) {
        self.pointed_slide.take_if(|(pointed, _)| *pointed == index);
        if !is_pointed || self.player.as_ref().is_some_and(|p| p.index == index) {
            return;
        }
        let item = self.media.get(index).filter(|item| item.is_video);
        if let Some(url) = item.and_then(|item| item.stream.clone()) {
            let preload = media::preload(url, self.args.video_height);
            self.pointed_slide = Some((index, preload));
        }
    }

    /// The gallery drag's offset with the edge friction (a quarter past the
    /// first or the last slide).
    pub fn gallery_resisted(&self, dx: f32) -> f32 {
        let last = self.media.len().saturating_sub(1);
        let index = self.gallery.index;
        if (index == 0 && dx > 0.0) || (index == last && dx < 0.0) {
            dx * 0.25
        } else {
            dx
        }
    }

    pub fn gallery_drag_move(&mut self, x: f32, now: Instant) -> bool {
        let Some(drag) = self.gallery.drag.as_mut() else {
            return false;
        };
        let was = drag.dragging;
        let dragging = drag.moved(x, now);
        if dragging && !was {
            self.gallery.drag_hide.set(1.0, now);
        }
        dragging
    }

    /// The release: a flick (over 0.35px/ms) steps one slide, else the
    /// nearest slide; the track eases there from where it was let go.
    pub fn gallery_drag_end(&mut self, now: Instant) {
        let Some(drag) = self.gallery.drag.take() else {
            return;
        };
        self.gallery.suppress_click = drag.dragging;
        if !drag.dragging || self.media.is_empty() {
            return;
        }
        let index = self.gallery.index;
        let width = drag.width.max(1.0);
        let at = index as f32 - self.gallery_resisted(drag.dx) / width;
        let flick = if drag.velocity > 0.35 {
            -1
        } else if drag.velocity < -0.35 {
            1
        } else {
            0
        };
        let delta = if flick != 0 {
            flick
        } else {
            (-drag.dx / width).round() as i32
        };
        let target = (index as i32 + delta).clamp(0, self.media.len() as i32 - 1) as usize;
        self.gallery.track.jump(at);
        self.gallery.drag_hide.set(0.0, now);
        self.go_to(target, now);
    }

    pub fn go_to(&mut self, index: usize, now: Instant) {
        if index >= self.media.len() {
            return;
        }
        self.gallery.index = index;
        self.gallery.track.set(index as f32, now);
        self.update_media_window();
        self.sync_video();
    }

    fn max_scroll(&self) -> f32 {
        let viewport = self
            .viewport
            .get()
            .map(|b| f32::from(b.size.height))
            .unwrap_or(1000.0);
        (self.content_height.get() - viewport).max(0.0)
    }

    fn on_wheel(&mut self, event: &ScrollWheelEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.lightbox.is_some() || self.download.is_open() || self.options.is_some() {
            return;
        }
        if self.scroll.wheel(event, self.max_scroll(), Instant::now()) {
            cx.notify();
        }
        cx.stop_propagation();
    }

    /// The viewer: Escape closes, the arrows step; the modal closes on Escape.
    fn on_key(&mut self, event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let now = Instant::now();
        let key = event.keystroke.key.as_str();
        // Escape closes the PC versions tip
        if key == "escape" {
            self.close_port_tip(cx);
        }
        // the viewer's keys
        if self.lightbox.is_some() {
            if self.lightbox_key(key, event.keystroke.modifiers.shift, now) {
                cx.stop_propagation();
                cx.notify();
            }
        } else if key == "escape"
            && (self.close_playtime(cx)
                || self.close_torrent_step_on_escape(cx)
                || self.close_top_download_modal(cx))
        {
            cx.stop_propagation();
        } else if key == "escape" && self.options.as_ref().is_some_and(|o| !o.anim.closing) {
            self.close_options(cx);
            cx.stop_propagation();
        } else if self.focus.is_focused(window) && self.page_key(event, now) {
            // (only the page itself: a focused field inside keeps its keys)
            cx.stop_propagation();
            cx.notify();
        }
    }

    /// The page's keys: the gallery shortcuts while it is on screen (F
    /// fullscreen; on a playing trailer M, Space and the arrows), then the
    /// scroll keys (arrows 40px, Space / Page Down ~ a viewport, Home / End)
    /// gliding 0.2s.
    fn page_key(&mut self, event: &gpui::KeyDownEvent, now: Instant) -> bool {
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        if self.lightbox.is_some() || mods.platform || mods.control || mods.alt {
            return false;
        }
        let viewport = self
            .viewport
            .get()
            .map(|b| f32::from(b.size.height))
            .unwrap_or(1000.0);
        let offset = self.scroll.offset(now);
        let gallery_in_view = offset < 1000.0 && offset + viewport > 450.0;
        if self.loaded && gallery_in_view {
            let index = self.gallery.index;
            if key == "f" {
                self.open_lightbox(index, true, now);
                return true;
            }
            let trailer = self.media.get(index).is_some_and(|m| m.is_video)
                && self.player.as_ref().is_some_and(|p| p.index == index);
            // A / D seek like the arrows (W / S have no inline shortcut)
            let media_key = player_ui::resolve_media_key(key);
            if trailer
                && !mods.shift
                && matches!(media_key, "m" | "space" | "left" | "right")
                && player_ui::on_key(self, media_key, mods.shift)
            {
                return true;
            }
        }
        if self.download.is_open() || self.options.is_some() {
            return false;
        }
        let max = self.max_scroll();
        // a key during a key glide continues from where that one ends
        let base = if self.scroll.animating(now) {
            self.scroll.target()
        } else {
            offset
        };
        let page = viewport * 0.875;
        let target = match key {
            "down" => base + 40.0,
            "up" => base - 40.0,
            "pagedown" => base + page,
            "space" if !mods.shift => base + page,
            "pageup" => base - page,
            "space" => base - page,
            "home" => 0.0,
            "end" => max,
            _ => return false,
        };
        self.scroll.glide_out(target, max, now, 200.0);
        true
    }

    /// Scrolls to the reviews' top, gliding like a page key.
    pub(crate) fn scroll_to_reviews(&mut self, cx: &mut Context<Self>) {
        let (Some(anchor), Some(viewport)) = (self.reviews_anchor.get(), self.viewport.get())
        else {
            return;
        };
        let now = Instant::now();
        let top = self.scroll.offset(now) + f32::from(anchor.origin.y - viewport.origin.y);
        self.scroll.glide_out(top, self.max_scroll(), now, 200.0);
        cx.notify();
    }

    /// `?reviews=true`: the reviews 500ms after the page opens.
    pub fn scroll_to_reviews_later(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |page, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(500))
                .await;
            let _ = page.update(cx, |page, cx| page.scroll_to_reviews(cx));
        })
        .detach();
    }

    /// The page closes: its images and video frames leave the GPU atlas.
    /// A composited bookmark frame (bookmark_video's worker).
    pub(super) fn on_bookmark_frame(
        &mut self,
        image: image::RgbaImage,
        window: &mut Window,
    ) -> bool {
        self.bookmark_video
            .as_mut()
            .is_none_or(|video| video.take_frame(image, window))
    }

    pub fn release(&mut self, window: &mut Window) {
        if let Some(cloud) = self.options_cloud.take() {
            cloud.restore();
        }
        // leaving the page from a fullscreen viewer gives the window back
        self.os_fullscreen = false;
        if std::mem::take(&mut self.os_fullscreen_ours) && window.is_fullscreen() {
            window.toggle_fullscreen();
        }
        if let Some(mut video) = self.bookmark_video.take() {
            video.release();
        }
        self.images.release(window);
        self.desc_clips.release();
        assets::release(window);
        if let Some(mut p) = self.player.take() {
            p.release(window);
        }
        if let Some(mut p) = self.retired_player.take() {
            p.release(window);
        }
    }

    fn log_timing(&mut self, which: usize, label: &str) {
        if !self.logged[which] {
            self.logged[which] = true;
            eprintln!(
                "timing: game page {label} {} ms after the click",
                self.opened_at.elapsed().as_millis()
            );
        }
    }

    fn everything_loaded(&self) -> bool {
        self.loaded
            && self.details_done
            && (self.route.shop == "custom"
                || (!self.reviews.loading
                    && self.similar.is_some()
                    && self.stats.is_some()
                    && self.hltb.is_some()))
            && self.desc.iter().all(|b| match b.uncentered() {
                DescBlock::Image(key, _) => self.images.settled(key),
                DescBlock::Video { key, poster, .. } => {
                    poster.is_none() || self.images.settled(key)
                }
                _ => true,
            })
            && (0..self.media.len()).all(|i| self.images.settled(&format!("thumb:{i}")))
            && (self.media.is_empty()
                || self.images.settled(&format!("full:{}", self.gallery.index)))
    }
}

impl Render for GamePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.refresh_download_options(cx);
        if self.options_opener.is_some() {
            return self.render_context_options(window, cx);
        }
        crate::shell::set_window_title(Some(&self.title), window);
        let now = Instant::now();
        if std::mem::take(&mut self.want_focus) {
            self.focus.focus(window, cx);
        }
        crate::shell::set_page_focus(Some(&self.focus));
        self.sync_os_fullscreen(window);
        self.images.drop_evicted(window);
        if let Some(p) = self.retired_player.as_mut() {
            p.release(window);
        }
        self.retired_player = None;

        // the ranking card, the review check and the screenshots box ask on
        // the first frame, under the skeleton (they need the App, not the
        // details)
        if std::mem::take(&mut self.leaderboard.open_pending) {
            self.lb_open(cx);
        }
        if !self.reviews.opened {
            self.reviews.opened = true;
            self.reviews_open(cx);
        }
        self.screenshots_entity(cx);
        self.sync_prices();

        // ---- startup: details applied + hero/logo settled (the page shows
        // once the details and their assets are in, with no minimum
        // skeleton time)
        if !self.loaded && self.details_done && self.startup_settled() {
            self.set_loaded();
            self.update_media_window();
            self.sync_video();
            if self.args.lightbox && !self.media.is_empty() {
                self.open_lightbox(0, true, now);
            }
            // HYDRA_DEV_EPIC_CLOUD: the options' Epic Games section instead
            // HYDRA_DEV_EPIC_LAUNCH: the launch failure's modals
            if self.args.modal && self.open_dev_epic_launch(cx) {
                // opened above
            } else if self.args.modal && self.open_dev_download_settings(cx) {
                // HYDRA_DEV_DOWNLOAD_SETTINGS: the download settings modal
            } else if self.args.modal && std::env::var_os("HYDRA_DEV_EPIC_CLOUD").is_some() {
                self.open_options("epic_cloud", window, cx);
            } else if self.args.modal {
                self.open_repacks(cx);
                // HYDRA_DEV_EPIC_INSTALL: the Epic install modal over it
                if std::env::var_os("HYDRA_DEV_EPIC_INSTALL").is_some() {
                    self.open_epic_install(cx);
                }
            }
        }
        // a menu asked for one of this page's modals (open_page_with)
        if self.loaded
            && let Some(modal) = take_pending_modal(&self.route.shop, &self.route.object_id)
        {
            match modal {
                PageModal::Repacks => self.open_repacks(cx),
                PageModal::Options(category) => self.open_options(category, window, cx),
            }
        }
        if !self.loaded && self.details_done && self.startup_settled() {
            self.needs_frame = true;
        }
        self.log_timing(0, "first frame");
        if self.loaded && self.images.get("hero").is_some() {
            self.log_timing(1, "hero art painted");
        }
        if self.everything_loaded() {
            self.log_timing(2, "everything loaded");
            // the page is done: the Customization tab's SteamGridDB artwork
            // loads behind it, one tab at a time (assets.rs)
            if !std::mem::replace(&mut self.artwork_prefetched, true) {
                assets::prefetch(&self.route.shop, &self.route.object_id);
            }
        }

        // ---- video presenter
        let mut video_running = false;
        if let Some(player) = self.player.as_mut() {
            player.tick();
            player.drop_retired(window);
            video_running = player.playing;
        }

        let max = self.max_scroll();
        // a scrollbar drag since the last frame
        if let Some(dragged) = self.thumb.take_pending() {
            self.scroll.set(dragged.clamp(0.0, max));
        }
        self.scroll.clamp(max);
        let offset = self.scroll.offset(now);
        crate::frames::FRAMES.with(|f| f.borrow_mut().offset = offset);
        let mut animating = self.scroll.animating(now)
            || self.slide_in.running(now)
            || self.gallery.track.running(now)
            || self.gallery.hover.running(now)
            || self.gallery.drag_hide.running(now)
            || self.gallery.strip.animating(now)
            || self.similar_track.running(now)
            || self.hero_bars.iter().any(|t| t.running(now))
            || self.similar_scale.iter().any(|t| t.running(now))
            || self.similar_arrows.iter().any(|t| t.running(now))
            || self
                .similar_hover_out
                .is_some_and(|at| now.duration_since(at) < Duration::from_millis(220))
            || self.modal_blur.running(now)
            || self.download.running(now)
            || self.options.as_ref().is_some_and(|o| o.anim.running(now))
            || self.playtime.as_ref().is_some_and(|m| m.anim.running(now))
            || self.download.pulsing()
            || self.sections.iter().any(|s| s.2.running(now))
            || self.section_chevrons.values().any(|t| t.running(now));
        // a playing trailer redraws the page when its next frame shows,
        // not at every vsync (video_vsync)
        if video_running {
            self.schedule_video_vsync(window, cx);
        }

        let viewport = self.viewport.clone();
        let content_height = self.content_height.clone();
        // parts far from the viewport are their height (lazy.rs); all of
        // them are built while the page loads or its heights animate
        let build_all = !self.loaded
            || self.slide_in.running(now)
            || self.sections.iter().any(|s| s.2.running(now));
        let is_spread = !crate::theme::software_rendering()
            && self
                .player
                .as_ref()
                .is_some_and(media::Player::is_shown_by_page);
        self.lazy
            .begin(offset, self.viewport.get(), build_all, is_spread);
        let hero = self.lazy_part("hero", |p| {
            Some(p.render_hero(now, window, cx).into_any_element())
        });
        let body = self.render_body(now, window, cx);
        self.port_tip_frame(window, cx);
        let sidebar = self
            .has_sidebar()
            .then(|| self.render_sidebar(now, window, cx));
        let overlays = self.render_overlays(now, window, cx);
        let randomizer = self.render_randomizer(now, window, cx);
        animating |= std::mem::take(&mut self.needs_frame);
        animating |= self.lazy.is_refreshing();
        animating |= self.player.is_some() && self.chrome.running(now);
        if animating {
            window.request_animation_frame();
            shell::animating();
        }
        if (std::mem::take(&mut self.decorative_frame) || !self.loaded)
            && !animating
            && !crate::anim_image::paused(window, cx)
        {
            crate::pace::request_frame(window, crate::pace::DECORATIVE);
        }

        let blur = self.modal_blur.value(now);
        let page_w = viewport
            .get()
            .map(|b| f32::from(b.size.width))
            .unwrap_or(1200.0);
        let content_w = page_w - 9.0;
        let viewport_h = viewport
            .get()
            .map(|b| f32::from(b.size.height))
            .unwrap_or(1000.0);
        let content_h = self.content_height.get();
        self.thumb.set_view(cx.entity_id());
        let thumb = self.thumb.clone();
        let scrollbar = (content_h > viewport_h).then(|| {
            crate::components::scroll_area::scrollbar(viewport_h, content_h, offset, max, thumb)
        });

        let page = div()
            .absolute()
            .left_0()
            .top(px(-offset))
            .w(px(content_w))
            .flex()
            .flex_col()
            .child(
                canvas(
                    move |b, _, _| content_height.set(f32::from(b.size.height)),
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .children(hero)
            // .game-details__description-container
            .child(
                div()
                    .relative()
                    .w_full()
                    .flex()
                    .p(px(24.))
                    .gap(px(24.))
                    .map(|d| {
                        crate::custom_theme::apply::surface(
                            d,
                            crate::custom_theme::slot::GAME_DETAILS_DESCRIPTION_CONTAINER,
                            0.,
                        )
                    })
                    .when(
                        !crate::custom_theme::apply::has_background(
                            crate::custom_theme::slot::GAME_DETAILS_DESCRIPTION_CONTAINER,
                        ),
                        |d| {
                            d.child(
                                canvas(
                                    |_, _, _| (),
                                    |bounds, _, window, _| {
                                        // the dark background at the top fading to the background by
                                        // the middle, on a box 64px-rounded up and clipped to the
                                        // container: the container's height wobbles by a fraction of a
                                        // pixel as parts of the page are built and dropped while it
                                        // scrolls, and a band a pixel taller is a changed primitive,
                                        // which redraws the whole page instead of shifting it (the
                                        // midpoint moves by at most 32px of a fade from #0d0d0d to
                                        // #121212: no visible change).
                                        let h = f32::from(bounds.size.height);
                                        let tall = gpui::Bounds {
                                            origin: bounds.origin,
                                            size: gpui::size(
                                                bounds.size.width,
                                                px((h / FADE_HEIGHT_STEP).ceil()
                                                    * FADE_HEIGHT_STEP),
                                            ),
                                        };
                                        window.with_content_mask(
                                            Some(gpui::ContentMask {
                                                bounds,
                                                ..Default::default()
                                            }),
                                            |window| {
                                                paint_vertical(
                                                    window,
                                                    tall,
                                                    &[
                                                        (hex(theme::DARK_BACKGROUND), 0.0),
                                                        (hex(theme::BACKGROUND), 0.5),
                                                        (hex(theme::BACKGROUND), 1.0),
                                                    ],
                                                    gpui::Corners::default(),
                                                );
                                            },
                                        );
                                    },
                                )
                                .absolute()
                                .inset_0(),
                            )
                        },
                    )
                    .child(body)
                    .children(sidebar),
            )
            // the page blur: only under the NSFW warning, to hide the content
            // (blur(20px), 0.3s); other modals keep the shared backdrop alone
            .when(blur > 0.001, |d| d.blur(px(20.0 * blur)));

        div()
            .id("game-page")
            .relative()
            .size_full()
            .overflow_hidden()
            // body: 14px Noto Sans, line-height normal (1.362 for its metrics)
            .text_size(px(theme::BODY_SIZE))
            .line_height(gpui::relative(1.362))
            .bg(hex(theme::BACKGROUND))
            .map(crate::custom_theme::apply::page_root)
            // section.game-details__container
            .relative()
            .map(|d| {
                crate::custom_theme::apply::surface(d, crate::custom_theme::slot::GAME_DETAILS, 0.)
            })
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            // a click or a key may change what the parts hold: all of them
            // are built for the next frame (lazy.rs)
            .capture_any_mouse_down(cx.listener(|p, _, _, _| p.lazy.refresh()))
            .capture_any_mouse_up(cx.listener(|p, _, _, _| p.lazy.refresh()))
            .capture_key_down(cx.listener(|p, _, _, _| p.lazy.refresh()))
            .on_scroll_wheel(cx.listener(Self::on_wheel))
            .on_mouse_move(cx.listener(player_ui::on_move))
            .on_mouse_up(gpui::MouseButton::Left, cx.listener(player_ui::on_up))
            .on_mouse_up_out(gpui::MouseButton::Left, cx.listener(player_ui::on_up))
            .child(
                canvas(move |b, _, _| viewport.set(Some(b)), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .child(page)
            .children(scrollbar)
            .children(randomizer)
            .children(overlays)
            .into_any_element()
    }
}

#[allow(dead_code)]
fn _unused(_: &dyn Fn(f32) -> f32) {
    let _ = ease;
}
