//! The downloads page: the hero (the active download, or the empty drop
//! zone), the progress and network panels, then the queued, paused and
//! completed downloads; the download menu (`menu.rs`), the move mode and
//! mouse drag and drop (`moves.rs`), the generated-ZIP pause confirmation.
//!
//! The hero's background is the library hero's animated hero layers (one
//! game's art crossfades to the next) under the overlay gradient; an
//! active download shows its logo (or title) and Pause / Resume Download
//! in the art's accent colour, and Cancel. The progress and network panels
//! under it are drawn from the download record and the live stats (the
//! speed history and the peak, from Big Picture's downloads store).

mod chart;
mod menu;
mod moves;
mod question;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, BoxShadow, Context, FontWeight, ImageSource, InteractiveElement, IntoElement,
    ObjectFit, ParentElement, Rgba, ScrollHandle, SharedString, Styled, StyledImage, WeakEntity,
    Window, div, img, prelude::*, px,
};
use hydra_bp_data::download_moves::{Area, MoveMode};
use hydra_bp_data::downloads::{
    DownloadsPageGames, download_cover_image_url, download_logo_image_url, download_meta_label,
    downloads_page_games, format_progress, format_transfer,
};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_core::library::LibraryGame;
use hydra_downloads::eta::Eta;

use super::super::app::BigPicture;
use super::library::art::{self, Canvas, Made, Premul};
use crate::big_picture::components::button::{Button, Size, Variant};
use crate::big_picture::components::controller_button_glyph::controller_button_glyph;
use crate::big_picture::components::{css, exact, icon, outline_around_border};
use crate::big_picture::nav::{self, Handler, elements::FocusItem, elements::Group};
use crate::big_picture::theme;
use crate::theme::{black, rgba8, white};

const PAGE_REGION_ID: &str = "downloads-page";
const SCROLL_ID: &str = "page";
/// Samples in the speed history.
const SPEED_HISTORY: usize = 120;

fn main_focus_id(game_id: &str) -> String {
    format!("downloads-main-{game_id}")
}

fn options_focus_id(game_id: &str) -> String {
    format!("downloads-options-{game_id}")
}

/// The focus id of a card's primary action.
fn primary_focus_id(game_id: &str) -> String {
    format!("downloads-primary-{game_id}")
}

/// The focus id of the hero's Pause / Resume button.
fn hero_primary_focus_id() -> String {
    HERO_PAUSE_RESUME_ID.into()
}

const HERO_ACTIONS_REGION_ID: &str = "downloads-hero-actions";
const HERO_PAUSE_RESUME_ID: &str = "downloads-hero-pause-resume-button";
const HERO_CANCEL_ID: &str = "downloads-hero-cancel-button";

/// `#rrggbb` of a colour (for the contrast text colour).
fn hex_of(c: Rgba) -> String {
    let byte = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
    format!(
        "#{:02x}{:02x}{:02x}",
        byte(c.color.red),
        byte(c.color.green),
        byte(c.color.blue)
    )
}

/// The stats panels' state, from the active download and the network
/// stats.
pub(in crate::big_picture) struct LiveStats {
    title: String,
    pub(in crate::big_picture) progress: f64,
    pub(in crate::big_picture) progress_label: String,
    pub(in crate::big_picture) transfer: String,
    pub(in crate::big_picture) eta: String,
    speed: String,
    peak: String,
    /// The speed history's samples, zeros first.
    speed_history: Vec<f64>,
    downloader: Option<String>,
    seeds_peers: Option<(u64, u64)>,
}

/// A speed in the unit the user picked (megabytes or bits per second).
fn format_speed(value: f64) -> String {
    if crate::app::preference("showDownloadSpeedInMegabytes") {
        format!("{}/s", crate::data::format_bytes(value))
    } else {
        hydra_bp_data::downloads::format_bit_rate(value)
    }
}

