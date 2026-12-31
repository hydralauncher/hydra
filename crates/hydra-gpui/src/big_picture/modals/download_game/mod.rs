//! Pick a repack from the user's download sources (or the Steam store),
//! then the downloader, the folder and the extraction options, and start
//! (or queue) the download.
//!
//! One modal per opener (the game page, the library and Downloads pages,
//! the shell's sidebar game menu). The opener keeps a [`DownloadGameModal`]
//! and an [`Access`] that finds it from the root, calls [`open`] /
//! [`DownloadGameModal::render`] and draws the result (a portal: it covers
//! the window).
//!
//! Parts: the modal chrome with the cover and the back button (the shell's
//! `Modal` has neither yet: TODO(shell)), the steps with their
//! cross-fade and the frame's height tween, `source_list` (search, the
//! source carousel, the sort select, the options with their presence
//! transition), `options` (the downloader tabs, the folders, the
//! checkboxes, Start Download) and `files` (a torrent's files).
//!
//! Animations: the dialog's enter / exit (220ms cubic-bezier(0.22, 1, 0.36,
//! 1)) and backdrop (200ms ease-in-out) as the shell's Modal; a step fades
//! out (100ms, the overlay curve), the frame's height eases to the next
//! step's (150ms, same curve) while it fades in (100ms); the options list
//! changes one list at a time (the old one exits in 180ms ease-out to
//! opacity 0, y -6, then the new one enters from opacity 0, y 10). The
//! dialog re-centres as the frame's height eases. The title has no glow
//! (GPUI has no text shadow) and the downloader check shows at once.
//!
//! Safety: Start Download (start or queue) and the Steam option
//! (`steam://install`) are real actions; tests never press them.

mod embla;
mod epic;
mod files;
mod folders;
mod options;
mod source_list;
mod source_option;

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, Context, ElementTransform, FontWeight, InteractiveElement, IntoElement,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::*, px,
};
use hydra_bp_data::game_download_options::{
    DownloadOptionsState, EmptyStateReason, fetch_download_options,
};
use hydra_bp_data::helpers::download_options::DownloadOptionsSortBy;
use hydra_bp_nav::screen_actions::{ScreenActionDefinition, ScreenActions};
use hydra_core::repacks::Downloader;
use serde_json::Value;

use crate::big_picture::app::BigPicture;
use crate::big_picture::components::backdrop::backdrop;
use crate::big_picture::components::input::InputState;
use crate::big_picture::components::modal::out_quint;
use crate::big_picture::components::tv_dialog::Sizes;
use crate::big_picture::components::{css, icon};
use crate::big_picture::motion::{Tween, ease_out};
use crate::big_picture::nav::{self, Handler, elements::Layer};
use crate::big_picture::theme;
use folders::Directory;
pub(in crate::big_picture) use folders::dev_samples;

/// Finds the opener's modal from the root.
pub type Access = fn(&mut BigPicture) -> &mut DownloadGameModal;

/// The game the modal downloads.
#[derive(Clone, Debug, Default)]
pub struct DownloadGame {
    pub object_id: String,
    pub shop: String,
    pub title: String,
    pub library_hero_image_url: Option<String>,
    /// The console of a classics game.
    pub platform: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    SourceList,
    Options,
    /// Which files of a torrent to download.
    Files,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Idle,
    Exiting,
    Entering,
}

/// What the options list shows, kept so an exiting list draws what it
/// showed.
#[derive(Clone, Debug, PartialEq)]
enum ListKey {
    Loading,
    Empty(EmptyStateReason),
    SearchEmpty,
    Sorted(DownloadOptionsSortBy, Vec<String>),
}

/// The list's presence: the old list exits before the new one enters,
/// and the first one shows without an enter.
struct Presence {
    shown: Option<ListKey>,
    exiting: Option<ListKey>,
    opacity: Tween,
    y: Tween,
}

impl Presence {
    fn new() -> Self {
        Presence {
            shown: None,
            exiting: None,
            opacity: Tween::new(1., 180., ease_out),
            y: Tween::new(0., 180., ease_out),
        }
    }