/// The active download's stats against Big Picture's downloads store (the
/// live packet, the speed history and the peak).
pub(in crate::big_picture) fn live_stats(active: Option<&LibraryGame>) -> LiveStats {
    let (packet, mut history, peak) = crate::big_picture::with_downloads_store(|store| {
        let id = active.map(|g| g.id()).unwrap_or_default();
        (
            store.last_packet.clone(),
            store
                .speed_history_by_game_id
                .get(id)
                .map(|h| h.iter().copied().collect::<Vec<_>>())
                .unwrap_or_default(),
            store.peak_speed_by_game_id.get(id).copied().unwrap_or(0.),
        )
    });
    if history.len() < SPEED_HISTORY {
        let mut padded = vec![0.; SPEED_HISTORY - history.len()];
        padded.append(&mut history);
        history = padded;
    }
    let idle = LiveStats {
        title: "Waiting Download".into(),
        progress: 0.,
        progress_label: "0%".into(),
        transfer: "-- / --".into(),
        eta: "--".into(),
        speed: "0 B/s".into(),
        peak: "0 B/s".into(),
        speed_history: history.clone(),
        downloader: None,
        seeds_peers: None,
    };
    let Some(game) = active else {
        return idle;
    };
    let Some(download) = game.download() else {
        return idle;
    };
    let number = |key: &str| download.get(key).and_then(|v| v.as_f64());
    let status = game.download_status();
    let paused = status == Some("paused");
    let extracting = download
        .get("extracting")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let packet = packet.filter(|p| p.game_id == game.id());
    let live = !paused && packet.is_some();
    let checking = live && packet.as_ref().is_some_and(|p| p.is_checking_files);
    let record_progress = number("progress").unwrap_or(0.);
    let progress = match &packet {
        Some(p) if live && !p.is_downloading_metadata => p.progress,
        _ => record_progress,
    };
    let record_bytes = number("bytesDownloaded");
    let (bytes, size) = match &packet {
        Some(p) if live => (Some(p.bytes_downloaded), p.file_size.or(number("fileSize"))),
        _ => (record_bytes, number("fileSize")),
    };
    // the ETA: from now to now + the time remaining, with a suffix
    let eta = packet
        .as_ref()
        .filter(|_| live && !extracting)
        .and_then(|p| match Eta::from_ms(p.time_remaining) {
            Eta::In(ms) => {
                let now = crate::app::now_ms();
                let language = crate::app::i18n().language().to_string();
                Some(hydra_bp_data::format::format_distance(
                    &language,
                    now + ms,
                    now,
                    true,
                ))
            }
            Eta::VeryLong => Some(crate::app::tr("downloads.eta_very_long").to_string()),
            Eta::Stalled | Eta::Unknown => None,
        });
    // Resume: an error or a paused hero
    let resume = paused || status == Some("error");
    let transfer = if checking {
        crate::app::tr("downloads.checking_files").to_string()
    } else {
        format_transfer(bytes, size, crate::data::format_bytes)
            .or_else(|| bytes.map(crate::data::format_bytes))
            .unwrap_or_else(|| "-- / --".into())
    };
    let torrent = download.get("downloader").and_then(|v| v.as_i64())
        == Some(hydra_core::repacks::Downloader::Torrent as i64);
    let zero_speed = extracting
        || packet
            .as_ref()
            .is_none_or(|p| p.is_checking_files || p.is_downloading_metadata);
    LiveStats {
        title: if resume {
            "Paused Download".into()
        } else {
            "Download In Progress".into()
        },
        progress,
        progress_label: format_progress(Some(progress)),
        transfer,
        eta: eta.unwrap_or_else(|| "--".into()),
        speed: if resume || zero_speed {
            "0 B/s".into()
        } else {
            format_speed(packet.as_ref().and_then(|p| p.download_speed).unwrap_or(0.))
        },
        peak: format_speed(peak),
        speed_history: history,
        downloader: Some(download_meta_label(game)),
        seeds_peers: (!resume && torrent)
            .then_some(packet.as_ref())
            .flatten()
            .map(|p| (p.num_seeds, p.num_peers)),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Variant2 {
    Queued,
    Paused,
    Completed,
}

impl Variant2 {
    fn area(self) -> Option<Area> {
        match self {
            Variant2::Queued => Some(Area::Queue),
            Variant2::Paused => Some(Area::Paused),
            Variant2::Completed => None,
        }
    }
}

/// What a pause warning was opened for.
#[derive(Clone, Copy)]
enum PauseRequest {
    Pause,
    Move(Option<usize>),
}

/// What the completed item's seed button does.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SeedAction {
    Pause,
    Resume,
}

/// The seed action: stop a seeding torrent, resume a finished one.
fn seed_action(game: &LibraryGame) -> Option<SeedAction> {
    let download = game.download()?;
    let status = download.get("status").and_then(|v| v.as_str());
    if status == Some("seeding") {
        return Some(SeedAction::Pause);
    }
    let torrent = download.get("downloader").and_then(|v| v.as_i64())
        == Some(hydra_core::repacks::Downloader::Torrent as i64);
    (status == Some("complete") && torrent).then_some(SeedAction::Resume)
}

pub struct DownloadsPage {
    this: WeakEntity<BigPicture>,
    scroll: ScrollHandle,
    layout: Option<hydra_downloads::layout::Layout>,
    layout_generation: Option<u64>,
    layout_loading: bool,
    card_fx: super::library::CardFxHandle,
    /// The executable picker's file explorer.
    picker_explorer: crate::big_picture::modals::file_explorer::FileExplorerModal,
    /// The open download menu.
    menu: Option<menu::DownloadMenu>,
    /// The move mode, while it is on.
    move_mode: Option<MoveMode>,
    /// The move mode's last placement key and area.
    last_move_key: Option<String>,
    last_move_area: Option<Area>,
    /// A cross-section move mode preview: the nav's auto-scroll is
    /// suppressed.
    cross_section: bool,
    /// The optimistic layout after a commit.
    optimistic: Option<moves::Optimistic>,
    /// A press on a card and the drag it may become.
    drag: Option<moves::Drag>,
    /// The next click on a card doesn't open it (it ended a drop).
    suppress_open: bool,
    /// A focus id to focus once it shows.
    pending_focus: Option<String>,
    /// The real areas (active, queued, ...) and the rendered ones.
    actual: DownloadsPageGames,
    shown: DownloadsPageGames,
    drop_rects: Rc<RefCell<moves::DropRects>>,
    scroll_tween: Option<moves::ScrollTween>,
    /// The pending pause warning.
    pause_warning: Option<(LibraryGame, PauseRequest)>,
    pause_motion: crate::big_picture::components::modal::ModalMotion,
    /// The question before files go, and its motion.
    question: Option<question::Question>,
    question_motion: crate::big_picture::components::modal::ModalMotion,
    /// The hero's background layers: the base, and an incoming one (another
    /// game's art) hidden until its picture (and the accent taken from it) is
    /// ready, then faded in over the base (0.3s cubic-bezier(0.33, 1, 0.68, 1))
    /// and promoted; a failed picture drops it. The library hero's layers
    /// (`HeroState`).
    hero_bg: super::library::hero::HeroState,
    /// The displayed hero's accent colour (the stats' icons, bars and fill).
    hero_accent: Option<Rgba>,
}

impl DownloadsPage {
    pub fn new(this: WeakEntity<BigPicture>) -> Self {
        DownloadsPage {
            this,
            scroll: ScrollHandle::new(),
            layout: None,
            layout_generation: None,
            layout_loading: false,
            card_fx: super::library::CardFxHandle::default(),
            picker_explorer: crate::big_picture::modals::file_explorer::FileExplorerModal::new(
                picker_explorer_access,
                "downloads-executable-picker",
            ),
            menu: None,
            move_mode: None,
            last_move_key: None,
            last_move_area: None,
            cross_section: false,
            optimistic: None,
            drag: None,
            suppress_open: false,
            pending_focus: None,
            actual: DownloadsPageGames::default(),
            shown: DownloadsPageGames::default(),
            drop_rects: Rc::default(),
            scroll_tween: None,
            pause_warning: None,
            pause_motion: Default::default(),
            question: None,
            question_motion: Default::default(),
            hero_bg: Default::default(),
            hero_accent: None,
        }
    }

    /// Opens the pause warning for `request`.
    fn open_pause_warning(&mut self, game: &LibraryGame, request: PauseRequest) {
        self.pause_warning = Some((game.clone(), request));
        self.pause_motion = Default::default();
        self.pause_motion.set_visible(true, Instant::now());
    }

    /// The generated-ZIP pause confirmation: Pause runs the request
    /// confirmed, Keep downloading closes it.
    fn render_pause_warning(&mut self, window: &mut Window) {
        use crate::big_picture::modals::confirmation::{self, ConfirmationModal};
        // mounted until its exit has played
        if !self.pause_motion.mounted(Instant::now()) {
            return;
        }
        let tr = crate::app::tr;
        let modal = ConfirmationModal {
            layer_id: "downloads-generated-zip-pause".into(),
            title: tr("downloads.generated_zip_pause_title"),
            description: tr("downloads.generated_zip_pause_message"),
            confirm_label: tr("downloads.pause"),
            cancel_label: tr("downloads.generated_zip_keep_downloading"),
            on_close: menu::page_handler(&self.this, |page, _, _| {
                page.pause_warning = None;
                page.pause_motion.set_visible(false, Instant::now());
            }),
            // Pause
            on_confirm: menu::page_handler(&self.this, |page, _, cx| {
                page.pause_motion.set_visible(false, Instant::now());
                let Some((game, request)) = page.pause_warning.take() else {
                    return;
                };
                match request {
                    PauseRequest::Pause => {
                        crate::services::downloads::pause(game.shop(), game.object_id(), true)
                    }
                    PauseRequest::Move(index) => {
                        let index = index.unwrap_or(page.actual.paused.len());
                        moves::run_placement(
                            &game,
                            hydra_bp_data::download_moves::Commit::ToPaused(index),
                            true,
                            cx,
                        );
                    }
                }
            }),
            loading: false,
            danger: false,
            close_on_backdrop: true,
            style: confirmation::style(window),
            power_buttons: false,
        }
        .render(&self.pause_motion, window);
        if let Some(modal) = modal {
            crate::big_picture::components::modal::layer_portal(modal);
        }
    }

    /// The download layout: read again whenever the library reloads (a
    /// downloads update reloads it).
    fn refresh_layout(&mut self) {
        let generation = crate::big_picture::library::with_store(|store| store.generation());
        if self.layout_loading || self.layout_generation == Some(generation) {
            return;
        }
        self.layout_loading = true;
        let db = crate::app::db();
        crate::ui_thread::spawn(
            "bp-download-layout",
            move || hydra_bp_data::downloads::read_download_layout(&db),
            move |layout, cx| {
                if let Some(root) = crate::big_picture::root() {
                    root.update(cx, |root, cx| {
                        let page = &mut root.pages.downloads;
                        page.layout = Some(layout);
                        page.layout_generation = Some(generation);
                        page.layout_loading = false;
                        cx.notify();
                    });
                }
            },
        );
    }

    pub fn render(&mut self, window: &mut Window, cx: &mut Context<BigPicture>) -> AnyElement {
        // the header's title, "Downloads", goes through the shell's `exact`
        // ("Download" in English)

        art::begin_frame();
        crate::big_picture::init_downloads_store();
        self.refresh_layout();
        let actual = match &self.layout {
            Some(layout) => crate::big_picture::library::with_store(|store| {
                downloads_page_games(store.download_library(), layout)
            }),
            None => DownloadsPageGames::default(),
        };
        let has_downloads = actual.has_downloads();
        // the drop's click came with the release: the next frame opens cards
        // again
        if self.drag.is_none() {
            self.suppress_open = false;
        }
        let games = self.rendered_games(actual);
        self.shown = games.clone();
        if self.drag.as_ref().is_some_and(|d| d.started) {
            self.drag_frame();
        }
        self.tick_scroll(window);
        self.move_screen_actions();
        // a pending focus: focused once it shows
        if let Some(id) = self.pending_focus.take() {
            nav::request_focus_when_available(&id, window);
        }
        // a cross-section preview, in the render that moves the card (the page
        // suppresses the nav's auto-scroll)
        let placement_area = self
            .move_mode
            .as_ref()
            .and_then(|m| m.layout.placement())
            .map(|p| p.area());
        // (a memo of the placement's kind: it holds until the kind changes)
        match placement_area {
            None => self.cross_section = false,
            Some(area) if self.last_move_area != Some(area) => {
                self.cross_section = matches!(
                    (self.last_move_area, area),
                    (Some(Area::Queue), Area::Paused) | (Some(Area::Paused), Area::Queue)
                );
            }
            Some(_) => {}
        }
        let content = nav::elements::in_scroll(SCROLL_ID, || {
            if !has_downloads {
                return self.render_empty(window);
            }
            Group::vertical(PAGE_REGION_ID).scope(|| {
                let hero = self.render_hero(games.active.as_ref(), window);
                let stats = self.render_stats(games.active.as_ref());
                let queued = self.render_section(
                    "Queued",
                    &games.queued,
                    Variant2::Queued,
                    "Drag downloads here to line them up for automatic start.",
                    window,
                );
                let paused = self.render_section(
                    "Paused",
                    &games.paused,
                    Variant2::Paused,
                    "Downloads you pause manually will stay here until you move them.",
                    window,
                );
                let completed = (!games.completed.is_empty()).then(|| {
                    self.render_section(
                        "Downloads Completed",
                        &games.completed,
                        Variant2::Completed,
                        "",
                        window,
                    )
                });
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .gap(px(20.))
                    .px(px(theme::spacing(16.)))
                    .pb(px(40.))
                    .child(nav::elements::region_probe(PAGE_REGION_ID))
                    .child(hero)
                    .child(stats)
                    .child(queued)
                    .child(paused)
                    .children(completed)
                    .into_any_element()
            })
        });
        let ghost = self.render_drag_ghost(window);
        art::end_frame(window);
        let picker = self.picker_explorer.render(window, cx);
        let menu = self.render_menu(window);
        let drag_layer = self.drag_layer(window);
        self.render_pause_warning(window);
        self.render_question(window);
        self.move_effects(window);
        let scroll = div()
            .id("scroll-area-page")
            .relative()
            .size_full()
            .child(nav::elements::scroll_probe(SCROLL_ID, &self.scroll))
            .child(
                div()
                    .id("scroll-area-box-page")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    // the page's background inside the scroller's layer (text on
                    // it is LCD)
                    .child(div().min_h_full().bg(theme::background()).child(content)),
            );
        div()
            .relative()
            .size_full()
            .child(
                div()
                    .absolute()
                    .top(px(-theme::HEADER_HEIGHT))
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .bg(theme::background())
                    .child(scroll),
            )
            .children(picker)
            .children(menu)
            .children(drag_layer)
            .children(ghost)
            .into_any_element()
    }

    /// The native drag image: the dragged card under the pointer at the
    /// grabbed offset, at the drag image's opacity.
    fn render_drag_ghost(&mut self, window: &mut Window) -> Option<AnyElement> {
        let drag = self.drag.as_ref().filter(|d| d.started)?;
        let (source, area, pointer, grab, (w, h)) = (
            drag.source.clone(),
            drag.area,
            drag.pointer,
            drag.grab,
            drag.card_size,
        );
        let variant = match area {
            Area::Queue => Variant2::Queued,
            Area::Paused => Variant2::Paused,
            // the hero's drag image: its title over the art is not drawn
            Area::Hero => return None,
        };
        let game = self
            .actual
            .queued
            .iter()
            .chain(&self.actual.paused)
            .find(|g| g.id() == source)?
            .clone();
        let card = self.render_card_body(&game, variant, true, window);
        let origin = pointer - grab;
        Some(
            gpui::deferred(
                gpui::anchored().position(origin).child(
                    div()
                        .w(px(w))
                        .h(px(h))
                        .opacity(0.75)
                        .opacity_group()
                        .child(card),
                ),
            )
            .priority(3)
            .into_any_element(),
        )
    }

    /// No downloads: "No downloads yet".
    fn render_empty(&self, _window: &mut Window) -> AnyElement {
        Group::vertical(PAGE_REGION_ID).scope(|| {
            div()
                .relative()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(theme::spacing(2.)))
                .size_full()
                .min_h(px(600.))
                .child(nav::elements::region_probe(PAGE_REGION_ID))
                .child(
                    div()
                        .text_size(px(32.))
                        .font_weight(FontWeight::BOLD)
                        .line_height(theme::normal_line_height(32.))
                        .text_color(theme::text())
                        .child(exact("No downloads yet")),
                )
                .child(
                    div()
                        .text_color(theme::text_secondary())
                        .child(exact("Start a download to see it here.")),
                )
                .into_any_element()
        })
    }

    /// The hero: the empty drop zone, or the active download.
    fn render_hero(&mut self, active: Option<&LibraryGame>, window: &mut Window) -> AnyElement {
        // the empty hero brightens 1.08 while a drop targets it: GPUI has no
        // brightness filter; the empty hero's only ink is its text on the page
        // colour, so the colours are scaled instead
        let drop_active = self
            .drag
            .as_ref()
            .is_some_and(|d| d.target == Some(hydra_bp_data::download_moves::Target::Hero));
        let bright = |mut c: Rgba| {
            if drop_active {
                c.color.red = (c.color.red * 1.08).min(1.);
                c.color.green = (c.color.green * 1.08).min(1.);
                c.color.blue = (c.color.blue * 1.08).min(1.);
            }
            c
        };
        // the background layers (each an animated hero image: the library
        // hero's), and the accent colour taken from the art
        let scale = window.scale_factor();
        let (w, h) = (
            ((f32::from(window.viewport_size().width) - 88. - 128.) * scale).round() as u32,
            (550. * scale).round() as u32,
        );
        let src = active
            .and_then(download_cover_image_url)
            .unwrap_or_default();
        let (layers, accent) =
            super::library::hero::background_layers(&mut self.hero_bg, &src, w, h, window);
        self.hero_accent = active.and(accent);
        let content = match active {
            None => div()
                .flex()
                .flex_col()
                .justify_end()
                .items_start()
                .gap(px(12.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(
                            div()
                                .text_size(px(32.))
                                .font_weight(FontWeight::BOLD)
                                .line_height(theme::normal_line_height(32.))
                                .text_color(bright(theme::text()))
                                .child(exact("Drop here to start now")),
                        )
                        .child(
                            div()
                                .text_color(bright(theme::text_secondary()))
                                .child(exact(
                                    "Drag a paused or queued download here to make it active.",
                                )),
                        ),
                )
                .into_any_element(),
            Some(game) => self.render_active_hero(game, accent, window),
        };
        // the overlay: transparent at the top to the background at 97%, its
        // midpoint at 44%
        let overlay = super::library::hero::overlay_gradient(h)
            .image()
            .map(|image| {
                img(ImageSource::Render(image))
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Fill)
            });
        div()
            .id("downloads-hero")
            .relative()
            .flex_none()
            .w_full()
            .h(px(550.))
            .overflow_hidden()
            .bg(theme::background())
            .children(layers)
            .children(overlay)
            .child(
                // the hero's content, a drop target
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .pb(px(72.))
                    .child(moves::rect_probe(&self.drop_rects, |r| &mut r.hero))
                    .child(content),
            )
            .into_any_element()
    }

    /// The active download's hero: the game's logo (or its title) on the
    /// left, Pause / Resume Download in the art's accent colour and Cancel on
    /// the right.
    fn render_active_hero(
        &mut self,
        game: &LibraryGame,
        accent: Option<Rgba>,
        window: &mut Window,
    ) -> AnyElement {
        let paused = game.download_status() == Some("paused");
        let pause_resume = {
            let game = game.clone();
            menu::page_handler(&self.this, move |page, _, cx| {
                let (shop, object_id) = (game.shop(), game.object_id());
                if paused {
                    if let Some(reason) = crate::services::downloads::turned_off(shop, object_id) {
                        crate::big_picture::components::toast::show_error(
                            reason,
                            Default::default(),
                            cx,
                        );
                        return;
                    }
                    crate::services::downloads::resume(shop, object_id, "resume");
                } else if crate::services::downloads::requires_pause_confirmation(shop, object_id) {
                    // Pause: the generated-ZIP warning first
                    page.open_pause_warning(&game, PauseRequest::Pause);
                } else {
                    crate::services::downloads::pause(shop, object_id, false);
                }
            })
        };
        let cancel = {
            let game = game.clone();
            menu::page_handler(&self.this, move |page, _, cx| {
                page.ask_cancel(&game, None, cx)
            })
        };
        // the first visible list item: the first queued, else paused, else
        // completed download
        let next_list = self
            .shown
            .queued
            .first()
            .or(self.shown.paused.first())
            .or(self.shown.completed.first())
            .map(|g| main_focus_id(g.id()));
        let down = next_list.map(FocusOverrideTarget::item);
        let with_down = |o: FocusOverrides| match &down {
            Some(d) => o.with(FocusDirection::Down, d.clone()),
            None => o,
        };
        let actions_disabled = self.move_mode.is_some();
        // a large primary button in the accent (mixed 80% with white on
        // hover), its text in the accent's contrast colour
        let mut pause_button = Button::new(
            HERO_PAUSE_RESUME_ID,
            exact(if paused {
                "Resume Download"
            } else {
                "Pause Download"
            }),
        )
        .size(Size::Large)
        .icon(if paused { "play-fill" } else { "pause-fill" }, 24.)
        .navigation_overrides(with_down(
            FocusOverrides::new()
                .with(
                    FocusDirection::Left,
                    FocusOverrideTarget::item("big-picture-sidebar-downloads"),
                )
                .with(
                    FocusDirection::Right,
                    FocusOverrideTarget::item(HERO_CANCEL_ID),
                ),
        ))
        // disabled in move mode or while not interactive
        .disabled(actions_disabled)
        .on_click(pause_resume);
        pause_button.variant = Variant::Primary;
        if let Some(accent) = accent {
            pause_button.color = Some(accent);
            pause_button.custom_text_color = Some(
                match hydra_core::dominant_color::contrast_text_color(Some(&hex_of(accent))) {
                    hydra_core::dominant_color::ContrastText::Light => theme::primary(),
                    hydra_core::dominant_color::ContrastText::Dark => theme::background(),
                },
            );
        }
        let cancel_button = Button::new(HERO_CANCEL_ID, exact("Cancel"))
            .variant(Variant::Danger)
            .size(Size::Large)
            .navigation_overrides(with_down(
                FocusOverrides::new()
                    .with(
                        FocusDirection::Left,
                        FocusOverrideTarget::item(HERO_PAUSE_RESUME_ID),
                    )
                    .with(FocusDirection::Right, FocusOverrideTarget::Block),
            ))
            .disabled(actions_disabled)
            .on_click(cancel);
        // the logo: 420x210, contained at the left, else the title (56px /
        // 700, the primary colour, line height 1)
        let scale = window.scale_factor();
        let (lw, lh) = ((420. * scale).round() as u32, (210. * scale).round() as u32);
        let logo = download_logo_image_url(game).map(|src| {
            art::picture(
                &format!("bp-dl-hero-logo:{lw}x{lh}:{src}"),
                &src,
                move |image| Made::from(art::contain_fit(&image, lw, lh)),
            )
        });
        let logo_failed = logo.as_ref().is_none_or(|a| a.is_failed());
        let logo_el = match logo.and_then(|a| a.image()) {
            Some(image) => {
                let (iw, ih) = (
                    image.size(0).width.0 as f32 / scale,
                    image.size(0).height.0 as f32 / scale,
                );
                div()
                    .flex()
                    .items_center()
                    .w(px(420.))
                    .h(px(210.))
                    .child(
                        img(ImageSource::Render(image))
                            .w(px(iw))
                            .h(px(ih))
                            .object_fit(ObjectFit::Fill),
                    )
                    .into_any_element()
            }
            None if logo_failed => div()
                .w(px(420.))
                .h(px(210.))
                .child(
                    div()
                        .max_w_full()
                        .text_size(px(56.))
                        .line_height(px(56.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::primary())
                        .child(game.title().to_string()),
                )
                .into_any_element(),
            None => div().w(px(420.)).h(px(210.)).into_any_element(),
        };
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(theme::spacing(12.)))
            .w_full()
            .child(
                // the hero's main area (a button, not a focus item): opens the details
                div()
                    .id("downloads-hero-main")
                    .on_click({
                        let path = hydra_bp_data::helpers::game::game_details_path(
                            game.shop(),
                            game.object_id(),
                            Some(game.title()),
                        );
                        let this = self.this.clone();
                        move |_, _, cx| {
                            let blocked = this
                                .update(cx, |root, _| root.pages.downloads.move_mode.is_some())
                                .unwrap_or(true);
                            if !blocked {
                                crate::big_picture::navigate(&path, cx);
                            }
                        }
                    })
                    .flex()
                    .flex_col()
                    .items_start()
                    .justify_end()
                    .gap(px(theme::spacing(6.)))
                    .max_w(px(520.))
                    .min_w_0()
                    .when(self.move_mode.is_none(), |d| d.cursor_pointer())
                    .child(logo_el),
            )
            .child(Group::horizontal(HERO_ACTIONS_REGION_ID).scope(|| {
                div()
                    .relative()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(theme::spacing(4.)))
                    .pr(px(theme::spacing(3.)))
                    .child(nav::elements::region_probe(HERO_ACTIONS_REGION_ID))
                    .child(pause_button.render(window))
                    .child(cancel_button.render(window))
            }))
            .into_any_element()
    }

    /// The progress and network stats panels.
    fn render_stats(&mut self, active: Option<&LibraryGame>) -> AnyElement {
        let stats = live_stats(active);
        let accent = self.hero_accent.unwrap_or(theme::primary());
        let progress = stats.progress as f32;
        let (title, progress_label, transfer, eta) =
            (stats.title, stats.progress_label, stats.transfer, stats.eta);
        let h5 = |text: String| {
            div()
                .text_size(px(16.))
                .font_weight(FontWeight::BOLD)
                .line_height(theme::normal_line_height(16.))
                .text_color(theme::text())
                .child(exact(&text))
        };
        let progress_panel = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .child(h5(title))
                    .child(h5(progress_label)),
            )
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(6.))
                    .rounded_full()
                    .overflow_hidden()
                    .bg(super::library::fade(theme::text(), 0.18))
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .left_0()
                            .w(gpui::relative(progress.clamp(0., 1.)))
                            .rounded_full()
                            // the accent, else the primary
                            .bg(accent),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .text_color(theme::text())
                    .child(transfer)
                    .child(eta),
            );

        // the chart: 120 bars, 5px wide in 120 equal slots inside 5px margins,
        // 90px tall tracks
        // a metric: the icon in the accent (else the primary), then label /
        // value pairs
        let metric = |icon_name: &'static str, pairs: Vec<(&'static str, String)>| {
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(icon(icon_name, 18., accent))
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(px(6.))
                        .text_color(theme::text())
                        .children(pairs.into_iter().flat_map(|(label, value)| {
                            [
                                div()
                                    .text_color(theme::text_secondary())
                                    .child(exact(label)),
                                div().font_weight(FontWeight::MEDIUM).child(value),
                            ]
                        })),
                )
        };
        let network_metric = metric("gauge-duotone", vec![("Network:", stats.speed)]);
        let peak_metric = metric("chart-line-up-duotone", vec![("Highest:", stats.peak)]);
        let downloader_metric = stats
            .downloader
            .map(|name| metric("download-simple-duotone", vec![("Downloader:", name)]));
        let seeds_metric = stats.seeds_peers.map(|(seeds, peers)| {
            let pairs = vec![("Seeds:", seeds.to_string()), ("Peers:", peers.to_string())];
            metric("polygon-duotone", pairs)
        });
        let track = crate::theme::mix(theme::secondary(), white(1.), 0.3);
        let fade_art = art::art("bp-dl-chart-fade:72", |_| {
            let s = Premul::rgba(20, 20, 20, 1.);
            let stops = [
                (s, 0.),
                (Premul::rgba(20, 20, 20, 0.82), 0.45),
                (Premul::rgba(0, 0, 0, 0.), 1.),
            ];
            Some(Made::from(art::linear_gradient_image(
                72,
                1,
                90.,
                &stops,
                &[None, None],
            )))
        });
        // each bar's fill from the bottom: its ratio of the track, in the
        // accent, or the text at 14% for a muted (zero) sample, whose fill has
        // no height anyway
        let history = stats.speed_history;
        let chart_max = history.iter().copied().fold(1f64, f64::max);
        // every bar is the max sample's height on the chart's nice domain:
        // 90px only when the max is a nice number
        let track_h =
            (90. * chart_max / hydra_bp_data::downloads::chart_domain_max(chart_max)) as f32;
        let chart = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h(px(100.))
            .child(
                gpui::canvas(
                    // the box before snapping: the chart's size and its rounded
                    // origin come from it
                    |bounds, window, _| window.unsnapped_prepaint_bounds().unwrap_or(bounds),
                    move |_, exact, window, _| {
                        let mut samples = history.clone();
                        samples.resize(SPEED_HISTORY, 0.);
                        chart::paint(
                            chart::Bars {
                                exact,
                                scale: window.scale_factor(),
                                history: samples,
                                chart_max,
                                track_h,
                                track,
                                fill: accent,
                            },
                            window,
                        );
                    },
                )
                .absolute()
                .inset_0(),
            )
            .children(fade_art.image().map(|image| {
                img(ImageSource::Render(image))
                    .absolute()
                    .top_0()
                    .left_0()
                    .w(px(72.))
                    .h(px(100.))
                    .object_fit(ObjectFit::Fill)
            }));
        let network = div()
            .flex()
            .items_stretch()
            .gap(px(16.))
            .p(px(24.))
            .min_h(px(132.))
            .rounded(px(12.))
            .bg(theme::secondary())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .justify_center()
                    .gap(px(12.))
                    .max_w(px(320.))
                    .child(network_metric)
                    .child(peak_metric)
                    .children(downloader_metric)
                    .children(seeds_metric),
            )
            .child(chart);
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(32.))
            .child(progress_panel)
            .child(network)
            .into_any_element()
    }

    /// A section: title, count and its cards (or the drop shell).
    fn render_section(
        &mut self,
        title: &'static str,
        games: &[LibraryGame],
        variant: Variant2,
        empty: &'static str,
        window: &mut Window,
    ) -> AnyElement {
        let header = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .h(px(31.))
            .child(
                div()
                    .text_size(px(20.))
                    .font_weight(FontWeight::BOLD)
                    .line_height(theme::normal_line_height(20.))
                    .text_color(theme::text())
                    .child(exact(title)),
            )
            .child(
                div()
                    .text_size(px(24.))
                    .line_height(theme::normal_line_height(24.))
                    .text_color(theme::text_secondary())
                    .child(games.len().to_string()),
            );
        let region = format!(
            "downloads-section-{}",
            title.to_lowercase().replace(' ', "-")
        );
        // the empty shell is active while a drag targets its first slot
        let drop_active = self.drag.as_ref().and_then(|d| d.target).is_some_and(|t| {
            matches!(
                (variant, t),
                (
                    Variant2::Queued,
                    hydra_bp_data::download_moves::Target::Queue(0)
                ) | (
                    Variant2::Paused,
                    hydra_bp_data::download_moves::Target::Paused(0)
                )
            )
        });
        let probe = match variant {
            Variant2::Queued => {
                Some(moves::rect_probe(&self.drop_rects, |r| &mut r.queue).into_any_element())
            }
            Variant2::Paused => {
                Some(moves::rect_probe(&self.drop_rects, |r| &mut r.paused).into_any_element())
            }
            Variant2::Completed => None,
        };
        let list = Group::vertical(region.clone()).generated().scope(|| {
            // two spacing units between the cards
            let mut list = div()
                .relative()
                .flex()
                .flex_col()
                .gap(px(16.))
                .children(probe)
                .child(nav::elements::region_probe(&region));
            if games.is_empty() {
                let primary = theme::primary();
                let ease = || css(120, crate::theme::ease_in_out);
                list = list.child(
                    div()
                        .id(SharedString::from(format!("{region}-drop-shell")))
                        .relative()
                        .flex()
                        .flex_col()
                        .justify_center()
                        .w_full()
                        .h(px(128.))
                        .p(px(12.))
                        .rounded(px(8.))
                        .border_1()
                        .border_dashed()
                        .map(|d| {
                            if drop_active {
                                d.border_color(primary).bg(crate::theme::mix(
                                    theme::surface(),
                                    primary,
                                    0.24,
                                ))
                            } else {
                                d.border_color(theme::color_mix(theme::border(), primary, 0.1))
                                    .bg(rgba8(16, 16, 16, 0.95))
                            }
                        })
                        .transitions(|t| t.bg(ease()).border_color(ease()))
                        // a 1px ring (40% primary), 0.12s
                        .child(
                            div()
                                .id(SharedString::from(format!("{region}-drop-ring")))
                                .absolute()
                                .top(px(-2.))
                                .left(px(-2.))
                                .right(px(-2.))
                                .bottom(px(-2.))
                                .rounded(px(9.))
                                .border_1()
                                .border_color(if drop_active {
                                    super::library::fade(primary, 0.4)
                                } else {
                                    super::library::fade(primary, 0.)
                                })
                                .transitions(|t| t.border_color(ease())),
                        )
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .justify_center()
                                .text_color(theme::text_secondary())
                                .child(exact(empty)),
                        ),
                );
            }
            for game in games {
                list = list.child(self.render_card(game, variant, window));
            }
            list
        });
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(12.))
            .child(header)
            .child(list)
            .into_any_element()
    }

    /// A download card.
    fn render_card(
        &mut self,
        game: &LibraryGame,
        variant: Variant2,
        window: &mut Window,
    ) -> AnyElement {
        self.render_card_inner(game, variant, false, window)
    }

    /// The card as the drag image draws it: hovered, no focus item.
    fn render_card_body(
        &mut self,
        game: &LibraryGame,
        variant: Variant2,
        ghost: bool,
        window: &mut Window,
    ) -> AnyElement {
        Group::vertical("downloads-drag-image")
            .generated()
            .scope(|| self.render_card_inner(game, variant, ghost, window))
    }

    fn render_card_inner(
        &mut self,
        game: &LibraryGame,
        variant: Variant2,
        ghost: bool,
        window: &mut Window,
    ) -> AnyElement {
        let scale = window.scale_factor();
        let real_focus_id = main_focus_id(game.id());
        // the drag image's ids stay apart from the card's
        let id_of = |id: String| {
            if ghost {
                format!("drag-image-{id}")
            } else {
                id
            }
        };
        let focus_id = id_of(real_focus_id.clone());
        let focused = !ghost && nav::is_focused(&focus_id);
        let focus_visible = !ghost && nav::is_focus_visible(&focus_id);
        // the drag image is captured hovered
        let level = if ghost {
            1.
        } else {
            self.card_fx.level(&focus_id, focused, 120., window)
        };
        let area = variant.area();
        let grabbed = !ghost
            && self
                .move_mode
                .as_ref()
                .is_some_and(|m| m.layout.source == game.id());
        let dragging = !ghost
            && self
                .drag
                .as_ref()
                .is_some_and(|d| d.started && d.source == game.id());
        let grab_level = if ghost {
            0.
        } else {
            self.card_fx
                .level(&format!("{focus_id}:grabbed"), grabbed, 120., window)
        };
        let drag_level = if ghost {
            0.
        } else {
            self.card_fx
                .level(&format!("{focus_id}:dragging"), dragging, 120., window)
        };
        let locked = self.move_mode.is_some();
        let download = game.download();
        let number = |key: &str| download.and_then(|d| d.get(key)).and_then(|v| v.as_f64());
        let size_label = number("fileSize")
            .map(crate::data::format_bytes)
            .unwrap_or_else(|| "Unknown".into());
        let secondary = format_transfer(
            number("bytesDownloaded"),
            number("fileSize"),
            crate::data::format_bytes,
        )
        .unwrap_or_else(|| size_label.clone());
        let meta = download_meta_label(game);
        let language = crate::app::i18n().language().to_string();

        // the cover: 18% of the window's width within 176..272px, 460 / 215
        let viewport_w = f32::from(window.viewport_size().width);
        let cover_w = (viewport_w * 0.18).clamp(176., 272.);
        let cover_h = cover_w * 215. / 460.;
        let (cw, ch) = (
            (cover_w * scale).round() as u32,
            (cover_h * scale).round() as u32,
        );
        let cover = download_cover_image_url(game).map(|src| {
            art::picture(
                &format!("bp-dl-cover:{cw}x{ch}:{src}"),
                &src,
                // the image fitted into the snapped rects
                move |image| {
                    Made::from(art::cover_fill_box(
                        &image,
                        cw,
                        ch,
                        art::Snap::img_dest(0., 0., cover_w, cover_h, scale),
                    ))
                },
            )
        });
        let logo_box = ((cover_w - 24.) * 0.72).min(220.);
        let logo = download_logo_image_url(game).map(|src| {
            let (lw, lh) = (
                (logo_box * scale).round() as u32,
                ((cover_h - 20.) * 0.6 * scale).round() as u32,
            );
            card_logo(&src, lw, lh, scale)
        });
        let sheen = art::art(&format!("bp-dl-sheen:{cw}x{ch}"), move |_| {
            let top = [
                (Premul::rgba(255, 255, 255, 0.12), 0.),
                (Premul::rgba(0, 0, 0, 0.), 0.42),
            ];
            let bottom = [
                (Premul::rgba(0, 0, 0, 0.24), 0.),
                (Premul::rgba(0, 0, 0, 0.), 0.5),
            ];
            let mut out = image::RgbaImage::new(cw.max(1), ch.max(1));
            for (_, y, px) in out.enumerate_pixels_mut() {
                let t = (y as f32 + 0.5) / ch.max(1) as f32;
                let a = art::gradient_at(&top, &[None], t);
                let b = art::gradient_at(&bottom, &[None], 1. - t);
                let p: [f32; 4] = std::array::from_fn(|c| a.0[c] + b.0[c] * (1. - a.0[3]));
                px.0 = art::unpremultiply(Premul(p));
            }
            Some(Made::from(out))
        });
        // 460 / 215: 127.13 tall at 272, unrounded (a rounded height made
        // the lists drift 0.13px a card)
        let cover_el = div()
            .relative()
            .flex_none()
            .w(px(cover_w))
            .aspect_ratio(460. / 215.)
            .rounded(px(8.))
            .overflow_hidden()
            .bg(theme::surface())
            .children(cover.and_then(|c| c.image()).map(|image| {
                img(ImageSource::Render(image))
                    .absolute()
                    .inset_0()
                    .size_full()
                    .rounded(px(8.))
                    .object_fit(ObjectFit::Fill)
            }))
            .children(logo.and_then(|l| l.ready()).map(|(image, (w, h))| {
                let pad = (18. * 1.5 * scale).ceil() / scale;
                let (w, h) = (w as f32 / scale, h as f32 / scale);
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .relative()
                            .w(px(w - 2. * pad))
                            .h(px(h - 2. * pad))
                            .child(
                                img(ImageSource::Render(image))
                                    .absolute()
                                    .left(px(-pad))
                                    .top(px(-pad))
                                    .w(px(w))
                                    .h(px(h))
                                    .object_fit(ObjectFit::Fill),
                            ),
                    )
            }))
            .children(sheen.image().map(|image| {
                img(ImageSource::Render(image))
                    .absolute()
                    .inset_0()
                    .size_full()
                    .rounded(px(8.))
                    .object_fit(ObjectFit::Fill)
            }));

        let line = |size: f32, weight: FontWeight, color: Rgba, text: String| {
            div()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(size))
                .font_weight(weight)
                .line_height(px(size * 1.15))
                .text_color(color)
                .child(text)
        };
        let copy = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(4.))
            .child(line(
                16.,
                FontWeight::MEDIUM,
                theme::text(),
                game.title().to_string(),
            ))
            .child(line(14., FontWeight::NORMAL, theme::text(), secondary));

        // the side: progress (queued / paused), the finished status
        // (completed), the actions
        let progress = number("progress").unwrap_or(0.).clamp(0., 1.) as f32;
        let progress_el = (variant != Variant2::Completed).then(|| {
            div()
                .flex()
                .flex_col()
                .items_end()
                .gap(px(6.))
                .w(px(280.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.))
                        .w_full()
                        .child(line(14., FontWeight::NORMAL, theme::text(), meta.clone()))
                        .child(line(
                            14.,
                            FontWeight::NORMAL,
                            theme::text(),
                            format_progress(number("progress")),
                        )),
                )
                .child(
                    div()
                        .relative()
                        .w_full()
                        .h(px(6.))
                        .rounded_full()
                        .overflow_hidden()
                        .bg(super::library::fade(theme::text(), 0.18))
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .bottom_0()
                                .left_0()
                                .w(gpui::relative(progress))
                                .rounded_full()
                                .bg(theme::text()),
                        ),
                )
        });
        let status_el = (variant == Variant2::Completed).then(|| {
            let finished = match number("timestamp") {
                Some(ms) => crate::app::tr_with(
                    "big_picture.downloads_finished_at",
                    &[(
                        "time",
                        hydra_bp_data::format::format_time(&language, ms as i64).into(),
                    )],
                )
                .to_string(),
                None => "Finished".to_string(),
            };
            div()
                .flex()
                .flex_col()
                .flex_none()
                .items_end()
                .gap(px(4.))
                .child(line(14., FontWeight::NORMAL, theme::text(), finished))
                .child(line(
                    14.,
                    FontWeight::NORMAL,
                    theme::text_secondary(),
                    meta.clone(),
                ))
        });

        // the completed action: Play, or the finished download's step, with
        // the X glyph
        let completed = (variant == Variant2::Completed)
            .then(|| completed_action(game))
            .flatten();
        let play = completed.as_ref().map(|action| {
            labeled_button(
                action.icon,
                action.label.clone(),
                action.run.clone(),
                locked || action.disabled,
                nav::pointer_events() && !ghost,
            )
        });
        // a button's click doesn't reach the card
        let stop = |handler: Handler| {
            Handler::new(move |window, cx| {
                cx.stop_propagation();
                (handler.0)(window, cx)
            })
        };
        // queued: Pause (to the paused list), paused: Resume (back to the
        // queue); icon only
        let primary = match variant {
            Variant2::Completed => None,
            _ => {
                let paused = variant == Variant2::Paused;
                let run = {
                    let game = game.clone();
                    menu::page_handler(&self.this, move |page, _, cx| {
                        if paused {
                            moves::run_placement(
                                &game,
                                hydra_bp_data::download_moves::Commit::ToQueue(
                                    page.actual.queued.len(),
                                ),
                                false,
                                cx,
                            );
                        } else {
                            page.move_to_paused(&game, None, cx);
                        }
                    })
                };
                let mut button = Button::new(id_of(primary_focus_id(game.id())), "")
                    .variant(Variant::Secondary)
                    .size(Size::Icon)
                    .icon(if paused { "play-fill" } else { "pause-fill" }, 22.)
                    .disabled(locked);
                button.label = None;
                button.focusable = false;
                if !ghost {
                    button = button.on_click(stop(run));
                }
                Some(button.render(window))
            }
        };
        let mut options = Button::new(id_of(options_focus_id(game.id())), "")
            .variant(Variant::Secondary)
            .size(Size::Icon)
            .icon("dots-three-vertical-bold", 24.)
            .disabled(locked);
        options.label = None;
        options.focusable = false;
        if !ghost {
            options = options.on_click(stop(self.open_menu_handler(game, variant)));
        }
        let actions = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .children(primary)
            .children(play)
            .child(options.render(window));
        let side = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_end()
            .gap(px(16.))
            .w(px(560.))
            .children(progress_el)
            .children(status_el)
            .child(actions);

        // opens the game: not in move mode, not right after a drop
        let open = {
            let path = hydra_bp_data::helpers::game::game_details_path(
                game.shop(),
                game.object_id(),
                Some(game.title()),
            );
            let this = self.this.clone();
            Handler::new(move |_, cx| {
                let blocked = this
                    .update(cx, |root, _| {
                        let page = &mut root.pages.downloads;
                        page.move_mode.is_some() || page.take_suppressed_open()
                    })
                    .unwrap_or(true);
                if !blocked {
                    crate::big_picture::navigate(&path, cx);
                }
            })
        };
        let surface = theme::surface();
        let primary_color = theme::primary();
        // hovered / focused: surface at 82%, the secondary border; dragged: the
        // border 40% primary; grabbed in move mode: the primary border over 22%
        // primary (each 0.12s ease-in-out)
        let rest_border = super::library::fade(theme::secondary_border(), level);
        let border = crate::theme::mix(
            crate::theme::mix(
                rest_border,
                theme::color_mix(theme::border(), primary_color, 0.4),
                drag_level,
            ),
            primary_color,
            grab_level,
        );
        let bg = crate::theme::mix(
            super::library::fade(surface, 0.82 * level),
            crate::theme::mix(surface, primary_color, 0.22),
            grab_level,
        );
        let mut main = div()
            .id(SharedString::from(focus_id.clone()))
            .relative()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(32.))
            .w_full()
            .p(px(8.))
            .rounded(px(12.))
            .border_1()
            .border_color(border)
            .bg(bg)
            // the move-grabbed shadows: a 1px ring at 45% primary, `0 10px 28px`
            // 20% black (no transition)
            .when(grabbed, |d| {
                let mut ring =
                    BoxShadow::new(px(0.), px(0.), super::library::fade(primary_color, 0.45));
                ring.spread_radius = px(1.);
                d.shadow(vec![
                    ring,
                    crate::big_picture::components::css_shadow(0., 10., 28., rgba8(0, 0, 0, 0.2)),
                ])
            })
            .when(dragging, |d| d.opacity(0.55))
            .child(cover_el)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .child(copy)
                    .child(side),
            )
            // (the card has a 1px border: the outline goes round it)
            .when(focus_visible, |d| {
                d.child(outline_around_border(2., 2., 12., 1., theme::primary()))
            });
        if ghost {
            return main.into_any_element();
        }
        // a drag source: a press may become a drag
        if let Some(area) = area.filter(|_| !locked) {
            main = main.on_mouse_down(
                gpui::MouseButton::Left,
                moves::card_press(&self.this, game.id().to_string(), area),
            );
        }
        // the card's focus actions
        let mut actions = hydra_bp_nav::item_actions::FocusItemActions {
            primary: if locked {
                hydra_bp_nav::item_actions::FocusItemPrimaryAction::Off
            } else {
                hydra_bp_nav::item_actions::FocusItemPrimaryAction::Handler(open.clone())
            },
            ..Default::default()
        };
        if !locked {
            // press.x: the move mode on a queued / paused card, else the
            // completed action unless it is disabled
            actions.press.x = if area.is_some() {
                let id = game.id().to_string();
                Some(menu::page_handler(&self.this, move |page, _, _| {
                    page.begin_move(&id)
                }))
            } else {
                completed.filter(|a| !a.disabled).map(|a| a.run)
            };
            // press.y: the download menu under the options button
            actions.press.y = Some(self.open_menu_handler(game, variant));
        }
        let mut item = FocusItem::new(focus_id)
            .actions(actions)
            .on_click(open)
            .suppress_auto_scroll(self.cross_section && grabbed);
        if let Some(overrides) = self.nav_overrides(&real_focus_id) {
            item = item.navigation_overrides(overrides);
        }
        let item = item.wrap(main);
        Group::horizontal(format!("downloads-card-{}", game.id()))
            .generated()
            .scope(|| div().relative().w_full().child(item).into_any_element())
    }
}