    /// The key to draw and its opacity / y this frame.
    fn step(&mut self, target: &ListKey, now: Instant) -> (ListKey, f32, f32) {
        let Some(shown) = self.shown.clone() else {
            self.shown = Some(target.clone());
            return (target.clone(), 1., 0.);
        };
        if let Some(exiting) = self.exiting.clone() {
            if self.opacity.running(now) {
                return (exiting, self.opacity.value(now), self.y.value(now));
            }
            // the exit finished: the new key enters
            self.exiting = None;
            self.shown = Some(target.clone());
            self.opacity.animate(0., 1., now);
            self.y.animate(10., 0., now);
            return (target.clone(), self.opacity.value(now), self.y.value(now));
        }
        if &shown != target {
            self.exiting = Some(shown.clone());
            self.opacity.animate(1., 0., now);
            self.y.animate(0., -6., now);
            return (shown, self.opacity.value(now), self.y.value(now));
        }
        (shown, self.opacity.value(now), self.y.value(now))
    }

    fn running(&self, now: Instant) -> bool {
        self.exiting.is_some() || self.opacity.running(now) || self.y.running(now)
    }
}

pub struct DownloadGameModal {
    access: Access,
    layer_id: String,
    motion: crate::big_picture::components::modal::ModalMotion,
    game: DownloadGame,
    /// Bumped on every open: late answers of an older session are dropped.
    session: u64,
    /// Bumped on every load of the options: an older load's answers are
    /// dropped.
    load: u64,
    /// `features::revision()` the options were filtered with.
    features: u64,
    data: DownloadOptionsState,
    // the source list
    search: Option<InputState>,
    _search_changed: Option<Subscription>,
    selected_sources: Vec<String>,
    sort: DownloadOptionsSortBy,
    presence: Presence,
    options_scroll: gpui::ScrollHandle,
    // the steps
    step: Step,
    pending: Option<Step>,
    phase: Phase,
    step_opacity: Tween,
    /// The frame's height while a step changes (None: `auto`).
    frame_height: Option<Tween>,
    /// The active step's own height, last frame.
    measured: crate::game::BoundsCell,
    selected_option: Option<Value>,
    pending_option: Option<Value>,
    // the options step
    directories: Vec<Directory>,
    /// The folder picked with "Another folder".
    other: Option<Directory>,
    folders_scroll: gpui::ScrollHandle,
    /// The Epic install's builds and extras.
    epic_scroll: gpui::ScrollHandle,
    /// The options took their first focus.
    options_focused: bool,
    preparing: bool,
    path: String,
    path_touched: bool,
    extract: bool,
    extract_touched: bool,
    delete_archives: bool,
    delete_touched: bool,
    downloader: Option<Downloader>,
    tabs_interacted: bool,
    submitting: bool,
    files: files::FilesStep,
    _files_search_changed: Option<Subscription>,
    has_active_download: bool,
    /// Closing unmounts it at once, with no exit (the library page).
    unmount_on_close: bool,
    /// The opener's focus item, focused again after closing.
    restore_focus: Option<String>,
    pending_restore: Option<String>,
    /// The Epic install modal: the main window's shared install state, and
    /// the Big Picture modal's motion.
    epic: Option<crate::game::epic_install::EpicInstall>,
    epic_motion: crate::big_picture::components::modal::ModalMotion,
}

/// Runs `f` on the opener's modal, then redraws.
fn update(access: Access, cx: &mut gpui::App, f: impl FnOnce(&mut DownloadGameModal)) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |root, cx| {
            f(access(root));
            cx.notify();
        });
    }
}

/// A handler that runs `f` on the opener's modal.
fn handler(access: Access, f: impl Fn(&mut DownloadGameModal, &mut Window) + 'static) -> Handler {
    let f = Rc::new(f);
    Handler::new(move |window, cx| {
        let f = f.clone();
        if let Some(root) = crate::big_picture::root() {
            root.update(cx, |root, cx| {
                f(access(root), window);
                cx.notify();
            });
        }
    })
}