/// Runs the game's installer (gated in test mode), the error toast when
/// it didn't open.
fn run_installer_handler(game: &LibraryGame) -> Handler {
    let (shop, object_id) = (game.shop().to_string(), game.object_id().to_string());
    Handler::new(move |_, _| {
        let (shop, object_id) = (shop.clone(), object_id.clone());
        let handles = crate::services::installer::Handles::current();
        crate::ui_thread::spawn(
            "bp-downloads-installer",
            move || crate::services::installer::open_game_installer(handles, &shop, &object_id),
            |opened, cx| {
                if !opened {
                    crate::big_picture::components::toast::show_error(
                        crate::app::tr("downloads.installer_launch_failed"),
                        hydra_bp_data::toast::ToastOptions::default(),
                        cx,
                    );
                }
            },
        );
    })
}

/// A completed card's action.
struct CompletedAction {
    label: SharedString,
    icon: &'static str,
    run: Handler,
    disabled: bool,
}

/// The completed card's action: Play for a playable game (Close while it
/// runs), else the finished download's step (the main window's
/// `game::finished_step`, which also drops the step when the download
/// folder is gone). None while the installer check runs.
fn completed_action(game: &LibraryGame) -> Option<CompletedAction> {
    use crate::app::tr;
    use crate::game::finished_step::{Step, step};
    if hydra_bp_data::library_page::is_playable(game)
        && super::game::running_games().is_running(Some(game.id()))
    {
        let (shop, object_id) = (game.shop().to_string(), game.object_id().to_string());
        return Some(CompletedAction {
            label: tr("game_details.close"),
            icon: "x-circle",
            run: Handler::new(move |_, _| crate::services::games::close(&shop, &object_id)),
            disabled: false,
        });
    }
    if hydra_bp_data::library_page::is_playable(game) {
        return Some(CompletedAction {
            label: tr("game_details.play"),
            icon: "play-fill",
            run: super::library::launch_handler(game),
            disabled: false,
        });
    }
    let (shop, object_id) = (game.shop().to_string(), game.object_id().to_string());
    match step(game)? {
        Step::Checking | Step::Extracting => None,
        Step::Extract => Some(CompletedAction {
            label: tr("downloads.extract"),
            icon: "archive",
            run: Handler::new(move |_, cx| {
                crate::services::downloads::extract(&format!("{shop}:{object_id}"));
                crate::big_picture::library::reload(cx);
            }),
            disabled: false,
        }),
        Step::Installing => Some(CompletedAction {
            label: tr("downloads.installing"),
            icon: "hourglass",
            run: Handler::new(|_, _| {}),
            disabled: true,
        }),
        // the installer (gated in test mode), its toast
        Step::Install => Some(CompletedAction {
            label: tr("downloads.install"),
            icon: "download-simple",
            run: run_installer_handler(game),
            disabled: false,
        }),
        Step::SelectExecutable => Some(CompletedAction {
            label: tr("downloads.select_executable"),
            icon: "file",
            run: Handler::new(move |_, cx| {
                crate::big_picture::modals::executable_picker::open(
                    picker_explorer_access,
                    &shop,
                    &object_id,
                    None,
                    cx,
                )
            }),
            disabled: false,
        }),
    }
}