impl DownloadGameModal {
    pub fn new(access: Access, layer_id: impl Into<String>) -> Self {
        DownloadGameModal {
            access,
            layer_id: layer_id.into(),
            motion: crate::big_picture::components::modal::ModalMotion::new(),
            game: DownloadGame::default(),
            session: 0,
            load: 0,
            features: 0,
            data: DownloadOptionsState::default(),
            search: None,
            _search_changed: None,
            selected_sources: Vec::new(),
            sort: DownloadOptionsSortBy::Newest,
            presence: Presence::new(),
            options_scroll: gpui::ScrollHandle::new(),
            step: Step::SourceList,
            pending: None,
            phase: Phase::Idle,
            step_opacity: Tween::new(1., 100., out_quint),
            frame_height: None,
            measured: Rc::new(Cell::new(None)),
            selected_option: None,
            pending_option: None,
            directories: Vec::new(),
            other: None,
            folders_scroll: gpui::ScrollHandle::new(),
            epic_scroll: gpui::ScrollHandle::new(),
            options_focused: false,
            preparing: false,
            path: String::new(),
            path_touched: false,
            extract: true,
            extract_touched: false,
            delete_archives: true,
            delete_touched: false,
            downloader: None,
            tabs_interacted: false,
            submitting: false,
            files: files::FilesStep::default(),
            _files_search_changed: None,
            has_active_download: false,
            unmount_on_close: false,
            restore_focus: None,
            pending_restore: None,
            epic: None,
            epic_motion: crate::big_picture::components::modal::ModalMotion::new(),
        }
    }

    pub fn visible(&self) -> bool {
        self.motion.visible()
    }

    /// Opens the modal for `game` (a new session: the state starts over).
    pub fn open(&mut self, game: DownloadGame, cx: &mut Context<BigPicture>) {
        let access = self.access;
        let layer_id = self.layer_id.clone();
        let motion_was_visible = self.motion.visible();
        let files = self.files.reopened();
        *self = DownloadGameModal::new(access, layer_id);
        self.files = files;
        if motion_was_visible {
            self.motion.set_visible(true, Instant::now());
        }
        self.session = next_session();
        self.game = game;
        let search = InputState::new(cx);
        self._search_changed = Some(cx.subscribe(
            &search.text,
            |_: &mut BigPicture, state, _: &gpui_elements::editable_text::TextChanged, cx| {
                crate::services::analytics::searched("download_options", state.read(cx).as_str());
                cx.notify();
            },
        ));
        self.search = Some(search);
        let (search, changed) = files::new_search(access, cx);
        self.files.set_search(search);
        self._files_search_changed = Some(changed);
        self.motion.set_visible(true, Instant::now());
        self.load_options(cx);
        self.prepare_directories(cx);
        self.refresh_active_download(cx);
        cx.notify();
    }

    /// How closing behaves for this opener: unmount at once (no exit) and
    /// the focus item to give the focus back to. Call after [Self::open].
    pub fn on_close(&mut self, unmount: bool, restore_focus: Option<String>) {
        self.unmount_on_close = unmount;
        self.restore_focus = restore_focus;
    }

    /// Closes the modal: the exit plays, then it unmounts.
    pub fn close(&mut self) {
        if !self.motion.visible() {
            return;
        }
        if self.unmount_on_close {
            self.motion.hide_now();
        } else {
            self.motion.set_visible(false, Instant::now());
        }
        self.pending_restore = self.restore_focus.take();
    }

    /// Loads the game's download options.
    fn load_options(&mut self, _cx: &mut Context<BigPicture>) {
        self.load += 1;
        self.features = crate::services::features::revision();
        let game = &self.game;
        let should_load = game.shop != "custom";
        self.data = DownloadOptionsState::initial(should_load);
        if !should_load {
            return;
        }
        let (access, session, load) = (self.access, self.session, self.load);
        let (shop, object_id) = (game.shop.clone(), game.object_id.clone());
        let multipart = crate::services::features::enabled("MULTIPART_HOSTER_DOWNLOADS");
        let enabled = crate::services::features::enabled_downloaders();
        let db = crate::app::db();
        let api = crate::app::api();
        std::thread::spawn(move || {
            fetch_download_options(&db, &api, &shop, &object_id, multipart, &enabled, |state| {
                let state = state.clone();
                crate::ui_thread::invoke(move |cx| {
                    update(access, cx, |m| {
                        if m.session == session && m.load == load {
                            m.data = state;
                        }
                    })
                });
            });
        });
    }

    /// The suggested download folders and their disks.
    fn prepare_directories(&mut self, _cx: &mut Context<BigPicture>) {
        self.preparing = true;
        let (access, session) = (self.access, self.session);
        let preferences = crate::app::preferences();
        let platform = self.game.platform.clone();
        let check_write = crate::services::features::enabled("CHECK_DOWNLOAD_WRITE_PERMISSION");
        crate::ui_thread::spawn(
            "bp-download-directories",
            move || {
                let prefs = preferences.as_object().cloned().unwrap_or_default();
                let (picked, directories) =
                    folders::read_directories(&prefs, platform.as_deref(), check_write);
                let flag = |key: &str| prefs.get(key).and_then(Value::as_bool).unwrap_or(true);
                (
                    picked,
                    directories,
                    flag("extractFilesByDefault"),
                    flag("deleteArchiveFilesAfterExtractionByDefault"),
                )
            },
            move |(default_path, directories, extract, delete_archives), cx| {
                update(access, cx, |m| {
                    if m.session != session {
                        return;
                    }
                    if !m.path_touched {
                        m.path = default_path;
                    }
                    m.directories = directories;
                    if !m.extract_touched {
                        m.extract = extract;
                    }
                    if !m.delete_touched {
                        m.delete_archives = delete_archives;
                    }
                    m.preparing = false;
                    // a repack picked while this ran
                    if let Some(option) = m.pending_option.take() {
                        m.selected_option = Some(option);
                        m.check_links();
                        m.request_step(Step::Options);
                    }
                });
                folders::watch_space(access, session, cx);
            },
        );
    }

    /// Whether a download is active (and again on downloads updates: the
    /// options step reads it before submitting too).
    fn refresh_active_download(&mut self, cx: &mut Context<BigPicture>) {
        self.has_active_download = crate::services::downloads::has_active_download(cx)
            || crate::big_picture::library::with_store(|store| {
                hydra_bp_data::library::read_active_library_download(|_| {
                    store.download_library().to_vec()
                })
            });
    }

    /// Starts the change to the `next` step (none while one runs).
    fn request_step(&mut self, next: Step) {
        if next == self.step || self.phase != Phase::Idle {
            return;
        }
        let now = Instant::now();
        let current = self
            .measured
            .get()
            .map(|b| f32::from(b.size.height))
            .unwrap_or(0.);
        self.frame_height = (current > 0.).then(|| Tween::new(current, 150., out_quint));
        self.pending = Some(next);
        self.phase = Phase::Exiting;
        self.step_opacity.animate(1., 0., now);
    }

    /// Asks the hosters whether the picked repack's links work; the ones that
    /// don't leave the options.
    fn check_links(&self) {
        let Some(option) = &self.selected_option else {
            return;
        };
        let (access, id) = (self.access, option.get("id").cloned());
        crate::services::hosters::check(
            option,
            crate::services::features::enabled_downloaders(),
            move |_, results, cx| {
                update(access, cx, |m| {
                    let option = m.selected_option.as_mut();
                    if let Some(option) = option.filter(|o| o.get("id") == id.as_ref()) {
                        hydra_core::repacks::apply_hoster_availability(
                            std::slice::from_mut(option),
                            &results,
                        );
                    }
                });
            },
        );
    }

    /// A repack picked: on to the options (once the folders are ready).
    fn next_step(&mut self, option: Value) {
        if self.preparing {
            self.pending_option = Some(option);
            return;
        }
        self.pending_option = None;
        self.selected_option = Some(option);
        self.check_links();
        self.downloader = None;
        self.tabs_interacted = false;
        self.request_step(Step::Options);
    }

    /// One step back.
    fn back(&mut self) {
        match self.step {
            Step::SourceList => {}
            Step::Options => self.request_step(Step::SourceList),
            Step::Files => self.request_step(Step::Options),
        }
    }