/// The Downloads page's executable picker (its file explorer), from the
/// root.
fn picker_explorer_access(
    root: &mut BigPicture,
) -> &mut crate::big_picture::modals::file_explorer::FileExplorerModal {
    &mut root.pages.downloads.picker_explorer
}

/// The completed card's labeled action: a small secondary button with
/// the icon, its rule, the label and the controller's X glyph (none while
/// disabled, at opacity 0.5).
fn labeled_button(
    icon_name: &'static str,
    label: SharedString,
    run: Handler,
    disabled: bool,
    pointer: bool,
) -> AnyElement {
    let pointer = pointer && !disabled;
    let color = theme::text();
    div()
        .id(SharedString::from(format!("downloads-action-{label}")))
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(32.))
        .h(px(40.))
        .px(px(16.))
        .rounded(px(4.))
        .border_1()
        .border_color(theme::secondary_border())
        .bg(theme::secondary())
        .text_color(color)
        .transitions(|t| t.bg(css(250, crate::theme::ease_in_out)))
        .child(
            div()
                .relative()
                .flex()
                .items_center()
                .h_full()
                .child(icon(icon_name, 22., color))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .h_full()
                        .w(px(1.))
                        .right(px(-16.))
                        .bg(color)
                        .opacity(0.2),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(px(14.))
                .line_height(px(16.59))
                .child(label)
                .when(!disabled, |d| d.child(controller_button_glyph())),
        )
        .when(disabled, |d| d.opacity(0.5))
        .when(pointer, |d| {
            d.cursor_pointer()
                .hover(|s| s.bg(theme::secondary_hover()))
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    (run.0)(window, cx)
                })
        })
        .into_any_element()
}

/// A card's logo: contained, with its two drop shadows (`0 6px 18px` at
/// .52, `0 2px 8px` at .38) baked around it.
fn card_logo(src: &str, w: u32, h: u32, scale: f32) -> art::Art {
    art::picture(&format!("bp-dl-logo:{w}x{h}:{src}"), src, move |image| {
        let logo = art::contain_fit(&image, w, h);
        let pad = (18. * 1.5 * scale).ceil() as usize;
        let (lw, lh) = (logo.width() as usize, logo.height() as usize);
        let shadow = |dy: f32, sigma: f32, alpha: f32| {
            let mut c = Canvas::new(lw + 2 * pad, lh + 2 * pad);
            let dy = (dy * scale).round() as usize;
            for y in 0..lh {
                for x in 0..lw {
                    let a = logo.get_pixel(x as u32, y as u32).0[3] as f32 / 255. * alpha;
                    let yy = y + pad + dy;
                    if yy < c.h {
                        c.px[yy * c.w + x + pad] = [0., 0., 0., a];
                    }
                }
            }
            c.blur(sigma * scale);
            c
        };
        // two drop shadows: the second shadows the first's result
        let mut first = shadow(6., 9., 0.52);
        let mut over = Canvas::new(lw + 2 * pad, lh + 2 * pad);
        over.draw_scaled(
            &logo,
            [0., 0., lw as f32, lh as f32],
            [pad as f32, pad as f32, lw as f32, lh as f32],
        );
        first.draw_over(&over, 1.);
        let mut second = Canvas::new(first.w, first.h);
        let dy = (2. * scale).round() as usize;
        for y in 0..first.h {
            for x in 0..first.w {
                let yy = y + dy;
                if yy < second.h {
                    second.px[yy * second.w + x] =
                        [0., 0., 0., first.px[y * first.w + x][3] * 0.38];
                }
            }
        }
        second.blur(4. * scale);
        second.draw_over(&first, 1.);
        Made::from(second.to_image())
    })
}

#[allow(unused)]
fn _unused(_: BoxShadow, _: Rc<()>) {
    let _ = black(0.);
}

impl crate::big_picture::pages::Pages {
    /// Focuses the hero's Resume button, or the game's card. False until
    /// the Downloads page has it.
    pub(in crate::big_picture) fn focus_download(&self, id: &str, window: &mut Window) -> bool {
        let hero = self.downloads.shown.active.as_ref();
        let button = if hero.is_some_and(|game| game.id() == id) {
            hero_primary_focus_id()
        } else {
            // the card: its X button does what is next (Extract files, ...)
            main_focus_id(id)
        };
        nav::set_focus(&button, window).as_deref() == Some(button.as_str())
    }
}