    /// The step machine, once per frame: the exit's end swaps the step and
    /// eases the frame to its height; the enter's end (and 150ms) goes back
    /// to `auto`.
    fn advance_steps(&mut self, now: Instant) {
        match self.phase {
            Phase::Exiting if !self.step_opacity.running(now) => {
                if let Some(next) = self.pending.take() {
                    self.step = next;
                    self.options_focused = false;
                    self.phase = Phase::Entering;
                    self.step_opacity.animate(0., 1., now);
                    // the next step's height is measured on its first frame
                    self.measured.set(None);
                }
            }
            Phase::Entering => {
                if let (Some(height), Some(bounds)) =
                    (self.frame_height.as_mut(), self.measured.get())
                {
                    let natural = f32::from(bounds.size.height);
                    if height.target() != natural && natural > 0. {
                        height.set(natural, now);
                    }
                }
                let height_done = self.frame_height.as_ref().is_none_or(|h| !h.running(now));
                if !self.step_opacity.running(now) && height_done {
                    self.phase = Phase::Idle;
                    self.frame_height = None;
                }
            }
            _ => {}
        }
    }

    /// The modal, when it is mounted: a portal over the window.
    pub fn render(
        &mut self,
        window: &mut Window,
        cx: &mut Context<BigPicture>,
    ) -> Option<AnyElement> {
        let now = Instant::now();
        // the opener's focus item, focused again the frame after closing
        if let Some(id) = self.pending_restore.take() {
            nav::set_focus(&id, window);
        }
        if !self.motion.mounted(now) {
            return None;
        }
        // the feature flags decide which hosters the options have
        if self.visible() && self.features != crate::services::features::revision() {
            self.load_options(cx);
        }
        self.advance_steps(now);
        if self.motion.running(now)
            || self.phase != Phase::Idle
            || self.presence.running(now)
            || self.data.is_loading
            || self.data.is_checking_sources
        {
            window.request_animation_frame();
        }
        let exiting = self.motion.exiting(now);
        let access = self.access;
        let layer_id = self.layer_id.clone();
        let first_step = self.step == Step::SourceList;
        let sizes = Sizes::of(window);
        let pad = dialog_pad(&sizes);
        let pointer = nav::pointer_events();

        let element = nav::elements::without_region(|| {
            // B closes the first step and goes back from the others;
            // swallowed while it leaves
            let mut actions = ScreenActions::default();
            if exiting {
                actions.press.b = Some(ScreenActionDefinition::Handler(Handler::new(|_, _| {})));
            } else if self.motion.visible() {
                let layer = layer_id.clone();
                actions.press.b = Some(ScreenActionDefinition::Handler(Handler::new(
                    move |window, cx| {
                        let top = nav::active_layer_id().as_deref() == Some(layer.as_str());
                        let _ = window;
                        update(access, cx, |m| {
                            if !top {
                                return;
                            }
                            if m.step == Step::SourceList {
                                m.close();
                            } else {
                                m.back();
                            }
                        });
                    },
                )));
            }
            nav::screen_actions(format!("modal-back-{layer_id}"), actions);

            let content = Layer::new(layer_id.clone())
                .generated()
                .scope(|| self.render_steps(now, window, cx));

            let close = {
                let on_close = handler(access, |m, _| m.close());
                div()
                    .id("modal-close")
                    .absolute()
                    .right(px(pad))
                    .top(px(pad))
                    .flex()
                    .items_center()
                    .justify_center()
                    .opacity(0.5)
                    .transitions(|t| t.opacity(css(200, crate::theme::ease_in_out)))
                    .child(icon("x", sizes.title, theme::text()))
                    .when(pointer, |d| {
                        d.cursor_pointer()
                            .hover(|s| s.opacity(1.))
                            .on_click(move |_, window, cx| (on_close.0)(window, cx))
                    })
            };
            let back = (!first_step).then(|| {
                let on_back = handler(access, |m, _| m.back());
                // the header's back button: padding 4, opacity 0.8, hover 1
                // and 2px to the left, 0.2s ease-in-out
                div()
                    .id("modal-back")
                    .flex()
                    .items_center()
                    .justify_center()
                    .p(px(theme::SPACING_UNIT))
                    .rounded(px(theme::spacing(1.5)))
                    .opacity(0.8)
                    .transitions(|t| t.opacity(css(200, crate::theme::ease_in_out)))
                    .child(icon("arrow-left", sizes.title, theme::text()))
                    .when(pointer, |d| {
                        d.cursor_pointer()
                            .hover(|s| s.opacity(1.))
                            .on_click(move |_, window, cx| (on_back.0)(window, cx))
                    })
            });
            let header = div()
                .relative()
                .flex()
                .flex_col()
                .flex_none()
                .overflow_hidden()
                .p(px(pad))
                .gap(px(theme::spacing(2.)))
                .children(self.render_cover(sizes.width, window))
                .child(
                    div()
                        .relative()
                        .flex()
                        .items_center()
                        .gap(px(theme::SPACING_UNIT))
                        .pr(px(60.))
                        .text_size(px(sizes.title))
                        .line_height(theme::normal_line_height(sizes.title))
                        .font_weight(FontWeight::BOLD)
                        .children(back)
                        .child(match self.step {
                            Step::SourceList => SharedString::from(self.game.title.clone()),
                            Step::Options => folders::options_title(),
                            Step::Files => crate::app::tr("game_details.torrent_files"),
                        }),
                )
                .children(first_step.then(|| {
                    div()
                        .relative()
                        .text_color(theme::text_secondary())
                        .text_size(px(sizes.small))
                        .line_height(theme::normal_line_height(sizes.small))
                        .child(crate::big_picture::components::exact(
                            "Pick an option from your download sources",
                        ))
                }))
                .child(close);
            let body = div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .child(
                    div()
                        .flex_none()
                        .h(px(1.))
                        .mx(px(pad))
                        .bg(theme::white(0.1)),
                )
                .child(
                    // the content: no padding, a flex column, clipped
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .overflow_hidden()
                        .child(content),
                );

            let opacity = self.motion_opacity(now);
            let viewport = window.viewport_size();
            let (viewport_w, viewport_h) = (f32::from(viewport.width), f32::from(viewport.height));
            let max_h = (viewport_h - 64.).min(viewport_h - theme::spacing(6.));
            let aside = div()
                .id(SharedString::from(format!("modal-{layer_id}")))
                .relative()
                .flex()
                .flex_col()
                .overflow_hidden()
                .w(px(sizes.width))
                .max_w_full()
                .max_h(px(max_h))
                .rounded(px(theme::spacing(3.)))
                .bg(theme::background())
                .border_1()
                .border_color(theme::secondary())
                .text_color(theme::text())
                // every text of this dialog is drawn grayscale, on both
                // steps
                .grayscale_text()
                .shadow(vec![crate::big_picture::components::css_shadow(
                    0.,
                    24.,
                    80.,
                    theme::black(0.55),
                )])
                .opacity(opacity)
                .when(opacity < 1., |d| d.opacity_group())
                .transform(
                    ElementTransform::translate(px(0.), px(self.motion_y(now)))
                        .then_scale(self.motion_scale(now)),
                )
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(header)
                .child(body);
            let close_on_backdrop = self.motion.visible();
            let on_backdrop = handler(access, |m, _| m.close());
            let layer = layer_id.clone();
            // out of the flow: another dialog may open over this one
            div()
                .absolute()
                .top_0()
                .left_0()
                .w(px(viewport_w))
                .h(px(viewport_h))
                .child(
                    backdrop(self.motion_backdrop(now), None)
                        .id(SharedString::from(format!("backdrop-{layer_id}")))
                        .when(close_on_backdrop, |d| {
                            d.on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                                if nav::active_layer_id().as_deref() == Some(layer.as_str()) {
                                    (on_backdrop.0)(window, cx);
                                }
                            })
                        })
                        .occlude()
                        .child(aside),
                )
                .into_any_element()
        });
        // the backdrop: over the page, under the header and the sidebar, in
        // the shell's modal layer (callers' `.children(None)`
        // stay as they are)
        crate::big_picture::components::modal::layer_portal(element);
        // the Epic install modal, over the download modal once opened
        self.render_epic(window);
        None
    }

    /// The header's cover image (`modals::modal_cover`): the hero at the
    /// dialog's width.
    fn render_cover(&self, width: f32, window: &mut Window) -> Option<AnyElement> {
        let url = self.game.library_hero_image_url.clone()?;
        crate::big_picture::modals::modal_cover::render(&url, width, window)
    }

    fn motion_opacity(&self, now: Instant) -> f32 {
        self.motion.opacity(now)
    }

    fn motion_y(&self, now: Instant) -> f32 {
        self.motion.y(now)
    }

    fn motion_scale(&self, now: Instant) -> f32 {
        self.motion.scale(now)
    }

    fn motion_backdrop(&self, now: Instant) -> f32 {
        self.motion.backdrop(now)
    }

    /// The content: the step frame and the active step in it.
    fn render_steps(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<BigPicture>,
    ) -> AnyElement {
        let step = match self.step {
            Step::SourceList => nav::elements::Group::vertical("download-game-modal-source-list")
                .generated()
                .scope(|| self.render_source_list(now, window, cx)),
            Step::Options => nav::elements::Group::vertical("download-game-modal-options-stack")
                .generated()
                .scope(|| self.render_options(window, cx)),
            Step::Files => nav::elements::Group::vertical("download-game-modal-files-stack")
                .generated()
                .scope(|| self.render_files(window, cx)),
        };
        let opacity = self.step_opacity.value(now);
        let step_el = track_exact_bounds(
            div()
                .flex()
                .flex_col()
                .w_full()
                .min_h_0()
                .when(self.step != Step::SourceList, |d| {
                    d.p(px(dialog_pad(&Sizes::of(window))))
                })
                .child(step),
            &self.measured,
        )
        .flex()
        .flex_col()
        .w_full()
        .min_h_0()
        .overflow_hidden()
        .opacity(opacity)
        .when(opacity < 1., |d| d.opacity_group());
        let frame = div()
            .relative()
            .flex()
            .flex_col()
            .w_full()
            .min_h_0()
            .overflow_hidden()
            .map(|d| match &self.frame_height {
                Some(height) => d.flex_none().h(px(height.value(now))),
                None => d,
            })
            .child(step_el);
        div()
            .flex()
            .flex_col()
            .w_full()
            .min_h_0()
            .max_h(px(900.))
            .child(frame)
            .into_any_element()
    }
}

/// The step's unsnapped box (fractional): the frame eases to this
/// height. The snapped box depends on where the dialog
/// sits, which depends on the frame's height, so chasing it could settle a
/// pixel off (564 for 564.75, the dialog 0.4px low) or restart the ease on
/// every frame.
fn track_exact_bounds(el: impl IntoElement, cell: &crate::game::BoundsCell) -> gpui::Div {
    let cell = cell.clone();
    div().relative().child(el).child(
        gpui::canvas(
            move |bounds, window, _| {
                cell.set(Some(window.unsnapped_prepaint_bounds().unwrap_or(bounds)))
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0(),
    )
}

/// Between the parts of a step, of the dialogs' gap.
const PARTS_GAP: f32 = 0.85;
/// This dialog's padding, as a share of the other dialogs'.
const PAD_SHARE: f32 = 0.7;

fn dialog_pad(sizes: &Sizes) -> f32 {
    (sizes.pad * PAD_SHARE).round()
}

/// The session counter: one number for every modal (a late answer of a
/// closed session never matches a newer one).
fn next_session() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SESSION: AtomicU64 = AtomicU64::new(0);
    SESSION.fetch_add(1, Ordering::Relaxed) + 1
}

/// A source's focus id: its id, its name in lowercase dashes, its index.
fn source_focus_id(id: &str, name: &str, index: usize) -> String {
    let mut normalized = String::new();
    let mut dash = false;
    for c in name.to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            normalized.push(c);
            dash = false;
        } else if !dash {
            normalized.push('-');
            dash = true;
        }
    }
    let normalized = normalized.trim_matches('-');
    let normalized = if normalized.is_empty() {
        "source"
    } else {
        normalized
    };
    format!("download-game-source-{id}-{normalized}-{index}")
}

/// The search term, cut after 16 characters with "...".
fn search_query_preview(query: &str) -> String {
    if query.chars().count() <= 16 {
        return query.to_string();
    }
    let cut: String = query.chars().take(16).collect();
    format!("{}...", cut.trim_end())
}
